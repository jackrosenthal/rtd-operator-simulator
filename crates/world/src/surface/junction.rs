//! Intersections: how far each arm's pavement belongs to the junction, corner
//! curves, crosswalks, and stop lines.

use std::f64::consts::FRAC_PI_2;

use glam::DVec2;
use rtd_core::world::*;

use super::SurfaceBuilder;
use super::crosswalk::{Leg, Outward, Stripes, Walk, crosswalks, traced_stop, way};
use super::ribbon::{self, continuation, minor, smooth, street, xy};
use super::ways::{Side, crossed};

/// One street leading away from a junction.  Distances run outward along
/// `path`, in world meters from the node.
#[derive(Clone, Debug)]
pub struct Arm {
    pub node: NodeIx,
    /// Edges from the junction outward, and whether each runs outward.
    pub chain: Vec<(EdgeIx, bool)>,
    pub path: Path,
    /// Where the junction's shared pavement ends.
    pub trim: f64,
    /// What traffic arriving along the arm obeys.
    pub control: Control,
    pub crosswalk: Option<Walk>,
    /// Near edge of the stop line.
    pub stop: Option<f64>,
    /// Markings of the arm break at the junction, instead of running through.
    pub breaks: bool,
}

pub const STOP_WIDTH: f64 = 0.6;

/// Polyline with pavement half widths.
#[derive(Clone, Debug, Default)]
pub struct Path {
    pub p: Vec<DVec2>,
    pub s: Vec<f64>,
    pub half: Vec<f64>,
    /// Meters from the line to the middle of the pavement, positive to the right.
    pub aside: Vec<f64>,
}

impl Path {
    pub fn len(&self) -> f64 {
        self.s.last().copied().unwrap_or(0.0)
    }

    pub fn is_empty(&self) -> bool {
        self.p.is_empty()
    }

    /// Middle of the pavement, unit tangent, and half width at `s`, extrapolating
    /// straight.
    pub fn at(&self, s: f64) -> (DVec2, DVec2, f64) {
        let i = self
            .s
            .partition_point(|&x| x <= s)
            .clamp(1, self.p.len() - 1);
        let d = self.p[i] - self.p[i - 1];
        let len = (self.s[i] - self.s[i - 1]).max(1e-6);
        let t = (s - self.s[i - 1]) / len;
        let h = t.clamp(0.0, 1.0);
        let mix = |v: &[f64]| v[i - 1] + (v[i] - v[i - 1]) * h;
        let way = d / len;
        (
            self.p[i - 1] + d * t - way.perp() * mix(&self.aside),
            way,
            mix(&self.half),
        )
    }

    /// The line from the start to `s`.
    fn until(&self, s: f64) -> Vec<DVec2> {
        let before = self.p.iter().zip(&self.s).filter(|p| *p.1 < s);
        let mut line: Vec<DVec2> = before.map(|p| self.at(*p.1).0).collect();
        line.push(self.at(s).0);
        line
    }

    /// Meters beyond the pavement edge; negative inside.
    pub(super) fn outside(&self, p: DVec2) -> f64 {
        self.nearest(p).0
    }

    /// [`Path::outside`], and meters along the path to the place whose edge is
    /// closest.
    fn nearest(&self, p: DVec2) -> (f64, f64) {
        let mut best = (f64::MAX, 0.0);
        for i in 1..self.p.len() {
            let n = (self.p[i] - self.p[i - 1]).normalize_or_zero().perp();
            let [a, b] = [i - 1, i].map(|k| self.p[k] - n * self.aside[k]);
            let d = b - a;
            let t = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let half = self.half[i - 1] + (self.half[i] - self.half[i - 1]) * t;
            let out = p.distance(a + d * t) - half;
            if out < best.0 {
                best = (out, self.s[i - 1] + (self.s[i] - self.s[i - 1]) * t);
            }
        }
        best
    }

    /// The street near its start as a corner sees the curb on one side: `left`
    /// is 1 or -1.  A curb extension hides the wider street behind.  `None`
    /// where the curb stays on the pavement of `other`.
    fn mouth(&self, other: &Path, left: f64) -> Option<Path> {
        /// Meters by which the curb may move away in each meter.
        const SPREAD: f64 = 0.15;
        let far = self.len().min(ROUND);
        let n = far.ceil().max(1.0) as usize;
        let step = far / n as f64;
        let mut out = Path::default();
        let mut least: Option<f64> = None;
        for k in 0..=n {
            let s = step * k as f64;
            let (p, t, half) = self.at(s);
            least = match least {
                Some(l) => Some(half.min(l + SPREAD * step)),
                None if other.outside(p + t.perp() * half * left) > 0.0 => {
                    out.half.fill(half);
                    Some(half)
                }
                None => None,
            };
            out.p.push(p);
            out.s.push(s);
            out.half.push(least.unwrap_or(half));
            out.aside.push(0.0);
        }
        least.map(|_| out)
    }
}

