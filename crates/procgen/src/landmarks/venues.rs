//! Theaters, neon signs, stadiums, and amusement parks.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::civic::sign;
use super::forms::{
    arched_panel, bulbs, clock, colonnade, figure, lattice, lattice_tower, pediment,
    ring_of_columns, us_flag,
};
use super::massing::{RoofShape, profile};
use super::neon;
use super::stage::{Stage, circle, plan};
use super::style::{Finish, Glow, Pattern};
use crate::kit::{self, Frame, Skin, skip};
use crate::palette::{Font, Glass};

fn solid(surface: &str, color: &str) -> Finish {
    Finish {
        pattern: Pattern::Solid,
        surface: surface.into(),
        color: color.into(),
        ..Finish::default()
    }
}

/// Marquee box over the sidewalk with lit changeable-letter boards on three
/// sides, bulbs below, and neon edges.
#[allow(clippy::too_many_arguments)]
pub fn marquee(
    s: &mut Stage,
    f: &Frame,
    u: f32,
    [width, out]: [f32; 2],
    v: f32,
    color: u32,
    glow: Glow,
    lines: [&str; 2],
) {
    let body = s.paint(color);
    let h = 1.7;
    let w = width / 2.0;
    s.b.bar(body, f, u - w, u + w, v, v + h, 0.0, out, 0);
    let board = Skin::from(s.m.board);
    let front = f.moved(u, 0.0, out);
    let mut faces = vec![(front, w)];
    for side in [-1.0f32, 1.0] {
        let g = front
            .moved(side * w, 0.0, -out / 2.0)
            .turned(side * FRAC_PI_2);
        faces.push((g, out / 2.0));
    }
    for (g, w) in faces {
        s.b.rect(board, &g, -w + 0.15, w - 0.15, v + 0.25, v + h - 0.25, 0.03);
        if s.far() {
            continue;
        }
        let size = if w > 2.0 { 0.42 } else { 0.24 };
        for (i, t) in lines.iter().enumerate() {
            let z = v + h - 0.3 - size - i as f32 * (size + 0.18);
            sign(s, &g, [0.0, z, 0.05], Font::Poster, size, 0x1a1a1c, t);
        }
        for z in [v + 0.08, v + h - 0.08] {
            neon::trace(s, &g, 0.08, 0.035, glow, &[[-w, z], [w, z]]);
        }
    }
    if s.near() {
        // Rows of bulbs under the soffit.
        for k in 0..4 {
            let d = out * (k as f32 + 0.5) / 4.0;
            bulbs(
                s,
                f.at(u - w + 0.3, v - 0.05, d),
                f.at(u + w - 0.3, v - 0.05, d),
                0.45,
                0.05,
                Glow::Bulb,
            );
        }
        for x in [-w * 0.5, w * 0.5] {
            s.lamp(
                f.at(u + x, v - 0.5, out * 0.6),
                Glow::Bulb.color(),
                420.0,
                16.0,
            );
        }
        s.lamp(front.at(0.0, v + h, 1.5), glow.color(), 160.0, 14.0);
    }
}

fn brick_box(s: &mut Stage, surface: &str, color: &str, h: f32) -> (Frame, f32, f32) {
    let ring = s.footprint(0);
    s.volume(
        &solid(surface, color),
        &ring,
        [0.0, h],
        RoofShape::Flat,
        0.0,
    );
    s.side(&ring, 180.0)
}

/// Brick front with a round-gabled corner tower and an arched V marquee.
pub fn fillmore(s: &mut Stage) {
    let ring = s.footprint(0);
    let red = solid("BrickRed", "96523f");
    let (f, half, depth) = s.side(&ring, 180.0);
    s.volume(&red, &ring, [0.0, 8.8], RoofShape::Flat, 0.0);
    s.volume(
        &red,
        &plan(&f, [-half * 0.8, half * 0.8], [-depth * 0.95, -7.0]),
        [8.6, 13.0],
        RoofShape::Gabled,
        3.6,
    );
    let tan = s.tint(Surface::Stucco, 0xc9a77c);
    let cream = s.tint(Surface::Stucco, 0xe4d6b8);
    // Tan ground floor that steps up behind the marquee.
    s.b.bar(tan, &f, -half, half, 0.0, 4.6, 0.0, 0.18, skip::BACK);
    s.b.bar(tan, &f, half * 0.5, half, 4.6, 6.6, 0.0, 0.18, skip::BACK);
    s.b.bar(tan, &f, -half, half, 8.5, 9.1, -0.3, 0.3, 0);
    if !s.far() {
        for i in 0..5 {
            let u = -half * 0.35 + i as f32 * half * 0.27;
            s.b.bar(cream, &f, u - 0.5, u + 0.5, 7.0, 8.0, 0.0, 0.12, skip::BACK);
            s.b.rect(red.skin(s.m), &f, u - 0.25, u + 0.25, 7.25, 7.75, 0.13);
        }
    }
    // Corner tower under a round gable, at Clarkson Street.
    let w = 4.6;
    let t = f.moved(-half + w, 0.0, 0.25);
    s.block(&red, &t, [-w, w], [0.0, 11.0], [-9.0, 0.0]);
    for (g, d) in [(t, 0.0), (t.moved(-w, 0.0, -4.5).turned(-FRAC_PI_2), 0.0)] {
        let r = w - 0.2;
        arched_panel(
            &mut s.b,
            red.skin(s.m),
            &g,
            [0.0, 8.0],
            r,
            11.0,
            d + 0.02,
            14,
        );
        let n = if s.near() { 18 } else { 8 };
        super::forms::archivolt(&mut s.b, tan, &g, [0.0, 8.0], r, 11.0, 0.8, [-0.6, 0.3], n);
        arched_panel(
            &mut s.b,
            s.p.glass(Glass::Home).into(),
            &g,
            [0.0, 8.6],
            1.5,
            10.6,
            0.06,
            10,
        );
        s.b.bar(cream, &g, -w, w, 7.4, 8.2, 0.0, 0.35, skip::BACK);
        for u in [-w + 0.4, w - 0.4] {
            s.b.bar(tan, &g, u - 0.5, u + 0.5, 0.0, 11.4, 0.0, 0.3, skip::BACK);
        }
    }
    us_flag(s, t.at(0.0, 15.2, -4.0), 6.0);
    let (sides, len) = vee(
        s,
        &f,
        0.0,
        [6.4, 4.2],
        [3.6, 5.2],
        0x1b1b1f,
        ["TONIGHT SOLD OUT", "DOORS 7 SHOW 8"],
    );
    let crimson = s.paint(0x9c1f2c);
    let dark = s.paint(0x2a1c30);
    for (g, skin) in sides.iter().zip([crimson, dark]) {
        // Half arches rise toward the round "F".
        arched_panel(&mut s.b, skin, g, [0.0, 5.2], len * 0.96, 5.25, 0.0, 14);
        s.b.rect(skin, g, -len, len, 5.2, 5.5, -0.02);
        let h = (len * 1.3 / neon::width("Fillmore", 1.0)).min(1.2);
        neon::letters(
            s,
            g,
            [0.0, 5.7, 0.05],
            Font::Script,
            h * 1.1,
            Some(Glow::White),
            0xf4f0e6,
            "Fillmore",
        );
        let arc: Vec<[f32; 2]> = super::forms::arch([0.0, 5.2], len * 0.96, 14);
        neon::trace(s, g, 0.06, 0.035, Glow::Red, &arc);
    }
    let nose = f.moved(0.0, 0.0, 4.25);
    let gold = s.paint(0xf0b92c);
    s.b.disc(gold, nose.at(0.0, 7.6, 0.2), nose.n, 1.25, 24);
    s.b.disc(s.paint(0x1c3f7c), nose.at(0.0, 7.6, 0.12), nose.n, 1.5, 24);
    s.b.bar(dark, &nose, -0.3, 0.3, 5.2, 6.6, -0.4, 0.05, 0);
    neon::letters(
        s,
        &nose,
        [0.0, 6.95, 0.24],
        Font::Script,
        1.35,
        Some(Glow::Gold),
        0x1a1a1c,
        "F",
    );
}

/// Stucco front between two corner towers with red tile roofs, and a broad
/// letter board over the doors.
pub fn ogden(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, _) = s.side(&ring, 180.0);
    let tan = solid("Stucco", "c9a68a");
    s.volume(&tan, &ring, [0.0, 9.0], RoofShape::Flat, 0.0);
    let cream = s.tint(Surface::Stucco, 0xe8dcc6);
    let green = s.tint(Surface::Stucco, 0x9aa58c);
    let tile = s.tint(Surface::RoofTile, 0x96432f);
    let w = half.min(11.0);
    let tower = w * 0.27;
    s.block(&tan, &f, [-w + tower, w - tower], [8.0, 10.2], [-3.0, -0.2]);
    // Tiled eave with patterned panels below.
    s.b.bar(
        green,
        &f,
        -w + tower,
        w - tower,
        8.7,
        9.6,
        -0.2,
        0.1,
        skip::BACK,
    );
    s.b.bar(cream, &f, -w + tower, w - tower, 9.6, 9.9, -0.2, 0.9, 0);
    let e = [
        f.at(-w + tower, 9.9, 1.0),
        f.at(w - tower, 9.9, 1.0),
        f.at(w - tower, 11.0, -1.6),
        f.at(-w + tower, 11.0, -1.6),
    ];
    s.b.quad(tile, e);
    for d in [-1.0f32, 1.0] {
        let g = f.moved(d * (w - tower), 0.0, 0.0);
        s.block(&tan, &g, [-tower, tower], [0.0, 10.4], [-5.0, 0.7]);
        let face = g.moved(0.0, 0.0, 0.7);
        s.b.bar(
            green,
            &face,
            -tower,
            tower,
            9.2,
            10.0,
            0.0,
            0.08,
            skip::BACK,
        );
        s.b.bar(cream, &face, -tower, tower, 0.0, 1.1, 0.0, 0.2, skip::BACK);
        // Pedimented window, and a dark poster case below.
        s.b.bar(cream, &face, -0.95, 0.95, 5.0, 8.0, 0.0, 0.22, skip::BACK);
        s.b.rect(s.p.glass(Glass::Dark), &face, -0.6, 0.6, 5.4, 7.6, 0.24);
        if !s.far() {
            pediment(&mut s.b, cream, &face, [-1.2, 1.2], 7.9, 0.6, [0.0, 0.35]);
            s.b.rect(cream, &face, -0.04, 0.04, 5.4, 7.6, 0.27);
            s.b.rect(cream, &face, -0.6, 0.6, 6.5, 6.6, 0.27);
        }
        s.b.bar(cream, &face, -0.95, 0.95, 1.7, 4.0, 0.0, 0.12, skip::BACK);
        s.b.rect(s.paint(0x2c2448), &face, -0.7, 0.7, 2.0, 3.7, 0.14);
        let c = g.at(0.0, 0.0, -2.0).truncate();
        let r = tower + 1.1;
        let square = plan(
            &Frame::facing(c.extend(0.0), f.n.y.atan2(f.n.x)),
            [-r, r],
            [-r - 0.4, r + 0.6],
        );
        s.b.slab(cream, &kit::polygon(&square), 10.3, 10.55);
        profile(&mut s.b, tile, &square, 10.55, &[(1.0, 0.0), (0.0, 2.3)]);
        s.b.lathe(
            cream,
            c.extend(12.7),
            &[(0.18, 0.0), (0.25, 0.25), (0.0, 0.6)],
            8,
        );
    }
    // The letter board hangs nearly flat on the wall.
    let board = f.moved(0.0, 0.0, 0.9);
    let (bw, z0, z1) = (w - tower * 2.0 + 0.2, 3.7, 8.5);
    s.b.bar(s.paint(0x26262a), &f, -bw, bw, z0, z1, -0.1, 0.88, 0);
    s.b.rect(
        s.m.board,
        &board,
        -bw + 0.15,
        bw - 0.15,
        z0 + 0.15,
        z1 - 0.15,
        0.0,
    );
    let h = (bw * 1.75 / s.p.text_width(Font::Poster, 1.0, "OGDEN THEATRE")).min(1.15);
    sign(
        s,
        &board,
        [0.0, z1 - 0.3 - h, 0.03],
        Font::Poster,
        h,
        0xa3212b,
        "OGDEN THEATRE",
    );
    if !s.far() {
        for (i, t) in [
            "TONIGHT",
            "THE FRONT RANGERS",
            "FRI NO VACANCY  SAT SOLD OUT",
        ]
        .into_iter()
        .enumerate()
        {
            sign(
                s,
                &board,
                [0.0, z1 - 1.9 - h - i as f32 * 0.72 + 0.6, 0.03],
                Font::Poster,
                0.44,
                0x1c1c1e,
                t,
            );
        }
        for i in 0..8 {
            let u = -bw + 0.6 + (bw * 2.0 - 1.2) * (i as f32 + 0.5) / 8.0;
            s.b.bar(
                s.paint(0xe9e6de),
                &f,
                u - bw * 0.105,
                u + bw * 0.105,
                0.1,
                3.0,
                0.0,
                0.1,
                skip::BACK,
            );
            s.b.rect(
                s.p.glass(Glass::Shop),
                &f,
                u - bw * 0.085,
                u + bw * 0.085,
                0.4,
                2.7,
                0.12,
            );
        }
    }
    s.b.tube(
        s.paint(0x6c6e70),
        f.at(0.0, 10.0, -2.5),
        f.at(0.0, 16.5, -2.5),
        0.06,
        0.03,
        5,
        false,
    );
    if s.near() {
        for u in [-bw * 0.5, bw * 0.5] {
            s.lamp(board.at(u, 3.2, 0.8), Glow::Bulb.color(), 500.0, 16.0);
            s.floodlight(board.at(u, 9.2, 2.2), board.at(u, 6.0, 0.0), 700.0);
        }
    }
}

