//! Boulder Junction at Depot Square Station below ground: the bus lanes around
//! the island with gates B1 to B6, the glazed waiting room, the escalators,
//! and the doors at the ramp.  The landmarks named `depot-square-` draw what
//! stands above.
//!
//! Plans count meters east and north of [`ORIGIN`], and heights from
//! [`DATUM`].

use std::f32::consts::FRAC_PI_2;

use glam::{Affine3A, Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{Polygon, Prop, PropKind};
use rtd_render::{Light, Surface, kelvin};
use rtd_world::Obstacle;
use rtd_world::surface::halls::{BOULDER_JUNCTION, BusLevel};

use crate::boards::{Boards, Sheet};
use crate::kit::{Builder, Frame, Rng, Skin, WHITE, contains, inset, polygon, rgb, skip};
use crate::landmarks::{DEPOT_HALL, depot_plaza, depot_screens};
use crate::palette::{Font, Lamp, Logo, Palette, Text};
use crate::paving;
use crate::props::{Item, Rest, RestKind, Site, plant};
use crate::trees::Species;

const LEVEL: BusLevel = BOULDER_JUNCTION;
pub(crate) const ORIGIN: Vec2 = Vec2::from_array(LEVEL.origin);
const MIDDLE: Vec2 = Vec2::new(ORIGIN.x + 28.0, ORIGIN.y - 40.0);
pub(crate) const DATUM: f32 = 1606.0;
pub(crate) const STATION: &str = "Boulder Junction at Depot Square Station";

const LANE: f32 = (LEVEL.lanes - DATUM as f64) as f32;
const FLOOR: f32 = (LEVEL.walk - DATUM as f64) as f32;
const CEILING: f32 = -0.75;
/// Over the doors, where the lanes start to climb.
const HIGH_CEILING: f32 = -0.3;
/// Upper floor, at the entrance from the plaza.
pub(crate) const LOBBY: f32 = 0.2;

/// Walls of the waiting room: west, east, north, and south.
const WEST: f32 = 18.5;
const EAST: f32 = 36.7;
const NORTH: f32 = -11.5;
const SOUTH: f32 = -65.7;

/// Rooms outside of the waiting room's glass, which stay shut.
const ROOMS: [&[[f32; 2]]; 4] = [
    &[[14.7, -23.9], [WEST, -23.9], [WEST, -15.0], [14.7, -15.0]],
    &[
        [16.7, -35.0],
        [WEST, -35.0],
        [WEST, -26.9],
        [14.7, -26.9],
        [14.7, -31.6],
    ],
    &[
        [EAST, -37.4],
        [39.2, -37.4],
        [42.1, -34.4],
        [42.1, -17.7],
        [EAST, -17.7],
    ],
    &[
        [EAST, SOUTH],
        [39.2, SOUTH],
        [41.6, -63.4],
        [41.6, -56.4],
        [EAST, -56.4],
    ],
];

const COLUMNS: [[f32; 2]; 21] = [
    [12.6, -23.4],
    [12.6, -31.0],
    [12.6, -38.7],
    [12.6, -44.5],
    [12.6, -50.3],
    [12.6, -57.6],
    [12.6, -65.0],
    [27.3, -23.6],
    [18.9, -11.9],
    [18.9, -23.6],
    [18.9, -37.2],
    [18.9, -46.3],
    [18.9, -56.3],
    [36.4, -23.6],
    [36.4, -37.2],
    [36.4, -46.3],
    [36.4, -56.3],
    [36.4, -65.3],
    [38.4, -11.9],
    [38.4, -17.4],
    [0.0, -23.5],
];

/// Half of a column's width.
const COLUMN: f32 = 0.3;

/// Height of the ramp's pavement from the street to the bus lanes.
const RAMP: [[f32; 2]; 7] = [
    [-44.4, -0.4],
    [-36.0, -1.0],
    [-28.0, -1.9],
    [-20.0, -2.9],
    [-12.0, -3.9],
    [-4.0, LANE],
    [0.0, LANE],
];
/// Doors at the ramp, from north to south: the way in, and the way out.
const DOORS: [[f32; 2]; 2] = [[-21.4, -17.1], [-28.5, -22.8]];
const PORTAL: f32 = -9.3;
/// The pier between the doors reaches east to here.
const PIER: f32 = 1.95;

/// Middle of the escalators' upper landing, and the direction down.
const LANDING: Vec2 = Vec2::new(20.2, -17.8);
const DOWN: Vec2 = Vec2::new(0.9904, -0.1384);
/// Landing to landing, and half of the well's width.
const RUN: f32 = 11.4;
const HALF: f32 = 2.95;

/// Lights in the hall.  Lamps without a light stand between them.
const LIGHTS: [[f32; 2]; 18] = [
    [6.0, -22.0],
    [6.0, -40.0],
    [6.0, -57.0],
    [7.0, -72.0],
    [21.0, -73.5],
    [35.0, -73.5],
    [48.0, -73.0],
    [49.5, -58.0],
    [50.0, -42.0],
    [49.5, -26.0],
    [48.5, -9.0],
    [35.0, -5.5],
    [21.0, -5.5],
    [31.5, -16.0],
    [31.5, -29.0],
    [22.0, -43.0],
    [33.0, -48.0],
    [24.0, -61.0],
];
const LAMPS: [[f32; 2]; 12] = [
    [6.0, -31.0],
    [6.0, -48.5],
    [6.0, -65.0],
    [28.0, -73.5],
    [41.5, -73.5],
    [50.0, -50.0],
    [50.0, -34.0],
    [49.0, -17.5],
    [28.0, -5.0],
    [12.0, -11.5],
    [33.0, -22.5],
    [33.0, -59.0],
];

fn plan(p: [f32; 3]) -> Vec2 {
    Vec2::new(p[0], p[1]) - ORIGIN
}

fn ring(points: &[[f32; 2]]) -> Vec<Vec2> {
    points.iter().map(|p| Vec2::from(*p)).collect()
}

fn within(q: Vec2) -> bool {
    let near = q.x > -10.0 && q.x < 56.0 && q.y > -79.0 && q.y < 1.0;
    near && (contains(&ring(LEVEL.hall), q) || contains(&ring(LEVEL.mouth), q))
}

/// Outer walls, each with the height of the ceiling there.
fn walls() -> impl Iterator<Item = (Vec2, Vec2, f32)> {
    let rooms = [(LEVEL.hall, CEILING), (LEVEL.mouth, HIGH_CEILING)];
    let sides = rooms.into_iter().flat_map(|(room, top)| {
        let n = room.len();
        (0..n).map(move |i| (Vec2::from(room[i]), Vec2::from(room[(i + 1) % n]), top))
    });
    sides.filter(|(a, z, _)| {
        let portal = a.x < PORTAL + 0.1 && z.x < PORTAL + 0.1;
        let shared = a.x == 0.0 && z.x == 0.0 && a.y.min(z.y) > -36.0;
        !portal && !shared
    })
}

/// Walls, rooms, columns, and the pier between the doors.
pub(super) fn solids(tile: TileId) -> Vec<Obstacle> {
    if TileId::containing(MIDDLE.as_dvec2()) != tile {
        return Vec::new();
    }
    let solid = |a: Vec2, z: Vec2, radius: f32, top: f32| {
        super::solid(ORIGIN + a, ORIGIN + z, radius, [DATUM + LANE, DATUM + top])
    };
    let mut out: Vec<Obstacle> = walls().map(|(a, z, top)| solid(a, z, 0.0, top)).collect();
    for room in ROOMS {
        let sides = room.iter().zip(room.iter().cycle().skip(1));
        out.extend(sides.map(|(a, z)| solid((*a).into(), (*z).into(), 0.0, CEILING)));
    }
    out.extend(COLUMNS.map(|c| solid(c.into(), c.into(), COLUMN, CEILING)));
    let [north, south] = [DOORS[0][0], DOORS[1][1]];
    let (half, y) = ((north - south) / 2.0, (north + south) / 2.0);
    let [a, z] = [PORTAL + half, PIER - half].map(|x| Vec2::new(x, y));
    out.push(solid(a, z, half, HIGH_CEILING));
    out
}

/// Whether the hall takes the place of the tunnel's walls at `p`.
pub(crate) fn opens(p: Vec2) -> bool {
    builds(p) && (p - ORIGIN).x > PORTAL - 0.05
}

/// Whether the station's floor takes the place of a triangle of the lanes, or
/// the walls hide the triangle.
pub(crate) fn floors(corners: [Vec2; 3], world: Vec2) -> bool {
    corners.iter().all(|c| opens(c + world))
}

/// Whether the station builds the walls and the roof around a tunnel at `p`.
pub(crate) fn builds(p: Vec2) -> bool {
    let q = p - ORIGIN;
    q.x > PORTAL - 1.5 && q.x < 64.0 && q.y > -88.0 && q.y < 10.0
}

/// Whether a triangle of the land behind the doors slopes from the lanes up to
/// the plaza.
pub(crate) fn slopes(corners: [Vec3; 3], world: Vec2) -> bool {
    let z = corners.map(|c| c.z);
    let (lo, hi) = (z[0].min(z[1]).min(z[2]), z[0].max(z[1]).max(z[2]));
    let inside = |c: &Vec3| {
        let q = c.truncate() + (world - ORIGIN);
        q.x > PORTAL - 0.05 && q.x < 4.0 && q.y > -38.0 && q.y < -12.0
    };
    lo < DATUM - 1.5 && hi > lo + 0.6 && corners.iter().all(inside)
}

/// Whether the hall or the plaza has signs and furniture in place of the map's.
pub(crate) fn replaces(p: &Prop) -> bool {
    use PropKind::{
        Bench, BikeRack, Bollard, PublicArt, StreetLight, TrafficSignal, TrashCan, Tree,
    };
    if p.pos[2] < DATUM - 2.5 {
        return within(plan(p.pos)) && !matches!(p.kind, TrafficSignal);
    }
    let furniture = matches!(
        p.kind,
        Tree { .. } | Bench | StreetLight | BikeRack | TrashCan | Bollard | PublicArt { .. }
    );
    furniture && depot_plaza::covers(glam::dvec2(p.pos[0].into(), p.pos[1].into()))
}

/// Well of the escalators, counterclockwise.
pub(crate) fn well() -> [Vec2; 4] {
    let side = DOWN.perp() * HALF;
    let end = LANDING + DOWN * RUN;
    [LANDING - side, end - side, end + side, LANDING + side]
}

/// Whether a triangle of the ground, relative to a point in the world, must
/// leave the well open, or lies below the floor of the hall around the well.
pub(crate) fn opened(corners: [Vec2; 3], world: Vec2) -> bool {
    let t = corners.map(|c| c + (world - ORIGIN));
    let lo = |i: usize| t.iter().map(|p| p[i]).fold(f32::MAX, f32::min);
    let hi = |i: usize| t.iter().map(|p| p[i]).fold(f32::MIN, f32::max);
    if hi(0) < 11.0 || lo(0) > 34.0 || hi(1) < -27.0 || lo(1) > -11.0 {
        return false;
    }
    if contains(&ring(&DEPOT_HALL), (t[0] + t[1] + t[2]) / 3.0) {
        return true;
    }
    let w = well();
    let grid = (0..=12).flat_map(|i| (0..=6).map(move |j| (i as f32 / 12.0, j as f32 / 6.0)));
    let mut points = grid.map(|(u, v)| w[0].lerp(w[1], u).lerp(w[3].lerp(w[2], u), v));
    points.any(|q| contains(&t, q)) || t.iter().any(|q| contains(&w, *q))
}

fn ramp(x: f32) -> f32 {
    let i = RAMP.partition_point(|r| r[0] < x).clamp(1, RAMP.len() - 1);
    let ([x0, z0], [x1, z1]) = (RAMP[i - 1], RAMP[i]);
    z0 + (z1 - z0) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0)
}

