//! Iron canopy of 1914 around the middle blocks: milky glass on purlins and
//! brackets, a cast fascia with a scalloped crest, and rods to lions' heads.

use glam::{Vec2, Vec3};

use super::center::{STRIP, sided};
use super::masonry::{along, curve, flat, solid, sweep};
use super::relief::{carve, dome, leaf, plate};
use super::sides::{FACE, SIDE};
use super::{FRONT, Work};
use crate::kit::{Frame, polygon, skip};
use crate::palette::{Align, Font, Ink, Text};

/// Paint, nearly black in the shade.
const GREEN: u32 = 0x2b3331;
/// Edges in plan: the deep middle, the ends, and the piece along each wing.
const DEEP: [f32; 2] = [23.35, 40.4];
const END: [f32; 2] = [31.75, 39.0];
const WING: [f32; 2] = [38.65, 16.5];
pub const WALL: f32 = 12.0;

const GLASS: f32 = 6.52;
const LOW: f32 = 6.2;
const CREST: f32 = 6.98;
/// Spacing of the disks.
const STEP: f32 = 0.6;

pub fn build(w: &mut Work, f: &Frame) {
    let half = [
        (DEEP[0], DEEP[1]),
        (DEEP[0], END[1]),
        (END[0], END[1]),
        (END[0], WING[1]),
        (WING[0], WING[1]),
        (WING[0], WALL),
    ];
    let edge: Vec<(f32, f32)> = half
        .iter()
        .rev()
        .map(|&(u, d)| (-u, d))
        .chain(half)
        .collect();
    let path = super::masonry::trace(f, &edge);
    fascia(w, &path);
    glass(w, f);
    if w.far() {
        return;
    }
    frame(w, f);
    rods(w, f);
    hotel(w, f);
    if w.near() {
        // Lamps under the glass.
        for u in [-20.4, -6.3, 6.3, 20.4f32] {
            w.glow(f.at(u, 5.6, 36.6), 5200.0, 330.0, 13.0);
        }
        for s in [-1.0f32, 1.0] {
            for d in [27.0, 17.0] {
                w.glow(f.at(s * 28.0, 5.6, d), 5200.0, 280.0, 12.0);
            }
        }
    }
}