/// Where a circle of `radius` meters touches the left curb of `a` and the right
/// curb of `b`: its middle, and meters along each street.
fn touch(a: &Path, b: &Path, radius: f64, guess: DVec2) -> Option<(DVec2, [f64; 2])> {
    let mut x = guess;
    for _ in 0..40 {
        let ((da, sa), (db, sb)) = (a.nearest(x), b.nearest(x));
        let ((pa, ta, _), (pb, tb, _)) = (a.at(sa), b.at(sb));
        let (ea, eb) = (radius - da, radius - db);
        if ea.abs().max(eb.abs()) < 0.01 {
            let ends = |s: f64, p: &Path| s > 0.0 && s < p.len();
            let sides = (x - pa).dot(ta.perp()) > 0.0 && (x - pb).dot(tb.perp()) < 0.0;
            return (sides && ends(sa, a) && ends(sb, b)).then_some((x, [sa, sb]));
        }
        let (ga, gb) = ((x - pa).normalize_or_zero(), (x - pb).normalize_or_zero());
        let det = ga.perp_dot(gb);
        if det.abs() < 0.02 {
            return None;
        }
        x += ((ga.perp() * eb - gb.perp() * ea) / det).clamp_length_max(4.0);
    }
    None
}

/// Curved curb between two neighboring arms, or a driveway's flare.
#[derive(Clone, Debug)]
pub struct Corner {
    /// Pavement between the middles of both streets and the curve.
    pub outline: Vec<DVec2>,
    /// The arc alone, moved `walk` meters back from the curb.
    pub center: DVec2,
    pub radius: f64,
    pub from: DVec2,
    pub to: DVec2,
    /// A driveway or an alley takes part.
    pub minor: bool,
    /// The street clockwise of the corner and the other one, and whether each
    /// edge starts here.
    pub streets: [(EdgeIx, bool); 2],
    /// Where the straight curbs would meet, and the way from there to the
    /// middle of the arc.
    pub tip: DVec2,
    pub away: DVec2,
    /// Radians between both streets.
    pub angle: f64,
}

impl Outward for Path {
    fn long(&self) -> f64 {
        self.len()
    }

    fn place(&self, s: f64) -> (DVec2, DVec2, f64) {
        self.at(s)
    }

    fn beyond(&self, p: DVec2) -> f64 {
        self.outside(p)
    }
}

impl Arm {
    /// Way outward past the corner.  Both halves of a street may leave from one
    /// node, and spread before they run side by side.
    pub(super) fn head(&self, g: &RoadGraph) -> DVec2 {
        let turns = g.edges[self.chain[0].0.ix()].link;
        if turns {
            self.path.at(8.0).1
        } else {
            way(&self.path, 16.0)
        }
    }

    /// Meters outward to the end of the crosswalk, or else of the shared
    /// pavement.
    pub fn clear(&self) -> f64 {
        self.crosswalk.map_or(self.trim, |w| {
            let (_, t, half) = self.path.at(w.at);
            w.clear(half, t)
        })
    }

    /// The crosswalk as seen from the closer end of an edge of the chain, which
    /// begins `base` meters outward.
    pub fn stripes(&self, outward: bool, base: f64) -> Option<Stripes> {
        let w = self.crosswalk?;
        let (_, t, _) = self.path.at(w.at);
        let left = w.across.dot(t) / w.across.dot(t.perp()).max(0.5);
        Some(Stripes {
            at: w.at - base,
            slope: if outward { -left } else { left },
        })
    }

    /// The edge `s` meters outward.
    pub fn edge_at(&self, b: &SurfaceBuilder, s: f64) -> EdgeIx {
        let mut end = 0.0;
        let on = self.chain.iter().find(|(e, _)| {
            end += ribbon::length(&b.roads.edges[e.ix()]);
            end > s
        });
        on.unwrap_or(&self.chain[self.chain.len() - 1]).0
    }
}

