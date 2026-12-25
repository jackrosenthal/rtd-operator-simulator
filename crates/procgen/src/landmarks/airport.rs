//! Denver International Airport's hotel, above the train station.
//!
//! Heights are above the station's platforms, and shapes follow USGS lidar of
//! 2020 and DRAPP's photos of 2022.

use std::f32::consts::FRAC_PI_2;

use glam::{Vec2, Vec3};
use rtd_render::{GlassRain, Material, Shading, Surface, srgb};

use super::massing::clip;
use super::neon;
use super::stage::Stage;
use super::style::Glow;
use crate::kit::{Builder, Frame, Rng, Skin, skip};
use crate::palette::{Font, Glass, ROOM};

/// Half the depth of the hotel's slab.
const HALF: f32 = 10.6;
/// Half the length at the bottom, and growth per meter of height.
const FOOT: f32 = 82.0;
const LEAN: f32 = 0.5;
/// Plaza, bottom of the rooms, and tips of the wings.
const DECK: f32 = 20.3;
const SOFFIT: f32 = 24.9;
const TIP: f32 = 55.5;
const STORY: f32 = 2.93;
const SILL: f32 = 26.85;
const WINDOW: f32 = 2.03;
const PANE: f32 = 4.14;

/// A height, or a distance, by distance from the middle.
type Curve = [(f32, f32)];

const ROOF: &Curve = &[
    (0.0, 46.4),
    (3.0, 46.6),
    (6.0, 46.9),
    (9.0, 47.5),
    (12.0, 48.4),
    (14.0, 49.2),
    (16.0, 50.3),
    (18.0, 51.7),
    (20.0, 53.3),
    (22.0, 54.7),
    (24.0, 55.8),
    (26.0, 56.7),
    (28.0, 57.3),
    (30.0, 57.8),
    (33.0, 58.2),
    (37.0, 58.45),
    (42.0, 58.4),
    (56.0, 57.9),
    (72.0, 57.1),
    (97.5, TIP),
];

/// Lower edge of the front, where a screen of glass stands behind.
const BROW: &Curve = &[
    (0.0, 42.1),
    (2.0, 42.2),
    (4.0, 42.6),
    (6.0, 43.3),
    (8.0, 44.2),
    (10.0, 45.3),
    (12.0, 46.6),
    (14.0, 48.0),
    (16.0, 49.5),
    (18.0, 51.2),
    (20.0, 53.1),
    (22.0, 54.7),
];

const BELLY: &Curve = &[
    (0.0, 31.9),
    (3.0, 31.6),
    (6.0, 30.9),
    (9.0, 29.9),
    (12.0, 28.8),
    (15.0, 27.6),
    (18.0, 26.6),
    (21.0, 25.7),
    (24.0, 25.2),
    (28.0, SOFFIT),
];

/// Reach of the lip along the bottom of the south front.
const LIP: &Curve = &[
    (18.0, 0.0),
    (24.0, 1.3),
    (30.0, 2.7),
    (36.0, 4.2),
    (42.0, 5.0),
    (48.0, 5.0),
    (54.0, 4.4),
    (60.0, 3.7),
    (66.0, 3.1),
    (72.0, 2.2),
    (81.0, 0.0),
];

fn along(c: &Curve, u: f32) -> f32 {
    let u = u.abs();
    let i = c.partition_point(|p| p.0 <= u);
    if i == 0 || i == c.len() {
        return c[i.min(c.len() - 1)].1;
    }
    let (a, b) = (c[i - 1], c[i]);
    a.1 + (b.1 - a.1) * (u - a.0) / (b.0 - a.0)
}

fn front(u: f32) -> f32 {
    if u.abs() < 22.0 {
        along(BROW, u)
    } else {
        along(ROOF, u)
    }
}

/// Half the length of the building at a height.
fn reach(v: f32) -> f32 {
    FOOT + (v - SOFFIT) * LEAN
}

/// Distances from the middle at which the outline bends, on both sides.
fn bends(u0: f32, u1: f32) -> Vec<f32> {
    let mut us = vec![u0, u1];
    for c in [ROOF, BROW, BELLY] {
        for (u, _) in c {
            us.extend([*u, -*u].into_iter().filter(|u| u0 < *u && *u < u1));
        }
    }
    us.sort_by(f32::total_cmp);
    us.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    us
}

/// Flat polygon on a frame, with UVs in meters scaled by `cell`.
fn sheet(b: &mut Builder, s: Skin, g: &Frame, ring: &[Vec2], d: f32, cell: Vec2) {
    let base: Vec<u32> = ring
        .iter()
        .map(|p| b.vertex(g.at(p.x, p.y, d), g.n, g.r.extend(1.0), *p * cell, s.color))
        .collect();
    let idx: Vec<u32> = (1..base.len().saturating_sub(1))
        .flat_map(|i| [base[0], base[i], base[i + 1]])
        .collect();
    b.indices(s.mat, &idx);
}

