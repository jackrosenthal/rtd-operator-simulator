//! The Platte Division, after RTD's drawing, the photos and the plan in the
//! Facilities Transition Blueprint, and aerial photos from 2022.
//!
//! Tables count meters along the wall with the lanes' doors, from the west corner
//! of the parking hall, and from that wall toward Ringsby Court.

use std::borrow::Cow;
use std::sync::LazyLock;

use glam::{Vec2, Vec3};
use rtd_core::garages::{Garage, garage};
use rtd_core::geo::TileId;
use rtd_core::world::Building;
use rtd_render::Surface;
use rtd_world::Obstacle;

use super::hall::{Block, Door, Hall, Leaf, Place, SKY, home};
use crate::kit::{Builder, Color, Frame, Skin, bounding_box, contains, rgb, ring};
use crate::palette::{Align, Font, Palette, Text};
use crate::props::Site;
use crate::stations::solid;

const BLOCK: Color = rgb(0xa8957f);
const YELLOW: Color = rgb(0xd8b638);
const RUST: Color = rgb(0x6d3029);
const TOP: f32 = 8.3;
const CEILING: f32 = 6.4;
/// Length and depth of the parking hall.
const SIZE: [f32; 2] = [154.6, 100.8];

/// Where the openings to the yard begin, how many there are, and the step.
const BAYS: (f32, usize, f32) = (0.87, 13, 7.26);
/// Curbs with columns: the first, how many, and the step.
const CURBS: (f32, usize, f32) = (22.65, 6, 21.78);
/// Both parts of a curb, on either side of the aisle.
const PARTS: [[f32; 2]; 2] = [[7.0, 37.3], [43.9, 81.7]];
const COLUMNS: [f32; 11] = [
    7.5, 14.7, 23.5, 30.7, 36.7, 44.3, 52.5, 59.7, 65.0, 72.3, 79.5,
];
/// Columns between the repair bays.
const SHOP_COLUMNS: [[f32; 2]; 8] = [
    [-95.0, -12.2],
    [-95.0, -6.1],
    [-73.4, -12.2],
    [-73.4, -6.1],
    [-73.4, 6.1],
    [-73.4, 55.2],
    [-73.4, 61.3],
    [-73.4, 67.4],
];

/// Repair bays along 31st Street: the first, how many, and the step.
const SHOPS: (f32, usize, f32) = (3.0, 12, 6.12);
/// The long bays at the end toward the yard.
const LONG: [f32; 3] = [-15.4, -9.0, -2.7];
/// Bays with a door toward the court.
const COURT: [f32; 5] = [52.0, 58.0, 64.2, 70.4, 77.3];
/// Middles of the lanes for washing and fuel.
const WASH: [f32; 3] = [-26.25, -20.6, -14.95];

const WALLS: [[[f32; 2]; 2]; 9] = [
    [[0.0, 0.0], [0.0, 49.3]],
    [[-6.5, 0.0], [-6.5, 49.3]],
    [[-29.5, 12.4], [-29.5, 42.7]],
    [[-50.5, 0.9], [-50.5, 12.4]],
    [[-50.5, 40.1], [-50.5, 42.7]],
    [[-95.6, 0.9], [-50.5, 0.9]],
    [[-95.6, 49.0], [-72.9, 49.0]],
    [[-95.6, 73.3], [-50.5, 73.3]],
    [[-87.3, 81.2], [-50.5, 81.2]],
];
/// West, north, east, and south edges, as on the plan.
const ROOMS: [[f32; 4]; 5] = [
    [-72.9, 12.4, -40.7, 40.1],
    [-72.9, 42.7, -50.6, 49.6],
    [-34.4, 30.8, -29.5, 39.7],
    [-9.2, 18.4, -6.5, 29.9],
    [-11.9, 51.2, -6.6, 55.2],
];

