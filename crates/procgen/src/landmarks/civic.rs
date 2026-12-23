//! Public buildings, museums, and churches.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::forms::{
    arch, arched_panel, archivolt, clock, colonnade, colorado_flag, column, lattice, pediment,
    ring_of_columns, stairs, us_flag,
};
use super::massing::{RoofShape, profile};
use super::neon;
use super::stage::{Stage, circle, plan};
use super::style::{Finish, Glow, Pattern};
use crate::kit::{self, Frame, Skin, skip};
use crate::palette::{Font, Glass, Lamp, Text};

fn solid(surface: &str, color: &str) -> Finish {
    Finish {
        pattern: Pattern::Solid,
        surface: surface.into(),
        color: color.into(),
        ..Finish::default()
    }
}

/// Text on a wall, centered.
pub fn sign(s: &mut Stage, f: &Frame, at: [f32; 3], font: Font, h: f32, color: u32, text: &str) {
    if !s.far() {
        let style = Text::new(font, h, kit::rgb(color));
        s.p.write(&mut s.b, f, style, at, text);
    }
}

/// Round-headed window: molding, reveal shadow, glass, and glazing bars.
#[allow(clippy::too_many_arguments)]
pub fn arched_window(
    s: &mut Stage,
    f: &Frame,
    stone: Skin,
    u: f32,
    [v0, spring]: [f32; 2],
    width: f32,
    trim: f32,
    bars: u32,
) {
    let n = if s.near() { 14 } else { 8 };
    let glass = Skin::from(s.p.glass(Glass::Office));
    let r = width / 2.0;
    arched_panel(&mut s.b, glass, f, [u, v0], width, spring, 0.02, n);
    if s.far() {
        return;
    }
    archivolt(
        &mut s.b,
        stone,
        f,
        [u, v0],
        width,
        spring,
        trim,
        [0.0, 0.25],
        n,
    );
    if !s.near() {
        return;
    }
    let bar = s.paint(0x2c2a28);
    for i in 1..bars {
        let x = -r + width * i as f32 / bars as f32;
        let top = spring + (r * r - x * x).max(0.0).sqrt();
        s.b.bar(
            bar,
            f,
            u + x - 0.04,
            u + x + 0.04,
            v0,
            top,
            0.0,
            0.08,
            skip::BACK,
        );
    }
    let rows = ((spring - v0) / 1.3) as u32;
    for i in 1..=rows {
        let y = v0 + (spring - v0) * i as f32 / rows as f32;
        s.b.bar(
            bar,
            f,
            u - r,
            u + r,
            y - 0.04,
            y + 0.04,
            0.0,
            0.07,
            skip::BACK,
        );
    }
}

pub fn union_station(s: &mut Stage) {
    // The surveyed volumes cover the wings; the center block is rebuilt.
    s.parts(|p| p.top() < 19.0);
    let ring = s.footprint(0);
    let stone = s.finish("body");
    let trim = s.tint(Surface::Stone, 0xd9cfba);
    for bearing in [135.0, 315.0] {
        let (f, _, depth) = s.side(&ring, bearing);
        if bearing == 135.0 {
            // Main hall between two broad piers.
            let wall = Finish {
                roof: stone.roof.clone(),
                ..solid("Stone", "cfc5b0")
            };
            s.block(&wall, &f, [-20.0, 20.0], [0.0, 19.6], [-depth, 0.0]);
            for u in [-24.5, 24.5] {
                s.block(
                    &wall,
                    &f,
                    [u - 5.2, u + 5.2],
                    [0.0, 21.2],
                    [-depth - 0.6, 0.8],
                );
            }
        }
        let front = f.moved(0.0, 0.0, if bearing == 135.0 { 0.0 } else { 0.05 });
        for u in [-11.0, 0.0, 11.0] {
            arched_window(s, &front, trim, u, [5.2, 11.4], 6.6, 1.5, 7);
        }
        let c = 19.6;
        for (z, d, h) in [(c - 1.7, 0.5, 0.5), (c - 0.7, 1.1, 0.7), (4.2, 0.35, 0.5)] {
            s.b.bar(trim, &front, -19.8, 19.8, z, z + h, 0.0, d, skip::BACK);
            for u in [-24.5, 24.5] {
                let g = front.moved(u, 0.0, 0.8);
                s.b.bar(
                    trim,
                    &g,
                    -5.4,
                    5.4,
                    z + 1.6,
                    z + 1.6 + h,
                    0.0,
                    d,
                    skip::BACK,
                );
            }
        }
        // Tall panels with a wreath and garlands on the piers.
        for u in [-24.5, 24.5] {
            let g = front.moved(u, 0.0, 0.8);
            arched_window(s, &g, trim, 0.0, [5.5, 11.0], 2.4, 0.5, 3);
            s.b.disc(trim, g.at(0.0, 15.6, 0.3), g.n, 1.1, 14);
            if s.near() {
                for k in 0..12 {
                    let v = 1.0 + k as f32 * 1.7;
                    s.b.bar(
                        trim,
                        &g,
                        -5.3,
                        5.3,
                        v,
                        v + 0.12,
                        0.0,
                        0.06,
                        skip::BACK | skip::ENDS,
                    );
                }
            }
        }
        sign(
            s,
            &front,
            [0.0, 16.4, 0.05],
            Font::Sans,
            1.0,
            0x6a6252,
            "UNION STATION",
        );
        // Clock in an arched aedicule above the cornice.
        let top = front.moved(0.0, c, -0.6);
        s.b.bar(trim, &top, -3.2, 3.2, 0.0, 3.0, -1.0, 0.4, 0);
        arched_panel(&mut s.b, trim, &top, [0.0, 3.0], 6.4, 3.0, 0.4, 16);
        arched_panel(
            &mut s.b,
            trim,
            &top.flipped(),
            [0.0, 0.0],
            6.4,
            3.0,
            1.0,
            16,
        );
        clock(s, &top, 0.0, 3.0, 1.55, 0.46, true);
        roof_sign(s, &top);
        canopy(s, &f, bearing == 135.0);
    }
    if s.near() {
        let (f, _, _) = s.side(&ring, 135.0);
        us_flag(s, f.at(0.0, 0.0, 14.0), 16.0);
    }
}

/// "UNION STATION" in an arc over "TRAVEL by TRAIN", in orange neon.
fn roof_sign(s: &mut Stage, f: &Frame) {
    if s.far() {
        let mat = s.m.glow(Glow::Orange);
        for i in 0..10 {
            let a = 0.32 * PI + 0.36 * PI * i as f32 / 10.0;
            let (x, y) = (a.cos() * 22.0, a.sin() * 22.0 - 15.0);
            s.b.rect(mat, f, x - 1.0, x + 1.0, y, y + 1.0, 0.8);
        }
        return;
    }
    let steel = s.paint(0x3a3a38);
    let (r, h) = (24.0, 2.6);
    let text = "UNION STATION";
    let n = text.len();
    let spread = 0.88;
    for (i, c) in text.chars().enumerate() {
        let a = spread * (0.5 - (i as f32 + 0.5) / n as f32);
        let at = f.at(-a.sin() * r, a.cos() * r - 17.4, 0.8);
        // Letters stay upright along the arc's tangent.
        let g = Frame {
            o: at,
            r: f.r * a.cos() + f.up * a.sin(),
            up: f.up * a.cos() - f.r * a.sin(),
            n: f.n,
        };
        if c != ' ' {
            tube_letter(s, &g, h, c);
        }
    }
    let low = f.moved(0.0, 0.4, 0.8);
    for (u, t) in [(-9.0, "TRAVEL"), (8.2, "TRAIN")] {
        let w = neon::width(t, 1.9);
        let mut x = u - w / 2.0;
        for c in t.chars() {
            tube_letter(s, &low.moved(x + 0.6, 0.0, 0.0), 1.9, c);
            x += 1.9 * 5.6 / 6.0;
        }
    }
    neon::write(s, &low, [3.2, 0.3, 0.15], 0.9, Glow::Orange, "BY");
    // Scaffold behind.
    let arc: Vec<Vec3> = (0..=16)
        .map(|i| {
            let a = spread * 0.52 * (1.0 - i as f32 / 8.0);
            f.at(-a.sin() * (r - 0.3), a.cos() * (r - 0.3) - 17.4, 0.5)
        })
        .collect();
    s.b.pipe(steel, &arc, 0.07, 4);
    for p in arc.iter().step_by(2) {
        s.b.tube(
            steel,
            p.with_z(f.o.z),
            *p + Vec3::Z * 2.0,
            0.05,
            0.05,
            4,
            false,
        );
        s.b.tube(steel, p.with_z(f.o.z) - f.n * 2.2, *p, 0.05, 0.05, 4, false);
    }
}

/// Painted channel letter with a neon tube inside.
fn tube_letter(s: &mut Stage, f: &Frame, h: f32, c: char) {
    let text = c.to_string();
    let w = s.p.text_width(Font::Sans, h, &text);
    let _ = w;
    neon::letters(
        s,
        f,
        [0.0, 0.0, 0.0],
        Font::Sans,
        h * 1.04,
        None,
        0xd8501c,
        &text,
    );
    neon::letters(
        s,
        &f.flipped(),
        [0.0, 0.0, 0.1],
        Font::Sans,
        h * 1.04,
        None,
        0x5a2a18,
        &text,
    );
    neon::write(s, f, [0.0, h * 0.05, 0.12], h * 0.9, Glow::Orange, &text);
}

/// Dark iron canopy along the front.
fn canopy(s: &mut Stage, f: &Frame, street: bool) {
    let iron = s.paint(0x23282a);
    let (half, z, out) = if street {
        (30.0, 4.6, 5.5)
    } else {
        (30.0, 4.6, 4.0)
    };
    s.b.bar(iron, f, -half, half, z, z + 0.25, 0.0, out, skip::BACK);
    s.b.bar(iron, f, -half, half, z - 0.25, z + 0.9, out - 0.15, out, 0);
    if s.near() {
        for i in 0..60 {
            let u = -half + half * 2.0 * (i as f32 + 0.5) / 60.0;
            s.b.disc(iron, f.at(u, z + 0.95, out - 0.05), f.n, 0.2, 6);
        }
        let warm = s.p.lamp(Lamp::Warm);
        for i in 0..12 {
            let u = -half + half * 2.0 * (i as f32 + 0.5) / 12.0;
            s.b.cuboid(
                warm,
                f.at(u, z - 0.12, out * 0.5) - 0.1,
                f.at(u, z - 0.02, out * 0.5) + 0.1,
            );
            if i % 3 == 1 {
                s.lamp(f.at(u, z - 0.4, out * 0.5), Glow::Bulb.color(), 260.0, 14.0);
            }
        }
    }
    if !s.far() {
        for i in 0..11 {
            let u = -half + 0.5 + (half * 2.0 - 1.0) * i as f32 / 10.0;
            s.b.tube(
                iron,
                f.at(u, 0.0, out - 0.4),
                f.at(u, z, out - 0.4),
                0.09,
                0.07,
                6,
                false,
            );
        }
    }
}

/// White fabric over the rail platforms: high at the ends, low in the
/// middle, and open to the sky along the center.
pub fn train_hall(s: &mut Stage) {
    let ring = s.footprint(0);
    let (c, axis, half) = kit::bounding_box(&ring);
    let across = axis.perp();
    let steel = s.paint(0xeef0f0);
    let cloth = Skin::from(s.m.membrane);
    let n = if s.far() { 8 } else { 22 };
    let m = if s.far() { 5 } else { 12 };
    let (lx, ly) = (half.x, half.y);
    // Height of the spine and the edges at `t` in -1..1 along the platforms.
    let spine = |t: f32| 8.5 + 12.5 * t.abs().powf(1.6);
    let edge = |t: f32| 5.0 + 2.5 * t * t;
    let at = |i: u32, k: u32, side: f32| {
        let t = i as f32 / n as f32 * 2.0 - 1.0;
        let v = k as f32 / m as f32;
        // The center opening is widest at the middle.
        let open = 0.05 + 0.22 * (1.0 - t * t);
        let y = side * (1.0 - v * (1.0 - open)) * ly;
        let lift = (v * FRAC_PI_2).sin();
        let z = edge(t) + (spine(t) - edge(t)) * lift;
        (c + axis * t * lx + across * y).extend(z)
    };
    for side in [-1.0, 1.0] {
        for i in 0..n {
            for k in 0..m {
                let q = [
                    at(i, k, side),
                    at(i + 1, k, side),
                    at(i + 1, k + 1, side),
                    at(i, k + 1, side),
                ];
                let q = if side < 0.0 {
                    q
                } else {
                    [q[3], q[2], q[1], q[0]]
                };
                s.b.quad(cloth, q);
            }
        }
        if s.far() {
            continue;
        }
        for i in (0..=n).step_by(2) {
            let rib: Vec<Vec3> = (0..=m).map(|k| at(i, k, side) - Vec3::Z * 0.35).collect();
            s.b.pipe(steel, &rib, 0.2, 6);
            let foot = rib[0].with_z(0.0);
            s.b.tube(steel, foot, rib[0], 0.28, 0.2, 8, false);
        }
        let rim: Vec<Vec3> = (0..=n).map(|i| at(i, m, side)).collect();
        s.b.pipe(steel, &rim, 0.16, 6);
    }
    if s.near() {
        for i in (1..n).step_by(4) {
            let p = at(i, m / 2, 1.0);
            s.lamp(p.with_z(5.0), [1.0, 0.97, 0.92], 900.0, 25.0);
        }
    }
}

