//! Where the vehicle goes next: along a trip, or between trips and garages.

use std::sync::Arc;

use glam::{DVec2, DVec3};
use rtd_core::garages::Garage;
use rtd_core::network::{Network, PathLeg, PatternIx, Shape};
use rtd_core::world::{RailGraph, RoadGraph};
use rtd_schedule::directions::Routing;
use rtd_schedule::{Limits, Schedule};
use rtd_traffic::by_sight;
use rtd_world::{Driver, RailPath, RoadPath, World};

use rtd_ops::input::Track as Kind;

use super::course::{Course, angle_between};
use super::written;
use super::yard::Yard;

/// Of a bus, in meters.
const HALF_WIDTH: f64 = 1.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegKind {
    PullOut,
    /// Index into the shift's trips.
    Trip(usize),
    /// Out of service, to the first stop of a trip.
    Deadhead(usize),
    PullIn,
}

pub struct Leg {
    pub kind: LegKind,
    pub line: Line,
}

pub enum Line {
    Road(Course),
    Rail(Track),
}

impl Line {
    pub fn length(&self) -> f64 {
        match self {
            Self::Road(c) => c.length(),
            Self::Rail(t) => t.path.length,
        }
    }

    pub fn at(&self, dist: f64) -> (DVec3, f64) {
        match self {
            Self::Road(c) => c.at(dist),
            Self::Rail(t) => {
                let p = t.path.at(dist);
                (p.pos, p.tangent.y.atan2(p.tangent.x))
            }
        }
    }

    pub fn limit(&self, dist: f64) -> Option<f32> {
        match self {
            Self::Road(c) => c.limit(dist),
            Self::Rail(t) => Some(t.limit(dist) as f32),
        }
    }
}

const STEP: f64 = 5.0;

pub struct Track {
    pub path: Arc<RailPath>,
    limits: Limits,
    /// Greatest speed which leaves riders comfortable in curves, every
    /// [`STEP`].
    easy: Vec<f64>,
    kinds: Vec<Kind>,
}

impl Track {
    fn new(schedule: &Schedule, rails: Option<&RailGraph>, pattern: PatternIx) -> Self {
        let none = RailGraph::default();
        let graph = rails.unwrap_or(&none);
        let mut shape = schedule.net.shapes[schedule.net.patterns[pattern.ix()].shape.ix()].clone();
        if rails.is_none() {
            shape.legs.clear();
        }
        let path = RailPath::from_shape(graph, &shape);
        let limits = schedule.limits(pattern, rails);
        let (easy, kinds) = (0..(path.length / STEP) as usize + 2)
            .map(|i| {
                let s = i as f64 * STEP;
                let p = path.at(s);
                // Three inches of unbalance, as on the real lines.
                let side = 0.5 + 9.81 * p.cant.abs();
                let curve = (side / p.curvature.abs().max(1e-6)).sqrt();
                let kind = match path.edge_at(s).map(|e| &graph.edges[e.ix()]) {
                    Some(e) if e.yard => Kind::Yard,
                    Some(e) if by_sight(e, p.pos.truncate()) => Kind::Downtown,
                    _ => Kind::Main,
                };
                (curve.max(4.0), kind)
            })
            .unzip();
        Self {
            path: Arc::new(path),
            limits,
            easy,
            kinds,
        }
    }

    pub fn kind(&self, dist: f64) -> Kind {
        let i = (dist.max(0.0) / STEP) as usize;
        self.kinds[i.min(self.kinds.len() - 1)]
    }

    /// Whether signs post the 10 mph of curves downtown.
    pub fn curves(&self, dist: f64) -> bool {
        self.limit(dist) < 5.0
    }

    pub fn limit(&self, dist: f64) -> f64 {
        self.limits.at(dist)
    }

    /// Highest speed now which still allows slowing at `brake` for each limit.
    pub fn speed_ahead(&self, dist: f64, brake: f64) -> f64 {
        self.slowing(dist + STEP, dist, brake, |s| self.limit(s))
    }

