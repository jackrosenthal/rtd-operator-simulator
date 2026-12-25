//! Trains on their schedules, the signals they obey, and grade crossings.
//!
//! No source publishes RTD's signal positions, so signals are derived: past
//! each platform, before junctions, and at even spacing between them, and in
//! the street, before each intersection.

use std::sync::Arc;

use glam::{DVec2, DVec3};
use rand::RngExt;
use rtd_core::geo;
use rtd_core::network::{Mode, Network, PathLeg, PatternIx, PatternStop, Shape, ShapeIx, StopIx};
use rtd_core::world::{Control, RailEdge, RailGraph, RailKind, RoadClass, RoadGraph};
use rtd_schedule::{Day, LegKind, Placement, Schedule, VehicleIx};
use rtd_world::surface::ribbon::drivable;
use rtd_world::{RailPath, World};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::DT;
use crate::course::Course;
use crate::drive::Temper;
use crate::fleet::{RTD, chain};
use crate::geom::{Line, Rect, apart, xy};
use crate::space::{Body, LEVEL, Owner};
use crate::streets::{Hub, LevelTracks};
use crate::traffic::{Driver, Event, PlayerKind, Role, Traffic};
use crate::vehicle::*;

/// Trains appear and disappear this far from the player, so that crossings
/// near the player see them in time.
const ENTER: f64 = 1700.0;
const LEAVE: f64 = 1900.0;
/// Meters of the longest train.
const LONGEST: f64 = 110.0;
/// Crossings and signals within this distance work, unless [`Config`] says
/// more.
const RANGE: f64 = 1100.0;
/// Between signals where stations and junctions are far apart.
const LIGHT_SPACING: f64 = 900.0;
const COMMUTER_SPACING: f64 = 1800.0;

/// Seconds that the lights flash before the gates move, that the gates take,
/// and from the first flash to the train.  Federal rules ask for at least 20
/// seconds of warning, and RTD's light rail criteria for 25.
const FLASH: f64 = 4.0;
const LOWER: f64 = 10.0;
const RAISE: f64 = 8.0;
const LIGHT_WARNING: f64 = 27.0;
const COMMUTER_WARNING: f64 = 32.0;
/// Seconds from when a train calls at an intersection until the cross street
/// has a red light and the bars turn vertical.
const CROSS: f64 = 6.0;
/// Seconds for which a player's train at a platform keeps the crossing beyond
/// closed, and for which the train then waits before the next call.
const CALL: f64 = 60.0;
const YIELD: f64 = 60.0;
/// Meters from the middle of a crossing to the bars before an intersection.
const BARS: f64 = 13.0;
/// Least meters from where trains stop at a platform to the next bars.
const PAST_MARK: f64 = 7.0;
/// Meters from the curb to tracks beside the street.
const BESIDE: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SignalIx(pub u32);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RailAspect {
    #[default]
    Stop,
    /// Be ready to stop at the next signal.
    Approach,
    Clear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailSignalKind {
    /// A wayside signal.
    Wayside,
    /// The boundary of a cab signal block, which has no lights.
    Cab,
    /// Bars at an intersection, where trains run by sight in the street.
    Street,
}

/// Middle and radius of the streets where light rail runs by sight: the
/// downtown loop, Colfax Avenue, and Welton Street.
const BY_SIGHT: ((f64, f64), f64) = ((39.7497, -104.988), 1720.0);
/// Top speeds there in m/s, on straight track and in curves.
const SIGHT_SPEED: f64 = 8.9;
const SIGHT_CURVE: f64 = 4.4;
/// 1/m from which track counts as a curve.
pub const TRACK_CURVE: f64 = 1.0 / 600.0;

/// Whether trains run by sight on a point of an edge.
pub fn by_sight(edge: &RailEdge, p: DVec2) -> bool {
    let ((lat, lon), radius) = BY_SIGHT;
    edge.in_street
        && !edge.yard
        && edge.kind == RailKind::LightRail
        && p.distance(geo::project(lat, lon)) < radius
}

/// Top speed by sight.
pub fn sight_speed(curvature: f64) -> f64 {
    if curvature.abs() > TRACK_CURVE {
        SIGHT_CURVE
    } else {
        SIGHT_SPEED
    }
}

/// A signal beside the track.  Positions are derived, not surveyed.
#[derive(Clone, Copy, Debug)]
pub struct RailSignal {
    pub ix: SignalIx,
    pub kind: RailSignalKind,
    /// Center of the track at top of rail.
    pub position: DVec3,
    /// Direction of travel of the trains which obey the signal.
    pub heading: f64,
    pub aspect: RailAspect,
    /// The way ahead takes the curved leg of a switch: yellow and green flash.
    pub diverging: bool,
}

/// The next signal on the player's track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RailSignalAhead {
    pub signal: SignalIx,
    pub kind: RailSignalKind,
    /// Meters from the front coupler.
    pub distance: f64,
    pub aspect: RailAspect,
    pub diverging: bool,
}

/// What a grade crossing does.
#[derive(Clone, Debug)]
pub struct Crossing {
    pub id: u32,
    pub position: DVec3,
    pub gated: bool,
    /// Lights flash.
    pub active: bool,
    /// The bell rings.
    pub bell: bool,
    /// 0 when the gates are up, and 1 when down.
    pub gates: f64,
    /// A train is on the crossing.
    pub occupied: bool,
    /// Seconds since the lights began or ceased to flash.
    pub since: f64,
}

/// Distance and state of the next crossing on the player's way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrossingAhead {
    pub crossing: u32,
    /// Meters from the front bumper to the stop line of a road, or to the
    /// edge of the road for a train.
    pub distance: f64,
}

/// A directed track edge.
fn way(edge: u32, forward: bool) -> u32 {
    edge * 2 + forward as u32
}

struct Post {
    way: u32,
    /// Meters from the start of the directed edge.
    at: f64,
    kind: RailSignalKind,
    position: DVec3,
    heading: f64,
    /// A pattern which passes the signal.
    sample: PatternIx,
    /// The intersection which bars guard.
    site: Option<u32>,
}

/// Something only one train, or trains in one direction, may use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Lock {
    Switch(u32),
    Single(u32),
}

struct Stretch {
    lock: Lock,
    start: f64,
    end: f64,
}

/// A rail shape, ready to run on.
pub struct Track {
    pub shape: ShapeIx,
    pub path: RailPath,
    /// Greatest speed every [`GRID`] meters, slowing in time for each limit.
    pace: Vec<f64>,
    /// Whether trains run by sight, every [`GRID`] meters.
    street: Vec<bool>,
    signals: Vec<(f64, SignalIx)>,
    stretches: Vec<Stretch>,
    crossings: Vec<(f64, u32)>,
}

const GRID: f64 = 10.0;

impl Track {
    fn pace(&self, x: f64) -> f64 {
        let i = (x.max(0.0) / GRID) as usize;
        self.pace[i.min(self.pace.len() - 1)]
    }

    /// Single track under a train, and which way the train goes there.
    fn single(&self, x: f64, length: f64) -> Vec<(Lock, bool)> {
        let under =
            |s: &&Stretch| matches!(s.lock, Lock::Single(_)) && x > s.start && x - length < s.end;
        let stretches = self.stretches.iter().filter(under);
        stretches.map(|s| (s.lock, sense(self, s))).collect()
    }

    /// Where the front of a train stops for a platform at `stop`.  In the
    /// street, RTD's point is the front end of the platform, right before an
    /// intersection; elsewhere, trains center on the point.
    fn mark(&self, stop: f64, length: f64) -> f64 {
        let i = (stop.max(0.0) / GRID) as usize;
        if self.street[i.min(self.street.len() - 1)] {
            stop
        } else {
            stop + length / 2.0
        }
    }
}

struct Site {
    state: Crossing,
    since: f64,
    center: DVec2,
    warning: f64,
    /// Where cars wait: one body for each road that leads in.
    gates: Vec<Rect>,
    /// Where tracks meet roads.
    tracks: Vec<DVec2>,
    /// Pieces of the tracks around.
    rails: Vec<(DVec2, DVec2)>,
    z: f64,
    radius: f64,
    /// More than a driveway or an alley crosses.
    street: bool,
}

impl Site {
    fn meets(&self, hub: &Hub) -> bool {
        self.center.distance(hub.center) < 70.0 + hub.radius
    }

    /// Whether the tracks cross an arm's crosswalk, or the sidewalk within
    /// [`BESIDE`] of its ends.
    fn crosses_walk(&self, hub: &Hub, arm: usize) -> bool {
        let Some((p, q)) = hub.arms[arm].crosswalk else {
            return false;
        };
        let past = (q - p).normalize_or_zero() * BESIDE;
        let (p, q) = (p - past, q + past);
        let side = |a: DVec2, b: DVec2, c: DVec2| (b - a).perp_dot(c - a) > 0.0;
        self.rails
            .iter()
            .any(|&(a, b)| side(p, q, a) != side(p, q, b) && side(a, b, p) != side(a, b, q))
    }
}

/// A train at work.
pub struct Run {
    pub vehicle: VehicleIx,
    pub trip: usize,
    pub phase: Phase,
    pub track: Arc<Track>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Toward(usize),
    Serving(usize, f64),
    /// Lets everyone off at the end, and goes to the tail track.
    Ending(f64),
    Gone,
    Layover,
    /// Waits in a pocket track, out of the way of trains which go through.
    Holding,
}

/// Seconds before a trip when a train comes to the platform.
const READY: f64 = 100.0;

/// The [`VehicleId`] of a train, or [`PLAYER`].
type Who = u32;
const PLAYER: Who = u32::MAX;

/// A train on the track: scheduled, or the player's.
struct Presence {
    who: Who,
    track: Arc<Track>,
    /// Front coupler, length, and speed.
    x: f64,
    length: f64,
    speed: f64,
    /// Seconds until the train may leave its platform.
    waits: f64,
    /// Whether the train stands where its trip begins.
    rests: bool,
    /// Where the train next stops, in meters along the track.
    stop: f64,
}

