//! Map matching: finds the edges a GTFS shape follows, with a Viterbi search
//! over directed edges.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use glam::DVec2;

use crate::geom::{self, SegIndex};

/// A directed graph edge: twice the edge index, plus one against its points.
pub type Arc = u32;

pub struct MatchEdge {
    pub from: u32,
    pub to: u32,
    pub pts: Vec<DVec2>,
    pub cum: Vec<f64>,
    /// Cost multiplier per meter along and against the points; infinite when
    /// closed to the mode.
    pub cost: [f64; 2],
    /// On a bridge or in a tunnel, with no way off except along the edge.
    pub aloft: bool,
    /// Meters a shape may stray from the edge at no cost.
    pub slack: f64,
    /// Meters from the middle to the curb.
    pub half: f64,
}

impl MatchEdge {
    fn len(&self) -> f64 {
        self.cum[self.cum.len() - 1]
    }
}

pub struct Matcher {
    pub edges: Vec<MatchEdge>,
    out: Vec<Vec<Arc>>,
    index: SegIndex,
    pub params: Params,
}

#[derive(Clone, Copy)]
pub struct Params {
    pub radius: f64,
    pub sigma: f64,
    /// Cost per sample of leaving the graph.
    pub off_cost: f64,
    /// Edges considered for each sample.
    pub keep: usize,
    /// Shift of the shape to the right before matching, which breaks ties
    /// between parallel tracks in favor of right-hand running.
    pub shift: f64,
    /// Cosine of the sharpest turn between consecutive edges.
    pub min_turn_cos: f64,
}

/// Part of the shape on one edge.
#[derive(Clone, Copy, Debug)]
pub struct Leg {
    /// `None` where the shape leaves the graph.
    pub arc: Option<Arc>,
    /// Meters along the direction of travel on the edge, or along the shape
    /// for a leg off the graph.
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Copy)]
struct Cand {
    arc: Option<Arc>,
    /// Along the direction of travel.
    s: f64,
    cost: f64,
}

struct Item(f64, Arc);
impl PartialEq for Item {
    fn eq(&self, o: &Self) -> bool {
        self.0 == o.0
    }
}
impl Eq for Item {}
impl PartialOrd for Item {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Item {
    fn cmp(&self, o: &Self) -> Ordering {
        o.0.total_cmp(&self.0)
    }
}

const STEP: f64 = 15.0;
const OFF_SWITCH: f64 = 12.0;
const OFF_SWITCH_ALOFT: f64 = 80.0;

impl Matcher {
    pub fn new(edges: Vec<MatchEdge>, nodes: usize, params: Params) -> Self {
        let mut out = vec![vec![]; nodes];
        for (i, e) in edges.iter().enumerate() {
            if e.cost[0].is_finite() {
                out[e.from as usize].push(2 * i as u32);
            }
            if e.cost[1].is_finite() {
                out[e.to as usize].push(2 * i as u32 + 1);
            }
        }
        let index = geom::index(
            edges
                .iter()
                .enumerate()
                .filter(|(_, e)| e.cost.iter().any(|c| c.is_finite()))
                .map(|(i, e)| (i as u32, &e.pts[..])),
        );
        Self {
            edges,
            out,
            index,
            params,
        }
    }

    fn edge(&self, a: Arc) -> &MatchEdge {
        &self.edges[a as usize / 2]
    }

    fn head(&self, a: Arc) -> u32 {
        let e = self.edge(a);
        if a & 1 == 0 { e.to } else { e.from }
    }

    fn dir_end(&self, a: Arc) -> DVec2 {
        let p = &self.edge(a).pts;
        let n = p.len();
        if a & 1 == 0 {
            (p[n - 1] - p[n - 2]).normalize_or_zero()
        } else {
            (p[0] - p[1]).normalize_or_zero()
        }
    }

    fn dir_start(&self, a: Arc) -> DVec2 {
        -self.dir_end(a ^ 1)
    }

