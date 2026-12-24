//! Old buildings that riders pass: offices, mills, theaters, and a castle.
//!
//! Heights count from each landmark's ground.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Vec2, Vec3};
use rtd_render::{Image, Material, MaterialId, Shading, Surface, srgb};

use super::forms::{COLORADO, US, arch, arched_panel, archivolt, flag_on, stairs};
use super::massing::RoofShape;
use super::neon;
use super::stage::{self, Stage};
use super::style::{Finish, Glow, Pattern};
use crate::facades::{Fill, Opening, Window, punched, window};
use crate::kit::{Frame, Skin, inset, polygon, rgb, skip};
use crate::palette::{Align, Font, Glass, Text};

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

/// Plan coordinates along and across a building that stands at an angle.
#[derive(Clone, Copy)]
struct Plan {
    o: Vec2,
    along: Vec2,
}

impl Plan {
    fn new(o: [f32; 2], degrees: f32) -> Self {
        Self {
            o: o.into(),
            along: Vec2::from_angle(degrees.to_radians()),
        }
    }

    /// `v` counts to the left of `along`.
    fn at(&self, u: f32, v: f32) -> Vec2 {
        self.o + self.along * u + self.along.perp() * v
    }

    /// Counterclockwise corners, from the lowest `u` and `v`.
    fn corners(&self, [u0, u1]: [f32; 2], [v0, v1]: [f32; 2]) -> [Vec2; 4] {
        [(u0, v0), (u1, v0), (u1, v1), (u0, v1)].map(|(u, v)| self.at(u, v))
    }
}

/// Walls and a flat roof.
fn hull(s: &mut Stage, skin: Skin, roof: Skin, ring: &[Vec2], z0: f32, z1: f32) {
    s.b.band(skin, ring, z0, z1);
    s.b.floor(roof, &polygon(ring), z1, true);
}

/// Column of factory windows over brick, between concrete piers.
struct Bay {
    u: f32,
    w: f32,
    across: u8,
}

/// Concrete factory wall: windows on `floors` stories from `z`.
#[allow(clippy::too_many_arguments)]
fn factory(
    s: &mut Stage,
    f: &Frame,
    w: f32,
    [z, top]: [f32; 2],
    story: f32,
    floors: u32,
    bays: &[Bay],
    wall: Skin,
) {
    let h = story * 0.62;
    let look = |n| Window {
        recess: 0.25,
        ..Window::new(Glass::Home, rgb(0x4a4c4a), n, 3)
    };
    let holes: Vec<Opening> = bays
        .iter()
        .flat_map(|b| {
            let fill = Fill::Window(look(b.across));
            (0..floors).map(move |k| {
                Opening::new(b.u, b.w, z + k as f32 * story + story - h - 0.35, h, fill)
            })
        })
        .collect();
    punched(
        &mut s.b,
        s.p,
        f,
        wall,
        [0.0, w, -2.0, top],
        &holes,
        s.detail,
    );
    if s.far() {
        return;
    }
    let brick = s.tint(Surface::BrickRed, 0x8a4c3a);
    for b in bays {
        for k in 0..floors {
            let v = z + k as f32 * story;
            let r = [b.u - b.w / 2.0, b.u + b.w / 2.0];
            s.b.rect(brick, f, r[0], r[1], v + 0.1, v + story - h - 0.4, 0.015);
        }
    }
}

fn bays(from: f32, step: f32, n: u32, w: f32, across: u8) -> impl Iterator<Item = Bay> {
    (0..n).map(move |i| Bay {
        u: from + i as f32 * step,
        w,
        across,
    })
}

/// Concrete mill of 1920 and its grain tower, now apartments.
pub fn flour_mill(s: &mut Stage) {
    let p = Plan::new([-22.08, -26.45], 62.7);
    let tan = s.tint(Surface::ConcreteWall, 0xa39476);
    let gray = s.tint(Surface::ConcreteWall, 0x98948a);
    let roof = s.tint(Surface::RoofGravel, 0x8a8478);
    let brick = s.tint(Surface::BrickRed, 0x6a3c30);

    // Old wing: five tall stories and an attic between ledges.
    let (top, attic) = (31.2, 26.3);
    let old = p.corners([0.4, 34.0], [-17.6, -0.2]);
    s.b.floor(roof, &polygon(&old), top - 0.4, true);
    // Counterclockwise: east, north, west, and south.
    let mut west: Vec<Bay> = bays(17.0, 4.2, 3, 3.3, 4).collect();
    west.extend(bays(8.2, 2.1, 3, 1.4, 2));
    let east: Vec<Bay> = bays(4.8, 4.2, 7, 3.3, 4).collect();
    let south = [
        Bay {
            u: 5.4,
            w: 4.9,
            across: 6,
        },
        Bay {
            u: 11.6,
            w: 3.3,
            across: 4,
        },
    ];
    let sides: [&[Bay]; 4] = [&east, &[], &west, &south];
    for (i, bays) in sides.into_iter().enumerate() {
        let (a, z) = (old[i], old[(i + 1) % 4]);
        let (f, w) = (wall(a, z), a.distance(z));
        factory(s, &f, w, [4.6, attic], 4.3, 5, bays, tan);
        let small: Vec<Opening> = bays
            .iter()
            .map(|b| {
                let look = Window::new(Glass::Home, rgb(0x4a4c4a), b.across, 2);
                Opening::new(b.u, b.w, attic + 0.7, 2.3, Fill::Window(look))
            })
            .collect();
        punched(
            &mut s.b,
            s.p,
            &f,
            tan,
            [0.0, w, attic, top],
            &small,
            s.detail,
        );
        for (v0, v1, d) in [
            (attic - 0.2, attic + 0.35, 0.3),
            (top - 1.1, top - 0.6, 0.5),
            (top - 0.6, top, 0.8),
        ] {
            if !s.far() || d > 0.6 {
                s.b.bar(tan, &f, -d, w + d, v0, v1, 0.0, d, skip::BACK);
            }
        }
        if s.far() {
            continue;
        }
        if i == 3 {
            // Balconies hang on rods.
            let iron = s.paint(0x232323);
            for k in 1..5 {
                let v = 4.6 + k as f32 * 4.3;
                s.b.bar(iron, &f, 2.4, 8.4, v - 0.3, v, 0.0, 2.2, skip::BACK);
                for (u, d) in [(2.4, 2.2), (8.4, 2.2)] {
                    s.b.tube(
                        iron,
                        f.at(u, v, d),
                        f.at(u, v + 2.9, 0.0),
                        0.02,
                        0.02,
                        4,
                        false,
                    );
                }
                rail(
                    s,
                    iron,
                    &[
                        f.at(2.4, v, 0.1),
                        f.at(2.4, v, 2.15),
                        f.at(8.4, v, 2.15),
                        f.at(8.4, v, 0.1),
                    ],
                );
            }
        }
        // Plaster fell from the corner, and the mill's old sign shows.
        let faces = if i == 3 { [w - 1.7, w] } else { [0.0, 1.3] };
        if i >= 2 {
            let old = s.tint(Surface::BrickRed, 0x9a5038);
            s.b.rect(old, &f, faces[0], faces[1], 0.0, 17.3, 0.02);
        }
        if i == 3 && s.near() {
            let ink = Text::new(Font::Poster, 1.5, rgb(0xd8ccc0));
            for (v, word) in [(14.8, "PR"), (12.3, "OF"), (11.0, "ROC"), (8.8, "FL")] {
                s.p.write(&mut s.b, &f, ink, [w - 0.85, v, 0.03], word);
            }
        }
    }
    let stack = p.corners([0.6, 3.4], [-4.7, -1.9]);
    hull(s, brick, brick, &stack, top - 0.5, 38.0);
    if !s.far() {
        let cap = p.corners([0.45, 3.55], [-4.85, -1.75]);
        s.b.slab(brick, &polygon(&cap), 36.7, 37.2);
    }
    hull(
        s,
        tan,
        roof,
        &p.corners([9.0, 12.9], [-9.4, -2.6]),
        top - 0.5,
        34.4,
    );
    hull(
        s,
        tan,
        roof,
        &p.corners([19.0, 23.0], [-14.6, -5.6]),
        top - 0.5,
        35.1,
    );

    // Stair block with a round corner.
    let mut round: Vec<Vec2> = [(34.8, -4.0), (34.8, 4.6), (30.2, 4.6)]
        .map(|(u, v)| p.at(u, v))
        .into();
    let n = if s.far() { 3 } else { 8 };
    round.extend((1..=n).map(|i| {
        let a = i as f32 / n as f32 * FRAC_PI_2;
        p.at(30.2 - 3.6 * a.sin(), 1.0 + 3.6 * a.cos())
    }));
    round.push(p.at(26.6, -4.0));
    hull(s, tan, roof, &round, -2.0, 27.0);
    let f = wall(p.at(34.8, 4.6), p.at(30.2, 4.6));
    let slits: Vec<Opening> = (0..6)
        .map(|k| {
            let look = Window::new(Glass::Home, rgb(0x3a2c26), 1, 2);
            Opening::new(3.4, 1.3, 1.0 + k as f32 * 4.3, 2.4, Fill::Window(look))
        })
        .collect();
    if !s.far() {
        for o in slits {
            if let Fill::Window(w) = o.fill {
                window(
                    &mut s.b,
                    s.p,
                    &f,
                    [o.u0, o.u1, o.v0, o.v1],
                    0.03,
                    &w,
                    s.detail,
                );
            }
        }
    }

    // Grain tower in two heights.
    hull(
        s,
        gray,
        roof,
        &p.corners([36.4, 43.6], [-6.4, -0.6]),
        -2.0,
        47.4,
    );
    hull(
        s,
        gray,
        roof,
        &p.corners([39.6, 46.6], [-13.4, -6.4]),
        -2.0,
        42.7,
    );
    hull(
        s,
        gray,
        roof,
        &p.corners([34.0, 45.8], [-13.0, 0.0]),
        -2.0,
        27.0,
    );
    if !s.far() {
        let dark = s.paint(0x3a3c3c);
        let f = wall(p.at(43.6, -0.6), p.at(36.4, -0.6));
        for (u, v, w, h) in [
            (2.2, 38.0, 1.6, 2.2),
            (5.8, 32.6, 0.6, 2.8),
            (5.8, 28.0, 0.6, 2.6),
        ] {
            s.b.rect(dark, &f, u - w / 2.0, u + w / 2.0, v, v + h, 0.02);
        }
    }

    // Newer wing steps down at the far end.
    for (u, v, top, floors) in [
        ([45.8, 66.4], [-17.6, 1.6], 38.8, 9),
        ([66.4, 71.2], [-12.6, 0.4], 38.8, 9),
        ([66.4, 74.2], [-17.6, 1.6], 31.0, 7),
    ] {
        let ring = p.corners(u, v);
        s.b.floor(roof, &polygon(&ring), top - 0.5, true);
        for i in 0..4 {
            let (a, z) = (ring[i], ring[(i + 1) % 4]);
            let w = a.distance(z);
            let n = (w / 3.9).floor().max(1.0);
            let step = w / n;
            let list: Vec<Bay> = bays(step / 2.0, step, n as u32, 2.9, 3).collect();
            let f = wall(a, z);
            factory(s, &f, w, [0.6, top], 4.05, floors, &list, gray);
        }
    }
    hull(
        s,
        gray,
        roof,
        &p.corners([54.0, 65.0], [-10.8, -6.6]),
        38.0,
        41.8,
    );
    if s.near() {
        let f = wall(p.at(37.4, 9.4), p.at(30.2, 9.4));
        let z = s.ground(p.at(34.0, 9.4));
        s.b.bar(gray, &f, -4.6, 7.2, z - 0.5, z + 2.0, -0.4, 0.0, 0);
        let big = Text::new(Font::Sans, 0.6, rgb(0xb8bab8)).align(Align::Left);
        for (v, word) in [(1.2, "FLOUR MILL"), (0.4, "LOFTS")] {
            s.p.write(&mut s.b, &f, big, [-4.0, z + v, 0.02], word);
        }
    }
}