const REACH: f64 = 60.0;
/// Meters from a node within which its corners are round.
const ROUND: f64 = 28.0;

impl SurfaceBuilder {
    /// Follows `edge` away from `node` through nodes without other streets.
    /// Where the width changes at a node, the wider one counts.
    fn walk(&self, node: NodeIx, edge: EdgeIx) -> (Vec<(EdgeIx, bool)>, Path) {
        self.follow(node, edge, false)
    }

    /// [`SurfaceBuilder::walk`], but with `steps`, a node where the width
    /// changes is there twice, once with each width.
    fn follow(&self, node: NodeIx, edge: EdgeIx, steps: bool) -> (Vec<(EdgeIx, bool)>, Path) {
        let g = &*self.roads;
        let (mut chain, mut path) = (Vec::new(), Path::default());
        let (mut at, mut e) = (node, edge);
        loop {
            let r = &g.edges[e.ix()];
            let outward = r.from == at;
            let drift = self.drift(e);
            let len = ribbon::length(r);
            let base = path.len();
            let mut pts: Vec<(f64, DVec2)> = Vec::with_capacity(r.points.len());
            let mut s = 0.0;
            for (i, q) in r.points.iter().enumerate() {
                if i > 0 {
                    s += xy(r.points[i - 1]).distance(xy(*q));
                }
                pts.push((s, xy(*q)));
            }
            if !outward {
                pts.reverse();
            }
            for (k, (s, p)) in pts.into_iter().enumerate() {
                let along = if outward { s } else { len - s };
                let [mut left, mut right] = drift.reach(r, s);
                if !outward {
                    (left, right) = (right, left);
                }
                if k == 0
                    && !steps
                    && let (Some(half), Some(aside)) = (path.half.pop(), path.aside.pop())
                {
                    left = left.max(half - aside);
                    right = right.max(half + aside);
                } else {
                    path.p.push(p);
                    path.s.push(base + along);
                }
                path.half.push((left + right) / 2.0);
                path.aside.push((right - left) / 2.0);
            }
            chain.push((e, outward));
            at = if outward { r.to } else { r.from };
            if path.len() > REACH || at == node || chain.len() > 8 {
                break;
            }
            match continuation(g, e, at) {
                Some(n) => e = n,
                None => break,
            }
        }
        (chain, path)
    }

    /// Follows a driveway from the end where it starts, or from the other one,
    /// through nodes without other roads, e.g., a crosswalk.
    fn drive(&self, edge: EdgeIx, start: bool) -> Vec<DVec2> {
        let g = &*self.roads;
        let (mut e, mut start) = (edge, start);
        let mut path: Vec<DVec2> = Vec::new();
        loop {
            let r = &g.edges[e.ix()];
            let mut p: Vec<DVec2> = r.points.iter().map(|&q| xy(q)).collect();
            if !start {
                p.reverse();
            }
            path.extend(p.into_iter().skip(usize::from(!path.is_empty())));
            let at = if start { r.to } else { r.from };
            let class = |o: EdgeIx| g.edges[o.ix()].class;
            let roads = g.nodes[at.ix()].edges.iter().copied();
            let mut others = roads.filter(|&o| o != e && ribbon::drivable(class(o)));
            let (Some(next), None) = (others.next(), others.next()) else {
                return path;
            };
            let long = ribbon::cumulative(&path).last().is_some_and(|&s| s > ROUND);
            if long || !minor(class(next)) || next == edge || self.part(next) != self.part(edge) {
                return path;
            }
            (start, e) = (g.edges[next.ix()].from == at, next);
        }
    }

    /// Street arms of a junction.
    pub fn arms(&self, junction: JunctionIx) -> &[Arm] {
        self.arms[junction.ix()].get_or_init(|| self.find_arms(junction))
    }

