//! Sculptures and murals.  Murals are original artwork in the spirit of each
//! place.

use std::f32::consts::{PI, TAU};

use glam::Vec3;
use rtd_render::{Image, Surface};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, Rect,
    SpreadMode, Stroke, Transform,
};

use super::stage::Stage;
use super::style::Glow;
use super::venues::horse;
use crate::kit::{Frame, Skin, skip};
use crate::palette::Lamp;

/// Loft through rings of `(height, forward, half width, half depth)`,
/// flat-shaded in facets.
fn facets(s: &mut Stage, skin: Skin, f: &Frame, rings: &[[f32; 4]], n: u32) {
    let at = |r: &[f32; 4], i: u32, k: usize| {
        let a = (i as f32 + if k.is_multiple_of(2) { 0.0 } else { 0.5 }) / n as f32 * TAU;
        f.at(a.cos() * r[2], r[0], r[1] + a.sin() * -r[3])
    };
    for (k, w) in rings.windows(2).enumerate() {
        for i in 0..n {
            let (a, b) = (at(&w[0], i, k), at(&w[0], i + 1, k));
            let (c, d) = (at(&w[1], i, k + 1), at(&w[1], i + 1, k + 1));
            let shade = |j: u32| skin.shaded(0.9 + 0.1 * ((j * 7 + k as u32 * 3) % 5) as f32 / 4.0);
            // Alternate rings are offset by half a facet.
            if k % 2 == 0 {
                s.b.tri(shade(i), [b, a, c]);
                s.b.tri(shade(i + 2), [b, c, d]);
            } else {
                s.b.tri(shade(i), [b, a, d]);
                s.b.tri(shade(i + 2), [a, c, d]);
            }
        }
    }
}

/// Forty-foot bear leaning on the glass to look inside.
pub fn blue_bear(s: &mut Stage) {
    // The bear faces northwest, into the lobby across the sidewalk.
    let f = Frame::facing(Vec3::ZERO, (90.0f32 + 45.0).to_radians());
    let blue = s.tint(Surface::ConcretePanel, 0x2f62b8);
    let n = if s.near() {
        14
    } else if s.far() {
        6
    } else {
        9
    };
    // Trunk from the haunches to the shoulders, leaning forward.
    facets(
        s,
        blue,
        &f,
        &[
            [3.0, -1.3, 0.5, 0.4],
            [3.3, -1.2, 1.5, 1.2],
            [4.6, -1.0, 1.85, 1.6],
            [6.0, -0.6, 1.8, 1.55],
            [7.4, -0.1, 1.65, 1.4],
            [8.6, 0.4, 1.5, 1.25],
            [9.5, 0.9, 1.1, 1.0],
            [10.1, 1.3, 0.7, 0.7],
        ],
        n,
    );
    // Head with a snout against the glass.
    let head = f.moved(0.0, 10.4, 1.6);
    facets(
        s,
        blue,
        &head,
        &[
            [-1.1, -0.1, 0.4, 0.4],
            [-0.7, 0.0, 0.95, 0.95],
            [0.1, 0.1, 1.05, 1.05],
            [0.9, -0.1, 0.85, 0.85],
            [1.4, -0.2, 0.3, 0.3],
        ],
        n,
    );
    let snout = Frame {
        up: f.n,
        n: -f.up,
        ..head
    };
    facets(
        s,
        blue,
        &snout,
        &[
            [0.6, 0.35, 0.62, 0.5],
            [1.3, 0.4, 0.45, 0.38],
            [1.75, 0.35, 0.28, 0.24],
            [1.8, 0.35, 0.02, 0.02],
        ],
        8,
    );
    for side in [-1.0f32, 1.0] {
        let ear = head.at(side * 0.75, 1.1, -0.2);
        s.b.sphere(blue, ear, 0.38, 8);
        // Hind legs planted on the walk, and forelegs raised to the glass.
        let leg = f.moved(side * 1.05, 0.0, -1.2);
        facets(
            s,
            blue,
            &leg,
            &[
                [-0.5, 0.35, 0.75, 0.95],
                [0.4, 0.3, 0.75, 0.95],
                [1.0, 0.0, 0.62, 0.65],
                [2.4, 0.0, 0.85, 0.9],
                [4.2, 0.1, 1.0, 1.2],
                [5.0, 0.2, 0.4, 0.5],
            ],
            n,
        );
        let k = if s.far() { 5 } else { 9 };
        let (a, b, c) = (
            f.at(side * 1.35, 8.5, 0.9),
            f.at(side * 1.75, 9.1, 2.3),
            f.at(side * 1.5, 11.2, 3.0),
        );
        s.b.tube(blue, a, b, 0.72, 0.5, k, false);
        s.b.tube(blue, b, c, 0.5, 0.42, k, false);
        s.b.sphere(blue, b, 0.5, k);
        s.b.sphere(blue, c, 0.5, k);
    }
    if s.near() {
        s.floodlight(f.at(4.0, 0.2, -5.0), f.at(0.0, 7.0, 0.0), 12_000.0);
        s.floodlight(f.at(-4.0, 0.2, -5.0), f.at(0.0, 7.0, 0.0), 12_000.0);
    }
}