struct Hall<'a> {
    b: Builder,
    p: &'a Palette,
    fine: bool,
}

/// Trees and the black trash can of the plaza, and riders' seats there.
fn plaza(site: &mut Site) {
    let tile = site.input.tile.id;
    let here = |p: Vec2| {
        let p = ORIGIN + p;
        (TileId::containing(p.as_dvec2()) == tile).then_some(p)
    };
    let wells = depot_plaza::WELLS.map(|p| (Vec2::from(p), 0.0, 5.5));
    let beds = depot_plaza::beds().map(|p| (p, 0.4, 3.8));
    let street = [(depot_plaza::BED_TREE.into(), 0.0, 5.0)];
    for (p, up, tall) in wells.into_iter().chain(beds).chain(street) {
        let Some(p) = here(p) else { continue };
        let mut r = Rng::at(p.x, p.y);
        let species = if up > 0.0 {
            r.pick(&[Species::Honeylocust, Species::Crabapple])
        } else {
            Species::Honeylocust
        };
        let foot = p.extend(site.ground(p, DATUM) + up);
        let tall = tall * r.range(0.85, 1.15);
        plant(site, foot, tall, 1.0, species, &mut r);
    }
    if let Some(p) = here(depot_plaza::CAN.into()) {
        site.add(Item::TrashCan, p.extend(site.ground(p, DATUM)), 0.0);
    }
    for (p, heading) in depot_plaza::BENCHES {
        let along = Vec2::from_angle(heading).perp();
        for k in [-0.5, 0.5] {
            let Some(p) = here(Vec2::from(p) + along * k) else {
                continue;
            };
            let pos = p.extend(site.ground(p, DATUM)).as_dvec3();
            site.out.rests.push(Rest {
                kind: RestKind::Seat,
                pos,
                heading: f64::from(heading),
            });
        }
    }
}

pub(super) fn build(site: &mut Site) {
    plaza(site);
    if TileId::containing(MIDDLE.as_dvec2()) != site.input.tile.id {
        return;
    }
    let shift = (ORIGIN.extend(DATUM).as_dvec3() - site.origin).as_vec3();
    let lib = site.lib;
    for fine in [true, false] {
        let mut h = Hall {
            b: Builder::new(),
            p: &lib.palette,
            fine,
        };
        h.b.sky = 46;
        h.draw();
        bed(site, &mut h.b);
        let out = if fine { &mut site.near } else { &mut site.far };
        out.merge(&h.b, Affine3A::from_translation(shift));
    }
    let world = |q: Vec2, z: f32| (ORIGIN + q).extend(DATUM + z);
    for l in LIGHTS {
        let at = world(l.into(), CEILING - 0.9).as_dvec3();
        let light = Light::point(at, kelvin(5000.0), 1000.0, 19.0);
        site.out.always.push(light.in_hall(CEILING - 0.9 - LANE));
    }
    // Daylight comes down the well, and the foot of the stair is as bright as
    // the hall above.
    for (u, z, candelas, reach) in [
        (6.0, 2.6, 900.0, 10.0),
        (7.5, -0.6, 2500.0, 11.0),
        (14.0, -2.7, 2000.0, 9.0),
    ] {
        let at = world(LANDING + DOWN * u, z).as_dvec3();
        let light = Light::point(at, kelvin(4500.0), candelas, reach);
        site.out.always.push(light);
    }

    let here = |f: Frame| Frame {
        o: f.o + shift,
        ..f
    };
    // On the pier between the doors, toward the lanes.
    let pier = Frame::facing(Vec3::new(1.97, -22.1, FLOOR + 2.75), 0.0);
    super::red_clock(site, &here(pier));
    let sheets = GATES.iter().map(|g| {
        let sheet = Sheet::Gate(g.name.to_owned());
        (here(g.screen()), sheet)
    });
    let upper = [
        Sheet::Buses(0),
        Sheet::Buses(1),
        Sheet::Buses(0),
        Sheet::Buses(1),
    ];
    let upper = depot_screens().map(here).into_iter().zip(upper);
    site.out.boards.push(Boards {
        station: STATION,
        origin: site.origin,
        sheets: sheets.chain(upper).collect(),
    });
    site.add(
        Item::TicketMachine,
        world(Vec2::new(28.1, -34.6), FLOOR),
        0.0,
    );

    let mut rest = |kind, q: Vec2, heading: f32| {
        site.out.rests.push(Rest {
            kind,
            pos: world(q, FLOOR).as_dvec3(),
            heading: f64::from(heading),
        });
    };
    for ([x, y], heading) in BENCHES {
        let along = Vec2::from_angle(heading).perp();
        for k in [-0.55, 0.55] {
            rest(RestKind::Seat, Vec2::new(x, y) + along * k, heading);
        }
    }
    for [x, y] in CANS {
        rest(RestKind::Can, Vec2::new(x, y), 0.0);
    }
}