    fn find_arms(&self, junction: JunctionIx) -> Vec<Arm> {
        let g = &*self.roads;
        let j = &g.junctions[junction.ix()];
        let mut arms: Vec<Arm> = Vec::new();
        let mut inner: Vec<Path> = Vec::new();
        for &n in &j.nodes {
            for &e in &g.nodes[n.ix()].edges {
                let r = &g.edges[e.ix()];
                if !street(r.class) || r.points.len() < 2 {
                    continue;
                }
                let (chain, path) = self.walk(n, e);
                let far = chain.last().map(|&(e, out)| {
                    let r = &g.edges[e.ix()];
                    if out { r.to } else { r.from }
                });
                if path.len() < REACH && far.is_some_and(|f| f != n && j.nodes.contains(&f)) {
                    inner.push(path);
                    continue;
                }
                let control = if r.to == n {
                    r.control_to
                } else {
                    r.control_from
                };
                arms.push(Arm {
                    node: n,
                    chain,
                    path,
                    trim: 0.0,
                    control,
                    crosswalk: None,
                    stop: None,
                    breaks: true,
                });
            }
        }
        let heads: Vec<DVec2> = arms.iter().map(|a| a.path.at(8.0).1).collect();
        let merge = heads.iter().all(|d| d.dot(heads[0]).abs() > 0.8)
            && arms
                .iter()
                .all(|a| a.control == Control::None || a.control == Control::Yield);
        // People cross to and from the island in between, where the map shows.
        let guess = j.control == Control::Signal && !ribbon::crossover(g, j);
        let ends: Vec<_> = arms.iter().map(|a| (a.node, a.chain[0].0)).collect();
        let sides: Vec<Side> = arms
            .iter()
            .zip(&heads)
            .map(|(a, head)| {
                let (start, dir, half) = a.path.at(0.0);
                Side {
                    start,
                    dir,
                    beyond: a.path.at(12.0).0,
                    head: *head,
                    len: a.path.len(),
                    half,
                }
            })
            .collect();
        for i in 0..arms.len() {
            let mut trim = crossed(g, j, &sides, &ends, i);
            let mut s = 0.0;
            while s < arms[i].path.len().min(45.0) {
                let (p, t, half) = arms[i].path.at(s);
                let n = t.perp() * (half - 0.15).max(0.5);
                let inside = |q: DVec2| {
                    inner.iter().any(|o| o.outside(q) < 0.0)
                        || arms.iter().enumerate().any(|(k, o)| {
                            k != i && heads[k].dot(heads[i]) < 0.9 && o.path.outside(q) < 0.0
                        })
                };
                if inside(p + n) || inside(p - n) {
                    trim = s.max(trim);
                }
                s += 0.5;
            }
            let a = &mut arms[i];
            a.trim = if trim > 0.0 { trim + 0.5 } else { 0.0 };
            a.breaks = !merge;
            if merge {
                a.trim = 0.0;
                continue;
            }
            // Corner curves start a little after the straight edges cross.
            let edge = &g.edges[a.chain[0].0.ix()];
            a.trim = (a.trim + corner_radius(edge, edge, FRAC_PI_2) * 0.55).min(a.path.len() * 0.8);
        }
        if merge {
            return arms;
        }
        let legs: Vec<Leg<Path>> = arms
            .iter()
            .map(|a| Leg {
                line: &a.path,
                chain: a.chain.clone(),
                head: a.head(g),
                trim: a.trim,
            })
            .collect();
        let walks = crosswalks(g, guess, &legs);
        for (a, walk) in arms.iter_mut().zip(walks) {
            a.crosswalk = walk;
            if g.edges[a.chain[0].0.ix()].traced.is_some() {
                a.stop = traced_stop(g, &a.chain).map(|s| s - STOP_WIDTH / 2.0);
            } else if a.control != Control::None && self.arrives(a) {
                a.stop = Some(a.clear() + 1.2);
            }
        }
        arms
    }

    fn arrives(&self, a: &Arm) -> bool {
        let (e, outward) = a.chain[0];
        self.roads.edges[e.ix()]
            .lanes
            .iter()
            .any(|l| l.forward != outward && l.kind != LaneKind::Parking)
    }

