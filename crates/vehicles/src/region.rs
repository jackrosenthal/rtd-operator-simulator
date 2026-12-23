//! Flat outlines: panels with holes for windows, doors, and wheels.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::Vec2;
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::simplify::SimplifyShape;
use i_overlay::float::single::SingleFloatOverlay;
use i_triangle::float::triangulatable::Triangulatable;

pub type Contour = Vec<Vec2>;

/// Polygons with holes.  Outer contours run counterclockwise, and holes run
/// clockwise, so the material is always on the left.
#[derive(Clone, Debug, Default)]
pub struct Region {
    pub shapes: Vec<Vec<Contour>>,
}

type Raw = Vec<Vec<Vec<[f32; 2]>>>;

impl Region {
    pub fn polygon(points: impl IntoIterator<Item = Vec2>) -> Self {
        let mut c: Contour = points.into_iter().collect();
        if area(&c) < 0.0 {
            c.reverse();
        }
        Self {
            shapes: vec![vec![c]],
        }
    }

    pub fn points(points: &[(f32, f32)]) -> Self {
        Self::polygon(points.iter().map(|&(x, y)| Vec2::new(x, y)))
    }

    pub fn rect(min: Vec2, max: Vec2) -> Self {
        Self::points(&[
            (min.x, min.y),
            (max.x, min.y),
            (max.x, max.y),
            (min.x, max.y),
        ])
    }

    /// Rectangle given by corners, with the corners rounded.
    pub fn rounded(min: Vec2, max: Vec2, radius: f32, segments: u32) -> Self {
        Self::polygon(rounded_rect(min, max, [radius; 4], segments))
    }

    pub fn ellipse(center: Vec2, radii: Vec2, segments: u32) -> Self {
        Self::polygon((0..segments).map(|i| {
            let (s, c) = (i as f32 / segments as f32 * TAU).sin_cos();
            center + Vec2::new(c, s) * radii
        }))
    }

    pub fn circle(center: Vec2, radius: f32, segments: u32) -> Self {
        Self::ellipse(center, Vec2::splat(radius), segments)
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }

    pub fn union(&self, o: &Self) -> Self {
        self.combine(o, OverlayRule::Union)
    }

    pub fn minus(&self, o: &Self) -> Self {
        self.combine(o, OverlayRule::Difference)
    }

    pub fn intersect(&self, o: &Self) -> Self {
        self.combine(o, OverlayRule::Intersect)
    }

    fn combine(&self, o: &Self, rule: OverlayRule) -> Self {
        if o.is_empty() {
            return match rule {
                OverlayRule::Intersect => Self::default(),
                _ => self.clone(),
            };
        }
        if self.is_empty() {
            return match rule {
                OverlayRule::Union => o.clone(),
                _ => Self::default(),
            };
        }
        Self::from_raw(self.raw().overlay(&o.raw(), rule, FillRule::NonZero))
    }

    fn from_raw(raw: Raw) -> Self {
        let contour = |(i, c): (usize, Vec<[f32; 2]>)| {
            let mut c: Contour = c.into_iter().map(Vec2::from).collect();
            if (area(&c) > 0.0) != (i == 0) {
                c.reverse();
            }
            c
        };
        Self {
            shapes: raw
                .into_iter()
                .map(|s| s.into_iter().enumerate().map(contour).collect())
                .collect(),
        }
    }

    fn raw(&self) -> Raw {
        self.shapes
            .iter()
            .map(|s| {
                s.iter()
                    .map(|c| c.iter().map(|p| p.to_array()).collect())
                    .collect()
            })
            .collect()
    }

    pub fn contours(&self) -> impl Iterator<Item = &Contour> {
        self.shapes.iter().flatten()
    }

