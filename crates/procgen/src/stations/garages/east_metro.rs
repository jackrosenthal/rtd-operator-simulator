//! The East Metro Division, after RTD's drawing, the photos and the plan in the
//! Facilities Transition Blueprint, and aerial photos from 2022.
//!
//! Tables count meters along the south wall and the west wall from the southwest
//! corner.

use std::borrow::Cow;
use std::sync::LazyLock;

use glam::{Vec2, Vec3};
use rtd_core::garages::{Garage, garage};
use rtd_core::geo::TileId;
use rtd_core::world::Building;
use rtd_render::Surface;
use rtd_world::Obstacle;

use super::hall::{Block, Door, Hall, Leaf, Place, SKY, home};
use crate::kit::{Builder, Color, Skin, bounding_box, polygon, rgb, ring};
use crate::palette::Palette;
use crate::props::Site;

const YELLOW: Color = rgb(0xc9ab35);
const GREEN: Color = rgb(0x3d6b5a);
/// Size of the hall.
const SIZE: [f32; 2] = [116.65, 260.4];
const TOP: f32 = 8.7;
const CEILING: f32 = 6.6;

/// The first column among the lanes, and the steps to the next.
const FIRST: [f32; 2] = [19.15, 11.5];
const PITCH: [f32; 2] = [12.5, 14.91];
const COUNT: [usize; 2] = [7, 10];
/// The other columns.
const COLUMNS: [[f32; 2]; 37] = [
    [15.8, 249.3],
    [24.2, 249.3],
    [32.6, 249.3],
    [41.0, 249.2],
    [49.4, 249.2],
    [57.8, 249.2],
    [68.9, 249.2],
    [77.2, 249.2],
    [85.6, 249.2],
    [94.0, 249.2],
    [102.4, 249.2],
    [37.2, 227.3],
    [78.0, 227.4],
    [86.4, 227.3],
    [45.7, 219.8],
    [53.7, 219.8],
    [61.6, 219.7],
    [69.6, 219.7],
    [22.1, 212.3],
    [30.5, 212.2],
    [84.5, 212.1],
    [92.9, 212.1],
    [19.15, 190.4],
    [31.65, 190.4],
    [82.6, 190.4],
    [94.7, 190.4],
    [69.4, 244.3],
    [80.4, 244.4],
    [88.8, 244.4],
    [97.3, 244.4],
    [19.15, 168.5],
    [94.7, 168.5],
    [19.15, 157.3],
    [31.9, 157.3],
    [44.6, 157.3],
    [82.2, 157.3],
    [94.7, 157.1],
];

/// Rooms: west, south, east, and north edges, with the height.
const ROOMS: [([f32; 4], f32); 6] = [
    // Between the lanes and the wash.
    ([25.4, 157.3, 89.6, 168.4], 4.0),
    ([24.3, 186.5, 31.9, 190.4], 3.4),
    ([48.4, 186.5, 70.6, 190.4], 3.4),
    // Paint booth.
    ([0.3, 22.1, 3.9, 44.2], 4.6),
    // Beside both doors.
    ([111.35, 227.2, 116.4, 249.6], 3.4),
    ([100.2, 253.4, 105.5, 260.1], 3.4),
];

/// Walls inside, with the height.
const WALLS: [([[f32; 2]; 2], f32); 14] = [
    // Around the wash.
    ([[19.1, 168.5], [95.8, 168.5]], 5.6),
    ([[18.8, 186.5], [83.5, 186.5]], 5.6),
    // Cut corners behind the lanes.
    ([[0.0, 10.8], [8.2, 0.0]], 5.6),
    ([[104.2, 0.0], [116.65, 10.6]], 5.6),
    // Beside the ways to and from the doors.
    ([[4.15, 218.9], [4.15, 255.1]], 5.6),
    ([[10.8, 260.4], [10.8, 255.1]], 5.6),
    ([[10.8, 255.1], [11.9, 254.0]], 5.6),
    ([[11.9, 254.0], [11.9, 239.8]], 5.6),
    ([[111.35, 249.6], [111.35, 255.1]], 5.6),
    // Parts.
    ([[33.5, 212.3], [33.5, 215.5]], 4.2),
    ([[33.5, 215.5], [45.6, 227.4]], 4.2),
    ([[45.6, 227.4], [69.8, 227.2]], 4.2),
    ([[69.8, 227.2], [81.7, 215.3]], 4.2),
    ([[81.7, 212.1], [33.5, 212.3]], 4.2),
];

