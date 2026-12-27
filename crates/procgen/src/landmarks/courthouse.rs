//! The Boulder County Courthouse of 1933 on Pearl Street, and the wings of
//! 1962 beside it.

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::forms::arch;
use super::stage::Stage;
use crate::clocks::{Shape, Style};
use crate::kit::{Frame, Skin, polygon, rgb, skip, triangulate};
use crate::palette::{Align, Font, Glass, Text};

/// Direction of Pearl Street, in radians counterclockwise from east.
const PEARL: f32 = 0.263_545;
/// From the landmark's position to the axis of the door on the center line of
/// Pearl Street, along the street and to its left.
const ORIGIN: [f32; 2] = [1.42, -56.86];
/// Walls start below the ground.
const SKIRT: f32 = -1.5;

/// Windows above each other in one tall recess, with metal between.
#[derive(Clone, Copy)]
struct Strip {
    u: f32,
    w: f32,
    v: [f32; 2],
    /// Bottom and top of each window.
    rows: &'static [[f32; 2]],
    /// Height of the arch over the top.
    rise: f32,
}

const FRONT: [[f32; 2]; 3] = [[0.5, 1.9], [3.4, 5.5], [6.9, 9.1]];
const END: [[f32; 2]; 3] = [[0.5, 1.9], [3.4, 5.4], [6.8, 8.5]];
const PIER: [[f32; 2]; 4] = [[0.5, 1.9], [3.4, 5.4], [6.7, 8.5], [9.3, 10.8]];
const SHAFT: [[f32; 2]; 3] = [[9.0, 10.8], [12.5, 14.3], [16.0, 17.7]];

const SHORT: [[f32; 2]; 1] = [[16.0, 17.7]];

const fn front(u: f32) -> Strip {
    Strip {
        u,
        w: 1.1,
        v: [0.4, 9.1],
        rows: &FRONT,
        rise: 0.2,
    }
}

const fn end(u: f32) -> Strip {
    Strip {
        u,
        w: 0.95,
        v: [0.4, 8.5],
        rows: &END,
        rise: 0.0,
    }
}

const fn small(u: f32) -> Strip {
    Strip {
        u,
        w: 1.1,
        v: [11.5, 13.0],
        rows: &[[11.5, 13.0]],
        rise: 0.0,
    }
}

/// Strip from the ground to the roof of the wings.
const fn slot(u: f32) -> Strip {
    Strip {
        u,
        w: 1.35,
        v: [0.35, 10.3],
        rows: &[[1.0, 3.0], [4.4, 6.4], [7.8, 9.8]],
        rise: 0.0,
    }
}

struct Look {
    stone: Skin,
    coping: Skin,
    metal: Skin,
    roof: Skin,
    glass: Glass,
}

/// Box between two lines along the street and two across, with the strips of
/// its south, east, north, and west walls from the left as each is seen.
struct Mass<'a> {
    x: [f32; 2],
    y: [f32; 2],
    z: [f32; 2],
    strips: [&'a [Strip]; 4],
}

fn origin() -> Frame {
    let along = Vec2::from_angle(PEARL);
    let o = along * ORIGIN[0] + along.perp() * ORIGIN[1];
    Frame::facing(o.extend(0.0), PEARL - std::f32::consts::FRAC_PI_2)
}

/// Frames of the four walls, with `u` along the lines through the origin.
fn walls(x: [f32; 2], y: [f32; 2]) -> [(Frame, [f32; 2]); 4] {
    let f = origin();
    let side = |r: Vec3, n: Vec3, d: f32| Frame {
        o: f.o + n * d,
        r,
        up: f.up,
        n,
    };
    [
        (side(f.r, f.n, -y[0]), x),
        (side(-f.n, f.r, x[1]), y),
        (side(-f.r, -f.n, y[1]), [-x[1], -x[0]]),
        (side(f.n, -f.r, -x[0]), [-y[1], -y[0]]),
    ]
}

