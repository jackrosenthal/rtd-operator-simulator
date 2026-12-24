//! Bridges, stacks, silos, towers, and the airport.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::civic::sign;
use super::forms::{arched_panel, clock, lattice, lattice_tower};
use super::massing::{RoofShape, profile};
use super::neon;
use super::stage::{Stage, circle, plan};
use super::style::{Finish, Glow, Pattern};
use crate::facades::Detail;
use crate::kit::{self, Frame, Rng, Skin, skip};
use crate::palette::{Font, Glass, Lamp};

fn solid(surface: &str, color: &str) -> Finish {
    Finish {
        pattern: Pattern::Solid,
        surface: surface.into(),
        color: color.into(),
        ..Finish::default()
    }
}

/// Ends of the surveyed deck and the unit direction between them.
fn deck_line(s: &Stage) -> (Vec2, Vec2) {
    let p = s.trace(0);
    if p.len() >= 2 {
        // Closed outlines have no ends; use the long axis.
        if p[0].distance(p[p.len() - 1]) > 5.0 {
            return (p[0], p[p.len() - 1]);
        }
        let (c, axis, half) = kit::bounding_box(&p);
        return (c - axis * half.x, c + axis * half.x);
    }
    let (c, axis, half) = kit::bounding_box(&s.footprint(0));
    (c - axis * half.x, c + axis * half.x)
}

fn railing(s: &mut Stage, a: Vec3, z: Vec3) {
    let steel = Skin::from(s.p.steel);
    let up = Vec3::Z * 1.2;
    s.b.tube(steel, a + up, z + up, 0.04, 0.04, 5, false);
    if !s.near() {
        return;
    }
    for k in 1..5 {
        let h = Vec3::Z * 0.24 * k as f32;
        s.b.tube(steel, a + h, z + h, 0.012, 0.012, 3, false);
    }
    let n = (a.distance(z) / 2.0) as u32;
    for i in 0..=n {
        let p = a.lerp(z, i as f32 / n.max(1) as f32);
        s.b.tube(steel, p, p + up, 0.035, 0.035, 4, false);
    }
}

/// Leaning white mast with cable stays over the tracks.
pub fn millennium_bridge(s: &mut Stage) {
    let (a, z) = deck_line(s);
    let along = (z - a).normalize_or(Vec2::X);
    let (mid, len) = (a.midpoint(z), 40.0f32.min(a.distance(z)));
    let deck = 7.4;
    let side = along.perp().extend(0.0);
    let t = along.extend(0.0);
    let conc = s.tint(Surface::ConcretePanel, 0xb5b1a6);
    let white = s.paint(0xf3f4f2);
    let f = Frame::facing(mid.extend(0.0), (-along.perp()).y.atan2((-along.perp()).x));
    let (h, w) = (len / 2.0, 12.0);
    s.b.bar(conc, &f, -h, h, deck - 0.9, deck, -w, w, 0);
    // Stairs at both ends.
    for d in [-1.0f32, 1.0] {
        let steps = if s.near() { 24 } else { 4 };
        for i in 0..steps {
            let k = i as f32 / steps as f32;
            let u = d * (h + k * 15.0);
            let run = 15.0 / steps as f32;
            let top = deck * (1.0 - k);
            s.b.bar(
                conc,
                &f,
                u.min(u + d * run),
                u.max(u + d * run),
                top - 0.7,
                top,
                -w * 0.8,
                w * 0.8,
                0,
            );
        }
    }
    for d in [-1.0f32, 1.0] {
        let o = mid.extend(deck) + side * d * (w - 0.2);
        railing(s, o - t * h, o + t * h);
    }
    // The mast stands through the deck and leans a little.
    let foot = mid.extend(0.0) - t * (h * 0.45);
    let tip = foot + t * 5.5 + Vec3::Z * 60.0;
    let k = s.sides(1.5);
    s.b.tube(
        white,
        foot - Vec3::Z * 3.0,
        foot.lerp(tip, 0.45),
        0.85,
        1.15,
        k,
        true,
    );
    s.b.tube(white, foot.lerp(tip, 0.45), tip, 1.15, 0.25, k, true);
    let stays = if s.far() { 2 } else { 6 };
    for d in [-1.0f32, 1.0] {
        for i in 0..stays {
            let q = (i as f32 + 1.0) / stays as f32;
            let end = mid.extend(deck) + side * d * (w - 0.3) + t * (-h + q * h * 2.0);
            let from = foot.lerp(tip, 0.72 + 0.24 * q);
            s.b.tube(white, from, end, 0.06, 0.06, 4, false);
        }
        // Back stays into the plaza.
        let anchor = mid.extend(deck) - t * h + side * d * (w - 0.6);
        for q in [0.86, 0.95] {
            s.b.tube(white, foot.lerp(tip, q), anchor, 0.09, 0.09, 4, false);
        }
    }
    if s.near() {
        for d in [-6.0, 6.0] {
            s.floodlight(
                foot + side * d + t * 3.0 + Vec3::Z * (deck + 0.3),
                foot.lerp(tip, 0.7),
                60_000.0,
            );
        }
    }
}

/// White arch over I-25 with a cable-hung deck.
pub fn highland_bridge(s: &mut Stage) {
    let (a, z) = deck_line(s);
    let along = (z - a).normalize_or(Vec2::X).extend(0.0);
    let mid = a.midpoint(z);
    let (span, rise, deck) = (97.5, 21.0, 6.8);
    let white = s.paint(0xf2f3f1);
    let side = Vec3::Z.cross(along);
    let c = mid.extend(0.0);
    let n = if s.far() { 10 } else { 30 };
    // Twin tubes lean toward each other and meet at the crown.
    let at = |i: u32, d: f32| {
        let x = i as f32 / n as f32 * 2.0 - 1.0;
        let h = 1.0 - x * x;
        c + along * x * span * 0.5 + side * d * (4.2 - 3.0 * h) + Vec3::Z * (h * rise)
    };
    for d in [-1.0f32, 1.0] {
        let arch: Vec<Vec3> = (0..=n).map(|i| at(i, d)).collect();
        s.b.pipe(white, &arch, 0.42, s.sides(0.5));
        for i in 0..=n {
            let p = at(i, d);
            if p.z > deck + 1.5 && (i % 2 == 0 || s.near()) {
                let foot = Vec3::new(p.x, p.y, deck) + side * d * (2.6 - (p - c).dot(side).abs());
                s.b.tube(white, p, foot, 0.035, 0.035, 3, false);
            }
        }
    }
    // A third chord above makes the arch a triangular truss.
    let rib = |i: u32| (at(i, -1.0) + at(i, 1.0)) / 2.0 + Vec3::Z * 1.7;
    let ridge: Vec<Vec3> = (0..=n).map(rib).collect();
    s.b.pipe(white, &ridge, 0.3, s.sides(0.4));
    if !s.far() {
        for i in 1..n {
            let next = if i % 2 == 0 { i + 1 } else { i - 1 };
            s.b.tube(white, at(i, -1.0), at(next, 1.0), 0.13, 0.13, 5, false);
            for d in [-1.0, 1.0] {
                s.b.tube(white, at(i, d), rib(i), 0.12, 0.12, 5, false);
                s.b.tube(white, rib(i), at(i + 1, d), 0.12, 0.12, 5, false);
            }
        }
    }
    let footing = s.tint(Surface::ConcretePanel, 0xb9b5aa);
    for d in [-1.0f32, 1.0] {
        let g = Frame::facing(c + along * d * span * 0.5, along.y.atan2(along.x));
        s.b.bar(footing, &g, -6.0, 6.0, -1.0, 1.4, -2.0, 2.0, 0);
    }
    let half = a.distance(z) / 2.0;
    let conc = s.tint(Surface::ConcretePanel, 0xb0aca2);
    let f = Frame::facing(c, (-side).y.atan2((-side).x));
    s.b.bar(conc, &f, -half, half, deck - 0.6, deck, -2.4, 2.4, 0);
    s.b.bar(white, &f, -half, half, deck - 0.9, deck - 0.5, 2.3, 2.6, 0);
    s.b.bar(
        white,
        &f,
        -half,
        half,
        deck - 0.9,
        deck - 0.5,
        -2.6,
        -2.3,
        0,
    );
    for d in [-1.0f32, 1.0] {
        let o = c + side * d * 2.35 + Vec3::Z * deck;
        railing(s, o - along * half, o + along * half);
    }
    if s.near() {
        for d in [-1.0f32, 1.0] {
            s.floodlight(
                c + along * d * 44.0 + Vec3::Z * 0.8,
                c + along * d * 14.0 + Vec3::Z * rise,
                40_000.0,
            );
        }
        for i in 0..8 {
            let u = -half + half * 2.0 * (i as f32 + 0.5) / 8.0;
            s.lamp(
                c + along * u + Vec3::Z * (deck + 1.0),
                [0.75, 0.85, 1.0],
                200.0,
                12.0,
            );
        }
    }
}

