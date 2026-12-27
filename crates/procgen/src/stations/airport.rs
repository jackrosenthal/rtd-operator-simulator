//! The airport's transit center: two roads under a ceiling of metal slats, with
//! the bus gates along the south walk.

use std::f32::consts::FRAC_PI_2;

use glam::{Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{Building, Prop, PropKind, RoadClass};
use rtd_render::{Light, Surface, kelvin};
use rtd_world::Obstacle;

use crate::kit::{Builder, Frame, Skin, WHITE, rgb, ring, skip};
use crate::palette::{Align, Font, Lamp, Palette, Text};
use crate::props::{Item, Site};

/// Middle of the bus road at both ends of the hall.  Places below count from
/// the west end, and from the middle of the road toward the north.
const ROAD: [[f32; 2]; 2] = [[27846.0, 10628.65], [27991.0, 10625.4]];
const LONG: f32 = 145.0;
/// Pavement, underside of the slats, and top of the roof.
const FLOOR: f32 = 1625.9;
const CEILING: f32 = 1630.9;
const ROOF: f32 = 1631.7;
/// Soffit over the walk, below the slats.
const SOFFIT: f32 = 1630.2;
/// Baked share of the sky.  Any less, and the renderer takes the hall for a tunnel,
/// where daylight stays out.
const SHADE: u8 = 115;
/// Meters from the base of the buildings above to the roof.
const DECK: f32 = 5.7;

/// Ribbed wall, edge of the soffit, island, second road, and north wall.
const SOUTH: f32 = -8.6;
const EDGE: f32 = -5.0;
const ISLAND: f32 = 6.6;
const ROAD_2: f32 = 14.3;
const NORTH: f32 = 18.8;
/// Glass front of the lobby.
const LOBBY: [f32; 2] = [51.0, 83.0];
const DEEP: f32 = 8.0;
/// Round columns on the walk, on the island, and along the north wall.
const COLUMNS: [(f32, f32, &[f32]); 3] = [
    (
        -5.8,
        0.48,
        &[
            0.6, 12.0, 23.5, 35.0, 46.5, 58.0, 76.0, 87.5, 99.0, 110.5, 122.0, 133.5, 144.4,
        ],
    ),
    (
        5.3,
        0.42,
        &[7.0, 18.5, 41.5, 53.0, 61.5, 87.5, 99.0, 110.5, 133.5],
    ),
    (
        17.3,
        0.42,
        &[
            7.0, 18.5, 30.0, 41.5, 53.0, 64.5, 76.0, 87.5, 99.0, 110.5, 122.0, 133.5,
        ],
    ),
];
/// Middles of the piers with a cross, on the island, and half their length.
const PIERS: [f32; 3] = [30.0, 76.0, 122.0];
const PIER: f32 = 3.5;
const THICK: f32 = 0.55;
/// Way across both roads from the lobby.
const CROSSING: [f32; 2] = [66.0, 69.4];
/// Gates which other lines use, by the photos.
const OTHERS: [(&str, f32); 4] = [("1", 8.0), ("2", 21.0), ("3", 32.5), ("4", 44.0)];

/// Turns places in the hall into world coordinates.
fn place(u: f32, v: f32) -> Vec2 {
    let [a, e] = ROAD.map(Vec2::from);
    let d = (e - a).normalize();
    a + d * u + d.perp() * v
}

fn heading() -> f32 {
    let [a, e] = ROAD.map(Vec2::from);
    (e - a).to_angle()
}

/// The opposite of [`place`].
fn along(p: Vec2) -> Vec2 {
    let [a, e] = ROAD.map(Vec2::from);
    let d = (e - a).normalize();
    Vec2::new((p - a).dot(d), (p - a).dot(d.perp()))
}

/// Whether a prop stands in the hall, which has lamps and signs of a different
/// kind.
pub(super) fn inside(p: &Prop) -> bool {
    let q = along(Vec2::new(p.pos[0], p.pos[1]));
    (0.0..LONG).contains(&q.x) && (SOUTH..NORTH).contains(&q.y)
}

/// Whether a building stands on the roof of the hall.
pub(super) fn raised(b: &Building) -> bool {
    let q = along(crate::kit::centroid(&ring(&b.footprint.outer)));
    b.name.is_none() && (0.0..LONG).contains(&q.x) && (SOUTH - DEEP..NORTH).contains(&q.y)
}

/// Share of the sky which the ground sees in the hall.
pub(super) fn sky(p: Vec3) -> Option<u8> {
    let q = along(p.truncate());
    let deep = q.x.min(LONG - q.x);
    let inside = (0.0..LONG).contains(&q.x) && (SOUTH - DEEP..NORTH).contains(&q.y);
    (inside && p.z < CEILING).then(|| super::dim(deep, 45.0))
}

/// The part of a building above the hall.
pub(super) fn above(b: &Building) -> Option<Building> {
    raised(b).then(|| Building {
        base: b.base + DECK,
        height: (b.height - DECK).max(3.0),
        ..b.clone()
    })
}

fn here(id: TileId) -> bool {
    TileId::containing(place(LONG / 2.0, 0.0).as_dvec2()) == id
}

pub(super) fn solids(tile: TileId) -> Vec<Obstacle> {
    if !here(tile) {
        return Vec::new();
    }
    let z = [FLOOR - 1.0, CEILING];
    let walls = [SOUTH, NORTH].map(|v| ([0.0, v], [LONG, v], 0.0));
    let piers = PIERS.map(|u| ([u - PIER, 5.3], [u + PIER, 5.3], THICK));
    let columns = COLUMNS
        .iter()
        .flat_map(|(v, r, us)| us.iter().map(move |u| ([*u, *v], [*u, *v], *r)));
    walls
        .into_iter()
        .chain(piers)
        .chain(columns)
        .map(|(a, e, r)| super::solid(place(a[0], a[1]), place(e[0], e[1]), r, z))
        .collect()
}

/// The hall's axes in a mesh: `r` runs east, and `n` faces south.
struct Plan {
    /// At the west end, in the middle of the bus road.
    f: Frame,
}

impl Plan {
    fn new(site: &Site) -> Self {
        let o = place(0.0, 0.0).extend(FLOOR).as_dvec3() - site.origin;
        let r = Vec2::from_angle(heading()).extend(0.0);
        Self {
            f: Frame {
                o: o.as_vec3(),
                r,
                up: Vec3::Z,
                n: r.cross(Vec3::Z),
            },
        }
    }

    fn at(&self, u: f32, v: f32, z: f32) -> Vec3 {
        self.f.at(u, z - FLOOR, -v)
    }

    /// Wall along the hall which faces south, with the foot at `FLOOR`.
    fn wall(&self, v: f32) -> Frame {
        self.f.moved(0.0, 0.0, -v)
    }

    /// Frame with `r` east and `up` north, which faces down at elevation `z`.
    fn under(&self, z: f32) -> Frame {
        Frame {
            o: self.at(0.0, 0.0, z),
            r: self.f.r,
            up: self.f.n,
            n: -Vec3::Z,
        }
    }
}

pub(super) fn build(site: &mut Site) {
    if !here(site.input.tile.id) {
        return;
    }
    let plan = Plan::new(site);
    floors(site, &plan);
    let lib = site.lib;
    let p = &lib.palette;
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        shell(b, &plan);
        b.shaded(SHADE, |b| {
            ceiling(b, p, &plan, fine);
            south(b, p, &plan, fine);
            north(b, p, &plan, fine);
            lobby(b, p, &plan, fine);
            let concrete = Skin::new(Surface::ConcreteWall.into(), rgb(0xb5b0a8));
            for (v, r, us) in COLUMNS {
                for &u in us {
                    let foot = plan.at(u, v, FLOOR - 0.6);
                    let head = plan.at(u, v, CEILING);
                    b.tube(concrete, foot, head, r, r, if fine { 24 } else { 6 }, false);
                }
            }
            for u in PIERS {
                pier(b, &plan.wall(5.3).moved(u - PIER, 0.0, 0.0));
            }
        });
    }
    lamps(site, &plan);
    signs(site, &plan);
    let h = heading();
    for (u, item) in [
        (17.8, Item::Bench),
        (40.8, Item::Bench),
        (92.0, Item::Bench),
        (115.0, Item::Bench),
        (13.4, Item::TrashCan),
        (36.4, Item::TrashCan),
        (88.9, Item::TrashCan),
        (112.0, Item::TrashCan),
    ] {
        let q = place(u, SOUTH + 1.0);
        let z = site.ground(q, FLOOR + 0.1).max(FLOOR);
        site.add(item, q.extend(z), h + FRAC_PI_2);
    }
}

