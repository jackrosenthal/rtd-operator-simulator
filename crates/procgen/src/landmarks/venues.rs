//! Theaters, neon signs, stadiums, and amusement parks.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::civic::{arched_window, sign};
use super::forms::{
    arched_panel, bulbs, clock, colonnade, figure, lattice, lattice_tower, pediment,
    ring_of_columns, us_flag,
};
use super::massing::{RoofShape, profile};
use super::neon;
use super::stage::{Stage, circle, plan};
use super::style::{Finish, Glow, Pattern};
use crate::kit::{self, Frame, Skin, skip};
use crate::palette::{Font, Glass, Lamp};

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
    let board = Skin::from(s.p.lamp(Lamp::PanelWhite));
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
    let red = solid("BrickPainted", "a5492f");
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
    let tan = solid("Stucco", "c4906a");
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
        s.p.lamp(Lamp::PanelWhite),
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
    let blue = s.paint(0x3f56b0);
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
    let (f, half, _) = s.side(&ring, 90.0);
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
        s.lamp(f.at(0.0, 8.0, 3.6), Glow::Orange.color(), 220.0, 16.0);
    }
}

pub fn aurora_fox(s: &mut Stage) {
    let ring = s.footprint(0);
    let (f, half, depth) = s.side(&ring, 180.0);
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
        "sign-chuckwagon" => (
            vec![
                // Hat, head, shoulders, and a waving arm.
                v(&[
                    [-0.5, 1.5],
                    [0.5, 1.5],
                    [0.25, 1.6],
                    [0.2, 1.95],
                    [-0.2, 1.95],
                    [-0.25, 1.6],
                    [-0.5, 1.5],
                ]),
                v(&[[-0.2, 1.5], [-0.18, 1.2], [0.18, 1.2], [0.2, 1.5]]),
                v(&[
                    [-0.18, 1.2],
                    [-0.5, 1.05],
                    [-0.45, 0.3],
                    [-0.3, 0.3],
                    [-0.35, 0.0],
                ]),
                v(&[
                    [0.18, 1.2],
                    [0.5, 1.1],
                    [0.85, 1.55],
                    [0.75, 1.65],
                    [0.45, 1.35],
                ]),
                v(&[[0.35, 1.0], [0.3, 0.3], [0.35, 0.0]]),
            ],
            Glow::Orange,
        ),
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
        "sign-lakewood-lodge" => (
            vec![v(&[
                [0.0, 1.8],
                [-0.4, 1.2],
                [-0.2, 1.2],
                [-0.6, 0.7],
                [-0.3, 0.7],
                [-0.8, 0.15],
                [0.8, 0.15],
                [0.3, 0.7],
                [0.6, 0.7],
                [0.2, 1.2],
                [0.4, 1.2],
                [0.0, 1.8],
            ])],
            Glow::Green,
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

/// Pylon sign at a Colfax motel or diner.
pub fn motel_sign(s: &mut Stage) {
    let id = s.entry.id.clone();
    let (name, second, color, trim, glow) = match id.as_str() {
        "sign-chuckwagon" => ("CHUCK WAGON", "DINER", 0xc8642a, 0x6e2f16, Glow::Red),
        "sign-la-vista" => ("LA VISTA", "MOTEL", 0xd8608c, 0x2a9a9a, Glow::Pink),
        "sign-riviera" => ("RIVIERA", "MOTEL", 0xb82a24, 0xf0ece0, Glow::Red),
        "sign-branding-iron" => ("BRANDING IRON", "MOTEL", 0x5c3a22, 0xd8b070, Glow::Orange),
        "sign-lazy-c" => ("LAZY C", "MOTEL", 0xf0ece0, 0x8a2a20, Glow::Red),
        "sign-big-bunny" => ("BIG BUNNY", "MOTEL", 0xf2f0ea, 0xd66a9a, Glow::Pink),
        "sign-kings-inn" => ("KINGS INN", "VACANCY", 0x9c2420, 0xd8a63a, Glow::Gold),
        "sign-mon-chalet" => ("MON CHALET", "MOTEL", 0x5a3b28, 0xe8dcc0, Glow::Blue),
        "sign-white-swan" => ("WHITE SWAN", "MOTEL", 0x24508c, 0xf0f0ec, Glow::White),
        "sign-lakewood-lodge" => (
            "LAKEWOOD LODGE",
            "COLOR TV",
            0x24583a,
            0xe8dcb0,
            Glow::Green,
        ),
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
    let (f, half, _) = s.side(&ring, 0.0);
    s.volume(
        &solid("Stucco", "d9b7a4"),
        &ring,
        [0.0, 7.0],
        RoofShape::Flat,
        0.0,
    );
    let pink = solid("Stucco", "e58fa6");
    let rose = s.tint(Surface::Stucco, 0xe58fa6);
    let trim = s.tint(Surface::Stucco, 0xf6e3dc);
    let red = s.tint(Surface::Stucco, 0xb8404e);
    let w = half.min(17.0);
    s.block(&pink, &f, [-w, w], [0.0, 7.6], [-5.0, 0.4]);
    let g = f.moved(0.0, 0.0, 0.42);
    for i in -4..=4i32 {
        if i.abs() < 2 {
            continue;
        }
        let u = i as f32 * w / 4.6;
        arched_panel(&mut s.b, s.p.void.into(), &g, [u, 0.0], 2.4, 3.2, 0.03, 10);
        if !s.far() {
            super::forms::archivolt(&mut s.b, trim, &g, [u, 0.0], 2.4, 3.2, 0.3, [0.0, 0.2], 10);
        }
    }
    let tile = s.tint(Surface::RoofTile, 0xa65a40);
    s.b.bar(tile, &f, -w - 0.3, w + 0.3, 7.4, 7.9, -0.2, 1.0, 0);
    // Porch at the foot of the tower: four piers, with an arch on each side.
    let m = f.moved(0.0, 0.0, 3.4);
    let b = 5.2;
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
    let ink = 0x6b1d3f;
    if !s.far() {
        for (u, t) in [(-3.3, "Casa"), (3.15, "Bonita")] {
            let h = if t == "Casa" { 2.0 } else { 1.75 };
            neon::letters(
                s,
                &face,
                [u, 6.2, 0.1],
                Font::Script,
                h,
                Some(Glow::Pink),
                ink,
                t,
            );
        }
    }
    s.b.disc(trim, face.at(-0.35, 7.4, 0.06), face.n, 1.55, 24);
    clock(s, &face, -0.35, 7.4, 1.3, 0.09, true);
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
    for q in 0..8 {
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
    // Fountain in the parking lot.
    let c = f.at(12.0, 0.0, 14.0);
    let stone = s.tint(Surface::Stucco, 0xe8c8b8);
    s.b.lathe(
        stone,
        c,
        &[(5.0, 0.0), (5.0, 0.7), (4.6, 0.7), (4.6, 0.4)],
        s.sides(5.0),
    );
    s.b.disc(s.m.water, c + Vec3::Z * 0.45, Vec3::Z, 4.6, 20);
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
            s.floodlight(at, m.at(0.0, 13.0, 0.0), 16_000.0);
            s.lamp(
                m.at(d * 4.2, 11.5, b + 1.6),
                [1.0, 0.12, 0.75],
                1600.0,
                16.0,
            );
        }
        s.lamp(m.at(0.0, 3.6, 0.0), [1.0, 0.25, 0.7], 900.0, 14.0);
        s.lamp(c + Vec3::Z * 1.2, [0.9, 0.95, 1.0], 500.0, 12.0);
        s.floodlight(m.at(0.0, 11.4, 5.4), m.at(0.0, 22.0, 0.0), 3000.0);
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

pub fn ball_arena(s: &mut Stage) {
    s.massing();
    let ring = s.footprint(0);
    let (f, half, _) = s.side(&ring, 45.0);
    let steel = s.paint(0xe8ecee);
    let z = 20.5;
    let mut text = |f: &Frame, u: f32| {
        neon::letters(
            s,
            f,
            [u, z, 0.8],
            Font::Sans,
            3.0,
            Some(Glow::White),
            0xffffff,
            "BALL ARENA",
        );
    };
    text(&f, 0.0);
    let (g, _, _) = s.side(&ring, 225.0);
    neon::letters(
        s,
        &g,
        [0.0, z, 0.8],
        Font::Sans,
        3.0,
        Some(Glow::White),
        0xffffff,
        "BALL ARENA",
    );
    if !s.far() {
        for u in [-half * 0.6, half * 0.6] {
            s.b.tube(
                steel,
                f.at(u, 0.0, 3.0),
                f.at(u, 24.0, 1.0),
                0.4,
                0.25,
                8,
                true,
            );
        }
    }
}

pub fn coors_field(s: &mut Stage) {
    s.massing();
    let ring = s.footprint(0);
    let (c, _, _) = kit::bounding_box(&ring);
    // The entrance rotunda stands at 20th and Blake, the south corner.
    let to = Vec2::new(-0.35, -0.94);
    let corner = ring
        .iter()
        .copied()
        .max_by(|a, b| a.dot(to).total_cmp(&b.dot(to)))
        .unwrap_or(c);
    let out = (corner - c).normalize_or(to);
    let f = Frame::facing((corner - out * 4.0).extend(0.0), out.y.atan2(out.x));
    let brick = s.tint(Surface::BrickRed, 0x94543f);
    let stone = s.tint(Surface::Stone, 0xd0bd98);
    let green = s.paint(0x2f4f4f);
    let k = s.sides(9.0);
    s.b.lathe(brick, f.o, &[(9.5, -2.0), (9.5, 24.0)], k);
    s.b.lathe(
        stone,
        f.o,
        &[(9.6, 6.0), (10.0, 6.3), (10.0, 7.0), (9.6, 7.2)],
        k,
    );
    s.b.lathe(
        stone,
        f.o,
        &[
            (9.6, 22.6),
            (10.6, 23.4),
            (10.6, 24.6),
            (9.2, 24.8),
            (0.0, 24.8),
        ],
        k,
    );
    for i in -2..=2 {
        let g = f.turned(i as f32 * 0.5).moved(0.0, 0.0, 9.55);
        arched_window(s, &g, stone, 0.0, [8.6, 15.0], 3.0, 0.5, 5);
        arched_panel(&mut s.b, s.p.void.into(), &g, [0.0, 0.0], 3.2, 3.8, 0.05, 8);
    }
    let g = f.moved(0.0, 0.0, 9.9);
    s.b.disc(stone, g.at(0.0, 26.0, 0.0), g.n, 3.2, 20);
    s.b.disc(stone, g.at(0.0, 26.0, -0.5), -g.n, 3.2, 20);
    clock(s, &g, 0.0, 26.0, 2.6, 0.06, true);
    neon::letters(
        s,
        &g,
        [0.0, 19.4, 0.6],
        Font::Sans,
        1.9,
        Some(Glow::Purple),
        0xffffff,
        "COORS FIELD",
    );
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

/// Barrel-roofed arena beside I-70.
pub fn coliseum(s: &mut Stage) {
    let ring = s.footprint(0);
    let (c, axis, half) = kit::bounding_box(&ring);
    let conc = solid("ConcretePanel", "c4b698");
    let f = Frame::facing((c + axis * half.x).extend(0.0), axis.y.atan2(axis.x));
    let (w, l) = (half.y, half.x * 2.0);
    s.volume(&conc, &ring, [0.0, 9.0], RoofShape::Flat, 0.0);
    let hall = Finish {
        roof: Some("b9b4a8".into()),
        ..conc.clone()
    };
    s.volume(
        &hall,
        &plan(&f, [-w * 0.86, w * 0.86], [-l * 0.93, -l * 0.07]),
        [8.0, 25.0],
        RoofShape::Round,
        12.0,
    );
    for g in [
        f.moved(0.0, 0.0, -l * 0.07),
        f.flipped().moved(0.0, 0.0, l * 0.93),
    ] {
        sign(
            s,
            &g,
            [0.0, 14.2, 0.05],
            Font::Sans,
            2.0,
            0x5a2c22,
            "DENVER COLISEUM",
        );
        s.b.rect(
            s.p.glass(Glass::Office),
            &g,
            -w * 0.5,
            w * 0.5,
            9.4,
            12.6,
            0.04,
        );
    }
    // Ribs over the vault.
    if !s.far() {
        let rib = s.tint(Surface::ConcretePanel, 0xd0c6ae);
        for i in 0..=8 {
            let d = -l * (0.07 + 0.86 * i as f32 / 8.0);
            let arc: Vec<Vec3> = (0..=12)
                .map(|k| {
                    let (sn, cs) = (k as f32 / 12.0 * PI).sin_cos();
                    f.at(-cs * w * 0.865, 13.0 + sn * 12.2, d)
                })
                .collect();
            s.b.pipe(rib, &arc, 0.45, 5);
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
        if s.near() && i % 3 == 1 {
            s.lamp(at(steps / 2), Glow::Bulb.color(), 180.0, 16.0);
        }
    }
}

/// Dark ribbed hall with a bulb marquee on the corner.
pub fn mission_ballroom(s: &mut Stage) {
    s.massing();
    let (f, half, _) = s.side(&s.footprint(0), 225.0);
    let black = s.paint(0x1c1c1e);
    let w = 11.0f32.min(half);
    s.b.bar(black, &f, -w, w, 5.0, 11.5, 0.0, 3.0, 0);
    let g = f.moved(0.0, 0.0, 3.0);
    neon::letters(
        s,
        &g,
        [0.0, 7.4, 0.1],
        Font::Poster,
        2.4,
        Some(Glow::White),
        0xffffff,
        "MISSION",
    );
    if s.far() {
        s.b.rect(s.m.glow(Glow::Bulb), &g, -w, w, 5.2, 5.6, 0.05);
        return;
    }
    for k in 0..5 {
        for (v, up) in [(5.4, 0.0), (11.1, 0.0)] {
            let v = v + up;
            let d = 0.05 + k as f32 * 0.0;
            if k == 0 {
                bulbs(
                    s,
                    g.at(-w + 0.3, v, d),
                    g.at(w - 0.3, v, d),
                    0.55,
                    0.09,
                    Glow::Bulb,
                );
            }
        }
        let d = 0.3 + k as f32 * 0.6;
        bulbs(
            s,
            f.at(-w + 0.4, 4.95, d),
            f.at(w - 0.4, 4.95, d),
            0.9,
            0.07,
            Glow::Bulb,
        );
    }
    if s.near() {
        s.lamp(f.at(0.0, 4.0, 2.0), Glow::Bulb.color(), 900.0, 20.0);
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
    let board = Skin::from(s.p.lamp(Lamp::PanelWhite));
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