/// Balcony railing along a path.
fn rail(s: &mut Stage, skin: Skin, path: &[Vec3]) {
    let up = Vec3::Z * 1.05;
    for w in path.windows(2) {
        s.b.tube(skin, w[0] + up, w[1] + up, 0.025, 0.025, 4, false);
        if s.near() {
            let n = (w[0].distance(w[1]) / 0.35).ceil() as u32;
            for i in 0..=n {
                let q = w[0].lerp(w[1], i as f32 / n as f32);
                s.b.tube(skin, q, q + up, 0.01, 0.01, 3, false);
            }
        }
    }
}

/// Evenly spaced windows of one story, centered in a wall.
#[derive(Clone, Copy)]
struct Row {
    sill: f32,
    /// To the top, or to the spring of an arch.
    h: f32,
    w: f32,
    n: u32,
    step: f32,
    /// Meters along the wall from its middle.
    shift: f32,
    arched: bool,
}

const fn row(sill: f32, h: f32, w: f32, n: u32, step: f32) -> Row {
    Row {
        sill,
        h,
        w,
        n,
        step,
        shift: 0.0,
        arched: false,
    }
}

impl Row {
    const fn arched(self) -> Self {
        Self {
            arched: true,
            ..self
        }
    }

    const fn shifted(self, shift: f32) -> Self {
        Self { shift, ..self }
    }

    fn centers(self, width: f32) -> impl Iterator<Item = f32> {
        let from = width / 2.0 + self.shift - (self.n - 1) as f32 * self.step / 2.0;
        (0..self.n).map(move |i| from + i as f32 * self.step)
    }
}

/// Masonry wall between two corners, with rows of sash windows.
fn pierced(
    s: &mut Stage,
    [a, z]: [Vec2; 2],
    [z0, z1]: [f32; 2],
    wall_skin: Skin,
    frame: u32,
    rows: &[Row],
) -> Frame {
    let (f, w) = (wall(a, z), a.distance(z));
    let look = Window {
        recess: 0.18,
        ..Window::new(Glass::Home, rgb(frame), 1, 2)
    };
    let holes: Vec<Opening> = rows
        .iter()
        .filter(|r| !r.arched)
        .flat_map(|r| {
            r.centers(w)
                .map(|u| Opening::new(u, r.w, r.sill, r.h, Fill::Window(look)))
        })
        .collect();
    punched(
        &mut s.b,
        s.p,
        &f,
        wall_skin,
        [0.0, w, z0, z1],
        &holes,
        s.detail,
    );
    let n = if s.near() { 10 } else { 5 };
    for r in rows.iter().filter(|r| r.arched) {
        for u in r.centers(w) {
            let glass = Skin::from(s.p.glass(Glass::Dark));
            arched_panel(&mut s.b, glass, &f, [u, r.sill], r.w, r.sill + r.h, 0.02, n);
            if s.near() {
                let d = [0.0, 0.12];
                archivolt(
                    &mut s.b,
                    wall_skin,
                    &f,
                    [u, r.sill],
                    r.w,
                    r.sill + r.h,
                    0.28,
                    d,
                    n,
                );
            }
        }
    }
    f
}

/// Roof over a ring of walls, from the eave to the top.
fn roofed(s: &mut Stage, color: u32, ring: &[Vec2], [eave, top]: [f32; 2], shape: RoofShape) {
    let code = format!("{color:06x}");
    let fin = Finish {
        surface: "MetalPainted".into(),
        roof: Some(code.clone()),
        color: code,
        ..Finish::default()
    };
    s.volume(&fin, ring, [eave - 0.25, top], shape, top - eave);
}

/// Round tower with a cone or a flat top.
fn turret(s: &mut Stage, skin: Skin, c: Vec2, r: f32, z: [f32; 2]) {
    let n = s.sides(r);
    let profile = [
        (r, z[0]),
        (r, z[1] - 0.3),
        (r * 1.1, z[1] - 0.2),
        (r * 1.1, z[1]),
    ];
    s.b.lathe(skin, c.extend(0.0), &profile, n);
    s.b.disc(skin, c.extend(z[1]), Vec3::Z, r * 1.1, n);
}

fn cone(s: &mut Stage, skin: Skin, c: Vec2, r: f32, [z0, z1]: [f32; 2]) {
    let n = s.sides(r);
    s.b.lathe(skin, c.extend(0.0), &[(r, z0), (0.0, z1)], n);
}

/// Colors of the theater's tiles, `x` from the middle and `y` from the ground.
fn deco(x: f32, y: f32) -> u32 {
    let (cream, purple, gold) = (0xe8d6a2, 0x87648f, 0xd9a43a);
    let side = x.abs();
    if side > 1.32 {
        let tooth = ((y * 0.9).fract() - 0.5).abs() * 0.8;
        return if side > 1.58 + tooth { gold } else { 0x7c4a68 };
    }
    if side > 1.12 {
        return 0xc8804e;
    }
    // Pointed arch in blue between green scrolls.
    let half = if y < 7.6 {
        0.62
    } else {
        0.62 * (1.0 - ((y - 7.6) / 1.9).clamp(0.0, 1.0).powi(2))
    };
    if y < 9.5 && side < half {
        return if side < 0.05 { 0x5a6ab8 } else { 0x3c4f9e };
    }
    if y < 9.0 - side * 0.6 {
        let curl = Vec2::new(side - 1.1, y - 8.2).length() * 3.2;
        return if curl.fract() < 0.5 {
            0x5d9a80
        } else {
            0xd6c892
        };
    }
    if y > 14.9 {
        let swirl = Vec2::new(side - 0.5, y - 15.2).length();
        return if swirl < 0.28 { 0x6aa28c } else { purple };
    }
    let ray = x.atan2(y - 7.4) / 0.115;
    let step = 13.2 - (side / 0.28).floor() * 0.7;
    match (y > step, (ray.round() as i32).rem_euclid(2)) {
        (true, _) => purple,
        (_, 0) => cream,
        _ => 0xa888ac,
    }
}

fn tiles(size: [u32; 2], x: [f32; 2], y: [f32; 2], f: fn(f32, f32) -> u32) -> Image {
    let [w, h] = size;
    let at = |i: u32, n: u32, r: [f32; 2]| r[0] + (r[1] - r[0]) * (i as f32 + 0.5) / n as f32;
    let rgba = (0..h)
        .flat_map(|j| (0..w).map(move |i| (i, j)))
        .flat_map(|(i, j)| {
            let [_, r, g, b] = f(at(i, w, x), at(h - 1 - j, h, y)).to_be_bytes();
            [r, g, b, 255]
        })
        .collect();
    Image {
        width: w,
        height: h,
        rgba,
    }
}

