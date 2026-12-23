//! Track side of the headhouse: the arched canopy that leads to the trains,
//! white lamps, trees' grates, and benches.

use std::f32::consts::PI;

use glam::Vec3;
use rtd_render::kelvin;

use super::Work;
use super::masonry::sheet;
use crate::kit::{Frame, Skin, rgb, skip};
use crate::stations::plaza::TRACK_TREES;

/// Where the canopy begins and ends, toward Wynkoop Street, and its edges from
/// the axis at both.  It widens toward the trains.
const DEEP: [f32; 2] = [-34.0, -12.0];
const NEAR: [f32; 2] = [-5.2, 4.3];
const AWAY: [f32; 2] = [-7.6, 9.2];
const LAMPS: [[f32; 2]; 8] = [
    [-76.2, -22.4],
    [-67.0, -22.4],
    [-51.5, -22.0],
    [-36.3, -22.3],
    [-21.6, -22.4],
    [-12.3, -22.3],
    [23.7, -23.2],
    [40.0, -23.0],
];

/// Height of the canopy's underside, by the share of the way from the trains.
fn arch(t: f32) -> f32 {
    5.85 + 1.5 * (PI * t.clamp(0.0, 1.0)).sin().powf(0.8)
}

pub fn build(w: &mut Work, f: &Frame) {
    let g = f.flipped();
    link(w, &g);
    for [u, d] in LAMPS {
        lamp(w, f, u, d);
    }
    for [u, d, _] in TRACK_TREES {
        let o = f.at(u, 0.0, d);
        let p = Frame {
            o: o.with_z(w.level(o) + 0.02),
            ..*f
        }
        .shelf(0.0, 0.0, 0.0);
        w.b.rect(w.iron(0x6b3d24), &p, -1.2, 1.2, -1.2, 1.2, 0.0);
        if w.near() {
            let slot = w.iron(0x24160e);
            for i in 0..22 {
                let x = -1.12 + i as f32 * 0.107;
                w.b.rect(slot, &p, x - 0.012, x + 0.012, -1.1, 1.1, 0.006);
            }
        }
    }
    ramp(w, f);
    if !w.far() {
        for u in [-63.5, -56.0, -40.0, -32.0, -17.0, 16.0, 31.5, 44.0f32] {
            bench(w, f, u, -23.4);
        }
    }
}

/// Parapet over the mouth of the ramp to the bus concourse, with a railing
/// that goes on beside the ramp.
fn ramp(w: &mut Work, f: &Frame) {
    let concrete = Skin::new(w.k.slab.mat, rgb(0xc6c4bc));
    let white = w.iron(0xe6e8e7);
    const MOUTH: f32 = 57.0;
    const END: f32 = 101.0;
    let (d0, d1) = (-29.2, -19.6);
    w.b.bar(concrete, f, MOUTH - 0.35, MOUTH, -1.4, 0.45, d0, d1, 0);
    // Hides the slope where the terrain rounds off the ramp's side.
    w.b.bar(concrete, f, MOUTH - 0.35, END, -6.0, 0.45, -20.2, d1, 0);
    if w.far() {
        return;
    }
    let rails: &[f32] = if w.near() {
        &[0.6, 0.75, 0.9, 1.05, 1.2, 1.35, 1.5]
    } else {
        &[1.0, 1.5]
    };
    let side = f
        .turned(std::f32::consts::FRAC_PI_2)
        .moved(0.0, 0.0, MOUTH - 0.17);
    for (g, a, z) in [(side, -d1, -d0), (f.moved(0.0, 0.0, d1 - 0.15), MOUTH, END)] {
        for (i, &v) in rails.iter().enumerate() {
            let r = if i + 1 == rails.len() { 0.03 } else { 0.007 };
            w.b.pipe(white, &[g.at(a, v, 0.0), g.at(z, v, 0.0)], r, 5);
        }
        let n = ((z - a) / 1.6).round();
        for i in 0..=n as u32 {
            let o = g.at(a + (z - a) / n * i as f32, 0.45, 0.0);
            w.b.tube(white, o, o + Vec3::Z * 1.05, 0.025, 0.025, 6, false);
        }
    }
}

