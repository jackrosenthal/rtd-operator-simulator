//! Kiosks, statues, and stones of Pearl Street in Boulder.

use std::f32::consts::{FRAC_PI_2, TAU};

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::items::BLACK;
use crate::kit::{Builder, Color, Frame, Skin, polygon, rgb, skip};
use crate::palette::{Glass, Lamp, Palette};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kiosk {
    Blue,
    Red,
    /// Eight sides, longer along +x.
    Long,
    Six,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Animal {
    Snail,
    Rabbit,
    Beaver,
    Frog,
}

const BRONZE: Color = rgb(0x4c3d2c);
const MARBLE: Color = rgb(0xe9e6de);

/// Counterclockwise corners of a rectangle, with its corners cut by `cut`.
fn plan([x, y]: [f32; 2], cut: f32) -> Vec<Vec2> {
    if cut == 0.0 {
        return [(-x, -y), (x, -y), (x, y), (-x, y)].map(Vec2::from).into();
    }
    let [a, b] = [x - cut, y - cut];
    [
        (-a, -y),
        (a, -y),
        (x, -b),
        (x, b),
        (a, y),
        (-a, y),
        (-x, b),
        (-x, -b),
    ]
    .map(Vec2::from)
    .into()
}

/// Metal between two rings at heights, with seams that run up the slope.
fn roof(b: &mut Builder, s: Skin, low: (&[Vec2], f32), high: (&[Vec2], f32), fine: bool) {
    for i in 0..low.0.len() {
        let j = (i + 1) % low.0.len();
        let [a, z] = [i, j].map(|i| low.0[i].extend(low.1));
        let [d, c] = [i, j].map(|i| high.0[i].extend(high.1));
        let len = a.distance(z);
        if len < 0.01 {
            continue;
        }
        b.quad(s, [a, z, c, d]);
        if !fine {
            continue;
        }
        let r = (z - a) / len;
        let foot = a + r * (d - a).dot(r);
        let (from, to) = ((d - a).dot(r), (c - a).dot(r));
        let slope = d - foot;
        let up = r.cross(slope).normalize_or(Vec3::Z);
        let n = (len / 0.55).round().max(1.0) as u32;
        for k in 0..=n {
            let u = len * k as f32 / n as f32;
            let part = if u < from {
                u / from
            } else if u > to {
                (len - u) / (len - to)
            } else {
                1.0
            };
            let low = a + r * u;
            let high = low + slope * part;
            let (w, h) = (r * 0.018, up * 0.045);
            if part > 0.05 {
                b.quad(s, [low - w, low + w + h, high + w + h, high - w]);
                b.quad(s, [low - w + h, low + w, high + w, high - w + h]);
            }
        }
    }
}

/// Windows over a low wall, between posts.
fn walls(b: &mut Builder, p: &Palette, ring: &[Vec2], v: [f32; 4], paint: Color, fine: bool) {
    let s = p.painted(paint);
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let len = a.distance(z);
        let f = Frame::wall(a.extend(0.0), z.extend(0.0));
        b.rect(s, &f, 0.0, len, v[0], v[1], 0.0);
        b.rect(s, &f, 0.0, len, v[2], v[3], 0.0);
        let n = (len / 1.25).round().max(1.0);
        let cells = [Vec2::new(len.max(2.0), 2.8), Vec2::ZERO];
        p.panes(b, &f, Glass::Home, [0.0, len, v[1], v[2]], -0.02, cells);
        if !fine {
            continue;
        }
        for k in 0..=n as u32 {
            let u = (len - 0.1) * k as f32 / n + 0.05;
            b.bar(
                s,
                &f,
                u - 0.07,
                u + 0.07,
                v[1],
                v[2],
                -0.02,
                0.05,
                skip::BACK,
            );
        }
        b.bar(s, &f, 0.0, len, v[1] - 0.06, v[1], 0.0, 0.09, skip::BACK);
    }
}

