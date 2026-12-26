//! Elevator towers and the roofs over stairs, in the shapes that photos show.
//! `towers` and `stairs` in `assets/service/high_blocks.toml` place them.

use std::f32::consts::FRAC_PI_2;

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::landing_roof::sheet;
use crate::kit::{Builder, Color, Frame, Skin, WHITE, rgb, skip};
use crate::palette::{Lamp, Palette};

const PALE: Color = rgb(0xe4e6e4);
const DARK: Color = rgb(0x2b3033);

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    /// Colfax: metal panels over glass, below a roof which bends up and away
    /// from the middle of the station.
    Bent,
    /// Wadsworth: glass between flat bars.
    Barred,
    /// White frames with crossed braces.  The roof slopes to the middle, or
    /// else to both sides.
    Braced { valley: bool },
}

impl Kind {
    pub fn of(name: &str) -> Self {
        if name.contains("Colfax") {
            Self::Bent
        } else if name.contains("Wadsworth") {
            Self::Barred
        } else {
            Self::Braced {
                valley: name.contains("Nine Mile"),
            }
        }
    }

    /// Half of the walls' length along the platform, and of the width.
    pub fn half(self) -> Vec2 {
        match self {
            Self::Bent => Vec2::new(1.7, 1.7),
            Self::Barred => Vec2::new(1.75, 1.45),
            Self::Braced { .. } => Vec2::new(1.35, 1.68),
        }
    }

    /// Height of the walls.
    pub fn height(self) -> f32 {
        match self {
            Self::Bent => 8.1,
            Self::Barred => 7.0,
            Self::Braced { .. } => 6.3,
        }
    }
}

/// Draws a tower on a frame at the middle of the foot, whose `r` points away
/// from the other tower.
pub(super) fn draw(b: &mut Builder, p: &Palette, f: &Frame, kind: Kind, fine: bool) {
    match kind {
        Kind::Bent => bent(b, p, f, fine),
        Kind::Barred => barred(b, p, f, fine),
        Kind::Braced { valley } => braced(b, p, f, valley, fine),
    }
    let half = kind.half() - 0.45;
    let car = p.painted(rgb(0x9aa0a3));
    b.bar(car, f, -half.x, half.x, 0.05, 2.45, -half.y, half.y, 0);
    for v in [2.7, kind.height() - 0.5] {
        b.disc(p.lamp(Lamp::Ceiling), f.at(0.0, v, 0.0), -f.up, 0.2, 8);
    }
}

/// The walls of a box from the foot of each: away from the other tower, toward
/// that tower, and both sides.  Each comes with half of the width.
fn walls(f: &Frame, half: Vec2) -> [(Frame, f32); 4] {
    let end = |o: Vec3, r: Vec3, n: Vec3| Frame { o, r, n, ..*f };
    [
        (end(f.at(half.x, 0.0, 0.0), -f.n, f.r), half.y),
        (end(f.at(-half.x, 0.0, 0.0), f.n, -f.r), half.y),
        (f.moved(0.0, 0.0, half.y), half.x),
        (f.moved(0.0, 0.0, -half.y).flipped(), half.x),
    ]
}

/// Bars around a tower, from `low` to `high`, which stand `out` from the walls.
fn band(b: &mut Builder, s: Skin, f: &Frame, half: Vec2, [low, high]: [f32; 2], out: f32) {
    let h = half + out;
    b.bar(s, f, -h.x, h.x, low, high, -h.y, h.y, 0);
}

/// Two leaves of steel, from the middle `u`.
fn door(b: &mut Builder, p: &Palette, f: &Frame, u: f32) {
    b.bar(
        p.steel,
        f,
        u - 0.6,
        u + 0.6,
        0.1,
        2.25,
        0.0,
        0.05,
        skip::BACK,
    );
    b.rect(p.painted(DARK), f, u - 0.008, u + 0.008, 0.1, 2.25, 0.054);
}

