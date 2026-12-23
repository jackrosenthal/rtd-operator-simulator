//! Polygon arithmetic on a 1/1024 m grid that lines up between tiles.

use glam::DVec2;
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::Overlay;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::mesh::float::outline::offset::OutlineOffset;
use i_overlay::mesh::float::style::{LineJoin, OutlineStyle};

pub type Pt = IntPoint<i32>;
pub type Contour = Vec<Pt>;

const SCALE: f64 = 1024.0;

pub fn snap(p: DVec2) -> Pt {
    let q = (p * SCALE).round();
    Pt::new(q.x as i32, q.y as i32)
}

pub fn unsnap(p: Pt) -> DVec2 {
    DVec2::new(p.x as f64, p.y as f64) / SCALE
}

fn contour(p: impl IntoIterator<Item = DVec2>) -> Contour {
    let mut c: Contour = p.into_iter().map(snap).collect();
    c.dedup();
    c
}

/// Counterclockwise outline of a simple shape.
pub fn shape(p: impl IntoIterator<Item = DVec2>) -> Contour {
    let mut c = contour(p);
    if area(&c) < 0.0 {
        c.reverse();
    }
    c
}

/// Set of points bounded by contours: outer ones counterclockwise, holes
/// clockwise.
#[derive(Clone, Debug, Default)]
pub struct Region {
    pub contours: Vec<Contour>,
}

fn run(a: &[Contour], b: &[Contour], rule: OverlayRule) -> Region {
    let shapes = Overlay::from_subj_and_clip(a, b).overlay(rule, FillRule::NonZero);
    Region {
        contours: shapes.into_iter().flatten().collect(),
    }
}

impl Region {
    pub fn union(parts: &[Contour]) -> Self {
        run(parts, &[], OverlayRule::Subject)
    }

    pub fn minus(&self, o: &Self) -> Self {
        if o.contours.is_empty() || self.contours.is_empty() {
            return self.clone();
        }
        run(&self.contours, &o.contours, OverlayRule::Difference)
    }

    pub fn and(&self, o: &Self) -> Self {
        run(&self.contours, &o.contours, OverlayRule::Intersect)
    }

    /// Grows by `d` meters, or shrinks when negative.
    pub fn offset(&self, d: f64) -> Self {
        if self.contours.is_empty() {
            return Self::default();
        }
        let shape: Vec<Vec<[f64; 2]>> = self
            .contours
            .iter()
            .map(|c| c.iter().map(|&p| unsnap(p).to_array()).collect())
            .collect();
        let style = OutlineStyle::new(d).line_join(LineJoin::Round(0.35));
        let out: Vec<Vec<Vec<[f64; 2]>>> =
            shape.outline_fixed_scale(&style, SCALE).unwrap_or_default();
        Self {
            contours: out
                .into_iter()
                .flatten()
                .map(|c| contour(c.into_iter().map(DVec2::from)))
                .collect(),
        }
    }

    /// Moves every edge outward by `d` meters, much less than the width of any
    /// gap, so that edges cannot collide.
    pub fn nudge(&self, d: f64) -> Self {
        let nudged = |c: &Contour| -> Contour {
            let n = c.len();
            let p: Vec<DVec2> = c.iter().map(|&p| unsnap(p)).collect();
            (0..n)
                .map(|i| {
                    let a = (p[i] - p[(i + n - 1) % n]).normalize_or_zero();
                    let b = (p[(i + 1) % n] - p[i]).normalize_or_zero();
                    // Outside lies to the right of a counterclockwise edge.
                    let m = -(a + b).normalize_or(a).perp();
                    let stretch = 1.0 / m.dot(-a.perp()).max(0.5);
                    snap(p[i] + m * d * stretch)
                })
                .collect()
        };
        Self {
            contours: self.contours.iter().map(nudged).collect(),
        }
    }

    /// Drops contours smaller than `min` square meters, and nearly collinear
    /// points.
    pub fn tidy(mut self, min: f64, tolerance: f64) -> Self {
        self.contours.retain_mut(|c| {
            simplify(c, tolerance);
            c.len() >= 3 && area(c).abs() >= min
        });
        self
    }
}

pub fn area(c: &[Pt]) -> f64 {
    let Some(&last) = c.last() else { return 0.0 };
    let mut a = unsnap(last);
    let mut sum = 0.0;
    for &p in c {
        let b = unsnap(p);
        sum += a.perp_dot(b);
        a = b;
    }
    sum / 2.0
}

/// Drops points that lie within `tolerance` meters of the lines that remain.
fn simplify(c: &mut Contour, tolerance: f64) {
    let p: Vec<DVec2> = c.iter().map(|&p| unsnap(p)).collect();
    let n = p.len();
    if n < 4 {
        return;
    }
    // Start at a corner that surely stays: the point farthest from another.
    let start = (0..n)
        .max_by(|&i, &j| {
            let d = |i: usize| p[i].distance_squared(p[0]);
            d(i).total_cmp(&d(j))
        })
        .unwrap_or(0);
    let at = |i: usize| p[(start + i) % n];
    let mut kept = vec![0];
    let mut a = 0;
    for i in 1..n {
        let (from, to) = (at(a), at(i + 1));
        let ab = to - from;
        let len2 = ab.length_squared();
        let near = |k: usize| {
            let v = at(k) - from;
            let t = v.dot(ab);
            (0.0..=len2).contains(&t) && ab.perp_dot(v).powi(2) < tolerance * tolerance * len2
        };
        if len2 >= 1600.0 || !(a + 1..=i).all(near) {
            kept.push(i);
            a = i;
        }
    }
    *c = kept.iter().map(|&i| c[(start + i) % n]).collect();
}

/// [`Region`] with edges in rows, for fast point tests.
pub struct Lookup {
    rows: Vec<Vec<[f32; 4]>>,
}

const ROW: f32 = 4.0;
const FIRST: f32 = -64.0;
const ROWS: usize = 160;

fn row(y: f32) -> usize {
    (((y - FIRST) / ROW).max(0.0) as usize).min(ROWS - 1)
}

impl Lookup {
    pub fn new(r: &Region) -> Self {
        let mut rows = vec![Vec::new(); ROWS];
        for c in &r.contours {
            let Some(&last) = c.last() else { continue };
            let mut a = unsnap(last).as_vec2();
            for &p in c {
                let b = unsnap(p).as_vec2();
                if a.y != b.y {
                    let (lo, hi) = (a.y.min(b.y), a.y.max(b.y));
                    for r in &mut rows[row(lo)..=row(hi)] {
                        r.push([a.x, a.y, b.x, b.y]);
                    }
                }
                a = b;
            }
        }
        Self { rows }
    }

    pub fn contains(&self, p: DVec2) -> bool {
        let (x, y) = (p.x as f32, p.y as f32);
        let mut winding = 0;
        for &[ax, ay, bx, by] in &self.rows[row(y)] {
            if (ay <= y) != (by <= y) && x < ax + (y - ay) / (by - ay) * (bx - ax) {
                winding += if by > ay { 1 } else { -1 };
            }
        }
        winding != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplify_keeps_a_corner_of_two_close_points() {
        let p = [
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 10.0),
            (0.0, 10.0),
            (0.0, 0.005),
        ];
        let r = Region {
            contours: vec![contour(p.map(DVec2::from))],
        };
        let whole = area(&r.tidy(0.5, 0.012).contours[0]);
        assert!((whole - 200.0).abs() < 0.1, "{whole}");
    }
}
