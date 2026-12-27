//! Stalls in parking lots: rows along the straight sides, beside mapped aisles,
//! and through the middle, each with room to drive out.  Paint, oil, and where
//! cars stand.  Also stalls along streets, at an angle to the curb.

pub(crate) mod angled;
pub(crate) mod plan;

use std::collections::HashMap;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::garages::{Row, garages};
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::world::{AreaKind, PropKind};
use rtd_render::{MaterialId, MeshData};
use rtd_world::surface::{Ground, SurfaceBuilder, Triangle};

use crate::buildings::pole;
use crate::chunks::Chunks;
use crate::drape::{Corner, Drape};
use crate::kit::{contains, edge_distance, ring};
use crate::markings::paved;
use crate::noise::{Dice, hash, unit, value};
use crate::paint::GroundMaterials;
use crate::stations::Service;
use crate::streets::Streets;
use crate::{TileInput, glyphs};
use plan::{Extent, Plan};

pub(crate) const PITCH: f64 = 2.7;
pub(crate) const DEPTH: f64 = 5.0;
const LINE: f64 = 0.1;
const LIFT: f32 = 0.006;
/// Meters between a bus and the middle line of a parked car, at least.
pub const ASIDE: f64 = 1.5;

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
    /// Whether drivers only pull in forward.
    pub forward: bool,
    /// A car stands here while [`Place::share`] is above this, which may
    /// exceed 1.
    pub rank: f32,
    pub seed: u32,
    /// The model of a garage's vehicle, which stands here as `heading` tells.
    pub van: Option<&'static str>,
}

fn stripes(plan: &Plan) -> Vec<Stripe> {
    let of = |(row, r): (usize, &plan::Row)| {
        let (lot, p, x, y) = (r.lot, r.p, r.x, r.y);
        (0..=r.count).map(move |i| Stripe {
            lot,
            row,
            p: (p + x * (i as f32 * PITCH as f32) + y * DEPTH as f32).as_dvec2(),
            d: -y.as_dvec2(),
        })
    };
    plan.rows.iter().enumerate().flat_map(of).collect()
}