/// Pits below grates.
const PITS: [[f32; 4]; 3] = [
    [32.0, 194.3, 75.0, 195.5],
    [32.0, 199.2, 75.0, 200.4],
    [32.0, 204.0, 75.0, 205.2],
];
/// Middles of the wash lanes.
const WASH: [f32; 3] = [183.0, 177.4, 171.6];
/// West ends of the benches between the slanted repair bays, on two lines.
const BENCHES: [([f32; 2], usize); 4] = [
    ([14.0, 256.2], 3),
    ([39.2, 255.7], 3),
    ([66.9, 255.8], 4),
    ([73.7, 227.6], 3),
];
const BAY: f32 = 8.4;

/// Middles of the skylights.
const SKYLIGHTS: [[f32; 2]; 76] = [
    [32.0, 255.6],
    [83.4, 255.8],
    [14.9, 243.4],
    [49.0, 243.5],
    [66.3, 243.6],
    [32.0, 237.4],
    [100.5, 243.5],
    [83.4, 237.5],
    [49.2, 231.2],
    [66.4, 231.3],
    [14.9, 225.1],
    [31.9, 219.0],
    [100.4, 225.3],
    [83.4, 219.0],
    [14.8, 210.0],
    [31.9, 204.4],
    [100.4, 210.0],
    [83.4, 204.4],
    [49.1, 198.3],
    [66.4, 198.2],
    [32.0, 192.1],
    [14.9, 186.0],
    [83.4, 192.1],
    [100.6, 186.1],
    [49.1, 179.9],
    [66.3, 180.0],
    [32.0, 173.8],
    [83.4, 173.8],
    [49.3, 155.2],
    [66.2, 155.3],
    [34.1, 149.5],
    [81.5, 149.6],
    [49.4, 143.4],
    [66.3, 143.4],
    [34.1, 137.3],
    [81.5, 137.3],
    [34.1, 124.8],
    [99.8, 132.3],
    [81.4, 125.0],
    [49.4, 117.6],
    [66.2, 117.7],
    [34.0, 111.5],
    [81.4, 111.6],
    [15.7, 105.5],
    [99.8, 105.5],
    [34.0, 99.3],
    [81.5, 99.4],
    [49.3, 93.3],
    [66.2, 93.3],
    [34.0, 87.2],
    [81.5, 87.3],
    [15.7, 77.2],
    [99.8, 77.3],
    [34.1, 73.6],
    [81.5, 73.6],
    [49.4, 67.5],
    [66.2, 67.6],
    [34.0, 61.3],
    [15.7, 55.2],
    [99.8, 55.3],
    [34.0, 49.1],
    [81.5, 49.2],
    [49.4, 43.0],
    [66.2, 43.0],
    [34.1, 36.7],
    [81.6, 36.9],
    [15.8, 29.5],
    [99.8, 29.5],
    [34.2, 23.4],
    [81.6, 23.4],
    [49.4, 17.1],
    [66.2, 17.3],
    [34.2, 11.1],
    [81.5, 11.0],
    [99.9, 5.2],
    [15.9, 4.9],
];

