//! Where people cross the streets of an intersection, and between
//! intersections.  Paint, ramps, stop lines, and traffic share these places.

use glam::DVec2;
use rtd_core::world::*;

use super::SurfaceBuilder;
use super::junction::Arm;
use super::ribbon::{self, continuation, street, xy};

pub const CROSSWALK_WIDTH: f64 = 3.0;

/// A street seen outward from an intersection.
pub trait Outward {
    fn long(&self) -> f64;
    /// Point, unit way outward, and half the width of the pavement.
    fn place(&self, s: f64) -> (DVec2, DVec2, f64);
    /// Meters beyond the edge of the pavement; negative inside.
    fn beyond(&self, p: DVec2) -> f64;
}

/// One arm of an intersection.
pub struct Leg<'a, T> {
    pub line: &'a T,
    /// Edges outward, from the intersection.
    pub chain: Vec<(EdgeIx, bool)>,
    /// Way outward past the corner.
    pub head: DVec2,
    /// Where the pavement which the arms share ends.
    pub trim: f64,
}

/// Where a crosswalk meets one arm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walk {
    /// Meters outward along the arm's centerline.
    pub at: f64,
    /// Unit way of the people who cross, to the left as seen outward.
    pub across: DVec2,
    /// Both halves of a divided street have the same number.
    pub street: usize,
}

impl Walk {
    /// Meters from the centerline to the pavement's edge along the crosswalk.
    pub fn reach(&self, half: f64, outward: DVec2) -> f64 {
        half / self.across.dot(outward.perp()).max(0.5)
    }

    /// Where the crosswalk ends for arriving traffic, whose lanes may meet the
    /// stripes at an angle.
    pub fn clear(&self, half: f64, outward: DVec2) -> f64 {
        let slant = self.across.dot(outward).abs() * self.reach(half, outward);
        self.at + CROSSWALK_WIDTH / 2.0 + slant
    }
}

/// Stripes as seen from one end of an edge.
#[derive(Clone, Copy, Debug)]
pub struct Stripes {
    /// Meters from the end to the middle, on the centerline.
    pub at: f64,
    /// Meters farther from the end for each meter to the right.
    pub slope: f64,
}

impl Stripes {
    /// Parts of `span`, on an edge of length `len`, which leave out the stripes
    /// `x` meters right of the centerline.  `ends` are those near `from` and `to`.
    pub fn leave(
        ends: [Option<Self>; 2],
        len: f64,
        span: (f64, f64),
        x: impl Fn(f64) -> f64,
    ) -> Vec<(f64, f64)> {
        const BESIDE: f64 = 0.4;
        let mut out = vec![span];
        for (k, w) in ends.into_iter().enumerate() {
            let Some(w) = w else { continue };
            let place = |d: f64| if k == 0 { d } else { len - d };
            let at = place(w.at + w.slope * x(place(w.at).clamp(0.0, len)));
            let half = (CROSSWALK_WIDTH / 2.0 + BESIDE) * w.slope.hypot(1.0);
            out = out
                .into_iter()
                .flat_map(|(a, b)| [(a, b.min(at - half)), (a.max(at + half), b)])
                .filter(|(a, b)| b > a)
                .collect();
        }
        out
    }
}

/// Meters past the shared pavement within which a mapped crosswalk belongs to
/// the intersection.
const NEAR: f64 = 16.0;
/// Widest median between two halves of a street.
const MEDIAN: f64 = 14.0;
/// Most that a crosswalk turns away from square, as a sine: in a guess, and
/// between two places from a survey.
const SLANT: [f64; 2] = [0.42, 0.6];
/// Most that a rounded corner widens the pavement.
const CORNER: f64 = 9.0;
/// Most that surveys of two halves of one crosswalk miss each other, in meters.
const STRAY: f64 = 2.5;
/// Most that people stop before the nominal edge of the pavement.
const SHORT: f64 = 3.0;

