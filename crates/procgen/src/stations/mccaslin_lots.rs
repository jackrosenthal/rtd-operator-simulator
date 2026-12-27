//! US 36 & McCaslin Station beside US 36: gates A, B, and C on the side of
//! Superior, and gates D and E on the side of Louisville.
//!
//! Positions are in meters east and north of `PLAN`, from the aerial photos of
//! 2022, and heights from the lidar survey of 2020.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{Building, Prop, PropKind};
use rtd_render::{Light, Surface, kelvin};
use rtd_world::Obstacle;

use super::us36::{Plan, Rail, lay, ring, wall};
use crate::kit::{self, Builder, Frame, Rng, Skin, WHITE, centroid, contains, rgb, skip};
use crate::palette::{Align, Font, Lamp, Logo, Palette, Text};
use crate::props::{Item, PlatformHead, Site, face};

const PLAN: Plan = Plan {
    origin: Vec2::new(-14_340.0, 22_820.0),
    x: Vec2::X,
    y: Vec2::Y,
    ground: 1676.3,
};

type Quad = [[f32; 2]; 4];

/// Concrete slabs where people wait and walk.
const SLABS: [Quad; 21] = [
    // Gates A and B.
    [[-41.0, 19.2], [-35.2, 20.0], [-37.0, 23.5], [-39.0, 23.4]],
    [[-41.0, 19.2], [-36.4, 10.6], [-29.8, 10.6], [-35.2, 20.0]],
    [[-36.4, 10.6], [-34.4, 8.4], [-28.4, 8.4], [-29.8, 10.6]],
    [[-34.4, 8.4], [-28.9, -0.6], [-23.2, -0.6], [-28.4, 8.4]],
    [[-32.2, -0.9], [-29.0, -4.8], [-21.0, -4.2], [-23.2, -0.6]],
    [[-27.0, -4.4], [-21.4, -12.6], [-15.5, -12.6], [-21.0, -4.2]],
    [
        [-21.4, -12.6],
        [-20.6, -14.4],
        [-14.3, -14.4],
        [-15.5, -12.6],
    ],
    // Ways down from the lot, and between them.
    [[-45.6, 2.4], [-44.6, 1.0], [-38.4, 5.6], [-39.4, 7.2]],
    [[-39.4, 7.2], [-38.4, 5.6], [-34.4, 8.4], [-36.4, 10.6]],
    [[-39.2, 6.0], [-36.0, 1.6], [-34.2, 2.6], [-37.8, 6.4]],
    [[-36.0, 1.6], [-32.0, -3.4], [-29.6, -2.2], [-34.2, 2.6]],
    [[-32.0, -3.4], [-29.4, -8.6], [-27.4, -7.8], [-29.6, -2.2]],
    [[-29.4, -8.6], [-27.6, -14.4], [-25.4, -14.0], [-27.4, -7.8]],
    [
        [-31.4, -20.0],
        [-30.4, -21.0],
        [-20.6, -14.6],
        [-21.6, -12.8],
    ],
    // Gates D and E.
    [[-9.5, 110.2], [-2.0, 107.4], [3.4, 106.4], [3.0, 109.0]],
    [[3.4, 106.4], [35.0, 101.5], [35.0, 103.9], [3.0, 109.0]],
    [[35.0, 101.5], [50.4, 97.8], [51.9, 102.2], [35.0, 105.8]],
    [[50.4, 97.8], [70.0, 92.4], [71.4, 97.4], [51.9, 102.2]],
    [[70.0, 92.4], [86.6, 88.6], [86.4, 92.2], [71.0, 95.4]],
    // Gate C.
    [[-112.0, 47.6], [-68.0, 47.6], [-73.0, 51.6], [-112.0, 51.2]],
    [[-100.4, 51.2], [-91.8, 51.2], [-95.6, 62.4], [-98.8, 61.4]],
];

/// Beds of tan river rock.
const ROCKS: [Quad; 11] = [
    [[-46.4, 26.8], [-45.4, 20.6], [-40.4, 21.6], [-41.0, 29.6]],
    [[-45.4, 20.6], [-42.8, 14.4], [-39.0, 15.0], [-41.2, 19.4]],
    [[-42.8, 14.4], [-39.2, 8.2], [-36.9, 10.4], [-39.0, 15.0]],
    [[-37.4, 6.3], [-34.0, 2.9], [-29.4, -0.3], [-34.9, 8.0]],
    [[-27.6, -6.4], [-26.6, -4.7], [-21.9, -12.3], [-25.3, -13.6]],
    [
        [-17.0, -15.2],
        [-14.8, -14.9],
        [-10.9, -18.4],
        [-11.4, -19.6],
    ],
    [
        [-26.0, 120.4],
        [-24.4, 116.0],
        [-10.2, 110.6],
        [-14.0, 114.6],
    ],
    [[3.0, 111.0], [3.0, 109.1], [35.0, 104.0], [35.2, 106.3]],
    [[71.6, 98.0], [71.0, 95.5], [80.4, 93.4], [79.6, 95.2]],
    [[36.4, 115.0], [36.4, 109.9], [38.6, 109.4], [38.6, 114.6]],
    [
        [-60.0, 130.0],
        [-53.2, 127.8],
        [-52.4, 129.9],
        [-58.7, 133.0],
    ],
];