/// Concrete from curb to wall in the hall, and just below the map's pavement on
/// the way in and out, and the crosswalk.
fn bed(site: &Site, b: &mut Builder) {
    const STEP: f32 = 2.0;
    let island = ring(LEVEL.island);
    let at = |q: Vec2| {
        if q.x > 0.0 {
            return LANE + 0.02;
        }
        let z = ramp(q.x);
        let hit = site
            .input
            .surface
            .at((ORIGIN + q).as_dvec2(), f64::from(DATUM + z), 1.2);
        hit.map_or(z, |h| h.z as f32 - DATUM) + 0.02
    };
    let pave = Skin::new(Surface::ConcreteRoad.into(), rgb(0xd6d2cc));
    for i in 0..33 {
        for j in 0..39 {
            let lo = Vec2::new(-9.3 + i as f32 * STEP, -78.0 + j as f32 * STEP);
            let corners = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y].map(|c| lo + c * STEP);
            let middle = lo + STEP / 2.0;
            let reached = corners.iter().any(|q| within(*q)) || within(middle);
            if !reached || corners.iter().all(|q| contains(&island, *q)) {
                continue;
            }
            b.quad(pave, corners.map(|q| q.extend(at(q) - 0.03)));
        }
    }
    // On the ramp, up to the walls on both sides.
    for i in 0..18 {
        let [x0, x1] = [i, i + 1].map(|i| PORTAL - 35.1 + i as f32 * 1.95);
        // Deeper by the street, where the pavement begins below the ramp.
        let z = |x: f32| ramp(x) - 0.05 - 0.2 * ((-38.0 - x) / 3.0).clamp(0.0, 1.0);
        let corners = [(x0, -28.5), (x1, -28.5), (x1, -17.1), (x0, -17.1)];
        b.quad(pave, corners.map(|(x, y)| Vec3::new(x, y, z(x))));
    }
    let white = Skin::new(Surface::ConcreteRoad.into(), WHITE);
    let (from, to) = (Vec2::new(45.6, -64.0), Vec2::new(53.0, -76.6));
    let across = (to - from).normalize();
    for k in 0..19 {
        let c = from.lerp(to, k as f32 / 18.0);
        let side = across.perp() * 0.75;
        let along = across * 0.16;
        let corners = [
            c + side - along,
            c - side - along,
            c - side + along,
            c + side + along,
        ];
        b.quad(white, corners.map(|q| q.extend(at(q) + 0.012)));
    }
}

/// Doors from the waiting room to a gate.
struct Gate {
    name: &'static str,
    /// Middle of the doors, in the plane of the glass.
    at: [f32; 2],
    /// Direction from the waiting room to the bus.
    heading: f32,
    /// Way along the glass from the doors to the sign, seen from inside.
    sign: f32,
}

const EASTWARD: f32 = 0.0;
const NORTHWARD: f32 = FRAC_PI_2;
const WESTWARD: f32 = std::f32::consts::PI;
const SOUTHWARD: f32 = -FRAC_PI_2;

const GATES: [Gate; 6] = [
    Gate {
        name: "B1",
        at: [37.3, -13.4],
        heading: NORTHWARD,
        sign: -1.5,
    },
    Gate {
        name: "B2",
        at: [EAST, -38.9],
        heading: EASTWARD,
        sign: 1.5,
    },
    Gate {
        name: "B3",
        at: [EAST, -48.0],
        heading: EASTWARD,
        sign: 1.5,
    },
    Gate {
        name: "B4",
        at: [20.6, SOUTH],
        heading: SOUTHWARD,
        sign: -1.5,
    },
    Gate {
        name: "B5",
        at: [WEST, -48.0],
        heading: WESTWARD,
        sign: -1.5,
    },
    Gate {
        name: "B6",
        at: [WEST, -38.9],
        heading: WESTWARD,
        sign: -1.5,
    },
];

impl Gate {
    /// The doors as seen from the waiting room.
    fn inside(&self) -> Frame {
        let at = Vec2::from(self.at).extend(FLOOR);
        Frame::facing(at, self.heading + std::f32::consts::PI)
    }

    /// Front of the screen above the doors.
    fn screen(&self) -> Frame {
        // The screen hangs from a wedge, turned toward the room.
        let f = self.inside().moved(-self.sign.signum() * 0.2, 2.92, 0.86);
        f.turned(self.sign.signum() * 0.35).moved(0.0, 0.0, 0.05)
    }
}

/// Benches against the restrooms' walls and between the ticket machines and
/// the gates, with the way a rider faces.
const BENCHES: [([f32; 2], f32); 8] = [
    ([24.8, -45.2], WESTWARD),
    ([24.8, -48.4], WESTWARD),
    ([24.8, -51.6], WESTWARD),
    ([29.2, -45.4], EASTWARD),
    ([30.7, -52.6], EASTWARD),
    ([30.7, -55.2], EASTWARD),
    ([34.8, -31.9], WESTWARD),
    ([34.8, -34.1], WESTWARD),
];
const CANS: [[f32; 2]; 3] = [[28.5, -59.6], [38.0, -16.6], [27.9, -28.0]];

/// Rails to lean on, along the glass, with the way that they run.
const RAILS: [([f32; 2], bool); 18] = [
    ([19.7, -40.9], true),
    ([19.7, -43.4], true),
    ([19.7, -45.0], true),
    ([19.7, -50.2], true),
    ([19.7, -52.8], true),
    ([19.7, -55.2], true),
    ([35.5, -40.9], true),
    ([35.5, -43.4], true),
    ([35.5, -45.0], true),
    ([35.5, -50.2], true),
    ([35.5, -52.8], true),
    ([35.5, -55.2], true),
    ([30.2, -14.4], false),
    ([32.4, -14.4], false),
    ([34.6, -14.4], false),
    ([23.6, -64.6], false),
    ([26.0, -64.6], false),
    ([28.4, -64.6], false),
];

