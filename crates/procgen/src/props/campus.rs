//! Furniture of the University of Colorado Boulder.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use crate::kit::{Builder, Frame, Skin, rgb};
use crate::palette::{Lamp, Palette};

/// Half length of the shelter.
pub(super) const SHELTER: f32 = 2.2;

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
    const RISE: f32 = 0.75;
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

/// Black shelter under a low hipped roof, with solid panels below the glass.
pub(super) fn shelter(b: &mut Builder, p: &Palette, fine: bool) {
    const HALF: f32 = SHELTER;
    const DEEP: f32 = 1.5;
    const SILL: f32 = 1.12;
    const HEAD: f32 = 2.2;
    /// Half depth, half length, and height of the roof's rings.
    const ROOF: [[f32; 3]; 4] = [
        [1.3, HALF + 0.5, 2.36],
        [1.3, HALF + 0.5, 2.44],
        [0.8, HALF, 2.66],
        [0.2, HALF - 0.6, 2.76],
    ];
    let f = Frame::facing(Vec3::new(-0.75, 0.0, 0.0), 0.0);
    let black = p.painted(rgb(0x1f2022));
    let end = |u: f32| Frame {
        o: f.at(u, 0.0, DEEP / 2.0),
        r: -f.n,
        up: f.up,
        n: f.r,
    };
    for u in [-HALF, HALF] {
        for d in [0.0, DEEP] {
            b.bar(
                black,
                &f,
                u - 0.05,
                u + 0.05,
                0.0,
                HEAD,
                d - 0.05,
                d + 0.05,
                0,
            );
        }
    }
    let sides = [
        (f, HALF, 3),
        (end(HALF), DEEP / 2.0, 2),
        (end(-HALF), DEEP / 2.0, 2),
    ];
    for (f, half, panes) in sides {
        b.bar(black, &f, -half, half, 0.14, SILL, -0.03, 0.03, 0);
        b.rect(p.clear, &f, -half, half, SILL, HEAD, 0.0);
        for i in 1..panes {
            let u = half * (2.0 * i as f32 / panes as f32 - 1.0);
            b.bar(black, &f, u - 0.03, u + 0.03, SILL, HEAD, -0.03, 0.03, 0);
        }
    }
    for d in [0.0, DEEP] {
        b.bar(
            black,
            &f,
            -HALF,
            HALF,
            HEAD,
            HEAD + 0.18,
            d - 0.05,
            d + 0.05,
            0,
        );
    }
    for u in [-HALF, HALF] {
        b.bar(
            black,
            &f,
            u - 0.05,
            u + 0.05,
            HEAD,
            HEAD + 0.18,
            0.0,
            DEEP,
            0,
        );
    }
    let ring =
        |[x, y, z]: [f32; 3]| [[x, -y], [x, y], [-x, y], [-x, -y]].map(|[x, y]| Vec3::new(x, y, z));
    for w in ROOF.windows(2) {
        let (low, high) = (ring(w[0]), ring(w[1]));
        for i in 0..4 {
            let j = (i + 1) % 4;
            b.quad(black, [low[i], low[j], high[j], high[i]]);
        }
    }
    b.quad(black, ring(ROOF[3]));
    let mut under = ring(ROOF[0]);
    under.reverse();
    b.quad(black, under);
    super::transit::seat(b, black, &f.moved(0.0, 0.0, 0.1), 1.2, true);
    b.rect(
        p.lamp(Lamp::Ceiling),
        &Frame {
            o: Vec3::Z * 2.35,
            r: Vec3::Y,
            up: Vec3::X,
            n: -Vec3::Z,
        },
        -0.6,
        0.6,
        -0.05,
        0.05,
        0.0,
    );
    if fine {
        // The name of the stop on the end which drivers see first.
        let f = end(HALF).moved(0.0, HEAD, 0.4);
        b.bar(
            p.painted(rgb(0x8d86b5)),
            &f,
            -0.55,
            0.55,
            0.02,
            0.26,
            0.0,
            0.03,
            0,
        );
    }
}

