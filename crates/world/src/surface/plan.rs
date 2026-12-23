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

fn simplify(c: &mut Contour, tolerance: f64) {
    let mut out: Contour = Vec::with_capacity(c.len());
    // Compare against the last kept point, so that slow curves survive.
    for i in 0..c.len() {
        let (p, b) = (unsnap(c[i]), unsnap(c[(i + 1) % c.len()]));
        let a = unsnap(*out.last().unwrap_or(&c[c.len() - 1]));
        let ab = b - a;
        let len = ab.length();
        let off = ab.perp_dot(p - a).abs();
        let between = (p - a).dot(b - p) >= 0.0;
        let close = a.distance_squared(p) < 1e-4;
        if !close && (off >= tolerance * len || !between || len >= 40.0) {
            out.push(c[i]);
        }
    }
    *c = out;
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