/// Paint and oil on the pavement of the lots, and lines of stalls along streets.
pub fn build(
    chunks: &mut Chunks,
    input: &TileInput,
    streets: &Streets,
    drape: &Drape,
    m: &GroundMaterials,
) {
    let plan = Plan::new(input.tile, input.roads, streets, Extent::Lots);
    let (lots, stripes) = (&plan.lots, stripes(&plan));
    let o = input.tile.id.origin();
    let on_lot = |t: &Triangle| t.ground == Ground::Land(Some(AreaKind::Parking));
    let line = |mesh: &mut MeshData,
                on: fn(&Triangle) -> bool,
                material,
                a: DVec2,
                z: DVec2,
                alpha: [f32; 2]| {
        let n = (z - a).normalize_or(DVec2::X).perp() * (LINE / 2.0);
        let mut quad = [a - n, z - n, z + n, a + n].map(|p| p.as_vec2());
        glyphs::orient(&mut quad);
        let (from, d) = (a.as_vec2(), (z - a).as_vec2());
        let quad = quad.map(|p| {
            let t = ((p - from).dot(d) / d.length_squared()).clamp(0.0, 1.0);
            Corner::new(p, p, [1.0, 1.0, 1.0, alpha[0] + (alpha[1] - alpha[0]) * t])
        });
        drape.polygon(mesh, material, &quad, LIFT, on);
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
                line(mesh, on_lot, paint, end(0.0), end(1.0), [0.75 * fresh; 2]);
                return;
            }
            for (a, z) in [(0.0, 0.4), (0.4, 1.0)] {
                line(mesh, on_lot, paint, end(a), end(z), [wear(a), wear(z)]);
            }
            if twice {
                let old = s.d.perp() * 0.8;
                let faint = [0.18 * wear(0.0), 0.3 * wear(1.0)];
                line(mesh, on_lot, paint, end(0.1) + old, end(0.9) + old, faint);
            }
        });
        let next = stripes.get(i + 1).filter(|n| n.row == s.row);
        if let Some(n) = next {
            let middle = s.p.lerp(n.p, 0.5) + s.d * (DEPTH / 2.0);
            drips(chunks, drape, m, o, middle, s.d);
        }
    }
    let size = DVec2::splat(TILE_SIZE);
    for &e in &input.tile.roads {
        for [a, z] in angled::row(input.roads, e, streets).lines {
            let (a, z) = (a - o, z - o);
            let middle = a.midpoint(z);
            if middle.cmplt(DVec2::splat(-DEPTH)).any() || middle.cmpgt(size + DEPTH).any() {
                continue;
            }
            // A line across the tile's side belongs to both tiles.
            let block = middle.clamp(DVec2::ZERO, size - 0.01);
            chunks.near(block.as_vec2(), |mesh, _| {
                line(mesh, paved, m.white, a, z, [0.6, 0.85]);
            });
        }
    }
    let yards = garages().iter().filter(|g| !g.yard.is_empty());
    for [a, z] in yards.flat_map(|g| &g.rows).flat_map(Row::lines) {
        if TileId::containing(a) == input.tile.id {
            let (a, z) = (a - o, z - o);
            chunks.near(a.as_vec2(), |mesh, _| {
                line(mesh, on_lot, m.white, a, z, [0.8; 2])
            });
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
    const POINTS: usize = 6;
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
/// clear of buildings, trees, posts, and other stalls.  Stalls along streets come
/// from lanes with angled parking, and from `assets/grounds`.  `free` tells
/// whether every bus passes at least [`ASIDE`] meters from a point of the world.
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
    let plan = Plan::new(input.tile, input.roads, &streets, Extent::Lots);
    let (lots, stripes) = (&plan.lots, stripes(&plan));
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
    for (foot, half) in crate::props::billboards::feet(input.tile) {
        let at = foot.truncate() - o;
        taken.entry(cell(at)).or_default().push((at, half));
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
    let blocked = |taken: &HashMap<(i32, i32), Vec<(Vec2, f32)>>, p: Vec2| {
        let c = cell(p);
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
        if car
            .iter()
            .any(|p| blocked(&taken, *p) || !free((o + *p).as_dvec2()))
        {
            continue;
        }
        let ground = |p: Vec2| {
            let z = crate::buildings::terrain(input.tile, o + p);
            let hit = input.surface.at((o + p).as_dvec2(), z.into(), 1.0)?;
            matches!(hit.ground, Ground::Land(Some(k)) if k.lot()).then_some(hit)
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
            forward: false,
            rank: unit(x, y, 93) / (busy * corner),
            seed: crate::noise::hash(x, y, 94) as u32,
            van: None,
        });
    }
    let rows = input.tile.roads.iter();
    let rows = rows.flat_map(|&e| angled::row(input.roads, e, &streets).cars);
    let angled = rows
        .filter(|(p, _)| TileId::containing(*p) == input.tile.id)
        .map(|(p, facing)| (p.as_vec2(), facing.to_angle() as f32))
        .filter(|(p, heading)| {
            let d = Vec2::from_angle(*heading);
            SPACED.iter().all(|&s| !blocked(&taken, *p - o + d * s))
        });
    let known = crate::props::grounds::stalls(input.tile.id);
    out.extend(along_streets(input, known.chain(angled), &free));
    out.extend(vans(input));
    out
}

/// Stalls along streets, given the middle and the heading of each.
fn along_streets(
    input: &TileInput,
    places: impl Iterator<Item = (Vec2, f32)>,
    free: impl Fn(DVec2) -> bool,
) -> impl Iterator<Item = Stall> {
    // Below 1, since spaces at the doors of the shops fill first.
    const RANK: f32 = 0.6;
    places.filter_map(move |(at, heading)| {
        let near = crate::buildings::terrain(input.tile, at);
        let hit = input.surface.at(at.as_dvec2(), near.into(), 1.0)?;
        let d = Vec2::from_angle(heading);
        let clear = [-1.5, 0.0, 1.5]
            .iter()
            .all(|&s| free((at + d * s).as_dvec2()));
        let (x, y) = ((at.x * 4.0).round() as i64, (at.y * 4.0).round() as i64);
        clear.then(|| Stall {
            at: at.extend(hit.z as f32),
            up: hit.normal,
            heading,
            place: Place::Shop,
            forward: true,
            rank: unit(x, y, 93) * RANK,
            seed: hash(x, y, 94) as u32,
            van: None,
        })
    })
}

/// Vehicles in the yards of garages, at any hour.
fn vans(input: &TileInput) -> impl Iterator<Item = Stall> {
    let all = garages().iter().flat_map(|g| &g.vans);
    let here = all.filter(move |(_, v)| TileId::containing(v.middle) == input.tile.id);
    here.filter_map(move |(model, v)| {
        let at = v.middle.as_vec2();
        let near = crate::buildings::terrain(input.tile, at);
        let hit = input.surface.at(v.middle, near.into(), 1.0)?;
        Some(Stall {
            at: at.extend(hit.z as f32),
            up: hit.normal,
            heading: v.along.to_angle() as f32,
            place: Place::Work,
            forward: true,
            rank: -1.0,
            seed: hash(at.x.round() as i64, at.y.round() as i64, 94) as u32,
            van: Some(model),
        })
    })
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
