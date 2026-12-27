//! Wade Blank Civic Center Station: the bus level below a deck, the glass
//! front on the plaza, and the white canopy around the shuttle loop.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use glam::{Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{Building, Prop, RoadClass};
use rtd_render::{Light, Surface, kelvin};
use rtd_world::Obstacle;
use rtd_world::surface::Ground;
use rtd_world::surface::halls::{CIVIC_CENTER, lincoln_height, lincoln_walk};

use super::concourse::{case, gate_disk};
use crate::boards::{Boards, Sheet};
use crate::kit::{
    Builder, Frame, Rng, Skin, WHITE, bounding_box, contains, polygon, rgb, ring, segment, skip,
};
use crate::palette::{Align, Font, Ink, Lamp, Palette, Text};
use crate::props::Site;

/// Plaza, underside of the front's fascia, and top of the deck.
const PLAZA: f32 = 1596.2;
const DECK: [f32; 2] = [1599.7, 1600.7];
/// Walk beside the gates, and the floor of the terminal.
const WALK: f32 = 1596.1;
const FLOOR: f32 = 1596.3;
/// Undersides of the slabs below the tower and below the deck.  Ribs hang from both.
const SLABS: [f32; 2] = [1600.85, 1600.4];
const RIB: f32 = 0.45;

/// Glass front: from the first to the last of these points of `CIVIC_CENTER`.
const FRONT: std::ops::Range<usize> = 10..19;
/// The front, and then the open edge of the deck above the way out.
const EDGE: std::ops::Range<usize> = 10..27;

/// Way of the buses, from 16th Avenue to Broadway.
const LANE: [[f32; 2]; 16] = [
    [1118.5, -1236.2],
    [1118.2, -1239.7],
    [1119.1, -1245.5],
    [1121.4, -1250.3],
    [1133.5, -1264.4],
    [1148.3, -1279.2],
    [1157.3, -1287.9],
    [1163.1, -1294.9],
    [1165.4, -1300.2],
    [1165.8, -1306.5],
    [1164.4, -1312.8],
    [1161.2, -1318.6],
    [1156.3, -1323.2],
    [1150.4, -1326.0],
    [1143.1, -1327.1],
    [1132.6, -1326.6],
];
/// Wall on the left of the buses, from 16th Avenue to the way out.
const OUTER: [[f32; 2]; 8] = [
    [1123.5, -1236.1],
    [1124.2, -1243.4],
    [1127.6, -1248.5],
    [1159.3, -1280.1],
    [1172.3, -1283.0],
    [1172.3, -1334.6],
    [1149.8, -1335.1],
    [1146.5, -1333.9],
];
/// Point of `OUTER` where the hall below the tower ends.
const TIP: usize = 3;
/// Terminal's side of the walk, from the way out to 16th Avenue, with what
/// stands after each point.
const INNER: [([f32; 2], Side); 14] = [
    ([1130.9, -1318.9], Side::Wall),
    ([1150.6, -1318.0], Side::Wall),
    ([1152.4, -1316.2], Side::Wall),
    ([1152.4, -1308.2], Side::Door("4")),
    ([1156.2, -1308.2], Side::Door("3")),
    ([1156.2, -1296.2], Side::Glass),
    ([1153.6, -1292.6], Side::Door("2")),
    ([1142.8, -1281.6], Side::Glass),
    ([1137.0, -1275.8], Side::Door("1")),
    ([1126.9, -1265.7], Side::Wall),
    ([1121.6, -1260.4], Side::Wall),
    ([1121.4, -1254.8], Side::Wall),
    ([1113.8, -1247.2], Side::Wall),
    ([1113.6, -1236.1], Side::Wall),
];
/// Point of `INNER` where the terminal ends, and the plaza lies behind the glass.
const CORNER: usize = 8;
/// Rooms behind the wall at Gates 4 and 5, clad in tiles toward the terminal.
const ROOMS: [[f32; 2]; 5] = [
    [1152.4, -1308.2],
    [1152.4, -1304.2],
    [1141.0, -1303.9],
    [1137.8, -1306.6],
    [1137.8, -1318.6],
];
/// White columns beside the lane.  RTD draws two more at y = -1302.5 and
/// -1314.0, where the path of Route 3L leaves the lane and meets them.
const POSTS: [[f32; 2]; 1] = [[1169.3, -1291.0]];
const POST: f32 = 0.42;
/// Fronts of the buses at the gates.
const GATES: [(&str, [f32; 2]); 5] = [
    ("1", [1133.0, -1264.2]),
    ("2", [1147.3, -1279.8]),
    ("3", [1162.4, -1295.7]),
    ("4", [1159.3, -1316.4]),
    ("5", [1131.9, -1324.4]),
];

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Wall,
    Glass,
    /// Glass with a door for a gate.
    Door(&'static str),
}

/// Middle of the canopy, from 16th Street around the loop.
const CANOPY: [[f32; 2]; 10] = [
    [1101.5, -1252.5],
    [1111.5, -1262.5],
    [1121.0, -1272.2],
    [1129.0, -1282.0],
    [1134.0, -1291.5],
    [1135.4, -1301.0],
    [1133.2, -1310.0],
    [1127.0, -1317.2],
    [1118.5, -1320.7],
    [1109.0, -1321.0],
];

pub(super) fn replaces(b: &Building) -> bool {
    if b.name.as_deref() == Some("Civic Center Station") {
        return true;
    }
    let (c, _, half) = bounding_box(&ring(&b.footprint.outer));
    b.name.is_none()
        && (1090.0..1145.0).contains(&c.x)
        && (-1330.0..-1245.0).contains(&c.y)
        && (half.x > 8.0 || b.height < 4.0)
}

fn here(id: TileId) -> bool {
    TileId::containing(Vec2::new(1130.0, -1300.0).as_dvec2()) == id
}