fn mass(s: &mut Stage, look: &Look, m: &Mass) {
    let walls = walls(m.x, m.y);
    for ((f, u), strips) in walls.iter().zip(m.strips) {
        wall(s, look, f, *u, m.z, strips);
    }
    let f = origin();
    let corners = [
        (m.x[0], m.y[0]),
        (m.x[1], m.y[0]),
        (m.x[1], m.y[1]),
        (m.x[0], m.y[1]),
    ];
    let top = corners.map(|(x, y)| f.at(x, m.z[1], -y));
    s.b.quad(look.roof, top);
    if s.far() {
        return;
    }
    for (f, u) in &walls {
        let (u0, u1) = (u[0] - 0.06, u[1] + 0.06);
        let (v0, v1) = (m.z[1] - 0.12, m.z[1] + 0.14);
        s.b.bar(look.coping, f, u0, u1, v0, v1, -0.34, 0.06, 0);
    }
}

fn wall(s: &mut Stage, look: &Look, f: &Frame, u: [f32; 2], z: [f32; 2], strips: &[Strip]) {
    const DEEP: f32 = 0.36;
    if s.far() {
        s.b.rect(look.stone, f, u[0], u[1], z[0], z[1], 0.0);
        for q in strips {
            let (a, b) = (q.u - q.w / 2.0, q.u + q.w / 2.0);
            s.b.rect(s.p.glass(look.glass), f, a, b, q.v[0], q.v[1], 0.03);
        }
        return;
    }
    let mut from = u[0];
    for q in strips {
        let (a, b) = (q.u - q.w / 2.0, q.u + q.w / 2.0);
        s.b.rect(look.stone, f, from, a, z[0], z[1], 0.0);
        s.b.rect(look.stone, f, a, b, z[0], q.v[0], 0.0);
        from = b;
        // Points of the head from right to left.
        let head: Vec<[f32; 2]> = if q.rise > 0.0 {
            let r = (q.w * q.w / 4.0 + q.rise * q.rise) / (2.0 * q.rise);
            let half = (q.w / 2.0 / r).asin();
            (0..=6)
                .map(|i| {
                    let (sin, cos) = (half * (1.0 - i as f32 / 3.0)).sin_cos();
                    [q.u + r * sin, q.v[1] + q.rise - r * (1.0 - cos)]
                })
                .collect()
        } else {
            vec![[b, q.v[1]], [a, q.v[1]]]
        };
        for w in head.windows(2) {
            let ([r, rv], [l, lv]) = (w[0], w[1]);
            let at = |u: f32, v: f32, d: f32| f.at(u, v, d);
            let q = [
                at(l, lv, 0.0),
                at(r, rv, 0.0),
                at(r, z[1], 0.0),
                at(l, z[1], 0.0),
            ];
            s.b.quad(look.stone, q);
            let under = [
                at(l, lv, -DEEP),
                at(r, rv, -DEEP),
                at(r, rv, 0.0),
                at(l, lv, 0.0),
            ];
            s.b.quad(look.stone, under);
        }
        let v = [q.v[0], q.v[1]];
        for (u, n, r) in [(a, f.r, -f.n), (b, -f.r, f.n)] {
            let o = f.at(u, 0.0, 0.0);
            let g = Frame { o, r, up: f.up, n };
            let d = if r == f.n { [-DEEP, 0.0] } else { [0.0, DEEP] };
            s.b.rect(look.stone, &g, d[0], d[1], v[0], v[1], 0.0);
        }
        let sill = [f.at(a, v[0], 0.0), f.at(b, v[0], 0.0)];
        let back = f.n * DEEP;
        s.b.quad(
            look.coping,
            [sill[0], sill[1], sill[1] - back, sill[0] - back],
        );
        strip(s, look, f, q, DEEP);
    }
    s.b.rect(look.stone, f, from, u[1], z[0], z[1], 0.0);
}