/// Patterned tan brick, a blue ground floor, and a V marquee under script
/// letters.
pub fn bluebird(s: &mut Stage) {
    let (f, half, _) = brick_box(s, "BrickTan", "b99c74", 8.6);
    let trim = s.tint(Surface::Stucco, 0xe6dfd0);
    let blue = s.paint(0x4d5f9e);
    let brown = s.tint(Surface::BrickBrown, 0x7c5a44);
    let w = half;
    s.b.bar(trim, &f, -w - 0.2, w + 0.2, 8.0, 8.7, -0.3, 0.45, 0);
    s.b.bar(
        s.paint(0x54509c),
        &f,
        -w,
        w,
        3.3,
        3.55,
        0.0,
        0.3,
        skip::BACK,
    );
    s.b.rect(blue, &f, -w, w, 0.0, 3.3, 0.03);
    // Diamond courses in darker brick.
    if !s.far() {
        for (z, h) in [(3.9, 0.1), (6.9, 0.1), (7.5, 0.16)] {
            s.b.bar(brown, &f, -w, w, z, z + h, 0.0, 0.05, skip::BACK);
        }
        let n = (w * 2.0 / 0.9) as i32;
        for i in 0..n {
            let u = -w + (i as f32 + 0.5) * 2.0 * w / n as f32;
            s.b.bar(
                brown,
                &f,
                u - 0.16,
                u + 0.16,
                7.1,
                7.4,
                0.0,
                0.05,
                skip::BACK,
            );
        }
    }
    for k in [-0.78, -0.55, 0.55, 0.78] {
        let u = k * w;
        s.b.bar(
            s.paint(0x37519c),
            &f,
            u - 0.75,
            u + 0.75,
            4.3,
            6.7,
            0.0,
            0.12,
            skip::BACK,
        );
        s.b.rect(
            s.p.glass(Glass::Home),
            &f,
            u - 0.6,
            u + 0.6,
            4.45,
            6.55,
            0.14,
        );
        s.b.rect(trim, &f, u - 0.6, u + 0.6, 5.7, 5.8, 0.15);
    }
    for i in 0..4 {
        let c = f.at(-w * 0.95 + i as f32 * w * 0.633, 8.7, 0.0);
        s.b.lathe(
            trim,
            c,
            &[
                (0.3, 0.0),
                (0.12, 0.25),
                (0.42, 0.55),
                (0.36, 0.8),
                (0.1, 0.95),
                (0.0, 1.1),
            ],
            10,
        );
    }
    for u in [-w * 0.72, w * 0.72] {
        s.b.rect(s.p.glass(Glass::Shop), &f, u - 0.6, u + 0.6, 0.7, 2.5, 0.05);
    }
    s.b.rect(s.p.glass(Glass::Shop), &f, -2.2, 2.2, 0.1, 2.7, 0.05);
    let (sides, len) = vee(
        s,
        &f,
        0.0,
        [3.7, 2.8],
        [3.1, 5.0],
        0x3f8fd0,
        ["TONIGHT", "ALL AGES"],
    );
    for g in &sides {
        let h = (len * 1.75 / neon::width("Bluebird", 1.0)).min(1.7);
        neon::letters(
            s,
            g,
            [0.0, 5.05, 0.0],
            Font::Script,
            h * 1.35,
            Some(Glow::Blue),
            0xf2f3ee,
            "Bluebird",
        );
        s.b.bar(
            s.paint(0x2f86c8),
            g,
            -len * 0.9,
            len * 0.9,
            5.0,
            5.15,
            -0.3,
            0.02,
            0,
        );
    }
    // White fin with a round head at the point of the V.
    let nose = f.moved(0.0, 0.0, 2.6);
    let white = s.paint(0xeeece2);
    s.b.bar(white, &nose, -0.2, 0.2, 3.1, 7.6, -0.7, 0.35, 0);
    for d in [-1.0f32, 1.0] {
        let g = nose.moved(d * 0.2, 0.0, -0.2).turned(d * FRAC_PI_2);
        s.b.disc(white, g.at(0.0, 7.6, 0.02), g.n, 0.85, 20);
        s.b.disc(blue, g.at(0.0, 7.6, 0.05), g.n, 0.6, 20);
        let ring: Vec<[f32; 2]> = (0..=18)
            .map(|i| i as f32 / 18.0 * TAU)
            .map(|a| [a.cos() * 0.75, 7.6 + a.sin() * 0.75])
            .collect();
        bulb_path(s, &g, 0.08, &ring, 0.26);
        let bird = [
            [-0.4, 7.5],
            [0.0, 7.75],
            [0.35, 7.65],
            [0.1, 7.45],
            [-0.4, 7.5],
        ];
        neon::trace(s, &g, 0.1, 0.025, Glow::White, &bird);
    }
    let front = nose.moved(0.0, 0.0, 0.36);
    bulb_path(s, &front, 0.04, &[[0.0, 3.3], [0.0, 7.5]], 0.3);
    if s.near() {
        s.lamp(nose.at(0.0, 6.0, 1.5), Glow::Blue.color(), 220.0, 14.0);
    }
}

/// Cream terra-cotta temple front with a carved figure over a tall window.
pub fn mayan(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, _) = s.side(&ring, 270.0);
    s.volume(
        &solid("BrickRed", "8d5a48"),
        &ring,
        [0.0, 9.5],
        RoofShape::Flat,
        0.0,
    );
    let clay = s.tint(Surface::ConcreteBlock, 0xd9c49a);
    let trim = s.tint(Surface::Stucco, 0xc9b183);
    let (red, teal, gold, brown) = (
        s.paint(0x9c3a2a),
        s.paint(0x5f9aa0),
        s.paint(0xd6a13a),
        s.paint(0x5c3a26),
    );
    let w = half.min(8.0);
    // Three setbacks toward the name on top.
    for (k, z1, d) in [(1.0, 10.8, 0.0), (0.8, 12.6, 0.35), (0.5, 15.4, 0.7)] {
        s.b.bar(clay, &f, -w * k, w * k, 0.0, z1, -1.2, d, 0);
        for z in [z1 - 0.9, z1 - 4.2] {
            for m in [-1.0f32, 1.0] {
                let u = m * w * (k - 0.09);
                s.b.bar(
                    teal,
                    &f,
                    u - w * 0.08,
                    u + w * 0.08,
                    z,
                    z + 0.35,
                    d,
                    d + 0.06,
                    skip::BACK,
                );
            }
        }
    }
    let g = f.moved(0.0, 0.0, 0.72);
    sign(
        s,
        &g,
        [0.0, 14.1, 0.05],
        Font::Sans,
        0.95,
        0x9c3a2a,
        "MAYAN",
    );
    // Gabled frame around a tall stepped window.
    let c = w * 0.36;
    let path = [[-c, 4.8], [-c, 11.6], [0.0, 13.5], [c, 11.6], [c, 4.8]];
    if !s.far() {
        for q in path.windows(2) {
            s.b.tube(
                trim,
                g.at(q[0][0], q[0][1], 0.05),
                g.at(q[1][0], q[1][1], 0.05),
                0.16,
                0.16,
                5,
                true,
            );
        }
    }
    let k = c * 0.5;
    let tall =
        [[-k, 4.8], [k, 4.8], [k, 9.0], [0.0, 10.6], [-k, 9.0]].map(|q| g.at(q[0], q[1], 0.04));
    s.b.quad(brown, [tall[0], tall[1], tall[2], tall[4]]);
    s.b.tri(brown, [tall[4], tall[2], tall[3]]);
    if !s.far() {
        for i in 0..10 {
            for j in 0..4 {
                let (u, v) = (-k + (j as f32 + 0.5) * k / 2.0, 5.1 + i as f32 * 0.4);
                let t = [[0.0, -0.16], [0.16, 0.0], [0.0, 0.16], [-0.16, 0.0]]
                    .map(|q| g.at(u + q[0], v + q[1], 0.06));
                s.b.quad([teal, gold][((i + j) % 2) as usize], t);
            }
        }
        for i in 0..5 {
            let a = PI * (i as f32 + 0.5) / 5.0;
            s.b.tube(
                gold,
                g.at(0.0, 9.1, 0.06),
                g.at(a.cos() * k * 0.9, 9.1 + a.sin() * 1.1, 0.06),
                0.05,
                0.05,
                4,
                false,
            );
        }
    }
    // Seated figure with a headdress.
    let cream = s.tint(Surface::Stucco, 0xe9dcc0);
    let m = g.moved(0.0, 10.6, 0.0);
    s.b.bar(red, &m, -0.55, 0.55, 0.0, 0.9, 0.0, 0.55, skip::BACK);
    s.b.bar(cream, &m, -0.3, 0.3, 0.9, 1.5, 0.0, 0.6, skip::BACK);
    s.b.bar(gold, &m, -0.95, 0.95, 1.45, 1.62, 0.0, 0.65, skip::BACK);
    s.b.lathe(
        gold,
        m.at(0.0, 1.6, 0.25),
        &[(0.42, 0.0), (0.34, 0.35), (0.0, 0.85)],
        8,
    );
    for d in [-1.0f32, 1.0] {
        s.b.tube(
            cream,
            m.at(d * 0.5, 0.8, 0.3),
            m.at(d * 1.0, 0.35, 0.55),
            0.13,
            0.1,
            6,
            true,
        );
        s.b.bar(
            teal,
            &m,
            d * 1.05 - 0.22,
            d * 1.05 + 0.22,
            0.1,
            0.65,
            0.1,
            0.4,
            skip::BACK,
        );
    }
    // Low letter board across the front, and doors below.
    s.b.bar(
        s.paint(0x1d2226),
        &f,
        -w * 0.82,
        w * 0.82,
        3.3,
        4.6,
        0.6,
        2.4,
        0,
    );
    let board = f.moved(0.0, 0.0, 2.4);
    if !s.far() {
        for (u, t) in [
            (-0.55, "NOW SHOWING"),
            (0.0, "MATINEES DAILY"),
            (0.55, "MIDNIGHT SHOW"),
        ] {
            sign(
                s,
                &board,
                [u * w, 3.75, 0.04],
                Font::Poster,
                0.34,
                0xf2efe4,
                t,
            );
        }
        for z in [3.38, 4.52] {
            neon::trace(
                s,
                &board,
                0.05,
                0.03,
                Glow::Green,
                &[[-w * 0.8, z], [w * 0.8, z]],
            );
        }
        for i in -2..=2 {
            s.b.rect(
                s.p.glass(Glass::Shop),
                &f,
                i as f32 * 1.7 - 0.7,
                i as f32 * 1.7 + 0.7,
                0.1,
                2.6,
                0.74,
            );
        }
    }
    // Scalloped yellow blade on the center line.
    let yellow = s.paint(0xd9a63a);
    s.b.bar(yellow, &f, -0.2, 0.2, 5.0, 10.8, 1.0, 2.3, 0);
    for d in [-1.0f32, 1.0] {
        let g = f.moved(d * 0.2, 0.0, 1.65).turned(d * FRAC_PI_2);
        s.b.rect(teal, &g, -0.45, 0.45, 5.2, 10.6, 0.02);
        for (i, t) in "MAYAN".chars().enumerate() {
            neon::letters(
                s,
                &g,
                [0.0, 9.3 - i as f32 * 1.0, 0.05],
                Font::Sans,
                0.78,
                Some(Glow::Orange),
                0xf4ead0,
                &t.to_string(),
            );
        }
        neon::trace(
            s,
            &g,
            0.06,
            0.03,
            Glow::Green,
            &[
                [-0.55, 5.1],
                [0.55, 5.1],
                [0.55, 10.7],
                [-0.55, 10.7],
                [-0.55, 5.1],
            ],
        );
    }
    if s.near() {
        s.lamp(f.at(0.0, 3.0, 1.6), Glow::Bulb.color(), 500.0, 16.0);
        s.lamp(f.at(0.0, 8.0, 3.6), Glow::Orange.color(), 110.0, 16.0);
    }
}

pub fn aurora_fox(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, depth) = s.side(&ring, 0.0);
    let hut = solid("MetalCorrugated", "9a9d9e");
    let cream = Finish {
        roof: None,
        ..solid("Stucco", "ddd0b4")
    };
    s.volume(
        &hut,
        &plan(&f, [-half * 0.9, half * 0.9], [-depth, -8.0]),
        [0.0, 9.5],
        RoofShape::Round,
        7.0,
    );
    s.block(&cream, &f, [-half, half], [0.0, 6.2], [-9.0, 0.0]);
    let k = s.sides(3.0);
    s.b.lathe(
        s.p.glass(Glass::Shop),
        f.at(0.0, 0.0, -0.5),
        &[(3.4, 0.2), (3.4, 3.2)],
        k,
    );
    marquee(
        s,
        &f,
        0.0,
        [8.0, 2.4],
        3.2,
        0xa32a22,
        Glow::Red,
        ["ON STAGE NOW", "AURORA FOX"],
    );
    // The 61-foot sign stands on the marquee.
    let red = s.paint(0xb5261e);
    s.b.bar(red, &f, -0.3, 0.3, 4.9, 18.2, 0.0, 2.2, 0);
    for side in [-1.0f32, 1.0] {
        let g = f.moved(side * 0.3, 0.0, 1.1).turned(side * FRAC_PI_2);
        for (i, c) in ["F", "O", "X"].iter().enumerate() {
            neon::write(s, &g, [0.0, 14.8 - i as f32 * 2.9, 0.08], 2.2, Glow::Red, c);
        }
        neon::write(s, &g, [0.0, 7.0, 0.08], 0.34, Glow::Gold, "AURORA");
        for r in [0.85, 1.0] {
            neon::trace(
                s,
                &g,
                0.08,
                0.04,
                Glow::Gold,
                &[[-r, 5.2], [-r, 17.8], [r, 17.8], [r, 5.2]],
            );
        }
    }
    if s.near() {
        s.lamp(f.at(0.0, 11.0, 4.0), Glow::Red.color(), 500.0, 25.0);
    }
}

/// Wedge hotel at Five Points, with quoins and a deep bracketed cornice.
pub fn rossonian(s: &mut Stage) {
    s.massing();
    let ring = s.footprint(0);
    let cream = s.tint(Surface::Stone, 0xe2d2b0);
    let maroon = s.paint(0x5c2a28);
    let green = s.paint(0x3d5148);
    let h = s.entry.height;
    // The narrow wall at the point of the wedge holds the door.
    let mut door: Option<(f32, Frame)> = None;
    let c = kit::centroid(&ring);
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let w = a.distance(z);
        if w < 0.6 {
            continue;
        }
        let f = Frame::wall(a.extend(0.0), z.extend(0.0));
        s.b.bar(green, &f, 0.0, w, h - 0.9, h - 0.4, 0.0, 0.5, skip::BACK);
        s.b.bar(maroon, &f, -0.3, w + 0.3, h - 0.4, h + 0.15, -0.4, 1.1, 0);
        s.b.bar(green, &f, 0.0, w, 3.9, 4.3, 0.0, 0.4, skip::BACK);
        if s.near() {
            let n = (w / 0.9) as u32;
            for k in 0..n {
                let u = (k as f32 + 0.5) * w / n as f32;
                s.b.bar(
                    cream,
                    &f,
                    u - 0.12,
                    u + 0.12,
                    h - 0.85,
                    h - 0.42,
                    0.5,
                    0.95,
                    skip::BACK,
                );
            }
        }
        if !s.far() {
            for k in 0..14 {
                let v = 4.6 + k as f32 * 0.46;
                let l = if k % 2 == 0 { 0.75 } else { 0.5 };
                if v < h - 1.2 && w > 1.6 {
                    s.b.bar(cream, &f, 0.0, l, v, v + 0.4, 0.0, 0.06, skip::BACK);
                    s.b.bar(cream, &f, w - l, w, v, v + 0.4, 0.0, 0.06, skip::BACK);
                }
            }
        }
        if w > 8.0 {
            for k in 0..(w / 5.0) as u32 {
                let u = k as f32 * 5.0 + 1.0;
                s.b.rect(s.p.glass(Glass::Shop), &f, u, u + 3.2, 0.7, 3.4, 0.04);
            }
        }
        let far = f.at(w / 2.0, 0.0, 0.0).truncate().distance(c);
        if w < 6.0 && door.as_ref().is_none_or(|d| far > d.0) {
            door = Some((far, f.moved(w / 2.0, 0.0, 0.0)));
        }
    }
    let f = door.map_or_else(|| s.side(&ring, 45.0).0, |d| d.1);
    s.b.rect(s.paint(0x6e4524), &f, -0.7, 0.7, 0.1, 2.5, 0.08);
    let tile = s.tint(Surface::RoofTile, 0x7c3a30);
    s.b.quad(
        tile,
        [
            f.at(-1.9, 3.1, 1.5),
            f.at(1.9, 3.1, 1.5),
            f.at(1.7, 3.9, 0.1),
            f.at(-1.7, 3.9, 0.1),
        ],
    );
    let g = f.moved(0.0, 0.0, 1.52);
    s.b.bar(s.paint(0xd8a92e), &g, -1.9, 1.9, 2.6, 3.12, -0.12, 0.0, 0);
    neon::letters(
        s,
        &g,
        [0.0, 2.68, 0.03],
        Font::Poster,
        0.36,
        Some(Glow::Gold),
        0x3a1a16,
        "ROSSONIAN",
    );
    s.b.tube(
        s.paint(0xb8b6ae),
        f.at(0.0, h, -1.5),
        f.at(0.0, h + 6.0, -1.5),
        0.07,
        0.04,
        5,
        false,
    );
    if s.near() {
        s.lamp(f.at(0.0, 2.4, 1.6), [1.0, 0.8, 0.5], 180.0, 10.0);
    }
}