pub(super) fn kiosk(b: &mut Builder, p: &Palette, kind: Kiosk, fine: bool) {
    let grown = |ring: &[Vec2], k: f32| -> Vec<Vec2> { ring.iter().map(|q| *q * k).collect() };
    let (eaves, metal, paint) = match kind {
        Kiosk::Blue => (plan([3.7, 3.7], 0.0), rgb(0x4279b4), rgb(0xe8e6e0)),
        Kiosk::Red => (plan([3.8, 3.8], 2.22), rgb(0xb4564e), rgb(0xa23f36)),
        Kiosk::Long => (plan([6.6, 3.9], 2.2), rgb(0xa3b2b5), rgb(0xd9d2c2)),
        Kiosk::Six => {
            let ring = (0..6).map(|i| Vec2::from_angle(i as f32 / 6.0 * TAU) * 1.95);
            (ring.collect(), rgb(0x4d5254), rgb(0x3d4144))
        }
    };
    let s = Skin::new(p.satin, metal);
    let small = kind == Kiosk::Six;
    let eave = if small { 2.2 } else { 2.75 };
    let inside = match kind {
        Kiosk::Blue => plan([2.75, 2.75], 0.8),
        Kiosk::Red => plan([2.75, 2.75], 1.6),
        Kiosk::Long => plan([5.5, 2.8], 1.6),
        Kiosk::Six => grown(&eaves, 0.72),
    };
    walls(
        b,
        p,
        &inside,
        [0.0, 0.95, eave - 0.45, eave + 0.1],
        paint,
        fine,
    );
    b.floor(p.painted(rgb(0xd8d6cf)), &polygon(&eaves), eave, false);
    b.band(p.painted(metal), &eaves, eave, eave + 0.14);
    let from = eave + 0.14;
    if small {
        let tip = grown(&eaves, 0.02);
        roof(b, s, (&eaves, from), (&tip, 3.05), fine);
        return;
    }
    let neck = match kind {
        Kiosk::Blue => plan([1.3, 1.3], 0.0),
        Kiosk::Red => plan([1.45, 1.45], 0.85),
        _ => plan([1.7, 1.6], 0.0),
    };
    // The upper ring needs a corner for each corner below.
    let shoulder: Vec<Vec2> = if neck.len() == eaves.len() {
        neck.clone()
    } else {
        plan([3.4, 1.2], 0.6)
    };
    let up = from + 1.05;
    roof(b, s, (&eaves, from), (&shoulder, up), fine);
    if neck.len() != eaves.len() {
        b.floor(s, &polygon(&shoulder), up, true);
    }
    let trim = if kind == Kiosk::Red {
        rgb(0xe6dfd2)
    } else {
        paint
    };
    walls(
        b,
        p,
        &neck,
        [up - 0.1, up + 0.12, up + 0.62, up + 0.75],
        trim,
        fine,
    );
    let wide = grown(&neck, 1.32);
    let top = up + 0.75;
    b.floor(p.painted(trim), &polygon(&wide), top, false);
    b.band(p.painted(metal), &wide, top, top + 0.08);
    let mid = grown(&neck, 0.62);
    roof(b, s, (&wide, top + 0.08), (&mid, top + 0.5), fine);
    roof(
        b,
        s,
        (&mid, top + 0.5),
        (&grown(&neck, 0.03), top + 1.15),
        fine,
    );
    b.sphere(p.painted(metal), Vec3::Z * (top + 1.2), 0.09, 8);
}

/// Ellipsoid whose long axis `r.x` points along `heading` and up by `pitch`.
fn blob(
    b: &mut Builder,
    s: Skin,
    c: [f32; 3],
    r: [f32; 3],
    [heading, pitch]: [f32; 2],
    fine: bool,
) {
    let n: u32 = if fine { 14 } else { 6 };
    let turn = glam::Quat::from_rotation_z(heading) * glam::Quat::from_rotation_y(-pitch);
    let (c, r) = (Vec3::from(c), Vec3::from(r));
    let at = |i: u32, k: u32| {
        let (a, e) = (i as f32 / n as f32 * TAU, k as f32 / n as f32 * TAU);
        Vec3::new(e.sin() * a.cos(), e.sin() * a.sin(), -e.cos())
    };
    let rows = n / 2;
    let mut corners = Vec::new();
    for k in 0..=rows {
        for i in 0..=n {
            let d = at(i, k);
            let normal = turn * (d / r).normalize();
            let along = turn * Vec3::Y;
            let uv = Vec2::new(i as f32, k as f32) * 0.05;
            corners.push(b.vertex(c + turn * (d * r), normal, along.extend(1.0), uv, s.color));
        }
    }
    for k in 0..rows {
        for i in 0..n {
            let q = (k * (n + 1) + i) as usize;
            let up = q + n as usize + 1;
            let [a, z, y, x] = [q, q + 1, up + 1, up].map(|q| corners[q]);
            b.indices(s.mat, &[a, z, y, a, y, x]);
        }
    }
}