/// Art deco front with a mural in tile, and a marquee with neon script.
pub fn boulder_theater(s: &mut Stage) {
    let ring = [
        [-17.97, -14.93],
        [23.02, -4.24],
        [17.97, 14.93],
        [-23.02, 4.22],
    ]
    .map(Vec2::from);
    let cream = s.tint(Surface::Stucco, 0xd8caa6);
    let roof = s.tint(Surface::RoofMembrane, 0x9a968c);
    let tile = s.paint(0x6f927f);
    let plum = s.paint(0x6a4a78);
    let side = s.finish("side");
    s.volume(&side, &ring, [0.0, 9.4], RoofShape::Flat, 0.0);
    let f = wall(ring[3], ring[0]);
    let w = ring[3].distance(ring[0]);
    let mid = w / 2.0;
    let no_back = skip::BACK | skip::BOTTOM;
    // Wings, middle block, and the stepped tower.
    s.b.bar(cream, &f, 0.0, w, 3.3, 10.4, -0.4, 0.05, skip::BOTTOM);
    s.b.bar(
        cream,
        &f,
        mid - 4.0,
        mid + 4.0,
        3.3,
        13.2,
        -5.0,
        0.5,
        skip::BOTTOM,
    );
    s.b.bar(
        cream,
        &f,
        mid - 2.7,
        mid + 2.7,
        13.2,
        13.9,
        -4.0,
        0.5,
        skip::BOTTOM,
    );
    let gold = s.tint(Surface::Stucco, 0xc8804e);
    s.b.bar(
        gold,
        &f,
        mid - 1.95,
        mid + 1.95,
        4.3,
        14.9,
        -1.2,
        0.75,
        no_back,
    );
    s.b.bar(
        gold,
        &f,
        mid - 1.3,
        mid + 1.3,
        4.3,
        16.1,
        -1.2,
        0.95,
        no_back,
    );
    let green = s.tint(Surface::Stucco, 0x7d9c86);
    for (l, r, v, d) in [
        (0.0, mid - 4.0, 10.4, 0.05),
        (mid + 4.0, w, 10.4, 0.05),
        (mid - 4.0, mid - 1.95, 13.2, 0.5),
        (mid + 1.95, mid + 4.0, 13.2, 0.5),
    ] {
        s.b.rect(green, &f, l, r, v - 0.75, v - 0.05, d + 0.02);
    }
    let mural = s.m.picture("boulder-theater", || {
        tiles([256, 1024], [-1.95, 1.95], [4.3, 16.0], deco)
    });
    let cut = |x: f32| (x + 1.95) / 3.9;
    let up = |v: f32| (16.0 - v) / 11.7;
    let r = [mid - 1.25, mid + 1.25, 4.4, 16.0];
    s.b.picture(
        mural,
        &f,
        r,
        0.97,
        [cut(-1.25), up(16.0), cut(1.25), up(4.4)],
    );
    for k in [-1.0f32, 1.0] {
        let (l, r) = if k < 0.0 { (-1.95, -1.3) } else { (1.3, 1.95) };
        let uv = [cut(l), up(14.8), cut(r), up(4.4)];
        s.b.picture(mural, &f, [mid + l, mid + r, 4.4, 14.8], 0.77, uv);
        // Tall window groups between ribbed piers.
        let c = mid + k * 6.9;
        let fan = [cut(-1.2), up(14.8), cut(1.2), up(10.4)];
        s.b.picture(mural, &f, [c - 0.95, c + 0.95, 8.7, 10.9], 0.14, fan);
        let glass = s.p.glass(Glass::Dark);
        s.b.rect(glass, &f, c - 0.95, c + 0.95, 4.7, 8.7, 0.1);
        let ribs = if s.far() { 1 } else { 4 };
        for j in 0..ribs {
            let q = 0.98 + j as f32 * 0.2;
            for e in [-1.0f32, 1.0] {
                let (a, b) = (c + e * q, c + e * (q + if s.far() { 0.75 } else { 0.15 }));
                s.b.bar(
                    gold,
                    &f,
                    a.min(b),
                    a.max(b),
                    4.5,
                    10.6 - j as f32 * 0.12,
                    0.05,
                    0.25,
                    skip::BACK,
                );
            }
        }
        if !s.far() {
            s.b.bar(
                gold,
                &f,
                c - 0.08,
                c + 0.08,
                4.7,
                8.7,
                0.1,
                0.22,
                skip::BACK,
            );
            s.b.bar(
                gold,
                &f,
                c - 0.95,
                c + 0.95,
                6.5,
                6.62,
                0.1,
                0.18,
                skip::BACK,
            );
        }
    }
    s.b.floor(
        roof,
        &polygon(&stage::plan(&f, [mid - 4.0, mid + 4.0], [-5.0, 0.5])),
        13.15,
        true,
    );

    // Doors, poster cases, and shops under the canopy.
    s.b.rect(tile, &f, 0.0, w, 0.0, 3.25, 0.03);
    for u in [0.3, 5.5, w - 5.5, w - 0.3] {
        s.b.bar(
            plum,
            &f,
            u - 0.25,
            u + 0.25,
            0.0,
            3.25,
            0.0,
            0.14,
            skip::BACK,
        );
    }
    let door = Window::new(Glass::Shop, rgb(0xb9bcbc), 6, 1);
    let shop = Window::new(Glass::Shop, rgb(0x3f6a56), 3, 1);
    window(
        &mut s.b,
        s.p,
        &f,
        [mid - 3.0, mid + 3.0, 0.05, 2.5],
        0.06,
        &door,
        s.detail,
    );
    for u in [2.9, w - 2.9] {
        window(
            &mut s.b,
            s.p,
            &f,
            [u - 2.3, u + 2.3, 0.5, 2.7],
            0.06,
            &shop,
            s.detail,
        );
    }

    // Canopy along the front, and a prow under the marquee.
    let steel = Skin::new(s.p.steel, rgb(0xc8cacc));
    s.b.bar(steel, &f, -0.1, w + 0.1, 3.25, 3.9, 0.0, 1.5, skip::BACK);
    let at = |u: f32, d: f32| f.at(mid + u, 0.0, d).truncate();
    let prow = [
        at(-4.6, 1.5),
        at(-3.4, 2.4),
        at(0.0, 3.9),
        at(3.4, 2.4),
        at(4.6, 1.5),
    ];
    s.b.slab(steel, &polygon(&prow), 3.25, 3.9);
    let tube = s.m.glow(Glow::Blue);
    let edges = [f.at(-0.1, 0.0, 1.5), prow[0].extend(0.0)]
        .into_iter()
        .chain(prow[1..].iter().map(|p| p.extend(0.0)))
        .chain([f.at(w + 0.1, 0.0, 1.5)])
        .collect::<Vec<Vec3>>();
    let lines: &[f32] = if s.far() { &[3.6] } else { &[3.4, 3.58, 3.76] };
    for v in lines {
        for q in edges.windows(2) {
            let out = (q[1] - q[0]).cross(Vec3::Z).normalize() * 0.05 + Vec3::Z * *v;
            let r = if s.far() { 0.08 } else { 0.045 };
            s.b.tube(tube, q[0] + out, q[1] + out, r, r, 4, false);
        }
    }
    let faces = [
        (at(-4.3, 0.75), at(0.0, 3.3)),
        (at(0.0, 3.3), at(4.3, 0.75)),
    ];
    let board = s.m.custom("boulder-theater-board", |_| Material {
        emissive: srgb(0xfff0c8).map(|c| c * 40.0),
        ..Material::plain(srgb(0xf0ead8), 0.5)
    });
    let casing = s.paint(0x5f9a80);
    for (a, z) in faces {
        let (g, l) = (wall(a, z), a.distance(z));
        s.b.bar(casing, &g, 0.0, l, 4.1, 6.75, -0.35, 0.0, 0);
        s.b.rect(board, &g, 0.25, l - 0.3, 4.35, 6.5, 0.02);
        if !s.far() {
            let bulb = s.m.glow(Glow::Bulb);
            for v in [4.2, 6.6] {
                s.b.tube(
                    bulb,
                    g.at(0.15, v, 0.03),
                    g.at(l - 0.2, v, 0.03),
                    0.03,
                    0.03,
                    4,
                    false,
                );
            }
            for (v, h, c, text) in [
                (5.85, 0.34, 0x9c2a22, "TONIGHT 8 PM"),
                (5.25, 0.42, 0x1f5a40, "LIVE FROM BOULDER"),
                (4.65, 0.34, 0x1f5a40, "DOORS OPEN AT 7"),
            ] {
                let ink = Text::new(Font::Poster, h, rgb(c));
                s.p.write(&mut s.b, &g, ink, [l / 2.0, v, 0.03], text);
            }
        }
        let to = [l / 2.0 - 0.1, 6.95, -0.1];
        neon::letters(
            s,
            &g,
            to,
            Font::Script,
            1.15,
            Some(Glow::Gold),
            0xffffff,
            "Boulder",
        );
    }
    let c = at(0.0, 3.35).extend(0.0);
    let n = s.sides(0.4);
    s.b.lathe(
        casing,
        c,
        &[
            (0.36, 3.2),
            (0.36, 7.3),
            (0.28, 7.3),
            (0.28, 7.9),
            (0.0, 7.9),
        ],
        n,
    );
    if s.near() {
        let red = s.m.glow(Glow::Orange);
        for i in 0..7 {
            let v = if i < 3 {
                4.0 + i as f32 * 0.14
            } else {
                7.0 + (i - 3) as f32 * 0.22
            };
            let r = if v > 7.3 { 0.31 } else { 0.39 };
            let loop_: Vec<Vec3> = (0..=16)
                .map(|k| {
                    let (y, x) = (k as f32 / 16.0 * TAU).sin_cos();
                    c + Vec3::new(x * r, y * r, v)
                })
                .collect();
            s.b.pipe(red, &loop_, 0.02, 4);
        }
        s.lamp(f.at(mid - 3.0, 3.0, 3.4), [1.0, 0.8, 0.45], 220.0, 14.0);
        s.lamp(f.at(mid + 3.0, 3.0, 3.4), [1.0, 0.8, 0.45], 220.0, 14.0);
        s.lamp(f.at(mid, 3.05, 1.6), [0.4, 0.35, 1.0], 500.0, 12.0);
    }
}

/// Red sandstone hall of 1892 with a tall corner tower.
pub fn castle(s: &mut Stage) {
    let p = Plan::new([-24.1, -16.1], -0.9);
    let stone = s.tint(Surface::Stone, 0x96503e);
    let silver = 0xb4b9be;
    let metal = s.paint(silver);
    let white = 0xd6d8d6;
    let walls = |s: &mut Stage, u: [f32; 2], v: [f32; 2], z: [f32; 2], rows: [&[Row]; 4]| {
        let c = p.corners(u, v);
        for (i, r) in rows.into_iter().enumerate() {
            pierced(s, [c[i], c[(i + 1) % 4]], z, stone, white, r);
        }
        c
    };
    // Main block of three stories: south, east, north, and west.
    let front = [
        row(0.4, 1.0, 1.1, 6, 2.3).shifted(-2.2),
        row(3.4, 2.4, 1.0, 6, 2.3).shifted(-2.2),
        row(7.8, 1.6, 1.9, 4, 3.4).shifted(-2.2).arched(),
        row(12.6, 3.6, 1.0, 8, 1.65).shifted(-2.2),
    ];
    let back = [
        row(3.4, 2.4, 1.0, 9, 2.6),
        row(8.0, 2.4, 1.0, 9, 2.6),
        row(13.0, 3.0, 1.0, 9, 2.6),
    ];
    let c = walls(
        s,
        [9.0, 34.0],
        [-1.2, 22.8],
        [-3.0, 18.1],
        [&front, &[], &back, &[]],
    );
    roofed(s, silver, &c, [18.1, 23.6], RoofShape::Hipped);
    // West wing and its round corner.
    let low = [
        row(0.4, 1.0, 1.3, 6, 3.6),
        row(3.6, 2.4, 1.3, 6, 3.6),
        row(8.2, 2.3, 1.2, 6, 3.6),
    ];
    let few = [row(3.6, 2.4, 1.3, 2, 3.2), row(8.2, 2.3, 1.2, 2, 3.2)];
    let c = walls(
        s,
        [0.0, 9.2],
        [-0.8, 23.2],
        [-3.0, 12.3],
        [&few, &[], &few, &low],
    );
    roofed(s, silver, &c, [12.3, 17.4], RoofShape::Hipped);
    turret(s, stone, p.at(2.3, -2.0), 2.3, [-3.0, 12.2]);
    cone(s, metal, p.at(2.3, -2.0), 2.7, [12.2, 16.8]);
    // Lesser tower.
    let face = [
        row(7.4, 2.4, 1.0, 3, 1.55),
        row(12.0, 4.4, 0.55, 5, 0.95),
        row(18.4, 1.4, 0.9, 3, 1.6),
    ];
    let c = walls(
        s,
        [9.2, 16.0],
        [-4.4, 2.4],
        [-3.0, 20.7],
        [&face, &face, &[], &face],
    );
    roofed(s, silver, &c, [20.7, 24.2], RoofShape::Pyramidal);
    porch_arch(s, stone, [c[0], c[1]], 0.0, 3.4, [0.6, 3.6]);
    for q in c {
        turret(s, stone, q, 0.62, [17.6, 22.9]);
    }
    // Great tower.
    let face = [
        row(9.0, 1.3, 1.5, 1, 1.0).arched(),
        row(12.8, 3.8, 0.55, 5, 0.98),
        row(17.8, 3.9, 0.55, 5, 0.98),
        row(22.8, 1.6, 0.6, 4, 1.15),
        row(25.8, 1.2, 1.35, 3, 1.7).arched(),
    ];
    let c = walls(
        s,
        [29.6, 37.4],
        [-4.3, 3.6],
        [-3.0, 29.2],
        [&face, &face, &face, &face],
    );
    let eave = p.corners([29.3, 37.7], [-4.6, 3.9]);
    if !s.far() {
        s.b.slab(s.paint(0x7c2f28), &polygon(&eave), 28.95, 29.25);
    }
    roofed(s, silver, &eave, [29.25, 38.4], RoofShape::Pyramidal);
    turret(s, stone, c[1], 1.35, [-3.0, 18.6]);
    turret(s, stone, c[1], 1.0, [18.6, 32.6]);
    for q in [c[0], c[2]] {
        turret(s, stone, q, 1.25, [-3.0, 17.4]);
        cone(s, stone, q, 1.35, [17.4, 20.6]);
    }
    turret(s, stone, c[3], 0.6, [27.0, 30.8]);
    // Round porch at the tower's foot, with its great arch to the south.
    let n = if s.far() { 4 } else { 12 };
    let mut ring = vec![p.at(30.4, -4.3), p.at(30.4, -5.9)];
    ring.extend((0..=n).map(|i| {
        let a = -FRAC_PI_2 + i as f32 / n as f32 * FRAC_PI_2;
        p.at(37.2 + 6.4 * a.cos(), 0.5 + 6.4 * a.sin())
    }));
    ring.extend([p.at(43.6, 4.0), p.at(37.4, 4.0)]);
    hull(s, stone, stone, &ring, -3.0, 7.9);
    porch_arch(s, stone, [ring[1], ring[2]], 0.0, 3.6, [0.6, 3.9]);
    if !s.far() {
        for i in 5..n {
            let k = 2 + i as usize;
            pierced_panel(s, [ring[k], ring[k + 1]], 3.2, 0.7, 1.7);
        }
        s.b.slab(stone, &polygon(&inset(&ring, -0.15)), 7.3, 7.6);
    }
    // East wing: round bay, gable, porch, and chimneys.
    let long = [
        row(3.6, 2.4, 1.1, 5, 2.1).shifted(7.6),
        row(8.4, 2.3, 1.1, 5, 2.1).shifted(7.6),
    ];
    let c = walls(
        s,
        [34.0, 47.0],
        [2.0, 33.0],
        [-3.0, 12.3],
        [&[], &long, &few, &[]],
    );
    roofed(s, silver, &c, [12.3, 17.2], RoofShape::Hipped);
    let bay = p.at(46.0, 5.0);
    turret(s, stone, bay, 2.9, [-3.0, 12.7]);
    cone(s, metal, bay, 3.3, [12.7, 18.4]);
    if !s.far() {
        for v in [3.4, 8.4] {
            for a in [-70.0f32, -30.0, 10.0] {
                let t = (a - 0.9).to_radians();
                let f = Frame::facing(
                    bay.extend(0.0) + (Vec2::from_angle(t) * 2.86).extend(0.0),
                    t,
                );
                let look = Window::new(Glass::Home, rgb(white), 1, 2);
                window(
                    &mut s.b,
                    s.p,
                    &f,
                    [-0.5, 0.5, v, v + 2.6],
                    0.08,
                    &look,
                    s.detail,
                );
            }
        }
    }
    let gable = Finish {
        surface: "Stone".into(),
        color: "96503e".into(),
        roof: Some("b4b9be".into()),
        ..Finish::default()
    };
    let g = p.corners([40.6, 47.4], [8.9, 14.5]);
    s.volume(&gable, &g, [0.0, 18.4], RoofShape::Gabled, 5.6);
    let rows = [
        row(12.6, 1.8, 0.9, 1, 1.0).arched(),
        row(8.6, 2.0, 1.2, 1, 1.0),
    ];
    if !s.far() {
        let f = wall(g[1], g[2]);
        let w = g[1].distance(g[2]);
        for r in rows {
            let look = Window::new(Glass::Home, rgb(white), 1, 2);
            let u = w / 2.0;
            let at = [u - r.w / 2.0, u + r.w / 2.0, r.sill, r.sill + r.h];
            window(&mut s.b, s.p, &f, at, 0.05, &look, s.detail);
        }
    }
    let c = walls(
        s,
        [47.0, 51.3],
        [6.6, 15.4],
        [-3.0, 7.9],
        [&[], &[], &[], &[]],
    );
    s.b.floor(stone, &polygon(&c), 7.9, true);
    porch_arch(s, stone, [c[1], c[2]], 1.6, 2.4, [0.6, 4.6]);
    porch_arch(s, stone, [c[1], c[2]], -2.2, 1.4, [2.6, 4.6]);
    porch_arch(s, stone, [c[0], c[1]], 0.0, 1.8, [2.2, 4.4]);
    for (u, v, top) in [
        ([36.4, 39.0], [15.2, 16.8], 23.0),
        ([9.2, 11.0], [8.2, 10.2], 23.6),
        ([45.9, 47.0], [7.7, 8.7], 19.6),
    ] {
        hull(s, stone, stone, &p.corners(u, v), 11.0, top);
    }
}