/// Whether a prop stands in the hall, which has signs of a different kind and no
/// shelters.
pub(super) fn inside(p: &Prop) -> bool {
    let at = Vec2::new(p.pos[0], p.pos[1]);
    at.distance(Vec2::new(1140.0, -1290.0)) < 80.0
        && (contains(&north(), at) || contains(&south(), at))
}

/// Whether the curb at `p` is yellow.
pub(super) fn yellow(p: Vec3) -> bool {
    let (p, z) = (p.truncate(), p.z);
    p.distance(Vec2::new(1140.0, -1290.0)) < 80.0
        && z < SLABS[1]
        && (contains(&north(), p) || contains(&south(), p))
}

/// Share of the sky which the ground sees in the hall.
pub(super) fn sky(p: Vec3) -> Option<u8> {
    let (p, z) = (p.truncate(), p.z);
    let far = p.distance(Vec2::new(1140.0, -1290.0)) > 80.0;
    if far || z > SLABS[1] || !contains(&north(), p) && !contains(&south(), p) {
        return None;
    }
    let way_out = ring(&CIVIC_CENTER[FRONT.end - 1..]);
    let deep = way_out.windows(2).map(|w| segment(p, w[0], w[1]).0);
    let way_in = segment(p, OUTER[0].into(), INNER[INNER.len() - 1].0.into()).0;
    Some(super::dim(deep.fold(way_in, f32::min), 40.0))
}

/// Outline of the hall below the tower.
fn north() -> Vec<Vec2> {
    let west = INNER[CORNER - 1..].iter().map(|s| s.0);
    let east = OUTER[..=TIP].iter().copied();
    east.chain(west).map(Vec2::from).collect()
}

/// Outline of the hall below the deck, with the terminal.
fn south() -> Vec<Vec2> {
    let edge = CIVIC_CENTER[EDGE].iter();
    edge.chain(OUTER[TIP..7].iter().rev())
        .copied()
        .chain([INNER[CORNER - 1].0, INNER[CORNER].0])
        .map(Vec2::from)
        .collect()
}

fn terminal() -> Vec<Vec2> {
    let gates = INNER[..=CORNER].iter().map(|s| s.0);
    CIVIC_CENTER[FRONT]
        .iter()
        .copied()
        .chain(gates)
        .map(Vec2::from)
        .collect()
}

pub(super) fn solids(tile: TileId) -> Vec<Obstacle> {
    if !here(tile) {
        return Vec::new();
    }
    let z = [WALK - 1.0, SLABS[1]];
    let inner: Vec<[f32; 2]> = INNER.iter().map(|s| s.0).collect();
    let walls = OUTER.windows(2).chain(inner.windows(2));
    walls
        .map(|w| super::solid(w[0].into(), w[1].into(), 0.0, z))
        .chain(POSTS.map(|q| super::solid(q.into(), q.into(), POST, z)))
        .collect()
}

pub(super) fn build(site: &mut Site) {
    if !here(site.input.tile.id) {
        return;
    }
    deck(site);
    hall(site);
    canopy(site);
}

/// Turns world coordinates into points of the mesh.
struct Plan {
    shift: Vec2,
    z: f32,
}

impl Plan {
    fn at(&self, q: impl Into<Vec2>, z: f32) -> Vec3 {
        (q.into() - self.shift).extend(z - self.z)
    }

    /// Wall which faces the right of the way from `a` to `e`, with the foot at the
    /// height of the walk.
    fn wall(&self, a: impl Into<Vec2>, e: impl Into<Vec2>) -> Frame {
        Frame::wall(self.at(a, WALK), self.at(e, WALK))
    }

    fn flat(&self, line: &[Vec2]) -> Vec<Vec2> {
        line.iter().map(|q| *q - self.shift).collect()
    }
}

/// Deck above the gates, with the glass front toward the loop.
fn deck(site: &mut Site) {
    let plan = Plan {
        shift: site.origin.truncate().as_vec2(),
        z: site.origin.z as f32,
    };
    let z = |world: f32| world - plan.z;
    let points = plan.flat(&ring(CIVIC_CENTER));
    let front = &points[FRONT];
    let p = &site.lib.palette;
    let concrete = Skin::new(Surface::ConcretePanel.into(), rgb(0x938d80));
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        b.floor(Surface::RoofGravel, &polygon(&points), z(DECK[1]), true);
        // Toward the plaza, the busway, and Lincoln Street.
        let last = points.len() - 1;
        for (i, k) in [(9, 10), (last, 0), (0, 1), (1, 2), (2, 3), (3, 4), (4, 5)] {
            let f = wall(points[i], points[k], z(WALK));
            let len = points[i].distance(points[k]);
            let top = DECK[1] - WALK;
            b.bar(concrete, &f, 0.0, len, -3.0, top, -0.3, 0.0, 0);
        }
        for w in front.windows(2) {
            face(b, p, w[0], w[1], z(PLAZA), DECK[0] - PLAZA);
        }
        let edge = &points[EDGE];
        for w in edge.windows(2) {
            let len = w[0].distance(w[1]);
            fascia(b, p, &wall(w[0], w[1], z(DECK[0])), len, fine);
            // Railing around the deck.
            let f = wall(w[0], w[1], z(DECK[1]));
            b.rect(p.clear, &f, 0.0, len, 0.08, 1.02, -0.15);
            b.bar(p.steel, &f, 0.0, len, 1.02, 1.07, -0.18, -0.12, 0);
        }
        // White capitals stand along the front, large under small.
        for (text, size, stretch, up, middle) in [
            ("WADE BLANK", 0.49, 1.4, 4.43, 15.2),
            ("CIVIC CENTER STATION", 0.95, 1.0, 3.2, 16.7),
        ] {
            let style = Text::new(Font::Black, size, WHITE)
                .align(Align::Left)
                .stretch(stretch);
            letters(b, p, front, z(PLAZA) + up, middle, text, style);
        }
    }
}