pub fn dandf_tower(s: &mut Stage) {
    let ring = s.footprint(0);
    let (c, axis, half) = kit::bounding_box(&ring);
    let w = half.y.min(half.x).min(6.3);
    let brick = s.finish("body");
    let trim = s.tint(Surface::Stone, 0xe6dcc6);
    let square = |k: f32| -> Vec<Vec2> {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| c + (axis * x + axis.perp() * y) * w * k)
            .into()
    };
    let shaft = Finish {
        bay: 2.6,
        corner: 1.5,
        window: [0.95, 1.9],
        ..brick.clone()
    };
    s.volume(
        &solid("Stone", "ddd0b2"),
        &square(1.04),
        [0.0, 9.6],
        RoofShape::Flat,
        0.0,
    );
    s.volume(&shaft, &square(1.0), [9.6, 60.0], RoofShape::Flat, 0.0);
    s.volume(
        &solid("BrickTan", "c2a479"),
        &square(1.0),
        [60.0, 74.0],
        RoofShape::Flat,
        0.0,
    );
    s.volume(
        &solid("BrickTan", "c9ac80"),
        &square(0.86),
        [74.0, 82.5],
        RoofShape::Flat,
        0.0,
    );
    for q in 0..4 {
        let dir = if q % 2 == 0 { axis } else { axis.perp() } * if q < 2 { 1.0 } else { -1.0 };
        let f = Frame::facing((c + dir * w).extend(0.0), dir.y.atan2(dir.x));
        // White courses at the base, under the clock, and at the belfry.
        for (z, h, d, k) in [
            (9.2, 0.9, 0.5, 1.04),
            (46.0, 0.7, 0.35, 1.0),
            (59.4, 1.0, 0.7, 1.0),
            (73.2, 1.3, 1.1, 1.0),
        ] {
            s.b.bar(
                trim,
                &f,
                -w * k - d,
                w * k + d,
                z,
                z + h,
                0.0,
                d,
                skip::BACK,
            );
        }
        // Clock faces 16 feet high.
        let r = 2.45;
        if !s.far() {
            s.b.bar(
                trim,
                &f,
                -r - 0.6,
                r + 0.6,
                53.0 - r - 0.6,
                53.0 + r + 0.6,
                0.0,
                0.18,
                skip::BACK,
            );
        }
        clock(s, &f, 0.0, 53.0, r, 0.22, true);
        // Open loggia with three tall arches and a balcony.
        for i in -1..=1 {
            arched_panel(
                &mut s.b,
                s.p.void.into(),
                &f,
                [i as f32 * 3.1, 62.5],
                2.2,
                69.0,
                0.04,
                8,
            );
            if !s.far() {
                let sp = [i as f32 * 3.1, 62.5];
                archivolt(&mut s.b, trim, &f, sp, 2.2, 69.0, 0.35, [0.0, 0.3], 8);
            }
        }
        s.b.bar(
            trim,
            &f,
            -w - 0.4,
            w + 0.4,
            61.2,
            62.4,
            0.0,
            0.8,
            skip::BACK,
        );
        let g = f.moved(0.0, 0.0, -w * 0.14);
        for i in -1..=1 {
            arched_panel(
                &mut s.b,
                s.p.void.into(),
                &g,
                [i as f32 * 2.6, 76.0],
                1.5,
                79.4,
                0.04,
                6,
            );
        }
        s.b.bar(
            trim,
            &g,
            -w * 0.9,
            w * 0.9,
            81.8,
            82.7,
            0.0,
            0.6,
            skip::BACK,
        );
        if s.near() {
            s.floodlight(f.at(0.0, 60.6, 5.0), f.at(0.0, 68.0, 0.0), 9000.0);
        }
    }
    // Steep roof, lantern, and gilt ball.
    let roof = s.tint(Surface::Stone, 0xcdbd98);
    profile(
        &mut s.b,
        roof,
        &square(0.84),
        82.6,
        &[(1.0, 0.0), (0.72, 3.4), (0.42, 9.0), (0.3, 11.5)],
    );
    let lamp = if s.far() { trim } else { s.m.gold_lit.into() };
    let sides = s.sides(1.5);
    let foot = c.extend(94.0);
    if s.near() {
        ring_of_columns(&mut s.b, trim, foot, 1.5, 8, 0.0, 0.16, 2.4, 6);
    }
    s.b.lathe(
        lamp,
        foot,
        &[
            (1.0, 0.0),
            (1.0, 2.3),
            (1.9, 2.4),
            (1.5, 3.2),
            (0.5, 4.0),
            (0.3, 4.4),
            (0.0, 5.1),
        ],
        sides,
    );
}

pub fn capitol(s: &mut Stage) {
    let ring = s.footprint(0);
    s.volume(&s.finish("body"), &ring, [0.0, 23.0], RoofShape::Flat, 0.0);
    let stone = s.tint(Surface::Granite, 0xbcbfbe);
    let (c, _, _) = kit::bounding_box(&ring);
    let sides = s.sides(12.0);
    // Porticoes on all four fronts: six columns over an arcaded base.
    for bearing in [270.0, 0.0, 90.0, 180.0f32] {
        let (f, half, _) = s.side(&ring, bearing);
        let w = if bearing % 180.0 == 90.0 { 14.5 } else { 11.5 };
        let _ = half;
        let (base, top, out) = (8.4, 21.0, 1.2);
        s.block(
            &solid("Granite", "b4b6b4"),
            &f,
            [-w, w],
            [0.0, base],
            [-3.0, out + 0.9],
        );
        for i in -1..=1 {
            arched_panel(
                &mut s.b,
                s.p.void.into(),
                &f,
                [i as f32 * 5.0, 1.8],
                2.7,
                5.2,
                out + 0.94,
                8,
            );
        }
        s.b.rect(s.p.void, &f, -w + 1.0, w - 1.0, base, top, 0.06);
        if s.far() {
            for i in 0..6 {
                let u = -w + 1.2 + (w * 2.0 - 2.4) * i as f32 / 5.0;
                s.b.rect(stone, &f, u - 0.7, u + 0.7, base, top, out);
            }
        } else {
            let (a, z) = (f.at(-w + 1.2, base, out), f.at(w - 1.2, base, out));
            let k = if s.near() { 14 } else { 8 };
            colonnade(&mut s.b, stone, a, z, 6, 0.72, top - base, k);
        }
        s.b.bar(
            stone,
            &f,
            -w - 0.3,
            w + 0.3,
            top,
            top + 2.2,
            -3.0,
            out + 1.0,
            0,
        );
        pediment(
            &mut s.b,
            stone,
            &f,
            [-w - 0.6, w + 0.6],
            top + 2.2,
            4.4,
            [-6.0, out + 1.5],
        );
        if bearing == 270.0 && !s.far() {
            stairs(
                &mut s.b,
                stone,
                &f.moved(0.0, 0.0, out + 0.9),
                [-7.0, 7.0],
                1.8,
                5.0,
                10,
            );
        }
    }
    // Drum in three tiers.
    let base = [(20.0, 23.0, 29.0), (15.0, 29.0, 32.0)];
    for (r, z0, z1) in base {
        s.volume(
            &solid("Granite", "b4b6b4"),
            &circle(c, r, 8, PI / 8.0),
            [z0, z1],
            RoofShape::Flat,
            0.0,
        );
    }
    let up = c.extend(0.0);
    s.b.lathe(stone, up, &[(9.6, 32.0), (9.6, 43.6)], sides);
    s.b.lathe(
        stone,
        up,
        &[
            (12.4, 43.4),
            (12.9, 44.2),
            (12.9, 45.0),
            (10.4, 45.2),
            (10.2, 53.4),
            (11.2, 54.0),
            (11.2, 54.8),
            (9.6, 55.0),
        ],
        sides,
    );
    let n = if s.far() { 0 } else { 24 };
    let k = if s.near() { 10 } else { 6 };
    ring_of_columns(&mut s.b, stone, c.extend(32.0), 11.5, n, 0.0, 0.5, 11.5, k);
    for i in 0..16 {
        let a = (i as f32 + 0.5) / 16.0 * TAU;
        let dir = Vec3::new(a.cos(), a.sin(), 0.0);
        let f = Frame::facing(up + dir * 10.12, a);
        let k = if s.near() { 8 } else { 3 };
        arched_panel(
            &mut s.b,
            s.p.void.into(),
            &f,
            [0.0, 46.6],
            1.5,
            50.6,
            0.05,
            k,
        );
        let g = Frame::facing(up + dir * 9.5, a);
        s.b.rect(s.p.void, &g, -0.8, 0.8, 34.0, 41.0, 0.1);
    }
    // Gold leaf dome with raised ribs, then a lantern and a globe.
    let gold = Skin::from(s.m.gold_lit);
    let (r, z, h) = (9.4, 55.0, 14.5);
    let steps = if s.near() { 14 } else { 6 };
    let curve: Vec<(f32, f32)> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32 * 1.36;
            (r * t.cos(), z + h * t.sin())
        })
        .collect();
    s.b.lathe(gold, up, &curve, sides);
    if !s.far() {
        for i in 0..16 {
            let a = i as f32 / 16.0 * TAU;
            let rib: Vec<Vec3> = curve
                .iter()
                .map(|&(r, z)| up + Vec3::new(a.cos() * (r + 0.05), a.sin() * (r + 0.05), z))
                .collect();
            s.b.pipe(gold, &rib, 0.17, 4);
        }
        ring_of_columns(&mut s.b, stone, c.extend(69.4), 1.8, 8, 0.0, 0.18, 4.6, 6);
    }
    s.b.lathe(
        stone,
        up,
        &[
            (2.6, 68.8),
            (2.6, 69.4),
            (1.1, 69.5),
            (1.1, 74.0),
            (2.4, 74.1),
            (2.3, 74.8),
        ],
        sides / 2,
    );
    s.b.lathe(
        gold,
        up,
        &[(2.0, 74.8), (1.6, 76.4), (0.6, 77.8), (0.3, 79.5)],
        sides / 2,
    );
    s.b.sphere(s.p.lamp(Lamp::PanelWhite), up + Vec3::Z * 80.6, 1.1, 10);
    s.b.tube(
        gold,
        up + Vec3::Z * 81.6,
        up + Vec3::Z * 83.0,
        0.1,
        0.05,
        5,
        false,
    );
    if s.near() {
        for i in 0..8 {
            let a = i as f32 / 8.0 * TAU;
            let dir = Vec3::new(a.cos(), a.sin(), 0.0);
            s.floodlight(
                up + dir * 19.0 + Vec3::Z * 29.8,
                up + dir * 7.0 + Vec3::Z * 58.0,
                17_000.0,
            );
        }
        us_flag(s, c.extend(23.0) + Vec3::new(-10.0, -30.0, 0.0), 9.0);
        colorado_flag(s, c.extend(23.0) + Vec3::new(-10.0, 30.0, 0.0), 9.0);
    }
}

