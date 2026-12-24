//! Old buildings that riders pass: offices, mills, theaters, and a castle.
//!
//! Heights count from each landmark's ground.

use std::f32::consts::FRAC_PI_2;

use glam::{Vec2, Vec3};
use rtd_render::{Image, Material, MaterialId, Shading, Surface, srgb};

use super::forms::{COLORADO, US, arched_panel, archivolt, flag_on};
use super::stage::Stage;
use super::style::Glow;
use crate::facades::{Fill, Opening, Window, punched, window};
use crate::kit::{Frame, Skin, polygon, rgb, skip};
use crate::palette::Glass;

fn wall(a: Vec2, z: Vec2) -> Frame {
    Frame::wall(a.extend(0.0), z.extend(0.0))
}

/// Wall in the glow of lamps at night, `nits` bright.
fn lamplit(s: &Stage, surface: Surface, color: u32, nits: f32) -> Skin {
    let c = srgb(color);
    s.m.custom(&format!("lamplit-{color:x}-{nits}"), |_| Material {
        emissive: [c[0] * nits * 1.6, c[1] * nits * 1.15, c[2] * nits * 0.7],
        ..Material::tinted(surface, c)
    })
    .into()
}

const TERRA_COTTA: u32 = 0xe9e2d2;
/// Width of a bay, and the first window's distance from the corner.
const BAY: f32 = 3.55;
const MARGIN: f32 = 3.0;
/// Middle of each story's windows from the second story up.
const ROWS: [f32; 9] = [6.35, 9.65, 12.9, 16.15, 19.4, 22.65, 25.9, 29.15, 32.2];
/// Curve of the eaves, as (out, up).
const COVE: [[f32; 2]; 7] = [
    [0.12, 33.5],
    [0.17, 34.6],
    [0.36, 35.5],
    [0.72, 36.2],
    [1.2, 36.7],
    [1.75, 37.0],
    [2.35, 37.1],
];

/// Bulbs of one bay between two window centers' midlines, over a height.
struct Tile {
    /// Pixels: left and top corner in the picture.
    at: [u32; 2],
    height: f32,
}

const PIXELS: f32 = 1024.0 / 3.0 / BAY;
const SHAFT: Tile = Tile {
    at: [0, 0],
    height: 3.25,
};
const PENDANT: Tile = Tile {
    at: [0, 320],
    height: 3.25,
};
const PANEL: Tile = Tile {
    at: [0, 640],
    height: 3.5,
};
const CROWN: Tile = Tile {
    at: [341, 0],
    height: 5.6,
};
const EAVES: Tile = Tile {
    at: [682, 0],
    height: 5.2,
};
/// Column of pairs along a corner, one meter wide.
const CORNER: Tile = Tile {
    at: [341, 560],
    height: 3.25,
};

impl Tile {
    fn uv(&self, wide: f32) -> [f32; 4] {
        let [x, y] = self.at.map(|v| v as f32 / 1024.0);
        let k = PIXELS / 1024.0;
        [x, y, x + wide * k, y + self.height * k]
    }

    fn put(&self, s: &mut Stage, skin: MaterialId, f: &Frame, [u, v]: [f32; 2], wide: f32, d: f32) {
        let r = [u - wide / 2.0, u + wide / 2.0, v, v + self.height];
        s.b.picture(skin, f, r, d, self.uv(wide));
    }
}