    /// Curb curves between the drivable edges around `node` on one
    /// [`super::Sheet::part`].
    pub(super) fn corners(&self, node: NodeIx, part: u32, origin: DVec2) -> Vec<Corner> {
        let g = &*self.roads;
        let n = &g.nodes[node.ix()];
        let mut arms = Vec::new();
        for &ix in &n.edges {
            let e = &g.edges[ix.ix()];
            if !ribbon::drivable(e.class) || e.points.len() < 2 || self.part(ix) != part {
                continue;
            }
            let ends: &[bool] = match (e.from == node, e.to == node) {
                (true, true) => &[true, false],
                (true, false) => &[true],
                _ => &[false],
            };
            for &start in ends {
                let path = if street(e.class) {
                    self.follow(node, ix, true).1
                } else {
                    let p = self.drive(ix, start);
                    Path {
                        s: ribbon::cumulative(&p),
                        half: vec![e.width() as f64 / 2.0; p.len()],
                        aside: vec![0.0; p.len()],
                        p,
                    }
                };
                let far = path.len().min(12.0);
                let (p, t, half) = path.at(far * 0.8);
                let q = p - origin;
                arms.push((t.to_angle(), q, t, half, path, (ix, start)));
            }
        }
        arms.sort_by(|a, b| a.0.total_cmp(&b.0));
        let count = arms.len();
        let mut out = Vec::new();
        if count < 2 {
            return out;
        }
        for i in 0..count {
            let (a, b) = (&arms[i], &arms[(i + 1) % count]);
            let mut turn = b.0 - a.0;
            if turn <= 0.0 {
                turn += std::f64::consts::TAU;
            }
            if !(0.3..2.95).contains(&turn) {
                continue;
            }
            let (ea, eb) = (&g.edges[a.5.0.ix()], &g.edges[b.5.0.ix()]);
            let la = a.1 + a.2.perp() * a.3;
            let lb = b.1 - b.2.perp() * b.3;
            let det = a.2.perp_dot(b.2);
            if det.abs() < 1e-3 {
                continue;
            }
            let u = (lb - la).perp_dot(b.2) / det;
            let c = la + a.2 * u;
            let (street, start) = a.5;
            let surveyed = g.corners.get(street.ix()).map(|r| r[usize::from(!start)]);
            let mut radius = surveyed
                .filter(|r| *r > 0.0)
                .map_or_else(|| corner_radius(ea, eb, turn), f64::from);
            // A wheel which leaves a deck falls.
            if part > 0 && !minor(ea.class.max(eb.class)) {
                radius = radius.max(8.5);
            }
            let (Some(pa), Some(pb)) = (a.4.mouth(&b.4, 1.0), b.4.mouth(&a.4, -1.0)) else {
                continue;
            };
            let bisector = (a.2 + b.2).normalize_or(a.2);
            // Shorter streets leave less room.
            let mut fit = None;
            while radius >= 0.4 && fit.is_none() {
                let guess = c + origin + bisector * (radius / (turn / 2.0).sin());
                fit = touch(&pa, &pb, radius, guess).map(|f| (f, radius));
                radius *= 0.8;
            }
            let Some(((center, [sa, sb]), radius)) = fit else {
                continue;
            };
            let foot = |path: &Path, s: f64| {
                let (p, _, half) = path.at(s);
                p + (center - p).normalize_or_zero() * half - origin
            };
            let (from, to) = (foot(&pa, sa), foot(&pb, sb));
            let center = center - origin;
            let sweep = (from - center).angle_to(to - center);
            if sweep > -0.1 {
                continue;
            }
            let angle = (std::f64::consts::PI + sweep).max(0.2);
            let away = (center * 2.0 - from - to).normalize_or(bisector);
            let mut corner = Corner {
                outline: vec![],
                center,
                radius,
                from,
                to,
                minor: minor(ea.class) || minor(eb.class),
                streets: [a.5, b.5],
                tip: center - away * (radius / (angle / 2.0).sin()),
                away,
                angle,
            };
            corner.outline = pa.until(sa).iter().map(|p| *p - origin).collect();
            corner.outline.extend(corner.arc(0.0));
            corner
                .outline
                .extend(pb.until(sb).iter().rev().map(|p| *p - origin));
            out.push(corner);
        }
        out
    }

    /// All rounded corners between streets on the ground.
    pub fn rounded(&self) -> Vec<Corner> {
        self.curves().filter(|c| !c.minor).collect()
    }

    /// All rounded corners on the ground, also those of driveways.
    pub fn curves(&self) -> impl Iterator<Item = Corner> {
        let nodes = 0..self.roads.nodes.len() as u32;
        nodes.flat_map(|n| self.corners(NodeIx(n), 0, DVec2::ZERO))
    }
}

impl Corner {
    /// Meters from `p` to the arc, negative on the pavement, for points between
    /// the arc's ends.
    pub fn clearance(&self, p: DVec2) -> Option<f64> {
        let [a, b, q] = [self.from, self.to, p].map(|v| (v - self.center).normalize_or_zero());
        (q.dot((a + b).normalize_or_zero()) > a.dot((a + b).normalize_or_zero()))
            .then(|| self.radius - p.distance(self.center))
    }