/// Animals to climb on, which face +x.
pub(super) fn animal(b: &mut Builder, p: &Palette, kind: Animal, fine: bool) {
    let white = Skin::new(Surface::Plaster.into(), MARBLE);
    let bronze = Skin::new(p.satin, BRONZE);
    let mut add = |s, c, r, turn| blob(b, s, c, r, turn, fine);
    match kind {
        Animal::Snail => {
            add(white, [0.0, 0.0, 0.1], [0.55, 0.17, 0.12], [0.0, 0.0]);
            add(white, [-0.12, 0.0, 0.42], [0.36, 0.2, 0.36], [0.0, 0.0]);
            add(white, [-0.12, 0.0, 0.42], [0.24, 0.25, 0.24], [0.0, 0.0]);
            add(white, [-0.12, 0.0, 0.42], [0.12, 0.29, 0.12], [0.0, 0.0]);
            add(white, [0.44, 0.0, 0.32], [0.27, 0.11, 0.1], [0.0, 1.1]);
            for y in [-0.07, 0.07] {
                add(white, [0.57, y, 0.62], [0.16, 0.035, 0.035], [0.0, 1.3]);
            }
        }
        Animal::Rabbit => {
            add(white, [-0.08, 0.0, 0.3], [0.45, 0.28, 0.32], [0.0, 0.25]);
            add(white, [0.3, 0.0, 0.46], [0.22, 0.17, 0.18], [0.0, 0.0]);
            for y in [-0.09, 0.09] {
                add(white, [0.05, y, 0.62], [0.28, 0.07, 0.05], [0.0, 0.1]);
                add(white, [0.32, y, 0.1], [0.2, 0.07, 0.09], [0.0, 0.0]);
            }
        }
        Animal::Beaver => {
            add(bronze, [-0.1, 0.0, 0.26], [0.52, 0.3, 0.29], [0.0, -0.1]);
            add(bronze, [0.42, 0.0, 0.18], [0.24, 0.17, 0.16], [0.0, -0.1]);
            add(bronze, [-0.74, 0.05, 0.2], [0.3, 0.15, 0.035], [2.9, 0.35]);
            for y in [-0.12, 0.12] {
                add(bronze, [0.36, y, 0.32], [0.05, 0.03, 0.05], [0.0, 0.0]);
                add(bronze, [0.3, y * 1.7, 0.05], [0.14, 0.07, 0.05], [0.0, 0.0]);
            }
        }
        Animal::Frog => {
            add(bronze, [0.0, 0.0, 0.32], [0.5, 0.25, 0.2], [0.0, 0.6]);
            add(bronze, [0.33, 0.0, 0.55], [0.22, 0.2, 0.12], [0.0, 0.35]);
            for y in [-1.0, 1.0] {
                add(
                    bronze,
                    [0.27, 0.11 * y, 0.67],
                    [0.07, 0.07, 0.07],
                    [0.0, 0.0],
                );
                add(
                    bronze,
                    [-0.2, 0.3 * y, 0.16],
                    [0.32, 0.1, 0.14],
                    [0.3 * y, 0.3],
                );
                add(
                    bronze,
                    [0.05, 0.4 * y, 0.05],
                    [0.24, 0.07, 0.05],
                    [0.4 * y, 0.0],
                );
                add(
                    bronze,
                    [0.33, 0.22 * y, 0.2],
                    [0.24, 0.05, 0.05],
                    [0.2 * y, -1.2],
                );
            }
        }
    }
}

