//! The lower blocks on both sides of the hall, and the roofs.

use glam::{Vec2, Vec3};

use super::center::{OUTER, cap, dormer, lion, sided};
use super::masonry::{along, courses, flat_holed, reveal, segmental, sweep, trace};
use super::relief::{carve, dome, leaf, plate, shell, volute};
use super::skins::ROOMS;
use super::{BACK, FRONT, Work};
use crate::kit::{Frame, Rng, skip};
use crate::names::Line;
use crate::palette::{Glass, ROOM, shop_room};

/// Outer corner of a side block.
pub const SIDE: f32 = 24.8;
pub const FACE: f32 = 32.0;
pub const REAR: f32 = -11.2;
/// Width of the grooved corners.
const QUOIN: f32 = 1.7;
/// Middle of the windows on the ends, and of the windows on the sides.
pub const WINDOW: f32 = 20.5;
pub const SIDE_WINDOWS: [f32; 4] = [28.6, 23.7, 18.8, 13.95];
const FOOT: f32 = 6.0;
const EAVE: f32 = 16.0;

const HALF: f32 = 1.2;
const LOW: [f32; 2] = [7.9, 10.35];
const HIGH: [f32; 2] = [12.55, 15.1];

pub fn build(w: &mut Work, f: &Frame, side: f32) {
    let stone = w.k.ashlar;
    let (banded, cut) = (w.k.banded, w.fine());
    let out = 0.0;
    let whole = [(OUTER, FACE), (SIDE, FACE), (SIDE, REAR), (OUTER, REAR)];
    let path = sided(f, side, &whole);
    if w.far() {
        sweep(
            &mut w.b,
            stone,
            &path,
            &[
                (0.0, FOOT),
                (0.0, 17.2),
                (0.75, 17.9),
                (0.0, 18.1),
                (0.0, 19.85),
            ],
        );
        for (g, us) in faces(f, side) {
            for u in us {
                for [a, z] in [LOW, HIGH] {
                    w.b.rect(w.k.blind, &g, u - HALF, u + HALF, a, z, 0.04);
                }
            }
        }
        return;
    }
    // Grooved corners.
    for corner in [
        &[(SIDE - QUOIN, FACE), (SIDE, FACE), (SIDE, FACE - QUOIN)][..],
        &[(SIDE, REAR + QUOIN), (SIDE, REAR), (SIDE - QUOIN, REAR)][..],
        &[(OUTER, FACE), (OUTER + 1.2, FACE)][..],
        &[(OUTER + 1.2, REAR), (OUTER, REAR)][..],
    ] {
        courses(&mut w.b, banded, &sided(f, side, corner), [FOOT, EAVE], cut);
    }
    // Plain walls with framed windows.
    for (i, (g, us)) in faces(f, side).into_iter().enumerate() {
        let [a, z] = match i {
            1 => {
                let ends = [FACE - QUOIN, REAR + QUOIN].map(|d| side * -d);
                [ends[0].min(ends[1]), ends[0].max(ends[1])]
            }
            _ => {
                let turn = if i == 0 { side } else { -side };
                let ends = [turn * (OUTER + 1.2), turn * (SIDE - QUOIN)];
                [ends[0].min(ends[1]), ends[0].max(ends[1])]
            }
        };
        let rect = |a: f32, z: f32, v: [f32; 2]| {
            segmental((a + z) / 2.0, (z - a) / 2.0, v[0], v[1], 0.0, 1)
        };
        let holes: Vec<Vec<Vec2>> = us
            .iter()
            .flat_map(|&u| {
                [
                    rect(u - HALF, u + HALF, LOW),
                    rect(u - HALF, u + HALF, HIGH),
                ]
            })
            .collect();
        flat_holed(&mut w.b, stone, &g, &rect(a, z, [FOOT, EAVE]), &holes, out);
        for u in us {
            windows(w, &g, u);
        }
        // Base of the plain field, where grooves stop.
        w.b.bar(w.k.carved, &g, a, z, 7.2, 7.42, 0.0, 0.09, skip::BACK);
    }
    // Entablature and parapet.
    let mut profile = vec![
        (0.0, EAVE),
        (0.05, 16.03),
        (0.05, 16.2),
        (0.1, 16.24),
        (0.1, 16.34),
        (0.0, 16.38),
        (0.0, 16.92),
        (0.08, 17.0),
        (0.08, 17.04),
        (0.12, 17.05),
        (0.12, 17.26),
        (0.24, 17.3),
        (0.32, 17.38),
        (0.62, 17.42),
        (0.62, 17.62),
        (0.7, 17.7),
        (0.8, 17.86),
        (0.8, 17.94),
        (0.0, 18.12),
        (0.0, 19.05),
        (0.05, 19.08),
        (0.05, 19.2),
        (0.0, 19.24),
        (0.0, 19.6),
        (0.08, 19.64),
        (0.08, 19.85),
        (-0.42, 19.87),
        (-0.42, 17.4),
    ];
    if !w.near() {
        profile = [0, 5, 6, 10, 13, 16, 17, 18, 23, 24, 25, 26, 27]
            .map(|i| profile[i])
            .into();
    }
    sweep(&mut w.b, w.k.carved, &path, &profile);
    if w.near() {
        let k = &mut w.b;
        let s = w.k.carved;
        along(&path, 0.0, 0.27, |g, _| {
            k.bar(
                s,
                g,
                -0.075,
                0.075,
                17.06,
                17.25,
                0.11,
                0.24,
                skip::BACK | skip::TOP,
            );
        });
        // Rods of the canopy hold on to the corner and between the windows.
        let [front, flank, _] = faces(f, side);
        for u in [SIDE - 0.42, SIDE - 1.35] {
            lion(w, &front.0, side * u, 11.55);
        }
        for d in [FACE - 0.42, FACE - 1.3, 26.15, 21.25, 16.4] {
            lion(w, &flank.0, side * -d, 11.4);
        }
    }
}

