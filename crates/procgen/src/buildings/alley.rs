//! What collects on walls that face alleys and parking lots.

use glam::Vec3;
use rtd_render::{Surface, kelvin};

use super::Ctx;
use super::lot::Wall;
use super::storefront::{Tenant, aged};
use crate::facades::{self, Detail, Fill, Opening};
use crate::kit::{Builder, Frame, Rng, Skin, rgb, skip};
use crate::palette::{Font, Palette, Text};

/// A shop's name painted across the wall around the corner, close to the
/// street.  `left` tells which end the street is at.  Returns the ends of the
/// sign.
#[allow(clippy::too_many_arguments)]
pub fn painted(
    c: &Ctx,
    b: &mut Builder,
    w: &Wall,
    skin: Skin,
    t: &Tenant,
    left: bool,
    [at, h]: [f32; 2],
    openings: &[Opening],
) -> Option<[f32; 2]> {
    use Surface::{BrickBrown, BrickPainted, BrickRed, BrickTan};
    const EDGE: f32 = 0.6;
    // Doors under a tall sign do not get in the way.
    let low = if h - at > 5.0 { at + 2.7 } else { at + 0.9 };
    let ends = openings.iter().filter(|o| o.v1 > low);
    let room = if left {
        let to = ends.map(|o| o.u0).fold(w.len, f32::min);
        [EDGE, to - EDGE]
    } else {
        let from = ends.map(|o| o.u1).fold(0.0, f32::max);
        [from + EDGE, w.len - EDGE]
    };
    let high = h - 0.5;
    let width = (room[1] - room[0]).min(8.0);
    if width < 2.5 || high - low < 0.9 {
        return None;
    }
    let u = if left {
        room[0] + width / 2.0
    } else {
        room[1] - width / 2.0
    };
    let sign = [u - width / 2.0, u + width / 2.0];
    let tall = (high - low).min(width * 0.45);
    let top = high.min(low + (high - low + tall) / 2.0);
    let bricks = [BrickRed, BrickBrown, BrickTan, BrickPainted];
    let paint = if bricks.iter().any(|&b| skin.mat == b.into()) {
        Skin::new(BrickPainted.into(), t.hue)
    } else {
        Skin::new(c.palette.matte, t.hue)
    };
    b.rect(paint, &w.f, sign[0], sign[1], top - tall, top, 0.006);
    // Long names take two lines.
    let lines: Vec<&str> = match t.name.rsplit_once(' ') {
        Some((a, z)) if tall > width * 0.3 => vec![a, z],
        _ => vec![t.name.as_str()],
    };
    let line = tall / (lines.len() as f32 + 0.35);
    let size = line * 0.7;
    for (i, s) in lines.iter().enumerate() {
        let v = top - tall * 0.13 - line * (i as f32 + 1.0) + line * 0.18;
        let ink = aged(t.ink, t.age);
        let text = Text::new(t.font, size, ink).worn(paint.mat);
        let to = [u, v, 0.008];
        c.palette.write_within(b, &w.f, text, to, width - 0.5, s);
    }
    Some(sign)
}

/// Room left along a wall.
struct Room {
    len: f32,
    taken: Vec<[f32; 2]>,
}

impl Room {
    fn free(&self, u: f32, half: f32) -> bool {
        (half + 0.2..self.len - half - 0.2).contains(&u)
            && self
                .taken
                .iter()
                .all(|[a, z]| u + half < a - 0.1 || u - half > z + 0.1)
    }

    fn take(&mut self, u: f32, half: f32) -> bool {
        let free = self.free(u, half);
        if free {
            self.taken.push([u - half, u + half]);
        }
        free
    }

    /// Takes a random place between two shares of the wall.
    fn find(&mut self, rng: &mut Rng, [a, z]: [f32; 2], half: f32) -> Option<f32> {
        let len = self.len;
        (0..6)
            .map(|_| rng.range(a, z) * len)
            .find(|&u| self.take(u, half))
    }
}

fn metal(k: u32) -> Skin {
    Skin::new(Surface::MetalPainted.into(), rgb(k))
}

