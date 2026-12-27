//! Spaces for cars along the curbs, and who stands in them.  Parked cars far
//! away are only scenery, which finds the same cars here as [`Traffic`] puts
//! near the player.

use std::sync::{Arc, LazyLock};

use glam::{DVec2, DVec3, IVec2};
use rand::RngExt;
use rand_pcg::Pcg32;
use rtd_core::network::{Mode, Network, ShapeIx};
use rtd_core::world::{EdgeIx, RoadClass, RoadEdge, RoadGraph};
use rtd_core::{assets, geo};
use rtd_world::surface::ribbon::street;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::Deserialize;

use crate::geom::{Line, xy};
use crate::streets::{Road, Street, Streets};
use crate::traffic::{Traffic, hash};
use crate::vehicle::{Kind, VehicleId};

/// Room for each parked car, in meters.
const STALL: f64 = 6.7;
/// Seconds after which another car stands in a space.
const STAY: f64 = 4000.0;
/// Meters around a stop where nobody parks.
pub(crate) const STOP: f64 = 32.0;
/// Half the width of a car, and room to pass.
const CAR: f64 = 1.2;

/// Meters along the curb to the front of the car in a space.
pub(crate) fn stall(k: usize) -> f64 {
    7.0 + (k as f64 + 0.9) * STALL
}

/// A shape, and where the shape crosses a cell, in meters.
type Ride = (ShapeIx, f32, f32);

/// Part of a bus's way: a point, the way to the next point, and the widest
/// which the bus gets there on each side.
pub(crate) type Way = (DVec2, DVec2, f64);