fn bent(b: &mut Builder, p: &Palette, f: &Frame, fine: bool) {
    const GLASS: f32 = 3.7;
    const TOP: f32 = 8.1;
    const REACH: f32 = 2.1;
    let half = Kind::Bent.half();
    let metal = Skin::new(Surface::MetalPanel.into(), rgb(0xdfe3e6));
    let frame = p.painted(rgb(0xc9cdd0));
    band(b, frame, f, half, [0.0, 0.12], 0.05);
    band(b, metal, f, half, [GLASS, TOP], 0.0);
    band(b, frame, f, half, [TOP, TOP + 0.1], 0.06);
    let roof = |u: f32| {
        let t = ((u + REACH) / (2.0 * REACH) * 1.1).min(1.0);
        8.5 + 1.7 * (t * FRAC_PI_2).sin()
    };
    for (i, (w, h)) in walls(f, half).iter().enumerate() {
        let h = *h;
        // The other tower's side has half a wall of metal.
        let from = if i == 1 { 0.0 } else { -h };
        b.rect(metal, w, -h, from, 0.12, GLASS, 0.0);
        b.rect(p.clear, w, from, h, 0.12, GLASS, 0.0);
        if fine {
            for u in [from, (from + h) / 2.0, h] {
                b.bar(frame, w, u - 0.05, u + 0.05, 0.12, GLASS, -0.05, 0.05, 0);
            }
            for v in [1.05, 2.3, GLASS - 0.08] {
                b.bar(frame, w, from, h, v - 0.04, v + 0.04, -0.04, 0.05, 0);
            }
            let line = p.painted(rgb(0x7d8488));
            for k in 1..5 {
                let v = GLASS + (TOP - GLASS) * k as f32 / 5.0;
                b.rect(line, w, -h, h, v - 0.012, v + 0.012, 0.004);
            }
            b.rect(line, w, -0.012, 0.012, GLASS, TOP, 0.004);
        }
        // Dark panes up to the roof.
        const PANES: usize = 4;
        for k in 0..PANES {
            let at = |k: usize| -h + 2.0 * h * k as f32 / PANES as f32;
            let (u0, u1) = (at(k), at(k + 1));
            let top = |u: f32| {
                let q = w.at(u, 0.0, 0.0) - f.o;
                roof(q.dot(f.r)) - 0.12
            };
            let q = [
                w.at(u0, TOP + 0.1, -0.02),
                w.at(u1, TOP + 0.1, -0.02),
                w.at(u1, top(u1), -0.02),
                w.at(u0, top(u0), -0.02),
            ];
            b.quad(p.film, q);
            if fine {
                b.pipe(p.painted(DARK), &[q[0], q[3]], 0.03, 4);
            }
        }
    }
    let steps = if fine { 8 } else { 3 };
    let at = |k: usize| -REACH + 2.0 * REACH * k as f32 / steps as f32;
    let shell = Skin::new(Surface::MetalPanel.into(), rgb(0xeef0f0));
    let edge = p.painted(PALE);
    for k in 0..steps {
        let (u0, u1) = (at(k), at(k + 1));
        let spot = |u: f32, d: f32| f.at(u, roof(u), d);
        let q = [
            spot(u0, REACH),
            spot(u1, REACH),
            spot(u1, -REACH),
            spot(u0, -REACH),
        ];
        sheet(b, shell, edge, q);
        lip(b, edge, q[0], q[1]);
        lip(b, edge, q[2], q[3]);
    }
    for (u, side) in [(-REACH, -1.0f32), (REACH, 1.0)] {
        let ends = [REACH, -REACH].map(|d| f.at(u, roof(u), d * side));
        lip(b, edge, ends[0], ends[1]);
    }
}