fn fascia(w: &mut Work, path: &[Vec2]) {
    let iron = w.iron(GREEN);
    let profile = [
        (-0.1, LOW - 0.02),
        (0.05, LOW - 0.02),
        (0.08, LOW + 0.03),
        (0.08, LOW + 0.09),
        (0.03, LOW + 0.13),
        (0.0, LOW + 0.16),
        (0.0, 6.76),
        (0.05, 6.79),
        (0.09, 6.84),
        (0.14, 6.86),
        (0.14, 6.94),
        (0.1, CREST),
        (-0.06, CREST),
    ];
    if w.far() {
        sweep(&mut w.b, iron, path, &[(0.0, LOW), (0.05, 7.1)]);
        return;
    }
    sweep(&mut w.b, iron, path, &profile);
    // Inner face.
    let back: Vec<Vec2> = path.iter().rev().copied().collect();
    sweep(&mut w.b, iron, &back, &[(0.1, LOW - 0.02), (0.1, CREST)]);
    let (near, cell) = (w.near(), w.cell(0.028));
    let steps = if near { 10 } else { 4 };
    let b = &mut w.b;
    along(path, 0.0, STEP, |g, step| {
        // Crest: a scallop over each disk, thick like cast iron.
        let half = step / 2.0;
        let top: Vec<Vec2> = (0..=steps)
            .map(|i| {
                let a = std::f32::consts::PI * i as f32 / steps as f32;
                Vec2::new(
                    a.cos() * half * 0.94,
                    CREST - 0.02 + a.sin().powf(0.7) * 0.21,
                )
            })
            .collect();
        solid(b, iron, g, &top, [0.02, 0.1]);
        if !near {
            let ring: Vec<Vec2> = (0..8)
                .map(|i| {
                    Vec2::new(0.0, 6.56)
                        + Vec2::from_angle(i as f32 * std::f32::consts::TAU / 8.0) * 0.17
                })
                .collect();
            flat(b, iron.shaded(1.5), g, &ring, 0.03);
            return;
        }
        let hood = |p: Vec2| {
            let q = p - Vec2::new(0.0, CREST);
            let r = (q / Vec2::new(half * 0.9, 0.2)).length();
            if (0.55..0.95).contains(&r) && q.y > -0.01 {
                0.035 * (1.0 - ((r - 0.75) / 0.2).powi(2)).max(0.0).sqrt()
            } else if r < 0.4 {
                0.03 * (1.0 - r / 0.4)
            } else {
                0.0
            }
        };
        carve(
            b,
            iron.shaded(1.25),
            g,
            [-half, half, CREST - 0.01, CREST + 0.22],
            cell,
            0.1,
            hood,
        );
        // Disk, and leaves between the disks.
        let area = [-half, half, LOW + 0.17, 6.76];
        carve(b, iron.shaded(1.3), g, area, cell, 0.0, |p| {
            let q = p - Vec2::new(0.0, 6.56);
            let disk = plate(q, Vec2::ZERO, Vec2::splat(0.175), 0.05, 0.02);
            let rim = if (0.135..0.175).contains(&q.length()) {
                0.065
            } else {
                0.0
            };
            let x = Vec2::new(half - q.x.abs(), q.y.abs());
            let spray = leaf(
                x,
                Vec2::new(0.0, 0.02),
                Vec2::new(0.1, 0.19),
                0.055,
                0.05,
                2.0,
            );
            let bud = dome(x, Vec2::ZERO, Vec2::new(0.05, 0.06), 0.06);
            disk.max(rim).max(spray).max(bud)
        });
    });
}

/// Glazed areas on the right side, as `[u0, u1, d0, d1]`; mirrored on the left.
/// The first strips run toward the street, and the last two sideways.
fn areas() -> [([f32; 4], bool); 5] {
    [
        ([0.0, 9.0, FRONT, DEEP[1]], true),
        ([9.0, 16.8, FRONT + STRIP, DEEP[1]], true),
        ([16.8, DEEP[0], FACE, DEEP[1]], true),
        ([DEEP[0], END[0], WALL, END[1]], false),
        ([END[0], WING[0], WALL, WING[1]], true),
    ]
}

fn glass(w: &mut Work, f: &Frame) {
    let edge = w.iron(0xaab2ac);
    for s in [-1.0f32, 1.0] {
        for (i, ([u0, u1, d0, d1], out)) in areas().into_iter().enumerate() {
            let ring = sided(f, s, &[(u0, d1), (u1, d1), (u1, d0), (u0, d0)]);
            // The ends turn the corner around the building.
            let d2 = if i == 3 { FACE } else { d0 };
            let shape = if i == 3 {
                sided(
                    f,
                    s,
                    &[
                        (u0, d1),
                        (u1, d1),
                        (u1, d0),
                        (SIDE, d0),
                        (SIDE, d2),
                        (u0, d2),
                    ],
                )
            } else {
                ring
            };
            let poly = polygon(&shape);
            let z = f.o.z;
            w.b.floor(w.k.canopy, &poly, z + GLASS, true);
            if w.far() {
                continue;
            }
            let pitch = if w.near() { STEP } else { STEP * 2.0 };
            let mut bar = |a: (f32, f32), b: (f32, f32)| {
                let (p, q) = (f.at(s * a.0, GLASS, a.1), f.at(s * b.0, GLASS, b.1));
                let g = Frame::wall(p, q);
                let long = p.distance(q);
                w.b.bar(edge, &g, 0.0, long, -0.04, 0.045, -0.02, 0.02, skip::ENDS);
            };
            if out {
                let n = ((u1 - u0) / pitch).round() as i32;
                for k in 0..n {
                    let u = u0 + (u1 - u0) * k as f32 / n as f32;
                    bar((u, d0), (u, d1));
                }
            } else {
                let n = ((d1 - d0) / pitch).round() as i32;
                for k in 0..=n {
                    let d = d0 + (d1 - d0) * k as f32 / n as f32;
                    // Mitered at the diagonal over the corner.
                    let a = if d > d2 { SIDE + (d - d2) } else { SIDE };
                    bar((a.min(u1), d), (u1, d));
                }
                let n = ((u1 - u0) / pitch).round() as i32;
                for k in 0..n {
                    let u = u0 + (u1 - u0) * k as f32 / n as f32;
                    let from = if u > SIDE { FACE + (u - SIDE) } else { FACE };
                    bar((u, from.min(d1)), (u, d1));
                }
            }
        }
    }
}

