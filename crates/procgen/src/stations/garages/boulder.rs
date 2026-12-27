//! The Boulder Division, after RTD's blueprint and aerial photos from 2022.

use glam::{DVec2, Vec2, Vec3};
use rtd_core::garages::{Garage, garage};
use rtd_core::geo::TileId;
use rtd_core::world::Building;
use rtd_render::Surface;
use rtd_world::Obstacle;

use super::hall::{Block, Door, Hall, Leaf, POST, SKY};
use crate::facades::{Detail, Fill, Opening, Window, punched, wall_lamp};
use crate::kit::{
    Builder, Color, Frame, Skin, bounding_box, contains, polygon, rgb, ring, segment, skip,
};
use crate::palette::{Font, Glass, Logo, Palette, Text};
use crate::props::Site;
use crate::roofs::{self, Flat};
use crate::stations::{dim, solid};

const TRIM: Color = rgb(0x6d5a4a);
const YELLOW: Color = rgb(0xe9c33a);

const BLOCKS: [Block; 4] = [
    // The lanes, and the aisles at both ends.
    Block {
        ring: &[
            [-21271.1, 29295.2],
            [-21154.2, 29295.2],
            [-21147.3, 29301.7],
            [-21147.3, 29387.0],
            [-21156.6, 29395.6],
            [-21271.1, 29395.6],
            [-21271.1, 29388.0],
            [-21272.6, 29387.4],
            [-21280.6, 29373.5],
            [-21282.0, 29373.5],
            [-21282.0, 29370.9],
            [-21259.5, 29370.9],
            [-21259.5, 29320.7],
            [-21281.4, 29320.7],
            [-21289.2, 29320.7],
            [-21289.2, 29317.9],
            [-21291.6, 29312.3],
            [-21271.1, 29303.8],
        ],
        top: 6.95,
        ceiling: 5.95,
    },
    // Inspection and repair.
    Block {
        ring: &[
            [-21318.6, 29371.0],
            [-21318.6, 29334.8],
            [-21317.0, 29333.4],
            [-21298.7, 29333.4],
            [-21298.7, 29353.5],
            [-21281.4, 29353.5],
            [-21281.4, 29320.7],
            [-21259.5, 29320.7],
            [-21259.5, 29370.9],
            [-21282.0, 29370.9],
            [-21299.2, 29370.9],
            [-21299.2, 29372.4],
            [-21317.0, 29372.4],
        ],
        top: 8.95,
        ceiling: 7.85,
    },
    // Parts, and the entry on the north side.
    Block {
        ring: &[
            [-21298.7, 29353.5],
            [-21298.7, 29333.4],
            [-21289.2, 29333.4],
            [-21289.2, 29320.7],
            [-21281.4, 29320.7],
            [-21281.4, 29353.5],
        ],
        top: 4.95,
        ceiling: 4.1,
    },
    Block {
        ring: &[
            [-21299.2, 29370.9],
            [-21282.0, 29370.9],
            [-21282.0, 29373.5],
            [-21299.2, 29373.5],
        ],
        top: 5.2,
        ceiling: 4.1,
    },
];

/// Middles of the repair bays, and the bays' north and south walls.
const BAYS: [f32; 3] = [-21314.6, -21308.6, -21302.6];
const BAY_WALLS: [f32; 2] = [29372.4, 29333.4];

/// Beside the rows of columns.
const SKYLIGHTS: [[f32; 4]; 9] = [
    [-21257.6, 29370.6, -21149.3, 29373.2],
    [-21257.6, 29345.6, -21149.3, 29348.2],
    [-21257.6, 29320.9, -21149.3, 29323.3],
    [-21317.6, 29356.7, -21300.0, 29358.9],
    [-21317.6, 29347.0, -21300.0, 29349.0],
    [-21280.6, 29356.7, -21260.7, 29358.9],
    [-21280.6, 29347.0, -21260.7, 29349.2],
    [-21280.6, 29335.1, -21260.7, 29337.3],
    [-21280.6, 29321.6, -21260.7, 29323.4],
];

/// Lines of columns from west to east, and rows from south to north.
const ROWS: [f32; 3] = [29320.3, 29345.2, 29370.2];
const FIRST_LINE: f32 = -21238.6;
const PITCH: f32 = 11.4;
const LINES: usize = 8;