    fn candidates(&self, p: DVec2, dir: DVec2) -> Vec<Cand> {
        let q = p - geom::left(dir) * self.params.shift;
        let mut best: HashMap<u32, (f64, f64, DVec2)> = HashMap::new();
        for s in self.index.locate(geom::around(q, self.params.radius)) {
            let (d, t) = geom::seg_dist(q, s.a, s.b);
            if d > self.params.radius {
                continue;
            }
            let b = best.entry(s.id).or_insert((f64::MAX, 0.0, DVec2::X));
            if d < b.0 {
                let along = self.edges[s.id as usize].cum[s.i as usize] + s.a.distance(s.b) * t;
                *b = (d, along, (s.b - s.a).normalize_or_zero());
            }
        }
        let mut v = Vec::new();
        for (id, (d, along, tan)) in best {
            let e = &self.edges[id as usize];
            for back in [0u32, 1] {
                let mult = e.cost[back as usize];
                if !mult.is_finite() {
                    continue;
                }
                let t = if back == 0 { tan } else { -tan };
                // Linear far away, since shapes hold gross errors.
                let x = (d - e.slack).max(0.0) / self.params.sigma;
                let near = if x < 2.0 { 0.5 * x * x } else { 2.0 * x - 2.0 };
                let turn = 1.0 - t.dot(dir);
                v.push(Cand {
                    arc: Some(2 * id + back),
                    s: if back == 0 { along } else { e.len() - along },
                    cost: near + 2.5 * turn + (mult - 1.0) * 0.6,
                });
            }
        }
        v.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        v.truncate(self.params.keep);
        v.push(Cand {
            arc: None,
            s: 0.0,
            cost: self.params.off_cost,
        });
        v
    }

    /// Distances from the end of `a` to the start of nearby arcs, with the
    /// arcs in between.
    fn reach(&self, a: Arc, limit: f64) -> HashMap<Arc, (f64, Arc)> {
        let mut best: HashMap<Arc, (f64, Arc)> = HashMap::new();
        let mut heap = BinaryHeap::new();
        let expand = |from: Arc,
                      d: f64,
                      best: &mut HashMap<Arc, (f64, Arc)>,
                      heap: &mut BinaryHeap<Item>| {
            let dir = self.dir_end(from);
            for &b in &self.out[self.head(from) as usize] {
                let c = dir.dot(self.dir_start(b));
                if b == from ^ 1 || c < self.params.min_turn_cos {
                    continue;
                }
                let d = d + if c < -0.5 { 30.0 } else { 0.0 };
                if d < limit && best.get(&b).is_none_or(|v| d < v.0) {
                    best.insert(b, (d, from));
                    heap.push(Item(d, b));
                }
            }
        };
        expand(a, 0.0, &mut best, &mut heap);
        while let Some(Item(d, b)) = heap.pop() {
            if best[&b].0 < d || b == a {
                continue;
            }
            let e = self.edge(b);
            expand(b, d + e.len(), &mut best, &mut heap);
        }
        best
    }