/// Glass and metal at the back of a strip.
fn strip(s: &mut Stage, look: &Look, f: &Frame, q: &Strip, deep: f32) {
    let (a, b) = (q.u - q.w / 2.0, q.u + q.w / 2.0);
    let top = q.v[1] + q.rise;
    s.b.rect(look.metal, f, a, b, q.v[0], top, -deep);
    for r in q.rows {
        let last = r[1] == q.v[1];
        let v1 = if last { top } else { r[1] };
        let cells = [Vec2::new(q.w * 3.0, 3.3), Vec2::new(a, r[0])];
        let pane = [a + 0.05, b - 0.05, r[0] + 0.05, v1 - 0.05];
        s.p.panes(&mut s.b, f, look.glass, pane, 0.02 - deep, cells);
        if s.near() {
            let (d0, d1) = (0.02 - deep, 0.07 - deep);
            let (v, omit) = ([r[0], v1], skip::BACK);
            s.b.bar(
                look.metal,
                f,
                q.u - 0.03,
                q.u + 0.03,
                v[0],
                v[1],
                d0,
                d1,
                omit,
            );
            let mid = v[1] - 0.45;
            s.b.bar(look.metal, f, a, b, mid - 0.025, mid + 0.025, d0, d1, omit);
        }
    }
}

/// Upright steps of stone on a wall: left, right, top, and depth.
fn ribs(s: &mut Stage, skin: Skin, f: &Frame, low: f32, ribs: &[[f32; 4]]) {
    if s.far() {
        return;
    }
    for &[a, b, top, out] in ribs {
        s.b.bar(skin, f, a, b, low, top, 0.0, out, skip::BACK | skip::BOTTOM);
    }
}

pub fn build(s: &mut Stage) {
    let stone = s.tint(Surface::Stone, 0xc6aa86);
    let look = Look {
        stone,
        coping: s.tint(Surface::Stone, 0xd5c6ae),
        metal: s.tint(Surface::MetalBrushed, 0x9da2a5),
        roof: s.tint(Surface::RoofMembrane, 0xb9b7b0),
        glass: Glass::Office,
    };
    hall(s, &look);
    entrance(s, &look);
    tower(s, &look);
    wings(s);
}

fn hall(s: &mut Stage, look: &Look) {
    let mut add = |x: [f32; 2], y: [f32; 2], top: f32, strips: [&[Strip]; 4]| {
        let z = [SKIRT, top];
        mass(s, look, &Mass { x, y, z, strips });
    };
    let outer = [end(-15.1), end(15.1)];
    add(
        [-17.1, 17.1],
        [48.6, 52.9],
        9.9,
        [&outer, &[end(50.8)], &[], &[end(-50.8)]],
    );
    let side = [54.6, 56.9, 59.2].map(end);
    let west = [-59.2, -56.9, -54.6].map(end);
    add([-16.2, 16.2], [52.9, 60.8], 9.9, [&[], &side, &[], &west]);
    add(
        [-17.1, 17.1],
        [60.8, 64.8],
        9.9,
        [&[], &[end(62.8)], &outer, &[end(-62.8)]],
    );
    let south = [-11.7, -9.3, 9.3, 11.7].map(front);
    let north = [-11.0, -8.0, -4.8, -1.6, 1.6, 4.8, 8.0, 11.0].map(front);
    add(
        [-12.9, 12.9],
        [45.3, 68.7],
        10.8,
        [
            &south,
            &[front(47.0), front(66.8)],
            &north,
            &[front(-66.8), front(-47.0)],
        ],
    );
    let high = [small(-10.2), small(10.2)];
    let across = [small(55.0), small(59.0)];
    let back = [small(-59.0), small(-55.0)];
    add(
        [-12.5, 12.5],
        [53.0, 61.0],
        13.9,
        [&high, &across, &high, &back],
    );
    add([-7.6, 7.6], [47.8, 68.0], 15.0, [&[], &[], &[], &[]]);
    let slit = |u| Strip {
        u,
        w: 1.15,
        v: [0.4, 11.9],
        rows: &PIER,
        rise: 0.0,
    };
    let (left, right) = ([slit(-5.7)], [slit(5.7)]);
    add([-7.8, -2.4], [44.2, 48.0], 12.0, [&left, &[], &[], &[]]);
    add([2.4, 7.8], [44.2, 48.0], 12.0, [&right, &[], &[], &[]]);
    let f = walls([0.0; 2], [44.2; 2])[0].0;
    for k in [-1.0f32, 1.0] {
        let step = |a: f32, b: f32, top: f32, out: f32| {
            let (a, b) = (a * k, b * k);
            [a.min(b), a.max(b), top, out]
        };
        let steps = [
            step(3.9, 5.1, 11.6, 0.14),
            step(4.2, 5.1, 11.2, 0.26),
            step(6.3, 7.4, 11.6, 0.14),
        ];
        ribs(s, look.stone, &f, SKIRT, &steps);
        let f = f.moved(0.0, 0.0, -1.1);
        let steps = [
            step(8.15, 8.65, 10.4, 0.16),
            step(9.95, 11.05, 10.5, 0.16),
            step(10.2, 10.8, 10.2, 0.28),
            step(12.35, 12.75, 10.4, 0.16),
        ];
        ribs(s, look.stone, &f, SKIRT, &steps);
    }
}