/// Roof, and the walls which one sees from outside.
fn shell(b: &mut Builder, plan: &Plan) {
    let cast = Skin::new(Surface::ConcretePanel.into(), rgb(0xd9cdb8));
    let gray = Skin::new(Surface::MetalPanel.into(), rgb(0x8d9194));
    let back = SOUTH - DEEP - 0.3;
    let top = plan.under(ROOF);
    let up = Frame {
        up: -top.up,
        n: -top.n,
        ..top
    };
    // Past the wall, so that no daylight comes in along the top.
    let north = NORTH + 3.0;
    b.rect(Surface::RoofGravel, &up, 0.0, LONG, back, north, 0.0);
    let high = ROOF - FLOOR;
    b.bar(cast, &plan.wall(back), 0.0, LONG, -2.0, high, -0.3, 0.0, 0);
    b.bar(cast, &plan.wall(NORTH), 0.0, LONG, -2.0, high, -0.3, 0.0, 0);
    // Edges of the roof at both ends, and the rooms behind the ribbed wall.
    let d = heading();
    for (u, h) in [(0.0, d + std::f32::consts::PI), (LONG, d)] {
        let f = Frame::facing(plan.at(u, 0.0, FLOOR), h);
        let side = if u > 0.0 { 1.0 } else { -1.0 };
        let across = |v0: f32, v1: f32| {
            let [a, e] = [v0 * side, v1 * side];
            [a.min(e), a.max(e)]
        };
        let [a, e] = across(back, NORTH + 0.3);
        b.bar(gray, &f, a, e, CEILING - FLOOR, high + 0.5, -0.4, 0.12, 0);
        let [a, e] = across(back, SOUTH);
        b.bar(cast, &f, a, e, -2.0, high, -0.3, 0.0, 0);
    }
}

