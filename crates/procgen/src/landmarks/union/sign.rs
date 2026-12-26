//! "UNION STATION" over "TRAVEL by TRAIN": enameled channel letters with neon
//! tubes, on a steel truss.

use glam::{Vec2, Vec3};

use super::Work;
use super::masonry::{curve, edge, flat, flat_holed, solid};
use crate::kit::{Frame, inset};

/// Outline of a letter with a height of 1, its hole, and its width.
fn glyph(c: char) -> (Vec<Vec2>, Vec<Vec2>, f32) {
    let v = |p: &[(f32, f32)]| -> Vec<Vec2> { p.iter().map(|&p| Vec2::from(p)).collect() };
    let (outer, hole, w) = match c {
        'U' => (
            v(&[
                (0.0, 1.0),
                (0.0, 0.12),
                (0.12, 0.0),
                (0.6, 0.0),
                (0.72, 0.12),
                (0.72, 1.0),
                (0.5, 1.0),
                (0.5, 0.22),
                (0.47, 0.19),
                (0.25, 0.19),
                (0.22, 0.22),
                (0.22, 1.0),
            ]),
            vec![],
            0.72,
        ),
        'N' => (
            v(&[
                (0.0, 0.0),
                (0.21, 0.0),
                (0.21, 0.56),
                (0.53, 0.0),
                (0.74, 0.0),
                (0.74, 1.0),
                (0.53, 1.0),
                (0.53, 0.44),
                (0.21, 1.0),
                (0.0, 1.0),
            ]),
            vec![],
            0.74,
        ),
        'I' => (
            v(&[(0.0, 0.0), (0.23, 0.0), (0.23, 1.0), (0.0, 1.0)]),
            vec![],
            0.23,
        ),
        'O' => (
            v(&[
                (0.13, 0.0),
                (0.61, 0.0),
                (0.74, 0.13),
                (0.74, 0.87),
                (0.61, 1.0),
                (0.13, 1.0),
                (0.0, 0.87),
                (0.0, 0.13),
            ]),
            v(&[
                (0.25, 0.2),
                (0.49, 0.2),
                (0.53, 0.24),
                (0.53, 0.76),
                (0.49, 0.8),
                (0.25, 0.8),
                (0.21, 0.76),
                (0.21, 0.24),
            ]),
            0.74,
        ),
        'S' => (
            v(&[
                (0.0, 0.0),
                (0.56, 0.0),
                (0.68, 0.12),
                (0.68, 0.47),
                (0.56, 0.59),
                (0.24, 0.59),
                (0.21, 0.62),
                (0.21, 0.77),
                (0.24, 0.8),
                (0.44, 0.8),
                (0.47, 0.77),
                (0.47, 0.7),
                (0.68, 0.7),
                (0.68, 0.88),
                (0.56, 1.0),
                (0.12, 1.0),
                (0.0, 0.88),
                (0.0, 0.51),
                (0.12, 0.39),
                (0.44, 0.39),
                (0.47, 0.36),
                (0.47, 0.23),
                (0.44, 0.2),
                (0.0, 0.2),
            ]),
            vec![],
            0.68,
        ),
        'T' => (
            v(&[
                (0.27, 0.0),
                (0.48, 0.0),
                (0.48, 0.8),
                (0.75, 0.8),
                (0.75, 1.0),
                (0.0, 1.0),
                (0.0, 0.8),
                (0.27, 0.8),
            ]),
            vec![],
            0.75,
        ),
        'A' => (
            v(&[
                (0.0, 0.0),
                (0.22, 0.0),
                (0.27, 0.18),
                (0.57, 0.18),
                (0.62, 0.0),
                (0.84, 0.0),
                (0.55, 1.0),
                (0.29, 1.0),
            ]),
            v(&[(0.32, 0.36), (0.52, 0.36), (0.44, 0.72), (0.4, 0.72)]),
            0.84,
        ),
        'R' => (
            v(&[
                (0.0, 0.0),
                (0.21, 0.0),
                (0.21, 0.35),
                (0.33, 0.35),
                (0.5, 0.0),
                (0.74, 0.0),
                (0.55, 0.39),
                (0.72, 0.52),
                (0.72, 0.88),
                (0.6, 1.0),
                (0.0, 1.0),
            ]),
            v(&[
                (0.21, 0.54),
                (0.47, 0.54),
                (0.51, 0.58),
                (0.51, 0.77),
                (0.47, 0.81),
                (0.21, 0.81),
            ]),
            0.74,
        ),
        'V' => (
            v(&[
                (0.3, 0.0),
                (0.54, 0.0),
                (0.84, 1.0),
                (0.62, 1.0),
                (0.42, 0.3),
                (0.22, 1.0),
                (0.0, 1.0),
            ]),
            vec![],
            0.84,
        ),
        'E' => (
            v(&[
                (0.0, 0.0),
                (0.64, 0.0),
                (0.64, 0.19),
                (0.21, 0.19),
                (0.21, 0.41),
                (0.56, 0.41),
                (0.56, 0.59),
                (0.21, 0.59),
                (0.21, 0.81),
                (0.64, 0.81),
                (0.64, 1.0),
                (0.0, 1.0),
            ]),
            vec![],
            0.64,
        ),
        'L' => (
            v(&[
                (0.0, 0.0),
                (0.62, 0.0),
                (0.62, 0.2),
                (0.21, 0.2),
                (0.21, 1.0),
                (0.0, 1.0),
            ]),
            vec![],
            0.62,
        ),
        _ => (vec![], vec![], 0.4),
    };
    (outer, hole, w)
}