/// Picture of the bulbs, clear between them.
fn bulbs() -> Image {
    const N: usize = 1024;
    let mut alpha = vec![0.0f32; N * N];
    // `x` counts from the middle of the pier, which is the middle of a tile.
    let mut dot = |t: &Tile, wide: f32, x: f32, y: f32, r: f32| {
        let cx = t.at[0] as f32 + (x + wide / 2.0) * PIXELS;
        let cy = t.at[1] as f32 + (t.height - y) * PIXELS;
        let r = r * PIXELS;
        let (lo, hi) = ((cy - r - 1.0) as usize, (cy + r + 2.0) as usize);
        for j in lo..hi.min(N) {
            for i in (cx - r - 1.0).max(0.0) as usize..((cx + r + 2.0) as usize).min(N) {
                let d = Vec2::new(i as f32 + 0.5 - cx, j as f32 + 0.5 - cy).length();
                let a = &mut alpha[j * N + i];
                *a = a.max((r + 0.5 - d).clamp(0.0, 1.0));
            }
        }
    };
    const R: f32 = 0.055;
    let half = BAY / 2.0;
    let four = [[0.0, 0.13], [0.0, -0.13], [0.13, 0.0], [-0.13, 0.0]];
    // Windows are centered on the tile's height and at both edges.
    for (t, y) in [(&SHAFT, 0.85), (&SHAFT, 2.4), (&PENDANT, 0.85)] {
        for [a, b] in four {
            dot(t, BAY, a, y + b, R);
        }
    }
    for t in [&SHAFT, &PENDANT] {
        for x in [-half, half] {
            for [a, b] in four {
                dot(t, BAY, x + a, 0.17 + b, R);
            }
        }
    }
    for i in 0..7 {
        for x in [-0.12f32, 0.12] {
            dot(&PENDANT, BAY, x, 1.75 + i as f32 * 0.19, R);
        }
    }
    for i in 0..6 {
        for x in [-0.14f32, 0.14] {
            dot(
                &CORNER,
                1.0,
                0.5 * x.signum() * 0.28,
                0.27 + i as f32 * 0.542,
                R,
            );
        }
    }
    let mut frame = |t: &Tile, [x, y0, y1]: [f32; 3], step: f32| {
        let n = ((y1 - y0) / step).round() as i32;
        for i in 0..=n {
            let y = y0 + (y1 - y0) * i as f32 / n as f32;
            dot(t, BAY, -x, y, R);
            dot(t, BAY, x, y, R);
        }
        let m = (2.0 * x / step).round() as i32;
        for i in 1..m {
            let u = -x + 2.0 * x * i as f32 / m as f32;
            dot(t, BAY, u, y0, R);
            dot(t, BAY, u, y1, R);
        }
    };
    // Second story: framed diamonds on the piers.
    frame(&PANEL, [0.62, 0.55, 2.7], 0.24);
    // Ninth and tenth stories: framed piers.
    frame(&CROWN, [0.5, 0.65, 4.4], 0.2);
    for k in [0.18f32, 0.36] {
        for [a, b] in four {
            dot(&PANEL, BAY, a / 0.13 * k, 1.62 + b / 0.13 * k * 1.5, R);
        }
    }
    // Strip along the ledge, clusters between the two windows, and the arch.
    for i in 0..12 {
        let x = -half + BAY * (i as f32 + 0.5) / 12.0;
        dot(&CROWN, BAY, x, 0.12, R);
    }
    for side in [-1.0f32, 1.0] {
        let c = side * half;
        for x in [0.0, 0.42] {
            for [a, b] in four {
                dot(&CROWN, BAY, c - side * x + a, 2.72 + b, R);
            }
        }
        for i in 0..=7 {
            let a = i as f32 / 7.0 * FRAC_PI_2;
            dot(
                &CROWN,
                BAY,
                c - side * a.cos() * 0.98,
                4.5 + a.sin() * 0.98,
                R,
            );
        }
    }
    // Brackets flare from each pier to the edge of the eaves.
    let n = 26;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let x = 0.45 + 0.95 * t.powf(3.2);
        for side in [-1.0f32, 1.0] {
            dot(&EAVES, BAY, side * x, 0.15 + 4.2 * t, R);
        }
    }
    for i in 0..=12 {
        let x = -1.4 + 2.8 * i as f32 / 12.0;
        dot(&EAVES, BAY, x, 4.42, R);
    }
    for side in [-1.0f32, 1.0] {
        dot(&EAVES, BAY, side * (half - 0.06), 3.1, 0.07);
    }
    Image {
        width: N as u32,
        height: N as u32,
        rgba: alpha
            .iter()
            .flat_map(|a| [92, 78, 58, (a * 255.0) as u8])
            .collect(),
    }
}