pub fn city_hall(s: &mut Stage) {
    s.massing();
    let ring = s.footprint(0);
    let (_, _, half) = kit::bounding_box(&ring);
    let stone = s.tint(Surface::Granite, 0xe0ddd3);
    // The portico faces Civic Center at the middle of the curved front.
    let (f, _, _) = s.side(&ring, 90.0);
    let front = f.moved(0.0, 0.0, -half.y * 0.42);
    let (w, base, top) = (13.0, 3.4, 18.4);
    let fin = Finish {
        roof: Some("9b9a94".into()),
        ..solid("Granite", "d9d6cc")
    };
    s.block(&fin, &front, [-w, w], [0.0, 21.4], [-18.0, -3.4]);
    s.block(&fin, &front, [-w, w], [0.0, base], [-3.4, 0.8]);
    for u in [-7.4, 0.0, 7.4f32] {
        let (h, k) = if u == 0.0 { (8.5, 1.6) } else { (5.0, 1.2) };
        s.b.rect(s.p.copper, &front, u - k, u + k, base, base + h, -3.34);
    }
    if s.far() {
        for i in 0..6 {
            let u = -w + 1.5 + (w * 2.0 - 3.0) * i as f32 / 5.0;
            s.b.rect(stone, &front, u - 0.8, u + 0.8, base, top, 0.0);
        }
    } else {
        let (a, z) = (
            front.at(-w + 1.4, base, -0.4),
            front.at(w - 1.4, base, -0.4),
        );
        let k = if s.near() { 16 } else { 8 };
        colonnade(&mut s.b, stone, a, z, 6, 0.85, top - base, k);
        stairs(
            &mut s.b,
            stone,
            &front.moved(0.0, 0.0, 0.8),
            [-w - 2.0, w + 2.0],
            base,
            8.0,
            18,
        );
    }
    s.b.bar(
        stone,
        &front,
        -w - 0.4,
        w + 0.4,
        top,
        top + 3.0,
        -18.0,
        0.9,
        0,
    );
    pediment(
        &mut s.b,
        stone,
        &front,
        [-w - 0.8, w + 0.8],
        top + 3.0,
        5.4,
        [-18.0, 1.5],
    );
    // Slim clock tower with an open ring of columns and a gold eagle.
    let c = front.at(0.0, 0.0, -13.0);
    let k = s.sides(4.0);
    s.block(
        &fin,
        &front.moved(0.0, 0.0, -13.0),
        [-4.8, 4.8],
        [21.0, 27.5],
        [-4.8, 4.8],
    );
    s.b.lathe(
        stone,
        c,
        &[
            (4.4, 27.5),
            (4.4, 30.0),
            (2.0, 30.1),
            (2.0, 36.6),
            (4.0, 36.7),
            (4.1, 37.6),
            (3.0, 37.8),
            (2.7, 41.6),
            (3.1, 41.8),
            (2.6, 42.6),
            (1.0, 44.4),
            (0.8, 45.4),
        ],
        k,
    );
    if !s.far() {
        let k = if s.near() { 10 } else { 6 };
        ring_of_columns(
            &mut s.b,
            stone,
            c + Vec3::Z * 30.0,
            3.4,
            12,
            0.0,
            0.36,
            6.7,
            k,
        );
    }
    for q in 0..4 {
        let a = front.n.y.atan2(front.n.x) + q as f32 * FRAC_PI_2;
        let g = Frame::facing(c + Vec3::new(a.cos(), a.sin(), 0.0) * 2.85, a);
        clock(s, &g, 0.0, 39.7, 1.25, 0.12, true);
    }
    let gold = Skin::from(s.m.gold_lit);
    s.b.lathe(gold, c, &[(0.5, 45.4), (0.55, 46.2), (0.0, 47.6)], 6);
    for side in [-1.0, 1.0] {
        let g = front.moved(0.0, 0.0, -13.0);
        s.b.tri(
            gold,
            [
                g.at(0.0, 46.2, 0.0),
                g.at(side * 1.5, 47.6, 0.0),
                g.at(0.0, 47.2, 0.0),
            ],
        );
    }
    if s.near() {
        for u in [-9.0, -3.0, 3.0, 9.0] {
            s.floodlight(front.at(u, 0.3, 12.0), front.at(u, 13.0, 0.0), 14_000.0);
        }
        s.floodlight(front.at(0.0, 27.0, -2.0), c + Vec3::Z * 38.0, 14_000.0);
        us_flag(s, front.at(-24.0, 0.0, 10.0), 24.0);
        colorado_flag(s, front.at(24.0, 0.0, 10.0), 24.0);
    }
}

pub fn mcnichols(s: &mut Stage) {
    s.massing();
    let ring = s.footprint(0);
    let stone = s.tint(Surface::Stone, 0xd4cdbb);
    for bearing in [90.0, 180.0] {
        let (f, half, _) = s.side(&ring, bearing);
        let h = s.entry.height;
        let w = (half - 3.0).min(20.0);
        let n = (w / 2.0) as u32 + 2;
        if !s.far() {
            colonnade(
                &mut s.b,
                stone,
                f.at(-w, 2.5, 1.0),
                f.at(w, 2.5, 1.0),
                n,
                0.6,
                h - 5.5,
                10,
            );
        }
        s.b.bar(
            stone,
            &f,
            -w - 1.2,
            w + 1.2,
            h - 3.0,
            h - 0.5,
            0.0,
            1.9,
            skip::BACK,
        );
        s.b.bar(stone, &f, -w - 1.2, w + 1.2, 0.0, 2.5, 0.0, 1.9, skip::BACK);
    }
}

pub fn central_library(s: &mut Stage) {
    // The surveyed crown is a flat disc; build the timber truss instead.
    s.parts(|p| !(p.finish == "copper" && p.top() > 30.0));
    let drum = s
        .massing
        .part
        .iter()
        .filter(|p| p.top() > 34.0 && p.ring.len() >= 24)
        .max_by(|a, b| kit::area(&a.outline()).total_cmp(&kit::area(&b.outline())));
    let c = drum.map_or(Vec2::ZERO, |p| kit::centroid(&p.outline()));
    let r = drum
        .map_or(14.0, |p| (kit::area(&p.outline()).abs() / PI).sqrt())
        .min(17.0);
    let copper = s.tint(Surface::MetalPanel, 0x5d4334);
    let beam = s.tint(Surface::SidingWood, 0x6a4a38);
    let red = s.tint(Surface::Stone, 0xb07a62);
    let k = s.sides(r);
    let up = c.extend(0.0);
    s.b.lathe(red, up, &[(r, 21.0), (r, 31.0), (r - 0.8, 31.0)], k);
    // Glass ring behind outward-leaning struts, under a flared cornice.
    s.b.lathe(
        s.p.glass(Glass::Dark),
        up,
        &[(r - 1.4, 31.0), (r - 1.4, 40.0)],
        k,
    );
    s.b.lathe(
        copper,
        up,
        &[
            (r - 1.4, 39.3),
            (r + 3.6, 40.0),
            (r + 3.8, 41.6),
            (r - 1.0, 41.8),
            (0.0, 41.8),
        ],
        k,
    );
    let n = if s.far() { 12 } else { 24 };
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU;
        let spoke = |a: f32, r: f32, z: f32| up + Vec3::new(a.cos() * r, a.sin() * r, z);
        let step = TAU / n as f32;
        let foot = spoke(a, r - 0.6, 31.0);
        for t in [-0.5, 0.0, 0.5] {
            if s.far() && t != 0.0 {
                continue;
            }
            s.b.tube(
                beam,
                foot,
                spoke(a + t * step, r + 2.8, 40.0),
                0.32,
                0.26,
                4,
                false,
            );
        }
    }
    if s.near() {
        s.b.lathe(
            s.p.lamp(Lamp::Warm),
            up,
            &[(r - 1.45, 31.1), (r - 1.45, 31.35)],
            k,
        );
    }
}

/// Titanium wedges leaning over 13th Avenue.
pub fn hamilton(s: &mut Stage) {
    let ring = s.footprint(0);
    let (c, _, _) = kit::bounding_box(&ring);
    let skin = Skin::from(s.m.titanium);
    // Crystals as eight corners each: bottom loop, then top loop, both
    // counterclockwise.  East is +x, and the prow reaches north.
    let crystals: [[[f32; 3]; 8]; 5] = [
        // Prow
        [
            [-10.0, -4.0, 0.0],
            [2.0, -6.0, 0.0],
            [3.0, 10.0, 0.0],
            [-3.0, 12.0, 0.0],
            [-17.0, -14.0, 24.0],
            [8.0, -16.0, 25.0],
            [12.0, 14.0, 32.0],
            [6.0, 60.0, 43.0],
        ],
        // Main gallery block, wider at the top
        [
            [-26.0, -30.0, 0.0],
            [10.0, -34.0, 0.0],
            [14.0, -4.0, 0.0],
            [-20.0, 0.0, 0.0],
            [-34.0, -36.0, 21.0],
            [18.0, -40.0, 24.0],
            [22.0, 2.0, 29.0],
            [-28.0, 10.0, 26.0],
        ],
        // East wedge over the plaza
        [
            [8.0, -24.0, 0.0],
            [20.0, -26.0, 0.0],
            [22.0, -6.0, 0.0],
            [10.0, -2.0, 0.0],
            [6.0, -34.0, 17.0],
            [36.0, -32.0, 19.0],
            [30.0, 4.0, 15.0],
            [8.0, 6.0, 20.0],
        ],
        // Low west shard
        [
            [-36.0, -26.0, 0.0],
            [-20.0, -30.0, 0.0],
            [-18.0, -8.0, 0.0],
            [-34.0, -6.0, 0.0],
            [-46.0, -30.0, 11.0],
            [-22.0, -34.0, 17.0],
            [-20.0, -2.0, 18.0],
            [-40.0, 4.0, 10.0],
        ],
        // Entrance shard
        [
            [2.0, 2.0, 0.0],
            [12.0, 0.0, 0.0],
            [13.0, 9.0, 0.0],
            [4.0, 11.0, 0.0],
            [-2.0, 0.0, 9.0],
            [24.0, -4.0, 14.0],
            [20.0, 16.0, 9.0],
            [2.0, 18.0, 11.0],
        ],
    ];
    for k in crystals {
        let p = k.map(|[x, y, z]| Vec3::new(c.x + x, c.y + y, if z == 0.0 { -4.0 } else { z }));
        for i in 0..4 {
            let j = (i + 1) % 4;
            // Warped sides split into two flat panels.
            s.b.tri(skin, [p[i], p[j], p[j + 4]]);
            s.b.tri(skin, [p[i], p[j + 4], p[i + 4]]);
        }
        s.b.tri(skin, [p[4], p[5], p[6]]);
        s.b.tri(skin, [p[4], p[6], p[7]]);
    }
    if !s.far() {
        // Slashed window in the prow's side.
        let glass = Skin::from(s.p.glass(Glass::Green));
        let e = |t: f32, h: f32| {
            let a =
                Vec3::new(c.x + 2.6, c.y + 2.0, 0.0).lerp(Vec3::new(c.x + 3.0, c.y + 10.0, 0.0), t);
            let b = Vec3::new(c.x + 11.0, c.y + 2.0, 30.0)
                .lerp(Vec3::new(c.x + 12.0, c.y + 14.0, 32.0), t);
            a.lerp(b, h) + Vec3::X * 0.25
        };
        s.b.quad(
            glass,
            [e(0.35, 0.45), e(0.55, 0.45), e(0.7, 0.95), e(0.5, 0.95)],
        );
    }
    if s.near() {
        for (x, y) in [(20.0, 30.0), (-12.0, 34.0)] {
            let at = Vec3::new(c.x + x, c.y + y, 0.4);
            s.floodlight(at, Vec3::new(c.x + 6.0, c.y + 36.0, 33.0), 22_000.0);
        }
    }
}

/// Glass-tiled castle walls with slits and pierced parapets.
pub fn martin(s: &mut Stage) {
    s.massing();
    let ring = s.footprint(0);
    let h = s.entry.height;
    let dark = Skin::from(s.p.void);
    let tile = s.tint(Surface::ConcretePanel, 0x9a9fa1);
    let mut rng = kit::Rng::new(1971);
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let w = a.distance(z);
        if w < 2.0 {
            continue;
        }
        let f = Frame::wall(a.extend(0.0), z.extend(0.0));
        let n = if s.far() { w / 9.0 } else { w / 3.2 } as u32;
        for _ in 0..n {
            let (u, v) = (rng.range(0.6, w - 0.6), rng.range(6.0, h - 6.0));
            let (sw, sh) = if rng.chance(0.7) {
                (0.18, rng.range(2.0, 6.0))
            } else {
                (rng.range(0.8, 1.6), 0.25)
            };
            s.b.rect(
                dark,
                &f,
                (u - sw).max(0.1),
                (u + sw).min(w - 0.1),
                v,
                (v + sh).min(h - 4.0),
                0.03,
            );
        }
        // Openings in the parapet show the sky as pale slots.
        if !s.far() {
            for k in 0..(w / 4.0) as u32 {
                let u = 1.2 + k as f32 * 4.0;
                s.b.rect(tile, &f, u, (u + 1.7).min(w - 0.2), h - 3.0, h - 0.9, 0.03);
            }
        }
    }
}

/// Rounded-triangle hotel with eye-shaped windows.
pub fn populus(s: &mut Stage) {
    let ring = kit::tidy(&s.footprint(0), 0.4);
    let h = s.entry.height;
    let pale = s.tint(Surface::ConcretePanel, 0xdedad0);
    let c = kit::centroid(&ring);
    s.b.band(pale, &ring, -4.0, h);
    let poly = kit::polygon(&ring);
    s.b.floor(Surface::RoofGravel, &poly, h, true);
    let core = kit::inset(&ring, 6.0);
    s.volume(
        &solid("MetalPanel", "4a4c4e"),
        &core,
        [h, h + 4.0],
        RoofShape::Flat,
        0.0,
    );
    let glass = Skin::from(s.p.glass(Glass::Dark));
    let rim = s.tint(Surface::ConcretePanel, 0xf0ede4);
    let story = h / 13.0;
    // Eyes grow at the street, where they meet the ground as pointed arches.
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let w = a.distance(z);
        if w < 1.4 {
            continue;
        }
        let f = Frame::wall(a.extend(0.0), z.extend(0.0));
        let bays = (w / 3.3).round().max(1.0) as u32;
        for floor in 0..13 {
            let grow = if floor == 0 { 1.5 } else { 1.0 };
            for k in 0..bays {
                let u = w * (k as f32 + 0.5) / bays as f32;
                let v = story * (floor as f32 + 0.5);
                let tall = story * 0.47 * grow;
                let wide = (w / bays as f32) * 0.3;
                if s.far() {
                    let [a, b] = [0.75 * wide, 0.8 * tall];
                    s.b.rect(glass, &f, u - a, u + a, v - b, v + b, 0.03);
                    continue;
                }
                let n = if s.near() { 12 } else { 6 };
                let eye = |r: f32, d: f32, k: u32| {
                    let t = k as f32 / n as f32 * TAU;
                    let y = t.sin();
                    // Pointed above and below, like an aspen's branch scar.
                    let x = t.cos() * (1.0 - 0.25 * y * y);
                    f.at(u + x * wide * r, v + y * tall * r, d)
                };
                for k in 0..n {
                    s.b.tri(
                        glass,
                        [f.at(u, v, 0.03), eye(1.0, 0.03, k), eye(1.0, 0.03, k + 1)],
                    );
                    if s.near() {
                        let q = [
                            eye(1.0, 0.03, k),
                            eye(1.22, 0.32, k),
                            eye(1.22, 0.32, k + 1),
                            eye(1.0, 0.03, k + 1),
                        ];
                        s.b.quad(rim, q);
                    }
                }
            }
        }
    }
    let _ = c;
}

