//! Rail car bodies: a straight shell with a tapered nose at the cab end, and
//! open at the other.
//!
//! Layout coordinates are flat elevations, as in
//! `assets/liveries/placement.toml`: `(s, z)` on the sides, with `s` meters
//! behind the coupler face, and `(y, z)` on the front.  Above the eave, z
//! continues around the roof edge by arc length.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Vec2, Vec3};

use crate::parts::{v2, v3};
use crate::patch::{Backward, Curve, Patch};
use crate::skin::{Chart, Sheet};

#[derive(Clone, Debug)]
pub struct Nose {
    /// `s` of the middle of the face, by height.
    pub face: Curve,
    /// How far the face falls back between the middle and the corners.
    pub bow: f32,
    /// Half the width of the face, where its line meets the side's.
    pub half: f32,
    /// Length of the rounding on each side of that corner.
    pub round: f32,
    /// `s` at which the body reaches full width.
    pub full: f32,
}

#[derive(Clone, Debug)]
pub struct Hull {
    pub nose: Nose,
    pub half_width: f32,
    /// Inset of the sides, by height.
    pub side: Curve,
    /// Height of the roof edge's start.
    pub eave: f32,
    /// Vertical and horizontal radii of the roof edge.
    pub edge: Vec2,
    pub crown: f32,
    /// `s` at which the body ends.
    pub tail: f32,
    /// Length of the car, when this is the half around its rear cab.  Layouts
    /// still run back from that cab, but livery art runs from the front one.
    pub turned: Option<f32>,
}

/// Plan of the right half at one height, in `(s, distance from the middle)`.
struct Plan {
    face: f32,
    bow: f32,
    half: f32,
    corner: [Vec2; 3],
    full: Vec2,
}

fn bezier(c: &[Vec2; 3], u: f32) -> Vec2 {
    c[0].lerp(c[1], u).lerp(c[1].lerp(c[2], u), u)
}

impl Plan {
    /// Parameter of the corner's curve at which `axis` equals `v`.
    fn solve(&self, axis: usize, v: f32) -> f32 {
        let (mut a, mut b) = (0.0, 1.0);
        for _ in 0..18 {
            let m = (a + b) * 0.5;
            if bezier(&self.corner, m)[axis] < v {
                a = m;
            } else {
                b = m;
            }
        }
        (a + b) * 0.5
    }

    fn front(&self, y: f32) -> f32 {
        if y <= self.corner[0].y {
            self.face + self.bow * (y / self.half).powi(2)
        } else {
            bezier(&self.corner, self.solve(1, y)).x
        }
    }

    fn side(&self, s: f32) -> f32 {
        let b = self.corner[2];
        if s >= self.full.x {
            self.full.y
        } else if s >= b.x {
            b.y + (self.full.y - b.y) * (s - b.x) / (self.full.x - b.x)
        } else {
            bezier(&self.corner, self.solve(0, s)).y
        }
    }
}

impl Hull {
    fn plan(&self, z: f32) -> Plan {
        let n = &self.nose;
        let face = n.face.at(z);
        let full = v2(n.full, self.half_width - self.side.at(z));
        let tip = v2(face + n.bow, n.half);
        let y = n.half - n.round;
        let start = v2(face + n.bow * (y / n.half).powi(2), y);
        let end = tip + (full - tip).normalize() * n.round;
        Plan {
            face,
            bow: n.bow,
            half: n.half,
            corner: [start, tip, end],
            full,
        }
    }

    /// Where the front meets the side at a height, as `(s, y)`.
    pub fn corner(&self, z: f32) -> Vec2 {
        bezier(&self.plan(z.min(self.eave)).corner, 0.5)
    }

    /// Layout z of the end of the roof edge.
    pub fn rim(&self) -> f32 {
        self.eave + self.edge.x * FRAC_PI_2
    }

    pub fn top(&self) -> f32 {
        self.eave + self.edge.x
    }