/// On the flipped frame, `u` runs southwest, and `d` runs toward the trains.
fn link(w: &mut Work, g: &Frame) {
    let white = w.iron(0xe6e8e7);
    let gray = w.iron(0x8d9294);
    let [a, z] = [-1.0f32, 1.0];
    let [d0, d1] = [-DEEP[1], -DEEP[0]];
    let n = if w.near() {
        28
    } else if w.middle() {
        12
    } else {
        6
    };
    let at = |u: f32, t: f32, up: f32| {
        let edge = |k: usize| -(NEAR[k] + (AWAY[k] - NEAR[k]) * t.powf(1.4));
        let u = edge(1) + (edge(0) - edge(1)) * (u + 1.0) / 2.0;
        g.at(u, arch(t) + up, d0 + (d1 - d0) * t)
    };
    let step = |i: usize| i as f32 / n as f32;
    // Skin above and below, and the pipe that rims both.
    let span = |x: f32| a + (z - a) * x;
    let flat = |_: f32, _: f32| 1.0;
    let uv = |x: f32, y: f32| glam::Vec2::new(x, y);
    sheet(
        &mut w.b,
        white,
        [1, n],
        |x, y| at(span(x), 1.0 - y / n as f32, 0.3),
        flat,
        uv,
    );
    sheet(
        &mut w.b,
        gray.shaded(1.25),
        [1, n],
        |x, y| at(span(x), y / n as f32, 0.12),
        flat,
        uv,
    );
    let sides = if w.near() { 10 } else { 5 };
    for u in [a, z] {
        let path: Vec<Vec3> = (0..=n).map(|i| at(u, step(i), 0.2)).collect();
        w.b.pipe(white, &path, 0.17, sides);
    }
    for t in [0.0, 1.0] {
        w.b.pipe(white, &[at(a, t, 0.2), at(z, t, 0.2)], 0.17, sides);
    }
    if w.far() {
        return;
    }
    // Ribs below the panels, and seams between them.
    let bays = 8;
    for i in 1..bays {
        let t = i as f32 / bays as f32;
        let path: Vec<Vec3> = [a, z].map(|u| at(u, t, 0.02)).into();
        w.b.pipe(white, &path, 0.09, sides);
        if w.near() {
            w.b.pipe(
                gray,
                &[at(a, t - 0.06, 0.1), at(z, t - 0.06, 0.1)],
                0.025,
                5,
            );
        }
    }
    for k in 1..6 {
        let u = span(k as f32 / 6.0);
        let path: Vec<Vec3> = (0..=n).map(|i| at(u, step(i), 0.05)).collect();
        w.b.pipe(white, &path, if k % 2 == 1 { 0.1 } else { 0.05 }, sides);
    }
    for t in [0.05f32, 0.5, 0.95] {
        for u in [-0.8, 0.8] {
            let top = at(u, t, 0.0);
            let foot = top.with_z(w.level(top));
            w.b.tube(white, foot, top, 0.14, 0.14, sides.max(8), false);
            w.b.tube(
                w.iron(0x77797a),
                foot,
                foot + Vec3::Z * 0.35,
                0.17,
                0.17,
                sides.max(8),
                true,
            );
        }
    }
    for i in 0..4 {
        let t = 0.14 + 0.24 * i as f32;
        for u in [-0.4, 0.4] {
            let p = at(u, t, 0.06);
            w.b.disc(w.k.globe, p, -Vec3::Z, 0.09, 10);
            w.spot(p, p - Vec3::Z * 6.0, kelvin(3500.0), 700.0, 1.1);
        }
    }
}

/// White square post with two wedge-shaped heads.
fn lamp(w: &mut Work, f: &Frame, u: f32, d: f32) {
    let o = f.at(u, 0.0, d);
    let g = Frame {
        o: o.with_z(w.level(o)),
        ..*f
    };
    let white = w.iron(0xdfe1e0);
    w.b.bar(white, &g, -0.09, 0.09, -0.1, 6.4, -0.09, 0.09, skip::BOTTOM);
    w.b.bar(white, &g, -0.2, 0.2, 0.0, 0.03, -0.2, 0.2, skip::BOTTOM);
    w.b.bar(white, &g, -0.95, 0.95, 6.12, 6.2, -0.05, 0.05, 0);
    for s in [-1.0f32, 1.0] {
        let c = s * 0.68;
        w.b.bar(white, &g, c - 0.3, c + 0.3, 6.2, 6.42, -0.3, 0.3, 0);
        let lens = g.shelf(c, 6.196, 0.0).flipped();
        w.b.rect(w.k.globe, &lens, -0.22, 0.22, -0.22, 0.22, 0.0);
        if w.near() {
            let p = g.at(c, 6.1, 0.0);
            w.spot(p, p - Vec3::Z * 6.0, kelvin(3500.0), 900.0, 1.15);
        }
    }
}

/// Backless bench of steel slats.
fn bench(w: &mut Work, f: &Frame, u: f32, d: f32) {
    let o = f.at(u, 0.0, d);
    let feet = [-0.8, 0.8f32].map(|x| w.level(f.at(u + x, 0.0, d)));
    let g = Frame {
        o: o.with_z(feet[0].max(feet[1])),
        ..*f
    };
    let steel = Skin::new(w.k.iron.mat, rgb(0x9ba0a2));
    let slats = if w.near() { 7 } else { 1 };
    let deep = 0.5 / slats as f32;
    for i in 0..slats {
        let y = -0.25 + deep * i as f32;
        w.b.bar(steel, &g, -0.95, 0.95, 0.42, 0.45, y, y + deep * 0.75, 0);
    }
    for x in [-0.7, 0.7f32] {
        w.b.bar(
            steel,
            &g,
            x - 0.03,
            x + 0.03,
            0.0,
            0.42,
            -0.2,
            0.2,
            skip::CAPS,
        );
    }
}
