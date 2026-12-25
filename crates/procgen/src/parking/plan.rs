//! Where a parking lot has room for stalls, dumpsters, and lamps.  Places are in
//! meters from the tile's corner.

use geo::{LineString, Simplify};
use glam::Vec2;
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::{AreaKind, RoadClass, RoadGraph, Tile};
use rtd_world::surface::ribbon::xy;
use tiny_skia::{FillRule, Mask, PathBuilder, Transform};

use super::{DEPTH, PITCH};
use crate::kit::{area, ring};
use crate::noise::unit;
use crate::streets::Streets;

pub struct Lot {
    /// The outline, and the holes.
    pub rings: Vec<Vec<Vec2>>,
    pub lo: Vec2,
    pub hi: Vec2,
}

/// Stalls side by side.
pub struct Row {
    /// Index into the plan's lots.
    pub lot: usize,
    /// Whether cars face a side of the lot.
    pub rim: bool,
    /// Front corner of the first.
    pub p: Vec2,
    /// Unit vectors along the row, and from the front to the aisle.
    pub x: Vec2,
    pub y: Vec2,
    pub count: usize,
}

/// Room for a dumpster by the side of a lot.
pub struct Bin {
    pub at: Vec2,
    /// Unit vector toward the lot.
    pub out: Vec2,
}

pub struct Plan {
    pub lots: Vec<Lot>,
    pub rows: Vec<Row>,
    pub bins: Vec<Bin>,
    pub room: Room,
}

/// Cells of half a meter, `SIDE` to a side of the tile.
const FINE: f32 = 2.0;
const SIDE: u32 = (TILE_SIZE as f32 * FINE) as u32;

/// What the ground of a tile is good for.
pub struct Room {
    pub lots: Mask,
    pub walls: Mask,
    /// Lanes which cars drive, on a lot or beside one.
    pub lanes: Mask,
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

pub fn marked(mask: &Mask, p: Vec2) -> bool {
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
    fn row(&mut self, lot: usize, [p, x, y]: [Vec2; 3], len: f32, rim: bool, out: &mut Vec<Row>) {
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
                lot,
                rim,
                p,
                x,
                y,
                count: run.len(),
            });
        }
    }

    /// Opens a side along the street where no other way leads to the lot.
    fn open(&mut self, sides: &[(Vec2, Vec2, f32)], origin: Vec2, streets: &Streets) {
        /// Of the driveway.
        const WIDE: f32 = 6.0;
        let reached = sides.iter().any(|&(a, d, len)| {
            (0..=len as usize).any(|i| marked(&self.lanes, a + d * i as f32 - d.perp() * 1.5))
        });
        let along = |&&(a, d, len): &&(Vec2, Vec2, f32)| {
            let street = streets.front(origin + a + d * (len / 2.0), 26.0);
            len > WIDE + 1.0 && street.is_some_and(|h| h.curb() < 10.0 && h.dir.dot(d).abs() > 0.9)
        };
        if let Some(&(a, d, len)) = sides.iter().find(along).filter(|_| !reached) {
            let from = if unit(a.x as i64, a.y as i64, 103) < 0.5 {
                0.5
            } else {
                len - WIDE - 0.5
            };
            let (p, y) = (a + d * from - d.perp() * 3.0, d.perp() * 9.0);
            let across = d * WIDE;
            fill(
                &mut self.lanes,
                [&[p, p + across, p + across + y, p + y][..]],
            );
        }
    }

    /// Finds a place for one or two dumpsters by a side of the lot, at an alley
    /// or far from the street, and keeps stalls off.
    fn bins(
        &mut self,
        lot: &Lot,
        sides: &[(Vec2, Vec2, f32)],
        origin: Vec2,
        streets: &Streets,
        out: &mut Vec<Bin>,
    ) {
        /// Along the side, and from the side into the lot.
        const WIDE: f32 = 2.4;
        const DEEP: f32 = 2.0;
        const STEP: f32 = 2.0;
        /// Square meters of the smallest lot with a dumpster.
        const LEAST: f32 = 250.0;
        let key = (origin + lot.lo).round();
        let luck = |salt| unit(key.x as i64, key.y as i64, salt);
        if area(&lot.rings[0]).abs() < LEAST || luck(101) < 0.2 {
            return;
        }
        let fits = |p: Vec2, d: Vec2| {
            let y = d.perp();
            let across = [-0.5, 0.0, 0.5].map(|k| p + d * (k * WIDE));
            across.iter().all(|q| {
                let solid = [0.3, DEEP / 2.0, DEEP].iter().all(|v| {
                    let q = *q + y * *v;
                    marked(&self.lots, q) && !marked(&self.walls, q) && !marked(&self.lanes, q)
                });
                // The truck comes from ahead.
                let open = [3.5, 5.0, 6.5].iter().all(|v| {
                    let q = *q + y * *v;
                    (marked(&self.lots, q) || marked(&self.lanes, q)) && !marked(&self.walls, q)
                });
                solid && open
            })
        };
        let worth = |p: Vec2| {
            const FAR: f32 = 40.0;
            let at = origin + p;
            let alley = streets.nearest(at, 8.0, |c| c == RoadClass::Alley);
            let street = streets.front(at, FAR).map_or(FAR, |h| h.curb());
            street + if alley.is_some() { 25.0 } else { 0.0 }
        };
        let mut best: Option<(f32, Vec2, Vec2)> = None;
        for &(a, d, len) in sides {
            for i in 0..((len - WIDE) / STEP).max(0.0) as usize {
                let p = a + d * (WIDE / 2.0 + i as f32 * STEP);
                if !fits(p, d) {
                    continue;
                }
                let w = worth(p);
                if best.is_none_or(|b| w > b.0) {
                    best = Some((w, p, d));
                }
            }
        }
        let Some((_, p, d)) = best else { return };
        let mut spots = vec![p];
        if luck(102) < 0.35 {
            spots.extend(
                [1.0, -1.0]
                    .map(|k| p + d * (k * WIDE))
                    .into_iter()
                    .find(|q| fits(*q, d)),
            );
        }
        let y = d.perp();
        for p in spots {
            let (a, z) = (p - d * (WIDE / 2.0), p + d * (WIDE / 2.0));
            let ahead = y * (DEEP + 1.5);
            fill(&mut self.taken, [&[a, z, z + ahead, a + ahead][..]]);
            out.push(Bin {
                at: p + y * (DEEP / 2.0 + 0.1),
                out: y,
            });
        }
    }
}

