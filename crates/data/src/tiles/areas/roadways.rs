//! Pavement where buses leave the lanes of the map: loops and pockets, which
//! the survey files as parking lots, and wide turns.

use geo::{
    Area, BooleanOps, Buffer, Contains, Coord, Distance, Euclidean, LineString, MultiLineString,
    MultiPolygon, Orient, Point, orient::Direction, unary_union,
};
use glam::DVec2;
use rayon::prelude::*;
use rtd_core::network::Mode;
use rtd_core::world::{AreaKind, RoadClass};

use super::{Inputs, Paved, for_buses, kind};
use crate::geom::{self, SegIndex};
use crate::roads::RoadsExt as _;

/// Meters from a gate which belong to a station.
const STATION: f64 = 150.0;
/// Half of the width which a bus covers in a turn.
const SWEEP: f64 = 1.6;
/// Meters of a bus's path in a lot which make the lot a loop.
const USED: f64 = 12.0;
/// Meters of parking aisle which a loop may hold.
const AISLES: f64 = 10.0;
/// Meters from a bus's path, and from the middle of a parking aisle, to the
/// edge of a loop which shares a lot with parked cars.
const REACH: f64 = 16.0;
const STALLS: f64 = 8.5;
/// Largest share of such a loop's outline which may cross the lot.
const NECK: f64 = 0.15;
/// Meters from the lanes of a street or a busway to the end of a turn.
const TURN: f64 = 8.0;

type Shape = geo::Polygon<f64>;

fn polygon(outer: &[DVec2], holes: &[Vec<DVec2>]) -> Shape {
    let ring = |r: &[DVec2]| -> LineString {
        LineString::new(
            r.iter()
                .chain(r.first())
                .map(|p| Coord { x: p.x, y: p.y })
                .collect(),
        )
    };
    // The survey winds the other way, and unions drop what differs.
    Shape::new(ring(outer), holes.iter().map(|h| ring(h)).collect()).orient(Direction::Default)
}

fn rings(p: Shape) -> (Vec<DVec2>, Vec<Vec<DVec2>>) {
    let ring = |l: &LineString| -> Vec<DVec2> {
        let mut v: Vec<DVec2> = l.0.iter().map(|c| DVec2::new(c.x, c.y)).collect();
        v.pop();
        v
    };
    let holes = p.interiors().iter().map(ring).collect();
    (ring(p.exterior()), holes)
}

fn holds(shape: &Shape, p: DVec2) -> bool {
    shape.contains(&Coord { x: p.x, y: p.y })
}

/// Points about 1 m apart along the paths of buses near gates, one list for
/// each stretch.
fn stretches(input: &Inputs) -> Vec<Vec<DVec2>> {
    let net = &input.feed.network;
    let buses: Vec<_> = net
        .patterns
        .iter()
        .filter(|p| net.routes[p.route.ix()].mode == Mode::Bus)
        .collect();
    let mut gates: Vec<usize> = buses
        .iter()
        .flat_map(|p| p.stops.iter().map(|s| s.stop.ix()))
        .filter(|&i| net.stops[i].gate.is_some() || net.stops[i].parent.is_some())
        .collect();
    gates.sort();
    gates.dedup();
    let gates: Vec<[DVec2; 2]> = gates
        .iter()
        .map(|&i| {
            let p = net.stops[i].pos;
            let p = DVec2::new(p[0].into(), p[1].into());
            [p, p + DVec2::X * 0.01]
        })
        .collect();
    let gates = geom::index(gates.iter().map(|g| (0, &g[..])));
    let mut shapes: Vec<usize> = buses.iter().map(|p| p.shape.ix()).collect();
    shapes.sort();
    shapes.dedup();
    shapes
        .par_iter()
        .flat_map_iter(|&i| {
            let path = &net.shapes[i].path;
            let mut out = vec![Vec::new()];
            for w in path.windows(2) {
                let [a, b] = [w[0], w[1]].map(|q| DVec2::new(q[0].into(), q[1].into()));
                let n = a.distance(b).ceil().max(1.0) as usize;
                for k in 0..n {
                    let p = a.lerp(b, k as f64 / n as f64);
                    if super::super::within(&gates, p, STATION) {
                        out.last_mut().unwrap().push(p);
                    } else if !out.last().unwrap().is_empty() {
                        out.push(Vec::new());
                    }
                }
            }
            out.retain(|r| r.len() > 1);
            out
        })
        .collect()
}

