//! Furniture of Pearl Street in Boulder.

use std::f32::consts::{FRAC_PI_2, TAU};

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::items::BLACK;
use super::{Item, Site};
use crate::clocks::{Shape, Style};
use crate::kit::{Builder, Color, Frame, Skin, WHITE, rgb};
use crate::palette::{Align, Font, Ink, Lamp, Palette, Text};

/// Green of the domes on the poster columns.
const DOME: Color = rgb(0x1f7a68);
const MAGENTA: Color = rgb(0xb0307a);
const GREEN: Color = rgb(0x7fa83a);
const BLUE: Color = rgb(0x2b66ad);
const ORANGE: Color = rgb(0xcf6a2a);
/// Old photographs on the upper halves of the banners.
const SEPIA: Color = rgb(0xa88a66);

fn globe(b: &mut Builder, p: &Palette, at: Vec3, fine: bool) {
    const R: f32 = 0.21;
    let n = if fine { 16 } else { 8 };
    let cup = at - Vec3::Z * 0.26;
    b.tube(
        p.painted(BLACK),
        cup,
        cup + Vec3::Z * 0.09,
        0.05,
        0.13,
        n,
        true,
    );
    b.sphere(p.lamp(Lamp::Warm), at, R, n);
}

/// Cloth from `a` to `z`, seen from both sides.
fn cloth(b: &mut Builder, s: Skin, [a, z]: [Vec3; 2], height: f32) {
    let up = Vec3::Z * height;
    b.quad(s, [a, z, z + up, a + up]);
    b.quad(s, [z, a, a + up, z + up]);
}

/// Banner beside a post, with a photograph over a color, between two rods.
fn banner(b: &mut Builder, p: &Palette, d: Vec3, out: [f32; 2], v: [f32; 2], c: Color, fine: bool) {
    let at = |r: f32, z: f32| d * r + Vec3::Z * z;
    let mid = v[0] + (v[1] - v[0]) * 0.55;
    let ends = |z: f32| out.map(|r| at(r, z));
    cloth(b, p.painted(c), ends(v[0]), mid - v[0]);
    cloth(b, p.painted(SEPIA), ends(mid), v[1] - mid);
    for z in [v[0] - 0.03, v[1] + 0.02] {
        b.tube(
            p.painted(BLACK),
            at(0.03, z),
            at(out[1], z),
            0.014,
            0.014,
            4,
            false,
        );
    }
    if !fine {
        return;
    }
    let wide = out[1] - out[0];
    for side in [-1.0, 1.0] {
        let f = Frame::facing(
            at((out[0] + out[1]) / 2.0, 0.0),
            d.y.atan2(d.x) + side * FRAC_PI_2,
        );
        old_street(b, p, &f, wide, [mid, v[1]]);
        let low = mid - v[0];
        let word = |v| [0.0, v, 0.0];
        let size = wide * 0.32;
        let style = Text::new(Font::Sans, size, WHITE);
        let line = v[0] + low * 0.45;
        p.write_within(b, &f, style, word(line), wide * 0.8, "DOWN");
        p.write_within(b, &f, style, word(line - size * 1.3), wide * 0.8, "TOWN");
        let white = p.painted(WHITE);
        b.disc(
            white,
            f.at(0.0, v[0] + low * 0.8, 0.004),
            f.n,
            wide * 0.1,
            12,
        );
        let rule = v[0] + low * 0.1;
        b.rect(white, &f, -wide * 0.3, wide * 0.3, rule, rule + 0.02, 0.004);
    }
}

/// Buildings of an old photograph, `wide` around the middle of the frame.
fn old_street(b: &mut Builder, p: &Palette, f: &Frame, wide: f32, [low, high]: [f32; 2]) {
    let [wall, dark, pale] = [0x8a6c4c, 0x4a3828, 0xc6ab88].map(|c| p.painted(rgb(c)));
    let mut area = |s: Skin, u: [f32; 2], v: [f32; 2], d: f32| {
        let u = u.map(|u| (u - 0.5) * wide);
        let v = v.map(|v| low + (high - low) * v);
        b.rect(s, f, u[0], u[1], v[0], v[1], d);
    };
    area(pale, [0.0, 1.0], [0.0, 0.12], 0.004);
    for (from, to, top) in [(0.0, 0.62, 0.86), (0.62, 1.0, 0.6)] {
        area(wall, [from, to], [0.12, top], 0.004);
        area(dark, [from, to], [top - 0.05, top], 0.007);
        area(dark, [from + 0.04, to - 0.04], [0.14, 0.27], 0.007);
        let n = if top > 0.7 { 3 } else { 2 };
        let bay = (to - from) / n as f32;
        for i in 0..n {
            let u = from + bay * (i as f32 + 0.5);
            for v in [0.34f32, 0.6].into_iter().filter(|v| v + 0.2 < top) {
                area(dark, [u - bay * 0.22, u + bay * 0.22], [v, v + 0.15], 0.007);
            }
        }
    }
}

