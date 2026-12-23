//! Surfaces that flat outlines wrap onto.

use std::f32::consts::FRAC_PI_2;

use glam::{Affine3A, Mat3, Vec2, Vec3};

use crate::skin::Chart;

/// Maps layout coordinates in meters to a surface.
pub trait Patch {
    /// The point `d` meters above the surface.
    fn at(&self, p: Vec2) -> Vec3;

    fn normal(&self, p: Vec2) -> Vec3;

    fn above(&self, p: Vec2, d: f32) -> Vec3 {
        self.at(p) + self.normal(p) * d
    }

    /// Lines of constant x and of constant y, between `min` and `max`, at
    /// which triangles must split to follow the curvature.
    fn knots(&self, _min: Vec2, _max: Vec2) -> [Vec<f32>; 2] {
        Default::default()
    }

    /// Whether the layout's x axis, y axis, and the normal are right-handed.
    fn right_handed(&self) -> bool {
        true
    }

    /// Where `p` lies in the body's layout, for livery art.
    fn chart(&self, _p: Vec2) -> Option<(Chart, Vec2)> {
        None
    }
}

/// Part that continues the livery of a body side, e.g., a door leaf.
pub struct Charted<P> {
    pub patch: P,
    pub chart: Chart,
    /// Layout position of the patch's origin.
    pub origin: Vec2,
    /// 1 or -1: the way that layout x runs along the patch's x.
    pub along: f32,
}

impl<P: Patch> Patch for Charted<P> {
    fn at(&self, p: Vec2) -> Vec3 {
        self.patch.at(p)
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        self.patch.normal(p)
    }

    fn knots(&self, min: Vec2, max: Vec2) -> [Vec<f32>; 2] {
        self.patch.knots(min, max)
    }

    fn right_handed(&self) -> bool {
        self.patch.right_handed()
    }

    fn chart(&self, p: Vec2) -> Option<(Chart, Vec2)> {
        Some((self.chart, self.origin + p * Vec2::new(self.along, 1.0)))
    }
}

/// Roof patch with x running back from the front, like the layout's.
pub struct Backward<P>(pub P);

impl<P: Patch> Backward<P> {
    fn turn(p: Vec2) -> Vec2 {
        Vec2::new(-p.x, p.y)
    }
}

impl<P: Patch> Patch for Backward<P> {
    fn at(&self, p: Vec2) -> Vec3 {
        self.0.at(Self::turn(p))
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        self.0.normal(Self::turn(p))
    }

    fn knots(&self, min: Vec2, max: Vec2) -> [Vec<f32>; 2] {
        let (a, b) = (Vec2::new(-max.x, min.y), Vec2::new(-min.x, max.y));
        let [mut x, y] = self.0.knots(a, b);
        x.iter_mut().for_each(|x| *x = -*x);
        [x, y]
    }

    fn right_handed(&self) -> bool {
        !self.0.right_handed()
    }

    fn chart(&self, p: Vec2) -> Option<(Chart, Vec2)> {
        self.0.chart(Self::turn(p))
    }
}

/// Flat patch: x and y run along the frame's x and y axes, and the normal is
/// the z axis.
#[derive(Clone, Copy, Debug)]
pub struct Flat(pub Affine3A);

impl Flat {
    /// `x` and `y` are the layout directions seen from the front.
    pub fn new(origin: Vec3, x: Vec3, y: Vec3) -> Self {
        let x = x.normalize();
        let y = (y - x * x.dot(y)).normalize();
        Self(Affine3A::from_mat3_translation(
            Mat3::from_cols(x, y, x.cross(y)),
            origin,
        ))
    }
}

impl Patch for Flat {
    fn at(&self, p: Vec2) -> Vec3 {
        self.0.transform_point3(p.extend(0.0))
    }

    fn normal(&self, _: Vec2) -> Vec3 {
        self.0.matrix3.z_axis.into()
    }
}

/// Curve through `(height, inset)` points.
#[derive(Clone, Debug)]
pub struct Curve(Vec<(f32, f32)>);

impl Curve {
    pub fn new(points: &[(f32, f32)]) -> Self {
        assert!(points.windows(2).all(|w| w[0].0 < w[1].0));
        Self(points.to_vec())
    }

