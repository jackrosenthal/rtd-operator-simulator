//! White steel footbridge over the tracks beside 18th Street, with stairs to
//! the platforms, the plaza, and Wewatta Street.  The lidar survey of 2020
//! gives places and heights.

use std::f32::consts::FRAC_PI_2;

use glam::Vec3;
use rtd_render::kelvin;

use super::Work;
use crate::kit::{Frame, Skin, rgb, skip};

const DECK: f32 = 7.4;
const SIDES: [f32; 2] = [84.0, 90.0];
const ENDS: [f32; 2] = [-90.0, -16.5];
/// Rows of columns.
const COLUMNS: [f32; 5] = [-87.5, -70.5, -52.0, -34.0, -18.5];
/// Openings in the railing at stairs: whether on the side of 18th Street, and
/// from `d` to `d`.
const GAPS: [(bool, [f32; 2]); 3] = [
    (false, [-72.6, -68.4]),
    (false, [-54.6, -50.4]),
    (true, [-90.0, -87.0]),
];

pub fn build(w: &mut Work, f: &Frame) {
    let white = w.iron(0xe6e8e6);
    let gray = w.iron(0x9aa0a2);
    let [a, z] = SIDES;
    let [d0, d1] = ENDS;
    w.b.bar(white, f, a, z, DECK - 0.45, DECK - 0.06, d0, d1, skip::TOP);
    let floor = f.shelf(0.0, DECK - 0.05, 0.0);
    w.b.rect(w.k.slab, &floor, a, z, -d1, -d0, 0.0);
    let beam = [DECK - 1.0, DECK + 0.12];
    for u in [a, z] {
        w.b.bar(white, f, u - 0.16, u + 0.16, beam[0], beam[1], d0, d1, 0);
        w.b.pipe(
            white,
            &[f.at(u, beam[0], d0), f.at(u, beam[0], d1)],
            0.27,
            10,
        );
    }
    if !w.far() {
        for d in COLUMNS {
            w.b.bar(
                white,
                f,
                a,
                z,
                DECK - 1.0,
                DECK - 0.45,
                d - 0.2,
                d + 0.2,
                skip::ENDS,
            );
            for u in [a + 0.7, z - 0.7] {
                let foot = w.level(f.at(u, 0.0, d)).max(-0.8);
                let (p, q) = (f.at(u, foot, d), f.at(u, DECK - 0.5, d));
                w.b.tube(white, p, q, 0.33, 0.33, 12, false);
            }
        }
    }
    for east in [false, true] {
        let u = if east { z } else { a };
        let mut from = d0;
        let gaps = GAPS.iter().filter(|g| g.0 == east).map(|g| g.1);
        for [g0, g1] in gaps.chain([[d1, d1]]) {
            screen(w, f, u, [from, g0]);
            from = g1;
        }
    }

    // Down to the plaza beside the office, with a landing halfway.
    let plaza = f.moved(85.6, 0.0, 0.0);
    flight(w, &plaza, [-13.0, -4.4], [DECK, 4.1], 1.7);
    flight(w, &plaza, [-1.6, 7.6], [4.1, 0.1], 1.7);
    w.b.bar(gray, &plaza, -1.7, 1.7, 3.95, 4.1, -4.4, -1.6, 0);
    w.b.bar(gray, &plaza, -1.7, 4.4, DECK - 0.15, DECK, -16.5, -13.0, 0);
    // Along the bridge's far end toward 18th Street, and to the platforms.
    let turned = f.turned(FRAC_PI_2);
    let street = turned.moved(88.5, 0.0, 0.0);
    flight(w, &street, [90.0, 100.0], [DECK, 3.3], 1.5);
    flight(w, &street, [101.6, 108.0], [3.3, 0.3], 1.5);
    w.b.bar(gray, &street, -1.5, 1.5, 3.15, 3.3, 100.0, 101.6, 0);
    let platforms = f.turned(-FRAC_PI_2);
    for d in [-70.5, -52.5] {
        let g = platforms.moved(d, 0.0, 0.0);
        flight(w, &g, [-80.4, -66.8], [DECK, 0.4], 1.9);
        w.b.bar(gray, &g, -1.9, 1.9, DECK - 0.15, DECK, -84.0, -80.4, 0);
    }

    // Elevators.
    for ([u0, u1], [d0, d1]) in [
        ([79.2, 83.9], [-14.2, -8.6]),
        ([79.2, 83.9], [-91.6, -87.2]),
    ] {
        let metal = w.iron(0x8b9193);
        w.b.bar(metal, f, u0, u1, -0.4, 12.7, d0, d1, skip::BOTTOM);
        let film = Skin::new(w.k.film.mat, rgb(0x3a4a50));
        let front = f.moved(0.0, 0.0, d1);
        w.b.rect(film, &front, u0 + 0.6, u1 - 0.6, 0.2, 12.0, 0.03);
        if w.near() {
            let dark = w.iron(0x3a3d3e);
            for i in 0..7 {
                let v = 1.9 * i as f32 + 0.2;
                w.b.bar(
                    dark,
                    &front,
                    u0 + 0.6,
                    u1 - 0.6,
                    v,
                    v + 0.07,
                    0.0,
                    0.08,
                    skip::BACK,
                );
            }
        }
    }
    if w.near() {
        for i in 0..5 {
            let at = f.at(87.0, DECK - 0.6, -84.0 + 15.0 * i as f32);
            w.spot(at, at - Vec3::Z * 7.0, kelvin(4000.0), 700.0, 1.2);
        }
    }
}