/// Smokestack with a dark rim, red beacons, and optional red bands.
pub fn stack(s: &mut Stage, foot: Vec3, h: f32, r: f32, skin: Skin, bands: bool) {
    let k = s.sides(r);
    s.b.lathe(
        skin,
        foot,
        &[(r, -3.0), (r * 0.72, h * 0.6), (r * 0.62, h)],
        k,
    );
    let dark = s.matte(0x2a2826);
    s.b.disc(dark, foot + Vec3::Z * (h - 0.4), Vec3::Z, r * 0.6, k);
    if bands {
        let red = s.paint(0xb5352a);
        for z in [0.72, 0.84, 0.95] {
            s.b.lathe(
                red,
                foot,
                &[(r * 0.71, h * z), (r * 0.7, h * (z + 0.05))],
                k,
            );
        }
    }
    let beacon = s.m.glow(Glow::Beacon);
    for i in 0..3 {
        let a = i as f32 / 3.0 * TAU;
        let d = Vec3::new(a.cos(), a.sin(), 0.0);
        for z in if h > 60.0 {
            &[0.55, 0.985][..]
        } else {
            &[0.985][..]
        } {
            s.b.sphere(beacon, foot + d * r * 0.75 + Vec3::Z * h * *z, 0.3, 5);
        }
    }
}

/// White storage tank with a stair and a shallow cone roof.
fn tank(s: &mut Stage, foot: Vec3, r: f32, h: f32, color: u32) {
    let skin = s.paint(color);
    let k = if s.far() { 6 } else { s.sides(r) };
    s.b.lathe(skin, foot, &[(r, -2.0), (r, h), (0.0, h + r * 0.12)], k);
    if s.near() {
        let steel = s.paint(0x8a8d8f);
        s.b.lathe(
            steel,
            foot,
            &[(r + 0.15, h * 0.5), (r + 0.15, h * 0.5 + 0.12)],
            k,
        );
        for i in 0..24 {
            let a = i as f32 * 0.07;
            let p = |k: f32| {
                foot + Vec3::new((a + 0.07 * k).cos(), (a + 0.07 * k).sin(), 0.0) * (r + 0.6)
            };
            let z = h * i as f32 / 24.0;
            s.b.tube(
                steel,
                p(0.0) + Vec3::Z * z,
                p(1.0) + Vec3::Z * (z + h / 24.0),
                0.05,
                0.05,
                4,
                false,
            );
        }
    }
}

/// Slim process column with platforms and lamps.
fn process_column(s: &mut Stage, foot: Vec3, r: f32, h: f32) {
    let skin = s.paint(0xc4c6c4);
    let k = if s.far() { 5 } else { s.sides(r) };
    s.b.lathe(
        skin,
        foot,
        &[
            (r * 1.3, -1.0),
            (r, 2.5),
            (r, h * 0.7),
            (r * 0.8, h * 0.74),
            (r * 0.8, h),
            (0.0, h + r),
        ],
        k,
    );
    let deck = s.paint(0x6e7274);
    let white = s.p.lamp(Lamp::Street);
    let n = (h / 8.0) as u32;
    for i in 1..=n {
        let z = h * i as f32 / n as f32;
        if s.far() && i < n {
            continue;
        }
        s.b.lathe(deck, foot, &[(r + 1.1, z), (r + 1.1, z + 0.15)], k.min(10));
        for a in [0.6, 3.7].into_iter().take(if s.far() { 1 } else { 2 }) {
            let p =
                foot + Vec3::new(f32::cos(a), f32::sin(a), 0.0) * (r + 1.0) + Vec3::Z * (z + 1.1);
            s.b.sphere(white, p, if s.near() { 0.13 } else { 0.3 }, 4);
        }
    }
}

/// Refinery between I-270 and Brighton Boulevard.
pub fn refinery(s: &mut Stage) {
    let mut rng = Rng::new(5801);
    let white = 0xe6e5df;
    // Process units in the middle of the site.
    let units = [
        Vec2::new(-60.0, 30.0),
        Vec2::new(40.0, -40.0),
        Vec2::new(-20.0, -130.0),
        Vec2::new(70.0, 110.0),
    ];
    let steel = s.paint(0x8c8f8d);
    for (n, o) in units.into_iter().enumerate() {
        for i in 0..7 {
            let p = o + Vec2::new(-30.0 + i as f32 * 10.0, rng.range(-9.0, 9.0));
            let h = rng.range(22.0, if i == 3 { 58.0 } else { 40.0 });
            let g = s.ground(p);
            let r = rng.range(0.9, 2.1);
            if !s.far() || h > 36.0 {
                process_column(s, p.extend(g), r, h);
            }
        }
        // Open steel frames and a pipe rack.
        let g = s.ground(o);
        for i in 0..if s.far() { 1 } else { 3 } {
            let p = (o + Vec2::new(-24.0 + 24.0 * i as f32, 20.0)).extend(g);
            let bays = if s.far() { 0 } else { 6 };
            lattice_tower(&mut s.b, steel, p, 24.0, [9.0, 9.0], bays, 0.16);
        }
        let f = Frame::ground((o + Vec2::new(-46.0, -18.0)).extend(g + 6.0), 0.0);
        let pipes = if s.far() { 1 } else { 9 };
        for k in 0..pipes {
            let y = k as f32 * 0.8;
            let c = [0xb8bab8, 0x9aa0a2, 0xc8b070][k as usize % 3];
            let skin = s.paint(c);
            s.b.tube(
                skin,
                f.at(0.0, y, 0.0),
                f.at(95.0, y, 0.0),
                0.22,
                0.22,
                if s.near() { 7 } else { 4 },
                false,
            );
        }
        if !s.far() {
            for i in 0..10 {
                let x = 2.0 + i as f32 * 10.0;
                for y in [-0.6, 7.4] {
                    s.b.tube(
                        steel,
                        f.at(x, y, -7.0),
                        f.at(x, y, 1.2),
                        0.18,
                        0.18,
                        4,
                        false,
                    );
                }
                s.b.tube(
                    steel,
                    f.at(x, -0.6, -0.4),
                    f.at(x, 7.4, -0.4),
                    0.18,
                    0.18,
                    4,
                    false,
                );
            }
        }
        let p = o + Vec2::new(36.0, 16.0);
        stack(
            s,
            p.extend(g),
            [46.0, 58.0, 52.0, 40.0][n],
            2.2,
            Surface::MetalGalvanized.into(),
            false,
        );
        if s.near() {
            s.lamp(o.extend(g + 16.0), [1.0, 0.86, 0.62], 6000.0, 70.0);
        }
    }
    // Tank farm to the south and east.
    for i in 0..5 {
        for j in 0..4 {
            let p = Vec2::new(-170.0 + i as f32 * 64.0, -330.0 + j as f32 * 52.0);
            if rng.chance(0.2) {
                continue;
            }
            let g = s.ground(p);
            tank(
                s,
                p.extend(g),
                rng.range(14.0, 24.0),
                rng.range(11.0, 15.0),
                white,
            );
        }
    }
    // Flare with a live flame.
    let p = Vec2::new(150.0, 40.0);
    let g = s.ground(p);
    let foot = p.extend(g);
    let (red, bays) = (s.paint(0xb5352a), if s.far() { 1 } else { 14 });
    lattice_tower(&mut s.b, red, foot, 58.0, [5.0, 1.6], bays, 0.12);
    s.b.tube(steel, foot, foot + Vec3::Z * 61.0, 0.4, 0.4, 8, true);
    let flame = s.m.glow(Glow::Orange);
    s.b.lathe(
        flame,
        foot + Vec3::Z * 61.0,
        &[(0.4, 0.0), (1.3, 1.6), (0.9, 3.4), (0.0, 6.5)],
        8,
    );
    if s.near() {
        s.lamp(foot + Vec3::Z * 65.0, Glow::Orange.color(), 30_000.0, 160.0);
    }
}