    /// Monotone cubic between points, and flat beyond the ends.
    pub fn at(&self, z: f32) -> f32 {
        let p = &self.0;
        let n = p.len();
        if n == 1 || z <= p[0].0 {
            return p[0].1;
        }
        if z >= p[n - 1].0 {
            return p[n - 1].1;
        }
        let i = p.partition_point(|q| q.0 <= z) - 1;
        let slope = |k: usize| (p[k + 1].1 - p[k].1) / (p[k + 1].0 - p[k].0);
        let tangent = |k: usize| {
            if k == 0 {
                return slope(0);
            }
            if k == n - 1 {
                return slope(n - 2);
            }
            let (a, b) = (slope(k - 1), slope(k));
            if a * b <= 0.0 {
                0.0
            } else {
                2.0 * a * b / (a + b)
            }
        };
        let h = p[i + 1].0 - p[i].0;
        let t = (z - p[i].0) / h;
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * p[i].1
            + (t3 - 2.0 * t2 + t) * h * tangent(i)
            + (3.0 * t2 - 2.0 * t3) * p[i + 1].1
            + (t3 - t2) * h * tangent(i + 1)
    }

    /// Heights at which to split a surface that follows the curve.
    pub fn breaks(&self) -> Vec<f32> {
        let mut out = Vec::new();
        self.knots(&mut out);
        out
    }

    /// Heights between which linear pieces stay within half a millimeter or
    /// so of the curve.
    fn knots(&self, out: &mut Vec<f32>) {
        for w in self.0.windows(2) {
            let bend = (0..8)
                .map(|i| {
                    let t = i as f32 / 8.0;
                    let z = w[0].0 + (w[1].0 - w[0].0) * t;
                    (self.at(z) - (w[0].1 + (w[1].1 - w[0].1) * t)).abs()
                })
                .fold(0.0, f32::max);
            let n = ((bend / 0.0012).sqrt().ceil() as usize).clamp(1, 8);
            out.extend((0..=n).map(|i| w[0].0 + (w[1].0 - w[0].0) * i as f32 / n as f32));
        }
    }
}

/// One end of a [`Shell`], in plan.
#[derive(Clone, Debug)]
pub struct End {
    /// How far the end's center leans in from the bumper line, by height.
    pub inset: Curve,
    /// How far the face falls back between the center and the corners.
    pub bow: f32,
    /// Width of each rounded corner, seen from the end.
    pub corner: f32,
    /// Distance from the bumper line at which the straight side begins.
    /// Must exceed the inset plus the bow.
    pub reach: f32,
    /// Depth of each corner on an end that leans too far for one `reach`; the
    /// straight side then begins this far behind the edge of the face.  Set
    /// `reach` to the least of these distances.
    pub depth: Option<f32>,
    /// Horizontal radius of the edge between the end and the roof.
    pub brow: f32,
}

/// Bus body: a rounded box whose ends and sides lean and bow with height.
///
/// Layout coordinates wrap around the body.  On the right side, x is the
/// distance `s` behind the front bumper line, and y is the height, up to
/// [`Shell::eave`].  Above, y continues around the roof edge, by arc length.
/// Through the front corners, x continues to [`Shell::front`] at the center
/// line, and mirrors onto the left side.
#[derive(Clone, Debug)]
pub struct Shell {
    pub length: f32,
    pub half_width: f32,
    /// Top of the roof edge's curve.
    pub top: f32,
    pub side: Curve,
    pub front: End,
    pub rear: End,
    /// Vertical and horizontal radii of the roof edge along the sides.
    pub edge: Vec2,
    /// Rise of the roof from the edge to the center line.
    pub crown: f32,
    /// How far the roof sinks, by `s`, for bodies with raised ends.  Heights
    /// above the first number shrink to fit.
    pub sag: Option<(f32, Curve)>,
}

impl End {
    /// Where the straight side begins at height `z`.
    fn side_from(&self, z: f32) -> f32 {
        match self.depth {
            Some(d) => self.inset.at(z) + self.bow + d,
            None => self.reach,
        }
    }

