//! The great hall, as far as its windows show it: white plaster, two stories
//! of arcades, a coved ceiling, and three lanterns.

use glam::{Vec2, Vec3};

use super::masonry::{Hoop, flat_holed, sweep, trace};
use super::{BACK, FRONT, Work};
use crate::kit::{Frame, polygon, skip};

const WIDE: f32 = 13.9;
const ENDS: [f32; 2] = [1.0 - BACK, FRONT - 1.0];
/// Top of the shops, start of the cove, and the ceiling.
const SHOPS: f32 = 6.4;
const COVE: f32 = 16.6;
const CEILING: f32 = 20.4;
const BAYS: usize = 7;

pub fn build(w: &mut Work, f: &Frame) {
    let f = &f.moved(0.0, 0.1, 0.0);
    let white = w.k.plaster;
    // Little of the sky reaches the room.
    w.b.sky = 70;
    let middle = (ENDS[0] + ENDS[1]) / 2.0;
    let ring = [
        (-WIDE, middle),
        (-WIDE, ENDS[0]),
        (WIDE, ENDS[0]),
        (WIDE, ENDS[1]),
        (-WIDE, ENDS[1]),
        (-WIDE, middle),
    ];
    // Clockwise from above, so that the walls face the room.
    let path = trace(f, &ring);
    let n = if w.near() { 8 } else { 3 };
    let mut cove: Vec<(f32, f32)> = vec![(0.0, COVE - 0.3), (0.12, COVE - 0.2), (0.12, COVE)];
    cove.extend((0..=n).map(|i| {
        let (sin, cos) = (i as f32 / n as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
        (0.05 + 4.6 * (1.0 - cos), COVE + (CEILING - COVE) * sin)
    }));
    sweep(&mut w.b, white, &path, &cove);
    let plan = |g: f32| -> Vec<Vec2> {
        trace(
            f,
            &[
                (-WIDE + g, ENDS[1] - g),
                (WIDE - g, ENDS[1] - g),
                (WIDE - g, ENDS[0] + g),
                (-WIDE + g, ENDS[0] + g),
            ],
        )
    };
    let z = f.o.z;
    w.b.floor(white.shaded(0.95), &polygon(&plan(4.6)), z + CEILING, false);
    w.b.floor(w.iron(0x9a8c78), &polygon(&plan(0.0)), z, true);
    for s in [-1.0f32, 1.0] {
        let g = Frame {
            o: f.at(s * WIDE, 0.0, middle),
            r: f.n * s,
            up: f.up,
            n: f.r * -s,
        };
        arcade(w, &g);
    }
    // Piers between the great windows, seen from the far side.
    for g in [
        f.moved(0.0, 0.0, ENDS[1]).flipped(),
        f.moved(0.0, 0.0, ENDS[0]),
    ] {
        let wall = [
            Vec2::new(-WIDE, 0.0),
            Vec2::new(WIDE, 0.0),
            Vec2::new(WIDE, COVE),
            Vec2::new(-WIDE, COVE),
        ];
        let holes: Vec<Vec<Vec2>> = super::center::ARCHES
            .map(|u| {
                Hoop {
                    u,
                    sill: 7.3,
                    spring: 13.6,
                    radius: 2.0,
                }
                .outline(2.0, 12)
            })
            .into();
        flat_holed(&mut w.b, white, &g, &wall, &holes, 0.0);
    }
    if !w.far() {
        for d in [0.5, 11.3, 22.1] {
            lantern(w, &f.moved(0.0, 0.0, d));
        }
    }
    if w.december() {
        tree(w, f.at(0.0, 0.0, 17.0));
    }
    w.b.sky = 255;
}

/// One long wall: shops under a cornice, and arches open to two galleries.
fn arcade(w: &mut Work, g: &Frame) {
    let white = w.k.plaster;
    let half = (ENDS[1] - ENDS[0]) / 2.0;
    let pitch = 2.0 * half / BAYS as f32;
    let hoops: Vec<Hoop> = (0..BAYS)
        .map(|i| Hoop {
            u: -half + (i as f32 + 0.5) * pitch,
            sill: 7.4,
            spring: 13.3,
            radius: 1.8,
        })
        .collect();
    let n = if w.near() { 14 } else { 6 };
    let wall = [
        Vec2::new(-half, 0.0),
        Vec2::new(half, 0.0),
        Vec2::new(half, COVE),
        Vec2::new(-half, COVE),
    ];
    let holes: Vec<Vec<Vec2>> = hoops.iter().map(|h| h.outline(h.radius, n)).collect();
    flat_holed(&mut w.b, white, g, &wall, &holes, 0.0);
    w.b.rect(w.k.recess.shaded(0.42), g, -half, half, 7.0, COVE, -2.2);
    let line = trace(g, &[(-half, 0.0), (half, 0.0)]);
    sweep(
        &mut w.b,
        white,
        &line,
        &[
            (0.0, SHOPS),
            (0.12, 6.5),
            (0.12, 6.8),
            (0.45, 7.0),
            (0.45, 7.15),
            (0.0, 7.2),
        ],
    );
    let dark = w.iron(0x1d1f20);
    for (i, h) in hoops.iter().enumerate() {
        w.b.rect(w.k.lit, g, h.u - 2.2, h.u + 2.2, 0.1, 5.2, 0.02);
        w.b.rect(dark, g, h.u - 2.2, h.u + 2.2, 5.2, 6.1, 0.03);
        // Rail of the upper gallery.
        w.b.bar(
            white,
            g,
            h.u - 1.8,
            h.u + 1.8,
            10.3,
            11.9,
            -0.5,
            -0.12,
            skip::ENDS,
        );
        w.b.bar(
            w.k.recess.shaded(0.55),
            g,
            h.u - 1.8,
            h.u + 1.8,
            10.2,
            10.3,
            -2.2,
            -0.12,
            skip::ENDS,
        );
        for v in [7.4, 11.4] {
            w.b.bar(
                dark,
                g,
                h.u - 1.2,
                h.u + 1.2,
                v,
                v + 2.5,
                -2.2,
                -2.12,
                skip::BACK,
            );
        }
        if w.far() {
            continue;
        }
        h.sweep(
            &mut w.b,
            white,
            g,
            &[(1.8, -0.4), (1.8, 0.03), (2.25, 0.06), (2.32, 0.0)],
            n,
        );
        let c = g.at(h.u, 13.1, -1.2);
        w.b.sphere(w.k.globe, c, 0.14, 8);
        if i > 0 {
            let at = g.at(h.u - pitch / 2.0, 0.0, 0.32);
            let gold = w.iron(0xb98a48);
            let cup = [
                (0.03, 12.2),
                (0.14, 12.7),
                (0.3, 13.0),
                (0.32, 13.35),
                (0.36, 13.4),
            ];
            w.b.lathe(gold, at, &cup, 8);
            w.b.lathe(w.k.lantern, at, &[(0.29, 13.05), (0.31, 13.33)], 8);
        }
    }
}

/// Bell-shaped lantern of leaded glass in bronze.
fn lantern(w: &mut Work, f: &Frame) {
    let bronze = w.iron(0x2f2a20);
    let sides = if w.near() { 20 } else { 10 };
    let bowl = [
        (0.06, 11.0),
        (0.4, 11.08),
        (0.72, 11.45),
        (0.86, 12.0),
        (0.9, 12.5),
        (0.92, 12.9),
        (1.05, 13.4),
    ];
    w.b.lathe(w.k.lantern, f.o, &bowl, sides);
    for (r, v) in [(1.02, 12.88), (1.28, 13.4), (0.93, 12.5)] {
        let band = [
            (r - 0.05, v - 0.06),
            (r + 0.03, v - 0.02),
            (r + 0.03, v + 0.05),
            (r - 0.05, v + 0.08),
        ];
        w.b.lathe(bronze, f.o, &band, sides);
    }
    w.b.lathe(bronze, f.o, &[(1.3, 13.45), (0.2, 13.5)], sides);
    w.b.tube(
        bronze,
        f.at(0.0, 13.4, 0.0),
        f.at(0.0, CEILING, 0.0),
        0.035,
        0.035,
        5,
        false,
    );
    if w.near() {
        for i in 0..10 {
            let (sin, cos) = (i as f32 / 10.0 * std::f32::consts::TAU).sin_cos();
            let rib: Vec<Vec3> = bowl
                .iter()
                .map(|&(r, v)| f.o + Vec3::new(cos * (r + 0.01), sin * (r + 0.01), v))
                .collect();
            w.b.pipe(bronze, &rib, 0.018, 4);
        }
        w.lamp(f.at(0.0, 10.6, 0.0), 4200.0, 15.0);
    }
}

/// The hall's Christmas tree, about 12 m tall.
fn tree(w: &mut Work, foot: Vec3) {
    let sides = if w.near() { 26 } else { 10 };
    let tiers = 14;
    let mut line = Vec::new();
    for i in 0..tiers {
        let t = i as f32 / tiers as f32;
        let r = 3.1 * (1.0 - t).powf(0.85);
        line.extend([(r, 0.8 + t * 11.4), (r * 0.8, 0.8 + t * 11.4 + 0.55)]);
    }
    line.push((0.02, 12.6));
    w.b.lathe(w.iron(0x4d4426), foot, &line, sides);
    let mut rng = crate::kit::Rng::new(7);
    for i in 0..if w.near() { 420 } else { 90 } {
        let t = rng.unit().powf(1.4);
        let r = 3.05 * (1.0 - t).powf(0.85) + 0.03;
        let (sin, cos) = (i as f32 * 2.4).sin_cos();
        let p = foot + Vec3::new(cos * r, sin * r, 1.0 + t * 11.2);
        let color = [0x9c2020, 0xb99a3a, 0x3f8a3a][i % 3];
        if i % 3 == 0 {
            w.b.sphere(w.iron(color), p, 0.11, 6);
        } else {
            w.b.sphere(w.k.globe, p, 0.025, 4);
        }
    }
}