/// Part of the front between two verticals and two heights, trimmed by the
/// outline of the building.
fn fill(b: &mut Builder, s: Skin, g: &Frame, [u0, u1]: [f32; 2], [v0, v1]: [f32; 2], d: f32) {
    let us = bends(u0, u1);
    let whole = us
        .iter()
        .all(|&u| front(u) >= v1 && along(BELLY, u) <= v0 && u.abs() <= reach(v0));
    let us = if whole { vec![u0, u1] } else { us };
    for w in us.windows(2) {
        let lo = [w[0], w[1]].map(|u| along(BELLY, u).clamp(v0, v1));
        let hi = [w[0], w[1]].map(|u| front(u).clamp(v0, v1));
        if hi[0] - lo[0] < 0.01 && hi[1] - lo[1] < 0.01 {
            continue;
        }
        let mut ring = vec![
            Vec2::new(w[0], lo[0]),
            Vec2::new(w[1], lo[1]),
            Vec2::new(w[1], hi[1].max(lo[1])),
            Vec2::new(w[0], hi[0].max(lo[0])),
        ];
        for side in [-1.0f32, 1.0] {
            ring = clip(&ring, Vec2::new(-side, LEAN), FOOT - SOFFIT * LEAN);
        }
        if ring.len() > 2 {
            sheet(b, s, g, &ring, d, Vec2::ONE);
        }
    }
}

/// Stretches of the front at one height.
fn runs(v: f32) -> Vec<[f32; 2]> {
    let end = reach(v);
    let inside = |u: f32| (front(u) - v).min(v - along(BELLY, u));
    let mut out: Vec<[f32; 2]> = Vec::new();
    for w in bends(-end, end).windows(2) {
        let (a, z) = (inside(w[0]), inside(w[1]));
        if a.max(z) <= 0.0 {
            continue;
        }
        let cross = w[0] + (w[1] - w[0]) * (a / (a - z)).clamp(0.0, 1.0);
        let r = [
            if a < 0.0 { cross } else { w[0] },
            if z < 0.0 { cross } else { w[1] },
        ];
        match out.last_mut().filter(|l| (l[1] - r[0]).abs() < 0.01) {
            Some(l) => l[1] = r[1],
            None => out.push(r),
        }
    }
    out
}

struct Glazing {
    /// Mirror glass over walls, over the edges of floors, and over curtains.
    wall: Skin,
    edge: Skin,
    curtain: Skin,
    lamplit: Skin,
    /// Rooms with open curtains.
    open: Skin,
    line: Skin,
}

impl Glazing {
    fn new(s: &Stage) -> Self {
        // The coating is alike on every pane; pale curtains mute the mirror.
        let mirror = |name: &str, color: u32, rough: f32| {
            s.m.custom(name, |_| Material {
                metallic: 0.6,
                ..Material::plain(srgb(color), rough)
            })
            .into()
        };
        let sheer = |name: &str, nits: f32| {
            s.m.custom(name, |_| Material {
                emissive: srgb(0xffe0b0).map(|c| c * nits),
                metallic: 0.42,
                ..Material::plain(srgb(0x52707c), 0.05)
            })
            .into()
        };
        Self {
            wall: mirror("hotel-wall", 0x445463, 0.07),
            edge: mirror("hotel-edge", 0x4a5965, 0.16),
            curtain: sheer("hotel-curtain", 0.0),
            lamplit: sheer("hotel-lamplit", 5.0),
            open: mirror("hotel-open", 0x3e4d5b, 0.05),
            line: s.paint(0x7f8a90),
        }
    }
}

/// Whether guest rooms look out at a pane, counted outward from the middle,
/// on a floor.  The north front has rooms from end to end.
fn rooms(pane: i32, floor: i32, south: bool) -> bool {
    // Panes 7 and 8, and 14 to 16, cover stairs and closets.
    let middle = [7, 5, 0, 0, 2, 3, 4, 5, 6][floor as usize];
    match pane {
        0..=6 => pane >= middle,
        7 | 8 | 14 | 15 | 16 => !south && floor > 0,
        _ => true,
    }
}

/// Edges of a pane counted from the middle; one edge lies at 36.6 m.
fn pane(i: i32) -> [f32; 2] {
    let at = |i: i32| (36.6 + (i - 9) as f32 * PANE).max(0.0);
    [at(i), at(i + 1)]
}