/// Front, side, and rear of a block, with the middles of the windows.
fn faces(f: &Frame, side: f32) -> [(Frame, Vec<f32>); 3] {
    let front = f.moved(0.0, 0.0, FACE);
    let flank = Frame {
        o: f.at(side * SIDE, 0.0, 0.0),
        r: f.n * -side,
        up: f.up,
        n: f.r * side,
    };
    let rear = f.flipped().moved(0.0, 0.0, -REAR);
    [
        (front, vec![side * WINDOW]),
        (flank, SIDE_WINDOWS.map(|d| side * -d).into()),
        (rear, vec![-side * WINDOW]),
    ]
}

/// A tall window over a short one, in a frame with a garland across the top.
fn windows(w: &mut Work, f: &Frame, u: f32) {
    let carved = w.k.carved;
    for [a, z] in [LOW, HIGH] {
        let ring = segmental(u, HALF, a, z, 0.0, 1);
        reveal(&mut w.b, carved, f, &ring, [-0.45, 0.0]);
        sash(w, f, [u - HALF, u + HALF, a, z], -0.34, u);
        // Sill.
        w.b.bar(
            carved,
            f,
            u - HALF - 0.12,
            u + HALF + 0.12,
            a - 0.17,
            a,
            -0.3,
            0.13,
            skip::BACK,
        );
    }
    if !w.near() {
        w.b.bar(
            carved,
            f,
            u - 1.5,
            u + 1.5,
            15.12,
            15.4,
            0.0,
            0.1,
            skip::BACK,
        );
        return;
    }
    // Strips from the lower sill to the head of the upper window.
    for s in [-1.0f32, 1.0] {
        let (a, z) = (u + s * 1.2, u + s * 1.28);
        w.b.bar(
            carved,
            f,
            a.min(z),
            a.max(z),
            7.7,
            15.1,
            0.0,
            0.05,
            skip::BACK | skip::CAPS,
        );
        let c = u + s * 1.42;
        w.b.bar(
            carved,
            f,
            c - 0.03,
            c + 0.03,
            11.0,
            15.4,
            0.0,
            0.06,
            skip::BACK | skip::CAPS,
        );
    }
    w.b.bar(
        carved,
        f,
        u - HALF,
        u + HALF,
        10.35,
        10.62,
        0.0,
        0.07,
        skip::BACK,
    );
    w.b.bar(
        carved,
        f,
        u - 1.05,
        u + 1.05,
        11.1,
        12.1,
        0.0,
        0.05,
        skip::BACK,
    );
    w.b.bar(
        carved,
        f,
        u - 1.55,
        u + 1.55,
        15.1,
        15.2,
        0.0,
        0.08,
        skip::BACK,
    );
    w.b.bar(
        carved,
        f,
        u - 1.62,
        u + 1.62,
        15.52,
        15.64,
        0.0,
        0.1,
        skip::BACK,
    );
    let cell = w.cell(0.03);
    // Garland over the head, with drops at the ends.
    let band = [u - 1.62, u + 1.62, 15.16, 15.56];
    carve(&mut w.b, carved, f, band, cell, 0.02, |p| {
        let x = (p.x - u).abs();
        super::relief::garland(1.6 - x, p.y - 15.36, 0.13)
    });
    for s in [-1.0f32, 1.0] {
        let c = u + s * 1.55;
        carve(
            &mut w.b,
            carved,
            f,
            [c - 0.16, c + 0.16, 13.2, 15.3],
            cell,
            0.02,
            |p| {
                let end = ((p.y - 13.2) / 0.5).clamp(0.05, 1.0).sqrt();
                super::relief::garland(p.y - 13.2, (p.x - c) / end, 0.12) * end
            },
        );
    }
    let c = Vec2::new(u, 15.62);
    carve(
        &mut w.b,
        carved,
        f,
        [u - 0.5, u + 0.5, 15.1, 16.0],
        cell,
        0.04,
        |p| {
            let q = p - c;
            let x = Vec2::new(q.x.abs(), q.y);
            let fan = shell(q, Vec2::new(0.0, -0.05), Vec2::new(0.22, 0.4), 0.2, 4.0);
            let curl = volute(x, Vec2::new(0.24, -0.12), 0.15, 0.15, 1.0, 0.0);
            let drop = leaf(
                q,
                Vec2::new(0.0, -0.1),
                Vec2::new(0.0, -0.5),
                0.14,
                0.17,
                3.0,
            );
            fan.max(curl).max(drop)
        },
    );
    let c = Vec2::new(u, 10.5);
    carve(
        &mut w.b,
        carved,
        f,
        [u - 0.34, u + 0.34, 10.3, 10.95],
        cell,
        0.05,
        |p| {
            let q = p - c;
            let x = Vec2::new(q.x.abs(), q.y);
            let body = dome(q, Vec2::new(0.0, 0.08), Vec2::new(0.16, 0.26), 0.16);
            body.max(volute(x, Vec2::new(0.2, 0.0), 0.12, 0.12, 1.0, 0.0))
                .max(plate(
                    q,
                    Vec2::new(0.0, 0.3),
                    Vec2::new(0.24, 0.07),
                    0.1,
                    0.05,
                ))
        },
    );
}