/// Middle of the lane every `step` meters, with the direction of the buses.
fn lane(step: f32) -> Vec<(Vec2, Vec2)> {
    let mut out = Vec::new();
    let mut left = 0.0;
    for w in LANE.windows(2) {
        let [a, e] = [w[0], w[1]].map(Vec2::from);
        let (len, d) = (a.distance(e), (e - a).normalize());
        while left < len {
            out.push((a + d * left, d));
            left += step;
        }
        left -= len;
    }
    out
}

/// Pieces inside an outline of parallel lines `step` meters apart, which run
/// along `d`.
fn across(outline: &[Vec2], d: Vec2, step: f32) -> Vec<[Vec2; 2]> {
    let n = d.perp();
    let reach = outline.iter().map(|q| q.dot(n));
    let lo = reach.clone().fold(f32::MAX, f32::min);
    let hi = reach.fold(f32::MIN, f32::max);
    let mut out = Vec::new();
    for k in 0..((hi - lo) / step) as usize {
        let y = lo + step * (k as f32 + 0.5);
        let mut cuts: Vec<f32> = (0..outline.len())
            .filter_map(|i| {
                let (a, e) = (outline[i], outline[(i + 1) % outline.len()]);
                let (s, t) = (a.dot(n) - y, e.dot(n) - y);
                ((s > 0.0) != (t > 0.0)).then(|| a.lerp(e, s / (s - t)).dot(d))
            })
            .collect();
        cuts.sort_by(f32::total_cmp);
        out.extend(
            cuts.as_chunks::<2>()
                .0
                .iter()
                .map(|c| c.map(|x| d * x + n * y)),
        );
    }
    out
}

/// A line moved `d` meters to the right.
fn beside(line: &[Vec2], d: f32) -> Vec<Vec2> {
    let dir = |i: usize| (line[i + 1] - line[i]).normalize_or_zero();
    let last = line.len() - 1;
    (0..=last)
        .map(|i| {
            let (a, e) = (dir(i.saturating_sub(1).min(last - 1)), dir(i.min(last - 1)));
            let m = (a + e).normalize_or(e);
            line[i] - m.perp() * (d / m.dot(e).max(0.4))
        })
        .collect()
}

fn hall(site: &mut Site) {
    let plan = Plan {
        shift: site.origin.truncate().as_vec2(),
        z: site.origin.z as f32,
    };
    lincoln_side(site, &plan);
    let lib = site.lib;
    let p = &lib.palette;
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        b.shaded(40, |b| {
            ceiling(b, p, &plan, fine);
            outer(b, p, &plan, fine);
            inner(b, p, &plan, fine);
            for q in POSTS {
                post(b, p, plan.at(q, WALK), fine);
            }
        });
        b.shaded(70, |b| rooms(b, p, &plan, fine));
        portal(b, p, &plan);
    }
    let white = Skin::new(Surface::MetalPainted.into(), rgb(0xe9e9e6));
    let b = &mut site.near;
    // Lamps hang between the ribs on both sides of the lane.
    for (i, (q, d)) in lane(4.5).into_iter().enumerate().skip(1) {
        let slab = SLABS[usize::from(!contains(&north(), q))];
        let side = if i / 2 % 2 == 0 { 1.9 } else { -1.9 };
        let q = q + d.perp() * side;
        if !contains(&north(), q) && !contains(&south(), q) {
            continue;
        }
        let g = Frame::ground(plan.at(q, slab - RIB + 0.06), FRAC_PI_4);
        let down = Frame {
            up: -g.up,
            n: -g.n,
            ..g
        };
        b.bar(
            white,
            &down,
            -0.65,
            0.65,
            -0.09,
            0.09,
            -0.08,
            0.0,
            skip::BACK,
        );
        b.rect(
            p.lamp(Lamp::Ceiling),
            &down,
            -0.62,
            0.62,
            -0.07,
            0.07,
            0.002,
        );
        if i % 2 == 0 {
            let at = q.extend(slab - RIB - 0.1).as_dvec3();
            let light = Light::point(at, kelvin(4300.0), 900.0, 18.0);
            site.out.always.push(light.in_hall(at.z as f32 - WALK));
        }
    }
    // Drum lamps in the terminal.
    let gates: Vec<Vec2> = INNER[4..=CORNER].iter().map(|s| s.0.into()).collect();
    for (i, w) in beside(&gates, -2.9).windows(2).enumerate() {
        for (k, t) in [0.25, 0.75].into_iter().enumerate() {
            let q = w[0].lerp(w[1], t);
            let c = plan.at(q, FLOOR + 2.75);
            let rim = [(0.36, 0.0), (0.38, 0.02), (0.38, 0.22), (0.0, 0.23)];
            b.lathe(white, c, &rim, 24);
            b.disc(p.lamp(Lamp::Ceiling), c, -Vec3::Z, 0.355, 24);
            let top = c.with_z(SLABS[1] - plan.z);
            b.tube(white, c, top, 0.012, 0.012, 6, false);
            if k == i % 2 {
                let at = q.extend(FLOOR + 2.6).as_dvec3();
                let light = Light::point(at, kelvin(3900.0), 380.0, 13.0);
                site.out.always.push(light.in_hall(2.6));
            }
        }
    }
    for (gate, at) in GATES {
        let nearest = lane(0.5).into_iter().min_by(|a, b| {
            let d = |q: Vec2| q.distance(at.into());
            d(a.0).total_cmp(&d(b.0))
        });
        let Some((q, d)) = nearest else { continue };
        let slab = SLABS[usize::from(!contains(&north(), q))];
        let at = plan.at(q - d.perp() * 3.5, WALK + 2.75);
        hang(
            b,
            p,
            &Frame::facing(at, (-d).to_angle()),
            gate,
            slab - RIB - WALK - 2.75,
        );
    }
    // Screens face both ways along the terminal.
    for (q, heading, page) in [
        ([1141.2, -1290.0], 3.0 * FRAC_PI_4, 0),
        ([1141.3, -1290.1], -FRAC_PI_4, 1),
        ([1147.0, -1300.5], FRAC_PI_2, 0),
    ] {
        let f = Frame::facing(plan.at(q, FLOOR + 2.7), heading);
        let sheet = Sheet::Buses(page);
        case(b, p, &f, sheet.size(), Some(SLABS[1] - FLOOR - 2.7));
        site.sheets.push((f, sheet));
    }
    site.out.boards.push(Boards {
        station: "Civic Center Station",
        origin: site.origin,
        sheets: std::mem::take(&mut site.sheets),
    });
    let at = plan.at([1160.0, -1284.6], SLABS[1] - RIB - 0.2);
    super::red_clock(site, &Frame::facing(at, 3.0 * FRAC_PI_4));
}