/// White terra cotta under some 13,000 bulbs.
pub fn gas_and_electric(s: &mut Stage) {
    let [a, b, c, d] =
        [[-1.22, -24.3], [30.89, 7.65], [3.96, 34.3], [-28.07, 2.17]].map(Vec2::from);
    let stone = s.tint(Surface::Stucco, TERRA_COTTA);
    let gleam = lamplit(s, Surface::Stucco, TERRA_COTTA, 1.1);
    let bulb = srgb(0xffe4c0).map(|c| c * 9000.0);
    let lit = s.m.custom("gas-electric-bulbs", |up| Material {
        shading: Shading::Decal { wear: 0.0 },
        color_map: Some(up.create_compressed_image(bulbs(), false)),
        emissive: bulb,
        weathered: false,
        ..Material::plain([1.0; 3], 0.4)
    });
    for (from, to, bays) in [(a, b, 12), (b, c, 10)] {
        front(
            s,
            &wall(from, to),
            from.distance(to),
            bays,
            [stone, gleam],
            lit,
        );
    }
    eaves(s, [a, b, c], gleam, lit);
    let plain = s.tint(Surface::Stucco, 0xb9b09c);
    for (from, to) in [(c, d), (d, a)] {
        let f = wall(from, to);
        s.b.rect(plain, &f, 0.0, from.distance(to), 0.0, 37.8, 0.0);
    }
    let deck = s.tint(Surface::RoofMembrane, 0x8f8b84);
    s.b.floor(deck, &polygon(&[a, b, c, d]), 37.6, true);
    // Upper roof and two penthouses.
    let f = wall(a, b);
    let gray = s.tint(Surface::Stucco, 0xa8a296);
    for (u, z, back) in [
        ([1.0, 41.0], 39.3, [12.0, 36.5]),
        ([12.0, 24.0], 43.5, [1.5, 6.5]),
        ([33.0, 43.0], 44.3, [13.5, 21.5]),
    ] {
        let hidden = skip::BOTTOM;
        s.b.bar(gray, &f, u[0], u[1], 37.6, z, -back[1], -back[0], hidden);
    }
    // The corner's pole carries both flags.
    let inward = ((a - b).normalize() + (c - b).normalize()) * 1.6;
    let foot = (b + inward).extend(37.6);
    flag_on(s, 0xd8d8d4, foot, 17.0, US.0, US.1);
    if s.near() {
        flag_on(s, 0xd8d8d4, foot, 14.8, COLORADO.0, COLORADO.1);
        for (from, to) in [(a, b), (b, c)] {
            let f = wall(from, to);
            for t in [0.25, 0.75] {
                let at = f.at(from.distance(to) * t, 15.0, 5.0);
                s.lamp(at, [1.0, 0.82, 0.58], 250.0, 30.0);
            }
        }
    }
}

