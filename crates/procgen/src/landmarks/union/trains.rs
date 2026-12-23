//! Roof of the train hall: white fabric over steel arches, stepped at both
//! ends, with an oval opening over the middle tracks.  Shape and heights come
//! from the lidar survey of 2020.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Vec2, Vec3};
use rtd_render::kelvin;

use super::Work;
use super::masonry::sheet;
use crate::kit::{Frame, skip};

/// Middle of the hall, and half its width.
const MIDDLE: f32 = -58.8;
const HALF: f32 = 29.1;
/// Height of the fabric's edge.
const EAVE: f32 = 6.0;
/// The opening's middle and half length along the tracks, and half width.
const HOLE: [f32; 3] = [6.0, 51.5, 19.7];
/// Ends of the sheet with the opening.
const SHEET: [f32; 2] = [-55.4, 66.5];
/// Sheets past each end, from `u` to `u`, and their crowns' heights.
const STEPS: [[f32; 4]; 7] = [
    [-80.0, -73.0, 12.8, 11.4],
    [-73.6, -68.6, 14.4, 13.3],
    [-69.2, -64.0, 16.0, 14.7],
    [-64.6, -59.4, 17.5, 15.9],
    [-60.0, -54.8, 18.9, 17.6],
    [65.9, 71.5, 15.9, 17.5],
    [70.9, 80.0, 14.4, 17.5],
];
/// Where the crown of the sheet with the opening is, or would be.
const CROWN: [[f32; 2]; 15] = [
    [-55.4, 20.4],
    [-50.0, 19.2],
    [-45.5, 17.6],
    [-42.0, 16.2],
    [-36.0, 14.3],
    [-30.0, 12.6],
    [-24.0, 11.1],
    [-12.0, 9.2],
    [0.0, 8.0],
    [18.0, 7.7],
    [30.0, 8.4],
    [42.0, 10.4],
    [48.0, 11.6],
    [57.5, 16.0],
    [66.5, 19.2],
];

fn crown(u: f32) -> f32 {
    let i = CROWN
        .partition_point(|c| c[0] < u)
        .clamp(1, CROWN.len() - 1);
    let ([a, y], [b, z]) = (CROWN[i - 1], CROWN[i]);
    y + (z - y) * ((u - a) / (b - a)).clamp(0.0, 1.0)
}

/// Height of an arch `top` high, `y` meters from the middle.
fn arch(top: f32, y: f32) -> f32 {
    let t = (y.abs() / HALF).min(1.0);
    EAVE + (top - EAVE) * (1.0 - t.powf(2.2)).powf(1.1)
}

/// Half the opening's width.
fn hole(u: f32) -> f32 {
    let x = ((u - HOLE[0]) / HOLE[1]).abs().min(1.0);
    HOLE[2] * (1.0 - x.powf(3.3)).powf(1.0 / 3.3)
}

/// Fabric between two arches, given `u`, the crown, and half the opening's
/// width along the way.
fn fabric(w: &mut Work, f: &Frame, [n, m]: [usize; 2], along: impl Fn(f32) -> [f32; 3]) {
    let cloth = w.k.fabric;
    for s in [-1.0f32, 1.0] {
        let at = |x: f32, y: f32| {
            let [u, top, inner] = along(x / n as f32);
            // Finer toward the edge, where the arch is steep.
            let (sin, cos) = (y / m as f32 * FRAC_PI_2).sin_cos();
            let y = inner + (HALF - inner) * if s > 0.0 { cos } else { sin };
            f.at(u, arch(top, y), MIDDLE + s * y)
        };
        sheet(&mut w.b, cloth, [n, m], at, |_, _| 1.0, Vec2::new);
    }
}

/// Steel arch below the fabric, from the ground to the opening or across.
fn truss(w: &mut Work, f: &Frame, u: f32, top: f32, inner: f32) {
    let steel = w.iron(0xeceeec);
    let sides = if w.fine() { 10 } else { 6 };
    let place = |y: f32, z: f32| f.at(u, z, MIDDLE + y);
    let end = HALF - 1.6;
    let spans: &[[f32; 2]] = if inner > 0.0 {
        &[[-end, -inner], [end, inner]]
    } else {
        &[[-end, end]]
    };
    for &[a, z] in spans {
        let n = (((z - a).abs() / 1.7) as usize).max(2) / 2 * 2;
        let deep = if inner > 0.0 { 0.9 } else { 1.5 };
        let at = |i: usize| {
            let t = i as f32 / n as f32;
            let y = a + (z - a) * t;
            let bend = (t * PI).sin().max(0.0).sqrt();
            let up = arch(top, y) - 0.22;
            [place(y, up), place(y, up - 0.1 - deep * bend)]
        };
        let pairs: Vec<_> = (0..=n).map(at).collect();
        let chord = |k: usize| -> Vec<Vec3> { pairs.iter().map(|p| p[k]).collect() };
        w.b.pipe(steel, &chord(0), 0.16, sides);
        if !w.near() {
            continue;
        }
        w.b.pipe(steel, &chord(1), 0.13, sides);
        for i in 0..n {
            let k = i % 2;
            w.b.tube(
                steel,
                pairs[i][1 - k],
                pairs[i + 1][k],
                0.06,
                0.06,
                5,
                false,
            );
        }
    }
    for s in [-1.0f32, 1.0] {
        let foot = w.level(place(s * (HALF - 0.7), 0.0)).max(-0.6);
        // The arch comes down to the platform as a bowed leg beside a post.
        let bow: Vec<Vec3> = (0..=8)
            .map(|i| {
                let t = i as f32 / 8.0;
                let y = HALF - 0.7 + 0.75 * (t * PI * 0.8).sin() - 2.3 * t * t;
                place(s * y, foot + (arch(top, HALF - 2.2) - 0.4 - foot) * t)
            })
            .collect();
        w.b.pipe(steel, &bow, 0.27, sides);
        let y = s * (HALF - 3.0);
        let head = arch(top, y) - 0.5;
        w.b.tube(
            steel,
            place(y, foot),
            place(y, head),
            0.24,
            0.24,
            sides,
            false,
        );
        if w.near() {
            let collar = w.iron(0x9a9d9e);
            for y in [y, s * (HALF - 0.7)] {
                let r = 0.31;
                w.b.tube(
                    collar,
                    place(y, foot),
                    place(y, foot + 0.62),
                    r,
                    r,
                    14,
                    true,
                );
            }
        }
    }
}