/// Walk between the lane's left curb and the walls by Lincoln Street, with a curb
/// where the map has ramps.
fn lincoln_side(site: &mut Site, plan: &Plan) {
    const LOW: Vec3 = Vec3::new(0.0, 0.0, -0.3);
    let z = |q: Vec2| lincoln_height((q + plan.shift).as_dvec2()) as f32 - plan.z;
    let wall: Vec<Vec2> = OUTER[TIP..7].iter().map(|q| (*q).into()).collect();
    // The walls and the top of the curb hide the ends of the walk.
    let mut outline = plan.flat(&beside(&wall, -0.1));
    outline.reverse();
    let mut edge: Vec<([Vec3; 2], bool)> = Vec::new();
    let path = lane(0.5);
    for (i, &(q, _)) in path.iter().enumerate() {
        // The lane's line has corners, and the curb is round.
        let ends = [i.saturating_sub(2), (i + 2).min(path.len() - 1)];
        let [a, e] = ends.map(|k| path[k].0);
        let left = (e - a).normalize().perp();
        if lincoln_walk((q + left * 0.5).as_dvec2()).is_none() {
            continue;
        }
        let middle = site.streets.nearest(q, 5.0, |c| c == RoadClass::Busway);
        let Some(m) = middle else { continue };
        let Some((x, _)) = super::curb(site.input.surface, m.point, left, m.z) else {
            continue;
        };
        let at = |x: f32| m.point + left * x;
        // `curb` looks every 10 cm.
        let found = (1..=10).find_map(|k| {
            let x = x - 0.1 + 0.01 * k as f32;
            let hit = site.input.surface.at(at(x).as_dvec2(), m.z.into(), 1.5)?;
            let road = matches!(
                hit.ground,
                Ground::Road(_) | Ground::Gutter | Ground::CurbFace
            );
            (!road).then_some((x, hit))
        });
        let Some((x, hit)) = found else { continue };
        let [face, back] = [at(x), at(x + 0.14)].map(|q| q - plan.shift);
        let low = hit.z as f32 - plan.z < z(face) - 0.05;
        outline.push(back);
        edge.push((
            [face, back].map(|q| q.extend(z(q))),
            low || hit.ground != Ground::CurbTop,
        ));
    }
    let floor = polygon(&outline);
    let yellow = Skin::new(Surface::ConcreteWall.into(), rgb(0xd9a520));
    for b in [&mut site.near, &mut site.far] {
        b.shaded(40, |b| {
            b.sloped(Surface::Sidewalk, &floor, z, true);
            for w in edge.windows(2) {
                let [([a, c], ramp), ([e, g], next)] = [w[0], w[1]];
                if a.distance(e) > 1.5 {
                    continue;
                }
                b.quad(Surface::Sidewalk, [c + LOW, g + LOW, g, c]);
                // The map's curb is narrower in places.
                b.quad(Surface::Sidewalk, [a, e, g, c].map(|p| p - Vec3::Z * 0.06));
                if ramp || next {
                    b.quad(yellow, [a + LOW, e + LOW, e, a]);
                    b.quad(yellow, [a, e, g, c].map(|p| p + Vec3::Z * 0.005));
                }
            }
        });
    }
}

/// Slabs on deep ribs, pipes along the wall, and ducts in the terminal.
fn ceiling(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    let concrete = Skin::new(Surface::ConcreteWall.into(), rgb(0xb9b8b5));
    let diagonal = Vec2::ONE.normalize();
    for (outline, slab) in [(north(), SLABS[0]), (south(), SLABS[1])] {
        let flat = plan.flat(&outline);
        b.floor(concrete, &polygon(&flat), slab - plan.z, false);
        if !fine {
            continue;
        }
        for [a, e] in across(&outline, diagonal, 1.3) {
            rib(b, concrete, plan, [a, e], slab - RIB, 0.16);
        }
    }
    let step = [OUTER[TIP], INNER[CORNER - 1].0].map(Vec2::from);
    let f = plan.wall(step[0], step[1]);
    let v = [SLABS[1] - RIB, SLABS[0]].map(|z| z - WALK);
    let len = step[0].distance(step[1]);
    b.bar(concrete, &f, 0.0, len, v[0], v[1], -0.25, 0.25, 0);
    if !fine {
        return;
    }
    for [a, e] in across(&terminal(), diagonal.perp(), 3.9) {
        rib(b, concrete, plan, [a, e], SLABS[1] - RIB, 0.3);
    }
    let zinc = Skin::from(Surface::MetalGalvanized);
    let wall: Vec<Vec2> = ring(&OUTER);
    for (d, z, r) in [(0.4, 0.13, 0.055), (0.6, 0.1, 0.03), (0.72, 0.1, 0.03)] {
        let line = beside(&wall, d);
        let path: Vec<Vec3> = line
            .iter()
            .map(|q| plan.at(*q, SLABS[1] - RIB - z))
            .collect();
        b.pipe(zinc, &path, r, 8);
    }
    let gray = p.painted(rgb(0x87929a));
    let gates: Vec<Vec2> = INNER[4..=CORNER].iter().map(|s| s.0.into()).collect();
    for (d, z, r) in [(-1.15, 0.36, 0.3), (-1.75, 0.24, 0.17)] {
        let line = beside(&gates, d);
        let path: Vec<Vec3> = line
            .iter()
            .map(|q| plan.at(*q, SLABS[1] - RIB - z))
            .collect();
        b.pipe(gray, &path, r, 16);
    }
}