/// Pet food mill with the red and white checkerboard toward I-70.
pub fn purina(s: &mut Stage) {
    let white = solid("ConcretePanel", "d9d7cf");
    let gray = solid("MetalCorrugated", "b4b6b4");
    let brick = solid("BrickRed", "8a4c3c");
    // The mill's long side runs along York Street, north to south.
    let f = Frame::facing(Vec3::ZERO, FRAC_PI_2);
    s.block(&white, &f, [-13.0, 13.0], [0.0, 48.0], [-11.0, 11.0]);
    s.block(&white, &f, [-8.0, 8.0], [48.0, 55.0], [-8.0, 6.0]);
    s.block(&gray, &f, [13.0, 44.0], [0.0, 27.0], [-14.0, 10.0]);
    s.block(&brick, &f, [44.0, 74.0], [0.0, 15.0], [-18.0, 14.0]);
    s.block(&white, &f, [-74.0, -46.0], [0.0, 17.0], [-22.0, 16.0]);
    let k = s.sides(4.0);
    let conc = s.tint(Surface::ConcretePanel, 0xcfccc2);
    for i in 0..4 {
        for d in [-6.0, 2.6] {
            let c = f.at(-17.6 - i as f32 * 8.4, 0.0, d);
            s.b.lathe(conc, c, &[(4.2, -3.0), (4.2, 38.0), (0.0, 38.0)], k);
        }
    }
    s.block(&white, &f, [-47.0, -13.0], [38.0, 43.0], [-7.0, 4.0]);
    // Nine squares on both long faces.
    for g in [f.moved(0.0, 0.0, 11.0), f.flipped().moved(0.0, 0.0, 11.0)] {
        let cell = 4.4;
        s.b.rect(
            s.p.lamp(Lamp::PanelWhite),
            &g,
            -cell * 1.5,
            cell * 1.5,
            31.0,
            31.0 + cell * 3.0,
            0.1,
        );
        for i in 0..3 {
            for j in 0..3 {
                if (i + j) % 2 == 0 {
                    let (u, v) = (-cell * 1.5 + i as f32 * cell, 31.0 + j as f32 * cell);
                    s.b.rect(s.p.lamp(Lamp::PanelRed), &g, u, u + cell, v, v + cell, 0.16);
                }
            }
        }
        sign(s, &g, [0.0, 26.6, 0.1], Font::Sans, 2.8, 0xb02a24, "PURINA");
        for z in 0..8 {
            for u in [-10.5, 10.5] {
                s.b.rect(
                    s.p.glass(Glass::Dark),
                    &g,
                    u - 0.7,
                    u + 0.7,
                    4.0 + z as f32 * 5.2,
                    5.6 + z as f32 * 5.2,
                    0.05,
                );
            }
        }
    }
    let steel = Skin::from(Surface::MetalGalvanized);
    for (u, h) in [(18.0, 41.0), (22.0, 38.0), (30.0, 36.0)] {
        s.b.tube(
            steel,
            f.at(u, 27.0, -4.0),
            f.at(u, h, -4.0),
            0.7,
            0.7,
            10,
            true,
        );
    }
    let beacon = s.m.glow(Glow::Beacon);
    for u in [-7.5, 7.5] {
        s.b.sphere(beacon, f.at(u, 55.6, 5.5), 0.35, 6);
    }
    if s.near() {
        s.floodlight(f.at(-6.0, 28.0, 20.0), f.at(0.0, 38.0, 11.0), 12_000.0);
        s.floodlight(f.at(-6.0, 28.0, -20.0), f.at(0.0, 38.0, -11.0), 12_000.0);
    }
}

/// Boiler houses with tall stacks beside the Platte.
pub fn cherokee(s: &mut Stage) {
    let buff = Finish {
        roof: Some("a8a49a".into()),
        ..solid("MetalCorrugated", "c2b496")
    };
    let heights = [38.0, 9.0, 13.0, 14.0, 30.0, 22.0];
    for (i, h) in heights.into_iter().enumerate() {
        if i < s.massing.site.len() {
            let ring = s.footprint(i);
            s.volume(&buff, &ring, [0.0, h], RoofShape::Flat, 0.0);
        }
    }
    let conc = s.tint(Surface::ConcretePanel, 0xc4c0b6);
    // Two tall stacks and the two shorter ones of the gas units, from the
    // surveyed chimneys.
    for (x, y, h, r) in [
        (66.0, 40.0, 121.0, 5.6),
        (28.0, -20.0, 105.0, 5.0),
        (5.0, -245.0, 52.0, 3.0),
        (-8.0, -284.0, 52.0, 3.0),
    ] {
        let p = Vec2::new(x, y);
        let g = s.ground(p);
        stack(s, p.extend(g), h, r, conc, false);
    }
}