/// Machines on the roof: middle and size.
const MACHINES: [([f32; 2], [f32; 2]); 19] = [
    ([125.8, 23.8], [6.6, 5.8]),
    ([81.9, 24.3], [6.6, 5.8]),
    ([38.2, 24.4], [6.6, 5.8]),
    ([118.5, 60.4], [6.6, 5.8]),
    ([74.8, 60.9], [6.6, 5.8]),
    ([30.7, 61.3], [6.6, 5.8]),
    ([150.3, 26.1], [3.4, 5.6]),
    ([150.4, 69.9], [3.4, 5.6]),
    ([107.4, 93.5], [5.6, 3.4]),
    ([48.7, 94.1], [5.6, 3.4]),
    ([-75.3, -0.8], [3.2, 7.6]),
    ([-70.4, 8.1], [3.2, 7.0]),
    ([-74.9, 31.4], [3.4, 7.8]),
    ([-50.7, 29.7], [3.0, 6.4]),
    ([-71.6, 60.2], [6.8, 3.6]),
    ([-9.6, 32.1], [3.0, 6.2]),
    ([-11.1, 14.4], [6.0, 5.0]),
    ([-75.0, 76.5], [3.0, 5.0]),
    ([-72.8, 84.2], [6.0, 2.6]),
];
const VENTS: [[f32; 2]; 27] = [
    [143.1, 12.6],
    [142.4, 33.7],
    [120.8, 12.9],
    [145.8, 46.8],
    [121.4, 33.7],
    [123.8, 47.1],
    [99.4, 14.0],
    [99.4, 33.9],
    [102.5, 47.2],
    [140.2, 74.9],
    [77.0, 17.0],
    [119.3, 75.0],
    [77.5, 34.0],
    [83.8, 51.4],
    [97.7, 75.2],
    [55.0, 17.3],
    [56.2, 34.6],
    [58.6, 48.0],
    [75.8, 75.6],
    [33.5, 17.4],
    [34.2, 34.8],
    [38.1, 50.4],
    [54.0, 75.7],
    [14.9, 48.8],
    [31.7, 76.0],
    [4.9, 9.4],
    [3.8, 82.1],
];

/// The roof over the outdoor lanes, which run north to south: the west and the
/// east edge, the north of the front edge at the west, and the front edge's rise
/// per meter east.
const CANOPY: [f32; 4] = [1202.6, 1341.0, 1911.6, 0.9676];
/// Across the canopy from the front edge: the ridge and the back edge.
const RIDGE: f32 = 12.9;
const BACK: f32 = 42.1;
/// Heights of the front edge, both sides of the ridge, and the back edge.
const EAVES: [f32; 4] = [5.9, 7.5, 8.5, 5.9];
/// Lines of columns, between groups of three lanes.
const LINES: [f32; 12] = [
    1205.75, 1217.3, 1228.9, 1240.45, 1252.0, 1263.5, 1282.1, 1293.7, 1305.2, 1316.9, 1328.5,
    1340.0,
];
const DIVIDER: f32 = 1272.8;

fn plan() -> &'static Garage {
    garage("platte").expect("Platte is in garages.toml")
}

/// The west corner of the parking hall, and the direction of the yard's wall.
fn corner() -> (Vec2, f32) {
    let [north, shop] = [0, 1].map(|i| plan().hall[i].as_vec2());
    let d = (north - shop).normalize();
    (north - d * SIZE[0], d.to_angle())
}

fn world([along, deep]: [f32; 2]) -> Vec2 {
    let (o, angle) = corner();
    o + Vec2::from_angle(angle).rotate(Vec2::new(along, -deep))
}

/// The place as [`Place`] counts.
fn at([along, deep]: [f32; 2]) -> [f32; 2] {
    [along, -deep]
}

fn rect([a, b, c, d]: [f32; 4]) -> [f32; 4] {
    [a, -d, c, -b]
}

fn steps((first, n, step): (f32, usize, f32)) -> impl Iterator<Item = f32> {
    (0..n).map(move |i| first + step * i as f32)
}