/// Post with globes around the one on top: four, or two with banners below.
pub(super) fn globes(b: &mut Builder, p: &Palette, banners: bool, fine: bool) {
    const ARM: f32 = 4.45;
    const OUT: f32 = 0.65;
    let s = p.painted(BLACK);
    let n = if fine { 12 } else { 5 };
    let post = [
        (0.2, 0.0),
        (0.2, 0.06),
        (0.14, 0.12),
        (0.13, 0.75),
        (0.085, 0.82),
        (0.07, 2.9),
        (0.06, ARM),
        (0.05, 5.05),
    ];
    b.lathe(s, Vec3::ZERO, &post, n);
    let arms = [Vec3::Y, Vec3::NEG_Y, Vec3::X, Vec3::NEG_X];
    for d in &arms[..if banners { 2 } else { 4 }] {
        let end = *d * OUT + Vec3::Z * ARM;
        b.tube(s, Vec3::Z * ARM, end, 0.035, 0.03, n.min(8), true);
        b.tube(
            s,
            end - Vec3::Z * 0.06,
            end + Vec3::Z * 0.12,
            0.03,
            0.04,
            n.min(8),
            true,
        );
        globe(b, p, end + Vec3::Z * 0.36, fine);
    }
    globe(b, p, Vec3::Z * 5.28, fine);
    if banners {
        for (d, c) in [(Vec3::Y, MAGENTA), (Vec3::NEG_Y, GREEN)] {
            banner(b, p, d, [0.1, 0.55], [2.75, 4.2], c, fine);
        }
    }
}

/// Points around a post from the height `v[0]` to `v[1]`, `n` for each turn.
fn coil(r: f32, v: [f32; 2], turns: u32, n: u32) -> impl Iterator<Item = Vec3> {
    let all = turns * n;
    (0..=all).map(move |i| {
        let out = Vec2::from_angle(i as f32 / n as f32 * TAU) * r;
        out.extend(v[0] + (v[1] - v[0]) * i as f32 / all as f32)
    })
}

/// Fir and a red bow, for `globes`.
pub(super) fn garland(b: &mut Builder, p: &Palette, fine: bool) {
    let fir = p.painted(rgb(0x27452c));
    let (n, sides) = if fine { (10, 7) } else { (5, 3) };
    let path: Vec<Vec3> = coil(0.13, [0.75, 3.3], 4, n).collect();
    b.pipe(fir, &path, 0.075, sides);
    if fine {
        // Twigs which break the outline.
        for (i, q) in coil(0.13, [0.75, 3.3], 4, 26).enumerate() {
            let turn = Vec2::from_angle(i as f32 * 2.4);
            let out = q.truncate().normalize_or_zero();
            let tip = (out * turn.x * 0.12).extend(turn.y * 0.12);
            b.tube(fir, q, q + tip, 0.02, 0.004, 3, false);
        }
    }
    let red = p.painted(rgb(0xb5202a));
    for y in [-1.0f32, 1.0] {
        let knot = Vec3::new(0.2, 0.0, 3.25);
        let at = |a: f32, z: f32| knot + Vec3::new(0.03, y * a, z);
        let loops = [knot, at(0.2, 0.13), at(0.22, -0.02)];
        let tail = [knot, at(0.08, -0.5), at(0.17, -0.46)];
        for t in [loops, tail] {
            b.tri(red, t);
            b.tri(red, [t[0], t[2], t[1]]);
        }
    }
}

/// Radius of the trunk inside `lights`.
pub(super) const TRUNK: f32 = 0.16;

