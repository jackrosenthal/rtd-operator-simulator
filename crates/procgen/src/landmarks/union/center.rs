//! The tall middle block of 1914, from the canopy up.  The street front and
//! the track front share everything but the piers: blank panels toward the
//! street, and arched windows toward the tracks.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use super::masonry::{
    Hoop, along, courses, edge, flat, flat_holed, reveal, sheet, solid, sweep, trace,
};
use super::relief::{bar, bell, carve, cord, dome, garland, leaf, numeral, plate, shell, volute};
use super::{Work, sign};
use crate::kit::{Builder, Frame, Skin, shade, skip};

/// Centers of the arches.
pub const ARCHES: [f32; 3] = [-6.03, 0.0, 6.03];
/// Half width of the glass, height of the sill, and height of the spring.
const GLASS: f32 = 1.93;
const SILL: f32 = 7.55;
const SPRING: f32 = 13.7;
/// Half width of the recessed middle, and the edges of the piers.
pub const MIDDLE: f32 = 9.0;
pub const PIER: [f32; 2] = [9.95, 16.1];
pub const OUTER: f32 = 16.8;
/// How far the piers stand out, and the strips beside them.
pub const OUT: f32 = 1.1;
pub const STRIP: f32 = 0.7;
/// Middle and half width of a pier's panel.
pub const PANEL: f32 = 13.05;
const HALF: f32 = 1.67;
/// Lowest height drawn here.
const FOOT: f32 = 6.0;

const CORNICE: [(f32, f32); 16] = [
    (0.0, 19.72),
    (0.05, 19.78),
    (0.05, 19.9),
    (0.12, 19.96),
    (0.12, 20.04),
    (0.24, 20.12),
    (0.24, 20.62),
    (0.92, 20.64),
    (0.92, 20.86),
    (0.97, 20.88),
    (0.97, 20.96),
    (1.03, 21.02),
    (1.12, 21.1),
    (1.17, 21.24),
    (1.17, 21.3),
    (0.0, 21.42),
];

/// Left to right along the front, on a frame whose `d` is 0 at the frieze.
fn contour(back: f32) -> Vec<(f32, f32)> {
    let right = [
        (MIDDLE, 0.0),
        (MIDDLE, STRIP),
        (PIER[0], STRIP),
        (PIER[0], OUT),
        (PIER[1], OUT),
        (PIER[1], STRIP),
        (OUTER, STRIP),
        (OUTER, back),
    ];
    let left = right.iter().rev().map(|&(u, d)| (-u, d));
    left.chain(right).collect()
}

/// A plan path on the right, or its mirror image on the left.
pub fn sided(f: &Frame, side: f32, points: &[(f32, f32)]) -> Vec<Vec2> {
    if side > 0.0 {
        return trace(f, points);
    }
    let left: Vec<(f32, f32)> = points.iter().rev().map(|&(u, d)| (-u, d)).collect();
    trace(f, &left)
}

pub fn build(w: &mut Work, f: &Frame, street: bool) {
    if w.far() {
        distant(w, f, street);
        return;
    }
    walls(w, f, street);
    for u in ARCHES {
        arch(w, f, u);
    }
    frieze(w, f);
    cornice(w, f);
    attic(w, f);
    dormer(w, f, true);
    for side in [-1.0, 1.0] {
        if street {
            panel(w, f, side);
        } else {
            window(w, f, side);
        }
    }
}

/// Blocks, dark openings, and the sign.
fn distant(w: &mut Work, f: &Frame, street: bool) {
    let stone = w.k.ashlar;
    let path = trace(f, &contour(-1.0));
    sweep(
        &mut w.b,
        stone,
        &path,
        &[
            (0.0, FOOT),
            (0.0, 20.0),
            (0.5, 20.4),
            (1.1, 20.9),
            (1.1, 21.3),
            (0.0, 21.4),
        ],
    );
    let glass = w.k.blind;
    for u in ARCHES {
        let hoop = Hoop {
            u,
            sill: SILL,
            spring: SPRING,
            radius: GLASS,
        };
        flat(
            &mut w.b,
            w.k.carved.shaded(0.8),
            f,
            &hoop.outline(2.6, 8),
            0.02,
        );
        flat(&mut w.b, glass, f, &hoop.outline(GLASS, 8), 0.05);
    }
    for side in [-1.0, 1.0] {
        if !street {
            let hoop = Hoop {
                u: side * PANEL,
                sill: SILL,
                spring: 13.9,
                radius: 1.75,
            };
            flat(&mut w.b, glass, f, &hoop.outline(1.75, 6), OUT + 0.03);
        } else {
            let u = side * PANEL;
            w.b.rect(
                w.k.carved.shaded(0.86),
                f,
                u - HALF,
                u + HALF,
                8.7,
                17.2,
                OUT + 0.02,
            );
        }
        let (a, z) = if side > 0.0 {
            (9.2, 16.6)
        } else {
            (-16.6, -9.2)
        };
        w.b.bar(stone, f, a, z, 21.3, 23.5, -3.0, 1.0, skip::BOTTOM);
    }
    dormer(w, f, true);
}

fn walls(w: &mut Work, f: &Frame, street: bool) {
    let stone = w.k.ashlar;
    let near = w.near();
    let (banded, cut) = (w.k.banded, w.fine());
    // The middle, cut out around the arches.
    let steps = if near { 28 } else { 12 };
    let mut ring = vec![Vec2::new(-MIDDLE, FOOT)];
    for u in ARCHES {
        let hoop = Hoop {
            u,
            sill: FOOT,
            spring: SPRING,
            radius: 2.87,
        };
        let outline = hoop.outline(2.87, steps);
        ring.extend(outline.iter().rev());
    }
    ring.extend([
        Vec2::new(MIDDLE, FOOT),
        Vec2::new(MIDDLE, 17.0),
        Vec2::new(-MIDDLE, 17.0),
    ]);
    flat(&mut w.b, stone, f, &ring, 0.0);
    w.b.rect(stone, f, -MIDDLE, MIDDLE, 16.6, 17.1, -0.01);
    // Moldings die into the arches.
    for (a, z) in [(-8.95, -6.9), (-5.15, -0.88), (0.88, 5.15), (6.9, 8.95)] {
        let bead = [
            (0.0, 16.4),
            (0.05, 16.44),
            (0.05, 16.52),
            (0.02, 16.54),
            (0.02, 16.64),
            (0.09, 16.68),
            (0.09, 16.76),
            (0.0, 16.78),
        ];
        sweep(
            &mut w.b,
            w.k.carved,
            &trace(f, &[(a, 0.0), (z, 0.0)]),
            &bead,
        );
    }
    for side in [-1.0, 1.0] {
        let [a, z] = if street {
            [PANEL - HALF, PANEL + HALF]
        } else {
            [PANEL - 1.75, PANEL + 1.75]
        };
        let inner = [
            (MIDDLE, 0.0),
            (MIDDLE, STRIP),
            (PIER[0], STRIP),
            (PIER[0], OUT),
            (a, OUT),
        ];
        let outer = [
            (z, OUT),
            (PIER[1], OUT),
            (PIER[1], STRIP),
            (OUTER, STRIP),
            (OUTER, -1.0),
        ];
        let whole: Vec<(f32, f32)> = contour(-1.0)[8..].to_vec();
        let split = if street { 17.2 } else { 13.9 };
        for path in [&inner[..], &outer[..]] {
            courses(&mut w.b, banded, &sided(f, side, path), [FOOT, split], cut);
        }
        if street {
            courses(
                &mut w.b,
                banded,
                &sided(f, side, &whole),
                [split, 17.55],
                cut,
            );
        } else {
            let strip = [&inner[..4], &outer[1..]];
            for path in strip {
                courses(&mut w.b, banded, &sided(f, side, path), [split, 17.55], cut);
            }
        }
        let cap = [
            (0.0, 17.55),
            (0.05, 17.6),
            (0.05, 17.74),
            (0.1, 17.78),
            (0.1, 17.92),
            (0.17, 17.98),
            (0.2, 18.06),
            (0.2, 18.14),
            (0.0, 18.2),
        ];
        sweep(&mut w.b, w.k.carved, &sided(f, side, &whole), &cap);
        sweep(
            &mut w.b,
            stone,
            &sided(f, side, &whole),
            &[(0.0, 18.2), (0.0, 19.72)],
        );
        let bead = [
            (0.0, 19.28),
            (0.05, 19.32),
            (0.07, 19.38),
            (0.05, 19.44),
            (0.0, 19.46),
        ];
        sweep(&mut w.b, w.k.carved, &sided(f, side, &whole), &bead);
    }
    let middle = trace(f, &[(-MIDDLE, 0.0), (MIDDLE, 0.0)]);
    let steps = [
        (0.0, 17.0),
        (0.03, 17.04),
        (0.03, 17.28),
        (0.07, 17.31),
        (0.07, 17.52),
        (0.11, 17.55),
        (0.11, 17.72),
        (0.18, 17.8),
        (0.18, 17.88),
        (0.0, 17.94),
    ];
    sweep(&mut w.b, w.k.carved, &middle, &steps);
    sweep(&mut w.b, stone, &middle, &[(0.0, 17.94), (0.0, 19.72)]);
    let bead = [(0.0, 19.14), (0.04, 19.17), (0.06, 19.22), (0.0, 19.28)];
    sweep(&mut w.b, w.k.carved, &middle, &bead);
}