/// Former airport tower over a low arcade.
pub fn stapleton_tower(s: &mut Stage) {
    let ring = s.footprint(0);
    s.volume(
        &solid("ConcretePanel", "cfcabd"),
        &ring,
        [0.0, 8.0],
        RoofShape::Flat,
        0.0,
    );
    let (c, axis, half) = kit::bounding_box(&ring);
    let conc = solid("ConcretePanel", "d6d2c6");
    let o = (c + axis * half.x * 0.2).extend(0.0);
    let f = Frame::facing(o, axis.y.atan2(axis.x));
    s.block(&conc, &f, [-3.4, 3.4], [0.0, 38.0], [-3.4, 3.4]);
    let rib = s.tint(Surface::ConcretePanel, 0xe3dfd4);
    for q in 0..4 {
        let g = f.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, 3.4);
        for u in [-3.0, 3.0] {
            s.b.bar(rib, &g, u - 0.5, u + 0.5, 0.0, 38.0, 0.0, 0.6, skip::BACK);
        }
        for i in 0..9 {
            let z = 3.0 + i as f32 * 3.8;
            s.b.rect(s.p.glass(Glass::Dark), &g, -0.6, 0.6, z, z + 1.6, 0.04);
        }
    }
    let p = o.truncate();
    let eight = |r: f32| circle(p, r, 8, PI / 8.0);
    s.volume(&conc, &eight(5.6), [36.5, 40.6], RoofShape::Flat, 0.0);
    let k = 8;
    let up = o + Vec3::ZERO;
    s.b.lathe(rib, up, &[(4.0, 34.5), (5.8, 36.5)], k);
    s.b.lathe(s.p.glass(Glass::Green), up, &[(4.6, 40.6), (5.5, 44.6)], k);
    s.b.lathe(rib, up, &[(5.8, 44.6), (5.8, 45.4), (0.0, 45.8)], k);
    s.b.tube(
        s.paint(0xc8cacc),
        up + Vec3::Z * 45.6,
        up + Vec3::Z * 50.0,
        0.1,
        0.05,
        5,
        false,
    );
    s.b.sphere(s.m.glow(Glow::Beacon), up + Vec3::Z * 50.1, 0.25, 6);
    for q in 0..4 {
        let g = f.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, 5.25);
        sign(
            s,
            &g,
            [0.0, 37.8, 0.08],
            Font::Sans,
            1.3,
            0x24302c,
            "FLYTECO",
        );
    }
    if s.near() {
        s.lamp(up + Vec3::Z * 43.0, [1.0, 0.92, 0.8], 500.0, 16.0);
    }
}

/// Slender shaft with a flared cab.
pub fn airport_tower(s: &mut Stage) {
    let conc = s.tint(Surface::ConcretePanel, 0xd8d5cc);
    let k = s.sides(5.0).min(28);
    let o = Vec3::ZERO;
    s.b.lathe(
        conc,
        o,
        &[
            (5.2, -3.0),
            (4.6, 10.0),
            (4.2, 76.0),
            (8.0, 83.0),
            (8.2, 87.0),
        ],
        k,
    );
    s.b.lathe(s.p.glass(Glass::Dark), o, &[(4.25, 20.0), (4.22, 21.0)], k);
    s.b.lathe(conc, o, &[(8.2, 87.0), (6.4, 87.2)], k);
    s.b.lathe(s.p.glass(Glass::Green), o, &[(6.4, 87.2), (7.4, 91.6)], k);
    s.b.lathe(
        conc,
        o,
        &[
            (7.8, 91.6),
            (7.8, 92.6),
            (3.0, 93.4),
            (3.0, 95.0),
            (0.0, 95.0),
        ],
        k,
    );
    s.b.tube(
        s.paint(0xc8cacc),
        o + Vec3::Z * 95.0,
        o + Vec3::Z * 99.7,
        0.12,
        0.05,
        5,
        false,
    );
    let beacon = s.m.glow(Glow::Beacon);
    s.b.sphere(beacon, o + Vec3::Z * 99.7, 0.4, 6);
    for a in [0.0, TAU / 3.0, TAU / 1.5] {
        s.b.sphere(
            beacon,
            o + Vec3::new(a.cos() * 8.3, a.sin() * 8.3, 86.0),
            0.3,
            6,
        );
    }
    if s.near() {
        s.lamp(o + Vec3::Z * 90.0, [0.6, 1.0, 0.8], 120.0, 10.0);
    }
}