    /// Height, and distance inward from the wall, at layout height `v`.
    fn wrap(&self, v: f32) -> (f32, f32) {
        if v <= self.eave {
            return (v, 0.0);
        }
        let phi = (v - self.eave) / self.edge.x;
        // Continues flat past the rim, so that normals there have two sides.
        let past = (phi - FRAC_PI_2).max(0.0);
        let (sin, cos) = phi.min(FRAC_PI_2).sin_cos();
        (
            self.eave + self.edge.x * sin,
            self.edge.y * (1.0 - cos + past),
        )
    }

    fn on_side(&self, s: f32, v: f32) -> Vec3 {
        let (z, d) = self.wrap(v);
        let p = self.plan(z.min(self.eave));
        let y = p.side(s);
        if d == 0.0 || s >= self.nose.full + 0.01 {
            return v3(-s, y - d, z);
        }
        let k = (p.side(s + 1e-3) - p.side(s - 1e-3)) / 2e-3;
        let n = v2(-k, 1.0).normalize();
        v3(-(s - n.x * d), y - n.y * d, z)
    }

    fn on_front(&self, y: f32, v: f32) -> Vec3 {
        let (z, d) = self.wrap(v);
        let p = self.plan(z.min(self.eave));
        let a = y.abs();
        let s = p.front(a);
        let k = if a < 1e-3 {
            0.0
        } else {
            (p.front(a + 1e-3) - p.front(a - 1e-3)) / 2e-3
        };
        let n = v2(-1.0, k).normalize();
        v3(-(s - n.x * d), (a - n.y * d) * y.signum(), z)
    }

    /// Livery chart and layout point of a point in this hull's layout.
    pub fn livery(&self, chart: Chart, p: Vec2) -> (Chart, Vec2) {
        let Some(length) = self.turned else {
            return (chart, p);
        };
        match chart {
            Chart::Right => (Chart::Left, v2(length - p.x, p.y)),
            Chart::Left => (Chart::Right, v2(length - p.x, p.y)),
            Chart::Front => (Chart::Rear, v2(-p.x, p.y)),
            Chart::Rear => (Chart::Front, v2(-p.x, p.y)),
            Chart::Roof => (Chart::Roof, v2(length - p.x, -p.y)),
        }
    }

    /// Runs `f` with the surface under a livery chart, in the chart's layout.
    pub fn on(&self, chart: Chart, f: impl FnOnce(&dyn Patch)) {
        let home = self.livery(chart, Vec2::ZERO).0;
        let wall = self.wall(home == Chart::Right);
        let mask = self.mask();
        let p: &dyn Patch = match home {
            Chart::Right | Chart::Left => &wall,
            Chart::Front | Chart::Rear => &mask,
            Chart::Roof => return f(&Backward(Top(self))),
        };
        if self.turned.is_some() {
            let shift = self.livery(chart, Vec2::ZERO).1.x;
            f(&Reversed { patch: p, shift });
        } else {
            f(p);
        }
    }

    /// Arrangement of the livery image for a car of this shape.
    pub fn sheet(&self, length: f32) -> Sheet {
        let face = self.nose.face.at(2.0);
        Sheet {
            length,
            centers: [face, length - face],
            rim: self.rim(),
            roof: self.half_width - self.side.at(self.eave) - self.edge.y,
        }
    }