/// Walls and rooms inside.  Rooms are west, south, east, and north edges, with
/// the height of the walls.
const ROOMS: [([f32; 4], f32); 4] = [
    // Restrooms and offices, and then lubricants.
    ([-21243.6, 29349.5, -21238.9, 29367.0], 6.0),
    ([-21246.4, 29323.0, -21238.9, 29341.9], 6.0),
    // Office, and parts.
    ([-21298.9, 29365.9, -21280.6, 29370.7], 7.9),
    ([-21288.9, 29321.0, -21281.0, 29333.2], 4.1),
];
const WALLS: [([[f32; 2]; 2], f32); 14] = [
    // Between lane 1 and service.
    ([[-21238.9, 29341.9], [-21238.9, 29347.4]], 6.0),
    ([[-21238.9, 29367.0], [-21238.9, 29370.0]], 6.0),
    ([[-21238.9, 29323.0], [-21238.9, 29320.1]], 6.0),
    ([[-21238.9, 29320.1], [-21241.7, 29313.0]], 2.6),
    ([[-21241.7, 29313.0], [-21243.7, 29313.0]], 2.6),
    // Between service and inspection.
    ([[-21259.2, 29343.3], [-21259.2, 29370.0]], 6.0),
    // Between inspection and the shop.
    ([[-21280.7, 29333.4], [-21280.7, 29345.6]], 7.9),
    ([[-21280.7, 29349.6], [-21280.7, 29365.9]], 7.9),
    // Between the shop and the repair bays.
    ([[-21297.2, 29336.8], [-21297.2, 29347.0]], 4.1),
    ([[-21297.2, 29351.5], [-21297.2, 29365.9]], 4.1),
    // Benches beside the pits.
    ([[-21273.1, 29328.2], [-21273.1, 29334.6]], 1.1),
    ([[-21273.1, 29335.2], [-21273.1, 29341.8]], 1.1),
    ([[-21273.1, 29347.4], [-21273.1, 29353.8]], 1.1),
    ([[-21273.1, 29355.1], [-21273.1, 29362.0]], 1.1),
];

/// Pits, with stairs at the south end.
const PITS: [[f32; 4]; 4] = [
    [-21269.5, 29345.5, -21268.3, 29360.4],
    [-21263.4, 29345.5, -21262.2, 29360.4],
    [-21269.5, 29327.8, -21268.3, 29342.5],
    [-21263.4, 29327.8, -21262.2, 29342.5],
];

/// Lanes for the wash and for service.
const WASH: [f32; 2] = [-21255.5, -21249.4];

/// Grates in the aisles, with the middle and the edges of the slopes around.
const DRAINS: [([f32; 2], [f32; 4]); 12] = [
    ([-21268.4, 29382.2], [-21277.5, 29373.6, -21259.5, 29395.3]),
    ([-21248.7, 29382.2], [-21258.6, 29370.6, -21238.9, 29395.3]),
    ([-21227.3, 29382.2], [-21238.9, 29370.6, -21216.0, 29395.3]),
    ([-21204.6, 29382.2], [-21216.0, 29370.6, -21193.2, 29395.3]),
    ([-21181.7, 29382.2], [-21193.2, 29370.6, -21170.3, 29395.3]),
    ([-21158.9, 29382.2], [-21170.3, 29370.6, -21148.0, 29394.0]),
    ([-21261.3, 29304.4], [-21270.8, 29295.5, -21253.5, 29312.0]),
    ([-21245.8, 29304.4], [-21253.5, 29295.5, -21238.9, 29312.0]),
    ([-21227.3, 29308.0], [-21238.9, 29295.5, -21216.0, 29317.7]),
    ([-21204.6, 29308.0], [-21216.0, 29295.5, -21193.2, 29317.7]),
    ([-21181.7, 29308.0], [-21193.2, 29295.5, -21170.3, 29317.7]),
    ([-21158.9, 29308.0], [-21170.3, 29295.5, -21148.0, 29317.7]),
];