/// Ribbed surround, keystone, and glazing of one of the three great windows.
fn arch(w: &mut Work, f: &Frame, u: f32) {
    let hoop = Hoop {
        u,
        sill: SILL,
        spring: SPRING,
        radius: 2.3,
    };
    let steps = if w.near() { 36 } else { 14 };
    let carved = w.k.carved;
    // Flat ring and its outer molding.
    let long = Hoop { sill: FOOT, ..hoop };
    let ring = [
        (2.56, -0.06),
        (2.6, 0.03),
        (2.66, 0.05),
        (2.78, 0.05),
        (2.8, 0.1),
        (2.86, 0.12),
        (2.9, 0.08),
        (2.9, 0.0),
    ];
    long.sweep(&mut w.b, carved, f, &ring, steps);
    const IN: f32 = -0.66;
    if w.near() {
        ribs(w, f, &hoop);
    } else {
        let cove = [
            (GLASS, IN),
            (2.0, -0.6),
            (2.2, -0.42),
            (2.42, -0.2),
            (2.56, -0.06),
        ];
        hoop.sweep(&mut w.b, carved.shaded(0.9), f, &cove, steps);
    }
    hoop.sweep(
        &mut w.b,
        carved,
        f,
        &[(GLASS, IN - 0.2), (GLASS, IN)],
        steps,
    );
    // Sill, between the canopy and the glass.
    w.b.bar(
        carved,
        f,
        u - 2.6,
        u + 2.6,
        FOOT,
        SILL,
        -0.9,
        0.0,
        skip::BACK | skip::BOTTOM,
    );
    w.b.bar(
        carved,
        f,
        u - 2.75,
        u + 2.75,
        SILL - 0.14,
        SILL,
        0.0,
        0.1,
        skip::BACK,
    );
    glazing(
        w,
        f,
        &Hoop {
            radius: GLASS,
            ..hoop
        },
        5,
        IN - 0.14,
    );
    if w.near() {
        keystone(w, f, u);
    } else {
        w.b.bar(
            carved,
            f,
            u - 0.4,
            u + 0.4,
            15.75,
            16.95,
            -0.1,
            0.3,
            skip::BACK,
        );
    }
}

fn ribs(w: &mut Work, f: &Frame, hoop: &Hoop) {
    const PITCH: f32 = 0.158;
    const ACROSS: usize = 5;
    let count = (hoop.length() / PITCH).round();
    let pitch = hoop.length() / count;
    let per = 5;
    let n = count as usize * per;
    let fold = |i: f32| (i / per as f32).fract();
    let at = |i: f32, j: f32| {
        let t = j / ACROSS as f32;
        let (p, out) = hoop.at((i / per as f32 * pitch).min(hoop.length()), 1.0);
        let round = (1.0 - (2.0 * fold(i) - 1.0).powi(2)).max(0.0).sqrt();
        // Quarter circle, open toward the viewer, with a scalloped lip.
        let a = t * PI / 2.0;
        let lip = 0.075 * (round - 0.6) * (t > 0.99) as u8 as f32;
        let r = GLASS + 0.64 * (1.0 - a.cos()).max(0.0) + lip;
        let d = -0.66 + 0.6 * a.sin() + round * 0.045 * (0.55 + 0.45 * t);
        let q = p + out * (r - 1.0);
        f.at(q.x, q.y, d)
    };
    let tone = |i: f32, j: f32| {
        let x = (2.0 * fold(i) - 1.0).abs();
        (1.0 - 0.38 * x.powi(4)) * (0.82 + 0.036 * j)
    };
    let uv = |i: f32, j: f32| Vec2::new(i / per as f32 * pitch, j * 0.2);
    sheet(&mut w.b, w.k.carved, [n, ACROSS], at, tone, uv);
    // Round tip of each rib, over the flat ring.
    for i in 0..count as i32 {
        let (p, out) = hoop.at((i as f32 + 0.5) * pitch, 2.6);
        let c = f.at(p.x, p.y, 0.0);
        let side = Vec2::new(-out.y, out.x);
        let axis = |v: Vec2| f.r * v.x + f.up * v.y;
        let tip = |x: f32, y: f32, d: f32| c + axis(side) * x + axis(out) * y + f.n * d;
        let half = pitch * 0.46;
        let ring: Vec<Vec3> = (0..=4)
            .map(|k| {
                let a = PI * k as f32 / 4.0;
                tip(a.cos() * half, a.sin() * 0.085, 0.045)
            })
            .collect();
        let top = tip(0.0, -0.02, 0.09);
        for q in ring.windows(2) {
            w.b.tri(w.k.carved, [q[1], q[0], top]);
        }
    }
}

