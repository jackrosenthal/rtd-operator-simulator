//! Classical and structural forms.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use super::stage::Stage;
use super::style::Glow;
use crate::clocks::{Shape, Style, numerals, turned};
use crate::kit::{Builder, Frame, Skin, skip};

/// Column with a base, tapered shaft, and capital.
pub fn column(b: &mut Builder, s: Skin, foot: Vec3, r: f32, h: f32, sides: u32, square: bool) {
    let top = foot + Vec3::Z * h;
    let slab = |b: &mut Builder, z: f32, t: f32, k: f32| {
        let e = Vec3::new(r * k, r * k, 0.0);
        let o = foot + Vec3::Z * z;
        b.cuboid(s, o - e, o + e + Vec3::Z * t);
    };
    if square || sides < 7 {
        slab(b, 0.0, h, 0.9);
        return;
    }
    slab(b, 0.0, r * 0.5, 1.45);
    b.lathe(
        s,
        foot,
        &[
            (r * 1.3, r * 0.5),
            (r * 1.25, r * 0.75),
            (r, r * 0.95),
            (r * 0.98, h * 0.35),
            (r * 0.84, h - r * 2.3),
            (r * 0.95, h - r * 2.1),
            (r * 0.9, h - r * 1.9),
            (r * 1.35, h - r * 0.45),
        ],
        sides,
    );
    let e = Vec3::new(r * 1.45, r * 1.45, 0.0);
    b.cuboid(s, top - e - Vec3::Z * r * 0.45, top + e);
}

/// `n` columns from `a` to `z`, both included.
#[allow(clippy::too_many_arguments)]
pub fn colonnade(b: &mut Builder, s: Skin, a: Vec3, z: Vec3, n: u32, r: f32, h: f32, sides: u32) {
    for i in 0..n {
        let t = i as f32 / (n - 1).max(1) as f32;
        column(b, s, a.lerp(z, t), r, h, sides, false);
    }
}

/// Columns around a circle, starting at angle `phase`.
#[allow(clippy::too_many_arguments)]
pub fn ring_of_columns(
    b: &mut Builder,
    s: Skin,
    c: Vec3,
    radius: f32,
    n: u32,
    phase: f32,
    r: f32,
    h: f32,
    sides: u32,
) {
    for i in 0..n {
        let a = phase + i as f32 / n as f32 * TAU;
        let at = c + Vec3::new(a.cos(), a.sin(), 0.0) * radius;
        column(b, s, at, r, h, sides, false);
    }
}

/// Triangular gable over `[u0, u1]`, projecting from `back` to `front`, with
/// raking cornices and a recessed face.
pub fn pediment(
    b: &mut Builder,
    s: Skin,
    f: &Frame,
    [u0, u1]: [f32; 2],
    v: f32,
    rise: f32,
    [back, front]: [f32; 2],
) {
    let mid = (u0 + u1) / 2.0;
    let face = front - 0.5;
    b.tri(
        s,
        [
            f.at(u0, v, face),
            f.at(u1, v, face),
            f.at(mid, v + rise, face),
        ],
    );
    let t = rise * 0.14 + 0.25;
    for (a, z) in [(u0, mid), (mid, u1)] {
        let (ha, hz) = if a == u0 { (0.0, rise) } else { (rise, 0.0) };
        // Roof slope, front edge, and soffit.
        b.quad(
            s,
            [
                f.at(a, v + ha + t, front),
                f.at(z, v + hz + t, front),
                f.at(z, v + hz + t, back),
                f.at(a, v + ha + t, back),
            ],
        );
        b.quad(
            s,
            [
                f.at(a, v + ha - t * 0.3, front),
                f.at(z, v + hz - t * 0.3, front),
                f.at(z, v + hz + t, front),
                f.at(a, v + ha + t, front),
            ],
        );
        b.quad(
            s,
            [
                f.at(a, v + ha - t * 0.3, face),
                f.at(z, v + hz - t * 0.3, face),
                f.at(z, v + hz - t * 0.3, front),
                f.at(a, v + ha - t * 0.3, front),
            ],
        );
    }
    // Back of the gable, seen from the roofs of taller neighbors.
    let r = f.flipped();
    b.tri(
        s,
        [
            r.at(-u1, v, -back),
            r.at(-u0, v, -back),
            r.at(-mid, v + rise + t, -back),
        ],
    );
}

/// Points of a semicircular arch from the right spring to the left.
pub fn arch(center: [f32; 2], r: f32, n: u32) -> Vec<[f32; 2]> {
    (0..=n)
        .map(|i| {
            let (s, c) = (i as f32 / n as f32 * PI).sin_cos();
            [center[0] + c * r, center[1] + s * r]
        })
        .collect()
}