/// Twin spires over Colfax and Logan.
pub fn cathedral(s: &mut Stage) {
    let ring = s.footprint(0);
    let (c, axis, half) = kit::bounding_box(&ring);
    // The towers stand on the west front.
    let west = if axis.x < 0.0 { axis } else { -axis };
    let wall = solid("Stone", "d9d5c9");
    let stone = s.tint(Surface::Stone, 0xe0ddd2);
    let slate = s.tint(Surface::RoofTile, 0x80907c);
    let nave = Frame::facing((c + west * half.x).extend(0.0), west.y.atan2(west.x));
    let (len, w) = (half.x * 2.0, half.y.min(12.0));
    // Nave and transept with gabled copper-green roofs.
    let body = Finish {
        roof: Some("7f8f78".into()),
        ..wall.clone()
    };
    s.volume(
        &body,
        &plan(&nave, [-w * 0.62, w * 0.62], [-len, -2.0]),
        [0.0, 27.0],
        RoofShape::Gabled,
        8.0,
    );
    s.block(
        &body,
        &nave,
        [-w * 1.05, w * 1.05],
        [0.0, 11.0],
        [-len * 0.92, -6.0],
    );
    s.volume(
        &body,
        &plan(&nave, [-half.y, half.y], [-len * 0.72, -len * 0.72 + 13.0]),
        [0.0, 27.0],
        RoofShape::Gabled,
        8.0,
    );
    let _ = slate;
    let glass = Skin::from(s.p.glass(Glass::Dark));
    for side in [-1.0, 1.0] {
        let g = nave
            .moved(side * w * 0.62, 0.0, 0.0)
            .turned(side * FRAC_PI_2);
        for i in 0..7 {
            let u = side * (5.0 + len * 0.62 * (i as f32 + 0.5) / 7.0);
            lancet(s, &g, glass, stone, u, 12.4, 2.0, 5.6);
        }
    }
    // West front: gable, rose window, and three portals.
    pediment(
        &mut s.b,
        stone,
        &nave,
        [-w * 0.55, w * 0.55],
        21.0,
        9.0,
        [-4.0, -0.6],
    );
    s.b.rect(stone, &nave, -w * 0.6, w * 0.6, 0.0, 21.2, -1.0);
    s.b.disc(glass, nave.at(0.0, 17.0, -0.9), nave.n, 3.3, 20);
    for u in [-1.0f32, 0.0, 1.0] {
        lancet(
            s,
            &nave.moved(0.0, 0.0, -0.95),
            s.p.void.into(),
            stone,
            u * w * 0.62,
            0.8,
            2.6,
            4.2,
        );
    }
    // Towers, 210 feet to the crosses.
    for side in [-1.0f32, 1.0] {
        let m = nave.moved(side * w * 0.78, 0.0, -4.0);
        let r = 4.1;
        s.block(&wall, &m, [-r, r], [0.0, 34.0], [-r, r]);
        for q in 0..4 {
            let g = m.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, r);
            for u in [-1.5, 1.5] {
                lancet(s, &g, s.p.void.into(), stone, u, 22.0, 1.5, 7.0);
            }
            lancet(s, &g, glass, stone, 0.0, 10.0, 1.8, 6.0);
            pediment(&mut s.b, stone, &g, [-2.6, 2.6], 33.5, 5.5, [-1.0, 0.3]);
        }
        // Octagonal spire with corner pinnacles.
        let o = m.o.truncate();
        profile(
            &mut s.b,
            stone,
            &circle(o, 3.9, 8, PI / 8.0),
            34.0,
            &[(1.0, 0.0), (0.93, 3.0), (0.0, 29.0)],
        );
        for q in 0..4 {
            let a = FRAC_PI_2 * (q as f32 + 0.5) + nave.n.y.atan2(nave.n.x);
            let p = o + Vec2::from_angle(a) * r * 1.25;
            profile(
                &mut s.b,
                stone,
                &circle(p, 0.9, 6, 0.0),
                30.0,
                &[(1.0, 0.0), (1.0, 5.0), (0.0, 12.0)],
            );
        }
        let tip = o.extend(62.6);
        s.b.tube(s.p.gold, tip, tip + Vec3::Z * 1.7, 0.1, 0.1, 4, true);
        s.b.tube(
            s.p.gold,
            tip + nave.r * -0.5 + Vec3::Z * 1.1,
            tip + nave.r * 0.5 + Vec3::Z * 1.1,
            0.09,
            0.09,
            4,
            true,
        );
        if s.near() {
            s.floodlight(m.at(side * 6.0, 14.0, 14.0), o.extend(48.0), 26_000.0);
            s.floodlight(m.at(side * 14.0, 14.0, -2.0), o.extend(48.0), 20_000.0);
        }
    }
}

/// Pointed-arch opening with a molded edge.
#[allow(clippy::too_many_arguments)]
pub fn lancet(s: &mut Stage, f: &Frame, fill: Skin, stone: Skin, u: f32, v0: f32, w: f32, h: f32) {
    let r = w / 2.0;
    let spring = v0 + h - r * 1.7;
    let tip = v0 + h;
    let mut pts = vec![[u - r, v0], [u + r, v0], [u + r, spring]];
    if !s.far() {
        pts.push([u + r * 0.72, spring + r * 0.95]);
    }
    pts.push([u, tip]);
    if !s.far() {
        pts.push([u - r * 0.72, spring + r * 0.95]);
    }
    pts.push([u - r, spring]);
    let d = 0.04;
    for i in 1..pts.len() - 1 {
        let q = [pts[0], pts[i], pts[i + 1]].map(|p| f.at(p[0], p[1], d));
        s.b.tri(fill, q);
    }
    if s.near() {
        let edge: Vec<Vec3> = pts[2..].iter().map(|p| f.at(p[0], p[1], 0.12)).collect();
        s.b.pipe(stone, &edge, 0.14, 4);
        for x in [u - r, u + r] {
            s.b.tube(
                stone,
                f.at(x, v0, 0.12),
                f.at(x, spring, 0.12),
                0.14,
                0.14,
                4,
                false,
            );
        }
    }
}

/// Two square castellated towers.
pub fn st_johns(s: &mut Stage) {
    let ring = s.footprint(0);
    let (c, axis, half) = kit::bounding_box(&ring);
    let north = if axis.y > 0.0 { axis } else { -axis };
    let f = Frame::facing((c + north * half.x).extend(0.0), north.y.atan2(north.x));
    let body = s.finish("body");
    let stone = s.tint(Surface::Stone, 0xc6bfae);
    let w = half.y.min(10.0);
    s.volume(
        &body,
        &plan(&f, [-w * 0.7, w * 0.7], [-half.x * 2.0, -3.0]),
        [0.0, 24.0],
        RoofShape::Gabled,
        6.0,
    );
    s.block(&body, &f, [-w, w], [0.0, 9.0], [-half.x * 1.9, -6.0]);
    let glass = Skin::from(s.p.glass(Glass::Dark));
    lancet(
        s,
        &f.moved(0.0, 0.0, -2.9),
        glass,
        stone,
        0.0,
        6.0,
        7.0,
        13.0,
    );
    for side in [-1.0f32, 1.0] {
        let m = f.moved(side * w * 0.85, 0.0, -4.0);
        let r = 4.2;
        s.block(&body, &m, [-r, r], [0.0, 30.5], [-r, r]);
        for q in 0..4 {
            let g = m.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, r);
            for u in [-1.5, 1.5] {
                lancet(s, &g, s.p.void.into(), stone, u, 19.0, 1.5, 8.0);
            }
            for i in 0..4 {
                let u = -r + (i as f32 + 0.25) * r * 0.5;
                s.b.bar(stone, &g, u, u + 1.1, 30.4, 31.8, -0.5, 0.1, skip::BOTTOM);
            }
        }
    }
}

/// Rough stone church with one tall spire on the corner of 18th and Broadway.
pub fn trinity(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, depth) = s.side(&ring, 315.0);
    let body = s.finish("body");
    let stone = s.tint(Surface::Stone, 0xb09c88);
    let h = 15.0;
    s.volume(
        &body,
        &plan(&f, [-half + 3.0, half - 1.0], [-depth + 1.0, -1.0]),
        [0.0, h + 6.0],
        RoofShape::Hipped,
        7.0,
    );
    let glass = Skin::from(s.p.glass(Glass::Dark));
    s.b.disc(glass, f.at(2.0, 10.0, -0.9), f.n, 3.6, 18);
    let m = f.moved(-half + 5.0, 0.0, -5.0);
    let r = 4.0;
    s.block(&body, &m, [-r, r], [0.0, 27.0], [-r, r]);
    for q in 0..4 {
        let g = m.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, r);
        for u in [-1.6, 1.6] {
            lancet(s, &g, s.p.void.into(), stone, u, 16.0, 1.7, 8.0);
        }
        pediment(&mut s.b, stone, &g, [-2.4, 2.4], 27.0, 5.0, [-1.0, 0.2]);
    }
    let o = m.o.truncate();
    profile(
        &mut s.b,
        stone,
        &circle(o, 3.9, 8, PI / 8.0),
        27.0,
        &[(1.0, 0.0), (0.0, 29.5)],
    );
    for q in 0..4 {
        let a = FRAC_PI_2 * (q as f32 + 0.5) + f.n.y.atan2(f.n.x);
        let p = o + Vec2::from_angle(a) * r * 1.2;
        profile(
            &mut s.b,
            stone,
            &circle(p, 1.2, 6, 0.0),
            24.0,
            &[(1.0, 0.0), (1.0, 4.5), (0.0, 10.5)],
        );
    }
}

/// Buff brick basilica with green tile roofs and a campanile, under 1999
/// Broadway.
pub fn holy_ghost(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, depth) = s.side(&ring, 225.0);
    let brick = Finish {
        roof: Some("5f7a62".into()),
        ..solid("BrickTan", "d0b290")
    };
    let trim = s.tint(Surface::Stone, 0xe6d8ba);
    // Low aisles around a taller nave, both under green tile.
    s.volume(&brick, &ring, [0.0, 8.0], RoofShape::Flat, 0.0);
    let w = (half * 0.62).min(9.0);
    let nave = plan(&f, [-w, w], [-depth + 0.6, -0.1]);
    s.volume(&brick, &nave, [0.0, 20.0], RoofShape::Gabled, 5.0);
    let cross_nave = plan(
        &f,
        [-half * 0.95, half * 0.95],
        [-depth * 0.82, -depth * 0.52],
    );
    s.volume(&brick, &cross_nave, [0.0, 16.0], RoofShape::Gabled, 4.0);
    s.b.disc(trim, f.at(0.0, 11.6, 0.0), f.n, 2.6, 24);
    s.b.disc(s.p.glass(Glass::Dark), f.at(0.0, 11.6, 0.04), f.n, 2.0, 20);
    for i in -1..=1 {
        arched_window(s, &f, trim, i as f32 * 5.0, [0.4, 4.4], 2.8, 0.6, 4);
    }
    for q in [-FRAC_PI_2, FRAC_PI_2] {
        let g = f
            .moved(q.signum() * w, 0.0, -depth / 2.0)
            .turned(q)
            .moved(0.0, 0.0, 0.03);
        let n = (depth / 5.0) as i32;
        for i in 0..n {
            let u = (i as f32 + 0.5) / n as f32 * depth - depth / 2.0;
            arched_window(s, &g, trim, u, [10.0, 12.4], 1.6, 0.35, 2);
        }
    }
    // Campanile at the corner of 19th and California.
    let r = 2.7;
    let m = f.moved(half - r, 0.0, -r);
    s.block(&brick, &m, [-r, r], [0.0, 32.0], [-r, r]);
    for q in 0..4 {
        let g = m.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, r);
        for u in [-1.0, 1.0] {
            arched_panel(&mut s.b, s.p.void.into(), &g, [u, 25.0], 1.3, 29.0, 0.04, 8);
        }
        s.b.bar(
            trim,
            &g,
            -r - 0.3,
            r + 0.3,
            31.4,
            32.4,
            0.0,
            0.4,
            skip::BACK,
        );
        s.b.bar(trim, &g, -r, r, 23.6, 24.1, 0.0, 0.2, skip::BACK);
    }
    let tile = s.tint(Surface::RoofTile, 0x5f7a62);
    let cap = plan(&m, [-r - 0.3, r + 0.3], [-r - 0.3, r + 0.3]);
    profile(&mut s.b, tile, &cap, 32.4, &[(1.0, 0.0), (0.0, 3.6)]);
    cross(s, &m, 35.8);
}