/// String of small lights around a trunk.
pub(super) fn lights(b: &mut Builder, p: &Palette, fine: bool) {
    const SPAN: [f32; 2] = [0.2, 2.7];
    let lamp = p.lamp(Lamp::Warm);
    if fine {
        let cord: Vec<Vec3> = coil(TRUNK, SPAN, 14, 12).collect();
        b.pipe(p.painted(rgb(0x1d2a20)), &cord, 0.005, 3);
    }
    // Fewer and larger from afar, or the lamps would fall between pixels.
    let (turns, n, r) = if fine { (14, 8, 0.011) } else { (6, 5, 0.022) };
    for q in coil(TRUNK + r, SPAN, turns, n) {
        b.cuboid(lamp, q - Vec3::splat(r), q + Vec3::splat(r));
    }
}

/// Bike rack: a black pipe in an arch.
pub(super) fn hoop(b: &mut Builder, p: &Palette, fine: bool) {
    const R: f32 = 0.36;
    let n = if fine { 12 } else { 4 };
    let arch = (0..=n).map(|i| {
        let (sin, cos) = (std::f32::consts::PI * i as f32 / n as f32).sin_cos();
        Vec3::new(0.0, -cos * R, 0.52 + sin * R)
    });
    let feet = [-R, R].map(|y| Vec3::new(0.0, y, 0.0));
    let path: Vec<Vec3> = [feet[0]].into_iter().chain(arch).chain([feet[1]]).collect();
    b.pipe(p.painted(BLACK), &path, 0.028, if fine { 8 } else { 4 });
}

/// Flexible post on a black foot.
pub(super) fn median_post(b: &mut Builder, p: &Palette, fine: bool) {
    let n = if fine { 12 } else { 4 };
    b.lathe(
        p.painted(BLACK),
        Vec3::ZERO,
        &[(0.11, 0.0), (0.1, 0.05), (0.0, 0.06)],
        n,
    );
    let yellow = p.sheeted(rgb(0xe8d21c));
    b.tube(
        yellow,
        Vec3::Z * 0.05,
        Vec3::Z * 1.25,
        0.045,
        0.045,
        n,
        true,
    );
}

/// Fluted post with one globe, on the courthouse lawn.
pub(super) fn single(b: &mut Builder, p: &Palette, fine: bool) {
    let post = [
        (0.2, 0.0),
        (0.2, 0.08),
        (0.13, 0.2),
        (0.12, 0.7),
        (0.07, 0.85),
        (0.06, 3.35),
        (0.1, 3.4),
        (0.04, 3.46),
    ];
    b.lathe(
        p.painted(BLACK),
        Vec3::ZERO,
        &post,
        if fine { 12 } else { 5 },
    );
    globe(b, p, Vec3::Z * 3.7, fine);
}

/// Four pipes on a pier of buff stone, with two globes and banners or
/// flowerpots.
pub(super) fn column(b: &mut Builder, p: &Palette, tall: bool, pots: bool, fine: bool) {
    let (pier, top) = if tall { (1.55, 7.9) } else { (1.15, 5.9) };
    let stone = Skin::new(Surface::Stone.into(), rgb(0xf0dcb8));
    let foot = [
        (0.42, -0.15),
        (0.42, pier - 0.07),
        (0.45, pier - 0.07),
        (0.45, pier),
        (0.18, pier + 0.09),
        (0.0, pier + 0.09),
    ];
    b.lathe(stone, Vec3::ZERO, &foot, 8);
    let s = p.painted(BLACK);
    let n = if fine { 10 } else { 4 };
    for i in 0..4 {
        let a = (i as f32 + 0.5) * FRAC_PI_2;
        let at = Vec3::new(a.cos(), a.sin(), 0.0) * 0.095;
        let end = top - 0.22 * (i % 2) as f32;
        b.tube(
            s,
            at + Vec3::Z * pier,
            at + Vec3::Z * end,
            0.062,
            0.055,
            n,
            true,
        );
    }
    for z in [pier + 1.35, pier + 2.85, top - 0.6] {
        b.tube(
            s,
            Vec3::Z * z,
            Vec3::Z * (z + 0.07),
            0.17,
            0.17,
            n.max(8),
            true,
        );
    }
    b.tube(
        s,
        Vec3::Z * top,
        Vec3::Z * (top + 0.12),
        0.05,
        0.05,
        n,
        false,
    );
    b.sphere(
        p.painted(rgb(0xe6e6e2)),
        Vec3::Z * (top + 0.2),
        0.1,
        n.max(6),
    );
    for (d, c) in [
        (Vec3::Y, BLUE),
        (Vec3::NEG_Y, MAGENTA),
        (Vec3::X, ORANGE),
        (Vec3::NEG_X, GREEN),
    ] {
        if !pots {
            banner(b, p, d, [0.17, 0.72], [pier + 1.45, top - 0.65], c, fine);
            continue;
        }
        let out = Vec3::Z * 3.3;
        b.tube(s, out, out + d * 0.42, 0.025, 0.025, 4, false);
        let clay = p.painted(rgb(0xb07a4a));
        let bowl = [
            (0.0, 0.0),
            (0.12, 0.0),
            (0.2, 0.26),
            (0.23, 0.26),
            (0.23, 0.32),
            (0.0, 0.31),
        ];
        for side in [-0.24, 0.24] {
            let at = out + d * 0.45 + Vec3::Z.cross(d) * side - Vec3::Z * 0.06;
            b.lathe(clay, at, &bowl, if fine { 14 } else { 6 });
        }
    }
    for d in [Vec3::new(0.7, 0.7, 0.0), Vec3::new(-0.7, -0.7, 0.0)] {
        let end = d * 0.62 + Vec3::Z * (pier + 2.7);
        b.tube(s, Vec3::Z * end.z, end, 0.03, 0.03, n.min(6), true);
        b.tube(s, end, end + Vec3::Z * 0.12, 0.03, 0.05, n.min(6), true);
        globe(b, p, end + Vec3::Z * 0.34, fine);
    }
}