/// The straight sides of a counterclockwise ring, or a clockwise hole, longest
/// first: start, unit direction, and length.  The lot lies to the left.
pub fn sides(rings: &[Vec<Vec2>]) -> Vec<(Vec2, Vec2, f32)> {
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

impl Plan {
    pub fn new(tile: &Tile, roads: &RoadGraph, streets: &Streets) -> Self {
        let o = tile.id.origin().as_vec2();
        let local = |r: &[[f32; 2]]| -> Vec<Vec2> { ring(r).iter().map(|p| *p - o).collect() };
        let areas = tile.areas.iter();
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
        let mut room = Room {
            lots: blank(),
            walls: blank(),
            lanes: blank(),
            taken: blank(),
        };
        for l in &lots {
            fill(&mut room.lots, l.rings.iter().map(Vec::as_slice));
        }
        if lots.is_empty() {
            return Self {
                lots,
                rows: Vec::new(),
                bins: Vec::new(),
                room,
            };
        }
        for b in &tile.buildings {
            let r = &b.footprint;
            let rings: Vec<_> = std::iter::once(&r.outer).chain(&r.holes).collect();
            let rings: Vec<Vec<Vec2>> = rings.iter().map(|r| local(r)).collect();
            fill(&mut room.walls, rings.iter().map(Vec::as_slice));
        }
        for a in tile.areas.iter().filter(|a| a.kind == AreaKind::Driveway) {
            fill(&mut room.lanes, [&local(&a.shape.outer)[..]]);
        }
        // Lanes over the lots, as start, unit direction, length, and half width.
        let mut lanes = Vec::new();
        for e in streets.edges([o, o + TILE_SIZE as f32]) {
            let e = &roads.edges[e.ix()];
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
        let (mut rows, mut bins) = (Vec::new(), Vec::new());
        for (lot, l) in lots.iter().enumerate() {
            let sides = sides(&l.rings);
            room.open(&sides, o, streets);
            room.bins(l, &sides, o, streets, &mut bins);
            for &(p, d, len) in &sides {
                room.row(lot, [p + d.perp() * 0.3, d, d.perp()], len, true, &mut rows);
            }
            let near = |p: Vec2| p.cmpge(l.lo).all() && p.cmple(l.hi).all();
            for &(a, d, len, half) in &lanes {
                if len < 6.0 || !(near(a) || near(a + d * len) || near(a + d * len / 2.0)) {
                    continue;
                }
                for y in [d.perp(), -d.perp()] {
                    let front = a - y * (half + DEPTH as f32 + 0.15);
                    room.row(lot, [front, d, y], len, false, &mut rows);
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
                        room.row(lot, [p, d, y], to - from, false, &mut rows);
                    }
                }
            }
        }
        Self {
            lots,
            rows,
            bins,
            room,
        }
    }
}
