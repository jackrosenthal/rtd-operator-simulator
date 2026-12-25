use std::ops::Range;

use geo::{LineString, Simplify};
use glam::{DVec2, DVec3};
use rtd_core::network::{PathLeg, Shape};
use rtd_core::world::{Control, EdgeIx, JunctionIx, NodeIx, RoadEdge, RoadGraph};

use crate::angle_between;
use crate::surface::ribbon::minor;

/// A drivable line over the road graph: a scheduled shape, or a computed route.
/// Distances are meters along the line.
#[derive(Clone, Debug)]
pub struct RoadPath {
    pub points: Vec<DVec3>,
    /// Cumulative meters; same length as `points`.
    pub dist: Vec<f64>,
    pub legs: Vec<PathLeg>,
    /// In travel order.
    pub controls: Vec<ControlPoint>,
}

/// An intersection or a crossing which the path passes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlPoint {
    /// Where the path reaches the first node of the intersection.  The stop
    /// line lies before the node.
    pub dist: f64,
    /// Where the path leaves the last node of the intersection.
    pub exit: f64,
    pub node: NodeIx,
    pub junction: Option<JunctionIx>,
    /// What traffic on the path must obey.
    pub control: Control,
    /// Edge the path arrives on.
    pub approach: EdgeIx,
    pub turn: Turn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Through,
    Left,
    Right,
    UTurn,
}

impl Turn {
    /// `angle` is the change of heading in radians, positive to the left.
    pub fn from_angle(angle: f64) -> Self {
        match angle.to_degrees() {
            a if a.abs() > 160.0 => Self::UTurn,
            a if a > 35.0 => Self::Left,
            a if a < -35.0 => Self::Right,
            _ => Self::Through,
        }
    }
}

/// Headings at the start and the end of an edge, facing the travel direction.
pub(crate) fn headings(edge: &RoadEdge, forward: bool) -> (f64, f64) {
    let p = |i: usize| DVec2::new(edge.points[i][0] as f64, edge.points[i][1] as f64);
    let n = edge.points.len();
    let angle = |d: DVec2| d.y.atan2(d.x);
    if forward {
        (angle(p(1) - p(0)), angle(p(n - 1) - p(n - 2)))
    } else {
        (angle(p(n - 2) - p(n - 1)), angle(p(0) - p(1)))
    }
}

/// `(node, control)` at the end of an edge.
pub(crate) fn arrival(edge: &RoadEdge, forward: bool) -> (NodeIx, Control) {
    if forward {
        (edge.to, edge.control_to)
    } else {
        (edge.from, edge.control_from)
    }
}

impl RoadPath {
    pub fn new(roads: &RoadGraph, points: Vec<DVec3>, dist: Vec<f64>, legs: Vec<PathLeg>) -> Self {
        let controls = controls(roads, &legs);
        let (points, dist) = round(&points, &dist);
        Self {
            points,
            dist,
            legs,
            controls,
        }
    }

    pub fn from_shape(roads: &RoadGraph, shape: &Shape) -> Self {
        Self::new(
            roads,
            shape.path.iter().map(|p| p.map(f64::from).into()).collect(),
            shape.dist.iter().map(|&d| d as f64).collect(),
            shape.legs.clone(),
        )
    }

    pub fn length(&self) -> f64 {
        self.dist.last().copied().unwrap_or(0.0)
    }

