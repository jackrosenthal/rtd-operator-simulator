//! What stands on the plaza: the fountain, stone seats, beds, patios, lamps,
//! the flagpole, and December's tree.  Paving belongs to the ground, and trees
//! to `stations::plaza`.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_world::Obstacle;
use rtd_world::ObstacleKind::{Barrier, Furniture, Pole};
use rtd_world::surface::TileSurface;

use super::masonry::sheet;
use super::skins::{JETS, SLAB};
use super::{NORTHEAST, RIVER, TERRACE, Work};
use crate::kit::{Frame, Rng, Skin, mix, rgb, skip};
use crate::props::road_light;
use crate::stations::plaza::{AXIS, GROVE, STREET_TREES};

/// `u0, u1, d0, d1` of the fountain.
const FOUNTAIN: [f32; 4] = [-78.0, -39.0, 30.0, 43.0];
const LAMPS: [([f32; 2], bool); 23] = [
    ([-24.9, 55.5], true),
    ([25.6, 55.8], true),
    ([39.4, 51.2], false),
    ([52.7, 54.1], false),
    ([46.5, 39.9], false),
    ([65.8, 50.2], false),
    ([59.1, 39.0], false),
    ([72.9, 38.3], false),
    ([84.2, 37.9], false),
    ([79.7, 53.5], false),
    ([46.2, 19.4], false),
    ([59.6, 18.7], false),
    ([72.3, 20.3], false),
    ([84.3, 18.9], false),
    ([-73.3, 25.7], false),
    ([-57.5, 26.6], false),
    ([-42.0, 25.0], false),
    ([-52.2, 54.3], false),
    ([-65.6, 50.2], false),
    ([-79.7, 54.8], false),
    ([-85.9, 38.4], false),
    ([-87.2, 17.2], false),
    ([93.8, 49.2], false),
];
/// Benches along Wynkoop Street, and by the fountain.
const BENCHES: [[f32; 2]; 15] = [
    [40.3, 52.0],
    [43.4, 52.0],
    [55.2, 52.0],
    [59.2, 51.9],
    [69.4, 51.6],
    [74.0, 51.6],
    [-42.2, 52.8],
    [-45.6, 52.6],
    [-55.3, 52.6],
    [-58.7, 52.4],
    [-69.3, 52.8],
    [-72.7, 52.6],
    [-75.3, 26.9],
    [-60.0, 26.9],
    [90.5, 40.0],
];

/// Ends and distance of the red granite seat along Wynkoop Street.
const SEAT: ([f32; 2], f32) = ([39.5, 80.0], 45.0);
/// `u0, u1, d, depth` of beds with a seat behind each.
const BEDS: [(f32, f32, f32, f32); 3] = [
    (58.0, 73.4, 23.0, 3.2),
    (43.4, 52.4, 28.5, 3.0),
    (67.4, 76.4, 37.0, 3.0),
];
/// Where shrubs stand in boxes in front of the doors, and how many.
const PLANTERS: [(f32, i32); 8] = [
    (-15.9, 1),
    (-9.9, 1),
    (9.9, 1),
    (15.9, 1),
    (-19.6, 3),
    (19.6, 3),
    (-29.6, 1),
    (29.6, 1),
];
const PLANTER: f32 = 36.0;
/// Extent of a restaurant's tables behind a rail, and the umbrellas' color.
/// The map's walks pass between the western ones and the station.
type Patio = ([f32; 2], [f32; 2], u32);
const WEST: [Patio; 4] = [
    ([-79.0, -66.5], [14.3, 18.0], 0x6c7073),
    ([-59.5, -49.5], [14.3, 18.0], 0x6c7073),
    ([-46.0, -38.5], [14.3, 18.0], 0xe6dfd0),
    ([-37.4, -31.6], [18.2, 26.8], 0x9cc22e),
];
const EAST: [Patio; 2] = [
    ([39.0, 48.4], [13.4, 18.6], 0xe8c53a),
    ([51.5, 60.5], [13.4, 17.4], 0x55607a),
];
const MIDDLE: Patio = ([-9.6, 9.4], [42.2, 48.8], 0xb4d8d4);
/// Rocks which carry plates about the station.
const BOULDERS: [[f32; 2]; 3] = [[-1.7, 54.8], [0.35, 54.2], [2.2, 54.7]];
const FLAG: [f32; 2] = [0.15, 57.4];
const PERGOLA: [[f32; 2]; 2] = [[64.0, 76.4], [12.4, 19.8]];

/// Ends and distance of the dark seats on both long sides of the fountain.
fn seats() -> impl Iterator<Item = ([f32; 2], f32)> {
    let starts = [-77.6, -63.8, -50.0];
    [28.4, 45.3]
        .into_iter()
        .flat_map(move |d| starts.map(|u| ([u, u + 10.6], d)))
}

/// Granite cubes at both short sides of the fountain.
fn cubes() -> impl Iterator<Item = [f32; 2]> {
    let across = [30.4, 36.4, 42.6];
    [-80.2, -36.6]
        .into_iter()
        .flat_map(move |u| across.map(|d| [u, d]))
}

/// Bollards between the cubes.
fn between() -> impl Iterator<Item = [f32; 2]> {
    [-80.2, -36.6]
        .into_iter()
        .flat_map(|u| [33.4, 39.5].map(|d| [u, d]))
}

/// Bollards along Wynkoop Street.
fn curb() -> impl Iterator<Item = [f32; 2]> {
    (0..13).map(|i| [-13.2 + i as f32 * 2.2, 56.9])
}

