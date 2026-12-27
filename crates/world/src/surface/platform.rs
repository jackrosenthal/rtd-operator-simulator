//! Rail platforms, which climb with the track that runs along them, and the
//! raised platforms beside bus lanes.

use std::f64::consts::FRAC_PI_2;

use glam::{DVec2, DVec3, Vec2};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::{AreaKind, EdgeIx, RailKind, RoadGraph, Tile};

use super::junction::Arm;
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

/// Raised platform beside a bus lane, from the end where buses come in to the
/// crosswalk.  Meters run along the road.
#[derive(Clone, Debug)]
pub struct Span {
    /// Edges in the direction of travel, and the meters before each.
    edges: Vec<(EdgeIx, f64)>,
    pub length: f64,
    /// Front of the wall toward buses which come in.
    pub nose: f64,
    /// Meters from the crosswalk's end to the raised part.
    pub ramp: f64,
}

impl Span {
    /// Room for the wall's nose with a curb on both sides.
    const NOSE: f64 = 2.3;
    /// From the nose to the foot of the short ramp behind the way out.
    const UP: f64 = 4.4;
    /// Level ground before the crosswalk.
    const LANDING: f64 = 2.2;
    /// Meters of pavement between the lanes and the curb.
    const INSET: f64 = 0.3;
    /// Radius of the curb's corners at the nose.
    const CORNER: f64 = 1.2;
    /// Meters between the curb's end and the end of the span.
    const OPEN: f64 = 2.0;

    /// The platform which the edge belongs to.
    pub fn new(g: &RoadGraph, ix: EdgeIx) -> Option<Self> {
        ribbon::platform(&g.edges[ix.ix()])?;
        let next = |ix: EdgeIx, ahead: bool| {
            let e = &g.edges[ix.ix()];
            let node = if ahead { e.to } else { e.from };
            let mut others = g.nodes[node.ix()].edges.iter().copied();
            others.find(|&o| {
                let o = &g.edges[o.ix()];
                (if ahead { o.from } else { o.to }) == node && ribbon::platform(o).is_some()
            })
        };
        let mut all = vec![ix];
        while let Some(o) = next(all[0], false).filter(|o| !all.contains(o)) {
            all.insert(0, o);
        }
        while let Some(o) = next(all[all.len() - 1], true).filter(|o| !all.contains(o)) {
            all.push(o);
        }
        let mut length = 0.0;
        let edges = all
            .into_iter()
            .map(|e| {
                let before = length;
                length += ribbon::length(&g.edges[e.ix()]);
                (e, before)
            })
            .collect();
        let mut span = Self {
            edges,
            length,
            nose: 0.0,
            ramp: (length - 38.6).clamp(6.4, 15.0),
        };
        let steps = (0..200).map(|i| 0.8 + 0.1 * f64::from(i));
        span.nose = steps
            .take_while(|&s| s < length / 2.0)
            .find(|&s| span.sides(g, s).is_some_and(|[a, b]| b - a >= Self::NOSE))
            .unwrap_or(5.4);
        Some(span)
    }

    /// Point on the road's line, the direction of travel, and the meters to the
    /// right at which the platform meets the bus lane and the other lanes.
    fn section(&self, g: &RoadGraph, s: f64) -> Option<(DVec3, DVec2, [f64; 2])> {
        let k = self.edges.partition_point(|e| e.1 <= s).max(1) - 1;
        let (ix, before) = self.edges[k];
        let e = &g.edges[ix.ix()];
        let drift = ribbon::Drift::new(g, ix);
        let s = (s - before).clamp(0.0, ribbon::length(e));
        let side = |i: usize, sign: f64| {
            let l = e.lanes.get(i)?;
            Some(f64::from(e.lane_offset(i)) + drift.lane(i, s) + sign * f64::from(l.width) / 2.0)
        };
        let left = side(0, 1.0)?;
        let right = side(2, -1.0).unwrap_or(left + ribbon::platform(e)?);
        let mut rest = s;
        let mut found = None;
        for w in e.points.windows(2) {
            let [a, b] = [w[0], w[1]].map(|p| DVec3::from(p.map(f64::from)));
            let d = a.truncate().distance(b.truncate());
            let dir = (b - a).truncate().normalize_or_zero();
            found = Some((a.lerp(b, (rest / d.max(1e-6)).min(1.0)), dir));
            if rest <= d {
                break;
            }
            rest -= d;
        }
        let (p, dir) = found?;
        Some((p, dir, [left, right]))
    }