    /// Like `speed_ahead`, but also slows for curves, and waits for the whole
    /// train to clear a slow zone before speeding up.
    pub fn cruise(&self, dist: f64, train: f64, brake: f64) -> f64 {
        self.slowing(dist - train, dist, brake, |s| {
            let i = (s / STEP) as usize;
            self.limit(s).min(self.easy[i.min(self.easy.len() - 1)])
        })
    }

    fn slowing(&self, from: f64, dist: f64, brake: f64, limit: impl Fn(f64) -> f64) -> f64 {
        let end = (dist + 900.0).min(self.path.length);
        let steps = (from.max(0.0) / STEP) as usize..=(end.max(0.0) / STEP) as usize;
        let ahead = steps.map(|i| {
            let s = i as f64 * STEP;
            // A limit may start up to a step before `s`.
            (s - STEP, limit(s))
        });
        ahead
            .chain([(dist, limit(dist.max(0.0)))])
            .map(|(s, v)| (v * v + 2.0 * brake * (s - dist).max(0.0)).sqrt())
            .fold(f64::INFINITY, f64::min)
    }
}

pub fn trip(schedule: &Schedule, world: Option<&World>, pattern: PatternIx) -> Line {
    let net: &Network = &schedule.net;
    let p = &net.patterns[pattern.ix()];
    let shape = &net.shapes[p.shape.ix()];
    if net.routes[p.route.ix()].mode == rtd_core::network::Mode::Bus {
        let roads = world.map(|w| &*w.roads);
        let stops: Vec<f64> = p.stops.iter().map(|s| s.dist.into()).collect();
        let mut course = Course::new(roads, road_path(roads, shape), &stops);
        course.widen(&shape.swings);
        Line::Road(course)
    } else {
        Line::Rail(Track::new(schedule, world.map(|w| &*w.rails), pattern))
    }
}

fn road_path(roads: Option<&RoadGraph>, shape: &Shape) -> RoadPath {
    match roads {
        Some(r) => RoadPath::from_shape(r, shape),
        None => RoadPath {
            points: shape.path.iter().map(|p| p.map(f64::from).into()).collect(),
            dist: shape.dist.iter().map(|&d| f64::from(d)).collect(),
            legs: Vec::new(),
            controls: Vec::new(),
        },
    }
}

/// A drive over the streets, or `None` where no route exists.  Arrives in the
/// direction of `facing` where possible.  Of the written `routings`, takes the
/// fastest which is not a long way around.
pub fn between(
    world: &World,
    from: DVec3,
    heading: Option<f64>,
    to: DVec3,
    facing: Option<f64>,
    routings: &[&Routing],
) -> Option<Line> {
    let mut path = way(world, from, heading, to, facing, routings)?;
    if let Some(h) = facing {
        path = pull_up(&world.roads, path, at_curb(world, to, h), h);
    }
    let end = path.length();
    Some(Line::Road(Course::new(
        Some(&world.roads),
        path,
        &[0.0, end],
    )))
}

/// From a lane of a garage to a stop, as [`between`] goes there.  The line begins
/// `behind` meters behind the front of the lane.
pub fn out_of(
    world: &World,
    yard: &Yard,
    behind: f64,
    to: DVec3,
    facing: f64,
    routings: &[&Routing],
) -> Option<Line> {
    let lane = yard.garage.way_out(yard.lane, behind)?;
    let [.., before, gate] = lane[..] else {
        return None;
    };
    let heading = (gate - before).to_angle();
    let gate = gate.extend(yard.garage.floor);
    let street = way(world, gate, Some(heading), to, Some(facing), routings)?;
    let street = pull_up(&world.roads, street, at_curb(world, to, facing), facing);
    let lane = indoors(yard.garage, &lane, street.points[0].z);
    let within = lane.length();
    let path = chain(&world.roads, lane, street);
    let end = path.length();
    let mut course = Course::new(Some(&world.roads), path, &[0.0, end]);
    course.enclose(0.0, within);
    Some(Line::Road(course))
}