impl Hall<'_> {
    fn draw(&mut self) {
        self.structure();
        self.waiting_room();
        self.escalators();
        self.portal();
        self.lamps();
        if self.fine {
            self.furniture();
            self.pipes();
        }
    }

    fn concrete(&self) -> Skin {
        Skin::new(Surface::ConcreteWall.into(), rgb(0xe8e6de))
    }

    fn block(&self, color: u32) -> Skin {
        Skin::new(self.p.blocks, rgb(color))
    }

    /// Runs `f`, and scales the texture coordinates to a tile of `size` meters.
    fn scaled(&mut self, size: f32, f: impl FnOnce(&mut Self)) {
        let mark = self.b.mark();
        f(self);
        self.b.map_uvs(mark, |uv| uv / size);
    }

    fn structure(&mut self) {
        let concrete = self.concrete();
        let dark = concrete.shaded(0.62);
        let island = ring(LEVEL.island);
        self.scaled(paving::PLANKS, |h| {
            let mark = h.b.mark();
            h.b.floor(h.p.planks, &polygon(&inset(&island, 0.18)), FLOOR, true);
            // The planks run north to south.
            h.b.map_uvs(mark, |uv| Vec2::new(uv.y, uv.x));
        });
        let curb = Skin::from(Surface::Sidewalk);
        self.b.band(curb, &island, LANE - 0.3, FLOOR);
        let inner = inset(&island, 0.18);
        for i in 0..island.len() {
            let j = (i + 1) % island.len();
            let q = [island[i], island[j], inner[j], inner[i]];
            self.b.quad(curb, q.map(|p| p.extend(FLOOR)));
        }

        // Walls face inward.
        for (a, z, top) in walls() {
            let f = Frame::wall(z.extend(0.0), a.extend(0.0));
            let len = a.distance(z);
            self.b
                .soiled(concrete, &f, [0.0, len, LANE - 0.4, top], 0.0);
            if !self.fine {
                continue;
            }
            let n = (len / 7.4).round() as i32;
            for k in 1..n {
                let u = len * k as f32 / n as f32;
                let omit = skip::BACK | skip::CAPS;
                self.b.bar(
                    concrete,
                    &f,
                    u - 0.3,
                    u + 0.3,
                    LANE - 0.4,
                    top,
                    0.0,
                    0.18,
                    omit,
                );
            }
        }
        // The part over the lanes stands lower than the part by the doors.
        let step = Frame::wall(Vec3::new(0.0, -12.6, 0.0), Vec3::new(0.0, -35.1, 0.0));
        self.b
            .rect(dark, &step, 0.0, 22.5, CEILING, HIGH_CEILING, 0.0);
        let hole: Vec<[f32; 2]> = well().iter().rev().map(|p| p.to_array()).collect();
        let slab = Polygon {
            outer: LEVEL.hall.to_vec(),
            holes: vec![hole],
        };
        self.b.floor(dark, &slab, CEILING, false);
        self.b.floor(dark, &slab, CEILING + 0.3, true);
        let mouth = polygon(&ring(LEVEL.mouth));
        self.b.floor(dark, &mouth, HIGH_CEILING, false);
        self.b
            .floor(Surface::Sidewalk, &mouth, HIGH_CEILING + 0.2, true);

        self.ribs(dark);
        for [x, y] in COLUMNS {
            let f = Frame::ground(Vec3::new(x, y, 0.0), 0.0);
            let top = if x == 0.0 { HIGH_CEILING } else { CEILING };
            let r = COLUMN;
            let ring =
                [[-r, -r], [r, -r], [r, r], [-r, r]].map(|p| f.at(p[0], p[1], 0.0).truncate());
            self.b.band(concrete, &ring, LANE - 0.3, top);
        }
        for x in [12.6, 18.9, 36.4] {
            let f = Frame::wall(
                Vec3::new(x + 0.25, -77.9, 0.0),
                Vec3::new(x + 0.25, -11.0, 0.0),
            );
            // The middle beams stop at the well.
            let len = if x == 12.6 || x > 30.0 { 67.0 } else { 54.0 };
            let omit = skip::TOP | skip::ENDS;
            self.b
                .bar(dark, &f, 0.0, len, CEILING - 0.35, CEILING, -0.5, 0.0, omit);
        }
    }

    /// Ribs of the deck above, from wall to wall.
    fn ribs(&mut self, k: Skin) {
        let hall = ring(LEVEL.hall);
        let well = well();
        let step = if self.fine { 2.4 } else { 7.2 };
        let mut y = -76.8;
        while y < -1.0 {
            let xs = |r: &[Vec2]| {
                let edges = (0..r.len()).map(|i| (r[i], r[(i + 1) % r.len()]));
                edges
                    .filter(|(a, z)| (a.y < y) != (z.y < y))
                    .map(|(a, z)| a.x + (z.x - a.x) * (y - a.y) / (z.y - a.y))
                    .fold((f32::MAX, f32::MIN), |m, x| (m.0.min(x), m.1.max(x)))
            };
            let (x0, x1) = xs(&hall);
            let (w0, w1) = xs(&well);
            let spans = if w0 < w1 {
                [(x0, w0), (w1, x1)]
            } else {
                [(x0, x1), (0.0, 0.0)]
            };
            let f = Frame::wall(Vec3::new(0.0, y, 0.0), Vec3::new(1.0, y, 0.0));
            for (a, z) in spans {
                let omit = skip::TOP | skip::ENDS;
                self.b
                    .bar(k, &f, a, z, CEILING - 0.26, CEILING, -0.28, 0.0, omit);
            }
            y += step;
        }
    }

    /// Wall from `a` to `z` with a skin on the right-hand face and one on the
    /// left-hand face.
    fn partition(&mut self, a: [f32; 2], z: [f32; 2], [front, back]: [Skin; 2]) {
        let [a, z] = [a, z].map(Vec2::from);
        let f = Frame::wall(a.extend(0.0), z.extend(0.0));
        let len = a.distance(z);
        self.scaled(paving::BLOCKS, |h| {
            h.b.rect(front, &f, 0.0, len, FLOOR, CEILING, 0.0);
            h.b.rect(back, &f.flipped(), -len, 0.0, FLOOR, CEILING, 0.2);
        });
    }

    /// Room which stays shut, with a skin for each wall.
    fn shut(&mut self, corners: &[[f32; 2]], skins: &[Skin]) {
        let ring = ring(corners);
        self.scaled(paving::BLOCKS, |h| {
            for i in 0..ring.len() {
                let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
                let f = Frame::wall(a.extend(0.0), z.extend(0.0));
                let skin = skins[i % skins.len()];
                h.b.rect(skin, &f, 0.0, a.distance(z), FLOOR, CEILING, 0.0);
            }
        });
    }

    fn door(&mut self, f: &Frame, u: f32, wide: f32) {
        let gray = self.p.painted(rgb(0x7f8b8e));
        self.b.bar(
            gray,
            f,
            u - wide / 2.0,
            u + wide / 2.0,
            0.0,
            2.15,
            0.0,
            0.03,
            skip::BACK,
        );
        if self.fine {
            let steel = self.p.steel;
            let edge = u + wide / 2.0 - 0.1;
            self.b
                .bar(steel, f, edge - 0.06, edge, 0.95, 1.02, 0.03, 0.08, 0);
        }
    }

    fn waiting_room(&mut self) {
        let gray = self.block(0xc3c2bb);
        let white = self.block(0xf6f4eb);
        let tan = self.block(0xfbe3b4);
        let teal = self.block(0x93c9c4);

        // Service rooms outside of the glass, and the shut rooms inside.
        let [lone, west, east, south] = ROOMS;
        self.shut(lone, &[gray, tan, gray, gray]);
        self.shut(west, &[gray]);
        self.shut(east, &[gray, gray, gray, gray, white]);
        self.shut(south, &[gray, gray, gray, gray, white]);
        let core = [
            [25.2, -55.6],
            [26.7, -55.6],
            [26.7, -59.0],
            [30.3, -59.0],
            [30.3, -48.9],
            [28.9, -48.9],
            [28.9, -43.7],
            [25.2, -43.7],
        ];
        self.shut(&core, &[teal]);
        let booth = [[WEST, -36.9], [27.55, -36.9], [27.55, -26.9], [WEST, -26.9]];
        self.shut(&booth, &[tan]);

        // Walls of the waiting room which are not glass.
        self.partition([27.65, NORTH], [WEST, NORTH], [gray, tan]);
        self.partition([27.65, -13.4], [27.65, NORTH], [gray, white]);
        self.partition([WEST, NORTH], [WEST, -15.0], [gray, tan]);
        self.partition([38.7, -17.7], [38.7, -13.4], [gray, white]);
        self.partition([WEST, -35.0], [WEST, -37.6], [gray, white]);

        self.glazing([38.7, -13.4], [27.65, -13.4], &[37.3]);
        self.glazing([EAST, -56.4], [EAST, -37.4], &[-48.0, -38.9]);
        self.glazing([WEST, SOUTH], [EAST, SOUTH], &[20.6, 30.1]);
        self.glazing([WEST, -37.6], [WEST, SOUTH], &[-38.9, -48.0]);
        // Shut doors from the lanes to the elevators.
        let entry = Frame::facing(Vec3::new(15.5, -25.4, FLOOR), WESTWARD);
        for f in [entry, entry.flipped()] {
            self.b.rect(gray, &f, -1.5, 1.5, 0.0, CEILING - FLOOR, 0.0);
        }
        self.door(&entry, -0.5, 0.98);
        self.door(&entry, 0.5, 0.98);

        self.booth();
        let east = Frame::facing(Vec3::new(30.3, 0.0, FLOOR), EASTWARD);
        self.door(&east, -50.2, 0.95);
        self.door(&east, -57.6, 0.95);
        let west = Frame::facing(Vec3::new(25.2, 0.0, FLOOR), WESTWARD);
        self.door(&west, 54.4, 0.95);
        let service = Frame::facing(Vec3::new(41.6, 0.0, FLOOR), EASTWARD);
        self.door(&service, -59.4, 0.95);
        self.door(&service, -60.4, 0.95);
        let lone = Frame::facing(Vec3::new(14.7, 0.0, FLOOR), WESTWARD);
        self.door(&lone, 22.8, 0.95);

        for g in &GATES {
            self.gate(g);
        }
    }

    /// Storefront from `a` to `z`, seen from the lanes.  `doors` gives the
    /// changing coordinate in the middle of each pair of doors.
    fn glazing(&mut self, a: [f32; 2], z: [f32; 2], doors: &[f32]) {
        const HEAD: f32 = 2.45;
        let [a, z] = [a, z].map(Vec2::from);
        let f = Frame::wall(a.extend(FLOOR), z.extend(FLOOR));
        let len = a.distance(z);
        let along = |v: f32| {
            let axis = usize::from(f.r.y.abs() > 0.5);
            (v - a[axis]) * f.r[axis]
        };
        let metal = self.p.painted(rgb(0xb9bcbd));
        let band = self.p.painted(rgb(0xe4e4df));
        let top = CEILING - FLOOR;
        let gray = self.concrete();
        self.b.bar(
            band,
            &f,
            0.0,
            len,
            HEAD + 0.08,
            HEAD + 0.72,
            -0.3,
            0.06,
            skip::ENDS,
        );
        self.b.bar(
            gray,
            &f,
            0.0,
            len,
            HEAD + 0.72,
            top,
            -0.2,
            0.0,
            skip::ENDS | skip::CAPS,
        );
        self.b.rect(self.p.clear, &f, 0.0, len, 0.0, HEAD, -0.05);
        let omit = if self.fine {
            0
        } else {
            !skip::FRONT & !skip::BACK
        };
        self.b
            .bar(metal, &f, 0.0, len, HEAD, HEAD + 0.08, -0.1, 0.0, omit);
        let mut posts = vec![0.03, len - 0.03];
        let mut spans = vec![0.0];
        for d in doors {
            let u = along(*d);
            posts.extend([u - 1.0, u, u + 1.0]);
            spans.extend([u - 1.0, u + 1.0]);
        }
        spans.push(len);
        spans.sort_by(f32::total_cmp);
        for w in spans.as_chunks::<2>().0 {
            let [u0, u1] = *w;
            if u1 - u0 < 0.3 {
                continue;
            }
            let n = ((u1 - u0) / 1.55).round().max(1.0);
            posts.extend((1..n as i32).map(|k| u0 + (u1 - u0) * k as f32 / n));
            for v in [0.0, 1.02] {
                self.b
                    .bar(metal, &f, u0, u1, v, v + 0.06, -0.09, -0.01, skip::ENDS);
            }
        }
        for u in posts {
            self.b.bar(
                metal,
                &f,
                u - 0.03,
                u + 0.03,
                0.0,
                HEAD,
                -0.1,
                0.0,
                skip::CAPS,
            );
        }
        if !self.fine {
            return;
        }
        for d in doors {
            let u = along(*d);
            for (u0, u1) in [(u - 0.96, u - 0.03), (u + 0.03, u + 0.96)] {
                for (a, z, v0, v1) in [
                    (u0, u0 + 0.09, 0.02, 2.2),
                    (u1 - 0.09, u1, 0.02, 2.2),
                    (u0, u1, 0.02, 0.28),
                    (u0, u1, 0.92, 1.06),
                    (u0, u1, 2.1, 2.24),
                ] {
                    self.b.bar(metal, &f, a, z, v0, v1, -0.08, -0.02, 0);
                }
                let pull = if u0 < u { u1 - 0.14 } else { u0 + 0.14 };
                let bar = [f.at(pull, 0.86, 0.06), f.at(pull, 1.3, 0.06)];
                self.b.pipe(self.p.steel, &bar, 0.014, 5);
            }
        }
    }

    /// Round sign on the glass, and the screen's wedge above the doors.
    fn gate(&mut self, g: &Gate) {
        let f = g.inside();
        let black = self.p.painted(rgb(0x111213));
        for (f, u) in [(f, g.sign), (f.flipped(), -g.sign)] {
            let at = f.moved(u, 1.72, 0.125);
            self.b.disc(black, at.o, at.n, 0.29, 20);
            let text = |h| Text::new(Font::Black, h, WHITE);
            let top = at.moved(-0.01, 0.1, 0.004);
            self.p
                .label(&mut self.b, &top, "GATE", &text(0.062).oblique());
            let name = at.moved(0.0, -0.13, 0.004);
            self.p.label(&mut self.b, &name, g.name, &text(0.18));
        }
        let screen = g.screen();
        let white = self.p.painted(rgb(0xdfe0dc));
        let wedge = f.moved(-g.sign.signum() * 0.2, 0.0, 0.0);
        // The end beside the sign stays close to the glass.
        let (near, far) = (0.25, 0.75);
        let (d0, d1) = if g.sign > 0.0 {
            (far, near)
        } else {
            (near, far)
        };
        let (u0, u1) = (-0.75, 0.75);
        for (v, up) in [(2.52, false), (2.72, true)] {
            let q = [(u0, 0.0), (u0, d0), (u1, d1), (u1, 0.0)].map(|(u, d)| wedge.at(u, v, d));
            let q = if up { q } else { [q[3], q[2], q[1], q[0]] };
            self.b.quad(white, q);
        }
        let face = [(u0, d0), (u1, d1)].map(|(u, d)| wedge.at(u, 2.52, d));
        let lift = Vec3::Z * 0.2;
        self.b
            .quad(white, [face[0], face[1], face[1] + lift, face[0] + lift]);
        let case = screen.moved(0.0, 0.0, -0.05);
        self.b
            .bar(black, &case, -0.55, 0.55, -0.32, 0.32, 0.0, 0.045, 0);
        let arm = [case.at(0.0, 0.0, 0.0), wedge.at(0.0, 2.7, 0.2)];
        self.b.pipe(self.p.steel, &arm, 0.03, 6);
    }

    /// Ticket window, machines, and elevators.
    fn booth(&mut self) {
        let p = self.p;
        let east = Frame::facing(Vec3::new(27.55, -31.9, FLOOR), EASTWARD);
        let white = p.painted(rgb(0xd4d5d2));
        let green = p.lamp(Lamp::PanelGreen);
        let north = Frame::facing(Vec3::new(23.0, -26.9, FLOOR), NORTHWARD);
        // Soffit around the corner, with a green line along the edge.
        self.b.bar(white, &east, -5.0, 5.9, 2.85, 3.5, 0.0, 0.9, 0);
        self.b
            .bar(white, &north, -4.55, 4.5, 2.85, 3.5, 0.0, 0.9, 0);
        self.b
            .bar(green, &east, -5.0, 5.92, 2.83, 2.87, 0.86, 0.92, skip::BACK);
        self.b.bar(
            green,
            &north,
            -5.45,
            4.5,
            2.83,
            2.87,
            0.86,
            0.92,
            skip::BACK,
        );
        let dark = p.void;
        self.b.rect(dark, &east, 1.0, 4.0, 1.05, 2.0, 0.012);
        self.b.rect(p.film, &east, 1.0, 4.0, 1.05, 2.0, 0.03);
        self.b
            .bar(p.steel, &east, 0.9, 4.1, 0.98, 1.05, 0.0, 0.32, skip::BACK);
        for u in [20.25, 22.95] {
            let u = 23.0 - u;
            self.b.bar(
                p.steel,
                &north,
                u - 0.66,
                u + 0.66,
                0.0,
                2.25,
                0.0,
                0.03,
                skip::BACK,
            );
            self.b
                .rect(dark, &north, u - 0.01, u + 0.01, 0.0, 2.13, 0.034);
        }
        self.door(&north, 23.0 - 25.9, 1.0);
        if !self.fine {
            return;
        }
        for u in [1.0, 1.75, 2.5, 3.25, 4.0] {
            self.b.bar(
                p.steel,
                &east,
                u - 0.03,
                u + 0.03,
                1.05,
                2.0,
                0.01,
                0.06,
                skip::BACK,
            );
        }
        self.b
            .bar(p.steel, &east, 0.97, 4.03, 2.0, 2.06, 0.0, 0.06, skip::BACK);
        p.logo(
            &mut self.b,
            &east.moved(2.5, 2.52, 0.03),
            Logo::OlderRed,
            0.3,
        );
        let text = Text::new(Font::Narrow, 0.11, rgb(0x232323)).track(0.05);
        let at = east.moved(2.5, 2.2, 0.012);
        p.label(&mut self.b, &at, "INFORMATION - TICKETING", &text);
        for u in [1.6, 2.5, 3.4] {
            let lens = east.at(u, 2.845, 0.45);
            self.b.disc(p.lamp(Lamp::Warm), lens, Vec3::NEG_Z, 0.06, 10);
        }
        // Yellow phone with a blue lamp, on a red panel.
        let f = Frame::facing(Vec3::new(EAST, -36.6, FLOOR), WESTWARD);
        self.b
            .rect(p.painted(rgb(0xb01f27)), &f, -0.45, 0.45, 0.0, 2.45, 0.012);
        let yellow = p.painted(rgb(0xf0b41c));
        self.b.bar(yellow, &f, -0.14, 0.14, 0.95, 2.0, 0.0, 0.2, 0);
        self.b
            .rect(p.lamp(Lamp::PanelBlue), &f, -0.11, 0.11, 1.68, 1.86, 0.205);
        self.b.rect(p.steel, &f, -0.09, 0.09, 1.02, 1.4, 0.205);
        let text = Text::new(Font::Sans, 0.036, rgb(0x141414));
        p.label(&mut self.b, &f.moved(0.0, 1.5, 0.205), "EMERGENCY", &text);
    }

    /// Stair between two escalators, from the bus level to the entrance.
    fn escalators(&mut self) {
        let p = self.p;
        let side = DOWN.extend(0.0).cross(Vec3::Z);
        let f = Frame {
            o: LANDING.extend(0.0),
            r: DOWN.extend(0.0),
            up: Vec3::Z,
            n: side,
        };
        // Level at both ends.
        const FLAT: f32 = 1.3;
        let rise = LOBBY - FLOOR;
        let height = |u: f32| {
            let t = ((u - FLAT) / (RUN - 2.0 * FLAT - 0.6)).clamp(0.0, 1.0);
            LOBBY - rise * t
        };
        let foot = RUN - FLAT - 0.6;
        let ends = [0.0, FLAT, foot, RUN - 0.6];
        // Daylight from the hall above fades toward the foot.
        const SKY: [u8; 3] = [190, 150, 110];
        let sky = self.b.sky;
        let tan = self.block(0xfbe3b4);
        let pale = p.painted(rgb(0xd9d6cc));
        let steel = p.steel;
        let rubber = p.painted(rgb(0x161718));

        // Faces which follow the slope, `v` meters above the steps.
        let slope = |b: &mut Builder, k: Skin, d: f32, v: [f32; 2], out: f32| {
            for (w, sky) in ends.windows(2).zip(SKY) {
                b.sky = sky;
                let at = |u: f32, v: f32| f.at(u, height(u) + v, d);
                let q = [
                    at(w[0], v[0]),
                    at(w[1], v[0]),
                    at(w[1], v[1]),
                    at(w[0], v[1]),
                ];
                b.quad(
                    k,
                    if out > 0.0 {
                        q
                    } else {
                        [q[1], q[0], q[3], q[2]]
                    },
                );
            }
        };
        let level = |b: &mut Builder, k: Skin, [d0, d1]: [f32; 2], v: f32| {
            for (w, sky) in ends.windows(2).zip(SKY) {
                b.sky = sky;
                let at = |u: f32, d: f32| f.at(u, height(u) + v, d);
                b.quad(k, [at(w[0], d1), at(w[1], d1), at(w[1], d0), at(w[0], d0)]);
            }
        };
        // Block walls close off the sides down to the floor.
        self.scaled(paving::BLOCKS, |h| {
            for (d, out) in [(2.6, 1.0f32), (-2.6, -1.0)] {
                for w in ends.windows(2) {
                    let foot = |u: f32| f.at(u, FLOOR, d);
                    let head = |u: f32| f.at(u, (height(u) - 0.25).max(FLOOR), d);
                    let q = [foot(w[0]), foot(w[1]), head(w[1]), head(w[0])];
                    h.b.quad(
                        tan,
                        if out > 0.0 {
                            q
                        } else {
                            [q[1], q[0], q[3], q[2]]
                        },
                    );
                }
            }
            let back = Frame::wall(f.at(0.0, 0.0, -2.6), f.at(0.0, 0.0, 2.6));
            h.b.rect(tan, &back, 0.0, 5.2, FLOOR, LOBBY, 0.0);
        });
        for (d, out) in [(2.61, 1.0), (-2.61, -1.0)] {
            slope(&mut self.b, steel.into(), d, [-0.35, 0.12], out);
        }

        let steps = |b: &mut Builder, k: Skin, nose: Skin, [d0, d1]: [f32; 2], n: usize| {
            let (going, step) = ((foot - FLAT) / n as f32, rise / n as f32);
            for i in 0..n {
                let (u, v) = (FLAT + going * i as f32, LOBBY - step * (i + 1) as f32);
                b.sky = 180 - (80 * i / n) as u8;
                let q = [(u, d1), (u + going, d1), (u + going, d0), (u, d0)];
                b.quad(k, q.map(|(u, d)| f.at(u, v, d)));
                let q = [(d1, v), (d0, v), (d0, v + step), (d1, v + step)];
                b.quad(nose, q.map(|(d, v)| f.at(u, v, d)));
            }
        };
        let count = if self.fine { 28 } else { 7 };
        let riser = p.painted(rgb(0xb09c7c));
        steps(&mut self.b, pale, riser, [-0.85, 0.85], count);
        if self.fine {
            // Metal along the edge of each tread.
            let nose = p.painted(rgb(0x6e6c68));
            let (going, step) = ((foot - FLAT) / count as f32, rise / count as f32);
            for i in 0..count {
                let u = FLAT + going * i as f32 + 0.008;
                let top = LOBBY - step * i as f32;
                self.b.sky = 180 - (80 * i / count) as u8;
                let q = [
                    (0.85, top - 0.03),
                    (-0.85, top - 0.03),
                    (-0.85, top),
                    (0.85, top),
                ];
                self.b.quad(nose, q.map(|(d, v)| f.at(u, v, d)));
            }
        }
        let tread = Skin::new(Surface::MetalTread.into(), rgb(0x9a9ea0));
        let count = if self.fine { 21 } else { 7 };
        for d in [-1.75, 1.75] {
            steps(
                &mut self.b,
                tread,
                tread.shaded(0.55),
                [d - 0.5, d + 0.5],
                count,
            );
        }
        // The stair's landings.
        let pale = Skin::new(Surface::Sidewalk.into(), rgb(0xbdb9b1));
        let lower = p.painted(rgb(0xb9b5ae));
        let sheet = |b: &mut Builder, k: Skin, [u0, u1]: [f32; 2], [d0, d1]: [f32; 2], z: f32| {
            let q = [(u0, d1), (u1, d1), (u1, d0), (u0, d0)];
            b.quad(k, q.map(|(u, d)| f.at(u, z, d)));
        };
        self.b.sky = SKY[0];
        sheet(&mut self.b, pale, [0.0, FLAT], [-0.85, 0.85], LOBBY);
        self.b.sky = SKY[2];
        let end = RUN - 0.6;
        sheet(
            &mut self.b,
            lower,
            [foot, end],
            [-0.85, 0.85],
            FLOOR + 0.004,
        );

        // Dark plates lead onto the escalators, past a comb, to level steps
        // with yellow edges.
        let plate = Skin::new(Surface::MetalTread.into(), rgb(0x6c7078));
        let yellow = p.painted(rgb(0xd9a21c));
        for middle in [-1.75f32, 1.75] {
            for (z, sky, plates, level) in [
                (LOBBY, SKY[0], [-1.5, 0.2], [0.2, FLAT]),
                (FLOOR, SKY[2], [end - 0.2, end + 1.5], [foot, end - 0.2]),
            ] {
                self.b.sky = sky;
                let wide = [middle - 0.86, middle + 0.86];
                sheet(&mut self.b, plate, plates, wide, z + 0.008);
                let wide = [middle - 0.5, middle + 0.5];
                sheet(&mut self.b, tread, level, wide, z + 0.01);
                if !self.fine {
                    continue;
                }
                let half = (level[0] + level[1]) / 2.0;
                for u in [level[0], half, level[1] - 0.04] {
                    sheet(&mut self.b, yellow, [u, u + 0.04], wide, z + 0.014);
                }
                for d in [wide[0], wide[1] - 0.04] {
                    sheet(&mut self.b, yellow, level, [d, d + 0.04], z + 0.014);
                }
            }
        }

        // Handrails turn around the ends in half circles, and bend where the
        // slope starts.
        const TURN: f32 = 0.355;
        let turns = if self.fine { 10 } else { 4 };
        let turn = |u: f32, side: f32| {
            let floor = height(u);
            (0..=turns).map(move |i| {
                let a = std::f32::consts::PI * i as f32 / turns as f32;
                Vec2::new(u + side * TURN * a.sin(), floor + 0.575 - TURN * a.cos())
            })
        };
        let bend = |u: f32| {
            let at = |u: f32| Vec2::new(u, height(u) + 0.93);
            let (a, m, z) = (at(u - 0.45), at(u), at(u + 0.45));
            (0..=5).map(move |i| {
                let t = i as f32 / 5.0;
                a.lerp(m, t).lerp(m.lerp(z, t), t)
            })
        };
        let mut rail: Vec<Vec2> = turn(0.0, -1.0).collect();
        rail.extend(bend(FLAT));
        rail.extend(bend(foot));
        rail.extend(turn(end, 1.0).rev());
        let shoe = p.painted(rgb(0x2b2f36));
        for middle in [-1.75f32, 1.75] {
            for d in [middle - 0.68, middle + 0.68] {
                level(&mut self.b, steel.into(), [d - 0.18, d + 0.18], 0.12);
                slope(&mut self.b, steel.into(), d - 0.18, [-0.3, 0.12], -1.0);
                slope(&mut self.b, steel.into(), d + 0.18, [-0.3, 0.12], 1.0);
                slope(&mut self.b, p.clear.into(), d, [0.12, 0.88], 1.0);
                for (u, side, sky) in [(0.0, -1.0, SKY[0]), (end, 1.0, SKY[2])] {
                    self.b.sky = sky;
                    let glass: Vec<Vec2> = turn(u, side).collect();
                    for w in glass.windows(2) {
                        let q = [(u, w[0].y), (w[0].x, w[0].y), (w[1].x, w[1].y), (u, w[1].y)];
                        let q = if side > 0.0 {
                            q
                        } else {
                            [q[1], q[0], q[3], q[2]]
                        };
                        self.b.quad(p.clear, q.map(|(u, v)| f.at(u, v, d)));
                    }
                    let z = height(u);
                    let a = if side < 0.0 { u - 0.3 } else { u };
                    let (d0, d1) = (d - 0.19, d + 0.19);
                    self.b
                        .bar(shoe, &f, a, a + 0.3, z, z + 0.2, d0, d1, skip::BOTTOM);
                }
                self.b.sky = SKY[1];
                let rail: Vec<Vec3> = rail.iter().map(|q| f.at(q.x, q.y, d)).collect();
                self.b
                    .pipe(rubber, &rail, 0.035, if self.fine { 8 } else { 4 });
            }
        }
        for d in [-0.72, 0.72] {
            let rail = ends[1..3]
                .iter()
                .map(|&u| f.at(u, height(u) + 0.95, d))
                .collect::<Vec<_>>();
            self.b.pipe(rubber, &rail, 0.02, 6);
            for k in 0..=4 {
                let u = FLAT + (foot - FLAT) * k as f32 / 4.0;
                let post = [f.at(u, height(u), d), f.at(u, height(u) + 0.95, d)];
                self.b.pipe(rubber, &post, 0.018, 5);
            }
        }
        // Edges of the floors around the well.
        self.b.sky = SKY[1];
        let w = well();
        for i in 0..4 {
            let f = Frame::wall(w[(i + 1) % 4].extend(0.0), w[i].extend(0.0));
            let len = w[i].distance(w[(i + 1) % 4]);
            let white = p.painted(rgb(0xe8e7e2));
            self.b.rect(white, &f, 0.0, len, CEILING, LOBBY, 0.0);
        }
        self.b.sky = sky;
    }

    /// Two doorways at the foot of the open ramp, with their steel curtains
    /// rolled up, and the ramp's walls.
    fn portal(&mut self) {
        let concrete = self.concrete();
        let steel = Skin::new(Surface::MetalGalvanized.into(), WHITE);
        let f = Frame::wall(Vec3::new(PORTAL, -17.1, 0.0), Vec3::new(PORTAL, -28.5, 0.0));
        self.b.shaded(150, |b| {
            b.bar(concrete, &f, -0.6, 12.0, HIGH_CEILING, 1.0, -0.4, 0.0, 0);
        });
        // The pier reaches back to the lanes.
        let pier = Frame::wall(Vec3::new(-8.7, -22.8, 0.0), Vec3::new(1.95, -22.8, 0.0));
        self.b.bar(
            concrete,
            &pier,
            -0.6,
            10.65,
            LANE - 0.4,
            HIGH_CEILING,
            -1.4,
            0.0,
            skip::CAPS,
        );
        // Daylight falls down the ramp onto the end of the pier.
        self.b.shaded(120, |b| {
            b.rect(concrete, &f, 4.3, 5.7, LANE - 0.4, HIGH_CEILING, 0.005);
        });
        for [y0, y1] in DOORS {
            let (u0, u1) = (-17.1 - y1, -17.1 - y0);
            let drum = [f.at(u0 + 0.05, -0.05, 0.3), f.at(u1 - 0.05, -0.05, 0.3)];
            self.b.tube(steel, drum[0], drum[1], 0.26, 0.26, 14, true);
            for u in [u0 + 0.06, u1 - 0.06] {
                self.b.bar(
                    steel,
                    &f,
                    u - 0.06,
                    u + 0.06,
                    -4.6,
                    0.0,
                    0.0,
                    0.12,
                    skip::BACK,
                );
            }
            if self.fine {
                let yellow = self.p.painted(rgb(0xf2c21d));
                let sign = f.moved((u0 + u1) / 2.0, -0.06, 0.57);
                self.b
                    .bar(yellow, &sign, -0.42, 0.42, -0.13, 0.13, -0.02, 0.0, 0);
                let text = Text::new(Font::Highway, 0.15, rgb(0x141414));
                let at = sign.moved(0.0, -0.075, 0.004);
                self.p.label(&mut self.b, &at, "12'-3\"", &text);
            }
        }

        // Walls of the open ramp, seen from both sides.
        for (y, inward, tops) in [(-17.1, 1.0, [0.45, 0.85]), (-28.5, -1.0, [0.7, 1.15])] {
            let [west, east] = [-44.4, PORTAL];
            let n = if self.fine { 9 } else { 3 };
            for k in 0..n {
                let at = |k: i32| west + (east - west) * k as f32 / n as f32;
                let (x0, x1) = (at(k), at(k + 1));
                let top = |x: f32| {
                    let t = (x - west) / (east - west);
                    tops[0] + (tops[1] - tops[0]) * t
                };
                let point = |x: f32, back: f32, z: f32| Vec3::new(x, y + back * inward, z);
                let turn = |q: [Vec3; 4]| {
                    if inward > 0.0 {
                        q
                    } else {
                        [q[1], q[0], q[3], q[2]]
                    }
                };
                let low = |x: f32| ramp(x) - 0.4;
                self.b.shaded(200, |b| {
                    let face = [
                        point(x0, 0.0, low(x0)),
                        point(x1, 0.0, low(x1)),
                        point(x1, 0.0, top(x1)),
                        point(x0, 0.0, top(x0)),
                    ];
                    b.quad(concrete, turn(face));
                    let cap = [
                        point(x0, 0.0, top(x0)),
                        point(x1, 0.0, top(x1)),
                        point(x1, 0.35, top(x1)),
                        point(x0, 0.35, top(x0)),
                    ];
                    b.quad(concrete, turn(cap));
                    let back = [
                        point(x1, 0.35, -0.8),
                        point(x0, 0.35, -0.8),
                        point(x0, 0.35, top(x0)),
                        point(x1, 0.35, top(x1)),
                    ];
                    b.quad(concrete, turn(back));
                });
            }
        }
        if !self.fine {
            return;
        }
        let white = self.p.painted(rgb(0xeeeeea));
        let sign = Frame::wall(Vec3::new(-6.6, -22.83, -2.2), Vec3::new(-5.0, -22.83, -2.2));
        self.b
            .bar(white, &sign, 0.0, 0.92, -0.62, 0.62, 0.0, 0.01, skip::BACK);
        let lines = [
            "ATTENTION",
            "OPERATORS",
            "STAY TO THE LEFT",
            "ON THE RAMP",
            "WHEN EXITING",
        ];
        for (k, line) in lines.into_iter().enumerate() {
            let text = Text::new(Font::Sans, 0.085, rgb(0x1a2a6c));
            let at = sign.moved(0.46, 0.38 - k as f32 * 0.21, 0.014);
            self.p.label_within(&mut self.b, &at, line, &text, 0.82);
        }
    }

    /// Round lamps that hang below the ribs.
    fn lamps(&mut self) {
        let lens = self.p.lamp(Lamp::Ceiling);
        let shell = self.p.painted(rgb(0xc8cac9));
        let sides = if self.fine { 14 } else { 5 };
        for [x, y] in LIGHTS.into_iter().chain(LAMPS) {
            let at = Vec3::new(x, y, CEILING - 0.55);
            self.b
                .tube(shell, at, at + Vec3::Z * 0.16, 0.24, 0.12, sides, false);
            self.b.disc(lens, at, Vec3::NEG_Z, 0.21, sides);
            if self.fine {
                self.b
                    .pipe(shell, &[at + Vec3::Z * 0.15, at.with_z(CEILING)], 0.015, 4);
            }
        }
        // Green exit signs by the doors to the gates.
        if self.fine {
            for g in &GATES {
                let f = g.inside().moved(g.sign.signum() * 0.85, 2.58, 0.4);
                let black = self.p.painted(rgb(0x18191a));
                self.b.bar(black, &f, -0.16, 0.16, -0.1, 0.1, -0.03, 0.0, 0);
                let text = Text::new(Font::Sans, 0.11, rgb(0x35e06a));
                self.p
                    .label(&mut self.b, &f.moved(0.0, -0.055, 0.004), "EXIT", &text);
            }
        }
    }

    fn furniture(&mut self) {
        let p = self.p;
        let yellow = p.painted(rgb(0xf0bd22));
        for [x, y] in [
            [2.9, -21.7],
            [2.9, -22.9],
            [37.4, -12.0],
            [20.6, -67.0],
            [38.5, -48.0],
            [16.7, -48.0],
        ] {
            let floor = if x < 9.0 { LANE - 0.05 } else { FLOOR };
            let at = Vec3::new(x, y, floor);
            self.b
                .tube(yellow, at, at + Vec3::Z * 1.12, 0.085, 0.085, 12, true);
        }
        for ([x, y], north) in RAILS {
            let heading = if north { NORTHWARD } else { EASTWARD };
            self.lean(&Frame::facing(Vec3::new(x, y, FLOOR), heading - NORTHWARD));
        }
        for ([x, y], heading) in BENCHES {
            self.bench(&Frame::facing(Vec3::new(x, y, FLOOR), heading));
        }
        for [x, y] in CANS {
            for k in [-0.36, 0.36] {
                self.can(Vec3::new(x + k, y, FLOOR));
            }
        }
        // Electrical boxes.
        let gray = p.painted(rgb(0x9fa3a4));
        for (y, z) in [(-9.0, 0.9), (-31.0, 0.7), (-52.0, 0.8)] {
            let f = Frame::facing(Vec3::new(54.4, y, FLOOR + z), WESTWARD);
            self.b.bar(gray, &f, -0.3, 0.3, 0.0, 0.9, 0.0, 0.2, 0);
        }
    }

    /// Metal between two curves in the plane of `f`, both from left to right
    /// over the top, and from `d[0]` to `d[1]` deep.
    fn bent(&mut self, f: &Frame, outer: &[Vec2], inner: &[Vec2], d: [f32; 2]) {
        let silver = self.p.painted(rgb(0xb4b8bb));
        let at = |p: Vec2, d: f32| f.at(p.x, p.y, d);
        for (o, i) in outer.windows(2).zip(inner.windows(2)) {
            let [back, front] = d;
            for q in [
                [
                    at(i[0], front),
                    at(i[1], front),
                    at(o[1], front),
                    at(o[0], front),
                ],
                [
                    at(o[0], back),
                    at(o[1], back),
                    at(i[1], back),
                    at(i[0], back),
                ],
                [
                    at(o[0], front),
                    at(o[1], front),
                    at(o[1], back),
                    at(o[0], back),
                ],
                [
                    at(i[1], front),
                    at(i[0], front),
                    at(i[0], back),
                    at(i[1], back),
                ],
            ] {
                self.b.quad(silver, q);
            }
        }
    }

    /// Loop of flat metal with round corners and wood on top, at the height of
    /// the hips.
    fn lean(&mut self, f: &Frame) {
        let wood = self.p.painted(rgb(0x7c4530));
        let (wide, high, deep) = (0.46, 0.8, 0.1);
        let ring = |cut: f32| {
            const ROUND: f32 = 0.09;
            let half = Vec2::new(wide, high / 2.0) - ROUND;
            let corners = [
                (-1.0, -1.0),
                (-1.0, 1.0),
                (1.0, 1.0),
                (1.0, -1.0),
                (-1.0, -1.0),
            ];
            let mut out: Vec<Vec2> = (0..5)
                .flat_map(|k| (0..=3).map(move |i| (k, i as f32 / 3.0)))
                .map(|(k, t)| {
                    let turn = Vec2::from_angle(-FRAC_PI_2 * (k as f32 + 1.0 + t));
                    let c = Vec2::from(corners[k]) * half + Vec2::Y * high / 2.0;
                    c + turn * (ROUND - cut)
                })
                .collect();
            // The fifth corner only closes the loop.
            out.truncate(17);
            out
        };
        self.bent(f, &ring(0.0), &ring(0.02), [-deep, deep]);
        self.b.bar(
            wood,
            f,
            -0.3,
            0.3,
            high - 0.01,
            high + 0.012,
            -deep - 0.004,
            deep + 0.004,
            0,
        );
    }

    /// Thick dark wood on bent metal legs, with an armrest in the middle.
    fn bench(&mut self, f: &Frame) {
        let wood = self.p.painted(rgb(0x5e2c20));
        let silver = self.p.painted(rgb(0xb4b8bb));
        const DEEP: f32 = 0.25;
        self.b
            .bar(wood, f, -0.76, 0.76, 0.32, 0.455, -DEEP, DEEP, 0);
        let curve = |r: Vec2| -> Vec<Vec2> {
            let q = (0..=6).map(|i| Vec2::from_angle(FRAC_PI_2 * (1.0 - i as f32 / 6.0)));
            q.map(|a| Vec2::new(0.74, 0.0) + a * r).collect()
        };
        let (outer, inner) = (curve(Vec2::new(0.36, 0.46)), curve(Vec2::new(0.29, 0.32)));
        for left in [false, true] {
            let side = |c: &[Vec2]| -> Vec<Vec2> {
                if left {
                    c.iter().rev().map(|p| Vec2::new(-p.x, p.y)).collect()
                } else {
                    c.to_vec()
                }
            };
            for d in [[DEEP - 0.08, DEEP], [-DEEP, 0.08 - DEEP]] {
                self.bent(f, &side(&outer), &side(&inner), d);
            }
            // Plate beside the wood, and the foot between the legs.
            let plate = &outer[..3];
            let under: Vec<Vec2> = plate.iter().map(|p| *p - Vec2::Y * 0.02).collect();
            self.bent(f, &side(plate), &side(&under), [0.08 - DEEP, DEEP - 0.08]);
            let u = if left { -1.1 } else { 1.03 };
            self.b.bar(
                silver,
                f,
                u,
                u + 0.07,
                0.0,
                0.015,
                -DEEP,
                DEEP,
                skip::BOTTOM,
            );
        }
        for (v0, v1, d0, d1) in [
            (0.52, 0.535, -0.28, 0.28),
            (0.3, 0.52, 0.265, 0.28),
            (0.3, 0.52, -0.28, -0.265),
        ] {
            self.b.bar(silver, f, -0.03, 0.03, v0, v1, d0, d1, 0);
        }
    }

    fn can(&mut self, at: Vec3) {
        let red = self.p.painted(rgb(0xa8202a));
        let shape = [
            (0.22, 0.0),
            (0.29, 0.1),
            (0.29, 0.82),
            (0.24, 0.9),
            (0.0, 0.92),
        ];
        self.b.lathe(red, at, &shape, 14);
        let dark = self.p.void;
        self.b.disc(dark, at + Vec3::Z * 0.925, Vec3::Z, 0.12, 12);
    }

    /// Sprinkler mains and drains below the ribs, and the round duct over the
    /// waiting room.
    fn pipes(&mut self) {
        let gray = self.p.painted(rgb(0x8d9090));
        let pale = self.p.painted(rgb(0xc4c6c4));
        let z = CEILING - 0.42;
        let runs: [(&[[f32; 2]], f32, Skin); 8] = [
            (&[[3.0, -76.0], [3.0, -14.5]], 0.06, gray),
            (
                &[[8.4, -76.0], [8.4, -10.0], [22.5, -2.0], [52.0, -2.0]],
                0.05,
                gray,
            ),
            (
                &[[8.9, -76.0], [8.9, -10.4], [22.6, -2.6], [51.4, -2.6]],
                0.08,
                pale,
            ),
            (&[[3.0, -71.0], [53.0, -71.0]], 0.06, gray),
            (&[[47.6, -76.0], [47.6, -3.0]], 0.06, gray),
            (&[[52.6, -74.0], [52.6, -24.0], [51.5, -3.0]], 0.08, pale),
            (&[[31.9, -64.0], [31.9, -25.0]], 0.05, gray),
            (&[[-8.0, -20.0], [9.0, -20.0]], 0.05, gray),
        ];
        for (path, r, k) in runs {
            let path: Vec<Vec3> = path.iter().map(|p| Vec2::from(*p).extend(z)).collect();
            self.b.pipe(k, &path, r, 7);
        }
        let duct = [[22.6, -63.0], [22.6, -38.4], [30.4, -34.0], [30.4, -25.0]];
        let path: Vec<Vec3> = duct.map(|p| Vec2::from(p).extend(CEILING - 0.72)).into();
        let sheet = self.p.painted(rgb(0xa9adae));
        self.b.pipe(sheet, &path, 0.33, 16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ground_opens_in_the_hall_of_the_escalators_only() {
        let around = |x: f32, y: f32| {
            let c = Vec2::new(x, y);
            opened([c, c + Vec2::X * 0.5, c + Vec2::Y * 0.5], ORIGIN)
        };
        assert!(around(25.0, -18.5));
        assert!(around(16.0, -18.0));
        assert!(!around(8.0, -18.0));
        // A triangle larger than the well.
        let wide = [[-40.0, -60.0], [90.0, -60.0], [25.0, 80.0]].map(Vec2::from);
        assert!(opened(wide, ORIGIN));
    }
}
