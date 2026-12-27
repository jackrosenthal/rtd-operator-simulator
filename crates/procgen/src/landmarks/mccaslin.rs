//! Covered footbridge over US 36 at McCaslin Station, which hangs from two
//! arches between a tower with teal roofs in Superior and one with blue roofs in
//! Louisville.
//!
//! Heights and plan come from the lidar survey of 2020, and the parts from
//! photos.  On the bridge's frame, `u` runs north from the south landing, and
//! `d` to the right of that.  Heights count from 1670 m.

use std::f32::consts::FRAC_PI_4;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo;
use rtd_render::{Surface, kelvin};

use super::Stage;
use super::table_mesa::{
    Skins, flight, gable, glazed, metal_roof, prism, railing, sides, skins, strut,
};
use crate::kit::{Frame, Skin, skip};
use crate::palette::Lamp;

const POSITION: [f64; 2] = [39.959_014_34, -105.168_753_16];
const ALONG: Vec2 = Vec2::new(0.456_9, 0.889_5);
const MIDDLE: f32 = 41.15;
/// Ends of the hanging deck.
const ENDS: [f32; 2] = [5.8, 74.7];
/// Height of the deck at the south landing, and the rise per meter.
const DECK: f32 = 12.0;
const GRADE: f32 = -0.006;
const NORTH: f32 = DECK + 76.0 * GRADE;
const GLASS: f32 = 2.1;
/// Where the cables hold the deck.
const HOLDS: f32 = 2.75;
/// Beams across the deck.
const FIRST: f32 = 10.0;
const BAY: f32 = 5.5;
const BEAMS: usize = 12;
/// Heights of the crown and of the feet of the arches.
const CROWN: f32 = 25.6;
const FEET: f32 = 11.9;
const SPAN: [f32; 2] = [4.7, 76.1];
/// Ground at each tower.
const PLAZA: f32 = 8.6;
const LOT: f32 = 5.5;

/// The walk down to the lot in Superior: meters from the bridge, and heights.
const RAMP: [[f32; 2]; 13] = [
    [3.0, 12.0],
    [5.5, 11.8],
    [8.5, 11.28],
    [14.5, 10.3],
    [20.5, 9.3],
    [26.5, 8.3],
    [29.5, 7.8],
    [32.5, 7.48],
    [38.5, 7.1],
    [44.5, 6.5],
    [47.5, 6.02],
    [50.5, 5.62],
    [53.5, 5.45],
];

/// Whether a bridge deck of the map lies on this bridge, whose model has one.
pub(crate) fn covers(positions: &[Vec3], origin: DVec2) -> bool {
    let at = geo::project(POSITION[0], POSITION[1]);
    let inside = |p: &Vec3| {
        let q = (origin + p.truncate().as_dvec2() - at).as_vec2();
        q.dot(ALONG).abs() < 47.0 && q.perp_dot(ALONG).abs() < 7.0
    };
    at.distance_squared(origin) < 1e6 && positions.iter().all(inside)
}

/// Middle of an arch at `u`: the height, and meters from the center line.
fn arch(u: f32) -> [f32; 2] {
    let t = (2.0 * u - SPAN[0] - SPAN[1]) / (SPAN[1] - SPAN[0]);
    [
        CROWN - (CROWN - FEET) * t * t,
        1.0 + 2.1 * t.abs().powf(1.6),
    ]
}

struct Kit {
    south: Skins,
    north: Skins,
    glass: Skin,
    brick: Skin,
}

fn kit(s: &Stage) -> Kit {
    let half = |roof: u32| Skins {
        rust: s.paint(0x8f4334),
        roof: s.tint(Surface::MetalPainted, roof),
        soffit: s.matte(0x59615f),
        precast: s.paint(0x33403f),
        pier: s.tint(Surface::ConcreteWall, 0xb9b0a0),
        concrete: s.tint(Surface::ConcreteWall, 0xb4afa5),
        alloy: s.paint(0x2e3a3a),
        teal: s.paint(0x2b3535),
        ..skins(s)
    };
    Kit {
        south: half(0x4f8583),
        north: half(0x4a7596),
        glass: Skin::new(s.p.clear, crate::kit::rgb(0x5cc4ac)),
        brick: s.tint(Surface::BrickBrown, 0x6e4e42),
    }
}

