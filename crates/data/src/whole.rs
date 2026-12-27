//! Lays whole streets.  [`lanes::fit`](crate::lanes::fit) puts each road in the
//! middle of its pavement by itself, so lanes may jump sideways where roads
//! join.  Here, the lanes each way follow one smooth line across the joints,
//! and stay between the curbs.

use std::collections::{HashMap, HashSet};

use glam::{DMat2, DVec2};
use nalgebra_sparse::factorization::CscCholesky;
use nalgebra_sparse::na::DMatrix;
use nalgebra_sparse::{CooMatrix, CscMatrix};
use rayon::prelude::*;
use rtd_core::world::*;
use rtd_world::surface::ribbon::{self, Drift, STRAIGHT, Side, away, smooth, travel};
use tracing::info;

use crate::busways;
use crate::curbs::{self, Curbs, cells};
use crate::geom;
use crate::lanes::ways;
use crate::osm::Osm;
use crate::pavement::Shapes;
use crate::roads::{Edge, Roads, RoadsExt};

/// Meters between points where a street may move.
const STEP: f64 = 3.0;
/// Bends of a street shorter than about this many meters go away.
const BEND: f64 = 14.0;
/// Meters either way over which a street's lasting bends show, and over which
/// the direction there is read.
const BROAD: f64 = 40.0;
/// Farthest that a street moves, in meters.
const MOST: f64 = 5.0;
const LOOK: f64 = 20.0;
/// Meters either way which show the direction of a street.
const NEAR: f64 = 12.0;
/// Meters from a junction where curbs bend away.
const CORNER: f64 = 18.0;
/// Farthest that a street leaves the middle between curbs which are no wider
/// than the lanes, or the place on the map where nobody surveyed the pavement,
/// in meters.
const SLACK: f64 = 1.5;
/// The same where a half of the street passes an island, with curbs on both sides.
const BESIDE_ISLAND: f64 = 0.4;
/// Meters from the edge of the pavement at which the edge holds the lanes.
const EDGE: f64 = 0.15;
/// Times that streets are laid again where they overlap others.
const ROUNDS: usize = 4;
/// How much more the old place counts each time a road still overlaps.
const FIRMER: f64 = 30.0;

/// An edge which may move, at even steps.
struct Strip {
    edge: usize,
    s: Vec<f64>,
    p: Vec<DVec2>,
    left: Vec<DVec2>,
    /// Turn per meter which the street should keep.
    bend: Vec<f64>,
    /// Meters to the left where the middle belongs, and how much that counts.
    pull: Vec<(f64, f64)>,
    /// Curbs which are no wider than the lanes.
    curbs: Vec<Option<curbs::Section>>,
    /// Least and greatest move to the left with all lanes on the pavement,
    /// where the pavement is wider than the lanes.
    room: Vec<Option<[f64; 2]>>,
    /// Whether the survey lacks the pavement.
    lone: bool,
    /// Whether this is one half of a street which divides here.
    half: bool,
    /// Less than 1 where the street really jogs or bends.
    stiff: Vec<f64>,
    /// Meters to the right by which the lanes both ways leave the middle, to
    /// meet the next edge.
    aside: Vec<f64>,
}

/// Two edges, one going on where the other ends.
#[derive(Clone, Copy)]
struct Joint {
    edges: [usize; 2],
    node: NodeIx,
    /// Whether a divided street ends here.
    parts: bool,
    /// Where a slip lane adds or takes a lane.
    slip: Option<Side>,
}

/// A point of a lane's line, which moves with one unknown.
#[derive(Clone, Copy)]
struct Spot {
    p: DVec2,
    left: DVec2,
    bend: f64,
    at: usize,
}

/// Least squares, as normal equations.
#[derive(Clone)]
struct Wants {
    sums: CooMatrix<f64>,
    to: Vec<f64>,
}

impl Wants {
    fn new(n: usize) -> Self {
        Self {
            sums: CooMatrix::new(n, n),
            to: vec![0.0; n],
        }
    }

    /// Asks that the terms add up to `to`.
    fn add(&mut self, terms: &[(usize, f64)], to: f64, weight: f64) {
        for &(i, a) in terms {
            self.to[i] += a * to * weight;
            for &(j, b) in terms {
                self.sums.push(i, j, a * b * weight);
            }
        }
    }

    /// Asks that a line turns as much as the street does.
    fn smooth(&mut self, [a, b, c]: [Spot; 3], stiff: f64) {
        let (before, after) = (a.p.distance(b.p).max(1.0), b.p.distance(c.p).max(1.0));
        let mid = (before + after) / 2.0;
        let turn = ((c.p - b.p) / after - (b.p - a.p) / before).dot(b.left);
        let terms = [
            (a.at, a.left.dot(b.left) / before),
            (b.at, -(1.0 / before + 1.0 / after)),
            (c.at, c.left.dot(b.left) / after),
        ];
        self.add(&terms, b.bend * mid - turn, BEND.powi(4) / mid * stiff);
    }

    fn solve(&self) -> Vec<f64> {
        let n = self.to.len();
        let to = DMatrix::from_column_slice(n, 1, &self.to);
        CscCholesky::factor(&CscMatrix::from(&self.sums))
            .map_or_else(|_| vec![0.0; n], |f| f.solve(&to).as_slice().to_vec())
    }
}

impl Strip {
    fn new(
        roads: &Roads,
        graph: &RoadGraph,
        lines: &[Vec<DVec2>],
        joints: &[Vec<Joint>],
        edge: usize,
    ) -> Self {
        let e = &roads.edges[edge];
        let cum = geom::cumulative(&e.pts);
        let total = cum[cum.len() - 1];
        let n = (total / STEP).ceil().max(2.0) as usize;
        let s: Vec<f64> = (0..=n).map(|k| total * k as f64 / n as f64).collect();
        let ((left, bend), stiff) = course(roads, lines, joints, edge, &s);
        let drift = Drift::new(graph, EdgeIx(edge as u32));
        Self {
            edge,
            p: s.iter()
                .map(|&s| geom::point_at(&e.pts, &cum, s).0)
                .collect(),
            left,
            bend,
            pull: vec![(0.0, 0.0); s.len()],
            curbs: vec![None; s.len()],
            room: vec![None; s.len()],
            lone: false,
            half: joints[edge].iter().any(|j| j.parts) && {
                let mut lanes = e.attr.lanes.iter().filter(|l| travel(l.kind));
                let first = lanes.next().map(|l| l.forward);
                lanes.all(|l| Some(l.forward) == first)
            },
            stiff,
            aside: s.iter().map(|&s| shared(&e.attr, &drift, s)).collect(),
            s,
        }
    }