/// Terra-cotta and brick front with a 162-foot clock tower.
pub fn east_high(s: &mut Stage) {
    let ring = s.footprint(0);
    let brick = Finish {
        frame: "ece4d2".into(),
        ..Finish {
            pattern: Pattern::Grid,
            surface: "BrickRed".into(),
            color: "9a4f3e".into(),
            bay: 3.4,
            story: 4.3,
            window: [2.2, 2.6],
            glass: "Office".into(),
            ..Finish::default()
        }
    };
    let cream = s.tint(Surface::Stone, 0xe6dcc4);
    s.volume(&brick, &ring, [0.0, 16.5], RoofShape::Flat, 0.0);
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let w = a.distance(z);
        if w < 4.0 {
            continue;
        }
        let f = Frame::wall(a.extend(0.0), z.extend(0.0));
        for (v, h, d) in [(4.2, 0.5, 0.15), (13.2, 0.6, 0.25), (16.3, 0.7, 0.3)] {
            s.b.bar(cream, &f, 0.0, w, v, v + h, 0.0, d, skip::BACK | skip::ENDS);
        }
    }
    let (f, _, _) = s.side(&ring, 180.0);
    // Pavilion, with a terra-cotta frontispiece over three arched doors.
    s.block(&brick, &f, [-21.0, 21.0], [0.0, 19.5], [-14.0, 1.6]);
    let white = solid("Stone", "e2dccb");
    s.block(&white, &f, [-7.4, 7.4], [0.0, 21.5], [-14.0, 2.6]);
    let g = f.moved(0.0, 0.0, 2.6);
    for i in -1..=1 {
        let u = i as f32 * 4.4;
        arched_window(s, &g, cream, u, [0.6, 4.6], 2.6, 0.6, 4);
        for v in [6.6, 10.6, 14.6] {
            s.b.rect(
                s.p.glass(Glass::Office),
                &g,
                u - 1.6,
                u + 1.6,
                v,
                v + 2.8,
                0.04,
            );
        }
    }
    if !s.far() {
        for u in [-6.8, -2.2, 2.2, 6.8] {
            s.b.bar(
                cream,
                &g,
                u - 0.35,
                u + 0.35,
                5.6,
                18.6,
                0.0,
                0.35,
                skip::BACK,
            );
        }
        for v in [5.4, 18.6, 21.1] {
            s.b.bar(cream, &g, -7.6, 7.6, v, v + 0.5, 0.0, 0.5, skip::BACK);
        }
    }
    let ink = [0.0, 19.4, 0.1];
    sign(s, &g, ink, Font::Sans, 0.8, 0x6b5d4a, "EAST HIGH SCHOOL");
    // Tower: brick with tall white arches, then the clock, then a belfry.
    let m = f.moved(0.0, 0.0, -6.0);
    let (r, q) = (5.2, 4.3);
    s.block(&brick, &m, [-r, r], [19.0, 31.5], [-r, r]);
    s.block(
        &white,
        &m,
        [-r - 0.4, r + 0.4],
        [31.5, 33.0],
        [-r - 0.4, r + 0.4],
    );
    s.block(&white, &m, [-q, q], [33.0, 39.0], [-q, q]);
    s.block(
        &white,
        &m,
        [-q - 0.4, q + 0.4],
        [39.0, 39.8],
        [-q - 0.4, q + 0.4],
    );
    for i in 0..4 {
        let side = m.turned(i as f32 * FRAC_PI_2);
        let g = side.moved(0.0, 0.0, r);
        s.b.rect(cream, &g, -3.6, 3.6, 21.0, 31.5, 0.05);
        for u in [-2.2, 0.0, 2.2] {
            arched_panel(&mut s.b, s.p.void.into(), &g, [u, 22.2], 1.3, 29.6, 0.08, 6);
        }
        clock(s, &side.moved(0.0, 0.0, q), 0.0, 36.0, 1.8, 0.1, true);
        for u in [-q, q] {
            let p = side.at(u, 0.0, q).truncate();
            let steps = [(0.7, 0.0), (0.7, 1.6), (0.0, 3.4)];
            profile(&mut s.b, cream, &circle(p, 0.6, 6, 0.0), 39.6, &steps);
        }
    }
    let k = s.sides(3.0);
    let up = m.o.truncate();
    s.b.lathe(s.p.void, m.o, &[(1.5, 39.8), (1.5, 44.2)], 8);
    let n = if s.near() { 8 } else { 4 };
    ring_of_columns(&mut s.b, cream, up.extend(39.8), 2.6, 8, 0.2, 0.42, 4.0, n);
    s.b.lathe(cream, m.o, &[(3.2, 43.6), (3.4, 44.2), (3.0, 44.6)], k);
    let copper = s.tint(Surface::MetalPanel, 0x4f8a66);
    let dome = [
        (3.0, 44.6),
        (2.8, 45.8),
        (2.0, 47.0),
        (0.8, 47.8),
        (0.2, 48.2),
        (0.0, 49.4),
    ];
    s.b.lathe(copper, m.o, &dome, k);
}

/// Granite palace with two rows of arched windows under deep eaves.
pub fn mint(s: &mut Stage) {
    let ring = s.footprint(0);
    let body = Finish {
        roof: Some("8d6a5a".into()),
        ..solid("Stone", "c8b9b4")
    };
    s.volume(&body, &ring, [0.0, 18.0], RoofShape::Flat, 0.0);
    let stone = s.tint(Surface::Stone, 0xd2c4be);
    let eave = s.paint(0x8a7a72);
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let w = a.distance(z);
        if w < 1.0 {
            continue;
        }
        let f = Frame::wall(a.extend(0.0), z.extend(0.0));
        s.b.bar(eave, &f, -0.8, w + 0.8, 17.2, 18.0, -0.2, 1.5, skip::BACK);
        for (v, d) in [(1.6, 0.35), (8.6, 0.25), (16.4, 0.35)] {
            s.b.bar(
                stone,
                &f,
                0.0,
                w,
                v,
                v + 0.45,
                0.0,
                d,
                skip::BACK | skip::ENDS,
            );
        }
        let n = (w / 6.0) as i32;
        let g = f.moved(0.0, 0.0, 0.03);
        for k in 0..n {
            let u = w * (k as f32 + 0.5) / n as f32;
            if s.far() {
                for (v, h) in [(3.0, 4.2), (10.4, 3.4)] {
                    s.b.rect(s.p.void, &g, u - 1.0, u + 1.0, v, v + h, 0.0);
                }
                continue;
            }
            arched_window(s, &g, stone, u, [2.8, 5.8], 2.2, 0.55, 2);
            for d in [-0.7, 0.7] {
                arched_window(s, &g, stone, u + d, [10.4, 12.8], 1.15, 0.25, 1);
            }
        }
        // Rusticated courses.
        if s.near() {
            for k in 0..22 {
                let v = 2.4 + k as f32 * 0.62;
                s.b.rect(eave, &f, 0.0, w, v, v + 0.05, 0.012);
            }
        }
    }
    let (f, _, _) = s.side(&ring, 0.0);
    let at = [0.0, 9.2, 0.3];
    sign(s, &f, at, Font::Sans, 0.5, 0x5a4c46, "UNITED STATES MINT");
}

/// Stepped Art Deco hospital block.
pub fn fitzsimons(s: &mut Stage) {
    let ring = s.footprint(0);
    let brick = Finish {
        pattern: Pattern::Grid,
        surface: "BrickTan".into(),
        color: "c9ad82".into(),
        frame: "d8cfb8".into(),
        glass: "Office".into(),
        bay: 3.2,
        story: 4.1,
        window: [1.6, 2.2],
        ..Finish::default()
    };
    s.volume(&brick, &ring, [0.0, 20.5], RoofShape::Flat, 0.0);
    let (f, half, depth) = s.side(&ring, 180.0);
    s.block(
        &brick,
        &f,
        [-half * 0.55, half * 0.55],
        [20.0, 32.8],
        [-depth * 0.72, -depth * 0.28],
    );
    s.block(
        &brick,
        &f,
        [-16.0, 16.0],
        [0.0, 41.0],
        [-depth * 0.75, -depth * 0.2],
    );
    s.block(
        &brick,
        &f,
        [-9.0, 9.0],
        [41.0, 45.0],
        [-depth * 0.65, -depth * 0.3],
    );
    let cream = s.tint(Surface::Stone, 0xe0d4b8);
    let g = f.moved(0.0, 0.0, -depth * 0.2);
    for u in [-12.0, -6.0, 0.0, 6.0, 12.0] {
        s.b.bar(
            cream,
            &g,
            u - 0.5,
            u + 0.5,
            20.0,
            42.0,
            0.0,
            0.35,
            skip::BACK,
        );
    }
}

/// Bright brass-and-stone box with fluted piers.
pub fn lowenstein(s: &mut Stage) {
    let ring = s.footprint(0);
    let brick = solid("BrickTan", "c4a67e");
    s.volume(&brick, &ring, [0.0, 10.5], RoofShape::Flat, 0.0);
    let (f, half, depth) = s.side(&ring, 0.0);
    let stone = s.tint(Surface::Stone, 0xddd2ba);
    s.block(
        &brick,
        &f,
        [-half * 0.4, half * 0.4],
        [10.0, 17.0],
        [-depth * 0.85, -depth * 0.35],
    );
    s.block(
        &solid("Stone", "ddd2ba"),
        &f,
        [-13.0, 13.0],
        [0.0, 12.6],
        [-3.0, 0.5],
    );
    s.b.rect(s.p.glass(Glass::Shop), &f, -11.0, 11.0, 0.4, 10.6, 0.54);
    let n = if s.far() { 0 } else { 9 };
    for i in 0..n {
        let u = -11.0 + 22.0 * i as f32 / 8.0;
        s.b.bar(
            stone,
            &f,
            u - 0.45,
            u + 0.45,
            0.0,
            11.0,
            0.4,
            1.1,
            skip::BACK,
        );
    }
    s.b.bar(s.paint(0x3a3c3e), &f, -12.0, 12.0, 3.6, 4.1, 0.5, 3.0, 0);
}

/// Rough stone house with a red gable and a porch behind stone lions.
pub fn molly_brown(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, depth) = s.side(&ring, 270.0);
    let wall = Finish {
        pattern: Pattern::Grid,
        surface: "Stone".into(),
        color: "a3978a".into(),
        frame: "8f5548".into(),
        glass: "Home".into(),
        bay: 3.4,
        story: 3.7,
        window: [1.3, 2.0],
        roof: Some("8f4f40".into()),
        ..Finish::default()
    };
    let red = s.paint(0x9a5c4e);
    let stone = s.tint(Surface::Stone, 0x7d746e);
    let w = half.min(7.0);
    let house = plan(&f, [-w, w], [-depth, 0.0]);
    s.volume(&wall, &house, [1.2, 13.0], RoofShape::Hipped, 4.6);
    // Terrace wall along the sidewalk.
    let porch = f.moved(0.0, 0.0, 3.4);
    s.b.bar(stone, &porch, -w - 0.6, w + 0.6, -1.5, 1.5, -3.4, 0.0, 0);
    // Shingled gable over the right-hand bay, with a big arched window.
    let bay = f.moved(w * 0.42, 0.0, 0.0);
    s.block(&wall, &bay, [-w * 0.58, w * 0.58], [1.2, 8.6], [-3.0, 0.5]);
    pediment(
        &mut s.b,
        red,
        &bay,
        [-w * 0.72, w * 0.72],
        8.6,
        5.2,
        [-6.0, 1.2],
    );
    s.b.rect(s.p.glass(Glass::Home), &bay, -0.8, 0.8, 9.4, 11.0, 1.23);
    arched_window(
        s,
        &f.moved(0.0, 0.0, 0.52),
        red,
        -w * 0.02,
        [5.4, 6.8],
        2.2,
        0.45,
        2,
    );
    // Porch on the left with a round balcony above and a gable at the door.
    let (u0, u1) = (-w - 0.2, w * 0.3);
    s.b.bar(red, &porch, u0, u1, 4.4, 5.0, -3.4, 0.1, 0);
    let door = porch.moved(w * 0.06, 0.0, 0.0);
    pediment(&mut s.b, red, &door, [-2.0, 2.0], 5.0, 1.4, [-3.2, 0.3]);
    if s.far() {
        return;
    }
    for u in [
        u0 + 0.3,
        (u0 + u1) / 2.0 - 0.8,
        w * 0.06 - 1.7,
        w * 0.06 + 1.7,
    ] {
        column(&mut s.b, red, porch.at(u, 1.5, -0.3), 0.17, 2.9, 8, false);
    }
    for i in 0..34 {
        let u = u0 + 0.2 + (w + 0.4 - u0) * i as f32 / 34.0;
        s.b.bar(
            red,
            &porch,
            u,
            u + 0.14,
            1.5,
            2.15,
            -0.25,
            -0.1,
            skip::BOTTOM,
        );
    }
    s.b.bar(red, &porch, u0, w + 0.6, 2.15, 2.3, -0.32, -0.02, 0);
    let c = f.at(-w * 0.55, 0.0, 0.2);
    s.b.lathe(red, c, &[(2.2, 5.0), (2.3, 5.2), (2.2, 5.3)], 18);
    s.b.lathe(red, c, &[(2.2, 5.95), (2.25, 6.1), (2.1, 6.1)], 18);
    for i in 0..18 {
        let a = i as f32 / 18.0 * TAU;
        let p = c + Vec3::new(a.cos() * 2.15, a.sin() * 2.15, 5.3);
        s.b.tube(red, p, p + Vec3::Z * 0.7, 0.05, 0.05, 4, false);
    }
    // Pale stone lions beside the steps.
    let pale = s.tint(Surface::Stone, 0xc8c4ba);
    for u in [-w - 0.2, -w * 0.45] {
        s.b.bar(pale, &porch, u - 0.3, u + 0.3, 1.5, 2.0, -0.1, 0.6, 0);
        s.b.sphere(pale, porch.at(u, 2.5, 0.2), 0.3, 8);
        s.b.sphere(pale, porch.at(u, 2.95, 0.4), 0.24, 8);
    }
}