pub fn build(s: &mut Stage) {
    let k = kit(s);
    let start = -(ALONG * MIDDLE).extend(0.0);
    let f = Frame::wall(start, start + ALONG.extend(0.0));
    let mark = s.b.mark();
    span(s, &k, &f);
    s.b.raise(mark, |p| (p.dot(ALONG) + MIDDLE) * GRADE);
    arches(s, &k, &f);
    feet(s, &k, &f);
    south(s, &k, &f);
    walk(s, &k.south, &f);
    north(s, &k, &f);
}

fn span(s: &mut Stage, k: &Kit, f: &Frame) {
    let c = &k.south;
    let [a, z] = ENDS;
    let (near, far) = (s.near(), s.far());
    let floor = f.shelf(0.0, DECK, 0.0);
    s.b.rect(c.concrete, &floor, a, z, -GLASS, GLASS, 0.0);
    let under = Frame {
        up: f.n,
        n: -f.up,
        ..f.moved(0.0, DECK - 0.22, 0.0)
    };
    let deck = s.tint(Surface::MetalCorrugated, 0x8d8a80);
    s.b.rect(deck, &under, a, z, -GLASS, GLASS, 0.0);

    // Beams with bellies, and braces between them.
    let across = Frame {
        r: f.n,
        n: -f.r,
        ..*f
    };
    for i in 0..BEAMS {
        let u = FIRST + BAY * i as f32;
        let g = Frame {
            o: f.at(u, DECK - 0.36, 0.0),
            ..across
        };
        let shape = [
            [-3.05, 0.14],
            [-3.05, -0.1],
            [-1.6, -0.34],
            [1.6, -0.34],
            [3.05, -0.1],
            [3.05, 0.14],
        ]
        .map(Vec2::from);
        prism(&mut s.b, c.rust, &g, &shape, [-0.1, 0.1]);
        if !far && i + 1 < BEAMS {
            let v = DECK - 0.42;
            for side in [-1.0, 1.0] {
                let ends = [f.at(u, v, -1.9 * side), f.at(u + BAY, v, 1.9 * side)];
                strut(&mut s.b, c.alloy, ends, f.up, 0.05);
            }
        }
    }

    // The roof lets light through between dark purlins.
    let top = |d: f32| DECK + 3.3 - 0.06 * d;
    let roof = [(a, 2.3), (z, 2.3), (z, -2.3), (a, -2.3)].map(|(u, d)| f.at(u, top(d), d));
    s.b.quad(s.p.frosted, roof);
    let posts = ((z - a) / (BAY / 4.0)).round() as usize;
    let step = (z - a) / posts as f32;
    for i in 0..=posts {
        let main = i % 4 == 0;
        if far && !main {
            continue;
        }
        let u = a + step * i as f32;
        let r = if main { 0.075 } else { 0.04 };
        let ends = [
            f.at(u, top(-2.3) - 0.09, -2.3),
            f.at(u, top(2.3) - 0.09, 2.3),
        ];
        strut(&mut s.b, c.alloy, ends, f.r, r);
        for g in [*f, f.flipped()] {
            let u = if g.r == f.r { u } else { -u };
            let sides = skip::TOP | skip::BOTTOM;
            let v = [DECK, DECK + 3.2];
            let d = [GLASS - r, GLASS + r];
            s.b.bar(c.alloy, &g, u - r, u + r, v[0], v[1], d[0], d[1], sides);
        }
    }
    for g in [*f, f.flipped()] {
        let [a, z] = if g.r == f.r { [a, z] } else { [-z, -a] };
        let v = |h: f32| DECK + h;
        let d = [GLASS + 0.02, GLASS + 0.3];
        s.b.bar(c.rust, &g, a, z, v(-0.36), v(0.1), d[0], d[1], 0);
        s.b.rect(k.glass, &g, a, z, v(0.12), v(2.0), GLASS);
        for (h, r) in [(0.45, 0.03), (2.0, 0.05), (2.6, 0.03), (3.1, 0.09)] {
            let d = [GLASS - r, GLASS + r];
            s.b.bar(
                c.alloy,
                &g,
                a,
                z,
                v(h) - r,
                v(h) + r,
                d[0],
                d[1],
                skip::ENDS,
            );
        }
        if !far {
            let rail = [a, z].map(|u| g.at(u, v(0.95), GLASS - 0.12));
            s.b.tube(c.alloy, rail[0], rail[1], 0.022, 0.022, 6, false);
        }
    }
    if far {
        return;
    }
    let lamp = s.p.lamp(Lamp::Ceiling);
    for i in 0..BEAMS / 2 {
        let u = FIRST + BAY * (2.0 * i as f32 + 0.5);
        let v = DECK + 3.0;
        s.b.bar(lamp, f, u - 0.6, u + 0.6, v, v + 0.07, 1.6, 1.8, 0);
        if near {
            let at = f.at(u, v - 0.2 + u * GRADE, 0.4);
            s.lamp(at, kelvin(4000.0), 380.0, 13.0);
        }
    }
}