/// Walks, the island, and the second road, which follow the bus road's slope.
fn floors(site: &mut Site, plan: &Plan) {
    const STEP: f32 = 3.0;
    let left = (place(0.0, 1.0) - place(0.0, 0.0)).normalize();
    let count = (LONG / STEP).ceil() as usize;
    // Lines along the hall, each with a height: the curb, wall, the island's
    // edges, the second road, and the north walk.
    let mut lines: Vec<[Vec3; 8]> = Vec::new();
    for i in 0..=count {
        let u = LONG * i as f32 / count as f32;
        let middle = place(u, 0.0);
        let hit = site
            .streets
            .nearest(middle, 5.0, |c| c == RoadClass::Busway);
        let (m, z) = hit.map_or((middle, FLOOR), |h| (h.point, h.z));
        let curb =
            |out: Vec2| super::curb(site.input.surface, m, out, z).unwrap_or((4.2, z + 0.15));
        let ((s, zs), (n, zn)) = (curb(-left), curb(left));
        let own = along(m).y;
        let high = |v: [f32; 3], z: f32| {
            let ground = v.map(|v| site.ground(place(u, v), z));
            ground.into_iter().fold(z, f32::max).min(z + 0.3) + 0.02
        };
        let walk = high([-5.0, -6.5, -8.2], zs);
        let road = high([7.6, 10.5, 13.5], zn - 0.02);
        let far = road + 0.14;
        lines.push([
            plan.at(u, SOUTH - DEEP, walk),
            plan.at(u, own - s - 0.12, walk),
            plan.at(u, own + n + 0.12, road + 0.12),
            plan.at(u, ISLAND, road + 0.12),
            plan.at(u, ISLAND, road),
            plan.at(u, ROAD_2, road),
            plan.at(u, ROAD_2, far),
            plan.at(u, NORTH, far),
        ]);
    }
    let walk = Skin::from(Surface::Sidewalk);
    let road = Skin::from(Surface::ConcreteRoad);
    for b in [&mut site.near, &mut site.far] {
        b.shaded(SHADE, |b| {
            for w in lines.windows(2) {
                let (a, e) = (w[0], w[1]);
                let mut strip = |k: usize, s: Skin| b.quad(s, [a[k], e[k], e[k + 1], a[k + 1]]);
                strip(0, walk);
                strip(2, walk);
                strip(3, walk);
                strip(4, road);
                strip(5, walk);
                strip(6, walk);
                // Faces of the curbs toward the buses.
                let low = Vec3::Z * 0.3;
                b.quad(walk, [e[1] - low, a[1] - low, a[1], e[1]]);
                b.quad(walk, [a[2] - low, e[2] - low, e[2], a[2]]);
            }
        });
    }
    crossing(site, plan, &lines);
}