/// Two white figures, sixty feet tall, mid-step.
pub fn dancers(s: &mut Stage) {
    let white = s.paint(0xf1f1ee);
    let k = s.sides(1.0).min(16);
    // Joints as (along, up, out), scaled to 18.3 m.
    let one: [&[[f32; 3]]; 5] = [
        &[[-2.0, 0.0, 0.0], [-2.6, 4.2, 0.5], [-3.0, 8.0, 0.0]],
        &[[-6.2, 1.2, -1.0], [-5.2, 4.6, 0.6], [-3.0, 8.0, 0.0]],
        &[[-3.0, 8.0, 0.0], [-3.2, 10.6, 0.1], [-3.0, 13.6, 0.0]],
        &[[-3.0, 13.4, 0.0], [-5.6, 12.6, 0.8], [-7.6, 14.8, 0.4]],
        &[[-3.0, 13.4, 0.0], [-1.0, 12.0, -0.6], [1.2, 13.4, -0.4]],
    ];
    let head = [-3.0f32, 16.0, 0.0];
    for turn in [0.0, PI] {
        let f = Frame::facing(Vec3::new(0.0, 0.0, 0.0), 0.7 + turn).moved(
            0.0,
            0.0,
            if turn == 0.0 { 1.2 } else { 1.4 },
        );
        let bend = if turn == 0.0 { 1.0 } else { 0.92 };
        for chain in one {
            for (i, w) in chain.windows(2).enumerate() {
                let p = |q: [f32; 3]| f.at(q[0], q[1] * bend, q[2]);
                let r = |j: usize| [0.42, 0.62, 0.8][(i + j).min(2)];
                s.b.tube(white, p(w[0]), p(w[1]), r(0), r(1), k, true);
                s.b.sphere(white, p(w[1]), r(1), k);
            }
        }
        let c = f.at(head[0], head[1] * bend, head[2]);
        s.b.lathe(
            white,
            c - Vec3::Z * 1.5,
            &[
                (0.45, 0.0),
                (0.6, 0.8),
                (1.15, 1.6),
                (1.1, 2.6),
                (0.5, 3.4),
                (0.0, 3.5),
            ],
            k,
        );
    }
    if s.near() {
        for a in [0.0, 2.1, 4.2f32] {
            let p = Vec3::new(a.cos() * 12.0, a.sin() * 12.0, 0.4);
            s.floodlight(p, Vec3::Z * 9.0, 16_000.0);
        }
    }
}