    pub fn wall(&self, right: bool) -> Wall<'_> {
        Wall { hull: self, right }
    }

    pub fn mask(&self) -> Mask<'_> {
        Mask(self)
    }

    /// Outline of the roof inside the edge, in body x and y.
    pub fn roof_outline(&self, segments: u32) -> Vec<Vec2> {
        let v = self.rim();
        let c = self.corner(self.eave);
        let mut half: Vec<Vec2> = Vec::new();
        for i in 0..=segments {
            let y = c.y * i as f32 / segments as f32;
            half.push(self.on_front(y, v).truncate());
        }
        for i in 1..=segments {
            let s = c.x + (self.nose.full + 0.02 - c.x) * i as f32 / segments as f32;
            half.push(self.on_side(s, v).truncate());
        }
        half.push(self.on_side(self.tail, v).truncate());
        let mirror = half[1..].iter().rev().map(|p| v2(p.x, -p.y));
        half.iter().copied().chain(mirror).collect()
    }

    pub fn roof_height(&self, p: Vec2) -> f32 {
        let w = self.half_width - self.edge.y;
        let across = 0.5 + 0.5 * (PI * (p.y / w).clamp(-1.0, 1.0)).cos();
        let d = -p.x - self.nose.face.at(self.eave) - self.edge.y - self.nose.bow;
        let t = (d / 0.6).clamp(0.0, 1.0);
        self.top() + self.crown * across * t * t * (3.0 - 2.0 * t)
    }

    fn knots_y(&self, min: f32, max: f32) -> Vec<f32> {
        let mut out = self.side.breaks();
        out.extend(self.nose.face.breaks());
        out.retain(|&z| z < self.eave);
        out.extend((0..=8).map(|i| self.eave + self.edge.x * FRAC_PI_2 * i as f32 / 8.0));
        out.retain(|&z| z > min && z < max);
        out.sort_by(f32::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < 0.012);
        out
    }
}

fn normal_of(f: impl Fn(Vec2) -> Vec3, p: Vec2) -> Vec3 {
    const H: f32 = 3e-3;
    let dx = f(p + Vec2::X * H) - f(p - Vec2::X * H);
    let dy = f(p + Vec2::Y * H) - f(p - Vec2::Y * H);
    dx.cross(dy).normalize_or(Vec3::Z)
}

/// Patch whose layout x runs the other way.
struct Reversed<'a> {
    patch: &'a dyn Patch,
    shift: f32,
}

impl Reversed<'_> {
    fn flip(&self, p: Vec2) -> Vec2 {
        v2(self.shift - p.x, p.y)
    }
}

impl Patch for Reversed<'_> {
    fn at(&self, p: Vec2) -> Vec3 {
        self.patch.at(self.flip(p))
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        self.patch.normal(self.flip(p))
    }

    fn knots(&self, min: Vec2, max: Vec2) -> [Vec<f32>; 2] {
        let (a, b) = (self.flip(min).x, self.flip(max).x);
        let [mut x, y] = self.patch.knots(v2(b, min.y), v2(a, max.y));
        for v in &mut x {
            *v = self.shift - *v;
        }
        x.sort_by(f32::total_cmp);
        [x, y]
    }

    fn right_handed(&self) -> bool {
        !self.patch.right_handed()
    }

    fn chart(&self, p: Vec2) -> Option<(Chart, Vec2)> {
        self.patch.chart(self.flip(p))
    }
}

/// One side of a [`Hull`].
#[derive(Clone, Copy)]
pub struct Wall<'a> {
    pub hull: &'a Hull,
    pub right: bool,
}

impl Patch for Wall<'_> {
    fn at(&self, p: Vec2) -> Vec3 {
        let q = self.hull.on_side(p.x, p.y);
        if self.right { q.with_y(-q.y) } else { q }
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        let n = normal_of(|p| self.at(p), p);
        if self.right { -n } else { n }
    }

    fn knots(&self, min: Vec2, max: Vec2) -> [Vec<f32>; 2] {
        let h = self.hull;
        let low = h.nose.face.at(0.0).min(h.nose.face.at(h.eave));
        let high = h.plan(h.eave).corner[2].x.max(h.plan(0.0).corner[2].x) + 0.01;
        let n = ((high - low) / 0.035).ceil() as i32;
        let mut x: Vec<f32> = (0..=n)
            .map(|i| low + (high - low) * i as f32 / n as f32)
            .collect();
        x.push(h.nose.full);
        x.retain(|&s| s > min.x && s < max.x);
        [x, h.knots_y(min.y, max.y)]
    }

    fn right_handed(&self) -> bool {
        !self.right
    }

    fn chart(&self, p: Vec2) -> Option<(Chart, Vec2)> {
        let chart = if self.right {
            Chart::Right
        } else {
            Chart::Left
        };
        Some(self.hull.livery(chart, p))
    }
}