/// Red paving at the ends of the beds, and beside the tower.
const BRICKS: [Quad; 4] = [
    [[-6.4, 112.4], [-5.2, 111.6], [3.0, 109.1], [3.0, 111.0]],
    [[79.6, 95.2], [80.4, 93.4], [86.4, 92.3], [86.2, 92.8]],
    [
        [-55.9, 137.4],
        [-46.0, 132.7],
        [-45.2, 134.2],
        [-53.2, 138.3],
    ],
    [
        [-113.0, 48.4],
        [-109.6, 48.4],
        [-109.6, 50.6],
        [-113.0, 50.6],
    ],
];

/// Bars of crosswalks over the bikeway: the middle and the heading of the long
/// side.
const BARS: [([f32; 2], f32); 8] = [
    ([-17.0, 117.7], -0.13),
    ([-13.9, 115.9], -0.13),
    ([-10.9, 114.0], -0.13),
    ([35.2, 107.7], -0.13),
    ([36.4, 106.0], -0.13),
    ([88.0, 92.1], -0.66),
    ([89.6, 93.2], -0.66),
    ([91.2, 94.3], -0.66),
];

/// Yellow lines at the left of the bus lanes.
const YELLOW: [&[[f32; 2]]; 2] = [
    &[
        [-52.3, 59.4],
        [-46.4, 52.2],
        [-37.7, 39.7],
        [-29.5, 27.0],
        [-21.8, 14.2],
        [-14.0, 1.5],
        [-10.0, -4.4],
        [-5.5, -10.3],
        [-2.3, -16.2],
        [4.1, -27.5],
        [9.7, -35.9],
        [13.8, -42.7],
        [16.5, -46.4],
        [19.7, -49.8],
        [26.0, -55.9],
    ],
    &[
        [106.4, 64.0],
        [104.4, 67.0],
        [101.6, 70.2],
        [98.6, 72.9],
        [94.6, 75.6],
        [90.2, 78.0],
        [86.0, 79.8],
        [78.6, 82.0],
        [71.8, 83.7],
        [64.3, 85.5],
        [50.0, 89.2],
        [35.4, 92.7],
        [15.9, 97.5],
        [-4.6, 102.4],
    ],
];

/// Black rails of two pipes.
const RAILS: [&[[f32; 2]]; 12] = [
    &[[-45.4, 2.6], [-39.5, 7.0], [-36.2, 9.4]],
    &[[-44.6, 1.1], [-39.3, 5.0]],
    &[[-37.6, 6.2], [-34.6, 8.3]],
    &[
        [-39.3, 5.0],
        [-36.0, 1.5],
        [-32.0, -3.5],
        [-29.4, -8.7],
        [-27.6, -14.2],
    ],
    &[[-37.6, 6.2], [-34.2, 2.7], [-30.0, -0.7]],
    &[[-28.0, -6.2], [-25.6, -13.9], [-21.6, -12.6]],
    &[[-31.3, -19.8], [-27.6, -16.8], [-27.6, -14.2]],
    &[[-30.4, -21.1], [-26.4, -18.0], [-25.2, -21.6]],
    &[[-25.4, -15.8], [-20.8, -14.7]],
    &[[-25.2, -21.6], [-25.2, -30.0], [-26.8, -37.6]],
    &[
        [-25.4, -15.8],
        [-23.4, -21.2],
        [-23.2, -30.0],
        [-24.6, -37.4],
    ],
    &[
        [-60.0, 47.2],
        [-55.0, 42.6],
        [-51.0, 36.4],
        [-48.6, 30.0],
        [-46.6, 21.4],
        [-44.0, 14.6],
        [-39.6, 7.2],
    ],
];

/// Walls between the bus lanes and the land above, which lies to the right.
const WALLS: [&[[f32; 2]]; 2] = [
    &[
        [-83.0, 79.0],
        [-70.0, 65.5],
        [-60.5, 55.2],
        [-52.0, 45.8],
        [-45.0, 35.4],
        [-41.2, 27.4],
        [-39.0, 23.6],
    ],
    &[
        [-13.6, -14.4],
        [-8.6, -20.6],
        [-3.8, -26.6],
        [0.3, -32.1],
        [2.7, -35.9],
        [6.4, -41.8],
        [9.8, -46.6],
        [13.1, -51.3],
        [18.1, -57.4],
        [23.1, -61.6],
    ],
];

/// Black fence along the lot of Louisville, and along the ramp.
const FENCES: [&[[f32; 2]]; 3] = [
    &[[-12.0, 117.6], [2.0, 115.3], [31.6, 110.2]],
    &[[39.6, 109.0], [56.0, 105.8], [73.4, 102.2]],
    &[
        [-76.0, 133.4],
        [-61.0, 127.4],
        [-49.7, 122.8],
        [-36.0, 118.4],
        [-24.6, 115.0],
    ],
];