/// Outline shapes for motel signs, as neon paths on a unit scale.
fn emblem(id: &str) -> (Vec<Vec<[f32; 2]>>, Glow) {
    let v = |p: &[[f32; 2]]| p.to_vec();
    match id {
        "sign-lazy-c" => (
            vec![v(&[[-0.6, 0.6], [-0.3, 1.0], [0.3, 1.0], [0.6, 0.6]])],
            Glow::Red,
        ),
        "sign-big-bunny" => (
            vec![
                v(&[
                    [-0.9, 0.3],
                    [-0.6, 0.8],
                    [0.0, 0.9],
                    [0.5, 0.7],
                    [0.8, 0.8],
                    [0.9, 0.6],
                    [0.6, 0.4],
                    [0.4, 0.2],
                    [-0.3, 0.2],
                    [-0.9, 0.3],
                ]),
                v(&[
                    [0.5, 0.75],
                    [0.25, 1.4],
                    [0.45, 1.35],
                    [0.62, 0.8],
                    [0.6, 1.45],
                    [0.78, 1.35],
                    [0.75, 0.8],
                ]),
            ],
            Glow::White,
        ),
        "sign-kings-inn" => (
            vec![v(&[
                [-0.8, 0.2],
                [-0.95, 1.1],
                [-0.45, 0.65],
                [0.0, 1.4],
                [0.45, 0.65],
                [0.95, 1.1],
                [0.8, 0.2],
                [-0.8, 0.2],
            ])],
            Glow::Gold,
        ),
        "sign-mon-chalet" => (
            vec![
                v(&[[-1.0, 0.2], [0.0, 1.2], [1.0, 0.2]]),
                v(&[[-0.7, 0.2], [0.0, 0.9], [0.7, 0.2]]),
            ],
            Glow::Blue,
        ),
        "sign-white-swan" => (
            vec![v(&[
                [0.7, 0.9],
                [0.5, 1.4],
                [0.2, 1.3],
                [0.4, 0.8],
                [0.3, 0.4],
                [-0.2, 0.7],
                [-0.9, 0.8],
                [-0.6, 0.2],
                [0.3, 0.1],
                [0.55, 0.5],
                [0.4, 0.95],
                [0.5, 1.15],
                [0.7, 0.9],
            ])],
            Glow::White,
        ),
        "sign-ahwahnee" => (
            vec![v(&[
                [0.0, 0.0],
                [-0.6, 0.6],
                [-0.35, 1.5],
                [0.35, 1.5],
                [0.6, 0.6],
                [0.0, 0.0],
            ])],
            Glow::Orange,
        ),
        "sign-branding-iron" => (
            vec![
                v(&[[-1.0, 0.4], [0.5, 0.4]]),
                v(&[
                    [0.5, 0.0],
                    [0.5, 0.9],
                    [0.9, 0.9],
                    [0.9, 0.5],
                    [0.5, 0.5],
                    [0.9, 0.0],
                ]),
            ],
            Glow::Red,
        ),
        _ => (
            // Arrow that sweeps down to the driveway.
            vec![
                v(&[[1.0, 1.2], [-0.4, 1.2], [-0.8, 0.8], [-0.8, 0.0]]),
                v(&[[-1.05, 0.3], [-0.8, 0.0], [-0.55, 0.3]]),
            ],
            Glow::Pink,
        ),
    }
}

/// Flat painted shape, visible from both sides.
fn cutout(s: &mut Stage, f: &Frame, color: u32, d: f32, p: &[[f32; 2]]) {
    let skin = Skin::new(s.m.sheet, kit::rgb(color));
    let ring: Vec<Vec2> = p.iter().map(|&c| c.into()).collect();
    let (pts, idx) = kit::triangulate(&kit::polygon(&ring));
    for t in idx.as_chunks::<3>().0 {
        let q = t.map(|i| pts[i as usize]).map(|c| f.at(c.x, c.y, d));
        s.b.tri(skin, q);
    }
}

/// Cowboy cook leaning on a plank sign over a blue ribbon.
fn chuck_wagon_sign(s: &mut Stage) {
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let (wood, dark, blue) = (s.paint(0x4a3026), s.paint(0x2e2622), s.paint(0x3a86ac));
    for u in [-0.5, 0.9] {
        s.b.tube(
            dark,
            f.at(u, 0.0, 0.0),
            f.at(u, 4.4, 0.0),
            0.1,
            0.1,
            8,
            false,
        );
    }
    for i in 0..6 {
        let u = -0.6 + i as f32 * 0.42;
        let top = 8.6 + [0.0, 0.25, 0.1, 0.3, 0.05, 0.2][i];
        s.b.bar(wood, &f, u, u + 0.38, 4.6, top, -0.1, 0.1, 0);
    }
    s.b.bar(blue, &f, -0.3, 2.3, 7.7, 8.4, -0.16, 0.16, 0);
    for i in 0..8 {
        // The ribbon sags at both ends.
        let u = -2.2 + i as f32 * 0.6;
        let v = 3.7 - 0.05 * (i as f32 - 3.5).powi(2) * 0.5;
        s.b.bar(blue, &f, u, u + 0.6, v, v + 1.4, -0.2, 0.2, 0);
    }
    for i in 0..3 {
        let v = 2.7 - i as f32 * 0.5;
        s.b.bar(s.paint(0xe0b030), &f, -0.4, 0.9, v, v + 0.38, -0.1, 0.1, 0);
    }
    for (g, m) in [(f, 1.0f32), (f.flipped(), -1.0)] {
        let u = 0.72 * m;
        neon::letters(
            s,
            &g,
            [1.0 * m, 7.82, 0.18],
            Font::Sans,
            0.48,
            None,
            0xf2f0ea,
            "DAVIES'",
        );
        let white = Some(Glow::White);
        neon::letters(
            s,
            &g,
            [u, 6.4, 0.13],
            Font::Script,
            0.9,
            white,
            0xf6f2e8,
            "chuck",
        );
        neon::letters(
            s,
            &g,
            [u, 5.3, 0.13],
            Font::Script,
            0.9,
            white,
            0xf6f2e8,
            "wagon",
        );
        neon::letters(
            s,
            &g,
            [0.2 * m, 3.8, 0.23],
            Font::Poster,
            1.0,
            white,
            0xf6f2e8,
            "DINER",
        );
        if s.near() {
            let edge = [
                [-2.1, 3.5],
                [2.1, 3.5],
                [2.1, 5.0],
                [-2.1, 5.0],
                [-2.1, 3.5],
            ];
            bulb_path(s, &g, 0.24, &edge, 0.3);
        }
    }
    // The cook stands at the left, as seen from the east.
    let shapes: [(u32, &[[f32; 2]]); 8] = [
        (
            0x2f5f8c,
            &[
                [-1.8, 5.1],
                [-1.5, 5.1],
                [-1.2, 6.6],
                [-1.0, 5.2],
                [-0.8, 5.3],
                [-0.8, 7.0],
                [-1.7, 7.0],
            ],
        ),
        (
            0x4a2a1e,
            &[[-1.9, 4.7], [-1.4, 4.7], [-1.5, 5.3], [-1.8, 5.3]],
        ),
        (
            0xb83a2c,
            &[
                [-2.0, 8.6],
                [-1.0, 8.6],
                [-0.7, 7.6],
                [-0.2, 7.9],
                [-0.3, 8.1],
                [-0.8, 8.0],
                [-1.0, 7.2],
                [-2.1, 7.2],
            ],
        ),
        (
            0xf0eee6,
            &[[-1.8, 8.2], [-1.0, 8.2], [-0.8, 6.3], [-2.0, 6.3]],
        ),
        (0x4a8ac0, &[[-1.7, 8.75], [-1.1, 8.75], [-1.3, 8.2]]),
        (
            0xd8a480,
            &[
                [-1.65, 9.4],
                [-1.15, 9.4],
                [-1.15, 8.8],
                [-1.4, 8.6],
                [-1.65, 8.8],
            ],
        ),
        (
            0xe8e4d8,
            &[
                [-2.05, 9.35],
                [-0.75, 9.35],
                [-0.7, 9.5],
                [-1.1, 9.55],
                [-1.15, 9.95],
                [-1.65, 9.95],
                [-1.7, 9.55],
                [-2.1, 9.5],
            ],
        ),
        (
            0xd8a480,
            &[[-0.35, 8.1], [-0.15, 8.1], [-0.1, 8.5], [-0.35, 8.5]],
        ),
    ];
    for (i, (color, p)) in shapes.into_iter().enumerate() {
        for side in [-1.0, 1.0] {
            cutout(s, &f, color, side * (0.1 + i as f32 * 0.012), p);
        }
    }
    if s.near() {
        s.lamp(f.at(0.0, 5.0, 2.5), Glow::Bulb.color(), 260.0, 16.0);
        s.lamp(f.at(0.0, 5.0, -2.5), Glow::Bulb.color(), 260.0, 16.0);
    }
}

/// Red and blue panels on a white pylon.
fn la_vista_sign(s: &mut Stage) {
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let (white, red, blue) = (s.paint(0xe8e8e4), s.paint(0xb03a34), s.paint(0x4a8fb8));
    s.b.bar(white, &f, 0.4, 1.2, 0.0, 7.8, -0.15, 0.15, 0);
    s.b.bar(red, &f, -2.6, 2.4, 5.9, 7.3, -0.3, 0.3, 0);
    s.b.bar(blue, &f, -2.1, 2.7, 3.9, 5.8, -0.26, 0.26, 0);
    for g in [f, f.flipped()] {
        let m = g.r.dot(f.r);
        let at = [-0.1 * m, 6.15, 0.33];
        neon::letters(
            s,
            &g,
            at,
            Font::Script,
            1.15,
            Some(Glow::White),
            0xf4f0e8,
            "La Vista",
        );
        let at = [0.3 * m, 4.2, 0.29];
        neon::letters(
            s,
            &g,
            at,
            Font::Poster,
            1.3,
            Some(Glow::Red),
            0xc83a3a,
            "MOTEL",
        );
        let e = [
            [-2.0, 4.0],
            [2.6, 4.0],
            [2.6, 5.7],
            [-2.0, 5.7],
            [-2.0, 4.0],
        ];
        neon::trace(s, &g, 0.28, 0.025, Glow::Blue, &e.map(|[u, v]| [u * m, v]));
    }
    if s.near() {
        s.lamp(f.at(0.0, 5.0, 2.5), Glow::Pink.color(), 180.0, 16.0);
        s.lamp(f.at(0.0, 5.0, -2.5), Glow::Pink.color(), 180.0, 16.0);
    }
}

/// Slanted green panel with an arrow of bulbs over a yellow notice board.
fn lakewood_lodge_sign(s: &mut Stage) {
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let green = s.paint(0x2f7044);
    for u in [-1.5, 1.7] {
        s.b.tube(
            green,
            f.at(u, 0.0, 0.0),
            f.at(u, 5.4, 0.0),
            0.16,
            0.16,
            10,
            false,
        );
    }
    let panel = [[-3.3, 4.8], [3.0, 4.6], [2.6, 7.5], [-3.6, 8.4]];
    let roundel: Vec<[f32; 2]> = (0..20)
        .map(|i| {
            let a = i as f32 / 20.0 * TAU;
            [-1.9 + a.cos() * 1.3, 9.0 + a.sin() * 1.3]
        })
        .collect();
    for d in [-0.2, 0.2] {
        cutout(s, &f, 0x2f7044, d, &panel);
        cutout(s, &f, 0x2f7044, d, &roundel);
        cutout(
            s,
            &f,
            0xe8dcb0,
            d,
            &[
                [-0.4, 9.6],
                [2.6, 7.9],
                [2.3, 7.5],
                [3.7, 7.4],
                [3.1, 8.6],
                [2.8, 8.2],
                [-0.2, 10.0],
            ],
        );
    }
    for i in 0..4 {
        let [a, b] = [panel[i], panel[(i + 1) % 4]].map(|[u, v]| f.at(u, v, 0.0));
        s.b.tube(green, a, b, 0.22, 0.22, 4, false);
    }
    s.b.bar(s.paint(0xe6c81e), &f, -1.3, 1.5, 2.2, 4.4, -0.1, 0.1, 0);
    for g in [f, f.flipped()] {
        let m = g.r.dot(f.r);
        let cream = 0xf4e8c8;
        let at = [-0.2 * m, 6.4, 0.24];
        neon::letters(
            s,
            &g,
            at,
            Font::Script,
            1.35,
            Some(Glow::Gold),
            cream,
            "Lakewood",
        );
        let at = [-0.2 * m, 5.0, 0.24];
        neon::letters(s, &g, at, Font::Sans, 1.4, Some(Glow::Gold), cream, "LODGE");
        for (i, line) in ["LOW RATES", "KITCHEN APT.", "WEEKLY RATE"]
            .into_iter()
            .enumerate()
        {
            let at = [0.1 * m, 3.8 - i as f32 * 0.62, 0.12];
            neon::letters(s, &g, at, Font::Sans, 0.26, None, 0x201c18, line);
        }
        if s.near() {
            let arrow = [[-0.3, 9.75], [2.75, 8.0]].map(|[u, v]| [u * m, v]);
            bulb_path(s, &g, 0.24, &arrow, 0.22);
        }
        let ring: Vec<[f32; 2]> = roundel.iter().map(|&[u, v]| [u * m, v]).collect();
        neon::trace(s, &g, 0.24, 0.04, Glow::Gold, &ring);
        neon::letters(
            s,
            &g,
            [-1.9 * m, 8.4, 0.24],
            Font::Script,
            1.3,
            None,
            cream,
            "L",
        );
    }
    if s.near() {
        s.lamp(f.at(0.0, 6.0, 2.5), Glow::Gold.color(), 200.0, 16.0);
        s.lamp(f.at(0.0, 6.0, -2.5), Glow::Gold.color(), 200.0, 16.0);
    }
}