/// Double-hung window with a wide middle pane, before a room of the hotel.
/// `middle` is the middle of the opening, which two sashes may share.
pub fn sash(w: &mut Work, f: &Frame, r: [f32; 4], d: f32, middle: f32) {
    let cell = Vec2::new(ROOM.x, r[3] - r[2] + 1.0);
    let place = f.at(middle, r[2], 0.0);
    let mut rng = Rng::at(place.x + 0.37 * r[2], place.y);
    // Each window shows another of the shader's rooms.
    let number = Vec2::new(rng.range(0.0, 60.0).floor(), rng.range(0.0, 60.0).floor());
    let origin = Vec2::new(middle - cell.x / 2.0, r[2] - 0.75) - cell * number;
    w.p.glaze(
        &mut w.b,
        f,
        w.k.home,
        Glass::Home,
        r,
        d - 0.02,
        [cell, origin],
    );
    drawn(w, f, r, d - 0.012, &mut rng);
    casing(w, f, r, d);
}

/// Curtains or a shade before the lamps of some rooms.
fn drawn(w: &mut Work, f: &Frame, [u0, u1, v0, v1]: [f32; 4], d: f32, rng: &mut Rng) {
    let kind = rng.unit();
    if w.far() || kind > 0.5 {
        return;
    }
    let column = 1.0 / ROOMS as f32;
    let room = rng.below(ROOMS) as f32 * column;
    let mut hang = |u: [f32; 2], v: f32| {
        let x = u.map(|u| room + column * (0.04 + 0.92 * (u - u0) / (u1 - u0)));
        let y = [(v - v0) / (v1 - v0), 1.0].map(|y| 0.02 + 0.96 * y);
        let uv = [Vec2::new(x[0], y[0]), Vec2::new(x[1], y[1])];
        w.b.rect_uv(w.k.drapes, f, [u[0], u[1], v, v1], d, uv);
    };
    if kind > 0.36 {
        hang([u0, u1], v0 + rng.range(0.0, 0.3) * (v1 - v0));
        return;
    }
    let gap = rng.range(0.0, 0.1) * (u1 - u0);
    let middle = (u0 + u1) / 2.0;
    hang([u0, middle - gap], v0);
    hang([middle + gap, u1], v0);
}

