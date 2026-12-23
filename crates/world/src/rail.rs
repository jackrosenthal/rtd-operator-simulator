use glam::DVec3;
use rtd_core::network::{PathLeg, Shape};
use rtd_core::world::{RailEdge, RailEdgeIx, RailGraph, RailKind, RailNodeIx};

use crate::angle_between;

/// Meters between samples.
const STEP: f64 = 2.0;
/// Half of the windows, in meters, for tangent, curvature, and grade.
const TANGENT: f64 = 4.0;
const CURVE: f64 = 12.0;
const GRADE: f64 = 30.0;
/// Length over which cant and speed blend, in meters.
const TRANSITION: f64 = 30.0;
const GRAVITY: f64 = 9.81;
/// Lateral acceleration left to the riders, as a fraction of gravity: 3 inches
/// of unbalance over the 59 inches between rail centers.
const UNBALANCE: f64 = 0.05;
/// 6 inches of superelevation.
const MAX_CANT: f64 = 0.1;

/// Track along one trip, sampled by distance along the shape.
#[derive(Clone, Debug)]
pub struct RailPath {
    samples: Vec<Sample>,
    pub length: f64,
    pub legs: Vec<PathLeg>,
    /// In travel order.
    pub switches: Vec<Switch>,
}

#[derive(Clone, Copy, Debug)]
struct Sample {
    pos: DVec3,
    /// Horizontal heading, continuous along the path.
    heading: f64,
    grade: f64,
    curvature: f64,
    cant: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct TrackPoint {
    /// Centerline at top of rail.
    pub pos: DVec3,
    /// Unit vector toward increasing distance.
    pub tangent: DVec3,
    /// 1/m, positive in a left curve.
    pub curvature: f64,
    /// Rise over run.
    pub grade: f64,
    /// Radians, positive when the right rail is higher.  Estimated from the
    /// curve and the speed limit.
    pub cant: f64,
}

/// A turnout or a diamond on the path.
#[derive(Clone, Copy, Debug)]
pub struct Switch {
    pub dist: f64,
    pub node: RailNodeIx,
    pub kind: SwitchKind,
    /// The path takes the more curved leg.
    pub diverging: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwitchKind {
    /// The track divides ahead: the switch decides the route.
    Facing,
    /// Two tracks join.
    Trailing,
    /// Tracks cross without a choice.
    Diamond,
}

impl RailPath {
    pub fn from_shape(rails: &RailGraph, shape: &Shape) -> Self {
        let length = shape.dist.last().copied().unwrap_or(0.0) as f64;
        let n = (length / STEP).ceil() as usize + 1;
        let mut i = 1;
        let raw: Vec<DVec3> = (0..n)
            .map(|k| {
                let d = (k as f64 * STEP).min(length);
                while i + 1 < shape.dist.len() && (shape.dist[i] as f64) < d {
                    i += 1;
                }
                let p = |i: usize| DVec3::from(shape.path[i].map(f64::from));
                let (d0, d1) = (shape.dist[i - 1] as f64, shape.dist[i] as f64);
                let f = ((d - d0) / (d1 - d0).max(1e-9)).clamp(0.0, 1.0);
                p(i - 1).lerp(p(i), f)
            })
            .collect();
        let at = |k: usize, by: f64| -> (usize, usize) {
            let w = (by / STEP) as usize;
            (k.saturating_sub(w), (k + w).min(n - 1))
        };
        // Round the corners between map points slightly.
        let pos: Vec<DVec3> = (0..n)
            .map(|k| {
                if k == 0 || k == n - 1 {
                    raw[k]
                } else {
                    (raw[k - 1] + raw[k] * 2.0 + raw[k + 1]) / 4.0
                }
            })
            .collect();
        let mut heading = Vec::with_capacity(n);
        for k in 0..n {
            let (a, b) = at(k, TANGENT);
            let d = pos[b] - pos[a];
            let h = d.y.atan2(d.x);
            let last = heading.last().copied().unwrap_or(h);
            heading.push(last + angle_between(h, last));
        }
        let slope = |k: usize, by: f64, value: &dyn Fn(usize) -> f64| {
            let (a, b) = at(k, by);
            (value(b) - value(a)) / ((b - a) as f64 * STEP).max(1e-9)
        };
        let curvature: Vec<f64> = (0..n).map(|k| slope(k, CURVE, &|i| heading[i])).collect();
        let mut leg = 0;
        let cant: Vec<f64> = (0..n)
            .map(|k| {
                let d = k as f64 * STEP;
                while leg + 1 < shape.legs.len() && (shape.legs[leg].end as f64) < d {
                    leg += 1;
                }
                let edge = shape.legs.get(leg).and_then(|l| l.edge);
                edge.map_or(0.0, |e| cant(&rails.edges[e as usize], curvature[k]))
            })
            .collect();
        let mean = |k: usize| {
            let (a, b) = at(k, TRANSITION / 2.0);
            cant[a..=b].iter().sum::<f64>() / (b - a + 1) as f64
        };
        let samples = (0..n)
            .map(|k| Sample {
                pos: pos[k],
                heading: heading[k],
                grade: slope(k, GRADE, &|i| pos[i].z),
                curvature: curvature[k],
                cant: mean(k),
            })
            .collect();
        Self {
            samples,
            length,
            switches: switches(rails, &shape.legs),
            legs: shape.legs.clone(),
        }
    }