/// Bars and glass of a round-headed window with `lights` columns.
fn glazing(w: &mut Work, f: &Frame, hoop: &Hoop, lights: usize, d: f32) {
    let r = hoop.radius;
    let iron = w.iron(0x35453f);
    let steps = if w.near() { 28 } else { 12 };
    flat(&mut w.b, w.k.pane, f, &hoop.outline(r, steps), d);
    hoop.sweep(
        &mut w.b,
        iron,
        f,
        &[(r - 0.09, d - 0.05), (r - 0.09, d + 0.06), (r, d + 0.06)],
        steps,
    );
    let top = |x: f32| hoop.spring + (r * r - x * x).max(0.0).sqrt();
    let bay = 2.0 * r / lights as f32;
    for i in 1..lights {
        let x = -r + bay * i as f32;
        let u = hoop.u + x;
        w.b.bar(
            iron,
            f,
            u - 0.065,
            u + 0.065,
            hoop.sill,
            top(x) - 0.03,
            d - 0.05,
            d + 0.1,
            skip::CAPS,
        );
    }
    let rail = |w: &mut Work, z: f32, h: f32, out: f32| {
        let x = if z <= hoop.spring {
            r
        } else {
            (r * r - (z - hoop.spring).powi(2)).max(0.0).sqrt()
        };
        w.b.bar(
            iron,
            f,
            hoop.u - x,
            hoop.u + x,
            z - h,
            z + h,
            d - 0.03,
            d + out,
            skip::ENDS,
        );
    };
    let transom = 9.88;
    rail(w, transom, 0.06, 0.1);
    if w.near() {
        let mut z = transom + 0.8;
        while z < hoop.spring + r - 0.15 {
            rail(w, z, 0.014, 0.03);
            z += 0.8;
        }
    }
    rail(w, hoop.sill + 0.04, 0.05, 0.08);
    if !w.near() {
        return;
    }
    // Starred panels above and below thin uprights.
    for z in [transom - 0.78, hoop.sill + 0.66] {
        rail(w, z, 0.016, 0.04);
    }
    for i in 0..lights {
        let (a, z) = (
            hoop.u - r + bay * i as f32 + 0.065,
            hoop.u - r + bay * (i + 1) as f32 - 0.065,
        );
        let mid = (a + z) / 2.0;
        for (lo, hi) in [
            (transom - 0.78, transom - 0.06),
            (hoop.sill + 0.08, hoop.sill + 0.66),
        ] {
            let c = (lo + hi) / 2.0;
            for (p, q) in [
                ([a, lo], [z, hi]),
                ([a, hi], [z, lo]),
                ([mid, lo], [mid, hi]),
                ([a, c], [z, c]),
            ] {
                w.b.tube(
                    iron,
                    f.at(p[0], p[1], d + 0.03),
                    f.at(q[0], q[1], d + 0.03),
                    0.013,
                    0.013,
                    4,
                    false,
                );
            }
        }
        for x in [a + (z - a) / 3.0, a + (z - a) * 2.0 / 3.0] {
            w.b.tube(
                iron,
                f.at(x, hoop.sill + 0.66, d + 0.03),
                f.at(x, transom - 0.78, d + 0.03),
                0.011,
                0.011,
                4,
                false,
            );
        }
    }
}

/// Shell over a scroll and a shield.
fn keystone(w: &mut Work, f: &Frame, u: f32) {
    let c = Vec2::new(u, 16.35);
    let height = |p: Vec2| {
        let q = p - c;
        let x = Vec2::new(q.x.abs(), q.y);
        let body = if q.y < 0.32 && q.y > -0.5 {
            let half = 0.3 - 0.1 * (q.y + 0.1) * 0.4;
            let k = q.x.abs() / half;
            if k < 1.0 {
                let roll = 0.24 + 0.1 * (q.y * 5.0).sin();
                (roll + 0.05 * (q.x * 34.0).cos()) * (1.0 - k.powi(6)).max(0.0)
            } else {
                0.0
            }
        } else {
            0.0
        };
        let fan = shell(p, c + Vec2::Y * 0.22, Vec2::new(0.5, 0.52), 0.34, 5.0);
        let curl = volute(x, Vec2::new(0.36, 0.12), 0.17, 0.3, 1.0, 0.0);
        let low = volute(x, Vec2::new(0.27, -0.42), 0.13, 0.24, -1.0, 1.0);
        let shield = dome(q, Vec2::new(0.0, -0.68), Vec2::new(0.25, 0.24), 0.16);
        let rim = plate(q, Vec2::new(0.0, -0.68), Vec2::new(0.36, 0.33), 0.09, 0.05);
        let base = leaf(
            x,
            Vec2::new(0.1, -0.86),
            Vec2::new(0.46, -0.6),
            0.1,
            0.13,
            3.0,
        );
        [body, fan, curl, low, shield, rim, base]
            .into_iter()
            .fold(0.0, f32::max)
    };
    // The lower half hangs into the cove.
    let area = [u - 0.6, u + 0.6, 15.36, 17.12];
    let cell = w.cell(0.026);
    carve(&mut w.b, w.k.carved, f, area, cell, 0.0, height);
    w.b.bar(
        w.k.carved,
        f,
        u - 0.27,
        u + 0.27,
        15.62,
        16.2,
        -0.6,
        0.02,
        skip::BACK,
    );
}

/// "UNION STATION" in raised Roman capitals, with the shade they cast.
fn frieze(w: &mut Work, f: &Frame) {
    let carved = w.k.carved;
    capitals(w, &f.moved(0.03, -0.04, 0.0), 0.006, carved.shaded(0.3));
    if w.near() {
        capitals(w, f, 0.05, carved.shaded(1.06));
    }
}

fn capitals(w: &mut Work, f: &Frame, d: f32, s: Skin) {
    const H: f32 = 0.78;
    let z = 18.17;
    let bars = |w: &mut Work, u: f32, list: &[[f32; 4]]| {
        for r in list {
            let k = [r[0], r[1], r[2], r[3]].map(|v| v * H);
            w.b.bar(
                s,
                f,
                u + k[0],
                u + k[1],
                z + k[2],
                z + k[3],
                0.0,
                d,
                skip::BACK,
            );
        }
    };
    const T: f32 = 0.17;
    const N: f32 = 0.075;
    let foot = |x: f32, half: f32, top: bool| {
        let y = if top { 0.955 } else { 0.0 };
        [x - half, x + half, y, y + 0.045]
    };
    let slant = |w: &mut Work, u: f32, a: [f32; 2], b: [f32; 2], t: f32| {
        let v = |x: f32, y: f32| Vec2::new(u + x * H, z + y * H);
        let ring = [
            v(a[0] - t / 2.0, a[1]),
            v(a[0] + t / 2.0, a[1]),
            v(b[0] + t / 2.0, b[1]),
            v(b[0] - t / 2.0, b[1]),
        ];
        flat(&mut w.b, s, f, &ring, d);
        edge(&mut w.b, s, f, &ring, [0.0, d]);
    };
    for (c, u) in "UNIONSTATION".chars().zip([
        -5.42, -4.42, -3.42, -2.98, -1.98, 0.27, 1.05, 1.86, 2.72, 3.6, 4.04, 5.05f32,
    ]) {
        match c {
            'I' => bars(
                w,
                u,
                &[
                    [0.1, 0.1 + T, 0.0, 1.0],
                    foot(0.185, 0.17, false),
                    foot(0.185, 0.17, true),
                ],
            ),
            'T' => bars(
                w,
                u,
                &[
                    [0.36, 0.36 + T, 0.0, 1.0],
                    [0.0, 0.9, 0.93, 1.0],
                    foot(0.445, 0.18, false),
                    [0.0, 0.05, 0.76, 0.93],
                    [0.85, 0.9, 0.76, 0.93],
                ],
            ),
            'N' => {
                bars(
                    w,
                    u,
                    &[
                        [0.12, 0.12 + N, 0.0, 1.0],
                        [0.88, 0.88 + N, 0.0, 1.0],
                        foot(0.16, 0.14, false),
                        foot(0.12, 0.12, true),
                        foot(0.92, 0.14, true),
                    ],
                );
                slant(w, u, [0.87, 0.0], [0.17, 1.0], T * 1.15);
            }
            'A' => {
                slant(w, u, [0.12, 0.0], [0.47, 1.0], N);
                slant(w, u, [0.86, 0.0], [0.47, 1.0], T);
                bars(
                    w,
                    u,
                    &[
                        [0.24, 0.74, 0.32, 0.38],
                        foot(0.12, 0.13, false),
                        foot(0.86, 0.16, false),
                    ],
                );
            }
            'U' => {
                bars(
                    w,
                    u,
                    &[
                        [0.12, 0.12 + T, 0.3, 1.0],
                        [0.82, 0.82 + N, 0.3, 1.0],
                        foot(0.2, 0.18, true),
                        foot(0.86, 0.14, true),
                    ],
                );
                bowl(
                    w,
                    f,
                    s,
                    [u, z],
                    H,
                    d,
                    Vec2::new(0.505, 0.33),
                    Vec2::new(0.385, 0.33),
                    [PI, TAU],
                    T,
                    N,
                );
            }
            'O' => bowl(
                w,
                f,
                s,
                [u, z],
                H,
                d,
                Vec2::new(0.5, 0.5),
                Vec2::new(0.5, 0.5),
                [0.0, TAU],
                T,
                N,
            ),
            _ => {
                bowl(
                    w,
                    f,
                    s,
                    [u, z],
                    H,
                    d,
                    Vec2::new(0.32, 0.74),
                    Vec2::new(0.27, 0.26),
                    [0.35, 3.0 * PI / 2.0],
                    T * 0.8,
                    N,
                );
                bowl(
                    w,
                    f,
                    s,
                    [u, z],
                    H,
                    d,
                    Vec2::new(0.32, 0.26),
                    Vec2::new(0.31, 0.26),
                    [-2.8, PI / 2.0],
                    T * 0.8,
                    N,
                );
                bars(w, u, &[[0.54, 0.59, 0.74, 0.97], [0.03, 0.08, 0.03, 0.3]]);
            }
        }
    }
}