/// Tents in two rows down the great hall, with eight taller glazed peaks.
pub fn airport_terminal(s: &mut Stage) {
    let cloth = Skin::from(s.m.membrane);
    let white = s.paint(0xf0f1f0);
    let conc = solid("ConcretePanel", "c9c4b8");
    let (half_len, half_w) = (152.0, 37.0);
    // The hall runs north to south.
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let glazed = |color: &str, story: f32| Finish {
        pattern: Pattern::Curtain,
        surface: "MetalPanel".into(),
        color: color.into(),
        frame: "dfe2e2".into(),
        glass: "Blue".into(),
        bay: 3.0,
        story,
        window: [3.0, story - 0.6],
        ..Finish::default()
    };
    // Roads and ticketing on three levels step up toward the tents.
    s.block(
        &glazed("b9b4a8", 6.2),
        &f,
        [-half_len, half_len],
        [0.0, 13.0],
        [-half_w - 26.0, half_w + 26.0],
    );
    s.block(
        &conc,
        &f,
        [-half_len, half_len],
        [13.0, 16.2],
        [-half_w - 14.0, half_w + 14.0],
    );
    s.block(
        &glazed("c8cccc", 5.0),
        &f,
        [-half_len, half_len],
        [13.0, 19.0],
        [-half_w, half_w],
    );
    let bays = 17i32;
    let bay = half_len * 2.0 / bays as f32;
    let tall = |i: i32| [5, 6, 11, 12].contains(&i);
    let peak = |i: i32| if tall(i) { 41.0 } else { 34.5 };
    let (mast, reach, cap) = (22.0f32, half_w + 6.0, 2.0f32);
    // The cloth hangs from a ring at each mast to the valley cables.
    let z = |x: f32, y: f32| {
        let i = ((x + half_len) / bay).floor().clamp(0.0, bays as f32 - 1.0) as i32;
        let dx = x + half_len - (i as f32 + 0.5) * bay;
        let dy = y.abs() - mast;
        let side = if dy < 0.0 { mast } else { reach - mast };
        let e = (dx / (bay * 0.5)).abs();
        let g = dy.abs() / side;
        let valley = if dy < 0.0 {
            20.6 + 2.4 * g
        } else {
            20.6 - 4.2 * g
        };
        let ridge = if dy < 0.0 { 25.5 } else { 17.6 };
        // Ridge line across the hall at the mast, sagging between supports.
        let r = ((dy.abs() - cap).max(0.0) / (side - cap)).min(1.0);
        let along = ridge + (peak(i) - ridge) * (1.0 - r).powf(2.3);
        let q =
            ((e * bay * 0.5 - cap * (1.0 - g)).max(0.0) / (bay * 0.5 - cap * (1.0 - g))).min(1.0);
        valley + (along - valley) * (1.0 - q).powf(1.55 + 0.9 * (1.0 - g))
    };
    let (nu, nv) = match (s.near(), s.far()) {
        (true, _) => (12, 14),
        (_, true) => (4, 3),
        _ => (6, 8),
    };
    // Lines gather at the masts, where the cloth is steepest.
    let gather = |t: f32| t.signum() * t.abs().powf(1.5);
    let xs: Vec<f32> = (0..bays)
        .flat_map(|i| (0..nu).map(move |k| (i, k)))
        .map(|(i, k)| {
            let t = k as f32 / nu as f32 * 2.0 - 1.0;
            (i as f32 + 0.5 + gather(t) * 0.5) * bay - half_len
        })
        .chain([half_len])
        .collect();
    let half: Vec<f32> = (0..=nv)
        .map(|k| {
            let t = gather(k as f32 / nv as f32 * 2.0 - 1.0);
            mast + if t < 0.0 {
                t * mast
            } else {
                t * (reach - mast)
            }
        })
        .collect();
    let ys: Vec<f32> = half
        .iter()
        .rev()
        .map(|y| -y)
        .chain(half.iter().copied().skip(1))
        .collect();
    drape(s, cloth, &xs, &ys, |x, y| Vec3::new(-y, x, z(x, y)));
    for i in 0..bays {
        let y = (i as f32 + 0.5) * bay - half_len;
        let top = peak(i);
        for side in [-1.0, 1.0] {
            let foot = Vec3::new(side * mast, y, top - 0.4);
            let k = if s.far() { 5 } else { 14 };
            let up = if tall(i) {
                s.b.lathe(
                    s.p.glass(Glass::Shop),
                    foot,
                    &[(cap + 0.05, 0.0), (cap - 0.25, 1.9)],
                    k,
                );
                1.9
            } else {
                0.0
            };
            if s.far() {
                s.b.lathe(white, foot, &[(cap, up), (0.0, up + 2.8)], k);
                continue;
            }
            s.b.lathe(
                white,
                foot,
                &[
                    (cap + 0.15, up - 0.1),
                    (cap + 0.1, up + 0.3),
                    (1.35, up + 2.6),
                    (1.0, up + 2.8),
                    (0.0, up + 2.8),
                ],
                k,
            );
            s.b.tube(
                white,
                foot,
                foot + Vec3::Z * (up + 8.0),
                0.16,
                0.05,
                5,
                false,
            );
            s.b.tube(white, foot.with_z(13.0), foot, 0.45, 0.45, 8, false);
            let edge = Vec3::new(side * (half_w + 13.0), y, 16.3);
            let hem = Vec3::new(side * reach, y, z(y, reach));
            s.b.tube(white, hem, edge, 0.06, 0.06, 4, false);
        }
        if s.near() && i % 4 == 2 {
            s.lamp(Vec3::new(0.0, y, 18.0), [1.0, 0.94, 0.84], 9000.0, 60.0);
        }
    }
    // Lower tent that swoops over the south lobby from two masts.
    let deep = 40.0;
    let front = |x: f32, t: f32| {
        // `t` runs from the hall to the open edge; corners pull out.
        let v = x / 44.0;
        let y = -half_len + 3.0 - t * (deep - 9.0 * (1.0 - v * v));
        let mut h = 23.0 - 3.0 * t + 2.0 * v * v * (1.0 - t) - 7.5 * v.abs().powf(3.0) * t;
        for m in [-20.0f32, 20.0] {
            let d = Vec2::new((x - m) / 21.0, (t - 0.62) / 0.6).length();
            h = h.max(17.0 + 16.0 * (1.0 - d).max(0.0).powf(1.7));
        }
        Vec3::new(x, y, h)
    };
    let n = match s.detail {
        Detail::Near => 40,
        Detail::Middle => 12,
        Detail::Far => 6,
    };
    let us: Vec<f32> = (0..=n)
        .map(|i| (i as f32 / n as f32 * 2.0 - 1.0) * 44.0)
        .collect();
    let ts: Vec<f32> = (0..=n / 2)
        .map(|i| 1.0 - i as f32 / (n / 2) as f32)
        .collect();
    drape(s, cloth, &ts, &us, |t, x| front(x, t));
    for m in [-20.0f32, 20.0] {
        let p = front(m, 0.62);
        s.b.tube(white, p.with_z(0.0), p + Vec3::Z * 1.2, 0.5, 0.3, 8, true);
        let x = m * 2.2;
        let stake = Vec3::new(x * 1.08, p.y - 24.0, 0.0);
        s.b.tube(white, front(x, 1.0), stake, 0.12, 0.12, 5, false);
    }
    // Small tents along the curbs of the upper road.
    if !s.far() {
        let step = 11.0;
        let cones = (half_len * 2.0 / step) as i32;
        for side in [-1.0f32, 1.0] {
            for i in 0..cones {
                let c = Vec3::new(
                    side * (half_w + 32.0),
                    -half_len + (i as f32 + 0.5) * step,
                    13.0,
                );
                let square = plan(
                    &Frame::facing(c, 0.0),
                    [-step / 2.0, step / 2.0],
                    [-6.5, 6.5],
                );
                profile(
                    &mut s.b,
                    cloth,
                    &square,
                    13.0 + 4.6,
                    &[(1.0, 0.0), (0.62, 0.9), (0.32, 2.3), (0.1, 4.6)],
                );
                s.b.tube(white, c, c + Vec3::Z * 10.4, 0.12, 0.05, 5, false);
            }
        }
    }
    for (y, bearing) in [(-half_len, -FRAC_PI_2), (half_len, FRAC_PI_2)] {
        let g = Frame::facing(Vec3::new(0.0, y, 0.0), bearing);
        s.b.rect(
            s.p.glass(Glass::Blue),
            &g,
            -mast * 1.5,
            mast * 1.5,
            13.0,
            21.0,
            0.1,
        );
        s.b.rect(s.p.glass(Glass::Blue), &g, -mast, mast, 21.0, 25.0, 0.1);
        if !s.far() {
            for i in -6..=6i32 {
                let u = i as f32 * 5.0;
                let top = if i.abs() < 5 { 24.6 } else { 21.0 };
                lattice(
                    &mut s.b,
                    white,
                    g.at(u, 13.0, 0.2),
                    g.at(u, top, 0.2),
                    g.at(u, 13.0, 1.4),
                    g.at(u, top, 0.7),
                    6,
                    0.06,
                );
            }
        }
    }
}