    /// Curb arc from `from` to `to`, moved back by `back` meters.
    pub fn arc(&self, back: f64) -> Vec<DVec2> {
        let r = (self.radius - back).max(0.25);
        let (a, b) = (self.from - self.center, self.to - self.center);
        let sweep = a.angle_to(b);
        let k = (sweep.abs() / 0.2).ceil().max(2.0) as usize;
        (0..=k)
            .map(|i| {
                let t = sweep * i as f64 / k as f64;
                self.center + DVec2::from_angle(t).rotate(a).normalize() * r
            })
            .collect()
    }
}

/// Curb return radius in meters where no survey tells.
fn corner_radius(a: &RoadEdge, b: &RoadEdge, turn: f64) -> f64 {
    /// Radians below which the ground between a turn lane and the street is the
    /// end of an island.
    const NOSE: f64 = 1.2;
    let (big, small) = (a.class.min(b.class), a.class.max(b.class));
    if minor(small) {
        return if small == RoadClass::Alley { 1.5 } else { 3.0 };
    }
    if a.link || b.link {
        return if turn < NOSE { 1.0 } else { 12.0 };
    }
    let from_downtown = xy(a.points[0]).length();
    match big {
        _ if from_downtown < 4500.0 => 4.6,
        RoadClass::Residential => 4.6,
        RoadClass::Tertiary => 6.0,
        _ => 8.5,
    }
}

/// Sloped walk from a crosswalk to the sidewalk.
#[derive(Clone, Copy, Debug)]
pub struct Ramp {
    /// On the curb line, at the middle of the ramp.
    pub at: DVec2,
    /// Away from the street.
    pub up: DVec2,
}

pub const RAMP_LENGTH: f64 = 1.9;
pub const RAMP_HALF: f64 = 0.8;
pub const RAMP_FLARE: f64 = 1.1;

impl Ramp {
    /// Share of the curb height left at `p`, below 1 near the ramp.
    pub fn height(&self, p: DVec2) -> f64 {
        let d = p - self.at;
        let (u, v) = (d.dot(self.up), d.perp_dot(self.up).abs());
        if !(-1.5..RAMP_LENGTH).contains(&u) || v > RAMP_HALF + RAMP_FLARE {
            return 1.0;
        }
        let floor = 0.06 + 0.94 * (u.max(0.0) / RAMP_LENGTH);
        let flare = ((v - RAMP_HALF) / RAMP_FLARE).clamp(0.0, 1.0);
        floor + (1.0 - floor) * flare
    }

    /// Whether the ramp replaces the curb at `p`.
    pub fn opens(&self, p: DVec2) -> bool {
        let d = p - self.at;
        d.perp_dot(self.up).abs() < RAMP_HALF && (-0.3..RAMP_LENGTH).contains(&d.dot(self.up))
    }

    /// Corners between depths `a` and `b`, `half` to each side.
    pub fn rect(&self, a: f64, b: f64, half: [f64; 2]) -> [DVec2; 4] {
        let side = self.up.perp();
        [
            self.at + self.up * a - side * half[0],
            self.at + self.up * a + side * half[0],
            self.at + self.up * b + side * half[1],
            self.at + self.up * b - side * half[1],
        ]
    }
}

/// How much a driveway lowers the curb it crosses, from 1 on the driveway to 0
/// beside its flare.
pub fn lowered(outside: f64) -> f64 {
    1.0 - smooth(outside / 1.3)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(dir: DVec2, halves: &[(f64, f64)]) -> Path {
        Path {
            p: halves.iter().map(|h| dir * h.0).collect(),
            s: halves.iter().map(|h| h.0).collect(),
            half: halves.iter().map(|h| h.1).collect(),
            aside: vec![0.0; halves.len()],
        }
    }

    #[test]
    fn a_corner_joins_a_curb_extension() {
        let east = path(
            DVec2::X,
            &[(0.0, 4.0), (14.0, 4.0), (14.0, 7.0), (60.0, 7.0)],
        );
        let north = path(DVec2::Y, &[(0.0, 3.0), (60.0, 3.0)]);
        let a = east.mouth(&north, 1.0).unwrap();
        let b = north.mouth(&east, -1.0).unwrap();
        let (center, ends) = touch(&a, &b, 4.0, DVec2::splat(12.0)).unwrap();
        assert!(center.distance(DVec2::new(7.0, 8.0)) < 0.1, "{center}");
        assert!((ends[0] - 7.0).abs() < 0.1 && (ends[1] - 8.0).abs() < 0.1);
    }
}