/// Brackets from the wall and purlins between them.
fn frame(w: &mut Work, f: &Frame) {
    let iron = w.iron(GREEN);
    let under = GLASS - 0.06;
    for s in [-1.0f32, 1.0] {
        // Pairs of purlins along the front and around the corner.
        for (k, d) in [34.9, 35.2, 37.0, 37.3, 38.9, 39.2].into_iter().enumerate() {
            let end = if d < END[1] - 0.05 { END[0] } else { DEEP[0] };
            let (a, z) = (0.0f32.min(s * end), 0.0f32.max(s * end));
            w.b.bar(
                iron,
                f,
                a,
                z,
                under - 0.2,
                under,
                d - 0.05,
                d + 0.05,
                skip::ENDS,
            );
            if k % 2 == 0 && w.near() {
                w.b.bar(iron, f, a, z, under - 0.03, under, d, d + 0.3, skip::ENDS);
            }
        }
        let flank = Frame {
            o: f.at(s * SIDE, 0.0, 0.0),
            r: f.n * -s,
            up: f.up,
            n: f.r * s,
        };
        for out in [1.6, 1.9, 3.6, 3.9, 5.4, 5.7f32] {
            let ends = [s * -(FACE + 1.2), s * -WALL];
            let (a, z) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
            w.b.bar(
                iron,
                &flank,
                a,
                z,
                under - 0.2,
                under,
                out - 0.05,
                out + 0.05,
                skip::ENDS,
            );
        }
        // Beams.
        for (u, d) in [
            (3.0, FRONT),
            (9.6, FRONT + STRIP),
            (16.45, FRONT + STRIP),
            (SIDE - 1.4, FACE),
        ] {
            let reach = if u < DEEP[0] { DEEP[1] } else { END[1] } - d;
            bracket(w, &f.moved(s * u, 0.0, d), reach);
        }
        for d in [FACE - 1.4, 26.15, 21.25, 16.4] {
            bracket(w, &flank.moved(s * -d, 0.0, 0.0), END[0] - SIDE);
        }
        for u in [33.0, 37.6] {
            bracket(w, &f.moved(s * u, 0.0, WALL), WING[1] - WALL);
        }
    }
}

/// Tapered beam on a curved knee against the wall.
fn bracket(w: &mut Work, f: &Frame, reach: f32) {
    let iron = w.iron(GREEN);
    let top = GLASS - 0.08;
    // Seen from the side: `u` runs out from the wall.
    let g = Frame {
        r: f.n,
        n: -f.r,
        ..*f
    };
    let mut ring = vec![
        Vec2::new(0.0, 4.15),
        Vec2::new(0.16, 4.12),
        Vec2::new(0.3, 4.22),
    ];
    let n = if w.near() { 8 } else { 3 };
    let knee = [
        Vec2::new(0.34, 4.5),
        Vec2::new(0.42, 5.05),
        Vec2::new(0.75, 5.55),
        Vec2::new(1.45, 5.82),
    ];
    ring.extend(curve(&knee, n));
    ring.extend([
        Vec2::new(reach - 0.1, 6.16),
        Vec2::new(reach - 0.1, top),
        Vec2::new(0.0, top),
    ]);
    solid(&mut w.b, iron, &g, &ring, [-0.07, 0.07]);
    // Flanges.
    if w.near() {
        for v in ring[1..ring.len() - 1].windows(2) {
            let (p, q) = (v[0], v[1]);
            let e = (q - p).normalize_or(Vec2::X).perp() * 0.035;
            solid(
                &mut w.b,
                iron,
                &g,
                &[p - e, q - e, q + e, p + e],
                [-0.13, 0.13],
            );
        }
        w.b.bar(iron, f, -0.17, 0.17, 4.0, 6.1, 0.0, 0.07, skip::BACK);
        w.b.sphere(iron, g.at(0.2, 4.1, 0.0), 0.1, 8);
    }
}