/// Meters between a point and a stretch of a bus's way.
pub(crate) fn apart(p: DVec2, &(q, d, _): &Way) -> f64 {
    let f = ((p - q).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
    (q + d * f).distance(p)
}

pub(crate) const CELL: f64 = 200.0;

pub(crate) fn cell(p: DVec2) -> (i32, i32) {
    let c = (p / CELL).floor();
    (c.x as i32, c.y as i32)
}

/// Cells which a line crosses.
pub(crate) fn touched(line: &[DVec2]) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for w in line.windows(2) {
        let n = (w[0].distance(w[1]) / 90.0).ceil().max(1.0) as usize;
        for k in 0..=n {
            let c = cell(w[0].lerp(w[1], k as f64 / n as f64));
            if !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out
}

/// Parts of shapes in each cell, in meters along the shape.
pub(crate) struct Rides {
    buses: FxHashMap<(i32, i32), Vec<Ride>>,
    /// Light rail, which runs along and across streets.
    trains: FxHashMap<(i32, i32), Vec<Ride>>,
}

impl Rides {
    pub fn new(graph: &RoadGraph, net: &Network) -> Self {
        let mut rides: FxHashMap<(i32, i32), Vec<Ride>> = FxHashMap::default();
        let mut trains: FxHashMap<(i32, i32), Vec<Ride>> = FxHashMap::default();
        let mut seen = FxHashSet::default();
        for p in &net.patterns {
            let mode = net.routes[p.route.ix()].mode;
            if mode == Mode::CommuterRail || !seen.insert(p.shape) {
                continue;
            }
            let shape = &net.shapes[p.shape.ix()];
            if mode == Mode::LightRail {
                for (w, d) in shape.path.windows(2).zip(shape.dist.windows(2)) {
                    for c in touched(&[xy(w[0]), xy(w[1])]) {
                        trains.entry(c).or_default().push((p.shape, d[0], d[1]));
                    }
                }
                continue;
            }
            for l in &shape.legs {
                let points = match l.edge {
                    Some(e) => &graph.edges[e as usize].points[..],
                    None => {
                        let from = shape.dist.partition_point(|d| *d < l.start);
                        let to = shape.dist.partition_point(|d| *d < l.end);
                        &shape.path[from.saturating_sub(1)..(to + 1).min(shape.path.len())]
                    }
                };
                let line: Vec<DVec2> = points.iter().map(|p| xy(*p)).collect();
                for c in touched(&line) {
                    rides.entry(c).or_default().push((p.shape, l.start, l.end));
                }
            }
        }
        Self {
            buses: rides,
            trains,
        }
    }

    /// Bus shapes which cross the cells of a box.
    pub fn shapes(&self, low: DVec2, high: DVec2) -> Vec<ShapeIx> {
        let (low, high) = (cell(low), cell(high));
        let mut shapes: Vec<ShapeIx> = (low.1..=high.1)
            .flat_map(|y| (low.0..=high.0).map(move |x| (x, y)))
            .filter_map(|c| self.buses.get(&c))
            .flatten()
            .map(|r| r.0)
            .collect();
        shapes.sort_unstable_by_key(|s| s.0);
        shapes.dedup();
        shapes
    }

    /// Where RTD buses go in a box.  The rear cuts in on a bend; past the
    /// bend, a bus straightens over about `settle` meters.
    pub fn ways(&self, net: &Network, low: DVec2, high: DVec2, settle: f64) -> Vec<Way> {
        // The finished path rounds slight corners by up to 0.2 m.
        const HALF: f64 = 1.65;
        let (a, b) = (cell(low), cell(high));
        let mut parts: Vec<Ride> = (a.1..=b.1)
            .flat_map(|y| (a.0..=b.0).map(move |x| (x, y)))
            .filter_map(|c| self.buses.get(&c))
            .flatten()
            .copied()
            .collect();
        parts.sort_by_key(|a| (a.0.0, a.1.to_bits()));
        parts.dedup();
        let mut ways = Vec::new();
        for (shape, start, end) in parts {
            let s = &net.shapes[shape.ix()];
            let from = s.dist.partition_point(|d| *d < start - 15.0);
            let to = s.dist.partition_point(|d| *d < end + 15.0);
            let range = from.saturating_sub(1)..(to + 1).min(s.path.len());
            let path: Vec<DVec2> = s.path[range].iter().map(|p| xy(*p)).collect();
            let mut left = 0.0_f64;
            for (i, w) in path.windows(2).enumerate() {
                let (a, b) = (i.saturating_sub(3), (i + 4).min(path.len() - 1));
                let along: f64 = path[a..=b].windows(2).map(|w| w[0].distance(w[1])).sum();
                let turn = (path[a + 1] - path[a]).angle_to(path[b] - path[b - 1]);
                let bend = turn.abs() / along.max(5.0);
                let cut = (22.0 * bend).min(2.0).max(left);
                left = cut * (-w[0].distance(w[1]) / settle).exp();
                let (least, most) = (w[0].min(w[1]), w[0].max(w[1]));
                if !(most.cmpge(low).all() && least.cmple(high).all()) {
                    continue;
                }
                ways.push((w[0], w[1] - w[0], HALF + cut));
            }
        }
        ways
    }

    /// Tracks of light rail in a box.
    fn tracks(&self, net: &Network, low: DVec2, high: DVec2) -> Vec<Way> {
        const HALF: f64 = 1.65;
        let (a, b) = (cell(low), cell(high));
        let mut parts: Vec<&Ride> = (a.1..=b.1)
            .flat_map(|y| (a.0..=b.0).map(move |x| (x, y)))
            .filter_map(|c| self.trains.get(&c))
            .flatten()
            .collect();
        parts.sort_by_key(|r| (r.0.0, r.1.to_bits()));
        parts.dedup();
        let way = |r: &Ride| {
            let s = &net.shapes[r.0.ix()];
            let i = s.dist.partition_point(|d| *d < r.2).max(1);
            let (p, q) = (xy(s.path[i - 1]), xy(s.path[i]));
            let meets = p.max(q).cmpge(low).all() && p.min(q).cmple(high).all();
            meets.then_some((p, q - p, HALF))
        };
        parts.into_iter().filter_map(way).collect()
    }

    /// Whether a car with the front at `p` would stand in the way of trains.
    pub fn on_tracks(&self, net: &Network, p: DVec2, facing: DVec2) -> bool {
        let tracks = self.tracks(net, p - 15.0, p + 15.0);
        let near = |p: DVec2| tracks.iter().any(|w| apart(p, w) < w.2 + CAR);
        (0..3).any(|n| near(p - facing * (2.4 * n as f64)))
    }

    /// Where cars may park along a curb.  The way of a bus may touch the curb,
    /// e.g., after a ramp or before a turn, and tracks may cross the street.
    pub fn stalls(&self, net: &Network, curb: &Line) -> Vec<bool> {
        let (low, high) = curb.p.iter().fold((DVec2::MAX, DVec2::MIN), |b, p| {
            (b.0.min(p.truncate() - 15.0), b.1.max(p.truncate() + 15.0))
        });
        let mut ways = self.ways(net, low, high, 12.0);
        ways.extend(self.tracks(net, low, high));
        let near = |p: DVec2| ways.iter().any(|w| apart(p, w) < w.2 + CAR);
        let count = ((curb.len() - 14.0) / STALL).max(0.0) as usize;
        (0..count)
            .map(|k| {
                // On a bend, the ends of a car stand off the curb's line.
                let (p, t) = curb.at(stall(k));
                (0..3).all(|n| !near(p.truncate() - t * (2.4 * n as f64)))
            })
            .collect()
    }
}

/// Part of a main road where people park.
#[derive(Deserialize)]
struct Used {
    street: String,
    /// Latitude and longitude.
    from: [f64; 2],
    to: [f64; 2],
}

#[derive(Deserialize)]
struct UsedFile {
    used: Vec<Used>,
}

/// Whether anyone parks along a road.  Pavement beside the lanes of a main road
/// is mostly a shoulder, even where the map guesses a parking lane.
pub(crate) fn used(g: &RoadGraph, e: &RoadEdge) -> bool {
    /// Meters per second.
    const FAST: f32 = 17.0;
    const FAST_PRIMARY: f32 = 15.0;
    static USED: LazyLock<Vec<Used>> = LazyLock::new(|| {
        let file = assets::load("traffic/parking.toml");
        file.map(|f: UsedFile| f.used).unwrap_or_else(|e| {
            tracing::warn!("no list of parking on main roads: {e:#}");
            vec![]
        })
    });
    let signed = |r: &str| {
        let r = r.trim_start();
        ["CO ", "US ", "I "].iter().any(|s| r.starts_with(s))
    };
    let highway = (e.ref_).is_some_and(|r| g.names[r as usize].split(';').any(signed));
    let fast = match e.class {
        RoadClass::Primary => FAST_PRIMARY,
        _ => FAST,
    };
    if !highway && e.speed_limit < fast {
        return true;
    }
    let Some(name) = e.name.map(|n| &g.names[n as usize]) else {
        return false;
    };
    let n = e.points.len();
    let middle = (xy(e.points[(n - 1) / 2]) + xy(e.points[n / 2])) / 2.0;
    USED.iter().filter(|u| u.street == *name).any(|u| {
        let [a, b] = [u.from, u.to].map(|p| geo::project(p[0], p[1]));
        apart(middle, &(a, b - a, 0.0)) < 40.0
    })
}

/// The curb of a street where cars may park, at any hour.
pub(crate) fn curb(s: &Street) -> Option<&Line> {
    let parks = s.class > RoadClass::Trunk && s.class != RoadClass::Busway && !s.link;
    s.parking.as_ref().filter(|_| parks)
}

/// Whether cars mostly belong to people who live there.
pub(crate) fn home(s: &Street) -> bool {
    let (p, _) = s.lanes[0].line.at(s.lanes[0].line.len() / 2.0);
    s.class >= RoadClass::Residential && !crate::signals::downtown(p.truncate())
}

/// A space along a curb.
#[derive(Clone, Copy, Debug)]
pub struct Space {
    /// Middle of the front of a car, and the way which the car faces.
    pub front: DVec3,
    pub facing: DVec2,
    road: Road,
    k: usize,
    home: bool,
}

/// Who stands in a space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Occupant {
    pub kind: Kind,
    pub look: u32,
    /// Meters to the left of the middle of the space.
    pub aside: f64,
    /// Radians to the left of the curb's direction.
    pub turn: f64,
    /// Seconds of the service day.
    pub(crate) until: f64,
}

/// Finds the spaces along streets.
pub struct Curbs {
    graph: Arc<RoadGraph>,
    rides: Rides,
    stops: FxHashMap<(i32, i32), Vec<DVec2>>,
}

impl Curbs {
    pub fn new(graph: Arc<RoadGraph>, net: &Network) -> Self {
        let mut stops: FxHashMap<(i32, i32), Vec<DVec2>> = FxHashMap::default();
        for s in &net.stops {
            let p = xy(s.pos);
            stops.entry(cell(p)).or_default().push(p);
        }
        Self {
            rides: Rides::new(&graph, net),
            graph,
            stops,
        }
    }

    /// Tells of a point in a box whether every bus on a route passes at least
    /// `reach` meters away.
    pub fn off_routes(
        &self,
        net: &Network,
        low: DVec2,
        high: DVec2,
        reach: f64,
    ) -> impl Fn(DVec2) -> bool + use<> {
        let cell = |p: DVec2| (p / 16.0).floor().as_ivec2();
        let mut near: FxHashMap<IVec2, Vec<Way>> = FxHashMap::default();
        for w in self.rides.ways(net, low - 15.0, high + 15.0, 12.0) {
            let (a, b, room) = (w.0, w.0 + w.1, w.2 + reach);
            let (from, to) = (cell(a.min(b) - room), cell(a.max(b) + room));
            for y in from.y..=to.y {
                for x in from.x..=to.x {
                    near.entry(IVec2::new(x, y)).or_default().push(w);
                }
            }
        }
        move |p| {
            let mut ways = near.get(&cell(p)).into_iter().flatten();
            ways.all(|w| apart(p, w) >= w.2 + reach)
        }
    }

    /// Every space in a box, given the roads which run there.
    pub fn spaces(&self, net: &Network, edges: &[EdgeIx], low: DVec2, high: DVec2) -> Vec<Space> {
        let mut streets = Streets::new(self.graph.clone());
        let (a, b) = (cell(low - STOP), cell(high + STOP));
        let stops: Vec<DVec2> = (a.1..=b.1)
            .flat_map(|y| (a.0..=b.0).map(move |x| (x, y)))
            .filter_map(|c| self.stops.get(&c))
            .flatten()
            .copied()
            .collect();
        let within = |p: DVec2| p.cmpge(low).all() && p.cmplt(high).all();
        let mut out = Vec::new();
        let both = |e: &EdgeIx| [true, false].map(|forward| Road::new(*e, forward));
        for road in edges.iter().flat_map(both) {
            if !street(self.graph.edges[road.edge().ix()].class) {
                continue;
            }
            let Some(s) = streets.street(road) else {
                continue;
            };
            let Some(curb) = curb(&s).filter(|_| s.parks) else {
                continue;
            };
            let home = home(&s);
            for (k, free) in self.rides.stalls(net, curb).into_iter().enumerate() {
                let (front, facing) = curb.at(stall(k));
                let p = front.truncate();
                if free && within(p) && stops.iter().all(|q| q.distance(p) >= STOP) {
                    out.push(Space {
                        front,
                        facing,
                        road,
                        k,
                        home,
                    });
                }
            }
        }
        out
    }
}

impl Traffic {
    pub(crate) fn slot(&self, road: Road, k: usize) -> u64 {
        hash((self.config.seed, road, k))
    }

    /// The car in a space at this hour, wherever the player is.
    pub fn occupant(&self, s: &Space) -> Option<Occupant> {
        self.parks(self.slot(s.road, s.k), s.home)
    }

    /// The vehicle which stands for the car in a space, near the player.
    pub fn holder(&self, s: &Space) -> Option<VehicleId> {
        self.flow.parked.get(&self.slot(s.road, s.k)).copied()
    }

    pub(crate) fn parks(&self, slot: u64, home: bool) -> Option<Occupant> {
        let hour = (self.time / 3600.0).rem_euclid(24.0);
        let work = self.weekday() && (7.0..17.0).contains(&hour);
        let full = match (home, work) {
            (true, true) => 0.32,
            (true, false) => 0.5,
            (false, true) => 0.78,
            (false, false) if (17.0..22.5).contains(&hour) => 0.7,
            _ => 0.35,
        };
        let roll = (slot >> 40) as f64 / (1u64 << 24) as f64;
        let turn = ((self.time / STAY) + roll).floor();
        let mut rng: Pcg32 = self.rng((slot, turn as i64));
        if !rng.random_bool(full) {
            return None;
        }
        let kind = match rng.random::<f64>() {
            r if r < 0.36 => Kind::Sedan,
            r if r < 0.5 => Kind::Hatchback,
            r if r < 0.82 => Kind::Suv,
            r if r < 0.95 => Kind::Pickup,
            _ => Kind::Minivan,
        };
        Some(Occupant {
            kind,
            look: rng.random(),
            aside: (rng.random::<f64>() - 0.4) * 0.3,
            turn: (rng.random::<f64>() - 0.5) * 0.02,
            until: (turn + 1.0 - roll) * STAY,
        })
    }
}