/// Filled arch-topped panel: `width` wide, springing at `spring`.
#[allow(clippy::too_many_arguments)]
pub fn arched_panel(
    b: &mut Builder,
    s: Skin,
    f: &Frame,
    [u, v0]: [f32; 2],
    width: f32,
    spring: f32,
    d: f32,
    n: u32,
) {
    let r = width / 2.0;
    if spring > v0 {
        b.rect(s, f, u - r, u + r, v0, spring, d);
    }
    let base = b.vertex(
        f.at(u, spring, d),
        f.n,
        f.r.extend(1.0),
        Vec2::new(u, spring),
        s.color,
    );
    for [x, y] in arch([u, spring], r, n) {
        b.vertex(
            f.at(x, y, d),
            f.n,
            f.r.extend(1.0),
            Vec2::new(x, y),
            s.color,
        );
    }
    let idx: Vec<u32> = (1..=n)
        .flat_map(|i| [base, base + i, base + i + 1])
        .collect();
    b.indices(s.mat, &idx);
}

/// Projecting molding around an arch, with straight jambs down to `v0`.
#[allow(clippy::too_many_arguments)]
pub fn archivolt(
    b: &mut Builder,
    s: Skin,
    f: &Frame,
    [u, v0]: [f32; 2],
    width: f32,
    spring: f32,
    thick: f32,
    [d0, d1]: [f32; 2],
    n: u32,
) {
    let r = width / 2.0;
    let inner = arch([u, spring], r, n);
    let outer = arch([u, spring], r + thick, n);
    for i in 0..n as usize {
        let at = |p: [f32; 2], d: f32| f.at(p[0], p[1], d);
        let (a, c, e, g) = (inner[i], inner[i + 1], outer[i + 1], outer[i]);
        b.quad(s, [at(a, d1), at(g, d1), at(e, d1), at(c, d1)]);
        b.quad(s, [at(g, d1), at(g, d0), at(e, d0), at(e, d1)]);
        b.quad(s, [at(a, d0), at(a, d1), at(c, d1), at(c, d0)]);
    }
    if spring > v0 {
        for (a, z) in [(u - r - thick, u - r), (u + r, u + r + thick)] {
            b.bar(s, f, a, z, v0, spring, d0, d1, skip::BACK | skip::BOTTOM);
        }
    }
}

/// Broad steps up to a wall: `n` steps rising to `rise`, the lowest `run`
/// meters out.
pub fn stairs(
    b: &mut Builder,
    s: Skin,
    f: &Frame,
    [u0, u1]: [f32; 2],
    rise: f32,
    run: f32,
    n: u32,
) {
    for i in 0..n {
        let top = rise * (n - i) as f32 / n as f32;
        let out = run * (i + 1) as f32 / n as f32;
        b.bar(
            s,
            f,
            u0,
            u1,
            (top - rise / n as f32).min(0.0),
            top,
            0.0,
            out,
            skip::BACK | skip::BOTTOM,
        );
    }
}

/// Look of a clock's face.
#[derive(Clone, Copy)]
pub struct Dial {
    /// `None` where the wall behind shows.
    pub face: Option<Skin>,
    pub marks: Skin,
    /// Roman numerals instead of bars.
    pub roman: bool,
    pub hands: Skin,
    pub shape: Shape,
}

impl Dial {
    /// White and lit from behind, with black bars.
    pub fn lit(s: &Stage) -> Self {
        let ink = s.matte(0x1c1c1e);
        Self {
            face: Some(s.m.board.into()),
            marks: ink,
            roman: false,
            hands: ink,
            shape: Shape::Bar,
        }
    }
}

/// Clock with a dial of radius `r`, `d` in front of the frame.
pub fn clock(s: &mut Stage, f: &Frame, u: f32, v: f32, r: f32, d: f32, dial: &Dial) {
    let n = s.sides(r).max(12);
    let c = f.moved(u, v, d);
    if let Some(face) = dial.face {
        s.b.disc(face, c.o, f.n, r, n);
    }
    let at = c.moved(0.0, 0.0, 0.05);
    let (skin, shape) = (dial.hands, dial.shape);
    let reach = r * if dial.roman { 0.86 } else { 0.82 };
    let style = Style::Hands { reach, shape, skin };
    s.clocks.push((at, style));
    if s.far() {
        return;
    }
    let marks = c.moved(0.0, 0.0, 0.02);
    if dial.roman {
        numerals(&mut s.b, dial.marks, &marks, [r * 0.62, r * 0.88]);
        return;
    }
    for h in 0..12 {
        let g = turned(&marks, h as f32 / 12.0);
        let w = r * 0.045;
        s.b.rect(dial.marks, &g, -w, w, r * 0.76, r * 0.93, 0.0);
    }
}

/// Colors of a flag's field and stripes.
pub const US: (u32, [u32; 2]) = (0x2a3560, [0xb22234, 0xf0f0ee]);
pub const COLORADO: (u32, [u32; 2]) = (0xbf2a30, [0x1f3f7f, 0xf0f0ee]);