fn wing_front(s: &mut Stage, g: &Frame, x: &Glazing, south: bool) {
    let far = s.far();
    let top = 59.0;
    fill(&mut s.b, x.edge, g, [-97.6, 97.6], [SOFFIT, SILL], 0.0);
    let mut rng = Rng::new(1 + south as u64);
    for floor in 0..10 {
        let v0 = SILL + floor as f32 * STORY;
        let v1 = v0 + WINDOW;
        let above = if floor == 9 { top } else { v0 + STORY };
        let skin = if floor == 9 { x.wall } else { x.edge };
        fill(&mut s.b, skin, g, [-97.6, 97.6], [v1, above], 0.0);
        if floor == 9 {
            fill(&mut s.b, x.wall, g, [-97.6, 97.6], [v0, v1], 0.0);
            continue;
        }
        let last = (0..24).find(|i| pane(*i)[0] > reach(v1)).unwrap_or(24);
        for side in [-1.0f32, 1.0] {
            let mut i = 0;
            while i < last {
                let kind = rooms(i, floor, south);
                let mut j = i + 1;
                while j < last && rooms(j, floor, south) == kind && (far || !kind) {
                    j += 1;
                }
                let (a, z) = (pane(i)[0], pane(j - 1)[1]);
                i = j;
                let u = |t: f32| (a + (z - a) * t) * side;
                let mut part = |t0: f32, t1: f32, skin: Skin| {
                    let (p, q) = (u(t0), u(t1));
                    fill(&mut s.b, skin, g, [p.min(q), p.max(q)], [v0, v1], 0.0);
                };
                if !kind || far {
                    part(0.0, 1.0, if kind { x.curtain } else { x.wall });
                    continue;
                }
                let lit = rng.chance(0.3);
                let shade = rng.range(0.86, 1.0);
                let cloth = if lit { x.lamplit } else { x.curtain }.shaded(shade);
                let open = match rng.below(14) {
                    0 => 0.45,
                    1 => 0.22,
                    _ => 0.0,
                };
                if open > 0.0 && z < reach(v0) {
                    let cut = if rng.chance(0.5) { 1.0 - open } else { open };
                    let (dark, drawn) = if cut < 0.5 {
                        ([0.0, cut], [cut, 1.0])
                    } else {
                        ([cut, 1.0], [0.0, cut])
                    };
                    part(drawn[0], drawn[1], cloth);
                    part(dark[0], dark[1], x.open);
                } else {
                    part(0.0, 1.0, cloth);
                }
            }
        }
    }
    if far {
        return;
    }
    // Aluminum ledges above and below the windows.
    let near = s.near();
    let omit = if near {
        skip::BACK
    } else {
        skip::BACK | skip::CAPS | skip::ENDS
    };
    for floor in 0..10 {
        let v = SILL + floor as f32 * STORY;
        for v in [v, v + WINDOW] {
            for [a, z] in runs(v) {
                s.b.bar(x.line, g, a, z, v - 0.06, v + 0.06, 0.0, 0.18, omit);
            }
        }
    }
    let joint = s.paint(0x23303a);
    for side in [-1.0f32, 1.0] {
        for i in 0..24 {
            let u = pane(i)[1] * side;
            let lo = along(BELLY, u).max(SOFFIT + (u.abs() - FOOT).max(0.0) / LEAN);
            let hi = front(u);
            if hi > lo + 0.5 && u.abs() < 97.0 {
                s.b.rect(joint, g, u - 0.035, u + 0.035, lo, hi, 0.02);
            }
        }
    }
    // Louvers of the machine rooms.
    let slats = s.paint(0x99a0a2);
    let v = SILL + 9.0 * STORY;
    for (i, wide) in [(7, 1), (9, 5), (17, 1)] {
        for side in [-1.0f32, 1.0] {
            for j in i..i + wide {
                let [a, z] = pane(j).map(|u| u * side);
                let (a, z) = (a.min(z) + 0.1, a.max(z) - 0.1);
                let n = if near { 7 } else { 1 };
                let h = (WINDOW - 0.3) / n as f32;
                for k in 0..n {
                    let v = v + 0.15 + k as f32 * h;
                    let tone = if k % 2 == 0 {
                        slats
                    } else {
                        slats.shaded(0.62)
                    };
                    s.b.rect(tone, g, a, z, v, v + h, 0.03);
                }
            }
        }
    }
    let sign = |s: &mut Stage, u: f32, h: f32, text: &str| {
        let at = [u, SILL + 9.0 * STORY + 0.25, 0.35];
        neon::letters(s, g, at, Font::Sans, h, Some(Glow::White), 0xffffff, text);
    };
    sign(s, -86.4, 1.95, "W");
    sign(s, -82.3, 1.5, "ESTIN");
}