pub struct Rail {
    graph: Arc<RailGraph>,
    posts: Vec<Post>,
    /// Signals on each directed edge.
    on: FxHashMap<u32, Vec<u32>>,
    single: FxHashMap<u32, u32>,
    contested: FxHashSet<u32>,
    /// Stops where trains go through.
    passed: FxHashSet<StopIx>,
    /// Sidings which no scheduled train runs through.
    pockets: Vec<u32>,
    pub tracks: FxHashMap<ShapeIx, Arc<Track>>,
    sites: Vec<Site>,
    /// Crossing by road node.
    by_node: FxHashMap<u32, u32>,
    crossings: Vec<Crossing>,
    signals: Vec<RailSignal>,
    ahead: Option<RailSignalAhead>,
    crossing_ahead: Option<CrossingAhead>,
    held: FxHashMap<Lock, Vec<(Who, bool)>>,
    /// Single track under scheduled trains too far away to simulate.
    distant: FxHashMap<VehicleIx, Vec<(Lock, bool)>>,
    trains: Vec<Presence>,
    /// When the player's train at a platform called the crossing beyond.
    called: Option<f64>,
}

fn length(points: &[[f32; 3]]) -> f64 {
    points.windows(2).map(|w| xy(w[0]).distance(xy(w[1]))).sum()
}

/// Directed edges of a shape: way, start, end, and the position on the edge
/// where the leg starts.
fn legs<'a>(
    rails: &'a RailGraph,
    shape: &'a rtd_core::network::Shape,
) -> impl Iterator<Item = (u32, f64, f64, f64)> + 'a {
    shape.legs.iter().enumerate().filter_map(|(i, l)| {
        let e = l.edge?;
        let (a, b) = (l.start as f64, l.end as f64);
        let lead = if i == 0 {
            (length(&rails.edges[e as usize].points) - (b - a)).max(0.0)
        } else {
            0.0
        };
        Some((way(e, l.forward), a, b, lead))
    })
}

/// A straight piece of track, and whether light rail uses the piece.
type Piece = (DVec2, DVec2, bool);

impl Rail {
    pub fn new(world: &World, schedule: &Schedule) -> Self {
        let graph = world.rails.clone();
        let net = &schedule.net;
        let mut out = Self {
            graph,
            posts: vec![],
            on: FxHashMap::default(),
            single: FxHashMap::default(),
            contested: FxHashSet::default(),
            passed: FxHashSet::default(),
            pockets: vec![],
            tracks: FxHashMap::default(),
            sites: vec![],
            by_node: FxHashMap::default(),
            crossings: vec![],
            signals: vec![],
            ahead: None,
            crossing_ahead: None,
            held: FxHashMap::default(),
            distant: FxHashMap::default(),
            called: None,
            trains: vec![],
        };
        let patterns: Vec<PatternIx> = (0..net.patterns.len() as u32)
            .map(PatternIx)
            .filter(|p| net.routes[net.patterns[p.ix()].route.ix()].mode != Mode::Bus)
            .collect();
        out.survey(net, &patterns);
        out.find_crossings(&world.roads, net, &patterns);
        out.post_signals(net, &patterns);
        out
    }

    pub fn clear(&mut self) {
        self.held.clear();
        self.distant.clear();
        self.trains.clear();
        for s in &mut self.sites {
            s.state.active = false;
            s.state.gates = 0.0;
            s.since = f64::NEG_INFINITY;
        }
    }

    /// Finds single track, and switches where ways join or part.
    fn survey(&mut self, net: &Network, patterns: &[PatternIx]) {
        let mut used: FxHashSet<u32> = FxHashSet::default();
        let mut pairs: FxHashMap<u32, FxHashSet<(u32, u32)>> = FxHashMap::default();
        for p in patterns {
            let shape = &net.shapes[net.patterns[p.ix()].shape.ix()];
            let ways: Vec<u32> = legs(&self.graph, shape).map(|l| l.0).collect();
            used.extend(&ways);
            for w in ways.windows(2) {
                let (a, b) = (&self.graph.edges[(w[0] / 2) as usize], w[1] / 2);
                let node = if w[0] % 2 == 1 { a.to } else { a.from };
                if self.graph.nodes[node.ix()].edges.len() > 2 {
                    let pair = (w[0] / 2, b);
                    let pair = (pair.0.min(pair.1), pair.0.max(pair.1));
                    pairs.entry(node.0).or_default().insert(pair);
                }
            }
        }
        self.contested = pairs
            .into_iter()
            .filter(|(_, p)| p.len() > 1)
            .map(|(n, _)| n)
            .collect();
        for p in patterns {
            let stops = &net.patterns[p.ix()].stops;
            let inner = stops.iter().skip(1).rev().skip(1);
            self.passed.extend(inner.map(|s| s.stop));
        }
        let idle = |e: &u32| {
            let edge = &self.graph.edges[*e as usize];
            let ends = [edge.from, edge.to].map(|n| self.graph.nodes[n.ix()].edges.len());
            edge.kind == RailKind::LightRail
                && !edge.yard
                && ends.iter().all(|n| *n > 1)
                && !used.contains(&(e * 2))
                && !used.contains(&(e * 2 + 1))
        };
        self.pockets = (0..self.graph.edges.len() as u32).filter(idle).collect();
        // Both directions share an edge on single track, or where the shapes
        // follow one of two tracks.  Only the former needs protection.
        let mut both: Vec<u32> = used
            .iter()
            .filter(|w| *w % 2 == 0 && used.contains(&(*w + 1)))
            .map(|w| w / 2)
            .collect();
        both.sort_unstable();
        let middle = |e: u32| {
            let l = Line::new(
                self.graph.edges[e as usize]
                    .points
                    .iter()
                    .map(|p| DVec3::from(p.map(f64::from))),
            );
            let (p, t) = l.at(l.len() / 2.0);
            (p.truncate(), t)
        };
        let mut cells: FxHashMap<(i32, i32), Vec<u32>> = FxHashMap::default();
        let cell = |p: DVec2| ((p.x / 50.0).floor() as i32, (p.y / 50.0).floor() as i32);
        for (i, e) in self.graph.edges.iter().enumerate() {
            for w in e.points.windows(2) {
                let (a, b) = (xy(w[0]), xy(w[1]));
                let n = (a.distance(b) / 25.0).ceil().max(1.0) as usize;
                for k in 0..=n {
                    let v = cells
                        .entry(cell(a.lerp(b, k as f64 / n as f64)))
                        .or_default();
                    if v.last() != Some(&(i as u32)) {
                        v.push(i as u32);
                    }
                }
            }
        }
        both.retain(|&e| {
            let (p, t) = middle(e);
            let c = cell(p);
            let kind = self.graph.edges[e as usize].kind;
            let beside = (c.0 - 1..=c.0 + 1)
                .flat_map(|x| (c.1 - 1..=c.1 + 1).map(move |y| (x, y)))
                .filter_map(|c| cells.get(&c))
                .flatten()
                .filter(|&&o| o != e && self.graph.edges[o as usize].kind == kind)
                .any(|&o| {
                    self.graph.edges[o as usize].points.windows(2).any(|w| {
                        let (a, d) = (xy(w[0]), xy(w[1]) - xy(w[0]));
                        let f = (p - a).dot(d) / d.length_squared().max(1e-9);
                        let q = a + d * f.clamp(0.0, 1.0);
                        let gap = q.distance(p);
                        gap > 1.5
                            && gap < 9.0
                            && d.normalize_or_zero().dot(t).abs() > 0.9
                            && (q - p).dot(t).abs() < 2.0
                    })
                });
            !beside
        });
        // Join touching edges into stretches.
        let set: FxHashSet<u32> = both.iter().copied().collect();
        for &e in &both {
            if self.single.contains_key(&e) {
                continue;
            }
            let mut stack = vec![e];
            while let Some(k) = stack.pop() {
                if self.single.insert(k, e).is_some() {
                    continue;
                }
                let edge = &self.graph.edges[k as usize];
                for n in [edge.from, edge.to] {
                    for o in &self.graph.nodes[n.ix()].edges {
                        if set.contains(&o.0) && !self.single.contains_key(&o.0) {
                            stack.push(o.0);
                        }
                    }
                }
            }
        }
    }

