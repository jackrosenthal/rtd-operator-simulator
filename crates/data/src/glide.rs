//! Straightens the lanes of freeways.  The map's centerlines and the fit
//! between the curbs step sideways here and there, and at speed even half a
//! meter throws a bus aside.

use std::collections::HashMap;

use glam::DVec2;
use rayon::prelude::*;
use rtd_core::world::*;
use rtd_world::surface::ribbon::{Drift, FAST, onward, street, travel};

use crate::geom;
use crate::roads::Roads;

const STEP: f64 = 5.0;
/// Farthest that a lane moves, in meters, on the open road and near a fork.
const MOST: [f64; 2] = [2.5, 6.0];
/// Meters over which a move fades at the end of a freeway, and along ramps.
const FADE: f64 = 80.0;
/// Meters over which lanes bend, on the open road and where their number
/// changes.
const BEND: [f64; 2] = [20.0, 45.0];
/// Meters around a change in the number of lanes where they run straighter.
const STRAIGHT: f64 = 250.0;
/// Meters of road in which lanes part from others, or join them.
const ROOM: f64 = 320.0;

/// A road's edge, with new points, and the moves of both ends.
type Moved = (u32, Vec<DVec2>, [DVec2; 2]);

struct Sample {
    edge: u32,
    /// The road's centerline.
    p: DVec2,
    left: DVec2,
    /// From the centerline to a line which keeps its place among the lanes.
    lane: f64,
    speed: f64,
}

/// The roads of a freeway which arrive at a node, and those which leave.
fn ends(g: &RoadGraph, node: NodeIx, class: RoadClass) -> Option<[Vec<EdgeIx>; 2]> {
    let mut out = [vec![], vec![]];
    for &o in &g.nodes[node.ix()].edges {
        let e = &g.edges[o.ix()];
        if !street(e.class) || e.link {
            continue;
        }
        let one_way = e.lanes.iter().all(|l| l.forward);
        if e.class != class || e.speed_limit <= FAST || e.from == e.to || !one_way {
            return None;
        }
        out[usize::from(e.from == node)].push(o);
    }
    Some(out)
}

/// The road which carries most lanes of a freeway on past the end of an edge,
/// where a road of fewer lanes leaves or joins, e.g., an express lane.
fn through(g: &RoadGraph, ix: EdgeIx) -> Option<EdgeIx> {
    let e = &g.edges[ix.ix()];
    let [into, out] = ends(g, e.to, e.class)?;
    let widest = |of: &[EdgeIx]| {
        let count = |o: &EdgeIx| {
            let lanes = &g.edges[o.ix()].lanes;
            lanes.iter().filter(|l| travel(l.kind)).count()
        };
        let most = of.iter().map(count).max()?;
        let mut of = of.iter().filter(|o| count(o) == most);
        of.next().copied().filter(|_| of.next().is_none())
    };
    let pair = (into.len(), out.len());
    (matches!(pair, (1, 2) | (2, 1)) && widest(&into) == Some(ix))
        .then(|| widest(&out))
        .flatten()
}

fn alike(a: &[Lane], b: &[Lane]) -> bool {
    let same = |(a, b): (&Lane, &Lane)| {
        (a.kind, a.forward) == (b.kind, b.forward) && (a.width - b.width).abs() < 0.1
    };
    a.len() == b.len() && a.iter().zip(b).all(same)
}