/// Glass hotel whose roof dips between two crests, above the train station.
pub fn airport_hotel(s: &mut Stage) {
    // The hotel spans east to west across the terminal's south end.
    let f = Frame::facing(Vec3::ZERO, -FRAC_PI_2);
    let (half, d) = (94.0, 10.5);
    let n = if s.far() { 10 } else { 48 };
    let steel = s.tint(Surface::MetalPanel, 0x7f979f);
    let band = s.paint(0x23495e);
    let white = s.paint(0xf0f2f2);
    let glass = Skin::new(s.p.glass(Glass::Blue), kit::rgb(0x9fd2d6));
    let top = |u: f32| {
        const CREST: f32 = 0.45;
        let t = (u / half).abs();
        match t < CREST {
            true => 37.0 + 7.5 * (1.0 - (t / CREST * PI).cos()),
            false => 52.0 - 3.0 * ((t - CREST) / (1.0 - CREST)).powf(1.5),
        }
    };
    // Both ends lean out over the ground.
    let lean = |u: f32, v: f32| {
        let end = ((u.abs() - 64.0) / (half - 64.0)).max(0.0);
        u - u.signum() * end * 13.0 * (1.0 - v / top(u))
    };
    let low = |u: f32| if u.abs() < 26.0 { 15.0 } else { 0.0 };
    let bow = |u: f32| 6.0 * (1.0 - (u / half).powi(2));
    let us: Vec<f32> = (0..=n)
        .map(|i| -half + half * 2.0 * i as f32 / n as f32)
        .collect();
    let story = 3.4;
    for w in us.windows(2) {
        let (a, z) = (w[0], w[1]);
        let mid = (a + z) / 2.0;
        for side in [1.0f32, -1.0] {
            let p = |u: f32, v: f32, k: f32| f.at(lean(u, v), v, side * d + bow(u) + side * k);
            let q = |v0: [f32; 2], v1: [f32; 2], k: f32| {
                let q = [
                    p(a, v0[0], k),
                    p(z, v0[1], k),
                    p(z, v1[1], k),
                    p(a, v1[0], k),
                ];
                if side > 0.0 {
                    q
                } else {
                    [q[1], q[0], q[3], q[2]]
                }
            };
            let (z0, z1) = (low(mid), [top(a), top(z)]);
            // Rooms behind blue glass, in room-sized panes.
            let uv = |u: f32, v: f32| Vec2::new((u + half) / 4.0, v / story);
            let (ua, uz) = if side > 0.0 { (a, z) } else { (z, a) };
            let (ta, tz) = (top(ua), top(uz));
            s.b.quad_uv(
                glass,
                q([z0, z0], z1, 0.0),
                [uv(ua, z0), uv(uz, z0), uv(uz, tz), uv(ua, ta)],
            );
            if !s.far() {
                // Blue glass covers the slabs, and whole strips between the
                // groups of rooms.
                let t = mid.abs() / half;
                let strip = (0.31..0.41).contains(&t) || (0.63..0.79).contains(&t);
                let floors = ((z1[0].min(z1[1]) - 1.4) / story) as u32;
                for i in (z0 / story) as u32..=floors {
                    let v = i as f32 * story;
                    let high = v + if strip { story } else { 1.4 };
                    let high = [high.min(z1[0]), high.min(z1[1])];
                    s.b.quad(band, q([v, v], high, 0.12));
                }
            }
        }
        // Roof and its white edge, lit at night.
        let r = |u: f32, k: f32, v: f32| f.at(u, top(u) + v, k * (d + 0.9) + bow(u));
        s.b.quad(
            white,
            [
                r(a, 1.0, 0.5),
                r(z, 1.0, 0.5),
                r(z, -1.0, 0.5),
                r(a, -1.0, 0.5),
            ],
        );
        let line = s.m.glow(Glow::White);
        for (k, flip) in [(1.0, false), (-1.0, true)] {
            let mut q = [r(a, k, -0.7), r(z, k, -0.7), r(z, k, 0.5), r(a, k, 0.5)];
            let mut e = [r(a, k, -0.25), r(z, k, -0.25), r(z, k, 0.05), r(a, k, 0.05)];
            for p in &mut e {
                *p += f.n * k * 0.05;
            }
            if flip {
                q = [q[1], q[0], q[3], q[2]];
                e = [e[1], e[0], e[3], e[2]];
            }
            s.b.quad(white, q);
            s.b.quad(line, e);
        }
        if low(mid) > 0.0 {
            s.b.quad(
                steel,
                [
                    r(z, 1.0, 15.0 - top(z)),
                    r(a, 1.0, 15.0 - top(a)),
                    r(a, -1.0, 15.0 - top(a)),
                    r(z, -1.0, 15.0 - top(z)),
                ],
            );
        }
    }
    for u in [-half, half] {
        let at = |v: f32, k: f32| f.at(lean(u, v), v, k * u.signum() * d);
        let q = [
            at(0.0, 1.0),
            at(0.0, -1.0),
            at(top(u), -1.0),
            at(top(u), 1.0),
        ];
        s.b.quad(steel, q);
    }
    // Slab edges where the building opens for the plaza.
    let concrete = s.tint(Surface::ConcretePanel, 0xc4c0b4);
    for u in [-26.0f32, 26.0] {
        let g = f
            .moved(u, 0.0, 0.0)
            .turned(if u < 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 });
        s.b.rect(concrete, &g, -d - 6.0, d + 6.0, 0.0, 15.0, 0.02);
    }
    neon::letters(
        s,
        &f,
        [-half * 0.8, 44.5, d + 3.0],
        Font::Sans,
        3.2,
        Some(Glow::White),
        0xffffff,
        "WESTIN",
    );
    // Steel diagrid over the tracks to the south, glazed along the crown, with
    // a mouth that leans out.
    let (ribs, turns) = if s.far() { (4, 8) } else { (14, 16) };
    let arc = |i: u32, k: u32| {
        let y = i as f32 / ribs as f32;
        let (sin, cos) = (k as f32 / turns as f32 * PI).sin_cos();
        let w = 19.0 - 2.5 * y;
        let lean = 10.0 * sin * y;
        f.at(
            -cos * w,
            1.0 + sin * (18.0 - 3.0 * y),
            12.0 + y * 62.0 + lean,
        )
    };
    let gray = s.paint(0x868e92);
    let r = if s.far() { 0.35 } else { 0.17 };
    for i in 0..ribs {
        for k in 0..turns {
            let q = [arc(i + 1, k), arc(i + 1, k + 1), arc(i, k + 1), arc(i, k)];
            if (3..13).contains(&(k * 16 / turns)) {
                s.b.quad(s.p.clear, q);
            }
            let (a, z) = if (i + k) % 2 == 0 {
                (q[0], q[2])
            } else {
                (q[1], q[3])
            };
            s.b.tube(gray, a, z, r, r, 4, false);
            if s.near() {
                s.b.tube(gray, q[3], q[2], 0.09, 0.09, 4, false);
            }
        }
    }
    for i in [0, ribs] {
        let rim: Vec<Vec3> = (0..=turns).map(|k| arc(i, k)).collect();
        s.b.pipe(gray, &rim, 0.55, if s.near() { 8 } else { 4 });
    }
    if s.near() {
        for i in 0..4 {
            s.lamp(
                f.at(0.0, 13.0, 24.0 + i as f32 * 16.0),
                [1.0, 0.97, 0.92],
                2500.0,
                30.0,
            );
        }
    }
}

/// Clock and bell tower at City Hall.
pub fn bell_tower(s: &mut Stage) {
    let stone = solid("Stone", "c7b594");
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let trim = s.tint(Surface::Stone, 0xe0d4b8);
    let green = s.tint(Surface::MetalPanel, 0x5d7f70);
    let r = 3.6;
    for u in [-1.0f32, 1.0] {
        for d in [-1.0f32, 1.0] {
            let m = f.moved(u * (r - 0.9), 0.0, d * (r - 0.9));
            s.block(&stone, &m, [-0.9, 0.9], [0.0, 30.0], [-0.9, 0.9]);
        }
    }
    s.block(
        &stone,
        &f,
        [-r + 0.5, r - 0.5],
        [5.0, 21.0],
        [-r + 0.5, r - 0.5],
    );
    for q in 0..4 {
        let g = f.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, r);
        s.b.bar(trim, &g, -r - 0.3, r + 0.3, 20.6, 21.6, -1.2, 0.3, 0);
        s.b.bar(trim, &g, -r - 0.3, r + 0.3, 29.4, 30.8, -1.2, 0.3, 0);
        clock(s, &g.moved(0.0, 0.0, -0.5), 0.0, 17.6, 1.9, 0.1, true);
        arched_panel(
            &mut s.b,
            s.p.glass(Glass::Dark).into(),
            &g.moved(0.0, 0.0, -0.5),
            [0.0, 6.0],
            2.2,
            13.0,
            0.05,
            8,
        );
    }
    s.b.lathe(
        s.p.copper,
        Vec3::ZERO,
        &[(1.4, 23.6), (1.2, 24.0), (0.9, 25.4), (0.3, 26.0)],
        s.sides(1.4),
    );
    super::massing::profile(
        &mut s.b,
        green,
        &plan(&f, [-r - 0.5, r + 0.5], [-r - 0.5, r + 0.5]),
        30.8,
        &[(1.0, 0.0), (0.4, 4.6), (0.0, 9.2)],
    );
    if s.near() {
        s.lamp(Vec3::Z * 23.0, [1.0, 0.85, 0.6], 900.0, 18.0);
    }
}

/// Steel tank on legs with a conical roof.
pub fn water_tower(s: &mut Stage, foot: Vec3, legs: f32, r: f32, h: f32, color: u32, text: &str) {
    let skin = s.paint(color);
    let steel = s.paint(0x5a5d5e);
    let n = if s.far() { 1 } else { 3 };
    lattice_tower(&mut s.b, steel, foot, legs, [r * 1.7, r * 1.4], n, 0.1);
    let k = s.sides(r);
    s.b.lathe(
        skin,
        foot,
        &[
            (r * 0.3, legs - r * 0.4),
            (r, legs),
            (r, legs + h),
            (r * 1.05, legs + h),
            (0.0, legs + h + r * 0.55),
        ],
        k,
    );
    s.b.tube(steel, foot, foot + Vec3::Z * legs, 0.25, 0.25, 6, false);
    if !text.is_empty() {
        for q in 0..2 {
            let g = Frame::facing(foot, q as f32 * PI + 0.8).moved(0.0, 0.0, r);
            sign(
                s,
                &g,
                [0.0, legs + h * 0.35, 0.12],
                Font::Sans,
                h * 0.3,
                0x2a2c2e,
                text,
            );
        }
    }
}