    /// Follows the pavement where both curbs lead the street away from the line
    /// which moves it by `by`, and returns whether there is such a place.
    fn turn_with_curbs(
        &mut self,
        roads: &Roads,
        lines: &[Vec<DVec2>],
        joints: &[Vec<Joint>],
        by: &[f64],
        street_width: f64,
    ) -> bool {
        /// Meters from the middle of the pavement, and steps in a row.
        const OFF: f64 = 0.5;
        const RUN: usize = 4;
        /// Most by which the pavement is wider or narrower there, in meters.
        const WIDTH: f64 = 0.7;
        const STIFF: f64 = 0.1;
        /// Part of the street's width below which one curb is that of an island.
        const HALF: f64 = 0.65;
        let whole = |c: &Option<curbs::Section>| c.filter(|c| !c.shared).map(|c| c.width());
        let Some(usual) = usual_width([&*self]).filter(|w| *w > HALF * street_width) else {
            return false;
        };
        let steps = self.curbs.iter().zip(&self.pull).zip(by);
        let side = steps.map(|((c, pull), by)| {
            let off = by - pull.0;
            let steady = whole(c).is_some_and(|w| (w - usual).abs() < WIDTH);
            if steady && off.abs() > OFF {
                off.signum()
            } else {
                0.0
            }
        });
        let side: Vec<f64> = side.collect();
        let street = Street::new(roads, |i| &lines[i], joints, self.edge, BROAD + LOOK);
        let longer = street.len / self.s[self.s.len() - 1].max(0.1);
        let (mut k, mut found) = (0, false);
        for run in side.chunk_by(|a, b| a == b) {
            let next = k + run.len();
            if run[0] != 0.0 && run.len() >= RUN {
                for i in k.saturating_sub(RUN)..(next + RUN).min(self.s.len()) {
                    if self.stiff[i] > STIFF {
                        self.stiff[i] = STIFF;
                        self.bend[i] = street.turn(self.s[i] * longer, 6.0, 4.0);
                        found = true;
                    }
                }
            }
            k = next;
        }
        found
    }

    /// Mean offset of lanes, in meters to the right.
    fn offset(&self, e: &RoadEdge, lanes: &[usize], k: usize) -> f64 {
        let each = lanes.iter().map(|&i| e.lane_offset(i) as f64);
        each.sum::<f64>() / lanes.len() as f64 + self.aside[k]
    }

    fn spot(&self, first: usize, k: usize, offset: f64) -> Spot {
        Spot {
            p: self.p[k] - self.left[k] * offset,
            left: self.left[k],
            bend: self.bend[k],
            at: first + k,
        }
    }

    /// How a point moves when the steps move left by the given meters.
    fn moved(&self, by: &[f64], s: f64) -> DVec2 {
        let last = by.len() - 1;
        let k = s / self.s[last] * last as f64;
        let i = (k as usize).min(last - 1);
        let step = |i: usize| self.left[i] * by[i];
        step(i).lerp(step(i + 1), k - i as f64)
    }

    /// The `k`th step from a node.
    fn from(&self, e: &RoadEdge, node: NodeIx, k: usize) -> usize {
        if e.from == node {
            k
        } else {
            self.s.len() - 1 - k
        }
    }
}

/// Meters to the right by which lanes drift at `s`.  Where only the lanes one
/// way move, e.g., around a turn lane, the street has no reason to move.
fn shared(e: &RoadEdge, drift: &Drift, s: f64) -> f64 {
    let mean = |forward: bool| {
        let lanes = (0..e.lanes.len())
            .filter(|&i| travel(e.lanes[i].kind) && e.lanes[i].forward == forward)
            .map(|i| drift.lane(i, s));
        let n = lanes.clone().count();
        (n > 0).then(|| lanes.sum::<f64>() / n as f64)
    };
    match (mean(true), mean(false)) {
        (Some(a), Some(b)) if a * b <= 0.0 => 0.0,
        (Some(a), Some(b)) if b.abs() < a.abs() => b,
        (a, b) => a.or(b).unwrap_or(0.0),
    }
}

/// The line of an edge, which runs along the lanes where half of a divided
/// street leaves the middle.
fn line(roads: &Roads, graph: &RoadGraph, joints: &[Vec<Joint>], edge: usize) -> Vec<DVec2> {
    let e = &roads.edges[edge];
    let parts = |n| joints[edge].iter().any(|j| j.parts && j.node == n);
    let parts = [e.attr.from, e.attr.to].map(parts);
    let mut lanes = e.attr.lanes.iter().filter(|l| travel(l.kind));
    let half = lanes
        .next()
        .is_some_and(|a| lanes.all(|b| a.forward == b.forward));
    if !half || parts == [false; 2] {
        return e.pts.clone();
    }
    let drift = Drift::new(graph, EdgeIx(edge as u32)).toward(parts);
    let street = Street::new(roads, |i| &roads.edges[i].pts, joints, edge, NEAR);
    let n = (street.len / STEP).ceil().max(2.0) as usize;
    (0..=n)
        .map(|k| {
            let s = street.len * k as f64 / n as f64;
            street.at(s) - street.left(s) * shared(&e.attr, &drift, s)
        })
        .collect()
}

/// The line of an edge, and of the street beyond both ends.
struct Street {
    pts: Vec<DVec2>,
    cum: Vec<f64>,
    /// Meters before the edge.
    before: f64,
    len: f64,
}

impl Street {
    /// `line` gives the line of each edge.
    fn new<'a>(
        roads: &'a Roads,
        line: impl Fn(usize) -> &'a [DVec2],
        joints: &[Vec<Joint>],
        edge: usize,
        far: f64,
    ) -> Self {
        let e = &roads.edges[edge].attr;
        let mut pts = beyond(roads, &line, joints, edge, e.from, far);
        pts.reverse();
        let first = pts.len();
        pts.extend(line(edge));
        let last = pts.len() - 1;
        pts.extend(beyond(roads, &line, joints, edge, e.to, far));
        let cum = geom::cumulative(&pts);
        Self {
            before: cum[first],
            len: cum[last] - cum[first],
            pts,
            cum,
        }
    }

    /// The meters which the line reaches along the edge.
    fn reach(&self) -> [f64; 2] {
        [-self.before, self.cum[self.cum.len() - 1] - self.before]
    }

    fn at(&self, s: f64) -> DVec2 {
        let [from, to] = self.reach();
        geom::point_at(&self.pts, &self.cum, s.clamp(from, to) + self.before).0
    }

    fn toward(&self, s: f64, look: f64) -> DVec2 {
        self.at(s + look) - self.at(s - look)
    }

    fn left(&self, s: f64) -> DVec2 {
        geom::left(self.toward(s, NEAR).normalize_or(DVec2::X))
    }

    /// Turn per meter over `reach` meters either way.
    fn turn(&self, s: f64, reach: f64, look: f64) -> f64 {
        let [from, to] = self.reach();
        let (a, b) = ((s - reach).max(from), (s + reach).min(to));
        let turn = self.toward(a, look).angle_to(self.toward(b, look)) / (b - a).max(1.0);
        if turn.is_finite() { turn } else { 0.0 }
    }
}

