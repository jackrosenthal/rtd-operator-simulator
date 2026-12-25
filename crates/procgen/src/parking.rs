//! Stalls in parking lots, beside the aisles, or along the edges of lots too
//! small for an aisle: the lines between them, and where cars stand.

use std::collections::HashMap;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::world::{AreaKind, PropKind, RoadClass};
use rtd_world::surface::ribbon::xy;
use rtd_world::surface::{Ground, SurfaceBuilder};

use crate::buildings::pole;
use crate::chunks::Chunks;
use crate::drape::{Corner, Drape};
use crate::kit::{contains, edge_distance, ring};
use crate::noise::{unit, value};
use crate::paint::GroundMaterials;
use crate::stations::Service;
use crate::streets::Streets;
use crate::{TileInput, glyphs};

const PITCH: f64 = 2.7;
const DEPTH: f64 = 5.2;
const LINE: f64 = 0.1;
const LIFT: f32 = 0.006;
/// Meters between a bus and the middle line of a parked car, at least.
pub const ASIDE: f64 = 1.5;

struct Lot {
    outer: Vec<Vec2>,
    lo: Vec2,
    hi: Vec2,
    aisles: bool,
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

fn layout(input: &TileInput, b: &SurfaceBuilder) -> (Vec<Lot>, Vec<Stripe>) {
    let origin = input.tile.id.origin();
    let o = origin.as_vec2();
    let mut lots: Vec<Lot> = input
        .tile
        .areas
        .iter()
        .filter(|a| a.kind == AreaKind::Parking)
        .map(|a| {
            let outer: Vec<Vec2> = ring(&a.shape.outer).iter().map(|p| *p - o).collect();
            Lot {
                lo: outer.iter().copied().fold(Vec2::MAX, Vec2::min),
                hi: outer.iter().copied().fold(Vec2::MIN, Vec2::max),
                outer,
                aisles: false,
            }
        })
        .collect();
    let mut out = Vec::new();
    if lots.is_empty() {
        return (lots, out);
    }
    let lot_at = |lots: &[Lot], p: Vec2| {
        lots.iter()
            .position(|l| p.cmpge(l.lo).all() && p.cmple(l.hi).all() && contains(&l.outer, p))
    };
    let mut stripe = |lots: &[Lot], lot: usize, row: usize, p: DVec2, d: DVec2| {
        let own = |p: DVec2| contains(&lots[lot].outer, p.as_vec2());
        if own(p + d * 0.3) && own(p + d * DEPTH) && own(p + d * DEPTH / 2.0) {
            out.push(Stripe { lot, row, p, d });
        }
    };
    let mut row = 0;
    for e in b.edges_within(origin, origin + rtd_core::geo::TILE_SIZE) {
        let e = &b.roads.edges[e.ix()];
        if e.class != RoadClass::ParkingAisle || e.bridge || e.tunnel {
            continue;
        }
        let half = f64::from(e.width()) / 2.0;
        row += 2;
        // Turns at the ends stay clear.
        let mut next = 6.0;
        let total: f64 = e
            .points
            .windows(2)
            .map(|w| xy(w[0]).distance(xy(w[1])))
            .sum();
        let mut walked = 0.0;
        for w in e.points.windows(2) {
            let (a, z) = (xy(w[0]) - origin, xy(w[1]) - origin);
            let (len, d) = (a.distance(z), (z - a).normalize_or(DVec2::X));
            while next < (walked + len).min(total - 6.0) {
                let p = a + d * (next - walked);
                if let Some(i) = lot_at(&lots, p.as_vec2()) {
                    lots[i].aisles = true;
                    for (k, side) in [d.perp(), -d.perp()].into_iter().enumerate() {
                        stripe(&lots, i, row + k, p + side * half, side);
                    }
                }
                next += PITCH;
            }
            walked += len;
        }
    }
    row += 2;
    for (lot, l) in lots.iter().enumerate().filter(|(_, l)| !l.aisles) {
        let n = l.outer.len();
        // Room for the stalls and the cars that back out.
        if (l.hi - l.lo).min_element() < 11.0 {
            continue;
        }
        for i in 0..n {
            let (a, z) = (l.outer[i].as_dvec2(), l.outer[(i + 1) % n].as_dvec2());
            let (len, d) = (a.distance(z), (z - a).normalize_or(DVec2::X));
            let count = ((len - 2.0) / PITCH).floor();
            // The lot lies to the left of its counterclockwise outline.
            let inward = d.perp();
            let across = (a.lerp(z, 0.5) + inward * (DEPTH + 5.0)).as_vec2();
            if count < 3.0 || !contains(&l.outer, across) || edge_distance(&l.outer, across) < 3.0 {
                continue;
            }
            let from = (len - count * PITCH) / 2.0;
            row += 1;
            for k in 0..=count as usize {
                stripe(&lots, lot, row, a + d * (from + k as f64 * PITCH), inward);
            }
        }
    }
    (lots, out)
}

pub fn build(
    chunks: &mut Chunks,
    input: &TileInput,
    b: &SurfaceBuilder,
    drape: &Drape,
    m: &GroundMaterials,
) {
    for Stripe { p, d, .. } in layout(input, b).1 {
        let q = p + d * DEPTH;
        let n = d.perp() * (LINE / 2.0);
        let mut line = [p - n, q - n, q + n, p + n].map(|p| p.as_vec2());
        glyphs::orient(&mut line);
        let line = line.map(|p| Corner::new(p, p, [1.0, 1.0, 1.0, 0.85]));
        chunks.near(p.as_vec2(), |mesh, _| {
            drape.polygon(mesh, m.white, &line, LIFT, |t| {
                t.ground == Ground::Land(Some(AreaKind::Parking))
            });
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
    let (lots, mut stripes) = layout(input, b);
    stripes.sort_by_key(|s| s.row);
    let origin = input.tile.id.origin();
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
    let streets = Streets::around(b, origin);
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