fn entrance(s: &mut Stage, look: &Look) {
    const HEAD: f32 = 5.6;
    let door = Strip {
        u: 0.0,
        w: 2.4,
        v: [0.05, HEAD],
        rows: &[[2.6, HEAD]],
        rise: 0.0,
    };
    let porch = Mass {
        x: [-3.3, 3.3],
        y: [43.6, 47.4],
        z: [SKIRT, 7.8],
        strips: [&[], &[], &[], &[]],
    };
    mass(s, look, &porch);
    let middle = Mass {
        x: [-2.35, 2.35],
        y: [43.15, 47.3],
        z: [SKIRT, 8.2],
        strips: [&[door], &[], &[], &[]],
    };
    mass(s, look, &middle);
    let f = walls([0.0; 2], [43.15; 2])[0].0;
    if s.far() {
        return;
    }
    let trim = s.tint(Surface::Stone, 0xd9c8ab);
    // Relief of a miner and a farmer.
    let panel = [-1.3, 1.3, 6.35, 7.75];
    s.b.rect(trim, &f, panel[0], panel[1], panel[2], panel[3], 0.02);
    for (a, b, v0, v1) in [
        (-1.38, 1.38, 6.27, 6.35),
        (-1.38, 1.38, 7.75, 7.83),
        (-1.38, -1.3, 6.35, 7.75),
        (1.3, 1.38, 6.35, 7.75),
    ] {
        s.b.bar(trim, &f, a, b, v0, v1, 0.0, 0.08, skip::BACK);
    }
    let figures: [&[[f32; 2]]; 2] = [
        &[
            [-1.15, 6.45],
            [-0.85, 6.45],
            [-0.62, 6.8],
            [-0.4, 6.5],
            [-0.2, 6.5],
            [-0.36, 6.95],
            [-0.5, 7.2],
            [-0.22, 7.42],
            [-0.3, 7.52],
            [-0.6, 7.4],
            [-0.66, 7.65],
            [-0.88, 7.62],
            [-0.9, 7.38],
            [-1.12, 7.15],
            [-0.95, 6.85],
        ],
        &[
            [0.3, 6.45],
            [0.52, 6.45],
            [0.62, 6.75],
            [0.85, 6.45],
            [1.08, 6.45],
            [1.0, 6.9],
            [0.98, 7.3],
            [0.7, 7.62],
            [0.46, 7.6],
            [0.48, 7.36],
            [0.24, 7.05],
            [0.14, 6.7],
            [0.24, 6.68],
            [0.44, 6.95],
        ],
    ];
    let shadow = s.tint(Surface::Stone, 0xc2ad8c);
    for ring in figures {
        let ring: Vec<Vec2> = ring.iter().copied().map(Vec2::from).collect();
        let (points, corners) = triangulate(&polygon(&ring));
        for t in corners.as_chunks::<3>().0 {
            let q = t.map(|i| points[i as usize]);
            s.b.tri(shadow, q.map(|p| f.at(p.x, p.y, 0.05)));
        }
    }
    let ink = Text::new(Font::Sans, 0.27, rgb(0x5d4d3a)).align(Align::Center);
    s.p.write_within(&mut s.b, &f, ink, [0.0, 5.82, 0.004], 2.5, "COURT·HOUSE");
    // Two glazed doors below the tall light.
    let back = f.moved(0.0, 0.0, -0.36);
    let silver = s.tint(Surface::MetalBrushed, 0xc4c7c9);
    for u in [-0.56, 0.56] {
        s.b.bar(
            silver,
            &back,
            u - 0.55,
            u + 0.55,
            0.05,
            2.35,
            0.0,
            0.07,
            skip::BACK,
        );
        let glass = s.p.glass(Glass::Dark);
        s.b.rect(glass, &back, u - 0.36, u + 0.36, 0.45, 2.1, 0.075);
    }
    if !s.near() {
        return;
    }
    for (u, v) in [
        (0.0, 5.5),
        (0.14, 5.2),
        (0.28, 4.9),
        (0.62, 4.6),
        (0.9, 5.3),
    ] {
        for u in [-u, u] {
            s.b.bar(
                silver,
                &back,
                u - 0.02,
                u + 0.02,
                2.65,
                v,
                0.03,
                0.08,
                skip::BACK,
            );
        }
    }
    for u in [-1.75, 1.75] {
        let plaque = s.tint(Surface::MetalBrushed, 0x5a4a3c);
        s.b.bar(
            plaque,
            &f,
            u - 0.26,
            u + 0.26,
            1.3,
            2.05,
            0.0,
            0.04,
            skip::BACK,
        );
    }
    s.lamp(f.at(0.0, 4.6, 0.8), rtd_render::kelvin(3000.0), 160.0, 9.0);
}