/// Metal-clad elevator with a stepped headhouse.
pub fn grain_elevator(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, depth) = s.side(&ring, 90.0);
    let tin = Finish {
        roof: Some("8f9294".into()),
        ..solid("MetalCorrugated", "a9abaa")
    };
    let (w, d) = (half.min(7.0), depth.min(12.0));
    s.volume(
        &tin,
        &plan(&f, [-w, w], [-d, 0.0]),
        [0.0, 15.5],
        RoofShape::Gabled,
        3.0,
    );
    s.volume(
        &tin,
        &plan(&f, [-w * 0.45, w * 0.45], [-d * 0.95, -d * 0.05]),
        [11.0, 20.5],
        RoofShape::Gabled,
        1.8,
    );
    s.volume(
        &tin,
        &plan(&f, [w, w + 5.0], [-d * 0.9, -d * 0.1]),
        [0.0, 5.5],
        RoofShape::Gabled,
        1.6,
    );
    sign(
        s,
        &f,
        [0.0, 9.6, 0.05],
        Font::Sans,
        0.95,
        0x3a3a3a,
        "EASTLAKE",
    );
    sign(
        s,
        &f,
        [0.0, 8.2, 0.05],
        Font::Sans,
        0.75,
        0x3a3a3a,
        "FARMERS CO-OP",
    );
}

/// Brick ruin with a row of concrete silos.
pub fn sugar_mill(s: &mut Stage) {
    let brick = Finish {
        pattern: Pattern::Grid,
        surface: "BrickRed".into(),
        color: "8a4a38".into(),
        bay: 4.5,
        story: 5.0,
        window: [1.8, 3.0],
        glass: "Dark".into(),
        ..Finish::default()
    };
    for (i, h) in [19.0, 11.0].into_iter().enumerate() {
        if i < s.massing.site.len() {
            let ring = s.footprint(i);
            s.volume(&brick, &ring, [0.0, h], RoofShape::Flat, 0.0);
        }
    }
    let (f, half, _) = s.side(&s.footprint(0), 90.0);
    let conc = s.tint(Surface::ConcreteWall, 0xc3beb2);
    let k = s.sides(6.0);
    for i in 0..4 {
        let c = f.at(half * 0.2 + i as f32 * 12.4, 0.0, 14.0);
        s.b.lathe(conc, c, &[(6.0, -2.0), (6.0, 36.0), (0.0, 37.2)], k);
    }
    s.block(
        &solid("ConcreteWall", "b8b3a8"),
        &f,
        [half * 0.2 - 4.0, half * 0.2 + 41.0],
        [36.0, 40.0],
        [11.0, 17.0],
    );
}

/// Gravity dam: a crest over the reservoir, and a face that flares down to the
/// creek.
pub fn barker_dam(s: &mut Stage) {
    const CREST: f32 = 4.6;
    let line = s.trace(0);
    let [first, .., last] = line[..] else { return };
    let mid = first.midpoint(last);
    let out = (last - first).perp().normalize();
    // The model stands level with the water, not with the ground below.
    let water = s.ground(mid - out * 70.0);
    let top = water + 2.1;
    // Depth below the crest, and how far the face reaches out.
    let rows: &[f32] = match s.detail {
        Detail::Near => &[
            0.0, 0.7, 0.71, 4.0, 8.0, 12.0, 17.0, 23.0, 30.0, 38.0, 46.0, 54.0,
        ],
        Detail::Middle => &[0.0, 0.7, 0.71, 6.0, 12.0, 20.0, 32.0, 54.0],
        Detail::Far => &[0.0, 7.0, 25.0, 54.0],
    };
    let reach = |d: f32| {
        // A lip runs along the crest.
        let lip = if d < 0.705 { 0.35 } else { 0.0 };
        let t = (d - 4.0).max(0.0);
        CREST + lip + 0.46 * t * (t / (t + 7.0))
    };
    let pitch = [3.4, 10.0, 40.0][s.detail as usize];
    let mut points: Vec<Vec2> = Vec::new();
    for w in line.windows(2) {
        let n = (w[0].distance(w[1]) / pitch).ceil().max(1.0) as usize;
        points.extend((0..n).map(|k| w[0].lerp(w[1], k as f32 / n as f32)));
    }
    points.push(last);
    let conc = s.m.tint(Surface::ConcreteWall, kit::rgb(0xffffff)).mat;
    // Lifts of the formwork, and streaks where water ran down.
    let color = |i: usize, d: f32| {
        let mut r = Rng::new(i as u64 / 2 * 31 + 5);
        let streak = r.range(0.0, 1.0).powi(2) * (1.0 - d / 80.0);
        let lift = 0.94 + 0.06 * ((d / 1.5).floor() * 2.4).sin();
        let k = (0.80 - 0.26 * streak) * lift;
        let warm = 0.02 + 0.03 * streak;
        [k + warm, k, k - warm, 1.0].map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8)
    };
    let at = |p: Vec2, w: f32, z: f32| (p + out * w).extend(z);
    for (i, w) in points.windows(2).enumerate() {
        let (a, b) = (w[1], w[0]);
        // The spillway is a lower stretch near the south end.
        let along = (a - first).length() / first.distance(last);
        let notch = (0.80..0.93).contains(&along);
        let top = if notch { water + 0.35 } else { top };
        for r in rows.windows(2) {
            let (d0, d1) = (r[0], r[1]);
            s.b.quad(
                Skin::new(conc, color(i, d1)),
                [
                    at(a, reach(d1), top - d1),
                    at(b, reach(d1), top - d1),
                    at(b, reach(d0), top - d0),
                    at(a, reach(d0), top - d0),
                ],
            );
        }
        let walk = Skin::new(conc, [205, 201, 193, 255]);
        let lip = reach(0.0);
        s.b.quad(
            walk,
            [
                at(a, 0.0, top),
                at(a, lip, top),
                at(b, lip, top),
                at(b, 0.0, top),
            ],
        );
        s.b.quad(
            Skin::new(conc, color(i, 1.0)),
            [
                at(b, 0.0, top - 9.0),
                at(a, 0.0, top - 9.0),
                at(a, 0.0, top),
                at(b, 0.0, top),
            ],
        );
        if s.far() {
            continue;
        }
        if notch {
            // Footbridge over the spilling water.
            let z = water + 2.1;
            let deck = s.tint(Surface::MetalGalvanized, 0x9aa09e);
            s.b.quad(
                deck,
                [at(a, 0.6, z), at(a, 2.0, z), at(b, 2.0, z), at(b, 0.6, z)],
            );
            s.b.quad(
                deck,
                [
                    at(b, 0.6, z - 0.2),
                    at(b, 2.0, z - 0.2),
                    at(a, 2.0, z - 0.2),
                    at(a, 0.6, z - 0.2),
                ],
            );
            for o in [0.6, 2.0] {
                railing(s, at(a, o, z), at(b, o, z));
            }
        } else {
            for o in [0.15, CREST + 0.2] {
                railing(s, at(a, o, top), at(b, o, top));
            }
        }
    }
    // Gatehouse over the intake.
    let house = solid("ConcretePanel", "b9b2a2");
    let c = first.lerp(last, 0.70) + out * 0.4;
    let f = Frame::facing(c.extend(top), out.to_angle());
    s.block(&house, &f, [-2.3, 2.3], [0.0, 3.1], [-1.7, 1.7]);
}