/// Bugling bull elk in bronze, which faces +x, on a dark plate.
pub(super) fn elk(b: &mut Builder, p: &Palette, fine: bool) {
    let s = Skin::new(p.satin, rgb(0x4a3527));
    let n = if fine { 8 } else { 4 };
    b.cuboid(
        p.painted(BLACK),
        Vec3::new(-1.3, -0.5, -0.1),
        Vec3::new(1.2, 0.5, 0.05),
    );
    let mut add = |c, r, turn| blob(b, s, c, r, turn, fine);
    add([-0.05, 0.0, 1.42], [0.95, 0.3, 0.38], [0.0, 0.03]);
    add([0.55, 0.0, 1.4], [0.45, 0.31, 0.46], [0.0, 0.3]);
    add([-0.75, 0.0, 1.45], [0.4, 0.29, 0.36], [0.0, 0.0]);
    add([0.98, 0.0, 1.85], [0.52, 0.2, 0.27], [0.0, 0.85]);
    add([1.42, 0.0, 2.2], [0.3, 0.12, 0.13], [0.0, 0.25]);
    add([1.68, 0.0, 2.27], [0.16, 0.08, 0.08], [0.0, 0.3]);
    let mut leg = |hip: [f32; 3], knee: [f32; 3], hoof: [f32; 3]| {
        let [a, k, z] = [hip, knee, hoof].map(Vec3::from);
        b.tube(s, a, k, 0.15, 0.065, n, true);
        b.tube(s, k, z + Vec3::Z * 0.1, 0.06, 0.045, n, true);
        b.tube(s, z + Vec3::Z * 0.1, z, 0.05, 0.08, n, true);
    };
    leg([0.6, 0.16, 1.2], [0.85, 0.16, 0.85], [0.62, 0.16, 0.45]);
    leg([0.55, -0.16, 1.2], [0.6, -0.16, 0.65], [0.62, -0.16, 0.05]);
    leg([-0.8, 0.16, 1.3], [-0.95, 0.16, 0.7], [-0.85, 0.16, 0.05]);
    leg(
        [-0.75, -0.16, 1.3],
        [-1.05, -0.16, 0.72],
        [-1.15, -0.16, 0.05],
    );
    for y in [-1.0f32, 1.0] {
        let at = |x: f32, out: f32, z: f32| Vec3::new(x, y * out, z);
        let beam = [
            at(1.28, 0.08, 2.32),
            at(1.05, 0.28, 2.6),
            at(0.65, 0.48, 2.75),
            at(0.2, 0.55, 2.72),
            at(-0.2, 0.45, 2.95),
        ];
        b.pipe(s, &beam, 0.032, n);
        for (from, to) in [
            (at(1.26, 0.1, 2.34), at(1.62, 0.26, 2.62)),
            (at(1.16, 0.19, 2.47), at(1.45, 0.4, 2.85)),
            (at(0.85, 0.38, 2.68), at(0.98, 0.5, 3.1)),
            (at(0.42, 0.52, 2.74), at(0.45, 0.62, 3.2)),
            (at(0.2, 0.55, 2.72), at(-0.1, 0.72, 3.05)),
        ] {
            b.tube(s, from, to, 0.026, 0.008, n, false);
        }
    }
}

/// Half of a split boulder on end, with the smooth face toward +x.
pub(super) fn monolith(b: &mut Builder, p: &Palette, fine: bool) {
    let rough = Skin::new(Surface::Rock.into(), rgb(0x9a8f92));
    let rows = [
        (0.0, 0.55, 0.62),
        (0.7, 0.62, 0.68),
        (1.5, 0.55, 0.6),
        (2.1, 0.42, 0.48),
        (2.4, 0.2, 0.26),
    ];
    let n: u32 = if fine { 9 } else { 5 };
    let at = |k: usize, i: u32| {
        let (z, back, half) = rows[k];
        let a = (i as f32 / n as f32 - 0.5) * std::f32::consts::PI;
        let bump = 1.0 + 0.07 * ((i * 7 + k as u32 * 5) % 4) as f32 - 0.1;
        Vec3::new(-a.cos() * back * bump, a.sin() * half * bump, z)
    };
    for k in 0..rows.len() - 1 {
        for i in 0..n {
            b.quad(
                rough,
                [at(k, i + 1), at(k, i), at(k + 1, i), at(k + 1, i + 1)],
            );
        }
        let face = [at(k, 0), at(k, n), at(k + 1, n), at(k + 1, 0)];
        b.quad(Skin::new(p.satin, rgb(0x8f7f70)), face);
    }
    let k = rows.len() - 1;
    for i in 1..n {
        b.tri(rough, [at(k, 0), at(k, i + 1), at(k, i)]);
    }
}

