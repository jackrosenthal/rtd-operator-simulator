//! Turn lanes and ramps of asphalt which leave a concrete street.  Until such
//! a link is clear of the street, its lane is part of the street's slabs.

use glam::DVec2;
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::{EdgeIx, NodeIx, RoadEdge, Surface};
use rustc_hash::{FxHashMap, FxHashSet};

use super::SurfaceBuilder;
use super::ribbon::{Drift, Ribbon, continuation, length, street, xy};

/// Meters of an edge which are concrete, from the start and from the end.
pub type Poured = FxHashMap<u32, [f64; 2]>;

/// Meters between the street and a link which is clear.
const GAP: f64 = 0.5;
/// Farthest that slabs follow a link.
const REACH: f64 = 250.0;
/// Crews pour a turn lane whole when no more than this would be asphalt.
const REST: f64 = 45.0;
/// Meters above or below the street at which a link is on another level.
const LEVEL: f64 = 2.5;
/// Cosine of the widest angle at which a link leaves a street, rather than
/// ends there.
const ALONG: f64 = 0.7;
const STEP: f64 = 2.0;

/// Point on an edge `s` meters from `node`, with the height and direction.
fn at(e: &RoadEdge, node: NodeIx, s: f64) -> (DVec2, f64, DVec2) {
    let n = e.points.len();
    let point = |i: usize| e.points[if e.from == node { i } else { n - 1 - i }];
    let mut left = s;
    for i in 1..n {
        let (a, b) = (point(i - 1), point(i));
        let d = xy(b) - xy(a);
        let len = d.length();
        if (left <= len || i + 1 == n) && len > 0.0 {
            let t = (left / len).clamp(0.0, 1.0);
            let z = a[2] as f64 + (b[2] - a[2]) as f64 * t;
            return (xy(a) + d * t, z, d / len);
        }
        left -= len;
    }
    (xy(point(0)), point(0)[2] as f64, DVec2::ZERO)
}

/// A concrete street near a link.
struct Slabs<'a> {
    e: &'a RoadEdge,
    drift: Drift,
}

impl Slabs<'_> {
    /// Whether a lane `half` meters wide on each side of `p` touches the
    /// street.
    fn touch(&self, p: DVec2, z: f64, half: f64) -> bool {
        let mut start = 0.0;
        self.e.points.windows(2).any(|w| {
            let (a, d) = (xy(w[0]), xy(w[1]) - xy(w[0]));
            let t = ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let s = start + d.length() * t;
            start += d.length();
            let height = w[0][2] as f64 + (w[1][2] - w[0][2]) as f64 * t;
            let gap = p.distance(a + d * t) - half - self.drift.half(self.e, s);
            gap < GAP && (height - z).abs() < LEVEL
        })
    }
}

/// Finds the parts of asphalt links which lie in a concrete street.
fn poured(b: &SurfaceBuilder) -> Poured {
    let g = &*b.roads;
    let link = |e: EdgeIx| {
        let e = &g.edges[e.ix()];
        e.link && street(e.class) && e.surface == Surface::Asphalt && e.from != e.to
    };
    let slabs = |e: EdgeIx| {
        let e = &g.edges[e.ix()];
        street(e.class) && e.surface == Surface::Concrete
    };
    let mut whole: FxHashSet<EdgeIx> = FxHashSet::default();
    let mut out = Poured::default();
    // Links to follow from a node.
    let mut open: Vec<(EdgeIx, NodeIx)> = Vec::new();
    let leaves = |e: EdgeIx, node: NodeIx, from: &dyn Fn(EdgeIx) -> bool| {
        let dir = at(&g.edges[e.ix()], node, 0.0).2;
        g.nodes[node.ix()]
            .edges
            .iter()
            .any(|&o| o != e && from(o) && at(&g.edges[o.ix()], node, 0.0).2.dot(dir).abs() > ALONG)
    };
    for i in 0..g.edges.len() as u32 {
        let e = EdgeIx(i);
        if link(e) {
            let mut ends = vec![g.edges[e.ix()].from, g.edges[e.ix()].to];
            // Where a link alone changes, the map tells the place of the joint.
            ends.retain(|&n| continuation(g, e, n).is_none());
            open.extend(
                ends.into_iter()
                    .filter(|&n| leaves(e, n, &slabs))
                    .map(|n| (e, n)),
            );
        }
    }
    let mut seen: FxHashSet<(EdgeIx, NodeIx)> = open.iter().copied().collect();
    while let Some((first, node)) = open.pop() {
        let (chain, end) = follow(b, first, node, &link);
        let total: f64 = chain.iter().map(|&(e, _)| length(&g.edges[e.ix()])).sum();
        let clear = clears(b, &chain, &slabs);
        let all = clear.is_none_or(|c| total - c < REST);
        let mut left = clear.filter(|_| !all).unwrap_or(f64::MAX);
        for &(e, from) in &chain {
            let r = &g.edges[e.ix()];
            let len = length(r);
            let run = left.min(len);
            if run <= 0.0 {
                break;
            }
            let ends = out.entry(e.0).or_default();
            let end = &mut ends[usize::from(r.from != from)];
            *end = end.max(run);
            left -= len;
        }
        if clear.is_none() {
            // The street still lies beside the link where the link forks.
            whole.extend(chain.iter().map(|c| c.0));
            for &o in &g.nodes[end.ix()].edges {
                let new = link(o) && !whole.contains(&o) && !seen.contains(&(o, end));
                if new && leaves(o, end, &|x| whole.contains(&x)) {
                    seen.insert((o, end));
                    open.push((o, end));
                }
            }
        }
    }
    out
}