/// Glass hotel shaped like a pilot's wings: a slab whose ends lean out, with
/// two shoulders and a dip between them.
pub fn hotel(s: &mut Stage) {
    // The slab turns 0.4 degrees off the compass.
    let f = Frame::facing(Vec3::new(1.8, -0.65, s.datum), -FRAC_PI_2 - 0.0065);
    let x = Glazing::new(s);
    let trim = s.paint(0xa2aaaf);
    let deck = Skin::from(Surface::RoofMembrane);
    for south in [true, false] {
        let g = if south { f } else { f.flipped() };
        wing_front(s, &g.moved(0.0, 0.0, HALF), &x, south);
    }
    ends(s, &f, &x);
    // Roof behind a parapet, and the screens in the dip.
    let us: Vec<f32> = if s.far() {
        [
            -97.4, -70.0, -34.0, -24.0, -14.0, 0.0, 14.0, 24.0, 34.0, 70.0, 97.4,
        ]
        .into()
    } else {
        bends(-97.5, 97.5)
    };
    let back = |u: f32| (along(ROOF, u) - front(u)).clamp(0.0, 1.0) * 0.9;
    let glow = s.m.glow(Glow::White);
    let near = s.near();
    let far = s.far();
    for w in us.windows(2) {
        let (a, z) = (w[0], w[1]);
        let r = |u: f32| along(ROOF, u);
        s.b.quad(
            deck,
            [
                f.at(a, r(a) - 1.1, HALF - 0.5),
                f.at(z, r(z) - 1.1, HALF - 0.5),
                f.at(z, r(z) - 1.1, 0.5 - HALF),
                f.at(a, r(a) - 1.1, 0.5 - HALF),
            ],
        );
        for g in [f, f.flipped()] {
            // Four corners along a strip of constant height and depth.
            let strip = |[v0, d0]: [f32; 2], [v1, d1]: [f32; 2], c: fn(f32) -> f32| {
                [
                    g.at(a, c(a) + v0, HALF - back(a) + d0),
                    g.at(z, c(z) + v0, HALF - back(z) + d0),
                    g.at(z, c(z) + v1, HALF - back(z) + d1),
                    g.at(a, c(a) + v1, HALF - back(a) + d1),
                ]
            };
            let roof: fn(f32) -> f32 = |u| along(ROOF, u);
            s.b.quad(trim, strip([-0.45, 0.14], [0.0, 0.14], roof));
            s.b.quad(trim, strip([0.0, 0.14], [0.0, -0.5], roof));
            if !far {
                s.b.quad(trim, {
                    let q = strip([-1.1, -0.5], [0.0, -0.5], roof);
                    [q[1], q[0], q[3], q[2]]
                });
            }
            s.b.quad(glow, strip([-0.62, 0.1], [-0.45, 0.1], roof));
            if back(a) + back(z) > 0.0 {
                let up = [a, z].map(|u| [front(u), r(u), HALF - back(u)]);
                let p = |i: usize, v: usize| g.at([a, z][i], up[i][v], up[i][2]);
                s.b.quad(x.wall, [p(0, 0), p(1, 0), p(1, 1), p(0, 1)]);
                let e = |u: f32, v: f32, d: f32| g.at(u, front(u) + v, d);
                s.b.quad(
                    trim,
                    [
                        e(a, 0.0, HALF + 0.14),
                        e(z, 0.0, HALF + 0.14),
                        p(1, 0),
                        p(0, 0),
                    ],
                );
                let face =
                    |v0: f32, v1: f32, d: f32| [e(a, v0, d), e(z, v0, d), e(z, v1, d), e(a, v1, d)];
                s.b.quad(trim, face(-0.4, 0.0, HALF + 0.14));
            }
            // Bottom edge.
            let v = |u: f32| along(BELLY, u);
            if a.abs().min(z.abs()) < FOOT {
                let (a, z) = (a.max(-FOOT), z.min(FOOT));
                s.b.quad(
                    trim,
                    [
                        g.at(a, v(a) - 0.1, HALF + 0.12),
                        g.at(z, v(z) - 0.1, HALF + 0.12),
                        g.at(z, v(z) + 0.5, HALF + 0.12),
                        g.at(a, v(a) + 0.5, HALF + 0.12),
                    ],
                );
            }
        }
        let (a, z) = (a.max(-FOOT), z.min(FOOT));
        if z > a {
            let v = |u: f32| along(BELLY, u) - 0.1;
            let d = HALF + 0.12;
            s.b.shaded(90, |b| {
                b.quad(
                    trim,
                    [
                        f.at(z, v(z), d),
                        f.at(a, v(a), d),
                        f.at(a, v(a), -d),
                        f.at(z, v(z), -d),
                    ],
                );
            });
        }
    }
    if !far {
        lip(s, &f, trim);
    }
    podium(s, &f, &x);
    let station = Vault {
        crown: 20.25,
        radius: 30.6,
        foot: 0.0,
        north: |v| 40.4 - v * 1.62,
        south: |v| 74.4 - (20.25 - v) * 1.68,
        rows: 14,
    };
    let plaza = Vault {
        crown: 31.75,
        radius: 24.4,
        foot: DECK,
        north: |v| -50.6 + (31.75 - v) * 4.0,
        south: |v| 31.4 - (31.75 - v) * 2.0,
        rows: 12,
    };
    station.draw(s, &f);
    plaza.draw(s, &f);
    if !far {
        buttresses(s, &f);
    }
    if near {
        for i in 0..4 {
            let at = f.at(0.0, 15.0, 12.0 + i as f32 * 16.0);
            s.lamp(at, [1.0, 0.97, 0.92], 2500.0, 32.0);
        }
        for d in [-34.0, -18.0, 20.0] {
            s.lamp(f.at(0.0, 28.0, d), [1.0, 0.95, 0.86], 1200.0, 24.0);
        }
    }
}