/// Rearing blue stallion with red eyes, beside Peña Boulevard.
pub fn blue_mustang(s: &mut Stage) {
    // Faces south, toward arriving traffic.
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let conc = s.tint(Surface::ConcretePanel, 0xa8a398);
    s.b.bar(conc, &f, -4.2, 2.6, -2.0, 0.35, -1.9, 1.9, 0);
    let g = f.flipped().moved(0.0, 0.35, 0.0);
    horse(s, &g, s.entry.height, 0x1f5fd0);
    let eye = s.m.glow(Glow::Red);
    for d in [-0.36, 0.36] {
        s.b.sphere(eye, g.at(2.35, 9.0, d), 0.12, 6);
    }
    if s.near() {
        // Dark veins and a black mane edge.
        let ink = s.paint(0x16264f);
        for (a, b) in [
            ([-1.0, 4.6], [0.4, 5.6]),
            ([0.0, 5.0], [1.0, 6.6]),
            ([0.8, 6.8], [1.5, 8.2]),
        ] {
            for d in [-1.02, 1.02] {
                s.b.tube(
                    ink,
                    g.at(a[0], a[1], d),
                    g.at(b[0], b[1], d * 0.8),
                    0.05,
                    0.05,
                    4,
                    false,
                );
            }
        }
        for y in [-7.0, 7.0] {
            s.floodlight(Vec3::new(y * 0.6, -8.0, 0.4), Vec3::Z * 5.5, 9000.0);
        }
    }
}

/// Thirty-two yellow prisms, each turned from the one below.
pub fn articulated_wall(s: &mut Stage) {
    let yellow = s.tint(Surface::ConcretePanel, 0xf0c020);
    let n = 32;
    let h = s.entry.height / n as f32;
    for i in 0..n {
        let a = 0.5 + (i as f32 * 0.36).sin() * 0.75;
        let f = Frame::facing(Vec3::ZERO, a);
        let z = i as f32 * h;
        s.b.bar(
            yellow,
            &f,
            -5.2,
            5.2,
            if i == 0 { -2.0 } else { z },
            z + h,
            -1.05,
            1.05,
            0,
        );
    }
    if s.near() {
        for x in [-9.0, 9.0] {
            s.floodlight(Vec3::new(x, 8.0, 0.4), Vec3::Z * 14.0, 20_000.0);
            s.floodlight(Vec3::new(x, -8.0, 0.4), Vec3::Z * 14.0, 20_000.0);
        }
    }
}

/// Pile of glossy red sacks.
pub fn national_velvet(s: &mut Stage) {
    // Tapered obelisk of glossy red lumps on a white plinth.
    let gloss = s.paint(0xa5141c);
    let glow = Skin::from(s.p.lamp(Lamp::PanelRed));
    let white = s.paint(0xeceae4);
    s.b.lathe(
        white,
        Vec3::ZERO,
        &[(2.4, 0.0), (2.4, 0.5), (0.0, 0.5)],
        s.sides(2.4),
    );
    let mut rng = crate::kit::Rng::new(6);
    let h = 6.4;
    let rows = if s.far() {
        5
    } else if s.near() {
        22
    } else {
        12
    };
    for i in 0..rows {
        let t = i as f32 / rows as f32;
        let r = 1.15 * (1.0 - t * 0.72);
        let around = if s.far() { 3 } else { (r * 8.0) as u32 + 3 };
        let lump = h / rows as f32 * 0.85;
        for k in 0..around {
            let a = (k as f32 + i as f32 * 0.5 + rng.range(-0.2, 0.2)) / around as f32 * TAU;
            let p = Vec3::new(a.cos() * r, a.sin() * r, 0.6 + t * h);
            let skin = if rng.range(0.0, 1.0) < 0.12 {
                glow
            } else {
                gloss
            };
            s.b.sphere(
                skin,
                p,
                lump * rng.range(0.85, 1.2),
                if s.near() { 8 } else { 6 },
            );
        }
    }
}

// Murals -----------------------------------------------------------------

struct Canvas {
    map: Pixmap,
    w: f32,
    h: f32,
}

fn rgb(c: u32) -> Color {
    let [_, r, g, b] = c.to_be_bytes();
    Color::from_rgba8(r, g, b, 255)
}

impl Canvas {
    fn new(w: u32, h: u32, base: u32) -> Self {
        let mut map = Pixmap::new(w, h).expect("mural size");
        map.fill(rgb(base));
        Self {
            map,
            w: w as f32,
            h: h as f32,
        }
    }