/// Bars and blue markers across both roads.
fn crossing(site: &mut Site, plan: &Plan, lines: &[[Vec3; 8]]) {
    let p = &site.lib.palette;
    let white = p.flat(rgb(0xe6e4dc));
    let blue = p.painted(rgb(0x28b4e6));
    let [u0, u1] = CROSSING;
    let at = (u0 / LONG * (lines.len() - 1) as f32) as usize;
    let second = lines[at][4].z + site.origin.z as f32;
    let mut v = -3.4;
    while v < ROAD_2 - 0.6 {
        let v0 = v;
        v += 1.15;
        let z = if v0 < 3.6 {
            site.ground(place(u0, v0), FLOOR)
        } else if v0 > ISLAND + 0.2 {
            second
        } else {
            continue;
        };
        let q = [[u0, v0], [u1, v0], [u1, v0 + 0.55], [u0, v0 + 0.55]];
        let q = q.map(|[u, v]| plan.at(u, v, z + 0.014));
        site.near.quad(white, q);
        for u in [u0 - 0.35, u1 + 0.35] {
            let c = plan.at(u, v0 + 0.27, z + 0.02);
            site.near.disc(blue, c, Vec3::Z, 0.07, 10);
        }
    }
}

/// Metal slats along the road, and a white soffit over the walk.
fn ceiling(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    const PITCH: f32 = 0.3;
    let slat = p.painted(rgb(0x7d7974));
    let white = p.flat(rgb(0xdcd8cf));
    let f = plan.under(CEILING);
    // `up` runs south.
    if fine {
        b.rect(p.void, &f, 0.0, LONG, -NORTH, -EDGE, -0.06);
        let count = ((NORTH - EDGE) / PITCH) as usize;
        for i in 0..count {
            let v = -NORTH + PITCH * i as f32;
            b.rect(slat, &f, 0.0, LONG, v, v + PITCH - 0.028, 0.0);
        }
    } else {
        b.rect(slat.shaded(0.9), &f, 0.0, LONG, -NORTH, -EDGE, 0.0);
    }
    let low = plan.under(SOFFIT);
    b.rect(white, &low, 0.0, LONG, -EDGE, -SOUTH, 0.0);
    // Louvers on the step between the two.
    let step = plan.wall(EDGE).flipped();
    let [v0, v1] = [SOFFIT - FLOOR, CEILING - FLOOR];
    b.rect(p.painted(rgb(0x2b2c2d)), &step, -LONG, 0.0, v0, v1, 0.0);
    if fine {
        for i in 0..8 {
            let v = v0 + 0.02 + i as f32 * 0.085;
            b.bar(
                slat,
                &step,
                -LONG,
                0.0,
                v,
                v + 0.03,
                0.0,
                0.05,
                skip::ENDS | skip::BACK,
            );
        }
    }
}