fn front(s: &mut Stage, f: &Frame, w: f32, bays: u32, [stone, gleam]: [Skin; 2], lit: MaterialId) {
    let first = (w - (bays - 1) as f32 * BAY) / 2.0;
    debug_assert!((first - MARGIN).abs() < 0.3);
    let at = |i: u32| first + i as f32 * BAY;
    let look = Window {
        recess: 0.3,
        ..Window::new(Glass::Office, rgb(0x24221f), 1, 2)
    };
    let holes = |rows: &[f32], h: f32| -> Vec<Opening> {
        rows.iter()
            .flat_map(|v| {
                (0..bays)
                    .map(move |i| Opening::new(at(i), 1.65, v - h / 2.0, h, Fill::Window(look)))
            })
            .collect()
    };
    let detail = s.detail;
    let mut openings = holes(&ROWS[..7], 2.25);
    let shaft = [0.0, w, 4.9, 27.4];
    punched(&mut s.b, s.p, f, stone, shaft, &openings, detail);
    openings = holes(&ROWS[7..8], 1.85);
    punched(
        &mut s.b,
        s.p,
        f,
        gleam,
        [0.0, w, 27.4, 33.5],
        &openings,
        detail,
    );
    let n = if s.near() { 10 } else { 5 };
    for i in 0..bays {
        let glass = Skin::from(s.p.glass(Glass::Office));
        arched_panel(&mut s.b, glass, f, [at(i), 31.15], 1.65, 32.4, 0.03, n);
        if s.near() {
            let r = [0.0, 0.14];
            archivolt(&mut s.b, gleam, f, [at(i), 31.0], 1.65, 32.4, 0.16, r, n);
            let bar = s.paint(0x24221f);
            let u = at(i);
            s.b.bar(
                bar,
                f,
                u - 0.82,
                u + 0.82,
                32.05,
                32.13,
                0.03,
                0.08,
                skip::BACK,
            );
        }
    }
    shops(s, f, w, bays, stone);
    // Ledges over the shops, the second story, and the eighth.
    let ledges: &[(f32, f32, f32)] = &[
        (4.3, 4.7, 0.25),
        (4.7, 4.95, 0.5),
        (8.0, 8.3, 0.16),
        (27.4, 27.75, 0.18),
        (27.75, 27.95, 0.34),
    ];
    for &(v0, v1, out) in ledges {
        if s.far() && out < 0.4 {
            continue;
        }
        s.b.bar(stone, f, -out, w + out, v0, v1, 0.0, out, skip::BACK);
    }
    if !s.far() {
        // Piers of the two top stories.
        for i in 0..=bays {
            let u = at(i) - BAY / 2.0;
            let (l, r) = ((u - 0.68).max(0.0), (u + 0.68).min(w));
            s.b.bar(
                gleam,
                f,
                l,
                r,
                27.95,
                32.7,
                0.0,
                0.14,
                skip::BACK | skip::BOTTOM,
            );
            s.b.bar(gleam, f, l, r, 32.7, 33.1, 0.0, 0.3, skip::BACK);
        }
    }
    let out = if s.far() { 0.06 } else { 0.012 };
    for i in 0..=bays {
        let u = at(i) - BAY / 2.0;
        if i == 0 || i == bays {
            // The corner's pairs run up beside the first window.
            let u = if i == 0 { 0.75 } else { w - 0.75 };
            for row in &ROWS[1..7] {
                CORNER.put(s, lit, f, [u, row - 1.625], 1.0, out);
            }
            continue;
        }
        PANEL.put(s, lit, f, [u, 4.6], BAY, out);
        for row in &ROWS[1..6] {
            SHAFT.put(s, lit, f, [u, row - 1.625], BAY, out);
        }
        PENDANT.put(s, lit, f, [u, ROWS[6] - 1.625], BAY, out);
        let d = if s.far() { 0.1 } else { 0.152 };
        CROWN.put(s, lit, f, [u, 27.93], BAY, d);
    }
}

/// Storefronts two bays wide between piers with globe lamps.
fn shops(s: &mut Stage, f: &Frame, w: f32, bays: u32, stone: Skin) {
    let n = bays / 2;
    let edge = |i: u32| match i {
        0 => 0.7,
        i if i == n => w - 0.7,
        i => MARGIN + (i as f32 * 2.0 - 0.5) * BAY,
    };
    if s.far() {
        s.b.rect(stone, f, 0.0, w, 0.0, 4.3, 0.0);
        s.b.rect(s.p.glass(Glass::Shop), f, 0.7, w - 0.7, 0.6, 3.9, 0.03);
        return;
    }
    let ink = s.paint(0x1d1c1b);
    let wood = s.paint(0x8e5128);
    for i in 0..=n {
        let u = edge(i);
        s.b.bar(stone, f, u - 0.7, u + 0.7, 0.0, 4.3, -0.5, 0.0, skip::BACK);
        s.b.bar(stone, f, u - 0.75, u + 0.75, 0.0, 0.5, 0.0, 0.1, skip::BACK);
    }
    s.b.bar(stone, f, 0.0, w, 3.95, 4.3, -0.5, 0.0, skip::BACK);
    for i in 0..n {
        let (l, r) = (edge(i) + 0.7, edge(i + 1) - 0.7);
        // The lobby is on 15th Street.
        let lobby = bays == 10 && i == 2;
        let frame = if lobby { wood } else { ink };
        let look = Window::new(
            Glass::Shop,
            if lobby { rgb(0x8e5128) } else { rgb(0x1d1c1b) },
            4,
            1,
        );
        let transom = [l, r, 2.95, 3.95];
        window(&mut s.b, s.p, f, transom, -0.4, &look, s.detail);
        s.b.bar(frame, f, l, r, 2.75, 2.95, -0.4, -0.28, skip::BACK);
        let sill = if lobby { 0.05 } else { 0.6 };
        s.b.bar(frame, f, l, r, 0.0, sill, -0.4, -0.3, skip::BACK);
        window(&mut s.b, s.p, f, [l, r, sill, 2.75], -0.4, &look, s.detail);
    }
    let post = s.paint(0x3c3a36);
    for i in 0..=n {
        for k in [-0.35, 0.35] {
            let c = f.at(edge(i) + k, 3.75, 0.5);
            if s.near() {
                s.b.tube(post, f.at(edge(i) + k, 3.45, 0.0), c, 0.03, 0.03, 5, false);
            }
            s.b.sphere(s.m.board, c, 0.2, if s.near() { 8 } else { 4 });
        }
    }
}