/// Window of a restaurant on the ground floor.
pub fn shopfront(w: &mut Work, f: &Frame, r: [f32; 4], d: f32) {
    let place = f.at(r[0], r[2], 0.0);
    let seed = Rng::at(place.x, place.y).range(0.0, 1000.0) as u32;
    let cells = shop_room([r[0], r[1], 0.0, r[3]], Line::Food, true, seed);
    w.p.glaze(&mut w.b, f, w.k.shop, Glass::Shop, r, d - 0.02, cells);
    casing(w, f, r, d);
}

fn casing(w: &mut Work, f: &Frame, [u0, u1, v0, v1]: [f32; 4], d: f32) {
    let bar = w.iron(0x24292a);
    let (h, t) = (v1 - v0, 0.07);
    if w.far() {
        return;
    }
    w.b.bar(
        bar,
        f,
        u0,
        u0 + t,
        v0,
        v1,
        d - 0.02,
        d + 0.06,
        skip::BACK | skip::CAPS,
    );
    w.b.bar(
        bar,
        f,
        u1 - t,
        u1,
        v0,
        v1,
        d - 0.02,
        d + 0.06,
        skip::BACK | skip::CAPS,
    );
    let rows = [v0, v1 - t, v0 + h * 0.52];
    for (i, z) in rows.into_iter().enumerate() {
        let out = if i == 2 { 0.09 } else { 0.06 };
        w.b.bar(
            bar,
            f,
            u0,
            u1,
            z,
            z + t,
            d - 0.02,
            d + out,
            skip::BACK | skip::ENDS,
        );
    }
    if u1 - u0 > 1.7 {
        for k in [0.17, 0.83] {
            let u = u0 + (u1 - u0) * k;
            w.b.bar(
                bar,
                f,
                u - 0.025,
                u + 0.025,
                v0,
                v1,
                d - 0.02,
                d + 0.04,
                skip::BACK | skip::CAPS,
            );
        }
    }
}