fn arches(s: &mut Stage, k: &Kit, f: &Frame) {
    let rust = k.south.rust;
    let (near, far) = (s.near(), s.far());
    let at = |u: f32, side: f32| {
        let [v, d] = arch(u);
        f.at(u, v, d * side)
    };
    let steps = if near { 40 } else { 16 };
    for side in [-1.0, 1.0] {
        let path: Vec<Vec3> = (0..=steps)
            .map(|i| {
                at(
                    SPAN[0] + (SPAN[1] - SPAN[0]) * i as f32 / steps as f32,
                    side,
                )
            })
            .collect();
        s.b.pipe(rust, &path, 0.27, if near { 12 } else { 6 });
    }
    // Each strut holds the cables of the two next beams, which cross those of the
    // neighbors.
    for i in 0..BEAMS {
        let u = FIRST + BAY * i as f32;
        let [p, q] = [at(u, -1.0), at(u, 1.0)];
        s.b.tube(rust, p, q, 0.15, 0.15, 8, false);
        if far {
            continue;
        }
        for (side, end) in [(-1.0, p), (1.0, q)] {
            let low = end - Vec3::Z * 0.42;
            for way in [-1i32, 1] {
                let ear = low + f.r * 0.3 * way as f32;
                strut(&mut s.b, rust, [end, ear], f.n, 0.07);
                let j = i as i32 + way;
                if (0..BEAMS as i32).contains(&j) {
                    let u = FIRST + BAY * j as f32;
                    let hold = f.at(u, DECK - 0.1 + u * GRADE, HOLDS * side);
                    let gray = crate::kit::rgb(0x3a3c3c);
                    s.p.rod(&mut s.b, gray, [ear, hold], 0.036);
                }
            }
        }
    }
}

/// Stacked blocks of concrete which hold the arches, on round piers.
fn feet(s: &mut Stage, k: &Kit, f: &Frame) {
    let c = &k.south;
    for (u, end, ground) in [(SPAN[0] - 0.3, -1.0, 6.4), (SPAN[1] + 0.3, 1.0, LOT)] {
        for d in [-3.15, 3.15] {
            let g = f.moved(u, 0.0, d);
            let toe = |x: f32, v: f32| Vec2::new(x * end, v);
            let turned = |mut shape: Vec<Vec2>| {
                if end < 0.0 {
                    shape.reverse();
                }
                shape
            };
            // The upper block leans toward the arch.
            let top = turned(vec![
                toe(-0.95, -1.0),
                toe(0.7, -1.0),
                toe(0.7, 0.35),
                toe(0.15, 0.95),
                toe(-0.55, 0.95),
                toe(-0.95, 0.4),
            ]);
            let low = turned(vec![
                toe(-0.75, -0.8),
                toe(0.8, -0.8),
                toe(1.0, -0.45),
                toe(1.0, 0.55),
                toe(-0.95, 0.55),
                toe(-0.95, -0.45),
            ]);
            prism(
                &mut s.b,
                c.pier,
                &g.moved(0.0, FEET, 0.0),
                &top,
                [-0.62, 0.62],
            );
            prism(
                &mut s.b,
                c.pier,
                &g.moved(0.0, 10.3, 0.0),
                &low,
                [-0.72, 0.72],
            );
            let foot = g.at(0.1 * end, ground - 1.0, 0.0);
            s.b.tube(c.pier, foot, foot.with_z(9.6), 0.52, 0.52, 14, false);
        }
        s.b.bar(c.pier, f, u - 0.45, u + 0.45, 9.0, 9.7, -3.1, 3.1, 0);
    }
}

