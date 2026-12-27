//! The line to drive on one leg of the work, with how fast the line allows.

use std::sync::Arc;

use glam::{DVec2, DVec3};
use rtd_core::network::Swing;
use rtd_core::world::{Control, EdgeIx, RoadClass, RoadEdge, RoadGraph};
use rtd_world::{ControlPoint, RoadPath, Turn};

/// Spacing of the speed profile, in meters.
const STEP: f64 = 2.0;
/// Comfortable sideways acceleration in m/s².
const LATERAL: f64 = 1.1;
/// Where no street gives a limit.
const DEFAULT_LIMIT: f64 = 11.2;
/// Creep of the tightest turn.
const SLOWEST: f64 = 2.0;
/// 5 mph, with a margin, in stations and around corners.
const CRAWL: f32 = 2.05;
/// A traffic signal this close to the rails controls the crossing.
const SIGNALED: f64 = 45.0;

/// Tracks across the street, all of which a driver crosses at once.
#[derive(Clone, Copy, Debug)]
pub struct RailCrossing {
    pub node: u32,
    /// The nearest track, or the intersection before which buses must stop.
    pub dist: f64,
    /// The farthest track.
    pub end: f64,
    pub gated: bool,
    /// A traffic signal governs, so buses need not stop.
    pub exempt: bool,
}

pub struct Course {
    pub path: Arc<RoadPath>,
    /// Highest speed every `STEP` meters, for curves and turns.
    curves: Vec<f32>,
    /// Posted limit every `STEP` meters.
    limits: Vec<Option<f32>>,
    /// Inside a bus station, every `STEP` meters.
    station: Vec<bool>,
    /// Where the way through a garage begins and ends.
    yard: Option<[f64; 2]>,
    pub crossings: Vec<RailCrossing>,
    /// Right turns which the path takes as wide as the rear wheels need.
    pub swings: Vec<Swing>,
    /// Where the path enters and leaves roundabouts.
    pub roundabouts: Vec<(f64, f64)>,
    /// Elevation every `STEP` meters, without cliffs between mapped levels.
    ride: Vec<f64>,
}

/// Grade from which a way out of a station counts as a ramp, over twice
/// `RUN` steps.
const RAMP: f64 = 0.03;
const RUN: usize = 5;
/// Steeper streets are errors in the map.
const STEEPEST: f64 = 0.16;

/// The path's elevation, with impossible grades spread out.
fn ride(path: &RoadPath, n: usize) -> Vec<f64> {
    let z: Vec<f64> = (0..n).map(|i| path.at(i as f64 * STEP).0.z).collect();
    let rise = STEEPEST * STEP;
    let limit = |pick: fn(f64, f64) -> f64, rise: f64| {
        let mut out = z.clone();
        for i in 1..n {
            out[i] = pick(out[i], out[i - 1] + rise);
        }
        for i in (1..n).rev() {
            out[i - 1] = pick(out[i - 1], out[i] + rise);
        }
        out
    };
    let (low, high) = (limit(f64::min, rise), limit(f64::max, -rise));
    let mut out: Vec<f64> = low.iter().zip(&high).map(|(a, b)| (a + b) / 2.0).collect();
    // Vertical curves instead of creases.
    for _ in 0..4 {
        for i in 1..n.saturating_sub(1) {
            out[i] = (out[i - 1] + 2.0 * out[i] + out[i + 1]) / 4.0;
        }
    }
    out
}

/// The loop of a bus station, as opposed to a street for buses.
fn station(edge: &RoadEdge) -> bool {
    edge.class == RoadClass::Busway && edge.name.is_none()
}