/// Finds the crosswalk of every arm.  Mapped ones stay in place, and both halves
/// of a divided street share one line.  `guess` adds crosswalks where the map shows
/// none.  A traced arm has a crosswalk only where the trace shows one.
pub fn crosswalks<T: Outward>(g: &RoadGraph, guess: bool, legs: &[Leg<T>]) -> Vec<Option<Walk>> {
    let mapped: Vec<Option<f64>> = legs.iter().map(|l| mapped(g, l)).collect();
    // A survey which found crosswalks here found all, and people do not cross
    // where a turn lane leaves a street.
    let plain = |l: &&Leg<T>| !g.edges[l.chain[0].0.ix()].link;
    let crossed = legs.iter().filter(plain).any(|a| {
        let mut others = legs.iter().filter(plain);
        others.any(|b| a.head.dot(b.head).abs() < 0.9)
    });
    let guess = guess && crossed && mapped.iter().all(Option::is_none);
    let mut out = vec![None; legs.len()];
    for (street, halves) in streets(legs).into_iter().enumerate() {
        let at = |i: usize| {
            let l = &legs[i];
            let r = &g.edges[l.chain[0].0.ix()];
            let urban = r.class > RoadClass::Trunk && !r.link && r.speed_limit < 20.5;
            let urban = urban && !drawn(g, l);
            mapped[i].or((guess && urban).then_some(l.trim + CROSSWALK_WIDTH / 2.0 + 0.3))
        };
        // Mapped places settle the line for the halves without one.
        let known: Vec<usize> = halves
            .iter()
            .copied()
            .filter(|&i| mapped[i].is_some())
            .collect();
        let from = if known.is_empty() { &halves } else { &known };
        let places: Vec<(usize, f64)> = from.iter().filter_map(|&i| Some((i, at(i)?))).collect();
        let line = Line::through(legs, &places, !known.is_empty());
        // Traced crosswalks stay in place.
        let exact = |i: usize| traced_walk(g, &legs[i]).filter(|_| drawn(g, &legs[i]));
        let line = line.map(|l| match halves.iter().any(|&i| exact(i).is_some()) {
            true => l,
            false => l.past_lanes(legs, &halves),
        });
        for &i in &halves {
            if let Some((at, across)) = exact(i) {
                out[i] = Some(Walk { at, across, street });
                continue;
            }
            if drawn(g, &legs[i]) {
                continue;
            }
            let path = mapped[i].and_then(|s| trodden(g, &legs[i], s));
            let own = at(i).map(|s| {
                let square = way(legs[i].line, s).perp();
                (past_lanes(legs, i, s), path.unwrap_or(square))
            });
            // On a single roadway, the path shows the angle.
            let single = halves.len() == 1 && path.is_some();
            let shared = line.as_ref().filter(|_| !single);
            let shared = shared.and_then(|l| Some((l.meets(legs[i].line)?, l.across)));
            let shared = shared.filter(|&(s, _)| mapped[i].is_some() || off_lanes(legs, i, s));
            out[i] = shared
                .or(own)
                .map(|(at, across)| Walk { at, across, street });
        }
    }
    out
}

/// The line on which people cross both halves of a street.
struct Line {
    p: DVec2,
    across: DVec2,
}

impl Line {
    /// `None` where a survey found two crosswalks which do not line up.
    fn through<T: Outward>(legs: &[Leg<T>], places: &[(usize, f64)], mapped: bool) -> Option<Self> {
        let on: Vec<(DVec2, DVec2)> = places
            .iter()
            .map(|&(i, s)| (legs[i].line.place(s).0, way(legs[i].line, s)))
            .collect();
        let (&(p, _), &(q, _)) = (on.first()?, on.last()?);
        let out = on.iter().map(|x| x.1).sum::<DVec2>().normalize_or(on[0].1);
        let straight = (q - p).normalize_or(out.perp());
        if on.len() > 1 && straight.dot(out).abs() < SLANT[usize::from(mapped)] {
            let across = straight * straight.dot(out.perp()).signum();
            return Some(Self { p, across });
        }
        if on.len() > 1 && mapped {
            return None;
        }
        // Square, past the corners of both halves.
        let far = on.iter().map(|x| x.0);
        let far = far.max_by(|a, b| a.dot(out).total_cmp(&b.dot(out)))?;
        Some(Self {
            p: far,
            across: out.perp(),
        })
    }