/// Gable roof whose ridge runs along the frame's depth through `ends`: the depth,
/// and the height of the ridge.
fn stair_roof(s: &mut Stage, k: &Skins, f: &Frame, half: f32, drop: f32, ends: &[[f32; 2]]) {
    for w in ends.windows(2) {
        let [[d0, z0], [d1, z1]] = [w[0], w[1]];
        let planes = [
            [
                (half, d1, z1 - drop),
                (half, d0, z0 - drop),
                (0.0, d0, z0),
                (0.0, d1, z1),
            ],
            [
                (-half, d0, z0 - drop),
                (-half, d1, z1 - drop),
                (0.0, d1, z1),
                (0.0, d0, z0),
            ],
        ];
        for q in planes {
            metal_roof(s, k, q.map(|(u, d, v)| f.at(u, v, d)), (d1 - d0).abs());
        }
    }
}

/// Tower of brick with a crown of red mesh around the machines.
fn elevator(s: &mut Stage, k: &Kit, f: &Frame, half: [f32; 2], z: [f32; 3], strip: Option<usize>) {
    let rust = s.paint(0x9c3a38);
    let mesh = Skin::new(s.p.chain_link, crate::kit::rgb(0xb04a45));
    let [low, top, crown] = z;
    let [u, d] = half.map(|h| [-h, h]);
    s.b.bar(
        k.south.concrete,
        f,
        u[0],
        u[1],
        top - 0.05,
        top,
        d[0],
        d[1],
        0,
    );
    for (i, (g, w)) in sides(f, u, d).into_iter().enumerate() {
        if strip == Some(i) {
            let glass = [w * 0.24, w * 0.76];
            for [a, z] in [[0.0, glass[0]], [glass[1], w]] {
                s.b.rect(k.brick, &g, a, z, low, top, 0.0);
            }
            s.b.rect(k.brick, &g, glass[0], glass[1], low, low + 1.0, 0.0);
            s.b.rect(k.brick, &g, glass[0], glass[1], top - 0.9, top, 0.0);
            let r = [glass[0], glass[1], low + 1.0, top - 0.9];
            glazed(s, &k.south, &g, r, [2, 7]);
        } else {
            s.b.rect(k.brick, &g, 0.0, w, low, top, 0.0);
        }
        s.b.rect(mesh, &g, 0.0, w, top, crown, 0.05);
        if s.far() {
            continue;
        }
        for v in [top - 0.06, crown - 0.08] {
            s.b.bar(rust, &g, 0.0, w, v, v + 0.1, 0.0, 0.1, 0);
        }
        for i in 0..=3 {
            let u = w * i as f32 / 3.0;
            s.b.bar(rust, &g, u - 0.04, u + 0.04, top, crown, 0.0, 0.08, 0);
        }
    }
    s.b.bar(k.south.alloy, f, -0.6, 0.6, top, crown - 0.2, -0.9, 0.9, 0);
}