pub fn build(w: &mut Work, f: &Frame) {
    let k = if w.fine() {
        [40, 14]
    } else if w.near() {
        [28, 10]
    } else if w.middle() {
        [16, 6]
    } else {
        [10, 4]
    };
    for [a, z, y0, y1] in STEPS {
        let n = if w.near() { 3 } else { 1 };
        fabric(w, f, [n, k[1]], |t| {
            [a + (z - a) * t, y0 + (y1 - y0) * t, 0.0]
        });
    }
    let (a, z) = (HOLE[0] - HOLE[1], HOLE[0] + HOLE[1]);
    for [a, z] in [[SHEET[0], a], [z, SHEET[1]]] {
        fabric(w, f, [k[0] / 8 + 1, k[1]], |t| {
            let u = a + (z - a) * t;
            [u, crown(u), 0.0]
        });
    }
    fabric(w, f, k, |t| {
        let u = HOLE[0] + HOLE[1] * ((t - 0.5) * PI).sin();
        [u, crown(u), hole(u)]
    });
    if w.far() {
        return;
    }

    let steel = w.iron(0xeceeec);
    let around = if w.near() { 72 } else { 32 };
    let rim: Vec<Vec3> = (0..=around)
        .map(|i| {
            let (y, x) = (TAU * i as f32 / around as f32).sin_cos();
            let k = (x.abs().powf(3.3) + y.abs().powf(3.3)).powf(-1.0 / 3.3);
            let (u, y) = (HOLE[0] + HOLE[1] * x * k, HOLE[2] * y * k);
            f.at(u, arch(crown(u), y), MIDDLE + y)
        })
        .collect();
    w.b.pipe(steel, &rim, 0.24, if w.near() { 10 } else { 5 });
    for [a, z, y0, y1] in STEPS {
        // The outer edge of each step is the higher.
        let (u, top) = if a < 0.0 { (a, y0) } else { (z, y1) };
        truss(w, f, u, top, 0.0);
    }
    for i in 0..=13 {
        let u = SHEET[0] + (SHEET[1] - SHEET[0]) * i as f32 / 13.0;
        truss(w, f, u, crown(u), hole(u));
    }

    for s in [-1.0f32, 1.0] {
        let d = MIDDLE + s * HALF;
        let line = |z: f32, y: f32| [f.at(-79.0, z, d - s * y), f.at(79.0, z, d - s * y)];
        w.b.pipe(steel, &line(EAVE - 0.18, 0.05), 0.17, 6);
        let beam = d - s * 3.4;
        w.b.bar(
            steel,
            f,
            -80.0,
            80.0,
            3.75,
            4.75,
            beam - 0.32,
            beam + 0.32,
            0,
        );
        if w.near() {
            // Grating to walk along the gutter.
            let g = w.iron(0xa9adae);
            let (a, z) = (
                (d + s * 0.1).min(d + s * 0.7),
                (d + s * 0.1).max(d + s * 0.7),
            );
            w.b.bar(
                g,
                f,
                -79.0,
                79.0,
                EAVE - 0.12,
                EAVE - 0.06,
                a,
                z,
                skip::ENDS,
            );
            for i in 0..=52 {
                let u = -78.0 + 3.0 * i as f32;
                let o = f.at(u, EAVE - 0.06, d + s * 0.68);
                w.b.tube(g, o, o + Vec3::Z * 0.55, 0.012, 0.012, 4, false);
            }
        }
        for i in 0..9 {
            let u = -72.0 + 18.0 * i as f32;
            let at = f.at(u, 4.9, beam);
            w.spot(
                at,
                at + Vec3::Z * 14.0 - f.n * s * 9.0,
                kelvin(4200.0),
                3200.0,
                1.3,
            );
        }
    }
}