    /// Moves outward, off the lanes of the streets which cross.
    fn past_lanes<T: Outward>(self, legs: &[Leg<T>], halves: &[usize]) -> Self {
        let Self { p, across } = self;
        let moved = |k: u32| Self {
            p: p - across.perp() * (f64::from(k) * STEP),
            across,
        };
        let off = |l: &Self| {
            let mut met = halves
                .iter()
                .filter_map(|&i| Some((i, l.meets(legs[i].line)?)));
            met.all(|(i, s)| off_lanes(legs, i, s))
        };
        (0..=STEPS).map(moved).find(off).unwrap_or(moved(0))
    }

    /// Meters along a centerline to the line.
    fn meets(&self, way: &impl Outward) -> Option<f64> {
        const STEP: f64 = 1.0;
        let out = -self.across.perp();
        let side = |s: f64| (way.place(s).0 - self.p).dot(out);
        let far = way.long().min(60.0);
        let (mut s, mut a) = (0.0, side(0.0));
        if a > 0.0 {
            return None;
        }
        while s < far {
            let next = (s + STEP).min(far);
            let b = side(next);
            if b >= 0.0 {
                return Some(s + (next - s) * a / (a - b).min(-1e-9));
            }
            (s, a) = (next, b);
        }
        None
    }
}

/// Arms of the same street, from right to left as seen outward.
fn streets<T: Outward>(legs: &[Leg<T>]) -> Vec<Vec<usize>> {
    let beside = |a: &Leg<T>, b: &Leg<T>| {
        if a.head.dot(b.head) < 0.9 {
            return false;
        }
        let ((p, t, h), (q, _, k)) = (a.line.place(12.0), b.line.place(12.0));
        let apart = q - p;
        apart.dot(t.perp()).abs() < h + k + MEDIAN && apart.dot(t).abs() < 25.0
    };
    let mut out: Vec<Vec<usize>> = Vec::new();
    for (i, l) in legs.iter().enumerate() {
        match out
            .iter_mut()
            .find(|s| s.iter().any(|&k| beside(&legs[k], l)))
        {
            Some(s) => s.push(i),
            None => out.push(vec![i]),
        }
    }
    for s in &mut out {
        let left = legs[s[0]].head.perp();
        let at = |i: usize| legs[i].line.place(12.0).0.dot(left);
        s.sort_by(|&a, &b| at(a).total_cmp(&at(b)));
    }
    out
}

/// First mark which was traced along an arm, with the meters outward to that
/// edge, the edge, and whether the edge runs outward.
fn first<M>(
    g: &RoadGraph,
    chain: &[(EdgeIx, bool)],
    marks: impl Fn(&Traced) -> [Option<M>; 2],
) -> Option<(f64, (EdgeIx, bool), M)> {
    const FAR: f64 = 45.0;
    let mut before = 0.0;
    for &(ix, outward) in chain {
        let e = &g.edges[ix.ix()];
        let marks = e.traced.as_ref().map(|t| marks(t));
        let near = marks.and_then(|[from, to]| if outward { from } else { to });
        if near.is_some() || before > FAR {
            return near.map(|m| (before, (ix, outward), m));
        }
        before += ribbon::length(e);
    }
    None
}

/// Meters outward along an arm to the middle of the stop bar traced there.
pub fn traced_stop(g: &RoadGraph, chain: &[(EdgeIx, bool)]) -> Option<f64> {
    first(g, chain, Traced::stop).map(|(before, _, s)| before + s)
}