/// Curved stroke, thick at the sides and thin at the top and bottom.
#[allow(clippy::too_many_arguments)]
fn bowl(
    w: &mut Work,
    f: &Frame,
    s: Skin,
    [u, z]: [f32; 2],
    h: f32,
    d: f32,
    c: Vec2,
    r: Vec2,
    [a0, a1]: [f32; 2],
    thick: f32,
    thin: f32,
) {
    let n = if w.near() { 20 } else { 10 };
    let at = |i: usize, inner: bool| {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        let e = Vec2::from_angle(a);
        let t = thin + (thick - thin) * e.x.abs().powf(1.4);
        let k = if inner {
            r - Vec2::new(thick, thin).min(Vec2::splat(t))
        } else {
            r
        };
        Vec2::new(u, z) + (c + e * k) * h
    };
    for i in 0..n {
        let q = [at(i, true), at(i, false), at(i + 1, false), at(i + 1, true)];
        w.b.quad(s, q.map(|p| f.at(p.x, p.y, d)));
        if w.near() {
            for (p, e) in [(q[1], q[2]), (q[3], q[0])] {
                w.b.quad(
                    s,
                    [
                        f.at(p.x, p.y, 0.0),
                        f.at(e.x, e.y, 0.0),
                        f.at(e.x, e.y, d),
                        f.at(p.x, p.y, d),
                    ],
                );
            }
        }
    }
}

fn cornice(w: &mut Work, f: &Frame) {
    cap(w, &trace(f, &contour(-4.0)));
}

/// Main cornice along a plan path.
pub fn cap(w: &mut Work, path: &[Vec2]) {
    let carved = w.k.carved;
    if w.near() {
        sweep(&mut w.b, carved, path, &CORNICE);
    } else {
        let some: Vec<(f32, f32)> = [0, 3, 6, 7, 8, 13, 15].map(|i| CORNICE[i]).to_vec();
        sweep(&mut w.b, carved, path, &some);
    }
    let k = &mut w.b;
    let near = w.detail == crate::facades::Detail::Near;
    along(path, 0.0, 0.79, |g, _| {
        let s = carved;
        if near {
            k.bar(
                s,
                g,
                -0.21,
                0.21,
                20.5,
                20.63,
                0.24,
                0.88,
                skip::BACK | skip::TOP,
            );
            k.bar(
                s,
                g,
                -0.17,
                0.17,
                20.4,
                20.5,
                0.24,
                0.82,
                skip::BACK | skip::TOP,
            );
            k.bar(
                s,
                g,
                -0.15,
                0.15,
                20.22,
                20.4,
                0.24,
                0.72,
                skip::BACK | skip::TOP,
            );
            // Leaf tip on the edge above each block.
            k.lathe(
                s,
                g.at(0.0, 21.28, 1.08),
                &[(0.075, 0.0), (0.085, 0.09), (0.05, 0.17), (0.0, 0.19)],
                7,
            );
        } else {
            k.bar(
                s,
                g,
                -0.18,
                0.18,
                20.25,
                20.63,
                0.24,
                0.84,
                skip::BACK | skip::TOP,
            );
        }
    });
}

/// Parapet behind "TRAVEL by TRAIN", and the blocks over the piers.
fn attic(w: &mut Work, f: &Frame) {
    let stone = w.k.ashlar;
    let carved = w.k.carved;
    w.b.bar(stone, f, -9.2, 9.2, 21.3, 23.05, -0.7, 0.05, skip::BOTTOM);
    w.b.bar(carved, f, -9.2, 9.2, 22.92, 23.1, -0.75, 0.1, skip::BOTTOM);
    for side in [-1.0f32, 1.0] {
        let u = |a: f32, z: f32| if side > 0.0 { [a, z] } else { [-z, -a] };
        let mut block = |s: Skin, [a, z]: [f32; 2], v: [f32; 2], d: f32| {
            w.b.bar(s, f, a, z, v[0], v[1], -3.3, d, skip::BOTTOM);
        };
        block(stone, u(9.15, 9.95), [21.3, 23.4], 0.55);
        block(stone, u(16.05, 16.65), [21.3, 23.4], 0.55);
        block(stone, u(9.95, 16.05), [21.3, 23.5], 0.95);
        // Chamfered feet and a band.
        block(carved, u(9.9, 16.1), [21.3, 21.7], 1.02);
        block(carved, u(9.93, 16.07), [22.85, 22.94], 1.0);
        block(carved, u(9.1, 16.7), [22.85, 22.94], 0.6);
        let c = side * PANEL;
        let (a, z) = (c - HALF, c + HALF);
        let hole = [
            Vec2::new(c - 1.05, 21.96),
            Vec2::new(c + 1.05, 21.96),
            Vec2::new(c + 1.05, 23.06),
            Vec2::new(c - 1.05, 23.06),
        ];
        let ring = [
            Vec2::new(a, 21.3),
            Vec2::new(z, 21.3),
            Vec2::new(z, 23.65),
            Vec2::new(a, 23.65),
        ];
        flat_holed(&mut w.b, stone, f, &ring, &[hole.to_vec()], 1.12);
        reveal(&mut w.b, carved, f, &hole, [0.98, 1.12]);
        flat(&mut w.b, stone, f, &hole, 0.98);
        w.b.bar(
            stone,
            f,
            a,
            z,
            21.3,
            23.65,
            -3.4,
            1.12,
            skip::BOTTOM | skip::FRONT,
        );
        let q0 = Vec2::new(c, 22.51);
        let cell = w.cell(0.026);
        carve(
            &mut w.b,
            carved,
            f,
            [c - 1.02, c + 1.02, 21.98, 23.04],
            cell,
            0.98,
            |p| {
                let q = p - q0;
                let x = Vec2::new(q.x.abs(), q.y);
                let ball = plate(q, Vec2::ZERO, Vec2::splat(0.44), 0.17, 0.2);
                let brace = |c: f32| {
                    let bow = c + 0.07 * (1.0 - (x.y / 0.42).powi(2));
                    let k = (x.x - bow).abs() / 0.075;
                    let beads = 0.8 + 0.2 * (x.y * 42.0).cos();
                    let shaft = if k < 1.0 && x.y.abs() < 0.36 {
                        0.1 * (1.0 - k * k).sqrt() * beads
                    } else {
                        0.0
                    };
                    let end = Vec2::new(x.x, x.y.abs());
                    shaft.max(volute(end, Vec2::new(c + 0.03, 0.34), 0.11, 0.13, 1.0, 0.0))
                };
                ball.max(brace(0.53)).max(brace(0.82))
            },
        );
    }
}

