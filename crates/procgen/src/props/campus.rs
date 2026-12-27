//! Furniture of the University of Colorado Boulder.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use crate::kit::{Builder, Frame, Skin, rgb};
use crate::palette::Palette;

/// The bronze bison which lies before Folsom Field, on a plinth, with the head
/// toward +x.
pub(super) fn bison(b: &mut Builder, p: &Palette, fine: bool) {
    const PLINTH: f32 = 0.25;
    /// Distance along the back, middle height, half width, and half height.
    const BODY: [[f32; 4]; 12] = [
        [-1.05, 0.36, 0.03, 0.03],
        [-1.0, 0.38, 0.25, 0.26],
        [-0.75, 0.41, 0.41, 0.4],
        [-0.4, 0.43, 0.5, 0.44],
        [0.0, 0.48, 0.5, 0.49],
        [0.3, 0.56, 0.47, 0.57],
        [0.52, 0.58, 0.4, 0.56],
        [0.72, 0.52, 0.31, 0.43],
        [0.88, 0.41, 0.25, 0.31],
        [1.03, 0.3, 0.19, 0.21],
        [1.13, 0.25, 0.12, 0.12],
        [1.16, 0.24, 0.02, 0.02],
    ];
    let stone = Skin::new(Surface::Plaster.into(), rgb(0xd9d2c4));
    b.cuboid(
        stone,
        Vec3::new(-1.75, -1.35, -0.3),
        Vec3::new(1.75, 1.35, PLINTH),
    );
    let bronze = p.painted(rgb(0x3a3029));
    let sides = if fine { 20 } else { 8 };
    let at = |i: usize, k: u32| {
        let [x, z, wide, high] = BODY[i];
        let (sin, cos) = (k as f32 / sides as f32 * TAU).sin_cos();
        Vec3::new(x, -cos * wide, PLINTH + (z + sin * high).max(0.0))
    };
    let base = b.vertex_count() as u32;
    for i in 0..BODY.len() {
        for k in 0..=sides {
            let along = at((i + 1).min(BODY.len() - 1), k) - at(i.saturating_sub(1), k);
            let around = at(i, k + 1) - at(i, k + sides - 1);
            let n = along.cross(around).normalize_or(Vec3::Z);
            let uv = Vec2::new(k as f32, i as f32) * 0.1;
            b.vertex(at(i, k), n, Vec3::X.extend(1.0), uv, bronze.color);
        }
    }
    let ring = sides + 1;
    for i in 0..BODY.len() as u32 - 1 {
        for k in 0..sides {
            let q = base + i * ring + k;
            b.indices(
                bronze.mat,
                &[q, q + ring, q + ring + 1, q, q + ring + 1, q + 1],
            );
        }
    }
    let up = |x: f32, y: f32, z: f32| Vec3::new(x, y, PLINTH + z);
    for y in [-1.0f32, 1.0] {
        for [x0, x1] in [[-0.85, -0.2], [0.15, 0.85]] {
            let (from, to) = (up(x0, y * 0.42, 0.13), up(x1, y * 0.46, 0.08));
            b.tube(bronze, from, to, 0.14, 0.07, sides / 2, true);
        }
        if fine {
            let (root, tip) = (up(0.86, y * 0.2, 0.62), up(0.9, y * 0.34, 0.8));
            b.tube(bronze, root, tip, 0.045, 0.012, 6, true);
        }
    }
}

/// Tall pole with a plain banner in black and gold on both sides.
pub(super) fn banner_pole(b: &mut Builder, p: &Palette, sides: u32) {
    let s = p.painted(rgb(0x1f2022));
    b.tube(s, Vec3::ZERO, Vec3::Z * 0.35, 0.24, 0.2, sides, true);
    b.tube(s, Vec3::Z * 0.3, Vec3::Z * 10.2, 0.09, 0.05, sides, true);
    let cloth = [rgb(0x1d1d1f), rgb(0xc9b173)].map(|c| p.flat(c));
    let f = Frame::wall(Vec3::ZERO, Vec3::X);
    for (f, d) in [(f, 0.004), (f.flipped(), 0.004)] {
        for [u0, u1] in [[-0.8, -0.12], [0.12, 0.8]] {
            b.rect(cloth[0], &f, u0, u1, 2.3, 5.6, d);
            b.rect(cloth[1], &f, u0, u1, 5.6, 6.0, d);
        }
    }
    for up in [2.3, 6.0] {
        let end = Vec3::new(0.85, 0.0, up);
        let start = Vec3::new(-0.85, 0.0, up);
        b.tube(s, start, end, 0.018, 0.018, 4, true);
    }
}

/// Milky barrel vault between black ribs, along +x, above a low wall.
pub(super) fn stair_vault(b: &mut Builder, p: &Palette, fine: bool) {
    const HALF: Vec2 = Vec2::new(5.2, 1.5);
    const FOOT: f32 = 0.6;
    const RISE: f32 = 0.95;
    const RIBS: u32 = 9;
    let milk = p.painted(rgb(0xc3cbcb));
    let black = p.painted(rgb(0x1f2022));
    let sides = if fine { 10 } else { 5 };
    let at = |x: f32, k: u32| {
        let (sin, cos) = (k as f32 / sides as f32 * PI).sin_cos();
        Vec3::new(x, HALF.y * cos, FOOT + RISE * sin)
    };
    let (a, z) = (-HALF.x, HALF.x);
    for k in 0..sides {
        b.quad(milk, [at(a, k), at(a, k + 1), at(z, k + 1), at(z, k)]);
        if k > 0 {
            b.tri(milk, [at(z, 0), at(z, k), at(z, k + 1)]);
            b.tri(milk, [at(a, 0), at(a, k + 1), at(a, k)]);
        }
    }
    for i in 0..RIBS {
        let x = a + (z - a) * i as f32 / (RIBS - 1) as f32;
        let path: Vec<Vec3> = (0..=sides).map(|k| at(x, k)).collect();
        b.pipe(black, &path, 0.035, if fine { 6 } else { 3 });
    }
}