/// Wood slats across black legs.
pub(super) fn slats(b: &mut Builder, p: &Palette, half: f32, back: bool, fine: bool) {
    let wood = Skin::new(Surface::WoodPlanks.into(), rgb(0xffdca0));
    let s = p.painted(BLACK);
    let f = Frame::facing(Vec3::ZERO, 0.0);
    // Depth and height of the front edge, and the lean.
    let slat = |b: &mut Builder, d: f32, v: f32, lean: f32| {
        let (sin, cos) = lean.sin_cos();
        let g = Frame {
            o: f.at(0.0, v, d),
            up: f.up * sin - f.n * cos,
            n: f.up * cos + f.n * sin,
            ..f
        };
        b.bar(wood, &g, -half, half, 0.0, 0.085, 0.0, 0.035, 0);
    };
    let seat = if back { 5 } else { 6 };
    if fine {
        for i in 0..seat {
            slat(b, 0.24 - 0.1 * i as f32, 0.41, 0.0);
        }
        for i in 0..if back { 4 } else { 0 } {
            let t = i as f32 * 0.105;
            slat(b, -0.26 - t * 0.22, 0.53 + t * 0.976, 1.35);
        }
    } else {
        let depth = 0.1 * seat as f32;
        b.bar(
            wood,
            &f.shelf(0.0, 0.41, 0.0),
            -half,
            half,
            -0.24,
            depth - 0.24,
            0.0,
            0.035,
            0,
        );
        if back {
            let q = [
                f.at(-half, 0.53, -0.26),
                f.at(half, 0.53, -0.26),
                f.at(half, 0.94, -0.37),
                f.at(-half, 0.94, -0.37),
            ];
            b.quad(wood, q);
            b.quad(wood, [q[1], q[0], q[3], q[2]]);
        }
    }
    for u in [-0.7 * half, 0.7 * half] {
        let g = f.moved(u, 0.0, 0.0);
        b.bar(s, &g, -0.035, 0.035, 0.0, 0.41, -0.05, 0.03, 0);
        b.bar(s, &g, -0.035, 0.035, 0.36, 0.41, -0.26, 0.24, 0);
        if back {
            b.pipe(
                s,
                &[g.at(0.0, 0.38, -0.27), g.at(0.0, 0.96, -0.41)],
                0.03,
                4,
            );
        }
    }
}