    fn post_signals(&mut self, net: &Network, patterns: &[PatternIx]) {
        for p in patterns {
            let pattern = &net.patterns[p.ix()];
            let shape = &net.shapes[pattern.shape.ix()];
            let commuter = net.routes[pattern.route.ix()].mode == Mode::CommuterRail;
            let ways: Vec<_> = legs(&self.graph, shape).collect();
            let whole = shape.dist.last().copied().unwrap_or(0.0) as f64;
            let street = |d: f64| {
                let way = ways.iter().find(|w| w.1 <= d && d < w.2);
                way.is_some_and(|w| {
                    let p = rtd_schedule::along(shape, d).0.truncate();
                    by_sight(&self.graph.edges[(w.0 / 2) as usize], p)
                })
            };
            let bars: Vec<(f64, u32)> = self
                .crossed(shape)
                .into_iter()
                .map(|(d, k)| (d, k, &self.sites[k as usize]))
                .filter(|(d, _, s)| s.street && !s.state.gated && street(*d))
                .map(|(d, k, s)| {
                    let line = d - s.radius;
                    let stops = pattern.stops.iter().map(|s| f64::from(s.dist));
                    let stop = stops
                        .filter(|s| *s < line)
                        .fold(f64::NEG_INFINITY, f64::max);
                    ((line - BARS).max(stop + PAST_MARK).max(1.0), k)
                })
                .collect();
            // Bars do the work of wayside signals along the streets.
            let barred = |d: f64| street(d) && bars.iter().any(|b| (b.0 - d).abs() < 250.0);
            let mut wanted: Vec<(f64, RailSignalKind)> = Vec::new();
            for s in &pattern.stops[..pattern.stops.len() - 1] {
                let d = s.dist as f64 + 12.0;
                if !barred(d) {
                    wanted.push((d, RailSignalKind::Wayside));
                }
            }
            // Before a junction's first switch, and before single track.
            let mut last = f64::NEG_INFINITY;
            for w in ways.windows(2) {
                let (a, b) = (w[0].0 / 2, w[1].0 / 2);
                let edge = &self.graph.edges[a as usize];
                let node = if w[0].0 % 2 == 1 { edge.to } else { edge.from };
                let enters = !self.single.contains_key(&a) && self.single.contains_key(&b);
                if self.contested.contains(&node.0) && !barred(w[0].2 - 1.0) || enters {
                    if w[0].2 - last > 150.0 {
                        wanted.push((w[0].2 - 35.0, RailSignalKind::Wayside));
                    }
                    last = w[0].2;
                }
            }
            wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
            let barred: Vec<bool> = (0..=(whole / GRID) as usize)
                .map(|i| barred(i as f64 * GRID))
                .collect();
            let mut have = self.along(&ways);
            for (d, k) in bars {
                if have.iter().all(|h| (h.0 - d).abs() > 10.0) {
                    self.post(shape, *p, &ways, d, RailSignalKind::Street, Some(k));
                    have = self.along(&ways);
                }
            }
            for (d, kind) in wanted {
                if d > 0.0 && d < whole && have.iter().all(|h| (h.0 - d).abs() > 60.0) {
                    self.post(shape, *p, &ways, d, kind, None);
                    have = self.along(&ways);
                }
            }
            let (spacing, kind) = if commuter {
                (COMMUTER_SPACING, RailSignalKind::Cab)
            } else {
                (LIGHT_SPACING, RailSignalKind::Wayside)
            };
            let marks: Vec<f64> = std::iter::once(0.0)
                .chain(have.iter().map(|h| h.0))
                .chain([whole])
                .collect();
            for w in marks.windows(2) {
                let n = ((w[1] - w[0]) / spacing).round() as usize;
                for k in 1..n {
                    let d = w[0] + (w[1] - w[0]) * k as f64 / n as f64;
                    if !barred[(d / GRID) as usize] {
                        self.post(shape, *p, &ways, d, kind, None);
                    }
                }
            }
        }
    }

    fn post(
        &mut self,
        shape: &rtd_core::network::Shape,
        pattern: PatternIx,
        ways: &[(u32, f64, f64, f64)],
        d: f64,
        kind: RailSignalKind,
        site: Option<u32>,
    ) {
        let Some(w) = ways.iter().find(|w| w.1 <= d && d < w.2) else {
            return;
        };
        let (position, heading) = rtd_schedule::along(shape, d);
        self.on
            .entry(w.0)
            .or_default()
            .push(self.posts.len() as u32);
        self.posts.push(Post {
            way: w.0,
            at: w.3 + d - w.1,
            kind,
            position,
            heading,
            sample: pattern,
            site,
        });
    }