/// Union soldier on a tall gray stone.
pub(super) fn soldier(b: &mut Builder, p: &Palette, fine: bool) {
    let s = Skin::new(Surface::Granite.into(), rgb(0xf4f3f0));
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let mut step = |w: f32, v: [f32; 2]| b.bar(s, &f, -w, w, v[0], v[1], -w, w, skip::BOTTOM);
    step(1.05, [-0.2, 0.3]);
    step(0.78, [0.3, 0.62]);
    let ring = |w: f32| plan([w, w], 0.0);
    let taper = |b: &mut Builder, (w0, v0): (f32, f32), (w1, v1): (f32, f32)| {
        let (low, high) = (ring(w0), ring(w1));
        roof(b, s, (&low, v0), (&high, v1), false);
    };
    taper(b, (0.62, 0.62), (0.46, 2.95));
    taper(b, (0.46, 2.95), (0.3, 3.25));
    b.bar(s, &f, -0.3, 0.3, 3.2, 3.35, -0.3, 0.3, 0);
    let n = if fine { 12 } else { 6 };
    for y in [-0.1, 0.1] {
        let foot = Vec3::new(0.0, y, 3.35);
        b.tube(s, foot, foot + Vec3::Z * 0.7, 0.09, 0.1, n, false);
    }
    // Greatcoat with a cape, and a cap.
    let coat = [
        (0.27, 0.45),
        (0.24, 0.85),
        (0.3, 0.95),
        (0.27, 1.25),
        (0.12, 1.42),
        (0.07, 1.46),
    ];
    b.lathe(s, Vec3::Z * 3.35, &coat, n);
    b.sphere(s, Vec3::Z * 4.93, 0.125, n);
    b.lathe(
        s,
        Vec3::Z * 4.98,
        &[(0.15, 0.0), (0.13, 0.05), (0.11, 0.13), (0.0, 0.14)],
        n,
    );
    let rifle = [Vec3::new(0.24, 0.05, 3.38), Vec3::new(0.2, 0.0, 4.5)];
    b.tube(
        p.painted(rgb(0xb9bab8)),
        rifle[0],
        rifle[1],
        0.03,
        0.02,
        6,
        false,
    );
}

/// Tapered memorial stone.
pub(super) fn stele(b: &mut Builder) {
    let s = Skin::new(Surface::Granite.into(), rgb(0xe8e4da));
    let f = Frame::facing(Vec3::ZERO, 0.0);
    b.bar(s, &f, -0.8, 0.8, -0.2, 0.22, -0.45, 0.45, skip::BOTTOM);
    let (low, high) = (plan([0.24, 0.5], 0.0), plan([0.18, 0.38], 0.0));
    roof(b, s, (&low, 0.22), (&high, 1.8), false);
    b.floor(s, &polygon(&high), 1.8, true);
}

/// Fountain of cast stone: an eight-sided basin, a drum, and a pier.
pub(super) fn fountain(b: &mut Builder, p: &Palette, fine: bool) {
    let s = Skin::new(Surface::Stone.into(), rgb(0xfff0d4));
    let eight = |r: f32| plan([r, r], r * 0.586);
    let stand = |b: &mut Builder, r: f32, v0: f32, v1: f32| {
        b.band(s, &eight(r), v0, v1);
        b.floor(s, &polygon(&eight(r)), v1, true);
    };
    b.band(s, &eight(2.75), -0.2, 0.3);
    roof(b, s, (&eight(2.75), 0.3), (&eight(2.6), 0.34), false);
    b.band(s, &eight(2.6), 0.34, 0.6);
    roof(b, s, (&eight(2.6), 0.6), (&eight(2.3), 0.62), false);
    let mut inner = eight(2.3);
    inner.reverse();
    b.band(s, &inner, 0.3, 0.62);
    b.floor(p.glass(Glass::Dark), &polygon(&eight(2.35)), 0.42, true);
    stand(b, 1.45, 0.3, 0.68);
    stand(b, 1.25, 0.68, 1.4);
    let f = Frame::facing(Vec3::ZERO, 0.0);
    for i in 0..4 {
        let g = f.turned(i as f32 / 4.0 * TAU);
        let mut stone = |g: &Frame, w: f32, v: [f32; 2], d: [f32; 2]| {
            b.bar(
                s,
                g,
                -w,
                w,
                v[0],
                v[1],
                d[0],
                d[1],
                skip::BACK | skip::BOTTOM,
            );
        };
        stone(&g, 0.2, [0.3, 0.95], [2.25, 2.68]);
        stone(&g.turned(TAU / 8.0), 0.2, [0.3, 0.85], [2.3, 2.72]);
        stone(&g.turned(TAU / 8.0), 0.35, [0.68, 1.6], [0.6, 1.38]);
        stone(&g, 0.5, [1.4, 1.75], [0.0, 0.62]);
        stone(&g, 0.3, [1.7, 4.25], [0.0, 0.42]);
        if fine {
            stone(&g, 0.2, [1.7, 4.4], [0.0, 0.46]);
        }
    }
    b.bar(s, &f, -0.36, 0.36, 1.7, 4.1, -0.36, 0.36, 0);
}