pub(super) fn hall() -> &'static Hall {
    static HALL: LazyLock<Hall> = LazyLock::new(|| {
        /// Half of a door of a repair bay.
        const HALF: f32 = 2.1;
        let g = plan();
        let door = |a: [f32; 2], b: [f32; 2], height, leaf, arched| Door {
            jambs: [world(a), world(b)],
            height,
            leaf,
            hood: false,
            arched,
        };
        let mut doors: Vec<Door> = steps(BAYS)
            .map(|x| {
                let [a, b] = [x + 0.3, x + BAYS.2 - 0.3];
                door([a, 0.0], [b, 0.0], 5.2, Leaf::Up, false)
            })
            .collect();
        doors.push(door([146.4, 0.0], [153.0, 0.0], 4.8, Leaf::Shut, false));
        doors.push(door([0.3, 94.3], [6.55, 100.5], 4.8, Leaf::Up, false));
        doors.push(door([154.6, 88.4], [154.6, 93.1], 4.8, Leaf::Shut, false));
        for x in WASH {
            for y in [0.0, 55.5] {
                doors.push(door([x - HALF, y], [x + HALF, y], 4.6, Leaf::Up, false));
            }
        }
        let bay = |x: f32, y: f32, leaf| door([x, y - HALF], [x, y + HALF], 4.7, leaf, true);
        for y in LONG {
            doors.push(bay(-100.4, y, Leaf::Up));
            doors.push(bay(-50.5, y, Leaf::Up));
        }
        doors.extend(steps(SHOPS).map(|y| bay(-95.6, y, Leaf::Up)));
        doors.push(bay(-95.6, 77.3, Leaf::Shut));
        doors.extend(COURT.map(|y| bay(-50.5, y, Leaf::Shut)));
        let columns = steps(CURBS).flat_map(|x| COLUMNS.map(move |y| [x, y]));
        Hall {
            floor: g.floor as f32,
            blocks: vec![Block {
                ring: Cow::Owned(g.hall.iter().map(|p| p.as_vec2().to_array()).collect()),
                top: TOP,
                ceiling: CEILING,
            }],
            wall: Skin::new(Surface::ConcreteBlock.into(), BLOCK),
            inner: Skin::new(Surface::BrickPainted.into(), rgb(0xcbbfab)),
            ceiling: rgb(0x2f2c29),
            trim: rgb(0xb7a893),
            ribs: f32::INFINITY,
            doors,
            columns: columns.chain(SHOP_COLUMNS).map(world).collect(),
            stripe: None,
            cones: false,
            skylights: Vec::new(),
        }
    });
    &HALL
}

/// The canopy's edge at `x`, `deep` meters behind the front.
fn canopy(x: f32, deep: f32) -> Vec2 {
    let [west, _, south, rise] = CANOPY;
    Vec2::new(x, south + (x - west) * rise + deep)
}

fn canopy_ring() -> [Vec2; 4] {
    let [west, east, ..] = CANOPY;
    [
        canopy(west, 0.0),
        canopy(east, 0.0),
        canopy(east, BACK),
        canopy(west, BACK),
    ]
}

fn canopy_columns() -> impl Iterator<Item = Vec2> {
    let deep = [0.6, RIDGE, BACK - 0.9];
    LINES.iter().flat_map(move |x| deep.map(|d| canopy(*x, d)))
}

/// Whether the garage's model takes the place of a building.
pub(super) fn covers(b: &Building) -> bool {
    let (c, _, _) = bounding_box(&ring(&b.footprint.outer));
    b.name.as_deref() == Some("RTD Maintenance")
        || plan().indoors(c.as_dvec2())
        || contains(&canopy_ring(), c)
}

pub(super) fn solids(tile: TileId) -> Vec<Obstacle> {
    if home(plan()) != tile {
        return Vec::new();
    }
    let mut lines: Vec<[Vec2; 2]> = WALLS.iter().map(|w| w.map(world)).collect();
    for [x0, y0, x1, y1] in ROOMS {
        let r = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(world);
        lines.extend((0..4).map(|i| [r[i], r[(i + 1) % 4]]));
    }
    let h = hall();
    let mut out = h.solids(&lines);
    let z = [h.floor - 1.0, h.floor + 6.0];
    out.extend(canopy_columns().map(|q| solid(q, q, 0.25, z)));
    let ends = [canopy(DIVIDER, 0.6), canopy(DIVIDER, BACK - 0.6)];
    out.push(solid(ends[0], ends[1], 0.15, z));
    out
}

pub(super) fn build(site: &mut Site) {
    if home(plan()) != site.input.tile.id {
        return;
    }
    let h = hall();
    let origin = site.origin.as_vec3();
    let (o, angle) = corner();
    let place = Place::new(o.extend(h.floor) - origin, angle);
    let surface = site.input.surface;
    let ground = |q: Vec2| {
        let hit = surface.at(q.as_dvec2(), h.floor.into(), 3.0);
        hit.map_or(h.floor, |g| g.z as f32)
    };
    let p = &site.lib.palette;
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        h.draw(b, p, origin, fine);
        b.shaded(SKY, |b| {
            parking(b, h, origin, p, &place);
            if fine {
                pipes(b, p, h, origin);
            }
            shop(b, p, &place);
            h.lanes(b, p, origin, plan(), [rgb(0xe9e6da), rgb(0x26241f)]);
        });
        roof(b, p, &place);
        shelter(b, p, origin, &ground, fine);
    }
    for y in [
        4.0, 12.0, 20.0, 28.0, 36.0, 44.0, 52.0, 60.0, 68.0, 76.0, 90.0,
    ] {
        h.lamps(site, world([4.0, y]), world([150.0, y]), 10.9, 3);
    }
    for x in WASH {
        h.lamps(site, world([x, 4.0]), world([x, 52.0]), 8.0, 2);
    }
    for y in LONG {
        h.lamps(site, world([-97.0, y]), world([-54.0, y]), 8.6, 3);
    }
    for x in [-91.0, -80.0] {
        h.lamps(site, world([x, 3.0]), world([x, 72.0]), 6.12, 3);
    }
}