/// Yellow and teal mission church with twin towers and a curved gable.
pub fn st_cajetan(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, depth) = s.side(&ring, 135.0);
    let wall = Finish {
        roof: Some("9a5a40".into()),
        ..solid("Stucco", "e6b957")
    };
    let teal = s.tint(Surface::Stucco, 0x3d6a68);
    let trim = s.tint(Surface::Stucco, 0xc9bba8);
    let glass = Skin::from(s.p.glass(Glass::Dark));
    let w = half.min(9.5);
    let nave = plan(&f, [-w * 0.75, w * 0.75], [-depth, -1.0]);
    s.volume(&wall, &nave, [0.0, 14.0], RoofShape::Gabled, 3.5);
    // Curved gable between two towers.
    let face = f.moved(0.0, 0.0, -0.6);
    let c = w * 0.46;
    s.block(&wall, &f, [-c, c], [0.0, 12.6], [-3.0, -0.6]);
    let steps = if s.near() { 14 } else { 6 };
    let crown = |i: u32| {
        let t = i as f32 / steps as f32 * 2.0 - 1.0;
        (t * c, 12.6 + 2.8 * (1.0 - t.abs().powf(1.7)))
    };
    for i in 0..steps {
        let ((u0, z0), (u1, z1)) = (crown(i), crown(i + 1));
        let yellow = s.tint(Surface::Stucco, 0xe6b957);
        let q = [(u0, 12.6), (u1, 12.6), (u1, z1), (u0, z0)];
        s.b.quad(yellow, q.map(|(u, v)| face.at(u, v, 0.0)));
        s.b.quad(
            yellow,
            [q[1], q[0], q[3], q[2]].map(|(u, v)| face.at(u, v, -0.5)),
        );
        let (a, b) = (face.at(u0, z0, -0.2), face.at(u1, z1, -0.2));
        s.b.tube(teal, a, b, 0.3, 0.3, 5, false);
    }
    s.b.disc(trim, face.at(0.0, 9.6, 0.03), f.n, 2.5, 24);
    s.b.disc(glass, face.at(0.0, 9.6, 0.06), f.n, 1.6, 20);
    for u in [-1.3, 1.3] {
        arched_window(s, &face, trim, u, [1.6, 4.4], 2.0, 0.45, 2);
    }
    if !s.far() {
        s.b.bar(trim, &face, -4.0, 4.0, 0.0, 1.4, 0.0, 2.8, 0);
    }
    for side in [-1.0f32, 1.0] {
        let r = 2.5;
        let m = f.moved(side * (w - r), 0.0, -r);
        s.block(&wall, &m, [-r, r], [0.0, 19.6], [-r, r]);
        for q in 0..4 {
            let g = m.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, r);
            arched_panel(
                &mut s.b,
                s.p.void.into(),
                &g,
                [0.0, 15.0],
                1.3,
                17.2,
                0.04,
                8,
            );
            for u in [-r, r - 0.6] {
                s.b.bar(teal, &g, u, u + 0.6, 0.0, 19.6, 0.0, 0.14, skip::BACK);
            }
            for (v, h) in [(0.0, 1.8), (12.6, 0.5), (13.9, 0.5), (19.0, 0.7)] {
                s.b.bar(teal, &g, -r, r, v, v + h, 0.0, 0.18, skip::BACK);
            }
            if q == 0 {
                arched_window(s, &g, trim, 0.0, [7.4, 10.2], 1.5, 0.35, 3);
                s.b.rect(trim, &g, -1.1, 1.1, 2.4, 6.2, 0.03);
                s.b.rect(glass, &g, -0.75, 0.75, 2.8, 5.6, 0.06);
            }
        }
        let tile = s.tint(Surface::RoofTile, 0x6a4a40);
        let cap = plan(&m, [-r - 0.2, r + 0.2], [-r - 0.2, r + 0.2]);
        profile(&mut s.b, tile, &cap, 19.7, &[(1.0, 0.0), (0.0, 1.5)]);
        cross(s, &m, 21.0);
    }
    cross(s, &f.moved(0.0, 0.0, -0.8), 15.2);
}

/// Rough rhyolite church with a slate spire beside the gable.
pub fn st_elizabeth(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, depth) = s.side(&ring, 135.0);
    let body = Finish {
        roof: Some("5d6158".into()),
        ..s.finish("body")
    };
    let stone = s.tint(Surface::Stone, 0xb09684);
    let glass = Skin::from(s.p.glass(Glass::Dark));
    let w = half.min(10.5);
    // The tower stands to the right of the gable.
    let r = 3.1;
    let gable = [-w, w - r * 2.0];
    let mid = (gable[0] + gable[1]) / 2.0;
    let nave = plan(&f, gable, [-depth, -1.0]);
    s.volume(&body, &nave, [0.0, 21.0], RoofShape::Gabled, 9.0);
    let g = f.moved(mid, 0.0, -1.0);
    s.b.disc(stone, g.at(0.0, 13.4, 0.04), f.n, 2.5, 24);
    s.b.disc(glass, g.at(0.0, 13.4, 0.08), f.n, 2.0, 20);
    for u in [-2.7, 0.0, 2.7] {
        arched_window(s, &g, stone, u, [0.6, 3.6], 2.0, 0.5, 1);
    }
    for (u, v, h) in [
        (-2.8, 7.0, 2.2),
        (2.8, 7.0, 2.2),
        (-6.2, 6.4, 3.2),
        (-0.6, 18.0, 1.0),
        (0.6, 18.0, 1.0),
    ] {
        let half = if v > 10.0 { 0.7 } else { 1.3 };
        arched_window(s, &g, stone, u, [v, v + h], half, 0.25, 1);
    }
    cross(s, &g.moved(0.0, 0.0, -0.4), 21.2);
    let m = f.moved(w - r, 0.0, -r - 0.4);
    s.block(&body, &m, [-r, r], [0.0, 27.0], [-r, r]);
    for q in 0..4 {
        let g = m.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, r);
        for u in [-1.1, 1.1] {
            arched_window(s, &g, stone, u, [20.6, 24.0], 1.2, 0.3, 1);
        }
        for v in [7.0, 13.6] {
            arched_window(s, &g, stone, 0.0, [v, v + 2.4], 1.2, 0.3, 1);
        }
        s.b.bar(
            stone,
            &g,
            -r - 0.2,
            r + 0.2,
            19.0,
            19.6,
            0.0,
            0.3,
            skip::BACK,
        );
        pediment(&mut s.b, stone, &g, [-r, r], 27.0, 3.4, [-1.0, 0.2]);
    }
    let slate = s.tint(Surface::RoofShingle, 0x55565a);
    let ring = circle(m.o.truncate(), 3.1, 8, PI / 8.0);
    profile(&mut s.b, slate, &ring, 27.0, &[(1.0, 0.0), (0.0, 20.0)]);
    cross(s, &m, 46.6);
}

/// Open colonnade around a central gateway.
pub fn colonnade_memorial(s: &mut Stage) {
    // The survey includes an outline of the whole, up to the top.
    s.parts(|p| p.z[0] > 0 || p.z[1] < 1000);
    let stone = s.tint(Surface::Stone, 0xddd6c6);
    let surveyed = s
        .massing
        .part
        .iter()
        .filter(|p| p.ring.len() / 2 == 7)
        .count()
        > 8;
    if !surveyed && let Some(p) = s.massing.part.iter().find(|p| p.z[0] == 600) {
        // Paired columns below the curved entablature.
        let ring = p.outline();
        let sides = if s.far() { 4 } else { 10 };
        for i in 0..ring.len() {
            let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
            let w = a.distance(z);
            if w < 1.8 || a.midpoint(z).x.abs() < 7.5 {
                continue;
            }
            let f = Frame::wall(a.extend(0.0), z.extend(0.0));
            let n = (w / 2.6).round().max(1.0) as u32;
            for k in 0..n {
                let u = (k as f32 + 0.5) * w / n as f32;
                column(
                    &mut s.b,
                    stone,
                    f.at(u, 0.0, -0.75),
                    0.42,
                    6.0,
                    sides,
                    false,
                );
            }
        }
        let floor = p.polygon();
        s.b.slab(stone, &floor, -0.5, 0.35);
    }
    if s.near() {
        let (f, half, _) = s.side(&s.footprint(0), 180.0);
        for u in [-half * 0.6, 0.0, half * 0.6] {
            s.floodlight(f.at(u, 0.4, 6.0), f.at(u, 6.0, -3.0), 5000.0);
        }
    }
}

/// White terra-cotta front stepping down from a tall blade sign.
pub fn paramount(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, _) = s.side(&ring, 135.0);
    s.volume(
        &solid("BrickTan", "b7a585"),
        &ring,
        [0.0, s.entry.height.min(11.0)],
        RoofShape::Flat,
        0.0,
    );
    let white = s.tint(Surface::Stone, 0xefece2);
    let shade = s.tint(Surface::Stone, 0xc9c5b8);
    let (_, w) = (half, half);
    let top = |u: f32| 9.6 + 5.6 * ((-u / w - 0.55) / 0.45).clamp(0.0, 1.0);
    let n = (w * 2.0 / 2.1).max(4.0) as i32;
    let bay = w * 2.0 / n as f32;
    let glass = s.p.glass(Glass::Office);
    for i in 0..n {
        let u = -w + i as f32 * bay;
        let h = top(u + bay / 2.0);
        s.b.bar(white, &f, u, u + bay, 4.2, h, -1.0, 0.25, 0);
        // Fluted pier ending in a finial, with a narrow window beside.
        s.b.bar(white, &f, u, u + bay * 0.34, 4.2, h + 0.9, 0.0, 0.6, 0);
        if !s.far() {
            s.b.bar(
                shade,
                &f,
                u + bay * 0.14,
                u + bay * 0.2,
                4.2,
                h + 0.5,
                0.6,
                0.63,
                skip::BACK,
            );
            let uw = [u + bay * 0.46, u + bay * 0.88];
            for v in [4.9, 7.2] {
                s.b.rect(glass, &f, uw[0], uw[1], v, v + 1.6, 0.27);
            }
            s.b.bar(white, &f, uw[0], uw[1], h, h + 0.5, -0.2, 0.35, 0);
        }
    }
    s.b.bar(white, &f, -w, w, 3.8, 4.3, 0.0, 0.8, skip::BACK);
    for i in 0..(w / 2.6) as i32 {
        let u = -w * 0.35 + i as f32 * 4.2;
        if u + 3.6 < w {
            s.b.rect(s.p.glass(Glass::Shop), &f, u, u + 3.4, 0.5, 3.0, 0.05);
            let g = s.paint(0x2c5a3c);
            s.b.quad(
                g,
                [
                    f.at(u, 2.9, 1.5),
                    f.at(u + 3.6, 2.9, 1.5),
                    f.at(u + 3.6, 3.7, 0.1),
                    f.at(u, 3.7, 0.1),
                ],
            );
        }
    }
    // Marquee under a fan of feathers.
    let c = -w * 0.7;
    let mw = 4.6;
    let gold = s.paint(0xd9b25c);
    s.b.bar(gold, &f, c - mw, c + mw, 3.7, 5.6, 0.2, 2.9, 0);
    let board = f.moved(c, 0.0, 2.9);
    s.b.rect(
        s.paint(0x17181a),
        &board,
        -mw + 0.2,
        mw - 0.2,
        3.9,
        5.2,
        0.02,
    );
    if !s.far() {
        sign(
            s,
            &board,
            [0.0, 4.6, 0.05],
            Font::Poster,
            0.42,
            0xf5f0e0,
            "TONIGHT  AN EVENING WITH",
        );
        sign(
            s,
            &board,
            [0.0, 4.02, 0.05],
            Font::Poster,
            0.42,
            0xf5f0e0,
            "THE MILE HIGH ORGAN",
        );
        for v in [3.78, 5.4] {
            bulbs_line(s, &board, [-mw, mw], v);
        }
    }
    let k = if s.near() { 11 } else { 5 };
    for i in 0..k {
        let a = PI * (i as f32 + 0.5) / k as f32;
        let (u, v) = (a.cos() * 2.5, a.sin() * 1.75);
        let skin = [s.paint(0xf1ead8), s.paint(0xb8433c)][i as usize % 2];
        s.b.tube(
            skin,
            board.at(u * 0.2, 5.6, -0.1),
            board.at(u, 5.6 + v, -0.1),
            0.12,
            0.34,
            6,
            true,
        );
        s.b.sphere(skin, board.at(u, 5.6 + v, -0.1), 0.34, 8);
    }
    s.b.bar(
        s.paint(0xb8433c),
        &board,
        -1.9,
        1.9,
        5.6,
        6.25,
        -0.2,
        0.1,
        0,
    );
    neon::letters(
        s,
        &board,
        [0.0, 5.72, 0.13],
        Font::Sans,
        0.42,
        Some(Glow::White),
        0xffffff,
        "PARAMOUNT",
    );
    // Blade, taller than the front.
    let (v0, v1, u) = (6.6, 21.0, -w + 1.2);
    let body = s.paint(0x6c6a72);
    s.b.bar(body, &f, u - 0.3, u + 0.3, v0, v1, 0.7, 2.9, 0);
    s.b.bar(
        s.paint(0x6d2a2a),
        &f,
        u - 0.4,
        u + 0.4,
        v1,
        v1 + 0.7,
        0.5,
        3.1,
        0,
    );
    s.b.bar(white, &f, u - 0.36, u + 0.36, v0 - 0.4, v0, 0.6, 3.0, 0);
    for d in [-1.0f32, 1.0] {
        let g = f.moved(u + d * 0.3, 0.0, 1.8).turned(d * FRAC_PI_2);
        let step = (v1 - v0 - 0.6) / 9.0;
        for (i, t) in "PARAMOUNT".chars().enumerate() {
            let v = v1 - 0.3 - (i as f32 + 1.0) * step + 0.2;
            neon::letters(
                s,
                &g,
                [0.0, v, 0.05],
                Font::Sans,
                step * 0.74,
                Some(Glow::White),
                0xffffff,
                &t.to_string(),
            );
        }
        for x in [-0.95, 0.95] {
            neon::trace(
                s,
                &g,
                0.06,
                0.05,
                Glow::Blue,
                &[[x, v0 + 0.1], [x, v1 - 0.1]],
            );
        }
        let edge = f.moved(u + d * 0.3, 0.0, 2.92);
        super::forms::bulbs(
            s,
            edge.at(0.0, v0, 0.0),
            edge.at(0.0, v1, 0.0),
            0.45,
            0.06,
            Glow::Bulb,
        );
    }
    if s.near() {
        for v in [9.0, 13.0, 17.0] {
            s.lamp(f.at(u, v, 4.2), Glow::Blue.color(), 420.0, 14.0);
        }
        s.lamp(f.at(c, 3.4, 1.6), Glow::Bulb.color(), 900.0, 18.0);
    }
}