/// Flag on an aluminum pole, blowing east.
pub fn flag(s: &mut Stage, foot: Vec3, h: f32, field: u32, stripes: [u32; 2]) {
    flag_on(s, 0xc8cacc, foot, h, field, stripes);
}

/// Flag on a pole of any color.
pub fn flag_on(s: &mut Stage, pole: u32, foot: Vec3, h: f32, field: u32, stripes: [u32; 2]) {
    let pole = s.paint(pole);
    let r = h * 0.004 + 0.03;
    s.b.tube(pole, foot, foot + Vec3::Z * h, r, r * 0.6, 6, false);
    if s.far() {
        return;
    }
    let (w, t) = (h * 0.17, h * 0.1);
    let top = foot.z + h - 0.2;
    let sheet = |c| Skin::new(s.m.sheet, crate::kit::rgb(c));
    let (n, rows) = (6, if s.near() { 5 } else { 3 });
    let at = |i: u32, k: u32| {
        let u = i as f32 / n as f32;
        foot + Vec3::new(
            u * w,
            (u * 7.0).sin() * w * 0.08 * u,
            top - foot.z - t * k as f32 / rows as f32 - u * u * t * 0.2,
        )
    };
    let mut quads = Vec::new();
    for k in 0..rows {
        for i in 0..n {
            let c = if k < rows / 2 + 1 && i < 2 {
                field
            } else {
                stripes[k as usize % 2]
            };
            quads.push((
                sheet(c),
                [at(i, k + 1), at(i + 1, k + 1), at(i + 1, k), at(i, k)],
            ));
        }
    }
    for (c, q) in quads {
        s.b.quad(c, q);
    }
}

pub fn us_flag(s: &mut Stage, foot: Vec3, h: f32) {
    flag(s, foot, h, US.0, US.1);
}

pub fn colorado_flag(s: &mut Stage, foot: Vec3, h: f32) {
    flag(s, foot, h, COLORADO.0, COLORADO.1);
}

/// Standing figure in bronze or stone, `h` tall.
pub fn figure(b: &mut Builder, s: Skin, foot: Vec3, h: f32) {
    b.lathe(
        s,
        foot,
        &[
            (h * 0.13, 0.0),
            (h * 0.1, h * 0.3),
            (h * 0.09, h * 0.52),
            (h * 0.13, h * 0.75),
            (h * 0.05, h * 0.84),
            (h * 0.075, h * 0.92),
            (0.0, h),
        ],
        8,
    );
}

/// Steel lattice between two parallel chords, `n` bays of crossed members.
#[allow(clippy::too_many_arguments)]
pub fn lattice(b: &mut Builder, s: Skin, a0: Vec3, a1: Vec3, b0: Vec3, b1: Vec3, n: u32, r: f32) {
    b.tube(s, a0, a1, r * 1.4, r * 1.4, 5, false);
    b.tube(s, b0, b1, r * 1.4, r * 1.4, 5, false);
    for i in 0..n {
        let (t, u) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        let (p, q) = (a0.lerp(a1, t), b0.lerp(b1, t));
        let (pn, qn) = (a0.lerp(a1, u), b0.lerp(b1, u));
        if i % 2 == 0 {
            b.tube(s, p, qn, r, r, 4, false);
        } else {
            b.tube(s, q, pn, r, r, 4, false);
        }
        b.tube(s, p, q, r, r, 4, false);
    }
}

/// Four-legged lattice tower with square plan.
pub fn lattice_tower(
    b: &mut Builder,
    s: Skin,
    foot: Vec3,
    h: f32,
    [w0, w1]: [f32; 2],
    n: u32,
    r: f32,
) {
    let corner = |i: usize, z: f32| {
        let w = w0 + (w1 - w0) * z / h;
        let [x, y] = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]][i % 4];
        foot + Vec3::new(x * w, y * w, z)
    };
    for i in 0..4 {
        lattice(
            b,
            s,
            corner(i, 0.0),
            corner(i, h),
            corner(i + 1, 0.0),
            corner(i + 1, h),
            n,
            r,
        );
    }
}

/// Row of bulbs from `a` to `z`, `step` apart; small octahedra.
pub fn bulbs(s: &mut Stage, a: Vec3, z: Vec3, step: f32, r: f32, glow: Glow) {
    let mat = s.m.glow(glow);
    let n = (a.distance(z) / step).round().max(1.0) as u32;
    if !s.near() {
        s.b.tube(mat, a, z, r * 0.5, r * 0.5, 4, false);
        return;
    }
    for i in 0..=n {
        let c = a.lerp(z, i as f32 / n as f32);
        s.b.lathe(mat, c, &[(0.0, -r), (r, 0.0), (0.0, r)], 4);
    }
}