/// Clock in an arched dormer, or a round louver on the sides.
pub fn dormer(w: &mut Work, f: &Frame, clock: bool) {
    let (stone, carved) = (w.k.ashlar, w.k.carved);
    let f = &f.moved(0.0, if clock { 0.45 } else { 0.0 }, -0.15);
    const Z: f32 = 23.6;
    let c = Vec2::new(0.0, 23.5);
    let hoop = Hoop {
        u: 0.0,
        sill: 22.7,
        spring: Z,
        radius: 2.45,
    };
    let steps = if w.near() { 32 } else { 12 };
    let hole: Vec<Vec2> = (0..steps)
        .map(|i| c + Vec2::from_angle(i as f32 / steps as f32 * TAU) * 1.42)
        .collect();
    flat_holed(
        &mut w.b,
        stone,
        f,
        &hoop.outline(2.5, steps),
        std::slice::from_ref(&hole),
        0.0,
    );
    hoop.sweep(&mut w.b, carved, f, &[(2.5, 0.14), (2.5, -1.0)], steps);
    let back = f.moved(0.0, 0.0, -1.0);
    hoop.sweep(
        &mut w.b,
        w.k.seam,
        &back,
        &[(2.38, 0.0), (2.38, -5.0)],
        steps,
    );
    if !w.far() {
        hoop.sweep(
            &mut w.b,
            carved,
            f,
            &[(2.2, 0.0), (2.22, 0.1), (2.3, 0.14), (2.5, 0.14)],
            steps,
        );
        wreath(w, f, &hoop);
        if clock {
            // Leaves under the dial.
            let cell = w.cell(0.04);
            carve(
                &mut w.b,
                carved,
                f,
                [-1.7, 1.7, 21.75, 22.8],
                cell,
                0.14,
                |p| {
                    let q = p - Vec2::new(0.0, 22.05);
                    let x = Vec2::new(q.x.abs(), q.y);
                    let fan = shell(
                        -q * Vec2::new(1.0, 1.0) + Vec2::Y * 0.02,
                        Vec2::ZERO,
                        Vec2::new(0.5, 0.3),
                        0.14,
                        5.0,
                    );
                    let l1 = leaf(
                        x,
                        Vec2::new(0.15, 0.05),
                        Vec2::new(1.05, 0.3),
                        0.17,
                        0.14,
                        5.0,
                    );
                    let l2 = leaf(
                        x,
                        Vec2::new(0.7, 0.1),
                        Vec2::new(1.6, 0.62),
                        0.19,
                        0.12,
                        5.0,
                    );
                    fan.max(l1).max(l2)
                },
            );
        }
    }
    // Rounded frame of the opening.
    for i in 0..steps {
        let at = |i: usize, r: f32, d: f32| {
            let p = c + Vec2::from_angle(i as f32 / steps as f32 * TAU) * r;
            f.at(p.x, p.y, d)
        };
        for ((r0, d0), (r1, d1)) in [
            ((1.3, -0.3), (1.34, -0.02)),
            ((1.34, -0.02), (1.42, 0.05)),
            ((1.42, 0.05), (1.56, 0.0)),
        ] {
            w.b.quad(
                carved,
                [
                    at(i, r0, d0),
                    at(i, r1, d1),
                    at(i + 1, r1, d1),
                    at(i + 1, r0, d0),
                ],
            );
        }
    }
    let dial = f.moved(0.0, c.y, -0.26);
    if clock {
        face(w, &dial);
    } else {
        w.b.disc(
            w.iron(0x20211f),
            dial.at(0.0, 0.0, 0.0),
            f.n,
            1.32,
            steps as u32,
        );
        if !w.far() {
            let slat = w.iron(0x5c6266);
            for i in 0..11 {
                let v = -1.0 + i as f32 * 0.2;
                let x = (0.98f32 - v * v).max(0.02).sqrt();
                let q = [
                    dial.at(-x, v, 0.02),
                    dial.at(x, v, 0.02),
                    dial.at(x, v + 0.12, 0.2),
                    dial.at(-x, v + 0.12, 0.2),
                ];
                w.b.quad(slat, q);
            }
            let ring = |r: f32, d: f32| -> Vec<Vec3> {
                (0..=steps)
                    .map(|i| {
                        let a = Vec2::from_angle(i as f32 / steps as f32 * TAU) * r;
                        dial.at(a.x, a.y, d)
                    })
                    .collect()
            };
            w.b.pipe(slat, &ring(1.14, 0.2), 0.16, 6);
        }
    }
    // Stepped shoulders with scrolls.
    for side in [-1.0f32, 1.0] {
        let ring: Vec<Vec2> = [
            (2.4, 22.7),
            (4.1, 22.7),
            (4.1, 23.0),
            (3.95, 23.55),
            (3.4, 23.62),
            (3.35, 24.2),
            (3.05, 24.42),
            (2.4, 24.42),
        ]
        .map(|(u, z)| Vec2::new(u * side, z))
        .to_vec();
        let ring = if side > 0.0 {
            ring
        } else {
            ring.into_iter().rev().collect()
        };
        solid(&mut w.b, stone, f, &ring, [-0.8, -0.02]);
        if w.near() {
            let cell = w.cell(0.032);
            carve(
                &mut w.b,
                carved,
                f,
                if side > 0.0 {
                    [2.4, 4.2, 22.7, 24.5]
                } else {
                    [-4.2, -2.4, 22.7, 24.5]
                },
                cell,
                -0.02,
                |p| {
                    let x = Vec2::new(p.x * side, p.y);
                    let a = volute(x, Vec2::new(3.0, 24.06), 0.36, 0.22, -1.0, 0.0);
                    let b = volute(x, Vec2::new(3.72, 23.22), 0.36, 0.22, -1.0, 0.0);
                    let c = plate(x, Vec2::new(2.95, 23.3), Vec2::new(0.24, 0.2), 0.05, 0.03);
                    a.max(b).max(c)
                },
            );
        }
    }
}