    /// Cheapest way over the graph through `stops`, as a shape to match.
    pub fn route(&self, stops: &[DVec2]) -> Option<Vec<DVec2>> {
        let mut out: Vec<DVec2> = Vec::new();
        for w in stops.windows(2) {
            let near = |p: DVec2| -> Vec<(Arc, f64)> {
                let hits = self.index.locate(geom::around(p, 40.0));
                let mut v: Vec<(Arc, f64)> = Vec::new();
                for s in hits {
                    let e = &self.edges[s.id as usize];
                    let (d, t) = geom::seg_dist(p, s.a, s.b);
                    let along = e.cum[s.i as usize] + s.a.distance(s.b) * t;
                    if d < 12.0 {
                        v.push((2 * s.id, along));
                        v.push((2 * s.id + 1, e.len() - along));
                    }
                }
                v.retain(|(a, _)| self.edge(*a).cost[*a as usize & 1] < 8.0);
                v
            };
            let (from, to) = (near(w[0]), near(w[1]));
            let price = |a: Arc| self.edge(a).cost[a as usize & 1];
            let mut best: HashMap<Arc, (f64, Option<Arc>)> = HashMap::new();
            let mut heap = BinaryHeap::new();
            for &(a, s) in &from {
                let d = (self.edge(a).len() - s) * price(a);
                if best.get(&a).is_none_or(|b| d < b.0) {
                    best.insert(a, (d, None));
                    heap.push(Item(d, a));
                }
            }
            let goal = loop {
                let Item(d, a) = heap.pop()?;
                if best[&a].0 < d {
                    continue;
                }
                let leaves = |at: f64| from.iter().any(|f| f.0 == a && f.1 <= at);
                let arrives = |t: &(Arc, f64)| t.0 == a && (best[&a].1.is_some() || leaves(t.1));
                if to.iter().any(arrives) {
                    break a;
                }
                let dir = self.dir_end(a);
                for &b in &self.out[self.head(a) as usize] {
                    let turn = dir.dot(self.dir_start(b)) < self.params.min_turn_cos;
                    if b == a ^ 1 || turn || price(b) >= 8.0 {
                        continue;
                    }
                    let d = d + self.edge(b).len() * price(b);
                    if best.get(&b).is_none_or(|x| d < x.0) {
                        best.insert(b, (d, Some(a)));
                        heap.push(Item(d, b));
                    }
                }
            };
            let mut arcs = vec![goal];
            while let Some(a) = best[&arcs[arcs.len() - 1]].1 {
                arcs.push(a);
            }
            arcs.reverse();
            let mut line: Vec<DVec2> = Vec::new();
            for a in arcs {
                let mut p = self.edge(a).pts.clone();
                if a & 1 == 1 {
                    p.reverse();
                }
                line.extend(p);
            }
            line.dedup();
            // Trim to the parts nearest the two stops.
            let cum = geom::cumulative(&line);
            let nearest = |p: DVec2| {
                line.windows(2)
                    .enumerate()
                    .map(|(i, s)| {
                        let (d, t) = geom::seg_dist(p, s[0], s[1]);
                        (d, cum[i] + (cum[i + 1] - cum[i]) * t)
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .map_or(0.0, |x| x.1)
            };
            let (a, b) = (nearest(w[0]), nearest(w[1]));
            out.push(geom::point_at(&line, &cum, a).0);
            out.extend(
                line.iter()
                    .zip(&cum)
                    .filter(|(_, c)| **c > a && **c < b)
                    .map(|(p, _)| *p),
            );
            out.push(geom::point_at(&line, &cum, b).0);
        }
        out.dedup();
        Some(out)
    }

    /// Shortest legal way from the end of one of the `from` arcs to the start
    /// of one of the `to` arcs, each given with the meters by which leaving or
    /// arriving there shortens the trip, and a tag.  Returns the points in
    /// between, with the tags of the two arcs.
    pub fn link(
        &self,
        from: &[(Arc, f64, usize)],
        to: &[(Arc, f64, usize)],
        limit: f64,
    ) -> Option<(usize, Vec<DVec2>, usize)> {
        let (start, arcs, end) = self.way(from, to, limit)?;
        let mut line: Vec<DVec2> = Vec::new();
        for a in arcs {
            let mut p = self.edge(a).pts.clone();
            if a & 1 == 1 {
                p.reverse();
            }
            line.extend(p);
        }
        line.dedup();
        Some((start, line, end))
    }

    /// Shortest legal way between two places beside roads.  With a direction, the
    /// way runs in about that direction there; without one, a place at the right
    /// of the road comes first.  Roads at most about `more` meters farther away than
    /// the nearest one count.  The way is at most `limit` meters long.
    pub fn between(
        &self,
        a: (DVec2, Option<DVec2>),
        b: (DVec2, Option<DVec2>),
        more: f64,
        limit: f64,
    ) -> Option<Vec<DVec2>> {
        let (from, to) = (self.beside(a, more), self.beside(b, more));
        let right = |v: &[(Arc, f64, bool)]| -> Vec<(Arc, f64)> {
            let right = v.iter().any(|x| x.2);
            let v = v.iter().filter(|x| x.2 || !right);
            v.map(|x| (x.0, x.1)).collect()
        };
        let all =
            |v: &[(Arc, f64, bool)]| -> Vec<(Arc, f64)> { v.iter().map(|x| (x.0, x.1)).collect() };
        let short = |way: &Vec<DVec2>| geom::length(way) < limit;
        self.across(&right(&from), &right(&to), limit)
            .filter(short)
            .or_else(|| self.across(&all(&from), &all(&to), limit).filter(short))
    }

    fn across(&self, from: &[(Arc, f64)], to: &[(Arc, f64)], limit: f64) -> Option<Vec<DVec2>> {
        let part = |a: Arc, start: f64, end: f64| {
            let leg = Leg {
                arc: Some(a),
                start,
                end,
            };
            self.leg_points(&leg).into_iter().map(|(_, p)| p)
        };
        let direct = from.iter().find_map(|&(a, s)| {
            let t = to.iter().find(|t| t.0 == a && t.1 > s + 1.0)?;
            Some(part(a, s, t.1).collect())
        });
        if direct.is_some() {
            return direct;
        }
        let out: Vec<(Arc, f64, usize)> = (from.iter().enumerate())
            .map(|(i, &(a, s))| (a, s - self.edge(a).len(), i))
            .collect();
        let into: Vec<(Arc, f64, usize)> = (to.iter().enumerate())
            .map(|(i, &(a, s))| (a, s, i))
            .collect();
        let (i, arcs, k) = self.way(&out, &into, limit)?;
        let (a, s) = from[i];
        let mut line: Vec<DVec2> = part(a, s, self.edge(a).len()).collect();
        for b in arcs {
            line.extend(part(b, 0.0, self.edge(b).len()));
        }
        line.extend(part(to[k].0, 0.0, to[k].1));
        line.dedup();
        Some(line)
    }

    /// Open arcs of the nearest road, and of others at most about `more` meters
    /// farther away, with the meters along, and whether the place is at the right.
    /// Parking aisles and alleys count only where there is no other road.
    fn beside(&self, (p, dir): (DVec2, Option<DVec2>), more: f64) -> Vec<(Arc, f64, bool)> {
        const REACH: f64 = 25.0;
        /// Buses rather stop on a street than on the parking aisle behind.
        const PER_PRICE: f64 = 8.0;
        let mut near: HashMap<u32, (f64, f64, DVec2, DVec2)> = HashMap::new();
        for s in self.index.locate(geom::around(p, REACH)) {
            let (d, t) = geom::seg_dist(p, s.a, s.b);
            let e = &self.edges[s.id as usize];
            let open = [0u32, 1].iter().any(|&k| {
                let along = (s.b - s.a) * if k == 0 { 1.0 } else { -1.0 };
                e.cost[k as usize] < 8.0
                    && dir.is_none_or(|d| along.normalize_or_zero().dot(d) > 0.5)
            });
            let away = (d - e.half).max(0.0) + PER_PRICE * e.cost[0].min(e.cost[1]);
            if open && d < REACH && near.get(&s.id).is_none_or(|n| away < n.0) {
                let along = e.cum[s.i as usize] + s.a.distance(s.b) * t;
                let tan = (s.b - s.a).normalize_or_zero();
                near.insert(s.id, (away, along, tan, s.a.lerp(s.b, t)));
            }
        }
        let street = |id: &u32| {
            let cost = self.edges[*id as usize].cost;
            cost[0].min(cost[1]) < 2.0
        };
        if near.keys().any(street) {
            near.retain(|id, _| street(id));
        }
        let least = near.values().map(|n| n.0).fold(f64::INFINITY, f64::min);
        let mut out = Vec::new();
        for (id, (away, along, tan, q)) in near {
            if away > least + more {
                continue;
            }
            let e = &self.edges[id as usize];
            for back in [0u32, 1] {
                let tan = if back == 0 { tan } else { -tan };
                if e.cost[back as usize] >= 8.0 || dir.is_some_and(|d| tan.dot(d) <= 0.5) {
                    continue;
                }
                let s = if back == 0 { along } else { e.len() - along };
                out.push((2 * id + back, s, tan.perp_dot(p - q) < 1.0));
            }
        }
        out.sort_by_key(|x| x.0);
        out
    }

    /// The arcs in between for `link`.
    fn way(
        &self,
        from: &[(Arc, f64, usize)],
        to: &[(Arc, f64, usize)],
        limit: f64,
    ) -> Option<(usize, Vec<Arc>, usize)> {
        let most = from.iter().map(|f| f.1).fold(0.0, f64::max);
        let mut best: HashMap<Arc, (f64, Option<Arc>)> = HashMap::new();
        let mut heap = BinaryHeap::new();
        for &(a, back, _) in from {
            best.insert(a, (most - back, None));
            heap.push(Item(most - back, a));
        }
        let mut goal: Option<(f64, Arc, usize)> = None;
        while let Some(Item(d, a)) = heap.pop() {
            if goal.is_some_and(|g| g.0 <= d) || d > most + limit {
                break;
            }
            if best[&a].0 < d {
                continue;
            }
            let dir = self.dir_end(a);
            for &b in &self.out[self.head(a) as usize] {
                let price = self.edge(b).cost[b as usize & 1];
                let turn = dir.dot(self.dir_start(b)) < self.params.min_turn_cos;
                if b == a ^ 1 || turn || price >= 8.0 {
                    continue;
                }
                if let Some(t) = to.iter().find(|t| t.0 == b) {
                    // Arriving farther along skips part of the shape.
                    let total = d + 0.5 * t.1;
                    if goal.is_none_or(|g| total < g.0) {
                        goal = Some((total, a, t.2));
                    }
                    continue;
                }
                let d = d + self.edge(b).len() * price;
                if best.get(&b).is_none_or(|x| d < x.0) {
                    best.insert(b, (d, Some(a)));
                    heap.push(Item(d, b));
                }
            }
        }
        let (_, last, end) = goal?;
        let mut arcs = vec![last];
        while let Some(a) = best[&arcs[arcs.len() - 1]].1 {
            arcs.push(a);
        }
        let first = arcs.pop()?;
        let start = from.iter().find(|f| f.0 == first)?.2;
        arcs.reverse();
        Some((start, arcs, end))
    }

    pub fn matches(&self, shape: &[DVec2]) -> Vec<Leg> {
        let cum = geom::cumulative(shape);
        let total = cum[cum.len() - 1];
        let n = (total / STEP).ceil().max(1.0) as usize;
        let samples: Vec<(f64, DVec2, DVec2)> = (0..=n)
            .map(|i| {
                let s = total * i as f64 / n as f64;
                let (p, _) = geom::point_at(shape, &cum, s);
                // Heading over a few meters, to ride out digitizing jitter.
                let a = geom::point_at(shape, &cum, (s - 6.0).max(0.0)).0;
                let b = geom::point_at(shape, &cum, (s + 6.0).min(total)).0;
                (s, p, (b - a).normalize_or(DVec2::X))
            })
            .collect();
        let cands: Vec<Vec<Cand>> = samples
            .iter()
            .map(|&(_, p, d)| self.candidates(p, d))
            .collect();
        let mut cost: Vec<f64> = cands[0].iter().map(|c| c.cost).collect();
        let mut back: Vec<Vec<usize>> = vec![vec![]];
        let mut cache: HashMap<Arc, HashMap<Arc, (f64, Arc)>> = HashMap::new();
        for i in 1..samples.len() {
            let step = samples[i].0 - samples[i - 1].0;
            let limit = step * 2.0 + 70.0;
            let mut now = vec![f64::MAX; cands[i].len()];
            let mut from = vec![0; cands[i].len()];
            for (k, a) in cands[i - 1].iter().enumerate() {
                if cost[k] == f64::MAX {
                    continue;
                }
                for (j, b) in cands[i].iter().enumerate() {
                    let move_cost = match (a.arc, b.arc) {
                        (None, None) => 0.0,
                        (None, Some(x)) | (Some(x), None) if self.edge(x).aloft => OFF_SWITCH_ALOFT,
                        (None, _) | (_, None) => OFF_SWITCH,
                        (Some(x), Some(y)) => {
                            let d = if x == y && b.s >= a.s - 8.0 {
                                (b.s - a.s).max(0.0)
                            } else {
                                let left = self.edge(x).len() - a.s;
                                if left > limit {
                                    continue;
                                }
                                let r = cache.entry(x).or_insert_with(|| self.reach(x, 130.0));
                                match r.get(&y) {
                                    Some(&(d, _)) => left + d + b.s,
                                    None => continue,
                                }
                            };
                            let hop = if x == y { 0.0 } else { 0.15 };
                            (d - step).abs() / 6.0 + hop
                        }
                    };
                    let c = cost[k] + move_cost + b.cost;
                    if c < now[j] {
                        (now[j], from[j]) = (c, k);
                    }
                }
            }
            cost = now;
            back.push(from);
        }
        let mut k = (0..cost.len())
            .min_by(|&a, &b| cost[a].total_cmp(&cost[b]))
            .unwrap();
        let mut path = vec![k];
        for b in back[1..].iter().rev() {
            k = b[k];
            path.push(k);
        }
        path.reverse();

        let mut legs: Vec<Leg> = Vec::new();
        for (i, &k) in path.iter().enumerate() {
            let c = cands[i][k];
            let at = samples[i].0;
            match (c.arc, legs.last_mut()) {
                (None, Some(l)) if l.arc.is_none() => l.end = at,
                (None, _) => {
                    let start = if i == 0 { at } else { samples[i - 1].0 };
                    legs.push(Leg {
                        arc: None,
                        start,
                        end: at,
                    });
                }
                (Some(y), Some(l))
                    if l.arc == Some(y) && c.s >= cands[i - 1][path[i - 1]].s - 8.0 =>
                {
                    l.end = l.end.max(c.s);
                }
                (Some(y), Some(l)) if l.arc.is_some() => {
                    let x = l.arc.unwrap();
                    l.end = self.edge(x).len();
                    let r = &cache[&x];
                    let mut mid = Vec::new();
                    let mut b = r[&y].1;
                    while b != x && mid.len() < 100 {
                        mid.push(b);
                        b = r[&b].1;
                    }
                    for b in mid.into_iter().rev() {
                        legs.push(Leg {
                            arc: Some(b),
                            start: 0.0,
                            end: self.edge(b).len(),
                        });
                    }
                    legs.push(Leg {
                        arc: Some(y),
                        start: 0.0,
                        end: c.s,
                    });
                }
                (Some(y), _) => legs.push(Leg {
                    arc: Some(y),
                    start: c.s,
                    end: c.s,
                }),
            }
        }
        legs.retain(|l| l.end > l.start + 0.01);
        self.cut_loops(&mut legs);
        self.keep_right(&mut legs);
        legs
    }

    /// Leads short runs against traffic, where a shape cuts through the middle
    /// of an intersection, over the legal way.
    fn keep_right(&self, legs: &mut Vec<Leg>) {
        /// Meters of a run against traffic, and of the legs to swap on each side.
        const RUN: f64 = 45.0;
        const AROUND: f64 = 60.0;
        const WAY: f64 = 90.0;
        let against = |l: &Leg| {
            l.arc
                .is_some_and(|a| self.edge(a).cost[a as usize & 1] >= 8.0)
        };
        let mut i = 0;
        while i < legs.len() {
            if !against(&legs[i]) {
                i += 1;
                continue;
            }
            let j = (i..legs.len())
                .find(|&k| !against(&legs[k]))
                .unwrap_or(legs.len());
            let run: f64 = legs[i..j].iter().map(|l| l.end - l.start).sum();
            let ends = |order: &mut dyn Iterator<Item = usize>| {
                let mut skipped = 0.0;
                let mut v = Vec::new();
                for k in order {
                    let Some(a) = legs[k].arc.filter(|_| !against(&legs[k])) else {
                        break;
                    };
                    v.push((a, skipped, k));
                    skipped += legs[k].end - legs[k].start;
                    if skipped > AROUND {
                        break;
                    }
                }
                v
            };
            let from = ends(&mut (0..i).rev());
            let to = ends(&mut (j..legs.len()));
            let way = (run < RUN).then(|| self.way(&from, &to, WAY)).flatten();
            let Some((a, arcs, b)) = way else {
                i = j;
                continue;
            };
            legs[a].end = self.edge(from[i - 1 - a].0).len();
            legs[b].start = 0.0;
            let mid: Vec<Leg> = arcs
                .into_iter()
                .map(|a| Leg {
                    arc: Some(a),
                    start: 0.0,
                    end: self.edge(a).len(),
                })
                .collect();
            i = a + mid.len() + 1;
            legs.splice(a + 1..b, mid);
        }
    }

    /// Drops loops within one intersection, where a shape cuts or overshoots the
    /// corner between two divided roads.
    fn cut_loops(&self, legs: &mut Vec<Leg>) {
        /// Meters.  No bus turns around in less.
        const LOOP: f64 = 75.0;
        let mut i = 0;
        while i + 1 < legs.len() {
            let mut len = 0.0;
            let again = legs[i].arc.and_then(|a| {
                let node = self.head(a);
                (i + 1..legs.len())
                    .take_while(|&k| {
                        let before = len;
                        len += legs[k].end - legs[k].start;
                        legs[k].arc.is_some() && before < LOOP
                    })
                    .skip(1)
                    .filter(|&k| {
                        let b = legs[k].arc.expect("on the graph");
                        self.head(b ^ 1) == node && self.dir_end(a).dot(self.dir_start(b)) > -0.3
                    })
                    .last()
            });
            if let Some(k) = again {
                legs.drain(i + 1..k);
            }
            i += 1;
        }
    }

    /// Centerline of a leg on the graph, in travel order.
    pub fn leg_points(&self, l: &Leg) -> Vec<(f64, DVec2)> {
        let a = l.arc.expect("leg on the graph");
        let e = self.edge(a);
        let total = e.len();
        let (lo, hi) = if a & 1 == 0 {
            (l.start, l.end)
        } else {
            (total - l.end, total - l.start)
        };
        let mut v = vec![(lo, geom::point_at(&e.pts, &e.cum, lo).0)];
        for (p, &c) in e.pts.iter().zip(&e.cum) {
            if c > lo + 0.01 && c < hi - 0.01 {
                v.push((c, *p));
            }
        }
        v.push((hi, geom::point_at(&e.pts, &e.cum, hi).0));
        if a & 1 == 1 {
            v.reverse();
        }
        v
    }
}