/// Column of posters under a sign band and a green dome.
pub(super) fn posters(b: &mut Builder, p: &Palette, fine: bool) {
    let n = if fine { 24 } else { 8 };
    let black = p.painted(BLACK);
    b.lathe(
        black,
        Vec3::ZERO,
        &[(0.62, 0.0), (0.62, 0.22), (0.55, 0.28)],
        n,
    );
    let paper = [
        rgb(0xe8e4da),
        rgb(0xb8402f),
        rgb(0xd8b84a),
        rgb(0x3f6a8c),
        rgb(0xd9d2c0),
        rgb(0x46505a),
    ];
    for i in 0..n {
        let [a, z] = [i, i + 1].map(|k| k as f32 / n as f32 * TAU);
        let at = |t: f32, v: f32| Vec3::new(t.cos() * 0.55, t.sin() * 0.55, v);
        for (k, v) in [(0, [0.28, 0.92]), (1, [0.92, 1.5]), (2, [1.5, 2.2])] {
            let c = paper[(i as usize / 2 * 5 + k * 2 + i as usize / 6) % paper.len()];
            b.quad(
                p.painted(c),
                [at(a, v[0]), at(z, v[0]), at(z, v[1]), at(a, v[1])],
            );
        }
    }
    b.lathe(black, Vec3::Z * 2.2, &[(0.55, 0.0), (0.55, 0.16)], n);
    let band = Vec3::Z * 2.36;
    b.lathe(black, band, &[(0.0, 0.0), (0.92, 0.0), (0.95, 0.03)], n);
    b.lathe(
        p.painted(rgb(0xd6d8d2)),
        band,
        &[(0.95, 0.03), (0.95, 0.33)],
        n,
    );
    b.lathe(black, band, &[(0.95, 0.33), (0.92, 0.36), (0.0, 0.38)], n);
    let dome = [
        (0.6, 0.0),
        (0.6, 0.08),
        (0.5, 0.12),
        (0.57, 0.24),
        (0.55, 0.36),
        (0.4, 0.5),
        (0.18, 0.57),
        (0.05, 0.6),
        (0.0, 0.7),
    ];
    b.lathe(p.painted(DOME), band + Vec3::Z * 0.36, &dome, n);
}

/// Bars around the trunk of a young tree, wider at the top.
pub(super) fn guard(b: &mut Builder, p: &Palette) {
    let at = |i: u32, r: f32, z: f32| {
        let a = i as f32 / 8.0 * TAU;
        Vec3::new(a.cos() * r, a.sin() * r, z)
    };
    for i in 0..8 {
        p.pickets(
            b,
            BLACK,
            [at(i, 0.26, 0.05), at(i + 1, 0.26, 0.05)],
            1.5,
            0.1,
        );
    }
    for (r, z) in [(0.27, 0.1), (0.27, 0.85), (0.27, 1.5)] {
        let ring = [(r, -0.02), (r + 0.015, -0.02), (r + 0.015, 0.02), (r, 0.02)];
        b.lathe(p.painted(BLACK), Vec3::Z * z, &ring, 8);
    }
}

/// Wide smooth planter, taller than a seat.
pub(super) fn urn(b: &mut Builder, p: &Palette, dark: bool, fine: bool) {
    let s = p.painted(if dark { rgb(0x4b4a49) } else { rgb(0xb49a80) });
    let side = [
        (0.4, 0.0),
        (0.5, 0.35),
        (0.58, 0.75),
        (0.62, 1.05),
        (0.57, 1.07),
        (0.55, 0.96),
    ];
    b.lathe(s, Vec3::ZERO, &side, if fine { 24 } else { 8 });
    b.disc(Surface::Mulch, Vec3::Z * 0.96, Vec3::Z, 0.55, 12);
}

/// Trash and recycling side by side in a black case.
pub(super) fn bins(b: &mut Builder, p: &Palette, fine: bool) {
    let s = p.painted(BLACK);
    let f = Frame::facing(Vec3::ZERO, 0.0);
    b.bar(s, &f, -0.62, 0.62, 0.0, 1.15, -0.3, 0.3, 0);
    let g = f.moved(0.0, 0.0, 0.302);
    for (u, c) in [(-0.31, rgb(0x2f8a6a)), (0.31, rgb(0x2f7fa8))] {
        let label = Frame {
            o: f.at(u, 1.15, -0.05),
            ..f
        };
        b.bar(p.painted(c), &label, -0.24, 0.24, 0.0, 0.3, 0.0, 0.03, 0);
        if fine {
            b.rect(p.void, &g, u - 0.2, u + 0.2, 0.86, 1.02, 0.0);
            b.rect(
                p.painted(rgb(0x8d8a82)),
                &g,
                u - 0.26,
                u + 0.26,
                0.12,
                0.76,
                0.0,
            );
        }
    }
}

const DIAL: f32 = 2.78;