    /// Signals along a shape's directed edges.
    fn along(&self, ways: &[(u32, f64, f64, f64)]) -> Vec<(f64, SignalIx)> {
        let mut out = Vec::new();
        for &(w, start, end, lead) in ways {
            for &p in self.on.get(&w).into_iter().flatten() {
                let post = &self.posts[p as usize];
                debug_assert_eq!(post.way, w);
                let d = start + post.at - lead;
                if d >= start && d <= end {
                    out.push((d, SignalIx(p)));
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }

    fn find_crossings(&mut self, roads: &RoadGraph, net: &Network, patterns: &[PatternIx]) {
        // Rails which trains use, by cell.
        let cell = |p: DVec2| ((p.x / 30.0).floor() as i32, (p.y / 30.0).floor() as i32);
        let mut rails: FxHashMap<(i32, i32), Vec<Piece>> = FxHashMap::default();
        let mut seen: FxHashSet<u32> = FxHashSet::default();
        for p in patterns {
            let shape = &net.shapes[net.patterns[p.ix()].shape.ix()];
            for l in &shape.legs {
                let Some(e) = l.edge else { continue };
                if !seen.insert(e) {
                    continue;
                }
                let edge = &self.graph.edges[e as usize];
                let light = edge.kind == RailKind::LightRail;
                for w in edge.points.windows(2) {
                    let (a, b) = (xy(w[0]), xy(w[1]));
                    let n = (a.distance(b) / 15.0).ceil().max(1.0) as usize;
                    let mut last = None;
                    for k in 0..=n {
                        let c = cell(a.lerp(b, k as f64 / n as f64));
                        if last != Some(c) {
                            rails.entry(c).or_default().push((a, b, light));
                            last = Some(c);
                        }
                    }
                }
            }
        }
        let close = |p: DVec2| {
            let c = cell(p);
            (c.0 - 1..=c.0 + 1)
                .flat_map(|x| (c.1 - 1..=c.1 + 1).map(move |y| (x, y)))
                .filter_map(|c| rails.get(&c))
                .flatten()
                .filter(|(a, b, _)| apart(p, (*a, *b)) < 3.0)
                .map(|r| r.2)
                .next()
        };
        let mut nodes: Vec<(u32, DVec2, bool, Option<bool>)> = roads
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                let Control::RailCrossing { gated } = n.control else {
                    return None;
                };
                let p = xy(n.pos);
                Some((i as u32, p, gated, close(p)))
            })
            .collect();
        nodes.sort_by_key(|n| n.3.is_none());
        // Tracks side by side make one crossing.
        for (i, p, gated, light) in nodes {
            let site = self
                .sites
                .iter()
                .position(|s| s.center.distance(p) < 26.0 + s.radius);
            match (site, light) {
                (Some(k), _) => {
                    self.by_node.insert(i, k as u32);
                    let s = &mut self.sites[k];
                    s.state.gated |= gated;
                    s.radius = s.radius.max(s.center.distance(p));
                    s.tracks.push(p);
                }
                // Freight tracks alone never see a train here.
                (None, None) => {}
                (None, Some(light)) => {
                    let id = self.sites.len() as u32;
                    self.by_node.insert(i, id);
                    let z = roads.nodes[i as usize].pos[2] as f64;
                    self.sites.push(Site {
                        state: Crossing {
                            id,
                            position: p.extend(z),
                            gated,
                            active: false,
                            bell: false,
                            gates: 0.0,
                            occupied: false,
                            since: 0.0,
                        },
                        since: f64::NEG_INFINITY,
                        center: p,
                        warning: if light {
                            LIGHT_WARNING
                        } else {
                            COMMUTER_WARNING
                        },
                        gates: vec![],
                        tracks: vec![p],
                        rails: vec![],
                        z,
                        radius: 0.0,
                        street: false,
                    });
                }
            }
        }
        for s in &mut self.sites {
            let c = cell(s.center);
            let mut near: Vec<(DVec2, DVec2)> = (c.0 - 2..=c.0 + 2)
                .flat_map(|x| (c.1 - 2..=c.1 + 2).map(move |y| (x, y)))
                .filter_map(|c| rails.get(&c))
                .flatten()
                .map(|r| (r.0, r.1))
                .collect();
            near.sort_by(|a, b| {
                let key = |r: &(DVec2, DVec2)| [r.0.x, r.0.y, r.1.x, r.1.y];
                key(a).partial_cmp(&key(b)).expect("no NaN")
            });
            near.dedup();
            s.rails = near;
        }
        for (&node, &site) in &self.by_node {
            use RoadClass::{Alley, ParkingAisle, Service};
            self.sites[site as usize].street |= roads.nodes[node as usize].edges.iter().any(|e| {
                let class = roads.edges[e.ix()].class;
                drivable(class) && !matches!(class, Service | Alley | ParkingAisle)
            });
        }
        // A gate stands on every road that leads out of the crossing.
        for (&node, &site) in &self.by_node {
            for &e in &roads.nodes[node as usize].edges {
                let edge = &roads.edges[e.ix()];
                if !drivable(edge.class) {
                    continue;
                }
                let away = edge.from.0 == node;
                let other = if away { edge.to } else { edge.from };
                if self.by_node.contains_key(&other.0) {
                    continue;
                }
                let line = Line::new(edge.points.iter().map(|p| DVec3::from(p.map(f64::from))));
                let whole = line.len();
                let half = DVec2::new((edge.width() as f64 / 2.0).max(3.0), 0.15);
                let gate = |back: f64| {
                    let on = back.min(whole);
                    let (p, t) = line.at(if away { on } else { whole - on });
                    let inward = if away { -t } else { t };
                    Rect {
                        center: p.truncate() - inward * (back - on),
                        axis: -inward.perp(),
                        half,
                    }
                };
                // Farther back where the track curves toward the road.
                let site = &mut self.sites[site as usize];
                let free = |g: &Rect| {
                    [-1.0, -0.5, 0.0, 0.5, 1.0].iter().all(|f| {
                        let p = g.center + g.axis * half.x * *f;
                        site.rails.iter().all(|r| apart(p, *r) > 3.0)
                    })
                };
                let near = 6.5f64.min(whole * 0.9);
                let place = (0..40)
                    .map(|i| gate(near + f64::from(i) * 0.5))
                    .find(free)
                    .unwrap_or_else(|| gate(near));
                site.gates.push(place);
            }
        }
        for s in &mut self.sites {
            s.gates.sort_by(|a, b| {
                a.center
                    .x
                    .total_cmp(&b.center.x)
                    .then(a.center.y.total_cmp(&b.center.y))
            });
        }
    }

    /// Crossings along a shape, by the distance of each.
    fn crossed(&self, shape: &rtd_core::network::Shape) -> Vec<(f64, u32)> {
        let mut crossings: Vec<(f64, u32)> = Vec::new();
        for (k, s) in self.sites.iter().enumerate() {
            let mut best: Option<(f64, f64)> = None;
            let hit = shape.path.windows(2).enumerate().filter_map(|(i, w)| {
                let (a, d) = (xy(w[0]), xy(w[1]) - xy(w[0]));
                let f = ((s.center - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
                let gap = (a + d * f).distance(s.center);
                let span = (shape.dist[i + 1] - shape.dist[i]) as f64;
                (gap < s.radius + 8.0).then_some((gap, shape.dist[i] as f64 + span * f))
            });
            for h in hit {
                if best.is_none_or(|b| h.0 < b.0) {
                    best = Some(h);
                }
            }
            if let Some((_, d)) = best {
                crossings.push((d, k as u32));
            }
        }
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        crossings
    }

    pub fn track(&mut self, schedule: &Schedule, p: PatternIx) -> Arc<Track> {
        let net = &schedule.net;
        let ix = net.patterns[p.ix()].shape;
        if let Some(t) = self.tracks.get(&ix) {
            return t.clone();
        }
        let shape = &net.shapes[ix.ix()];
        let path = RailPath::from_shape(&self.graph, shape);
        let ways: Vec<_> = legs(&self.graph, shape).collect();
        let mut stretches: Vec<Stretch> = Vec::new();
        for (i, w) in ways.iter().enumerate() {
            if let Some(&id) = self.single.get(&(w.0 / 2)) {
                let lock = Lock::Single(id);
                match stretches.iter_mut().rev().find(|s| s.lock == lock) {
                    Some(s) => s.end = w.2,
                    None => stretches.push(Stretch {
                        lock,
                        start: w.1,
                        end: w.2,
                    }),
                }
            }
            if i + 1 < ways.len() {
                let edge = &self.graph.edges[(w.0 / 2) as usize];
                let node = if w.0 % 2 == 1 { edge.to } else { edge.from };
                if self.contested.contains(&node.0) {
                    stretches.push(Stretch {
                        lock: Lock::Switch(node.0),
                        start: w.2 - 15.0,
                        end: w.2 + 25.0,
                    });
                }
            }
        }
        stretches.sort_by(|a, b| a.start.total_cmp(&b.start));

        let commuter = net.routes[net.patterns[p.ix()].route.ix()].mode == Mode::CommuterRail;
        let cells = (path.length / GRID).ceil() as usize + 1;
        let zones = schedule.speed_zones(p);
        let mut pace: Vec<f64> = (0..cells)
            .map(|i| {
                let d = i as f64 * GRID;
                let edge = path.edge_at(d).map(|e| &self.graph.edges[e.ix()]);
                let posted = zones
                    .iter()
                    .filter(|z| z.start <= d && d <= z.end)
                    .map(|z| z.speed)
                    .fold(f64::INFINITY, f64::min);
                let tagged = edge
                    .and_then(|e| e.speed_limit)
                    .map_or(if commuter { 35.3 } else { 24.6 }, f64::from);
                let limit = if posted.is_finite() { posted } else { tagged };
                let at = path.at(d);
                let side = 0.75 + 9.8 * at.cant.sin().abs();
                let curve = (side / at.curvature.abs().max(1e-6)).sqrt();
                let sight = edge
                    .filter(|e| by_sight(e, at.pos.truncate()))
                    .map_or(f64::INFINITY, |_| sight_speed(at.curvature));
                limit.min(curve.max(4.4)).min(sight)
            })
            .collect();
        for i in (0..pace.len() - 1).rev() {
            let reach = (pace[i + 1] * pace[i + 1] + 2.0 * 0.7 * GRID).sqrt();
            pace[i] = pace[i].min(reach);
        }
        let street = (0..cells)
            .map(|i| {
                let d = i as f64 * GRID;
                let edge = path.edge_at(d).map(|e| &self.graph.edges[e.ix()]);
                edge.is_some_and(|e| by_sight(e, path.at(d).pos.truncate()))
            })
            .collect();
        let crossings = self.crossed(shape);
        let track = Arc::new(Track {
            shape: ix,
            signals: self.along(&ways),
            path,
            pace,
            street,
            stretches,
            crossings,
        });
        self.tracks.insert(ix, track.clone());
        track
    }

    /// The longest pocket track beside a station, if a train fits.
    fn pocket(&mut self, station: DVec3, train: f64) -> Option<Arc<Track>> {
        let graph = &self.graph;
        let near = self.pockets.iter().filter_map(|&e| {
            let points = &graph.edges[e as usize].points;
            let gap = |p: &[f32; 3]| xy(*p).distance(station.truncate());
            let away = points.iter().map(gap).fold(f64::INFINITY, f64::min);
            let long = length(points);
            (away < 900.0 && long > train + 10.0).then_some((long, e))
        });
        let (_, e) = near.max_by(|a, b| a.0.total_cmp(&b.0))?;
        // No scheduled shape has such a number.
        let ix = ShapeIx(u32::MAX - e);
        if let Some(t) = self.tracks.get(&ix) {
            return Some(t.clone());
        }
        let path = graph.edges[e as usize].points.clone();
        let mut dist = vec![0.0];
        for w in path.windows(2) {
            dist.push(dist[dist.len() - 1] + xy(w[0]).distance(xy(w[1])) as f32);
        }
        let end = dist[dist.len() - 1];
        let shape = Shape {
            id: String::new(),
            path,
            dist,
            legs: vec![PathLeg {
                edge: Some(e),
                forward: true,
                start: 0.0,
                end,
            }],
            swings: vec![],
        };
        let track = Arc::new(Track {
            shape: ix,
            path: RailPath::from_shape(graph, &shape),
            pace: vec![0.0],
            street: vec![false],
            signals: vec![],
            stretches: vec![],
            crossings: vec![],
        });
        self.tracks.insert(ix, track.clone());
        Some(track)
    }

    /// Whether a vehicle stands on the tracks while a train comes.
    pub fn endangers(&self, v: &Vehicle) -> bool {
        self.on_tracks(&v.sections, |c| c.active)
    }

    /// Whether part of a vehicle is over the tracks of a gated crossing.
    pub(crate) fn covers(&self, body: &[Section]) -> bool {
        self.on_tracks(body, |c| c.gated)
    }

    /// Whether a train at a gated crossing would touch a bumper here.
    pub(crate) fn beside_tracks(&self, p: DVec3) -> bool {
        let q = p.truncate();
        self.sites.iter().filter(|s| s.state.gated).any(|s| {
            s.center.distance(q) < 35.0 + s.radius
                && (p.z - s.z).abs() < 3.0
                && s.rails.iter().any(|r| apart(q, *r) < 3.2)
        })
    }

    fn on_tracks(&self, body: &[Section], which: impl Fn(&Crossing) -> bool) -> bool {
        /// Half of a train's width, and some room.
        const SIDE: f64 = 2.2;
        self.crossings.iter().filter(|c| which(c)).any(|c| {
            let s = &self.sites[c.id as usize];
            let near = 65.0 + s.radius;
            body.iter().any(|b| {
                let r = b.rect();
                s.center.distance_squared(r.center) < near * near
                    && (b.pose.position.z - s.z).abs() < 3.0
                    && s.rails.iter().any(|&(a, b)| {
                        let n = (a.distance(b) / 1.5).ceil().max(1.0) as usize;
                        (0..=n).any(|i| r.contains(a.lerp(b, i as f64 / n as f64), SIDE))
                    })
            })
        })
    }

    /// The crossings, for the ways through intersections.
    pub(crate) fn level_tracks(&self) -> Vec<LevelTracks> {
        let sites = self.sites.iter().enumerate();
        sites
            .map(|(i, s)| LevelTracks {
                site: i as u32,
                gated: s.state.gated,
                center: s.center,
                z: s.z,
                rails: s.rails.clone(),
            })
            .collect()
    }

    /// Meters from a point to the far side of a crossing's last track.
    pub(crate) fn crossing_end(&self, k: u32, from: DVec2, heading: DVec2) -> f64 {
        let s = &self.sites[k as usize];
        let nodes = (s.tracks.iter())
            .map(|p| *p - from)
            .filter(|d| d.perp_dot(heading).abs() < 12.0);
        // Tracks at an angle reach farther along the lane than along the
        // middle of the road.
        let rails = s.rails.iter().flat_map(|&(a, b)| {
            let n = (a.distance(b) / 1.5).ceil().max(1.0) as usize;
            (0..=n)
                .map(move |i| a.lerp(b, i as f64 / n as f64))
                .filter(|p| p.distance(s.center) < s.radius + 15.0)
                .map(|p| p - from)
                .filter(|d| d.perp_dot(heading).abs() < 1.5)
        });
        nodes
            .chain(rails)
            .map(|d| d.dot(heading) + 4.0)
            .fold(0.0, f64::max)
    }

    /// Whether trains keep each move through an intersection closed.
    pub fn held(&self, hub: &Hub) -> Vec<bool> {
        let near: Vec<&Site> = self
            .sites
            .iter()
            .filter(|s| s.state.active && s.meets(hub))
            .collect();
        if near.is_empty() {
            return vec![];
        }
        hub.moves
            .iter()
            .map(|m| {
                let a = &hub.arms[m.to as usize];
                let shut = |t: u32| self.sites[t as usize].state.active;
                m.tracks.iter().any(|t| shut(t.0))
                    || m.rails.iter().any(|&t| shut(t))
                    || near.iter().any(|s| {
                        let d = s.center - hub.center;
                        a.dir.dot(d.normalize_or_zero()) > 0.85
                    })
            })
            .collect()
    }

    /// Whether trains keep the crosswalk of each arm closed.
    pub fn held_walks(&self, hub: &Hub) -> Vec<bool> {
        let near: Vec<&Site> = self
            .sites
            .iter()
            .filter(|s| s.state.active && s.meets(hub))
            .collect();
        if near.is_empty() {
            return vec![];
        }
        let shut = |arm: usize| near.iter().any(|s| s.crosses_walk(hub, arm));
        (0..hub.arms.len()).map(shut).collect()
    }

    fn free(&self, lock: Lock, who: Option<Who>, forward: bool) -> bool {
        self.held.get(&lock).is_none_or(|h| {
            h.iter()
                .all(|(o, f)| Some(*o) == who || matches!(lock, Lock::Single(_)) && *f == forward)
        })
    }

    /// Whether a train too far away to simulate comes the other way on single
    /// track.  Whoever has the lock keeps a clear signal.
    fn expects(&self, lock: Lock, who: Option<Who>, forward: bool) -> bool {
        let has = |h: &Vec<(Who, bool)>| h.iter().any(|(o, _)| Some(*o) == who);
        let mut distant = self.distant.values().flatten();
        !self.held.get(&lock).is_some_and(has) && distant.any(|&(l, f)| l == lock && f != forward)
    }

    /// Whether a train may enter a stretch: the lock is free, and nobody comes
    /// or stands head-on past single track.
    fn open(&self, track: &Track, s: &Stretch, who: Option<Who>) -> bool {
        const PAST: f64 = 400.0;
        // Of two trains which both wait to go, one must yield: the one which can
        // still go elsewhere, not the one at the end of the line.
        let rank = |t: &Presence| (t.x > t.length + 50.0, PLAYER - t.who);
        let me = self.trains.iter().find(|t| Some(t.who) == who).map(rank);
        let first = |t: &Presence| t.waits > 0.0 || me.is_none_or(|me| rank(t) < me);
        let ahead =
            |t: &Presence| Some(t.who) != who && first(t) && faces(t, track, s.end, s.end + PAST);
        let way = sense(track, s);
        self.free(s.lock, who, way)
            && !self.expects(s.lock, who, way)
            && (matches!(s.lock, Lock::Switch(_)) || !self.trains.iter().any(ahead))
    }

    /// Whether a train stands in the player's way head-on, and no signal can
    /// help, because one of the two rests at a terminal.
    fn meets_player(&self, t: &Presence) -> bool {
        /// Far enough to come and go out of sight.
        const CLEAR: f64 = 2500.0;
        let players = self.trains.iter().filter(|p| p.who == PLAYER);
        let mut stuck = players.filter(|p| t.rests || p.rests);
        stuck.any(|p| faces(t, &p.track, p.x, p.x + CLEAR))
    }
}

/// Whether a shape runs along a stretch in the direction of its first edge.
/// Any consistent choice works.
fn sense(track: &Track, s: &Stretch) -> bool {
    let (a, b) = (track.path.at(s.start).pos, track.path.at(s.end).pos);
    (a.x, a.y) < (b.x, b.y)
}

/// Seconds for a train to cover a distance.
fn arrival(track: &Track, x: f64, speed: f64, to: f64) -> f64 {
    let (mut d, mut v, mut t) = (x, speed, 0.0);
    while d < to && t < 120.0 {
        let step: f64 = 20.0_f64.min(to - d).max(0.5);
        let next = (v * v + 2.0 * 0.9 * step)
            .sqrt()
            .min(track.pace(d + step))
            .max(2.0);
        t += step / ((v + next) / 2.0).max(1.0);
        v = next;
        d += step;
    }
    t
}

impl Traffic {
    /// Grade crossings within about 1 km.
    pub fn crossings(&self) -> &[Crossing] {
        &self.rail.crossings
    }

    /// Rail signals within about 1 km.
    pub fn rail_signals(&self) -> &[RailSignal] {
        &self.rail.signals
    }

    /// The next signal on the track of the player's train.
    pub fn rail_signal_ahead(&self) -> Option<RailSignalAhead> {
        self.rail.ahead
    }

    /// Who holds the next signal against the player's train, for debugging.
    pub fn explain_signal(&self) -> Option<String> {
        let t = self.rail.trains.iter().find(|t| t.who == PLAYER)?;
        let k = t.track.signals.partition_point(|s| s.0 < t.x);
        let from = t.track.signals.get(k)?.0;
        let to = t
            .track
            .signals
            .get(k + 1)
            .map_or(t.track.path.length, |s| s.0);
        let locks: Vec<_> = t
            .track
            .stretches
            .iter()
            .filter(|s| s.start < to && s.end > from && s.start >= from - 60.0)
            .map(|s| (s.lock, sense(&t.track, s), self.rail.held.get(&s.lock)))
            .collect();
        let trains: Vec<_> = self
            .rail
            .trains
            .iter()
            .filter(|o| o.who != PLAYER)
            .map(|o| {
                let there = occupies(o, &t.track, from, to);
                let why = self.explain(VehicleId(o.who));
                (o.who, there, o.x, o.speed, o.waits, why)
            })
            .collect();
        let distant = &self.rail.distant;
        Some(format!(
            "{from:.0} to {to:.0}: {locks:?}; {trains:?}; distant {distant:?}"
        ))
    }

    /// The next grade crossing on the way of the player's bus or train, within
    /// 600 m.
    pub fn crossing_ahead(&self) -> Option<(CrossingAhead, &Crossing)> {
        let a = self.rail.crossing_ahead?;
        Some((a, &self.rail.sites[a.crossing as usize].state))
    }

    pub(crate) fn manage_rail(&mut self) {
        if self.rail.trains.is_empty() {
            // The player's train is there first.
            self.list_trains();
            self.run_locks();
        }
        self.enter_trains();
        self.list_trains();
        self.run_locks();
        self.run_crossings();
        self.show_signals();
    }

    fn enter_trains(&mut self) {
        let day = self.day.clone();
        let center = self.focus.truncate();
        let farther = self.config.trains;
        for i in 0..self.vehicles.len() {
            let Role::Train(run) = &self.drivers[i].role else {
                continue;
            };
            let v = run.vehicle;
            let far = self.vehicles[i].front().truncate().distance(center) > LEAVE + farther;
            let d = &self.drivers[i];
            // The map has one track where a terminal has two, so whoever lays
            // over makes room for the player.
            let trains = &self.rail.trains;
            let me = self.vehicles[i].id.0;
            let in_way = run.phase == Phase::Layover
                && (trains.iter().any(|t| {
                    let tail = d.x - self.vehicles[i].length();
                    t.who == PLAYER && occupies(t, &run.track, tail - 30.0, d.x + 30.0)
                }) || (trains.iter()).any(|t| t.who == me && self.rail.meets_player(t)));
            let taken = self.players(v) || in_way;
            if (far || taken || run.phase == Phase::Gone) && !self.drivers[i].leaving {
                self.drivers[i].leaving = true;
                if taken {
                    self.vehicles[i].presence = 0.0;
                }
                let late = self.vehicles[i].service.as_ref().map_or(0.0, |s| s.late);
                self.fleets[RTD].left(&day, v, self.time, late);
            }
        }
        let (part, parts) = if self.opening() {
            (0, 1)
        } else {
            ((self.time / DT).round() as i64 as u32 % 10, 10)
        };
        for v in (part..day.vehicles.len() as u32).step_by(parts as usize) {
            let v = VehicleIx(v);
            let vehicle = day.vehicle(v);
            self.rail.distant.remove(&v);
            if vehicle.mode == Mode::Bus
                || self.fleets[RTD].active.contains_key(&v)
                || self.players(v)
                || (vehicle.pull_out().0 as f64) > self.time
                || (vehicle.pull_in().0 as f64) < self.time - 1800.0
            {
                continue;
            }
            let Some((ghost, late)) = self.fleets[RTD].ghost(&day, v, self.time) else {
                continue;
            };
            if ghost.pos.truncate().distance(center) < ENTER + farther {
                self.enter_train(&day, &ghost, late);
            }
            if let LegKind::Trip(k) = ghost.leg
                && !self.fleets[RTD].active.contains_key(&v)
            {
                let pattern = day.schedule.net.trips[vehicle.trips[k as usize].ix()].pattern;
                let track = self.rail.track(&day.schedule, pattern);
                let under = track.single(ghost.dist, LONGEST);
                if !under.is_empty() {
                    self.rail.distant.insert(v, under);
                }
            }
        }
    }

    fn enter_train(&mut self, day: &Arc<Day>, ghost: &Placement, late: f64) {
        let v = ghost.vehicle;
        let vehicle = day.vehicle(v);
        let (k, mut phase) = match ghost.leg {
            LegKind::Trip(k) if ghost.at_stop => (
                k,
                Phase::Serving(ghost.next_stop as usize, self.time + 10.0),
            ),
            LegKind::Trip(k) => (k, Phase::Toward(ghost.next_stop as usize)),
            LegKind::Layover(k) => (k, Phase::Layover),
            LegKind::Unload(k) => (k, Phase::Ending(self.time + 20.0)),
            _ => return,
        };
        let net = &day.schedule.net;
        let pattern = net.trips[vehicle.trips[k as usize].ix()].pattern;
        let mut track = self.rail.track(&day.schedule, pattern);
        let spec = vehicle
            .equipment
            .spec
            .map(|s| &day.schedule.curated.specs[s.0 as usize]);
        let (car, width, height) = spec.map_or((24.5, 2.65, 3.9), |s| {
            (s.length as f64, s.width as f64, s.height as f64)
        });
        let cars = vehicle.equipment.fleet_numbers.len().clamp(1, 4);
        let whole = car * cars as f64;
        let mut x = if ghost.at_stop || phase == Phase::Layover {
            track.mark(ghost.dist, whole)
        } else {
            ghost.dist
        };
        let start = day.timeline(v, k as usize).start().0 as f64;
        let gate = net.patterns[pattern.ix()].stops[0].stop;
        if phase == Phase::Layover && start - self.time > READY && self.rail.passed.contains(&gate)
        {
            let Some(pocket) = self.rail.pocket(ghost.pos, whole) else {
                return;
            };
            x = (pocket.path.length + whole) / 2.0;
            (track, phase) = (pocket, Phase::Holding);
        }
        let rests = matches!(phase, Phase::Layover | Phase::Serving(0, _));
        let here = Presence {
            who: vehicle.block.0,
            track: track.clone(),
            x,
            length: whole,
            speed: 0.0,
            waits: 0.0,
            rests,
            stop: x,
        };
        if self.rail.meets_player(&here) {
            return;
        }
        // Never enter head-on to a train on single track.
        let under = track.single(x, whole);
        if under.iter().any(|&(l, way)| !self.rail.free(l, None, way)) {
            return;
        }
        // Never enter inside another train.
        let clash = self
            .rail
            .trains
            .iter()
            .any(|t| occupies(t, &track, x - whole - 30.0, x + 30.0));
        let at = track.path.at(x);
        let body = chain(
            &vec![car; cars],
            width,
            height,
            at.pos,
            at.tangent.truncate().to_angle(),
        );
        let hit = body.iter().any(|s| {
            self.vehicles
                .iter()
                .filter(|o| o.kind == Kind::Train)
                .flat_map(|o| &o.sections)
                .any(|o| o.rect().overlap(&s.rect()) > -0.5)
        });
        if (clash || hit) && !self.opening() || hit {
            return;
        }
        let mut rng = self.rng((2u8, vehicle.block.0, vehicle.shift));
        let id = self.fresh_id();
        let speed = if matches!(phase, Phase::Toward(_)) {
            ghost.speed.min(track.pace(x))
        } else {
            0.0
        };
        let mut out = Vehicle {
            id,
            kind: Kind::Train,
            look: rng.random(),
            sections: body,
            speed,
            acceleration: 0.0,
            odometer: 0.0,
            lights: Lights {
                head: true,
                interior: true,
                ..Lights::default()
            },
            doors: 0.0,
            activity: Activity::Driving,
            horn: false,
            presence: if self.opening() { 1.0 } else { 0.0 },
            visitor: None,
            service: Some(Service {
                vehicle: v,
                trip: k as usize,
                on_trip: matches!(ghost.leg, LegKind::Trip(_)),
                spec: vehicle.equipment.spec,
                fleet_numbers: vehicle.equipment.fleet_numbers.clone(),
                next_stop: ghost.next_stop as usize,
                dist: ghost.dist,
                late,
            }),
        };
        self.fleets[RTD].active.insert(v, id);
        for (lock, way) in under {
            self.rail.held.entry(lock).or_default().push((id.0, way));
        }
        pose(&mut out, &track, x);
        for s in &mut out.sections {
            s.previous = s.pose;
        }
        self.vehicles.push(out);
        let temper = Temper {
            pace: rng.random_range(0.93..1.0),
            headway: 3.0,
            standoff: 8.0,
            accel: 1.0,
            brake: 1.0,
            lateral: 1.0,
            margin: 0.0,
            careless: false,
            react: 0.0,
            courtesy: 0.0,
        };
        let role = Role::Train(Box::new(Run {
            vehicle: v,
            trip: k as usize,
            phase,
            track,
        }));
        self.drivers
            .push(Driver::new(Course::default(), x, 0.0, temper, rng, role));
    }

    fn list_trains(&mut self) {
        self.rail.trains.clear();
        for (v, d) in self.vehicles.iter().zip(&self.drivers) {
            let Role::Train(run) = &d.role else { continue };
            if d.leaving {
                continue;
            }
            let line = self.day.timeline(run.vehicle, run.trip);
            let stops = &line.pattern.stops;
            let (waits, k) = match run.phase {
                Phase::Toward(k) => (0.0, k),
                Phase::Serving(k, until) => {
                    let due = line.departure(k).0 as f64;
                    ((until.max(due) - self.time).max(0.0) + 3.0, k + 1)
                }
                Phase::Layover => (line.start().0 as f64 - self.time + 5.0, 1),
                Phase::Ending(_) | Phase::Gone | Phase::Holding => (f64::INFINITY, stops.len()),
            };
            self.rail.trains.push(Presence {
                who: v.id.0,
                track: run.track.clone(),
                x: d.x,
                length: v.length(),
                speed: v.speed,
                waits,
                rests: matches!(run.phase, Phase::Layover | Phase::Serving(0, _)),
                stop: stops
                    .get(k)
                    .map_or(f64::INFINITY, |s| run.track.mark(s.dist.into(), v.length())),
            });
        }
        let day = self.day.clone();
        if let Some(p) = &self.player
            && p.kind == PlayerKind::Train
            && let (Some((v, trip)), Some(dist)) = (p.trip, p.dist)
        {
            let line = day.timeline(v, trip);
            let ix = day.schedule.net.trips[day.vehicle(v).trips[trip].ix()].pattern;
            let stops = &line.pattern.stops;
            let track = self.rail.track(&day.schedule, ix);
            let (length, speed) = (p.length(), p.speed.max(0.0));
            let mark = |s: &PatternStop| track.mark(s.dist.into(), length);
            let rests = speed < 0.3 && stops.first().is_some_and(|s| dist < mark(s) + 5.0);
            let here = (stops.iter()).position(|s| speed < 0.3 && (mark(s) - dist).abs() < 5.0);
            let early = here.or(rests.then_some(0));
            let early = early.map_or(0.0, |k| line.departure(k).0 as f64 - self.time);
            let waits = early.max(if p.doors_open { 12.0 } else { 0.0 });
            // The road gets a turn while the train stays past the departure.
            let since = self.rail.called.unwrap_or(self.time);
            self.rail.called = (here.is_some() && waits <= 12.0).then_some(since);
            let turn = self.rail.called.map_or(0.0, |_| self.time - since) % (CALL + YIELD);
            let waits = waits.max(if turn > CALL {
                CALL + YIELD - turn
            } else {
                0.0
            });
            // A train which stands at a platform calls the crossing beyond.
            let past = if speed < 0.3 { 5.0 } else { 1.0 };
            let next = stops.iter().map(mark).find(|m| *m > dist + past);
            self.rail.trains.push(Presence {
                who: PLAYER,
                track,
                x: dist,
                length,
                speed,
                waits,
                rests,
                stop: next.unwrap_or(f64::INFINITY),
            });
        }
    }

    /// Gives junctions and single track to one train at a time.
    fn run_locks(&mut self) {
        /// A train which waits longer gives up the track ahead.
        const LAYOVER: f64 = 60.0;
        let rail = &mut self.rail;
        let mut held: FxHashMap<Lock, Vec<(Who, bool)>> = FxHashMap::default();
        // Whoever holds a lock keeps it until the last car is out, and
        // whoever stands on one has it.
        for t in &rail.trains {
            for s in &t.track.stretches {
                let inside = t.x > s.start && t.x - t.length < s.end;
                let kept = t.x <= s.start
                    && t.waits < LAYOVER
                    && s.start - t.x < 1500.0
                    && rail
                        .held
                        .get(&s.lock)
                        .is_some_and(|h| h.iter().any(|h| h.0 == t.who));
                if inside || kept {
                    held.entry(s.lock)
                        .or_default()
                        .push((t.who, sense(&t.track, s)));
                }
            }
        }
        rail.held = held;
        for i in 0..rail.trains.len() {
            let t = &rail.trains[i];
            // A train at a platform asks just before leaving.
            if t.waits > 8.0 {
                continue;
            }
            let reach = t.speed * t.speed / 1.2 + 250.0;
            let first = t.track.signals.partition_point(|s| s.0 < t.x);
            let mut wanted: Vec<(Lock, bool)> = Vec::new();
            for k in first..t.track.signals.len() {
                let (from, _) = t.track.signals[k];
                if from > t.x + reach {
                    break;
                }
                let to = t.track.signals.get(k + 1).map_or(f64::INFINITY, |s| s.0);
                let block = (t.track.stretches.iter())
                    .filter(|s| s.start < to && s.end > from && s.start >= from - 60.0);
                if !block.clone().all(|s| rail.open(&t.track, s, Some(t.who))) {
                    break;
                }
                wanted.extend(block.map(|s| (s.lock, sense(&t.track, s))));
            }
            let who = t.who;
            for (lock, way) in wanted {
                let h = rail.held.entry(lock).or_default();
                if !h.iter().any(|h| h.0 == who) {
                    h.push((who, way));
                }
            }
        }
    }

    /// Meters within which crossings work.  A change of [`Config::span`] must not
    /// open gates in front of a train, so all crossings that trains reach count.
    fn guarded(&self) -> f64 {
        RANGE * self.config.span + self.config.trains
    }

    /// Seconds until bars turn vertical for a train which calls now or has
    /// called; 0 for other signals.
    fn wait_at_bars(&self, ix: SignalIx) -> f64 {
        let Some(site) = self.rail.posts[ix.0 as usize].site else {
            return 0.0;
        };
        let s = &self.rail.sites[site as usize];
        // No train can call a crossing which does not work.
        if s.center.distance(self.focus.truncate()) > self.guarded() {
            return 0.0;
        }
        if !s.state.active {
            return CROSS;
        }
        let near = self.signals.values().filter(|j| s.meets(&j.hub));
        near.flat_map(|j| (0..j.hub.arms.len()).map(move |arm| (j, arm)))
            .filter(|(j, arm)| s.crosses_walk(&j.hub, *arm))
            .map(|(j, arm)| j.controller.walk_clears(arm))
            .fold(CROSS - s.state.since, f64::max)
            .max(0.0)
    }

    /// Aspect of the signal at a position in a track's list, as `who` sees it.
    fn aspect_on(&self, track: &Track, k: usize, who: Option<Who>) -> RailAspect {
        let clear = |k: usize| {
            let Some(&(from, _)) = track.signals.get(k) else {
                return true;
            };
            let to = track.signals.get(k + 1).map_or(track.path.length, |s| s.0);
            self.block_clear(track, from, to, who)
        };
        let ix = track.signals[k].1;
        let bars = self.rail.posts[ix.0 as usize].kind == RailSignalKind::Street;
        if !clear(k) || self.wait_at_bars(ix) > 0.0 {
            RailAspect::Stop
        } else if !bars && !clear(k + 1) {
            RailAspect::Approach
        } else {
            RailAspect::Clear
        }
    }

    fn block_clear(&self, track: &Track, from: f64, to: f64, who: Option<Who>) -> bool {
        let locks = track
            .stretches
            .iter()
            .filter(|s| s.start < to && s.end > from && s.start >= from - 60.0)
            .all(|s| self.rail.open(track, s, who));
        locks
            && self
                .rail
                .trains
                .iter()
                .filter(|t| Some(t.who) != who)
                .all(|t| !occupies(t, track, from, to))
    }

    fn run_crossings(&mut self) {
        let (now, center) = (self.time, self.focus.truncate());
        let range = self.guarded();
        let opening = self.opening();
        let mut eta: FxHashMap<u32, (f64, bool)> = FxHashMap::default();
        for t in &self.rail.trains {
            for &(d, k) in &t.track.crossings {
                let site = &self.rail.sites[k as usize];
                let edge = site.radius + 7.0;
                if t.x - t.length > d + edge || d - t.x > 1500.0 {
                    continue;
                }
                let on = t.x > d - edge;
                let mut wait = if on {
                    0.0
                } else {
                    t.waits + arrival(&t.track, t.x, t.speed, d - edge)
                };
                // The train stops at a platform before the crossing.
                if !on && t.stop + 2.0 < d - edge && t.waits == 0.0 {
                    wait += 25.0;
                }
                let e = eta.entry(k).or_insert((f64::INFINITY, false));
                e.0 = e.0.min(wait);
                e.1 |= on;
            }
        }
        self.rail.crossings.clear();
        for (k, s) in self.rail.sites.iter_mut().enumerate() {
            if s.center.distance(center) > range {
                s.state.active = false;
                s.state.gates = 0.0;
                s.since = f64::NEG_INFINITY;
                continue;
            }
            let (wait, on) = eta
                .get(&(k as u32))
                .copied()
                .unwrap_or((f64::INFINITY, false));
            // Stay down for a second train.
            let due = wait < s.warning + if s.state.active { 10.0 } else { 0.0 };
            if due != s.state.active {
                s.state.active = due;
                s.since = if opening { now - 60.0 } else { now };
                self.events.push(Event::CrossingActive {
                    crossing: k as u32,
                    active: due,
                });
            }
            let c = &mut s.state;
            c.occupied = on;
            c.since = now - s.since;
            if opening {
                c.gates = f64::from(u8::from(c.active && c.gated));
            } else if c.gated {
                let step = if !c.active {
                    -DT / RAISE
                } else if c.since > FLASH {
                    DT / LOWER
                } else {
                    0.0
                };
                c.gates = (c.gates + step).clamp(0.0, 1.0);
            }
            c.bell = c.active && !c.occupied;
            self.rail.crossings.push(c.clone());
            for g in &s.gates {
                self.space.add(Body {
                    rect: *g,
                    z: s.z,
                    velocity: DVec2::ZERO,
                    owner: Owner::Gate(k as u32),
                });
            }
        }
    }

    /// How a crossing looks to someone on the road.
    pub(crate) fn crossing(&self, k: u32) -> &Crossing {
        &self.rail.sites[k as usize].state
    }

    fn show_signals(&mut self) {
        let center = self.focus.truncate();
        let range = RANGE * self.config.span;
        let day = self.day.clone();
        let mut out = std::mem::take(&mut self.rail.signals);
        out.clear();
        for i in 0..self.rail.posts.len() {
            let p = &self.rail.posts[i];
            if p.position.truncate().distance(center) > range {
                continue;
            }
            let (kind, position, heading) = (p.kind, p.position, p.heading);
            let pattern = p.sample;
            let ix = SignalIx(i as u32);
            // The next train's way counts; otherwise, the usual way.
            let mut next: Option<(f64, Arc<Track>, Who)> = None;
            for t in &self.rail.trains {
                if let Some(s) = t.track.signals.iter().find(|s| s.1 == ix)
                    && s.0 > t.x
                    && next.as_ref().is_none_or(|n| s.0 - t.x < n.0)
                {
                    next = Some((s.0 - t.x, t.track.clone(), t.who));
                }
            }
            let (track, who) = match next {
                Some((_, t, w)) => (t, Some(w)),
                None => (self.rail.track(&day.schedule, pattern), None),
            };
            out.push(self.shown(&track, ix, who, kind, position, heading));
        }
        self.rail.signals = out;
        self.rail.ahead = None;
        self.rail.crossing_ahead = None;
        if let Some(t) = self.rail.trains.iter().find(|t| t.who == PLAYER) {
            let k = t.track.signals.partition_point(|s| s.0 < t.x);
            let ahead = t.track.signals.get(k).map(|&(d, ix)| RailSignalAhead {
                signal: ix,
                kind: self.rail.posts[ix.0 as usize].kind,
                distance: d - t.x,
                aspect: self.aspect_on(&t.track, k, Some(PLAYER)),
                diverging: diverges(&t.track, k),
            });
            let crossing = t
                .track
                .crossings
                .iter()
                .map(|&(d, k)| (d - self.rail.sites[k as usize].radius - 5.0 - t.x, k))
                .find(|c| c.0 > -12.0 && c.0 < 600.0)
                .map(|(distance, crossing)| CrossingAhead { crossing, distance });
            self.rail.ahead = ahead;
            self.rail.crossing_ahead = crossing;
        } else if let Some(course) = &self.player_course {
            let mut best: Option<CrossingAhead> = None;
            for c in &self.rail.crossings {
                let s = &self.rail.sites[c.id as usize];
                let x = self.player_x;
                let end = course.end();
                for g in &s.gates {
                    if g.center.distance(center) > 300.0 {
                        continue;
                    }
                    let seg = course.seg(x);
                    let line = seg.place.line();
                    let (d, left) = line.project(g.center, x.max(0.0)..(x + 300.0).min(end));
                    let t = line.at(d).1;
                    if left.abs() < g.half.x + 1.0
                        && t.dot(g.axis.perp()) > 0.3
                        && d > x
                        && best.is_none_or(|b| d - x < b.distance)
                    {
                        best = Some(CrossingAhead {
                            crossing: c.id,
                            distance: d - x,
                        });
                    }
                }
            }
            self.rail.crossing_ahead = best;
        }
    }

    fn shown(
        &self,
        track: &Track,
        ix: SignalIx,
        who: Option<Who>,
        kind: RailSignalKind,
        position: DVec3,
        heading: f64,
    ) -> RailSignal {
        let k = track.signals.iter().position(|s| s.1 == ix);
        RailSignal {
            ix,
            kind,
            position,
            heading,
            aspect: k.map_or(RailAspect::Stop, |k| self.aspect_on(track, k, who)),
            diverging: k.is_some_and(|k| diverges(track, k)),
        }
    }

    /// The first vehicle which stands on the track within `reach` meters ahead
    /// of a train, and the meters to there.
    fn stands_on_track(&self, track: &Track, x: f64, reach: f64) -> Option<(f64, Owner)> {
        /// Half of a train's width, and some room.
        const SIDE: f64 = 1.6;
        const STEP: f64 = 8.0;
        const SLOW: f64 = 1.5;
        let steps = (reach / STEP).ceil() as usize;
        let points: Vec<_> = (0..=steps)
            .map(|k| k as f64 * STEP)
            .map(|d| (d, track.path.at(x + d).pos))
            .collect();
        let mut near = Vec::new();
        self.space
            .near(points.iter().map(|p| p.1.truncate()), STEP, &mut near);
        let bodies = near.iter().map(|&k| &self.space.bodies[k as usize]);
        bodies
            .filter(|b| {
                let road = match b.owner {
                    Owner::Vehicle(j) => !matches!(self.drivers[j as usize].role, Role::Train(_)),
                    Owner::Player => {
                        (self.player.as_ref()).is_some_and(|p| p.kind == PlayerKind::Bus)
                    }
                    _ => false,
                };
                road && b.velocity.length() < SLOW
            })
            .filter_map(|b| {
                let span = b.rect.half.length() + STEP;
                let beside = points.iter().filter(|(_, p)| {
                    p.truncate().distance(b.rect.center) < span && (p.z - b.z).abs() < LEVEL
                });
                let from = beside.map(|p| p.0).next()?;
                let to = (0..)
                    .map(|k| from + k as f64 * 0.5)
                    .take_while(|d| *d < from + 2.0 * span)
                    .find(|d| {
                        let p = track.path.at(x + d).pos.truncate();
                        b.rect.contains(p, SIDE)
                    })?;
                (to < reach).then_some((to, b.owner))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// Moves the trains.
    pub(crate) fn run_trains(&mut self) {
        /// The usual rate, and light rail's in an emergency, in m/s².
        const SERVICE: f64 = 1.6;
        const EMERGENCY: f64 = 2.2;
        let mut held_by = None;
        for i in 0..self.vehicles.len() {
            if !matches!(self.drivers[i].role, Role::Train(_)) {
                continue;
            }
            let stop = self.train_goal(i);
            let Role::Train(run) = &self.drivers[i].role else {
                continue;
            };
            let track = run.track.clone();
            let commuter = self.day.vehicle(run.vehicle).mode == Mode::CommuterRail;
            let (v, d) = (&self.vehicles[i], &self.drivers[i]);
            let me = v.id.0;
            let (x, speed, length) = (d.x, v.speed, v.length());
            let mut target = stop.unwrap_or(f64::INFINITY);
            let sight = speed * speed / 1.4 + 150.0;
            let first = track.signals.partition_point(|s| s.0 < x - 1.0);
            for (k, &(at, ix)) in track.signals.iter().enumerate().skip(first) {
                if at > x + sight {
                    break;
                }
                let wait = self.wait_at_bars(ix);
                if wait > 0.0 && (at - x) / speed.max(1.0) < wait + 1.0 {
                    target = target.min(at - x - 4.0);
                    break;
                }
                let to = track.signals.get(k + 1).map_or(track.path.length, |s| s.0);
                if !self.block_clear(&track, at, to, Some(me)) {
                    target = target.min(at - x - 4.0);
                    break;
                }
            }
            // The train ahead in the same block.
            for t in &self.rail.trains {
                if t.who != me
                    && let Some(tail) = tail_on(t, &track, x, x + sight)
                {
                    target = target.min(tail - x - 15.0);
                }
            }
            for &(c, k) in &track.crossings {
                let site = &self.rail.sites[k as usize];
                let gap = c - site.radius - 8.0 - x;
                if gap > 0.0
                    && gap < sight
                    && site.center.distance(self.focus.truncate()) < self.guarded()
                    && site.state.gated
                    && site.state.gates < 1.0
                {
                    // Down in time at the usual rate?
                    let left = if site.state.active {
                        (FLASH - site.state.since).max(0.0) + (1.0 - site.state.gates) * LOWER
                    } else {
                        FLASH + LOWER + 2.0
                    };
                    if gap / speed.max(1.0) < left + 1.0 {
                        target = target.min(gap);
                    }
                }
            }
            let reach = speed * speed / 2.4 + 3.0 * speed + 15.0;
            let blocked = self.stands_on_track(&track, x, reach);
            if let Some((gap, owner)) = blocked {
                let room = (gap - 3.0).max(0.0);
                if let Owner::Vehicle(k) = owner
                    && room < target
                    && d.still > 20.0
                    && self.may_tow(k as usize)
                    && self.stay(k as usize) > self.jam_limit(k as usize)
                {
                    held_by = Some(k as usize);
                }
                target = target.min(room);
            }
            let late = blocked.is_some_and(|(gap, _)| speed * speed > 2.6 * (gap - 3.0).max(0.1));
            let (rate, jerk) = match late {
                true if !commuter => (EMERGENCY, 6.0),
                true => (SERVICE, 6.0),
                false => (SERVICE, 1.2),
            };
            let mut wanted = f64::INFINITY;
            let mut back = 0.0;
            while back <= length {
                // The approach to a lower limit only matters at the front.
                let p = track.pace(x - back);
                wanted = wanted.min(if back == 0.0 { p } else { p + 0.5 });
                back += 25.0;
            }
            wanted *= d.temper.pace * (0.5 + 0.5 * self.weather.pace());
            let mut accel = d.temper.cruise(speed, wanted.max(1.0));
            if target < sight + 100.0 {
                accel = accel.min(d.temper.stop(speed, wanted, target));
            }
            let accel = accel.clamp(-rate, 1.0);
            let (v, d) = (&mut self.vehicles[i], &mut self.drivers[i]);
            let accel = v.acceleration + (accel - v.acceleration).clamp(-jerk * DT, 1.0 * DT);
            let next = (speed + accel * DT).max(0.0);
            let next = if target <= 0.3 && next < 0.5 {
                0.0
            } else {
                next
            };
            let dx = (speed + next) / 2.0 * DT;
            v.acceleration = (next - speed) / DT;
            v.speed = next;
            v.odometer += dx;
            d.x += dx;
            d.still = if next < 0.05 { d.still + DT } else { 0.0 };
            v.lights.brake = v.acceleration < -0.3 || next < 0.1;
            v.presence = if d.leaving {
                v.presence - DT / 2.0
            } else {
                (v.presence + DT / 2.0).min(1.0)
            };
            let x = d.x;
            pose(v, &track, x);
        }
        if let Some(k) = held_by.filter(|&k| !self.drivers[k].leaving) {
            if matches!(self.drivers[k].role, Role::Idle { .. }) {
                let (lat, lon) = geo::unproject(self.vehicles[k].front().truncate());
                tracing::warn!("a car parked on the track at {lat:.6}, {lon:.6}");
            }
            self.take_away(k);
        }
    }

    /// Advances a train's duties.  Returns the meters to the next stop.
    fn train_goal(&mut self, i: usize) -> Option<f64> {
        let (time, day) = (self.time, self.day.clone());
        let (v, d) = (&mut self.vehicles[i], &mut self.drivers[i]);
        let Role::Train(run) = &mut d.role else {
            return None;
        };
        let line = day.timeline(run.vehicle, run.trip);
        let stops = &line.pattern.stops;
        let commuter = day.vehicle(run.vehicle).mode == Mode::CommuterRail;
        let length = v.length();
        let service = v.service.as_mut()?;
        service.trip = run.trip;
        service.on_trip = matches!(run.phase, Phase::Toward(_) | Phase::Serving(..));
        let next = match run.phase {
            Phase::Toward(k) | Phase::Serving(k, _) => k,
            _ => 0,
        };
        let next = f64::from(stops[next].dist);
        let on = d.x - (run.track.mark(next, length) - next);
        let still = v.speed < 0.05;
        let mut open = false;
        let mut stop = Some(0.0);
        v.activity = Activity::Driving;
        match run.phase {
            Phase::Toward(k) => {
                service.dist = on.max(0.0);
                service.next_stop = k;
                service.late = time - line.scheduled(on.max(0.0));
                let gap = stops[k].dist as f64 - on;
                stop = Some(gap);
                if gap < 1.0 && still || gap < -3.0 {
                    let dwell = if commuter { 35.0 } else { 20.0 };
                    let dwell = dwell + d.rng.random::<f64>().powi(2) * 20.0;
                    run.phase = if k + 1 == stops.len() {
                        Phase::Ending(time + dwell + 20.0)
                    } else {
                        Phase::Serving(k, time + dwell)
                    };
                }
            }
            Phase::Serving(k, until) => {
                service.dist = on.max(0.0);
                service.next_stop = k;
                service.late = line.deviation(stops[k].dist as f64, time);
                v.activity = Activity::Boarding;
                let due = line.departure(k).0 as f64;
                open = time < until.max(due) - 5.0;
                if k + 1 == stops.len() {
                    run.phase = Phase::Ending(time + 20.0);
                } else if time >= until && time >= due && v.doors <= 0.0 {
                    run.phase = Phase::Toward(k + 1);
                }
            }
            Phase::Ending(until) => {
                v.activity = Activity::Boarding;
                open = time < until - 5.0;
                if time >= until {
                    run.phase = Phase::Gone;
                }
            }
            Phase::Gone => {}
            Phase::Holding => {
                v.activity = Activity::Layover;
                if time > line.start().0 as f64 - READY {
                    run.phase = Phase::Gone;
                }
            }
            Phase::Layover => {
                let start = line.start().0 as f64;
                v.activity = Activity::Layover;
                service.next_stop = 0;
                service.late = (time - start).max(0.0);
                open = time < start - 5.0 && time > start - 240.0;
                if time >= start - 5.0 {
                    run.phase = Phase::Serving(0, time);
                }
            }
        }
        let step = DT / 2.5;
        v.doors = (v.doors + if open && still { step } else { -step }).clamp(0.0, 1.0);
        if v.doors > 0.0 {
            stop = Some(0.0);
        }
        stop
    }
}

fn diverges(track: &Track, k: usize) -> bool {
    let from = track.signals[k].0;
    let to = track.signals.get(k + 1).map_or(track.path.length, |s| s.0);
    track
        .path
        .switches_ahead(from, to - from)
        .iter()
        .any(|s| s.diverging)
}

/// Whether a train stands on a stretch of a track, going the same way.
fn occupies(t: &Presence, track: &Track, from: f64, to: f64) -> bool {
    tail_on(t, track, from, to).is_some()
}

/// Whether a train stands on a stretch of a track, and goes the other way.
fn faces(t: &Presence, track: &Track, from: f64, to: f64) -> bool {
    let legs = &t.track.path.legs;
    let a = legs.partition_point(|l| (l.end as f64) < t.x - t.length);
    let mine = &track.path.legs;
    let first = mine.partition_point(|l| (l.end as f64) < from);
    let last = mine.last().map_or(0.0, |m| m.end);
    let theirs = legs[a..].iter().take_while(|l| (l.start as f64) < t.x);
    theirs.filter(|l| l.edge.is_some()).any(|l| {
        let there = mine[first..].iter().take_while(|m| (m.start as f64) < to);
        let mut meet = there.filter(|m| m.edge == l.edge && m.forward != l.forward);
        meet.any(|m| {
            // The first and last legs of a shape cover part of an edge, so
            // measure from the node at the whole end.
            let sum = if l.start <= 0.0 || m.end >= last {
                m.start + l.end
            } else {
                m.end + l.start
            };
            let head = sum as f64 - t.x.min(l.end as f64);
            let tail = sum as f64 - (t.x - t.length).max(l.start as f64);
            head < to && tail > from
        })
    })
}

/// Where a train's body begins on a stretch of a track, when the train is
/// there and goes the same way.
fn tail_on(t: &Presence, track: &Track, from: f64, to: f64) -> Option<f64> {
    if t.track.shape == track.shape {
        let tail = t.x - t.length;
        return (t.x > from && tail < to).then_some(tail.max(from));
    }
    // Compare the edges beneath both ends.
    let legs = &t.track.path.legs;
    let a = legs.partition_point(|l| (l.end as f64) < t.x - t.length);
    let mine = &track.path.legs;
    let first = mine.partition_point(|l| (l.end as f64) < from);
    for l in legs[a.min(legs.len())..]
        .iter()
        .take_while(|l| (l.start as f64) < t.x)
    {
        let Some(e) = l.edge else { continue };
        for m in mine[first..].iter().take_while(|m| (m.start as f64) < to) {
            if m.edge == Some(e) && m.forward == l.forward {
                // Measured from the end, which the first leg shares, too.
                let shift = m.end as f64 - l.end as f64;
                let tail = (t.x - t.length).max(l.start as f64) + shift;
                let head = t.x.min(l.end as f64) + shift;
                if head > from && tail < to {
                    return Some(tail.max(from));
                }
            }
        }
    }
    None
}

/// Lays a train on the track.
fn pose(v: &mut Vehicle, track: &Track, x: f64) {
    let mut at = x;
    for s in &mut v.sections {
        let (f, r) = (track.path.at(at).pos, track.path.at(at - s.length).pos);
        let d = f - r;
        s.pose = Pose {
            position: f,
            heading: d.truncate().to_angle(),
            pitch: (d.z / d.truncate().length().max(1e-6)).atan(),
        };
        at -= s.length;
    }
}