/// Edges on from `node` along the link `first`, each with the node where the
/// edge begins, and the last node.
fn follow(
    b: &SurfaceBuilder,
    first: EdgeIx,
    node: NodeIx,
    link: &dyn Fn(EdgeIx) -> bool,
) -> (Vec<(EdgeIx, NodeIx)>, NodeIx) {
    let g = &*b.roads;
    let (mut chain, mut e, mut at, mut len) = (Vec::new(), first, node, 0.0);
    loop {
        chain.push((e, at));
        let r = &g.edges[e.ix()];
        at = if r.from == at { r.to } else { r.from };
        len += length(r);
        match continuation(g, e, at) {
            Some(n) if link(n) && len < REACH && chain.iter().all(|c| c.0 != n) => e = n,
            _ => return (chain, at),
        }
    }
}

/// Meters along the chain at which the link is clear of every concrete street.
fn clears(
    b: &SurfaceBuilder,
    chain: &[(EdgeIx, NodeIx)],
    slabs: &dyn Fn(EdgeIx) -> bool,
) -> Option<f64> {
    let g = &*b.roads;
    let mut start = 0.0;
    let mut near: FxHashMap<u32, Option<Slabs>> = FxHashMap::default();
    for &(ix, node) in chain {
        let e = &g.edges[ix.ix()];
        let (len, drift) = (length(e), b.drift(ix));
        let points = || e.points.iter().map(|&p| xy(p));
        let lo = points().fold(DVec2::INFINITY, DVec2::min) - TILE_SIZE / 8.0;
        let hi = points().fold(DVec2::NEG_INFINITY, DVec2::max) + TILE_SIZE / 8.0;
        let around: Vec<u32> = b.road_index.within(lo, hi);
        for &o in &around {
            near.entry(o).or_insert_with(|| {
                slabs(EdgeIx(o)).then(|| Slabs {
                    e: &g.edges[o as usize],
                    drift: b.drift(EdgeIx(o)),
                })
            });
        }
        let streets: Vec<&Slabs> = around.iter().filter_map(|o| near[o].as_ref()).collect();
        for k in 0..=(len / STEP) as usize {
            let s = k as f64 * STEP;
            let (p, z, _) = at(e, node, s);
            let along = if e.from == node { s } else { len - s };
            let half = drift.half(e, along);
            if !streets.iter().any(|o| o.touch(p, z, half)) {
                return Some(start + s);
            }
        }
        start += len;
    }
    None
}

impl SurfaceBuilder {
    fn poured(&self, edge: EdgeIx) -> [f64; 2] {
        let all = self.poured.get_or_init(|| poured(self));
        all.get(&edge.0).copied().unwrap_or_default()
    }

    /// Stretches of `r` with the pavement `s`, in meters along the edge.
    pub(super) fn paved_as(&self, r: &Ribbon, s: Surface) -> Vec<(f64, f64)> {
        let len = r.len();
        let [from, to] = self.poured(EdgeIx(r.edge));
        let own = self.roads.edges[r.edge as usize].surface == s;
        if from + to <= 0.0 {
            return if own { vec![(0.0, len)] } else { vec![] };
        }
        let all = if from + to >= len - 0.5 {
            [(0.0, len, true), (0.0, 0.0, true), (0.0, 0.0, false)]
        } else {
            let to = len - to;
            [(0.0, from, true), (to, len, true), (from, to, false)]
        };
        all.into_iter()
            .filter(|p| p.1 > p.0 && if p.2 { s == Surface::Concrete } else { own })
            .map(|p| (p.0, p.1))
            .collect()
    }

    /// Pavement of the edge where the edge meets the node at its start or end.
    pub(super) fn pavement_at(&self, edge: EdgeIx, start: bool) -> Surface {
        let e = &self.roads.edges[edge.ix()];
        let [from, to] = self.poured(edge);
        let run = if start { from } else { to };
        if run > 0.0 || from + to >= length(e) - 0.5 && from + to > 0.0 {
            Surface::Concrete
        } else {
            e.surface
        }
    }
}