/// Hall with a stepped tower and a clock on Pearl Street.
pub fn boulder_courthouse(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, depth) = s.side(&ring, 180.0);
    let stone = Finish {
        pattern: Pattern::Grid,
        surface: "Stone".into(),
        color: "c7b8a2".into(),
        frame: "6b665c".into(),
        glass: "Office".into(),
        bay: 3.4,
        story: 4.2,
        window: [1.5, 2.6],
        ..Finish::default()
    };
    s.volume(&stone, &ring, [0.0, 12.6], RoofShape::Flat, 0.0);
    s.block(
        &stone,
        &f,
        [-half * 0.45, half * 0.45],
        [0.0, 17.0],
        [-depth * 0.8, 0.5],
    );
    s.block(&stone, &f, [-7.0, 7.0], [17.0, 21.5], [-14.0, -1.0]);
    s.block(
        &solid("Stone", "c7b8a2"),
        &f,
        [-4.6, 4.6],
        [21.5, 26.0],
        [-11.0, -2.5],
    );
    clock(s, &f.moved(0.0, 0.0, -2.5), 0.0, 23.6, 1.3, 0.1, true);
    let trim = s.tint(Surface::Stone, 0xd8ccb8);
    for u in [-6.0, -2.0, 2.0, 6.0] {
        s.b.bar(trim, &f, u - 0.5, u + 0.5, 3.0, 17.6, 0.5, 1.0, skip::BACK);
    }
}

/// Pink sandstone hall with two crenelated towers.
pub fn macky(s: &mut Stage) {
    let ring = s.footprint(0);
    let stone = Finish {
        pattern: Pattern::Grid,
        surface: "Stone".into(),
        color: "c09a82".into(),
        frame: "5b4a40".into(),
        glass: "Dark".into(),
        bay: 4.2,
        story: 5.0,
        window: [1.5, 3.0],
        roof: Some("8f5440".into()),
        ..Finish::default()
    };
    s.volume(&stone, &ring, [0.0, 18.0], RoofShape::Hipped, 6.0);
    let (f, half, _) = s.side(&ring, 180.0);
    let trim = s.tint(Surface::Stone, 0xd9c6ae);
    for side in [-1.0, 1.0] {
        let m = f.moved(side * half * 0.62, 0.0, -2.5);
        let tall = if side < 0.0 { 33.0 } else { 27.0 };
        let r = 3.6;
        s.block(&solid("Stone", "c09a82"), &m, [-r, r], [0.0, tall], [-r, r]);
        for q in 0..4 {
            let g = m.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, r);
            for u in [-1.3, 1.3] {
                lancet(s, &g, s.p.void.into(), trim, u, tall - 9.0, 1.3, 6.0);
            }
            for i in 0..4 {
                let u = -r + (i as f32 + 0.25) * r * 0.5;
                s.b.bar(
                    trim,
                    &g,
                    u,
                    u + 0.9,
                    tall,
                    tall + 1.3,
                    -0.4,
                    0.1,
                    skip::BOTTOM,
                );
            }
        }
    }
    lancet(
        s,
        &f.moved(0.0, 0.0, 0.05),
        s.p.glass(Glass::Dark).into(),
        trim,
        0.0,
        4.0,
        6.0,
        11.0,
    );
}

/// First building of the university, in red brick.
pub fn old_main(s: &mut Stage) {
    let ring = s.footprint(0);
    let brick = Finish {
        pattern: Pattern::Grid,
        surface: "BrickRed".into(),
        color: "8c4838".into(),
        frame: "ece6d8".into(),
        glass: "Home".into(),
        bay: 3.2,
        story: 4.4,
        window: [1.2, 2.6],
        roof: Some("5a4f4a".into()),
        ..Finish::default()
    };
    s.volume(&brick, &ring, [0.0, 18.5], RoofShape::Hipped, 5.0);
    let (f, _, _) = s.side(&ring, 90.0);
    let m = f.moved(0.0, 0.0, -2.0);
    s.block(&brick, &m, [-3.2, 3.2], [0.0, 20.0], [-3.2, 3.2]);
    let slate = s.tint(Surface::RoofShingle, 0x5f554e);
    profile(
        &mut s.b,
        slate,
        &plan(&m, [-3.6, 3.6], [-3.6, 3.6]),
        20.0,
        &[(1.0, 0.0), (0.55, 5.5), (0.3, 8.0), (0.0, 9.0)],
    );
}

/// Painted Tajik teahouse.
pub fn dushanbe(s: &mut Stage) {
    let ring = s.footprint(0);
    let blue = Finish {
        roof: Some("6f6a62".into()),
        ..solid("Stucco", "3f7f9f")
    };
    s.volume(&blue, &ring, [0.0, 6.5], RoofShape::Flat, 0.0);
    let colors = [0xe8eef0, 0x1f5f9c, 0xd8812c, 0x2f8a78];
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let w = a.distance(z);
        if w < 3.0 {
            continue;
        }
        let f = Frame::wall(a.extend(0.0), z.extend(0.0));
        let n = (w / 3.0) as u32;
        for k in 0..n {
            let u = w * (k as f32 + 0.5) / n as f32;
            let panel = s.paint(colors[k as usize % 4]);
            s.b.bar(panel, &f, u - 1.3, u + 1.3, 0.4, 5.2, 0.0, 0.12, skip::BACK);
            let mat = Skin::from(s.p.glass(Glass::Shop));
            arched_panel(&mut s.b, mat, &f, [u, 0.9], 1.8, 3.4, 0.15, 8);
            if s.near() {
                let white = s.paint(0xf2f2ec);
                let edge: Vec<Vec3> = arch([u, 3.4], 1.0, 10)
                    .iter()
                    .map(|p| f.at(p[0], p[1], 0.2))
                    .collect();
                s.b.pipe(white, &edge, 0.06, 4);
            }
        }
        let band = s.paint(0xe2dcc4);
        s.b.bar(band, &f, 0.0, w, 5.4, 6.8, 0.0, 0.5, skip::BACK);
    }
}

/// Clusters of blank towers with hooded slots, on a mesa.
pub fn ncar(s: &mut Stage) {
    let red = Finish {
        roof: Some("8a7a6c".into()),
        ..solid("ConcretePanel", "b58a78")
    };
    let skin = s.tint(Surface::ConcretePanel, 0xb58a78);
    let dark = Skin::from(s.p.glass(Glass::Dark));
    let base = Frame::facing(Vec3::ZERO, -0.68);
    s.block(&red, &base, [-52.0, 52.0], [0.0, 8.0], [-13.0, 13.0]);
    for u in [-30.0f32, 30.0] {
        s.block(
            &red,
            &base,
            [u - 16.0, u + 16.0],
            [0.0, 12.5],
            [-18.0, 18.0],
        );
    }
    let towers = [
        (-42.0, -11.0, 26.0),
        (-42.0, 11.0, 24.0),
        (-26.0, 0.0, 31.0),
        (-13.0, 14.0, 21.0),
        (42.0, -11.0, 25.0),
        (42.0, 11.0, 27.0),
        (26.0, 0.0, 32.0),
        (13.0, -14.0, 20.0),
    ];
    for (u, d, h) in towers {
        let m = base.moved(u, 0.0, d);
        s.block(&red, &m, [-6.0, 6.0], [0.0, h], [-4.6, 4.6]);
        for q in 0..4 {
            let out = if q % 2 == 0 { 4.6 } else { 6.0 };
            let g = m.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, out);
            // Slot of dark glass, with a hood boxed out over the top floor.
            let w = if q % 2 == 0 { 1.5 } else { 1.0 };
            s.b.rect(dark, &g, -w, w, 1.0, h - 1.2, 0.05);
            if q % 2 == 0 {
                s.b.bar(skin, &g, -w - 2.2, w + 2.2, h - 3.4, h + 0.9, -1.0, 1.7, 0);
                for x in [-w - 1.3, w + 1.3] {
                    s.b.bar(
                        skin,
                        &g,
                        x - 0.5,
                        x + 0.5,
                        h - 7.5,
                        h - 3.4,
                        0.0,
                        1.7,
                        skip::BACK,
                    );
                }
            }
            for v in 1..(h / 4.0) as u32 {
                s.b.rect(skin, &g, -w, w, v as f32 * 4.0, v as f32 * 4.0 + 0.7, 0.08);
            }
        }
    }
}

/// Lattice of concrete arches with faceted panes.
pub fn conservatory(s: &mut Stage) {
    let ring = s.footprint(0);
    let (c, axis, half) = kit::bounding_box(&ring);
    let across = axis.perp();
    let h = 15.0;
    let glass = Skin::from(s.p.frosted);
    let rib = s.tint(Surface::ConcreteWall, 0xcfcabd);
    let (n, m) = if s.far() { (4, 4) } else { (10, 8) };
    let at = |i: f32, k: f32| {
        let t = k / m as f32 * PI;
        let x = i / n as f32 * 2.0 - 1.0;
        (c + axis * x * half.x - across * t.cos() * half.y).extend(t.sin().powf(0.8) * h)
    };
    for i in 0..n {
        for k in 0..m {
            let (i, k) = (i as f32, k as f32);
            s.b.quad(
                glass,
                [
                    at(i, k + 1.0),
                    at(i, k),
                    at(i + 1.0, k),
                    at(i + 1.0, k + 1.0),
                ],
            );
            if !s.far() {
                s.b.tube(rib, at(i, k), at(i + 1.0, k + 1.0), 0.22, 0.22, 4, false);
                s.b.tube(rib, at(i + 1.0, k), at(i, k + 1.0), 0.22, 0.22, 4, false);
            }
        }
    }
    for i in [0, n] {
        let end: Vec<Vec3> = (0..=m).map(|k| at(i as f32, k as f32)).collect();
        for w in end.windows(2) {
            let foot = c.extend(0.0) + (axis * if i == 0 { -half.x } else { half.x }).extend(0.0);
            let t = if i == 0 {
                [foot, w[1], w[0]]
            } else {
                [foot, w[0], w[1]]
            };
            s.b.tri(glass, t);
        }
        s.b.pipe(rib, &end, 0.35, 5);
    }
    if s.near() {
        s.lamp(c.extend(5.0), [1.0, 0.95, 0.85], 1500.0, 40.0);
    }
}