/// Posts and wire mesh, taller than riders.
fn screen(w: &mut Work, f: &Frame, u: f32, [a, z]: [f32; 2]) {
    if z - a < 0.5 {
        return;
    }
    let white = w.iron(0xe6e8e6);
    let mesh = Skin::new(w.k.film.mat, rgb(0x6b7174));
    let (low, high) = (DECK + 0.12, DECK + 2.0);
    let g = f.moved(u, 0.0, 0.0).turned(-FRAC_PI_2);
    w.b.rect(mesh, &g, a, z, low, high, 0.0);
    if w.far() {
        return;
    }
    let n = ((z - a) / 1.8).round().max(1.0);
    for i in 0..=n as u32 {
        let d = a + (z - a) / n * i as f32;
        w.b.bar(
            white,
            f,
            u - 0.05,
            u + 0.05,
            low,
            high + 0.05,
            d - 0.07,
            d + 0.07,
            0,
        );
    }
    for (v, r) in [(high, 0.04), (DECK + 1.05, 0.025)] {
        w.b.pipe(white, &[f.at(u, v, a), f.at(u, v, z)], r, 6);
    }
}

/// Stairs along a frame's `d`, `half` wide to each side.
fn flight(w: &mut Work, f: &Frame, [d0, d1]: [f32; 2], [z0, z1]: [f32; 2], half: f32) {
    let white = w.iron(0xe6e8e6);
    let tread = w.iron(0xa4a6a4);
    for s in [-1.0f32, 1.0] {
        let x = s * half;
        let path = |up: f32| [f.at(x, z0 + up, d0), f.at(x, z1 + up, d1)];
        // Sloped beam beside the treads.
        for (x, right) in [(x - 0.06, false), (x + 0.06, true)] {
            let q = [
                f.at(x, z1 - 0.35, d1),
                f.at(x, z0 - 0.35, d0),
                f.at(x, z0 + 0.12, d0),
                f.at(x, z1 + 0.12, d1),
            ];
            w.b.quad(white, if right { q } else { [q[1], q[0], q[3], q[2]] });
        }
        if !w.far() {
            w.b.pipe(white, &path(1.0), 0.03, 6);
            let posts = ((d1 - d0) / 1.5) as u32;
            for i in 0..=posts {
                let t = i as f32 / posts as f32;
                let o = f.at(x, z0 + (z1 - z0) * t, d0 + (d1 - d0) * t);
                w.b.tube(white, o, o + Vec3::Z, 0.022, 0.022, 5, false);
            }
        }
        if w.near() {
            for up in [0.25, 0.45, 0.65, 0.85] {
                let p = path(up);
                w.b.tube(tread, p[0], p[1], 0.008, 0.008, 3, false);
            }
        }
    }
    if w.near() {
        let n = ((z0 - z1) / 0.165).round();
        for i in 0..n as u32 {
            let t = (i as f32 + 0.5) / n;
            let (z, d) = (z0 + (z1 - z0) * (i + 1) as f32 / n, d0 + (d1 - d0) * t);
            let deep = (d1 - d0) / n * 0.55;
            w.b.bar(
                tread,
                f,
                -half,
                half,
                z - 0.05,
                z + 0.02,
                d - deep,
                d + deep,
                0,
            );
        }
    } else {
        let q = [
            (-half, z1, d1),
            (half, z1, d1),
            (half, z0, d0),
            (-half, z0, d0),
        ];
        w.b.quad(tread, q.map(|(x, z, d)| f.at(x, z, d)));
    }
}
