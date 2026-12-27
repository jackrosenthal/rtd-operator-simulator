//! Canopies of a single station each: Colfax on the R Line, Wadsworth, and
//! Englewood.  Frames lie at the middle, and face the track.

use std::f32::consts::PI;

use glam::Vec3;
use rtd_render::Surface;

use crate::kit::{Builder, Color, Frame, Skin, WHITE, rgb};
use crate::palette::{Align, Font, Lamp, Logo, Palette, Text};

const PALE: Color = rgb(0xe9ebe9);

/// Colfax: two arched tubes on leaning legs, which carry a walk of steel with a
/// glass canopy in the middle.
pub(super) fn truss(b: &mut Builder, p: &Palette, f: &Frame, half: f32, fine: bool) {
    /// Meters from the middle to the feet of the legs.
    const LEGS: f32 = 24.6;
    const BAY: f32 = 2.2;
    const GLASS: f32 = 11.0;
    let white = p.painted(PALE);
    let sides = if fine { 12 } else { 5 };
    let past = |u: f32| (u.abs() - LEGS).max(0.0);
    let chord = |u: f32, side: f32| {
        let k = (u.abs() / LEGS).min(1.0);
        let v = 8.3 - 3.1 * k * k - 0.2 * past(u);
        f.at(u, v, side * (0.95 + 0.1 * past(u)))
    };
    let walk = |u: f32, d: f32| {
        let c = (PI * (u / 52.0).clamp(-0.5, 0.5)).cos();
        f.at(u, 2.8 + 1.15 * c * c, d)
    };
    let line = |from: f32, to: f32, step: f32| {
        let n = ((to - from) / step).round().max(1.0);
        (0..=n as i32).map(move |i| from + (to - from) * i as f32 / n)
    };
    for side in [-1.0f32, 1.0] {
        let step = if fine { BAY } else { 5.5 };
        let path: Vec<Vec3> = line(-half, half, step).map(|u| chord(u, side)).collect();
        b.pipe(white, &path, 0.3, sides);
        for [end, next] in [[0, 1], [path.len() - 1, path.len() - 2]] {
            let out = (path[end] - path[next]).normalize_or(f.r);
            b.disc(white, path[end], out, 0.3, sides);
        }
        let rail: Vec<Vec3> = line(-half, half, step)
            .map(|u| walk(u, side * 0.95))
            .collect();
        b.pipe(white, &rail, 0.08, 4);
        for end in [-1.0f32, 1.0] {
            let foot = f.at(end * LEGS, 0.0, side * 1.5);
            for u in [LEGS - 2.4, LEGS + 3.0] {
                b.tube(white, foot, chord(end * u, side), 0.26, 0.26, sides, false);
            }
            let stone = Surface::ConcreteWall;
            b.tube(stone, foot, foot + f.up * 0.3, 0.45, 0.4, sides, true);
        }
        if fine {
            for u in line(-LEGS + BAY, LEGS - BAY, BAY) {
                for lean in [-0.45, 0.45] {
                    let hanger = [walk(u, side * 0.95), chord(u + lean * BAY, side)];
                    b.pipe(white, &hanger, 0.045, 4);
                }
            }
        }
    }
    if fine {
        for (i, u) in line(-half, half, BAY).enumerate() {
            b.pipe(white, &[walk(u, -0.95), walk(u, 0.95)], 0.06, 4);
            b.pipe(white, &[chord(u, -1.0), chord(u, 1.0)], 0.08, 5);
            let next = (u + BAY).min(half);
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            b.pipe(white, &[chord(u, side), chord(next, -side)], 0.05, 4);
        }
    }
    let wide = |u: f32| 0.95 + 1.65 * (1.0 - (u / GLASS).powi(2));
    let ribs: Vec<f32> = line(-GLASS, GLASS, if fine { BAY / 2.0 } else { BAY * 2.0 }).collect();
    for w in ribs.windows(2) {
        let [u0, u1] = [w[0], w[1]];
        let q = [(u0, -1.0), (u1, -1.0), (u1, 1.0), (u0, 1.0)];
        let q = q.map(|(u, side)| walk(u, side * wide(u)) + f.up * 0.12);
        b.quad(p.frosted, q);
        if fine {
            b.pipe(white, &[q[0] - f.up * 0.05, q[3] - f.up * 0.05], 0.03, 4);
        }
    }
    for u in line(-LEGS, LEGS, 8.2) {
        let lamp = walk(u, 0.0) - f.up * 0.12;
        b.disc(p.lamp(Lamp::Ceiling), lamp, -f.up, 0.14, sides);
    }
}