/// Open sides of a patio, where the rail stands.
fn rails([a, z]: [f32; 2], [d0, d1]: [f32; 2]) -> [[[f32; 2]; 2]; 3] {
    [[[a, d1], [z, d1]], [[a, d0], [a, d1]], [[z, d1], [z, d0]]]
}

/// What people on a tile walk around.
pub fn solids(surface: &TileSurface) -> Vec<Obstacle> {
    let mut out = Vec::new();
    let mut add = |kind, ends: [[f32; 2]; 2], radius: f64, high: f64| {
        let [a, b] = ends.map(|[u, d]| AXIS + (NORTHEAST * u - RIVER * d).as_dvec2());
        let middle = a.midpoint(b);
        if TileId::containing(middle) != surface.id {
            return;
        }
        let z = surface.at(middle, TERRACE, 10.0).map_or(TERRACE, |h| h.z);
        out.push(Obstacle {
            a,
            b,
            radius,
            z: (z - 0.5, z + high),
            kind,
        });
    };
    let long = |[a, z]: [f32; 2], d: f32, half: f32| [[a + half, d], [z - half, d]];
    let behind = BEDS.map(|(a, z, d, deep)| ([a, z], d - deep / 2.0 - 0.6));
    for (ends, d) in seats().chain([SEAT]).chain(behind) {
        add(Barrier, long(ends, d, 0.38), 0.38, 0.5);
    }
    for (a, z, d, deep) in BEDS {
        let half = deep / 2.0;
        add(Barrier, long([a, z], d, half), half.into(), 0.5);
    }
    for at in cubes() {
        add(Barrier, [at; 2], 0.45, 0.62);
    }
    for at in BOULDERS {
        add(Barrier, [at; 2], 0.6, 1.0);
    }
    for (u, count) in PLANTERS {
        let half = 0.55 * count as f32;
        let ends = long([u - half, u + half], PLANTER, 0.5);
        add(Barrier, ends, 0.5, 2.0);
    }
    let roofed = (PERGOLA[0], [PERGOLA[1][0] + 0.6, PERGOLA[1][1]]);
    let patios = WEST.into_iter().chain(EAST).chain([MIDDLE]);
    for (along, deep) in patios.map(|p| (p.0, p.1)).chain([roofed]) {
        // Passersby stay out of the open side too.
        let open = along.map(|u| [u, deep[0]]);
        for rail in rails(along, deep).into_iter().chain([open]) {
            add(Barrier, rail, 0.03, 0.98);
        }
    }
    for at in between().chain(curb()) {
        add(Pole, [at; 2], 0.055, 0.92);
    }
    for (at, _) in LAMPS {
        add(Pole, [at; 2], 0.08, 5.1);
    }
    add(Pole, [FLAG; 2], 0.32, 16.2);
    for [u, d] in BENCHES {
        add(Furniture, long([u - 1.05, u + 1.05], d, 0.27), 0.27, 0.47);
    }
    out
}

/// Stands on the ground at a place on the plaza, turned like the station.
fn stand(w: &Work, f: &Frame, u: f32, d: f32) -> Frame {
    let o = f.at(u, 0.0, d);
    Frame {
        o: o.with_z(w.level(o)),
        ..*f
    }
}

pub fn west(w: &mut Work, f: &Frame) {
    fountain(w, f);
    // Seats of dark granite on both long sides, and cubes at the corners.
    let dark = Skin::new(w.k.granite.mat, rgb(0x82787a));
    for (ends, d) in seats() {
        seat(w, f, ends, d, dark, 2.12);
    }
    for [u, d] in cubes() {
        let g = stand(w, f, u, d);
        if w.near() {
            block(w, &g, dark, [-0.42, 0.42], [-0.1, 0.62], [-0.42, 0.42]);
        } else {
            w.b.bar(dark, &g, -0.42, 0.42, -0.1, 0.62, -0.42, 0.42, skip::BOTTOM);
        }
    }
    for [u, d] in between() {
        bollard(w, f, u, d);
    }
    if w.far() {
        return;
    }
    // Restaurants along the wing.
    for (along, deep, color) in WEST {
        patio(w, f, along, deep, Some(color));
    }
}

pub fn east(w: &mut Work, f: &Frame) {
    let red = Skin::new(w.k.granite.mat, rgb(0xecc3b6));
    seat(w, f, SEAT.0, SEAT.1, red, 1.22);
    for (u0, u1, d, deep) in BEDS {
        bed(w, f, [u0, u1], [d - deep / 2.0, d + deep / 2.0]);
        seat(w, f, [u0, u1], d - deep / 2.0 - 0.6, red, 1.22);
    }
    if !w.far() {
        for (along, deep, color) in EAST {
            patio(w, f, along, deep, Some(color));
        }
        pergola(w, f, PERGOLA[0], PERGOLA[1]);
    }
}