/// Flag on a black pole: the nation's, or the city's.
pub(super) fn pole(b: &mut Builder, p: &Palette, nation: bool, fine: bool) {
    const TOP: f32 = 9.8;
    let s = p.painted(BLACK);
    b.tube(
        s,
        Vec3::ZERO,
        Vec3::Z * TOP,
        0.075,
        0.04,
        if fine { 10 } else { 4 },
        false,
    );
    b.sphere(p.gold, Vec3::Z * (TOP + 0.08), 0.08, 6);
    let n: u32 = if fine { 8 } else { 3 };
    let at = |u: f32, v: f32| {
        let wave = (u * 7.0).sin() * 0.13 * u;
        Vec3::new(
            0.05 + 1.75 * u,
            wave,
            TOP - 0.15 - 1.1 * (1.0 - v) - 0.25 * u * u,
        )
    };
    let mut cloth = |c: Color, u: [f32; 2], v: [f32; 2]| {
        for i in 0..n {
            let [a, z] = [i, i + 1].map(|i| u[0] + (u[1] - u[0]) * i as f32 / n as f32);
            let q = [at(a, v[0]), at(z, v[0]), at(z, v[1]), at(a, v[1])];
            b.quad(p.flat(c), q);
            b.quad(p.flat(c), [q[1], q[0], q[3], q[2]]);
        }
    };
    if !nation {
        cloth(rgb(0x26304f), [0.0, 1.0], [0.0, 1.0]);
        return;
    }
    let row = |i: u32| i as f32 / 13.0;
    for i in 0..13 {
        let c = if i % 2 == 0 {
            rgb(0xb02433)
        } else {
            rgb(0xf0f0ee)
        };
        let from = if i < 6 { 0.0 } else { 0.4 };
        cloth(c, [from, 1.0], [row(i), row(i + 1)]);
    }
    cloth(rgb(0x2a3560), [0.0, 0.4], [row(6), 1.0]);
}

/// Black railing on a low curb between stone posts, with a post at `a` and at
/// every step to `z`.
pub(super) fn railing(b: &mut Builder, p: &Palette, [a, z]: [Vec3; 2], fine: bool) {
    let stone = Skin::new(Surface::Stone.into(), rgb(0xf4e4c8));
    let black = p.painted(BLACK);
    let n = (a.distance(z) / 4.4).round().max(1.0) as u32;
    let heading = (z - a).y.atan2((z - a).x);
    for i in 0..=n {
        let foot = a.lerp(z, i as f32 / n as f32);
        let f = Frame::facing(foot, heading);
        b.block(stone, &f, [-0.21, 0.21], [-0.2, 1.22], [-0.21, 0.21], 0.03);
        if i == n {
            break;
        }
        let next = a.lerp(z, (i + 1) as f32 / n as f32);
        let f = Frame::wall(foot, next);
        let len = foot.distance(next);
        b.bar(
            stone,
            &f,
            0.2,
            len - 0.2,
            -0.2,
            0.22,
            -0.13,
            0.13,
            skip::BOTTOM | skip::ENDS,
        );
        for v in [0.3, 1.0] {
            b.bar(
                black,
                &f,
                0.2,
                len - 0.2,
                v,
                v + 0.05,
                -0.025,
                0.025,
                skip::ENDS,
            );
        }
        if fine {
            let d = (next - foot) / len;
            let ends = [foot + d * 0.21, next - d * 0.21].map(|q| q + Vec3::Z * 0.33);
            p.pickets(b, BLACK, ends, 0.67, 0.12);
        }
    }
}

const CAST: u32 = 0xe2ddcc;