/// Machines on the roof: west, south, east, and north edges.
const MACHINES: [[f32; 4]; 8] = [
    [-21219.3, 29386.9, -21207.9, 29390.0],
    [-21181.1, 29386.9, -21170.0, 29390.0],
    [-21256.1, 29363.9, -21244.0, 29367.1],
    [-21310.7, 29340.7, -21300.0, 29343.6],
    [-21257.1, 29327.1, -21244.3, 29330.7],
    [-21190.0, 29328.1, -21177.9, 29334.3],
    [-21219.7, 29301.1, -21208.6, 29304.3],
    [-21181.4, 29301.1, -21170.3, 29304.3],
];

/// Lower floor of the administration building, from the blueprint.
const OFFICE: [[f32; 2]; 20] = [
    [-21124.7, 29325.5],
    [-21124.7, 29304.0],
    [-21122.6, 29304.0],
    [-21120.6, 29305.9],
    [-21118.2, 29305.9],
    [-21112.8, 29300.4],
    [-21110.5, 29300.4],
    [-21110.5, 29309.7],
    [-21105.7, 29309.7],
    [-21103.4, 29307.3],
    [-21101.9, 29307.3],
    [-21101.9, 29310.7],
    [-21104.3, 29313.1],
    [-21104.3, 29327.8],
    [-21108.6, 29327.8],
    [-21110.6, 29325.8],
    [-21111.7, 29326.8],
    [-21115.4, 29323.1],
    [-21119.2, 29323.1],
    [-21121.6, 29325.5],
];
/// Upper floor, from the aerial photos.
const UPSTAIRS: [[f32; 2]; 6] = [
    [-21125.6, 29324.6],
    [-21125.6, 29303.7],
    [-21119.6, 29303.7],
    [-21116.5, 29307.1],
    [-21103.1, 29306.9],
    [-21102.4, 29324.6],
];
/// Heights of the two floors above the ground.
const STORIES: [f32; 2] = [3.7, 7.8];
/// From the hall to the administration building.
const WALK: [f32; 4] = [-21147.3, 29314.2, -21124.7, 29317.1];
const WALK_TOP: f32 = 3.3;

fn plan() -> &'static Garage {
    garage("boulder").expect("Boulder is in garages.toml")
}

fn hall() -> Hall {
    let g = plan();
    let mut doors: Vec<Door> = g
        .doors
        .iter()
        .map(|d| Door {
            jambs: d.map(|q| q.as_vec2()),
            height: 4.6,
            leaf: Leaf::Up,
        })
        .collect();
    for y in BAY_WALLS {
        doors.extend(BAYS.map(|x| Door {
            jambs: [-2.3, 2.3].map(|d| Vec2::new(x + d, y)),
            height: 4.6,
            leaf: Leaf::Shut,
        }));
    }
    let lines = (0..LINES).map(|i| FIRST_LINE + PITCH * i as f32);
    let mut columns: Vec<Vec2> = lines.flat_map(|x| ROWS.map(|y| Vec2::new(x, y))).collect();
    for x in [-21246.4, -21252.5] {
        columns.extend(ROWS.map(|y| Vec2::new(x, y)));
    }
    let shop: [(f32, &[f32]); 4] = [
        (
            -21258.6,
            &[29320.3, 29328.6, 29336.9, 29345.2, 29353.5, 29361.8],
        ),
        (
            -21280.6,
            &[29320.3, 29328.6, 29336.9, 29345.2, 29353.5, 29361.8],
        ),
        (-21289.0, &[29336.9, 29345.2, 29353.2, 29361.8]),
        (-21297.2, &[29336.9, 29345.2, 29353.2, 29361.8]),
    ];
    for (x, rows) in shop {
        columns.extend(rows.iter().map(|y| Vec2::new(x, *y)));
    }
    Hall {
        floor: g.floor as f32,
        blocks: &BLOCKS,
        wall: Skin::new(Surface::ConcreteWall.into(), rgb(0xe2cfb2)),
        trim: TRIM,
        ribs: 0.6,
        doors,
        columns,
        skylights: &SKYLIGHTS,
    }
}

/// Share of the sky which the floor at `p` sees.
pub(super) fn sky(p: Vec3) -> Option<u8> {
    let g = plan();
    let q = p.truncate();
    let near = q.distance(g.hall[0].as_vec2()) < 200.0;
    let inside = near && p.z < g.floor as f32 + 6.0 && g.indoors(q.as_dvec2());
    inside.then(|| {
        let door = |[a, e]: &[DVec2; 2]| segment(q, a.as_vec2(), e.as_vec2()).0;
        let deep = g.doors.iter().map(door).fold(f32::MAX, f32::min);
        dim(deep, SKY.into())
    })
}