    /// Farthest that the corner reaches, over all heights.
    fn far(&self) -> f32 {
        let zs = self.inset.0.iter().map(|p| p.0);
        zs.map(|z| self.side_from(z)).fold(self.reach, f32::max)
    }
}

/// Arc length given to a corner, regardless of height.
fn corner_length(e: &End) -> f32 {
    let depth = e
        .depth
        .unwrap_or_else(|| (e.reach - e.inset.at(1.0) - e.bow).max(0.05));
    let (a, b) = (depth, e.corner);
    // Ramanujan's ellipse perimeter, over four.
    FRAC_PI_2 * 0.5 * (3.0 * (a + b) - ((3.0 * a + b) * (a + 3.0 * b)).sqrt())
}

impl Shell {
    /// Height at which the roof edge starts to curve.
    pub fn eave(&self) -> f32 {
        self.top - self.edge.x
    }

    /// Layout y of the end of the roof edge.
    pub fn rim(&self) -> f32 {
        self.eave() + self.edge.x * FRAC_PI_2
    }

    fn face(&self, e: &End) -> f32 {
        self.half_width - e.corner
    }

    /// Layout x of the center of the front.
    pub fn front(&self) -> f32 {
        self.front.reach - corner_length(&self.front) - self.face(&self.front)
    }

    /// Layout x of the center of the rear.
    pub fn back(&self) -> f32 {
        self.length - self.rear.reach + corner_length(&self.rear) + self.face(&self.rear)
    }

    fn sink(&self, s: f32, z: f32) -> f32 {
        self.sag.as_ref().map_or(z, |(from, sag)| {
            z - sag.at(s) * ((z - from) / (self.top - from)).clamp(0.0, 1.0)
        })
    }

    /// Point on the right half, for layout x between the front and back.
    fn right(&self, x: f32, v: f32) -> Vec3 {
        let p = self.level(x, v);
        p.with_z(self.sink(-p.x, p.z))
    }

    /// Like `right`, before the roof sinks.
    fn level(&self, x: f32, v: f32) -> Vec3 {
        let phi = ((v - self.eave()) / self.edge.x).max(0.0);
        // Continues flat past the rim, so that normals there have two sides.
        let past = (phi - FRAC_PI_2).max(0.0);
        let (sin, cos) = phi.min(FRAC_PI_2).sin_cos();
        let inward = 1.0 - cos + past;
        let z = if v < self.eave() {
            v
        } else {
            self.eave() + self.edge.x * sin
        };
        let lean = z.min(self.eave());
        let half = self.half_width - self.side.at(lean) - self.edge.y * inward;
        let ends = [&self.front, &self.rear].map(|e| e.side_from(lean));
        if x > ends[0] && x < self.length - ends[1] {
            return Vec3::new(-x, -half, z);
        }
        let front = x <= ends[0];
        let (e, u, reach) = if front {
            (&self.front, x - self.front(), ends[0])
        } else {
            (&self.rear, self.back() - x, ends[1])
        };
        let inset = e.inset.at(lean) + e.brow * inward;
        // The face shrinks with the sides, and the corner keeps its width.
        let nominal = self.face(e);
        let face = half - e.corner;
        let (depth, y) = if u <= nominal {
            let k = u / nominal;
            (inset + e.bow * k * k, face * k)
        } else {
            let k = ((u - nominal) / (corner_length(e) + reach - e.reach)).min(1.0);
            let start = Vec2::new(inset + e.bow, face);
            let slope = 2.0 * e.bow / face;
            let bend = Vec2::new((start.x + slope * e.corner).min(reach), half);
            let end = Vec2::new(reach, half);
            // Quarter ellipse as a rational quadratic, evenly spaced by angle.
            let (s, c) = (k * FRAC_PI_2).sin_cos();
            let p = bend + (start - bend) * (1.0 - s) + (end - bend) * (1.0 - c);
            (p.x, p.y)
        };
        let x = if front { -depth } else { depth - self.length };
        Vec3::new(x, -y, z)
    }