const LAMPS: [[f32; 2]; 13] = [
    [-38.2, 19.8],
    [-31.4, -3.6],
    [-17.4, -14.6],
    [-46.8, 31.2],
    [2.6, 110.2],
    [13.4, 108.3],
    [26.0, 106.2],
    [38.4, 104.6],
    [48.8, 101.4],
    [70.8, 97.0],
    [-90.4, 56.6],
    [-93.9, 49.2],
    [-22.4, 118.6],
];

/// Benches, with the way they face.
const BENCHES: [([f32; 2], f32); 4] = [
    ([-39.0, 16.0], 0.56),
    ([-37.8, 13.8], 0.56),
    ([42.6, 103.5], -1.82),
    ([45.2, 102.9], -1.82),
];
const BINS: [[f32; 2]; 5] = [
    [-24.9, -1.9],
    [-22.6, 1.2],
    [49.2, 100.6],
    [71.0, 95.0],
    [-84.6, 50.6],
];

/// Posts with the letters of the gates.
const FLAGS: [(&str, [f32; 2]); 5] = [
    ("19775", [-17.1, -9.2]),
    ("34655", [-29.3, 10.0]),
    ("33738", [-92.6, 48.2]),
    ("19732", [40.8, 99.7]),
    ("34656", [57.0, 96.1]),
];

/// Buildings of the map which the model draws: middles.
const BUILT: [[f32; 2]; 3] = [[-16.8, -31.5], [-102.5, 53.0], [-47.7, 129.0]];

/// Open land between the bus lanes and the ramps, which the survey takes for
/// pavement in part.  The outlines reach into the lanes of the ramps.
const LAND: [&[[f32; 2]]; 2] = [
    &[
        [-60.0, 70.0],
        [-40.0, 45.0],
        [-26.6, 25.0],
        [-14.8, 5.0],
        [-4.0, -13.0],
        [8.0, -32.0],
        [20.0, -48.0],
        [38.0, -37.0],
        [26.0, -21.0],
        [14.0, -2.0],
        [3.0, 16.0],
        [-8.6, 36.0],
        [-22.0, 56.0],
        [-42.0, 81.0],
    ],
    &[
        [-2.0, 98.5],
        [20.0, 95.3],
        [42.0, 91.5],
        [60.0, 86.7],
        [80.0, 81.0],
        [95.0, 77.0],
        [91.0, 63.0],
        [56.0, 73.0],
        [18.0, 82.0],
        [-2.0, 85.0],
    ],
];

/// Where the map's props make way.
const STAGES: [[[f32; 2]; 2]; 3] = [
    [[-47.5, -22.0], [-13.0, 30.0]],
    [[-26.0, 88.0], [88.0, 116.0]],
    [[-108.0, 38.0], [-68.0, 64.0]],
];

pub(super) fn covers(b: &Building) -> bool {
    let c = centroid(&kit::ring(&b.footprint.outer));
    b.height < 7.0 && BUILT.iter().any(|&p| PLAN.world(p).distance(c) < 1.5)
}

/// Whether the model furnishes the ground at `p`.
pub(crate) fn staged(p: Vec2) -> bool {
    let q = PLAN.plan(p);
    let inside =
        |[lo, hi]: &[[f32; 2]; 2]| q.cmpge(Vec2::from(*lo)).all() && q.cmple(Vec2::from(*hi)).all();
    STAGES.iter().any(inside)
}

/// Whether the model has what the map put in the station.
pub(crate) fn replaces(p: &Prop) -> bool {
    let at = Vec2::new(p.pos[0], p.pos[1]);
    let q = PLAN.plan(at);
    let staged = staged(at);
    match p.kind {
        // The feed has Gate C at an island of the lot.
        PropKind::BusShelter => staged || q.distance(Vec2::new(-84.0, 34.8)) < 4.0,
        PropKind::StreetLight | PropKind::Bench | PropKind::TrashCan | PropKind::BikeRack => staged,
        PropKind::Tree { .. } => bare(at),
        _ => false,
    }
}

/// Whether paving or rock lies where the map may have open land.
pub(crate) fn bare(p: Vec2) -> bool {
    let q = PLAN.plan(p);
    let inside = |quad: &Quad| contains(&quad.map(Vec2::from), q);
    let cage = q.distance(Vec2::from(BUILT[0])) < 4.5 || q.distance(Vec2::from(BUILT[2])) < 4.5;
    q.abs().max_element() < 150.0 && (cage || SLABS.iter().chain(&ROCKS).chain(&BRICKS).any(inside))
}

/// Whether `p` lies on open land beside the bus lanes.
pub(crate) fn open(p: Vec2) -> bool {
    let q = PLAN.plan(p);
    q.abs().max_element() < 110.0 && LAND.iter().any(|l| contains(&kit::ring(l), q))
}

/// Where the post with a gate's letter stands.
pub(super) fn flag(stop: &str) -> Option<Vec2> {
    let flag = FLAGS.iter().find(|f| f.0 == stop)?;
    Some(PLAN.world(flag.1))
}