/// Roll of flowers and ribbon around the clock, bound at the top.
fn wreath(w: &mut Work, f: &Frame, hoop: &Hoop) {
    let carved = w.k.carved;
    let near = w.near();
    let (n, m) = if near { (190, 8) } else { (28, 3) };
    let line = Hoop {
        sill: 22.75,
        radius: 2.02,
        ..*hoop
    };
    let length = line.length();
    let at = |i: f32, j: f32| {
        let s = i / n as f32 * length;
        let a = PI * (1.0 - j / m as f32);
        let flower = 0.8
            + 0.2 * (s * 11.0 + (a * 2.0).cos() * 1.4).sin() * (a * 3.0).sin().abs()
            + 0.1 * (s * 37.0).sin() * a.sin();
        let r = 0.19 * if near { flower } else { 0.92 };
        let (p, out) = line.at(s, 2.02 - 1.0);
        let q = p + out * (1.0 - a.cos() * -r - 2.0 * 0.0);
        f.at(q.x, q.y, a.sin() * r + 0.0)
    };
    let tone = |i: f32, _: f32| 0.88 + 0.12 * (i / n as f32 * length * 11.0).sin();
    sheet(&mut w.b, carved, [n, m], at, tone, |i, j| {
        Vec2::new(i * 0.05, j * 0.06)
    });
    if !near {
        return;
    }
    let c = Vec2::new(0.0, 25.62);
    let cell = w.cell(0.03);
    carve(
        &mut w.b,
        carved,
        f,
        [-0.75, 0.75, 25.1, 26.2],
        cell,
        0.1,
        |p| {
            let q = p - c;
            let x = Vec2::new(q.x.abs(), q.y);
            let fan = shell(q, Vec2::new(0.0, 0.05), Vec2::new(0.36, 0.46), 0.26, 4.0);
            let body = dome(q, Vec2::new(0.0, -0.12), Vec2::new(0.24, 0.3), 0.3);
            let side = volute(x, Vec2::new(0.4, -0.08), 0.18, 0.2, 1.0, 0.5);
            let tail = leaf(
                x,
                Vec2::new(0.3, -0.12),
                Vec2::new(0.74, -0.34),
                0.1,
                0.12,
                3.0,
            );
            fan.max(body).max(side).max(tail)
        },
    );
}

/// Dial with Roman numerals and spade hands, at ten past ten.
fn face(w: &mut Work, f: &Frame) {
    let dark = w.iron(0x17191a);
    let sides = if w.near() { 60 } else { 24 };
    let at = |a: f32, r: f32, d: f32| f.at(a.sin() * r, a.cos() * r, d);
    w.b.disc(w.k.dial, f.at(0.0, 0.0, 0.0), f.n, 1.3, sides);
    if w.far() {
        return;
    }
    let n = sides as usize;
    let mut ring = |r0: f32, r1: f32, d: f32, s: Skin| {
        for i in 0..n {
            let (a, z) = (i as f32 / n as f32 * TAU, (i + 1) as f32 / n as f32 * TAU);
            w.b.quad(
                s,
                [at(a, r0, d), at(z, r0, d), at(z, r1, d), at(a, r1, d)].map(|p| p),
            );
        }
    };
    ring(0.7, 1.13, 0.01, w.k.tinted);
    ring(0.69, 0.71, 0.015, dark);
    ring(1.125, 1.14, 0.015, dark);
    if !w.near() {
        return;
    }
    for h in 0..12 {
        for k in 0..60 / 12 {
            let a = (h as f32 + k as f32 / 5.0) / 12.0 * TAU;
            let p = |r: f32, x: f32| {
                let (o, t) = (Vec2::new(a.sin(), a.cos()), Vec2::new(a.cos(), -a.sin()));
                let q = o * r + t * x;
                f.at(q.x, q.y, 0.024)
            };
            // Minute blocks around the rim.
            w.b.quad(
                dark,
                [p(1.2, -0.03), p(1.2, 0.03), p(1.29, 0.035), p(1.29, -0.035)],
            );
        }
        let a = h as f32 / 12.0 * TAU;
        let (o, t) = (Vec2::new(a.sin(), a.cos()), Vec2::new(a.cos(), -a.sin()));
        let mut stroke = |x0: f32, x1: f32, wide: f32| {
            let v = |r: f32, x: f32| {
                let q = o * r + t * x;
                f.at(q.x, q.y, 0.03)
            };
            w.b.quad(
                dark,
                [
                    v(0.78, x0 - wide / 2.0),
                    v(0.78, x0 + wide / 2.0),
                    v(1.14, x1 + wide / 2.0),
                    v(1.14, x1 - wide / 2.0),
                ],
            );
        };
        let numeral = [
            "XII", "I", "II", "III", "IIII", "V", "VI", "VII", "VIII", "IX", "X", "XI",
        ][h];
        let width = |c: char| if c == 'I' { 0.062 } else { 0.135 };
        let mut x = -numeral.chars().map(width).sum::<f32>() / 2.0;
        for c in numeral.chars() {
            let m = x + width(c) / 2.0;
            match c {
                'I' => stroke(m, m, 0.034),
                'V' => {
                    stroke(m, m - 0.045, 0.036);
                    stroke(m, m + 0.045, 0.016);
                }
                _ => {
                    stroke(m + 0.045, m - 0.045, 0.036);
                    stroke(m - 0.045, m + 0.045, 0.016);
                }
            }
            x += width(c);
        }
    }
    let turn = |x: f32| x / 12.0 * TAU;
    for (a, l, wide) in [(turn(10.17), 0.74, 0.07), (turn(2.0), 1.12, 0.045)] {
        let v = |r: f32, x: f32| {
            let q = Vec2::new(a.sin(), a.cos()) * r + Vec2::new(a.cos(), -a.sin()) * x;
            f.at(q.x, q.y, 0.07)
        };
        w.b.quad(
            dark,
            [
                v(-0.18, -wide * 0.7),
                v(-0.18, wide * 0.7),
                v(l * 0.7, wide),
                v(l * 0.7, -wide),
            ],
        );
        w.b.tri(
            dark,
            [v(l * 0.7, -wide * 1.6), v(l * 0.7, wide * 1.6), v(l, 0.0)],
        );
    }
    w.b.disc(dark, f.at(0.0, 0.0, 0.08), f.n, 0.08, 16);
}

/// Carving that stands farther out, to read from across the street.
fn engrave(
    b: &mut Builder,
    s: Skin,
    f: &Frame,
    area: [f32; 4],
    cell: f32,
    d: f32,
    height: impl Fn(Vec2) -> f32,
) {
    carve(b, s, f, area, cell, d, |p| height(p) * 1.5);
}

