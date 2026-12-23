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
const OFF_COST: f64 = 9.0;
const OFF_SWITCH: f64 = 12.0;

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
                let turn = 1.0 - t.dot(dir);
                v.push(Cand {
                    arc: Some(2 * id + back),
                    s: if back == 0 { along } else { e.len() - along },
                    cost: 0.5 * (d / self.params.sigma).powi(2) + 2.5 * turn + (mult - 1.0) * 0.6,
                });
            }
        }
        v.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        v.truncate(10);
        v.push(Cand {
            arc: None,
            s: 0.0,
            cost: OFF_COST,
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
        legs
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