fn here(tile: TileId, p: [f32; 2]) -> bool {
    TileId::containing(PLAN.world(p).as_dvec2()) == tile
}

fn near(tile: TileId) -> bool {
    [[-60.0, 40.0], [60.0, 90.0]].iter().any(|&p| here(tile, p))
}

fn middle(points: &[[f32; 2]]) -> [f32; 2] {
    let sum: Vec2 = points.iter().map(|&p| Vec2::from(p)).sum();
    (sum / points.len() as f32).into()
}

pub(super) fn solids(tile: TileId, ground: impl Fn(Vec2, f32) -> f32) -> Vec<Obstacle> {
    if !near(tile) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut run = |line: &[[f32; 2]], radius: f32, tall: f32| {
        for w in line.windows(2) {
            if here(tile, middle(w)) {
                let [a, b] = [w[0], w[1]].map(|p| PLAN.world(p));
                let z = [a, b].map(|p| ground(p, PLAN.ground));
                let z = [z[0].min(z[1]) - 0.3, z[0].max(z[1]) + tall];
                out.push(super::solid(a, b, radius, z));
            }
        }
    };
    for line in RAILS {
        run(line, 0.04, 1.05);
    }
    for line in WALLS {
        run(line, 0.15, 1.5);
    }
    for line in FENCES {
        run(line, 0.05, 1.8);
    }
    for corners in [cage_corners(), glass_corners()] {
        for i in 0..4 {
            // The door is on the last side.
            if i != 3 {
                run(&[corners[i], corners[(i + 1) % 4]], 0.06, 2.4);
            }
        }
    }
    let room = [
        ROOM[0],
        [ROOM[1][0], ROOM[0][1]],
        ROOM[1],
        [ROOM[0][0], ROOM[1][1]],
    ];
    for i in 0..4 {
        run(&[room[i], room[(i + 1) % 4]], 0.1, 3.4);
    }
    out
}

struct Models {
    black: Skin,
    red: Skin,
    white: Skin,
    blue: Skin,
    concrete: Skin,
}

impl Models {
    fn new(p: &Palette) -> Self {
        Self {
            black: p.painted(rgb(0x1d1f20)),
            red: p.painted(rgb(0xb02a2e)),
            white: p.painted(rgb(0xeceeee)),
            blue: p.painted(rgb(0x1f6296)),
            concrete: Skin::new(Surface::ConcreteWall.into(), rgb(0xf4ece0)),
        }
    }
}

pub(super) fn build(site: &mut Site) {
    let tile = site.input.tile.id;
    if !near(tile) {
        return;
    }
    pave(site);
    furnish(site);
    let m = Models::new(&site.lib.palette);
    for fine in [true, false] {
        edges(site, &m, fine);
        if here(tile, BUILT[0]) {
            cage(site, &m, fine);
        }
        if here(tile, BUILT[1]) {
            restroom(site, &m, fine);
            gate_c(site, &m, fine);
        }
        if here(tile, BUILT[2]) {
            glass(site, &m, fine);
        }
        if here(tile, CONSOLE) {
            console(site, &m, fine);
        }
    }
}

fn pave(site: &mut Site) {
    let tile = site.input.tile.id;
    let slab = (Skin::new(Surface::Sidewalk.into(), rgb(0xfff4e2)), 1.0);
    let brick = (Skin::new(Surface::Sidewalk.into(), rgb(0xdb9f90)), 0.65);
    let rock = (Skin::new(Surface::Ballast.into(), rgb(0xf6dcb6)), 1.0);
    let white = (site.lib.palette.flat(rgb(0xdedcd4)), 1.0);
    for (quads, skin, lift) in [
        (&SLABS[..], slab, 0.03),
        (&BRICKS[..], brick, 0.035),
        (&ROCKS[..], rock, 0.05),
    ] {
        for q in quads.iter().filter(|q| here(tile, middle(&q[..]))) {
            lay(
                site,
                skin,
                upward(q.map(|p| PLAN.world(p))),
                lift,
                PLAN.ground,
            );
        }
    }
    for (at, heading) in BARS {
        if here(tile, at) {
            let (o, along) = (PLAN.world(at), Vec2::from_angle(heading));
            let (u, v) = (along * 1.35, along.perp() * 0.3);
            let bar = [o - u - v, o + u - v, o + u + v, o - u + v];
            lay(site, white, bar, 0.045, PLAN.ground);
        }
    }
    let yellow = (site.lib.palette.flat(rgb(0xc99a3a)), 1.0);
    for w in YELLOW.iter().flat_map(|l| l.windows(2)) {
        if here(tile, middle(w)) {
            let [a, b] = [w[0], w[1]].map(|p| PLAN.world(p));
            let side = (b - a).normalize().perp() * 0.06;
            let line = [a - side, b - side, b + side, a + side];
            lay(site, yellow, line, 0.03, PLAN.ground);
        }
    }
    // Cobbles which rise from the beds.
    for q in ROCKS.iter().filter(|q| here(tile, middle(&q[..]))) {
        let mut r = Rng::at(q[0][0], q[0][1]);
        let [a, b, c, d] = q.map(Vec2::from);
        let count = (kit::area(&[a, b, c, d]).abs() * 1.6) as u32;
        for _ in 0..count.min(90) {
            let (u, v) = (r.range(0.04, 0.96), r.range(0.04, 0.96));
            let at = PLAN.foot(site, a.lerp(b, u).lerp(d.lerp(c, u), v).into());
            let size = r.range(0.06, 0.16);
            let skin = Skin::new(Surface::Rock.into(), rgb(0xf0d4ae)).shaded(r.range(0.7, 1.05));
            let profile = [(size, 0.0), (size * 0.85, size * 0.5), (0.0, size * 0.75)];
            site.near.lathe(skin, at, &profile, 6);
        }
    }
}