/// Dark arched opening with a deep stone ring.
fn porch_arch(
    s: &mut Stage,
    stone: Skin,
    [a, z]: [Vec2; 2],
    shift: f32,
    w: f32,
    [v0, spring]: [f32; 2],
) {
    if s.far() {
        return;
    }
    let f = wall(a, z);
    let u = a.distance(z) / 2.0 + shift;
    let n = if s.near() { 14 } else { 6 };
    arched_panel(&mut s.b, s.p.void.into(), &f, [u, v0], w, spring, 0.03, n);
    let r = [0.0, 0.2];
    archivolt(&mut s.b, stone, &f, [u, v0], w, spring, 0.5, r, n);
}

/// Window in the middle of a short facet.
fn pierced_panel(s: &mut Stage, [a, z]: [Vec2; 2], sill: f32, w: f32, h: f32) {
    let f = wall(a, z);
    let u = a.distance(z) / 2.0;
    let look = Window::new(Glass::Home, rgb(0xd6d8d6), 1, 2);
    let r = [u - w / 2.0, u + w / 2.0, sill, sill + h];
    window(&mut s.b, s.p, &f, r, 0.04, &look, s.detail);
}

/// Tan brick courthouse of 1908 with a cupola.
pub fn littleton_courthouse(s: &mut Stage) {
    let p = Plan::new([-13.18, -14.88], 0.0);
    let brick = s.tint(Surface::BrickTan, 0xac9a80);
    let trim = s.tint(Surface::Stucco, 0xb4a488);
    let rough = s.tint(Surface::Stone, 0x787668);
    let slate = 0x5d6371;
    let rust = s.paint(0xa0522f);
    let walls = p.corners([0.7, 25.5], [1.0, 29.3]);
    let eave = p.corners([-0.2, 26.4], [0.1, 30.2]);
    for i in 0..4 {
        let ends = [walls[i], walls[(i + 1) % 4]];
        let w = ends[0].distance(ends[1]);
        let k = w / 28.3;
        let mut rows = Vec::new();
        for side in [-1.0, 1.0] {
            rows.push(row(3.05, 2.5, 1.2, 3, 2.5 * k).shifted(side * 8.7 * k));
            rows.push(row(7.0, 2.3, 1.2, 3, 2.5 * k).shifted(side * 8.7 * k));
        }
        rows.push(row(7.6, 1.5, 1.1, 2, 1.8));
        let front = i == 3;
        if !front {
            rows.push(row(3.05, 2.5, 1.2, 2, 2.2));
        }
        let f = pierced(s, ends, [2.6, 11.7], brick, 0x4a4e4e, &rows);
        s.b.rect(rough, &f, -0.12, w + 0.12, -3.0, 2.6, 0.12);
        s.b.bar(trim, &f, 0.0, w, 10.6, 11.7, 0.0, 0.18, skip::BACK);
        if s.near() {
            let small = Window::new(Glass::Home, rgb(0x4a4e4e), 1, 1);
            for u in row(0.0, 0.0, 0.0, 6, 3.9 * k).centers(w) {
                if front && (u - w / 2.0).abs() < 3.0 {
                    continue;
                }
                window(
                    &mut s.b,
                    s.p,
                    &f,
                    [u - 0.55, u + 0.55, 0.9, 1.7],
                    0.14,
                    &small,
                    s.detail,
                );
            }
            // Brackets under the eaves at the pilasters.
            for u in [0.5, 1.3, w * 0.37, w * 0.63, w - 1.3, w - 0.5] {
                s.b.bar(
                    rust,
                    &f,
                    u - 0.18,
                    u + 0.18,
                    10.9,
                    11.6,
                    0.18,
                    0.75,
                    skip::BACK,
                );
            }
        }
        for u in [0.55, w * 0.37, w * 0.63, w - 0.55] {
            if !s.far() {
                s.b.bar(
                    trim,
                    &f,
                    u - 0.55,
                    u + 0.55,
                    2.6,
                    10.6,
                    0.0,
                    0.12,
                    skip::BACK,
                );
            }
        }
        // Gable with a curved top over each middle bay.
        let m = w / 2.0;
        s.b.bar(
            brick,
            &f,
            m - 2.6,
            m + 2.6,
            11.7,
            13.7,
            -3.6,
            0.05,
            skip::BOTTOM,
        );
        let n = if s.near() { 12 } else { 6 };
        let crown: Vec<[f32; 2]> = arch([m, 13.7], 1.0, n)
            .into_iter()
            .map(|[x, y]| [m + (x - m) * 1.9, 13.7 + (y - 13.7) * 1.1])
            .collect();
        for q in crown.windows(2) {
            let (a, b) = (q[1], q[0]);
            s.b.quad(
                brick,
                [
                    f.at(a[0], 13.7, 0.05),
                    f.at(b[0], 13.7, 0.05),
                    f.at(b[0], b[1], 0.05),
                    f.at(a[0], a[1], 0.05),
                ],
            );
            s.b.quad(
                trim,
                [
                    f.at(a[0], a[1], 0.05),
                    f.at(b[0], b[1], 0.05),
                    f.at(b[0], b[1], -3.6),
                    f.at(a[0], a[1], -3.6),
                ],
            );
        }
        if !s.far() {
            let vent = s.paint(0x5c5e5e);
            for u in [m - 0.9, m + 0.9] {
                s.b.rect(vent, &f, u - 0.6, u + 0.6, 12.0, 13.3, 0.07);
            }
        }
        if front {
            door(s, &f, m, trim, rough);
        }
    }
    s.b.slab(trim, &polygon(&eave), 11.7, 12.0);
    if !s.far() {
        s.b.band(rust, &inset(&eave, 0.35), 11.45, 11.7);
    }
    roofed(s, slate, &eave, [12.0, 17.2], RoofShape::Hipped);

    // Cupola: paired windows, bracketed eaves, and a four-sided dome.
    let c = p.at(13.1, 15.1);
    let square =
        |r: f32| -> [Vec2; 4] { [[-r, -r], [r, -r], [r, r], [-r, r]].map(|q| c + Vec2::from(q)) };
    let white = s.tint(Surface::SidingPainted, 0xe2ddcf);
    let body = square(2.35);
    s.b.slab(white, &polygon(&square(2.9)), 15.6, 18.1);
    for i in 0..4 {
        let ends = [body[i], body[(i + 1) % 4]];
        pierced(
            s,
            ends,
            [18.1, 21.3],
            white,
            0x3c4250,
            &[row(18.7, 1.9, 1.35, 2, 1.75)],
        );
    }
    s.b.slab(rust, &polygon(&square(2.7)), 21.1, 21.5);
    s.b.slab(white, &polygon(&square(3.05)), 21.5, 21.8);
    let tiles = s.tint(Surface::RoofShingle, slate);
    let steps = if s.far() { 2 } else { 7 };
    let rib = |i: u32| {
        let a = i as f32 / steps as f32 * FRAC_PI_2;
        (2.75 * a.cos().max(0.06).powf(0.8), 21.8 + 3.0 * a.sin())
    };
    for i in 0..steps {
        let ((r0, z0), (r1, z1)) = (rib(i), rib(i + 1));
        let (lo, hi) = (square(r0), square(r1));
        for k in 0..4 {
            let j = (k + 1) % 4;
            let q = [
                lo[k].extend(z0),
                lo[j].extend(z0),
                hi[j].extend(z1),
                hi[k].extend(z1),
            ];
            s.b.quad(tiles, q);
        }
    }
    let lead = s.paint(0x4c5464);
    let n = s.sides(0.4);
    s.b.lathe(
        lead,
        c.extend(24.7),
        &[(0.42, 0.0), (0.2, 0.5), (0.0, 1.9)],
        n,
    );
    if s.near() {
        for q in square(2.75) {
            s.b.lathe(
                white,
                q.extend(21.8),
                &[(0.22, 0.0), (0.22, 0.35), (0.0, 0.95)],
                6,
            );
        }
        s.lamp(c.extend(20.0), [1.0, 0.86, 0.64], 60.0, 8.0);
    }
}