fn crossings(path: &RoadPath) -> Vec<RailCrossing> {
    let mut out: Vec<RailCrossing> = Vec::new();
    for c in &path.controls {
        let Control::RailCrossing { gated } = c.control else {
            continue;
        };
        match out.last_mut() {
            Some(l) if c.dist - l.end < 30.0 => {
                l.end = c.exit.max(c.dist);
                l.gated |= gated;
            }
            _ => out.push(RailCrossing {
                node: c.node.0,
                dist: c.dist,
                end: c.exit.max(c.dist),
                gated,
                exempt: false,
            }),
        }
    }
    for r in &mut out {
        r.exempt = path.controls.iter().any(|c| {
            matches!(c.control, Control::Signal)
                && c.exit > r.dist - SIGNALED
                && c.dist < r.end + SIGNALED
        });
    }
    out
}

/// Whether an edge belongs to a roundabout: a small ring with traffic one way,
/// counterclockwise.
fn circles(roads: &RoadGraph, first: usize) -> bool {
    /// Meters around the largest roundabouts.
    const AROUND: f64 = 300.0;
    /// Meters around, squared, for the space inside; a circle has 4π, and a
    /// square has 16.
    const ROUND: f64 = 15.0;
    const PARTS: usize = 40;
    let one_way = |e: &RoadEdge| {
        let street = e.class > RoadClass::Motorway && e.class < RoadClass::Service;
        street && !e.lanes.is_empty() && e.lanes.iter().all(|l| l.forward)
    };
    let flat = |p: &[f32; 3]| DVec2::new(p[0].into(), p[1].into());
    let heading = |a: DVec2, b: DVec2| (b - a).to_angle();
    let (mut at, mut length, mut twice_area) = (first, 0.0, 0.0);
    if !one_way(&roads.edges[first]) {
        return false;
    }
    let origin = flat(&roads.edges[first].points[0]);
    for _ in 0..PARTS {
        let edge = &roads.edges[at];
        for w in edge.points.windows(2) {
            let (a, b) = (flat(&w[0]), flat(&w[1]));
            length += a.distance(b);
            twice_area += (a - origin).perp_dot(b - origin);
        }
        if length > AROUND {
            return false;
        }
        let n = edge.points.len();
        let arrives = heading(flat(&edge.points[n - 2]), flat(&edge.points[n - 1]));
        let left = |e: &EdgeIx| {
            let p = &roads.edges[e.ix()].points;
            angle_between(heading(flat(&p[0]), flat(&p[1])), arrives)
        };
        // Streets leave the ring to the right.
        let next = roads.nodes[edge.to.ix()]
            .edges
            .iter()
            .filter(|e| roads.edges[e.ix()].from == edge.to && one_way(&roads.edges[e.ix()]))
            .max_by(|a, b| left(a).total_cmp(&left(b)));
        match next {
            Some(e) if e.ix() == first => {
                return twice_area > 0.0 && length * length < ROUND * twice_area / 2.0;
            }
            Some(e) => at = e.ix(),
            None => break,
        }
    }
    false
}

fn roundabouts(roads: &RoadGraph, path: &RoadPath) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for leg in &path.legs {
        let Some(e) = leg.edge else { continue };
        let (start, end) = (f64::from(leg.start), f64::from(leg.end));
        if !leg.forward || !circles(roads, e as usize) {
            continue;
        }
        match out.last_mut() {
            Some(l) if start - l.1 < 1.0 => l.1 = end,
            _ => out.push((start, end)),
        }
    }
    out
}