/// Points of the street beyond an end of an edge, for `far` meters or more.
/// Where the street divides, they go on in line with the lanes.
fn beyond<'a>(
    roads: &Roads,
    line: &impl Fn(usize) -> &'a [DVec2],
    joints: &[Vec<Joint>],
    edge: usize,
    node: NodeIx,
    far: f64,
) -> Vec<DVec2> {
    let (mut out, mut seen, mut left) = (vec![], vec![edge], far);
    let end = |edge: usize, node| {
        let from = roads.edges[edge].attr.from == node;
        line(edge)[if from { 0 } else { line(edge).len() - 1 }]
    };
    let mut last = end(edge, node);
    let (mut edge, mut node) = (edge, node);
    while left > 0.0 {
        let here = joints[edge].iter().filter(|j| j.node == node);
        let next = here.flat_map(|j| j.edges).find(|e| !seen.contains(e));
        let Some(next) = next else { break };
        let (e, pts) = (&roads.edges[next].attr, line(next));
        let aside = last - end(next, node);
        if e.from == node {
            out.extend(pts[1..].iter().map(|p| *p + aside));
            node = e.to;
        } else {
            out.extend(pts.iter().rev().skip(1).map(|p| *p + aside));
            node = e.from;
        }
        last = end(next, node) + aside;
        left -= geom::length(pts);
        seen.push(next);
        edge = next;
    }
    out
}

/// The way to the left of the street with the turn per meter to keep, and how
/// stiff the street is, at points along an edge.  The way and the turn look so
/// far that short jogs hardly show, except where the street keeps on turning.
fn course(
    roads: &Roads,
    lines: &[Vec<DVec2>],
    joints: &[Vec<Joint>],
    edge: usize,
    s: &[f64],
) -> ((Vec<DVec2>, Vec<f64>), Vec<f64>) {
    /// Turn per meter over the whole look at which a real bend begins, and is
    /// certain.
    const REAL: [f64; 2] = [0.004, 0.01];
    let street = Street::new(roads, |i| &lines[i], joints, edge, BROAD + LOOK);
    let longer = street.len / s[s.len() - 1].max(0.1);
    s.iter()
        .map(|s| {
            let s = s * longer;
            let (broad, near) = (street.turn(s, BROAD, LOOK), street.turn(s, NEAR, 8.0));
            let bends = ((broad.abs() - REAL[0]) / (REAL[1] - REAL[0])).clamp(0.0, 1.0);
            let jogs = (-near * broad.signum() / REAL[0]).clamp(0.0, 1.0);
            let (real, near) = (bends * (1.0 - jogs), street.turn(s, 6.0, 4.0));
            (
                (street.left(s), broad + (near - broad) * real),
                1.0 - 0.9 * real,
            )
        })
        .unzip()
}

/// Meters by which each point of the strips moves to the left.  Strips are
/// parts of one street.  `held` gives the move of ends which cannot choose.
fn solve(
    roads: &Roads,
    strips: &[&Strip],
    joints: &[Joint],
    held: impl Fn(usize, NodeIx) -> Option<DVec2>,
) -> Vec<Vec<f64>> {
    let firsts: Vec<usize> = strips
        .iter()
        .scan(0, |n, s| {
            let first = *n;
            *n += s.s.len();
            Some(first)
        })
        .collect();
    let n: usize = strips.iter().map(|s| s.s.len()).sum();
    let mut wants = Wants::new(n);
    for (strip, &first) in strips.iter().zip(&firsts) {
        let e = &roads.edges[strip.edge].attr;
        for forward in [true, false] {
            let lanes: Vec<usize> = (0..e.lanes.len())
                .filter(|&i| travel(e.lanes[i].kind) && e.lanes[i].forward == forward)
                .collect();
            if lanes.is_empty() {
                continue;
            }
            let spot = |k| strip.spot(first, k, strip.offset(e, &lanes, k));
            for k in 2..strip.s.len() {
                wants.smooth([spot(k - 2), spot(k - 1), spot(k)], strip.stiff[k - 1]);
            }
        }
        for (node, k) in [(e.from, 0), (e.to, strip.s.len() - 1)] {
            if let Some(by) = held(strip.edge, node) {
                wants.add(&[(first + k, 1.0)], by.dot(strip.left[k]), 1e3);
            }
        }
        for k in 0..strip.s.len() {
            wants.add(&[(first + k, 1.0)], 0.0, 1e-3);
        }
    }
    let place = |edge: usize| strips.iter().position(|s| s.edge == edge);
    for j in joints {
        let [Some(x), Some(y)] = j.edges.map(place) else {
            continue;
        };
        let (a, b) = (strips[x], strips[y]);
        let [ea, eb] = j.edges.map(|e| &roads.edges[e].attr);
        let flip = if ribbon::turned(ea, eb, j.node) {
            -1.0
        } else {
            1.0
        };
        let near = |k| (a.from(ea, j.node, k), b.from(eb, j.node, k));
        let ends = [(firsts[x] + near(0).0, 1.0), (firsts[y] + near(0).1, -flip)];
        wants.add(&ends, 0.0, 1e4);
        let pairs = ribbon::pairs(ea, eb, j.node, j.parts, j.slip);
        for forward in [true, false] {
            let (p, q): (Vec<usize>, Vec<usize>) = pairs
                .iter()
                .filter(|p| ea.lanes[p.0].forward == forward)
                .copied()
                .unzip();
            if p.is_empty() {
                continue;
            }
            // A step which is left between the lanes is not a bend.
            let step = b.offset(eb, &q, near(0).1) - a.offset(ea, &p, near(0).0) * flip;
            let before = |k| a.spot(firsts[x], near(k).0, a.offset(ea, &p, near(k).0));
            let after = b.offset(eb, &q, near(1).1) - step;
            let after = b.spot(firsts[y], near(1).1, after);
            let stiff = a.stiff[near(0).0].min(b.stiff[near(0).1]);
            wants.smooth([before(1), before(0), after], stiff);
        }
    }
    // Where the middle belongs, how much that counts, how much the limit, and
    // where the limit lies.
    let pulls: Vec<(f64, f64, f64, f64)> = strips
        .iter()
        .flat_map(|s| {
            let limit = move |weight: f64, curbs: bool| match (curbs, s.lone) {
                (true, _) => weight * 20.0,
                (false, true) => STEP * 20.0,
                (false, false) => 0.0,
            };
            let steps = s.pull.iter().zip(&s.curbs);
            steps.map(move |(p, c)| {
                let island = s.half && c.is_some_and(|c| !c.shared);
                let slack = if island { BESIDE_ISLAND } else { SLACK };
                (p.0, p.1, limit(p.1, c.is_some()), slack)
            })
        })
        .collect();
    let rooms: Vec<Option<[f64; 2]>> = strips.iter().flat_map(|s| s.room.clone()).collect();
    let mut by = vec![0.0; n];
    // Curbs which say something else than those around them count less, but
    // lanes stay between them.
    for round in 0..7 {
        let mut wants = wants.clone();
        for (i, &(to, weight, limit, slack)) in pulls.iter().enumerate() {
            let off: f64 = if round == 0 { 0.0 } else { by[i] - to };
            let trust = (1.0 / (1.0 + (off / 0.8).powi(2))).max(0.25);
            wants.add(&[(i, 1.0)], to, weight * trust);
            if limit > 0.0 && off.abs() > slack * 0.9 {
                wants.add(&[(i, 1.0)], to + slack * off.signum(), limit);
            }
            if let Some([least, most]) = rooms[i].filter(|_| round > 0) {
                if by[i] < least + EDGE {
                    wants.add(&[(i, 1.0)], least, STEP * 20.0);
                } else if by[i] > most - EDGE {
                    wants.add(&[(i, 1.0)], most, STEP * 20.0);
                }
            }
        }
        by = wants.solve();
    }
    let ranges = strips.iter().zip(firsts);
    ranges
        .map(|(s, first)| {
            let by = &by[first..first + s.s.len()];
            by.iter().map(|b| b.clamp(-MOST, MOST)).collect()
        })
        .collect()
}