/// Pylon sign at a Colfax motel or diner.
pub fn motel_sign(s: &mut Stage) {
    let id = s.entry.id.clone();
    match id.as_str() {
        "sign-chuckwagon" => return chuck_wagon_sign(s),
        "sign-la-vista" => return la_vista_sign(s),
        "sign-lakewood-lodge" => return lakewood_lodge_sign(s),
        _ => {}
    }
    let (name, second, color, trim, glow) = match id.as_str() {
        "sign-riviera" => ("RIVIERA", "MOTEL", 0xb82a24, 0xf0ece0, Glow::Red),
        "sign-branding-iron" => ("BRANDING IRON", "MOTEL", 0x5c3a22, 0xd8b070, Glow::Orange),
        "sign-lazy-c" => ("LAZY C", "MOTEL", 0xf0ece0, 0x8a2a20, Glow::Red),
        "sign-big-bunny" => ("BIG BUNNY", "MOTEL", 0xf2f0ea, 0xd66a9a, Glow::Pink),
        "sign-kings-inn" => ("KINGS INN", "VACANCY", 0x9c2420, 0xd8a63a, Glow::Gold),
        "sign-mon-chalet" => ("MON CHALET", "MOTEL", 0x5a3b28, 0xe8dcc0, Glow::Blue),
        "sign-white-swan" => ("WHITE SWAN", "MOTEL", 0x24508c, 0xf0f0ec, Glow::White),
        _ => ("AHWAHNEE", "MOTEL", 0xb8662a, 0x2f6e66, Glow::Orange),
    };
    // Stands beside the street, across the traffic.
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let steel = s.paint(trim);
    let body = s.paint(color);
    let w = 2.3;
    for d in [-1.2, 1.2] {
        s.b.tube(
            steel,
            f.at(d, 0.0, 0.0),
            f.at(d, 8.6, 0.0),
            0.13,
            0.13,
            8,
            true,
        );
    }
    s.b.bar(body, &f, -w, w, 4.6, 6.6, -0.25, 0.25, 0);
    s.b.bar(steel, &f, -w * 0.75, w * 0.75, 3.4, 4.3, -0.2, 0.2, 0);
    let (paths, art) = emblem(&id);
    for g in [f, f.flipped()] {
        if s.far() {
            s.b.rect(s.m.glow(glow), &g, -w * 0.7, w * 0.7, 5.4, 5.9, 0.27);
            continue;
        }
        let h = (1.1f32).min(w * 1.85 / neon::width(name, 1.0));
        neon::letters(
            s,
            &g,
            [0.0, 5.6 - h / 2.0, 0.27],
            Font::Script,
            h * 1.1,
            None,
            trim,
            name,
        );
        neon::write(s, &g, [0.0, 5.6 - h / 2.0, 0.32], h, glow, name);
        let h2 = (0.55f32).min(w * 1.3 / neon::width(second, 1.0));
        neon::write(s, &g, [0.0, 3.62, 0.26], h2, Glow::Red, second);
        let e = w - 0.08;
        neon::trace(
            s,
            &g,
            0.3,
            0.03,
            art,
            &[[-e, 4.7], [e, 4.7], [e, 6.5], [-e, 6.5], [-e, 4.7]],
        );
        for p in &paths {
            let p: Vec<[f32; 2]> = p.iter().map(|q| [q[0] * 1.35, 6.8 + q[1] * 1.35]).collect();
            neon::trace(s, &g, 0.12, 0.045, art, &p);
        }
    }
    if !s.far() {
        // Painted backing behind the emblem.
        for p in &paths {
            for q in p.windows(2) {
                let at = |c: [f32; 2]| f.at(c[0] * 1.35, 6.8 + c[1] * 1.35, 0.0);
                s.b.tube(body, at(q[0]), at(q[1]), 0.1, 0.1, 4, false);
            }
        }
    }
    if s.near() {
        s.lamp(Vec3::new(2.5, 0.0, 5.0), glow.color(), 200.0, 16.0);
        s.lamp(Vec3::new(-2.5, 0.0, 5.0), glow.color(), 200.0, 16.0);
    }
}

/// Pink tower in three tiers beside the entrance, with a bulb-lined arch in
/// each side of the middle tier, and a tiered fountain.
pub fn casa_bonita(s: &mut Stage) {
    let ring = s.footprint(0);
    // The tower stands before the building's southeast corner, by the aerial.
    let m = Frame::facing(Vec3::new(28.6, -31.4, 0.0), -FRAC_PI_2);
    s.volume(
        &solid("Stucco", "e0798f"),
        &ring,
        [0.0, 7.0],
        RoofShape::Flat,
        0.0,
    );
    let pink = solid("Stucco", "e0798f");
    let rose = s.tint(Surface::Stucco, 0xe0798f);
    let trim = s.tint(Surface::Stucco, 0xf6ebe4);
    for (g, w) in super::halls::sides(&ring, 5.0) {
        // White coping over a row of beads, and the rear left plain.
        s.b.bar(trim, &g, 0.0, w, 6.5, 7.15, -0.3, 0.25, 0);
        let behind = g.at(w / 2.0, 0.0, 0.0).distance(m.o) < 7.0;
        if s.far() || g.n.y > 0.5 || behind {
            continue;
        }
        s.b.bar(trim, &g, 0.0, w, 0.0, 0.7, 0.0, 0.12, skip::BACK);
        if s.near() {
            crate::facades::dentils(&mut s.b, &g, trim, [0.0, w], 6.2, [0.2, 0.28, 0.2]);
        }
        let n = (w / 7.0) as u32;
        for i in 0..n {
            let u = w * (i as f32 + 0.5) / n as f32;
            let dark = s.p.glass(Glass::Dark);
            s.b.rect(dark, &g, u - 0.6, u + 0.6, 2.4, 4.6, 0.04);
            for [a, z, v0, v1] in [
                [-0.8, 0.8, 4.6, 4.85],
                [-0.8, -0.6, 2.4, 4.6],
                [0.6, 0.8, 2.4, 4.6],
            ] {
                s.b.bar(trim, &g, u + a, u + z, v0, v1, 0.0, 0.15, skip::BACK);
            }
            // Balcony with an iron rail.
            s.b.bar(trim, &g, u - 1.1, u + 1.1, 1.95, 2.35, 0.0, 0.7, skip::BACK);
            let iron = s.paint(0x242426);
            s.b.bar(iron, &g, u - 1.05, u + 1.05, 3.1, 3.15, 0.62, 0.67, 0);
            if s.near() {
                for k in 0..=10 {
                    let x = u - 1.05 + 0.21 * k as f32;
                    s.b.bar(iron, &g, x - 0.012, x + 0.012, 2.35, 3.1, 0.63, 0.66, 0);
                }
            }
        }
    }
    let red = s.tint(Surface::Stucco, 0xb8404e);
    // Porch at the foot of the tower: four piers, with an arch on each side.
    let b = 5.2;
    let door = m.moved(0.0, 0.0, b - 1.55);
    arched_panel(
        &mut s.b,
        s.p.void.into(),
        &door,
        [0.0, 0.0],
        3.2,
        2.4,
        0.0,
        10,
    );
    s.block(&pink, &m, [-b, b], [4.6, 10.6], [-b, b]);
    let k8 = if s.near() { 12 } else { 6 };
    for q in 0..4 {
        let g = m.turned(q as f32 * FRAC_PI_2).moved(0.0, 0.0, b);
        for u in [-b, b - 1.7] {
            s.b.bar(rose, &g, u, u + 1.7, 0.0, 4.7, -1.7, 0.0, 0);
        }
        // Spandrels close the flat top of the opening into a low arch.
        let r = b - 1.7;
        for i in 0..k8 {
            let u = |i: u32| -r + 2.0 * r * i as f32 / k8 as f32;
            let v = |u: f32| 3.1 + 1.55 * (1.0 - (u / r).powi(2)).max(0.0).sqrt();
            let (a, z) = (u(i), u(i + 1));
            s.b.quad(
                rose,
                [
                    g.at(a, v(a), 0.0),
                    g.at(z, v(z), 0.0),
                    g.at(z, 4.7, 0.0),
                    g.at(a, 4.7, 0.0),
                ],
            );
        }
        // Balustrade with crenels.
        s.b.bar(trim, &g, -b - 0.5, b + 0.5, 10.3, 10.9, -0.6, 0.5, 0);
        if !s.far() {
            for i in 0..11 {
                let u = -b + (i as f32 + 0.5) * b * 2.0 / 11.0;
                s.b.bar(trim, &g, u - 0.28, u + 0.28, 10.9, 11.7, 0.0, 0.35, 0);
                s.b.bar(
                    red,
                    &g,
                    u - 0.16,
                    u + 0.16,
                    9.8,
                    10.2,
                    0.0,
                    0.08,
                    skip::BACK,
                );
            }
        }
    }
    let face = m.moved(0.0, 0.0, b);
    let gilt = 0xb08a3a;
    if !s.far() {
        for (u, t) in [(-3.45, "Casa"), (3.2, "Bonita")] {
            let h = if t == "Casa" { 1.55 } else { 1.4 };
            neon::letters(s, &face, [u, 6.2, 0.1], Font::Script, h, None, gilt, t);
        }
    }
    // Tall oval clock with black numerals straight on the stucco.
    let iron = s.matte(0x1c1c1e);
    let dial = |a: f32, r: f32| [-0.35 + a.sin() * r, 7.75 + a.cos() * r * 1.55];
    for i in 0..if s.far() { 0 } else { 12 } {
        let [u, v] = dial(i as f32 / 12.0 * TAU, 1.0);
        let wide = [0.09, 0.05, 0.09, 0.13][i % 4];
        s.b.rect(iron, &face, u - wide, u + wide, v - 0.19, v + 0.19, 0.03);
    }
    for (a, r) in [(4.7, 0.62), (0.05, 0.6)] {
        let (from, to) = (dial(a + PI, 0.1), dial(a, r));
        let at = |p: [f32; 2]| face.at(p[0], p[1], 0.05);
        s.b.tube(iron, at(from), at(to), 0.05, 0.02, 4, false);
    }
    // Octagonal middle tier, leaning in, with tall arches lined in bulbs.
    let oct = |r: f32| circle(m.o.truncate(), r, 8, m.n.y.atan2(m.n.x) + PI / 8.0);
    profile(&mut s.b, rose, &oct(4.6), 10.6, &[(1.0, 0.0), (0.9, 8.6)]);
    profile(
        &mut s.b,
        trim,
        &oct(4.35),
        18.9,
        &[(1.0, 0.0), (1.12, 0.3), (1.12, 0.8), (0.0, 0.8)],
    );
    for q in 0..if s.far() { 0 } else { 8 } {
        let g = m.turned(q as f32 * TAU / 8.0).moved(0.0, 0.0, 4.12);
        let e = m.turned((q as f32 + 0.5) * TAU / 8.0);
        s.b.tube(
            trim,
            e.at(0.0, 10.8, 4.5),
            e.at(0.0, 18.9, 4.12),
            0.22,
            0.2,
            6,
            false,
        );
        if q % 2 == 1 {
            continue;
        }
        arched_panel(
            &mut s.b,
            s.p.void.into(),
            &g,
            [0.0, 11.8],
            2.1,
            16.2,
            0.09,
            10,
        );
        let n = if s.near() { 12 } else { 6 };
        super::forms::archivolt(
            &mut s.b,
            trim,
            &g,
            [0.0, 11.8],
            2.1,
            16.2,
            0.32,
            [-0.3, 0.3],
            n,
        );
        let mut path = vec![[1.22, 11.9]];
        path.extend(super::forms::arch([0.0, 16.2], 1.22, 12));
        path.push([-1.22, 11.9]);
        bulb_path(s, &g, 0.34, &path, 0.42);
        s.b.bar(trim, &g, -1.5, 1.5, 11.0, 11.8, 0.0, 0.8, 0);
    }
    // Open cupola, gold dome, and figure.
    profile(&mut s.b, rose, &oct(3.1), 19.6, &[(1.0, 0.0), (0.95, 2.4)]);
    for q in 0..8 {
        let g = m.turned(q as f32 * TAU / 8.0).moved(0.0, 0.0, 2.8);
        let lit = s.m.glow(Glow::Bulb).into();
        arched_panel(&mut s.b, lit, &g, [0.0, 20.0], 1.0, 20.9, 0.08, 8);
    }
    profile(
        &mut s.b,
        trim,
        &oct(3.0),
        21.9,
        &[(1.0, 0.0), (1.12, 0.2), (1.12, 0.5), (0.0, 0.5)],
    );
    let gold = Skin::from(s.m.gold_lit);
    let k = s.sides(2.0);
    s.b.lathe(
        gold,
        m.o,
        &[
            (1.9, 22.4),
            (1.85, 22.9),
            (1.45, 23.6),
            (0.8, 24.1),
            (0.3, 24.3),
            (0.3, 24.6),
        ],
        k,
    );
    figure(&mut s.b, gold, m.at(0.0, 24.5, 0.0), 1.5);
    // Fountain at the foot of the steps.
    let c = m.at(0.0, 0.0, b + 5.4);
    let stone = s.tint(Surface::Stucco, 0xe8c8b8);
    s.b.lathe(
        stone,
        c,
        &[(4.4, 0.0), (4.4, 0.7), (4.0, 0.7), (4.0, 0.4)],
        s.sides(4.4),
    );
    s.b.disc(s.m.water, c + Vec3::Z * 0.45, Vec3::Z, 4.0, 20);
    let tiers = [
        (0.8, 0.4),
        (0.6, 1.4),
        (2.3, 1.7),
        (2.2, 1.95),
        (0.5, 1.95),
        (0.4, 3.0),
        (1.6, 3.2),
        (1.5, 3.4),
        (0.35, 3.4),
        (0.3, 4.3),
        (0.9, 4.45),
        (0.8, 4.6),
        (0.15, 4.6),
        (0.0, 5.2),
    ];
    s.b.lathe(stone, c, &tiers, 12);
    if s.near() {
        for d in [-1.0f32, 1.0] {
            let at = m.at(d * 9.0, 0.4, 9.0);
            s.floodlight(at, m.at(0.0, 13.0, 0.0), 6000.0);
            s.lamp(m.at(d * 4.2, 11.5, b + 1.6), [1.0, 0.12, 0.75], 500.0, 16.0);
        }
        s.lamp(m.at(0.0, 3.6, 0.0), [1.0, 0.25, 0.7], 350.0, 14.0);
        s.lamp(c + Vec3::Z * 1.2, [0.9, 0.95, 1.0], 500.0, 12.0);
        s.floodlight(m.at(0.0, 11.4, 5.4), m.at(0.0, 22.0, 0.0), 1200.0);
    }
}