/// Whether the garage's model takes the place of a building.
pub(super) fn covers(b: &Building) -> bool {
    let (c, _, _) = bounding_box(&ring(&b.footprint.outer));
    plan().indoors(c.as_dvec2()) || contains(&ring(&OFFICE), c)
}

fn here(id: TileId) -> bool {
    TileId::containing(plan().hall[0]) == id
}

pub(super) fn solids(tile: TileId) -> Vec<Obstacle> {
    if !here(tile) {
        return Vec::new();
    }
    let h = hall();
    let z = [h.floor - 1.0, h.floor + 6.0];
    let mut out: Vec<Obstacle> = Vec::new();
    out.extend(h.walls().iter().map(|[a, e]| solid(*a, *e, 0.1, z)));
    out.extend(h.columns.iter().map(|q| solid(*q, *q, POST, z)));
    let shut = h.doors.iter().filter(|d| d.leaf == Leaf::Shut);
    out.extend(shut.map(|d| solid(d.jambs[0], d.jambs[1], 0.1, z)));
    for (line, _) in &WALLS {
        let [a, e] = line.map(Vec2::from);
        out.push(solid(a, e, 0.1, z));
    }
    for ([x0, y0, x1, y1], _) in ROOMS {
        let r = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]].map(Vec2::from);
        out.extend((0..4).map(|i| solid(r[i], r[(i + 1) % 4], 0.0, z)));
    }
    out
}

pub(super) fn build(site: &mut Site) {
    if !here(site.input.tile.id) {
        return;
    }
    let h = hall();
    let origin = site.origin.as_vec3();
    let office = ring(&OFFICE);
    let ground = office
        .iter()
        .map(|q| site.ground(*q, h.floor))
        .fold(f32::MAX, f32::min);
    let m = Model {
        palette: &site.lib.palette,
        origin,
        base: h.floor - origin.z,
        ground: ground - origin.z,
    };
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        h.draw(b, m.palette, origin, fine);
        b.shaded(SKY, |b| {
            m.inside(b, &h);
            m.marks(b);
            if fine {
                m.drains(b);
            }
        });
        m.roof(b);
        m.administration(b, fine);
        m.lettering(b);
    }
    // Between the lanes, over both aisles, and in the shop.
    let point = |x: f32, y: f32| Vec2::new(x, y);
    for y in [29329.0, 29337.0, 29353.7, 29362.0] {
        h.lamps(site, point(-21232.9, y), point(-21153.1, y), PITCH / 2.0, 4);
    }
    for (y, west) in [
        (29381.0, -21270.0),
        (29387.5, -21264.0),
        (29304.5, -21264.0),
        (29313.0, -21279.0),
    ] {
        h.lamps(site, point(west, y), point(-21153.1, y), PITCH / 2.0, 4);
    }
    for x in WASH {
        h.lamps(site, point(x, 29325.0), point(x, 29368.0), 7.0, 4);
    }
    for x in [-21271.5, -21265.8] {
        h.lamps(site, point(x, 29325.0), point(x, 29368.0), 7.0, 4);
    }
    for x in [-21305.6, -21293.0] {
        h.lamps(site, point(x, 29337.0), point(x, 29364.0), 6.8, 2);
    }
}

struct Model<'a> {
    palette: &'a Palette,
    origin: Vec3,
    /// The hall's floor, and the ground at the administration building.
    base: f32,
    ground: f32,
}