/// Machines on the roof: middle, size, height, and whether white.
const MACHINES: [([f32; 2], [f32; 2], f32, bool); 24] = [
    ([108.5, 247.1], [9.2, 5.3], 2.1, true),
    ([108.9, 229.4], [9.0, 5.0], 2.1, true),
    ([109.3, 200.4], [9.2, 5.3], 2.1, true),
    ([109.3, 188.2], [9.2, 5.3], 2.1, true),
    ([109.2, 177.1], [9.2, 5.0], 2.1, true),
    ([109.3, 163.7], [9.2, 5.3], 2.1, true),
    ([84.3, 164.2], [11.7, 8.3], 2.9, false),
    ([112.5, 152.7], [6.4, 5.7], 1.8, true),
    ([112.5, 124.6], [6.4, 5.7], 1.8, true),
    ([112.5, 110.0], [6.4, 5.7], 1.8, true),
    ([112.5, 80.5], [6.4, 5.7], 1.8, true),
    ([112.5, 65.7], [6.4, 5.7], 1.8, true),
    ([112.5, 36.7], [6.4, 5.7], 1.8, true),
    ([108.1, 7.1], [6.4, 5.7], 1.8, true),
    ([7.8, 246.2], [11.5, 3.0], 1.9, false),
    ([6.8, 230.0], [9.5, 2.6], 1.9, false),
    ([7.8, 200.2], [11.5, 3.0], 1.9, false),
    ([7.2, 187.0], [11.5, 2.8], 1.9, false),
    ([6.3, 176.9], [9.5, 2.0], 1.9, false),
    ([8.1, 165.3], [11.5, 2.8], 1.9, false),
    ([2.7, 145.7], [4.0, 10.5], 1.9, false),
    ([2.7, 111.8], [4.0, 10.5], 1.9, false),
    ([2.7, 79.9], [4.0, 10.5], 1.9, false),
    ([2.7, 53.8], [4.0, 10.5], 1.9, false),
];

/// Solar panels: both halves of a row, the first and the last row, and the step.
const PANELS: [[f32; 2]; 2] = [[18.8, 56.2], [59.4, 95.9]];
const PANEL_ROWS: ([f32; 2], usize) = ([153.3, 13.9], 24);

fn plan() -> &'static Garage {
    garage("east-metro").expect("East Metro is in garages.toml")
}

/// The southwest corner, and the direction of the south wall.
fn corner() -> (Vec2, f32) {
    let [west, east] = [0, 1].map(|i| plan().hall[i].as_vec2());
    (west, (east - west).to_angle())
}

fn world([x, y]: [f32; 2]) -> Vec2 {
    let (o, angle) = corner();
    o + Vec2::from_angle(angle).rotate(Vec2::new(x, y))
}

pub(super) fn hall() -> &'static Hall {
    static HALL: LazyLock<Hall> = LazyLock::new(|| {
        let g = plan();
        let doors = g.doors.iter().map(|d| Door {
            jambs: d.map(|q| q.as_vec2()),
            height: 4.4,
            leaf: Leaf::Up,
            hood: false,
            arched: false,
        });
        let [nx, ny] = COUNT;
        let lanes = (0..nx * ny).map(|i| {
            let (x, y) = ((i % nx) as f32, (i / nx) as f32);
            world([FIRST[0] + PITCH[0] * x, FIRST[1] + PITCH[1] * y])
        });
        let [w, h] = SIZE;
        Hall {
            floor: g.floor as f32,
            blocks: vec![Block {
                ring: Cow::Owned(
                    [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]
                        .map(|p| world(p).to_array())
                        .to_vec(),
                ),
                top: TOP,
                ceiling: CEILING,
            }],
            wall: Skin::new(Surface::ConcreteWall.into(), rgb(0xcfc3ab)),
            inner: Skin::new(Surface::MetalPainted.into(), rgb(0xcdc4ae)),
            ceiling: rgb(0x4a4036),
            trim: rgb(0xb9ae98),
            ribs: 0.3,
            doors: doors.collect(),
            columns: lanes.chain(COLUMNS.map(world)).collect(),
            stripe: Some(rgb(0xa8443a)),
            cones: true,
            skylights: SKYLIGHTS
                .map(|[x, y]| {
                    [[-1.35, -0.7], [1.35, -0.7], [1.35, 0.7], [-1.35, 0.7]]
                        .map(|[u, v]| world([x + u, y + v]))
                })
                .to_vec(),
        }
    });
    &HALL
}