/// The corners in the order which faces up.
fn upward(q: [Vec2; 4]) -> [Vec2; 4] {
    if (q[2] - q[0]).perp_dot(q[3] - q[1]) > 0.0 {
        q
    } else {
        [q[3], q[2], q[1], q[0]]
    }
}

fn furnish(site: &mut Site) {
    let tile = site.input.tile.id;
    let lamp = Item::Platform {
        color: 0x25_2728,
        head: PlatformHead::Boxes,
    };
    for p in LAMPS {
        if here(tile, p) {
            let at = PLAN.stand(site, p);
            crate::props::lamp_post(site, lamp, at, 0.0);
        }
    }
    for (p, heading) in BENCHES {
        if here(tile, p) {
            let at = PLAN.stand(site, p);
            site.add(Item::Bench, at, heading);
        }
    }
    for p in BINS {
        if here(tile, p) {
            let at = PLAN.stand(site, p);
            site.add(Item::TrashCan, at, 0.0);
        }
    }
    // Racks inside the shelters.
    let [w, n, e, s] = cage_corners().map(Vec2::from);
    let [a, b, c, d] = glass_corners().map(Vec2::from);
    for (q, heading) in [([w, n, e, s], 0.545), ([a, b, c, d], -0.446)] {
        for i in 0..6 {
            let t = 0.2 + 0.12 * i as f32;
            let p = q[0].lerp(q[1], t).lerp(q[3].lerp(q[2], t), 0.6);
            if here(tile, p.into()) {
                let at = PLAN.stand(site, p.into());
                site.add(Item::BikeRack, at, heading);
            }
        }
    }
}

/// Rails, walls, and fences.
fn edges(site: &mut Site, m: &Models, fine: bool) {
    let tile = site.input.tile.id;
    let rail = Rail {
        skin: m.black,
        pipes: &[0.5, 1.05],
        post: 2.4,
    };
    let foot = |site: &Site, p: Vec2, up: f32| PLAN.foot(site, p.into()) + Vec3::Z * up;
    for line in RAILS {
        for w in pieces(line, 3.0).windows(2) {
            if here(tile, w[0].midpoint(w[1]).into()) {
                let ends = [w[0], w[1]].map(|p| foot(site, p, 0.0));
                let b = if fine { &mut site.near } else { &mut site.far };
                rail.draw(b, &ends, fine);
            }
        }
    }
    let above = Rail {
        skin: m.black,
        pipes: &[0.35, 0.75],
        post: 2.4,
    };
    for line in WALLS {
        let points = pieces(line, 4.0);
        let way = |i: usize| {
            let (a, b) = (
                points[i.saturating_sub(1)],
                points[(i + 1).min(points.len() - 1)],
            );
            (b - a).normalize_or(Vec2::X).perp()
        };
        let tops: Vec<Vec3> = (points.iter().enumerate())
            .map(|(i, &p)| {
                let land = foot(site, p - way(i) * 1.2, 0.3).z;
                let lane = foot(site, p + way(i) * 1.2, 0.6).z;
                foot(site, p, 0.0).with_z(land.max(lane))
            })
            .collect();
        for (w, p) in tops.windows(2).zip(points.windows(2)) {
            if here(tile, p[0].midpoint(p[1]).into()) {
                let b = if fine { &mut site.near } else { &mut site.far };
                wall(b, m.concrete, w, 0.3, 2.2);
                above.draw(b, w, fine);
            }
        }
    }
    // The fence along the ramp stands on a barrier.
    for (k, line) in FENCES.into_iter().enumerate() {
        let base = if k == 2 { 0.8 } else { 0.0 };
        for w in pieces(line, 2.4).windows(2) {
            if !here(tile, w[0].midpoint(w[1]).into()) {
                continue;
            }
            let [a, z] = [w[0], w[1]].map(|p| foot(site, p, base));
            let p = &site.lib.palette;
            let b = if fine { &mut site.near } else { &mut site.far };
            if base > 0.0 {
                wall(b, m.concrete, &[a, z], 0.3, base + 0.4);
            }
            let up = Vec3::Z;
            p.pickets(b, rgb(0x1d1f20), [a + up * 0.12, z + up * 0.12], 1.45, 0.11);
            for h in [0.25, 1.35] {
                b.tube(m.black, a + up * h, z + up * h, 0.02, 0.02, 4, false);
            }
            b.tube(m.black, a, a + up * 1.65, 0.035, 0.035, 4, true);
        }
    }
}