/// Edge of a roof, seen from the side where `a` is on the left.
fn lip(b: &mut Builder, s: Skin, a: Vec3, z: Vec3) {
    let (up, down) = (Vec3::Z * 0.03, Vec3::Z * 0.2);
    b.quad(s, [a - down, z - down, z + up, a + up]);
    b.quad(s, [z - down, a - down, a + up, z + up]);
}

fn barred(b: &mut Builder, p: &Palette, f: &Frame, fine: bool) {
    const FOOT: f32 = 0.44;
    const ROW: f32 = 0.72;
    const PANEL: f32 = FOOT + 8.0 * ROW;
    const TOP: f32 = 7.0;
    let half = Kind::Barred.half();
    let bar = p.painted(rgb(0xc3c8cb));
    let dark = p.painted(DARK);
    let metal = Skin::new(Surface::MetalPanel.into(), rgb(0xd4d8dc));
    band(b, dark, f, half, [0.0, 0.18], 0.12);
    band(b, p.painted(PALE), f, half, [0.18, FOOT], 0.03);
    band(b, metal, f, half, [PANEL, TOP], 0.0);
    band(b, p.painted(rgb(0x5d6468)), f, half, [TOP, TOP + 0.2], 0.28);
    for (i, (w, h)) in walls(f, half).iter().enumerate() {
        let h = *h;
        let bays = if i < 2 { 2 } else { 3 };
        let louvers = i >= 2;
        let glass = if louvers { PANEL - ROW } else { PANEL };
        b.rect(p.clear, w, -h, h, FOOT, glass, 0.0);
        if louvers {
            b.rect(metal, w, -h, h, glass, PANEL, 0.0);
            b.rect(dark, w, -h + 0.25, h - 0.55, glass + 0.1, PANEL - 0.1, 0.01);
        }
        // Away from the other tower, the door takes up the right half.
        if i == 0 {
            b.rect(metal, w, 0.0, h, FOOT, FOOT + 3.0 * ROW, 0.01);
            door(b, p, w, h / 2.0);
            b.bar(p.painted(PALE), w, 0.05, h, 2.35, 2.45, 0.0, 0.5, 0);
        }
        if !fine {
            continue;
        }
        for k in 0..=8 {
            let v = FOOT + k as f32 * ROW;
            let from = if i == 0 && (1..3).contains(&k) {
                0.0
            } else {
                h
            };
            b.bar(
                bar,
                w,
                -h,
                from,
                v - 0.035,
                v + 0.035,
                0.0,
                0.07,
                skip::BACK,
            );
        }
        for k in 0..=bays {
            let u = -h + 2.0 * h * k as f32 / bays as f32;
            b.rect(dark, w, u - 0.02, u + 0.02, FOOT, TOP, 0.012);
        }
        if louvers {
            for k in 0..5 {
                let v = glass + 0.15 + k as f32 * 0.1;
                b.bar(bar, w, -h + 0.25, h - 0.55, v, v + 0.03, 0.0, 0.05, 0);
            }
        }
    }
}