/// Wall of cast concrete in scalloped courses, with the lobby's front between.
fn south(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    const COURSE: f32 = 0.44;
    let cast = Skin::new(Surface::ConcreteWall.into(), rgb(0xdad3c8));
    let f = plan.wall(SOUTH).flipped();
    let top = SOFFIT - FLOOR + 0.05;
    // Depth of a course by its height, both as shares.
    const CURVE: [[f32; 2]; 5] = [
        [0.0, 0.05],
        [0.12, 0.16],
        [0.4, 0.11],
        [0.75, 0.05],
        [1.0, 0.03],
    ];
    for [u0, u1] in [[0.0, LOBBY[0]], [LOBBY[1], LONG]] {
        let (a, e) = (-u1, -u0);
        if !fine {
            b.rect(cast, &f, a, e, -0.5, top, 0.05);
            continue;
        }
        let mut v = -0.3;
        while v < top {
            for w in CURVE.windows(2) {
                let [[s, d], [t, g]] = [w[0], w[1]];
                let (lo, hi) = (v + s * COURSE, v + t * COURSE);
                b.quad(
                    cast,
                    [
                        f.at(a, lo, d),
                        f.at(e, lo, d),
                        f.at(e, hi, g),
                        f.at(a, hi, g),
                    ],
                );
            }
            // Ledge between two courses.
            let (lo, hi) = (f.at(a, v, 0.03), f.at(e, v, 0.03));
            let out = f.n * 0.02;
            b.quad(cast, [lo, hi, hi + out, lo + out]);
            v += COURSE;
        }
        // Joints between the casts.
        let joint = p.flat(rgb(0x5f584d));
        let n = ((e - a) / 5.75).round() as usize;
        for i in 1..n {
            let u = a + (e - a) * i as f32 / n as f32;
            b.bar(
                joint,
                &f,
                u - 0.012,
                u + 0.012,
                -0.3,
                top,
                0.0,
                0.055,
                skip::CAPS,
            );
        }
    }
}

/// Tan panels beyond the second road, under a strip of lamps.
fn north(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    let tan = Skin::new(Surface::ConcretePanel.into(), rgb(0xe4dccf));
    let f = plan.wall(NORTH);
    b.rect(tan, &f, 0.0, LONG, -0.5, CEILING - FLOOR, 0.012);
    if !fine {
        return;
    }
    let lamp = p.lamp(Lamp::Ceiling);
    for i in 0..(LONG / 3.2) as usize {
        let u = 0.4 + i as f32 * 3.2;
        b.rect(
            lamp,
            &plan.under(CEILING),
            u,
            u + 2.5,
            -NORTH + 0.14,
            -NORTH + 0.24,
            0.01,
        );
    }
    // Thin posts at the edge of the walk.
    let dark = p.painted(rgb(0x2c2f31));
    for i in 0..20 {
        let foot = plan.at(4.0 + i as f32 * 7.2, ROAD_2 + 0.5, FLOOR);
        b.tube(dark, foot, foot + Vec3::Z * 1.6, 0.03, 0.03, 6, true);
    }
}