/// Points along a line, at most `step` meters apart.
fn pieces(line: &[[f32; 2]], step: f32) -> Vec<Vec2> {
    let line: Vec<Vec2> = line.iter().map(|&p| p.into()).collect();
    let mut out = vec![line[0]];
    for w in line.windows(2) {
        let n = (w[0].distance(w[1]) / step).ceil() as usize;
        out.extend((1..=n).map(|i| w[0].lerp(w[1], i as f32 / n as f32)));
    }
    out
}

/// Corners of the shelter for bikes in Superior: the west, north, east, and south
/// ones.
fn cage_corners() -> [[f32; 2]; 4] {
    [
        [-20.8, -30.7],
        [-15.7, -27.6],
        [-12.8, -32.4],
        [-17.9, -35.4],
    ]
}

/// Cage with a banner toward the platforms.
fn cage(site: &mut Site, m: &Models, fine: bool) {
    let [west, north, ..] = cage_corners().map(Vec2::from);
    let w = west.distance(north);
    let x = (north - west) / w;
    let plan = Plan {
        origin: PLAN.world(north.into()),
        x,
        y: x.perp(),
        ground: PLAN.ground,
    };
    let q = plan.cage(site, [0.0; 2], [w, 5.6], [3.55, 3.05], fine);
    let steel = crate::props::galvanized();
    let p = &site.lib.palette;
    let b = if fine { &mut site.near } else { &mut site.far };
    let f = Frame::wall(q[0], q[1]);
    // Slats fill the gap below the roof.
    for i in 0..4 {
        let v = 2.5 + 0.22 * i as f32;
        let end = (w * (3.5 - v) / 0.5).min(w);
        if end > 0.5 {
            b.bar(steel, &f, 0.0, end, v, v + 0.09, 0.0, 0.03, skip::BACK);
        }
    }
    b.rect(m.blue, &f, 0.0, w, 1.72, 2.36, 0.045);
    b.rect(m.blue, &f.flipped(), -w, 0.0, 1.72, 2.36, -0.035);
    mountains(b, p, &f, [0.0, w], 1.72, 0.05);
    if fine {
        let t = Text::new(Font::Sans, 0.25, WHITE).align(Align::Left);
        let title = "EB US 36 & McCaslin | Superior";
        p.label_within(b, &f.moved(0.25, 2.0, 0.055), title, &t, w - 1.25);
        badge(b, p, &f.moved(w - 0.55, 2.06, 0.055), 0.2);
    }
}

/// Dark mountains along the foot of a banner.
fn mountains(b: &mut Builder, p: &Palette, f: &Frame, [u0, u1]: [f32; 2], v: f32, d: f32) {
    let dark = p.painted(rgb(0x163f66));
    let mut r = Rng::new(36);
    let (mut u, mut high) = (u0, 0.1);
    while u < u1 - 0.05 {
        let next = (u + r.range(0.3, 0.6)).min(u1);
        let to = r.range(0.04, 0.17);
        let shape = [[u, v], [next, v], [next, v + to], [u, v + high]].map(Vec2::from);
        face(b, dark, &f.moved(0.0, 0.0, d), &shape);
        (u, high) = (next, to);
    }
}

/// Badge with a bike and a bus: the frame's origin is the middle.
fn badge(b: &mut Builder, p: &Palette, f: &Frame, half: f32) {
    let red = p.painted(rgb(0xc02a36));
    let white = p.painted(WHITE);
    b.rect(white, f, -half, half, -half, half, 0.0);
    let s = half * 0.94;
    b.rect(red, f, -s, -0.02 * half, -s, s, 0.003);
    b.rect(red, f, 0.02 * half, s, -s, s, 0.003);
    for (u, v) in [(-0.5, -0.42), (-0.5, 0.3)] {
        let c = [u * half, v * half];
        ring(b, white, f, c, [0.26 * half, 0.18 * half], 0.006);
    }
    b.rect(
        white,
        f,
        0.2 * half,
        0.8 * half,
        -0.5 * half,
        0.6 * half,
        0.006,
    );
    b.rect(red, f, 0.28 * half, 0.72 * half, 0.0, 0.42 * half, 0.009);
}

/// Corners of the shelter for bikes in Louisville, counterclockwise from the
/// west along the highway.
fn glass_corners() -> [[f32; 2]; 4] {
    [
        [-51.4, 127.9],
        [-46.3, 125.5],
        [-44.1, 130.2],
        [-49.0, 132.6],
    ]
}