    pub fn side_patch(&self, right: bool) -> Side<'_> {
        Side { shell: self, right }
    }

    pub fn front_patch(&self) -> Face<'_> {
        Face {
            shell: self,
            front: true,
        }
    }

    pub fn rear_patch(&self) -> Face<'_> {
        Face {
            shell: self,
            front: false,
        }
    }

    /// Outline of the roof inside the edge, in body x and y.
    pub fn roof_outline(&self, segments: usize) -> Vec<Vec2> {
        let (a, b) = (self.front(), self.back());
        let mut xs = Vec::new();
        self.knots_x(a, b, &mut xs);
        xs.extend([a, b]);
        let keep = (xs.len() / segments.max(1)).max(1);
        xs.sort_by(f32::total_cmp);
        xs.dedup_by(|p, q| (*p - *q).abs() < 1e-3);
        let xs: Vec<f32> = xs
            .iter()
            .enumerate()
            .filter(|(i, _)| i % keep == 0 || *i == xs.len() - 1)
            .map(|(_, x)| *x)
            .collect();
        let right = xs.iter().map(|&x| self.right(x, self.rim()).truncate());
        let left = xs[1..xs.len() - 1]
            .iter()
            .rev()
            .map(|&x| self.right(x, self.rim()).truncate() * Vec2::new(1.0, -1.0));
        right.chain(left).collect()
    }

    pub fn roof_height(&self, p: Vec2) -> f32 {
        let w = self.half_width - self.side.at(self.eave()) - self.edge.y;
        let across = 0.5 + 0.5 * (std::f32::consts::PI * (p.y / w).clamp(-1.0, 1.0)).cos();
        let ramp = |d: f32| {
            let t = (d / 0.8).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let lean = self.eave();
        let front = -p.x - self.front.inset.at(lean) - self.front.brow - self.front.bow;
        let rear = self.length + p.x - self.rear.inset.at(lean) - self.rear.brow - self.rear.bow;
        self.sink(-p.x, self.top) + self.crown * across * ramp(front) * ramp(rear)
    }

    fn knots_x(&self, min: f32, max: f32, out: &mut Vec<f32>) {
        self.knots_sag(|s| (s > min && s < max).then_some(s), out);
        for (e, front) in [(&self.front, true), (&self.rear, false)] {
            let len = corner_length(e);
            let span = len + e.far() - e.reach;
            let steps = if e.depth.is_some() { 16 } else { 10 };
            let corner = (0..=steps).map(|i| e.far() - span * i as f32 / steps as f32);
            let n = if e.bow > 0.004 { 6 } else { 1 };
            let face = self.face(e);
            let start = e.reach - len;
            let bow = (0..=n).map(|i| start - face * i as f32 / n as f32);
            for x in corner.chain(bow) {
                let x = if front { x } else { self.length - x };
                if x > min && x < max {
                    out.push(x);
                }
            }
        }
    }

    fn knots_sag(&self, f: impl Fn(f32) -> Option<f32>, out: &mut Vec<f32>) {
        let mut at = Vec::new();
        if let Some((_, sag)) = &self.sag {
            sag.knots(&mut at);
        }
        out.extend(at.into_iter().filter_map(f));
    }

    fn knots_y(&self, min: f32, max: f32) -> Vec<f32> {
        let mut out = Vec::new();
        for c in [&self.side, &self.front.inset, &self.rear.inset] {
            c.knots(&mut out);
        }
        out.retain(|&z| z < self.eave());
        out.extend(self.sag.as_ref().map(|s| s.0));
        out.extend((0..=8).map(|i| self.eave() + self.edge.x * FRAC_PI_2 * i as f32 / 8.0));
        out.retain(|&z| z > min && z < max);
        out.sort_by(f32::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < 0.012);
        out
    }
}

fn normal_of(f: impl Fn(Vec2) -> Vec3, p: Vec2) -> Vec3 {
    const H: f32 = 2e-3;
    let dx = f(p + Vec2::X * H) - f(p - Vec2::X * H);
    let dy = f(p + Vec2::Y * H) - f(p - Vec2::Y * H);
    dx.cross(dy).normalize_or(Vec3::Z)
}

/// Side of a [`Shell`], in `s` and height.
#[derive(Clone, Copy)]
pub struct Side<'a> {
    pub shell: &'a Shell,
    pub right: bool,
}