/// Four clocks on the arms of a cross, above lower corners.
fn tower(s: &mut Stage, look: &Look) {
    const AXIS: f32 = 51.9;
    const TOP: f32 = 20.8;
    const DIAL: f32 = 19.1;
    let square = Mass {
        x: [-4.4, 4.4],
        y: [AXIS - 4.4, AXIS + 4.4],
        z: [7.0, TOP - 1.4],
        strips: [&[], &[], &[], &[]],
    };
    mass(s, look, &square);
    let shaft = |u| Strip {
        u,
        w: 1.3,
        v: [8.4, 17.7],
        rows: &SHAFT,
        rise: 0.0,
    };
    let short = |u| Strip {
        v: [15.3, 17.7],
        rows: &SHORT,
        ..shaft(u)
    };
    let arms = [
        Mass {
            x: [-2.3, 2.3],
            y: [AXIS - 4.9, AXIS + 4.9],
            z: [7.0, TOP],
            strips: [&[shaft(0.0)], &[], &[short(0.0)], &[]],
        },
        Mass {
            x: [-4.9, 4.9],
            y: [AXIS - 2.3, AXIS + 2.3],
            z: [7.0, TOP - 0.02],
            strips: [&[], &[short(AXIS)], &[], &[short(-AXIS)]],
        },
    ];
    for a in &arms {
        mass(s, look, a);
    }
    let silver = s.tint(Surface::MetalBrushed, 0xd3d6d8);
    let faces = walls([-4.9, 4.9], [AXIS - 4.9, AXIS + 4.9]);
    for ((f, _), mid) in faces.into_iter().zip([0.0, AXIS, 0.0, -AXIS]) {
        let f = f.moved(mid, 0.0, 0.0);
        for k in [-1.0f32, 1.0] {
            let step = |a: f32, b: f32, top: f32, out: f32| {
                [(a * k).min(b * k), (a * k).max(b * k), top, out]
            };
            let steps = [
                step(1.05, 1.95, TOP - 0.5, 0.16),
                step(1.3, 1.7, TOP - 1.0, 0.3),
            ];
            ribs(s, look.stone, &f, 8.0, &steps);
            let corner = f.moved(0.0, 0.0, -0.5);
            let steps = [
                step(2.3, 2.75, TOP - 2.0, 0.34),
                step(2.75, 3.15, TOP - 2.6, 0.17),
            ];
            ribs(s, look.stone, &corner, 8.0, &steps);
        }
        dial(s, &f.moved(0.0, DIAL, 0.0), silver);
    }
}