fn rib(b: &mut Builder, k: Skin, plan: &Plan, [a, e]: [Vec2; 2], z: f32, wide: f32) {
    let f = Frame::wall(plan.at(a, z), plan.at(e, z));
    let (len, half) = (a.distance(e), wide / 2.0);
    b.bar(
        k,
        &f,
        0.0,
        len,
        0.0,
        RIB,
        -half,
        half,
        skip::TOP | skip::ENDS,
    );
}

/// Wall of cast concrete on the left of the buses, with the station's name.
fn outer(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    let cast = Skin::new(Surface::ConcretePanel.into(), rgb(0xb4b3b0));
    let stain = Skin::new(Surface::ConcreteWall.into(), rgb(0x807d78));
    for (i, w) in OUTER.windows(2).enumerate() {
        let f = plan.wall(w[0], w[1]);
        let len = Vec2::from(w[0]).distance(w[1].into());
        let top = SLABS[0] - WALK + 0.1;
        b.bar(cast, &f, 0.0, len, -1.5, top, -0.3, 0.0, skip::TOP);
        if !fine {
            continue;
        }
        // Recesses between the pours.
        for k in 1..(len / 9.0) as usize + 1 {
            let u = k as f32 * 9.0 - 2.2;
            let name = i == TIP - 1 && (18.0..30.0).contains(&u);
            if u + 0.9 < len && !name {
                b.rect(stain, &f, u, u + 0.8, -0.5, 3.3, 0.004);
            }
        }
        if i != TIP - 1 {
            continue;
        }
        for (u, high, text) in [
            (2.62, 0.24, "WADE BLANK"),
            (2.12, 0.33, "CIVIC CENTER STATION"),
        ] {
            for d in 0..4 {
                let shade = if d == 3 { WHITE } else { rgb(0x9a9a98) };
                let t = Text::new(Font::Black, high, shade).align(Align::Center);
                p.label(b, &f.moved(24.0, u, 0.02 + 0.012 * d as f32), text, &t);
            }
        }
        for u in [14.4, 31.2] {
            for u in [u, u + 1.7] {
                b.tube(
                    p.steel,
                    f.at(u, -0.3, 0.42),
                    f.at(u, 1.15, 0.42),
                    0.08,
                    0.08,
                    12,
                    true,
                );
            }
            let panel = p.painted(rgb(0xc9ccce));
            b.bar(panel, &f, u + 0.2, u + 1.5, 0.05, 0.98, 0.28, 0.33, 0);
        }
    }
}

/// Windows and walls between the walk and the terminal.
fn inner(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    let cast = Skin::new(Surface::ConcretePanel.into(), rgb(0xb4b3b0));
    let column = Skin::new(Surface::ConcreteWall.into(), rgb(0xd2cdc4));
    let top = SLABS[0] - WALK + 0.1;
    for w in INNER.windows(2) {
        let ((a, side), (e, _)) = (w[0], w[1]);
        let f = plan.wall(a, e);
        let len = Vec2::from(a).distance(e.into());
        if side == Side::Wall {
            b.bar(cast, &f, 0.0, len, -1.5, top, -0.3, 0.0, skip::TOP);
            continue;
        }
        let door = match side {
            Side::Door(gate) => Some(gate),
            _ => None,
        };
        windows(b, p, &f, len, top, door, fine);
        let bays = (len / 8.0).ceil();
        for i in 0..=bays as usize {
            let foot = f.at(len * i as f32 / bays, -0.5, -0.3);
            let head = foot + Vec3::Z * (top + 0.4);
            b.tube(
                column,
                foot,
                head,
                0.48,
                0.48,
                if fine { 24 } else { 6 },
                false,
            );
        }
    }
    // The tower's wall is open here, and meets the plaza.
    let line = [CORNER + 2, CORNER + 1, CORNER].map(|i| Vec2::from(INNER[i].0));
    let f = plan.wall(line[0], line[2]).moved(0.0, 0.0, 0.3);
    let len = line[0].distance(line[2]);
    let end = line[0].distance(line[1]);
    b.shaded(200, |b| {
        b.bar(cast, &f, 0.0, end, -0.5, 3.3, -0.2, 0.05, 0);
        b.bar(cast, &f, 0.0, len + 0.3, 3.2, 5.3, -0.2, 0.12, 0);
    });
}