/// Joints at both ends of each edge, where a street goes on.
fn joints(graph: &RoadGraph, moving: &[bool]) -> Vec<Vec<Joint>> {
    let mut joints: Vec<Vec<Joint>> = vec![vec![]; moving.len()];
    for i in (0..moving.len()).filter(|&i| moving[i]) {
        let e = &graph.edges[i];
        for node in [e.from, e.to] {
            let Some(o) = ribbon::partner(graph, EdgeIx(i as u32), node).map(EdgeIx::ix) else {
                continue;
            };
            let toward = |e| away(e, node, 25.0).normalize_or_zero();
            let alone = ribbon::continuation(graph, EdgeIx(i as u32), node).is_some();
            let known = joints[i]
                .iter()
                .any(|j| j.node == node && j.edges.contains(&o));
            let parts = [i, o]
                .iter()
                .any(|&e| ribbon::parts(graph, EdgeIx(e as u32), node));
            let straight = -toward(e).dot(toward(&graph.edges[o])) > STRAIGHT;
            if moving[o] && !known && (straight || parts || alone) {
                let joint = Joint {
                    edges: [i, o],
                    node,
                    parts,
                    slip: ribbon::slip(graph, [i, o].map(|e| EdgeIx(e as u32)), node),
                };
                joints[i].push(joint);
                joints[o].push(joint);
            }
        }
    }
    joints
}

/// Edges which join into one street, in groups.
fn streets(moving: &[bool], joints: &[Vec<Joint>]) -> Vec<Vec<usize>> {
    let mut seen = vec![false; moving.len()];
    let mut out = vec![];
    // Ends first, so that neighbors get neighboring unknowns.
    let mut starts: Vec<usize> = (0..moving.len()).filter(|&i| moving[i]).collect();
    starts.sort_by_key(|&i| joints[i].len());
    for start in starts {
        let (mut group, mut next) = (vec![], vec![start]);
        while let Some(e) = next.pop() {
            if !std::mem::replace(&mut seen[e], true) {
                group.push(e);
                next.extend(joints[e].iter().flat_map(|j| j.edges));
            }
        }
        if !group.is_empty() {
            out.push(group);
        }
    }
    out
}

/// The pavement at each step of a strip.  Near a junction, pavement far to one
/// side belongs to the street which crosses.
fn beside(
    roads: &Roads,
    strip: &Strip,
    sections: &[(f64, curbs::Section)],
    fits: impl Fn(f64) -> bool,
) -> Vec<Option<curbs::Section>> {
    /// Meters between the middle of the pavement and the road.
    const ASIDE: f64 = 2.5;
    let e = &roads.edges[strip.edge].attr;
    let total = strip.s[strip.s.len() - 1];
    let half = f64::from(e.width()) / 2.0;
    let corner = |s: f64| {
        let near = |n: NodeIx, s: f64| s < CORNER && roads.nodes[n.ix()].junction.is_some();
        near(e.from, s) || near(e.to, total - s)
    };
    let seen: Vec<_> = sections
        .iter()
        .filter(|(s, c)| {
            // Meters which the road has to move onto the pavement.
            let off = if c.width() > 2.0 * half {
                (c.right + half).max(half - c.left)
            } else {
                (c.left + c.right).abs() / 2.0
            };
            fits(c.width() - 2.0 * half) && (off < ASIDE || !corner(*s))
        })
        .collect();
    let at = |&s: &f64| {
        let near = seen
            .iter()
            .min_by(|a, b| (a.0 - s).abs().total_cmp(&(b.0 - s).abs()))?;
        ((near.0 - s).abs() < 2.5).then_some(near.1)
    };
    strip.s.iter().map(at).collect()
}

/// Where the curbs put the street, with the lanes in the middle of the pavement,
/// and how much that counts.
fn pull(roads: &Roads, strip: &Strip, joints: &[Joint]) -> Vec<(f64, f64)> {
    /// Meters from the undivided part of a street over which its halves leave
    /// the middle, while the curbs show the pavement of both.
    const PART: f64 = 30.0;
    let e = &roads.edges[strip.edge].attr;
    let two_way = |e: &RoadEdge| {
        let ways = |f| e.lanes.iter().any(|l| travel(l.kind) && l.forward == f);
        ways(true) && ways(false)
    };
    let parts = |n: NodeIx| {
        let mut here = joints.iter().filter(|j| j.node == n);
        !two_way(e) && here.any(|j| j.edges.iter().any(|&o| two_way(&roads.edges[o].attr)))
    };
    let (parts_from, parts_to) = (parts(e.from), parts(e.to));
    let total = strip.s[strip.s.len() - 1];
    let step = total / (strip.s.len() - 1) as f64;
    let corner = |n: NodeIx, s: f64| roads.nodes[n.ix()].junction.is_some() && s < CORNER;
    let at = |((&s, curbs), aside): ((&f64, &Option<curbs::Section>), &f64)| {
        let parting = parts_from && s < PART || parts_to && total - s < PART;
        match curbs {
            Some(x) => {
                let trust = if parting && x.shared { 0.1 } else { 1.0 };
                ((x.left + x.right) / 2.0 + aside, step * trust)
            }
            None if corner(e.from, s) || corner(e.to, total - s) => (0.0, step * 0.02),
            None => (0.0, step * 0.1),
        }
    };
    let steps = strip.s.iter().zip(&strip.curbs).zip(&strip.aside);
    steps.map(at).collect()
}

/// Median width of the pavement which other roads do not share.
fn usual_width<'a>(strips: impl IntoIterator<Item = &'a Strip>) -> Option<f64> {
    let sections = strips.into_iter().flat_map(|s| s.curbs.iter().flatten());
    let mut widths: Vec<f64> = sections.filter(|c| !c.shared).map(|c| c.width()).collect();
    widths.sort_by(f64::total_cmp);
    widths.get(widths.len() / 2).copied()
}