/// The two leaning walls at the tips.
fn ends(s: &mut Stage, f: &Frame, x: &Glazing) {
    let far = s.far();
    let trim = s.paint(0xa2aaaf);
    for side in [-1.0f32, 1.0] {
        // `t` runs along the wall from the left, seen from outside.
        let p = |t: f32, v: f32, k: f32| f.at(side * (reach(v) + k), v, -side * t);
        let row = |s: &mut Stage, skin: Skin, v0: f32, v1: f32, k: f32| {
            let q = [
                p(-HALF, v0, k),
                p(HALF, v0, k),
                p(HALF, v1, k),
                p(-HALF, v1, k),
            ];
            s.b.quad(skin, q);
        };
        row(s, x.wall, SOFFIT, TIP, 0.0);
        if far {
            continue;
        }
        for floor in 0..10 {
            let v = SILL + floor as f32 * STORY;
            row(s, x.line, v - 0.05, v + 0.05, 0.06);
            row(s, x.edge, v + WINDOW, (v + STORY).min(TIP), 0.03);
        }
        for i in 0..=5 {
            let t = -HALF + i as f32 / 5.0 * 2.0 * HALF;
            let wide = if i % 5 == 0 { 0.22 } else { 0.06 };
            let t = t.clamp(-HALF + wide, HALF - wide);
            s.b.quad(
                trim,
                [
                    p(t - wide, SOFFIT, 0.08),
                    p(t + wide, SOFFIT, 0.08),
                    p(t + wide, TIP, 0.08),
                    p(t - wide, TIP, 0.08),
                ],
            );
        }
    }
}

/// Silver shelf that swells from the bottom of the south front.
fn lip(s: &mut Stage, f: &Frame, trim: Skin) {
    for side in [-1.0f32, 1.0] {
        for w in LIP.windows(2) {
            let (a, z) = if side > 0.0 {
                (w[0], w[1])
            } else {
                (w[1], w[0])
            };
            let e = |p: (f32, f32), v: f32| {
                let v = v + along(BELLY, p.0) - SOFFIT;
                [
                    f.at(p.0 * side, v, HALF),
                    f.at(p.0 * side, v, HALF + p.1 + 0.14),
                ]
            };
            let ([a0, a1], [z0, z1]) = (e(a, 24.9), e(z, 24.9));
            let ([c0, c1], [y0, y1]) = (e(a, 24.35), e(z, 24.35));
            s.b.quad(trim, [a1, z1, z0, a0]);
            s.b.quad(trim, [c1, y1, z1, a1]);
            s.b.shaded(110, |b| b.quad(trim, [y1, c1, c0, y0]));
        }
    }
}

/// Edge of the plaza to the south, by distance from the middle.
const EDGE: &Curve = &[
    (21.5, 18.0),
    (36.0, 17.5),
    (48.0, 16.6),
    (60.0, 15.5),
    (72.0, 14.2),
    (77.0, 13.6),
];