/// Panes in white frames on a concrete sill, with a bench indoors.
fn windows(
    b: &mut Builder,
    p: &Palette,
    f: &Frame,
    len: f32,
    top: f32,
    door: Option<&str>,
    fine: bool,
) {
    const SILL: f32 = 0.5;
    const HEAD: f32 = 3.15;
    const HALF: f32 = 0.98;
    let concrete = Skin::new(Surface::ConcreteWall.into(), rgb(0xc9c6bf));
    let white = Skin::new(Surface::MetalPainted.into(), rgb(0xf0f0ee));
    let gap = door.map(|_| [len / 2.0 - HALF, len / 2.0 + HALF]);
    let runs = match gap {
        Some([a, e]) => vec![[0.0, a], [e, len]],
        None => vec![[0.0, len]],
    };
    b.bar(concrete, f, 0.0, len, HEAD, top, -0.3, 0.0, skip::TOP);
    for [u0, u1] in runs {
        b.bar(concrete, f, u0, u1, -1.0, SILL, -0.3, 0.0, 0);
        b.rect(p.clear, f, u0, u1, SILL, HEAD, -0.15);
        let n = ((u1 - u0) / 1.35).ceil().max(1.0) as usize;
        for i in 0..=n {
            let u = u0 + (u1 - u0) * i as f32 / n as f32;
            b.bar(
                white,
                f,
                u - 0.035,
                u + 0.035,
                SILL,
                HEAD,
                -0.21,
                -0.09,
                skip::CAPS,
            );
        }
        for v in [SILL, 2.2, HEAD - 0.07] {
            b.bar(white, f, u0, u1, v, v + 0.07, -0.21, -0.09, skip::ENDS);
        }
        if fine && u1 - u0 > 2.0 {
            let seat = [u0 + 0.6, u1 - 0.6];
            b.bar(white, f, seat[0], seat[1], 0.55, 0.65, -1.05, -0.65, 0);
            let legs = ((seat[1] - seat[0]) / 1.4).ceil() as usize;
            for i in 0..=legs {
                let u = seat[0] + 0.05 + (seat[1] - seat[0] - 0.1) * i as f32 / legs as f32;
                b.bar(
                    white,
                    f,
                    u - 0.04,
                    u + 0.04,
                    0.2,
                    0.55,
                    -0.92,
                    -0.78,
                    skip::CAPS,
                );
            }
        }
    }
    let (Some(gate), Some([a, e])) = (door, gap) else {
        return;
    };
    b.bar(concrete, f, a, e, -1.0, 0.18, -0.3, 0.0, 0);
    b.rect(p.clear, f, a, e, 0.2, HEAD, -0.15);
    let middle = a.midpoint(e);
    for u in [a + 0.05, middle - 0.05, middle + 0.05, e - 0.05] {
        b.bar(
            white,
            f,
            u - 0.05,
            u + 0.05,
            0.2,
            2.45,
            -0.21,
            -0.09,
            skip::CAPS,
        );
    }
    for (v, high) in [(0.2, 0.2), (2.38, 0.09)] {
        b.bar(white, f, a, e, v, v + high, -0.21, -0.09, skip::ENDS);
    }
    if fine {
        for u in [middle - 0.17, middle + 0.17] {
            b.tube(
                p.steel,
                f.at(u, 0.95, -0.03),
                f.at(u, 1.45, -0.03),
                0.014,
                0.014,
                8,
                true,
            );
        }
        gate_disk(b, p, &f.moved(middle, 2.82, 0.03), gate);
    }
}

/// Floor of the terminal, and the tiled wall of the rooms at the south end.
fn rooms(b: &mut Builder, p: &Palette, plan: &Plan, fine: bool) {
    let outline = terminal();
    let z = FLOOR - plan.z;
    let tile = p.painted(rgb(0xd3ccbe));
    b.floor(tile, &polygon(&plan.flat(&outline)), z, true);
    let dark = p.painted(rgb(0x4b4d50));
    if fine {
        for (i, [a, e]) in across(&outline, Vec2::ONE.normalize(), 1.1)
            .into_iter()
            .enumerate()
        {
            // Bands start and end at different places.
            let mut rng = Rng::new(i as u64);
            let [s, t] = [rng.range(0.0, 0.4), rng.range(0.6, 1.0)].map(|t| a.lerp(e, t));
            let h = (t - s).to_angle();
            let g = Frame::ground(plan.at(s, FLOOR + 0.004), h);
            b.rect(dark, &g, 0.0, s.distance(t), -0.07, 0.07, 0.0);
        }
    }
    const TILES: [u32; 7] = [
        0x24406b, 0x2f5a86, 0x2b6f7c, 0x4b8a8c, 0x1d2f52, 0x7a93a0, 0xb0a284,
    ];
    let mut rng = Rng::new(16);
    for w in ROOMS.windows(2) {
        let f = plan.wall(w[0], w[1]);
        let len = Vec2::from(w[0]).distance(w[1].into());
        let (lo, hi) = (FLOOR - WALK, SLABS[1] - WALK);
        if !fine {
            b.rect(p.painted(rgb(0x35597a)), &f, 0.0, len, lo, hi, 0.0);
            continue;
        }
        let columns = (len / 0.2).ceil() as usize;
        for i in 0..columns {
            let u = [i, i + 1].map(|i| len * i as f32 / columns as f32);
            let mut v = lo - rng.range(0.0, 0.7);
            while v < hi {
                let color = p.painted(rgb(rng.pick(&TILES)));
                b.rect(color, &f, u[0], u[1], v.max(lo), (v + 0.7).min(hi), 0.0);
                v += 0.7;
            }
        }
    }
}

/// Column between the lane and the wall, with a sign for the drivers.
fn post(b: &mut Builder, p: &Palette, foot: Vec3, fine: bool) {
    let white = p.painted(rgb(0xd6d4ce));
    let yellow = p.painted(rgb(0xe2b22c));
    let top = foot + Vec3::Z * (SLABS[1] - WALK);
    let sides = if fine { 28 } else { 6 };
    b.tube(white, foot - Vec3::Z, top, POST, POST, sides, false);
    let r = POST + 0.004;
    b.tube(
        yellow,
        foot - Vec3::Z * 0.3,
        foot + Vec3::Z * 0.22,
        r,
        r,
        sides,
        false,
    );
    if !fine {
        return;
    }
    for heading in [FRAC_PI_2, PI] {
        let n = Vec2::from_angle(heading).extend(0.0);
        let f = Frame::facing(foot + n * (POST + 0.02) + Vec3::Z * 1.75, heading);
        b.bar(yellow, &f, -0.24, 0.24, 0.0, 0.34, -0.015, 0.0, 0);
        let t = Text::new(Font::Highway, 0.055, rgb(0x141414)).align(Align::Center);
        for (v, line) in [
            (0.245, "MAXIMUM"),
            (0.155, "CLEARANCE"),
            (0.045, "11'-10\""),
        ] {
            p.label_within(b, &f.moved(0.0, v, 0.004), line, &t, 0.42);
        }
    }
}