    fn paint(c: u32) -> Paint<'static> {
        let mut p = Paint::default();
        p.set_color(rgb(c));
        p.anti_alias = true;
        p
    }

    /// Filled shape; points in fractions of the canvas, y down.
    fn shape(&mut self, c: u32, pts: &[[f32; 2]]) {
        let mut b = PathBuilder::new();
        for (i, p) in pts.iter().enumerate() {
            let (x, y) = (p[0] * self.w, p[1] * self.h);
            if i == 0 {
                b.move_to(x, y)
            } else {
                b.line_to(x, y)
            }
        }
        b.close();
        if let Some(p) = b.finish() {
            self.map.fill_path(
                &p,
                &Self::paint(c),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    /// Circle with a radius in fractions of the height.
    fn dot(&mut self, c: u32, [x, y]: [f32; 2], r: f32) {
        if let Some(p) = PathBuilder::from_circle(x * self.w, y * self.h, r * self.h) {
            self.map.fill_path(
                &p,
                &Self::paint(c),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    /// Smooth line through points; width in fractions of the height.
    fn line(&mut self, c: u32, width: f32, pts: &[[f32; 2]]) {
        let mut b = PathBuilder::new();
        let at = |p: &[f32; 2]| (p[0] * self.w, p[1] * self.h);
        let (x, y) = at(&pts[0]);
        b.move_to(x, y);
        for w in pts[1..].windows(2) {
            let ((x, y), (u, v)) = (at(&w[0]), at(&w[1]));
            b.quad_to(x, y, (x + u) / 2.0, (y + v) / 2.0);
        }
        let (x, y) = at(&pts[pts.len() - 1]);
        b.line_to(x, y);
        let stroke = Stroke {
            width: width * self.h,
            line_cap: tiny_skia::LineCap::Round,
            line_join: tiny_skia::LineJoin::Round,
            ..Stroke::default()
        };
        if let Some(p) = b.finish() {
            self.map
                .stroke_path(&p, &Self::paint(c), &stroke, Transform::identity(), None);
        }
    }

    fn sky(&mut self, stops: &[(f32, u32)]) {
        let g = LinearGradient::new(
            Point::from_xy(0.0, 0.0),
            Point::from_xy(0.0, self.h),
            stops
                .iter()
                .map(|s| GradientStop::new(s.0, rgb(s.1)))
                .collect(),
            SpreadMode::Pad,
            Transform::identity(),
        );
        if let (Some(shader), Some(r)) = (g, Rect::from_xywh(0.0, 0.0, self.w, self.h)) {
            let p = Paint {
                shader,
                ..Paint::default()
            };
            self.map.fill_rect(r, &p, Transform::identity(), None);
        }
    }

    fn image(self) -> Image {
        Image {
            width: self.map.width(),
            height: self.map.height(),
            rgba: self.map.take(),
        }
    }
}

/// Face in flat planes, in the style of a stencil; `c` holds shadow, mid, and
/// light colors.
fn portrait(k: &mut Canvas, x: f32, w: f32, c: [u32; 3], hair: u32) {
    let p = |u: f32, v: f32| [x + u * w, v];
    k.shape(
        hair,
        &[
            p(-0.5, 0.15),
            p(-0.3, 0.02),
            p(0.2, 0.0),
            p(0.5, 0.18),
            p(0.6, 0.6),
            p(0.5, 1.0),
            p(-0.6, 1.0),
            p(-0.62, 0.5),
        ],
    );
    k.shape(
        c[1],
        &[
            p(-0.32, 0.22),
            p(0.0, 0.12),
            p(0.33, 0.25),
            p(0.34, 0.6),
            p(0.16, 0.84),
            p(-0.1, 0.86),
            p(-0.3, 0.64),
        ],
    );
    k.shape(
        c[2],
        &[
            p(-0.3, 0.24),
            p(-0.02, 0.14),
            p(0.02, 0.52),
            p(-0.04, 0.7),
            p(-0.12, 0.84),
            p(-0.28, 0.62),
        ],
    );
    k.shape(
        c[0],
        &[
            p(0.14, 0.3),
            p(0.33, 0.27),
            p(0.34, 0.6),
            p(0.16, 0.84),
            p(0.08, 0.7),
            p(0.22, 0.55),
        ],
    );
    k.shape(
        c[0],
        &[p(-0.06, 0.4), p(0.05, 0.38), p(0.1, 0.58), p(-0.07, 0.6)],
    );
    for u in [-0.17, 0.17] {
        k.shape(
            0xf4efe2,
            &[
                p(u - 0.09, 0.42),
                p(u, 0.385),
                p(u + 0.09, 0.42),
                p(u, 0.45),
            ],
        );
        k.dot(0x141416, p(u, 0.418), 0.026);
        k.line(
            0x141416,
            0.022,
            &[p(u - 0.11, 0.35), p(u, 0.325), p(u + 0.11, 0.35)],
        );
    }
    k.shape(
        0xa8322e,
        &[p(-0.12, 0.7), p(0.0, 0.675), p(0.12, 0.7), p(0.0, 0.755)],
    );
    k.shape(
        c[1],
        &[p(-0.14, 0.82), p(0.14, 0.82), p(0.2, 1.0), p(-0.2, 1.0)],
    );
}

fn love_this_city() -> Image {
    let mut k = Canvas::new(1024, 384, 0x1c1c22);
    let burst = [
        0xe6462f, 0xf2a32c, 0xf4d63a, 0x36a86a, 0x2a7ec4, 0x7a45b0, 0xe05590,
    ];
    for i in 0..28 {
        let (a, b) = (i as f32 / 28.0 * TAU, (i + 1) as f32 / 28.0 * TAU);
        k.shape(
            burst[i % 7],
            &[
                [0.5, 0.55],
                [0.5 + a.cos() * 0.9, 0.55 + a.sin() * 2.2],
                [0.5 + b.cos() * 0.9, 0.55 + b.sin() * 2.2],
            ],
        );
    }
    for (i, c) in [0xffffff, 0x1c1c22, 0xe6462f].into_iter().enumerate() {
        let r = 1.0 - i as f32 * 0.13;
        let heart: Vec<[f32; 2]> = (0..40)
            .map(|j| {
                let t = j as f32 / 40.0 * TAU;
                let x = 16.0 * t.sin().powi(3);
                let y = 13.0 * t.cos()
                    - 5.0 * (2.0 * t).cos()
                    - 2.0 * (3.0 * t).cos()
                    - (4.0 * t).cos();
                [0.5 + x * 0.0085 * r, 0.5 - y * 0.024 * r]
            })
            .collect();
        k.shape(c, &heart);
    }
    // Skyline and mountains along the bottom.
    k.shape(
        0x2a3f78,
        &[
            [0.0, 1.0],
            [0.0, 0.8],
            [0.1, 0.68],
            [0.2, 0.82],
            [0.3, 0.7],
            [0.4, 0.84],
            [0.55, 0.72],
            [0.7, 0.86],
            [0.82, 0.7],
            [0.92, 0.8],
            [1.0, 0.72],
            [1.0, 1.0],
        ],
    );
    for i in 0..14 {
        let x = 0.28 + i as f32 * 0.033;
        let h = [
            0.18, 0.27, 0.2, 0.32, 0.24, 0.36, 0.22, 0.3, 0.38, 0.25, 0.2, 0.28, 0.17, 0.22,
        ][i];
        k.shape(
            if i % 2 == 0 { 0x14141a } else { 0x22222c },
            &[
                [x, 1.0],
                [x, 1.0 - h],
                [x + 0.029, 1.0 - h],
                [x + 0.029, 1.0],
            ],
        );
    }
    k.image()
}

fn faces() -> Image {
    let mut k = Canvas::new(1024, 384, 0xf0b93a);
    k.sky(&[(0.0, 0x2a8a9a), (0.6, 0x8fc4a8), (1.0, 0xf0c860)]);
    for i in 0..30 {
        let x = i as f32 / 30.0;
        k.line(
            if i % 2 == 0 { 0x1f6f80 } else { 0xe8a030 },
            0.015,
            &[[x, 0.0], [x + 0.05, 0.5], [x - 0.03, 1.0]],
        );
    }
    portrait(&mut k, 0.24, 0.3, [0x7a3f2a, 0xb56a45, 0xe0a070], 0x1f1a24);
    portrait(&mut k, 0.72, 0.3, [0x3f2a5a, 0x7a4f8a, 0xd08aa8], 0x2a4f8a);
    k.image()
}

fn jazz() -> Image {
    let mut k = Canvas::new(1024, 384, 0x1a1f4a);
    k.sky(&[(0.0, 0x14183c), (0.7, 0x4a2468), (1.0, 0xa03a6a)]);
    for (i, c) in [0xe8b03a, 0xd8487a, 0x3a9ac0, 0xe8b03a]
        .into_iter()
        .enumerate()
    {
        let y = 0.25 + i as f32 * 0.12;
        k.line(
            c,
            0.02,
            &[
                [0.0, y],
                [0.2, y + 0.2],
                [0.45, y - 0.1],
                [0.7, y + 0.18],
                [1.0, y - 0.05],
            ],
        );
    }
    // Trumpeter, bassist, and singer in silhouette with gold instruments.
    for (x, lean) in [(0.2, 0.04), (0.5, 0.0), (0.8, -0.03)] {
        k.shape(
            0x0c0d1e,
            &[
                [x - 0.06, 1.0],
                [x - 0.05 + lean, 0.5],
                [x - 0.02 + lean, 0.42],
                [x + 0.03 + lean, 0.42],
                [x + 0.06 + lean, 0.52],
                [x + 0.07, 1.0],
            ],
        );
        k.dot(0x0c0d1e, [x + lean, 0.33], 0.09);
        k.shape(
            0x2a2f5e,
            &[
                [x - 0.03 + lean, 0.24],
                [x + 0.03 + lean, 0.24],
                [x + 0.045 + lean, 0.28],
                [x - 0.045 + lean, 0.28],
            ],
        );
    }
    k.line(0xf0c040, 0.035, &[[0.25, 0.36], [0.31, 0.33], [0.36, 0.3]]);
    k.shape(
        0xf0c040,
        &[[0.35, 0.27], [0.4, 0.19], [0.4, 0.4], [0.35, 0.33]],
    );
    k.shape(
        0xb56a2a,
        &[
            [0.55, 0.98],
            [0.53, 0.8],
            [0.55, 0.66],
            [0.545, 0.58],
            [0.6, 0.58],
            [0.595, 0.66],
            [0.62, 0.8],
            [0.6, 0.98],
        ],
    );
    k.line(
        0x5a3216,
        0.025,
        &[[0.572, 0.62], [0.572, 0.4], [0.572, 0.2]],
    );
    k.line(0xd8d8de, 0.014, &[[0.74, 1.0], [0.74, 0.6], [0.745, 0.38]]);
    k.dot(0xd8d8de, [0.745, 0.37], 0.03);
    for i in 0..9 {
        let x = 0.06 + i as f32 * 0.11;
        k.dot(0xf0c040, [x, 0.12 + (i % 3) as f32 * 0.05], 0.025);
    }
    k.image()
}

fn mountains() -> Image {
    let mut k = Canvas::new(1024, 384, 0xf0a040);
    for (i, c) in [
        0x274a7a, 0x4a5f95, 0x9a5f90, 0xd86a6a, 0xf08a4a, 0xf6b04a, 0xfad46a,
    ]
    .into_iter()
    .enumerate()
    {
        let y = i as f32 * 0.09;
        k.shape(c, &[[0.0, y], [1.0, y], [1.0, y + 0.1], [0.0, y + 0.1]]);
    }
    k.dot(0xfff0b8, [0.62, 0.42], 0.13);
    let range = |k: &mut Canvas, c: u32, base: f32, amp: f32, seed: f32| {
        let mut pts = vec![[0.0, 1.0]];
        for i in 0..=40 {
            let x = i as f32 / 40.0;
            let n = (x * 13.0 + seed).sin() * 0.5
                + (x * 29.0 + seed * 2.0).sin() * 0.3
                + (x * 61.0).sin() * 0.12;
            pts.push([x, base - n * amp]);
        }
        pts.push([1.0, 1.0]);
        k.shape(c, &pts);
    };
    range(&mut k, 0x7a88b0, 0.5, 0.1, 0.4);
    range(&mut k, 0x4f6a8a, 0.62, 0.08, 2.0);
    range(&mut k, 0x355a5a, 0.74, 0.06, 4.4);
    range(&mut k, 0x24402e, 0.86, 0.04, 1.1);
    for i in 0..24 {
        let x = i as f32 / 24.0 + 0.01;
        let h = 0.14 + (i * 7 % 5) as f32 * 0.02;
        k.shape(
            0x16281c,
            &[[x, 1.0], [x + 0.012, 1.0 - h], [x + 0.024, 1.0]],
        );
    }
    k.image()
}

fn marigolds() -> Image {
    let mut k = Canvas::new(1024, 384, 0x1f7a78);
    k.sky(&[(0.0, 0x1a5f8a), (1.0, 0x1f8a70)]);
    // Eagle with spread wings over corn and marigolds.
    for side in [-1.0f32, 1.0] {
        for i in 0..7 {
            let t = i as f32 / 7.0;
            let c = [0xc8402a, 0xe88a2a, 0xf2c23a][i % 3];
            k.shape(
                c,
                &[
                    [0.5, 0.45],
                    [0.5 + side * (0.12 + t * 0.2), 0.1 + t * 0.16],
                    [0.5 + side * (0.14 + t * 0.22), 0.2 + t * 0.2],
                ],
            );
        }
    }
    k.shape(
        0x5a2a1c,
        &[[0.5, 0.18], [0.54, 0.42], [0.5, 0.75], [0.46, 0.42]],
    );
    k.shape(
        0xf4efe0,
        &[[0.47, 0.24], [0.5, 0.1], [0.53, 0.24], [0.5, 0.3]],
    );
    k.shape(0xf2b02a, &[[0.5, 0.19], [0.535, 0.23], [0.5, 0.25]]);
    for i in 0..5 {
        let x = [0.07, 0.17, 0.83, 0.93, 0.27][i];
        k.line(0x2f9a4a, 0.03, &[[x, 1.0], [x, 0.7], [x + 0.01, 0.35]]);
        k.line(
            0x2f9a4a,
            0.025,
            &[[x, 0.8], [x + 0.03, 0.6], [x + 0.05, 0.7]],
        );
        k.shape(
            0xf4d03a,
            &[[x - 0.012, 0.6], [x, 0.36], [x + 0.014, 0.6], [x, 0.68]],
        );
    }
    for i in 0..11 {
        let c = [0.05 + i as f32 * 0.09, 0.88 + (i % 2) as f32 * 0.05];
        for (j, col) in [0xd85a1a, 0xf0861c, 0xf8b82c].into_iter().enumerate() {
            k.dot(col, c, 0.1 - j as f32 * 0.03);
        }
    }
    k.image()
}

/// Painted side wall.
pub fn mural(s: &mut Stage) {
    let image = match s.entry.id.as_str() {
        "mural-love-this-city" => love_this_city,
        "mural-larimer-faces" => faces,
        "mural-welton-jazz" => jazz,
        "mural-colfax-mountains" => mountains,
        _ => marigolds,
    };
    let bearing: f32 = match s.entry.id.as_str() {
        "mural-love-this-city" | "mural-larimer-faces" => 45.0,
        "mural-welton-jazz" => 135.0,
        "mural-colfax-mountains" => 180.0,
        _ => 270.0,
    };
    let f = Frame::facing(Vec3::ZERO, (90.0 - bearing).to_radians());
    let brick = s.tint(Surface::BrickPainted, 0x8a8378);
    let h = s.entry.height;
    let w = h * 1.33;
    s.b.bar(brick, &f, -w - 0.4, w + 0.4, -2.0, h + 0.5, -10.0, 0.0, 0);
    let id = s.entry.id.clone();
    let mat = s.m.picture(&id, image);
    s.b.picture(mat, &f, [-w, w, 0.0, h], 0.03, [0.0, 0.0, 1.0, 1.0]);
    if s.near() {
        let steel = s.paint(0x2a2c2e);
        for u in [-w * 0.6, 0.0, w * 0.6] {
            let (a, b) = (f.at(u, h + 0.3, 0.0), f.at(u, h + 0.6, 1.3));
            s.b.tube(steel, a, b, 0.03, 0.03, 4, false);
            s.b.bar(
                steel,
                &f,
                u - 0.25,
                u + 0.25,
                h + 0.5,
                h + 0.62,
                1.2,
                1.5,
                skip::TOP,
            );
            s.floodlight(b, f.at(u, h * 0.4, 0.0), 700.0);
        }
    }
}