/// Front of a [`Hull`].
#[derive(Clone, Copy)]
pub struct Mask<'a>(pub &'a Hull);

impl Patch for Mask<'_> {
    fn at(&self, p: Vec2) -> Vec3 {
        self.0.on_front(p.x, p.y)
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        normal_of(|p| self.at(p), p)
    }

    fn knots(&self, min: Vec2, max: Vec2) -> [Vec<f32>; 2] {
        let n = &self.0.nose;
        let start = n.half - n.round;
        let face = (0..4).map(|i| start * i as f32 / 4.0);
        let round = (0..=6).map(|i| start + n.round * i as f32 / 6.0);
        let half: Vec<f32> = face.chain(round).collect();
        let mut x: Vec<f32> = half.iter().flat_map(|&v| [v, -v]).collect();
        x.retain(|&v| v > min.x && v < max.x);
        x.sort_by(f32::total_cmp);
        x.dedup();
        [x, self.0.knots_y(min.y, max.y)]
    }

    fn chart(&self, p: Vec2) -> Option<(Chart, Vec2)> {
        Some(self.0.livery(Chart::Front, p))
    }
}

/// Roof inside the edge, in body x and y.
#[derive(Clone, Copy)]
pub struct Top<'a>(pub &'a Hull);

impl Patch for Top<'_> {
    fn at(&self, p: Vec2) -> Vec3 {
        p.extend(self.0.roof_height(p))
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        normal_of(|p| self.at(p), p)
    }

    fn knots(&self, min: Vec2, max: Vec2) -> [Vec<f32>; 2] {
        let front = -self.0.nose.face.at(self.0.eave) - self.0.edge.y;
        [
            (1..4)
                .map(|i| front - 0.25 * i as f32)
                .filter(|&x| x > min.x && x < max.x)
                .collect(),
            (-4..=4)
                .map(|i| i as f32 * 0.25)
                .filter(|&y| y > min.y && y < max.y)
                .collect(),
        ]
    }

    fn chart(&self, p: Vec2) -> Option<(Chart, Vec2)> {
        Some(self.0.livery(Chart::Roof, v2(-p.x, p.y)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Art on the rear half must land where the car's layout says.
    #[test]
    fn turned_halves_continue_the_layout() {
        let front = super::super::lrv::hull();
        let rear = Hull {
            turned: Some(24.8),
            ..front.clone()
        };
        let turn = |p: Vec3| v3(-24.8 - p.x, -p.y, p.z);
        for chart in [Chart::Left, Chart::Right] {
            let p = v2(20.0, 1.7);
            let mut ends = [Vec3::ZERO; 2];
            front.on(chart, |s| ends[0] = s.at(p));
            rear.on(chart, |s| {
                ends[1] = turn(s.at(p));
                assert_eq!(s.chart(p), Some((chart, p)));
            });
            assert!(ends[0].distance(ends[1]) < 1e-3, "{chart:?}: {ends:?}");
        }
        rear.on(Chart::Rear, |s| {
            assert!((turn(s.at(v2(0.5, 1.5))).y - 0.5).abs() < 1e-3);
        });
    }

    /// The front and the sides are separate charts, so check the seam.
    #[test]
    fn charts_meet_at_the_corner() {
        for h in [super::super::lrv::hull(), super::super::emu::hull()] {
            for i in 0..=20 {
                let v = 0.5 + (h.rim() - 0.5) * i as f32 / 20.0;
                let c = h.corner(v);
                let (a, b) = (h.on_side(c.x, v), h.on_front(c.y, v));
                assert!(a.distance(b) < 2e-3, "{a} and {b} at {v}");
            }
        }
    }
}
