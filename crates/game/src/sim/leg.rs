//! Where the vehicle goes next: along a trip, or between trips and garages.

use std::sync::Arc;

use glam::{DVec2, DVec3};
use rtd_core::network::{Network, PatternIx, Shape};
use rtd_core::world::{RailGraph, RoadGraph};
use rtd_schedule::Schedule;
use rtd_schedule::directions::Routing;
use rtd_world::{Driver, RailPath, RoadPath, World};

use rtd_ops::input::Track as Kind;

use super::course::{Course, angle_between};
use super::written;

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

/// Middle and radius of the light rail loop in the downtown streets.
const DOWNTOWN: ((f64, f64), f64) = ((39.7465, -104.9925), 900.0);
/// Top speeds there in m/s, on straight track and in curves.
const ON_SIGHT: (f64, f64) = (8.9, 4.4);
/// 1/m from which track counts as a curve.
const CURVE: f64 = 1.0 / 600.0;

pub struct Track {
    pub path: Arc<RailPath>,
    limits: Vec<f32>,
    kinds: Vec<Kind>,
}

impl Track {
    fn new(schedule: &Schedule, rails: &RailGraph, pattern: PatternIx, shape: &Shape) -> Self {
        let path = RailPath::from_shape(rails, shape);
        let zones = schedule.speed_zones(pattern);
        let commuter = schedule.net.routes[schedule.net.patterns[pattern.ix()].route.ix()].mode
            == rtd_core::network::Mode::CommuterRail;
        let ((lat, lon), radius) = DOWNTOWN;
        let middle = rtd_core::geo::project(lat, lon);
        let (limits, kinds) = (0..(path.length / STEP) as usize + 2)
            .map(|i| {
                let s = i as f64 * STEP;
                let p = path.at(s);
                // Three inches of unbalance, as on the real lines.
                let side = 0.5 + 9.81 * p.cant.abs();
                let curve = (side / p.curvature.abs().max(1e-6)).sqrt();
                let edge = path.edge_at(s).map(|e| &rails.edges[e.ix()]);
                let near = p.pos.truncate().distance(middle) < radius;
                let kind = match edge {
                    Some(e) if e.yard => Kind::Yard,
                    Some(e) if e.in_street && near && !commuter => Kind::Downtown,
                    _ => Kind::Main,
                };
                let edge = edge.and_then(|e| e.speed_limit).map(f64::from);
                let zone = zones
                    .iter()
                    .filter(|z| (z.start..=z.end).contains(&s))
                    .map(|z| z.speed)
                    .reduce(f64::min);
                let limit = zone.or(edge).unwrap_or(if commuter { 35.3 } else { 24.6 });
                let sight = match kind {
                    Kind::Downtown if p.curvature.abs() > CURVE => ON_SIGHT.1,
                    Kind::Downtown => ON_SIGHT.0,
                    _ => f64::INFINITY,
                };
                (limit.min(curve).min(sight).max(4.0) as f32, kind)
            })
            .unzip();
        Self {
            path: Arc::new(path),
            limits,
            kinds,
        }
    }

    pub fn kind(&self, dist: f64) -> Kind {
        let i = (dist.max(0.0) / STEP) as usize;
        self.kinds[i.min(self.kinds.len() - 1)]
    }

    pub fn curves(&self, dist: f64) -> bool {
        self.path.at(dist).curvature.abs() > CURVE
    }

    pub fn limit(&self, dist: f64) -> f64 {
        let i = (dist.max(0.0) / STEP) as usize;
        f64::from(self.limits[i.min(self.limits.len() - 1)])
    }

    /// Highest speed now which still allows slowing at `brake`.  The whole
    /// train must clear a slow zone before speeding up.
    pub fn speed_ahead(&self, dist: f64, train: f64, brake: f64) -> f64 {
        let first = ((dist - train).max(0.0) / STEP) as usize;
        let last = ((dist.max(0.0) + 900.0) / STEP) as usize;
        (first..=last.min(self.limits.len() - 1))
            .map(|i| {
                let gap = (i as f64 * STEP - dist).max(0.0);
                let v = f64::from(self.limits[i]);
                (v * v + 2.0 * brake * gap).sqrt()
            })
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
        Line::Road(Course::new(roads, road_path(roads, shape), &stops))
    } else {
        let line = match world {
            Some(w) => Track::new(schedule, &w.rails, pattern, shape),
            None => {
                let mut bare = shape.clone();
                bare.legs.clear();
                Track::new(schedule, &RailGraph::default(), pattern, &bare)
            }
        };
        Line::Rail(line)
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
    let path = match facing {
        Some(h) => pull_up(&world.roads, path, at_curb(world, to, h), h),
        None => path,
    };
    let end = path.length();
    (path.points.len() > 1 && end > 5.0)
        .then(|| Line::Road(Course::new(Some(&world.roads), path, &[0.0, end])))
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