/// Whether the garage's model takes the place of a building.
pub(super) fn covers(b: &Building) -> bool {
    let (c, _, _) = bounding_box(&ring(&b.footprint.outer));
    plan().indoors(c.as_dvec2())
}

pub(super) fn solids(tile: TileId) -> Vec<Obstacle> {
    if home(plan()) != tile {
        return Vec::new();
    }
    let mut lines: Vec<[Vec2; 2]> = WALLS.iter().map(|w| w.0.map(world)).collect();
    for ([x0, y0, x1, y1], _) in ROOMS {
        let r = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(world);
        lines.extend((0..4).map(|i| [r[i], r[(i + 1) % 4]]));
    }
    hall().solids(&lines)
}

pub(super) fn build(site: &mut Site) {
    if home(plan()) != site.input.tile.id {
        return;
    }
    let h = hall();
    let origin = site.origin.as_vec3();
    let (o, angle) = corner();
    let place = Place::new(o.extend(h.floor) - origin, angle);
    let p = &site.lib.palette;
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        h.draw(b, p, origin, fine);
        b.shaded(SKY, |b| {
            structure(b, h, origin, &place);
            if fine {
                pipes(b, p, h, origin, &place);
            }
            rooms(b, p, &place);
            shop(b, p, &place);
            h.lanes(b, p, origin, plan(), [rgb(0x26241f), rgb(0xf0ede2)]);
        });
        roof(b, p, &place);
    }
    // Between the columns, over both aisles, and in the shop.
    let rows = (0..COUNT[1]).map(|i| FIRST[1] + PITCH[1] * (i as f32 + 0.5));
    for y in rows {
        h.lamps(site, world([6.0, y]), world([110.0, y]), 8.3, 3);
    }
    for y in [171.6, 177.4, 183.0, 197.5, 209.0, 234.0, 242.0, 252.0] {
        h.lamps(site, world([17.0, y]), world([100.0, y]), 8.3, 3);
    }
    for x in [7.5, 108.5] {
        h.lamps(site, world([x, 172.0]), world([x, 257.0]), 8.5, 2);
    }
}

/// Girders over the columns, and the tees between.
fn structure(b: &mut Builder, h: &Hall, origin: Vec3, place: &Place) {
    let girder = Skin::new(Surface::ConcreteWall.into(), rgb(0x5c5145));
    for i in 0..COUNT[0] {
        let x = FIRST[0] + PITCH[0] * i as f32;
        place.cuboid(
            b,
            girder,
            [x - 0.25, 0.4, x + 0.25, 156.0],
            [CEILING - 0.9, CEILING],
        );
    }
    let west = [[0.4, 259.9], [0.4, 0.5]].map(world);
    h.tees(b, origin, west, SIZE[0] - 0.8);
}

/// Sprinklers between the girders, a duct across the lanes, and pipes over the
/// wash and the repair bays.
fn pipes(b: &mut Builder, p: &Palette, h: &Hall, origin: Vec3, place: &Place) {
    let gray = p.painted(rgb(0x9a958a));
    let white = p.painted(rgb(0xd2cec2));
    for i in 0..COUNT[0] {
        let x = FIRST[0] + PITCH[0] * (i as f32 + 0.5);
        h.pipe(
            b,
            gray,
            origin,
            [[x, 0.6], [x, 156.0]].map(world),
            0.96,
            0.04,
        );
    }
    let duct = Skin::new(Surface::MetalPanel.into(), rgb(0x807769));
    place.cuboid(
        b,
        duct,
        [1.0, 146.6, 115.6, 147.7],
        [CEILING - 1.5, CEILING - 0.92],
    );
    for (y, skin, r) in [
        (12.0, gray, 0.08),
        (150.0, gray, 0.08),
        (180.2, white, 0.18),
        (207.2, white, 0.18),
    ] {
        h.pipe(b, skin, origin, [[1.0, y], [115.6, y]].map(world), 1.05, r);
    }
}