/// Glass front, and the hall to the trains behind.
fn lobby(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    let frame = p.painted(rgb(0x8f9599));
    let stone = Skin::new(Surface::ConcretePanel.into(), rgb(0xe9d9bb));
    let pale = p.painted(rgb(0xcfc7b8));
    let f = plan.wall(SOUTH).flipped();
    let [a, e] = [-LOBBY[1], -LOBBY[0]];
    let top = SOFFIT - FLOOR;
    b.rect(p.clear, &f, a, e, 0.1, top, 0.0);
    let n = 16;
    for i in 0..=n {
        let u = a + (e - a) * i as f32 / n as f32;
        b.bar(
            frame,
            &f,
            u - 0.04,
            u + 0.04,
            0.0,
            top,
            -0.08,
            0.08,
            skip::CAPS,
        );
    }
    for v in [0.1, 2.45, top - 0.08] {
        b.bar(frame, &f, a, e, v, v + 0.08, -0.08, 0.08, skip::ENDS);
    }
    // Room behind the glass.
    let back = f.moved(0.0, 0.0, -DEEP);
    b.rect(stone, &back, a, e, -0.3, top, 0.0);
    let g = f.shelf(0.0, 0.16, 0.0);
    b.rect(pale, &g, a, e, 0.0, DEEP, 0.0);
    let ceiling = Frame {
        o: f.at(0.0, top, 0.0),
        r: f.r,
        up: f.n,
        n: -Vec3::Z,
    };
    b.rect(p.flat(rgb(0xe2ded4)), &ceiling, a, e, -DEEP, 0.0, 0.0);
    for (u, turn) in [(a, 1.0), (e, -1.0)] {
        let side = Frame {
            o: f.at(u, 0.0, 0.0),
            r: f.n * -turn,
            up: Vec3::Z,
            n: f.r * turn,
        };
        let [lo, hi] = if turn > 0.0 {
            [0.0, DEEP]
        } else {
            [-DEEP, 0.0]
        };
        b.rect(stone, &side, lo, hi, -0.3, top, 0.0);
    }
    if fine {
        for i in 0..8 {
            for d in [2.0, 5.5] {
                let c = f.at(a + 2.0 + i as f32 * 4.0, top - 0.01, -d);
                b.disc(p.lamp(Lamp::Ceiling), c, -Vec3::Z, 0.1, 12);
            }
        }
    }
}

/// Thick wall on the island, cut open on both sides of a cross.  The frame is
/// at the foot of the west end.
fn pier(b: &mut Builder, f: &Frame) {
    let cast = Skin::new(Surface::ConcretePanel.into(), rgb(0xa09a91));
    let top = CEILING - FLOOR;
    let long = 2.0 * PIER;
    /// The opening's edge, tip, and height there.
    const HOLE: [[f32; 2]; 3] = [[0.9, 1.0], [2.8, 2.2], [0.9, 3.4]];
    for g in [
        f.moved(0.0, 0.0, THICK),
        f.moved(long, 0.0, -THICK).flipped(),
    ] {
        for [a, e] in [[0.0, 0.9], [2.8, long - 2.8], [long - 0.9, long]] {
            b.rect(cast, &g, a, e, -0.5, top, 0.0);
        }
        for turn in [false, true] {
            let at = |[u, v]: [f32; 2]| g.at(if turn { long - u } else { u }, v, 0.0);
            let [lo, tip, hi] = HOLE;
            for mut q in [
                [[lo[0], -0.5], [tip[0], -0.5], tip, lo],
                [hi, tip, [tip[0], top], [hi[0], top]],
            ] {
                if turn {
                    q.reverse();
                }
                b.quad(cast, q.map(at));
            }
        }
    }
    // Inner faces of the openings.
    for turn in [false, true] {
        let [lo, tip, hi] = HOLE;
        for [p, q] in [[lo, tip], [tip, hi], [hi, lo]] {
            let at = |[u, v]: [f32; 2], d: f32| f.at(if turn { long - u } else { u }, v, d);
            let mut quad = [at(q, -THICK), at(p, -THICK), at(p, THICK), at(q, THICK)];
            if turn {
                quad.reverse();
            }
            b.quad(cast, quad);
        }
    }
    for (u, side) in [(0.0, -1.0), (long, 1.0)] {
        let end = Frame {
            o: f.at(u, 0.0, 0.0),
            r: f.n * -side,
            up: Vec3::Z,
            n: f.r * side,
        };
        b.rect(cast, &end, -THICK, THICK, -0.5, top, 0.0);
    }
}