/// Lobby below the rooms, the plaza, and the walls down to the station.
fn podium(s: &mut Stage, f: &Frame, x: &Glazing) {
    let stone = s.tint(Surface::ConcretePanel, 0xa48b6b);
    let paving = Skin::new(Surface::Pavers.into(), crate::kit::rgb(0xd8c8ae));
    let far = s.far();
    let glass = s.p.glass(Glass::Dark);
    let metal = s.paint(0x8f979b);
    let ceiling = s.paint(0xa88458);
    let wide = 77.0;
    let inner = 21.5;
    let north = -42.0;
    // Plaza, open above the tracks south of the slab.
    let mut lay = |a: f32, z: f32, d0: f32, d1: [f32; 2]| {
        let top = [
            f.at(a, DECK, d1[0]),
            f.at(z, DECK, d1[1]),
            f.at(z, DECK, d0),
            f.at(a, DECK, d0),
        ];
        s.b.quad(paving, top);
        if !far {
            let low = top.map(|p| p - Vec3::Z * 1.4);
            s.b.shaded(70, |b| {
                b.quad(stone, [low[1], low[0], low[3], low[2]]);
            });
        }
    };
    lay(-inner, inner, north, [HALF, HALF]);
    // Bridges to the terminal, between wells that light the bus gates.
    for [a, z] in [[-19.0, 19.0], [-wide, -57.0], [57.0, wide]] {
        lay(a, z, -56.5, [north, north]);
    }
    for side in [-1.0f32, 1.0] {
        for w in EDGE.windows(2) {
            let (a, z) = if side > 0.0 {
                (w[0], w[1])
            } else {
                (w[1], w[0])
            };
            lay(a.0 * side, z.0 * side, north, [a.1, z.1]);
        }
    }
    let fascia = |b: &mut Builder, a: Vec3, z: Vec3| {
        let g = Frame::wall(a, z);
        let len = a.distance(z);
        b.bar(
            stone,
            &g,
            0.0,
            len,
            -2.0,
            0.0,
            -0.4,
            0.05,
            skip::CAPS | skip::BACK,
        );
        if !far {
            b.rect(s.p.clear, &g, 0.0, len, 0.1, 1.1, 0.0);
            b.bar(metal, &g, 0.0, len, 1.1, 1.16, -0.05, 0.03, 0);
        }
    };
    let b = &mut s.b;
    for side in [-1.0f32, 1.0] {
        for w in EDGE.windows(2) {
            let (a, z) = if side > 0.0 {
                (w[0], w[1])
            } else {
                (w[1], w[0])
            };
            fascia(b, f.at(a.0 * side, DECK, a.1), f.at(z.0 * side, DECK, z.1));
        }
        let (n, c) = (
            f.at(wide * side, DECK, north),
            f.at(wide * side, DECK, 13.6),
        );
        if side > 0.0 {
            fascia(b, c, n);
        } else {
            fascia(b, n, c);
        }
    }
    fascia(b, f.at(wide, DECK, north), f.at(-wide, DECK, north));
    // Lobby glass, set back under the rooms.
    for g in [*f, f.flipped()] {
        let g = g.moved(0.0, 0.0, HALF - 2.2);
        for side in [-1.0f32, 1.0] {
            let (a, z) = (inner * side, 71.0 * side);
            let (a, z) = (a.min(z), a.max(z));
            let cell = ROOM / Vec2::new(4.0, SOFFIT - DECK);
            let at = [Vec2::new(a, DECK) * cell, Vec2::new(z, SOFFIT) * cell];
            let at = at.map(|p| p - Vec2::new(0.0, DECK * cell.y));
            b.rect_uv(glass, &g, [a, z, DECK, SOFFIT], 0.0, at);
            if far {
                continue;
            }
            for i in 0..=12 {
                let u = a + (z - a) * i as f32 / 12.0;
                b.bar(
                    metal,
                    &g,
                    u - 0.05,
                    u + 0.05,
                    DECK,
                    SOFFIT,
                    0.0,
                    0.12,
                    skip::CAPS,
                );
            }
            b.bar(metal, &g, a, z, 23.2, 23.4, 0.0, 0.12, 0);
        }
    }
    for side in [-1.0f32, 1.0] {
        let g = Frame::wall(
            f.at(71.0 * side, 0.0, side * (HALF - 2.2)),
            f.at(71.0 * side, 0.0, -side * (HALF - 2.2)),
        );
        b.rect(glass, &g, 0.0, 2.0 * HALF - 4.4, DECK, SOFFIT, 0.0);
        if far {
            continue;
        }
        // Forked columns under the tips.
        for d in [-7.5f32, 7.5] {
            for (du, dd) in [(-1.8f32, 0.0f32), (1.8, 0.0)] {
                let foot = f.at(75.5 * side, DECK, d);
                let head = f.at(77.0 * side + du, SOFFIT, d + dd);
                b.tube(
                    stone,
                    foot,
                    head,
                    0.35,
                    0.45,
                    if s.detail == crate::facades::Detail::Near {
                        8
                    } else {
                        4
                    },
                    false,
                );
            }
        }
    }
    // Glass between the plaza and the station, inside walls of tan precast
    // that step back along a slope.
    let slope: &Curve = &[(29.0, 2.0), (36.0, 7.5), (51.0, 18.3)];
    let g = f.moved(0.0, 0.0, HALF + 2.0);
    b.rect(x.wall, &g, -52.0, 52.0, -1.0, 18.4, -0.6);
    for side in [-1.0f32, 1.0] {
        for w in slope.windows(2) {
            let mut ring = [
                (w[0].0, -1.5),
                (wide, -1.5),
                (wide, w[1].1),
                (w[1].0, w[1].1),
                (w[0].0, w[0].1),
            ]
            .map(|(u, v)| Vec2::new(u * side, v));
            if w[0].0 > slope[0].0 {
                ring = [
                    (w[0].0, w[0].1),
                    (wide, w[0].1),
                    (wide, w[1].1),
                    (w[1].0, w[1].1),
                    (w[0].0, w[0].1),
                ]
                .map(|(u, v)| Vec2::new(u * side, v));
            }
            if side < 0.0 {
                ring.reverse();
            }
            sheet(b, stone, &g, &ring, 0.0, Vec2::ONE);
        }
        // Return walls under the ends.
        let [south, north] = [HALF + 2.0, -22.0].map(|d| f.at(wide * side, 0.0, d));
        let g = if side > 0.0 {
            Frame::wall(south, north)
        } else {
            Frame::wall(north, south)
        };
        b.rect(stone, &g, 0.0, HALF + 24.0, -1.5, 18.4, 0.0);
        if far {
            continue;
        }
        // The roof of the bus hall carries the northern row.
        for (d, low) in [(-26.0f32, -1.0), (-36.2, 5.5)] {
            for u in [30.0, 53.0, 76.0f32] {
                let (foot, head) = (f.at(u * side, low, d), f.at(u * side, 19.0, d));
                b.tube(stone, foot, head, 0.6, 0.6, 8, false);
            }
        }
    }
    if far {
        return;
    }
    for i in -13..=13 {
        let u = i as f32 * 4.0;
        b.bar(
            metal,
            &g,
            u - 0.05,
            u + 0.05,
            -1.0,
            18.4,
            -0.6,
            -0.45,
            skip::CAPS,
        );
    }
    for v in [4.6, 9.2, 13.8] {
        b.bar(
            metal,
            &g,
            -52.0,
            52.0,
            v - 0.1,
            v + 0.1,
            -0.6,
            -0.45,
            skip::ENDS,
        );
    }
    // Restaurant in the arch below the dip, on a floor above the passage from
    // the plaza to the overlook.
    let warm = s.m.glow(Glow::Bulb);
    let floor = 24.4;
    let wide = 19.0;
    for g in [*f, f.flipped()] {
        let g = g.moved(0.0, 0.0, HALF - 3.0);
        b.bar(
            metal,
            &g,
            -wide,
            wide,
            floor - 0.7,
            floor,
            -0.4,
            0.2,
            skip::ENDS,
        );
        let v = |u: f32| (along(BELLY, u) - 0.1).max(floor);
        for w in bends(-wide, wide).windows(2) {
            let (a, z) = (w[0], w[1]);
            let ring = [(a, floor), (z, floor), (z, v(z)), (a, v(a))].map(Vec2::from);
            sheet(b, Skin::from(s.p.clear), &g, &ring, 0.0, Vec2::ONE);
        }
        for i in -6..=6 {
            let u = i as f32 * 3.0;
            b.bar(
                metal,
                &g,
                u - 0.05,
                u + 0.05,
                floor,
                v(u),
                0.0,
                0.15,
                skip::CAPS,
            );
        }
    }
    let under = f.shelf(0.0, floor - 0.7, 0.0);
    let deep = HALF - 3.0;
    b.shaded(80, |b| {
        b.rect(ceiling, &under, -wide, wide, -deep, deep, 0.0);
        b.rect(
            ceiling,
            &Frame {
                up: -under.up,
                n: -under.n,
                ..under
            },
            -wide,
            wide,
            -deep,
            deep,
            0.0,
        );
    });
    for i in -4..=4 {
        for k in -1..=1 {
            let (u, d) = (i as f32 * 3.6, k as f32 * 4.6);
            let v = along(BELLY, u) - 1.0;
            let turn = if (i + k) % 2 == 0 { 1.2 } else { -1.2 };
            b.tube(
                warm,
                f.at(u - 1.2, v, d - turn),
                f.at(u + 1.2, v, d + turn),
                0.05,
                0.05,
                4,
                false,
            );
        }
    }
}

