//! General traffic: how much, what kinds, and where vehicles come and go.

use std::sync::Arc;

use anyhow::Result;
use glam::{DVec2, DVec3};
use rand::{Rng, RngExt};
use rand_pcg::Pcg32;
use rtd_core::assets;
use rtd_core::geo;
use rtd_core::network::Network;
use rtd_core::world::{EdgeIx, LaneKind, RoadClass, RoadEdge, RoadGraph};
use rtd_world::surface::ribbon::street;
use rtd_world::{ObstacleKind, Turn, World};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::Deserialize;

use crate::course::{Course, Place, leads_on};
use crate::curbs::{CELL, Rides, STOP, Way, apart, cell, curbs, stall, touched};
use crate::drive::Temper;
use crate::fleet::chain;
use crate::geom::{Line, Rect, xy};
use crate::incidents::Call;
use crate::space::{Body, Owner};
use crate::streets::{Hub, Link, Next, Road, Street, class, travel};
use crate::traffic::{Cause, Driver, Role, Traffic, hash};
use crate::vehicle::*;

/// `assets/traffic/volumes.toml`.
#[derive(Deserialize)]
struct VolumeFile {
    segments: Vec<Row>,
}

/// Name, vehicles per day, shares, and points; see the file's header.
type Row = (String, f64, f64, f64, f64, f64, Vec<[f64; 2]>);

struct Segment {
    line: Vec<DVec2>,
    /// Vehicles per average day in both directions.
    daily: f64,
    /// Share of trucks, and of semis.
    trucks: f64,
    semis: f64,
    /// Share of the busier direction.
    split: f64,
}

/// Traffic on one road.
#[derive(Clone, Copy, Debug)]
struct Load {
    /// Vehicles per average day in this direction.
    daily: f64,
    trucks: f64,
    semis: f64,
    split: f64,
}

/// Part of a road near the player.
struct Stretch {
    street: Arc<Street>,
    part: u16,
    /// Meters from the player.
    gap: f64,
    /// Vehicles at the hour's density.
    wanted: f64,
}

/// Streets divide into parts of about this many meters.
const PART: f64 = 90.0;

fn parts(length: f64) -> f64 {
    (length / PART).ceil().max(1.0)
}

pub struct Flow {
    segments: Vec<Segment>,
    by_cell: FxHashMap<(i32, i32), Vec<u32>>,
    /// Streets by cell.
    edges: FxHashMap<(i32, i32), Vec<EdgeIx>>,
    loads: FxHashMap<Road, Load>,
    region: Vec<Stretch>,
    inside: FxHashSet<(Road, u16)>,
    /// How far the region reaches, from 0 to 1.
    reach: f64,
    pub(crate) surveyed: Option<(DVec2, f64)>,
    /// Who stands in each space.
    pub(crate) parked: FxHashMap<u64, VehicleId>,
    rides: Rides,
    /// Curb spaces by road, and whether scheduled buses leave room there.
    stalls: FxHashMap<(Road, usize), Arc<[Option<f64>]>>,
    /// Meters before the stop line where drivers stop, by road and lane.
    setbacks: FxHashMap<(Road, u8), f64>,
    /// How much of each road slow traffic fills, from 0 to 1.
    pub(crate) crowds: FxHashMap<Road, f64>,
    /// Roads closed with each direction of the reversible express lanes, first
    /// toward Denver, and then away.
    tides: [FxHashSet<Road>; 2],
    /// Roads closed at this hour.
    pub(crate) shut: FxHashSet<Road>,
}

const PARKED: usize = 130;

/// Meters within which every street has traffic, at a span of 1.
const CORE: f64 = 330.0;

/// Percent of a day's traffic in each hour, typical of urban streets.
const WEEKDAY: [f64; 24] = [
    0.7, 0.5, 0.4, 0.5, 0.9, 2.3, 5.2, 7.2, 6.9, 5.4, 5.1, 5.4, 5.8, 5.9, 6.4, 7.3, 8.0, 8.2, 6.3,
    4.5, 3.5, 2.9, 2.0, 1.2,
];
const WEEKEND: [f64; 24] = [
    1.5, 1.0, 0.7, 0.5, 0.5, 0.9, 1.8, 2.9, 4.2, 5.6, 6.6, 7.3, 7.6, 7.6, 7.5, 7.4, 7.2, 6.8, 5.9,
    4.9, 4.1, 3.3, 2.5, 1.7,
];

fn share(time: f64, weekday: bool) -> f64 {
    let h = (time / 3600.0 - 0.5).rem_euclid(24.0);
    let table = if weekday { &WEEKDAY } else { &WEEKEND };
    let (i, f) = (h as usize % 24, h.fract());
    (table[i] + (table[(i + 1) % 24] - table[i]) * f) / 100.0
}

/// Vehicles per day in both directions where no count exists.  Assumed.
fn usual(e: &rtd_core::world::RoadEdge, central: bool) -> f64 {
    let base = match e.class {
        RoadClass::Motorway if e.link => 9000.0,
        RoadClass::Motorway => 110_000.0,
        RoadClass::Trunk if e.link => 7000.0,
        RoadClass::Trunk => 42_000.0,
        _ if e.link => 5000.0,
        RoadClass::Primary => 26_000.0,
        RoadClass::Secondary => 14_000.0,
        RoadClass::Tertiary => 5500.0,
        RoadClass::Residential => 700.0,
        RoadClass::Busway | RoadClass::Pedestrian => 0.0,
        _ => 900.0,
    };
    // Downtown spreads its traffic over a tight grid.
    match e.class {
        RoadClass::Residential | RoadClass::Tertiary if central => base * 1.6,
        RoadClass::Primary | RoadClass::Secondary if central => base * 0.75,
        _ => base,
    }
}

/// Fraction of the free speed at a flow per lane, and vehicles per meter of
/// lane.
fn congestion(flow: f64, free: f64, freeway: bool) -> (f64, f64) {
    let capacity = if freeway { 1950.0 } else { 720.0 };
    let r = flow / capacity;
    let floor = if freeway { 0.3 } else { 0.55 };
    let pace = (1.0 - ((r - 0.6) / 0.6).clamp(0.0, 1.0) * (1.0 - floor)).max(floor);
    // Queues at signals hold more vehicles than moving traffic does.
    let queue = if freeway { 1.0 } else { 1.5 };
    let density = flow.min(capacity * 1.1) / 3600.0 / (free * pace).max(2.0) * queue;
    (pace, density.min(0.1))
}

impl Flow {
    pub fn new(graph: &RoadGraph, net: &Network) -> Self {
        let segments = segments().unwrap_or_else(|e| {
            tracing::warn!("no traffic counts: {e:#}");
            vec![]
        });
        let mut by_cell: FxHashMap<(i32, i32), Vec<u32>> = FxHashMap::default();
        for (i, s) in segments.iter().enumerate() {
            for c in touched(&s.line) {
                by_cell.entry(c).or_default().push(i as u32);
            }
        }
        let mut edges: FxHashMap<(i32, i32), Vec<EdgeIx>> = FxHashMap::default();
        for (i, e) in graph.edges.iter().enumerate() {
            if !street(e.class) || matches!(class(e), RoadClass::Busway | RoadClass::Pedestrian) {
                continue;
            }
            let line: Vec<DVec2> = e.points.iter().map(|p| xy(*p)).collect();
            for c in touched(&line) {
                edges.entry(c).or_default().push(EdgeIx(i as u32));
            }
        }
        Self {
            segments,
            by_cell,
            edges,
            loads: FxHashMap::default(),
            region: vec![],
            inside: FxHashSet::default(),
            reach: 0.0,
            surveyed: None,
            parked: FxHashMap::default(),
            rides: Rides::new(graph, net),
            stalls: FxHashMap::default(),
            setbacks: FxHashMap::default(),
            crowds: FxHashMap::default(),
            tides: [false, true].map(|forward| tide(graph, forward)),
            shut: FxHashSet::default(),
        }
    }