pub fn front(w: &mut Work, f: &Frame) {
    for (at, double) in LAMPS {
        lamp(w, f, at, double);
    }
    flagpole(w, f);
    // Boulders with slanted plates that tell the station's history.
    let rock = w.k.rhyolite;
    for (i, [u, d]) in BOULDERS.into_iter().enumerate() {
        let g = stand(w, f, u, d).turned(0.25 * (i as f32 - 1.0));
        let (x, y) = (0.72, 0.5);
        w.b.bar(rock, &g, -x, x, -0.1, 0.72, -y, y, skip::BOTTOM | skip::TOP);
        let q = [
            g.at(-x, 0.72, y),
            g.at(x, 0.72, y),
            g.at(x, 1.12, -y),
            g.at(-x, 1.12, -y),
        ];
        w.b.quad(w.k.trim, q);
        w.b.quad(
            rock,
            [
                g.at(x, 0.72, -y),
                g.at(-x, 0.72, -y),
                g.at(-x, 1.12, -y),
                g.at(x, 1.12, -y),
            ],
        );
        for s in [-1.0f32, 1.0] {
            let t = [
                g.at(s * x, 0.72, y),
                g.at(s * x, 0.72, -y),
                g.at(s * x, 1.12, -y),
            ];
            w.b.tri(rock, if s > 0.0 { t } else { [t[1], t[0], t[2]] });
        }
        let inner = |a: f32, b: f32| g.at(a * 0.56, 0.93 - b * 0.15, b * 0.38) + Vec3::Z * 0.012;
        w.b.quad(
            w.iron(0x4b4a44),
            [
                inner(-1.0, 1.0),
                inner(1.0, 1.0),
                inner(1.0, -1.0),
                inner(-1.0, -1.0),
            ],
        );
    }
    if w.december() {
        tree(w, f);
    }
    if w.far() {
        return;
    }
    for [u, d] in curb() {
        bollard(w, f, u, d);
    }
    for [u, d, _] in GROVE.into_iter().chain(STREET_TREES) {
        grate(w, f, u, d);
    }
    let (along, deep, color) = MIDDLE;
    patio(w, f, along, deep, Some(color));
    if !w.warm() && !w.far() {
        // Canvas screens break the wind around the patio's heaters.
        for u in [-3.6f32, 4.4] {
            let g = stand(w, f, u, 45.4);
            let canvas = w.sheet(rgb(0x9a8a6e));
            w.b.bar(canvas, &g, -1.75, 1.75, 0.25, 2.35, -0.02, 0.02, 0);
            for x in [-1.75f32, 1.75] {
                w.b.bar(
                    w.iron(0x2a2e2d),
                    &g,
                    x - 0.04,
                    x + 0.04,
                    0.0,
                    2.4,
                    -0.04,
                    0.04,
                    0,
                );
            }
        }
    }
    for (u, count) in PLANTERS {
        planter(w, f, u, PLANTER, count);
    }
    for i in 0..9 {
        flowers(w, f, -8.4 + 2.05 * i as f32, 48.95);
    }
    let pale = Skin::new(w.k.slab.mat, rgb(0xb7b0a6));
    for [u, d] in BENCHES {
        let g = stand(w, f, u, d);
        w.b.bar(pale, &g, -1.05, 1.05, 0.36, 0.47, -0.27, 0.27, 0);
        for s in [-0.75, 0.75] {
            w.b.bar(
                w.iron(0x55585a),
                &g,
                s - 0.05,
                s + 0.05,
                -0.1,
                0.36,
                -0.2,
                0.2,
                skip::CAPS,
            );
        }
    }
}

/// Stripes of granite, and arcs of water from May to September.
fn fountain(w: &mut Work, f: &Frame) {
    const WET: [u32; 6] = [0x8a5a4e, 0x6b5048, 0x5a5553, 0x3d4144, 0x96645a, 0x626664];
    const DRY: [u32; 6] = [0x8f7a72, 0x7f736d, 0x75716e, 0x63666a, 0x968078, 0x7a7c7b];
    let flows = w.warm();
    let hues = if flows { WET } else { DRY };
    let [u0, u1, d0, d1] = FOUNTAIN;
    let [long, deep] = SLAB;
    for r in 0..((d1 - d0) / deep).round() as i32 {
        let mut rng = Rng::new(r as u64 * 31 + 5);
        let mut hue = rng.pick(&hues);
        let start = u0 - rng.range(0.0, long);
        let d = d0 + r as f32 * deep;
        for i in 0..((u1 - start) / long).ceil() as i32 {
            if rng.chance(0.18) {
                hue = rng.pick(&hues);
            }
            let shade = rng.range(0.96, 1.05);
            let a = (start + i as f32 * long).max(u0);
            let z = (start + (i + 1) as f32 * long).min(u1);
            let corners = [[a, d + deep], [z, d + deep], [z, d], [a, d]];
            let q = corners.map(|[u, d]| {
                let p = f.at(u, 0.0, d);
                p.with_z(w.level(p) + 0.03)
            });
            let uv = corners.map(|[u, d]| Vec2::new(u - start, d - d0));
            let stone = Skin::new(w.k.pad.mat, crate::kit::shade(rgb(hue), shade));
            w.b.quad_uv(stone, q, uv);
        }
    }
    if w.far() {
        return;
    }
    let steel = w.iron(0x54585a);
    let mut rng = Rng::new(77);
    for r in 0..5 {
        for i in 0..16 {
            let u = u0 + 1.6 + (i as f32 + 0.5 * (r % 2) as f32) * 2.35;
            let d = d0 + 1.5 + r as f32 * 2.5;
            if u > u1 - 1.0 {
                continue;
            }
            let g = stand(w, f, u, d);
            w.b.disc(steel, g.at(0.0, 0.036, 0.0), Vec3::Z, 0.13, 12);
            if !flows {
                continue;
            }
            let (reach, high) = (rng.range(0.5, 2.3), rng.range(0.5, 1.7));
            let turn = if rng.chance(0.5) { 1.0 } else { -1.0 };
            jet(w, &g, turn * reach, high, rng.below(JETS));
            if w.near() && i % 5 == 2 {
                w.lamp(g.at(0.0, 0.5, 0.0), 60.0, 6.0);
            }
        }
    }
}