/// Downspouts, meters, vents, wall lamps, and tags on a wall `h` tall, around
/// its `openings` and a painted sign.  From afar, and in shadows, only air
/// conditioners remain.
#[allow(clippy::too_many_arguments)]
pub fn fittings(
    c: &Ctx,
    b: &mut Builder,
    w: &Wall,
    skin: Skin,
    [at, h]: [f32; 2],
    openings: &[Opening],
    sign: Option<[f32; 2]>,
    mut rng: Rng,
    d: Detail,
) {
    let mut left_out = Builder::new();
    let fine = if d == Detail::Near {
        &mut *b
    } else {
        &mut left_out
    };
    let rng = &mut rng;
    let f = &w.f;
    let p = c.palette;
    let taken = openings.iter().map(|o| [o.u0, o.u1]).chain(sign).collect();
    let mut room = Room { len: w.len, taken };
    // Most things stand together around one part of the wall.
    let from = rng.range(0.0, 0.6);
    let cluster = [from, from + 0.4];

    if h > 2.4 {
        meters(fine, f, &mut room, cluster, [at, h], rng);
    }
    if rng.chance(0.6)
        && let Some(u) = room.find(rng, cluster, 0.7)
    {
        gas(fine, f, u, at, rng);
    }
    let pipe = metal(rng.pick(&[0x4a4038, 0x6a5a4a, 0xd2cec2, 0xb8b4a8]));
    let gap = rng.range(7.0, 11.0);
    let mut u = rng.range(0.4, 1.2);
    while u < w.len - 0.3 && h > 2.8 {
        if room.take(u, 0.1) {
            let [x, z] = [u - 0.055, u + 0.055];
            fine.bar(pipe, f, x, z, at + 0.15, h - 0.5, 0.02, 0.12, skip::BACK);
            fine.bar(
                pipe,
                f,
                u - 0.14,
                u + 0.14,
                h - 0.55,
                h - 0.25,
                0.0,
                0.2,
                skip::BACK,
            );
            fine.bar(pipe, f, x, z, at + 0.1, at + 0.2, 0.02, 0.34, skip::BACK);
        }
        u += gap;
    }
    if h > at + 3.2
        && rng.chance(0.45)
        && let Some(u) = room.find(rng, [0.1, 0.9], 0.55)
    {
        cooler(b, p, f, u, at + rng.range(2.1, 2.5));
    }
    if d != Detail::Near {
        return;
    }
    for _ in 0..(w.len / 9.0) as u32 {
        let v = at + rng.range(2.3, 2.9);
        if h <= v + 0.6 {
            continue;
        }
        let Some(u) = room.find(rng, [0.0, 1.0], 0.35) else {
            continue;
        };
        let s = metal(rng.pick(&[0x8c8e8a, 0x55585a]));
        if rng.chance(0.5) {
            louver(b, p, s, f, [u - 0.35, u + 0.35, v, v + 0.5], 0.05);
        } else {
            // Exhaust hood.
            b.bar(
                s,
                f,
                u - 0.2,
                u + 0.2,
                v,
                v + 0.35,
                0.0,
                0.32,
                skip::BACK | skip::BOTTOM,
            );
        }
    }

    // A lamp over each door, or one in the middle of a long wall.
    let mut lamps: Vec<_> = openings
        .iter()
        .filter(|o| !matches!(o.fill, Fill::Window(_)))
        .map(|o| ((o.u0 + o.u1) / 2.0, o.v1 + 0.35))
        .collect();
    if lamps.is_empty() && w.len > 12.0 {
        lamps.push((w.len / 2.0, at + 3.2));
    }
    lamps.retain(|l| l.1 + 0.4 < h && rng.chance(0.7));
    for (i, &(u, v)) in lamps.iter().enumerate() {
        let lens = facades::wall_lamp(b, p, f, u, v, rgb(0x3a3a3a));
        // One real light per wall.
        if i > 0 {
            continue;
        }
        let color = kelvin(rng.pick(&[2200.0, 4000.0, 5000.0]));
        let candela = rng.range(120.0, 260.0);
        c.spot(
            lens + f.n * 0.15,
            f.n * 0.55 - Vec3::Z,
            color,
            candela,
            13.0,
        );
        c.wash(lens + f.n * 0.5, f.n + Vec3::Z, color, candela * 0.4);
    }

    // Tags, and squares of paint that nearly match the wall over older ones.
    for _ in 0..(w.len / 7.0) as u32 {
        let u = rng.range(1.2, (w.len - 1.2).max(1.3));
        if !room.free(u, 1.0) || !rng.chance(0.4) {
            continue;
        }
        let v = at + rng.range(0.5, 1.1);
        if rng.chance(0.55) {
            let r = [u - rng.range(0.5, 1.0), u + rng.range(0.5, 1.0)];
            let patch = Skin::new(p.matte, rgb(rng.pick(&[0xa39a8a, 0x8d8a84, 0x9a7a66])));
            let patch = if rng.chance(0.4) {
                skin.shaded(0.8)
            } else {
                patch
            };
            b.rect(patch, f, r[0], r[1], v, v + rng.range(0.6, 1.1), 0.004);
        } else {
            let tag = rng.pick(&["Kero", "SNAK", "Vibe5", "OZER", "Rasko", "MELT", "duro"]);
            let color = rgb(rng.pick(&[0x1c1c20, 0x2a4aa0, 0xa02a2a, 0xdedede, 0x5a2a80]));
            let t = Text::new(Font::Script, rng.range(0.35, 0.7), color);
            p.write_within(b, f, t, [u, v + 0.2, 0.005], 2.0, tag);
        }
    }
}