/// One letter `h` high, centered on the frame's origin.
fn letter(w: &mut Work, f: &Frame, h: f32, wide: f32, c: char) {
    const DEPTH: f32 = 0.3;
    let (outer, hole, width) = glyph(c);
    let place = |p: &Vec2| Vec2::new((p.x - width / 2.0) * h * wide, (p.y - 0.5) * h);
    let outer: Vec<Vec2> = outer.iter().map(place).collect();
    let hole: Vec<Vec2> = hole.iter().map(place).collect();
    let face = w.k.letter;
    // The sides stay dark at night, which parts the letters.
    let side = w.iron(0xc4603c);
    let holes = if hole.is_empty() {
        vec![]
    } else {
        vec![hole.clone()]
    };
    if !w.near() {
        flat_holed(&mut w.b, face, f, &outer, &holes, DEPTH);
        if w.middle() {
            edge(&mut w.b, side, f, &outer, [0.0, DEPTH]);
        }
        let back: Vec<Vec2> = outer.iter().rev().map(|p| Vec2::new(-p.x, p.y)).collect();
        let dull = w.iron(0x4a4038);
        flat(&mut w.b, dull, &f.flipped(), &back, 0.0);
    } else {
        // An open pan: the rim stands in front of the face.
        let rim = 0.022;
        flat_holed(&mut w.b, face, f, &outer, &holes, 0.05);
        edge(&mut w.b, side, f, &outer, [0.0, DEPTH]);
        let lip = inset(&outer, rim);
        super::masonry::reveal(&mut w.b, face, f, &lip, [0.05, DEPTH]);
        ring(w, f, &outer, &lip, DEPTH);
        let back: Vec<Vec2> = outer.iter().rev().map(|p| Vec2::new(-p.x, p.y)).collect();
        let dull = w.iron(0x6a5a4c);
        flat(&mut w.b, dull, &f.flipped(), &back, 0.0);
        if !hole.is_empty() {
            let lip = inset(&hole, -rim);
            super::masonry::reveal(&mut w.b, face, f, &hole, [0.0, DEPTH]);
            edge(&mut w.b, face, f, &lip, [0.05, DEPTH]);
            ring(w, f, &lip, &hole, DEPTH);
        }
    }
    if w.far() {
        return;
    }
    let glow = w.k.tube;
    let (r, sides) = if w.near() { (0.026, 5) } else { (0.03, 3) };
    let mut tube = |ring: Vec<Vec2>| {
        let mut path: Vec<Vec3> = ring.iter().map(|p| f.at(p.x, p.y, 0.17)).collect();
        path.push(path[0]);
        w.b.pipe(glow, &path, r, sides);
    };
    tube(inset(&outer, h * 0.055));
    if !hole.is_empty() {
        tube(inset(&hole, -h * 0.055));
    }
}

/// Front of a rim between two rings with matching corners.
fn ring(w: &mut Work, f: &Frame, outer: &[Vec2], inner: &[Vec2], d: f32) {
    let n = outer.len();
    for i in 0..n {
        let k = (i + 1) % n;
        let q = [outer[i], outer[k], inner[k], inner[i]].map(|p| f.at(p.x, p.y, d));
        w.b.quad(w.k.letter, q);
    }
}

/// Height of the arc's center, and the radius of the letters' middles.
const CENTER: f32 = 10.4;
const RADIUS: f32 = 17.5;

/// Draws the sign on a frame whose `v` is height above the plaza, centered on
/// the building's axis, with `d` at the frieze.
pub fn build(w: &mut Work, f: &Frame) {
    const BACK: f32 = -0.8;
    /// Baseline of "TRAVEL by TRAIN".
    const LOW: f32 = 22.45;
    for (c, u) in "UNIONSTATION".chars().zip([
        -9.2, -7.65, -6.05, -4.7, -2.8, -0.1, 1.6, 3.15, 4.95, 6.2, 7.6, 9.25f32,
    ]) {
        let a = (u / RADIUS).asin();
        let (sin, cos) = a.sin_cos();
        let g = Frame {
            o: f.at(sin * RADIUS, CENTER + cos * RADIUS, BACK),
            r: f.r * cos - f.up * sin,
            up: f.up * cos + f.r * sin,
            n: f.n,
        };
        letter(w, &g, 1.78, 0.98, c);
    }
    let low = f.moved(0.0, LOW, 0.62);
    let travel = "TRAVEL"
        .chars()
        .zip([-8.3, -6.85, -5.4, -4.05, -2.6, -1.3f32]);
    let train = "TRAIN".chars().zip([3.55, 4.95, 6.3, 7.35, 8.55f32]);
    for (c, u) in travel.chain(train) {
        letter(w, &low.moved(u, 0.0, 0.0), 1.2, 1.08, c);
    }
    script(w, &f.moved(0.0, LOW - 22.05, 0.0));
    if !w.far() {
        truss(w, f, BACK - 0.12);
    }
}