/// Arc of water which leaves the ground at `g`, climbs to `high`, and lands
/// `reach` meters along the frame.
fn jet(w: &mut Work, g: &Frame, reach: f32, high: f32, kind: usize) {
    let water = |foam: f32| Skin::new(w.k.water.mat, [255, 255, 255, (foam * 255.0) as u8]);
    let place = |t: f32| g.at(reach * t, 0.05 + 4.0 * high * t * (1.0 - t), 0.0);
    let n = if w.near() { 14 } else { 6 };
    let u = [0.0, 1.0].map(|x| (kind as f32 + x) / (2 * JETS) as f32);
    // Two bands at right angles, so that one faces the viewer.
    for flat in [true, false] {
        let edge = |t: f32| {
            let along = g.r * reach + g.up * (4.0 * high * (1.0 - 2.0 * t));
            let across = if flat {
                g.n
            } else {
                g.n.cross(along).normalize()
            };
            let out = across * (0.03 + 0.13 * t * t.sqrt());
            [place(t) - out, place(t) + out]
        };
        for k in 0..n {
            let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
            let ([a, b], [d, c]) = (edge(t0), edge(t1));
            let uv = [[u[0], t0], [u[1], t0], [u[1], t1], [u[0], t1]].map(Vec2::from);
            w.b.quad_uv(water(0.45 - 0.15 * t0), [a, b, c, d], uv);
        }
    }
    let foot = Frame {
        o: g.at(reach, 0.0, 0.0),
        ..*g
    };
    let r = 0.24 + 0.1 * high;
    w.b.picture(
        water(0.2),
        &foot.shelf(0.0, 0.045, 0.0),
        [-r, r, -r, r],
        0.0,
        [0.5, 0.0, 1.0, 0.5],
    );
    if w.near() {
        let v = 0.5 + 0.25 * (kind % 2) as f32;
        let turned = Frame {
            r: foot.n,
            n: -foot.r,
            ..foot
        };
        for f in [&foot, &turned] {
            w.b.picture(
                water(0.25),
                f,
                [-r, r, 0.04, 0.04 + 0.7 * r],
                0.0,
                [0.5, v, 1.0, v + 0.25],
            );
        }
    }
}

/// Block of stone with its arrises taken off: `[u0, u1]`, `[v0, v1]`, and
/// `[d0, d1]` on a frame.  Weather bleaches the top.
fn block(w: &mut Work, g: &Frame, s: Skin, u: [f32; 2], v: [f32; 2], d: [f32; 2]) {
    const CUT: f32 = 0.018;
    let ([u0, u1], [v0, v1], [d0, d1]) = (u, v, d);
    let ([a0, a1], [e0, e1]) = ([u0 + CUT, u1 - CUT], [d0 + CUT, d1 - CUT]);
    let wall = [
        [a0, d1],
        [a1, d1],
        [u1, e1],
        [u1, e0],
        [a1, d0],
        [a0, d0],
        [u0, e0],
        [u0, e1],
    ];
    let top = [[a0, e1], [a1, e1], [a1, e0], [a0, e0]].map(|[u, d]| g.at(u, v1, d));
    let pale = s.shaded(1.3);
    for i in 0..8 {
        let ([a, b], [c, e]) = (wall[i], wall[(i + 1) % 8]);
        let [low0, high0] = [v0, v1 - CUT].map(|v| g.at(a, v, b));
        let [low1, high1] = [v0, v1 - CUT].map(|v| g.at(c, v, e));
        w.b.quad(s, [low0, low1, high1, high0]);
        // Corners of the top, in pairs along the walls.
        let (t0, t1) = (top[i.div_ceil(2) % 4], top[(i + 1).div_ceil(2) % 4]);
        if i % 2 == 0 {
            w.b.quad(pale, [high0, high1, t1, t0]);
        } else {
            w.b.tri(pale, [high0, high1, t0]);
        }
    }
    w.b.quad(pale, top);
}

/// Long block to sit on, grooved every `groove` meters.
fn seat(w: &mut Work, f: &Frame, [a, z]: [f32; 2], d: f32, s: Skin, groove: f32) {
    let g = stand(w, f, (a + z) / 2.0, d);
    let half = (z - a) / 2.0;
    if !w.near() {
        w.b.bar(s, &g, -half, half, -0.25, 0.5, -0.38, 0.38, skip::BOTTOM);
        return;
    }
    let n = (2.0 * half / groove) as i32;
    let step = 2.0 * half / n as f32;
    for i in 0..n {
        let u = -half + step * i as f32;
        block(
            w,
            &g,
            s,
            [u + 0.004, u + step - 0.004],
            [-0.25, 0.5],
            [-0.38, 0.38],
        );
    }
    // Closes the joints.
    let (x, y) = (half - 0.03, 0.35);
    w.b.bar(s.shaded(0.35), &g, -x, x, -0.25, 0.47, -y, y, skip::BOTTOM);
}