/// Numerals in a ring on the bare stone.
fn dial(s: &mut Stage, f: &Frame, silver: Skin) {
    const R: f32 = 0.98;
    let hands = Style::Hands {
        reach: 0.7 * R,
        shape: Shape::Bar,
        skin: silver,
    };
    s.clocks.push((f.moved(0.0, 0.0, 0.12), hands));
    if s.far() {
        return;
    }
    let sides = if s.near() { 32 } else { 16 };
    let ring = arch([0.0, 0.0], R, sides).into_iter();
    let ring = ring.chain(arch([0.0, 0.0], -R, sides).into_iter().skip(1));
    let path: Vec<Vec3> = ring.map(|[u, v]| f.at(u, v, 0.05)).collect();
    s.b.pipe(silver, &path, 0.025, 4);
    for h in 1..=12 {
        let a = (90.0 - 30.0 * h as f32).to_radians();
        let ink = Text::new(Font::Sans, 0.26, rgb(0xdfe1e2)).align(Align::Center);
        let at = [a.cos() * 0.79 * R, a.sin() * 0.79 * R - 0.13, 0.03];
        s.p.write(&mut s.b, f, ink, at, &h.to_string());
    }
}

fn wings(s: &mut Stage) {
    let look = Look {
        stone: s.tint(Surface::Stone, 0xcdb898),
        coping: s.tint(Surface::MetalPanel, 0xb9b6ad),
        metal: s.paint(0x2c2f33),
        roof: s.tint(Surface::RoofMembrane, 0xd2cfc6),
        glass: Glass::Blue,
    };
    let inner = [52.5, 56.6, 60.7, 64.8, 68.9, 73.0, 77.1].map(slot);
    let facing = |a: &[Strip; 7]| {
        let mut m = a.map(|s| slot(-s.u));
        m.reverse();
        m
    };
    let outer = facing(&inner);
    let west = Mass {
        x: [-39.6, -22.6],
        y: [50.0, 81.3],
        z: [SKIRT, 10.9],
        strips: [&[], &inner, &[], &outer],
    };
    mass(s, &look, &west);
    let east = Mass {
        x: [22.8, 43.4],
        y: [49.3, 62.4],
        z: [SKIRT, 10.7],
        strips: [&[], &inner[..3], &[], &outer[4..]],
    };
    mass(s, &look, &east);
    let rear = Mass {
        x: [22.8, 43.4],
        y: [67.6, 81.0],
        z: [SKIRT, 10.7],
        strips: [&[], &inner[5..], &[], &outer[..2]],
    };
    mass(s, &look, &rear);
    // Dark glass between the wings' halves on 14th Street, and in the link.
    let dark = Look {
        stone: s.p.glass(Glass::Dark).into(),
        ..look
    };
    let bay = Mass {
        x: [23.1, 42.2],
        y: [62.4, 67.6],
        z: [SKIRT, 10.2],
        strips: [&[], &[], &[], &[]],
    };
    mass(s, &dark, &bay);
    let link = Mass {
        x: [-22.6, -16.2],
        y: [55.6, 58.2],
        z: [SKIRT, 6.8],
        strips: [&[], &[], &[], &[]],
    };
    mass(s, &dark, &link);
    if !s.near() {
        return;
    }
    let post = s.paint(0x24272a);
    let f = walls([0.0, 42.2], [0.0; 2])[1].0;
    for i in 0..=5 {
        let u = 62.45 + i as f32;
        s.b.bar(
            post,
            &f,
            u - 0.04,
            u + 0.04,
            0.0,
            10.1,
            0.0,
            0.1,
            skip::BACK,
        );
    }
    for v in [2.6, 5.4, 8.2] {
        s.b.bar(
            post,
            &f,
            62.4,
            67.6,
            v - 0.1,
            v + 0.1,
            0.0,
            0.08,
            skip::BACK,
        );
    }
}