/// Granite around the entrance from 16th Avenue.
fn portal(b: &mut Builder, p: &Palette, plan: &Plan) {
    const TOP: f32 = 4.2;
    let granite = Skin::new(Surface::Granite.into(), rgb(0xe0b8a6));
    let y = OUTER[0][1] + 0.25;
    let (east, west) = (OUTER[0][0], INNER[INNER.len() - 1].0[0]);
    let f = plan.wall([east + 3.1, y], [west - 3.1, y]);
    let wide = east - west + 6.2;
    for u in [[0.0, 3.1], [wide - 3.1, wide]] {
        b.bar(granite, &f, u[0], u[1], -1.0, TOP, -0.6, 0.0, 0);
    }
    b.bar(granite, &f, 0.0, wide, TOP, TOP + 1.3, -0.6, 0.0, 0);
    let s = f.moved(wide / 2.0, TOP + 0.4, 0.02);
    b.bar(
        p.sheeted(rgb(0xf0b81c)),
        &s,
        -1.9,
        1.9,
        0.0,
        0.44,
        -0.02,
        0.0,
        0,
    );
    let t = Text::new(Font::Highway, 0.2, rgb(0x141414)).align(Align::Center);
    p.label_within(
        b,
        &s.moved(0.0, 0.12, 0.004),
        "MAXIMUM CLEARANCE 11'-10\"",
        &t,
        3.6,
    );
}

/// Sign of a gate, which hangs `rod` meters below the ribs and faces the
/// buses.
fn hang(b: &mut Builder, p: &Palette, f: &Frame, gate: &str, rod: f32) {
    let black = p.painted(rgb(0x141416));
    b.bar(black, f, -0.3, 0.3, -0.4, 0.4, -0.03, 0.03, 0);
    for u in [-0.22, 0.22] {
        b.tube(
            black,
            f.at(u, 0.4, 0.0),
            f.at(u, rod, 0.0),
            0.012,
            0.012,
            6,
            false,
        );
    }
    for f in [
        f.moved(0.0, 0.0, 0.032),
        f.moved(0.0, 0.0, -0.032).flipped(),
    ] {
        let t = Text::new(Font::Black, 0.095, WHITE).oblique();
        p.label(b, &f.moved(-0.01, 0.22, 0.0), "GATE", &t);
        let t = Text::new(Font::Black, 0.34, WHITE);
        p.label(b, &f.moved(0.0, -0.28, 0.0), gate, &t);
    }
}

/// Wall with the loop on the outside.
fn wall(a: Vec2, e: Vec2, z: f32) -> Frame {
    // The front's points run with the station on their left.
    Frame::wall(a.extend(z), e.extend(z))
}

fn face(b: &mut Builder, p: &Palette, a: Vec2, e: Vec2, z: f32, h: f32) {
    let f = wall(a, e, z);
    let len = a.distance(e);
    let dark = p.painted(rgb(0x2a2d30));
    b.rect(p.clear, &f, 0.0, len, 0.1, h, -0.4);
    b.bar(dark, &f, 0.0, len, 0.0, 0.12, -0.48, -0.32, 0);
    b.bar(dark, &f, 0.0, len, 2.25, 2.33, -0.46, -0.34, 0);
    let n = (len / 1.4).ceil().max(1.0) as usize;
    for i in 0..n {
        let u = len * i as f32 / n as f32;
        b.bar(
            dark,
            &f,
            u - 0.03,
            u + 0.03,
            0.0,
            h,
            -0.46,
            -0.34,
            skip::CAPS,
        );
    }
}

/// Gray panels along the edge of the deck, from the underside up.
fn fascia(b: &mut Builder, p: &Palette, f: &Frame, len: f32, fine: bool) {
    let panel = p.painted(rgb(0x6f6e6c));
    b.bar(panel, f, -0.02, len + 0.02, -0.15, 2.0, -0.5, 0.6, 0);
    if fine {
        let count = (len / 0.6).round().max(1.0);
        for i in 0..count as i32 {
            let u = len * i as f32 / count;
            b.rect(p.painted(rgb(0x484746)), f, u, u + 0.015, -0.15, 2.0, 0.602);
        }
    }
}

/// Raised letters that follow a line of walls, centered `middle` meters along.
fn letters(
    b: &mut Builder,
    p: &Palette,
    line: &[Vec2],
    z: f32,
    middle: f32,
    text: &str,
    style: Text,
) {
    // Letters whose sides lean the same way stand closer.
    let closer = |a: char, b: char| match (a, b) {
        ('T', 'A') | ('A', 'T') => 0.115 * style.height * style.stretch,
        ('W', 'A') => 0.075 * style.height * style.stretch,
        _ => 0.0,
    };
    let next = text.chars().skip(1).chain([' ']);
    let pairs: Vec<(char, f32)> = text
        .chars()
        .zip(next)
        .map(|(a, b)| (a, closer(a, b)))
        .collect();
    let width = p.measure(&style, text) - pairs.iter().map(|x| x.1).sum::<f32>();
    let mut pen = middle - width / 2.0;
    for (c, less) in pairs {
        let glyph = c.to_string();
        let w = p.measure(&style, &glyph);
        let mut at = pen + w / 2.0;
        pen += w - less;
        for s in line.windows(2) {
            let len = s[0].distance(s[1]);
            if at > len {
                at -= len;
                continue;
            }
            let f = wall(s[0], s[1], z).moved(at - w / 2.0, 0.0, 0.66);
            let side = Text {
                color: rgb(0xb9bab8),
                ..style
            };
            for (d, t) in [
                (0.0, side.ink(Ink::Paint)),
                (0.03, side.ink(Ink::Paint)),
                (0.06, style.ink(Ink::Lit)),
            ] {
                p.label(b, &f.moved(0.0, 0.0, d), &glyph, &t);
            }
            break;
        }
    }
}