/// Grasses and perennials behind a steel edge.
fn bed(w: &mut Work, f: &Frame, [a, z]: [f32; 2], [d0, d1]: [f32; 2]) {
    let g = stand(w, f, (a + z) / 2.0, (d0 + d1) / 2.0);
    let (x, y) = ((z - a) / 2.0, (d1 - d0) / 2.0);
    w.b.bar(
        w.iron(0x4a2f22),
        &g,
        -x,
        x,
        -0.2,
        0.24,
        -y,
        y,
        skip::BOTTOM | skip::TOP,
    );
    w.b.rect(w.iron(0x3a2e25), &g.shelf(0.0, 0.2, 0.0), -x, x, -y, y, 0.0);
    let mut rng = Rng::new((a * 10.0) as i64 as u64);
    let summer = w.warm();
    let hues: [u32; 4] = if summer {
        [0x5d7a35, 0x7c8f4a, 0x44632f, 0xa8a266]
    } else {
        [0xa08a5c, 0x8c7850, 0xb39d6c, 0x6f6146]
    };
    let count = (x * y * if w.near() { 16.0 } else { 5.0 }) as i32;
    for _ in 0..count {
        let c = g.at(
            rng.range(-x + 0.2, x - 0.2),
            0.2,
            rng.range(-y + 0.2, y - 0.2),
        );
        let (h, hue) = (rng.range(0.25, 0.85), rng.pick(&hues));
        let blades = if w.near() { 9 } else { 4 };
        for _ in 0..blades {
            let a = rng.range(0.0, TAU);
            let out = Vec3::new(a.cos(), a.sin(), 0.0);
            let side = out.cross(Vec3::Z) * h * 0.05;
            let tip = c + out * h * rng.range(0.2, 0.55) + Vec3::Z * h;
            let s = w.sheet(mix(rgb(hue), rgb(0xffffff), rng.range(0.0, 0.15)));
            w.b.tri(s, [c - side, c + side, tip]);
        }
    }
}

fn bollard(w: &mut Work, f: &Frame, u: f32, d: f32) {
    let g = stand(w, f, u, d);
    let steel = w.iron(0xb4b7b8);
    w.b.tube(
        steel,
        g.o - Vec3::Z * 0.1,
        g.at(0.0, 0.92, 0.0),
        0.055,
        0.055,
        10,
        true,
    );
}

/// Flat gray roof over a restaurant's tables.
fn pergola(w: &mut Work, f: &Frame, [a, z]: [f32; 2], [d0, d1]: [f32; 2]) {
    let iron = w.iron(0x3a3f40);
    let g = stand(w, f, (a + z) / 2.0, (d0 + d1) / 2.0);
    let (x, y) = ((z - a) / 2.0, (d1 - d0) / 2.0);
    w.b.bar(w.iron(0x9aa39d), &g, -x, x, 3.5, 3.62, -y, y, 0);
    w.b.bar(iron, &g, -x, x, 3.3, 3.5, y - 0.1, y, 0);
    for i in 0..5 {
        let u = -x + 0.1 + (2.0 * x - 0.2) * i as f32 / 4.0;
        w.b.bar(
            iron,
            &g,
            u - 0.06,
            u + 0.06,
            -0.1,
            3.3,
            y - 0.12,
            y,
            skip::CAPS,
        );
        w.b.bar(iron, &g, u - 0.05, u + 0.05, 3.34, 3.5, -y, y, 0);
    }
    patio(w, f, [a, z], [d0 + 0.6, d1], None);
    if w.near() {
        for u in [-0.6, 0.0, 0.6f32] {
            let p = g.at(u * x, 3.2, 0.0);
            w.b.sphere(w.k.globe, p, 0.06, 8);
            w.lamp(p, 90.0, 7.0);
        }
    }
}

/// Slotted iron square around a trunk.
fn grate(w: &mut Work, f: &Frame, u: f32, d: f32) {
    let g = stand(w, f, u, d).shelf(0.0, 0.02, 0.0);
    w.b.rect(w.iron(0x4a4038), &g, -0.75, 0.75, -0.75, 0.75, 0.0);
    if !w.near() {
        return;
    }
    let dark = w.iron(0x15120f);
    w.b.disc(dark, g.at(0.0, 0.0, 0.006), Vec3::Z, 0.24, 14);
    for i in 0..24 {
        let a = i as f32 * TAU / 24.0;
        let (c, s) = (a.cos(), a.sin());
        for (r0, r1) in [(0.3, 0.45), (0.5, 0.68)] {
            let p = |r: f32, t: f32| g.at(c * r - s * t, s * r + c * t, 0.006);
            w.b.quad(
                dark,
                [p(r0, -0.011), p(r1, -0.011), p(r1, 0.011), p(r0, 0.011)],
            );
        }
    }
}