/// Steel horseshoe whose rim swoops up on both sides, with a white horse on
/// the south board.
pub fn empower_field(s: &mut Stage) {
    let ring = s.footprint(0);
    let (c, axis, half) = kit::bounding_box(&ring);
    let north = if axis.y > 0.0 { axis } else { -axis };
    let side = north.perp();
    let steel = s.tint(Surface::MetalPanel, 0xb9bfc4);
    let glass = Skin::from(s.p.glass(Glass::Blue));
    let seats = s.matte(0x274b8f);
    let orange = s.matte(0xd06026);
    let concrete = s.tint(Surface::ConcretePanel, 0xa9a69e);
    let n = if s.far() {
        24
    } else if s.near() {
        72
    } else {
        40
    };
    let (a, b) = (half.x, half.y);
    // Rim height by bearing around the bowl: high over the sidelines.
    let rim = |t: f32| 34.0 + 24.0 * t.sin().abs().powf(1.7);
    let at =
        |t: f32, k: f32, z: f32| (c + north * t.cos() * a * k + side * t.sin() * b * k).extend(z);
    let ts: Vec<f32> = (0..=n).map(|i| i as f32 / n as f32 * TAU).collect();
    for (i, w) in ts.windows(2).enumerate() {
        let (t, u) = (w[0], w[1]);
        // Glass concourse wall, then the steel upper deck leaning out.
        let q = |k0: f32, z0: f32, k1: f32, z1: [f32; 2]| {
            [
                at(t, k0, z0),
                at(u, k0, z0),
                at(u, k1, z1[1]),
                at(t, k1, z1[0]),
            ]
        };
        s.b.quad(concrete, q(0.93, -3.0, 0.93, [7.0, 7.0]));
        s.b.quad(glass, q(0.93, 7.0, 0.95, [21.0, 21.0]));
        let mid = |t: f32| 21.0 + (rim(t) - 21.0) * 0.35;
        s.b.quad(steel, q(0.95, 21.0, 1.0, [mid(t), mid(u)]));
        s.b.quad(
            if i % 2 == 0 {
                steel
            } else {
                steel.shaded(0.92)
            },
            [
                at(t, 1.0, mid(t)),
                at(u, 1.0, mid(u)),
                at(u, 0.97, rim(u)),
                at(t, 0.97, rim(t)),
            ],
        );
        // Seats: upper, club, and lower decks.
        s.b.quad(
            orange,
            [
                at(u, 0.97, rim(u)),
                at(t, 0.97, rim(t)),
                at(t, 0.76, 21.0),
                at(u, 0.76, 21.0),
            ],
        );
        s.b.quad(
            seats,
            [
                at(u, 0.78, 17.0),
                at(t, 0.78, 17.0),
                at(t, 0.5, 1.0),
                at(u, 0.5, 1.0),
            ],
        );
        if !s.far() {
            // Outside bracing, and the light band under the rim.
            s.b.tube(
                steel,
                at(t, 0.94, 0.0),
                at(t, 1.0, mid(t)),
                0.5,
                0.35,
                6,
                false,
            );
            let glow = s.m.glow(if i % 6 < 3 { Glow::Blue } else { Glow::Orange });
            let band = |t: f32, z: f32| at(t, 0.985, rim(t) - z);
            s.b.quad(
                glow,
                [band(t, 1.6), band(u, 1.6), band(u, 1.1), band(t, 1.1)],
            );
        }
        // Curved canopy pipe along the top.
        if s.near() || i % 2 == 0 {
            let u = if s.near() { u } else { ts[(i + 2).min(n)] };
            s.b.tube(
                steel,
                at(t, 0.97, rim(t)),
                at(u, 0.97, rim(u)),
                0.7,
                0.7,
                6,
                false,
            );
        }
    }
    let grass = Skin::from(Surface::Grass);
    let f = Frame::ground(c.extend(0.8), north.y.atan2(north.x));
    s.b.rect(grass, &f, -62.0, 62.0, -36.0, 36.0, 0.0);
    // Scoreboards at both ends; the white horse stands on the south one.
    for (d, w) in [(-1.0f32, 34.0), (1.0, 22.0)] {
        let o = c + north * d * a * 0.84;
        let g = Frame::facing(o.extend(0.0), (north * -d).y.atan2((north * -d).x));
        s.b.bar(s.paint(0x1e3a70), &g, -w, w, 30.0, 47.0, -4.0, 0.0, 0);
        s.b.rect(s.p.void, &g, -w + 2.0, w - 2.0, 32.0, 45.0, 0.1);
        if !s.far() {
            for u in [-w * 0.7, w * 0.7] {
                s.b.bar(steel, &g, u - 1.0, u + 1.0, 12.0, 30.0, -3.0, -1.0, 0);
            }
        }
        if d < 0.0 {
            horse(s, &g.moved(0.0, 47.0, -2.0).turned(PI), 8.2, 0xf4f4f0);
        }
    }
    if s.near() {
        us_flag(s, at(0.0, 0.9, 36.0), 14.0);
    }
}

/// Rearing horse facing the frame's right, `h` tall at the ears.
pub fn horse(s: &mut Stage, f: &Frame, h: f32, color: u32) {
    let coat = s.paint(color);
    let k = h / 9.8;
    let sides = if s.near() { 14 } else { 7 };
    // Limbs as chains of tapering segments: (along, up, out, radius).
    let chains: [&[[f32; 4]]; 8] = [
        // Barrel, chest, and neck
        &[
            [-1.3, 3.6, 0.0, 0.85],
            [-0.8, 4.4, 0.0, 1.15],
            [0.1, 5.5, 0.0, 1.1],
            [0.8, 6.5, 0.0, 1.05],
            [1.3, 7.3, 0.0, 0.8],
            [1.6, 8.3, 0.0, 0.55],
            [2.0, 9.0, 0.0, 0.42],
        ],
        // Head
        &[
            [1.7, 9.2, 0.0, 0.42],
            [2.3, 8.9, 0.0, 0.4],
            [3.1, 8.2, 0.0, 0.24],
            [3.35, 8.0, 0.0, 0.2],
        ],
        // Hind legs
        &[
            [-1.3, 3.7, 0.5, 0.75],
            [-0.7, 2.4, 0.6, 0.45],
            [-1.5, 1.2, 0.6, 0.24],
            [-1.2, 0.2, 0.6, 0.2],
            [-1.0, 0.0, 0.6, 0.3],
        ],
        &[
            [-1.3, 3.7, -0.5, 0.75],
            [-1.1, 2.3, -0.6, 0.45],
            [-2.1, 1.3, -0.6, 0.24],
            [-2.0, 0.2, -0.6, 0.2],
            [-1.8, 0.0, -0.6, 0.3],
        ],
        // Forelegs, pawing
        &[
            [1.0, 6.2, 0.5, 0.55],
            [2.2, 6.3, 0.6, 0.32],
            [2.7, 5.2, 0.6, 0.18],
            [2.3, 4.6, 0.6, 0.2],
        ],
        &[
            [1.0, 6.0, -0.5, 0.55],
            [2.1, 5.5, -0.6, 0.32],
            [2.9, 4.8, -0.6, 0.18],
            [2.8, 4.1, -0.6, 0.2],
        ],
        // Tail
        &[
            [-1.8, 4.1, 0.0, 0.3],
            [-2.7, 4.0, 0.1, 0.4],
            [-3.2, 2.9, 0.2, 0.35],
            [-3.0, 1.6, 0.2, 0.12],
        ],
        // Mane
        &[
            [1.6, 9.5, 0.0, 0.2],
            [1.0, 8.9, 0.0, 0.34],
            [0.5, 7.8, 0.0, 0.36],
            [0.1, 6.9, 0.0, 0.18],
        ],
    ];
    for c in chains {
        for w in c.windows(2) {
            let p = |q: [f32; 4]| f.at(q[0] * k, q[1] * k, q[2] * k);
            s.b.tube(
                coat,
                p(w[0]),
                p(w[1]),
                w[0][3] * k,
                w[1][3] * k,
                sides,
                false,
            );
            if s.near() {
                s.b.sphere(coat, p(w[1]), w[1][3] * k * 0.99, sides);
            }
        }
    }
    for d in [-0.2, 0.2] {
        let ear = f.at(1.7 * k, 9.4 * k, d * k);
        s.b.tube(coat, ear, ear + Vec3::Z * 0.5 * k, 0.14 * k, 0.0, 5, false);
    }
}

/// Masonry and teal glass around a maroon drum with a shallow dome.
pub fn ball_arena(s: &mut Stage) {
    s.parts(|p| p.z[0] < 1900);
    let Some(oval) = s.massing.part.iter().find(|p| p.z[0] == 2000 && p.rise > 0) else {
        return;
    };
    let ring = oval.outline();
    let c = kit::centroid(&ring);
    let maroon = s.tint(Surface::MetalPanel, 0x743038);
    let dark = s.paint(0x33363a);
    let gray = s.tint(Surface::MetalPanel, 0xb4b8b9);
    profile(&mut s.b, maroon, &ring, 14.0, &[(0.98, 0.0), (0.98, 10.6)]);
    profile(
        &mut s.b,
        dark,
        &ring,
        24.4,
        &[(0.98, 0.0), (1.05, 0.5), (1.05, 1.2), (1.0, 1.4)],
    );
    profile(
        &mut s.b,
        gray,
        &ring,
        25.8,
        &[(1.0, 0.0), (0.8, 1.6), (0.5, 3.0), (0.2, 3.7), (0.0, 3.8)],
    );
    for bearing in [45.0f32, 225.0, 330.0] {
        let a = (90.0 - bearing).to_radians();
        let to = Vec2::from_angle(a);
        let out = ring.iter().map(|p| (*p - c).dot(to)).fold(0.0, f32::max);
        let f = Frame::facing((c + to * (out * 0.985)).extend(0.0), a);
        neon::letters(
            s,
            &f,
            [0.0, 18.9, 0.5],
            Font::Sans,
            3.0,
            Some(Glow::White),
            0xffffff,
            "BALL ARENA",
        );
    }
    // Blue banners between masonry piers along the southwest.
    let body = s.footprint(0);
    if s.near() {
        for i in 0..body.len() {
            let (a, z) = (body[i], body[(i + 1) % body.len()]);
            let w = a.distance(z);
            if w < 9.0 {
                continue;
            }
            let f = Frame::wall(a.extend(0.0), z.extend(0.0));
            for k in 0..(w / 9.0) as u32 {
                let u = 4.5 + k as f32 * 9.0;
                let skin = [s.paint(0x1f3f77), s.paint(0x7a2036)][k as usize % 2];
                s.b.bar(skin, &f, u - 0.6, u + 0.6, 6.0, 12.5, 0.1, 0.25, 0);
            }
        }
    }
}

pub fn coors_field(s: &mut Stage) {
    // Far away, the roofline of the stands is enough.
    if s.far() {
        s.parts(|p| p.finish != "steel" && p.ring.len() > 16);
    } else {
        s.massing();
    }
    let ring = s.footprint(0);
    let (c, _, _) = kit::bounding_box(&ring);
    // The entrance stands at 20th and Blake, the south corner.
    let to = Vec2::new(-0.35, -0.94);
    let corner = ring
        .iter()
        .copied()
        .max_by(|a, b| a.dot(to).total_cmp(&b.dot(to)))
        .unwrap_or(c);
    let out = (corner - c).normalize_or(to);
    let r = 15.0;
    let f = Frame::facing((corner - out * 10.0).extend(0.0), out.y.atan2(out.x));
    let brick = s.tint(Surface::BrickRed, 0xb0745c);
    let stone = s.tint(Surface::Stone, 0xd8c6a8);
    let green = s.paint(0x2f4f4f);
    let k = s.sides(r);
    s.b.lathe(
        brick,
        f.o,
        &[
            (r, -2.0),
            (r, 17.0),
            (r - 3.0, 17.0),
            (r - 3.0, 20.0),
            (0.0, 20.0),
        ],
        k,
    );
    let bands = [(5.6, 0.7), (16.4, 0.7)];
    for (z, h) in bands.into_iter().skip(if s.far() { 2 } else { 0 }) {
        s.b.lathe(
            stone,
            f.o,
            &[(r, z), (r + 0.3, z), (r + 0.3, z + h), (r, z + h)],
            k,
        );
    }
    let blue = s.p.glass(Glass::Blue);
    // The clock's pier between two bays, with a pier at each end.
    for (a, w) in [(0.0f32, 2.8), (-0.94, 1.6), (0.94, 1.6)] {
        let g = f.turned(a).moved(0.0, 0.0, r);
        let top = if a == 0.0 { 25.0 } else { 20.6 };
        s.b.bar(brick, &g, -w, w, -2.0, top, -3.0, 0.7, 0);
        if !s.far() {
            s.b.bar(stone, &g, -w - 0.1, w + 0.1, 5.6, 6.3, 0.0, 0.8, skip::BACK);
        }
        s.b.bar(stone, &g, -w - 0.1, w + 0.1, 19.4, 20.0, -3.1, 0.8, 0);
    }
    let bays: &[f32] = if s.far() { &[] } else { &[-0.47, 0.47] };
    for &a in bays {
        let g = f.turned(a).moved(0.0, 0.0, r + 0.02);
        s.b.rect(s.p.void, &g, -3.4, 3.4, 0.0, 4.8, 0.3);
        for (u, v) in [-2.6, 0.0, 2.6]
            .into_iter()
            .flat_map(|u| [(u, 7.6), (u, 12.0)])
        {
            s.b.rect(stone, &g, u - 0.95, u + 0.95, v - 0.3, v + 3.4, 0.12);
            s.b.rect(blue, &g, u - 0.75, u + 0.75, v, v + 3.1, 0.16);
        }
        // Open steel gallery under the letters.
        s.b.bar(green, &g, -4.6, 4.6, 20.0, 20.5, -2.6, 0.6, 0);
        for u in [-3.4, 0.0, 3.4] {
            s.b.bar(green, &g, u - 0.15, u + 0.15, 17.0, 20.0, -0.2, 0.2, 0);
        }
        let text = if a < 0.0 { "COORS" } else { "FIELD" };
        neon::letters(
            s,
            &g,
            [0.0, 20.9, 0.5],
            Font::Sans,
            2.7,
            Some(Glow::White),
            0xf4f2ea,
            text,
        );
    }
    let g = f.moved(0.0, 0.0, r + 0.7);
    s.b.disc(stone, g.at(0.0, 24.6, 0.02), g.n, 2.7, k);
    clock(s, &g, 0.0, 24.6, 2.4, 0.06, true);
    let arcs = if s.far() { 4 } else { 10 };
    let hood = |i: u32| {
        let a = i as f32 / arcs as f32 * PI;
        (3.0 * a.cos(), 24.6 + 3.0 * a.sin())
    };
    for i in 0..arcs {
        let ((u0, z0), (u1, z1)) = (hood(i), hood(i + 1));
        let q = [
            g.at(u0, z0, 0.6),
            g.at(u0, z0, -3.8),
            g.at(u1, z1, -3.8),
            g.at(u1, z1, 0.6),
        ];
        s.b.quad(green, q);
        s.b.quad(green, [q[0], q[3], q[2], q[1]]);
        let q = [g.at(0.0, 24.6, 0.0), g.at(u0, z0, 0.0), g.at(u1, z1, 0.0)];
        s.b.tri(brick, q);
    }
    if s.near() {
        us_flag(s, f.at(0.0, 27.0, r - 1.0), 9.0);
    }
    // Light towers around the bowl.
    if !s.far() {
        for i in 0..6 {
            let a = i as f32 / 6.0 * TAU + 0.4;
            let p = (c + Vec2::from_angle(a) * 92.0).extend(30.0);
            lattice_tower(&mut s.b, green, p, 26.0, [2.0, 1.4], 5, 0.12);
            let h = Frame::facing(p + Vec3::Z * 26.0, a + PI);
            s.b.bar(green, &h, -8.0, 8.0, 0.0, 5.0, -0.4, 0.4, 0);
            if s.near() {
                for x in 0..8 {
                    for y in 0..3 {
                        s.b.disc(
                            s.p.steel,
                            h.at(-7.0 + x as f32 * 2.0, 1.0 + y as f32 * 1.6, 0.45),
                            h.n,
                            0.6,
                            8,
                        );
                    }
                }
            }
        }
    }
}