/// Whether both curbs step to the same side where two edges join.
fn jogs(a: (&Strip, &RoadEdge), b: (&Strip, &RoadEdge), node: NodeIx) -> bool {
    /// Meters from the joint where curbs run straight, and show their line.
    const SEEN: std::ops::Range<f64> = 8.0..50.0;
    const LEAST: f64 = 1.5;
    let end = |(strip, e): (&Strip, &RoadEdge)| {
        let last = strip.s.len() - 1;
        let far = strip.from(e, node, ((SEEN.end / STEP) as usize).min(last));
        (strip.p[strip.from(e, node, 0)], strip.p[far])
    };
    let (at, along) = (end(a).0, (end(b).1 - end(a).1).normalize_or_zero());
    let aside = geom::left(along);
    // Where the lines of the left and the right curb pass the joint.
    let lines = |(strip, e): (&Strip, &RoadEdge)| -> Option<[f64; 2]> {
        let mut seen: Vec<[f64; 3]> = vec![];
        for k in 0..strip.s.len() {
            let i = strip.from(e, node, k);
            let Some(c) = &strip.curbs[i] else { continue };
            if SEEN.contains(&strip.p[i].distance(at)) {
                let mut y =
                    [c.left, c.right].map(|m| (strip.p[i] + strip.left[i] * m - at).dot(aside));
                y.sort_by(|a, b| b.total_cmp(a));
                seen.push([(strip.p[i] - at).dot(along), y[0], y[1]]);
            }
        }
        let n = seen.len() as f64;
        if n < 4.0 {
            return None;
        }
        let mean = |i: usize| seen.iter().map(|q| q[i]).sum::<f64>() / n;
        let x = mean(0);
        let spread: f64 = seen.iter().map(|q| (q[0] - x).powi(2)).sum();
        Some([1, 2].map(|i| {
            let y = mean(i);
            let slope = seen.iter().map(|q| (q[0] - x) * (q[i] - y)).sum::<f64>() / spread;
            y - slope * x
        }))
    };
    let (Some(a), Some(b)) = (lines(a), lines(b)) else {
        return false;
    };
    let by = [b[0] - a[0], b[1] - a[1]];
    by[0] * by[1] > 0.0 && by.iter().all(|m| m.abs() > LEAST)
}

/// Lets streets bend within the crossings where their curbs jog.
fn ease(roads: &Roads, strips: &mut [Option<Strip>], joints: &[Vec<Joint>]) -> usize {
    const LOOSE: f64 = 0.01;
    let edge = |strips: &[Option<Strip>], e: usize, node| {
        let strip = strips[e].as_ref()?;
        let a = &roads.edges[e].attr;
        let bare = |k: &usize| {
            let near = *k as f64 * STEP;
            near < 6.0 || near < CORNER && strip.curbs[strip.from(a, node, *k)].is_none()
        };
        let within = (0..strip.s.len()).take_while(bare);
        Some(within.map(|k| strip.from(a, node, k)).collect::<Vec<_>>())
    };
    let all = joints.iter().enumerate();
    let jogging: Vec<Joint> = all
        .flat_map(|(i, js)| js.iter().filter(move |j| j.edges[0] == i))
        .filter(|j| roads.nodes[j.node.ix()].junction.is_some())
        .filter(|j| {
            let [a, b] = j
                .edges
                .map(|e| Some((strips[e].as_ref()?, &roads.edges[e].attr)));
            a.zip(b).is_some_and(|(a, b)| jogs(a, b, j.node))
        })
        .copied()
        .collect();
    for j in &jogging {
        for e in j.edges {
            let within = edge(&*strips, e, j.node).unwrap_or_default();
            if let Some(strip) = &mut strips[e] {
                for k in within {
                    strip.stiff[k] = LOOSE;
                }
            }
        }
    }
    jogging.len()
}

/// Moves the points of an edge which hangs on nodes that moved.
fn follow(e: &mut Edge, a: DVec2, b: DVec2) {
    /// Least meters over which a road goes back to the place on the map, and
    /// meters for each meter to the side.
    const REACH: f64 = 15.0;
    const GENTLE: f64 = 12.0;
    let cum = geom::cumulative(&e.pts);
    let total = cum[cum.len() - 1];
    let [ra, rb] = [a, b].map(|m| (m.length() * GENTLE).max(REACH));
    for (p, &s) in e.pts.iter_mut().zip(&cum) {
        *p += if total < ra + rb {
            a.lerp(b, s / total.max(1e-6))
        } else {
            a * smooth(1.0 - s / ra) + b * smooth(1.0 - (total - s) / rb)
        };
    }
}

/// Whether a crossing is at a node, or within `far` meters along the streets.
fn by_crossing(roads: &Roads, node: NodeIx, far: f64) -> bool {
    let mut reached = HashMap::from([(node, far)]);
    let mut next = vec![(node, far)];
    while let Some((node, left)) = next.pop() {
        let node = &roads.nodes[node.ix()];
        if node.junction.is_some() {
            return true;
        }
        for &e in &node.edges {
            let e = &roads.edges[e as usize];
            let left = left - geom::length(&e.pts);
            if left <= 0.0 || !e.attr.class.street() {
                continue;
            }
            for n in [e.attr.from, e.attr.to] {
                if reached.get(&n).is_none_or(|&l| l < left) {
                    reached.insert(n, left);
                    next.push((n, left));
                }
            }
        }
    }
    false
}

/// Leaves out the sections near a crossing which the corners or the nose of a
/// median push aside of those farther on.
fn without_mouths(
    all: &[(f64, curbs::Section)],
    total: f64,
    ends: [bool; 2],
) -> Vec<(f64, curbs::Section)> {
    const MOUTH: f64 = 30.0;
    const ASIDE: f64 = 0.8;
    let middle = |s: &curbs::Section| (s.left + s.right) / 2.0;
    let beyond = |from_end: bool| {
        let far = |s: f64| if from_end { total - s } else { s };
        let near = |s: &&(f64, curbs::Section)| (MOUTH..2.5 * MOUTH).contains(&far(s.0));
        let mut m: Vec<f64> = all.iter().filter(near).map(|s| middle(&s.1)).collect();
        m.sort_by(f64::total_cmp);
        (m.len() > 2).then(|| m[m.len() / 2])
    };
    let beyond = [
        ends[0].then(|| beyond(false)),
        ends[1].then(|| beyond(true)),
    ];
    let agrees = |(s, x): &&(f64, curbs::Section)| {
        let far = [*s, total - *s];
        (0..2).all(|k| match beyond[k].flatten() {
            Some(m) if far[k] < MOUTH => (middle(x) - m).abs() < ASIDE,
            _ => true,
        })
    };
    all.iter().filter(agrees).copied().collect()
}

/// The edges of round islands, which the map does not always name as such.
fn circles(roads: &Roads) -> HashSet<usize> {
    const AROUND: f64 = 200.0;
    const TURN: f64 = 0.9;
    let one_way = |i: usize| {
        let a = &roads.edges[i].attr;
        a.class.street() && !a.link && a.lanes.iter().all(|l| l.forward)
    };
    let dirs = |i: usize| {
        let p = &roads.edges[i].pts;
        [p[1] - p[0], p[p.len() - 1] - p[p.len() - 2]]
    };
    let turned = |i: usize| -> f64 {
        let bends = roads.edges[i].pts.windows(3);
        bends
            .map(|w| (w[1] - w[0]).angle_to(w[2] - w[1]))
            .sum::<f64>()
    };
    let mut found = HashSet::new();
    for first in 0..roads.edges.len() {
        if found.contains(&first) || !one_way(first) {
            continue;
        }
        let (mut way, mut len, mut turn) = (vec![], 0.0, 0.0);
        let mut at = Some(first);
        while let Some(i) = at {
            way.push(i);
            len += geom::length(&roads.edges[i].pts);
            turn += turned(i);
            if len > AROUND {
                break;
            }
            let end = roads.edges[i].attr.to;
            let onto = roads.nodes[end.ix()].edges.iter().map(|&e| e as usize);
            // The way around bears left.
            let next = onto
                .filter(|&o| o != i && roads.edges[o].attr.from == end && one_way(o))
                .map(|o| (dirs(i)[1].angle_to(dirs(o)[0]), o))
                .filter(|(a, _)| a.abs() < TURN)
                .max_by(|a, b| a.0.total_cmp(&b.0));
            turn += next.map_or(0.0, |n| n.0);
            at = next.map(|n| n.1);
            if at == Some(first) {
                if (turn - std::f64::consts::TAU).abs() < 0.5 {
                    found.extend(way);
                }
                break;
            }
        }
    }
    found
}