fn parking(b: &mut Builder, h: &Hall, origin: Vec3, p: &Palette, place: &Place) {
    let curb = Skin::new(Surface::ConcreteWall.into(), rgb(0x9b9488));
    for x in steps(CURBS) {
        for [from, to] in PARTS {
            place.cuboid(b, curb, rect([x - 0.35, from, x + 0.35, to]), [0.0, 0.16]);
        }
        let girder = Skin::new(Surface::ConcreteWall.into(), rgb(0x3b3733));
        place.cuboid(
            b,
            girder,
            rect([x - 0.25, 0.4, x + 0.25, 100.4]),
            [CEILING - 0.8, CEILING],
        );
    }
    let wall = [[0.4, 100.4], [154.2, 100.4]].map(world);
    h.tees(b, origin, wall, 100.0);
    // Red feet of the columns, and tires along the wall toward Ringsby Court.
    let red = p.painted(rgb(0xb5392d));
    for x in steps(CURBS) {
        for y in COLUMNS {
            let r = rect([x - 0.24, y - 0.24, x + 0.24, y + 0.24]);
            place.cuboid(b, red, r, [0.16, 0.36]);
        }
    }
    let tire = p.painted(rgb(0x1d1d1f));
    for i in 0..18 {
        let q = at([96.0 + 1.1 * i as f32, 99.8]);
        b.tube(tire, place.at(q, 0.0), place.at(q, 0.9), 0.5, 0.5, 12, true);
    }
}

/// Sprinklers between the girders, and silver ducts over the repair bays.
fn pipes(b: &mut Builder, p: &Palette, h: &Hall, origin: Vec3) {
    let gray = p.painted(rgb(0x9a958a));
    for x in steps(CURBS) {
        for o in [-5.4, 5.4] {
            let line = [[x + o, 0.8], [x + o, 100.0]].map(world);
            h.pipe(b, gray, origin, line, 0.86, 0.04);
        }
    }
    let silver = Skin::from(p.steel);
    for [from, to] in [[1.2, 48.8], [49.2, 73.1]] {
        let line = [[-81.5, from], [-81.5, to]].map(world);
        h.pipe(b, silver, origin, line, 0.75, 0.35);
    }
    for y in [18.3, 42.8, 61.2] {
        h.pipe(
            b,
            silver,
            origin,
            [[-81.5, y], [-74.0, y]].map(world),
            0.75,
            0.18,
        );
    }
}

fn shop(b: &mut Builder, p: &Palette, place: &Place) {
    let block = Skin::new(Surface::BrickPainted.into(), rgb(0xcbbfab));
    for line in WALLS {
        place.wall(b, block, line.map(at), 0.2, CEILING);
    }
    for r in ROOMS {
        place.cuboid(b, block, rect(r), [0.0, 4.0]);
    }
    let steel = Skin::from(p.steel);
    let grate = Skin::from(Surface::MetalTread).shaded(0.5);
    let yellow = p.painted(YELLOW);
    let red = p.painted(rgb(0xa3262a));
    for y in steps(SHOPS) {
        for side in [-2.2, 2.2] {
            place.line(
                b,
                yellow,
                [[-95.0, y + side], [-76.0, y + side]].map(at),
                0.1,
                0.012,
            );
            // Mobile lifts.
            for x in [-90.5, -84.0] {
                let r = [x - 0.3, y + side - 0.25, x + 0.3, y + side + 0.25];
                place.cuboid(b, red, rect(r), [0.0, 2.3]);
            }
        }
        // Hose for exhaust.
        let q = at([-79.0, y + 1.7]);
        b.tube(
            p.painted(rgb(0x8a4a2c)),
            place.at(q, 1.2),
            place.at(q, CEILING),
            0.1,
            0.1,
            8,
            false,
        );
    }
    for y in LONG {
        for x in [[-94.0, -76.0], [-71.0, -54.0]] {
            place.sheet(b, p.void, rect([x[0], y - 0.5, x[1], y + 0.5]), 0.012);
            place.outline(
                b,
                yellow,
                rect([x[0] - 0.2, y - 0.7, x[1] + 0.2, y + 0.7]),
                0.12,
            );
        }
    }
    let brush = p.painted(rgb(0x2a62a8));
    for x in WASH {
        place.sheet(b, grate, rect([x - 0.25, 3.0, x + 0.25, 52.0]), 0.012);
        for y in [8.0, 14.0, 20.0] {
            for side in [-2.1, 2.1] {
                let r = [x + side - 0.12, y - 0.15, x + side + 0.12, y + 0.15];
                place.cuboid(b, steel, rect(r), [0.0, 4.2]);
            }
            let r = [x - 2.2, y - 0.15, x + 2.2, y + 0.15];
            place.cuboid(b, steel, rect(r), [4.0, 4.3]);
        }
        for (y, side) in [(10.5, -1.75), (12.0, 1.75), (17.0, -1.75)] {
            let q = at([x + side, y]);
            b.tube(
                brush,
                place.at(q, 0.3),
                place.at(q, 3.6),
                0.33,
                0.33,
                12,
                true,
            );
        }
        for y in [34.0, 44.0] {
            let r = [x + 2.2, y - 0.4, x + 2.65, y + 0.4];
            place.cuboid(b, p.painted(rgb(0xd9d6cc)), rect(r), [0.1, 1.9]);
        }
    }
}