impl Course {
    /// `stops` are the places to serve, in meters along the path.
    pub fn new(roads: Option<&RoadGraph>, path: RoadPath, stops: &[f64]) -> Self {
        let n = (path.length() / STEP) as usize + 2;
        let mut limits = vec![None; n];
        let mut inside = vec![false; n];
        let ride = ride(&path, n);
        // The ramps to an underground station are open road.
        let level = |i: usize| {
            let (a, b) = (i.saturating_sub(RUN), (i + RUN).min(n - 1));
            (ride[b] - ride[a]).abs() < RAMP * (b - a) as f64 * STEP
        };
        // Beside a freeway, only the platform's part of a ramp is the station.
        let platform = |i: usize| {
            let at = i as f64 * STEP;
            stops.iter().any(|s| (s - 60.0..s + 20.0).contains(&at))
        };
        if let Some(roads) = roads {
            let mut ramp = false;
            for leg in &path.legs {
                let Some(e) = leg.edge else { continue };
                let edge = &roads.edges[e as usize];
                ramp = edge.class == RoadClass::Motorway || ramp && station(edge);
                let from = (f64::from(leg.start) / STEP).floor() as usize;
                let to = ((f64::from(leg.end) / STEP).ceil() as usize).min(n);
                if station(edge) {
                    let from = from.min(to);
                    for (k, inside) in inside[from..to].iter_mut().enumerate() {
                        *inside = level(from + k) && (!ramp || platform(from + k));
                    }
                }
                let limit = edge.speed_limit;
                if limit <= 0.0 {
                    continue;
                }
                limits[from.min(to)..to].fill(Some(limit));
            }
        }
        let roundabouts = roads.map_or_else(Vec::new, |r| roundabouts(r, &path));
        let mut crawl = inside.clone();
        for c in &path.controls {
            if !circled(&roundabouts, c) && matches!(c.turn, Turn::Left | Turn::Right | Turn::UTurn)
            {
                let from = ((c.dist - 2.0).max(0.0) / STEP) as usize;
                let to = ((c.exit + 6.0) / STEP).ceil() as usize;
                crawl[from.min(n)..to.min(n)].fill(true);
            }
        }
        let curves = (0..n)
            .map(|i| {
                let s = i as f64 * STEP;
                let curve = (LATERAL / curvature(&path, s).abs().max(1e-6)).sqrt();
                let v = curve.max(SLOWEST) as f32;
                if crawl[i] { v.min(CRAWL) } else { v }
            })
            .collect();
        Self {
            crossings: crossings(&path),
            swings: Vec::new(),
            roundabouts,
            ride,
            station: inside,
            yard: None,
            path: Arc::new(path),
            curves,
            limits,
        }
    }

    /// Marks the right turns which the path takes wide.
    pub fn widen(&mut self, swings: &[Swing]) {
        self.swings = swings.to_vec();
        let count = self.curves.len();
        for turn in swings.as_chunks::<2>().0 {
            let i = |s: f32| ((f64::from(s) / STEP) as usize).min(count);
            for v in &mut self.curves[i(turn[0].end)..i(turn[1].end)] {
                *v = v.min(CRAWL);
            }
        }
    }

    /// Where the front of the bus is around the turn at `c`.
    pub fn turned(&self, c: &ControlPoint) -> f64 {
        let end = c.exit + 6.0;
        let drawn = self
            .swings
            .as_chunks::<2>()
            .0
            .iter()
            .find(|t| f64::from(t[0].start) < c.exit && c.dist < f64::from(t[1].end));
        drawn.map_or(end, |t| end.max(t[1].end.into()))
    }

    pub fn length(&self) -> f64 {
        self.path.length()
    }

    /// Lowers the limit between two places.
    pub fn restrict(&mut self, from: f64, to: f64, limit: f32) {
        let n = self.limits.len();
        let i = |s: f64| ((s.max(0.0) / STEP) as usize).min(n);
        for l in &mut self.limits[i(from)..i(to)] {
            *l = Some(l.map_or(limit, |l| l.min(limit)));
        }
    }

    pub fn yard(&self) -> Option<[f64; 2]> {
        self.yard
    }

    /// Makes a part of the way belong to a garage, where 5 mph is the limit.
    pub fn enclose(&mut self, from: f64, to: f64) {
        self.yard = Some([from, to]);
        let n = self.station.len();
        let i = |s: f64| ((s.max(0.0) / STEP) as usize).min(n);
        self.station[i(from)..i(to)].fill(true);
        for v in &mut self.curves[i(from)..i(to)] {
            *v = v.min(CRAWL);
        }
    }