impl Patch for Side<'_> {
    fn at(&self, p: Vec2) -> Vec3 {
        let s = self.shell;
        let (x, flip) = if p.x < s.front() {
            (2.0 * s.front() - p.x, true)
        } else if p.x > s.back() {
            (2.0 * s.back() - p.x, true)
        } else {
            (p.x, false)
        };
        let q = s.right(x, p.y);
        if flip == self.right {
            Vec3::new(q.x, -q.y, q.z)
        } else {
            q
        }
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        let n = normal_of(|p| self.at(p), p);
        if self.right { -n } else { n }
    }

    fn knots(&self, min: Vec2, max: Vec2) -> [Vec<f32>; 2] {
        let mut x = Vec::new();
        self.shell.knots_x(min.x, max.x, &mut x);
        [x, self.shell.knots_y(min.y, max.y)]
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
        Some((chart, p))
    }
}

/// Front or rear of a [`Shell`].  x runs left from the center line, in the
/// operator's sense, and continues around the corners.
#[derive(Clone, Copy)]
pub struct Face<'a> {
    pub shell: &'a Shell,
    pub front: bool,
}

impl Face<'_> {
    fn side(&self, p: Vec2) -> (Side<'_>, Vec2) {
        let s = self.shell;
        let x = if self.front {
            s.front() + p.x.abs()
        } else {
            s.back() - p.x.abs()
        };
        (
            Side {
                shell: s,
                right: p.x < 0.0,
            },
            Vec2::new(x, p.y),
        )
    }

    /// Face x of the side's layout `s`, on the left side.
    pub fn from_side(&self, s: f32) -> f32 {
        if self.front {
            s - self.shell.front()
        } else {
            self.shell.back() - s
        }
    }
}

impl Patch for Face<'_> {
    fn at(&self, p: Vec2) -> Vec3 {
        let (side, q) = self.side(p);
        side.at(q)
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        let (side, q) = self.side(p);
        side.normal(q)
    }

    fn knots(&self, min: Vec2, max: Vec2) -> [Vec<f32>; 2] {
        let s = self.shell;
        let far = min.x.abs().max(max.x.abs());
        let mut x = Vec::new();
        if self.front {
            s.knots_x(s.front(), s.front() + far, &mut x);
            x.iter_mut().for_each(|v| *v -= s.front());
        } else {
            s.knots_x(s.back() - far, s.back(), &mut x);
            x.iter_mut().for_each(|v| *v = s.back() - *v);
        }
        let mut all: Vec<f32> = x.iter().flat_map(|&v| [v, -v]).chain([0.0]).collect();
        all.retain(|&v| v > min.x && v < max.x);
        [all, s.knots_y(min.y, max.y)]
    }

    fn right_handed(&self) -> bool {
        self.front
    }

    fn chart(&self, p: Vec2) -> Option<(Chart, Vec2)> {
        let chart = if self.front {
            Chart::Front
        } else {
            Chart::Rear
        };
        Some((chart, p))
    }
}

/// Roof inside the edge, in body x and y.
#[derive(Clone, Copy)]
pub struct Roof<'a>(pub &'a Shell);

impl Patch for Roof<'_> {
    fn at(&self, p: Vec2) -> Vec3 {
        p.extend(self.0.roof_height(p))
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        normal_of(|p| self.at(p), p)
    }

    fn knots(&self, min: Vec2, max: Vec2) -> [Vec<f32>; 2] {
        let l = self.0.length;
        let ends = (1..4).flat_map(|i| {
            let d = 0.35 * i as f32;
            [-d, d - l]
        });
        let mut x: Vec<f32> = ends.filter(|&x| x > min.x && x < max.x).collect();
        self.0
            .knots_sag(|s| (-s > min.x && -s < max.x).then_some(-s), &mut x);
        [
            x,
            (-4..=4)
                .map(|i| i as f32 * 0.25)
                .filter(|&y| y > min.y && y < max.y)
                .collect(),
        ]
    }

    fn chart(&self, p: Vec2) -> Option<(Chart, Vec2)> {
        Some((Chart::Roof, Vec2::new(-p.x, p.y)))
    }
}
