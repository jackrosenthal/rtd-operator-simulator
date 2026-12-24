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
const DECK: f32 = 7.05;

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
    // Colored lamps spread farther.
    let (power, spread) = if w.december() {
        (24000.0, 0.3)
    } else {
        (9000.0, 0.2)
    };
    // Wide lamps fill in the color between the feet of the beams.
    if w.december() {
        let mut fill = |at: [f32; 2], to: [f32; 2], color| {
            let from = f.at(at[0], DECK + 0.12, at[1]);
            let to = f.at(to[0], DECK + 2.4, to[1]);
            w.spot(from, to, color, 2500.0, 1.05);
        };
        for u in ARCHES {
            let color = if u == 0.0 { center } else { arch };
            fill([u, FRONT + 1.5], [u, FRONT], color);
        }
        for s in [-1.0f32, 1.0] {
            let u = s * (PIER[0] + PIER[1]) / 2.0;
            fill([u, FRONT + OUT + 1.5], [u, FRONT + OUT], pier);
            let u = s * WINDOW;
            fill([u, FACE + 1.5], [u, FACE], side);
            for d in [28.0, 22.5, 17.0] {
                fill([s * (SIDE + 1.5), d], [s * SIDE, d], flank);
            }
        }
    }
    // Narrow beams graze the stone from close by.
    for u in ARCHES {
        for s in [-2.4f32, 2.4] {
            let color = if u == 0.0 { center } else { arch };
            let to = [u + s * 0.85, 17.0, FRONT + 0.1];
            flood(w, f, [u + s, FRONT + 0.45], to, color, [power, spread]);
        }
    }
    let middle = (PIER[0] + PIER[1]) / 2.0;
    for s in [-1.0f32, 1.0] {
        for u in [PIER[0] + 0.45, PIER[1] - 0.45] {
            let to = [s * u, 18.0, FRONT + 1.2];
            flood(w, f, [s * u, FRONT + 1.55], to, pier, [power, spread]);
        }
        // One lamp on the sill lights the panel's carving from below, and
        // leaves the sides of the recess dark.
        let foot = f.at(s * middle, 8.75, FRONT + OUT + 0.12);
        w.spot(
            foot,
            f.at(s * middle, 18.0, FRONT + OUT - 0.3),
            pier,
            power * 0.5,
            0.6,
        );
        for u in [OUTER + 1.4, WINDOW + 2.0, SIDE - 0.4] {
            let to = [s * u, 15.0, FACE + 0.1];
            flood(w, f, [s * u, FACE + 0.45], to, side, [power * 0.7, spread]);
        }
        for d in SIDE_WINDOWS {
            let to = [s * (SIDE + 0.1), 15.0, d + 1.9];
            flood(
                w,
                f,
                [s * (SIDE + 1.1), d + 1.9],
                to,
                flank,
                [power * 0.7, spread],
            );
        }
    }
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
    }
    w.spot(at, f.at(to[0], to[1], to[2]), color, candela, half);
}

/// Warm white bulbs around a trunk and through the crown.
fn strings(w: &mut Work, f: &Frame, [u, d]: [f32; 2], h: f32, seed: u64) {
    let o = f.at(u, 0.0, d);
    let foot = o.with_z(w.level(o));
    let mut rng = Rng::new(seed + 40);
    let (count, r) = if w.near() { (260, 0.022) } else { (90, 0.05) };
    for i in 0..count {
        let a = rng.range(0.0, TAU);
        let p = if i % 5 == 0 {
            Vec3::new(a.cos() * 0.13, a.sin() * 0.13, rng.range(0.3, 2.3))
        } else {
            let t = rng.unit();
            let k = h * 0.3 * (1.0 - (2.0 * t - 0.85).powi(2) * 0.75).max(0.05);
            let k = k * rng.range(0.35, 1.0);
            Vec3::new(a.cos() * k, a.sin() * k, h * (0.33 + 0.62 * t))
        };
        w.b.sphere(w.k.bulbs[0], foot + p, r, 3);
    }
    if w.near() {
        w.lamp(foot + Vec3::Z * h * 0.55, 45.0, 9.0);
    }
}