/// Lays the streets, except the `placed` ways.  Turn lanes which the map draws
/// as links run beside a median and then cross oncoming traffic, so they keep
/// their shape, and only the ends follow the streets.
pub fn lay(
    roads: &mut Roads,
    graph: &RoadGraph,
    shapes: &Shapes,
    osm: &Osm,
    placed: &HashSet<i64>,
) {
    let rounds = crate::lanes::roundabouts(osm);
    let circles = circles(roads);
    let moving: Vec<bool> = roads
        .edges
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let a = &e.attr;
            a.class.street()
                && (a.class == RoadClass::Motorway) == a.link
                && !a.tunnel
                && a.from != a.to
                && !busways::center_running(a)
                && !rounds.contains(&e.way)
                && !circles.contains(&i)
                && !placed.contains(&e.way)
        })
        .collect();
    let joints = joints(graph, &moving);
    let firm: Vec<bool> = roads
        .nodes
        .iter()
        .map(|n| {
            let mut edges = n.edges.iter().map(|&e| e as usize);
            edges.any(|e| {
                let a = &roads.edges[e].attr;
                let turn = a.link && a.class != RoadClass::Motorway;
                (a.class.street() || a.class == RoadClass::Busway) && !turn && !moving[e]
            })
        })
        .collect();
    let mine: Vec<usize> = (0..moving.len()).filter(|&i| moving[i]).collect();
    let groups = streets(&moving, &joints);
    let around = ways(roads);
    let index = curbs::index(&around);
    let near = cells(mine.iter().map(|&i| &roads.edges[i].pts[..]));
    let curbs = Curbs::new(shapes, &near);
    let lines: Vec<Vec<DVec2>> = (0..moving.len())
        .into_par_iter()
        .map(|i| line(roads, graph, &joints, i))
        .collect();
    let mut strips: Vec<Option<Strip>> = (0..moving.len())
        .into_par_iter()
        .map(|i| {
            let mut strip = moving[i].then(|| Strip::new(roads, graph, &lines, &joints, i))?;
            let mut sections = curbs::sections(&curbs, &around, &index, i);
            // A ramp shares the ground of the road which it leaves.
            sections.retain_mut(|(_, s)| {
                if let Some([right, left]) = s.clear {
                    (s.right, s.left) = (right, left);
                }
                !s.crowded || s.clear.is_some()
            });
            let total = geom::length(around[i].pts);
            let ends = [roads.edges[i].attr.from, roads.edges[i].attr.to];
            let ends = ends.map(|n| by_crossing(roads, n, 30.0));
            let sections = without_mouths(&sections, total, ends);
            let half = f64::from(roads.edges[i].attr.width()) / 2.0;
            // Much narrower pavement is only one side of a street with a median.
            let fits = |more: f64| more < 1.5 && more > -0.6 * half;
            strip.curbs = beside(roads, &strip, &sections, fits);
            let wide = beside(roads, &strip, &sections, |more| more >= 1.5);
            let room = |(c, aside): (Option<curbs::Section>, &f64)| {
                c.map(|c| [c.right + half + aside, c.left - half + aside])
            };
            strip.room = wide.into_iter().zip(&strip.aside).map(room).collect();
            strip.pull = pull(roads, &strip, &joints[i]);
            let mut places = strip.p.iter().zip(&strip.left);
            strip.lone =
                places.all(|(p, l)| curbs.across(*p, -geom::left(*l), curbs::seam).is_none());
            Some(strip)
        })
        .collect();
    let jogging = ease(roads, &mut strips, &joints);
    let overlap = |roads: &Roads| -> Vec<[(f64, Vec<u32>); 2]> {
        // The halves of a street meet at a node, but their lanes do not.
        let halves: Vec<(usize, Vec<DVec2>)> = mine
            .par_iter()
            .filter(|&&i| joints[i].iter().any(|j| j.parts))
            .map(|&i| (i, line(roads, graph, &joints, i)))
            .collect();
        let mut ways = ways(roads);
        for (i, line) in &halves {
            ways[*i].pts = line;
        }
        let index = curbs::index(&ways);
        mine.par_iter()
            .map(|&i| {
                let a = &roads.edges[i].attr;
                let ends = [a.from, a.to];
                let near = |b: &RoadEdge| ends.contains(&b.from) || ends.contains(&b.to);
                [
                    curbs::overlap(&ways, &index, i, |b, against| against || !near(b)),
                    curbs::overlap(&ways, &index, i, |_, against| against),
                ]
            })
            .collect()
    };
    // Overlap to put up with, in meters.
    let limits: Vec<[f64; 2]> = overlap(roads)
        .into_iter()
        .zip(&mine)
        .map(|([all, against], &i)| {
            let more = (geom::length(around[i].pts) * 0.03).max(3.0);
            [all.0 + more, against.0 + 1.0]
        })
        .collect();
    drop(around);
    let old: Vec<Vec<DVec2>> = roads.edges.iter().map(|e| e.pts.clone()).collect();
    let places: Vec<DVec2> = roads.nodes.iter().map(|n| n.p).collect();
    let mut by: Vec<Vec<f64>> = vec![vec![]; moving.len()];
    let mut stay: HashMap<usize, f64> = HashMap::new();
    let mut again: Vec<&Vec<usize>> = groups.iter().collect();
    let stays = |_, n: NodeIx| firm[n.ix()].then_some(DVec2::ZERO);
    let mut bends: Vec<&Vec<usize>> = groups.iter().collect();
    let mut street_width = vec![0.0; strips.len()];
    for group in &bends {
        let parts = group.iter().filter_map(|&i| strips[i].as_ref());
        let width = usual_width(parts).unwrap_or(0.0);
        for &i in *group {
            let lanes = &roads.edges[i].attr.lanes;
            if lanes.iter().any(|l| l.forward != lanes[0].forward) {
                street_width[i] = width;
            }
        }
    }
    for _ in 0..2 {
        let turned: HashSet<usize> = lay_groups(roads, &strips, &joints, &bends, stays)
            .into_iter()
            .filter(|(i, by)| {
                let strip = strips[*i].as_mut();
                strip.is_some_and(|s| {
                    s.turn_with_curbs(roads, &lines, &joints, by, street_width[*i])
                })
            })
            .map(|(i, _)| i)
            .collect();
        bends.retain(|g| g.iter().any(|i| turned.contains(i)));
    }
    for round in 0..=ROUNDS {
        for (i, b) in lay_groups(roads, &strips, &joints, &again, stays) {
            by[i] = b;
        }
        // A street which ends at another one bends toward the new place.
        let moves = meet(roads, &strips, &by, &joints, &firm);
        let goes_on = |i: usize, n: NodeIx| joints[i].iter().any(|j| j.node == n);
        let loose = |i: usize, n: NodeIx| (!goes_on(i, n)).then(|| moves[n.ix()]);
        let ends: Vec<&Vec<usize>> = groups
            .iter()
            .filter(|g| g.iter().any(|&i| misses(roads, &strips, &by, i, loose)))
            .collect();
        let held = |i, n| stays(i, n).or_else(|| loose(i, n));
        for (i, b) in lay_groups(roads, &strips, &joints, &ends, held) {
            by[i] = b;
        }
        let moves = meet(roads, &strips, &by, &joints, &firm);
        shift(roads, &strips, &by, &moves);
        if round == ROUNDS {
            break;
        }
        // Where streets push into each other, both keep their place.
        let worse: HashSet<usize> = overlap(roads)
            .into_iter()
            .zip(&limits)
            .zip(&mine)
            .flat_map(|((after, limits), &i)| {
                let over = after
                    .into_iter()
                    .zip(limits)
                    .filter(|(a, most)| a.0 > **most);
                over.flat_map(move |(a, _)| a.1.into_iter().map(|o| o as usize).chain([i]))
            })
            .chain(crossed(roads, &old))
            .filter(|&i| moving[i])
            .collect();
        if worse.is_empty() {
            break;
        }
        for &i in &worse {
            let weight = stay.get(&i).map_or(STEP, |w| w * FIRMER);
            stay.insert(i, weight);
            if let Some(s) = &mut strips[i] {
                s.pull = vec![(0.0, weight); s.s.len()];
                s.room = vec![None; s.s.len()];
            }
        }
        again = groups
            .iter()
            .filter(|g| g.iter().any(|i| worse.contains(i)))
            .collect();
        for (e, pts) in roads.edges.iter_mut().zip(&old) {
            e.pts.clone_from(pts);
        }
        for (n, p) in roads.nodes.iter_mut().zip(&places) {
            n.p = *p;
        }
    }
    info!(
        "{} whole streets laid, {jogging} jogs kept, and {} roads kept in place to avoid overlaps",
        groups.len(),
        stay.len()
    );
}

