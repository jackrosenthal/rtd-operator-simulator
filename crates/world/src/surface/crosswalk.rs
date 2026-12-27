//! Where people cross the streets of an intersection, and between
//! intersections.  Paint, ramps, stop lines, and traffic share these places.

use glam::DVec2;
use rtd_core::world::*;

use super::SurfaceBuilder;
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

/// Meters past the shared pavement within which a mapped crosswalk belongs to
/// the intersection.
const NEAR: f64 = 16.0;
/// Widest median between two halves of a street.
const MEDIAN: f64 = 14.0;
/// Most that a crosswalk turns away from square, as a sine.
const SLANT: f64 = 0.42;

/// Finds the crosswalk of every arm.  Mapped ones stay in place, and both halves
/// of a divided street share one line.  `guess` adds crosswalks where the map shows
/// none.
pub fn crosswalks<T: Outward>(g: &RoadGraph, guess: bool, legs: &[Leg<T>]) -> Vec<Option<Walk>> {
    let mapped: Vec<Option<f64>> = (0..legs.len()).map(|i| mapped(g, legs, i)).collect();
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
        for &i in &halves {
            let own = at(i).map(|s| (s, legs[i].line.place(s).1.perp()));
            let shared = line.as_ref();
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
            .map(|&(i, s)| legs[i].line.place(s))
            .map(|(p, t, _)| (p, t))
            .collect();
        let (&(p, _), &(q, _)) = (on.first()?, on.last()?);
        let out = on.iter().map(|x| x.1).sum::<DVec2>().normalize_or(on[0].1);
        let straight = (q - p).normalize_or(out.perp());
        if on.len() > 1 && straight.dot(out).abs() < SLANT {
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

/// Meters outward along an arm to the first mark which was traced there.
pub fn traced(
    g: &RoadGraph,
    chain: &[(EdgeIx, bool)],
    mark: impl Fn(&Traced) -> [Option<f32>; 2],
) -> Option<f64> {
    const FAR: f64 = 45.0;
    let mut before = 0.0;
    for &(e, outward) in chain {
        let e = &g.edges[e.ix()];
        let marks = e.traced.as_ref().map(|t| mark(t));
        let near = marks.and_then(|m| m[usize::from(!outward)]);
        if near.is_some() || before > FAR {
            return near.map(|s| before + f64::from(s));
        }
        before += ribbon::length(e);
    }
    None
}

/// Whether a trace, rather than the map, shows where an arm is crossed.
fn drawn<T>(g: &RoadGraph, l: &Leg<T>) -> bool {
    g.edges[l.chain[0].0.ix()].traced.is_some()
}

fn mapped<T: Outward>(g: &RoadGraph, legs: &[Leg<T>], i: usize) -> Option<f64> {
    if drawn(g, &legs[i]) {
        return traced(g, &legs[i].chain, |t| t.crosswalks);
    }
    let mut s = 0.0;
    for &(e, outward) in &legs[i].chain {
        let r = &g.edges[e.ix()];
        s += ribbon::length(r);
        if s > legs[i].trim + NEAR {
            break;
        }
        let n = if outward { r.to } else { r.from };
        if g.nodes[n.ix()].crosswalk {
            let far = legs[i].line.long().min(legs[i].trim + NEAR);
            let mut at = s;
            while at < far && !off_lanes(legs, i, at) {
                at += 0.5;
            }
            return Some(at);
        }
    }
    None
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
}

impl Crosswalk {
    pub fn middle(&self) -> DVec2 {
        (self.ends[0] + self.ends[1]) / 2.0
    }
}

impl SurfaceBuilder {
    /// Crosswalks of an intersection, one for each street which leads away.
    pub fn crosswalks(&self, junction: JunctionIx) -> Vec<Crosswalk> {
        let mut out: Vec<(usize, Crosswalk)> = Vec::new();
        let mut arms: Vec<_> = self
            .arms(junction)
            .iter()
            .filter_map(|a| a.crosswalk.map(|w| (a, w)))
            .collect();
        // Right to left.
        arms.sort_by(|(a, v), (b, w)| {
            let left = |a: &super::junction::Arm, w: &Walk| a.path.at(w.at).0.dot(v.across);
            (v.street.cmp(&w.street)).then(left(a, v).total_cmp(&left(b, w)))
        });
        for (arm, walk) in arms {
            let (p, t, half) = arm.path.at(walk.at);
            let side = walk.across * walk.reach(half, t);
            let edge = arm.edge_at(self, walk.at);
            let last = out.last_mut().filter(|(street, c)| {
                let step = (p - c.ends[1]).dot(walk.across.perp()).abs();
                *street == walk.street && step < 1.0
            });
            match last {
                Some((_, c)) => {
                    c.ends[1] = p + side;
                    c.edges.push(edge);
                }
                None => out.push((
                    walk.street,
                    Crosswalk {
                        ends: [p - side, p + side],
                        along: t,
                        edges: vec![edge],
                    },
                )),
            }
        }
        out.into_iter().map(|(_, c)| c).collect()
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
        if n.edges.iter().filter(on).any(|&e| self.claimed(node, e)) {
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
        let side = along.perp() * r.width() as f64 / 2.0;
        let p = xy(n.pos);
        Some(Crosswalk {
            ends: [p - side, p + side],
            along,
            edges: vec![edge],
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
}
