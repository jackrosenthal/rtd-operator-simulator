//! Rail platforms, which climb with the track that runs along them, and the
//! raised platforms beside bus lanes.

use glam::{DVec2, Vec2};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::{AreaKind, EdgeIx, RailKind, Tile};

use super::{CURB, SurfaceBuilder, ribbon};

/// Meters above the rail, from RTD's design criteria: 6 and 48 inches.
pub const LIGHT_RAIL: f64 = 0.152;
pub const COMMUTER_RAIL: f64 = 1.219;
/// Meters above the street, from RTD's 13 inches for LYNX.
pub const BUS: f64 = 0.33;

/// Top of one platform: a plane, since the track beside a platform keeps one
/// grade.
#[derive(Clone, Debug)]
pub struct Deck {
    /// Counterclockwise, in world meters.
    pub outline: Vec<Vec2>,
    pub kind: RailKind,
    center: DVec2,
    top: f64,
    /// Rise per meter east and north.
    grade: DVec2,
}

impl Deck {
    /// Height of the plane, inside the outline and beyond.
    pub fn height(&self, p: DVec2) -> f64 {
        self.top + self.grade.dot(p - self.center)
    }

    pub fn grade(&self) -> DVec2 {
        self.grade
    }

    pub fn holds(&self, p: DVec2) -> bool {
        let p = p.as_vec2();
        let r = &self.outline;
        let mut inside = false;
        for i in 0..r.len() {
            let (a, b) = (r[i], r[(i + 1) % r.len()]);
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
                inside = !inside;
            }
        }
        inside
    }
}

/// Median beside a bus lane, whose middle stands higher than a curb.
#[derive(Clone, Debug)]
pub(super) struct Raised {
    line: Vec<DVec2>,
    /// Meters to the right of the line.
    offset: f64,
    half: f64,
    /// Whether the platform ramps down at the start and the end of the line.
    ramps: [bool; 2],
}

impl Raised {
    /// Meters of the platform's top above a curb's.
    pub fn lift(&self, p: DVec2) -> f64 {
        let mut before = 0.0;
        let mut best = (f64::MAX, 0.0, 0.0);
        for w in self.line.windows(2) {
            let (d, q) = (w[1] - w[0], p - w[0]);
            let length = d.length();
            let dir = d.normalize_or_zero();
            let t = q.dot(dir).clamp(0.0, length);
            let gap = q.distance(dir * t);
            if gap < best.0 {
                best = (gap, before + t, -dir.perp_dot(q));
            }
            before += length;
        }
        let (_, s, side) = best;
        if (side - self.offset).abs() > self.half {
            return 0.0;
        }
        // Up from the end where buses come in, and down to the crosswalk.
        let up = |on: bool, d: f64| if on { d.clamp(0.0, 1.0) } else { 1.0 };
        let share = up(self.ramps[0], (s - 9.5) / 3.5).min(up(self.ramps[1], (before - s) / 5.5));
        (BUS - CURB) * share
    }
}

struct Beside {
    distance: f64,
    z: f64,
    dir: DVec2,
    kind: RailKind,
}

impl SurfaceBuilder {
    pub(super) fn decks(&self, tile: &Tile) -> Vec<Deck> {
        tile.areas
            .iter()
            .filter(|a| a.kind == AreaKind::Platform)
            .filter_map(|a| {
                let outline: Vec<Vec2> = a.shape.outer.iter().map(|&p| p.into()).collect();
                self.deck(outline, a.base?.into())
            })
            .collect()
    }

    pub(super) fn raised(&self, tile: &Tile) -> Vec<Raised> {
        let lo = tile.id.origin();
        self.edges_within(lo, lo + TILE_SIZE)
            .into_iter()
            .filter_map(|ix| self.raise(ix))
            .collect()
    }

    fn raise(&self, ix: EdgeIx) -> Option<Raised> {
        let e = &self.roads.edges[ix.ix()];
        let width = ribbon::platform(e)?;
        let ramps = [e.from, e.to].map(|n| {
            ribbon::continuation(&self.roads, ix, n)
                .and_then(|n| ribbon::platform(&self.roads.edges[n.ix()]))
                .is_none()
        });
        Some(Raised {
            line: e
                .points
                .iter()
                .map(|p| DVec2::new(p[0].into(), p[1].into()))
                .collect(),
            offset: e.lane_offset(1).into(),
            half: width / 2.0 + 0.3,
            ramps,
        })
    }

    /// `base` is the rough height, which picks among tracks on several levels.
    fn deck(&self, outline: Vec<Vec2>, base: f64) -> Option<Deck> {
        const NEAR: f64 = 16.0;
        // Pieces of a platform at a tile's edge agree when both look this far.
        const REACH: f64 = 30.0;
        let center = outline.iter().map(|p| p.as_dvec2()).sum::<DVec2>() / outline.len() as f64;
        let first = self.track_beside(center, base, NEAR, None)?;
        let dir = first.dir;
        let along = |p: &Vec2| dir.dot(p.as_dvec2() - center);
        let lo = outline.iter().map(along).fold(-REACH, f64::min);
        let hi = outline.iter().map(along).fold(REACH, f64::max);
        const STEPS: usize = 12;
        let points: Vec<(f64, f64)> = (0..=STEPS)
            .filter_map(|i| {
                let u = lo + (hi - lo) * i as f64 / STEPS as f64;
                let t = self.track_beside(center + dir * u, base, NEAR, Some(dir))?;
                Some((u, t.z))
            })
            .collect();
        let n = points.len().max(1) as f64;
        let (mu, mz) = points
            .iter()
            .fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
        let (uu, uz) = points.iter().fold((0.0, 0.0), |s, p| {
            (s.0 + (p.0 - mu).powi(2), s.1 + (p.0 - mu) * (p.1 - mz))
        });
        let grade = if uu > 1.0 { uz / uu } else { 0.0 };
        let track = if points.is_empty() {
            first.z
        } else {
            mz - grade * mu
        };
        let step = match first.kind {
            RailKind::LightRail => LIGHT_RAIL,
            _ => COMMUTER_RAIL,
        };
        Some(Deck {
            outline,
            kind: first.kind,
            center,
            top: track + step,
            grade: dir * grade,
        })
    }

    fn track_beside(
        &self,
        p: DVec2,
        base: f64,
        reach: f64,
        along: Option<DVec2>,
    ) -> Option<Beside> {
        self.rails_within(p - reach, p + reach)
            .into_iter()
            .map(|e| &self.rails.edges[e.ix()])
            .filter(|e| e.kind != RailKind::Freight)
            .flat_map(|e| e.points.windows(2).map(move |w| (e.kind, w)))
            .filter_map(|(kind, w)| {
                let [a, b] = [w[0], w[1]].map(|q| DVec2::new(q[0].into(), q[1].into()));
                let d = b - a;
                let t = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
                let z = f64::from(w[0][2]) + f64::from(w[1][2] - w[0][2]) * t;
                let dir = d.normalize_or_zero();
                let distance = p.distance(a + d * t);
                let fits = distance < reach
                    && (z - base).abs() < 4.5
                    && along.is_none_or(|v| v.dot(dir).abs() > 0.9);
                fits.then_some(Beside {
                    distance,
                    z,
                    dir,
                    kind,
                })
            })
            .min_by(|a, b| a.distance.total_cmp(&b.distance))
    }
}