/// The least and greatest meters by which a ramp lies to the left of the road
/// that it leaves.  Both lines begin at the fork.
fn beside_road(ramp: &[DVec2], road: &[DVec2]) -> (f64, f64) {
    const FORK: f64 = 60.0;
    let (cum, len) = (geom::cumulative(ramp), geom::length(road));
    let far = cum[cum.len() - 1].min(len).min(FORK);
    let offset = |k: usize| {
        let p = geom::point_at(ramp, &cum, far * k as f64 / 12.0).0;
        let near = road
            .windows(2)
            .min_by(|a, b| {
                let away = |w: &[DVec2]| geom::seg_dist(p, w[0], w[1]).0;
                away(a).total_cmp(&away(b))
            })
            .expect("a line has two points");
        let along = (near[1] - near[0]).normalize_or_zero();
        (p - near[0]).dot(geom::left(along))
    };
    (1..=12)
        .map(offset)
        .fold((f64::MAX, f64::MIN), |(a, b), o| (a.min(o), b.max(o)))
}

/// Ramps which now cross the road that they leave or join.  `old` holds the
/// lines of all edges before the move.
fn crossed(roads: &Roads, old: &[Vec<DVec2>]) -> Vec<usize> {
    const OVER: f64 = 0.5;
    let crosses = |i: usize, o: usize, start: bool| {
        let line = |pts: &[DVec2]| -> Vec<DVec2> {
            if start {
                pts.to_vec()
            } else {
                pts.iter().rev().copied().collect()
            }
        };
        let was = beside_road(&line(&old[i]), &line(&old[o]));
        let is = beside_road(&line(&roads.edges[i].pts), &line(&roads.edges[o].pts));
        if was.0 + was.1 > 0.0 {
            is.0 < was.0.min(0.0) - OVER
        } else {
            is.1 > was.1.max(0.0) + OVER
        }
    };
    let ramp = |i: &usize| {
        let a = &roads.edges[*i].attr;
        a.link && a.class == RoadClass::Motorway
    };
    (0..roads.edges.len())
        .into_par_iter()
        .filter(ramp)
        .filter(|&i| {
            let a = &roads.edges[i].attr;
            [(a.from, true), (a.to, false)]
                .into_iter()
                .any(|(n, start)| {
                    let mut edges = roads.nodes[n.ix()].edges.iter().map(|&o| o as usize);
                    edges.any(|o| {
                        let b = &roads.edges[o].attr;
                        let end = if start { b.from } else { b.to };
                        b.class.street() && !b.link && end == n && crosses(i, o, start)
                    })
                })
        })
        .collect()
}

/// Solves groups of edges, and gives the meters to the left for each edge.
fn lay_groups(
    roads: &Roads,
    strips: &[Option<Strip>],
    joints: &[Vec<Joint>],
    groups: &[&Vec<usize>],
    held: impl Fn(usize, NodeIx) -> Option<DVec2> + Sync,
) -> Vec<(usize, Vec<f64>)> {
    groups
        .par_iter()
        .flat_map_iter(|group| {
            let strips: Vec<&Strip> = group.iter().flat_map(|&i| &strips[i]).collect();
            let within: Vec<Joint> = group
                .iter()
                .flat_map(|&i| joints[i].iter().filter(move |j| j.edges[0] == i))
                .copied()
                .collect();
            let by = solve(roads, &strips, &within, &held);
            group.iter().copied().zip(by).collect::<Vec<_>>()
        })
        .collect()
}

/// Whether an end of the edge lies beside the place where its node goes.
fn misses(
    roads: &Roads,
    strips: &[Option<Strip>],
    by: &[Vec<f64>],
    edge: usize,
    to: impl Fn(usize, NodeIx) -> Option<DVec2>,
) -> bool {
    const FAR: f64 = 0.1;
    let Some(strip) = &strips[edge] else {
        return false;
    };
    let e = &roads.edges[edge].attr;
    let ends = [(e.from, 0), (e.to, strip.s.len() - 1)];
    ends.into_iter().any(|(node, k)| {
        to(edge, node).is_some_and(|m| (m.dot(strip.left[k]) - by[edge][k]).abs() > FAR)
    })
}

/// How each node moves with the strips which end there.
fn meet(
    roads: &Roads,
    strips: &[Option<Strip>],
    by: &[Vec<f64>],
    joints: &[Vec<Joint>],
    firm: &[bool],
) -> Vec<DVec2> {
    (0..roads.nodes.len())
        .into_par_iter()
        .map(|n| {
            if firm[n] {
                return DVec2::ZERO;
            }
            let (mut sum, mut to, mut widest) = (DMat2::ZERO, DVec2::ZERO, 0.1_f64);
            for &i in &roads.nodes[n].edges {
                let i = i as usize;
                let Some(strip) = &strips[i] else { continue };
                let a = &roads.edges[i].attr;
                let node = NodeIx(n as u32);
                let k = strip.from(a, node, 0);
                let width = f64::from(a.width());
                let goes_on = joints[i].iter().any(|j| j.node == node);
                // Ramps and side streets follow the street which goes on.
                let weight = match (goes_on, a.link) {
                    (true, _) => width,
                    (false, false) => width * 0.05,
                    (false, true) => width * 0.002,
                };
                let side = strip.left[k];
                sum += DMat2::from_cols(side * side.x, side * side.y) * weight;
                to += side * by[i][k] * weight;
                widest = widest.max(weight);
            }
            let loose = DMat2::from_diagonal(DVec2::splat(widest * 0.05));
            ((sum + loose).inverse() * to).clamp_length_max(MOST)
        })
        .collect()
}