fn roof(b: &mut Builder, p: &Palette, place: &Place) {
    let white = Skin::new(Surface::MetalPanel.into(), rgb(0xe9e8e4));
    for ([x, y], [w, d]) in MACHINES {
        let r = rect([x - w / 2.0, y - d / 2.0, x + w / 2.0, y + d / 2.0]);
        place.cuboid(b, white, r, [TOP - 0.3, TOP + 2.0]);
    }
    for q in VENTS {
        let q = at(q);
        b.tube(
            p.steel,
            place.at(q, TOP - 0.3),
            place.at(q, TOP + 1.0),
            0.3,
            0.4,
            8,
            true,
        );
    }
    // Beams stand above the roof over the wide aisle.
    let beam = Skin::new(Surface::ConcreteWall.into(), rgb(0xb5a48e));
    for x in steps(CURBS) {
        let r = rect([x + 0.05, 79.5, x + 0.55, 99.0]);
        place.cuboid(b, beam, r, [TOP - 0.3, TOP + 0.7]);
    }
}

/// The canopy with two slopes over the outdoor lanes.
fn shelter(b: &mut Builder, p: &Palette, origin: Vec3, ground: &impl Fn(Vec2) -> f32, fine: bool) {
    const DECK: f32 = 0.12;
    let floor = plan().floor as f32;
    let above = |q: Vec2, v: f32| q.extend(floor + v) - origin;
    let teal = Skin::new(Surface::MetalPanel.into(), rgb(0x2f7f8f));
    let under = Skin::new(Surface::MetalPanel.into(), rgb(0x9a958c));
    let rust = p.painted(RUST);
    let [west, east, ..] = CANOPY;
    let [front, low, high, back] = EAVES;
    // The upper slope reaches over the lower.
    for (d0, v0, d1, v1) in [
        (0.0, front, RIDGE + 0.2, low),
        (RIDGE - 0.3, high, BACK, back),
    ] {
        let q = [
            above(canopy(west, d0), v0),
            above(canopy(east, d0), v0),
            above(canopy(east, d1), v1),
            above(canopy(west, d1), v1),
        ];
        b.quad(teal, q);
        let down = q.map(|q| q - Vec3::Z * DECK);
        b.shaded(90, |b| b.quad(under, [down[1], down[0], down[3], down[2]]));
        for i in 0..4 {
            let (a, e) = (i, (i + 1) % 4);
            b.quad(teal, [down[a], down[e], q[e], q[a]]);
        }
    }
    let height = |d: f32| {
        if d < RIDGE {
            front + (low - front) * d / RIDGE
        } else {
            high + (back - high) * (d - RIDGE) / (BACK - RIDGE)
        }
    };
    let mut beam = |a: Vec3, e: Vec3, wide: f32, deep: f32, s: Skin| {
        let along = (e - a).normalize_or(Vec3::X);
        let side = Vec3::Z.cross(along).normalize_or(Vec3::Y) * wide / 2.0;
        let down = Vec3::Z * deep;
        let [p0, p1, p2, p3] = [a - side, a + side, e + side, e - side];
        b.shaded(100, |b| {
            b.quad(s, [p0 - down, p3 - down, p3, p0]);
            b.quad(s, [p2 - down, p1 - down, p1, p2]);
            b.quad(s, [p1 - down, p2 - down, p3 - down, p0 - down]);
            b.quad(s, [p1 - down, p0 - down, p0, p1]);
            b.quad(s, [p3 - down, p2 - down, p2, p3]);
        });
    };
    // Girders on the three lines of columns, and joists between.
    for d in [0.6, RIDGE - 0.15, RIDGE + 0.15, BACK - 0.9] {
        let v = height(d) - DECK;
        beam(
            above(canopy(west + 0.2, d), v),
            above(canopy(east - 0.2, d), v),
            0.25,
            0.6,
            rust,
        );
    }
    if fine {
        let n = ((east - west) / 1.8) as i32;
        for i in 0..n {
            let x = west + 0.9 + 1.8 * i as f32;
            for [d0, d1] in [[0.6, RIDGE - 0.1], [RIDGE + 0.1, BACK - 0.9]] {
                let [a, e] = [d0, d1].map(|d| above(canopy(x, d), height(d) - DECK));
                for drop in [0.0, 0.45] {
                    let drop = Vec3::Z * drop;
                    beam(a - drop, e - drop, 0.08, 0.06, rust);
                }
            }
        }
    }
    let concrete = Skin::new(Surface::ConcreteWall.into(), rgb(0xb8afa2));
    let yellow = p.painted(YELLOW);
    for (i, q) in canopy_columns().enumerate() {
        let d = [0.6, RIDGE, BACK - 0.9][i % 3];
        let foot = q.extend(ground(q)) - origin;
        let top = above(q, height(d) - DECK);
        b.tube(concrete, foot - Vec3::Z * 0.3, top, 0.2, 0.2, 12, false);
        b.tube(yellow, foot, foot + Vec3::Z * 1.0, 0.42, 0.26, 4, true);
    }
    // The masonry wall across.
    let block = Skin::new(Surface::ConcreteBlock.into(), rgb(0xc9b498));
    let thick = Vec3::X * 0.15;
    for [d0, d1] in [[0.6, RIDGE - 0.02], [RIDGE + 0.02, BACK - 0.6]] {
        let foot = [d0, d1].map(|d| above(canopy(DIVIDER, d), -0.5));
        let top = [d0, d1].map(|d| above(canopy(DIVIDER, d), height(d) - DECK));
        let (a, e) = (foot[0], foot[1]);
        b.quad(
            block,
            [a + thick, e + thick, top[1] + thick, top[0] + thick],
        );
        b.quad(
            block,
            [e - thick, a - thick, top[0] - thick, top[1] - thick],
        );
        for (f, t, flip) in [(foot[0], top[0], false), (foot[1], top[1], true)] {
            let s = if flip { -thick } else { thick };
            b.quad(block, [f - s, f + s, t + s, t - s]);
        }
    }
    if !fine {
        return;
    }
    let paint = p.painted(rgb(0xc9ab35));
    let text = Text::new(Font::Sans, 0.34, rgb(0x26241f)).align(Align::Center);
    let plate = p.painted(rgb(0xe9e6da));
    let rows = plan().rows.iter();
    for row in rows.filter(|r| {
        r.spot(r.lanes[0], 0)
            .is_some_and(|s| !plan().indoors(s.front))
    }) {
        for lane in row.lanes[0]..=row.lanes[1] {
            let Some(spot) = row.spot(lane, 0) else {
                continue;
            };
            let front = spot.front.as_vec2();
            for side in [-1.75, 1.75] {
                let mut d = 0.0;
                while d < 43.0 {
                    let [a, e] = [d, d + 4.3].map(|d| front + Vec2::new(side, d));
                    let [a, e] = [a, e].map(|q| q.extend(ground(q) + 0.012) - origin);
                    let wide = Vec3::X * 0.05;
                    b.quad(paint, [a - wide, a + wide, e + wide, e - wide]);
                    d += 4.3;
                }
            }
            // On the front girder, toward the yard.
            let q = canopy(front.x, 0.4);
            let f = Frame::facing(above(q, EAVES[0] - 0.62), -std::f32::consts::FRAC_PI_2);
            b.bar(plate, &f, -0.35, 0.35, -0.12, 0.44, -0.02, 0.02, 0);
            p.label(b, &f.moved(0.0, 0.02, 0.025), &lane.to_string(), &text);
        }
    }
}