    pub fn clear(&mut self) {
        self.region.clear();
        self.inside.clear();
        self.parked.clear();
        self.surveyed = None;
    }

    fn load(&mut self, s: &Street, graph: &RoadGraph) -> Load {
        if let Some(l) = self.loads.get(&s.road) {
            return *l;
        }
        let e = &graph.edges[s.road.edge().ix()];
        let line = &s.lanes[0].line;
        let (p, t) = line.at(line.len() / 2.0);
        let p = p.truncate();
        let c = cell(p);
        let mut best: Option<(f64, u32)> = None;
        if !e.link && e.class <= RoadClass::Tertiary {
            for k in (c.0 - 1..=c.0 + 1).flat_map(|x| (c.1 - 1..=c.1 + 1).map(move |y| (x, y))) {
                for &i in self.by_cell.get(&k).into_iter().flatten() {
                    for w in self.segments[i as usize].line.windows(2) {
                        let d = w[1] - w[0];
                        let f = ((p - w[0]).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
                        let gap = (w[0] + d * f).distance(p);
                        let along = d.normalize_or_zero().dot(t).abs() > 0.85;
                        if along && gap < 45.0 && best.is_none_or(|b| gap < b.0) {
                            best = Some((gap, i));
                        }
                    }
                }
            }
        }
        // Frontage roads run beside freeways, and carry far less.
        let best = best.filter(|b| {
            e.class <= RoadClass::Trunk || self.segments[b.1 as usize].daily < 75_000.0
        });
        let central = crate::signals::downtown(p);
        let mut load = match best {
            Some((_, i)) => {
                let s = &self.segments[i as usize];
                Load {
                    daily: s.daily / 2.0,
                    trucks: s.trucks,
                    semis: s.semis,
                    split: s.split,
                }
            }
            None => Load {
                daily: usual(e, central)
                    * if s.one_way && !e.link { 0.6 } else { 0.5 }
                    * if s.one_way && e.link { 2.0 } else { 1.0 },
                trucks: 0.03,
                semis: if e.class <= RoadClass::Primary {
                    0.012
                } else {
                    0.001
                },
                split: 0.55,
            },
        };
        // Assumed: tolls keep express lanes at a fifth of a freeway's traffic.
        const TOLLED: f64 = 0.2;
        if e.class == RoadClass::Motorway && !e.link {
            if s.lanes.iter().all(|l| l.kind == LaneKind::Express) {
                load.daily *= TOLLED;
            } else if self.has_express(s, graph, p, t) {
                load.daily *= 1.0 - TOLLED;
            }
        }
        self.loads.insert(s.road, load);
        load
    }

    /// Whether express lanes run on a separate roadway beside a freeway.
    fn has_express(&self, s: &Street, graph: &RoadGraph, p: DVec2, t: DVec2) -> bool {
        let c = cell(p);
        let near = (c.0 - 1..=c.0 + 1).flat_map(|x| (c.1 - 1..=c.1 + 1).map(move |y| (x, y)));
        near.filter_map(|k| self.edges.get(&k)).flatten().any(|&o| {
            let e = &graph.edges[o.ix()];
            let mut lanes = e.lanes.iter().filter(|l| travel(l.kind));
            o != s.road.edge()
                && e.class == RoadClass::Motorway
                && !e.link
                && lanes.all(|l| l.kind == LaneKind::Express)
                && e.points.windows(2).any(|w| {
                    let (a, b) = (xy(w[0]), xy(w[1]));
                    let along = (b - a).normalize_or_zero().dot(t);
                    let same = along > 0.9 || reversible(e) && along < -0.9;
                    same && crate::geom::apart(p, (a, b)) < 30.0
                })
        })
    }

    /// Fraction of the speed limit which traffic reaches on a road.
    fn demand(&mut self, s: &Street, graph: &RoadGraph, time: f64, weekday: bool) -> (f64, f64) {
        let load = self.load(s, graph);
        let lanes = s.car_lanes().count().max(1) as f64;
        let hour = share(time, weekday);
        // Commuters head downtown in the morning, and leave in the evening.
        let (p, t) = s.lanes[0].line.at(0.0);
        let toward = (-p.truncate()).normalize_or_zero().dot(t);
        let h = (time / 3600.0).rem_euclid(24.0);
        let tide = match h {
            _ if !weekday => 0.0,
            h if (5.5..10.0).contains(&h) => 1.0,
            h if (14.5..19.0).contains(&h) => -1.0,
            _ => 0.0,
        };
        let split = 1.0 + (load.split - 0.5) * 2.0 * tide * toward;
        let flow = load.daily * hour * split / lanes;
        let freeway = s.speed > 22.0 && s.class <= RoadClass::Trunk;
        congestion(flow, s.speed, freeway)
    }

    fn trucks(&self, road: Road) -> (f64, f64) {
        self.loads
            .get(&road)
            .map_or((0.03, 0.001), |l| (l.trucks, l.semis))
    }
}

/// Whether the express lanes run toward Denver in the morning, and away later.
fn reversible(e: &RoadEdge) -> bool {
    let travel = || e.lanes.iter().filter(|l| travel(l.kind));
    e.class == RoadClass::Motorway
        && travel().all(|l| l.kind == LaneKind::Express)
        && [true, false]
            .iter()
            .all(|f| travel().any(|l| l.forward == *f))
}

/// The roads which close with one direction of the reversible express lanes,
/// including the one-way roads which lead only there, or come only from there.
fn tide(graph: &RoadGraph, forward: bool) -> FxHashSet<Road> {
    let ends = |r: Road| {
        let e = &graph.edges[r.edge().ix()];
        let way = |a: [f32; 3], b: [f32; 3]| (xy(b) - xy(a)).normalize_or_zero();
        let n = e.points.len();
        let (a, b) = (
            (e.from, way(e.points[0], e.points[1])),
            (e.to, way(e.points[n - 2], e.points[n - 1])),
        );
        if r.forward() {
            (a, b)
        } else {
            ((b.0, -b.1), (a.0, -a.1))
        }
    };
    let roads = |e: &RoadEdge, i: usize| {
        let runs = |f| e.lanes.iter().any(|l| travel(l.kind) && l.forward == f);
        let both = [true, false].into_iter().filter(move |&f| runs(f));
        both.map(|f| Road::new(EdgeIx(i as u32), f))
            .collect::<Vec<_>>()
    };
    let express = |e: &RoadEdge| {
        let mut lanes = e.lanes.iter().filter(|l| travel(l.kind));
        e.class == RoadClass::Motorway && lanes.all(|l| l.kind == LaneKind::Express)
    };
    let edges = || graph.edges.iter().enumerate();
    let mut shut: FxHashSet<Road> = edges()
        .filter(|(_, e)| reversible(e) && !e.link)
        .map(|(i, _)| Road::new(EdgeIx(i as u32), forward))
        .collect();
    let rest: Vec<Road> = edges()
        .filter(|(_, e)| express(e) && (e.link || !reversible(e)))
        .flat_map(|(i, e)| roads(e, i))
        .collect();
    let nodes: FxHashSet<_> = rest
        .iter()
        .flat_map(|&r| [ends(r).0.0, ends(r).1.0])
        .collect();
    let near: Vec<Road> = edges()
        .filter(|(_, e)| street(e.class) && (nodes.contains(&e.from) || nodes.contains(&e.to)))
        .flat_map(|(i, e)| roads(e, i))
        .collect();
    loop {
        let before = shut.len();
        for &r in &rest {
            let (from, to) = ends(r);
            let two_way = |r: Road| reversible(&graph.edges[r.edge().ix()]);
            let only = |next: &dyn Fn(Road) -> bool| {
                let met = near.iter().filter(|&&o| o.edge() != r.edge() && next(o));
                if two_way(r) {
                    met.copied().any(|o| two_way(o) && shut.contains(&o))
                } else {
                    let mut met = met.peekable();
                    met.peek().is_some() && met.all(|o| shut.contains(o))
                }
            };
            let after = |o| ends(o).0.0 == to.0 && ends(o).0.1.dot(to.1) > 0.0;
            let ahead = |o| ends(o).1.0 == from.0 && ends(o).1.1.dot(from.1) > 0.0;
            if only(&after) || only(&ahead) {
                shut.insert(r);
            }
        }
        if shut.len() == before {
            return shut;
        }
    }
}

/// The hours of the Colorado Department of Transportation.  The map draws the
/// reversible lanes away from Denver, except for some ramps.
fn open(time: f64, weekday: bool, forward: bool) -> bool {
    let hour = (time / 3600.0).rem_euclid(24.0);
    if forward {
        !(3.0..12.0).contains(&hour)
    } else {
        weekday && (5.0..11.0).contains(&hour)
    }
}

/// The part of a street where a course is.
fn place(course: &Course, x: f64) -> Option<(Road, u16)> {
    let s = course.seg(x);
    let (street, at) = match &s.place {
        Place::Lane(street, _) => (street, (s.from + x - s.start) / s.place.line().len()),
        Place::Onward(street, _) => (street, 1.0),
        _ => return None,
    };
    let n = parts(street.lanes[0].line.len());
    Some((street.road, (at * n).clamp(0.0, n - 1.0) as u16))
}

fn segments() -> Result<Vec<Segment>> {
    let file: VolumeFile = assets::load("traffic/volumes.toml")?;
    Ok(file
        .segments
        .into_iter()
        .map(|(_, daily, single, combo, _, split, line)| Segment {
            line: line.iter().map(|p| geo::project(p[1], p[0])).collect(),
            daily,
            trucks: single / daily.max(1.0),
            semis: combo / daily.max(1.0),
            split: split / 100.0,
        })
        .collect())
}

/// Kinds of vehicles on Front Range streets.  Assumed, apart from the truck
/// shares, which come from the counts.
#[allow(clippy::too_many_arguments)]
fn pick(
    rng: &mut Pcg32,
    s: &Street,
    trucks: (f64, f64),
    hour: f64,
    weekday: bool,
    cold: bool,
    snowy: bool,
    bike_lane: bool,
) -> Kind {
    let x = rng.random::<f64>();
    if x < trucks.1 {
        return Kind::Semi;
    }
    if x < trucks.0 + trucks.1 {
        let day = (7.0..18.0).contains(&hour);
        return match rng.random::<f64>() {
            r if r < 0.62 => Kind::DeliveryTruck,
            r if r < 0.78 => Kind::DumpTruck,
            r if r < 0.9 && day => Kind::GarbageTruck,
            _ => Kind::CargoVan,
        };
    }
    let slow = s.speed < 17.0 && s.class > RoadClass::Trunk;
    let school = weekday && ((6.5..8.75).contains(&hour) || (14.25..16.5).contains(&hour));
    if snowy && s.class <= RoadClass::Secondary && rng.random_bool(0.015) {
        return Kind::Snowplow;
    }
    // Patrol cars, and ambulances between calls.
    if rng.random_bool(0.004) {
        return if rng.random_bool(0.8) {
            Kind::PoliceCar
        } else {
            Kind::Ambulance
        };
    }
    if slow && school && rng.random_bool(0.012) {
        return Kind::SchoolBus;
    }
    if !cold && rng.random_bool(0.012) {
        return Kind::Motorcycle;
    }
    // Counts on South Boulder Road in January 2025: 2 bicycles, 12,585 vehicles
    // (Boulder County's traffic analysis of August 2026).  Warm days and lesser
    // streets are assumed.
    let cyclists = match s.class {
        _ if bike_lane => 0.0,
        RoadClass::Primary => 0.001,
        RoadClass::Secondary => 0.004,
        _ => 0.03,
    };
    if slow && rng.random_bool(if cold { 0.2 } else { 1.0 } * cyclists) {
        return if rng.random_bool(0.75) {
            Kind::Bicycle
        } else {
            Kind::Scooter
        };
    }
    match rng.random::<f64>() {
        r if r < 0.27 => Kind::Sedan,
        r if r < 0.38 => Kind::Hatchback,
        r if r < 0.72 => Kind::Suv,
        r if r < 0.90 => Kind::Pickup,
        r if r < 0.955 => Kind::Minivan,
        _ => Kind::CargoVan,
    }
}

impl Kind {
    pub(crate) fn small(self) -> bool {
        matches!(self, Self::Bicycle | Self::Scooter)
    }

