//! Stalls in parking lots: rows along the straight sides, beside mapped aisles,
//! and through the middle, each with room to drive out.  Paint, oil, and where
//! cars stand.

use std::collections::HashMap;

use geo::{LineString, Simplify};
use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::{AreaKind, PropKind, RoadClass};
use rtd_render::{MaterialId, MeshData};
use rtd_world::surface::ribbon::xy;
use rtd_world::surface::{Ground, SurfaceBuilder};
use tiny_skia::{FillRule, Mask, PathBuilder, Transform};

use crate::buildings::pole;
use crate::chunks::Chunks;
use crate::drape::{Corner, Drape};
use crate::kit::{contains, edge_distance, ring};
use crate::noise::{Dice, hash, unit, value};
use crate::paint::GroundMaterials;
use crate::stations::Service;
use crate::streets::Streets;
use crate::{TileInput, glyphs};

const PITCH: f64 = 2.7;
const DEPTH: f64 = 5.0;
const LINE: f64 = 0.1;
const LIFT: f32 = 0.006;
/// Meters between a bus and the middle line of a parked car, at least.
pub const ASIDE: f64 = 1.5;

struct Lot {
    /// The outline, and the holes.
    rings: Vec<Vec<Vec2>>,
    lo: Vec2,
    hi: Vec2,
}

/// Runs from `p`, at the open end, `DEPTH` meters along `d`.
struct Stripe {
    lot: usize,
    /// Stripes of one row share a number.
    row: usize,
    p: DVec2,
    d: DVec2,
}

/// What fills a lot, and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Home,
    Shop,
    Work,
    /// Beside a rail station, where people leave cars for the day.
    Ride,
}

impl Place {
    /// Share of the stalls taken at `hour`, from 0 to 24.
    pub fn share(self, weekday: bool, hour: f32) -> f32 {
        // Hour and share, joined by straight lines.
        let points: &[(f32, f32)] = match (self, weekday) {
            (Place::Home, true) => &[
                (0.0, 0.85),
                (6.0, 0.82),
                (9.5, 0.42),
                (15.5, 0.45),
                (20.0, 0.8),
            ],
            (Place::Home, false) => &[
                (0.0, 0.85),
                (8.0, 0.82),
                (12.0, 0.6),
                (17.0, 0.62),
                (22.0, 0.82),
            ],
            (Place::Shop, true) => &[
                (0.0, 0.05),
                (6.5, 0.07),
                (12.0, 0.55),
                (18.0, 0.6),
                (22.5, 0.1),
            ],
            (Place::Shop, false) => &[
                (0.0, 0.06),
                (8.0, 0.1),
                (13.0, 0.7),
                (18.0, 0.6),
                (22.5, 0.12),
            ],
            (Place::Work, true) => &[
                (0.0, 0.07),
                (6.0, 0.1),
                (9.0, 0.72),
                (15.5, 0.7),
                (18.5, 0.12),
            ],
            (Place::Work, false) => &[(0.0, 0.06), (12.0, 0.14), (18.0, 0.08)],
            (Place::Ride, true) => &[
                (0.0, 0.08),
                (5.5, 0.1),
                (8.5, 0.66),
                (15.5, 0.64),
                (19.0, 0.14),
            ],
            (Place::Ride, false) => &[(0.0, 0.08), (9.0, 0.12), (13.0, 0.26), (22.0, 0.12)],
        };
        let next = points.iter().position(|q| q.0 > hour);
        let (a, b) = match next {
            Some(i) => (points[i.max(1) - 1], points[i]),
            None => (points[points.len() - 1], (24.0, points[0].1)),
        };
        a.1 + (b.1 - a.1) * ((hour - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
    }
}

/// Room for a parked car.
#[derive(Clone, Copy, Debug)]
pub struct Stall {
    /// Middle of the stall, on the ground.
    pub at: Vec3,
    pub up: Vec3,
    /// Which way a car that drove in points, in radians counterclockwise from
    /// east.
    pub heading: f32,
    pub place: Place,
    /// A car stands here while [`Place::share`] is above this, which may
    /// exceed 1.
    pub rank: f32,
    pub seed: u32,
}

/// Cells of half a meter, `SIDE` to a side of the tile.
const FINE: f32 = 2.0;
const SIDE: u32 = (TILE_SIZE as f32 * FINE) as u32;

/// What the ground of a tile is good for.
struct Room {
    lots: Mask,
    walls: Mask,
    /// Lanes which cars drive, on a lot or beside one.
    lanes: Mask,
    /// Stalls so far.
    taken: Mask,
}

fn blank() -> Mask {
    Mask::new(SIDE, SIDE).expect("a tile has cells")
}

/// Fills rings, whose holes are rings too.
fn fill<'a>(mask: &mut Mask, rings: impl IntoIterator<Item = &'a [Vec2]>) {
    let mut path = PathBuilder::new();
    for r in rings {
        let Some((first, rest)) = r.split_first() else {
            continue;
        };
        path.move_to(first.x, first.y);
        rest.iter().for_each(|p| path.line_to(p.x, p.y));
        path.close();
    }
    if let Some(path) = path.finish() {
        let scale = Transform::from_scale(FINE, FINE);
        mask.fill_path(&path, FillRule::EvenOdd, false, scale);
    }
}

fn marked(mask: &Mask, p: Vec2) -> bool {
    let c = (p * FINE).floor();
    let inside = c.cmpge(Vec2::ZERO).all() && c.cmplt(Vec2::splat(SIDE as f32)).all();
    inside && mask.data()[c.y as usize * SIDE as usize + c.x as usize] > 0
}

/// Corners of the rectangle from `a` to `z` meters along `y`, `PITCH` wide.
fn slab(p: Vec2, x: Vec2, y: Vec2, [a, z]: [f32; 2]) -> [Vec2; 4] {
    let across = x * PITCH as f32;
    [p + y * a, p + across + y * a, p + across + y * z, p + y * z]
}

impl Room {
    /// Meters behind a stall which stay free, and the space between rows in the
    /// middle of a lot.
    const AISLE: f32 = 4.8;
    const MODULE: f32 = 2.0 * DEPTH as f32 + 6.0;