/// Floor of a landing with a rail along the open edges, on columns at `posts`.
fn landing(
    s: &mut Stage,
    k: &Skins,
    f: &Frame,
    u: [f32; 2],
    d: [f32; 2],
    [ground, floor, eave]: [f32; 3],
    posts: &[[f32; 2]],
) {
    s.b.bar(
        k.alloy,
        f,
        u[0],
        u[1],
        floor - 0.45,
        floor - 0.03,
        d[0],
        d[1],
        skip::TOP,
    );
    let shelf = f.shelf(0.0, floor, 0.0);
    s.b.rect(k.concrete, &shelf, u[0], u[1], -d[1], -d[0], 0.0);
    for &[u, d] in posts {
        let at = |v: f32| f.at(u, v, d);
        s.b.tube(
            k.pier,
            at(ground - 0.8),
            at(floor - 0.45),
            0.3,
            0.3,
            12,
            false,
        );
        s.b.bar(
            k.alloy,
            f,
            u - 0.1,
            u + 0.1,
            floor,
            eave,
            d - 0.1,
            d + 0.1,
            skip::CAPS,
        );
    }
}

/// Dark rail of pickets between points of a frame.
fn guard(s: &mut Stage, f: &Frame, floor: f32, line: &[[f32; 2]]) {
    let dark = crate::kit::rgb(0x252c2c);
    let skin = s.p.painted(dark);
    for w in line.windows(2) {
        let [a, z] = [w[0], w[1]].map(|[u, d]| f.at(u, floor + 0.08, d));
        if !s.far() {
            s.p.pickets(&mut s.b, dark, [a, z], 1.0, 0.12);
        }
        let up = Vec3::Z;
        s.b.tube(skin, a + up, z + up, 0.03, 0.03, 5, false);
    }
}

fn south(s: &mut Stage, k: &Kit, f: &Frame) {
    let c = &k.south;
    let hall = [-1.8, ENDS[0]];
    let posts = [
        [-1.5, 3.1],
        [1.6, 3.1],
        [5.3, 3.1],
        [5.3, -3.1],
        [1.4, -3.1],
    ];
    landing(s, c, f, hall, [-3.2, 3.3], [PLAZA, DECK, 15.4], &posts);
    gable(s, c, f, hall, 3.5, [15.35, 17.2]);
    let cross = [[0.0, 17.1], [3.6, 17.0]];
    stair_roof(s, c, f, 1.45, 1.75, &cross);
    let slope = [[3.6, 15.6], [8.2, 13.35], [11.0, 13.2]];
    stair_roof(s, c, f, 1.45, 0.55, &slope);

    flight(s, c, f, [-1.3, 1.3], [(3.3, DECK), (10.6, PLAZA + 0.05)]);
    for u in [-1.35, 1.35] {
        for (d, v) in [(7.0, 13.2), (10.7, 12.7)] {
            let at = |v: f32| f.at(u, v, d);
            s.b.tube(c.alloy, at(PLAZA - 0.5), at(v), 0.07, 0.07, 8, false);
        }
    }
    // Pale blue tiles lie at the foot of the stairs.
    let tiles = s.tint(Surface::Sidewalk, 0x9fb4bd);
    let floor = f.shelf(0.0, PLAZA + 0.06, 0.0);
    s.b.rect(tiles, &floor, -1.3, 1.3, -15.6, -10.6, 0.0);
    guard(s, f, DECK, &[[-1.75, -0.4], [-1.75, 3.2], [-1.4, 3.2]]);
    guard(s, f, DECK, &[[4.4, 3.2], [5.7, 3.2]]);
    guard(s, f, DECK, &[[1.2, -3.1], [5.7, -3.1]]);

    let g = f.moved(-1.4, 0.0, -2.4).turned(FRAC_PI_4);
    elevator(s, k, &g, [1.75, 1.75], [7.4, 18.85, 19.9], Some(0));
    if s.near() {
        s.lamp(f.at(2.0, 15.0, 0.0), kelvin(4000.0), 320.0, 12.0);
        s.lamp(f.at(0.0, 12.4, 8.0), kelvin(4000.0), 220.0, 9.0);
    }
}