fn rods(w: &mut Work, f: &Frame) {
    let steel = w.iron(0x4a5250);
    let sides = if w.near() { 6 } else { 3 };
    let mut rod = |a: Vec3, b: Vec3| {
        w.b.tube(steel, a, b, 0.024, 0.024, sides, false);
        let at = |t: f32| a.lerp(b, t);
        w.b.tube(steel, at(0.5), at(0.57), 0.055, 0.055, sides, true);
        w.b.tube(steel, at(0.985), b, 0.06, 0.06, sides, true);
    };
    for s in [-1.0f32, 1.0] {
        let (front, end) = (DEEP[1] - 0.5, END[1] - 0.5);
        for (u, d) in [(3.0, FRONT), (9.5, FRONT + STRIP), (16.4, FRONT + STRIP)] {
            let z = if u < 9.0 { 11.45 } else { 10.95 };
            rod(f.at(s * u, z, d + 0.2), f.at(s * u, 6.7, front));
        }
        for u in [SIDE - 0.42, SIDE - 1.35] {
            rod(f.at(s * u, 11.5, FACE + 0.2), f.at(s * (u + 0.4), 6.7, end));
        }
        rod(
            f.at(s * (SIDE + 0.1), 11.4, FACE + 0.1),
            f.at(s * (END[0] - 0.6), 6.7, end),
        );
        for d in [FACE - 0.42, 26.15, 21.25, 16.4] {
            rod(
                f.at(s * (SIDE + 0.2), 11.35, d),
                f.at(s * (END[0] - 0.5), 6.7, d),
            );
        }
        for u in [33.0, 37.4] {
            rod(
                f.at(s * u, 10.4, WALL + 0.1),
                f.at(s * u, 6.7, WING[1] - 0.4),
            );
        }
    }
}

/// Gold letters of the Crawford Hotel, hung under the fascia.
fn hotel(w: &mut Work, f: &Frame) {
    let at = f.moved(1.9, 0.0, DEEP[1] - 0.05);
    let write = |w: &mut Work, h: f32, z: f32, text: &str| {
        for (k, color) in [(0.0, 0x5c4420), (0.03, 0x8d6c36), (0.06, 0xd9b36a)] {
            let ink = if k > 0.05 { Ink::Lit } else { Ink::Paint };
            let style = Text::new(Font::Sans, h, crate::kit::rgb(color)).ink(ink);
            let style = style.align(Align::Center);
            w.p.write(&mut w.b, &at, style, [0.0, z, k], text);
        }
    };
    write(w, 0.56, 5.52, "CRAWFORD");
    write(w, 0.24, 5.18, "HOTEL");
    let steel = w.iron(GREEN);
    for u in [-1.5, 1.5f32] {
        w.b.bar(steel, &at, u - 0.02, u + 0.02, 5.2, LOW, -0.05, -0.02, 0);
    }
    w.b.bar(steel, &at, -1.6, 1.6, 5.76, 5.8, -0.05, -0.02, 0);
    w.b.bar(steel, &at, -1.6, 1.6, 5.4, 5.44, -0.05, -0.02, 0);
}