/// White frame with panes above and blue panels below, under a low gable.
fn glass(site: &mut Site, m: &Models, fine: bool) {
    const EAVE: f32 = 2.75;
    const RIDGE: f32 = 3.4;
    let feet = glass_corners().map(|p| PLAN.foot(site, p));
    let z = feet.iter().map(|f| f.z).fold(f32::MIN, f32::max) + 0.03;
    let q = feet.map(|f| f.with_z(z));
    let p = &site.lib.palette;
    let mesh = Skin::new(p.chain_link, rgb(0xe4e8ea));
    let b = if fine { &mut site.near } else { &mut site.far };
    for i in 0..4 {
        let f = Frame::wall(q[i], q[(i + 1) % 4]);
        let len = q[i].distance(q[(i + 1) % 4]);
        let n = 7;
        for k in 0..=n {
            let u = len * k as f32 / n as f32;
            b.bar(
                m.white,
                &f,
                u - 0.05,
                u + 0.05,
                -0.3,
                EAVE,
                -0.1,
                0.0,
                skip::CAPS,
            );
        }
        for v in [0.1, 1.0, 2.2] {
            b.bar(m.white, &f, 0.0, len, v, v + 0.08, -0.1, 0.0, skip::ENDS);
        }
        b.bar(
            m.white,
            &f,
            0.0,
            len,
            EAVE - 0.14,
            EAVE,
            -0.1,
            0.02,
            skip::ENDS,
        );
        for k in 0..n {
            let (u0, u1) = (len * k as f32 / n as f32, len * (k + 1) as f32 / n as f32);
            // Mesh at the ends lets air through.
            if k == 0 || k == n - 1 {
                b.rect(mesh, &f, u0, u1, 0.1, 2.25, -0.05);
                continue;
            }
            b.rect(p.clear, &f, u0, u1, 1.05, 2.25, -0.05);
            let panel = p.painted(rgb(0x2b4a68));
            b.rect(panel, &f, u0 + 0.05, u1 - 0.05, 0.18, 1.0, -0.03);
            b.rect(panel, &f.flipped(), -u1 + 0.05, -u0 - 0.05, 0.18, 1.0, 0.04);
        }
    }
    // The ridge runs along the highway.
    let up = Vec3::Z;
    let (out, over) = (
        (q[1] - q[0]).normalize() * 0.35,
        (q[3] - q[0]).normalize() * 0.35,
    );
    let ends = [q[0].midpoint(q[3]) - out, q[1].midpoint(q[2]) + out].map(|p| p + up * RIDGE);
    let low = EAVE - 0.02;
    let near = [q[0] - out - over, q[1] + out - over].map(|p| p + up * low);
    let far = [q[2] + out + over, q[3] - out + over].map(|p| p + up * low);
    let roof = Skin::new(Surface::MetalCorrugated.into(), rgb(0xfafcfc));
    for r in [
        [near[0], near[1], ends[1], ends[0]],
        [far[0], far[1], ends[0], ends[1]],
    ] {
        b.quad(roof, r);
        b.quad(
            roof.shaded(0.75),
            [r[3], r[2], r[1], r[0]].map(|p| p - up * 0.05),
        );
        b.quad(m.white, [r[0] - up * 0.12, r[1] - up * 0.12, r[1], r[0]]);
    }
    // Struts below the gables.
    for (a, z, top) in [(q[1], q[2], ends[1] - out), (q[3], q[0], ends[0] + out)] {
        let f = Frame::wall(a, z);
        let half = a.distance(z) / 2.0;
        let peak = top.z - a.z;
        for k in 0..=8 {
            let u = half * 2.0 * k as f32 / 8.0;
            let v = EAVE + (peak - EAVE) * (1.0 - (u - half).abs() / half) - 0.04;
            b.bar(
                m.white,
                &f,
                u - 0.03,
                u + 0.03,
                EAVE - 0.05,
                v,
                -0.06,
                0.0,
                0,
            );
        }
    }
    // The banner faces the lot.
    let f = Frame::wall(q[2], q[3]);
    let len = q[2].distance(q[3]);
    let (u0, u1) = (0.55, len - 0.4);
    b.rect(m.blue, &f, u0, u1, 1.95, 2.72, 0.03);
    if fine {
        let t = Text::new(Font::Sans, 0.24, WHITE).align(Align::Left);
        let title = "WB US 36 & McCaslin | Louisville";
        p.label_within(
            b,
            &f.moved(u0 + 0.12, 2.42, 0.036),
            title,
            &t,
            u1 - u0 - 0.24,
        );
        p.label_within(
            b,
            &f.moved(u0 + 0.12, 2.08, 0.036),
            "Bike-n-Ride Shelter",
            &t,
            2.6,
        );
        badge(b, p, &f.moved(u1 - 0.9, 2.17, 0.036), 0.15);
        let at = q[0].midpoint(q[2]).as_dvec3() + site.origin + glam::DVec3::Z * 2.6;
        site.light(Light::point(at, kelvin(4000.0), 260.0, 9.0));
    }
}

/// Southwest and northeast corners of the operators' restroom.
const ROOM: [[f32; 2]; 2] = [[-104.4, 50.7], [-100.7, 55.4]];