    /// Position and heading at a distance, clamped to the path.
    pub fn at(&self, dist: f64) -> (DVec3, f64) {
        let i = self
            .dist
            .partition_point(|&d| d <= dist)
            .clamp(1, self.dist.len() - 1);
        let (a, d) = (self.points[i - 1], self.points[i] - self.points[i - 1]);
        let length = self.dist[i] - self.dist[i - 1];
        let f = if length > 0.0 {
            ((dist - self.dist[i - 1]) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (a + d * f, d.y.atan2(d.x))
    }

    /// Distance along the path of the point closest to `p`, and meters left of
    /// the path.  Search only part of a path which crosses or repeats itself,
    /// e.g., 50 m around the last answer.
    pub fn project(&self, p: DVec2, within: Range<f64>) -> (f64, f64) {
        let first = self.dist.partition_point(|&d| d <= within.start).max(1);
        let last = self.dist.partition_point(|&d| d < within.end).max(first);
        let mut best = (f64::INFINITY, within.start, 0.0);
        for i in first..=last.min(self.dist.len() - 1) {
            let a = self.points[i - 1].truncate();
            let d = self.points[i].truncate() - a;
            let f = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let gap = (a + d * f).distance(p);
            if gap < best.0 {
                let left = gap.copysign(d.perp_dot(p - a));
                let along = self.dist[i - 1] + (self.dist[i] - self.dist[i - 1]) * f;
                best = (gap, along, left);
            }
        }
        (best.1, best.2)
    }

    /// The part of the map-matched route at a distance.
    pub fn leg_at(&self, dist: f64) -> Option<&PathLeg> {
        let i = self.legs.partition_point(|l| l.end as f64 <= dist);
        self.legs.get(i).filter(|l| l.start as f64 <= dist)
    }

    /// Intersections and crossings which the path reaches within `range`
    /// meters after `dist`.
    pub fn controls_ahead(&self, dist: f64, range: f64) -> &[ControlPoint] {
        let a = self.controls.partition_point(|c| c.dist < dist);
        let b = self.controls.partition_point(|c| c.dist <= dist + range);
        &self.controls[a..b.max(a)]
    }
}

/// Turns the slight corners of a line into curves, which stay within half a
/// meter of the line.  Tight bends stay as they are.
fn round(points: &[DVec3], dist: &[f64]) -> (Vec<DVec3>, Vec<f64>) {
    const TOLERANCE: f64 = 0.2;
    /// Radians.
    const SLIGHT: f64 = 0.15;
    /// Meters between the points of a curve.
    const STEP: f64 = 3.0;
    if points.len() < 3 {
        return (points.to_vec(), dist.to_vec());
    }
    let flat: LineString = points.iter().map(|p| (p.x, p.y)).collect();
    let kept = flat.simplify_idx(TOLERANCE);
    let xy = |n: usize| points[kept[n]].truncate();
    let length = |n: usize| (dist[kept[n + 1]] - dist[kept[n]]).max(1e-9);
    let last = kept.len() - 1;
    let turns: Vec<f64> = (0..=last)
        .map(|n| match n {
            0 => 0.0,
            n if n == last => 0.0,
            n => (xy(n) - xy(n - 1)).angle_to(xy(n + 1) - xy(n)).abs(),
        })
        .collect();
    let tight = |n: usize| turns[n].max(turns[n + 1]) > SLIGHT;
    // Meters of the curve at a corner, before and after.
    let reach = |n: usize| {
        if n == 0 || n == last || turns[n] < 1e-3 || tight(n - 1) || tight(n) {
            return 0.0;
        }
        (4.0 * TOLERANCE / turns[n]).min(length(n - 1).min(length(n)) / 2.0)
    };
    let height = |s: f64| {
        let i = dist.partition_point(|&d| d <= s).clamp(1, dist.len() - 1);
        let f = (s - dist[i - 1]) / (dist[i] - dist[i - 1]).max(1e-9);
        points[i - 1].z + (points[i].z - points[i - 1].z) * f.clamp(0.0, 1.0)
    };
    let (mut out, mut along) = (vec![points[0]], vec![dist[0]]);
    let mut add = |p: DVec2, s: f64| {
        if s > along[along.len() - 1] + 0.01 {
            out.push(p.extend(height(s)));
            along.push(s);
        }
    };
    for n in 0..last {
        let (a, b) = (kept[n], kept[n + 1]);
        let (from, to) = (dist[a] + reach(n), dist[b] - reach(n + 1));
        let straight = |s: f64| xy(n).lerp(xy(n + 1), (s - dist[a]) / length(n));
        for (p, &s) in points[a + 1..b].iter().zip(&dist[a + 1..b]) {
            if tight(n) {
                add(p.truncate(), s);
            } else if s > from && s < to {
                add(straight(s), s);
            }
        }
        add(straight(to), to);
        let curve = reach(n + 1);
        if curve > 0.0 {
            let corner = xy(n + 1);
            let end = corner.lerp(xy(n + 2), curve / length(n + 1));
            let count = (2.0 * curve / STEP).ceil().max(2.0) as usize;
            for k in 1..=count {
                let t = k as f64 / count as f64;
                let on = straight(to).lerp(corner, t).lerp(corner.lerp(end, t), t);
                add(on, to + 2.0 * curve * t);
            }
        }
    }
    let end = out.len() - 1;
    (out[end], along[end]) = (points[points.len() - 1], dist[dist.len() - 1]);
    (out, along)
}

fn controls(roads: &RoadGraph, legs: &[PathLeg]) -> Vec<ControlPoint> {
    let mut out: Vec<ControlPoint> = Vec::new();
    // Heading on entering the last intersection in `out`.
    let mut entry = 0.0;
    for (i, leg) in legs.iter().enumerate() {
        let Some(e) = leg.edge else { continue };
        let edge = &roads.edges[e as usize];
        let (node, control) = arrival(edge, leg.forward);
        let junction = roads.nodes[node.ix()].junction;
        if junction.is_none() && control == Control::None {
            continue;
        }
        // Drivers stop before they leave a driveway or a parking lot, where the
        // map has no signs.
        let sorted = |j: JunctionIx| roads.junctions[j.ix()].control != Control::None;
        let control = match control {
            Control::None if minor(edge.class) && junction.is_some_and(sorted) => {
                Control::MinorStop
            }
            c => c,
        };
        let end = leg.end as f64;
        let into = headings(edge, leg.forward).1;
        let onward = legs
            .get(i + 1)
            .and_then(|l| Some(headings(&roads.edges[l.edge? as usize], l.forward).0));
        let inside = i > 0
            && junction.is_some()
            && out.last().is_some_and(|c| {
                // The leg started at the intersection's previous node.
                c.junction == junction && (c.exit - leg.start as f64).abs() < 1.0
            });
        if !inside {
            entry = into;
            out.push(ControlPoint {
                dist: end,
                exit: end,
                node,
                junction,
                control,
                approach: EdgeIx(e),
                turn: Turn::Through,
            });
        }
        if let Some(c) = out.last_mut() {
            c.exit = end;
            if c.control == Control::None {
                c.control = control;
            }
            if let Some(h) = onward {
                c.turn = Turn::from_angle(angle_between(h, entry));
            }
        }
    }
    out
}