/// Front door of the courthouse at the head of its stairs.
fn door(s: &mut Stage, f: &Frame, m: f32, trim: Skin, rough: Skin) {
    let look = Window::new(Glass::Shop, rgb(0x3d5a78), 2, 3);
    window(
        &mut s.b,
        s.p,
        f,
        [m - 0.95, m + 0.95, 2.6, 5.8],
        0.12,
        &look,
        s.detail,
    );
    if s.far() {
        return;
    }
    for k in [-1.0f32, 1.0] {
        let u = m + k * 1.4;
        s.b.bar(trim, f, u - 0.3, u + 0.3, 2.6, 6.0, 0.0, 0.45, skip::BACK);
        let u = m + k * 2.4;
        s.b.bar(
            rough,
            f,
            u - 0.35,
            u + 0.35,
            -0.5,
            2.9,
            0.0,
            3.6,
            skip::BACK,
        );
    }
    s.b.bar(trim, f, m - 2.1, m + 2.1, 6.0, 6.9, 0.0, 0.7, skip::BACK);
    let concrete = s.tint(Surface::ConcretePanel, 0xb8b2a4);
    let n = if s.near() { 14 } else { 4 };
    stairs(&mut s.b, concrete, f, [m - 2.05, m + 2.05], 2.6, 5.0, n);
}

/// Writes around a cylinder, centered on an angle in radians.
fn wrapped(s: &mut Stage, mut style: Text, c: Vec3, r: f32, middle: f32, max: f32, text: &str) {
    let mut widths: Vec<f32> = text
        .chars()
        .map(|c| {
            let c = c.to_string();
            if c == " " {
                style.height * 0.3
            } else {
                s.p.text_width(style.font, style.height, &c) * 1.06
            }
        })
        .collect();
    let k = (max / widths.iter().sum::<f32>()).min(1.0);
    style.height *= k;
    widths.iter_mut().for_each(|w| *w *= k);
    let mut along = -widths.iter().sum::<f32>() / 2.0;
    for (ch, w) in text.chars().zip(widths) {
        let a = middle + (along + w / 2.0) / r;
        let f = Frame::facing(c + Vec3::new(a.cos(), a.sin(), 0.0) * r, a);
        s.p.write(&mut s.b, &f, style, [0.0, 0.0, 0.03], &ch.to_string());
        along += w;
    }
}

/// Cream tank over the G Line, with the town's name around it.
pub fn olde_town_water_tower(s: &mut Stage) {
    let navy = s.paint(0x26284e);
    let cream = s.paint(0xe6d9b8);
    let r = 4.45;
    let (low, high) = (31.0, 41.4);
    let k = s.sides(r) * if s.near() { 2 } else { 1 };
    let bowl: Vec<(f32, f32)> = (0..=6)
        .map(|i| {
            let a = i as f32 / 6.0 * FRAC_PI_2;
            (r * a.sin(), low - 3.9 * a.cos())
        })
        .collect();
    s.b.lathe(navy, Vec3::ZERO, &bowl, k);
    s.b.lathe(cream, Vec3::ZERO, &[(r, low), (r, high)], k);
    s.b.lathe(
        navy,
        Vec3::ZERO,
        &[
            (r, high - 0.1),
            (r + 0.35, high - 0.1),
            (r + 0.35, high),
            (0.5, high + 2.5),
            (0.0, high + 2.7),
        ],
        k,
    );
    s.b.tube(
        navy,
        Vec3::Z * (high + 2.6),
        Vec3::Z * 45.7,
        0.08,
        0.04,
        5,
        false,
    );
    // Four box legs, struts, and rods.
    let leg = |i: u32, z: f32| {
        let t = z / low;
        let a = (i as f32 + 0.5) * FRAC_PI_2;
        (Vec2::from_angle(a) * (6.1 + (r - 0.1 - 6.1) * t)).extend(z)
    };
    for i in 0..4 {
        s.b.tube(navy, leg(i, -1.5), leg(i, low), 0.42, 0.42, 4, false);
        for (j, z) in [9.0, 18.0, 26.0].into_iter().enumerate() {
            s.b.tube(navy, leg(i, z), leg(i + 1, z), 0.16, 0.16, 4, false);
            if !s.far() {
                let under = [0.0, 9.0, 18.0][j];
                s.b.tube(navy, leg(i, under), leg(i + 1, z), 0.03, 0.03, 3, false);
                s.b.tube(navy, leg(i + 1, under), leg(i, z), 0.03, 0.03, 3, false);
            }
        }
    }
    s.b.tube(
        navy,
        Vec3::ZERO,
        Vec3::Z * (low - 3.6),
        0.6,
        0.6,
        s.sides(0.6),
        false,
    );
    // Balcony at the foot of the tank.
    s.b.lathe(
        navy,
        Vec3::ZERO,
        &[
            (r, low - 0.1),
            (r + 0.95, low - 0.1),
            (r + 0.95, low + 0.1),
            (r, low + 0.1),
        ],
        k,
    );
    if s.far() {
        return;
    }
    let hoop = |s: &mut Stage, r: f32, z: f32, t: f32| {
        let path: Vec<Vec3> = (0..=k)
            .map(|i| Vec2::from_angle(i as f32 / k as f32 * TAU).extend(0.0) * r + Vec3::Z * z)
            .collect();
        s.b.pipe(navy, &path, t, 4);
    };
    hoop(s, r + 0.92, low + 1.1, 0.04);
    let n = if s.near() { 56 } else { 20 };
    for i in 0..n {
        let at = |j: f32, z: f32| {
            Vec2::from_angle(j / n as f32 * TAU).extend(0.0) * (r + 0.92) + Vec3::Z * z
        };
        let i = i as f32;
        s.b.tube(
            navy,
            at(i, low + 0.1),
            at(i + 1.0, low + 1.1),
            0.02,
            0.02,
            3,
            false,
        );
        s.b.tube(
            navy,
            at(i + 1.0, low + 0.1),
            at(i, low + 1.1),
            0.02,
            0.02,
            3,
            false,
        );
    }
    // Ladder up one leg and the tank.
    if s.near() {
        let a = Vec2::from_angle(0.5 * FRAC_PI_2);
        for (p, q) in [
            (leg(0, 3.0), leg(0, low)),
            ((a * r).extend(low), (a * r).extend(high)),
        ] {
            let out = a.extend(0.0) * 0.5;
            let side = a.perp().extend(0.0) * 0.22;
            for e in [-1.0, 1.0] {
                s.b.tube(
                    navy,
                    p + out + side * e,
                    q + out + side * e,
                    0.025,
                    0.025,
                    4,
                    false,
                );
            }
        }
    }
    // Name in a darker diamond, four times around.
    let tan = s.paint(0xc4ad84);
    for q in 0..4 {
        let a = q as f32 * FRAC_PI_2 + 0.35;
        let m = if s.near() { 10 } else { 4 };
        for i in 0..m {
            let x = |i: u32| -2.7 + 5.4 * i as f32 / m as f32;
            let (x0, x1) = (x(i), x(i + 1));
            let tall = |x: f32| 3.4 * (1.0 - x.abs() / 2.7);
            let on = |x: f32, dz: f32| {
                Vec2::from_angle(a + x / r).extend(0.0) * (r + 0.012) + Vec3::Z * (36.9 + dz)
            };
            s.b.quad(
                tan,
                [
                    on(x0, -tall(x0)),
                    on(x1, -tall(x1)),
                    on(x1, tall(x1)),
                    on(x0, tall(x0)),
                ],
            );
        }
        let ink = |h| Text::new(Font::Poster, h, rgb(0x1c1b28));
        wrapped(s, ink(1.5), Vec3::Z * 37.4, r, a, 5.4, "Olde Town");
        wrapped(s, ink(2.1), Vec3::Z * 35.1, r, a, 5.7, "ARVADA");
    }
}