impl Model<'_> {
    fn at(&self, p: [f32; 2], v: f32) -> Vec3 {
        (Vec2::from(p) - self.origin.truncate()).extend(self.base + v)
    }

    /// Box over west, south, east, and north edges.
    fn cuboid(&self, b: &mut Builder, s: impl Into<Skin>, r: [f32; 4], v: [f32; 2]) {
        b.cuboid(s, self.at([r[0], r[1]], v[0]), self.at([r[2], r[3]], v[1]));
    }

    /// Paint or steel on the floor.
    fn sheet(&self, b: &mut Builder, s: impl Into<Skin>, r: [f32; 4], v: f32) {
        let f = Frame::ground(self.at([r[0], r[1]], v), 0.0);
        b.rect(s, &f, 0.0, r[2] - r[0], 0.0, r[3] - r[1], 0.0);
    }

    fn line(&self, b: &mut Builder, s: Skin, [a, e]: [[f32; 2]; 2], wide: f32, v: f32) {
        let (a, e) = (self.at(a, v), self.at(e, v));
        let d = (e - a).truncate();
        let f = Frame::ground(a, d.to_angle());
        b.rect(s, &f, 0.0, d.length(), -wide / 2.0, wide / 2.0, 0.0);
    }

    fn outline(&self, b: &mut Builder, s: Skin, [x0, y0, x1, y1]: [f32; 4], wide: f32) {
        let r = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        for i in 0..4 {
            self.line(b, s, [r[i], r[(i + 1) % 4]], wide, 0.012);
        }
    }

    fn inside(&self, b: &mut Builder, h: &Hall) {
        let p = self.palette;
        let block = Skin::new(Surface::ConcreteBlock.into(), rgb(0xe9e5d8));
        let steel = Skin::from(p.steel);
        for ([a, e], top) in WALLS {
            let f = Frame::wall(self.at(a, 0.0), self.at(e, 0.0));
            let len = Vec2::from(a).distance(e.into());
            let wide = if top < 2.0 { 0.35 } else { 0.1 };
            b.bar(block, &f, 0.0, len, 0.0, top, -wide, wide, skip::BOTTOM);
        }
        for (r, top) in ROOMS {
            self.cuboid(b, block, r, [0.0, top]);
        }
        let door = p.painted(rgb(0x4f6f86));
        // In the walls of the rooms: a place, and whether the wall faces west.
        for (q, west) in [
            ([-21243.6, 29352.5], true),
            ([-21243.6, 29364.0], true),
            ([-21246.4, 29339.5], true),
            ([-21281.0, 29331.5], false),
        ] {
            let heading = if west { std::f32::consts::PI } else { 0.0 };
            let f = Frame::facing(self.at(q, 0.0), heading);
            b.bar(door, &f, -0.48, 0.48, 0.0, 2.1, 0.0, 0.05, skip::BACK);
        }
        // To the drivers' room.
        let f = Frame::facing(self.at([-21147.6, 29315.5], 0.0), std::f32::consts::PI);
        b.bar(door, &f, -0.5, 0.5, 0.0, 2.1, 0.0, 0.05, skip::BACK);
        b.rect(p.glass(Glass::Office), &f, 0.1, 0.38, 1.1, 1.8, 0.06);
        let text = Text::new(Font::Sans, 0.14, rgb(0x2b2b2b));
        p.label(b, &f.moved(0.0, 2.3, 0.02), "DRIVERS' ROOM", &text);

        // Girders over the rows of columns, and joists between.
        let girder = p.painted(rgb(0xcfccc2));
        let east = -21147.8;
        for y in ROWS {
            let top = h.blocks[0].ceiling;
            self.cuboid(
                b,
                girder,
                [-21259.0, y - 0.2, east, y + 0.2],
                [top - 0.65, top],
            );
        }
        let mut x = -21256.7;
        while x < east {
            let r = [x - 0.1, 29296.0, x + 0.1, 29395.0];
            self.cuboid(b, girder, r, [5.6, h.blocks[0].ceiling]);
            x += PITCH / 3.0;
        }

        for [x0, y0, x1, y1] in PITS {
            self.sheet(b, p.void, [x0, y0, x1, y1], 0.012);
            for x in [x0 - 0.14, x1 + 0.02] {
                self.cuboid(b, steel, [x, y0, x + 0.12, y1], [0.0, 0.03]);
            }
            // Gratings over the ends.
            let grate = Skin::from(Surface::MetalTread);
            self.sheet(b, grate.shaded(0.6), [x0, y0 + 1.9, x1, y0 + 4.5], 0.02);
            self.sheet(b, grate.shaded(0.6), [x0, y1 - 3.0, x1, y1], 0.02);
            for i in 0..5 {
                let y = y0 + 0.3 * i as f32;
                let k = 0.8 - 0.15 * i as f32;
                self.sheet(b, grate.shaded(k), [x0, y, x1, y + 0.24], 0.016);
            }
        }
        for x in WASH {
            self.wash(b, x);
        }
        // Hoists in the floor, and tool chests between the bays.
        for x in BAYS {
            for [y0, y1] in [[29354.0, 29365.3], [29335.6, 29346.5]] {
                let plate = Skin::from(Surface::MetalTread);
                self.sheet(b, plate, [x - 0.35, y0, x + 0.35, y1], 0.015);
                self.cuboid(
                    b,
                    steel,
                    [x - 0.5, y0 + 3.0, x + 0.5, y0 + 3.5],
                    [0.0, 0.16],
                );
            }
        }
        for x in [-21311.6, -21305.6] {
            for y in [29341.6, 29359.4] {
                let r = [x - 0.25, y - 0.5, x + 0.25, y + 0.5];
                self.cuboid(b, p.painted(rgb(0xa8262a)), r, [0.12, 1.1]);
            }
        }
        // Fuel and fluids between the two lanes.
        for y in [29358.5, 29364.5] {
            let x = (WASH[0] + WASH[1]) / 2.0;
            let curb = Skin::from(Surface::Sidewalk);
            self.cuboid(b, curb, [x - 0.4, y - 1.2, x + 0.4, y + 1.2], [0.0, 0.12]);
            let white = p.painted(rgb(0xe8e6df));
            self.cuboid(
                b,
                white,
                [x - 0.25, y - 0.4, x + 0.25, y + 0.4],
                [0.12, 1.75],
            );
            let red = p.painted(rgb(0xc4283a));
            self.cuboid(
                b,
                red,
                [x - 0.26, y - 0.41, x + 0.26, y + 0.41],
                [1.75, 1.95],
            );
        }
    }

    /// Four upright brushes and two arches over a lane.
    fn wash(&self, b: &mut Builder, x: f32) {
        let p = self.palette;
        let blue = p.painted(rgb(0x2a62a8));
        for (y, shift) in [(29336.5, 0.9), (29328.2, 0.9)] {
            for (side, along) in [(-1.87, shift), (1.87, -shift)] {
                let q = [x + side, y + along];
                b.tube(blue, self.at(q, 0.3), self.at(q, 3.6), 0.34, 0.34, 12, true);
                let r = [q[0] - 0.08, q[1] - 0.08, q[0] + 0.08, q[1] + 0.08];
                self.cuboid(b, p.steel, r, [0.0, 4.0]);
            }
        }
        for y in [29331.2, 29332.4, 29340.0, 29323.0] {
            for side in [-2.0, 2.0] {
                let r = [x + side - 0.06, y - 0.06, x + side + 0.06, y + 0.06];
                self.cuboid(b, p.steel, r, [0.0, 4.1]);
            }
            self.cuboid(
                b,
                p.steel,
                [x - 2.06, y - 0.06, x + 2.06, y + 0.06],
                [4.0, 4.12],
            );
        }
        // Rails keep the wheels in line.
        for side in [-1.55, 1.55] {
            let r = [x + side - 0.05, 29321.8, x + side + 0.05, 29341.6];
            self.cuboid(b, p.painted(YELLOW), r, [0.0, 0.14]);
        }
        let grate = Skin::from(Surface::MetalTread).shaded(0.5);
        self.sheet(b, grate, [x - 0.3, 29322.0, x + 0.3, 29341.6], 0.012);
        for side in [-1.7, 1.7] {
            let r = [x + side - 0.12, 29355.4, x + side + 0.12, 29371.0];
            self.sheet(b, grate, r, 0.012);
        }
    }

    /// Lines and numbers of the lanes.
    fn marks(&self, b: &mut Builder) {
        let p = self.palette;
        let yellow = p.painted(YELLOW);
        let text = Text::new(Font::Sans, 0.42, rgb(0x2b2b2b));
        let plan = plan();
        for row in &plan.rows {
            for spot in row.spots().filter(|s| s.place == 0) {
                let x = spot.front.x as f32;
                let last = spot.lane == plan.rows[plan.rows.len() - 1].lanes[1];
                for x in [x - 1.9, x + 1.9].into_iter().take(1 + usize::from(last)) {
                    self.line(b, yellow, [[x, 29317.8], [x, 29374.4]], 0.1, 0.012);
                }
                // One sign for each aisle.
                for (y, up) in [(29320.3 - 0.24, -1.0), (29370.2 + 0.24, 1.0f32)] {
                    let f = Frame::facing(self.at([x, y], 4.75), up * std::f32::consts::FRAC_PI_2);
                    b.bar(
                        p.painted(rgb(0xf2f0e8)),
                        &f,
                        -0.42,
                        0.42,
                        -0.2,
                        0.62,
                        -0.02,
                        0.02,
                        0,
                    );
                    p.label(b, &f.moved(0.0, 0.0, 0.025), &spot.lane.to_string(), &text);
                }
            }
        }
        // Floor beside lane 1 which buses keep clear.
        self.outline(b, yellow, [-21238.0, 29356.4, -21233.0, 29369.6], 0.1);
        self.outline(b, yellow, [-21238.3, 29320.8, -21231.8, 29349.2], 0.1);
        for [x0, y0, x1, y1] in PITS {
            self.outline(b, yellow, [x0 - 0.3, y0 - 0.2, x1 + 0.3, y1 + 0.2], 0.1);
        }
    }

    /// Grates, and the joints where the slopes around meet.
    fn drains(&self, b: &mut Builder) {
        let p = self.palette;
        let grate = Skin::from(Surface::MetalTread).shaded(0.55);
        let joint = p.painted(rgb(0x6e6b65));
        for ([x, y], [x0, y0, x1, y1]) in DRAINS {
            let g = [x - 0.6, y - 2.7, x + 0.6, y + 2.7];
            self.sheet(b, grate, g, 0.012);
            for (from, to) in [
                ([g[0], g[1]], [x0, y0]),
                ([g[2], g[1]], [x1, y0]),
                ([g[2], g[3]], [x1, y1]),
                ([g[0], g[3]], [x0, y1]),
            ] {
                self.line(b, joint, [from, to], 0.03, 0.006);
            }
        }
    }

    fn roof(&self, b: &mut Builder) {
        let gray = Skin::new(Surface::MetalPanel.into(), rgb(0xdedcd4));
        for r in MACHINES {
            let middle = Vec2::new(r[0] + r[2], r[1] + r[3]) / 2.0;
            let block = BLOCKS.iter().find(|b| contains(&ring(b.ring), middle));
            let Some(top) = block.map(|b| b.top) else {
                continue;
            };
            self.cuboid(b, gray, r, [top - 0.3, top + 1.5]);
        }
    }

    fn administration(&self, b: &mut Builder, fine: bool) {
        let p = self.palette;
        let detail = if fine { Detail::Near } else { Detail::Middle };
        let wall = Skin::new(Surface::ConcreteWall.into(), rgb(0xe2cfb2));
        let local = |r: &[[f32; 2]]| -> Vec<Vec2> {
            let shift = self.origin.truncate();
            r.iter().map(|q| Vec2::from(*q) - shift).collect()
        };
        let frame = rgb(0x4a4038);
        let style = Flat {
            deck: Skin::new(Surface::RoofMembrane.into(), rgb(0xe8e0d2)),
            parapet: wall,
            cap: p.painted(TRIM),
            rise: 0.35,
            width: 0.3,
            lip: 0.05,
        };
        let walls = |b: &mut Builder, r: &[Vec2], [v0, v1]: [f32; 2], sill: f32, high: f32| {
            for (i, a) in r.iter().enumerate() {
                let e = r[(i + 1) % r.len()];
                let len = a.distance(e);
                let f = Frame::wall(a.extend(self.ground), e.extend(self.ground));
                let middle = a.midpoint(e) + self.origin.truncate();
                // Between the wings, on the north and the south side.
                let entry = v0 < 0.0
                    && [[-21117.3, 29323.1], [-21119.4, 29305.9]]
                        .iter()
                        .any(|q| middle.distance(Vec2::from(*q)) < 0.6);
                let mut holes = Vec::new();
                if entry {
                    let fill = Fill::GlassDoor(frame);
                    holes.push(Opening::new(len / 2.0, 1.9, 0.0, 2.4, fill));
                } else if len > 2.4 {
                    let n = ((len - 0.8) / 2.6).floor().max(1.0);
                    for i in 0..n as i32 {
                        let u = len / 2.0 + 2.6 * (i as f32 - (n - 1.0) / 2.0);
                        let window = Window::new(Glass::Bronze, frame, 2, 1);
                        holes.push(Opening::new(u, 2.1, sill, high, Fill::Window(window)));
                    }
                }
                punched(b, p, &f, wall, [0.0, len, v0, v1], &holes, detail);
                if entry && fine {
                    wall_lamp(b, p, &f, len / 2.0, 2.7, frame);
                }
            }
        };
        let [low, top] = STORIES;
        let office = local(&OFFICE);
        let upstairs = local(&UPSTAIRS);
        walls(b, &office, [-1.5, low], 0.9, 1.5);
        roofs::flat(
            b,
            &polygon(&office),
            self.ground + low + 0.3,
            &style,
            detail,
        );
        b.band(wall, &office, self.ground + low, self.ground + low + 0.3);
        walls(b, &upstairs, [low, top], low + 1.1, 1.5);
        b.floor(
            wall.shaded(0.8),
            &polygon(&upstairs),
            self.ground + low,
            false,
        );
        roofs::flat(b, &polygon(&upstairs), self.ground + top, &style, detail);

        let [x0, y0, x1, y1] = WALK;
        let walk = local(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
        for i in [0, 2] {
            let (a, e) = (walk[i], walk[i + 1]);
            let f = Frame::wall(a.extend(self.base), e.extend(self.base));
            let len = a.distance(e);
            let window = Window::new(Glass::Bronze, frame, 2, 1);
            let holes: Vec<Opening> = (0..5)
                .map(|i| {
                    let u = len * (i as f32 + 0.5) / 5.0;
                    Opening::new(u, 2.4, 1.0, 1.4, Fill::Window(window))
                })
                .collect();
            punched(b, p, &f, wall, [0.0, len, -2.0, WALK_TOP], &holes, detail);
        }
        roofs::flat(b, &polygon(&walk), self.base + WALK_TOP, &style, detail);
    }

    fn lettering(&self, b: &mut Builder) {
        let p = self.palette;
        let ink = Text::new(Font::Sans, 0.32, rgb(0x3a322b));
        for (d, name) in plan().doors.iter().zip(["EXIT", "ENTRANCE"]) {
            let [a, e] = d.map(|q| [q.x as f32, q.y as f32]);
            let f = Frame::wall(self.at(a, 0.0), self.at(e, 0.0));
            let len = Vec2::from(a).distance(e.into());
            p.label(b, &f.moved(len / 2.0, 5.1, 0.03), name, &ink);
        }
        // Toward Exposition Drive.
        let f = Frame::facing(
            (Vec2::new(-21102.58, 29318.0) - self.origin.truncate()).extend(self.ground + 6.9),
            0.0,
        );
        p.logo(b, &f, Logo::OlderRed, 0.7);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::area;

    /// Meters from the middle of a bus to the side, with the mirrors.
    const HALF: f32 = 1.5;

    #[test]
    fn walls_and_columns_leave_every_lane_and_both_aisles_free() {
        let solids = solids(TileId::containing(plan().hall[0]));
        assert!(!solids.is_empty());
        let spots = plan().rows.iter().flat_map(|r| r.spots());
        for spot in spots.filter(|s| s.place == 0) {
            let ways = [plan().way_out(spot.lane, 15.0), plan().way_home(spot.lane)];
            for way in ways.map(Option::unwrap) {
                for w in way.windows(2) {
                    let [a, e] = [w[0], w[1]].map(|q| q.as_vec2());
                    for o in &solids {
                        // Walls are longer than the way between two points.
                        for q in [o.a, o.b, o.a.midpoint(o.b)] {
                            let d = segment(q.as_vec2(), a, e).0 - o.radius as f32;
                            assert!(d > HALF, "lane {} passes {q} at {d}", spot.lane);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_roofs_cover_the_hall() {
        let sum = |r: &[[f32; 2]]| {
            let r: Vec<Vec2> = ring(r)
                .iter()
                .map(|p| *p - Vec2::new(-21200.0, 29345.0))
                .collect();
            area(&r)
        };
        let blocks: f32 = BLOCKS.iter().map(|b| sum(b.ring)).sum();
        let hall: Vec<[f32; 2]> = plan().hall.iter().map(|p| p.as_vec2().to_array()).collect();
        assert!((blocks - sum(&hall)).abs() < 20.0, "{blocks}");
    }
}
