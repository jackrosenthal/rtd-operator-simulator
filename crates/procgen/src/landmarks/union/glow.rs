//! Floodlights on the stone, and December's strings of lights in the trees.

use std::f32::consts::TAU;

use glam::Vec3;
use rtd_render::srgb;

use super::center::{ARCHES, OUT, OUTER, PIER};
use super::sides::{FACE, SIDE, SIDE_WINDOWS, WINDOW};
use super::{FRONT, Work};
use crate::kit::{Frame, Rng, skip};
use crate::stations::plaza::STREET_TREES;

/// Where floodlights stand, on the canopy.
const DECK: f32 = 6.6;

pub fn build(w: &mut Work, f: &Frame) {
    if w.december() {
        for (i, [u, d, h]) in STREET_TREES.into_iter().enumerate() {
            strings(w, f, [u, d], h, i as u64);
        }
    }
    let (red, green) = (srgb(0xff1408), srgb(0x08e060));
    let white = srgb(0xd6ccff);
    let (arch, center, pier, side, flank) = if w.december() {
        (green, red, green, green, red)
    } else {
        (white, white, white, white, white)
    };
    let power = if w.december() { 100000.0 } else { 9000.0 };
    // Wide lamps fill in the color between the beams of an arch.
    if w.december() {
        for u in ARCHES {
            let color = if u == 0.0 { center } else { arch };
            let from = f.at(u, DECK + 0.12, FRONT + 1.5);
            w.spot(from, f.at(u, DECK + 2.4, FRONT), color, 7500.0, 1.05);
        }
    }
    // Each lamp of an arch shines across, since shadows flicker on stone which
    // lies nearly along a beam.
    for u in ARCHES {
        for s in [-1.0f32, 1.0] {
            let color = if u == 0.0 { center } else { arch };
            let to = [u + s * 2.25, 13.5, FRONT - 0.35];
            flood(
                w,
                f,
                [u - s * 0.9, FRONT + 1.0],
                to,
                color,
                [power * 0.2, 0.35],
            );
        }
    }
    let middle = (PIER[0] + PIER[1]) / 2.0;
    let ahead = [0.0, 1.0];
    for s in [-1.0f32, 1.0] {
        for u in [PIER[0] + 0.45, PIER[1] - 0.45] {
            band(w, f, [s * u, FRONT + OUT], ahead, pier, power);
        }
        // One lamp on the sill lights the panel's carving from below, and
        // leaves the sides of the recess dark.
        let foot = f.at(s * middle, 8.75, FRONT + OUT + 0.12);
        w.spot(
            foot,
            f.at(s * middle, 18.0, FRONT + OUT - 0.3),
            center,
            power * 0.3,
            0.6,
        );
        for u in [OUTER + 1.4, WINDOW + 2.0, SIDE - 0.4] {
            band(w, f, [s * u, FACE], ahead, side, power);
        }
        for (i, d) in SIDE_WINDOWS.into_iter().enumerate() {
            let color = if i == 0 { side } else { flank };
            band(w, f, [s * SIDE, d + 2.45], [s, 0.0], color, power);
        }
    }
}

/// Even band of light up a wall, from its foot at `foot` to the cornice.  A
/// narrow beam reaches the top, and a weak one fills in below.  `out` points
/// away from the wall.
fn band(w: &mut Work, f: &Frame, foot: [f32; 2], out: [f32; 2], color: [f32; 3], candela: f32) {
    let off = |d: f32| [foot[0] + out[0] * d, foot[1] + out[1] * d];
    let to = [foot[0], 17.2, foot[1]];
    flood(w, f, off(0.45), to, color, [candela, 0.18]);
    let near = off(0.3);
    w.spot(
        f.at(near[0], DECK + 0.05, near[1]),
        f.at(foot[0], DECK + 4.0, foot[1]),
        color,
        candela * 0.08,
        1.0,
    );
}

fn flood(
    w: &mut Work,
    f: &Frame,
    [u, d]: [f32; 2],
    to: [f32; 3],
    color: [f32; 3],
    [candela, half]: [f32; 2],
) {
    let at = f.at(u, DECK + 0.12, d);
    if w.near() {
        let g = f.moved(u, DECK, d);
        w.b.bar(
            w.iron(0x2a2c2c),
            &g,
            -0.16,
            0.16,
            -0.2,
            0.14,
            -0.09,
            0.09,
            skip::BOTTOM,
        );
        w.b.disc(w.k.globe, at + f.up * 0.025, f.up, 0.07, 8);
    }
    w.spot(at, f.at(to[0], to[1], to[2]), color, candela, half);
}

/// Warm white bulbs wound tightly around a trunk, and scattered on the twigs.
fn strings(w: &mut Work, f: &Frame, [u, d]: [f32; 2], h: f32, seed: u64) {
    let o = f.at(u, 0.0, d);
    let foot = o.with_z(w.level(o));
    let mut rng = Rng::new(seed + 40);
    let bulb = w.k.bulbs[0];
    let (trunk, crown, r) = if w.near() {
        (170, 90, 0.034)
    } else {
        (40, 45, 0.06)
    };
    let top = h * 0.32;
    for i in 0..trunk {
        let t = (i as f32 + rng.unit()) / trunk as f32;
        let a = t * top / 0.13 * TAU + rng.range(-0.2, 0.2);
        let out = 0.12 - 0.05 * t;
        w.b.sphere(
            bulb,
            foot + Vec3::new(a.cos() * out, a.sin() * out, 0.12 + t * top),
            r,
            3,
        );
    }
    for _ in 0..crown {
        let a = rng.range(0.0, TAU);
        let t = rng.unit();
        let k = h * 0.3 * (1.0 - (2.0 * t - 0.85).powi(2) * 0.75).max(0.05);
        let k = k * rng.range(0.35, 1.0);
        let p = Vec3::new(a.cos() * k, a.sin() * k, h * (0.33 + 0.62 * t));
        w.b.sphere(bulb, foot + p, r, 3);
    }
    if w.near() {
        // Beside the trunk, where the light reaches the bark and the branches.
        w.lamp(foot + f.n * 0.5 + Vec3::Z * h * 0.36, 60.0, 9.0);
    }
}