/// White frame mill of 1925 with a gambrel roof and a low feed store.
pub fn arvada_flour_mill(s: &mut Stage) {
    let p = Plan::new([-11.23, -9.41], 22.4);
    let white = s.tint(Surface::BrickPainted, 0xe4e4e0);
    let trim = s.paint(0xe8e8e2);
    let tin = s.tint(Surface::MetalCorrugated, 0x9aa19f);
    let (u0, u1, v0, v1) = (8.6, 24.7, -2.3, 6.8);
    let (eave, knee, ridge) = (6.1, 8.7, 9.9);
    let mid = (v0 + v1) / 2.0;
    let c = p.corners([u0, u1], [v0, v1]);
    let sash = 0xe8e8e2;
    let two = [row(1.4, 1.7, 0.75, 4, 3.4), row(4.0, 1.7, 0.75, 4, 3.4)];
    pierced(s, [c[0], c[1]], [-1.0, eave], white, sash, &two);
    let track = [row(1.4, 1.7, 0.75, 3, 5.6), row(4.0, 1.7, 0.75, 3, 4.6)];
    pierced(s, [c[2], c[3]], [-1.0, eave], white, sash, &track);
    // Gable ends.
    let half = (v1 - v0) / 2.0;
    for (a, z) in [(c[1], c[2]), (c[3], c[0])] {
        let rows = [row(4.1, 1.8, 0.9, 2, 5.2)];
        let f = pierced(s, [a, z], [-1.0, eave], white, sash, &rows);
        let w = 2.0 * half;
        let k = half * 0.52;
        s.b.quad(
            white,
            [
                f.at(0.0, eave, 0.0),
                f.at(w, eave, 0.0),
                f.at(half + k, knee, 0.0),
                f.at(half - k, knee, 0.0),
            ],
        );
        s.b.tri(
            white,
            [
                f.at(half - k, knee, 0.0),
                f.at(half + k, knee, 0.0),
                f.at(half, ridge, 0.0),
            ],
        );
        if !s.far() {
            let look = Window::new(Glass::Home, rgb(sash), 1, 2);
            window(
                &mut s.b,
                s.p,
                &f,
                [half - 0.42, half + 0.42, 7.1, 8.8],
                0.05,
                &look,
                s.detail,
            );
        }
    }
    let over = 0.35;
    let line = |v: f32, z: f32| [p.at(u0 - over, v).extend(z), p.at(u1 + over, v).extend(z)];
    let k = half * 0.52;
    let path = [
        (v0 - 0.4, eave - 0.45),
        (mid - k, knee + 0.05),
        (mid, ridge + 0.05),
        (mid + k, knee + 0.05),
        (v1 + 0.4, eave - 0.45),
    ];
    for q in path.windows(2) {
        let ([a, b], [d, e]) = (line(q[0].0, q[0].1), line(q[1].0, q[1].1));
        s.b.quad(tin, [a, b, e, d]);
        s.b.quad(trim, [d, e, b, a]);
    }

    // Feed store, with its porch along the track.
    let (l0, l1, w0, w1) = (-2.0, u0, -1.7, 5.0);
    let (low, top) = (3.05, 4.85);
    let c = p.corners([l0, l1], [w0, w1]);
    let south = pierced(
        s,
        [c[0], c[1]],
        [-1.0, low],
        white,
        sash,
        &[row(1.9, 1.0, 0.7, 2, 4.4)],
    );
    let north = pierced(s, [c[2], c[3]], [-1.0, low], white, sash, &[]);
    let west = pierced(s, [c[3], c[0]], [-1.0, low], white, sash, &[]);
    let w = w1 - w0;
    s.b.tri(
        white,
        [
            west.at(0.0, low, 0.0),
            west.at(w, low, 0.0),
            west.at(w / 2.0, top, 0.0),
        ],
    );
    let slope = (top - low) / (w / 2.0);
    let peak = (w0 + w1) / 2.0;
    let edge = |v: f32, z: f32| [p.at(l0 - 0.4, v).extend(z), p.at(l1, v).extend(z)];
    let far = 7.4;
    for (va, za, vb, zb) in [
        (w0 - 0.5, low - 0.5 * slope, peak, top),
        (peak, top, far, top - (far - peak) * slope * 0.83),
    ] {
        let ([a, b], [d, e]) = (edge(va, za + 0.06), edge(vb, zb + 0.06));
        s.b.quad(tin, [a, b, e, d]);
        s.b.quad(trim, [d, e, b, a]);
    }
    if s.far() {
        return;
    }
    s.b.bar(
        trim,
        &west,
        w / 2.0 - 0.75,
        w / 2.0 + 0.75,
        0.0,
        2.4,
        0.0,
        0.05,
        skip::BACK,
    );
    let deck = s.tint(Surface::ConcretePanel, 0xa8a49a);
    s.b.slab(
        deck,
        &polygon(&p.corners([l0, l1], [w1, far - 0.1])),
        -1.0,
        0.35,
    );
    let n = 5;
    for i in 0..n {
        let u = l0 + 0.2 + (l1 - l0 - 0.4) * i as f32 / (n - 1) as f32;
        let q = p.at(u, far - 0.35).extend(0.35);
        s.b.tube(trim, q, q + Vec3::Z * 2.4, 0.07, 0.07, 4, false);
    }
    rail(
        s,
        trim,
        &[
            p.at(l0, far - 0.3).extend(0.35),
            p.at(l1, far - 0.3).extend(0.35),
        ],
    );
    let ink = |h| Text::new(Font::Sans, h, rgb(0x2a2422));
    let put = |s: &mut Stage, f: &Frame, h: f32, at: [f32; 2], max: f32, text: &str| {
        s.p.write_within(&mut s.b, f, ink(h), [at[0], at[1], 0.02], max, text);
    };
    let c = w / 2.0;
    put(s, &west, 0.5, [c, 3.62], 2.6, "ARVADA");
    put(s, &west, 0.55, [c, 2.82], 5.4, "FLOUR MILLS");
    for (u, a) in [(c - 2.1, "POULTRY"), (c + 2.1, "DAIRY")] {
        put(s, &west, 0.32, [u, 2.25], 1.9, a);
        put(s, &west, 0.38, [u, 1.75], 1.5, "FEED");
    }
    put(s, &south, 1.0, [5.0, 1.5], 8.6, "ARVA-PRIDE");
    put(s, &south, 0.95, [5.4, 0.3], 5.6, "FLOUR");
    put(s, &north, 1.0, [7.4, 1.8], 4.6, "GRAIN");
    put(s, &north, 1.0, [7.4, 0.6], 4.6, "& FEED");
    put(s, &north, 0.6, [2.4, 2.1], 3.2, "WHOLE");
    put(s, &north, 0.6, [2.4, 1.3], 3.2, "WHEAT");
}

/// Weathering steel arch that carries the W Line over US 6.
pub fn us6_arch(s: &mut Stage) {
    let rust = s.tint(Surface::MetalRusty, 0x6c3a24);
    let plan = Plan::new([0.0, 0.0], 73.25);
    let half = 43.6f32;
    let height = |u: f32| 18.0 * (1.0 - (u / half).powi(2));
    let out = |z: f32| 2.05 + (18.0 - z) * 0.21;
    let at = |u: f32, side: f32, z: f32| plan.at(u, side * out(z)).extend(z);
    // Box ribs, 0.9 m wide and 1.25 m deep.
    let n = if s.far() {
        10
    } else if s.near() {
        36
    } else {
        18
    };
    for side in [-1.0f32, 1.0] {
        let ring = |u: f32| {
            let c = at(u, side, height(u));
            let t = (at(u + 0.1, side, height(u + 0.1)) - at(u - 0.1, side, height(u - 0.1)))
                .normalize();
            let across = t.cross(Vec3::Z).normalize() * 0.45;
            let up = across.cross(t).normalize() * 0.62;
            [
                c - across - up,
                c + across - up,
                c + across + up,
                c - across + up,
            ]
        };
        for i in 0..n {
            let u = |i: u32| -half + 2.0 * half * i as f32 / n as f32;
            let (a, z) = (ring(u(i)), ring(u(i + 1)));
            for k in 0..4 {
                let j = (k + 1) % 4;
                s.b.quad(rust, [a[k], a[j], z[j], z[k]]);
            }
        }
        // Tie girder below the rib's foot.
        let f = wall(
            plan.at(-half - 1.0, side * 5.85),
            plan.at(half + 1.0, side * 5.85),
        );
        s.b.bar(rust, &f, 0.0, 2.0 * half + 2.0, -1.9, 0.75, -0.3, 0.3, 0);
    }
    for u in [0.0, -14.5, 14.5, -30.5, 30.5] {
        let z = height(u);
        let (a, b) = (at(u, -1.0, z), at(u, 1.0, z));
        let f = Frame::wall(a, b);
        s.b.bar(rust, &f, 0.0, a.distance(b), -0.5, 0.5, -0.45, 0.45, 0);
    }
    if s.far() {
        return;
    }
    // Hangers cross each other between rib and tie.
    let cable = s.paint(0x9a9c98);
    let count = 12;
    for side in [-1.0f32, 1.0] {
        for i in 0..count {
            let low = -half + 2.0 * half * (i as f32 + 0.5) / count as f32;
            for lean in [-5.5f32, 5.5] {
                let high = low + lean;
                if high.abs() > half - 6.0 {
                    continue;
                }
                let foot = plan.at(low, side * 5.6).extend(0.75);
                s.b.tube(
                    cable,
                    foot,
                    at(high, side, height(high) - 0.6),
                    0.04,
                    0.04,
                    4,
                    false,
                );
            }
        }
    }
    // Bearings and piers at both banks.
    let concrete = s.tint(Surface::ConcretePanel, 0xaaa394);
    for u in [-half, half] {
        let q = plan.corners([u - 1.2, u + 1.2], [-6.6, 6.6]);
        s.b.slab(concrete, &polygon(&q), -9.5, -2.0);
    }
}

/// City hall: a curved front of glass and precast piers between two blocks.
pub fn aurora_municipal_center(s: &mut Stage) {
    let tan = s.tint(Surface::ConcretePanel, 0xcdb898);
    let warm = [4.0, 1.6, 0.6].map(|nits| lamplit(s, Surface::ConcretePanel, 0xcdb898, nits));
    let dark = 0x4a5254;
    let roof = s.tint(Surface::RoofMembrane, 0xb0aca2);
    // Blocks at both ends.
    let end = Finish {
        pattern: Pattern::Grid,
        color: "cdb898".into(),
        frame: "3a4246".into(),
        bay: 3.0,
        story: 4.7,
        window: [1.9, 2.3],
        roof: Some("b0aca2".into()),
        ..Finish::default()
    };
    for k in [-1.0f32, 1.0] {
        let (y0, y1) = if k < 0.0 {
            (-58.0, -30.6)
        } else {
            (30.6, 58.0)
        };
        let ring = [[-29.2, y0], [29.2, y0], [29.2, y1], [-29.2, y1]].map(Vec2::from);
        s.volume(&end, &ring, [7.6, 27.3], RoofShape::Flat, 0.0);
        s.b.slab(warm[1], &polygon(&inset(&ring, -0.8)), 26.7, 27.4);
        s.b.slab(tan, &polygon(&inset(&ring, -0.3)), 7.0, 7.7);
        for i in 0..4 {
            let ends = [ring[i], ring[(i + 1) % 4]];
            let w = ends[0].distance(ends[1]);
            let n = (w / 6.0).round() as u32;
            let f = pierced(
                s,
                ends,
                [-3.0, 7.0],
                tan,
                0x3a4246,
                &[row(0.9, 4.6, 4.2, n, w / n as f32)],
            );
            if s.far() {
                continue;
            }
            for j in 0..=n {
                let u = (w * j as f32 / n as f32).clamp(0.5, w - 0.5);
                uplit(s, &f, [u - 0.5, u + 0.5], [7.7, 26.7], [0.0, 0.3], warm);
            }
        }
    }
    // Two arcs: the hollow front toward the lawn, and the round back.
    let arc = |c: f32, r: f32, i: f32, n: f32| {
        let a = (30.8 / r).asin();
        Vec2::new(c, 0.4) + Vec2::from_angle(-a + 2.0 * a * i / n) * r
    };
    let front = |i: f32| arc(-86.2, 71.8, i, 28.0);
    let back = |i: f32| arc(-84.85, 109.8, i, 28.0);
    // Shares of the arc: four bays, the wide middle one, and four more.
    let stops = [0.0, 3.0, 6.0, 9.0, 12.0, 16.0, 19.0, 22.0, 25.0, 28.0];
    for (hollow, line) in [(true, &front as &dyn Fn(f32) -> Vec2), (false, &back)] {
        for q in stops.windows(2) {
            // Facing out: the front runs from north to south.
            let (a, z) = if hollow {
                (line(q[1]), line(q[0]))
            } else {
                (line(q[0]), line(q[1]))
            };
            curtain_bay(s, a, z, tan, warm, hollow && q[1] - q[0] > 3.5);
        }
        if hollow && !s.far() {
            let ink = |h| Text::new(Font::Sans, h, rgb(0x5c5040));
            // Letters follow the curve in three words.
            for (from, to, word) in [
                (25.0, 20.0, "AURORA"),
                (18.5, 9.5, "MUNICIPAL"),
                (8.0, 3.0, "CENTER"),
            ] {
                let (a, z) = (front(from), front(to));
                let g = wall(a, z).moved(a.distance(z) / 2.0, 28.0, 0.75);
                let step = a.distance(z) / word.len() as f32;
                for (i, c) in word.chars().enumerate() {
                    let u = (i as f32 + 0.5) * step - a.distance(z) / 2.0;
                    s.p.write(&mut s.b, &g, ink(1.3), [u, 0.0, 0.0], &c.to_string());
                }
            }
        }
    }
    // Metal roof slopes up from both eaves to a flat well.
    let slate = s.paint(dark);
    let n = if s.far() { 4 } else { 14 };
    for (line, inward) in [(&front as &dyn Fn(f32) -> Vec2, 1.0), (&back, -1.0)] {
        for i in 0..n {
            let t = |i: u32| 28.0 * i as f32 / n as f32;
            let (a, b) = (line(t(i)), line(t(i + 1)));
            let x = Vec2::new(5.8 * inward, 0.0);
            let e = Vec2::new(-0.9 * inward, 0.0);
            let q = [
                (a + e).extend(30.2),
                (b + e).extend(30.2),
                (b + x).extend(34.6),
                (a + x).extend(34.6),
            ];
            let w = [
                (a + x).extend(34.6),
                (b + x).extend(34.6),
                (b + x).extend(31.0),
                (a + x).extend(31.0),
            ];
            let turn = |q: [Vec3; 4]| {
                if inward > 0.0 {
                    [q[1], q[0], q[3], q[2]]
                } else {
                    q
                }
            };
            s.b.quad(slate, turn(q));
            s.b.quad(slate, turn(w));
        }
    }
    let mut well: Vec<Vec2> = (0..=n).map(|i| back(28.0 * i as f32 / n as f32)).collect();
    well.extend((0..=n).rev().map(|i| front(28.0 * i as f32 / n as f32)));
    s.b.floor(roof, &polygon(&well), 31.0, true);
    let gray = s.tint(Surface::MetalPanel, 0x9c9c98);
    s.b.cuboid(
        gray,
        Vec3::new(-2.0, -17.0, 31.0),
        Vec3::new(12.0, 17.0, 32.3),
    );
    flag_on(s, 0xd0d2d2, Vec3::new(0.6, -2.0, 31.0), 13.0, US.0, US.1);
}