/// Coved eaves around the corner at `c[1]`.
fn eaves(s: &mut Stage, c: [Vec2; 3], gleam: Skin, lit: MaterialId) {
    let step = if s.near() { 1 } else { 3 };
    let curve: Vec<[f32; 2]> = COVE.iter().copied().step_by(step).collect();
    let runs = [(c[0], c[1], 12u32), (c[1], c[2], 10)];
    for (k, &(a, z, bays)) in runs.iter().enumerate() {
        let f = wall(a, z);
        let w = a.distance(z);
        // The two runs miter at the street corner.
        let ends = |d: f32| if k == 0 { [0.0, w + d] } else { [-d, w] };
        for q in curve.windows(2) {
            let [[d0, v0], [d1, v1]] = [q[0], q[1]];
            let ([l0, r0], [l1, r1]) = (ends(d0), ends(d1));
            s.b.quad(
                gleam,
                [
                    f.at(l0, v0, d0),
                    f.at(r0, v0, d0),
                    f.at(r1, v1, d1),
                    f.at(l1, v1, d1),
                ],
            );
        }
        let [l, r] = ends(2.5);
        s.b.bar(gleam, &f, l, r, 37.1, 37.6, 2.2, 2.5, 0);
        let [l, r] = ends(2.6);
        s.b.bar(gleam, &f, l, r, 37.6, 37.95, -0.3, 2.6, 0);
        // Bulbs along the curve.
        let long: f32 = curve
            .windows(2)
            .map(|q| Vec2::from(q[0]).distance(Vec2::from(q[1])))
            .sum();
        let first = (w - (bays - 1) as f32 * BAY) / 2.0 - BAY / 2.0;
        for i in 0..=bays {
            let u = first + i as f32 * BAY;
            let [x0, y0, x1, y1] = EAVES.uv(BAY);
            let mut run = 0.0;
            for q in curve.windows(2) {
                let (p0, p1) = (Vec2::from(q[0]), Vec2::from(q[1]));
                let next = run + p0.distance(p1) / long;
                // Facing down and out.
                let n = Vec2::new(p1.y - p0.y, p0.x - p1.x).normalize() * 0.015;
                let (l, r) = (u - BAY / 2.0, u + BAY / 2.0);
                let y = |t: f32| y1 + (y0 + 0.02 - y1) * t;
                let (v0, v1) = (y(run), y(next));
                s.b.quad_uv(
                    lit,
                    [
                        f.at(l, p0.y + n.y, p0.x + n.x),
                        f.at(r, p0.y + n.y, p0.x + n.x),
                        f.at(r, p1.y + n.y, p1.x + n.x),
                        f.at(l, p1.y + n.y, p1.x + n.x),
                    ],
                    [
                        Vec2::new(x0, v0),
                        Vec2::new(x1, v0),
                        Vec2::new(x1, v1),
                        Vec2::new(x0, v1),
                    ],
                );
                run = next;
            }
            if s.near() && i < bays {
                // Rosette above each window.
                let o = f.at(u + BAY / 2.0, 35.35, 0.32);
                let out = (f.n - Vec3::Z * 0.25).normalize();
                s.b.tube(gleam, o - out * 0.05, o + out * 0.12, 0.42, 0.26, 12, true);
            }
        }
        // Lamps along the edge.
        let glow = s.m.glow(Glow::Bulb);
        let [l, r] = ends(2.45);
        let n = ((r - l) / (BAY / 4.0)).round() as u32;
        if s.far() {
            s.b.rect(glow, &f, l, r, 38.0, 38.03, 2.45);
            continue;
        }
        for i in 0..=n {
            let o = f.at(l + (r - l) * i as f32 / n as f32, 38.12, 2.45);
            let sides = if s.near() { 6 } else { 4 };
            s.b.lathe(glow, o, &[(0.0, -0.07), (0.07, 0.0), (0.0, 0.08)], sides);
        }
    }
}