/// Tables, chairs, and umbrellas inside a low rail.  Umbrellas stay folded in
/// the cold months.
fn patio(w: &mut Work, f: &Frame, [a, z]: [f32; 2], [d0, d1]: [f32; 2], umbrella: Option<u32>) {
    let iron = w.iron(0x232627);
    let (n, m) = (
        ((z - a) / 2.5).round() as i32,
        ((d1 - d0) / 2.4).round().max(1.0) as i32,
    );
    let mut rng = Rng::new((a * 8.0) as i64 as u64 ^ (d0 * 8.0) as u64);
    for i in 0..n {
        for j in 0..m {
            let u = a + (z - a) * (i as f32 + 0.5) / n as f32 + rng.range(-0.15, 0.15);
            let d = d0 + (d1 - d0) * (j as f32 + 0.5) / m as f32 + rng.range(-0.15, 0.15);
            let g = stand(w, f, u, d).turned(rng.range(-0.1, 0.1));
            table(w, &g, iron);
            if let Some(color) = umbrella.filter(|_| (i + j) % 2 == 0) {
                parasol(w, &g, color, 1.35);
            }
        }
    }
    // The rail stands on the open sides.
    let mut run = |p: [f32; 2], q: [f32; 2]| {
        let (s, e) = (stand(w, f, p[0], p[1]).o, stand(w, f, q[0], q[1]).o);
        let g = Frame::wall(s, e);
        let long = s.truncate().distance(e.truncate());
        for v in [0.12, 0.95] {
            w.b.bar(iron, &g, 0.0, long, v, v + 0.035, -0.02, 0.02, skip::ENDS);
        }
        let step = if w.near() { 0.13 } else { 1.0 };
        let n = (long / step) as i32;
        for i in 0..=n {
            let u = long * i as f32 / n as f32;
            let r = if i % 12 == 0 { 0.022 } else { 0.007 };
            w.b.bar(iron, &g, u - r, u + r, 0.0, 0.96, -r, r, skip::CAPS);
        }
        if w.december() {
            let bulbs = (long / 0.35) as i32;
            for i in 0..bulbs {
                let u = (i as f32 + 0.5) * 0.35;
                let sag = 0.05 * (u * 4.0).sin().abs();
                w.b.sphere(w.k.bulbs[0], g.at(u, 0.99 - sag, 0.05), 0.04, 3);
            }
        }
    };
    for [p, q] in rails([a, z], [d0, d1]) {
        run(p, q);
    }
}

fn table(w: &mut Work, g: &Frame, iron: Skin) {
    let sides = if w.near() { 14 } else { 6 };
    w.b.disc(w.iron(0x6b4a30), g.at(0.0, 0.74, 0.0), Vec3::Z, 0.42, sides);
    w.b.tube(
        iron,
        g.at(0.0, 0.69, 0.0),
        g.at(0.0, 0.735, 0.0),
        0.42,
        0.42,
        sides,
        false,
    );
    w.b.tube(iron, g.o, g.at(0.0, 0.7, 0.0), 0.035, 0.035, 5, false);
    w.b.tube(iron, g.o, g.at(0.0, 0.03, 0.0), 0.26, 0.26, sides, true);
    for i in 0..4 {
        let c = g.turned(i as f32 * PI / 2.0 + 0.4).moved(0.0, 0.0, 0.82);
        w.b.bar(iron, &c, -0.2, 0.2, 0.44, 0.47, -0.2, 0.2, 0);
        w.b.bar(iron, &c, -0.2, 0.2, 0.58, 0.86, 0.19, 0.215, 0);
        if w.near() {
            for (x, y) in [(-0.18, -0.18), (0.18, -0.18), (-0.18, 0.2), (0.18, 0.2)] {
                let top = if y > 0.0 { 0.86 } else { 0.45 };
                w.b.tube(
                    iron,
                    c.at(x, 0.0, y),
                    c.at(x, top, y),
                    0.011,
                    0.011,
                    4,
                    false,
                );
            }
        }
    }
}

fn parasol(w: &mut Work, g: &Frame, color: u32, r: f32) {
    let cloth = w.sheet(rgb(color));
    w.b.tube(
        w.iron(0xc9c4b8),
        g.o,
        g.at(0.0, 2.62, 0.0),
        0.022,
        0.022,
        6,
        false,
    );
    if !w.warm() {
        // Folded and tied under a cover.
        let cover = w.sheet(rgb(0xb5a68c));
        let fold = [
            (0.03, 1.02),
            (0.17, 1.05),
            (0.19, 1.3),
            (0.12, 1.55),
            (0.15, 1.8),
            (0.1, 2.35),
            (0.03, 2.7),
        ];
        w.b.lathe(cover, g.o, &fold, if w.near() { 9 } else { 5 });
        return;
    }
    for i in 0..8 {
        let at = |k: i32, r: f32, z: f32| {
            let a = k as f32 * PI / 4.0;
            g.at(a.cos() * r, z, a.sin() * r)
        };
        let s = cloth.shaded(0.92 + 0.08 * (i % 2) as f32);
        // Seen from above, `u` to `d` runs clockwise.
        w.b.tri(s, [at(i + 1, r, 2.12), at(i, r, 2.12), g.at(0.0, 2.6, 0.0)]);
        w.b.quad(
            s,
            [
                at(i + 1, r, 1.98),
                at(i, r, 1.98),
                at(i, r, 2.12),
                at(i + 1, r, 2.12),
            ],
        );
    }
}

/// Box of red and yellow flowers on a patio's rail, or greens in winter.
fn flowers(w: &mut Work, f: &Frame, u: f32, d: f32) {
    let g = stand(w, f, u, d);
    w.b.bar(
        w.iron(0x2a2e2d),
        &g,
        -0.75,
        0.75,
        0.72,
        0.98,
        -0.16,
        0.16,
        0,
    );
    let hues: [u32; 5] = if w.warm() {
        [0x4c6b2e, 0x3d5c28, 0xc23a22, 0xe0a52c, 0x5f7f36]
    } else {
        [0x33452a, 0x2c3d25, 0x3f5130, 0x4a5638, 0x32472c]
    };
    let mut rng = Rng::at(u, d);
    for _ in 0..if w.near() { 150 } else { 24 } {
        let c = g.at(rng.range(-0.75, 0.75), 0.98, rng.range(-0.2, 0.2));
        let a = rng.range(0.0, TAU);
        let out = Vec3::new(a.cos(), a.sin(), 0.0) * rng.range(0.05, 0.12);
        let side = out.cross(Vec3::Z) * 0.6;
        let up = Vec3::Z * rng.range(0.02, 0.26);
        let s = w.sheet(rgb(rng.pick(&hues)));
        w.b.tri(
            s,
            [c + up - side, c + up + side, c + up + out + Vec3::Z * 0.05],
        );
    }
}