/// The long walk from the landing down to the lot in Superior, between walls.
fn walk(s: &mut Stage, k: &Skins, f: &Frame) {
    const SIDES: [f32; 2] = [1.5, 4.3];
    let at = |u: f32, [d, v]: [f32; 2], up: f32| f.at(u, v + up, d);
    for w in RAMP.windows(2) {
        let [p, q] = [w[0], w[1]];
        let [a, z] = SIDES;
        let floor = [
            at(a, q, 0.05),
            at(z, q, 0.05),
            at(z, p, 0.05),
            at(a, p, 0.05),
        ];
        let tan = s.tint(Surface::Sidewalk, 0xb9aa97);
        s.b.quad(tan, floor);
        for u in [a, z - 0.2] {
            let edge = |up: f32| [at(u, p, up), at(u, q, up)];
            let line = edge(0.25).map(|p| p + f.r * 0.1);
            crate::stations::wall(&mut s.b, k.pier, &line, 0.2, 2.6);
            railing(s, k, line);
        }
    }
}

fn north(s: &mut Stage, k: &Kit, f: &Frame) {
    const TURN: f32 = LOT + 3.0;
    let c = &k.north;
    let hall = [ENDS[1], 86.0];
    let posts = [
        [77.6, 3.1],
        [83.8, 3.1],
        [85.6, 3.1],
        [85.6, -3.1],
        [77.4, -3.1],
    ];
    landing(s, c, f, hall, [-3.2, 3.3], [LOT, NORTH, 14.4], &posts);
    // The ridge reaches out over the bridge.
    let (eave, ridge) = (14.35, 16.4);
    for side in [-1.0, 1.0] {
        let q = [
            f.at(77.3, eave, 3.5 * side),
            f.at(86.3, eave, 3.5 * side),
            f.at(86.3, ridge, 0.0),
            f.at(75.6, ridge, 0.0),
        ];
        let q = if side > 0.0 {
            q
        } else {
            [q[1], q[0], q[3], q[2]]
        };
        metal_roof(s, c, q, 9.0);
    }
    let g = f.moved(80.8, 0.0, 0.0);
    stair_roof(s, c, &g, 0.9, 1.1, &[[-2.4, 16.3], [0.0, 16.3]]);

    // Two flights side by side turn at a landing.
    let (upper, lower) = ([81.2, 83.4], [78.6, 80.8]);
    let g = f.moved(82.3, 0.0, 0.0);
    stair_roof(s, c, &g, 1.25, 1.5, &[[0.0, 16.4], [2.9, 16.0]]);
    stair_roof(s, c, &g, 1.25, 0.55, &[[2.9, 15.0], [9.3, 12.25]]);
    let g = f.moved(79.8, 0.0, 0.0);
    stair_roof(s, c, &g, 1.25, 0.55, &[[3.6, 9.95], [9.3, 12.25]]);
    let q = [(83.7, 9.2), (78.5, 9.2), (78.5, 11.0), (83.7, 11.0)];
    let q = q.map(|(u, d)| f.at(u, 12.3 - (d - 9.2) * 0.42, d));
    metal_roof(s, c, [q[2], q[3], q[0], q[1]], 5.2);

    flight(s, c, f, upper, [(3.3, NORTH), (9.0, TURN)]);
    flight(s, c, f, lower, [(3.5, LOT + 0.05), (9.0, TURN)]);
    let corners = [[78.7, 10.7], [83.3, 10.7], [83.3, 9.1], [78.7, 9.1]];
    let turn = [LOT, TURN, 11.8];
    landing(s, c, f, [78.6, 83.4], [9.0, 10.8], turn, &corners);
    guard(
        s,
        f,
        TURN,
        &[corners[3], corners[0], corners[1], corners[2]],
    );
    guard(s, f, NORTH, &[[77.0, 3.2], [81.1, 3.2]]);
    guard(
        s,
        f,
        NORTH,
        &[[83.5, 3.2], [85.9, 3.2], [85.9, -3.1], [82.2, -3.1]],
    );
    guard(s, f, NORTH, &[[75.0, -3.1], [77.8, -3.1]]);

    let g = f.moved(80.0, 0.0, -4.1);
    elevator(s, k, &g, [1.95, 1.75], [LOT - 0.6, 18.3, 19.3], None);
    if s.near() {
        s.lamp(f.at(81.0, 14.0, 0.0), kelvin(4000.0), 320.0, 12.0);
        s.lamp(f.at(81.0, 11.0, 9.8), kelvin(4000.0), 220.0, 9.0);
    }
}