fn braced(b: &mut Builder, p: &Palette, f: &Frame, valley: bool, fine: bool) {
    const BAYS: [[f32; 2]; 2] = [[0.4, 3.1], [3.4, 6.05]];
    const TOP: f32 = 6.3;
    let kind = Kind::Braced { valley };
    let half = kind.half();
    let white = p.painted(PALE);
    let tint = Skin::new(p.clear, rgb(0xa6d6ca));
    band(b, Surface::ConcreteWall.into(), f, half, [0.0, 0.4], 0.02);
    band(b, white, f, half, [3.1, 3.4], 0.06);
    band(b, white, f, half, [6.05, TOP], 0.06);
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let (u, d) = (x * (half.x - 0.08), y * (half.y - 0.08));
        b.bar(
            white,
            f,
            u - 0.14,
            u + 0.14,
            0.0,
            TOP,
            d - 0.14,
            d + 0.14,
            0,
        );
    }
    // Eaves, and the height there and in the middle.
    let (reach, low, high) = if valley {
        (Vec2::new(1.65, 2.2), 8.1, 7.4)
    } else {
        (Vec2::new(1.65, 1.87), 7.0, 7.9)
    };
    let roof = |d: f32| high + (low - high) * d.abs() / reach.y;
    for (i, (w, h)) in walls(f, half).iter().enumerate() {
        let h = h - 0.06;
        // Holes too small to see from the track.
        let screen = p.painted(rgb(0xb7bec3));
        for [u0, u1] in [[-h, 0.0], [0.0, h]] {
            let top = |u: f32| roof((w.at(u, 0.0, 0.0) - f.o).dot(f.n)) - 0.06;
            let q = [
                w.at(u0, TOP, 0.0),
                w.at(u1, TOP, 0.0),
                w.at(u1, top(u1), 0.0),
                w.at(u0, top(u0), 0.0),
            ];
            b.quad(screen, q);
            if fine {
                for k in 0..4 {
                    b.pipe(white, &[q[k], q[(k + 1) % 4]], 0.05, 4);
                }
            }
        }
        for [v0, v1] in BAYS {
            b.rect(tint, w, -h, h, v0, v1, 0.0);
            if !fine {
                continue;
            }
            let columns = if i < 2 { 4 } else { 3 };
            for k in 1..columns {
                let u = -h + 2.0 * h * k as f32 / columns as f32;
                b.bar(white, w, u - 0.025, u + 0.025, v0, v1, -0.03, 0.03, 0);
            }
            for k in 1..4 {
                let v = v0 + (v1 - v0) * k as f32 / 4.0;
                b.bar(white, w, -h, h, v - 0.025, v + 0.025, -0.03, 0.03, 0);
            }
            for side in [-1.0f32, 1.0] {
                let brace = [w.at(-h * side, v0, 0.07), w.at(h * side, v1, 0.07)];
                b.pipe(white, &brace, 0.035, 5);
            }
            let hub = w.at(0.0, (v0 + v1) / 2.0, 0.11);
            b.disc(white, hub, w.n, 0.12, 8);
        }
        if i == 1 {
            door(b, p, &w.moved(0.0, 0.0, 0.08), 0.0);
        }
    }
    let metal = Skin::new(
        Surface::MetalPanel.into(),
        rgb(if valley { 0xb3bfc6 } else { 0xaec4c0 }),
    );
    pitched(b, metal, white, f, reach, roof, fine);
}

/// Roof with two slopes along the frame, and seams down the slopes.
fn pitched(
    b: &mut Builder,
    metal: Skin,
    edge: Skin,
    f: &Frame,
    reach: Vec2,
    roof: impl Fn(f32) -> f32,
    fine: bool,
) {
    let spot = |u: f32, d: f32| f.at(u, roof(d), d);
    for [d0, d1] in [[-reach.y, 0.0], [0.0, reach.y]] {
        let q = [
            spot(-reach.x, d1),
            spot(reach.x, d1),
            spot(reach.x, d0),
            spot(-reach.x, d0),
        ];
        sheet(b, metal, edge, q);
        lip(b, edge, q[1], q[2]);
        lip(b, edge, q[3], q[0]);
        if fine {
            let n = (reach.x * 2.0 / 0.42).round();
            for k in 0..=n as i32 {
                let u = reach.x * (2.0 * k as f32 / n - 1.0);
                let (a, z) = (spot(u, d0), spot(u, d1));
                let rib = f.up * 0.04;
                b.quad(metal, [a, z, z + rib, a + rib]);
                b.quad(metal, [z, a, a + rib, z + rib]);
            }
        }
    }
    for side in [-1.0f32, 1.0] {
        let d = side * reach.y;
        lip(b, edge, spot(-reach.x * side, d), spot(reach.x * side, d));
    }
}