    /// Makes buses stop for the tracks before the intersection at `place`.
    pub fn stop_before(&mut self, place: DVec2) {
        let (dist, left) = self.path.project(place, 0.0..self.length());
        let Some(c) = self
            .path
            .controls
            .iter()
            .find(|c| left.abs() < 30.0 && c.dist - 20.0 < dist && dist < c.exit + 20.0)
        else {
            return;
        };
        if let Some(r) = self
            .crossings
            .iter_mut()
            .find(|r| r.dist > c.dist && r.dist < c.exit + 80.0)
        {
            r.dist = c.dist;
            r.exempt = false;
        }
    }

    /// Whether the place is inside a bus station, where 5 mph is the limit.
    pub fn in_station(&self, dist: f64) -> bool {
        let i = (dist.max(0.0) / STEP) as usize;
        self.station.get(i).copied().unwrap_or(false)
    }

    /// Whether all lanes at `dist` go the same way.
    pub fn one_way(&self, roads: &RoadGraph, dist: f64) -> bool {
        let edge = self.path.leg_at(dist).and_then(|l| l.edge);
        edge.is_some_and(|e| {
            let lanes = &roads.edges[e as usize].lanes;
            !lanes.is_empty() && lanes.iter().all(|a| a.forward == lanes[0].forward)
        })
    }

    pub fn at(&self, dist: f64) -> (DVec3, f64) {
        self.path.at(dist)
    }

    /// Elevation of the driving line.
    pub fn ride(&self, dist: f64) -> f64 {
        let x = (dist / STEP).clamp(0.0, (self.ride.len() - 1) as f64);
        let i = (x as usize).min(self.ride.len().saturating_sub(2));
        let next = self.ride[(i + 1).min(self.ride.len() - 1)];
        self.ride[i] + (next - self.ride[i]) * (x - i as f64)
    }

    pub fn limit(&self, dist: f64) -> Option<f32> {
        *self.limits.get((dist.max(0.0) / STEP) as usize)?
    }

    /// Highest speed now which still allows slowing at `brake` for everything
    /// within `ahead` meters.  A slick road takes `share` of the limit, and
    /// `grip` of the speed in curves.
    pub fn speed_ahead(&self, dist: f64, ahead: f64, brake: f64, share: f64, grip: f64) -> f64 {
        let first = (dist.max(0.0) / STEP) as usize;
        let last = ((dist.max(0.0) + ahead) / STEP) as usize;
        self.curves
            .iter()
            .zip(&self.limits)
            .enumerate()
            .skip(first)
            .take(last.saturating_sub(first) + 1)
            .map(|(i, (&curve, limit))| {
                let gap = (i as f64 * STEP - dist).max(0.0);
                let limit = limit.map_or(DEFAULT_LIMIT, f64::from);
                let v = (f64::from(curve) * grip).min(limit * share);
                (v * v + 2.0 * brake * gap).sqrt()
            })
            .fold(f64::INFINITY, f64::min)
    }

    pub fn curvature(&self, dist: f64) -> f64 {
        curvature(&self.path, dist)
    }

    /// Whether the front axle at `dist` is on or right beside a turn which the
    /// path takes as wide as the rear wheels need.
    pub fn drawn(&self, dist: f64) -> bool {
        // The curvature at a place counts what lies this close.
        self.swings
            .iter()
            .any(|w| (f64::from(w.start) - HALF..f64::from(w.end) + HALF).contains(&dist))
    }

    /// The next turn within `ahead` meters of the front axle at `dist` for which
    /// the bus needs lanes of traffic the other way, in the old street, the new
    /// one, or both.
    pub fn sweep(&self, dist: f64, ahead: f64) -> Option<[Swing; 2]> {
        self.swings.as_chunks::<2>().0.iter().find_map(|turn| {
            let (from, to) = (f64::from(turn[0].start), f64::from(turn[1].end));
            let near = from < dist + ahead && to > dist;
            let oncoming = turn.iter().any(|w| w.oncoming);
            (near && oncoming).then_some(*turn)
        })
    }

    /// The next tracks across the street, up to `behind` meters past them.
    pub fn crossing_ahead(&self, dist: f64, behind: f64) -> Option<&RailCrossing> {
        self.crossings.iter().find(|c| c.end + behind > dist)
    }