/// Sunk panel of a pier: urn, garlands, date, drapery, and a shell.
fn panel(w: &mut Work, f: &Frame, side: f32) {
    let (stone, carved) = (w.k.ashlar, w.k.carved);
    let c = side * PANEL;
    const IN: f32 = OUT - 0.32;
    let ring = |a: f32, z0: f32, z1: f32| {
        vec![
            Vec2::new(c - a, z0),
            Vec2::new(c + a, z0),
            Vec2::new(c + a, z1),
            Vec2::new(c - a, z1),
        ]
    };
    reveal(&mut w.b, stone, f, &ring(HALF, 8.6, 17.2), [IN, OUT]);
    flat(&mut w.b, stone.shaded(0.88), f, &ring(HALF, 8.6, 17.2), IN);
    // Pilasters inside the recess.
    for s in [-1.0f32, 1.0] {
        let u = c + s * 1.42;
        w.b.bar(
            stone,
            f,
            u - 0.22,
            u + 0.22,
            8.9,
            17.0,
            IN,
            IN + 0.14,
            skip::BACK | skip::CAPS,
        );
        w.b.bar(
            carved,
            f,
            u - 0.27,
            u + 0.27,
            8.6,
            9.15,
            IN,
            IN + 0.2,
            skip::BACK,
        );
    }
    // Sill, and the plain block under it.
    let path = sided(f, side, &[(PANEL - 1.95, OUT), (PANEL + 1.95, OUT)]);
    sweep(
        &mut w.b,
        carved,
        &path,
        &[
            (0.0, 8.28),
            (0.08, 8.32),
            (0.2, 8.42),
            (0.2, 8.6),
            (0.0, 8.66),
        ],
    );
    w.b.bar(
        stone,
        f,
        c - 1.78,
        c + 1.78,
        FOOT,
        8.3,
        OUT,
        OUT + 0.08,
        skip::BACK | skip::BOTTOM,
    );
    // Lintel under the date panel.
    let mold = |w: &mut Work, z: f32, half: f32, t: f32| {
        w.b.bar(
            carved,
            f,
            c - half,
            c + half,
            z,
            z + t,
            IN,
            IN + 0.12,
            skip::BACK,
        );
    };
    mold(w, 14.4, 1.2, 0.07);
    mold(w, 16.6, 1.2, 0.07);
    let cell = w.cell(0.026);
    let o = |x: f32, z: f32| Vec2::new(c + x, z);
    // Garlands over the top and down both sides.
    let turns = [
        o(-1.42, 14.32),
        o(-1.42, 16.98),
        o(1.42, 16.98),
        o(1.42, 14.32),
    ];
    for (i, area) in [
        [c - 1.62, c - 1.22, 14.2, 16.8],
        [c - 1.62, c + 1.62, 16.8, 17.2],
        [c + 1.22, c + 1.62, 14.2, 16.8],
    ]
    .into_iter()
    .enumerate()
    {
        let (a, b) = (turns[i], turns[i + 1]);
        engrave(&mut w.b, carved, f, area, cell, IN + 0.12, |p| {
            if i == 1 {
                let x = p.x - c;
                garland(1.5 - x.abs(), p.y - a.y, 0.17)
            } else {
                let end = ((p.y - 14.2) / 0.3).clamp(0.0, 1.0).sqrt();
                garland(p.y - a.y.min(b.y), (p.x - a.x) / end.max(0.05), 0.17) * end
            }
        });
    }
    // Shield in scrolls, and the pleated drapery that falls from it.
    engrave(
        &mut w.b,
        carved,
        f,
        [c - 1.7, c + 1.7, 18.05, 19.95],
        cell,
        OUT,
        |p| {
            let q = p - o(0.0, 18.92);
            let x = Vec2::new(q.x.abs(), q.y);
            let shield = dome(q, Vec2::ZERO, Vec2::new(0.43, 0.52), 0.24)
                + plate(q, Vec2::ZERO, Vec2::new(0.45, 0.54), 0.06, 0.04);
            let l = (x / Vec2::new(0.72, 0.72)).length();
            let beads = 0.85 + 0.15 * (q.to_angle() * 26.0).cos();
            let ring = if (0.76..1.0).contains(&l) {
                0.17 * (1.0 - ((l - 0.88) / 0.12).powi(2)).max(0.0).sqrt() * beads
            } else {
                0.0
            };
            let l2 = (x / Vec2::new(1.0, 0.86)).length();
            let outer = if (0.86..1.06).contains(&l2) && x.x > 0.35 {
                0.15 * (1.0 - ((l2 - 0.96) / 0.1).powi(2)).max(0.0).sqrt()
            } else {
                0.0
            };
            let top = volute(x, Vec2::new(0.68, 0.42), 0.24, 0.26, 1.0, 0.4);
            let low = volute(x, Vec2::new(0.78, -0.5), 0.2, 0.2, -1.0, 0.4);
            let crest = shell(q, Vec2::new(0.0, 0.58), Vec2::new(0.24, 0.36), 0.26, 4.0);
            let curl = volute(x, Vec2::new(0.32, 0.72), 0.17, 0.22, -1.0, 0.0);
            let spray = leaf(
                x,
                Vec2::new(0.75, -0.72),
                Vec2::new(1.62, -0.62),
                0.16,
                0.14,
                5.0,
            );
            let tip = volute(x, Vec2::new(1.42, -0.5), 0.15, 0.14, 1.0, 0.0);
            [shield, ring, outer, top, low, crest, curl, spray, tip]
                .into_iter()
                .fold(0.0, f32::max)
        },
    );
    let pleats = |p: Vec2, lo: f32, hi: f32, half: [f32; 2], depth: f32| {
        if !(lo..hi).contains(&p.y) {
            return 0.0;
        }
        let t = (hi - p.y) / (hi - lo);
        let w = half[0] + (half[1] - half[0]) * (t - 0.5 * (t * PI).sin() * 0.3);
        let x = (p.x - c) / w;
        if x.abs() >= 1.0 {
            return 0.0;
        }
        let end = ((t - 0.86).max(0.0) / 0.14 * PI).sin() * 0.09;
        depth * (0.8 + 0.2 * (x * 9.0 * PI / 2.0).cos()) * (1.0 - x.powi(8)) + end
    };
    engrave(
        &mut w.b,
        carved,
        f,
        [c - 0.75, c + 0.75, 17.1, 18.3],
        cell,
        OUT,
        |p| pleats(p, 17.12, 18.28, [0.42, 0.6], 0.24),
    );
    engrave(
        &mut w.b,
        carved,
        f,
        [c - 0.75, c + 0.75, 16.72, 17.2],
        cell,
        IN + 0.1,
        |p| pleats(p, 16.72, 17.2, [0.5, 0.52], 0.36),
    );
    // Date in a frame of scrolls.
    let year = if side < 0.0 { "1880" } else { "1914" };
    engrave(
        &mut w.b,
        carved,
        f,
        [c - 0.86, c + 0.86, 14.74, 16.4],
        cell,
        IN,
        |p| {
            let q = p - o(0.0, 15.56);
            let x = q.abs();
            let l = ((x.x / 0.8).powi(4) + (x.y / 0.72).powi(4)).powf(0.25);
            let field = if l < 0.82 {
                0.05
            } else if l < 1.0 {
                0.05 + 0.1 * (1.0 - ((l - 0.9) / 0.1).powi(2)).max(0.0).sqrt()
            } else {
                0.0
            };
            let curl = volute(x, Vec2::new(0.64, 0.6), 0.2, 0.19, 1.0, 0.0);
            let mut digits: f32 = 0.0;
            for (i, d) in year.chars().enumerate() {
                let k = Vec2::new(q.x + 0.47 - i as f32 * 0.235, q.y + 0.2) / 0.38;
                if (-0.1..0.72).contains(&k.x) && (-0.1..1.1).contains(&k.y) {
                    digits = digits.max(numeral(k, d, 0.085) * 0.05);
                }
            }
            (field + if l < 0.8 { digits } else { 0.0 }).max(curl)
        },
    );
    // Drapery between scrolls, over a strip of bellflowers.
    engrave(
        &mut w.b,
        carved,
        f,
        [c - 1.05, c + 1.05, 13.55, 14.42],
        cell,
        IN,
        |p| {
            let q = p - o(0.0, 14.2);
            let x = Vec2::new(q.x.abs(), q.y);
            let curl = volute(x, Vec2::new(0.86, 0.02), 0.18, 0.2, 1.0, 0.0);
            let sag = |deep: f32, r: f32| {
                let y = -deep * (1.0 - (q.x / 0.85).powi(2));
                let k = (q.y - y).abs() / r;
                if k < 1.0 && x.x < 0.86 {
                    0.15 * (1.0 - k * k).sqrt()
                } else {
                    0.0
                }
            };
            let cloth = (0..4)
                .map(|i| sag(0.1 + i as f32 * 0.13, 0.075))
                .fold(0.0, f32::max);
            let tail = leaf(
                x,
                Vec2::new(0.8, -0.1),
                Vec2::new(0.62, -0.6),
                0.1,
                0.12,
                3.0,
            );
            curl.max(cloth).max(tail)
        },
    );
    w.b.bar(
        stone,
        f,
        c - 0.52,
        c + 0.52,
        12.2,
        13.7,
        IN,
        IN + 0.05,
        skip::BACK,
    );
    w.b.bar(
        stone,
        f,
        c - 0.36,
        c + 0.36,
        12.3,
        13.75,
        IN + 0.05,
        IN + 0.09,
        skip::BACK,
    );
    engrave(
        &mut w.b,
        carved,
        f,
        [c - 0.3, c + 0.3, 12.3, 13.75],
        cell,
        IN + 0.09,
        |p| {
            let q = p - o(0.0, 0.0);
            (0..4)
                .map(|i| bell(q, Vec2::new(0.0, 13.7 - i as f32 * 0.35), 0.36, 0.13))
                .fold(
                    bar(
                        q,
                        Vec2::new(0.0, 12.3),
                        Vec2::new(0.0, 13.7),
                        [0.02, 0.02],
                        0.05,
                    ),
                    f32::max,
                )
        },
    );
    mold(w, 12.02, 0.72, 0.1);
    engrave(
        &mut w.b,
        carved,
        f,
        [c - 0.72, c + 0.72, 10.85, 12.05],
        cell,
        IN,
        |p| {
            let q = p - o(0.0, 11.6);
            let x = Vec2::new(q.x.abs(), q.y);
            let shield = dome(q, Vec2::new(0.0, -0.02), Vec2::new(0.26, 0.34), 0.24);
            let curl = volute(x, Vec2::new(0.44, 0.24), 0.2, 0.2, 1.0, 0.0);
            let side = leaf(
                x,
                Vec2::new(0.42, 0.2),
                Vec2::new(0.1, -0.55),
                0.13,
                0.17,
                4.0,
            );
            let drop = dome(q, Vec2::new(0.0, -0.62), Vec2::new(0.09, 0.11), 0.12);
            let rope = cord(
                x,
                &[
                    Vec2::new(0.0, 0.36),
                    Vec2::new(0.3, 0.4),
                    Vec2::new(0.6, 0.32),
                ],
                0.05,
                0.1,
            );
            [shield, curl, side, drop, rope]
                .into_iter()
                .fold(0.0, f32::max)
        },
    );
}