/// White balustrade of the Broadway bridge over Boulder Creek, with a post at
/// `a` and at every step to `z`.
pub(super) fn balustrade(b: &mut Builder, p: &Palette, [a, z]: [Vec3; 2], fine: bool) {
    let white = p.painted(rgb(CAST));
    let n = (a.distance(z) / 2.0).round().max(1.0) as u32;
    let heading = (z - a).y.atan2((z - a).x);
    for i in 0..=n {
        let foot = a.lerp(z, i as f32 / n as f32);
        let f = Frame::facing(foot, heading);
        b.block(white, &f, [-0.14, 0.14], [-0.2, 1.12], [-0.14, 0.14], 0.03);
        if i == n {
            break;
        }
        let next = a.lerp(z, (i + 1) as f32 / n as f32);
        let f = Frame::wall(foot, next);
        let (u0, u1) = (0.14, foot.distance(next) - 0.14);
        let mut rail = |v: [f32; 2], half: f32| {
            b.bar(white, &f, u0, u1, v[0], v[1], -half, half, skip::ENDS);
        };
        rail([-0.2, 0.2], 0.17);
        rail([0.34, 0.42], 0.05);
        rail([0.9, 1.02], 0.08);
        if !fine {
            // The lattice blurs into a plate with gaps.
            rail([0.54, 0.76], 0.03);
            continue;
        }
        rail([0.63, 0.67], 0.035);
        let bay = (u1 - u0) / 4.0;
        for k in 0..4 {
            let u = u0 + bay * k as f32;
            for (from, to) in [(0.42, 0.9), (0.9, 0.42)] {
                b.tube(
                    white,
                    f.at(u, from, 0.0),
                    f.at(u + bay, to, 0.0),
                    0.022,
                    0.022,
                    4,
                    false,
                );
            }
        }
    }
}

/// Tower of cast concrete with a globe on top, at the bridge over Boulder
/// Creek.
pub(super) fn pylon(b: &mut Builder, p: &Palette, fine: bool) {
    let white = p.painted(rgb(CAST));
    let dark = p.painted(BLACK);
    let f = Frame::ground(Vec3::ZERO, 0.0);
    b.block(white, &f, [-0.55, 0.55], [-0.55, 0.55], [-0.3, 2.75], 0.04);
    b.block(white, &f, [-0.46, 0.46], [-0.46, 0.46], [2.7, 3.3], 0.04);
    if fine {
        for i in 0..4 {
            let face = Frame::facing(Vec3::ZERO, i as f32 * FRAC_PI_2);
            for u in [-0.24, 0.24] {
                b.bar(dark, &face, u - 0.035, u + 0.035, 2.2, 3.32, 0.4, 0.58, 0);
            }
        }
    }
    let n = if fine { 16 } else { 6 };
    let ring = [(0.3, 0.0), (0.66, 0.04), (0.66, 0.1), (0.3, 0.12)];
    b.lathe(dark, Vec3::Z * 3.3, &ring, n);
    b.sphere(p.lamp(Lamp::PanelWhite), Vec3::Z * 3.68, 0.31, n);
    b.tube(dark, Vec3::Z * 3.62, Vec3::Z * 3.67, 0.318, 0.318, n, false);
}

/// Points of half an ellipse from right to left, `r` wide and `k` times as high.
fn vault(r: f32, k: f32, n: u32) -> Vec<[f32; 2]> {
    (0..=n)
        .map(|i| {
            let (sin, cos) = (i as f32 / n as f32 * TAU / 2.0).sin_cos();
            [cos * r, sin * r * k]
        })
        .collect()
}

