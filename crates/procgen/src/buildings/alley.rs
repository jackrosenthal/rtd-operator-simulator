//! What collects on walls that face alleys and parking lots.

use glam::Vec3;
use rtd_render::{Surface, kelvin};

use super::Ctx;
use super::lot::Wall;
use super::storefront::Tenant;
use crate::facades::{self, Fill, Opening};
use crate::kit::{Builder, Rng, Skin, rgb, skip};
use crate::palette::{Align, Font, Text};

/// A shop's name painted across the wall around the corner, close to the
/// street.  `left` tells which end the street is at.  Returns the ends of the
/// sign.
pub fn painted(
    c: &Ctx,
    b: &mut Builder,
    w: &Wall,
    t: &Tenant,
    left: bool,
    [at, h]: [f32; 2],
    openings: &[Opening],
) -> Option<[f32; 2]> {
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
    let paint = Skin::new(c.palette.matte, t.hue);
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
        let text = Text::new(t.font, size, t.ink).align(Align::Center);
        let to = [u, v, 0.008];
        c.palette.write_within(b, &w.f, text, to, width - 0.5, s);
    }
    Some(sign)
}

/// Downspouts, meters, vents, wall lamps, and tags on a wall `h` tall, around
/// its `openings` and a painted sign.
#[allow(clippy::too_many_arguments)]
pub fn fittings(
    c: &Ctx,
    b: &mut Builder,
    w: &Wall,
    skin: Skin,
    [at, h]: [f32; 2],
    openings: &[Opening],
    sign: Option<[f32; 2]>,
    rng: &mut Rng,
) {
    let f = &w.f;
    let p = c.palette;
    let free = |u: f32, half: f32| {
        (half + 0.2..w.len - half - 0.2).contains(&u)
            && openings
                .iter()
                .map(|o| [o.u0, o.u1])
                .chain(sign)
                .all(|[a, z]| u + half < a - 0.1 || u - half > z + 0.1)
    };
    let metal = |k: u32| Skin::new(Surface::MetalPainted.into(), rgb(k));
    let pipe = metal(rng.pick(&[0x9a9c98, 0x6a5a4a, 0xb8b4a8]));

    let gap = rng.range(7.0, 11.0);
    let mut u = rng.range(0.4, 1.2);
    while u < w.len - 0.3 && h > 2.8 {
        if free(u, 0.1) {
            let [x, z] = [u - 0.055, u + 0.055];
            b.bar(pipe, f, x, z, at + 0.15, h - 0.5, 0.02, 0.12, skip::BACK);
            b.bar(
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
            b.bar(pipe, f, x, z, at + 0.1, at + 0.2, 0.02, 0.34, skip::BACK);
        }
        u += gap;
    }

    let u = rng.range(0.8, (w.len - 0.8).max(0.9));
    if free(u, 0.6) {
        // Electric service: a panel, a round meter, and conduit.
        let s = metal(0x9a9c98);
        let (x, z) = (u - 0.3, u + 0.3);
        b.bar(s, f, x, z, at + 0.7, at + 1.6, 0.0, 0.2, skip::BACK);
        b.bar(
            s,
            f,
            u + 0.36,
            u + 0.62,
            at + 1.1,
            at + 1.5,
            0.0,
            0.12,
            skip::BACK,
        );
        b.disc(p.steel, f.at(u + 0.49, at + 1.32, 0.18), f.n, 0.085, 10);
        b.pipe(
            s,
            &[f.at(u, at + 1.6, 0.08), f.at(u, h - 0.1, 0.08)],
            0.035,
            5,
        );
    }
    let u = rng.range(1.0, (w.len - 1.0).max(1.1));
    if rng.chance(0.6) && free(u, 0.7) {
        // Gas meter on a bent pipe.
        let s = metal(0xa8aaa2);
        b.pipe(
            s,
            &[
                f.at(u - 0.5, at, 0.2),
                f.at(u - 0.5, at + 0.75, 0.2),
                f.at(u + 0.3, at + 0.75, 0.2),
                f.at(u + 0.3, at + 1.1, 0.02),
            ],
            0.03,
            5,
        );
        b.bar(s, f, u - 0.2, u + 0.15, at + 0.35, at + 0.72, 0.08, 0.32, 0);
    }
    for _ in 0..(w.len / 9.0) as u32 {
        let u = rng.range(0.8, w.len - 0.8);
        let v = at + rng.range(2.3, 2.9);
        if h > v + 0.6 && free(u, 0.35) {
            let s = metal(rng.pick(&[0x8c8e8a, 0x55585a]));
            if rng.chance(0.5) {
                // Louver.
                b.bar(s, f, u - 0.35, u + 0.35, v, v + 0.5, 0.0, 0.05, skip::BACK);
                for i in 0..5 {
                    let y = v + 0.05 + i as f32 * 0.09;
                    b.rect(p.void, f, u - 0.3, u + 0.3, y, y + 0.035, 0.055);
                }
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
    }

    // One lamp over a door, or in the middle of a long wall.
    let door = openings.iter().find(|o| !matches!(o.fill, Fill::Window(_)));
    let over = door.map(|o| ((o.u0 + o.u1) / 2.0, o.v1 + 0.35));
    let lamp = over.or((w.len > 12.0).then_some((w.len / 2.0, at + 3.2)));
    if let Some((u, v)) = lamp.filter(|l| l.1 + 0.4 < h && rng.chance(0.7)) {
        let lens = facades::wall_lamp(b, p, f, u, v, rgb(0x3a3a3a));
        let color = kelvin(rng.pick(&[2200.0, 4000.0, 5000.0]));
        c.spot(
            lens + f.n * 0.15,
            f.n * 0.55 - Vec3::Z,
            color,
            rng.range(120.0, 260.0),
            13.0,
        );
    }

    // Tags, and squares of paint that nearly match the wall over older ones.
    for _ in 0..(w.len / 7.0) as u32 {
        let u = rng.range(1.2, (w.len - 1.2).max(1.3));
        if !free(u, 1.0) || !rng.chance(0.4) {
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