fn canopy(site: &mut Site) {
    let shift = site.origin.truncate().as_vec2();
    let z = PLAZA - site.origin.z as f32;
    let line: Vec<Vec2> = CANOPY.iter().map(|q| Vec2::from(*q) - shift).collect();
    let p = &site.lib.palette;
    let mut length = 0.0;
    let mut marks = vec![0.0];
    for w in line.windows(2) {
        length += w[0].distance(w[1]);
        marks.push(length);
    }
    // Point and direction `s` meters along, on a smooth curve.
    let on = |s: f32| {
        let i = marks
            .iter()
            .rposition(|m| *m <= s)
            .unwrap_or(0)
            .min(line.len() - 2);
        let t = (s - marks[i]) / (marks[i + 1] - marks[i]);
        let at = |k: i32| line[(i as i32 + k).clamp(0, line.len() as i32 - 1) as usize];
        let (a, c, d, e) = (at(-1), at(0), at(1), at(2));
        let q = |t: f32| {
            0.5 * (2.0 * c
                + (d - a) * t
                + (2.0 * a - 5.0 * c + 4.0 * d - e) * t * t
                + (3.0 * c - a - 3.0 * d + e) * t * t * t)
        };
        let dir = (q((t + 0.02).min(1.0)) - q((t - 0.02).max(0.0))).normalize_or(Vec2::X);
        (q(t), dir)
    };
    let bay = 7.6;
    let bays = (length / bay).floor() as i32;
    let bay = length / bays as f32;
    for fine in [true, false] {
        let b = if fine { &mut site.near } else { &mut site.far };
        let steel = p.painted(rgb(0xeceeed));
        let (n, m) = if fine { (8, 10) } else { (2, 4) };
        // The fabric peaks over each frame, and sags and pulls in between.
        let point = |i: i32, k: i32| {
            let s = (i as f32 / n as f32 * bay).min(length);
            let (q, d) = on(s);
            let phase = (i as f32 / n as f32 * PI).sin().abs();
            let half = 5.2 - 0.7 * phase;
            let w = k as f32 / m as f32 * 2.0 - 1.0;
            let up =
                4.9 + 1.0 * (1.0 - w * w) * (1.0 - 0.45 * phase) - 0.25 * phase + s / length * 0.9;
            (q + d.perp() * w * half).extend(z + up)
        };
        for i in 0..bays * n {
            for k in 0..m {
                let q = [
                    point(i, k),
                    point(i + 1, k),
                    point(i + 1, k + 1),
                    point(i, k + 1),
                ];
                b.quad(p.fabric, q);
            }
        }
        let sides = if fine { 10 } else { 4 };
        for k in [0, m] {
            let edge: Vec<Vec3> = (0..=bays * n).map(|i| point(i, k)).collect();
            b.pipe(steel, &edge, 0.05, 5);
        }
        for i in 0..=bays {
            let rib: Vec<Vec3> = (0..=m).map(|k| point(i * n, k) - Vec3::Z * 0.12).collect();
            b.pipe(steel, &rib, 0.1, sides.min(8));
            let (q, d) = on(i as f32 * bay);
            // Columns stand toward the loop.
            let foot = (q - d.perp() * 1.6).extend(z);
            b.tube(steel, foot, foot + Vec3::Z * 4.6, 0.17, 0.14, sides, false);
            for w in [-3.4f32, -0.2, 2.2] {
                let head = (q + d.perp() * w).extend(z + 5.3);
                b.tube(
                    steel,
                    foot + Vec3::Z * 4.0,
                    head,
                    0.07,
                    0.06,
                    sides.min(6),
                    false,
                );
            }
        }
        disk(b, p, (on(length).0 + Vec2::new(-5.0, 1.0)).extend(z), fine);
    }
    for i in 0..bays {
        let (q, _) = on((i as f32 + 0.5) * bay);
        let at = (q + shift).extend(PLAZA + 4.3);
        site.light(Light::point(at.as_dvec3(), kelvin(3800.0), 420.0, 14.0));
    }
}

/// Round canopy at the end by Broadway, on one branching column and a few
/// slim ones.
fn disk(b: &mut Builder, p: &Palette, foot: Vec3, fine: bool) {
    let steel = p.painted(rgb(0xeceeed));
    let (rings, around) = if fine { (6, 48) } else { (2, 16) };
    let radius = 8.6;
    let at = |i: usize, j: usize| {
        let a = TAU * i as f32 / around as f32;
        let t = j as f32 / rings as f32;
        // Twelve panels scallop the edge.
        let r = radius * t * (1.0 - 0.035 * t * (a * 6.0).sin().abs());
        foot + Vec3::new(a.cos() * r, a.sin() * r, 7.9 + 1.5 * (1.0 - t).powf(1.4))
    };
    for i in 0..around {
        for j in 0..rings {
            let q = [at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)];
            b.quad(p.fabric, q);
        }
    }
    let sides = if fine { 14 } else { 5 };
    let rim: Vec<Vec3> = (0..=around).map(|i| at(i, rings)).collect();
    b.pipe(steel, &rim, 0.09, 6);
    b.tube(steel, foot, foot + Vec3::Z * 5.4, 0.32, 0.26, sides, false);
    for k in 0..12 {
        let a = TAU * k as f32 / 12.0;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let path = [
            foot + Vec3::Z * 5.2,
            foot + out * 2.6 + Vec3::Z * 7.6,
            foot + out * 8.3 + Vec3::Z * 7.85,
        ];
        b.pipe(steel, &path, 0.08, sides.min(6));
    }
    for k in 0..4 {
        let a = 0.6 + TAU * k as f32 / 4.0;
        let q = foot + Vec3::new(a.cos(), a.sin(), 0.0) * 6.4;
        b.tube(steel, q, q + Vec3::Z * 7.9, 0.16, 0.14, sides, false);
    }
    b.disc(
        p.lamp(Lamp::Ceiling),
        foot + Vec3::Z * 7.7,
        -Vec3::Z,
        0.35,
        12,
    );
}