    /// Whether a truck keeps the wheels off the curb in a right turn along
    /// `line`, from a lane of this width.
    pub(crate) fn rounds(self, line: &Line, width: f64) -> bool {
        /// Meters between a lane and the curb inside a corner.
        const BESIDE: f64 = 0.8;
        let trucks = matches!(
            self,
            Self::Semi | Self::DumpTruck | Self::GarbageTruck | Self::DeliveryTruck
        );
        if !trucks {
            return true;
        }
        let t = self.traits();
        // Axles behind one another cut a bend like one of this wheelbase.
        let base = (0.6 * (t.length - t.trailer)).hypot(0.85 * t.trailer);
        line.cut_by(base) < (width - t.width) / 2.0 + BESIDE
    }

    fn parts(self) -> Vec<f64> {
        let t = self.traits();
        if t.trailer > 0.0 {
            vec![t.length - t.trailer, t.trailer]
        } else {
            vec![t.length]
        }
    }
}

impl Traffic {
    pub(crate) fn weekday(&self) -> bool {
        !self.day.holiday && self.day.date.weekday().to_monday_zero_offset() < 5
    }

    /// Chooses the streets where traffic runs.
    pub(crate) fn survey(&mut self) {
        let center = self.focus.truncate();
        if let Some((p, t)) = self.flow.surveyed
            && p.distance(center) < 40.0 * self.config.span
            && (self.time - t).abs() < 60.0
        {
            return;
        }
        self.flow.surveyed = Some((center, self.time));
        let mut near: Vec<EdgeIx> = Vec::new();
        let mut seen: FxHashSet<EdgeIx> = FxHashSet::default();
        let c = cell(center);
        let span = self.config.span;
        let core = CORE * span;
        let r = (850.0 * span / CELL).ceil() as i32;
        for k in (c.0 - r..=c.0 + r).flat_map(|x| (c.1 - r..=c.1 + r).map(move |y| (x, y))) {
            for &e in self.flow.edges.get(&k).into_iter().flatten() {
                if seen.insert(e) {
                    near.push(e);
                }
            }
        }
        near.sort_unstable();
        let graph = self.streets.graph.clone();
        let (time, weekday) = (self.time, self.weekday());
        let quiet = 1.0 - 0.35 * self.weather.snow_cover.max(self.weather.ice).min(1.0);
        let mut found: Vec<(f64, Stretch)> = Vec::new();
        self.flow.shut.clear();
        for (forward, roads) in [false, true].into_iter().zip(&self.flow.tides) {
            if !open(time, weekday, forward) {
                self.flow.shut.extend(roads);
            }
        }
        for e in near {
            let edge = &graph.edges[e.ix()];
            let reach = match edge.class {
                RoadClass::Motorway | RoadClass::Trunk => 850.0,
                RoadClass::Primary | RoadClass::Secondary => 600.0,
                RoadClass::Tertiary => 420.0,
                _ => 260.0,
            } * span;
            let line = Line::new(edge.points.iter().map(|p| DVec3::from(p.map(f64::from))));
            let nearest = line.project(center, 0.0..line.len()).0;
            if line.at(nearest).0.truncate().distance(center) > reach {
                continue;
            }
            for forward in [true, false] {
                let road = Road::new(e, forward);
                if self.flow.shut.contains(&road) {
                    continue;
                }
                let Some(street) = self.streets.street(road) else {
                    continue;
                };
                let lanes = street.car_lanes().count() as f64;
                if lanes == 0.0 {
                    continue;
                }
                let (_, density) = self.flow.demand(&street, &graph, time, weekday);
                let line = &street.lanes[0].line;
                let n = parts(line.len());
                let mut wanted = density * lanes * line.len() / n * self.config.density * quiet;
                if self.streets.leads.get(&road) == Some(&false) {
                    wanted = 0.0;
                }
                for part in 0..n as u16 {
                    let (p, _) = line.at(line.len() * (part as f64 + 0.5) / n);
                    let gap = p.truncate().distance(center);
                    // Every street close by comes before any far one.
                    let rank = if gap < core {
                        gap / core * 0.3
                    } else {
                        0.3 + 0.7 * (gap - core) / (reach - core).max(1.0)
                    };
                    if gap < reach {
                        let street = street.clone();
                        found.push((
                            rank,
                            Stretch {
                                street,
                                part,
                                gap,
                                wanted,
                            },
                        ));
                    }
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        self.flow.region.clear();
        self.flow.inside.clear();
        let mut total = 0.0;
        for (rank, s) in found {
            total += s.wanted;
            if total > self.config.vehicles as f64 {
                break;
            }
            self.flow.reach = rank;
            self.flow.inside.insert((s.street.road, s.part));
            self.flow.region.push(s);
        }
    }

    /// Lets vehicles in at the edge of the region, and out beyond.
    pub(crate) fn manage_flow(&mut self, world: &World) {
        self.survey();
        let center = self.focus.truncate();
        let span = self.config.span;
        let core = CORE * span;
        let mut have: FxHashMap<(Road, u16), f64> = FxHashMap::default();
        let mut count = 0;
        self.flow.crowds.clear();
        for (v, d) in self.vehicles.iter().zip(&self.drivers) {
            if v.speed > 3.0 || d.course.segs.is_empty() {
                continue;
            }
            if let Some((s, _, _)) = d.course.lane(d.x) {
                let room = s.lanes[0].line.len() * s.car_lanes().count().max(1) as f64;
                let length: f64 = v.sections.iter().map(|s| s.length).sum();
                *self.flow.crowds.entry(s.road).or_default() += (length + 2.5) / room.max(1.0);
            }
        }
        for c in self.flow.crowds.values_mut() {
            *c = c.min(1.0);
        }
        for (v, d) in self.vehicles.iter().zip(&mut self.drivers) {
            let Role::Car = d.role else { continue };
            count += 1;
            let gap = v.front().truncate().distance(center);
            let Some(place) = place(&d.course, d.x) else {
                continue;
            };
            *have.entry(place).or_default() += 1.0;
            // Out of the region, and out of sight.
            if gap > core - 40.0 && !self.flow.inside.contains(&place) || gap > 950.0 * span {
                d.leaving = true;
            }
        }
        let opening = self.opening();
        let total: f64 = self.flow.region.iter().map(|s| s.wanted).sum();
        let target = (total as usize).min(self.config.vehicles);
        // Vehicles come in at the far streets.
        let far = |s: &Stretch| opening || s.gap > core || s.gap > 230.0 && s.street.speed < 22.0;
        let mut options: Vec<(usize, f64)> = self
            .flow
            .region
            .iter()
            .enumerate()
            .filter(|(_, s)| far(s))
            .map(|(i, s)| {
                let have = have.get(&(s.street.road, s.part)).copied();
                (i, (s.wanted - have.unwrap_or(0.0)).max(0.0))
            })
            .filter(|s| s.1 > 0.0)
            .collect();
        let mut sum: f64 = options.iter().map(|o| o.1).sum();
        let mut tries = if opening { target * 4 } else { 3 };
        // Empty streets look worse than a car which appears far away.
        let picky = !opening && count as f64 > 0.85 * target as f64;
        let mut rng = self.rng((3u8, self.time.to_bits()));
        while count < target && tries > 0 && sum > 0.01 {
            tries -= 1;
            let mut roll = rng.random::<f64>() * sum;
            let Some(k) = options.iter().position(|o| {
                roll -= o.1;
                roll <= 0.0
            }) else {
                break;
            };
            let s = &self.flow.region[options[k].0];
            let (street, part) = (s.street.clone(), s.part);
            if self.spawn(world, &street, part, picky, &mut rng) {
                count += 1;
                let less = options[k].1.min(1.0);
                options[k].1 -= less;
                sum -= less;
            }
        }
        if opening || self.ticks % 20 == 3 {
            self.park(world);
        }
    }

    /// Whether the player could watch something appear at `p`.
    fn in_sight(&self, world: &World, p: DVec3) -> bool {
        let way = p.truncate() - self.focus.truncate();
        let behind = self.player.as_ref().is_some_and(|p| {
            let front = p.sections.first();
            front.is_some_and(|s| s.axis.dot(way) < 0.0)
        });
        !behind && self.in_view(world, p)
    }

    /// The same, wherever the player looks.
    pub(crate) fn in_view(&self, world: &World, p: DVec3) -> bool {
        /// Meters from which a car is too small to notice.
        const NOTICE: f64 = 450.0;
        /// Height of the eyes, and of the top of a car.
        const EYES: f64 = 2.5;
        const TOP: f64 = 1.5;
        /// Meters between looks for buildings.
        const STEP: f64 = 12.0;
        let (a, b) = (self.focus.truncate(), p.truncate());
        let way = b - a;
        if way.length() > NOTICE {
            return false;
        }
        let steps = (way.length() / STEP).ceil();
        !(0..steps as usize).any(|k| {
            let middle = a + way * ((k as f64 + 0.5) / steps);
            let mut hidden = false;
            world.obstacles_near(middle, STEP / 2.0, |o| {
                let wall = o.b - o.a;
                let cross = way.perp_dot(wall);
                if o.kind != ObstacleKind::Building || cross.abs() < 1e-6 {
                    return;
                }
                let f = (o.a - a).perp_dot(wall) / cross;
                let g = (o.a - a).perp_dot(way) / cross;
                let z = self.focus.z + EYES + (p.z + TOP - self.focus.z - EYES) * f;
                let hit = (0.0..1.0).contains(&f) && (0.0..=1.0).contains(&g);
                hidden |= hit && o.z.0 < z && z < o.z.1;
            });
            hidden
        })
    }

    fn spawn(
        &mut self,
        world: &World,
        street: &Arc<Street>,
        part: u16,
        picky: bool,
        rng: &mut Pcg32,
    ) -> bool {
        if !leads_on(&mut self.streets, street.road) {
            return false;
        }
        let hour = (self.time / 3600.0).rem_euclid(24.0);
        let cold = self.weather.temperature < 5.0 || self.weather.snow_cover > 0.05;
        let trucks = self.flow.trucks(street.road);
        let snowy = self.weather.snow_cover > 0.05 || self.weather.snow > 0.1;
        let edge = self.streets.edge(street.road);
        let bike_lane = edge.lanes.iter().any(|l| l.kind == LaneKind::Bike);
        let weekday = self.weekday();
        let kind = pick(rng, street, trucks, hour, weekday, cold, snowy, bike_lane);
        let lanes: Vec<usize> = if kind.small() || matches!(kind, Kind::Semi | Kind::GarbageTruck) {
            street.car_lanes().next_back().into_iter().collect()
        } else {
            street
                .car_lanes()
                .filter(|&l| street.lanes[l].kind != LaneKind::Express || rng.random_bool(0.5))
                .collect()
        };
        if lanes.is_empty() {
            return false;
        }
        let lane = lanes[rng.random_range(0..lanes.len())];
        let line = &street.lanes[lane].line;
        let x = (part as f64 + rng.random::<f64>()) / parts(line.len()) * line.len();
        let x = x.min(line.len() - self.lead_out(street, lane) - 0.5);
        let (p, t) = line.at(x);
        let temper = self.temper(kind, rng);
        let mut speed = street.speed * temper.pace * self.flow_pace(street.road);
        if kind.small() {
            speed = 5.0;
        }
        // Whoever starts near a signal may have to stop.
        if matches!(street.next, Next::Hub(..)) {
            speed = speed.min((2.0 * 1.6 * (line.len() - x)).sqrt());
        }
        let parts = kind.parts();
        let traits = kind.traits();
        let room = 3.0 + speed * 1.1;
        let spot = Rect {
            center: p.truncate() - t * (traits.length / 2.0),
            axis: t,
            half: DVec2::new(traits.length / 2.0 + room, 1.2),
        };
        if self.space.blocked(&spot, p.z, 0.0, None) || picky && self.in_sight(world, p) {
            return false;
        }
        let mut course = Course::default();
        course.push(Place::Lane(street.clone(), lane as u8), x, line.len());
        let body = chain(&parts, traits.width, traits.height, p, t.to_angle());
        let aside = if kind.small() { street.ride } else { 0.0 };
        self.add(world, kind, body, course, speed, aside, temper, rng);
        let v = self.vehicles.last_mut().expect("just added");
        v.lights.beacon = kind == Kind::Snowplow;
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn add(
        &mut self,
        world: &World,
        kind: Kind,
        sections: Vec<Section>,
        course: Course,
        speed: f64,
        aside: f64,
        temper: Temper,
        rng: &mut Pcg32,
    ) {
        let id = self.fresh_id();
        let mut v = Vehicle {
            id,
            kind,
            look: rng.next_u32(),
            sections,
            speed,
            acceleration: 0.0,
            odometer: 0.0,
            lights: Lights::default(),
            doors: 0.0,
            activity: Activity::Driving,
            horn: false,
            presence: if self.opening() { 1.0 } else { 0.0 },
            service: None,
            visitor: None,
        };
        let front = v.front() + (v.heading().perp() * aside).extend(0.0);
        for s in &mut v.sections {
            s.pose.position += (DVec2::from_angle(s.pose.heading).perp() * aside).extend(0.0);
        }
        crate::traffic::place(&mut v, front, self.focus, world);
        for s in &mut v.sections {
            s.previous = s.pose;
        }
        // Later arrivals in the same step keep clear.
        for s in &v.sections {
            self.space.add(Body {
                rect: s.rect(),
                z: s.pose.position.z,
                velocity: v.velocity(),
                owner: Owner::Vehicle(self.vehicles.len() as u32),
            });
        }
        self.vehicles.push(v);
        let rng = Pcg32::new(rng.next_u64(), rng.next_u64());
        self.drivers
            .push(Driver::new(course, 0.0, aside, temper, rng, Role::Car));
    }

    /// Habits of a driver.
    pub(crate) fn temper(&self, kind: Kind, rng: &mut Pcg32) -> Temper {
        let traits = kind.traits();
        let heavy = traits.mass > 5000.0;
        // Two uniforms make a rough bell.
        let bell = rng.random::<f64>() + rng.random::<f64>() - 1.0;
        let careless = rng.random::<f64>() < 0.05 * self.config.mistakes;
        Temper {
            pace: if kind == Kind::Snowplow {
                0.75
            } else if heavy {
                0.95 + 0.06 * bell
            } else {
                1.03 + 0.12 * bell
            },
            headway: if careless { 0.7 } else { 1.35 + 0.45 * bell }
                + if heavy { 0.5 } else { 0.0 },
            standoff: if kind.small() {
                1.2
            } else {
                2.0 + rng.random::<f64>() * 0.9
            },
            accel: traits.accel * (1.0 + 0.2 * bell),
            brake: if heavy { 1.6 } else { 2.0 },
            lateral: traits.lateral,
            margin: if careless {
                1.0
            } else {
                2.0 + rng.random::<f64>() * 1.5
            },
            careless,
            react: if careless {
                3.0 * rng.random::<f64>()
            } else {
                0.7 + rng.random::<f64>() * 1.0
            },
            courtesy: rng.random(),
        }
    }

    /// Fraction of the speed limit which the road's traffic allows.
    pub(crate) fn flow_pace(&mut self, road: Road) -> f64 {
        let Some(s) = self.streets.known(road).cloned() else {
            return 1.0;
        };
        // Signals already slow city streets down.
        if s.speed < 22.0 || s.class > RoadClass::Trunk {
            return 1.0;
        }
        let graph = self.streets.graph.clone();
        let (time, weekday) = (self.time, self.weekday());
        let express = s.lanes.iter().all(|l| l.kind == LaneKind::Express);
        let (pace, _) = self.flow.demand(&s, &graph, time, weekday);
        if express { pace.max(0.85) } else { pace }
    }

    /// Pairs of left turns from opposite sides where the way of an RTD bus
    /// leads through the other turn, although the lanes of cars keep apart.
    pub(crate) fn crowded(&self, hub: &Hub) -> Vec<(u8, u8)> {
        /// Half of a bus, half of a car, and a little room.
        const ROOM: f64 = 2.8;
        let lefts = || (0..hub.moves.len()).filter(|&m| hub.moves[m].turn == Turn::Left);
        let from = |m: usize| hub.arms[hub.moves[m].from as usize].dir;
        let pairs: Vec<(usize, usize)> = lefts()
            .flat_map(|a| lefts().map(move |b| (a, b)))
            .filter(|&(a, b)| from(a).dot(from(b)) < -0.6)
            .collect();
        if pairs.is_empty() {
            return vec![];
        }
        let reach = hub.radius + 15.0;
        let shapes = self
            .flow
            .rides
            .shapes(hub.center - reach, hub.center + reach);
        let sample = |a: DVec2, b: DVec2| {
            let n = a.distance(b).ceil().max(1.0);
            (0..n as usize).map(move |k| a.lerp(b, k as f64 / n))
        };
        let mut out = vec![];
        for shape in shapes {
            let path = &self.day.schedule.net.shapes[shape.ix()].path;
            let way: Vec<DVec2> = path
                .windows(2)
                .map(|w| (xy(w[0]), xy(w[1])))
                .filter(|(a, b)| {
                    let longest = reach + a.distance(*b);
                    a.distance_squared(hub.center) < longest * longest
                })
                .flat_map(|(a, b)| sample(a, b))
                .filter(|p| p.distance(hub.center) < reach)
                .collect();
            let mut gone = 0.0;
            let steps = way.windows(2).map(|w| w[0].distance(w[1]));
            let along: Vec<f64> = std::iter::once(0.0)
                .chain(steps)
                .map(|d| {
                    gone += d;
                    gone
                })
                .collect();
            for &(a, b) in &pairs {
                if out.contains(&(a as u8, b as u8)) {
                    continue;
                }
                let links = &hub.moves[a].links;
                let near = |p: &DVec2, end: bool| {
                    links.iter().any(|l| {
                        let q = l.line.at(if end { l.line.len() } else { 0.0 }).0;
                        q.truncate().distance(*p) < if end { 4.0 } else { 3.0 }
                    })
                };
                let ends = (0..way.len()).filter(|&k| near(&way[k], true));
                let turn = ends.filter_map(|end| {
                    let mut before = (0..end).rev().take_while(|&k| along[end] - along[k] < 80.0);
                    let start = before.find(|&k| near(&way[k], false))?;
                    Some(start..=end)
                });
                let Some(turn) = turn.min_by_key(|t| t.end() - t.start()) else {
                    continue;
                };
                let meets = hub.moves[b].links.iter().any(|l| {
                    (0..=l.line.len() as usize).any(|s| {
                        let q = l.line.at(s as f64).0.truncate();
                        way[turn.clone()].iter().any(|p| p.distance(q) < ROOM)
                    })
                });
                if meets {
                    out.push((a as u8, b as u8));
                }
            }
        }
        out
    }

    /// Room of the spaces along a road; `first` tells the curbs apart.
    pub(crate) fn stalls(&mut self, road: Road, first: usize, curb: &Line) -> Arc<[Option<f64>]> {
        let (rides, net) = (&self.flow.rides, &self.day.schedule.net);
        let known = self.flow.stalls.entry((road, first));
        known
            .or_insert_with(|| rides.stalls(net, curb).into())
            .clone()
    }

    /// Meters before the end of a lane where drivers stop, so that buses can
    /// turn into the street beside them, and trains can pass.
    pub(crate) fn setback(&mut self, s: &Street, lane: usize) -> f64 {
        const CAR: f64 = 1.05;
        const MOST: usize = 18;
        if let Some(s) = self.flow.setbacks.get(&(s.road, lane as u8)) {
            return *s;
        }
        let line = &s.lanes[lane].line;
        let end = line.at(line.len()).0.truncate();
        let net = &self.day.schedule.net;
        let ways = self.flow.rides.ways(net, end - 25.0, end + 25.0, 0.1);
        // Short lanes go straight on behind their start.
        let at = |x: f64| {
            let (p, t) = line.at(x.max(0.0));
            (p + (t * x.min(0.0)).extend(0.0), t)
        };
        let free = |back: usize| {
            if self
                .rail
                .beside_tracks(at(line.len() - 0.3 - back as f64).0)
            {
                return false;
            }
            (0..4).all(|n| {
                let (p, t) = at(line.len() - 0.3 - back as f64 - 1.5 * n as f64);
                // Buses in the lane itself are in the queue.
                let crosses = |w: &&Way| w.1.normalize_or_zero().dot(t) < 0.8;
                ways.iter()
                    .filter(crosses)
                    .all(|w| apart(p.truncate(), w) > w.2 + CAR)
            })
        };
        let back = (0..=MOST).find(|&k| free(k)).unwrap_or(0) as f64;
        self.flow.setbacks.insert((s.road, lane as u8), back);
        back
    }

    /// Fills curbs near the player with parked cars, and now and then stops a
    /// vehicle where none belongs.
    fn park(&mut self, world: &World) {
        let center = self.focus.truncate();
        let opening = self.opening();
        let mut count = 0;
        for i in 0..self.vehicles.len() {
            let Role::Idle { slot, until } = self.drivers[i].role else {
                continue;
            };
            count += 1;
            if !until.is_finite() || self.drivers[i].leaving {
                continue;
            }
            let gap = self.vehicles[i].front().truncate().distance(center);
            let far = gap > 190.0;
            let over = far || self.time > until;
            if over {
                self.flow.parked.remove(&slot);
            }
            let stands = !far && self.vehicles[i].activity == Activity::Standing;
            let drives = stands && (over || self.blocks_bus(i)) && self.drive_on(i);
            self.drivers[i].leaving = over && !drives;
        }
        let hour = (self.time / 3600.0).rem_euclid(24.0);
        let work = self.weekday() && (7.0..17.0).contains(&hour);
        let streets: Vec<Arc<Street>> = self
            .flow
            .region
            .iter()
            .filter(|s| s.part == 0 || s.gap < 200.0)
            .map(|s| s.street.clone())
            .filter(|s| s.class > RoadClass::Trunk && !s.link)
            .collect::<Vec<_>>();
        let mut seen = FxHashSet::default();
        let streets = streets.into_iter().filter(|s| seen.insert(s.road));
        let streets: Vec<_> = streets.collect();
        let stops: Vec<DVec2> = {
            let net = &self.day.schedule.net;
            net.stops
                .iter()
                .map(|s| DVec2::new(s.pos[0] as f64, s.pos[1] as f64))
                .filter(|p| p.distance(center) < 220.0)
                .collect()
        };
        for s in streets {
            let (p, _) = s.lanes[0].line.at(s.lanes[0].line.len() / 2.0);
            if p.truncate().distance(center) > 160.0 + s.lanes[0].line.len() / 2.0 {
                continue;
            }
            for (first, curb, full) in curbs(&s) {
                let stalls = self.stalls(s.road, first, curb);
                for (k, room) in stalls.iter().enumerate() {
                    let Some(room) = *room else { continue };
                    let slot = self.slot(s.road, first + k);
                    if count >= PARKED || self.flow.parked.contains_key(&slot) {
                        continue;
                    }
                    let (p, t) = curb.at(stall(k));
                    let gap = p.truncate().distance(center);
                    let hidden = opening || gap > 95.0;
                    if gap > 150.0
                        || !hidden
                        || stops.iter().any(|q| q.distance(p.truncate()) < STOP)
                    {
                        continue;
                    }
                    let Some(o) = self.parks(slot, full, room) else {
                        continue;
                    };
                    let mut rng = self.rng((slot, "temper"));
                    let stood = self.stand(
                        world,
                        o.kind,
                        p,
                        t,
                        (o.aside, o.turn),
                        slot,
                        o.until,
                        Activity::Parked,
                        &mut rng,
                    );
                    if stood {
                        let v = self.vehicles.last_mut().expect("just added");
                        // Takes the place of the same car in the scenery.
                        (v.look, v.presence) = (o.look, 1.0);
                        count += 1;
                    }
                }
            }
            self.double_park(world, &s, &stops, work, &mut count);
        }
    }

    /// Couriers and ride hailing stop in the right lane, sometimes at a bus
    /// stop.
    fn double_park(
        &mut self,
        world: &World,
        s: &Arc<Street>,
        stops: &[DVec2],
        work: bool,
        count: &mut usize,
    ) {
        let turn = (self.time / 420.0).floor();
        let slot = hash((self.config.seed, s.road, turn as i64, 9u8));
        let mut rng = self.rng(slot);
        let line = &s.lanes[s.lanes.len() - 1].line;
        let (p, _) = line.at(line.len() / 2.0);
        let central = crate::signals::downtown(p.truncate());
        let rate = match (central, work) {
            (true, true) => 0.03,
            (true, false) => 0.02,
            _ => 0.002,
        };
        let odds = (rate * line.len() / 100.0 * self.config.mistakes).min(1.0);
        if line.len() < 45.0
            || s.speed > 16.0
            || !rng.random_bool(odds)
            || self.flow.parked.contains_key(&slot)
        {
            return;
        }
        let mut x = 20.0 + rng.random::<f64>() * (line.len() - 40.0);
        // A bus stop looks like a free curb.
        for q in stops {
            let (at, left) = line.project(*q, 0.0..line.len());
            if left.abs() < 8.0 && left < 0.0 && at > 12.0 && rng.random_bool(0.4) {
                x = at;
            }
        }
        let (p, t) = line.at(x);
        let gap = p.truncate().distance(self.focus.truncate());
        let net = &self.day.schedule.net;
        if gap > 170.0
            || !self.opening() && gap < 90.0
            || self.flow.rides.on_tracks(net, p.truncate(), t)
        {
            return;
        }
        let kind = match rng.random::<f64>() {
            r if r < 0.4 && work => Kind::DeliveryTruck,
            r if r < 0.65 && work => Kind::CargoVan,
            r if r < 0.8 => Kind::Sedan,
            _ => Kind::Suv,
        };
        let until = (turn + 1.0) * 420.0 - rng.random::<f64>() * 200.0;
        let off = -(s.lanes[s.lanes.len() - 1].width - kind.traits().width) / 2.0 - 0.2;
        let wobble = (rng.random::<f64>() - 0.5) * 0.02;
        if self.stand(
            world,
            kind,
            p,
            t,
            (off, wobble),
            slot,
            until,
            Activity::Standing,
            &mut rng,
        ) {
            *count += 1;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn stand(
        &mut self,
        world: &World,
        kind: Kind,
        p: DVec3,
        t: DVec2,
        (aside, wobble): (f64, f64),
        slot: u64,
        until: f64,
        activity: Activity,
        rng: &mut Pcg32,
    ) -> bool {
        let traits = kind.traits();
        let front = p + (t.perp() * aside).extend(0.0);
        let body = chain(
            &kind.parts(),
            traits.width,
            traits.height,
            front,
            t.to_angle() + wobble,
        );
        // Crews and wrecks stand close together.
        let margin = if until.is_finite() { 0.4 } else { 0.0 };
        if self.time >= until
            || self.rail.covers(&body)
            || body
                .iter()
                .any(|s| self.space.blocked(&s.rect(), p.z, margin, None))
        {
            return false;
        }
        let temper = self.temper(kind, rng);
        let mut course = Course::default();
        course.push(
            Place::Fixed(Arc::new(Line::new([p, p + t.extend(0.0) * 5.0]))),
            0.0,
            5.0,
        );
        self.add(world, kind, body, course, 0.0, 0.0, temper, rng);
        let (v, d) = (
            self.vehicles.last_mut().expect("just added"),
            self.drivers.last_mut().expect("just added"),
        );
        v.activity = activity;
        v.lights.hazard = activity == Activity::Standing;
        d.role = Role::Idle { slot, until };
        self.flow.parked.insert(slot, v.id);
        true
    }

    /// Wanted and present vehicles by class of road, for debugging.
    pub fn census(&self) -> String {
        let mut rows: std::collections::BTreeMap<RoadClass, (f64, f64, f64)> = Default::default();
        for s in &self.flow.region {
            let r = rows.entry(s.street.class).or_default();
            r.0 += s.wanted;
            r.1 += s.street.lanes[0].line.len() / parts(s.street.lanes[0].line.len());
        }
        for (v, d) in self.vehicles.iter().zip(&self.drivers) {
            if let Role::Car = d.role
                && let Some(r) = d.course.limit(d.x).1
            {
                let class = self.streets.edge(r).class;
                let row = rows.entry(class).or_default();
                row.2 += v.presence;
            }
        }
        format!(
            "reach {:.2}, wanted, meters, and present: {rows:.0?}",
            self.flow.reach
        )
    }

    /// Changes lanes to get ahead, or because the lane ends.
    pub(crate) fn weave(&mut self, i: usize) {
        let turn = self.ticks + i as u64;
        if !turn.is_multiple_of(3) {
            return;
        }
        let at = self.drivers[i].course.lane(self.drivers[i].x);
        let at = at.map(|(s, l, left)| (s.clone(), l, s.lanes[l].line.len() - left));
        // Cars which start out of a bus lane leave that lane soon.
        self.drivers[i].trapped =
            at.is_some_and(|(s, l, x)| s.lanes[l].kind == LaneKind::Bus || !self.open(&s, l, x));
        let d = &self.drivers[i];
        let v = &self.vehicles[i];
        if !d.trapped && !turn.is_multiple_of(5)
            || d.passing.is_some()
            || d.refuge.is_some_and(|r| r.spot.is_some())
            || (d.aside - d.wanted_aside).abs() > 0.3
            || v.kind.small()
            || self.time - d.changed < if d.trapped { 1.0 } else { 7.0 }
        {
            return;
        }
        let Some((street, lane, left)) = d.course.lane(d.x) else {
            return;
        };
        let street = street.clone();
        let here = street.lanes[lane].line.len() - left;
        if street.lanes.len() < 2 {
            return;
        }
        let mut options: Vec<usize> = Vec::new();
        if d.trapped {
            let goes: Vec<usize> = street
                .car_lanes()
                .filter(|&l| self.open(&street, l, here))
                .collect();
            let Some(&to) = goes.iter().min_by_key(|l| l.abs_diff(lane)) else {
                return;
            };
            if to == lane {
                return;
            }
            options.push(if to < lane { lane - 1 } else { lane + 1 });
            let veer = if to < lane {
                Turning::Left
            } else {
                Turning::Right
            };
            self.drivers[i].veer = veer;
        } else {
            let wanted = street.speed * d.temper.pace;
            let held = matches!(d.cause, Cause::Behind(_)) && d.lead < 45.0;
            let near = d.gate.as_ref().is_some_and(|g| g.enter - d.x < 25.0);
            if !held || v.speed > wanted * 0.8 || near || left < 6.0 {
                return;
            }
            options.extend(lane.checked_sub(1));
            options.push(lane + 1);
            options.retain(|&l| {
                l < street.lanes.len()
                    && street.lanes[l].kind == street.lanes[lane].kind
                    && self.open(&street, l, here)
            });
        }
        let (d, v) = (&self.drivers[i], &self.vehicles[i]);
        let (speed, lead) = (v.speed, d.lead);
        let urgent = d.trapped && (left < 60.0 || d.still > 3.0);
        for l in options {
            if street.lanes[l].kind == LaneKind::Bus {
                continue;
            }
            let lead_out = self.lead_out(&street, l);
            let (d, v) = (&self.drivers[i], &self.vehicles[i]);
            let line = &street.lanes[l].line;
            let (at, aside) = line.project(v.front().truncate(), 0.0..line.len());
            if at > line.len() - lead_out - 1.0 || aside.abs() > 6.0 {
                continue;
            }
            let (ahead, behind) = self.neighbors(i, line, at);
            let brave = if d.temper.careless || urgent {
                0.5
            } else {
                1.0
            };
            // From a standstill, steering over takes some length.
            let room = if speed < 3.0 { 6.0 } else { 1.5 };
            let front_ok = ahead.as_ref().is_none_or(|n| {
                n.gap > room + (speed * 0.6 + (speed - n.speed).max(0.0) * 1.5) * brave
            });
            let rear_ok = behind.is_none_or(|n| {
                let closing = (n.speed - speed).max(0.0);
                if n.player && n.speed > 2.0 {
                    // Most people respect how long a bus takes to slow down.  From
                    // a queue, a car takes seconds to get up to speed.
                    let brakes = if d.temper.careless { 2.5 } else { 1.5 };
                    let slows = closing * 1.5 + closing * closing / (2.0 * brakes);
                    return n.gap > 3.0 + n.speed * 1.1 + slows;
                }
                n.gap > 1.5 + (n.speed * 0.7 + closing * 2.0) * brave
            });
            let gain = d.trapped
                || ahead.is_none_or(|n| n.gap > lead * 1.4 + 6.0 && n.speed > speed - 1.0);
            if !front_ok || !rear_ok || !gain {
                continue;
            }
            let now = self.time;
            let d = &mut self.drivers[i];
            d.course.switch(d.x, street.clone(), l, at);
            d.aside = aside;
            d.wanted_aside = 0.0;
            d.changed = now;
            d.trapped = false;
            d.veer = if l < lane {
                Turning::Left
            } else {
                Turning::Right
            };
            return;
        }
    }

    /// Lets a driver whose work at a crash is done drive on in traffic, when
    /// the player is too close to see the vehicle vanish.
    pub(crate) fn rejoin(&mut self, i: usize) {
        let (v, d) = (&self.vehicles[i], &self.drivers[i]);
        let front = v.front();
        let done = matches!(d.role, Role::Call(Call::Scene { until }) if self.time > until);
        if !done || v.activity != Activity::Standing || front.distance(self.focus) > 120.0 {
            return;
        }
        if !self.drive_on(i) {
            self.vehicles[i].activity = Activity::Driving;
            self.vehicles[i].lights.beacon = false;
            self.drivers[i].role = Role::Call(Call::Through);
        }
    }

    /// Whether a bus stands behind a vehicle, and has no way around.
    fn blocks_bus(&self, i: usize) -> bool {
        let behind = Cause::Behind(Owner::Vehicle(i as u32));
        self.drivers.iter().any(|d| {
            matches!(d.role, Role::Bus(_)) && d.cause == behind && d.still > 20.0 && d.lead < 14.0
        })
    }

    /// Turns a standing vehicle into traffic on the nearest lane, if there is one.
    fn drive_on(&mut self, i: usize) -> bool {
        let (front, way) = (self.vehicles[i].front(), self.vehicles[i].heading());
        let found = self
            .streets
            .all()
            .flat_map(|s| (0..s.lanes.len()).map(move |l| (s, l)))
            .filter_map(|(s, l)| {
                let line = &s.lanes[l].line;
                let (at, aside) = line.project(front.truncate(), 0.0..line.len());
                let (p, t) = line.at(at);
                let inside = (1.0..line.len() - 1.0).contains(&at);
                (inside && aside.abs() < 3.0 && (p.z - front.z).abs() < 3.0 && t.dot(way) > 0.9)
                    .then(|| (s.clone(), l, at, aside))
            })
            .min_by(|a, b| a.3.abs().total_cmp(&b.3.abs()));
        let Some((street, lane, at, aside)) = found else {
            return false;
        };
        let (v, d) = (&mut self.vehicles[i], &mut self.drivers[i]);
        v.activity = Activity::Driving;
        (v.lights.beacon, v.lights.hazard) = (false, false);
        d.course.switch(d.x, street, lane, at);
        (d.aside, d.wanted_aside) = (aside, 0.0);
        d.role = Role::Car;
        true
    }

    /// Meters before the end of a lane where ways into the next begin.
    fn lead_out(&mut self, s: &Street, lane: usize) -> f64 {
        let most = |links: &[Link]| {
            let mine = links.iter().filter(|l| l.from as usize == lane);
            mine.map(|l| l.leave).fold(0.0, f64::max)
        };
        match s.next {
            Next::End => 0.0,
            Next::Road(_) => most(&s.onward),
            Next::Hub(j, arm) => {
                let hub = self.streets.hub(j);
                let moves = hub.moves.iter().filter(|m| m.from == arm && !m.banned);
                moves.map(|m| most(&m.links)).fold(0.0, f64::max)
            }
        }
    }

    fn goes_on(&mut self, s: &Street, lane: usize) -> bool {
        match s.next {
            Next::End => true,
            Next::Road(_) => {
                let mut links = s.onward.iter();
                links.any(|l| l.from as usize == lane && !l.ends && !l.reserved)
            }
            Next::Hub(j, arm) => {
                let hub = self.streets.hub(j);
                let mut links = hub
                    .moves
                    .iter()
                    .filter(|m| m.from == arm && !m.banned)
                    .flat_map(|m| &m.links)
                    .peekable();
                links.peek().is_none()
                    || links.any(|l| l.from as usize == lane && !l.ends && !l.reserved)
            }
        }
    }

    /// Whether a lane goes on, without a closure soon after `at`.
    fn open(&mut self, s: &Street, lane: usize, at: f64) -> bool {
        let closed = self.incidents.closed(s.road, lane, at);
        !closed.is_some_and(|c| c.0 - at < 170.0) && self.goes_on(s, lane)
    }

    pub(crate) fn region_streets(&self) -> impl Iterator<Item = &Arc<Street>> {
        self.flow.region.iter().map(|s| &s.street)
    }

    /// Whoever is next ahead and behind on a line.
    pub(crate) fn neighbors(
        &self,
        i: usize,
        line: &Line,
        at: f64,
    ) -> (Option<Neighbor>, Option<Neighbor>) {
        let (p, t) = line.at(at);
        let length = self.vehicles[i].length();
        let spots = (-5..=4).map(|k| p.truncate() + t * (k as f64 * 11.0));
        let mut near = Vec::new();
        self.space.near(spots, 5.0, &mut near);
        let (mut ahead, mut behind): (Option<Neighbor>, Option<Neighbor>) = (None, None);
        for k in near {
            let b = &self.space.bodies[k as usize];
            if b.owner == Owner::Vehicle(i as u32)
                || matches!(b.owner, Owner::Gate(_))
                || (b.z - p.z).abs() > crate::space::LEVEL
            {
                continue;
            }
            let d = b.rect.center - p.truncate();
            let along = d.dot(t);
            let mut side = t.perp_dot(d).abs();
            // Someone may come over from the far side.
            if let Owner::Vehicle(j) = b.owner
                && let o = &self.drivers[j as usize]
                && o.aside.abs() > 0.5
                && !o.course.segs.is_empty()
            {
                let bound = o.course.at(o.x).0.truncate() - p.truncate();
                side = side.min(t.perp_dot(bound).abs());
            }
            if side > b.rect.reach(t.perp()) + 1.3 {
                continue;
            }
            let reach = b.rect.reach(t);
            let (speed, front) = (b.velocity.dot(t), along + reach);
            let player = b.owner == Owner::Player;
            if along + reach > -length / 2.0 {
                let gap = along - reach;
                if ahead.as_ref().is_none_or(|a| gap < a.gap) {
                    ahead = Some(Neighbor {
                        gap,
                        speed,
                        front,
                        player,
                    });
                }
            } else {
                let gap = -length - (along + reach);
                if behind.as_ref().is_none_or(|a| gap < a.gap) {
                    behind = Some(Neighbor {
                        gap,
                        speed,
                        front,
                        player,
                    });
                }
            }
        }
        (ahead, behind)
    }
}

/// A vehicle in the next lane.
pub(crate) struct Neighbor {
    /// Meters between bumpers; negative when side by side.
    pub gap: f64,
    pub speed: f64,
    /// Meters from this vehicle's front to the other's.
    pub front: f64,
    pub player: bool,
}