/// Central Park's shell of 1938: arches inside each other above a stage.
pub(super) fn bandshell(b: &mut Builder, p: &Palette, fine: bool) {
    const STAGE: f32 = 1.05;
    const HIGH: f32 = 1.16;
    const DEEP: f32 = 9.0;
    const MOUTH: f32 = 5.7;
    const BACK: f32 = 2.1;
    let n: u32 = if fine { 24 } else { 10 };
    let steps = if fine { 5 } else { 2 };
    let cream = Skin::new(Surface::Plaster.into(), rgb(0xffeecb));
    let gray = Skin::new(Surface::Plaster.into(), rgb(0xd0d0d0));
    let dark = Skin::new(Surface::Plaster.into(), rgb(0x7f8487));
    let f = Frame::facing(Vec3::Z * STAGE, 0.0);
    // Surface between two arches, seen from inside or from outside.
    let loft = |b: &mut Builder, s: Skin, [r0, d0]: [f32; 2], [r1, d1]: [f32; 2], inside: bool| {
        let (a, z) = (vault(r0, HIGH, n), vault(r1, HIGH, n));
        for i in 0..n as usize {
            let at = |q: [f32; 2], d: f32| f.at(q[0], q[1], d);
            let q = [
                at(a[i], d0),
                at(a[i + 1], d0),
                at(z[i + 1], d1),
                at(z[i], d1),
            ];
            let q = if inside { [q[1], q[0], q[3], q[2]] } else { q };
            b.quad(s, q);
        }
    };
    let mut r = MOUTH;
    for i in 0..steps {
        let part = |i: u32| i as f32 / steps as f32;
        let next = MOUTH + (BACK - MOUTH) * part(i + 1);
        let [d0, d1] = [i, i + 1].map(|i| -DEEP * 0.93 * part(i));
        let end = r + (next - r) * 0.55;
        loft(b, cream, [r, d0], [end, d1], true);
        loft(b, cream, [end, d1], [next, d1], true);
        r = next;
    }
    loft(b, gray, [r, -DEEP * 0.93], [0.02, -DEEP * 0.93], true);
    loft(b, gray, [6.85, 0.0], [MOUTH, 0.0], true);
    loft(b, gray, [6.95, -0.5], [6.85, 0.0], false);
    loft(b, gray, [BACK + 0.6, -DEEP], [6.95, -0.5], false);
    loft(b, gray, [0.02, -DEEP], [BACK + 0.6, -DEEP], false);
    let slab = |b: &mut Builder, s: Skin, ring: &[[f32; 2]], d: [f32; 2]| {
        let points: Vec<Vec2> = ring.iter().copied().map(Vec2::from).collect();
        let (points, corners) = crate::kit::triangulate(&polygon(&points));
        for t in corners.as_chunks::<3>().0 {
            let q = t.map(|i| points[i as usize]);
            b.tri(s, q.map(|q| f.at(q.x, q.y, d[1])));
            let [x, y, z] = q.map(|q| f.at(q.x, q.y, d[0]));
            b.tri(s, [x, z, y]);
        }
        for i in 0..ring.len() {
            let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
            let at = |q: [f32; 2], d: f32| f.at(q[0], q[1], d);
            b.quad(s, [at(a, d[1]), at(a, d[0]), at(z, d[0]), at(z, d[1])]);
        }
    };
    let low = -STAGE - 0.2;
    for k in [-1.0f32, 1.0] {
        let flip = |ring: &[[f32; 2]]| {
            let mut ring: Vec<[f32; 2]> = ring.iter().map(|q| [q[0] * k, q[1]]).collect();
            if k < 0.0 {
                ring.reverse();
            }
            ring
        };
        let wing = flip(&[[5.4, low], [9.0, low], [8.5, 1.9], [7.2, 3.0], [5.3, 2.4]]);
        slab(b, gray, &wing, [-1.4, 0.25]);
        let cap = flip(&[
            [5.3, 2.4],
            [7.2, 3.0],
            [8.5, 1.9],
            [9.0, low],
            [9.4, low],
            [8.9, 2.4],
            [7.0, 4.4],
            [5.0, 3.8],
        ]);
        slab(b, dark, &cap, [-1.6, 0.12]);
    }
    // Stage with a bowed front, a dark band, and posts.
    let rim: Vec<Vec2> = (0..=8)
        .map(|i| {
            let u = 7.6 * (i as f32 / 4.0 - 1.0);
            Vec2::new(4.0 - 0.052 * u * u, u)
        })
        .collect();
    let mut floor = rim.clone();
    floor.extend([Vec2::new(-DEEP, 2.7), Vec2::new(-DEEP, -2.7)]);
    let concrete = Skin::new(Surface::ConcreteWall.into(), rgb(0xf4f2ec));
    b.slab(concrete, &polygon(&floor), low + STAGE, STAGE);
    for w in rim.windows(2) {
        let g = Frame::wall(w[0].extend(0.0), w[1].extend(0.0));
        let len = w[0].distance(w[1]);
        b.bar(dark, &g, 0.0, len, 0.42, 0.72, 0.0, 0.03, skip::BACK);
    }
    for q in rim.iter().step_by(2) {
        let at = q.extend(0.0);
        let size = Vec3::new(0.2, 0.3, 0.0);
        b.cuboid(
            gray,
            at - size - Vec3::Z * 0.2,
            at + size + Vec3::Z * (STAGE + 0.22),
        );
    }
}

/// Plank on concrete blocks, in dark red.
pub(super) fn plank(b: &mut Builder, p: &Palette) {
    let f = Frame::facing(Vec3::ZERO, 0.0);
    b.bar(
        p.painted(rgb(0x8e2b2c)),
        &f,
        -1.6,
        1.6,
        0.4,
        0.46,
        -0.15,
        0.15,
        0,
    );
    for u in [-1.2, 1.2] {
        let s = Surface::ConcreteWall;
        b.bar(s, &f, u - 0.1, u + 0.1, -0.15, 0.4, -0.11, 0.11, skip::CAPS);
    }
}