/// Over the streets to a garage, and into a lane.
pub fn into(
    world: &World,
    from: DVec3,
    heading: Option<f64>,
    yard: &Yard,
    routings: &[&Routing],
) -> Option<Line> {
    let lane = yard.garage.way_home(yard.lane)?;
    let [gate, after, ..] = lane[..] else {
        return None;
    };
    let facing = (after - gate).to_angle();
    let gate = gate.extend(yard.garage.floor);
    let street = way(world, from, heading, gate, Some(facing), routings)?;
    let street = pull_up(&world.roads, street, gate, facing);
    let mut back = lane;
    back.reverse();
    let mut lane = indoors(yard.garage, &back, street.points[street.points.len() - 1].z);
    lane.points.reverse();
    let start = street.length();
    let path = chain(&world.roads, street, lane);
    let end = path.length();
    let mut course = Course::new(Some(&world.roads), path, &[0.0, end]);
    course.enclose(start, end);
    Some(Line::Road(course))
}

/// The way through a garage's yard, from the hall.  The ground between the hall
/// and the gate, at `z`, slopes evenly.
fn indoors(garage: &Garage, way: &[DVec2], z: f64) -> RoadPath {
    let mut dist = vec![0.0];
    for w in way.windows(2) {
        dist.push(dist[dist.len() - 1] + w[0].distance(w[1]));
    }
    let end = dist[dist.len() - 1];
    let door = way.iter().rposition(|p| garage.indoors(*p));
    let door = door.map_or(0.0, |i| dist[i]);
    let points = way.iter().zip(&dist).map(|(p, s)| {
        let t = ((s - door) / (end - door).max(0.1)).clamp(0.0, 1.0);
        p.extend(garage.floor + (z - garage.floor) * t)
    });
    RoadPath {
        points: points.collect(),
        dist,
        legs: vec![PathLeg {
            edge: None,
            forward: true,
            start: 0.0,
            end: end as f32,
        }],
        controls: Vec::new(),
    }
}

/// One path after the other.
fn chain(roads: &RoadGraph, first: RoadPath, then: RoadPath) -> RoadPath {
    let (mut points, mut dist) = (first.points, vec![0.0]);
    points.extend(then.points);
    points.dedup_by(|b, a| a.truncate().distance(b.truncate()) < 0.05);
    for w in points.windows(2) {
        dist.push(dist[dist.len() - 1] + w[0].distance(w[1]));
    }
    let length = first.dist[first.dist.len() - 1] as f32;
    let mut legs = first.legs;
    legs.extend(then.legs.into_iter().map(|mut l| {
        l.start += length;
        l.end += length;
        l
    }));
    RoadPath::new(roads, points, dist, legs)
}

/// A drive over the streets, onto the line from the start, and in the lane to the
/// end.
fn way(
    world: &World,
    from: DVec3,
    heading: Option<f64>,
    to: DVec3,
    facing: Option<f64>,
    routings: &[&Routing],
) -> Option<RoadPath> {
    let route = [(heading, facing), (heading, None), (None, None)]
        .into_iter()
        .find_map(|(h, f)| world.route_between(from, h, to, f, Driver::Bus))?;
    let most = 1.4 * route.time + 60.0;
    let written = routings
        .iter()
        .filter_map(|r| {
            let roads = &world.roads;
            let via: Vec<_> = written::places(roads, &r.turns, from.truncate(), to.truncate())
                .into_iter()
                .filter_map(|(p, heading)| Some((written::lift(roads, p)?, heading)))
                .collect();
            if via.is_empty() {
                return None;
            }
            world.route_via((from, heading), &via, (to, facing), Driver::Bus)
        })
        .filter(|r| r.time < most)
        .min_by(|a, b| a.time.total_cmp(&b.time));
    let route = written.unwrap_or(route);
    let path = world.route_path(&route, Driver::Bus);
    let path = match heading {
        Some(h) => join(&world.roads, path, from, h),
        None => path,
    };
    (path.points.len() > 1 && path.length() > 5.0).then_some(path)
}

/// A line across open ground.
pub fn straight(from: DVec3, heading: f64) -> Line {
    const LENGTH: f64 = 100.0;
    let to = from + DVec2::from_angle(heading).extend(0.0) * LENGTH;
    Line::Road(Course::new(
        None,
        RoadPath {
            points: vec![from, to],
            dist: vec![0.0, LENGTH],
            legs: Vec::new(),
            controls: Vec::new(),
        },
        &[],
    ))
}