/// Two-story saloon of flaking whitewashed brick with a red awning and
/// antlers.
pub fn buckhorn(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, depth) = s.side(&ring, 270.0);
    let brick = Finish {
        pattern: Pattern::Grid,
        surface: "BrickPainted".into(),
        color: "b58f80".into(),
        bay: 3.4,
        story: 4.6,
        window: [1.0, 2.0],
        glass: "Home".into(),
        ..Finish::default()
    };
    let w = half.min(4.8);
    let plain = solid("BrickPainted", "c4a89a");
    s.volume(&brick, &ring, [0.0, 4.4], RoofShape::Flat, 0.0);
    s.block(&brick, &f, [-w, w], [0.0, 9.4], [-depth.min(24.0), -0.1]);
    s.block(&plain, &f, [-w, w], [0.0, 9.4], [-0.3, 0.0]);
    let trim = s.paint(0x2c2624);
    let red = s.paint(0xa81e2c);
    let bone = s.paint(0xece6d8);
    s.b.bar(trim, &f, -w - 0.15, w + 0.15, 9.0, 9.8, -0.3, 0.35, 0);
    s.b.rect(bone, &f, -w + 0.3, w - 0.3, 0.0, 1.1, 0.02);
    s.b.rect(
        s.p.glass(Glass::Shop),
        &f,
        -w + 0.4,
        w - 0.4,
        1.1,
        2.9,
        0.04,
    );
    s.b.rect(trim, &f, -1.0, 1.0, 0.0, 2.9, 0.06);
    for i in -1..=1 {
        let u = i as f32 * w * 0.6;
        s.b.bar(trim, &f, u - 0.7, u + 0.7, 7.6, 7.9, 0.0, 0.12, 0);
        s.b.rect(s.p.glass(Glass::Home), &f, u - 0.5, u + 0.5, 5.3, 7.6, 0.04);
        s.b.rect(red, &f, u - 0.5, u + 0.5, 6.7, 7.6, 0.06);
        if s.near() {
            // Mounted antlers.
            for side in [-1.0f32, 1.0] {
                let p = [(0.0, 8.3), (0.35, 8.4), (0.6, 8.75), (0.5, 9.1)]
                    .map(|(du, v)| f.at(u + side * du, v, 0.3));
                s.b.pipe(bone, &p, 0.035, 4);
                s.b.tube(bone, p[2], p[2] + Vec3::Z * 0.4, 0.03, 0.01, 4, false);
            }
        }
    }
    // Awning.
    let (hi, lo) = ((4.7, 0.05), (3.1, 1.6));
    let q = [(-w, lo), (w, lo), (w, hi), (-w, hi)].map(|(u, (v, d))| f.at(u, v, d));
    s.b.quad(red, q);
    for u in [-w, w] {
        let t = [
            f.at(u, lo.0, lo.1),
            f.at(u, hi.0, hi.1),
            f.at(u, lo.0, 0.05),
        ];
        s.b.tri(red, t);
        s.b.tri(red, [t[0], t[2], t[1]]);
    }
    s.b.bar(red, &f, -w, w, 2.8, 3.1, 1.55, 1.6, 0);
    let n = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or(f.n);
    let slope = Frame {
        o: f.at(0.0, 3.5, 1.25),
        r: f.r,
        up: n.cross(f.r),
        n,
    };
    let white = 0xf4eee4;
    let at = [0.0, 0.1, 0.03];
    neon::letters(
        s,
        &slope,
        at,
        Font::Poster,
        0.75,
        None,
        white,
        "BUCKHORN EXCHANGE",
    );
    let at = [0.0, 2.88, 1.62];
    neon::letters(
        s,
        &f,
        at,
        Font::Sans,
        0.18,
        None,
        white,
        "DENVER'S OLDEST RESTAURANT",
    );
    if s.near() {
        s.lamp(f.at(0.0, 5.4, 1.2), Glow::Bulb.color(), 200.0, 10.0);
    }
}

/// Brick power house of 1901 with arches under a low gable, facing the river.
pub fn powerhouse(s: &mut Stage) {
    let ring = s.footprint(0);
    let (a, z) = (ring[ring.len() - 1], ring[0]);
    let f = Frame::wall(a.extend(0.0), z.extend(0.0));
    let w = a.distance(z) / 2.0;
    let f = f.moved(w, 0.0, 0.0);
    let l = 84.0;
    let brick = Finish {
        roof: Some("a9b0b2".into()),
        ..solid("BrickRed", "a8553c")
    };
    let trim = s.tint(Surface::BrickRed, 0x8a4330);
    let glass = Skin::from(s.p.glass(Glass::Office));
    s.volume(
        &brick,
        &plan(&f, [-w, w], [-l, 0.0]),
        [0.0, 20.0],
        RoofShape::Gabled,
        6.0,
    );
    let g = f.moved(0.0, 0.0, 0.03);
    for (u, r, v) in [
        (-w * 0.62, 5.6, 8.6),
        (0.0, 7.2, 10.0),
        (w * 0.62, 5.6, 8.6),
    ] {
        let n = if s.near() { 14 } else { 6 };
        let arch: Vec<Vec3> = (0..=n)
            .map(|i| {
                let a = PI * i as f32 / n as f32;
                g.at(u - a.cos() * r, v + a.sin() * r * 0.6, 0.0)
            })
            .collect();
        s.b.pipe(trim, &arch, 0.28, 5);
        s.b.disc(glass, g.at(u, v + r * 0.2, 0.02), g.n, 1.2, 16);
        for d in [-3.0, 0.0, 3.0] {
            let at = u + d * r / 6.4;
            arched_panel(&mut s.b, glass, &g, [at, 0.6], 1.8, 3.4, 0.02, 8);
            arched_panel(&mut s.b, glass, &g, [at, 5.0], 1.4, 7.0, 0.02, 8);
        }
    }
    let at = [0.0, 16.3, 0.2];
    neon::letters(
        s,
        &g,
        at,
        Font::Sans,
        0.85,
        None,
        0xf2f0ea,
        "RECREATIONAL EQUIPMENT, INC.",
    );
    for q in [-FRAC_PI_2, FRAC_PI_2] {
        let g = f
            .moved(q.signum() * w, 0.0, -l / 2.0)
            .turned(q)
            .moved(0.0, 0.0, 0.03);
        for i in 0..12 {
            let u = (i as f32 + 0.5) * l / 12.0 - l / 2.0;
            arched_panel(&mut s.b, glass, &g, [u, 1.0], 2.8, 9.2, 0.02, 8);
            if !s.far() {
                s.b.bar(trim, &g, u + 2.9, u + 4.1, 0.0, 13.0, 0.0, 0.35, skip::BACK);
            }
        }
    }
    if s.near() {
        for u in [-w * 0.5, w * 0.5] {
            s.floodlight(f.at(u, 0.4, 7.0), f.at(u, 10.0, 0.0), 2500.0);
        }
    }
}

/// White metal prow over a charcoal base, with a mural and a colored sign on
/// the entrance side.
pub fn convergence_station(s: &mut Stage) {
    s.massing();
    let ring = s.footprint(0);
    let dark = s.paint(0x2c2d31);
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let f = Frame::wall(a.extend(0.0), z.extend(0.0));
        s.b.rect(dark, &f, 0.0, a.distance(z), 0.0, 6.5, 0.05);
    }
    let (f, half, _) = s.side(&ring, 58.0);
    let w = half.min(13.0);
    s.b.bar(dark, &f, -w, w, 0.0, 14.0, -3.0, 0.1, 0);
    let mural = s.m.picture("convergence", super::art::convergence);
    s.b.picture(mural, &f, [-w, w, 0.2, 9.0], 0.13, [0.0, 0.0, 1.0, 1.0]);
    let rows = [
        (
            "MEOW",
            11.2,
            [
                (Glow::Pink, 0xd0408a),
                (Glow::Blue, 0x3a9ad8),
                (Glow::Gold, 0xf2d040),
                (Glow::Green, 0x7ac84a),
            ],
        ),
        (
            "WOLF",
            8.3,
            [
                (Glow::Green, 0x7ac84a),
                (Glow::Blue, 0x3a9ad8),
                (Glow::Green, 0x7ac84a),
                (Glow::Pink, 0xd0408a),
            ],
        ),
    ];
    for (word, v, colors) in rows {
        for (i, (c, (glow, color))) in word.chars().zip(colors).enumerate() {
            let u = w * 0.42 + (i as f32 - 1.5) * 2.5;
            let at = [u, v, 0.6];
            neon::letters(
                s,
                &f,
                at,
                Font::Poster,
                2.7,
                Some(glow),
                color,
                &c.to_string(),
            );
        }
    }
    if s.near() {
        for u in [-w * 0.6, w * 0.2] {
            s.floodlight(f.at(u, 0.3, 6.0), f.at(u, 6.0, 0.0), 2600.0);
        }
    }
}

/// Mountain lodge blown up to eleven stories: cream walls, brown upper
/// floors, and rows of gables.
pub fn lodge(s: &mut Stage) {
    let ring = s.footprint(0);
    let wall = |color: &str, frame: &str| Finish {
        pattern: Pattern::Grid,
        surface: "Stucco".into(),
        color: color.into(),
        frame: frame.into(),
        glass: "Office".into(),
        bay: 4.0,
        story: 3.4,
        window: [1.9, 2.0],
        roof: Some("5c6064".into()),
        ..Finish::default()
    };
    let (cream, brown) = (wall("d8ccb2", "e8e0cc"), wall("5a4638", "3a2e26"));
    s.volume(&cream, &ring, [0.0, 27.2], RoofShape::Flat, 0.0);
    s.volume(&brown, &ring, [27.2, 34.0], RoofShape::Flat, 0.0);
    let slate = s.tint(Surface::MetalPanel, 0x666b70);
    let stone = s.tint(Surface::Stone, 0x8a7a66);
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let w = a.distance(z);
        if w < if s.far() { 24.0 } else { 12.0 } {
            continue;
        }
        let f = Frame::wall(a.extend(0.0), z.extend(0.0));
        s.b.bar(stone, &f, 0.0, w, 0.0, 6.6, 0.0, 0.5, skip::BACK);
        // A steep roof slope behind the eaves.
        let q = [
            (0.0, 34.0, 1.2),
            (w, 34.0, 1.2),
            (w - 5.0, 41.0, -8.0),
            (5.0, 41.0, -8.0),
        ];
        s.b.quad(slate, q.map(|(u, v, d)| f.at(u, v, d)));
        let n = (w / 24.0).round().max(1.0) as u32;
        for k in 0..n {
            if s.far() && k % 2 == 1 {
                continue;
            }
            let g = f.moved(w * (k as f32 + 0.5) / n as f32, 0.0, 0.0);
            let h = (w / n as f32 * 0.34).min(8.0);
            s.block(&cream, &g, [-h, h], [0.0, 30.6], [-2.0, 1.4]);
            s.block(&brown, &g, [-h, h], [30.6, 37.4], [-2.0, 1.4]);
            pediment(
                &mut s.b,
                slate,
                &g,
                [-h - 1.2, h + 1.2],
                37.4,
                h * 0.75,
                [-10.0, 2.4],
            );
        }
    }
    // Glass hall under a wide gable.
    let (f, _, _) = s.side(&ring, 180.0);
    let hall = f.moved(0.0, 0.0, 14.0);
    let timber = s.paint(0x6a4a34);
    let glass = Skin::from(s.p.glass(Glass::Blue));
    s.b.bar(glass, &hall, -17.0, 17.0, 0.0, 6.0, -16.0, 0.0, 0);
    s.b.tri(
        glass,
        [
            hall.at(-17.0, 6.0, 0.0),
            hall.at(17.0, 6.0, 0.0),
            hall.at(0.0, 16.0, 0.0),
        ],
    );
    for side in [-1.0f32, 1.0] {
        let q = [
            (20.0, 4.6, 2.0),
            (20.0, 4.6, -16.0),
            (0.0, 16.6, -16.0),
            (0.0, 16.6, 2.0),
        ];
        let q = q.map(|(u, v, d)| hall.at(side * u, v, d));
        s.b.quad(
            slate,
            if side > 0.0 {
                q
            } else {
                [q[3], q[2], q[1], q[0]]
            },
        );
        s.b.tube(
            timber,
            hall.at(side * 18.0, 5.4, 0.6),
            hall.at(0.0, 16.0, 0.6),
            0.5,
            0.5,
            6,
            false,
        );
        s.b.tube(
            timber,
            hall.at(side * 9.0, 0.0, 0.6),
            hall.at(side * 9.0, 10.6, 0.6),
            0.4,
            0.4,
            6,
            false,
        );
    }
}