/// Granite box with `count` clipped arborvitaes in a row.
fn planter(w: &mut Work, f: &Frame, u: f32, d: f32, count: i32) {
    let g = stand(w, f, u, d);
    let stone = Skin::new(w.k.slab.mat, rgb(0xa98873));
    let half = 0.55 * count as f32;
    w.b.bar(stone, &g, -half, half, -0.1, 0.66, -0.5, 0.5, skip::BOTTOM);
    w.b.bar(
        stone,
        &g,
        -half - 0.05,
        half + 0.05,
        0.54,
        0.7,
        -0.55,
        0.55,
        0,
    );
    for i in 0..count {
        shrub(
            w,
            &g.moved(1.1 * i as f32 + 0.55 - half, 0.0, 0.0),
            Rng::at(u + i as f32, d),
        );
    }
}

/// Stands in a box, with the foot at 0.7 m.
fn shrub(w: &mut Work, g: &Frame, mut rng: Rng) {
    let h = rng.range(1.7, 2.3);
    let line: Vec<(f32, f32)> = [
        (0.2, 0.78),
        (0.42, 1.05),
        (0.4, 1.5),
        (0.26, 0.55),
        (0.0, 1.0),
    ]
    .iter()
    .enumerate()
    .map(|(i, &(r, v))| if i < 3 { (r, v) } else { (r, 0.8 + h * v) })
    .collect();
    let (sides, green) = (if w.near() { 14 } else { 6 }, w.sheet(rgb(0x2f4a26)));
    w.b.lathe(green, g.o, &line, sides);
    if !w.near() {
        return;
    }
    for _ in 0..260 {
        let t = rng.unit();
        let a = rng.range(0.0, TAU);
        let r = 0.43 * (1.0 - t * t) + 0.02;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let c = g.o + out * r * 0.9 + Vec3::Z * (0.95 + t * (h - 0.15));
        let side = out.cross(Vec3::Z) * 0.05;
        let s = green.shaded(rng.range(0.8, 1.5));
        w.b.tri(s, [c - side, c + side, c + out * 0.07 + Vec3::Z * 0.16]);
    }
}

/// White post with one or two drum-shaped heads.
fn lamp(w: &mut Work, f: &Frame, [u, d]: [f32; 2], double: bool) {
    let g = stand(w, f, u, d);
    let white = w.iron(0xd4d6d5);
    let high = 5.1;
    w.b.bar(
        white,
        &g,
        -0.075,
        0.075,
        -0.1,
        high,
        -0.075,
        0.075,
        skip::BOTTOM,
    );
    let sides = if w.near() { 18 } else { 8 };
    for s in if double {
        &[-1.0f32, 1.0][..]
    } else {
        &[1.0][..]
    } {
        w.b.bar(
            white,
            &g,
            (s * 0.07f32).min(s * 0.4),
            (s * 0.07f32).max(s * 0.4),
            high - 0.14,
            high - 0.05,
            -0.05,
            0.05,
            0,
        );
        let c = g.at(s * 0.52, 0.0, 0.0);
        let drum = [
            (0.21, high - 0.24),
            (0.25, high - 0.2),
            (0.25, high + 0.02),
            (0.2, high + 0.06),
            (0.0, high + 0.07),
        ];
        w.b.lathe(white, c, &drum, sides);
        w.b.disc(
            w.k.globe,
            c + Vec3::Z * (high - 0.235),
            -Vec3::Z,
            0.2,
            sides,
        );
        if w.near() {
            let at = c + Vec3::Z * (high - 0.35);
            let toward = (g.r * s).truncate().to_angle();
            let color = rtd_render::kelvin(4200.0);
            w.lights
                .push(road_light(at, high - 0.35, toward, color, 800.0, 26.0));
        }
    }
}