/// A smooth line between two places with headings, and the distance along.
fn curve((from, h0): (DVec3, f64), (to, h1): (DVec3, f64)) -> (Vec<DVec3>, Vec<f64>) {
    let reach = from.distance(to) / 3.0;
    let c = from + DVec2::from_angle(h0).extend(0.0) * reach;
    let d = to - DVec2::from_angle(h1).extend(0.0) * reach;
    let n = (3.0 * reach / 1.5).ceil().max(2.0) as usize;
    let points: Vec<DVec3> = (0..=n)
        .map(|k| {
            let t = k as f64 / n as f64;
            let u = 1.0 - t;
            let p = from * u.powi(3) + c * 3.0 * u * u * t + d * 3.0 * u * t * t + to * t.powi(3);
            p.truncate().extend(from.z + (to.z - from.z) * t)
        })
        .collect();
    let mut dist = vec![0.0];
    for w in points.windows(2) {
        dist.push(dist[dist.len() - 1] + w[0].distance(w[1]));
    }
    (points, dist)
}

/// Where the front of a bus stands beside the curb at a stop in the lane, or
/// the stop without a curb nearby.
fn at_curb(world: &World, stop: DVec3, facing: f64) -> DVec3 {
    let ahead = DVec2::from_angle(facing);
    let out = -ahead.perp();
    let room = [1.0, 5.0, 9.0]
        .into_iter()
        .filter_map(|back| super::curb(world, stop - (ahead * back).extend(0.0), out, 6.0))
        .reduce(f64::min);
    let right = room.map_or(0.0, |r| (r - HALF_WIDTH - 0.12).clamp(0.0, 4.2));
    stop + (out * right).extend(0.0)
}

/// Leads the end of a path to `to`, e.g., into the lane of the next stop.
fn pull_up(roads: &RoadGraph, path: RoadPath, to: DVec3, facing: f64) -> RoadPath {
    let length = path.length();
    let (end, h) = path.at(length);
    let aside = end.truncate().distance(to.truncate());
    let back = (4.0 * aside + 6.0).min(0.6 * length);
    if aside < 0.5 || back < 4.0 || angle_between(h, facing).abs() > 0.6 {
        return path;
    }
    let from = length - back;
    let (last, along) = curve(path.at(from), (to, facing));
    let longer = along[along.len() - 1] / back;
    let kept = path.dist.partition_point(|&s| s < from - 0.05);
    let mut points = path.points[..kept].to_vec();
    let mut dist = path.dist[..kept].to_vec();
    points.extend(last);
    dist.extend(along.iter().map(|s| from + s));
    let moved = |s: f32| {
        let past = (f64::from(s) - from).max(0.0);
        (f64::from(s).min(from) + past * longer) as f32
    };
    let mut legs = path.legs;
    for l in &mut legs {
        (l.start, l.end) = (moved(l.start), moved(l.end));
    }
    RoadPath::new(roads, points, dist, legs)
}

/// Leads from a place beside a path onto the path.
fn join(roads: &RoadGraph, path: RoadPath, from: DVec3, heading: f64) -> RoadPath {
    let aside = path.at(0.0).0.truncate().distance(from.truncate());
    let onto = (4.0 * aside + 6.0).min(0.6 * path.length());
    if aside < 0.5 || onto < 4.0 {
        return path;
    }
    let (mut points, mut dist) = curve((from, heading), path.at(onto));
    let longer = dist[dist.len() - 1] - onto;
    for (&p, &s) in path.points.iter().zip(&path.dist) {
        if s > onto + 0.05 {
            points.push(p);
            dist.push(s + longer);
        }
    }
    let mut legs = path.legs;
    let moved = |s: f32| (f64::from(s) + longer).max(0.0) as f32;
    for l in &mut legs {
        (l.start, l.end) = (moved(l.start), moved(l.end));
    }
    if let Some(l) = legs.first_mut() {
        l.start = 0.0;
    }
    RoadPath::new(roads, points, dist, legs)
}
