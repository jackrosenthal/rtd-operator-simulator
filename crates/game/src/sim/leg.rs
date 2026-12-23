//! Where the vehicle goes next: along a trip, or between trips and garages.

use std::sync::Arc;

use glam::DVec3;
use rtd_core::network::{Network, PatternIx, Shape};
use rtd_core::world::{RailGraph, RoadGraph};
use rtd_schedule::Schedule;
use rtd_world::{Driver, RailPath, RoadPath, World};

use super::course::Course;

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
    limits: Vec<f32>,
}

impl Track {
    fn new(schedule: &Schedule, rails: &RailGraph, pattern: PatternIx, shape: &Shape) -> Self {
        let path = RailPath::from_shape(rails, shape);
        let zones = schedule.speed_zones(pattern);
        let commuter = schedule.net.routes[schedule.net.patterns[pattern.ix()].route.ix()].mode
            == rtd_core::network::Mode::CommuterRail;
        let limits = (0..(path.length / STEP) as usize + 2)
            .map(|i| {
                let s = i as f64 * STEP;
                let p = path.at(s);
                // Three inches of unbalance, as on the real lines.
                let side = 0.5 + 9.81 * p.cant.abs();
                let curve = (side / p.curvature.abs().max(1e-6)).sqrt();
                let edge = path
                    .edge_at(s)
                    .and_then(|e| rails.edges[e.ix()].speed_limit)
                    .map(f64::from);
                let zone = zones
                    .iter()
                    .filter(|z| (z.start..=z.end).contains(&s))
                    .map(|z| z.speed)
                    .reduce(f64::min);
                let limit = zone.or(edge).unwrap_or(if commuter { 35.3 } else { 24.6 });
                limit.min(curve).max(4.0) as f32
            })
            .collect();
        Self {
            path: Arc::new(path),
            limits,
        }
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
        Line::Road(Course::new(roads, road_path(roads, shape)))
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

/// A drive over the streets, or `None` where no route exists.
pub fn between(world: &World, from: DVec3, heading: Option<f64>, to: DVec3) -> Option<Line> {
    let route = world
        .route_from(from, heading, to, Driver::Bus)
        .or_else(|| world.route_from(from, None, to, Driver::Bus))?;
    let path = world.route_path(&route, Driver::Bus);
    (path.points.len() > 1 && path.length() > 5.0)
        .then(|| Line::Road(Course::new(Some(&world.roads), path)))
}
