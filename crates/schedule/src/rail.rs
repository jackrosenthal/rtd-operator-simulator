//! Rail facts along a trip's path.

use glam::DVec2;
use rtd_core::network::*;

use crate::Schedule;
use crate::curated::Confidence;

/// How far a limit's ends may lie from the path, in meters.
const TOLERANCE: f64 = 60.0;

/// A speed limit over part of a pattern's path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpeedZone {
    /// Meters along the shape.
    pub start: f64,
    pub end: f64,
    /// m/s
    pub speed: f64,
    pub confidence: Confidence,
}

impl Schedule {
    /// Speed limits along a rail pattern, by distance.  Zones may leave gaps
    /// where no source gives a limit.
    pub fn speed_zones(&self, pattern: PatternIx) -> Vec<SpeedZone> {
        let pattern = &self.net.patterns[pattern.ix()];
        let route = &self.net.routes[pattern.route.ix()];
        let shape = &self.net.shapes[pattern.shape.ix()];
        let mut zones: Vec<_> = self
            .curated
            .rail_speeds
            .iter()
            .filter(|l| l.mode == route.mode)
            .filter(|l| l.line.as_ref().is_none_or(|n| *n == route.short_name))
            .filter_map(|l| {
                let (a, b) = (nearest(shape, l.start)?, nearest(shape, l.end)?);
                Some(SpeedZone {
                    start: a.min(b),
                    end: a.max(b),
                    speed: l.mph as f64 * 0.44704,
                    confidence: l.confidence,
                })
            })
            .filter(|z| z.end - z.start > 1.0)
            .collect();
        zones.sort_by(|a, b| a.start.total_cmp(&b.start));
        zones
    }
}

/// Distance along the shape of the point closest to `p`.
pub(crate) fn nearest(shape: &Shape, p: DVec2) -> Option<f64> {
    let point = |i: usize| DVec2::new(shape.path[i][0] as f64, shape.path[i][1] as f64);
    let (gap, dist) = (1..shape.path.len())
        .map(|i| {
            let (a, d) = (point(i - 1), point(i) - point(i - 1));
            let f = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let (d0, d1) = (shape.dist[i - 1] as f64, shape.dist[i] as f64);
            ((a + d * f).distance(p), d0 + (d1 - d0) * f)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    (gap <= TOLERANCE).then_some(dist)
}