/// Barrel-roofed arena beside I-70.
pub fn coliseum(s: &mut Stage) {
    let ring = s.footprint(0);
    let (c, axis, half) = kit::bounding_box(&ring);
    let f = Frame::facing((c + axis * half.x).extend(0.0), axis.y.atan2(axis.x));
    let (w, l) = (half.y * 0.92, half.x * 2.0);
    s.volume(
        &solid("ConcretePanel", "b9b4a6"),
        &ring,
        [0.0, 5.5],
        RoofShape::Flat,
        0.0,
    );
    let conc = s.tint(Surface::ConcretePanel, 0xbdb8aa);
    let roof = s.tint(Surface::ConcretePanel, 0xcdc8bb);
    // Segment of a circle that springs from low walls.
    let rise = 25.0 - 4.5;
    let radius = (w * w + rise * rise) / (2.0 * rise);
    let sweep = (w / radius).asin();
    let n = if s.far() { 10 } else { 28 };
    let arc: Vec<(f32, f32)> = (0..=n)
        .map(|i| {
            let a = sweep * (2.0 * i as f32 / n as f32 - 1.0);
            (radius * a.sin(), 25.0 - radius * (1.0 - a.cos()))
        })
        .collect();
    let (d0, d1) = (-l * 0.97, -l * 0.04);
    let ends = [f.moved(0.0, 0.0, d1), f.flipped().moved(0.0, 0.0, -d0)];
    for p in arc.windows(2) {
        let [(u0, z0), (u1, z1)] = [p[0], p[1]];
        let q = [
            f.at(u0, z0, d1),
            f.at(u1, z1, d1),
            f.at(u1, z1, d0),
            f.at(u0, z0, d0),
        ];
        s.b.quad(roof, q);
        for g in &ends {
            let q = [
                g.at(u0, 0.0, 0.0),
                g.at(u1, 0.0, 0.0),
                g.at(u1, z1, 0.0),
                g.at(u0, z0, 0.0),
            ];
            s.b.quad(conc, q);
        }
    }
    if !s.far() {
        // Thick ribs over the vault, and one around each end.
        for i in 0..=9 {
            let d = d1 + (d0 - d1) * i as f32 / 9.0;
            let rib: Vec<Vec3> = arc.iter().map(|&(u, z)| f.at(u, z + 0.1, d)).collect();
            s.b.pipe(conc, &rib, 0.55, 5);
        }
    }
    let glass = s.p.glass(Glass::Green);
    for g in &ends {
        // Blue on the plaza, and brown beside the highway.
        let color = if g.n.x > 0.0 { 0x24509c } else { 0x5a2c22 };
        let at = [0.0, 16.6, 0.5];
        neon::letters(s, g, at, Font::Sans, 3.0, None, color, "DENVER COLISEUM");
        s.b.bar(conc, g, -w * 0.66, w * 0.66, 6.6, 7.6, 0.0, 5.0, 0);
        s.b.rect(glass, g, -w * 0.64, w * 0.64, 1.0, 6.6, 0.1);
        s.b.rect(s.p.void, g, -w * 0.5, w * 0.5, 8.4, 12.2, 0.04);
        if s.far() {
            continue;
        }
        for i in -5..=5 {
            let u = i as f32 * w * 0.1;
            s.b.bar(conc, g, u - 0.4, u + 0.4, 7.6, 13.0, 0.0, 1.0, 0);
        }
        for i in -3..=3 {
            let u = i as f32 * w * 0.2;
            s.b.bar(conc, g, u - 0.3, u + 0.3, 0.0, 9.4, 0.1, 6.0, 0);
        }
    }
}

// Rides ------------------------------------------------------------------

/// Height of a coaster along the surveyed track, from hills and dips.
fn coaster_heights(n: usize, top: f32, seed: f32) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let lift = (t / 0.14).min(1.0);
            let fade = 1.0 - 0.72 * ((t - 0.14) / 0.86).max(0.0);
            let wave = 0.52 + 0.48 * ((t - 0.14) * (16.0 + seed) * PI / 2.0).cos();
            let end = ((1.0 - t) / 0.06).min(1.0);
            3.0 + (top - 3.0) * if t < 0.14 { lift } else { wave * fade } * end
        })
        .collect()
}

/// Points about `step` apart along a path.
fn resample(path: &[Vec2], step: f32) -> Vec<Vec2> {
    let mut out = Vec::new();
    for w in path.windows(2) {
        let n = (w[0].distance(w[1]) / step).ceil().max(1.0) as u32;
        out.extend((0..n).map(|i| w[0].lerp(w[1], i as f32 / n as f32)));
    }
    out.extend(path.last());
    out
}

pub struct Coaster {
    pub top: f32,
    pub track: u32,
    pub frame: u32,
    /// Timber bents instead of steel columns.
    pub wood: bool,
    pub seed: f32,
}

pub fn coaster(s: &mut Stage, path: &[Vec2], c: Coaster) {
    let step = if s.near() {
        3.0
    } else if s.far() {
        14.0
    } else {
        6.0
    };
    let pts = resample(path, step);
    if pts.len() < 4 {
        return;
    }
    let z = coaster_heights(pts.len(), c.top, c.seed);
    let track = s.paint(c.track);
    let frame = if c.wood {
        s.tint(Surface::SidingWood, c.frame)
    } else {
        s.paint(c.frame)
    };
    let at: Vec<Vec3> = pts.iter().zip(&z).map(|(p, z)| p.extend(*z)).collect();
    if s.far() {
        for w in at.windows(2) {
            let (a, b) = (w[0], w[1]);
            let f = Frame::wall(a.with_z(0.0), b.with_z(0.0));
            let _ = f;
            s.b.tube(track, a, b, 0.6, 0.6, 3, false);
            s.b.tube(frame, a.with_z(0.0), a, 0.4, 0.4, 3, false);
        }
        return;
    }
    for i in 0..at.len() - 1 {
        let (a, b) = (at[i], at[i + 1]);
        let side = (b - a).cross(Vec3::Z).normalize_or(Vec3::X) * 0.6;
        for k in [-1.0, 1.0] {
            s.b.tube(track, a + side * k, b + side * k, 0.09, 0.09, 4, false);
        }
        if s.near() {
            s.b.tube(track, a - side, a + side, 0.06, 0.06, 4, false);
        }
        if c.wood {
            // Bents with stacked cross braces.
            let w = side * 2.2;
            for k in [-1.0, 1.0] {
                s.b.tube(
                    frame,
                    (a + w * k).with_z(0.0),
                    a + side * k,
                    0.13,
                    0.13,
                    4,
                    false,
                );
            }
            let bays = (a.z / 3.5) as u32;
            for j in 0..bays {
                let (z0, z1) = (j as f32 * 3.5, (j + 1) as f32 * 3.5);
                s.b.tube(
                    frame,
                    (a - w).with_z(z0),
                    (a + w).with_z(z1),
                    0.07,
                    0.07,
                    4,
                    false,
                );
                s.b.tube(frame, a.with_z(z1), b.with_z(z1), 0.08, 0.08, 4, false);
            }
        } else if i % 3 == 0 {
            s.b.tube(frame, a.with_z(0.0), a, 0.28, 0.22, 7, false);
        }
    }
}

/// Blue and yellow steel coasters with vertical loops.
pub fn looping_coaster(s: &mut Stage) {
    let path = s.trace(0);
    coaster(
        s,
        &path,
        Coaster {
            top: 33.0,
            track: 0x2a4fa8,
            frame: 0xd8b02a,
            wood: false,
            seed: 3.0,
        },
    );
    let track = s.paint(0xc8322a);
    let n = if s.far() { 10 } else { 28 };
    let (c, axis, _) = kit::bounding_box(&if path.len() > 2 { path } else { s.footprint(0) });
    for (k, r) in [(-14.0, 9.0), (12.0, 7.5)] {
        let o = (c + axis * k).extend(r + 3.0);
        let side = axis.perp().extend(0.0);
        let loop_: Vec<Vec3> = (0..=n)
            .map(|i| {
                let a = i as f32 / n as f32 * TAU - FRAC_PI_2;
                let drift = (i as f32 / n as f32 - 0.5) * 3.0;
                o + axis.extend(0.0) * a.cos() * r * 0.85 + Vec3::Z * a.sin() * r + side * drift
            })
            .collect();
        for d in if s.near() {
            &[-0.55, 0.55][..]
        } else {
            &[0.0][..]
        } {
            let rail: Vec<Vec3> = loop_.iter().map(|p| *p + side * *d).collect();
            s.b.pipe(track, &rail, 0.13, 5);
        }
    }
}

pub fn wheel(s: &mut Stage) {
    let r = 13.0;
    let hub = Vec3::Z * (r + 2.2);
    // Turned to face Speer Boulevard and the skyline.
    let f = Frame::facing(hub, 0.9);
    let white = s.paint(0xe9ecee);
    let n = if s.far() { 8 } else { 16 };
    let rim = |i: u32, k: f32, d: f32| {
        let a = i as f32 / n as f32 * TAU;
        f.at(a.cos() * r * k, a.sin() * r * k, d)
    };
    let glow = [Glow::Red, Glow::Gold, Glow::Green, Glow::Blue];
    for d in [-0.9, 0.9] {
        for i in 0..n {
            s.b.tube(
                white,
                rim(i, 1.0, d),
                rim(i + 1, 1.0, d),
                0.12,
                0.12,
                5,
                false,
            );
            s.b.tube(
                white,
                f.at(0.0, 0.0, d),
                rim(i, 1.0, d),
                0.08,
                0.08,
                4,
                false,
            );
            if !s.far() {
                s.b.tube(
                    s.m.glow(glow[i as usize % 4]),
                    rim(i, 0.3, d * 1.1),
                    rim(i, 0.95, d * 1.1),
                    0.05,
                    0.05,
                    4,
                    false,
                );
            }
        }
        for u in [-6.0, 6.0] {
            s.b.tube(
                white,
                f.at(u, -hub.z, d * 2.6),
                f.at(0.0, 0.0, d * 1.6),
                0.3,
                0.2,
                6,
                false,
            );
        }
    }
    if s.far() {
        return;
    }
    let cars = [0xc8322a, 0xe0b02a, 0x2a6ac0, 0x3a9a4a];
    for i in 0..n {
        let c = rim(i, 1.0, 0.0);
        let paint = s.paint(cars[i as usize % 4]);
        s.b.lathe(
            paint,
            c - Vec3::Z * 2.0,
            &[(0.5, 0.0), (0.95, 0.3), (0.95, 0.95)],
            8,
        );
        s.b.lathe(paint, c - Vec3::Z * 0.2, &[(1.05, 0.0), (0.0, 0.5)], 8);
    }
}

/// White lattice shaft with a cabin that rides near the top.
pub fn observation_tower(s: &mut Stage) {
    let white = s.paint(0xe6e8e9);
    let (r, cabin) = (1.5, 70.0);
    let k = s.sides(4.5).min(24);
    let panes = s.p.glass(Glass::Blue);
    s.b.lathe(white, Vec3::ZERO, &[(3.4, 0.0), (3.4, 1.0), (r, 1.2)], 8);
    if s.far() {
        s.b.tube(
            s.paint(0xbfc4c8),
            Vec3::ZERO,
            Vec3::Z * 86.0,
            r * 0.7,
            r * 0.7,
            6,
            true,
        );
    } else {
        let n = if s.near() { 40 } else { 16 };
        lattice_tower(
            &mut s.b,
            white,
            Vec3::ZERO,
            86.0,
            [r * 1.7, r * 1.7],
            n,
            0.09,
        );
        s.b.tube(
            s.paint(0xc8cccf),
            Vec3::ZERO,
            Vec3::Z * 86.0,
            0.45,
            0.45,
            8,
            true,
        );
    }
    s.b.tube(white, Vec3::Z * 86.0, Vec3::Z * 91.4, 0.25, 0.08, 6, true);
    let z = |p: &[(f32, f32)]| p.iter().map(|q| (q.0, q.1 + cabin)).collect::<Vec<_>>();
    s.b.lathe(
        white,
        Vec3::ZERO,
        &z(&[(r, -1.2), (3.6, 0.0), (5.6, 1.0), (5.6, 1.5)]),
        k,
    );
    s.b.lathe(panes, Vec3::ZERO, &z(&[(5.5, 1.5), (6.1, 3.5)]), k);
    s.b.lathe(
        white,
        Vec3::ZERO,
        &z(&[(6.3, 3.5), (6.3, 3.9), (3.0, 4.7), (r, 4.8)]),
        k,
    );
    s.b.lathe(
        s.m.glow(Glow::Gold),
        Vec3::ZERO,
        &z(&[(5.66, 1.1), (5.66, 1.3)]),
        k,
    );
    s.b.sphere(s.m.glow(Glow::Beacon), Vec3::Z * 91.6, 0.35, 6);
}

/// Lattice tower with a ring of swings.
pub fn star_flyer(s: &mut Stage) {
    let steel = s.paint(0xd9dcde);
    let n = if s.far() { 6 } else { 22 };
    lattice_tower(&mut s.b, steel, Vec3::ZERO, 50.0, [2.6, 1.8], n, 0.1);
    let c = Vec3::Z * 38.0;
    s.b.lathe(
        s.paint(0x2a5fb0),
        c,
        &[(1.8, 0.0), (6.0, 0.8), (6.0, 1.5), (1.8, 2.2)],
        16,
    );
    s.b.lathe(s.m.glow(Glow::Purple), c, &[(6.05, 0.95), (6.05, 1.35)], 16);
    if !s.far() {
        for i in 0..12 {
            let a = i as f32 / 12.0 * TAU;
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            let (p, q) = (c + d * 5.7 + Vec3::Z * 0.8, c + d * 7.0 - Vec3::Z * 6.0);
            s.b.tube(steel, p, q, 0.03, 0.03, 3, false);
            s.b.cuboid(
                s.paint(0xc8322a),
                q - Vec3::new(0.5, 0.5, 0.5),
                q + Vec3::new(0.5, 0.5, 0.3),
            );
        }
    }
    s.b.sphere(s.m.glow(Glow::Beacon), Vec3::Z * 50.8, 0.3, 6);
}