fn rooms(b: &mut Builder, p: &Palette, place: &Place) {
    let block = Skin::new(Surface::BrickPainted.into(), rgb(0xd8d0bc));
    for (line, top) in WALLS {
        place.wall(b, block, line, 0.2, top);
    }
    for (r, top) in ROOMS {
        place.cuboid(b, block, r, [0.0, top]);
    }
    let parts = [
        [33.5, 212.3],
        [81.7, 212.1],
        [81.7, 215.3],
        [69.8, 227.2],
        [45.6, 227.4],
        [33.5, 215.5],
    ];
    let lid = parts.map(|q| place.at(q, 0.0).truncate());
    b.floor(block, &polygon(&lid), place.frame.o.z + 4.2, true);
    // In the south wall of the rooms: doors to the lanes.
    let door = p.painted(rgb(0x5d6f78));
    for x in [35.0, 47.5, 56.0, 62.5, 68.5] {
        place.cuboid(b, door, [x - 0.5, 157.24, x + 0.5, 157.3], [0.0, 2.1]);
    }
}

fn shop(b: &mut Builder, p: &Palette, place: &Place) {
    let steel = Skin::from(p.steel);
    let grate = Skin::from(Surface::MetalTread);
    let yellow = p.painted(YELLOW);
    for r in PITS {
        let [x0, y0, x1, y1] = r;
        place.sheet(b, p.void, r, 0.012);
        place.sheet(b, grate.shaded(0.45), [x0, y0, x0 + 14.0, y1], 0.02);
        place.sheet(b, grate.shaded(0.45), [x1 - 14.0, y0, x1, y1], 0.02);
        place.outline(b, yellow, [x0 - 0.2, y0 - 0.2, x1 + 0.2, y1 + 0.2], 0.12);
    }
    for y in WASH {
        wash(b, p, place, y);
    }
    for ([x, y], count) in BENCHES {
        for i in 0..count {
            let x = x + BAY * i as f32;
            let (bay, long) = place.along([[x, y], [x + 6.3, y - 7.2]]);
            bay.cuboid(b, steel, [0.0, -0.35, long, 0.35], [0.0, 0.95]);
            bay.cuboid(
                b,
                p.painted(rgb(0x9a2f2a)),
                [1.0, -0.4, 2.2, 0.4],
                [0.95, 1.4],
            );
            // Floor lift in the middle of the bay.
            let lift = [long * 0.2, 2.6, long * 0.9, 3.2];
            bay.sheet(b, grate.shaded(0.6), lift, 0.014);
            bay.outline(b, yellow, [0.0, 0.9, long + 3.0, 4.9], 0.1);
        }
    }
    // Where the underside of a bus is washed, and the pit beside.
    let (chassis, long) = place.along([[29.5, 232.1], [14.2, 216.7]]);
    chassis.sheet(b, grate.shaded(0.5), [0.0, -0.8, long, 0.8], 0.014);
    for y in [-2.8, 2.8] {
        chassis.cuboid(
            b,
            p.painted(rgb(0xb9b4a4)),
            [0.0, y - 0.1, long, y + 0.1],
            [0.0, 0.5],
        );
    }
    let (pit, long) = place.along([[40.2, 226.1], [25.5, 211.2]]);
    pit.sheet(b, p.void, [0.0, -0.6, long, 0.6], 0.012);
    pit.outline(b, yellow, [-0.3, -1.3, long + 0.3, 1.3], 0.12);
}