/// Pier in the light of a lamp at its foot, dimmer toward the top.
fn uplit(s: &mut Stage, f: &Frame, u: [f32; 2], [v0, v1]: [f32; 2], d: [f32; 2], skins: [Skin; 3]) {
    let at = |t: f32| v0 + (v1 - v0) * t;
    for (skin, from, to) in [
        (skins[0], 0.0, 0.2),
        (skins[1], 0.2, 0.55),
        (skins[2], 0.55, 1.0),
    ] {
        s.b.bar(
            skin,
            f,
            u[0],
            u[1],
            at(from),
            at(to),
            d[0],
            d[1],
            skip::BACK | skip::CAPS,
        );
    }
}

fn curtain_bay(s: &mut Stage, a: Vec2, z: Vec2, tan: Skin, warm: [Skin; 3], doors: bool) {
    let (f, w) = (wall(a, z), a.distance(z));
    let pier = 0.8;
    let (l, r) = (pier, w - pier);
    // Glass in four lit bands with blue spandrels.
    let look = |n| Window::new(Glass::Office, rgb(0x39424a), n, 1);
    let blue = s.p.glass(Glass::Blue);
    s.b.rect(blue, &f, l, r, 7.6, 26.0, -0.35);
    for k in 0..4 {
        let v = 9.0 + k as f32 * 4.5;
        window(
            &mut s.b,
            s.p,
            &f,
            [l, r, v, v + 2.5],
            -0.3,
            &look(4),
            s.detail,
        );
    }
    let sill = if doors { 0.1 } else { 1.0 };
    let shop = Window::new(Glass::Shop, rgb(0x4a4038), 4, 2);
    window(&mut s.b, s.p, &f, [l, r, sill, 6.6], -0.3, &shop, s.detail);
    s.b.bar(tan, &f, 0.0, w, 6.6, 7.6, -0.5, 0.5, skip::BACK);
    s.b.bar(warm[2], &f, 0.0, w, 26.0, 30.2, -0.5, 0.7, skip::BACK);
    s.b.bar(warm[1], &f, 0.0, w, 29.6, 30.2, 0.7, 1.3, skip::BACK);
    if sill > 0.5 {
        s.b.rect(tan, &f, l, r, -3.0, sill, -0.3);
    }
    for (u0, u1) in [(0.0, pier), (w - pier, w)] {
        uplit(s, &f, [u0, u1], [7.6, 26.0], [-0.5, 0.45], warm);
        s.b.bar(
            tan,
            &f,
            u0,
            u1,
            -3.0,
            6.6,
            -0.5,
            0.45,
            skip::BACK | skip::CAPS,
        );
    }
}

/// Arched hangar of 1938, now the air museum, with a B-52 at its door.
pub fn lowry_hangar(s: &mut Stage) {
    let p = Plan::new([-81.6, -13.2], -53.5);
    let sheet = s.tint(Surface::MetalPanel, 0xcfc3a4);
    let brick = s.tint(Surface::BrickTan, 0xb68c60);
    let gray = s.tint(Surface::MetalCorrugated, 0x9aa0a2);
    // Vault along `v`.
    let (mid, half, rise) = (39.0, 47.5, 15.2);
    let (v0, v1, spring) = (44.5, 137.0, 12.5);
    let r = (half * half + rise * rise) / (2.0 * rise);
    let n = if s.far() { 8 } else { 24 };
    let arcs: Vec<(f32, f32)> = (0..=n)
        .map(|i| {
            let x = -half + 2.0 * half * i as f32 / n as f32;
            (mid + x, spring + (r * r - x * x).sqrt() - (r - rise))
        })
        .collect();
    let at = |u: f32, v: f32, z: f32| p.at(u, v).extend(z);
    for q in arcs.windows(2) {
        let ((a, za), (b, zb)) = (q[0], q[1]);
        s.b.quad(
            gray,
            [at(a, v0, za), at(b, v0, zb), at(b, v1, zb), at(a, v1, za)],
        );
        s.b.quad(
            sheet,
            [
                at(a, v0, spring),
                at(b, v0, spring),
                at(b, v0, zb),
                at(a, v0, za),
            ],
        );
        s.b.quad(
            sheet,
            [
                at(b, v1, spring),
                at(a, v1, spring),
                at(a, v1, za),
                at(b, v1, zb),
            ],
        );
    }
    s.b.band(
        sheet,
        &p.corners([mid - half, mid + half], [v0, v1]),
        -2.0,
        spring,
    );
    let red = s.tint(Surface::RoofShingle, 0x7c3a2c);
    for (u, side) in [
        (
            [-15.5, -8.5],
            [&[][..], &[], &[], &[row(1.0, 2.0, 3.0, 13, 6.6)]],
        ),
        (
            [86.5, 92.6],
            [&[], &[row(1.0, 2.0, 3.0, 13, 6.6)], &[], &[]],
        ),
    ] {
        let c = p.corners(u, [v0, v1 - 2.0]);
        for (i, rows) in side.into_iter().enumerate() {
            pierced(
                s,
                [c[i], c[(i + 1) % 4]],
                [-2.0, 4.6],
                brick,
                0xe0ddd2,
                rows,
            );
        }
        // Lean-to roof against the hangar.
        let (outer, inner) = if u[0] < 0.0 {
            (u[0] - 0.4, u[1])
        } else {
            (u[1] + 0.4, u[0])
        };
        let q = [
            at(outer, v0, 4.5),
            at(outer, v1 - 2.0, 4.5),
            at(inner, v1 - 2.0, 6.0),
            at(inner, v0, 6.0),
        ];
        s.b.quad(
            red,
            if u[0] < 0.0 {
                [q[1], q[0], q[3], q[2]]
            } else {
                q
            },
        );
    }
    // Later halls on the south side.
    let c = p.corners([-1.5, 78.0], [8.0, v0]);
    s.b.band(sheet, &c, -2.0, 12.6);
    for (a, b) in [(-1.5, mid), (mid, 78.0)] {
        let z = |u: f32| if u == mid { 15.4 } else { 12.6 };
        s.b.quad(
            gray,
            [
                at(a, 8.0, z(a)),
                at(b, 8.0, z(b)),
                at(b, v0, z(b)),
                at(a, v0, z(a)),
            ],
        );
    }
    s.b.tri(
        sheet,
        [at(-1.5, 8.0, 12.6), at(78.0, 8.0, 12.6), at(mid, 8.0, 15.4)],
    );
    hull(
        s,
        brick,
        gray,
        &p.corners([-1.0, 78.0], [-1.0, 8.0]),
        -2.0,
        8.6,
    );
    hull(
        s,
        brick,
        gray,
        &p.corners([78.0, 84.5], [24.0, v0]),
        -2.0,
        4.8,
    );
    // Entrance under the control tower.
    let white = s.tint(Surface::SidingPainted, 0xe9e8e2);
    let c = p.at(89.0, 39.0);
    let ring = |r: f32| stage::circle(c, r, 8, PI / 8.0);
    s.b.band(white, &ring(3.1), -2.0, 11.2);
    let (low, high) = (ring(3.1), ring(4.2));
    let glass = s.p.glass(Glass::Dark);
    for i in 0..8 {
        let j = (i + 1) % 8;
        s.b.quad(
            glass,
            [
                low[i].extend(11.2),
                low[j].extend(11.2),
                high[j].extend(14.0),
                high[i].extend(14.0),
            ],
        );
    }
    s.b.slab(s.paint(0x6c7072), &polygon(&ring(4.7)), 14.0, 14.7);
    if !s.far() {
        for (i, q) in ring(3.12).windows(2).enumerate() {
            if i % 2 == 0 {
                continue;
            }
            for v in [0.6, 5.0] {
                pierced_panel(s, [q[0], q[1]], v, 1.7, 2.4);
            }
        }
    }
    bomber(s);
}

/// Sections of the bomber's body: meters behind the nose, lowest and highest
/// points, and half of the width.
const BODY: [[f32; 4]; 14] = [
    [0.0, 7.95, 8.15, 0.08],
    [0.25, 7.6, 8.55, 0.5],
    [0.9, 7.15, 8.95, 0.9],
    [1.7, 6.8, 9.25, 1.2],
    [2.5, 6.55, 9.5, 1.38],
    [3.5, 6.35, 10.12, 1.47],
    [4.6, 6.2, 10.25, 1.52],
    [7.0, 6.08, 10.2, 1.55],
    [13.0, 6.05, 10.1, 1.55],
    [30.0, 6.05, 9.95, 1.55],
    [37.0, 6.6, 9.8, 1.3],
    [42.0, 7.2, 9.6, 0.95],
    [46.5, 7.8, 9.35, 0.5],
    [47.6, 8.3, 8.8, 0.15],
];

/// Point on the bomber's skin: meters behind the nose, and the angle from the
/// top toward the east.
fn on_body(back: f32, angle: f32) -> Vec3 {
    let i = BODY
        .partition_point(|s| s[0] <= back)
        .clamp(1, BODY.len() - 1);
    let [a, b] = [BODY[i - 1], BODY[i]];
    let t = ((back - a[0]) / (b[0] - a[0])).clamp(0.0, 1.0);
    let [low, high, half] = [1, 2, 3].map(|k| a[k] + (b[k] - a[k]) * t);
    // Sides are flatter than an ellipse's.
    let flat = |v: f32| v.signum() * v.abs().powf(0.8);
    let (sin, cos) = angle.sin_cos();
    Vec3::new(
        half * flat(sin),
        back,
        (low + high) / 2.0 + (high - low) / 2.0 * flat(cos),
    )
}