/// Meters outward to the crosswalk traced on an arm, and the unit way of the
/// people, to the left as seen outward.
fn traced_walk<T: Outward>(g: &RoadGraph, leg: &Leg<T>) -> Option<(f64, DVec2)> {
    let (before, (e, outward), bar) = first(g, &leg.chain, |t| t.crosswalks)?;
    let mut line: Vec<DVec2> = g.edges[e.ix()].points.iter().map(|&p| xy(p)).collect();
    if !outward {
        line.reverse();
    }
    let side = if outward { 1.0 } else { -1.0 };
    let [p, q] = [0, 1].map(|i| beside(&line, bar.s[i].into(), side * f64::from(bar.x[i])));
    let across = ((p - q) * side).normalize_or(way(leg.line, before + bar.at(0.0)).perp());
    let at = Line { p, across }.meets(leg.line);
    Some((at.unwrap_or(before + bar.at(0.0)), across))
}

/// The place `s` meters along a line, and `x` meters to the right.
fn beside(line: &[DVec2], mut s: f64, x: f64) -> DVec2 {
    let mut sides = line.windows(2).peekable();
    while let Some(w) = sides.next() {
        let len = w[0].distance(w[1]);
        if s <= len || sides.peek().is_none() {
            let way = (w[1] - w[0]).normalize_or(DVec2::X);
            return w[0] + way * s - way.perp() * x;
        }
        s -= len;
    }
    line[0]
}

/// Whether a trace, rather than the map, shows where an arm is crossed.
fn drawn<T>(g: &RoadGraph, l: &Leg<T>) -> bool {
    g.edges[l.chain[0].0.ix()].traced.is_some()
}

/// Way outward around `s`, where the centerline itself may bend toward the
/// middle of the intersection.
pub(super) fn way(line: &impl Outward, s: f64) -> DVec2 {
    const SPAN: f64 = 8.0;
    let far = (s + SPAN).min(line.long());
    let near = (far - SPAN).max(0.0);
    (line.place(far).0 - line.place(near).0).normalize_or(line.place(s).1)
}

/// Meters outward to the crosswalk which a survey found.
fn mapped<T: Outward>(g: &RoadGraph, leg: &Leg<T>) -> Option<f64> {
    if drawn(g, leg) {
        return traced_walk(g, leg).map(|w| w.0);
    }
    let ends: Vec<(f64, NodeIx)> = leg
        .chain
        .iter()
        .map(|&(e, outward)| {
            let r = &g.edges[e.ix()];
            (ribbon::length(r), if outward { r.to } else { r.from })
        })
        .collect();
    let long: f64 = ends.iter().map(|e| e.0).sum();
    let next = ends
        .last()
        .is_some_and(|e| g.nodes[e.1.ix()].junction.is_some());
    let mut s = 0.0;
    for (len, n) in ends {
        s += len;
        if s > leg.trim + NEAR {
            break;
        }
        // Between two intersections, the closer one has the crosswalk.
        if g.nodes[n.ix()].crosswalk && !(next && long - s <= s) {
            return Some(s);
        }
    }
    None
}

/// Way of the mapped path which crosses an arm `s` meters outward, to the left as
/// seen outward.
fn trodden<T: Outward>(g: &RoadGraph, leg: &Leg<T>, s: f64) -> Option<DVec2> {
    let mut end = 0.0;
    let &(e, outward) = leg.chain.iter().find(|&&(e, _)| {
        end += ribbon::length(&g.edges[e.ix()]);
        end > s - 0.1
    })?;
    let e = &g.edges[e.ix()];
    let node = if outward { e.to } else { e.from };
    path_across(g, node, way(leg.line, s))
}

/// Unit way of the path which crosses a street at `node`, to the left of
/// `along`.
fn path_across(g: &RoadGraph, node: NodeIx, along: DVec2) -> Option<DVec2> {
    const LOOK: f64 = 5.0;
    /// Paths which bend more are not marked so.
    const BEND: f64 = 0.95;
    let edges = g.nodes[node.ix()].edges.iter().map(|e| &g.edges[e.ix()]);
    let mut paths = edges
        .filter(|e| matches!(e.class, RoadClass::Footway | RoadClass::Cycleway))
        .map(|e| ribbon::away(e, node, LOOK));
    let (Some(a), Some(b), None) = (paths.next(), paths.next(), paths.next()) else {
        return None;
    };
    if a.normalize_or_zero().dot(b.normalize_or_zero()) > -BEND {
        return None;
    }
    let across = (a - b).normalize();
    let across = across * across.dot(along.perp()).signum();
    (across.dot(along).abs() < SLANT[1]).then_some(across)
}