/// Twin-towered Spanish pavilion beside the lake.
pub fn city_park_pavilion(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, depth) = s.side(&ring, 90.0);
    let wall = Finish {
        roof: Some("9a5a40".into()),
        ..solid("Stucco", "ddd3bb")
    };
    let trim = s.tint(Surface::Stucco, 0xece5d2);
    s.volume(&wall, &ring, [0.0, 7.5], RoofShape::Hipped, 2.5);
    for i in -3..=3 {
        arched_window(s, &f, trim, i as f32 * 4.2, [0.3, 3.0], 2.8, 0.4, 4);
    }
    let tile = s.tint(Surface::RoofTile, 0x9a5a40);
    for side in [-1.0, 1.0] {
        let m = f.moved(side * (half * 0.55), 0.0, -depth * 0.3);
        s.block(&wall, &m, [-2.6, 2.6], [0.0, 13.0], [-2.6, 2.6]);
        for q in 0..4 {
            let g = m.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, 2.6);
            for u in [-1.1, 1.1] {
                arched_panel(&mut s.b, s.p.void.into(), &g, [u, 9.0], 1.3, 11.0, 0.04, 6);
            }
        }
        profile(
            &mut s.b,
            tile,
            &plan(&m, [-3.1, 3.1], [-3.1, 3.1]),
            13.0,
            &[(1.0, 0.0), (0.0, 3.0)],
        );
    }
}

/// Stepped Moderne mausoleum tower.
pub fn tower_of_memories(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, depth) = s.side(&ring, 180.0);
    let pale = solid("Stucco", "d3cbb8");
    s.volume(&pale, &ring, [0.0, 9.0], RoofShape::Flat, 0.0);
    let m = f.moved(0.0, 0.0, -depth / 2.0);
    let r = half.min(depth / 2.0).min(13.0);
    let slot = Skin::from(s.p.glass(Glass::Dark));
    for (k, z0, z1) in [(1.0, 9.0, 34.0), (0.78, 34.0, 42.0), (0.52, 42.0, 48.2)] {
        s.block(&pale, &m, [-r * k, r * k], [z0, z1], [-r * k, r * k]);
        for q in 0..4 {
            let g = m.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, r * k);
            for u in [-0.55, -0.18, 0.18, 0.55] {
                let u = u * r * k;
                s.b.rect(slot, &g, u - 0.7 * k, u + 0.7 * k, z0 + 1.5, z1 - 2.0, 0.04);
            }
        }
    }
}

/// Red sandstone hall with a slim gold-roofed carillon spire.
pub fn ritchie_center(s: &mut Stage) {
    s.parts(|p| p.top() < 40.0);
    let ring = s.footprint(0);
    let h = 22.0;
    if s.massing.part.iter().all(|p| p.top() >= 40.0) {
        s.volume(&s.finish("body"), &ring, [0.0, h], RoofShape::Flat, 0.0);
    }
    let (f, half, _) = s.side(&ring, 0.0);
    let stone = Finish {
        surface: "Stone".into(),
        color: "cdb894".into(),
        ..solid("Stone", "cdb894")
    };
    let trim = s.tint(Surface::Stone, 0xe2d6bc);
    let m = f.moved(-half * 0.55, 0.0, -8.0);
    let r = 4.0;
    s.block(&stone, &m, [-r, r], [0.0, 44.0], [-r, r]);
    for q in 0..4 {
        let g = m.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, r);
        for u in [-1.6, 1.6] {
            arched_panel(&mut s.b, s.p.void.into(), &g, [u, 33.0], 1.7, 40.0, 0.04, 8);
        }
        s.b.bar(
            trim,
            &g,
            -r - 0.4,
            r + 0.4,
            43.4,
            44.4,
            0.0,
            0.5,
            skip::BACK,
        );
    }
    let gold = Skin::from(s.m.gold_lit);
    profile(
        &mut s.b,
        gold,
        &plan(&m, [-r, r], [-r, r]),
        44.4,
        &[(1.0, 0.0), (0.0, 20.0)],
    );
}

/// Name in neon or paint across a cornice, for hotels with roof signs.
pub fn roof_letters(s: &mut Stage, bearing: f32, h: f32, glow: Glow, text: &str) {
    let (f, _, _) = s.side(&s.footprint(0), bearing);
    let z = s.entry.height + 0.6;
    let g = f.moved(0.0, 0.0, -1.0);
    let w = neon::width(text, h);
    let steel = s.paint(0x2a2c2e);
    if s.far() {
        s.b.rect(
            s.m.glow(glow),
            &g,
            -w / 2.0,
            w / 2.0,
            z + h * 0.3,
            z + h * 0.7,
            0.0,
        );
        return;
    }
    neon::write(s, &g, [0.0, z + 0.6, 0.1], h, glow, text);
    let (a, b) = (g.at(-w / 2.0, z + 0.4, -0.1), g.at(w / 2.0, z + 0.4, -0.1));
    lattice(
        &mut s.b,
        steel,
        a,
        b,
        a + Vec3::Z * h,
        b + Vec3::Z * h,
        (w / h) as u32 + 1,
        0.04,
    );
}

fn bulbs_line(s: &mut Stage, f: &Frame, [a, z]: [f32; 2], v: f32) {
    super::forms::bulbs(
        s,
        f.at(a, v, 0.06),
        f.at(z, v, 0.06),
        0.35,
        0.05,
        Glow::Bulb,
    );
}

/// Brick brewery with a mansard tower and a corbeled chimney.
pub fn tivoli(s: &mut Stage) {
    // The survey gives the crown of the tower and the chimney plain tops.
    let crown = |p: &super::massing::Part| p.z[0] >= 2700;
    s.parts(|p| !crown(p) && p.finish != "stack");
    let cream = s.tint(Surface::Stone, 0xe0d2b2);
    let brick = s.tint(Surface::BrickRed, 0x8e4c3a);
    let blue = Finish {
        roof: Some("6fa3cf".into()),
        ..solid("BrickRed", "8e4c3a")
    };
    let slate = s.tint(Surface::RoofShingle, 0x5c6a66);
    let parts: Vec<([f32; 2], Vec<Vec2>)> = s
        .massing
        .part
        .iter()
        .map(|p| ([p.bottom(), p.top()], p.outline()))
        .collect();
    let main = kit::centroid(
        &parts
            .iter()
            .max_by(|a, b| a.0[1].total_cmp(&b.0[1]))
            .map(|p| p.1.clone())
            .unwrap_or_default(),
    );
    for ([z0, z1], ring) in &parts {
        // Cream string courses and a corbeled cornice on the brew house.
        if *z1 >= 12.0 && *z1 < 30.0 && main.distance(kit::centroid(ring)) < 24.0 {
            for i in 0..ring.len() {
                let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
                let w = a.distance(z);
                if w < 1.5 {
                    continue;
                }
                let f = Frame::wall(a.extend(0.0), z.extend(0.0));
                s.b.bar(cream, &f, 0.0, w, z1 - 0.9, z1 - 0.1, -0.1, 0.5, skip::BACK);
                if s.near() && *z0 > 0.0 {
                    let n = (w / 0.7) as u32;
                    for k in 0..n {
                        let u = (k as f32 + 0.5) * w / n as f32;
                        s.b.bar(
                            brick,
                            &f,
                            u - 0.16,
                            u + 0.16,
                            z1 - 1.5,
                            z1 - 0.9,
                            0.0,
                            0.3,
                            skip::BACK,
                        );
                    }
                }
            }
        }
        // Long wings with standing-seam blue roofs.
        let (c, axis, h) = kit::bounding_box(ring);
        if *z0 == 0.0 && (6.0..9.5).contains(z1) && h.x.min(h.y) > 9.0 && h.x.max(h.y) < 30.0 {
            let f = Frame::facing(c.extend(0.0), axis.y.atan2(axis.x));
            let (a, b) = (h.y * 0.8, h.x * 0.8);
            s.volume(
                &blue,
                &plan(&f, [-a, a], [-b, b]),
                [*z1, z1 + 3.2],
                RoofShape::Hipped,
                3.0,
            );
        }
    }
    let Some(([z0, _], ring)) = parts.iter().find(|p| p.0[0] >= 27.0) else {
        return;
    };
    // Concave mansard with a dormer on each side, a widow's walk, and a spire.
    profile(
        &mut s.b,
        cream,
        ring,
        *z0,
        &[(1.0, 0.0), (1.22, 0.3), (1.22, 0.7), (0.9, 0.8)],
    );
    profile(
        &mut s.b,
        slate,
        ring,
        z0 + 0.7,
        &[(1.08, 0.0), (0.9, 1.6), (0.76, 3.6), (0.62, 6.2)],
    );
    profile(
        &mut s.b,
        cream,
        ring,
        z0 + 6.9,
        &[(0.62, 0.0), (0.74, 0.25), (0.74, 0.6), (0.0, 0.6)],
    );
    let c = kit::centroid(ring);
    s.b.tube(
        s.paint(0x4d4a45),
        c.extend(z0 + 7.4),
        c.extend(z0 + 16.0),
        0.22,
        0.04,
        6,
        false,
    );
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let w = a.distance(z);
        if w < 4.0 {
            continue;
        }
        let f = Frame::wall(a.extend(0.0), z.extend(0.0)).moved(w / 2.0, 0.0, 0.0);
        s.b.bar(
            cream,
            &f,
            -1.25,
            1.25,
            z0 + 0.8,
            z0 + 3.0,
            -1.6,
            0.35,
            skip::BACK,
        );
        arched_panel(
            &mut s.b,
            cream,
            &f,
            [0.0, z0 + 2.8],
            2.5,
            z0 + 3.0,
            0.34,
            10,
        );
        arched_panel(
            &mut s.b,
            s.p.glass(Glass::Office).into(),
            &f,
            [0.0, z0 + 1.1],
            1.4,
            z0 + 2.8,
            0.38,
            8,
        );
        // Triple arches below the cornice.
        for u in [-w * 0.27, 0.0, w * 0.27] {
            let g = f.moved(0.0, 0.0, 0.4);
            arched_window(s, &g, cream, u, [z0 - 4.6, z0 - 2.4], w * 0.17, 0.2, 2);
        }
    }
    // Chimney with flared corbels and the name painted down the side.
    let stack: Option<Vec2> = s.part("stack").map(|p| kit::centroid(&p.outline()));
    if let Some(p) = stack {
        let foot = p.extend(0.0);
        let dark = s.tint(Surface::BrickRed, 0x7d4334);
        let k = s.sides(2.0);
        let shaft = [
            (2.3, 0.0),
            (2.05, 12.0),
            (1.75, 29.0),
            (1.85, 29.2),
            (1.85, 29.8),
            (1.75, 30.0),
            (1.75, 31.4),
            (2.3, 33.6),
            (2.5, 34.6),
            (2.5, 35.6),
            (2.2, 36.0),
            (0.0, 36.0),
        ];
        s.b.lathe(dark, foot, &shaft, k);
        for d in [225.0f32, 45.0] {
            let f = Frame::facing(foot, (90.0 - d).to_radians());
            for (i, t) in "TIVOLI".chars().enumerate() {
                sign(
                    s,
                    &f,
                    [0.0, 26.4 - i as f32 * 2.0, 2.02 - i as f32 * -0.02],
                    Font::Highway,
                    1.6,
                    0xf1e8d2,
                    &t.to_string(),
                );
            }
        }
    }
    // Red diamond on the brew house, toward the light rail.
    if let Some((_, r)) = parts.iter().find(|p| (p.0[0] - 12.5).abs() < 0.2) {
        for bearing in [225.0, 135.0] {
            let (f, half, _) = s.side(r, bearing);
            let g = f.moved(-half * 0.55, 14.6, 0.35);
            for (r, skin) in [(2.5, s.paint(0xf3ead8)), (2.25, s.paint(0xb3202c))] {
                let q = [[-r * 1.25, 0.0], [0.0, -r], [r * 1.25, 0.0], [0.0, r]]
                    .map(|q| g.at(q[0], q[1], if r > 2.3 { 0.0 } else { 0.03 }));
                s.b.quad(skin, q);
            }
            neon::letters(
                s,
                &g,
                [0.0, -0.45, 0.06],
                Font::Script,
                1.5,
                Some(Glow::White),
                0xffffff,
                "Tivoli",
            );
        }
    }
    if s.near() {
        let c = c.extend(0.0);
        for d in [
            Vec2::new(16.0, 16.0),
            Vec2::new(16.0, -14.0),
            Vec2::new(-16.0, 14.0),
        ] {
            s.floodlight(c + d.extend(17.5), c + Vec3::Z * 28.0, 7000.0);
        }
    }
}

/// Gilded cross, 2 m tall.
fn cross(s: &mut Stage, f: &Frame, z: f32) {
    if s.far() {
        return;
    }
    let gold = s.paint(0x8a7440);
    s.b.bar(gold, f, -0.07, 0.07, z, z + 2.0, -0.07, 0.07, 0);
    s.b.bar(gold, f, -0.55, 0.55, z + 1.3, z + 1.44, -0.07, 0.07, 0);
}