/// Pairs of long lamps in rows along the roads, and round ones in the soffit.
fn lamps(site: &mut Site, plan: &Plan) {
    let p = &site.lib.palette;
    let lamp = p.lamp(Lamp::Ceiling);
    let b = &mut site.near;
    let f = plan.under(CEILING);
    for v in [-3.2, 1.1, 8.4, 12.6] {
        for i in 0..(LONG / 5.75) as usize {
            let u = 1.4 + i as f32 * 5.75;
            for u in [u, u + 1.52] {
                b.rect(lamp, &f, u, u + 1.48, -v - 0.09, -v + 0.09, 0.004);
            }
        }
    }
    let low = plan.under(SOFFIT);
    for i in 0..(LONG / 3.8) as usize {
        let c = low.at(1.9 + i as f32 * 3.8, -(SOUTH + 1.7), 0.004);
        b.disc(lamp, c, -Vec3::Z, 0.11, 14);
    }
    let mut shine = |u: f32, v: f32, z: f32, k: f32, power: f32, reach: f32| {
        let at = place(u, v).extend(z).as_dvec3();
        let light = Light::point(at, kelvin(k), power, reach);
        site.out.always.push(light.in_hall(z - FLOOR));
    };
    let count = (LONG / 11.5) as usize;
    for i in 0..count {
        let u = 7.0 + i as f32 * 11.5;
        shine(u, -1.0, CEILING - 0.3, 3900.0, 1900.0, 17.0);
        shine(u, 10.5, CEILING - 0.3, 3900.0, 1900.0, 17.0);
        shine(u + 5.0, SOUTH + 1.7, SOFFIT - 0.2, 3300.0, 260.0, 8.0);
    }
    for u in [59.0, 75.0] {
        shine(u, SOUTH - 4.0, SOFFIT - 0.4, 3300.0, 700.0, 13.0);
    }
}

/// Signs of the gates over the walk.  RTD's stand where the stops are.
fn signs(site: &mut Site, plan: &Plan) {
    let service = site.service;
    let stops = site.input.tile.props.iter().filter(|p| inside(p));
    let gates: Vec<(String, f32)> = stops
        .filter_map(|p| {
            let PropKind::BusStopSign { stop } = &p.kind else {
                return None;
            };
            let gate = service.stop(stop)?.gate.clone()?;
            Some((gate, along(Vec2::new(p.pos[0], p.pos[1])).x))
        })
        .chain(OTHERS.map(|(g, u)| (g.to_owned(), u)))
        .collect();
    let p = &site.lib.palette;
    let b = &mut site.near;
    let (black, silver) = (p.painted(rgb(0x121214)), p.painted(rgb(0xc9ccce)));
    for (gate, u) in gates {
        let v = 2.75;
        let up = SOFFIT - FLOOR - v;
        let f = Frame::facing(plan.at(u, -5.9, FLOOR + v), heading());
        for f in [f, f.flipped()] {
            b.bar(silver, &f, -0.5, 0.5, -0.22, 0.22, 0.0, 0.05, skip::BACK);
            b.rect(black, &f, -0.46, 0.46, -0.18, 0.18, 0.052);
            let t = Text::new(Font::Nova, 0.24, WHITE).align(Align::Left);
            p.label(b, &f.moved(-0.4, -0.12, 0.054), &gate, &t);
        }
        for w in [-0.3, 0.3] {
            b.tube(
                silver,
                f.at(w, 0.2, 0.0),
                f.at(w, up, 0.0),
                0.02,
                0.02,
                8,
                false,
            );
        }
    }
}