const STEP: f64 = 0.5;
const STEPS: u32 = 32;

/// Meters outward to the first place from `s` on that lies off the lanes of the
/// streets which cross.
fn past_lanes<T: Outward>(legs: &[Leg<T>], i: usize, s: f64) -> f64 {
    let mut places = (0..=STEPS).map(|k| s + f64::from(k) * STEP);
    places.find(|&s| off_lanes(legs, i, s)).unwrap_or(s)
}

/// Whether the crosswalk at `s` lies off the middle of every crossing street.
/// Side streets may widen into the crosswalk at the corner.
fn off_lanes<T: Outward>(legs: &[Leg<T>], i: usize, s: f64) -> bool {
    let p = legs[i].line.place(s).0;
    legs.iter().enumerate().all(|(k, o)| {
        let crosses = k != i && o.head.dot(legs[i].head).abs() < 0.9;
        !crosses || o.line.beyond(p) > -0.5 * o.line.place(0.0).2
    })
}

/// Stripes from one edge of a street to the other.
#[derive(Clone, Debug)]
pub struct Crosswalk {
    /// On the nominal edges of the pavement, in world meters.
    pub ends: [DVec2; 2],
    /// Unit direction of the traffic.
    pub along: DVec2,
    /// The road of each half.
    pub edges: Vec<EdgeIx>,
    /// Meters past each end to the last stripe at most, negative where people
    /// stop before the nominal edge.  `None` at a median.
    pub past: [Option<f64>; 2],
}

impl Crosswalk {
    pub fn middle(&self) -> DVec2 {
        (self.ends[0] + self.ends[1]) / 2.0
    }

    /// The ends, moved in where people stop before the nominal edge.
    pub fn reached(&self) -> [DVec2; 2] {
        let across = (self.ends[1] - self.ends[0]).normalize_or_zero();
        let short = self.past.map(|d| d.unwrap_or(0.0).min(0.0));
        [
            self.ends[0] - across * short[0],
            self.ends[1] + across * short[1],
        ]
    }
}

impl SurfaceBuilder {
    /// Crosswalks of an intersection, one for each street which leads away.
    pub fn crosswalks(&self, junction: JunctionIx) -> Vec<Crosswalk> {
        let mut out: Vec<(usize, Crosswalk)> = Vec::new();
        let all = self.arms(junction);
        let mut arms: Vec<_> = all
            .iter()
            .filter_map(|a| a.crosswalk.map(|w| (a, w)))
            .collect();
        // Right to left.
        arms.sort_by(|(a, v), (b, w)| {
            let left = |a: &Arm, w: &Walk| a.path.at(w.at).0.dot(v.across);
            (v.street.cmp(&w.street)).then(left(a, v).total_cmp(&left(b, w)))
        });
        for (arm, walk) in arms {
            let (p, t, half) = arm.path.at(walk.at);
            let side = walk.across * walk.reach(half, t);
            let edge = arm.edge_at(self, walk.at);
            let node = self.crossing(arm, walk.at);
            let past = |side: DVec2| {
                let path = self.past(node, edge, p, side);
                Some(path.min(self.corner(all, arm, p, side)))
            };
            let last = out.last_mut().filter(|(street, c)| {
                let step = (p - c.ends[1]).dot(walk.across.perp()).abs();
                *street == walk.street && step < STRAY
            });
            if let Some((_, c)) = last {
                c.ends[1] = p + side;
                c.edges.push(edge);
                c.past[1] = past(side);
                continue;
            }
            let right = out.last_mut().filter(|(street, _)| *street == walk.street);
            // Traced lines bend toward the middle of the intersection.
            let traced = self.roads.edges[edge.ix()].traced.is_some();
            let along = if traced {
                arm.head(&self.roads)
            } else {
                way(&arm.path, walk.at)
            };
            let mut new = Crosswalk {
                ends: [p - side, p + side],
                along,
                edges: vec![edge],
                past: [past(-side), past(side)],
            };
            if let Some((_, c)) = right {
                c.past[1] = None;
                new.past[0] = None;
            }
            out.push((walk.street, new));
        }
        out.into_iter().map(|(_, c)| c).collect()
    }