/// Makes room for lanes to part from others gently, where the map has a short
/// piece of road between a fork and more road with the same lanes.  Returns how
/// many pieces grew.
pub fn lengthen(roads: &mut Roads, graph: &RoadGraph) -> usize {
    let mut count = 0;
    for a in 0..graph.edges.len() {
        let e = &graph.edges[a];
        for (fork, node, ahead) in [(e.from, e.to, true), (e.to, e.from, false)] {
            let forked = ends(graph, fork, e.class).is_some_and(|[i, o]| i.len() + o.len() == 3);
            let on = onward(graph, EdgeIx(a as u32), node).filter(|_| forked);
            let Some(b) = on.map(EdgeIx::ix) else {
                continue;
            };
            let (short, long) = (&roads.edges[a], &roads.edges[b]);
            let (x, y) = (&short.attr, &long.attr);
            let cum = geom::cumulative(&long.pts);
            let total = cum[cum.len() - 1];
            let have = *geom::cumulative(&short.pts).last().unwrap_or(&0.0);
            let by = (ROOM - have).min(total / 2.0);
            if roads.nodes[node.ix()].edges.len() != 2
                || by < 1.0
                || !alike(&x.lanes, &y.lanes)
                || (x.layer, x.bridge, x.tunnel) != (y.layer, y.bridge, y.tunnel)
            {
                continue;
            }
            let at = if ahead { by } else { total - by };
            let p = geom::point_at(&long.pts, &cum, at).0;
            let k = cum.partition_point(|c| *c < at);
            let (mut head, mut tail) = (long.pts[..k].to_vec(), long.pts[k..].to_vec());
            head.push(p);
            if tail[0].distance(p) > 0.01 {
                tail.insert(0, p);
            }
            let short = &mut roads.edges[a].pts;
            if ahead {
                short.extend(&head[1..]);
                roads.edges[b].pts = tail;
            } else {
                tail.pop();
                tail.append(short);
                *short = tail;
                roads.edges[b].pts = head;
            }
            roads.nodes[node.ix()].p = p;
            count += 1;
        }
    }
    count
}

/// Roads which carry each other's lanes on, in order.
struct Chain {
    roads: Vec<u32>,
    /// Wider roads which the first road leaves, and the last road joins.
    beyond: [Option<u32>; 2],
}

fn chains(graph: &RoadGraph) -> Vec<Chain> {
    let next: HashMap<u32, u32> = (0..graph.edges.len() as u32)
        .into_par_iter()
        .filter_map(|e| {
            let ix = EdgeIx(e);
            let on = onward(graph, ix, graph.edges[e as usize].to);
            Some((e, on.or_else(|| through(graph, ix))?.0))
        })
        .collect();
    let mut before: HashMap<u32, u32> = HashMap::new();
    for (&e, &n) in &next {
        before.insert(n, e);
    }
    let mut firsts: Vec<u32> = next
        .keys()
        .copied()
        .filter(|e| !before.contains_key(e))
        .collect();
    firsts.sort_unstable();
    let one = |of: &[EdgeIx]| (of.len() == 1).then(|| of[0].0);
    let chain = |&e: &u32| {
        let roads: Vec<u32> = std::iter::successors(Some(e), |e| next.get(e).copied()).collect();
        let (first, last) = (
            &graph.edges[e as usize],
            &graph.edges[roads[roads.len() - 1] as usize],
        );
        let before = ends(graph, first.from, first.class).filter(|n| n[1].len() == 2);
        let after = ends(graph, last.to, last.class).filter(|n| n[0].len() == 2);
        let beyond = [
            before.and_then(|n| one(&n[0])),
            after.and_then(|n| one(&n[1])),
        ];
        Chain {
            beyond: beyond.map(|e| e.filter(|e| !roads.contains(e))),
            roads,
        }
    };
    firsts.iter().map(chain).collect()
}

/// A place where the lanes of a freeway step aside.
pub struct Swerve {
    pub at: DVec2,
    pub edges: [u32; 2],
    /// Sideways meters.
    pub by: f64,
}

/// Finds the nodes past which lanes step aside by at least `least` meters.
pub fn swerves(roads: &Roads, graph: &RoadGraph, least: f64) -> Vec<Swerve> {
    /// Meters before and after a node.
    const NEAR: f64 = 100.0;
    let find = |chain: &Chain| {
        let lines = Lines::new(roads, graph, chain);
        let mut out = vec![];
        let n = lines.samples.len();
        let edge = |i: usize| lines.samples[i].edge;
        let [before, after] = chain.beyond;
        let nodes = (1..n)
            .filter(|&i| edge(i - 1) != edge(i))
            .map(|i| (i, [edge(i - 1), edge(i)]))
            .chain(before.map(|e| (0, [e, edge(0)])))
            .chain(after.map(|e| (n - 1, [edge(n - 1), e])));
        for (i, edges) in nodes {
            let near = lines.s.iter().zip(&lines.aside);
            let near = near.filter(|(s, _)| (*s - lines.s[i]).abs() < NEAR);
            let (low, high) = near.fold((0.0_f64, 0.0_f64), |m, (_, &a)| (m.0.min(a), m.1.max(a)));
            if high - low >= least {
                out.push(Swerve {
                    at: lines.samples[i].p,
                    edges,
                    by: high - low,
                });
            }
        }
        out
    };
    chains(graph).par_iter().flat_map_iter(find).collect()
}

