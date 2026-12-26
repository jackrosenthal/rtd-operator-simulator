//! Pavement words, arrows, and symbols as strokes and outlines.  Shapes face
//! +y, the direction of travel, with the origin at the bottom center.

use glam::Vec2;

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

/// Polylines of a letter in a unit box.
fn letter(c: char) -> &'static [&'static [(f32, f32)]] {
    match c {
        'A' => &[
            &[(0.0, 0.0), (0.4, 1.0), (0.6, 1.0), (1.0, 0.0)],
            &[(0.15, 0.36), (0.85, 0.36)],
        ],
        'B' => &[
            &[
                (0.0, 0.0),
                (0.0, 1.0),
                (0.7, 1.0),
                (0.95, 0.88),
                (0.95, 0.64),
                (0.7, 0.53),
                (0.0, 0.53),
            ],
            &[(0.7, 0.53), (1.0, 0.4), (1.0, 0.13), (0.7, 0.0), (0.0, 0.0)],
        ],
        'C' => &[&[
            (1.0, 0.75),
            (0.8, 1.0),
            (0.2, 1.0),
            (0.0, 0.8),
            (0.0, 0.2),
            (0.2, 0.0),
            (0.8, 0.0),
            (1.0, 0.25),
        ]],
        'D' => &[&[
            (0.0, 0.0),
            (0.0, 1.0),
            (0.65, 1.0),
            (1.0, 0.78),
            (1.0, 0.22),
            (0.65, 0.0),
            (0.0, 0.0),
        ]],
        'E' => &[
            &[(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)],
            &[(0.0, 0.52), (0.8, 0.52)],
        ],
        'F' => &[
            &[(0.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
            &[(0.0, 0.53), (0.8, 0.53)],
        ],
        'G' => &[&[
            (1.0, 0.78),
            (0.8, 1.0),
            (0.2, 1.0),
            (0.0, 0.8),
            (0.0, 0.2),
            (0.2, 0.0),
            (0.8, 0.0),
            (1.0, 0.2),
            (1.0, 0.45),
            (0.55, 0.45),
        ]],
        'H' => &[
            &[(0.0, 0.0), (0.0, 1.0)],
            &[(1.0, 0.0), (1.0, 1.0)],
            &[(0.0, 0.5), (1.0, 0.5)],
        ],
        'I' => &[&[(0.5, 0.0), (0.5, 1.0)]],
        'K' => &[
            &[(0.0, 0.0), (0.0, 1.0)],
            &[(1.0, 1.0), (0.05, 0.45)],
            &[(0.3, 0.6), (1.0, 0.0)],
        ],
        'L' => &[&[(0.0, 1.0), (0.0, 0.0), (1.0, 0.0)]],
        'N' => &[&[(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)]],
        'O' => &[&[
            (0.2, 0.0),
            (0.0, 0.2),
            (0.0, 0.8),
            (0.2, 1.0),
            (0.8, 1.0),
            (1.0, 0.8),
            (1.0, 0.2),
            (0.8, 0.0),
            (0.2, 0.0),
        ]],
        'P' => &[&[
            (0.0, 0.0),
            (0.0, 1.0),
            (0.75, 1.0),
            (1.0, 0.86),
            (1.0, 0.6),
            (0.75, 0.46),
            (0.0, 0.46),
        ]],
        'R' => &[
            &[
                (0.0, 0.0),
                (0.0, 1.0),
                (0.75, 1.0),
                (1.0, 0.86),
                (1.0, 0.62),
                (0.75, 0.5),
                (0.0, 0.5),
            ],
            &[(0.5, 0.5), (1.0, 0.0)],
        ],
        'S' => &[&[
            (1.0, 0.8),
            (0.8, 1.0),
            (0.2, 1.0),
            (0.0, 0.84),
            (0.0, 0.66),
            (0.2, 0.53),
            (0.8, 0.47),
            (1.0, 0.34),
            (1.0, 0.16),
            (0.8, 0.0),
            (0.2, 0.0),
            (0.0, 0.2),
        ]],
        'T' => &[&[(0.5, 0.0), (0.5, 1.0)], &[(0.0, 1.0), (1.0, 1.0)]],
        'U' => &[&[
            (0.0, 1.0),
            (0.0, 0.2),
            (0.2, 0.0),
            (0.8, 0.0),
            (1.0, 0.2),
            (1.0, 1.0),
        ]],
        'X' => &[&[(0.0, 0.0), (1.0, 1.0)], &[(0.0, 1.0), (1.0, 0.0)]],
        'Y' => &[
            &[(0.0, 1.0), (0.5, 0.45), (1.0, 1.0)],
            &[(0.5, 0.45), (0.5, 0.0)],
        ],
        '1' => &[&[(0.2, 0.8), (0.5, 1.0), (0.5, 0.0)]],
        '4' => &[&[(0.75, 0.0), (0.75, 1.0), (0.0, 0.3), (1.0, 0.3)]],
        _ => &[],
    }
}

/// Segment of a stroke, `w` wide, as a quad with ends that cover the joints.
fn stroke(a: Vec2, b: Vec2, w: f32) -> Vec<Vec2> {
    let d = (b - a).normalize_or(Vec2::Y) * (w * 0.5);
    let n = d.perp();
    let (a, b) = (a - d * 0.7, b + d * 0.7);
    vec![a - n, b - n, b + n, a + n]
}

/// Convex pieces of a word `width` meters wide and `height` tall.
pub fn word(text: &str, width: f32, height: f32) -> Vec<Vec<Vec2>> {
    let n = text.len() as f32;
    let gap = 0.34;
    let w = width / (n + (n - 1.0) * gap);
    let pen = w * 0.24;
    // Strokes thicken along the road like the letters do.
    let stretch = height / (w * 1.45);
    let mut out = Vec::new();
    for (i, c) in text.chars().enumerate() {
        let x0 = -width / 2.0 + i as f32 * w * (1.0 + gap);
        let at = |p: (f32, f32)| {
            v(
                x0 + pen / 2.0 + p.0 * (w - pen),
                pen / 2.0 + p.1 * (w * 1.45 - pen),
            )
        };
        for line in letter(c) {
            for s in line.windows(2) {
                let q = stroke(at(s[0]), at(s[1]), pen);
                out.push(q.into_iter().map(|p| v(p.x, p.y * stretch)).collect());
            }
        }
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