/// Drops the points next to the ends of a line which an end has passed.
/// `before` is the direction in which the line left each end.
fn unfold(pts: &mut Vec<DVec2>, before: [DVec2; 2]) {
    /// Meters between an end and the next point.
    const NEAR: f64 = 1.0;
    for ahead in before {
        while pts.len() > 2 && (pts[1] - pts[0]).dot(ahead) < NEAR {
            pts.remove(1);
        }
        pts.reverse();
    }
}

/// Moves nodes and edges by the meters found for each strip.
fn shift(roads: &mut Roads, strips: &[Option<Strip>], by: &[Vec<f64>], moves: &[DVec2]) {
    roads.edges.par_iter_mut().enumerate().for_each(|(i, e)| {
        let (a, b) = (moves[e.attr.from.ix()], moves[e.attr.to.ix()]);
        let last = e.pts.len() - 1;
        let before = [(0, 1), (last, last - 1)]
            .map(|(end, next)| (e.pts[next] - e.pts[end]).normalize_or_zero());
        let Some(strip) = &strips[i] else {
            if a != DVec2::ZERO || b != DVec2::ZERO {
                follow(e, a, b);
                unfold(&mut e.pts, before);
            }
            return;
        };
        let cum = geom::cumulative(&e.pts);
        let total = cum[cum.len() - 1];
        let reach = (total * 0.3).clamp(0.1, 6.0);
        for (p, &s) in e.pts.iter_mut().zip(&cum) {
            let (wa, wb) = (smooth(1.0 - s / reach), smooth(1.0 - (total - s) / reach));
            *p += strip.moved(&by[i], s) * (1.0 - wa - wb) + a * wa + b * wb;
        }
        unfold(&mut e.pts, before);
    });
    for (n, d) in roads.nodes.iter_mut().zip(moves) {
        n.p += *d;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::roads::Node;

    /// A street of three edges, whose curbs show beside the first and the last.
    fn laid(line: impl Fn(f64) -> DVec2, lanes: [&[Lane]; 3]) -> Roads {
        let at = [0.0, 120.0, 150.0, 270.0];
        let node = |k: usize| Node {
            osm: k as u32,
            p: line(at[k]),
            z: 0.0,
            control: Control::None,
            junction: Some(JunctionIx(0)),
            crosswalk: false,
            edges: (k.saturating_sub(1)..=k.min(2)).map(|e| e as u32).collect(),
        };
        let edge = |k: usize| {
            let steps = 0..=((at[k + 1] - at[k]) / 3.0) as usize;
            let pts = steps.map(|i| line(at[k] + i as f64 * 3.0)).collect();
            Edge {
                attr: RoadEdge {
                    from: NodeIx(k as u32),
                    to: NodeIx(k as u32 + 1),
                    points: vec![],
                    control_from: Control::None,
                    control_to: Control::None,
                    class: RoadClass::Secondary,
                    link: false,
                    name: Some(0),
                    ref_: None,
                    speed_limit: 13.0,
                    lanes: lanes[k].to_vec(),
                    sidewalk_left: false,
                    sidewalk_right: false,
                    curb: None,
                    bridge: false,
                    tunnel: false,
                    layer: 0,
                    surface: Surface::Asphalt,
                    lit: false,
                    traced: None,
                },
                pts,
                z: vec![0.0; ((at[k + 1] - at[k]) / 3.0) as usize + 1],
                way: 1,
                destination: None,
                exit: None,
            }
        };
        let mut roads = Roads {
            nodes: (0..4).map(node).collect(),
            edges: (0..3).map(edge).collect(),
            ..Roads::default()
        };
        let graph = crate::build::pack_roads(&roads);
        let joints = joints(&graph, &[true; 3]);
        let lines: Vec<Vec<DVec2>> = (0..3)
            .map(|i| super::line(&roads, &graph, &joints, i))
            .collect();
        let half = f64::from(roads.edges[0].attr.width()) / 2.0;
        let seen = curbs::Section {
            right: -half,
            left: half,
            shared: false,
            split: false,
            crowded: false,
            clear: None,
        };
        let mut strips: Vec<Option<Strip>> = (0..3)
            .map(|i| {
                let mut s = Strip::new(&roads, &graph, &lines, &joints, i);
                let (weight, seen) = if i == 1 {
                    (0.1, None)
                } else {
                    (1.0, Some(seen))
                };
                s.pull = vec![(0.0, STEP * weight); s.s.len()];
                s.curbs = vec![seen; s.s.len()];
                Some(s)
            })
            .collect();
        ease(&roads, &mut strips, &joints);
        let all: Vec<&Strip> = strips.iter().flatten().collect();
        let between = [joints[1][0], joints[1][1]];
        let by = solve(&roads, &all, &between, |_, _| None);
        let moves = meet(&roads, &strips, &by, &joints, &[false; 4]);
        shift(&mut roads, &strips, &by, &moves);
        roads
    }

    fn lane(kind: LaneKind, forward: bool, turns: u8) -> Lane {
        Lane {
            kind,
            forward,
            width: 3.5,
            turns,
        }
    }

    fn most(roads: &Roads, off: impl Fn(&DVec2) -> f64) -> f64 {
        roads.edges[1].pts.iter().map(off).fold(0.0, f64::max)
    }

    #[test]
    fn false_jogs_go_and_lasting_bends_stay() {
        let two = [false, true].map(|f| lane(LaneKind::Drive, f, 0));
        let jog = |s: f64| {
            if (120.0..=150.0).contains(&s) {
                2.0
            } else {
                0.0
            }
        };
        let roads = laid(|s| DVec2::new(s, jog(s)), [&two; 3]);
        let off = most(&roads, |p| p.y.abs());
        assert!(off < 0.6, "{off} m");

        let roads = laid(|s| DVec2::from_angle(s / 200.0) * 200.0, [&two; 3]);
        let off = most(&roads, |p| (p.length() - 200.0).abs());
        assert!(off < 0.3, "{off} m");
    }

    #[test]
    fn turn_lanes_leave_the_street_in_place() {
        use LaneKind::{Drive, Parking};
        let plain = [
            (Parking, false),
            (Drive, false),
            (Drive, true),
            (Parking, true),
        ]
        .map(|(k, f)| lane(k, f, 0));
        let turn =
            [(false, 0), (false, TURN_LEFT), (true, 0), (true, 0)].map(|(f, t)| lane(Drive, f, t));
        let roads = laid(|s| DVec2::new(s, 0.0), [&plain, &turn, &plain]);
        let off = most(&roads, |p| p.y.abs());
        assert!(off < 0.1, "{off} m");
    }
}