/// Moves freeways so that their lanes bend gently, and returns how many.
/// `graph` holds the same roads.
pub fn straighten(roads: &mut Roads, graph: &RoadGraph) -> usize {
    let chains = chains(graph);
    // A road which leaves another follows where the other went.
    [false, true]
        .into_iter()
        .map(|forked| {
            let now = &*roads;
            let moved: Vec<Vec<Moved>> = chains
                .par_iter()
                .filter(|c| c.beyond.iter().any(Option::is_some) == forked)
                .map(|chain| glide(now, graph, chain))
                .collect();
            place(roads, moved)
        })
        .sum()
}

fn place(roads: &mut Roads, moved: Vec<Vec<Moved>>) -> usize {
    let zero = DVec2::ZERO;
    let mut shifts: HashMap<u32, DVec2> = HashMap::new();
    let mut count = 0;
    let mut done = vec![[zero; 2]; roads.edges.len()];
    for (e, pts, ends) in moved.into_iter().flatten() {
        let edge = &mut roads.edges[e as usize];
        edge.pts = pts;
        done[e as usize] = ends;
        for (n, by) in [edge.attr.from, edge.attr.to].into_iter().zip(ends) {
            // An end of a road which joins another stays put.
            let to = shifts.entry(n.0).or_insert(by);
            if by.length() > to.length() {
                *to = by;
            }
        }
        count += 1;
    }
    // Ramps and side roads follow.
    for (edge, ends) in roads.edges.iter_mut().zip(done) {
        let at = |n: NodeIx| shifts.get(&n.0).copied().unwrap_or(zero);
        let (a, b) = (at(edge.attr.from) - ends[0], at(edge.attr.to) - ends[1]);
        if a == zero && b == zero {
            continue;
        }
        let cum = geom::cumulative(&edge.pts);
        let total = cum[cum.len() - 1].max(0.1);
        let far = FADE.min(total);
        for (p, s) in edge.pts.iter_mut().zip(&cum) {
            *p += a * ease(1.0 - s / far) + b * ease(1.0 - (total - s) / far);
        }
    }
    for (n, by) in shifts {
        roads.nodes[n as usize].p += by;
    }
    count
}

fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Samples along a chain of roads.
struct Lines {
    samples: Vec<Sample>,
    /// Meters along the lanes.
    s: Vec<f64>,
    /// Meters to the left from the lanes to a line which bends gently.
    aside: Vec<f64>,
}