/// Arched window of a pier on the track side, under fanned stones.
fn window(w: &mut Work, f: &Frame, side: f32) {
    let stone = w.k.ashlar;
    let c = side * PANEL;
    const R: f32 = 1.75;
    let g = f.moved(0.0, 0.0, OUT);
    let hoop = Hoop {
        u: c,
        sill: SILL,
        spring: 13.9,
        radius: R,
    };
    let steps = if w.near() { 24 } else { 12 };
    // Wall over the arch, in fanned blocks.
    let mut ring: Vec<Vec2> = hoop.outline(R, steps)[1..].to_vec();
    ring.pop();
    ring.reverse();
    let [a, z] = if side > 0.0 {
        PIER
    } else {
        [-PIER[1], -PIER[0]]
    };
    let mut poly = vec![Vec2::new(a, 13.9)];
    poly.extend(ring);
    poly.extend([Vec2::new(z, 13.9), Vec2::new(z, 17.55), Vec2::new(a, 17.55)]);
    flat(&mut w.b, stone, &g, &poly, -0.055);
    if w.near() {
        let n = 13;
        for i in 0..n {
            let t = |k: f32| PI * (1.0 - k / n as f32);
            let (a0, a1) = (t(i as f32) - 0.012, t(i as f32 + 1.0) + 0.012);
            let long = if i % 2 == 0 { 3.05 } else { 2.55 };
            let p = |a: f32, r: f32| Vec2::new(c, 13.9) + Vec2::from_angle(a) * r;
            let clip = |p: Vec2| Vec2::new(p.x.clamp(a, z), p.y.min(17.5));
            let ring = [p(a1, R), clip(p(a1, long)), clip(p(a0, long)), p(a0, R)];
            solid(
                &mut w.b,
                stone.shaded(0.97 + 0.05 * (i % 3) as f32 / 2.0),
                &g,
                &ring,
                [-0.055, 0.0],
            );
        }
    }
    hoop.sweep(&mut w.b, w.k.carved, &g, &[(R, -0.75), (R, 0.0)], steps);
    w.b.bar(
        w.k.carved,
        &g,
        c - R - 0.1,
        c + R + 0.1,
        FOOT,
        SILL,
        -0.8,
        0.06,
        skip::BACK | skip::BOTTOM,
    );
    glazing(w, &g, &hoop, 5, -0.6);
}

/// Lion's head on a plate, which holds a rod of the canopy.
pub fn lion(w: &mut Work, f: &Frame, u: f32, z: f32) {
    let iron = w.iron(0x2b3233);
    w.b.bar(
        iron,
        f,
        u - 0.26,
        u + 0.26,
        z - 0.42,
        z + 0.42,
        0.0,
        0.06,
        skip::BACK,
    );
    if !w.near() {
        return;
    }
    let c = Vec2::new(u, z);
    let cell = w.cell(0.03);
    carve(
        &mut w.b,
        Skin::new(iron.mat, shade(iron.color, 1.15)),
        f,
        [u - 0.26, u + 0.26, z - 0.4, z + 0.4],
        cell,
        0.06,
        |p| {
            let q = p - c;
            let x = Vec2::new(q.x.abs(), q.y);
            let mane = dome(q, Vec2::ZERO, Vec2::new(0.25, 0.33), 0.2)
                * (0.86 + 0.14 * (q.to_angle() * 13.0).cos());
            let brow = dome(q, Vec2::new(0.0, 0.05), Vec2::new(0.15, 0.17), 0.29);
            let muzzle = dome(q, Vec2::new(0.0, -0.12), Vec2::new(0.09, 0.11), 0.36);
            let ear = dome(x, Vec2::new(0.16, 0.2), Vec2::new(0.06, 0.06), 0.26);
            let eye = dome(x, Vec2::new(0.065, 0.02), Vec2::new(0.03, 0.022), 0.05);
            mane.max(brow).max(muzzle).max(ear) - eye
        },
    );
}

/// Draws the sign on the same frame as [`build`].
pub fn lettering(w: &mut Work, f: &Frame) {
    sign::build(w, f);
}