/// Takes loops out of `lots`, and gives the outlines and islands of the
/// pavement.
pub(super) fn find(input: &Inputs, lots: &mut Vec<Paved>) -> Vec<(Vec<DVec2>, Vec<Vec<DVec2>>)> {
    let paths = stretches(input);
    let edges = &input.roads.edges;
    let lines = |keep: &dyn Fn(&rtd_core::world::RoadEdge) -> bool| -> SegIndex {
        geom::index(
            edges
                .iter()
                .enumerate()
                .filter(|(_, e)| keep(&e.attr))
                .map(|(i, e)| (i as u32, &e.pts[..])),
        )
    };
    let aisles = lines(&|e| e.class == RoadClass::ParkingAisle);
    let spans = lines(&|e| e.class.drivable() && (e.bridge || e.tunnel));
    let streets = lines(&|e| {
        !e.bridge
            && !e.tunnel
            && (e.class <= RoadClass::Residential || e.class == RoadClass::Busway)
    });
    let points: Vec<[DVec2; 2]> = paths
        .iter()
        .flat_map(|p| p.windows(2).map(|w| [w[0], w[1]]))
        .collect();
    let driven = geom::index(points.iter().map(|w| (0, &w[..])));
    // Meters of lines inside a lot.  Paths of several routes overlap, so count
    // half-meter cells.
    let inside = |index: &SegIndex, lot: &Paved, shape: &Shape| -> f64 {
        let mut cells = std::collections::HashSet::new();
        let around = rstar::AABB::from_corners(lot.bounds.0.to_array(), lot.bounds.1.to_array());
        for s in index.locate(around) {
            let n = (s.a.distance(s.b) * 2.0).ceil().max(1.0);
            for k in 0..n as usize {
                let p = s.a.lerp(s.b, k as f64 / n);
                if holds(shape, p) {
                    cells.insert((p / 1.0).floor().as_ivec2().to_array());
                }
            }
        }
        cells.len() as f64
    };
    // Everything within some meters of the lines around a lot.
    let around = |index: &SegIndex, lot: &Paved, d: f64| -> MultiPolygon {
        let (lo, hi) = (lot.bounds.0 - d, lot.bounds.1 + d);
        let near = index.locate(rstar::AABB::from_corners(lo.to_array(), hi.to_array()));
        let line =
            |s: &geom::Seg| LineString::new([s.a, s.b].map(|p| Coord { x: p.x, y: p.y }).into());
        MultiLineString::new(near.map(line).collect()).buffer(d)
    };
    let loops: Vec<Option<MultiPolygon>> = lots
        .par_iter()
        .map(|lot| {
            if lot.kind != AreaKind::Parking {
                return None;
            }
            let shape = polygon(&lot.outer, &lot.holes);
            if inside(&driven, lot, &shape) <= USED {
                return None;
            }
            if inside(&aisles, lot, &shape) < AISLES {
                return Some(MultiPolygon::new(vec![shape]));
            }
            let part = shape
                .intersection(&around(&driven, lot, REACH))
                .difference(&around(&aisles, lot, STALLS));
            let apart = part.into_iter().filter(|p| {
                let edge = std::iter::once(p.exterior()).chain(p.interiors());
                let edge: Vec<Point> = edge
                    .flat_map(|l| l.lines())
                    .flat_map(|l| {
                        let n = (l.delta().x.hypot(l.delta().y) * 2.0).ceil() as usize;
                        (0..n).map(move |k| (l.start + l.delta() * (k as f64 / n as f64)).into())
                    })
                    .collect();
                let rims = || std::iter::once(shape.exterior()).chain(shape.interiors());
                let cut = |p: &&Point| rims().all(|r| Euclidean.distance(*p, r) > 0.3);
                p.unsigned_area() > 200.0
                    && (edge.iter().filter(cut).count() as f64) < NECK * edge.len() as f64
            });
            Some(MultiPolygon::new(apart.collect())).filter(|m| !m.0.is_empty())
        })
        .collect();
    let mut islands = Vec::new();
    let mut rest = Vec::new();
    let mut used = Vec::new();
    for (lot, part) in std::mem::take(lots).into_iter().zip(loops) {
        let Some(part) = part else {
            rest.push(lot);
            continue;
        };
        islands.extend(lot.holes.iter().map(|h| polygon(h, &[])));
        let left = polygon(&lot.outer, &lot.holes).difference(&part);
        for p in left.into_iter().filter(|p| p.unsigned_area() > 6.0) {
            let (outer, holes) = rings(p);
            rest.push(Paved::new(outer, holes, lot.kind));
        }
        used.extend(part);
    }
    *lots = rest;
    let loops = used;

    let turns: Vec<Shape> = paths
        .par_iter()
        .flat_map_iter(|path| {
            let wanted = |p: DVec2| {
                let near = streets.locate(geom::around(p, 30.0)).any(|s| {
                    let half = edges[s.id as usize].attr.width() as f64 / 2.0;
                    geom::seg_dist(p, s.a, s.b).0 - half < TURN
                });
                near && !super::super::within(&spans, p, 4.0)
            };
            let mut runs = vec![Vec::new()];
            for &p in path {
                if wanted(p) {
                    runs.last_mut().unwrap().push(p);
                } else if !runs.last().unwrap().is_empty() {
                    runs.push(Vec::new());
                }
            }
            runs.retain(|r| r.len() > 2);
            let strip = |w: &[DVec2]| {
                let n = |i: usize| {
                    let d = w[(i + 1).min(w.len() - 1)] - w[i.saturating_sub(1)];
                    geom::left(d.normalize_or(DVec2::X)) * SWEEP
                };
                let right = (0..w.len()).map(|i| w[i] - n(i));
                let left = (0..w.len()).rev().map(|i| w[i] + n(i));
                polygon(&right.chain(left).collect::<Vec<_>>(), &[])
            };
            // Short pieces, so that no outline crosses itself.
            let short = |r: &Vec<DVec2>| -> Vec<Shape> {
                let ends = (0..r.len() - 1).step_by(4);
                ends.map(|i| strip(&r[i..(i + 6).min(r.len())])).collect()
            };
            runs.iter().flat_map(short).collect::<Vec<_>>()
        })
        .collect();

    let platforms: Vec<Shape> = input
        .osm
        .ways
        .iter()
        .filter(|w| w.closed() && kind(&w.tags) == Some(AreaKind::Platform) && for_buses(&w.tags))
        .map(|w| {
            let mut p = input.osm.points(w);
            p.pop();
            polygon(&p, &[])
        })
        .collect();
    let loops = unary_union(&loops);
    let platforms = unary_union(&platforms);
    let turns = unary_union(&turns)
        .difference(&loops)
        .difference(&unary_union(&islands))
        .difference(&platforms);
    let loops = loops.difference(&platforms);
    tracing::info!(
        "{} pieces of bus loops, and {} of turns",
        loops.0.len(),
        turns.0.len()
    );
    let parts = |m: MultiPolygon| m.into_iter().map(rings);
    parts(loops)
        .chain(parts(turns))
        .filter(|(outer, _)| outer.len() > 2 && geom::signed_area(outer).abs() > 1.0)
        .collect()
}