    pub(super) fn first(&self) -> EdgeIx {
        self.edges[0].0
    }

    /// The curb around the platform, in world meters.
    pub(super) fn outline(&self, b: &SurfaceBuilder) -> Vec<DVec2> {
        const TURNS: u32 = 6;
        const STEP: f64 = 2.0;
        let g = &*b.roads;
        let r = Self::CORNER;
        let to = self.length - self.crossing(b).max(Self::OPEN);
        let count = ((to - r) / STEP).ceil().max(1.0) as u32;
        // Meters along the span, and in from the straight curb.
        let corner = (0..=TURNS)
            .map(|k| f64::from(k) * FRAC_PI_2 / f64::from(TURNS))
            .map(|a| (r * (1.0 - a.cos()), r * (1.0 - a.sin())));
        let straight = (1..=count).map(|k| (r + (to - r) * f64::from(k) / f64::from(count), 0.0));
        let (mut left, mut right) = (vec![], vec![]);
        for (s, inward) in corner.chain(straight) {
            let Some((p, dir, [a, b])) = self.section(g, s) else {
                continue;
            };
            let at = |side: f64| p.truncate() - dir.perp() * side;
            left.push(at(a + Self::INSET + inward));
            right.push(at(b - Self::INSET - inward));
        }
        left.extend(right.into_iter().rev());
        left
    }

    /// Meters at the end of the span which the crosswalk or the cross street
    /// takes.
    fn crossing(&self, b: &SurfaceBuilder) -> f64 {
        let g = &*b.roads;
        let (last, _) = self.edges[self.edges.len() - 1];
        let mut at = last;
        for _ in 0..6 {
            let node = g.edges[at.ix()].to;
            if let Some(j) = g.nodes[node.ix()].junction {
                let found = b.arms(j).iter().find_map(|arm| {
                    let k = arm.chain.iter().position(|&c| c == (last, false))?;
                    let before = arm.chain[..k].iter().map(|c| &g.edges[c.0.ix()]);
                    Some(clear(arm) - before.map(ribbon::length).sum::<f64>())
                });
                return found.unwrap_or(0.0);
            }
            match ribbon::strip_on(g, at, node) {
                Some(next) => at = next,
                None => break,
            }
        }
        0.0
    }

    fn sides(&self, g: &RoadGraph, s: f64) -> Option<[f64; 2]> {
        self.section(g, s).map(|(_, _, sides)| sides)
    }

    /// Meters between the bus lane and the other lanes.
    pub fn width(&self, g: &RoadGraph, s: f64) -> f64 {
        self.sides(g, s).map_or(0.0, |[a, b]| (b - a).max(0.0))
    }

    /// Where the platform meets the bus lane, at the height of the road's line.
    pub fn edge(&self, g: &RoadGraph, s: f64) -> Option<DVec3> {
        let (p, dir, [left, _]) = self.section(g, s)?;
        Some(p - (dir.perp() * left).extend(0.0))
    }

    /// Meters of the platform's top above the street.
    pub fn top(&self, s: f64) -> f64 {
        let up = (s - self.nose - Self::UP) / 3.5;
        let down = (self.length - s - Self::LANDING) / (self.ramp - 0.6 - Self::LANDING);
        CURB + (BUS - CURB) * up.min(down).clamp(0.0, 1.0)
    }

    /// Where [`Self::top`] bends: the feet and the heads of the two ramps.
    pub fn bends(&self) -> [f64; 4] {
        let up = self.nose + Self::UP;
        let down = self.length - self.ramp + 0.6;
        [up, up + 3.5, down, self.length - Self::LANDING]
    }
}

/// Meters from the node of an arm which stay clear of raised islands.
pub(super) fn clear(arm: &Arm) -> f64 {
    arm.clear() + if arm.crosswalk.is_some() { 0.5 } else { 0.0 }
}

/// Median beside a bus lane, whose middle stands higher than a curb.
#[derive(Clone, Debug)]
pub(super) struct Raised {
    line: Vec<DVec2>,
    /// Meters to the right of the line.
    offset: f64,
    half: f64,
    span: Span,
    /// Meters of the platform before the line.
    before: f64,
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
        self.span.top(self.before + s) - CURB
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
        let span = Span::new(&self.roads, ix)?;
        let before = span.edges.iter().find(|e| e.0 == ix)?.1;
        Some(Raised {
            line: e.points.iter().map(|&p| ribbon::xy(p)).collect(),
            offset: e.lane_offset(1).into(),
            half: width / 2.0 + 0.3,
            span,
            before,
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