    /// Meters which the rear of a bus cuts to the inside of a bend.
    pub fn cut(&self, dist: f64, base: f64) -> f64 {
        (0.5 * base * base * self.curvature(dist).abs()).min(2.5)
    }

    /// Which way the driver turns at an intersection of streets.
    pub fn turn(&self, c: &ControlPoint) -> Turn {
        if circled(&self.roundabouts, c) {
            Turn::Through
        } else {
            c.turn
        }
    }

    /// Intersections within `range` which the driver must stop or look for.
    pub fn controls_ahead(&self, dist: f64, range: f64) -> &[ControlPoint] {
        self.path.controls_ahead(dist, range)
    }
}

/// Whether an intersection is part of a roundabout.
fn circled(roundabouts: &[(f64, f64)], c: &ControlPoint) -> bool {
    roundabouts
        .iter()
        .any(|&(from, to)| c.exit > from - 1.0 && c.dist < to + 1.0)
}

/// Meters on each side over which the curvature is averaged.
const HALF: f64 = 5.0;

/// 1/m, positive to the left, averaged over a wheelbase.
fn curvature(path: &RoadPath, dist: f64) -> f64 {
    let (a, b) = (path.at(dist - HALF).1, path.at(dist + HALF).1);
    angle_between(b, a) / (2.0 * HALF)
}

/// `a - b`, from -π to π.
pub fn angle_between(a: f64, b: f64) -> f64 {
    (a - b + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

/// Whether a bus must come to a stop at a control, whatever the traffic.
pub fn full_stop(control: Control) -> bool {
    matches!(control, Control::AllWayStop | Control::MinorStop)
}

#[cfg(test)]
mod tests {
    use rtd_core::world::{Lane, LaneKind, NodeIx, RoadNode, Surface};

    use super::*;

    /// Streets one way along the sides of a polygon.
    fn ring(corners: &[DVec2]) -> RoadGraph {
        let n = corners.len();
        let point = |i: usize| [corners[i % n].x as f32, corners[i % n].y as f32, 0.0];
        let edge = |i: usize| RoadEdge {
            from: NodeIx(i as u32),
            to: NodeIx(((i + 1) % n) as u32),
            points: vec![point(i), point(i + 1)],
            control_from: Control::None,
            control_to: Control::None,
            class: RoadClass::Tertiary,
            link: false,
            name: None,
            ref_: None,
            speed_limit: 0.0,
            lanes: vec![Lane {
                kind: LaneKind::Drive,
                forward: true,
                width: 5.0,
                turns: 0,
            }],
            sidewalk_left: false,
            sidewalk_right: false,
            curb: None,
            bridge: false,
            tunnel: false,
            layer: 0,
            surface: Surface::Asphalt,
            lit: false,
            traced: None,
        };
        let node = |i: usize| RoadNode {
            pos: point(i),
            control: Control::None,
            junction: None,
            crosswalk: false,
            edges: vec![EdgeIx(i as u32), EdgeIx(((i + n - 1) % n) as u32)],
        };
        RoadGraph {
            nodes: (0..n).map(node).collect(),
            edges: (0..n).map(edge).collect(),
            ..RoadGraph::default()
        }
    }

    #[test]
    fn a_small_round_ring_is_a_roundabout() {
        let circle = |radius: f64, side: f64| -> Vec<DVec2> {
            (0..12)
                .map(|i| DVec2::from_angle(side * f64::from(i) * std::f64::consts::TAU / 12.0))
                .map(|p| p * radius)
                .collect()
        };
        assert!(circles(&ring(&circle(18.0, 1.0)), 0));
        assert!(!circles(&ring(&circle(18.0, -1.0)), 0), "clockwise");
        assert!(!circles(&ring(&circle(90.0, 1.0)), 0), "too large");
        let block = [(0.0, 0.0), (60.0, 0.0), (60.0, 20.0), (0.0, 20.0)];
        assert!(!circles(&ring(&block.map(DVec2::from)), 0), "a city block");
    }
}