/// White stepped tower, 150 feet, outlined in bulbs.
pub fn tower_of_jewels(s: &mut Stage) {
    let white = solid("SidingPainted", "e9e4d6");
    let trim = s.paint(0xf2eee2);
    let teal = s.paint(0x3f8f86);
    let f = Frame::facing(Vec3::ZERO, 0.0);
    // Entrance block with three arches, then diminishing stages.
    s.block(&white, &f, [-12.0, 12.0], [0.0, 7.0], [-6.0, 6.0]);
    let stages = [
        (5.0, 7.0, 16.0),
        (4.1, 16.0, 24.0),
        (3.2, 24.0, 31.0),
        (2.4, 31.0, 36.5),
    ];
    for (r, z0, z1) in stages {
        s.block(&white, &f, [-r, r], [z0, z1], [-r, r]);
    }
    for q in 0..4 {
        let g = f.turned(q as f32 * FRAC_PI_2);
        if q % 2 == 0 {
            let h = g.moved(0.0, 0.0, 6.0);
            for u in [-7.5, 0.0, 7.5] {
                arched_panel(&mut s.b, s.p.void.into(), &h, [u, 0.0], 4.4, 3.2, 0.04, 10);
                if !s.far() {
                    super::forms::archivolt(
                        &mut s.b,
                        trim,
                        &h,
                        [u, 0.0],
                        4.4,
                        3.2,
                        0.5,
                        [0.0, 0.3],
                        10,
                    );
                }
            }
            bulbs(
                s,
                h.at(-12.0, 7.1, 0.1),
                h.at(12.0, 7.1, 0.1),
                0.6,
                0.07,
                Glow::Bulb,
            );
            neon::write(s, &h, [0.0, 7.6, 0.0], 1.6, Glow::Red, "LAKESIDE");
        }
        for (i, (r, z0, z1)) in stages.into_iter().enumerate() {
            let h = g.moved(0.0, 0.0, r);
            s.b.bar(
                trim,
                &h,
                -r - 0.3,
                r + 0.3,
                z1 - 0.7,
                z1,
                0.0,
                0.45,
                skip::BACK,
            );
            let w = r * 0.42;
            for u in [-r * 0.45, r * 0.45] {
                arched_panel(
                    &mut s.b,
                    teal,
                    &h,
                    [u, z0 + 1.0],
                    w,
                    z1 - 2.6 - w * 0.5,
                    0.03,
                    8,
                );
            }
            // About a third of the bulbs are out.
            if i % 3 != 2 || q % 2 == 0 {
                for u in [-r, r] {
                    bulbs(
                        s,
                        h.at(u, z0 + 0.3, 0.1),
                        h.at(u, z1 - 0.8, 0.1),
                        0.6,
                        0.07,
                        Glow::Bulb,
                    );
                }
            }
            bulbs(
                s,
                h.at(-r, z1 + 0.05, 0.5),
                h.at(r, z1 + 0.05, 0.5),
                0.6,
                0.07,
                Glow::Bulb,
            );
        }
    }
    let k = s.sides(2.0);
    if !s.far() {
        ring_of_columns(&mut s.b, trim, Vec3::Z * 36.5, 1.7, 8, 0.0, 0.14, 3.6, 6);
    }
    s.b.lathe(
        teal,
        Vec3::ZERO,
        &[
            (2.2, 40.1),
            (2.0, 41.2),
            (1.3, 42.4),
            (0.3, 43.4),
            (0.1, 45.7),
        ],
        k,
    );
    s.b.sphere(s.m.glow(Glow::Bulb), Vec3::Z * 45.6, 0.3, 6);
    if s.near() {
        s.lamp(Vec3::new(8.0, 0.0, 14.0), Glow::Bulb.color(), 900.0, 30.0);
        s.lamp(Vec3::new(-8.0, 0.0, 14.0), Glow::Bulb.color(), 900.0, 30.0);
    }
}

/// White wooden out-and-back coaster.
pub fn cyclone(s: &mut Stage) {
    // Two long legs joined by turns, along the north-south lot.
    let mut path = Vec::new();
    for lane in 0..2 {
        let (w, l) = (22.0 - lane as f32 * 7.0, 88.0 - lane as f32 * 9.0);
        for i in 0..8 {
            path.push(Vec2::new(w, -l + l * 2.0 * i as f32 / 7.0));
        }
        for i in 1..6 {
            let a = i as f32 / 6.0 * PI;
            path.push(Vec2::new(w * a.cos(), l + w * a.sin()));
        }
        for i in 0..8 {
            path.push(Vec2::new(-w, l - l * 2.0 * i as f32 / 7.0));
        }
        for i in 1..6 {
            let a = PI + i as f32 / 6.0 * PI;
            path.push(Vec2::new(w * a.cos(), -l + w * a.sin()));
        }
    }
    coaster(
        s,
        &path,
        Coaster {
            top: 26.0,
            track: 0x8a2a24,
            frame: 0xe4e0d2,
            wood: true,
            seed: 5.0,
        },
    );
}

pub fn twister(s: &mut Stage) {
    let path = s.trace(0);
    coaster(
        s,
        &path,
        Coaster {
            top: 30.5,
            track: 0x6a4a34,
            frame: 0xa98a62,
            wood: true,
            seed: 1.0,
        },
    );
}

/// Octagonal shingled playhouse with porches and a cupola.
pub fn elitch_theatre(s: &mut Stage) {
    let ring = s.footprint(0);
    let (c, _, half) = kit::bounding_box(&ring);
    let green = Finish {
        roof: Some("6a6358".into()),
        ..solid("SidingWood", "7d8468")
    };
    let r = half.y.min(16.0);
    let trim = s.paint(0xece6d4);
    let k = |r: f32| circle(c, r, 8, PI / 8.0);
    s.volume(&green, &k(r), [0.0, 5.0], RoofShape::Pyramidal, 1.8);
    s.volume(&green, &k(r * 0.72), [3.4, 12.0], RoofShape::Pyramidal, 3.0);
    s.volume(&green, &k(r * 0.2), [10.5, 16.0], RoofShape::Pyramidal, 2.2);
    if !s.far() {
        let posts = k(r * 1.18);
        for i in 0..8 {
            let (a, b) = (posts[i], posts[(i + 1) % 8]);
            colonnade(
                &mut s.b,
                trim,
                a.extend(0.0),
                b.extend(0.0),
                5,
                0.14,
                3.6,
                6,
            );
            let f = Frame::wall(a.extend(0.0), b.extend(0.0));
            s.b.bar(trim, &f, 0.0, a.distance(b), 3.6, 4.0, -0.2, 0.2, 0);
        }
    }
    let roof = s.tint(Surface::RoofShingle, 0x5f5a50);
    profile(&mut s.b, roof, &k(r * 1.22), 3.9, &[(1.0, 0.0), (0.8, 1.2)]);
}

/// Open round pavilion.
pub fn carousel(s: &mut Stage) {
    let ring = s.footprint(0);
    let (c, _, half) = kit::bounding_box(&ring);
    let r = half.y;
    let white = s.paint(0xe9e4d4);
    let roof = s.tint(Surface::RoofShingle, 0x6b6257);
    let k = s.sides(r).min(24);
    if !s.far() {
        ring_of_columns(
            &mut s.b,
            white,
            c.extend(0.0),
            r * 0.9,
            16,
            0.0,
            0.16,
            4.0,
            6,
        );
    }
    s.b.lathe(
        roof,
        c.extend(0.0),
        &[
            (r, 4.0),
            (r * 0.35, 7.6),
            (r * 0.35, 8.8),
            (r * 0.42, 8.8),
            (0.0, 11.0),
        ],
        k,
    );
}

/// Truss arch with script letters over Washington Avenue.
pub fn golden_arch(s: &mut Stage) {
    // The street runs northwest to southeast.
    let f = Frame::facing(Vec3::ZERO, (-52.0f32).to_radians());
    let w = 8.9;
    let steel = s.paint(0x3c5a48);
    let cream = s.paint(0xe9dcb8);
    let stone = s.tint(Surface::Stone, 0x9a8468);
    let n = if s.far() { 5 } else { 14 };
    let curve = |t: f32, k: f32| f.at((t * 2.0 - 1.0) * w, 6.2 + k + (t * PI).sin() * 1.7, 0.0);
    for side in [-1.0, 1.0] {
        s.b.bar(
            stone,
            &f,
            side * w - 0.6,
            side * w + 0.6,
            0.0,
            2.2,
            -0.6,
            0.6,
            0,
        );
        s.b.bar(
            steel,
            &f,
            side * w - 0.3,
            side * w + 0.3,
            2.2,
            7.6,
            -0.3,
            0.3,
            0,
        );
    }
    for d in [-0.35, 0.35] {
        let o = f.n * d;
        for i in 0..n {
            let (t, u) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            for k in [0.0, 1.3] {
                s.b.tube(
                    steel,
                    curve(t, k) + o,
                    curve(u, k) + o,
                    0.08,
                    0.08,
                    4,
                    false,
                );
            }
            let (k0, k1) = if i % 2 == 0 { (0.0, 1.3) } else { (1.3, 0.0) };
            s.b.tube(
                steel,
                curve(t, k0) + o,
                curve(u, k1) + o,
                0.05,
                0.05,
                4,
                false,
            );
        }
    }
    let _ = cream;
    for g in [f, f.flipped()] {
        neon::letters(
            s,
            &g,
            [0.0, 9.3, 0.4],
            Font::Script,
            1.5,
            Some(Glow::Gold),
            0xffffff,
            "Howdy Folks!",
        );
        neon::letters(
            s,
            &g,
            [0.0, 7.75, 0.45],
            Font::Sans,
            0.75,
            Some(Glow::White),
            0xffffff,
            "WELCOME TO GOLDEN",
        );
        neon::letters(
            s,
            &g,
            [0.0, 6.6, 0.45],
            Font::Script,
            0.7,
            None,
            0xe9dcb8,
            "Where the West Lives",
        );
    }
    let (a, z) = (f.at(-w, 6.0, 0.0), f.at(w, 6.0, 0.0));
    if s.near() {
        lattice(
            &mut s.b,
            steel,
            a,
            z,
            a + Vec3::Z * 0.4,
            z + Vec3::Z * 0.4,
            14,
            0.04,
        );
        s.lamp(f.at(0.0, 8.0, 2.0), Glow::Gold.color(), 250.0, 18.0);
        s.lamp(f.at(0.0, 8.0, -2.0), Glow::Gold.color(), 250.0, 18.0);
    }
}

/// Victorian block fronts are ordinary buildings; the strings of bulbs over
/// the street make the place.
pub fn larimer_square(s: &mut Stage) {
    // Larimer runs northeast between 14th and 15th.
    let f = Frame::ground(Vec3::ZERO, 44.0f32.to_radians());
    let wire = s.paint(0x1a1a1c);
    let n = if s.far() { 5 } else { 14 };
    for i in 0..n {
        let u = -56.0 + 112.0 * (i as f32 + 0.5) / n as f32;
        let k = if i % 2 == 0 { 4.0 } else { -4.0 };
        let (a, z) = (f.at(u - k, -12.5, 7.5), f.at(u + k, 12.5, 7.5));
        let steps = if s.near() { 18 } else { 6 };
        let at = |j: u32| {
            let t = j as f32 / steps as f32;
            a.lerp(z, t) - Vec3::Z * (t * (1.0 - t) * 4.8)
        };
        for j in 0..steps {
            s.b.tube(wire, at(j), at(j + 1), 0.015, 0.015, 3, false);
            if !s.far() {
                let c = at(j) - Vec3::Z * 0.12;
                s.b.lathe(
                    s.m.glow(Glow::Bulb),
                    c,
                    &[(0.0, -0.07), (0.07, 0.0), (0.0, 0.07)],
                    4,
                );
            }
        }
        // Colorado flags hang across the street.
        if i % 2 == 1 && !s.far() {
            let sheet = |c: u32| Skin::new(s.m.sheet, kit::rgb(c));
            let [blue, white, red, gold] = [0x1f3f8f, 0xf0f0ee, 0xbf2a30, 0xf2c23a].map(sheet);
            for j in -2..=2 {
                let g = Frame::facing(f.at(u, j as f32 * 4.2, 6.4), 224.0f32.to_radians());
                for (k, c) in [blue, white, blue].into_iter().enumerate() {
                    let u = k as f32 * 0.6 - 0.9;
                    s.b.rect(c, &g, u, u + 0.6, -2.7, 0.0, 0.0);
                }
                for side in [g.moved(0.0, 0.0, 0.01), g.flipped().moved(0.0, 0.0, 0.01)] {
                    s.b.disc(red, side.at(0.0, -1.2, 0.0), side.n, 0.62, 14);
                    s.b.disc(gold, side.at(0.0, -1.2, 0.01), side.n, 0.32, 12);
                }
            }
        }
        if s.near() && i % 3 == 1 {
            s.lamp(at(steps / 2), Glow::Bulb.color(), 180.0, 16.0);
        }
    }
}

/// V-shaped marquee whose two boards meet in front of the doors.  Returns the
/// frames of the left and right boards, centered on each at the marquee's
/// foot, and half the length of a board.
fn vee(
    s: &mut Stage,
    f: &Frame,
    u: f32,
    [half, out]: [f32; 2],
    [v0, v1]: [f32; 2],
    color: u32,
    lines: [&str; 2],
) -> ([Frame; 2], f32) {
    let body = s.paint(color);
    let p = |x: f32, d: f32| f.at(u + x, 0.0, d);
    let nose = 0.35;
    let ring = [p(-half, 0.0), p(-nose, out), p(nose, out), p(half, 0.0)].map(Vec3::truncate);
    let z = f.o.z;
    for w in ring.windows(2) {
        s.b.quad(
            body,
            [
                w[0].extend(z + v0),
                w[1].extend(z + v0),
                w[1].extend(z + v1),
                w[0].extend(z + v1),
            ],
        );
    }
    for (v, up) in [(v0, false), (v1, true)] {
        let q = ring.map(|c| c.extend(z + v));
        s.b.quad(body, if up { q } else { [q[3], q[2], q[1], q[0]] });
    }
    let board = Skin::from(s.m.board);
    let len = Vec2::new(half - nose, out).length();
    let sides = [(p(-half, 0.0), p(-nose, out)), (p(nose, out), p(half, 0.0))]
        .map(|(a, b)| Frame::wall(a, b).moved(len / 2.0, 0.0, 0.0));
    for g in &sides {
        let w = len / 2.0 - 0.25;
        s.b.rect(board, g, -w, w, v0 + 0.3, v1 - 0.3, 0.03);
        if !s.far() {
            let size = ((v1 - v0 - 0.6) / 2.0 * 0.62).min(0.45);
            for (i, t) in lines.iter().enumerate() {
                let v = v1 - 0.42 - size - i as f32 * (size + 0.22);
                sign(s, g, [0.0, v, 0.05], Font::Poster, size, 0x1a1a1c, t);
            }
        }
    }
    if s.near() {
        for k in 0..4 {
            let t = (k as f32 + 0.5) / 4.0;
            let w = half + (nose - half) * t - 0.2;
            bulbs(
                s,
                f.at(u - w, v0 - 0.05, out * t),
                f.at(u + w, v0 - 0.05, out * t),
                0.45,
                0.05,
                Glow::Bulb,
            );
        }
        s.lamp(
            f.at(u, v0 - 0.4, out * 0.5),
            Glow::Bulb.color(),
            700.0,
            18.0,
        );
    }
    (sides, len / 2.0)
}

/// Upright round-headed bulbs around a path, on the near version.
fn bulb_path(s: &mut Stage, f: &Frame, d: f32, path: &[[f32; 2]], step: f32) {
    for w in path.windows(2) {
        bulbs(
            s,
            f.at(w[0][0], w[0][1], d),
            f.at(w[1][0], w[1][1], d),
            step,
            0.045,
            Glow::Bulb,
        );
    }
}