fn restroom(site: &mut Site, m: &Models, fine: bool) {
    const TOP: f32 = 3.35;
    let [lo, hi] = ROOM;
    let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
    let feet = corners.map(|p| PLAN.foot(site, p));
    let z = feet.iter().map(|f| f.z).fold(f32::MIN, f32::max);
    let low = feet.iter().map(|f| f.z).fold(f32::MAX, f32::min) - z - 0.3;
    let q = feet.map(|f| f.with_z(z));
    let p = &site.lib.palette;
    let block = Skin::new(Surface::ConcreteBlock.into(), rgb(0xf0dcc0));
    let green = p.painted(rgb(0x4c7a72));
    let b = if fine { &mut site.near } else { &mut site.far };
    for i in 0..4 {
        let f = Frame::wall(q[i], q[(i + 1) % 4]);
        let len = q[i].distance(q[(i + 1) % 4]);
        b.soiled(block, &f, [0.0, len, low, TOP - 0.3], 0.0);
        b.bar(green, &f, -0.12, len + 0.12, TOP - 0.3, TOP, -0.2, 0.12, 0);
    }
    b.quad(p.flat(rgb(0x5a5c60)), q.map(|p| p + Vec3::Z * (TOP - 0.05)));
    // The door faces the plaza.
    let f = Frame::wall(q[1], q[2]);
    b.rect(green, &f, 1.2, 2.2, 0.0, 2.15, 0.02);
    if fine {
        b.bar(m.black, &f, 1.32, 1.38, 0.95, 1.1, 0.02, 0.08, 0);
        b.bar(
            p.lamp(Lamp::Ceiling),
            &f,
            1.55,
            1.85,
            2.35,
            2.5,
            0.0,
            0.12,
            0,
        );
    }
}

/// Shelter with a clear roof at Gate C.
fn gate_c(site: &mut Site, m: &Models, fine: bool) {
    const HALF: f32 = 2.75;
    let o = PLAN.foot(site, [-88.7, 52.5]);
    let f = Frame::facing(o, -FRAC_PI_2);
    let p = &site.lib.palette;
    let frame = p.painted(rgb(0x3a4a48));
    let b = if fine { &mut site.near } else { &mut site.far };
    let top = |d: f32| 2.35 + 0.32 * (1.0 - ((d - 0.8) / 1.0).powi(2)).max(0.0);
    let posts = 4;
    for k in 0..=posts {
        let u = HALF * (2.0 * k as f32 / posts as f32 - 1.0);
        for d in [0.0, 1.5] {
            b.bar(
                frame,
                &f,
                u - 0.04,
                u + 0.04,
                0.0,
                top(d),
                d - 0.04,
                d + 0.04,
                skip::CAPS,
            );
        }
        let arc = [-0.1, 0.35, 0.8, 1.25, 1.7].map(|d| f.at(u, top(d), d));
        b.pipe(frame, &arc, 0.03, 5);
        if k < posts {
            let (u0, u1) = (u + 0.04, u + HALF * 2.0 / posts as f32 - 0.04);
            b.rect(p.clear, &f, u0, u1, 0.2, 2.25, 0.0);
            for v in [0.15, 1.2, 2.25] {
                b.bar(frame, &f, u0, u1, v, v + 0.05, -0.03, 0.03, skip::ENDS);
            }
            for d in [[-0.1, 0.35], [0.35, 0.8], [0.8, 1.25], [1.25, 1.7]] {
                let [a, z] = d.map(|d| (top(d) + 0.03, d));
                let q = [
                    f.at(u, z.0, z.1),
                    f.at(u1 + 0.04, z.0, z.1),
                    f.at(u1 + 0.04, a.0, a.1),
                    f.at(u, a.0, a.1),
                ];
                b.quad(p.frosted, q);
            }
        }
    }
    for side in [-1.0, 1.0] {
        let end = Frame {
            o: f.at(HALF * side, 0.0, 0.75),
            ..f.turned(FRAC_PI_2)
        };
        b.rect(p.clear, &end, -0.7, 0.2, 0.2, 2.2, 0.0);
    }
    b.bar(m.black, &f, -1.2, 1.2, 0.42, 0.47, 0.15, 0.55, 0);
    for u in [-1.0, 1.0] {
        b.bar(m.black, &f, u - 0.03, u + 0.03, 0.0, 0.42, 0.2, 0.5, 0);
    }
    if fine {
        let at = f.at(0.0, 2.3, 0.7).as_dvec3() + site.origin;
        site.light(Light::point(at, kelvin(4000.0), 240.0, 9.0));
    }
}

/// The red cabinet at the end of the canopy of gates D and E.
const CONSOLE: [f32; 2] = [50.6, 101.4];

fn console(site: &mut Site, m: &Models, fine: bool) {
    let o = PLAN.foot(site, CONSOLE);
    let f = Frame::facing(o, PI + 1.32);
    let p = &site.lib.palette;
    let b = if fine { &mut site.near } else { &mut site.far };
    b.bar(m.red, &f, -0.45, 0.45, 0.05, 1.9, -0.3, 0.3, 0);
    b.rect(p.painted(rgb(0xb9bcbc)), &f, -0.34, 0.34, 0.8, 1.55, 0.306);
    if fine {
        p.logo(b, &f.moved(0.0, 1.72, 0.306), Logo::OlderWhite, 0.14);
    }
}