/// The National State Bank's clock, with dials to both sides.
pub(super) fn clock(b: &mut Builder, p: &Palette, fine: bool) {
    let s = p.painted(BLACK);
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let mut step = |w: f32, v: [f32; 2]| b.bar(s, &f, -w, w, v[0], v[1], -w, w, 0);
    step(0.27, [0.0, 0.14]);
    step(0.21, [0.14, 1.12]);
    step(0.25, [1.12, 1.2]);
    step(0.2, [2.15, 2.25]);
    step(0.33, [2.25, 2.34]);
    b.tube(s, Vec3::Z * 1.2, Vec3::Z * 2.2, 0.12, 0.1, 12, false);
    b.bar(s, &f, -0.4, 0.4, 2.34, 3.72, -0.24, 0.24, 0);
    let roof = [
        (0.62, 0.0),
        (0.62, 0.06),
        (0.4, 0.16),
        (0.16, 0.36),
        (0.07, 0.42),
        (0.07, 0.5),
    ];
    b.lathe(s, Vec3::Z * 3.72, &roof, if fine { 16 } else { 6 });
    b.sphere(s, Vec3::Z * 4.32, 0.13, if fine { 12 } else { 6 });
    for g in [f, f.flipped()] {
        let g = g.moved(0.0, 0.0, 0.244);
        b.rect(p.lamp(Lamp::Warm), &g, -0.31, 0.31, 3.15, 3.62, 0.0);
        b.rect(p.painted(rgb(0xcf8a52)), &g, -0.33, 0.33, 2.45, 3.08, 0.0);
        dial(b, p, &g, DIAL, 0.29, fine);
        if !fine {
            continue;
        }
        let style = Text {
            font: Font::Poster,
            height: 0.105,
            color: BLACK,
            align: Align::Center,
            ink: Ink::Paint,
            over: None,
            track: 0.0,
            stretch: 1.0,
            slant: 0.0,
        };
        for (v, word) in [(3.48, "NATIONAL"), (3.335, "STATE"), (3.19, "BANK")] {
            p.write_within(b, &g, style, [0.0, v, 0.004], 0.54, word);
        }
    }
}

/// A white dial with twelve marks, `v` over the foot of the frame.
fn dial(b: &mut Builder, p: &Palette, g: &Frame, v: f32, r: f32, fine: bool) {
    let sides = if fine { 28 } else { 10 };
    b.disc(p.painted(rgb(0xf4efdf)), g.at(0.0, v, 0.004), g.n, r, sides);
    if !fine {
        return;
    }
    let k = r / 0.29;
    for i in 0..12 {
        let a = i as f32 / 12.0 * TAU;
        let at = |r: f32| Vec2::from_angle(a) * r * k;
        let (m, side) = (at(0.235), at(0.012).perp());
        let q = [
            m - at(0.03) - side,
            m + at(0.03) - side,
            m + at(0.03) + side,
            m - at(0.03) + side,
        ];
        b.quad(p.painted(BLACK), q.map(|q| g.at(q.x, v + q.y, 0.007)));
    }
}

const BOX_DIAL: f32 = 7.6;

/// The clock on the north wall of 1200 Pearl Street, over the point below.
pub(super) fn box_clock(b: &mut Builder, p: &Palette, fine: bool) {
    let s = p.painted(BLACK);
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let [low, high] = [BOX_DIAL - 0.62, BOX_DIAL + 0.62];
    b.bar(s, &f, -0.56, 0.56, low, high, -0.32, 0.32, 0);
    b.bar(s, &f, -0.62, 0.62, high, high + 0.07, -0.38, 0.38, 0);
    b.bar(s, &f, -0.65, 0.65, low - 0.08, low, -0.08, 0.08, 0);
    for g in [f, f.flipped()] {
        let g = g.moved(0.0, 0.0, 0.32);
        let rim = p.painted(rgb(0xb08d57));
        let sides = if fine { 28 } else { 10 };
        b.disc(rim, g.at(0.0, BOX_DIAL, 0.002), g.n, 0.5, sides);
        dial(b, p, &g, BOX_DIAL, 0.46, fine);
    }
}

/// Hands of the clock which stands at `at`.
pub(super) fn wind(s: &mut Site, item: Item, at: Vec3, heading: f32) {
    let (v, out, reach) = match item {
        Item::StreetClock => (DIAL, 0.256, 0.22),
        Item::BoxClock => (BOX_DIAL, 0.332, 0.36),
        _ => return,
    };
    let f = Frame::facing(s.local(at), heading);
    let hands = Style::Hands {
        reach,
        shape: Shape::Bar,
        skin: s.lib.palette.painted(rgb(0x17181a)),
    };
    let faces = [f, f.flipped()].map(|f| f.moved(0.0, v, out));
    s.clock(faces.into(), hands);
}