/// Wadsworth: glass folded into triangles between two rows of posts, which
/// climbs over the elevator towers at both ends.
pub(super) fn folded(b: &mut Builder, p: &Palette, f: &Frame, half: [f32; 2], fine: bool) {
    /// Corners from an end toward the middle: meters from the end, and height.
    const END: [[f32; 2]; 7] = [
        [0.0, 7.8],
        [1.8, 8.2],
        [5.2, 8.6],
        [9.0, 7.3],
        [11.1, 6.4],
        [13.6, 6.8],
        [17.0, 4.4],
    ];
    const LOW: f32 = 4.2;
    const HIGH: f32 = 5.6;
    /// Along the platform between corners in the middle.
    const STEP: f32 = 2.9;
    let [half, wide] = half;
    let white = p.painted(PALE);
    let steel = Skin::new(p.steel, rgb(0xc4c8ca));
    // Corners go back and forth between the edges.  Turned by half a circle, the
    // canopy looks the same, which takes an odd number of steps.
    let reach = half - END[END.len() - 1][0];
    let steps = 2 * (reach / STEP - 0.5).round().max(0.0) as i32 + 1;
    let middle = (1..steps).map(|i| {
        let v = if i / 2 % 2 == 0 { LOW } else { HIGH };
        (reach - 2.0 * reach * i as f32 / steps as f32, v)
    });
    let corners: Vec<(f32, f32, f32)> = (END.iter().map(|c| (half - c[0], c[1])))
        .chain(middle)
        .chain(END.iter().rev().map(|c| (c[0] - half, c[1])))
        .enumerate()
        .map(|(i, (u, v))| (u, v, if i % 2 == 0 { 1.0 } else { -1.0 }))
        .collect();
    let at = |c: &(f32, f32, f32)| f.at(c.0, c.1, c.2 * wide);
    for (i, w) in corners.windows(3).enumerate() {
        let t = [at(&w[0]), at(&w[1]), at(&w[2])];
        b.tri(p.frosted, t);
        let r = if fine { 0.08 } else { 0.1 };
        b.pipe(white, &[t[0], t[1]], r, 4);
        b.pipe(white, &[t[0], t[2]], r, 4);
        if i + 3 == corners.len() {
            b.pipe(white, &[t[1], t[2]], r, 4);
        }
        if fine {
            for k in [0.25f32, 0.5, 0.75] {
                b.pipe(white, &[t[0].lerp(t[1], k), t[2].lerp(t[1], k)], 0.035, 4);
            }
        }
    }
    let sides = if fine { 10 } else { 4 };
    let last = corners.len() - 1;
    for (i, &(u, v, side)) in corners.iter().enumerate() {
        let d = side * (wide - 0.55);
        // Posts stand in pairs, on both sides of a tower.
        let pair: &[f32] = match i {
            0 => &[-0.3],
            2 => &[2.9, -1.3],
            _ if i == last => &[0.3],
            _ if i + 2 == last => &[1.3, -2.9],
            _ => &[-0.55, 0.55],
        };
        for off in pair {
            let (foot, head) = (f.at(u + off, 0.0, d), f.at(u + off, v + 1.0, d));
            b.tube(steel, foot, head, 0.13, 0.13, sides, true);
        }
        if i % 2 == 0 {
            let u = u + pair[0];
            let arm = f.at(u, 3.1, d - side * 0.45);
            b.pipe(steel, &[f.at(u, 3.15, d), arm + f.up * 0.05], 0.04, 4);
            b.disc(p.lamp(Lamp::Ceiling), arm, -f.up, 0.14, sides);
        }
    }
}

/// Englewood: the city's name on a board along the ridge, and red signs which
/// follow the slopes of the roof at both ends.
pub(super) fn englewood(b: &mut Builder, p: &Palette, f: &Frame, half: f32, eave: f32, fine: bool) {
    let green = p.painted(rgb(0x24553f));
    let red = p.painted(rgb(0xc4283a));
    let cream = rgb(0xe6e1d2);
    let sides = if fine { 24 } else { 8 };
    let (low, top) = (eave + 0.45, eave + 1.4);
    b.bar(green, f, -3.1, 3.1, low, top, -0.35, 0.35, 0);
    let c = |d: f32| f.at(0.0, top - 0.1, d);
    b.tube(green, c(-0.36), c(0.36), 0.95, 0.95, sides, true);
    for g in [*f, f.flipped()] {
        let face = c(0.0) + g.n * 0.37 + f.up * 0.25;
        b.disc(p.painted(WHITE), face, g.n, 0.42, sides);
        b.disc(green, face + g.n * 0.01, g.n, 0.35, sides);
        let t = Text::new(Font::Sans, 0.42, WHITE).align(Align::Center);
        let name = g.moved(0.0, eave + 0.72, 0.36);
        p.label_within(b, &name, "ENGLEWOOD", &t, 3.4);
    }
    for e in [1.0f32, -1.0] {
        let g = Frame {
            o: f.at(e * (half - 1.9), eave + 0.6, 0.0),
            r: -f.n * e,
            up: f.up,
            n: f.r * e,
        };
        for (side, text) in [(-1.0f32, "ENGLEWOOD"), (1.0, "STATION")] {
            let (sin, cos) = (-side * 0.5f32).sin_cos();
            let h = Frame {
                o: g.at(side * 0.78, 0.0, 0.0),
                r: g.r * cos + g.up * sin,
                up: g.up * cos - g.r * sin,
                n: g.n,
            };
            b.bar(red, &h, -0.9, 0.9, 0.0, 0.42, -0.05, 0.05, 0);
            let h = h.moved(0.0, 0.0, 0.052);
            let (u0, u1) = if side < 0.0 {
                (-0.5, 0.86)
            } else {
                (-0.86, 0.5)
            };
            b.rect(p.painted(cream), &h, u0, u1, 0.04, 0.38, 0.0);
            let t = Text::new(Font::Narrow, 0.24, rgb(0xc4283a)).track(0.1);
            p.label_within(b, &h.moved(-side * 0.18, 0.09, 0.003), text, &t, 1.26);
            p.logo(b, &h.moved(side * 0.7, 0.21, 0.003), Logo::OlderWhite, 0.17);
        }
    }
}