    pub fn bounds(&self) -> (Vec2, Vec2) {
        self.contours()
            .flatten()
            .fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(a, b), &p| {
                (a.min(p), b.max(p))
            })
    }

    pub fn contains(&self, p: Vec2) -> bool {
        let mut inside = false;
        for c in self.contours() {
            for i in 0..c.len() {
                let (a, b) = (c[i], c[(i + 1) % c.len()]);
                if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x
                {
                    inside = !inside;
                }
            }
        }
        inside
    }

    /// Triangles, counterclockwise.
    /// Outlines in any order and direction, e.g., from a font.  Holes wind
    /// against their surroundings.
    pub fn contours_of(contours: Vec<Contour>) -> Self {
        let raw: Vec<Vec<[f32; 2]>> = contours
            .iter()
            .map(|c| c.iter().map(|p| p.to_array()).collect())
            .collect();
        Self::from_raw(raw.simplify_shape(FillRule::NonZero))
    }

    /// Moves every point.  `f` may mirror the region.
    pub fn map(&self, f: impl Fn(Vec2) -> Vec2) -> Self {
        let mut out = self.clone();
        for c in out.shapes.iter_mut().flatten() {
            let before = area(c);
            for p in c.iter_mut() {
                *p = f(*p);
            }
            if area(c) * before < 0.0 {
                c.reverse();
            }
        }
        out
    }

    pub fn triangulate(&self) -> (Vec<Vec2>, Vec<u32>) {
        if self.is_empty() {
            return Default::default();
        }
        let t = self
            .raw()
            .triangulate()
            .into_delaunay()
            .to_triangulation::<u32>();
        (t.points.into_iter().map(Vec2::from).collect(), t.indices)
    }
}

/// Counterclockwise from the lower-right corner's start; `radii` run
/// lower-left, lower-right, upper-right, upper-left.
pub fn rounded_rect(min: Vec2, max: Vec2, radii: [f32; 4], segments: u32) -> Contour {
    let corners = [
        (min, Vec2::new(1.0, 1.0), PI),
        (Vec2::new(max.x, min.y), Vec2::new(-1.0, 1.0), 1.5 * PI),
        (max, Vec2::new(-1.0, -1.0), 0.0),
        (Vec2::new(min.x, max.y), Vec2::new(1.0, -1.0), FRAC_PI_2),
    ];
    let mut out = Vec::new();
    for ((corner, inward, start), r) in corners.into_iter().zip(radii) {
        if r <= 1e-5 {
            out.push(corner);
            continue;
        }
        let center = corner + inward * r;
        for i in 0..=segments {
            let (s, c) = (start + FRAC_PI_2 * i as f32 / segments as f32).sin_cos();
            out.push(center + Vec2::new(c, s) * r);
        }
    }
    out
}

/// Points along an arc, both ends included.
pub fn arc(center: Vec2, radius: f32, from: f32, to: f32, segments: u32) -> Contour {
    (0..=segments)
        .map(|i| {
            let (s, c) = (from + (to - from) * i as f32 / segments as f32).sin_cos();
            center + Vec2::new(c, s) * radius
        })
        .collect()
}

pub fn area(c: &[Vec2]) -> f32 {
    (0..c.len())
        .map(|i| c[i].perp_dot(c[(i + 1) % c.len()]))
        .sum::<f32>()
        * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holes_keep_the_material_on_the_left() {
        let r = Region::rect(Vec2::ZERO, Vec2::new(4.0, 2.0)).minus(&Region::rounded(
            Vec2::new(1.0, 0.5),
            Vec2::new(2.0, 1.5),
            0.2,
            4,
        ));
        assert_eq!(r.shapes.len(), 1);
        assert!(area(&r.shapes[0][0]) > 0.0 && area(&r.shapes[0][1]) < 0.0);
        let (p, i) = r.triangulate();
        let total: f32 = i
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| area(&t.map(|k| p[k as usize])))
            .sum();
        assert!((total - (7.0 + 0.04 * (4.0 - PI))).abs() < 0.01, "{total}");
    }
}