impl Lines {
    fn new(roads: &Roads, graph: &RoadGraph, chain: &Chain) -> Self {
        let mut samples: Vec<Sample> = Vec::new();
        let mut lane = 0.0;
        let [before, after] = chain.beyond;
        let all = before.iter().chain(&chain.roads).chain(&after);
        for &e in all {
            let edge = &roads.edges[e as usize];
            let drift = Drift::new(graph, EdgeIx(e));
            let of = edge.attr.lanes.iter().position(|l| travel(l.kind));
            let of = of.unwrap_or(0);
            let cum = geom::cumulative(&edge.pts);
            let total = cum[cum.len() - 1];
            let count = (total / STEP).ceil().max(1.0) as usize;
            let start = drift.lane(of, 0.0);
            for k in 0..=count {
                let s = total * k as f64 / count as f64;
                let p = geom::point_at(&edge.pts, &cum, s).0;
                let a = geom::point_at(&edge.pts, &cum, (s - 4.0).max(0.0)).0;
                let b = geom::point_at(&edge.pts, &cum, (s + 4.0).min(total)).0;
                samples.push(Sample {
                    edge: e,
                    p,
                    left: geom::left((b - a).normalize_or(DVec2::X)),
                    lane: lane - (drift.lane(of, s) - start),
                    speed: f64::from(edge.attr.speed_limit),
                });
            }
            lane -= drift.lane(of, total) - start;
        }
        let line: Vec<DVec2> = samples.iter().map(|q| q.p + q.left * q.lane).collect();
        let mut s = vec![0.0];
        for (i, w) in line.windows(2).enumerate() {
            s.push(s[i] + w[0].distance(w[1]).max(0.01));
        }
        let n = s.len();
        let w: Vec<f64> = (0..n)
            .map(|i| {
                let beyond = chain.beyond.contains(&Some(samples[i].edge));
                let hold = if beyond { 1e6 } else { 1.0 };
                hold * (s[(i + 1).min(n - 1)] - s[i.saturating_sub(1)]) / 2.0
            })
            .collect();
        let count = |e: u32| {
            let lanes = &graph.edges[e as usize].lanes;
            lanes.iter().filter(|l| travel(l.kind)).count()
        };
        let changes: Vec<f64> = (1..n)
            .filter(|&i| count(samples[i - 1].edge) != count(samples[i].edge))
            .map(|i| s[i])
            .collect();
        let k: Vec<f64> = samples
            .iter()
            .zip(&s)
            .map(|(q, s)| {
                let near = changes.iter().map(|c| (c - s).abs());
                let near = near.fold(STRAIGHT, f64::min) / STRAIGHT;
                let bend = BEND[0] + (BEND[1] - BEND[0]) * ease(2.0 - 2.0 * near);
                (0.6 * q.speed).min(20.0).powi(4) * (bend / BEND[0]).powi(4)
            })
            .collect();
        let xs: Vec<f64> = line.iter().map(|p| p.x).collect();
        let ys: Vec<f64> = line.iter().map(|p| p.y).collect();
        let (xs, ys) = (geom::smooth(&s, &xs, &w, &k), geom::smooth(&s, &ys, &w, &k));
        let aside = (0..n)
            .map(|i| (DVec2::new(xs[i], ys[i]) - line[i]).dot(samples[i].left))
            .collect();
        let mut out = Self { samples, s, aside };
        out.cut(chain);
        out
    }

    /// Leaves only the roads of the chain.
    fn cut(&mut self, chain: &Chain) {
        let edge = |i: usize| Some(self.samples[i].edge);
        let n = self.samples.len();
        let a = (0..n).find(|&i| edge(i) != chain.beyond[0]).unwrap_or(0);
        let b = (a..n).find(|&i| edge(i) == chain.beyond[1]).unwrap_or(n);
        self.samples = self.samples.drain(a..b).collect();
        self.aside = self.aside.drain(a..b).collect();
        let from = self.s[a];
        self.s = self.s[a..b].iter().map(|s| s - from).collect();
    }
}

fn glide(roads: &Roads, graph: &RoadGraph, chain: &Chain) -> Vec<Moved> {
    let Lines { samples, s, aside } = Lines::new(roads, graph, chain);
    let n = s.len();
    let total = s[n - 1];
    let mut by: Vec<DVec2> = (0..n)
        .map(|i| {
            let ends = [s[i], total - s[i]].into_iter().zip(chain.beyond);
            let (mut fade, mut most) = (1.0, MOST[0]);
            for (d, beyond) in ends {
                let t = ease(d / FADE);
                match beyond {
                    None => fade = f64::min(fade, t),
                    Some(_) => most = most.max(MOST[1] - (MOST[1] - MOST[0]) * ease(d / ROOM)),
                }
            }
            samples[i].left * aside[i].clamp(-most, most) * fade
        })
        .collect();
    // Both roads at a node move alike.
    for i in 1..n {
        if samples[i].edge != samples[i - 1].edge {
            let mean = (by[i] + by[i - 1]) / 2.0;
            (by[i - 1], by[i]) = (mean, mean);
        }
    }
    let mut out: Vec<Moved> = Vec::new();
    for (q, by) in samples.iter().zip(by) {
        match out.last_mut() {
            Some((e, pts, ends)) if *e == q.edge => {
                pts.push(q.p + by);
                ends[1] = by;
            }
            _ => out.push((q.edge, vec![q.p + by], [by, by])),
        }
    }
    out
}