    /// Track at a distance along the shape.  Continues straight past either
    /// end.
    pub fn at(&self, dist: f64) -> TrackPoint {
        let last = self.samples.len() - 1;
        let on = dist.clamp(0.0, self.length);
        let k = ((on / STEP) as usize).min(last.saturating_sub(1));
        // The last sample may lie closer than a full step.
        let step = ((k + 1) as f64 * STEP).min(self.length) - k as f64 * STEP;
        let f = ((on - k as f64 * STEP) / step.max(1e-9)).clamp(0.0, 1.0);
        let (a, b) = (&self.samples[k], &self.samples[(k + 1).min(last)]);
        let mix = |x: f64, y: f64| x + (y - x) * f;
        let (heading, grade) = (mix(a.heading, b.heading), mix(a.grade, b.grade));
        let tangent = DVec3::new(heading.cos(), heading.sin(), grade).normalize();
        let past = dist - on;
        TrackPoint {
            pos: a.pos.lerp(b.pos, f) + tangent * past,
            tangent,
            curvature: if past == 0.0 {
                mix(a.curvature, b.curvature)
            } else {
                0.0
            },
            grade,
            cant: mix(a.cant, b.cant),
        }
    }

    pub fn edge_at(&self, dist: f64) -> Option<RailEdgeIx> {
        let i = self.legs.partition_point(|l| l.end as f64 <= dist);
        self.legs.get(i)?.edge.map(RailEdgeIx)
    }

    /// Switches within `range` meters after `dist`.
    pub fn switches_ahead(&self, dist: f64, range: f64) -> &[Switch] {
        let a = self.switches.partition_point(|s| s.dist < dist);
        let b = self.switches.partition_point(|s| s.dist <= dist + range);
        &self.switches[a..b.max(a)]
    }
}

/// Superelevation in radians which leaves riders the usual unbalance at the
/// speed limit.
fn cant(edge: &RailEdge, curvature: f64) -> f64 {
    if edge.in_street || edge.yard {
        return 0.0;
    }
    let speed = edge.speed_limit.map_or(
        match edge.kind {
            RailKind::LightRail => 24.6,
            _ => 35.3,
        },
        f64::from,
    );
    // Trains slow for curves which would need more than the limit.
    let balance = (speed * speed * curvature.abs() / GRAVITY).min(MAX_CANT + UNBALANCE);
    (balance - UNBALANCE).max(0.0).copysign(curvature)
}

fn switches(rails: &RailGraph, legs: &[PathLeg]) -> Vec<Switch> {
    // Heading along an edge when leaving the node at one of the edge's ends.
    let leaving = |e: u32, from_start: bool| {
        let p = &rails.edges[e as usize].points;
        let (a, b) = if from_start {
            (p[0], p[1])
        } else {
            (p[p.len() - 1], p[p.len() - 2])
        };
        ((b[1] - a[1]) as f64).atan2((b[0] - a[0]) as f64)
    };
    let mut out = Vec::new();
    for w in legs.windows(2) {
        let (Some(a), Some(b)) = (w[0].edge, w[1].edge) else {
            continue;
        };
        let edge = &rails.edges[a as usize];
        let node = if w[0].forward { edge.to } else { edge.from };
        let around = &rails.nodes[node.ix()].edges;
        if around.len() < 3 {
            continue;
        }
        let back = leaving(a, !w[0].forward);
        let onward = leaving(b, w[1].forward);
        // Edges which a train can roll onto from a heading.
        let ahead = |from: f64, skip: u32| {
            around
                .iter()
                .filter(move |e| e.0 != skip)
                .map(|e| leaving(e.0, rails.edges[e.ix()].from == node))
                .map(move |h| (std::f64::consts::PI - angle_between(h, from).abs()).abs())
                .filter(|bend| *bend < 0.6)
        };
        let bend =
            |from: f64, to: f64| (std::f64::consts::PI - angle_between(to, from).abs()).abs();
        let taken = bend(back, onward);
        let (exits, entries) = (ahead(back, a).count(), ahead(onward, b).count());
        let (kind, straightest) = if exits > 1 {
            (SwitchKind::Facing, ahead(back, a).fold(f64::MAX, f64::min))
        } else if entries > 1 {
            (
                SwitchKind::Trailing,
                ahead(onward, b).fold(f64::MAX, f64::min),
            )
        } else {
            (SwitchKind::Diamond, taken)
        };
        out.push(Switch {
            dist: w[0].end as f64,
            node,
            kind,
            diverging: taken > straightest + 1e-3,
        });
    }
    out
}