/// Brewhouse blocks and silos that fill the canyon mouth.
pub fn brewery(s: &mut Stage) {
    let white = Finish {
        roof: Some("b9b7b0".into()),
        ..solid("ConcretePanel", "b3b0a6")
    };
    let gray = Finish {
        roof: Some("a9a8a4".into()),
        ..solid("MetalPanel", "9fa09c")
    };
    let ring = s.footprint(0);
    let (c, axis, half) = kit::bounding_box(&ring);
    let f = Frame::facing(c.extend(0.0), (-axis.perp()).y.atan2((-axis.perp()).x));
    s.volume(&white, &ring, [0.0, 15.0], RoofShape::Flat, 0.0);
    let l = half.x;
    // Taller blocks stepping along the creek.
    for (u0, u1, h, d0, d1, g) in [
        (-0.62, -0.4, 34.0, -0.35, 0.3, false),
        (-0.36, -0.2, 27.0, -0.4, 0.35, true),
        (-0.16, 0.08, 45.0, -0.3, 0.3, false),
        (0.12, 0.34, 30.0, -0.4, 0.2, true),
        (0.4, 0.66, 23.0, -0.35, 0.35, false),
    ] {
        let fin = if g { &gray } else { &white };
        s.block(
            fin,
            &f,
            [u0 * l, u1 * l],
            [14.0, h],
            [d0 * half.y, d1 * half.y],
        );
        let face = f.moved(0.0, 0.0, d1 * half.y);
        let n = if s.far() { 0 } else { 5 };
        for i in 0..n {
            let u = (u0 + (u1 - u0) * (i as f32 + 0.5) / n as f32) * l;
            s.b.rect(
                s.p.glass(Glass::Dark),
                &face,
                u - 1.4,
                u + 1.4,
                h - 5.0,
                h - 3.2,
                0.05,
            );
        }
    }
    if s.massing.site.len() > 1 {
        let ring = s.footprint(1);
        s.volume(&white, &ring, [0.0, 19.0], RoofShape::Flat, 0.0);
    }
    let steel = Skin::from(s.p.steel);
    let k = s.sides(3.5);
    for i in 0..10 {
        let c = f.at(
            l * 0.7 + (i / 2) as f32 * 8.0,
            0.0,
            if i % 2 == 0 { -4.0 } else { 4.0 },
        );
        s.b.lathe(steel, c, &[(3.5, 0.0), (3.5, 21.0), (0.0, 23.0)], k);
    }
    for (u, h) in [(-0.3, 56.0), (0.2, 50.0)] {
        let foot = f.at(u * l, 14.0, -half.y * 0.2);
        s.b.tube(
            s.tint(Surface::MetalGalvanized, 0xb0b2b0),
            foot,
            foot.with_z(h),
            1.1,
            1.0,
            k.min(14),
            true,
        );
    }
    // Mural on the tall block, seen from downtown Golden and from the G Line.
    let mural = s.m.picture("coors", super::art::brewery_mural);
    let south = f.moved(-0.04 * l, 0.0, 0.3 * half.y);
    let west = f.moved(-0.16 * l, 0.0, 0.0).turned(-FRAC_PI_2);
    for (g, w) in [(south, 0.12 * l), (west, 0.3 * half.y)] {
        let w = w.min(24.0);
        let h = w * 0.75;
        s.b.picture(
            mural,
            &g,
            [-w, w, 43.0 - h, 43.0],
            0.1,
            [0.0, 0.0, 1.0, 1.0],
        );
        neon::letters(
            s,
            &g,
            [-0.1 * w, 43.0 - h * 0.62, 0.3],
            Font::Script,
            h * 0.36,
            None,
            0xc02028,
            "Coors",
        );
        if s.near() {
            s.floodlight(g.at(0.0, 15.0, 16.0), g.at(0.0, 36.0, 0.0), 14_000.0);
        }
    }
}

/// Lattice of broadcast masts on the crest, with rows of red beacons.
pub fn antenna_farm(s: &mut Stage) {
    let red = s.paint(0xc23a2c);
    let white = s.paint(0xe9e9e6);
    let beacon = s.m.glow(Glow::Beacon);
    for (x, y, h) in [
        (-40.0, 20.0, 255.0),
        (120.0, -90.0, 110.0),
        (-160.0, -140.0, 150.0),
        (60.0, 170.0, 95.0),
        (-240.0, 90.0, 120.0),
        (210.0, 60.0, 80.0),
        (-90.0, 230.0, 70.0),
    ] {
        let p = Vec2::new(x, y);
        let g = s.ground(p);
        let bands = 7;
        let w = if h > 200.0 { 9.0 } else { 3.0 };
        let taper = |t: f32| w * (1.0 - t).max(0.12);
        for i in 0..bands {
            let (t0, t1) = (i as f32 / bands as f32, (i + 1) as f32 / bands as f32);
            let skin = if i % 2 == 0 { red } else { white };
            let foot = p.extend(g + h * t0);
            let seg = h * (t1 - t0);
            if s.far() {
                s.b.tube(
                    skin,
                    foot,
                    foot + Vec3::Z * seg,
                    taper(t0) * 0.3,
                    taper(t1) * 0.3,
                    3,
                    false,
                );
            } else {
                let n = if s.near() { (seg / 6.0) as u32 + 1 } else { 2 };
                lattice_tower(&mut s.b, skin, foot, seg, [taper(t0), taper(t1)], n, 0.14);
            }
            if i % 2 == 1 {
                // Sized to stay visible from the plains.
                s.b.sphere(
                    beacon,
                    foot + Vec3::Z * seg,
                    if s.near() { 0.5 } else { 1.4 },
                    5,
                );
            }
        }
        s.b.tube(
            white,
            p.extend(g + h),
            p.extend(g + h * 1.06),
            0.15,
            0.1,
            4,
            true,
        );
    }
}

/// Smooth two-sided cloth over a grid of parameters.
fn drape(s: &mut Stage, skin: Skin, us: &[f32], vs: &[f32], p: impl Fn(f32, f32) -> Vec3) {
    let base = s.b.vertex_count() as u32;
    let e = 0.05;
    for &u in us {
        for &v in vs {
            // One-sided differences at the ends stay on the cloth.
            let (u1, v1) = (
                if u + e > us[us.len() - 1].max(us[0]) {
                    -e
                } else {
                    e
                },
                if v + e > vs[vs.len() - 1] { -e } else { e },
            );
            let at = p(u, v);
            let du = (p(u + u1, v) - at) / u1;
            let dv = (p(u, v + v1) - at) / v1;
            let mut n = du.cross(dv).normalize_or(Vec3::Z);
            if n.z < 0.0 {
                n = -n;
            }
            let t = dv.normalize_or(Vec3::X);
            s.b.vertex(at, n, t.extend(1.0), Vec2::new(u, v), skin.color);
        }
    }
    let w = vs.len() as u32;
    let mut idx = Vec::new();
    let flip = {
        let (a, b, c) = (p(us[0], vs[0]), p(us[1], vs[0]), p(us[0], vs[1]));
        (b - a).cross(c - a).z < 0.0
    };
    for i in 0..us.len() as u32 - 1 {
        for k in 0..w - 1 {
            let a = base + i * w + k;
            let q = if flip {
                [a, a + 1, a + w + 1, a + w]
            } else {
                [a, a + w, a + w + 1, a + 1]
            };
            idx.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
        }
    }
    s.b.indices(skin.mat, &idx);
}
