//! Pavement words, arrows, and symbols as strokes and outlines.  Shapes face
//! +y, the direction of travel, with the origin at the bottom center.

use ab_glyph::{Font as _, FontRef};
use glam::Vec2;

use crate::kit::triangulate;
use crate::letters::shapes;
use crate::palette::{FONTS, Font};

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

/// Segment of a stroke, `w` wide, as a quad with ends that cover the joints.
fn stroke(a: Vec2, b: Vec2, w: f32) -> Vec<Vec2> {
    let d = (b - a).normalize_or(Vec2::Y) * (w * 0.5);
    let n = d.perp();
    let (a, b) = (a - d * 0.7, b + d * 0.7);
    vec![a - n, b - n, b + n, a + n]
}

/// Triangles of a word `width` meters wide and `height` tall.
pub fn word(text: &str, width: f32, height: f32) -> Vec<Vec<Vec2>> {
    // Drawn after the letters of highway signs, which paint on the road
    // stretches along the lane.
    let font = FontRef::try_from_slice(FONTS[Font::Highway as usize]).expect("bundled font");
    let glyph = |c: char| font.outline(font.glyph_id(c));
    let mut out = Vec::new();
    let mut pen = 0.0;
    for c in text.chars() {
        for p in glyph(c).map_or(vec![], |o| shapes(&o.curves)) {
            let (points, idx) = triangulate(&p);
            let corner = |i: u32| points[i as usize] + v(pen, 0.0);
            out.extend(
                idx.as_chunks::<3>()
                    .0
                    .iter()
                    .map(|t| t.map(corner).to_vec()),
            );
        }
        pen += font.h_advance_unscaled(font.glyph_id(c));
    }
    let across = || out.iter().flatten().map(|p| p.x);
    let (from, to) = (
        across().fold(f32::INFINITY, f32::min),
        across().fold(f32::NEG_INFINITY, f32::max),
    );
    let capital = glyph('H').map_or(700.0, |o| o.bounds.height().abs());
    let scale = v(width / (to - from), height / capital);
    for p in out.iter_mut().flatten() {
        *p = (*p - v((from + to) / 2.0, 0.0)) * scale;
    }
    out
}

/// Lane-use arrow about 2.9 m long, from the `TURN_*` bits.
pub fn arrow(turns: u8) -> Vec<Vec<Vec2>> {
    use rtd_core::world::{TURN_LEFT, TURN_RIGHT, TURN_THROUGH, TURN_UTURN};
    let mut out = Vec::new();
    let shaft = 0.12;
    let through = turns & TURN_THROUGH != 0;
    let turn = turns & (TURN_LEFT | TURN_RIGHT | TURN_UTURN);
    let top = if through { 2.0 } else { 1.35 };
    out.push(vec![
        v(-shaft, 0.0),
        v(shaft, 0.0),
        v(shaft, top),
        v(-shaft, top),
    ]);
    if through {
        out.push(vec![v(-0.36, 1.9), v(0.36, 1.9), v(0.0, 2.9)]);
    }
    for (bit, side) in [(TURN_LEFT, -1.0f32), (TURN_RIGHT, 1.0), (TURN_UTURN, -1.0)] {
        if turn & bit == 0 || (bit == TURN_UTURN && turn & TURN_LEFT != 0) {
            continue;
        }
        let base = if through { 0.55 } else { 1.05 };
        // Quarter bend, then a head pointing sideways.
        let bend = |t: f32, r: f32| {
            let a = t * std::f32::consts::FRAC_PI_2;
            v(side * (0.42 - r * a.cos()), base + r * a.sin() * 1.5)
        };
        for k in 0..4 {
            let (t0, t1) = (k as f32 / 4.0, (k + 1) as f32 / 4.0);
            out.push(vec![
                bend(t0, 0.3),
                bend(t0, 0.54),
                bend(t1, 0.54),
                bend(t1, 0.3),
            ]);
        }
        let y = base + 0.42 * 1.5;
        out.push(vec![
            v(side * 0.38, y - 0.5),
            v(side * 0.95, y),
            v(side * 0.38, y + 0.5),
        ]);
    }
    for p in &mut out {
        orient(p);
    }
    out
}

/// Rider on a bicycle, simplified to the stencil's wheels, frame, and body.
pub fn bicycle() -> Vec<Vec<Vec2>> {
    let mut out = Vec::new();
    for x in [-0.33, 0.33] {
        for k in 0..12 {
            let at = |k: usize, r: f32| {
                let a = k as f32 / 12.0 * std::f32::consts::TAU;
                v(x + a.cos() * r, 0.36 + a.sin() * r * 1.5)
            };
            out.push(vec![
                at(k, 0.17),
                at(k, 0.23),
                at(k + 1, 0.23),
                at(k + 1, 0.17),
            ]);
        }
    }
    for (a, b) in [
        ((-0.33, 0.36), (-0.12, 0.92)),
        ((-0.12, 0.92), (0.24, 0.88)),
        ((0.33, 0.36), (0.2, 1.05)),
        ((-0.33, 0.36), (0.02, 0.36)),
        ((0.02, 0.36), (0.24, 0.88)),
        ((-0.12, 1.0), (0.1, 1.5)),
        ((0.1, 1.5), (0.24, 1.1)),
    ] {
        out.push(stroke(v(a.0, a.1), v(b.0, b.1), 0.07));
    }
    out.push(
        (0..8)
            .map(|k| {
                let a = k as f32 / 8.0 * std::f32::consts::TAU;
                v(0.18 + a.cos() * 0.1, 1.72 + a.sin() * 0.14)
            })
            .collect(),
    );
    for p in &mut out {
        orient(p);
    }
    out
}

/// Railroad advance marking: an X between two Rs.
pub fn railroad() -> Vec<Vec<Vec2>> {
    let mut out = Vec::new();
    for s in [1.0, -1.0] {
        out.push(stroke(v(-1.1 * s, 0.4), v(1.1 * s, 5.6), 0.4));
    }
    for x in [-0.85, 0.85] {
        out.extend(
            word("R", 0.5, 1.7)
                .into_iter()
                .map(|p| p.into_iter().map(|q| q + v(x, 2.15)).collect()),
        );
    }
    out
}

/// Makes a convex outline counterclockwise.
pub fn orient(p: &mut [Vec2]) {
    let area: f32 = (0..p.len())
        .map(|i| p[i].perp_dot(p[(i + 1) % p.len()]))
        .sum();
    if area < 0.0 {
        p.reverse();
    }
}