    /// Whether a car fits into the stall whose front left corner is `p`, and
    /// can drive out.  `x` runs along the front, and `y` toward the aisle.
    fn fits(&self, p: Vec2, x: Vec2, y: Vec2) -> bool {
        let deep = DEPTH as f32;
        let across = [0.35, 1.35, 2.35];
        let all = |rows: &[f32], good: &dyn Fn(Vec2) -> bool| {
            rows.iter()
                .all(|v| across.iter().all(|u| good(p + x * *u + y * *v)))
        };
        all(&[0.3, 1.5, 2.7, 3.9, deep - 0.3], &|q| {
            marked(&self.lots, q)
                && !marked(&self.walls, q)
                && !marked(&self.lanes, q)
                && !marked(&self.taken, q)
        }) && all(&[deep + 0.4, deep + 2.4, deep + Self::AISLE - 0.4], &|q| {
            (marked(&self.lots, q) || marked(&self.lanes, q))
                && !marked(&self.walls, q)
                && !marked(&self.taken, q)
        })
    }

    /// Whether the lot runs on ahead of a stall to a street, as at an entrance.
    fn entrance(&self, p: Vec2, x: Vec2, y: Vec2) -> bool {
        let ahead = (1..10).map(|i| p + x * (PITCH / 2.0) as f32 - y * i as f32);
        for q in ahead {
            if marked(&self.lanes, q) {
                return true;
            }
            if !marked(&self.lots, q) || marked(&self.taken, q) || marked(&self.walls, q) {
                return false;
            }
        }
        false
    }