pub fn roof(w: &mut Work, f: &Frame) {
    let (stone, white) = (w.k.ashlar, w.iron(0xb9b8b2));
    let plan = |r: [f32; 4]| -> Vec<Vec2> {
        trace(f, &[(r[0], r[3]), (r[1], r[3]), (r[1], r[2]), (r[0], r[2])])
    };
    let z0 = f.o.z;
    for side in [-1.0f32, 1.0] {
        let (a, z) = (side * (OUTER - 0.1), side * (SIDE - 0.3));
        let low = crate::kit::polygon(&plan([a.min(z), a.max(z), REAR + 0.3, FACE - 0.3]));
        w.b.floor(white, &low, z0 + 17.4, true);
        // The hall's walls over the low roof.
        let wall = [(OUTER, FRONT - 1.0), (OUTER, 1.0 - BACK)];
        let path = sided(f, side, &wall);
        let line = if w.near() { 21.0 } else { 20.9 };
        sweep(&mut w.b, stone, &path, &[(0.0, 17.2), (0.0, 19.75)]);
        let eave = sided(f, side, &[(OUTER, FRONT - 4.0), (OUTER, 4.0 - BACK)]);
        cap(w, &eave);
        let _ = line;
        let top = sided(f, side, &[(OUTER, FRONT - 3.5), (OUTER, 3.5 - BACK)]);
        sweep(
            &mut w.b,
            stone,
            &top,
            &[
                (0.0, 21.4),
                (0.0, 22.62),
                (0.06, 22.66),
                (0.06, 22.9),
                (-0.5, 22.92),
                (-0.5, 21.0),
            ],
        );
        let g = Frame {
            o: f.at(side * OUTER, 0.0, 11.5),
            r: f.n * -side,
            up: f.up,
            n: f.r * side,
        };
        dormer(w, &g, false);
    }
    // Gutter floor inside the parapets.
    let deck = crate::kit::polygon(&plan([-OUTER + 0.3, OUTER - 0.3, 0.8 - BACK, FRONT - 0.8]));
    w.b.floor(white, &deck, z0 + 22.3, true);
    for g in [f.moved(0.0, 0.0, FRONT), f.flipped().moved(0.0, 0.0, BACK)] {
        w.b.rect(
            white,
            &g.moved(0.0, 0.0, -0.75).flipped(),
            -9.2,
            9.2,
            22.2,
            22.75,
            0.0,
        );
    }
    // Standing-seam skirt, and a low hip over the middle.
    let low = plan([-13.7, 13.7, -7.2, 29.2]);
    let high = plan([-10.2, 10.2, -3.6, 25.6]);
    let peak = plan([-4.6, 4.6, 2.0, 20.0]);
    for i in 0..4 {
        let k = (i + 1) % 4;
        let at = |p: Vec2, z: f32| p.extend(z0 + z);
        let q = [
            at(low[k], 22.4),
            at(low[i], 22.4),
            at(high[i], 26.6),
            at(high[k], 26.6),
        ];
        slope(w, q, true);
        slope(
            w,
            [
                at(high[k], 26.62),
                at(high[i], 26.62),
                at(peak[i], 27.5),
                at(peak[k], 27.5),
            ],
            false,
        );
        let edge = w.iron(0x6c6664);
        if !w.far() {
            w.b.tube(
                edge,
                at(high[i], 26.66),
                at(high[k], 26.66),
                0.09,
                0.09,
                6,
                false,
            );
            w.b.tube(
                edge,
                at(low[i], 22.45),
                at(high[i], 26.66),
                0.06,
                0.06,
                5,
                false,
            );
        }
    }
    let lid = crate::kit::polygon(&peak);
    w.b.floor(white, &lid, z0 + 27.5, true);
    if w.near() {
        w.b.tube(
            w.iron(0x8a8a88),
            f.at(0.0, 27.4, 8.0),
            f.at(0.0, 33.0, 8.0),
            0.03,
            0.012,
            5,
            false,
        );
    }
}

/// Roof plane whose texture runs up the slope.
fn slope(w: &mut Work, q: [Vec3; 4], seams: bool) {
    let r = (q[1] - q[0]).normalize_or(Vec3::X);
    let q = if (q[1] - q[0]).cross(q[3] - q[0]).z < 0.0 {
        [q[1], q[0], q[3], q[2]]
    } else {
        q
    };
    let r = if (q[1] - q[0]).dot(r) < 0.0 { -r } else { r };
    let uv = q.map(|p| {
        let d = p - q[0];
        let x = d.dot(r);
        Vec2::new(x, (d - r * x).length())
    });
    let s = if seams { w.k.seam } else { w.iron(0xb9b8b2) };
    w.b.quad_uv(s, q, uv);
}
