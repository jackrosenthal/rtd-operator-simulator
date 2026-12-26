//! Letters with depth, for signs which people read up close.

use ab_glyph::{Font as _, FontRef, OutlineCurve, Point};
use glam::Vec2;
use rtd_core::world::Polygon;

use crate::kit::{Builder, Frame, Skin, area, contains, polygon, triangulate};
use crate::palette::{FONTS, Font};

/// Flat sides per curve.
const BENDS: u32 = 4;

/// One line of letters between depths `d[0]` and `d[1]`, with capitals `h`
/// tall, that fills `u` from left to right along the foot of `f`.
pub fn raised(
    b: &mut Builder,
    [face, side]: [Skin; 2],
    f: &Frame,
    (font, h): (Font, f32),
    u: [f32; 2],
    d: [f32; 2],
    text: &str,
) {
    let font = FontRef::try_from_slice(FONTS[font as usize]).expect("bundled font");
    let glyph = |c: char| font.outline(font.glyph_id(c));
    let cap = glyph('H').map_or(700.0, |o| o.bounds.height().abs());
    let k = h / cap;
    let units = |c: char| font.h_advance_unscaled(font.glyph_id(c));
    let natural: f32 = text.chars().map(units).sum::<f32>() * k;
    let gaps = (text.chars().count().max(2) - 1) as f32;
    // Space between the letters fills the line, and letters which would
    // touch become narrower.
    let wide = k * ((u[1] - u[0]) / natural).min(1.0);
    let space = (u[1] - u[0] - natural).max(0.0) / gaps;
    let mut pen = u[0];
    for c in text.chars() {
        let shapes = glyph(c).map_or(vec![], |o| shapes(&o.curves));
        for p in &shapes {
            let at = |q: Vec2, d: f32| f.at(pen + q.x * wide, q.y * k, d);
            let (points, idx) = triangulate(p);
            let first = b.vertex_count() as u32;
            for q in &points {
                let uv = *q * k;
                b.vertex(at(*q, d[1]), f.n, f.r.extend(1.0), uv, face.color);
            }
            let idx: Vec<u32> = idx.iter().map(|i| first + i).collect();
            b.indices(face.mat, &idx);
            for r in std::iter::once(&p.outer).chain(&p.holes) {
                for i in 0..r.len() {
                    let [a, z] = [r[i], r[(i + 1) % r.len()]].map(Vec2::from);
                    b.quad(side, [at(a, d[0]), at(z, d[0]), at(z, d[1]), at(a, d[1])]);
                }
            }
        }
        pen += units(c) * wide + space;
    }
}

/// Outlines with their holes; outlines run counterclockwise, holes clockwise.
pub fn shapes(curves: &[OutlineCurve]) -> Vec<Polygon> {
    let mut rings: Vec<Vec<Vec2>> = Vec::new();
    let mut last: Option<Point> = None;
    for c in curves {
        let (start, end) = match c {
            OutlineCurve::Line(a, z)
            | OutlineCurve::Quad(a, _, z)
            | OutlineCurve::Cubic(a, _, _, z) => (*a, *z),
        };
        if last != Some(start) {
            rings.push(Vec::new());
        }
        last = Some(end);
        let ring = rings.last_mut().expect("a contour was started");
        let v = |p: &Point| Vec2::new(p.x, p.y);
        match c {
            OutlineCurve::Line(a, _) => ring.push(v(a)),
            OutlineCurve::Quad(a, m, z) => ring.extend((0..BENDS).map(|i| {
                let t = i as f32 / BENDS as f32;
                let (p, q) = (v(a).lerp(v(m), t), v(m).lerp(v(z), t));
                p.lerp(q, t)
            })),
            OutlineCurve::Cubic(a, m, n, z) => ring.extend((0..BENDS).map(|i| {
                let t = i as f32 / BENDS as f32;
                let (p, q, r) = (v(a).lerp(v(m), t), v(m).lerp(v(n), t), v(n).lerp(v(z), t));
                p.lerp(q, t).lerp(q.lerp(r, t), t)
            })),
        }
    }
    rings.retain(|r| r.len() > 2);
    // TrueType outlines run clockwise, and holes the other way.
    let (outer, holes): (Vec<_>, Vec<_>) = rings.into_iter().partition(|r| area(r) < 0.0);
    outer
        .into_iter()
        .map(|mut o| {
            o.reverse();
            let mut p = polygon(&o);
            for h in &holes {
                if contains(&o, h[0]) {
                    let h: Vec<_> = h.iter().rev().map(|q| q.to_array()).collect();
                    p.holes.push(h);
                }
            }
            p
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_keep_their_holes() {
        let font = FontRef::try_from_slice(FONTS[Font::Sans as usize]).unwrap();
        let holes = |c: char| -> Vec<usize> {
            let o = font.outline(font.glyph_id(c)).unwrap();
            shapes(&o.curves).iter().map(|p| p.holes.len()).collect()
        };
        assert_eq!(holes('I'), [0]);
        assert_eq!(holes('R'), [1]);
        assert_eq!(holes('8'), [2]);
        assert_eq!(holes('i'), [0, 0]);
    }
}