    /// Fills the line from `p` along `x` with stalls, open toward `y`.  `rim`
    /// tells whether the line is a side of the lot.
    fn row(&mut self, [p, x, y]: [Vec2; 3], len: f32, rim: bool, out: &mut Vec<Row>) {
        const LEAST: usize = 3;
        let pitch = PITCH as f32;
        let options = [0.0, 0.9, 1.8].map(|shift| {
            let count = ((len - shift) / pitch + 0.02).floor().max(0.0) as usize;
            let at = move |i: usize| p + x * (shift + i as f32 * pitch);
            let good: Vec<bool> = (0..count)
                .map(|i| self.fits(at(i), x, y) && !(rim && self.entrance(at(i), x, y)))
                .collect();
            (shift, good)
        });
        let many = |o: &(f32, Vec<bool>)| o.1.iter().filter(|g| **g).count();
        let Some((shift, good)) = options.iter().rev().max_by_key(|o| many(o)) else {
            return;
        };
        let mut next = 0;
        for run in good.chunk_by(|a, b| a == b) {
            let from = next;
            next += run.len();
            if !run[0] || run.len() < LEAST {
                continue;
            }
            let p = p + x * (shift + from as f32 * pitch);
            for i in 0..run.len() {
                let q = p + x * (i as f32 * pitch);
                fill(&mut self.taken, [&slab(q, x, y, [0.0, DEPTH as f32])[..]]);
                let aisle = [DEPTH as f32 + 0.1, DEPTH as f32 + Self::AISLE - 0.4];
                fill(&mut self.lanes, [&slab(q, x, y, aisle)[..]]);
            }
            out.push(Row {
                p,
                x,
                y,
                count: run.len(),
            });
        }
    }
}

/// Stalls side by side.
struct Row {
    /// Front corner of the first.
    p: Vec2,
    /// Unit vectors along the row, and from the front to the aisle.
    x: Vec2,
    y: Vec2,
    count: usize,
}

/// The straight sides of a counterclockwise ring, or a clockwise hole, longest
/// first: start, unit direction, and length.  The lot lies to the left.
fn sides(rings: &[Vec<Vec2>]) -> Vec<(Vec2, Vec2, f32)> {
    /// Surveyed outlines wander around the curb by this much.
    const WANDER: f64 = 0.8;
    let mut out = Vec::new();
    for r in rings {
        let corners = r.iter().chain(r.first()).map(|p| (p.x as f64, p.y as f64));
        let line = LineString::from_iter(corners).simplify(WANDER);
        let points: Vec<Vec2> = line
            .coords()
            .map(|c| Vec2::new(c.x as f32, c.y as f32))
            .collect();
        for w in points.windows(2) {
            if let Some(d) = (w[1] - w[0]).try_normalize() {
                out.push((w[0], d, w[0].distance(w[1])));
            }
        }
    }
    out.sort_by(|a, b| b.2.total_cmp(&a.2));
    out
}

fn layout(input: &TileInput, streets: &Streets) -> (Vec<Lot>, Vec<Stripe>) {
    let o = input.tile.id.origin().as_vec2();
    let local = |r: &[[f32; 2]]| -> Vec<Vec2> { ring(r).iter().map(|p| *p - o).collect() };
    let areas = input.tile.areas.iter();
    let lots: Vec<Lot> = areas
        .filter(|a| a.kind == AreaKind::Parking)
        .map(|a| {
            let outer = local(&a.shape.outer);
            Lot {
                lo: outer.iter().copied().fold(Vec2::MAX, Vec2::min),
                hi: outer.iter().copied().fold(Vec2::MIN, Vec2::max),
                rings: std::iter::once(outer)
                    .chain(a.shape.holes.iter().map(|h| local(h)))
                    .collect(),
            }
        })
        .collect();
    let mut out = Vec::new();
    if lots.is_empty() {
        return (lots, out);
    }
    let mut room = Room {
        lots: blank(),
        walls: blank(),
        lanes: blank(),
        taken: blank(),
    };
    for l in &lots {
        fill(&mut room.lots, l.rings.iter().map(Vec::as_slice));
    }
    for b in &input.tile.buildings {
        let r = &b.footprint;
        let rings: Vec<_> = std::iter::once(&r.outer).chain(&r.holes).collect();
        let rings: Vec<Vec<Vec2>> = rings.iter().map(|r| local(r)).collect();
        fill(&mut room.walls, rings.iter().map(Vec::as_slice));
    }
    // Lanes over the lots, as start, unit direction, length, and half width.
    let mut lanes = Vec::new();
    for e in streets.edges([o, o + TILE_SIZE as f32]) {
        let e = &input.roads.edges[e.ix()];
        let half = e.width() / 2.0;
        // The map puts aisles off the middle.
        let sure = if e.class == RoadClass::ParkingAisle {
            0.6
        } else {
            half
        };
        for w in e.points.windows(2) {
            let (a, z) = (xy(w[0]).as_vec2() - o, xy(w[1]).as_vec2() - o);
            let Some(d) = (z - a).try_normalize() else {
                continue;
            };
            let n = d.perp() * sure;
            fill(&mut room.lanes, [&[a - n, z - n, z + n, a + n][..]]);
            if matches!(e.class, RoadClass::ParkingAisle | RoadClass::Service) {
                lanes.push((a, d, a.distance(z), half));
            }
        }
    }
    let mut row = 0;
    for (lot, l) in lots.iter().enumerate() {
        let mut rows = Vec::new();
        let sides = sides(&l.rings);
        for &(p, d, len) in &sides {
            room.row([p + d.perp() * 0.3, d, d.perp()], len, true, &mut rows);
        }
        let near = |p: Vec2| p.cmpge(l.lo).all() && p.cmple(l.hi).all();
        for &(a, d, len, half) in &lanes {
            if len < 6.0 || !(near(a) || near(a + d * len) || near(a + d * len / 2.0)) {
                continue;
            }
            for y in [d.perp(), -d.perp()] {
                let front = a - y * (half + DEPTH as f32 + 0.15);
                room.row([front, d, y], len, false, &mut rows);
            }
        }
        if let Some(&(a, d, _)) = sides.first() {
            let across = |f: fn(f32, f32) -> f32, v: Vec2, from: f32| {
                l.rings[0].iter().map(|p| (*p - a).dot(v)).fold(from, f)
            };
            let (from, to) = (across(f32::min, d, 0.0), across(f32::max, d, 0.0));
            let deep = across(f32::max, d.perp(), 0.0);
            for m in 1..=(deep / Room::MODULE) as usize {
                let p = a + d * from + d.perp() * (m as f32 * Room::MODULE + 0.3);
                for y in [-d.perp(), d.perp()] {
                    room.row([p, d, y], to - from, false, &mut rows);
                }
            }
        }
        for r in rows {
            for i in 0..=r.count {
                let front = r.p + r.x * (i as f32 * PITCH as f32);
                out.push(Stripe {
                    lot,
                    row,
                    p: (front + r.y * DEPTH as f32).as_dvec2(),
                    d: -r.y.as_dvec2(),
                });
            }
            row += 1;
        }
    }
    (lots, out)
}

/// Paint and oil on the pavement of the lots.
pub fn build(
    chunks: &mut Chunks,
    input: &TileInput,
    streets: &Streets,
    drape: &Drape,
    m: &GroundMaterials,
) {
    let (lots, stripes) = layout(input, streets);
    let o = input.tile.id.origin();
    let on_lot =
        |t: &rtd_world::surface::Triangle| t.ground == Ground::Land(Some(AreaKind::Parking));
    let line = |mesh: &mut MeshData, material, a: DVec2, z: DVec2, alpha: [f32; 2]| {
        let n = (z - a).normalize_or(DVec2::X).perp() * (LINE / 2.0);
        let mut quad = [a - n, z - n, z + n, a + n].map(|p| p.as_vec2());
        glyphs::orient(&mut quad);
        let (from, d) = (a.as_vec2(), (z - a).as_vec2());
        let quad = quad.map(|p| {
            let t = ((p - from).dot(d) / d.length_squared()).clamp(0.0, 1.0);
            Corner::new(p, p, [1.0, 1.0, 1.0, alpha[0] + (alpha[1] - alpha[0]) * t])
        });
        drape.polygon(mesh, material, &quad, LIFT, on_lot);
    };
    let look: Vec<(MaterialId, f32, bool)> = lots
        .iter()
        .map(|l| {
            let c = (o.as_vec2() + l.lo).round();
            let luck = |salt| unit(c.x as i64, c.y as i64, salt);
            let paint = if luck(95) < 0.45 { m.yellow } else { m.white };
            // Some lots were painted again, a little to the side.
            (paint, 0.6 + 0.4 * luck(96), luck(97) < 0.15)
        })
        .collect();
    for (i, s) in stripes.iter().enumerate() {
        let (paint, fresh, twice) = look[s.lot];
        let end = |t: f64| s.p + s.d * (DEPTH * t);
        // Tires and plows wear lines most at the open end.
        let wear = |t: f64| {
            let patchy = value(o + end(t), 1.7, 98);
            fresh * (0.55 + 0.3 * t as f32 + 0.45 * patchy).min(1.0)
        };
        chunks.near(s.p.as_vec2(), |mesh, level| {
            if level > 0 {
                line(mesh, paint, end(0.0), end(1.0), [0.75 * fresh; 2]);
                return;
            }
            for k in 0..3 {
                let (a, z) = (k as f64 / 3.0, (k + 1) as f64 / 3.0);
                line(mesh, paint, end(a), end(z), [wear(a), wear(z)]);
            }
            if twice {
                let old = s.d.perp() * 0.8;
                let faint = [0.18 * wear(0.0), 0.3 * wear(1.0)];
                line(mesh, paint, end(0.1) + old, end(0.9) + old, faint);
            }
        });
        let next = stripes.get(i + 1).filter(|n| n.row == s.row);
        if let Some(n) = next {
            let middle = s.p.lerp(n.p, 0.5) + s.d * (DEPTH / 2.0);
            drips(chunks, drape, m, o, middle, s.d);
        }
    }
}

/// Oil below the engines of the cars which stood in a stall around `at`,
/// facing along `d`.
fn drips(
    chunks: &mut Chunks,
    drape: &Drape,
    m: &GroundMaterials,
    origin: DVec2,
    at: DVec2,
    d: DVec2,
) {
    const DARK: [f32; 3] = [0.06, 0.055, 0.05];
    const POINTS: usize = 7;
    let world = ((origin + at) * 4.0).round();
    let mut r = Dice::new(hash(world.x as i64, world.y as i64, 99));
    // About a third of the stalls are clean.
    let count = [0, 1, 1, 2, 1, 0][r.pick(6)];
    let (at, d) = (at.as_vec2(), d.as_vec2());
    for _ in 0..count {
        let p = at + d * r.range(0.5, 1.7) + d.perp() * r.range(-0.35, 0.35);
        let (wide, long) = (r.range(0.15, 0.3), r.range(0.15, 0.32));
        let alpha = r.range(0.3, 0.45);
        let rim: [Vec2; POINTS] = std::array::from_fn(|i| {
            let a = i as f32 / POINTS as f32 * std::f32::consts::TAU;
            let k = r.range(0.8, 1.15);
            p + d * (a.cos() * long * k) + d.perp() * (a.sin() * wide * k)
        });
        let corner = |p: Vec2, a: f32| Corner::new(p, p, [DARK[0], DARK[1], DARK[2], a]);
        chunks.near(p, |mesh, level| {
            if level > 0 {
                return;
            }
            for i in 0..POINTS {
                let (a, b) = (rim[i], rim[(i + 1) % POINTS]);
                let fan = [corner(p, alpha), corner(a, 0.0), corner(b, 0.0)];
                drape.polygon(mesh, m.stain, &fan, LIFT * 0.6, |t| {
                    t.ground == Ground::Land(Some(AreaKind::Parking))
                });
            }
        });
    }
}

/// Every stall of the tile where a car fits: on the pavement of the lot, and
/// clear of buildings, trees, posts, and other stalls.  `free` tells
/// whether every bus passes at least [`ASIDE`] meters from a point of the
/// world.
pub fn stalls(
    input: &TileInput,
    b: &SurfaceBuilder,
    service: &Service,
    free: impl Fn(DVec2) -> bool,
) -> Vec<Stall> {
    /// Circles of this radius, spaced along a car, cover the car.
    const REACH: f32 = 1.05;
    const SPACED: [f32; 3] = [-1.5, 0.0, 1.5];
    let origin = input.tile.id.origin();
    let streets = Streets::around(b, origin);
    let (lots, stripes) = layout(input, &streets);
    let o = origin.as_vec2();
    let places: Vec<Place> = lots
        .iter()
        .map(|l| place(input, service, o + (l.lo + l.hi) / 2.0))
        .collect();
    let cell = |p: Vec2| ((p.x / 4.0).floor() as i32, (p.y / 4.0).floor() as i32);
    // What stands in the way, with a radius.
    let mut taken: HashMap<(i32, i32), Vec<(Vec2, f32)>> = HashMap::new();
    for q in &input.tile.props {
        let at = Vec2::new(q.pos[0], q.pos[1]) - o;
        let radius = if matches!(q.kind, PropKind::Tree { .. }) {
            0.5
        } else {
            0.25
        };
        taken.entry(cell(at)).or_default().push((at, radius));
    }
    for foot in pole::all(input.tile, input.roads, input.surface, &streets) {
        let at = foot.truncate() - o;
        taken.entry(cell(at)).or_default().push((at, 0.25));
    }
    let walls: Vec<(Vec<Vec2>, Vec2, Vec2)> = input
        .tile
        .buildings
        .iter()
        .map(|b| {
            let outer: Vec<Vec2> = ring(&b.footprint.outer).iter().map(|p| *p - o).collect();
            let lo = outer.iter().copied().fold(Vec2::MAX, Vec2::min) - REACH;
            let hi = outer.iter().copied().fold(Vec2::MIN, Vec2::max) + REACH;
            (outer, lo, hi)
        })
        .collect();
    let mut out = Vec::new();
    for w in stripes.windows(2) {
        let (a, z) = (&w[0], &w[1]);
        let apart = a.p.distance(z.p);
        if a.row != z.row || a.lot != z.lot || !(0.8..1.3).contains(&(apart / PITCH)) {
            continue;
        }
        let d = (a.d + z.d).normalize_or(a.d).as_vec2();
        let middle = (a.p.lerp(z.p, 0.5)).as_vec2() + d * (DEPTH / 2.0) as f32;
        let car = SPACED.map(|s| middle + d * s);
        let c = cell(middle);
        let blocked = |p: Vec2| {
            let near = (-1..=1).flat_map(|x| (-1..=1).map(move |y| (c.0 + x, c.1 + y)));
            near.filter_map(|c| taken.get(&c))
                .flatten()
                .any(|t| t.0.distance(p) < t.1 + REACH)
                || walls.iter().any(|(r, lo, hi)| {
                    p.cmpge(*lo).all()
                        && p.cmple(*hi).all()
                        && (contains(r, p) || edge_distance(r, p) < REACH)
                })
        };
        if car
            .iter()
            .any(|p| blocked(*p) || !free((o + *p).as_dvec2()))
        {
            continue;
        }
        let ground = |p: Vec2| {
            let z = crate::buildings::terrain(input.tile, o + p);
            let hit = input.surface.at((o + p).as_dvec2(), z.into(), 1.0)?;
            (hit.ground == Ground::Land(Some(AreaKind::Parking))).then_some(hit)
        };
        let hits = [-2.2, 0.0, 2.2].map(|s| ground(middle + d * s));
        let [Some(_), Some(hit), Some(_)] = hits else {
            continue;
        };
        for p in car {
            taken.entry(cell(p)).or_default().push((p, REACH));
        }
        let at = o + middle;
        let (x, y) = ((at.x * 4.0).round() as i64, (at.y * 4.0).round() as i64);
        // Some lots are busier than others, and some corners of a lot.
        let lot = (o + lots[a.lot].lo).round();
        let busy = 0.65 + 0.5 * unit(lot.x as i64, lot.y as i64, 91);
        let corner = 0.55 + 0.9 * value(at.as_dvec2(), 24.0, 92);
        out.push(Stall {
            at: at.extend(hit.z as f32),
            up: hit.normal,
            heading: d.to_angle(),
            place: places[a.lot],
            rank: unit(x, y, 93) / (busy * corner),
            seed: crate::noise::hash(x, y, 94) as u32,
        });
    }
    out
}

fn place(input: &TileInput, service: &Service, p: Vec2) -> Place {
    if !service.rail(p, 220.0).is_empty() {
        return Place::Ride;
    }
    let around = |kind: AreaKind| {
        let mut areas = input.tile.areas.iter().filter(|a| a.kind == kind);
        areas.any(|a| contains(&ring(&a.shape.outer), p))
    };
    if around(AreaKind::Industrial) {
        Place::Work
    } else if around(AreaKind::Residential) {
        Place::Home
    } else {
        Place::Shop
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_run_on_past_midnight() {
        for place in [Place::Home, Place::Shop, Place::Work, Place::Ride] {
            for weekday in [false, true] {
                let mut last = place.share(weekday, 23.99);
                for quarter in 0..96 {
                    let now = place.share(weekday, quarter as f32 / 4.0);
                    assert!((now - last).abs() < 0.12, "{place:?} at {quarter}");
                    last = now;
                }
            }
        }
    }
}