fn flagpole(w: &mut Work, f: &Frame) {
    let g = stand(w, f, FLAG[0], FLAG[1]);
    let steel = w.iron(0xb9bbb9);
    let high = 16.2;
    let sides = if w.near() { 12 } else { 6 };
    w.b.tube(steel, g.o, g.at(0.0, high, 0.0), 0.13, 0.06, sides, false);
    w.b.lathe(steel, g.o, &[(0.32, 0.0), (0.3, 0.1), (0.16, 0.2)], sides);
    w.b.sphere(w.iron(0xc79a3c), g.at(0.0, high + 0.12, 0.0), 0.14, sides);
    // Flag, hanging in folds in a light wind from the west.
    let (fly, hoist) = (3.6, 2.1);
    let (n, m) = if w.near() { (22, 13) } else { (6, 13) };
    let at = |x: f32, y: f32| {
        let t = x / n as f32;
        let v = y / m as f32;
        let droop = 1.15 * t * t.sqrt();
        let wave = (t * 9.0 + v * 1.4).sin() * 0.2 * t;
        g.at(
            0.08 + fly * (t - 0.16 * t * t),
            high - 0.3 - hoist * (1.0 - v) - droop,
            wave,
        )
    };
    for row in 0..m {
        let color = if row % 2 == 0 { 0xb3222f } else { 0xefece4 };
        let s = w.sheet(rgb(color));
        sheet(
            &mut w.b,
            s,
            [n, 1],
            |x, y| at(x, row as f32 + y),
            |_, _| 1.0,
            Vec2::new,
        );
    }
    let blue = w.sheet(rgb(0x2a3560));
    let union = |x: f32, y: f32| {
        let p = at(x * 0.4, 6.0 + y * 7.0 / 6.0);
        p + g.n * 0.012
    };
    sheet(&mut w.b, blue, [n, 6], union, |_, _| 1.0, Vec2::new);
    let back = |x: f32, y: f32| at((n as f32 - x) * 0.4, 6.0 + y * 7.0 / 6.0) - g.n * 0.012;
    sheet(&mut w.b, blue, [n, 6], back, |_, _| 1.0, Vec2::new);
    if w.near() {
        let star = w.sheet(rgb(0xf2f0ea));
        for row in 0..9 {
            for k in 0..(6 - row % 2) {
                let x = (k as f32 + 0.5 + 0.5 * (row % 2) as f32) / 6.0 * n as f32;
                let y = (row as f32 + 0.7) / 9.4 * 6.0;
                for (surface, side) in
                    [(&union as &dyn Fn(f32, f32) -> Vec3, 1.0f32), (&back, -1.0)]
                {
                    let c = surface(x, y) + g.n * side * 0.006;
                    for i in 0..5 {
                        let a = i as f32 * TAU / 5.0;
                        let p = |a: f32, r: f32| c + (g.r * a.sin() + g.up * a.cos()) * r;
                        w.b.tri(star, [p(a - 0.63, 0.022), p(a + 0.63, 0.022), p(a, 0.055)]);
                    }
                }
            }
        }
        w.spot(
            g.at(0.6, 0.3, 0.6),
            g.at(1.5, high - 1.5, 0.0),
            rtd_render::kelvin(3500.0),
            2600.0,
            0.2,
        );
    }
}

/// Lit star with eight points, seen from the street and from the station.
fn star(w: &mut Work, g: &Frame) {
    let point = |i: usize| {
        let long = match i % 16 {
            0 | 8 => 0.85,
            4 | 12 => 0.62,
            i if i % 2 == 0 => 0.42,
            _ => 0.15,
        };
        let (sin, cos) = (i as f32 * TAU / 16.0).sin_cos();
        Vec3::new(sin * long, cos * long, 0.0)
    };
    for side in [*g, g.flipped()] {
        for i in 0..16 {
            // Counterclockwise from the front.
            let [p, q] = [point(i + 1), point(i)].map(|p| side.at(p.x, p.y, 0.0));
            w.b.tri(w.k.bulbs[0], [side.at(0.0, 0.0, 0.09), p, q]);
        }
    }
}

/// December's tree beside the flagpole.
fn tree(w: &mut Work, f: &Frame) {
    let g = stand(w, f, -4.6, 54.2);
    let (h, r) = (7.6, 1.6);
    let green = w.sheet(rgb(0x24391f));
    let sides = if w.near() { 24 } else { 9 };
    let tiers = 16;
    let line: Vec<(f32, f32)> = (0..tiers)
        .flat_map(|i| {
            let t = i as f32 / tiers as f32;
            let k = r * (1.0 - t).powf(0.9) + 0.05;
            [
                (k, 0.7 + t * h),
                (k * 0.78, 0.7 + (t + 0.55 / tiers as f32) * h),
            ]
        })
        .chain([(0.0, 0.7 + h)])
        .collect();
    w.b.tube(
        w.iron(0x4a3626),
        g.o,
        g.at(0.0, 1.0, 0.0),
        0.22,
        0.2,
        8,
        false,
    );
    w.b.lathe(green, g.o, &line, sides);
    let mut rng = Rng::new(25);
    let count = if w.near() { 2600 } else { 500 };
    for i in 0..count {
        let t = rng.unit().powf(1.5);
        let a = i as f32 * 2.399;
        let k = r * (1.0 - t).powf(0.9) + 0.06;
        let p = g.o + Vec3::new(a.cos() * k, a.sin() * k, 0.8 + t * (h - 0.2));
        if w.near() && i % 4 == 0 {
            let out = Vec3::new(a.cos(), a.sin(), 0.0);
            let side = out.cross(Vec3::Z) * 0.16;
            w.b.tri(
                green.shaded(rng.range(0.8, 1.6)),
                [p - side, p + side, p + out * 0.45 - Vec3::Z * 0.12],
            );
        }
        // Warm white, red, green, blue, and gold.
        let hue = [3, 0, 2, 1, 3, 0, 2, 3, 1, 4, 2][i % 11];
        let bulb = w.k.bulbs[hue];
        w.b.sphere(
            bulb,
            p + Vec3::Z * 0.05,
            if w.near() { 0.04 } else { 0.07 },
            3,
        );
    }
    star(w, &g.moved(0.0, 0.7 + h + 0.75, 0.0));
    let gift = w.iron(0xa31f24);
    for i in 0..9 {
        let a = i as f32 * TAU / 9.0;
        let c = g.moved(a.cos() * 1.7, 0.0, a.sin() * 1.7).turned(a);
        let s = 0.2 + 0.08 * (i % 3) as f32;
        w.b.bar(gift, &c, -s, s, 0.0, 1.4 * s, -s, s, skip::BOTTOM);
        w.b.bar(
            w.iron(0xd9b24a),
            &c,
            -0.05,
            0.05,
            0.0,
            1.4 * s + 0.01,
            -s - 0.01,
            s + 0.01,
            skip::BOTTOM,
        );
    }
    if w.near() {
        w.lamp(g.at(0.0, 3.0, 2.4), 90.0, 9.0);
    }
}