/// Glass vault over the tracks or the plaza: part of a cylinder which runs
/// north to south, cut by two leaning planes.
struct Vault {
    crown: f32,
    radius: f32,
    foot: f32,
    /// Distance south at which each end cuts off, by height.
    north: fn(f32) -> f32,
    south: fn(f32) -> f32,
    /// Bays from foot to foot.
    rows: u32,
}

impl Vault {
    /// Angle from the crown to the foot.
    fn spread(&self) -> f32 {
        (1.0 - (self.crown - self.foot) / self.radius).acos()
    }

    fn height(&self, a: f32) -> f32 {
        self.crown - self.radius * (1.0 - a.cos())
    }

    fn at(&self, f: &Frame, a: f32, d: f32, out: f32) -> Vec3 {
        let (sin, cos) = a.sin_cos();
        let r = self.radius + out;
        f.at(sin * r, self.crown - self.radius + cos * r, d)
    }

    fn ends(&self, a: f32) -> [f32; 2] {
        let v = self.height(a);
        let (n, s) = ((self.north)(v), (self.south)(v));
        [n.min(s), s]
    }

    fn draw(&self, s: &mut Stage, f: &Frame) {
        let steel = s.paint(0x6c7372);
        let rim = s.paint(0xa3a9ab);
        let glass = s.m.custom("vault-glass", |_| Material {
            double_sided: true,
            shading: Shading::Glass {
                opacity: 0.32,
                rain: GlassRain::None,
            },
            ..Material::plain(srgb(0xc4dcd8), 0.04)
        });
        let far = s.far();
        let near = s.near();
        let spread = self.spread();
        let n = if far { 8 } else { self.rows };
        let angle = |i: f32| (i / n as f32 * 2.0 - 1.0) * spread;
        for i in 0..n {
            let (a, z) = (angle(i as f32), angle(i as f32 + 1.0));
            let ([a0, a1], [z0, z1]) = (self.ends(a), self.ends(z));
            s.b.quad(
                glass,
                [
                    self.at(f, a, a1, 0.25),
                    self.at(f, z, z1, 0.25),
                    self.at(f, z, z0, 0.25),
                    self.at(f, a, a0, 0.25),
                ],
            );
        }
        // Steel box along each cut edge.
        let steps = if far {
            10
        } else if near {
            40
        } else {
            20
        };
        for (end, out) in [(0usize, -1.0f32), (1, 1.0)] {
            let mut last: Option<[Vec3; 4]> = None;
            for i in 0..=steps {
                let a = (i as f32 / steps as f32 * 2.0 - 1.0) * spread;
                let d = self.ends(a)[end];
                let ring = [(0.45, -0.1), (0.45, 0.6), (-0.75, 0.45), (-0.75, -0.1)]
                    .map(|(r, k): (f32, f32)| self.at(f, a, d + k * out, r));
                if let Some(l) = last {
                    for k in 0..4 {
                        let m = (k + 1) % 4;
                        let q = [l[k], ring[k], ring[m], l[m]];
                        s.b.quad(
                            rim,
                            if out > 0.0 {
                                [q[3], q[2], q[1], q[0]]
                            } else {
                                q
                            },
                        );
                    }
                }
                last = Some(ring);
            }
        }
        if far {
            return;
        }
        // Three directions of beams meet at each node.
        let sides = 4;
        let r = 0.21;
        for i in 1..n {
            let a = angle(i as f32);
            let [d0, d1] = self.ends(a);
            s.b.tube(
                steel,
                self.at(f, a, d0, 0.0),
                self.at(f, a, d1, 0.0),
                r * 0.7,
                r * 0.7,
                sides,
                false,
            );
        }
        let pitch = 6.4;
        let clear = |a: f32, d: f32| {
            let [d0, d1] = self.ends(a);
            (d - d0).min(d1 - d)
        };
        for i in 0..n {
            let (a, z) = (angle(i as f32), angle(i as f32 + 1.0));
            let odd = (i % 2) as f32 * 0.5;
            for j in -14..14 {
                for turn in [-0.5f32, 0.5] {
                    let d0 = (j as f32 + odd) * pitch;
                    let d1 = d0 + turn * pitch;
                    let (c0, c1) = (clear(a, d0), clear(z, d1));
                    if c0.max(c1) <= 0.0 {
                        continue;
                    }
                    let t = |c: f32, o: f32| if c < 0.0 { c / (c - o) } else { 0.0 };
                    let (t0, t1) = (t(c0, c1), 1.0 - t(c1, c0));
                    let p = |t: f32| self.at(f, a + (z - a) * t, d0 + (d1 - d0) * t, 0.0);
                    s.b.tube(steel, p(t0), p(t1), r, r, sides, false);
                }
            }
        }
    }
}