/// The bomber's body, with the plan position of the nose at `o`.
fn fuselage(s: &mut Stage, o: Vec3) {
    let silver = s.paint(0xb9bdc0);
    let gray = s.paint(0xcdd0cc);
    let belly = s.paint(0xe8e8e4);
    let radome = s.paint(0x3a3c3e);
    let k = if s.far() { 10 } else { 24 };
    let turn = TAU / k as f32;
    let normal = |back: f32, a: f32| {
        let along = on_body(back + 0.2, a) - on_body(back - 0.2, a);
        let around = on_body(back, a + 0.05) - on_body(back, a - 0.05);
        around.cross(along).normalize_or(Vec3::NEG_Y)
    };
    for (j, w) in BODY.windows(2).enumerate() {
        for i in 0..k {
            let [a, b] = [i as f32, (i + 1) as f32].map(|i| i * turn);
            // Degrees from the top, on either side.
            let down = (180.0 - ((a + b) / 2.0).to_degrees()).abs();
            let down = 180.0 - down;
            let skin = match (j, down) {
                (0..3, ..100.0) => radome,
                (_, ..115.0) if j < 8 => silver,
                (_, ..115.0) => gray,
                _ => belly,
            };
            let corners = [(w[0][0], a), (w[0][0], b), (w[1][0], b), (w[1][0], a)];
            let v = corners.map(|(back, a)| {
                let n = normal(back, a);
                let t = n.any_orthonormal_vector().extend(1.0);
                s.b.vertex(o + on_body(back, a), n, t, Vec2::ZERO, skin.color)
            });
            s.b.indices(skin.mat, &[v[0], v[1], v[2], v[0], v[2], v[3]]);
        }
    }
    if s.far() {
        return;
    }
    // Patches laid on the skin, from corners as (back, degrees from the top):
    // front top, front bottom, rear bottom, and rear top.
    let mut patch = |skin: Skin, q: [[f32; 2]; 4], lift: f32| {
        for side in [1.0f32, -1.0] {
            const N: usize = 4;
            let at = |u: f32, v: f32| {
                let mix = |k: usize| {
                    let front = q[0][k] + (q[1][k] - q[0][k]) * v;
                    let rear = q[3][k] + (q[2][k] - q[3][k]) * v;
                    front + (rear - front) * u
                };
                let (back, a) = (mix(0), side * mix(1).to_radians());
                o + on_body(back, a) + normal(back, a) * lift
            };
            for i in 0..N * N {
                let [u, v] = [i % N, i / N].map(|c| c as f32 / N as f32);
                let e = 1.0 / N as f32;
                let mut c = [at(u, v), at(u, v + e), at(u + e, v + e), at(u + e, v)];
                if side < 0.0 {
                    c.reverse();
                }
                s.b.quad(skin, c);
            }
        }
    };
    let glass = Skin::from(s.p.glass(Glass::Dark));
    for q in [
        // Windshield, the pilots' side windows, and three smaller ones.
        [[2.62, 3.0], [2.62, 33.0], [3.4, 26.0], [3.4, 3.0]],
        [[2.72, 38.0], [2.85, 66.0], [3.75, 63.0], [3.55, 32.0]],
        [[3.8, 40.0], [3.95, 64.0], [4.5, 64.0], [4.2, 40.0]],
        [[4.35, 41.0], [4.65, 65.0], [5.1, 65.0], [4.75, 41.0]],
        [[4.9, 43.0], [5.25, 66.0], [5.6, 62.0], [5.3, 45.0]],
    ] {
        patch(glass, q, 0.02);
    }
    let [blue, yellow] = [0x1f7fc4, 0xe0b52c].map(|c| s.paint(c));
    let mut patch = |skin: Skin, q: [[f32; 2]; 4], lift: f32| {
        for side in [1.0f32, -1.0] {
            let mut c = q.map(|[back, d]| {
                let a = side * d.to_radians();
                o + on_body(back, a) + normal(back, a) * lift
            });
            if side < 0.0 {
                c.reverse();
            }
            s.b.quad(skin, c);
        }
    };
    // Sash and shield of the Strategic Air Command.
    for i in 0..5 {
        let [a, b] = [i, i + 1].map(|i| i as f32 / 5.0);
        let edge = |t: f32| [1.75 + 2.4 * t, 48.0 + 66.0 * t];
        let [[x0, d0], [x1, d1]] = [edge(a), edge(b)];
        patch(
            blue,
            [[x0, d0], [x1, d1], [x1 + 0.75, d1], [x0 + 0.75, d0]],
            0.03,
        );
    }
    for (skin, r, lift) in [(yellow, 1.0, 0.05), (blue, 0.86, 0.07)] {
        let q = [[-0.5, -13.0], [-0.42, 8.0], [0.42, 8.0], [0.5, -13.0]];
        patch(skin, q.map(|[x, d]| [3.5 + x * r, 86.0 + d * r]), lift);
        let q = [[-0.42, 8.0], [0.0, 17.0], [0.0, 17.0], [0.42, 8.0]];
        patch(skin, q.map(|[x, d]| [3.5 + x * r, 86.0 + d * r]), lift);
    }
}

/// The museum's B-52B, nose to the south on concrete plinths.
fn bomber(s: &mut Stage) {
    let silver = s.paint(0xc3c6c8);
    let belly = s.paint(0xe8e8e4);
    let dark = s.paint(0x3a3c3e);
    // Meters behind the nose along the body, east of center, and up.
    let o = Vec2::new(-0.2, -124.5);
    let at = |back: f32, x: f32, z: f32| (o + Vec2::new(x, back)).extend(z);
    let k = if s.far() { 6 } else { 14 };
    fuselage(s, o.extend(0.0));
    let blade = |s: &mut Stage, root: [Vec3; 2], tip: [Vec3; 2], t: f32| {
        let up = Vec3::Z * t;
        s.b.quad(silver, [root[0] + up, tip[0], tip[1], root[1] + up]);
        s.b.quad(belly, [root[1] - up, tip[1], tip[0], root[0] - up]);
        s.b.quad(belly, [root[1] + up, tip[1], tip[1], root[1] - up]);
        s.b.quad(belly, [root[0] - up, tip[0], tip[0], root[0] + up]);
    };
    for x in [-1.0f32, 1.0] {
        let order = |a: Vec3, b: Vec3| if x > 0.0 { [a, b] } else { [b, a] };
        // Wings droop toward the tips; the tail plane is level.
        blade(
            s,
            order(at(10.5, x * 1.4, 9.2), at(20.0, x * 1.4, 9.0)),
            order(at(32.0, x * 28.2, 6.9), at(35.0, x * 28.2, 6.9)),
            0.55,
        );
        blade(
            s,
            order(at(40.0, x * 0.6, 8.2), at(46.0, x * 0.6, 8.2)),
            order(at(45.0, x * 7.9, 8.2), at(47.4, x * 7.9, 8.2)),
            0.2,
        );
        // Pairs of engines hang ahead of the wing on raked pylons.
        for span in [10.4f32, 18.3] {
            let edge = 10.5 + (span - 1.4) * 0.802;
            let wing = 9.2 - (span - 1.4) * 0.086;
            let (back, z) = (edge - 4.9, wing - 1.85);
            for e in [-0.64f32, 0.64] {
                let c = at(back, x * span + e, z);
                let rings = [(0.0, 0.58), (0.5, 0.68), (3.6, 0.66), (6.2, 0.4)];
                for w in rings.windows(2) {
                    let [a, b] = [w[0], w[1]].map(|(y, _)| c + Vec3::Y * y);
                    s.b.tube(belly, a, b, w[0].1, w[1].1, k.min(12), false);
                }
                s.b.disc(dark, c + Vec3::Y * 0.02, -Vec3::Y, 0.52, k.min(12));
                s.b.disc(dark, c + Vec3::Y * 6.2, Vec3::Y, 0.4, k.min(12));
            }
            let side = |x: f32| {
                [
                    at(back + 1.0, x, z + 0.4),
                    at(back + 6.0, x, z + 0.1),
                    at(edge + 3.4, x, wing - 0.2),
                    at(edge + 0.2, x, wing + 0.15),
                ]
            };
            let [w, e] = [x * span - 0.16, x * span + 0.16].map(side);
            s.b.quad(belly, e);
            s.b.quad(belly, [w[1], w[0], w[3], w[2]]);
            s.b.quad(belly, [w[0], e[0], e[3], w[3]]);
        }
        let c = at(24.5, x * 25.0, 6.2);
        s.b.tube(belly, c, c + Vec3::Y * 7.0, 0.45, 0.15, 6, true);
    }
    // Fin.
    let f = wall(o + Vec2::new(0.0, 36.0), o + Vec2::new(0.0, 48.0));
    for (g, w) in [(f, 1.0), (f.flipped(), -1.0)] {
        let u = |b: f32| if w > 0.0 { b } else { -b };
        let mut q = [
            g.at(u(2.0), 9.0, 0.12),
            g.at(u(10.5), 8.6, 0.12),
            g.at(u(11.4), 15.8, 0.05),
            g.at(u(8.6), 15.8, 0.05),
        ];
        if w < 0.0 {
            q = [q[1], q[0], q[3], q[2]];
        }
        s.b.quad(silver, q);
    }
    let concrete = s.tint(Surface::ConcretePanel, 0xaaa89c);
    for back in [9.5, 26.5] {
        let c = o + Vec2::new(0.0, back);
        let z = s.ground(c);
        for (r, a, b) in [(2.3, z - 0.5, z + 1.6), (1.9, z + 1.6, z + 3.2)] {
            let q = [[-r, -2.2], [r, -2.2], [r, 2.2], [-r, 2.2]].map(|v| c + Vec2::from(v));
            s.b.slab(concrete, &polygon(&q), a, b);
        }
        if s.near() {
            for x in [-1.0f32, 1.0] {
                for e in [-0.8, 0.8] {
                    let w = (c + Vec2::new(x * 1.15, e)).extend(z + 3.9);
                    s.b.tube(
                        s.p.void,
                        w - Vec3::X * 0.45,
                        w + Vec3::X * 0.45,
                        0.68,
                        0.68,
                        14,
                        true,
                    );
                }
                let foot = (c + Vec2::X * x).extend(z + 3.9);
                s.b.tube(belly, foot, foot + Vec3::Z * 2.6, 0.16, 0.16, 6, false);
            }
        }
    }
    if !s.far() {
        for (t, x) in [(0.0f32, 1.0f32), (PI, -1.0)] {
            let g = Frame::facing(at(8.5, x * 1.56, 7.6), t);
            let ink = |h| Text::new(Font::Sans, h, rgb(0x22345c));
            s.p.write(&mut s.b, &g, ink(0.8), [0.0, 0.0, 0.03], "U.S. AIR FORCE");
        }
    }
}