/// One lane: brushes below gantries in the west, and service in the east.
fn wash(b: &mut Builder, p: &Palette, place: &Place, y: f32) {
    let steel = Skin::from(p.steel);
    let dark = p.painted(rgb(0x2c3540));
    let grate = Skin::from(Surface::MetalTread).shaded(0.5);
    for x in [24.0, 30.5, 33.5, 44.0] {
        for side in [-2.05, 2.05] {
            let r = [x - 0.15, y + side - 0.12, x + 0.15, y + side + 0.12];
            place.cuboid(b, steel, r, [0.0, 4.1]);
        }
        place.cuboid(
            b,
            steel,
            [x - 0.15, y - 2.17, x + 0.15, y + 2.17],
            [3.8, 4.1],
        );
    }
    for (x, side) in [(29.6, 1.75), (31.4, -1.75), (36.0, 1.75), (37.8, -1.75)] {
        let q = [x, y + side];
        b.tube(
            dark,
            place.at(q, 0.3),
            place.at(q, 3.5),
            0.33,
            0.33,
            12,
            true,
        );
    }
    for side in [-1.55, 1.55] {
        let r = [21.5, y + side - 0.05, 46.0, y + side + 0.05];
        place.cuboid(b, p.painted(YELLOW), r, [0.0, 0.14]);
    }
    place.sheet(b, grate, [21.0, y - 0.25, 80.0, y + 0.25], 0.012);
    place.line(
        b,
        p.painted(YELLOW),
        [[50.0, y - 1.5], [80.0, y - 1.5]],
        0.1,
        0.014,
    );
    // Fluids in white tanks, and posts with hoses.
    for x in [58.0, 70.0] {
        let side = y + 2.35;
        let tank = p.painted(rgb(0xc9c6b4));
        place.cuboid(
            b,
            tank,
            [x - 0.5, side - 0.35, x + 0.5, side + 0.35],
            [0.1, 1.2],
        );
        let post = [x + 1.2, side];
        b.tube(
            steel,
            place.at(post, 0.0),
            place.at(post, CEILING),
            0.06,
            0.06,
            8,
            false,
        );
        let reel = [x + 1.05, side - 0.2, x + 1.35, side + 0.2];
        place.cuboid(b, p.painted(rgb(0xa8322a)), reel, [2.0, 2.5]);
    }
}

fn roof(b: &mut Builder, p: &Palette, place: &Place) {
    let white = Skin::new(Surface::MetalPanel.into(), rgb(0xe9e7e0));
    let gray = Skin::new(Surface::MetalPanel.into(), rgb(0x9da4a8));
    for ([x, y], [w, d], high, light) in MACHINES {
        let r = [x - w / 2.0, y - d / 2.0, x + w / 2.0, y + d / 2.0];
        let skin = if light { white } else { gray };
        place.cuboid(b, skin, r, [TOP - 0.3, TOP + high]);
    }
    let ([north, south], n) = PANEL_ROWS;
    let glass = p.painted(rgb(0x1d2230));
    for i in 0..n {
        let y = north + (south - north) * i as f32 / (n - 1) as f32;
        for [x0, x1] in PANELS {
            let low = [[x0, y], [x1, y]].map(|q| place.at(q, TOP + 0.25));
            let high = [[x1, y + 1.1], [x0, y + 1.1]].map(|q| place.at(q, TOP + 0.95));
            b.quad(glass, [low[0], low[1], high[0], high[1]]);
            b.quad(gray, [low[1], low[0], high[1], high[0]]);
        }
    }
    // The other corners have such a green roof on the map.
    let fin = [[-9.8, 260.5], [-1.3, 260.4], [-1.5, 268.9]].map(|q| place.at(q, 0.0).truncate());
    let green = Skin::new(Surface::MetalPanel.into(), GREEN);
    let base = place.frame.o.z;
    b.band(green, &fin, base + 7.2, base + 8.3);
    b.floor(green, &polygon(&fin), base + 8.3, true);
    b.floor(green.shaded(0.6), &polygon(&fin), base + 7.2, false);
}
