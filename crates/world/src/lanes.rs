use glam::{DVec2, DVec3};
use rtd_core::world::{EdgeIx, LaneKind, RoadEdge, RoadGraph};
use rustc_hash::FxHashMap;

use crate::grid::Grid;
use crate::surface::ribbon::Drift;

const CELL: f64 = 32.0;
/// Height difference at which a road counts as another level, in meters.
const LEVEL: f64 = 4.0;
/// Meters of offset which a vehicle facing the wrong way outweighs.
const WRONG_WAY: f64 = 12.0;

/// A place in a lane.
#[derive(Clone, Copy, Debug)]
pub struct LaneHit {
    pub edge: EdgeIx,
    /// Position in `RoadEdge::lanes`.
    pub lane: usize,
    /// Meters along `RoadEdge::points`, which run against a backward lane.
    pub dist: f64,
    /// Meters left of the lane's center, facing the lane's travel direction.
    pub offset: f64,
    /// Meters outside the lane's edges; 0 inside the lane.
    pub outside: f64,
    /// Travel direction, in radians counterclockwise from east.
    pub heading: f64,
    /// Elevation of the way's centerline.
    pub height: f64,
}

/// A copy of the edge's geometry, so most segments are rejected without
/// following a pointer.
struct Segment {
    a: [f32; 3],
    b: [f32; 3],
    /// Half of the road's greatest width.
    half: f32,
    edge: u32,
    /// Meters along the edge at `a`.
    start: f32,
}

/// Finds lanes among some of the road graph's edges.
pub(crate) struct LaneIndex {
    segments: Vec<Segment>,
    grid: Grid,
    /// Edges whose lanes are traced, or taper to meet a wider road.
    drifts: FxHashMap<u32, Drift>,
}

/// Meters along each edge's `points`.
pub(crate) fn lengths(roads: &RoadGraph) -> Vec<f32> {
    let length = |e: &RoadEdge| -> f64 {
        let steps = e.points.windows(2);
        steps.map(|w| xy(w[0]).distance(xy(w[1]))).sum()
    };
    roads.edges.iter().map(|e| length(e) as f32).collect()
}

fn xy(p: [f32; 3]) -> DVec2 {
    DVec2::new(p[0] as f64, p[1] as f64)
}

impl LaneIndex {
    pub fn build(roads: &RoadGraph, include: impl Fn(&RoadEdge) -> bool) -> Self {
        let mut segments = Vec::new();
        let mut drifts = FxHashMap::default();
        for (e, edge) in roads.edges.iter().enumerate() {
            if !include(edge) {
                continue;
            }
            let mut start = 0.0;
            let mut half = edge.width() / 2.0;
            let drift = Drift::new(roads, EdgeIx(e as u32));
            if let Some(widest) = drift.widest() {
                half = half.max(widest as f32);
                drifts.insert(e as u32, drift);
            }
            for w in edge.points.windows(2) {
                segments.push(Segment {
                    a: w[0],
                    b: w[1],
                    half,
                    edge: e as u32,
                    start: start as f32,
                });
                start += xy(w[0]).distance(xy(w[1]));
            }
        }
        let boxes = segments.iter().map(|s| {
            let (a, b, half) = (xy(s.a), xy(s.b), s.half as f64);
            (a.min(b) - half, a.max(b) + half)
        });
        Self {
            grid: Grid::build(CELL, boxes),
            segments,
            drifts,
        }
    }

    /// How the lanes of an edge shift, where they do.
    pub fn drift(&self, edge: EdgeIx) -> Option<&Drift> {
        self.drifts.get(&edge.0)
    }

    pub fn nearest(
        &self,
        roads: &RoadGraph,
        p: DVec3,
        heading: Option<f64>,
        reach: f64,
        keep: impl Fn(EdgeIx, LaneKind) -> bool,
    ) -> Option<LaneHit> {
        let at = p.truncate();
        let facing = heading.map(DVec2::from_angle);
        // With the direction of travel; angles wait until the end.
        let mut best: Option<(f64, LaneHit, DVec2)> = None;
        let cells = self.grid.cells(at - reach, at + reach);
        self.grid.visit(cells, |i, _| {
            let s = &self.segments[i as usize];
            let (a, b, half) = (s.a, s.b, s.half as f64);
            let margin = s.half + reach as f32 + 0.1;
            let away =
                |i: usize, q: f32| q < a[i].min(b[i]) - margin || q > a[i].max(b[i]) + margin;
            if away(0, p.x as f32) || away(1, p.y as f32) {
                return;
            }
            let (from, d) = (xy(a), xy(b) - xy(a));
            let length = d.length();
            if length < 1e-6 {
                return;
            }
            let along = (at - from).dot(d) / length;
            let on = along.clamp(0.0, length);
            let beyond = (along - on).abs();
            // Positive to the right, as in `RoadEdge::lane_offset`.
            let right = -(d.perp_dot(at - from)) / length;
            if beyond > reach || right.abs() > reach + half {
                return;
            }
            let height = a[2] as f64 + (b[2] - a[2]) as f64 * on / length;
            let climb = (height - p.z).abs();
            if climb > LEVEL {
                return;
            }
            let agree = facing.map_or(0.0, |f| f.dot(d) / length);
            let edge = &roads.edges[s.edge as usize];
            let mut before = -edge.width() as f64 / 2.0;
            let drift = self.drifts.get(&s.edge);
            for (n, lane) in edge.lanes.iter().enumerate() {
                let (left, right_side) = drift.map_or_else(
                    || (before, before + lane.width as f64),
                    |d| d.sides(edge, n, s.start as f64 + on),
                );
                before += lane.width as f64;
                let (center, half) = ((left + right_side) / 2.0, (right_side - left) / 2.0);
                if !keep(EdgeIx(s.edge), lane.kind) {
                    continue;
                }
                let side = right - center;
                let outside = ((side.abs() - half).max(0.0)).hypot(beyond);
                if outside > reach {
                    continue;
                }
                let sign = if lane.forward { 1.0 } else { -1.0 };
                let astray = facing.map_or(0.0, |_| (1.0 - sign * agree) / 2.0 * WRONG_WAY);
                // The last term settles ties at shared lane edges.
                let cost = outside + astray + climb + side.abs() * 1e-3;
                if best.as_ref().is_none_or(|b| cost < b.0) {
                    let hit = LaneHit {
                        edge: EdgeIx(s.edge),
                        lane: n,
                        dist: s.start as f64 + on,
                        offset: -side * sign,
                        outside,
                        heading: 0.0,
                        height,
                    };
                    best = Some((cost, hit, d * sign));
                }
            }
        });
        best.map(|(_, hit, travel)| LaneHit {
            heading: travel.to_angle(),
            ..hit
        })
    }
}