/// Low roof between two towers with braces, `half` meters to each.  Photos
/// from the ground do not show the underside.
pub(super) fn link(b: &mut Builder, p: &Palette, f: &Frame, half: f32, fine: bool) {
    let metal = Skin::new(Surface::MetalPanel.into(), rgb(0x8fa9a6));
    let reach = Vec2::new(half, 1.62);
    let roof = |d: f32| 3.5 - 0.1 * d.abs() / reach.y;
    pitched(b, metal, p.painted(PALE), f, reach, roof, fine);
}

/// Southmoor: a solid roof over the stairs, whose top step is at the end which
/// `f.r` points to.
pub(super) fn stairs(b: &mut Builder, p: &Palette, f: &Frame, half: Vec2, fine: bool) {
    const EAVE: f32 = 3.6;
    const RAIL: f32 = 1.1;
    let white = p.painted(PALE);
    let metal = Skin::new(Surface::MetalPanel.into(), rgb(0xaec4c0));
    let roof = |d: f32| EAVE + 1.0 - d.abs() / half.y;
    pitched(b, metal, white, f, half, roof, fine);
    let line = half.y - 0.55;
    let long = half.x - 0.8;
    let bays = 3;
    for k in 0..=bays {
        let u = long * (2.0 * k as f32 / bays as f32 - 1.0);
        for d in [-line, line] {
            b.bar(
                white,
                f,
                u - 0.14,
                u + 0.14,
                0.0,
                roof(d),
                d - 0.14,
                d + 0.14,
                0,
            );
        }
        if fine {
            // Trusses of steel, below the slopes.
            b.pipe(white, &[f.at(u, EAVE, -line), f.at(u, EAVE, line)], 0.06, 4);
            for d in [-line, line] {
                let foot = f.at(u, EAVE, d / 2.0);
                b.pipe(white, &[f.at(u, EAVE + 0.85, 0.0), foot], 0.04, 4);
                b.pipe(white, &[foot, f.at(u, roof(d) - 0.06, d)], 0.04, 4);
            }
            b.disc(
                p.lamp(Lamp::Ceiling),
                f.at(u, EAVE - 0.07, 0.0),
                -f.up,
                0.14,
                10,
            );
        }
    }
    let curb: Skin = Surface::ConcreteWall.into();
    let mesh = Skin::new(p.chain_link, WHITE);
    let inner = line - 0.2;
    let mut rail = |[a, z]: [[f32; 2]; 2]| {
        let (a, z) = (f.at(a[0], 0.0, a[1]), f.at(z[0], 0.0, z[1]));
        let g = Frame::wall(a, z);
        let w = a.distance(z);
        b.bar(curb, &g, 0.0, w, 0.0, 0.25, -0.1, 0.1, skip::BOTTOM);
        b.rect(mesh, &g, 0.0, w, 0.25, RAIL, 0.0);
        b.bar(white, &g, 0.0, w, RAIL - 0.03, RAIL + 0.03, -0.03, 0.03, 0);
        let n = (w / 1.5).ceil();
        for k in 0..=n as i32 {
            let u = w * k as f32 / n;
            b.bar(white, &g, u - 0.03, u + 0.03, 0.25, RAIL, -0.03, 0.03, 0);
        }
    };
    rail([[-long, inner], [long, inner]]);
    rail([[long, -inner], [-long, -inner]]);
    rail([[-long, -inner], [-long, inner]]);
    // The way down lies in the dark.
    let g = f.shelf(0.0, 0.012, 0.0);
    b.rect(p.void, &g, -long, long, -inner + 0.1, inner - 0.1, 0.0);
    if fine {
        for k in 0..5 {
            let (u, tone) = (long - 0.3 * k as f32, 0.8 - 0.15 * k as f32);
            let step = Skin::new(Surface::ConcreteWall.into(), WHITE).shaded(tone);
            b.rect(step, &g, u - 0.24, u, -inner + 0.1, inner - 0.1, 0.004);
        }
    }
}