/// Electric service for each tenant: meters on a trough, a main switch, and
/// conduit to the roof and along the wall.
fn meters(
    b: &mut Builder,
    f: &Frame,
    room: &mut Room,
    cluster: [f32; 2],
    [at, h]: [f32; 2],
    rng: &mut Rng,
) {
    let count = 1 + rng.below(4);
    let half = 0.35 + 0.17 * count as f32;
    let Some(u) = room.find(rng, cluster, half) else {
        return;
    };
    let gray = metal(rng.pick(&[0x9a9c98, 0x74787a, 0xb4b6b0]));
    let glass = metal(0xdfe3e2);
    let omit = skip::BACK;
    let left = u - half;
    b.bar(
        gray,
        f,
        left,
        left + 0.5,
        at + 0.7,
        at + 1.65,
        0.0,
        0.2,
        omit,
    );
    let (a, z) = (left + 0.56, u + half);
    b.bar(gray, f, a, z, at + 1.62, at + 1.78, 0.0, 0.14, omit);
    for i in 0..count {
        let m = a + 0.07 + 0.34 * i as f32;
        b.bar(gray, f, m, m + 0.24, at + 1.05, at + 1.62, 0.0, 0.1, omit);
        b.disc(glass, f.at(m + 0.12, at + 1.4, 0.17), f.n, 0.085, 8);
        b.bar(
            gray,
            f,
            m + 0.04,
            m + 0.2,
            at + 1.32,
            at + 1.48,
            0.1,
            0.165,
            omit,
        );
    }
    let mast = left + 0.25;
    // Above vents and coolers, and behind the heads of downspouts.
    let v = h - 0.4;
    b.pipe(
        gray,
        &[f.at(mast, at + 1.65, 0.08), f.at(mast, h - 0.1, 0.08)],
        0.04,
        4,
    );
    // Up to the next door or sign on the longer side.
    let others = room.taken.iter().filter(|t| t[0] > u || t[1] < u);
    let to = if u > room.len / 2.0 {
        others.map(|t| t[1]).filter(|&z| z < u).fold(0.3, f32::max)
    } else {
        others
            .map(|t| t[0])
            .filter(|&a| a > u)
            .fold(room.len - 0.3, f32::min)
    };
    b.pipe(gray, &[f.at(mast, v, 0.05), f.at(to, v, 0.05)], 0.025, 4);
    b.bar(
        gray,
        f,
        to - 0.09,
        to + 0.09,
        v - 0.09,
        v + 0.09,
        0.0,
        0.11,
        omit,
    );
}

/// Gas meter on a bent pipe, often behind yellow posts.
fn gas(b: &mut Builder, f: &Frame, u: f32, at: f32, rng: &mut Rng) {
    let s = metal(0xa8aaa2);
    let path = [
        (-0.5, 0.0, 0.2),
        (-0.5, 0.75, 0.2),
        (0.3, 0.75, 0.2),
        (0.3, 1.1, 0.02),
    ]
    .map(|(x, v, d)| f.at(u + x, at + v, d));
    b.pipe(s, &path, 0.03, 4);
    b.bar(s, f, u - 0.2, u + 0.15, at + 0.35, at + 0.72, 0.08, 0.32, 0);
    if rng.chance(0.6) {
        let yellow = metal(0xd8ac1e);
        for x in [-0.75, 0.6] {
            let foot = f.at(u + x, at, 0.6);
            b.tube(yellow, foot, foot + Vec3::Z * 1.05, 0.06, 0.06, 6, true);
        }
    }
}

/// Air conditioner or swamp cooler on a bracket.
fn cooler(b: &mut Builder, p: &Palette, f: &Frame, u: f32, v: f32) {
    let s = metal(0xc9c6ba);
    b.bar(
        s,
        f,
        u - 0.45,
        u + 0.45,
        v,
        v + 0.75,
        0.05,
        0.65,
        skip::BACK,
    );
    louver(b, p, s, f, [u - 0.4, u + 0.4, v + 0.1, v + 0.6], 0.66);
    let iron = metal(0x55585a);
    for x in [-0.35, 0.35] {
        let u = u + x;
        b.tube(
            iron,
            f.at(u, v - 0.5, 0.0),
            f.at(u, v, 0.6),
            0.02,
            0.02,
            3,
            false,
        );
    }
}

/// Slats over an opening, `d` meters out.
fn louver(b: &mut Builder, p: &Palette, s: Skin, f: &Frame, [a, z, v0, v1]: [f32; 4], d: f32) {
    b.bar(s, f, a, z, v0, v1, 0.0, d, skip::BACK);
    let step = (v1 - v0) / 5.5;
    for i in 0..5 {
        let v = v0 + step * (i as f32 + 0.5);
        b.rect(p.void, f, a + 0.05, z - 0.05, v, v + step * 0.4, d + 0.005);
    }
}