    /// The mapped node of the crosswalk `at` meters along an arm.
    fn crossing(&self, arm: &Arm, at: f64) -> Option<NodeIx> {
        let g = &*self.roads;
        let mut s = 0.0;
        let nodes = arm.chain.iter().map(|&(e, outward)| {
            let r = &g.edges[e.ix()];
            s += ribbon::length(r);
            ((s - at).abs(), if outward { r.to } else { r.from })
        });
        nodes
            .filter(|(d, n)| *d < 4.0 && g.nodes[n.ix()].crosswalk)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, n)| n)
    }

    /// Meters past the nominal edge, which lies at `side` from the middle `p`, to
    /// the end of the mapped path.  Pavement may go on there into a turn lane,
    /// and may be narrower than the nominal width.
    fn past(&self, node: Option<NodeIx>, edge: EdgeIx, p: DVec2, side: DVec2) -> f64 {
        const ERROR: f64 = 0.7;
        let g = &*self.roads;
        let (out, half) = (side.normalize_or_zero(), side.length());
        let traced = g.edges[edge.ix()].traced.is_some();
        let edges = node.into_iter().flat_map(|n| {
            let edges = g.nodes[n.ix()].edges.iter();
            edges.map(move |e| (n, &g.edges[e.ix()]))
        });
        edges
            .filter(|(_, r)| matches!(r.class, RoadClass::Footway | RoadClass::Cycleway))
            .filter_map(|(n, r)| {
                let far = if r.from == n { r.to } else { r.from };
                let n = &g.nodes[far.ix()];
                let to = xy(n.pos) - p;
                let on_street = n.edges.iter().any(|e| street(g.edges[e.ix()].class));
                let d = to.dot(out) + ERROR - half;
                let ends = d > 0.0 || !traced && !on_street && d > -SHORT;
                (ends && to.normalize_or_zero().dot(out) > 0.7).then_some(d)
            })
            .fold(CORNER, f64::min)
    }

    /// Meters past the nominal edge to the lanes of the next street around the
    /// corner.
    fn corner(&self, arms: &[Arm], arm: &Arm, p: DVec2, side: DVec2) -> f64 {
        const DEPTH: f64 = 1.0;
        const STEP: f64 = 0.25;
        let g = &*self.roads;
        let (out, half) = (side.normalize_or_zero(), side.length());
        let link = |a: &Arm| g.edges[a.chain[0].0.ix()].link;
        let next: Vec<&Arm> = arms
            .iter()
            .filter(|a| !link(a) && a.head(g).dot(arm.head(g)).abs() < 0.9)
            .collect();
        let inside = |d: f64| {
            let q = p + out * (half + d);
            let depth = |a: &&Arm| (-a.path.outside(q), -a.path.outside(p));
            next.iter()
                .map(depth)
                .any(|(q, p)| q > DEPTH && q > p + DEPTH)
        };
        let mut d = -SHORT.min(half);
        while d < CORNER && !inside(d) {
            d += STEP;
        }
        d
    }

    /// The crosswalk at a mapped node between intersections.
    pub fn midblock(&self, node: NodeIx) -> Option<Crosswalk> {
        let g = &*self.roads;
        let n = &g.nodes[node.ix()];
        if !n.crosswalk || n.junction.is_some() {
            return None;
        }
        let on = |e: &&EdgeIx| {
            let r = &g.edges[e.ix()];
            street(r.class) && r.points.len() > 1
        };
        // Traces tell the crosswalks at intersections from those between.
        let mut roads = n.edges.iter().filter(on);
        if roads.any(|&e| g.edges[e.ix()].traced.is_none() && self.claimed(node, e)) {
            return None;
        }
        let &edge = n.edges.iter().find(on)?;
        let r = &g.edges[edge.ix()];
        let k = if r.from == node {
            0
        } else {
            r.points.len() - 2
        };
        let along = (xy(r.points[k + 1]) - xy(r.points[k])).normalize_or(DVec2::X);
        let across = path_across(g, node, along).unwrap_or(along.perp());
        let side = across * r.width() as f64 / 2.0 / across.dot(along.perp());
        let p = xy(n.pos);
        Some(Crosswalk {
            ends: [p - side, p + side],
            along,
            edges: vec![edge],
            past: [-side, side].map(|s| Some(self.past(Some(node), edge, p, s))),
        })
    }

    /// Whether the intersection at the end of the street which leaves `node`
    /// along `edge` has a crosswalk close by.
    fn claimed(&self, node: NodeIx, edge: EdgeIx) -> bool {
        const APART: f64 = 14.0;
        let g = &*self.roads;
        let (mut at, mut e, mut s) = (node, edge, 0.0);
        loop {
            let r = &g.edges[e.ix()];
            s += ribbon::length(r);
            at = if r.from == at { r.to } else { r.from };
            if let Some(j) = g.nodes[at.ix()].junction {
                return self
                    .arms(j)
                    .iter()
                    .filter(|a| a.node == at && a.chain[0].0 == e)
                    .filter_map(|a| a.crosswalk)
                    .any(|w| (w.at - s).abs() < APART);
            }
            match continuation(g, e, at) {
                Some(next) if s < 60.0 && next != edge => e = next,
                _ => return false,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A straight street from `from` along `way`.
    struct Straight {
        from: DVec2,
        way: DVec2,
        half: f64,
    }

    impl Outward for Straight {
        fn long(&self) -> f64 {
            60.0
        }

        fn place(&self, s: f64) -> (DVec2, DVec2, f64) {
            (self.from + self.way * s, self.way, self.half)
        }

        fn beyond(&self, p: DVec2) -> f64 {
            let d = p - self.from;
            let s = d.dot(self.way).clamp(0.0, 60.0);
            d.distance(self.way * s) - self.half
        }
    }

    #[test]
    fn a_line_slants_to_meet_both_halves() {
        let halves = [0.0, 12.0].map(|y| Straight {
            from: DVec2::new(0.0, y),
            way: DVec2::X,
            half: 4.0,
        });
        let legs: Vec<Leg<Straight>> = halves
            .iter()
            .map(|line| Leg {
                line,
                chain: vec![],
                head: DVec2::X,
                trim: 0.0,
            })
            .collect();
        let line = Line::through(&legs, &[(0, 8.0), (1, 11.0)], true).unwrap();
        assert!((line.meets(&halves[0]).unwrap() - 8.0).abs() < 1e-6);
        assert!((line.meets(&halves[1]).unwrap() - 11.0).abs() < 1e-6);
        // Too far apart for one straight line, so the farther half decides.
        let line = Line::through(&legs, &[(0, 8.0), (1, 20.0)], false).unwrap();
        assert!((line.meets(&halves[0]).unwrap() - 20.0).abs() < 1e-6);
        assert_eq!(streets(&legs), vec![vec![0, 1]]);
    }

    #[test]
    fn a_place_beside_a_bent_line_follows_the_bend() {
        let line = [DVec2::ZERO, DVec2::X * 10.0, DVec2::new(10.0, 10.0)];
        let p = beside(&line, 14.0, 3.0);
        assert!(p.distance(DVec2::new(13.0, 4.0)) < 1e-9);
        let p = beside(&line, 22.0, -3.0);
        assert!(p.distance(DVec2::new(7.0, 12.0)) < 1e-9);
    }
}