/// Concrete walls that rise to carry the station vault's rims.
fn buttresses(s: &mut Stage, f: &Frame) {
    let concrete = s.tint(Surface::ConcretePanel, 0xa9a69e);
    let shape = [
        (18.0f32, -1.5f32),
        (18.0, 0.2),
        (24.0, 1.0),
        (28.5, 2.8),
        (31.8, 5.2),
        (40.6, 0.0),
        (49.0, 5.0),
        (53.0, 2.8),
        (58.0, 1.0),
        (66.0, 0.2),
        (66.0, -1.5),
    ];
    for side in [-1.0f32, 1.0] {
        for w in shape[1..shape.len() - 1].windows(2) {
            let [a, z] = [w[0], w[1]];
            let p = |(d, v): (f32, f32), k: f32| f.at(side * (27.6 + k - v * 0.12), v, d);
            let low = |(d, _): (f32, f32), k: f32| f.at(side * (27.6 + k), -1.5, d);
            // Outer and inner faces, and the top.
            for (k, flip) in [(1.2, side < 0.0), (0.0, side > 0.0)] {
                let q = [low(z, k), low(a, k), p(a, k), p(z, k)];
                s.b.quad(concrete, if flip { [q[1], q[0], q[3], q[2]] } else { q });
            }
            let q = [p(z, 1.2), p(a, 1.2), p(a, 0.0), p(z, 0.0)];
            s.b.quad(
                concrete,
                if side < 0.0 {
                    [q[1], q[0], q[3], q[2]]
                } else {
                    q
                },
            );
        }
    }
}