/// The word "by", written across the clock's lower right.
fn script(w: &mut Work, f: &Frame) {
    const D: f32 = 0.95;
    let b = [
        (0.86, 21.72),
        (1.18, 21.92),
        (1.55, 22.34),
        (1.68, 22.66),
        (1.55, 22.68),
        (1.36, 22.3),
        (1.22, 21.82),
        (1.28, 21.56),
        (1.52, 21.56),
        (1.68, 21.8),
        (1.56, 22.02),
        (1.42, 21.9),
        (1.66, 21.84),
    ];
    let y = [
        (1.76, 22.16),
        (1.72, 21.84),
        (1.84, 21.66),
        (2.08, 21.8),
        (2.3, 22.2),
        (2.16, 21.7),
        (1.98, 21.24),
        (1.84, 21.16),
        (1.86, 21.34),
        (2.14, 21.6),
        (2.4, 21.86),
    ];
    let steps = if w.near() { 6 } else { 3 };
    for path in [&b[..], &y[..]] {
        let points: Vec<Vec2> = path.iter().map(|&p| Vec2::from(p)).collect();
        let line = curve(&points, steps);
        for p in line.windows(2) {
            let d = (p[1] - p[0]).normalize_or(Vec2::X);
            let n = d.perp() * 0.085;
            let (a, z) = (p[0] - d * 0.02, p[1] + d * 0.02);
            solid(
                &mut w.b,
                w.k.letter,
                f,
                &[a - n, z - n, z + n, a + n],
                [D - 0.12, D],
            );
        }
        if !w.far() {
            let tube: Vec<Vec3> = line.iter().map(|p| f.at(p.x, p.y, D + 0.05)).collect();
            let (r, sides) = if w.near() { (0.04, 5) } else { (0.03, 3) };
            w.b.pipe(w.k.tube, &tube, r, sides);
        }
    }
}

fn truss(w: &mut Work, f: &Frame, d: f32) {
    let steel = w.iron(0x23211f);
    let on = |u: f32, r: f32| {
        let a = u / RADIUS;
        f.at(a.sin() * r, CENTER + a.cos() * r, d)
    };
    let (low, high) = (RADIUS - 0.72, RADIUS + 0.62);
    let sides = if w.near() { 6 } else { 3 };
    for r in [low, high] {
        let arc: Vec<Vec3> = (0..=28)
            .map(|i| on(-10.2 + i as f32 * 20.4 / 28.0, r))
            .collect();
        w.b.pipe(steel, &arc, 0.04, sides);
    }
    for i in 0..28 {
        let u = -10.2 + i as f32 * 20.4 / 28.0;
        let (a, z) = if i % 2 == 0 { (low, high) } else { (high, low) };
        w.b.tube(
            steel,
            on(u, a),
            on(u + 20.4 / 28.0, z),
            0.018,
            0.018,
            4,
            false,
        );
    }
    let post = |u: f32| {
        let a = (u / high).asin();
        (f.at(u, 22.3, d), f.at(u, CENTER + a.cos() * high, d))
    };
    for u in [-8.75, -5.5, -2.45, 2.45, 5.5, 8.75] {
        let (foot, top) = post(u);
        w.b.tube(steel, foot, top, 0.055, 0.055, sides, false);
        // Braces run back to the roof.
        w.b.tube(
            steel,
            f.at(u, 23.2, d - 2.2),
            top - f.up * 1.2,
            0.03,
            0.03,
            4,
            false,
        );
        w.b.tube(
            steel,
            f.at(u, 23.2, d - 2.2),
            f.at(u, 24.4, d),
            0.03,
            0.03,
            4,
            false,
        );
    }
    for s in [-1.0f32, 1.0] {
        for (z, a, e) in [(24.45, 2.45, 9.3), (25.8, 2.45, 9.0), (22.2, 0.0, 9.0)] {
            w.b.tube(
                steel,
                f.at(a * s, z, d),
                f.at(e * s, z, d),
                0.045,
                0.045,
                sides,
                false,
            );
        }
        for ((u0, z0), (u1, z1)) in [
            ((2.45, 24.45), (5.5, 26.7)),
            ((2.45, 26.8), (5.5, 24.45)),
            ((5.5, 24.45), (8.75, 25.6)),
            ((5.5, 26.3), (8.75, 24.45)),
            ((2.45, 24.45), (5.5, 22.4)),
            ((8.75, 24.45), (5.5, 22.4)),
        ] {
            w.b.tube(
                steel,
                f.at(u0 * s, z0, d),
                f.at(u1 * s, z1, d),
                0.03,
                0.03,
                4,
                false,
            );
        }
        // Catwalk behind the letters.
        w.b.bar(
            steel,
            f,
            (2.6 * s).min(8.6 * s),
            (2.6 * s).max(8.6 * s),
            23.78,
            23.83,
            d - 0.75,
            d - 0.1,
            0,
        );
    }
}