/// Black post with a wide cone of a shade under a short arm.
pub(super) fn cone(b: &mut Builder, p: &Palette, [out, up]: [f32; 2], fine: bool) {
    const TOP: f32 = 6.0;
    let black = p.painted(rgb(0x1f2022));
    let sides = if fine { 12 } else { 5 };
    let arm = up + 0.52;
    b.tube(
        black,
        -Vec3::Z * 0.1,
        Vec3::Z * 0.75,
        0.13,
        0.12,
        sides,
        true,
    );
    b.tube(black, Vec3::Z * 0.7, Vec3::Z * TOP, 0.07, 0.06, sides, true);
    let end = Vec3::new(out, 0.0, arm);
    b.tube(black, Vec3::Z * arm, end, 0.03, 0.03, 6, true);
    b.tube(
        black,
        Vec3::Z * (TOP - 0.08),
        end - Vec3::X * 0.05,
        0.012,
        0.012,
        4,
        false,
    );
    let lens = Vec3::new(out, 0.0, up);
    b.lathe(
        black,
        lens,
        &[
            (0.4, 0.0),
            (0.4, 0.03),
            (0.15, 0.2),
            (0.11, 0.24),
            (0.11, 0.42),
            (0.04, 0.54),
        ],
        if fine { 20 } else { 8 },
    );
    b.disc(
        p.lamp(Lamp::Street),
        lens + Vec3::Z * 0.01,
        -Vec3::Z,
        0.36,
        sides,
    );
}

/// Canopy like a pyramid with standing seams, whose diagonals run along the
/// axes, over a bench.
pub(super) fn pyramid(b: &mut Builder, p: &Palette, fine: bool) {
    /// From the middle to a corner of the eaves.
    const HALF: f32 = 2.2;
    const EAVE: f32 = 2.5;
    const PEAK: f32 = 3.7;
    let roof = p.painted(rgb(0x3d464a));
    let black = p.painted(rgb(0x1f2022));
    let corner = |i: usize, r: f32, z: f32| {
        let (sin, cos) = (i as f32 * FRAC_PI_2).sin_cos();
        Vec3::new(r * cos, r * sin, z)
    };
    let top = Vec3::Z * PEAK;
    for i in 0..4 {
        let (a, z) = (corner(i, HALF, EAVE), corner(i + 1, HALF, EAVE));
        let drop = Vec3::Z * 0.14;
        b.tri(roof, [a, z, top]);
        b.tri(p.painted(rgb(0x6d625c)), [z - drop, a - drop, top - drop]);
        b.quad(black, [a - drop, z - drop, z, a]);
        let post = corner(i, HALF - 0.3, 0.0);
        let sides = if fine { 10 } else { 4 };
        b.tube(
            black,
            post,
            post + Vec3::Z * (EAVE + 0.1),
            0.06,
            0.06,
            sides,
            false,
        );
        if fine {
            // Seams run up the slope and end at the hips.
            let along = (z - a) / 2.0;
            let up = top - (a + along);
            for k in -4..=4 {
                let t = k as f32 / 5.0;
                let foot = a + along * (1.0 + t);
                b.tube(
                    roof,
                    foot,
                    foot + up * (1.0 - t.abs()),
                    0.02,
                    0.02,
                    3,
                    false,
                );
            }
        }
    }
    let f = Frame::facing(Vec3::X * -0.2, 0.0);
    super::transit::seat(b, black, &f, 0.9, true);
}

/// Black post with a glass cup which widens toward a flat lid.
pub(super) fn tulip(b: &mut Builder, p: &Palette, sides: u32) {
    let black = p.painted(rgb(0x1f2022));
    let foot = [
        (0.2, 0.0),
        (0.2, 0.08),
        (0.11, 0.2),
        (0.1, 0.8),
        (0.055, 0.9),
        (0.05, 3.55),
        (0.1, 3.68),
    ];
    b.lathe(black, Vec3::ZERO, &foot, sides);
    let glass = [(0.1, 0.0), (0.14, 0.12), (0.22, 0.42)];
    b.lathe(p.lamp(Lamp::Warm), Vec3::Z * 3.68, &glass, sides);
    let lid = [(0.22, 0.0), (0.25, 0.02), (0.23, 0.06), (0.0, 0.08)];
    b.lathe(black, Vec3::Z * 4.1, &lid, sides);
}
