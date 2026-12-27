//! How traffic crosses an intersection.

use glam::DVec2;
use rtd_core::world::*;

use super::ribbon::{continuation, length, platform, street, travel, xy};

/// One street at an intersection, seen outward.
pub struct Side {
    pub start: DVec2,
    /// Way outward at the start.
    pub dir: DVec2,
    /// A point 12 m out.
    pub beyond: DVec2,
    /// Way outward past the corner.
    pub head: DVec2,
    pub len: f64,
    /// Half the width of the pavement at the start.
    pub half: f64,
}

/// How far out traffic crosses arm `i`, one half of a divided street, on the
/// way between side streets which do not face each other.  `sides` and `ends`
/// describe the same arms.
pub fn crossed(
    g: &RoadGraph,
    j: &Junction,
    sides: &[Side],
    ends: &[(NodeIx, EdgeIx)],
    i: usize,
) -> f64 {
    let me = &sides[i];
    if platform_near(g, ends[i]) {
        return 0.0;
    }
    let far = me.len.min(45.0);
    // Meters out and to the left.
    let from = |p: DVec2| {
        let r = p - me.start;
        (r.dot(me.dir), me.dir.perp_dot(r))
    };
    let left = |k: usize| from(sides[k].beyond).1;
    let others: Vec<usize> = (0..sides.len())
        .filter(|&k| k != i && sides[k].head.dot(me.head).abs() < 0.9)
        .collect();
    let mut out: f64 = 0.0;
    for &a in &others {
        let (node, edge) = ends[a];
        let r = &g.edges[edge.ix()];
        let arrives = |l: &Lane| travel(l.kind) && l.forward == (r.to == node);
        if !r.lanes.iter().any(arrives) {
            continue;
        }
        for (b, way) in ways_out(g, j, ends, a) {
            if !others.contains(&b) || left(a) * left(b) > 0.0 {
                continue;
            }
            // The way runs along the other half for a while, so drivers cut
            // across.  A wide median leaves room to turn twice.
            for e in way {
                let p = &g.edges[e.ix()].points;
                let (p, q) = (xy(p[0]), xy(p[p.len() - 1]));
                let ((s, x), (t, y)) = (from(p), from(q));
                let along = (t - s).abs() > 0.9 * p.distance(q) && x.abs().max(y.abs()) < 15.0;
                if along && s.min(t) > -10.0 && s.max(t) > 6.0 && s.max(t) < far {
                    out = out.max((s.max(t) + sides[b].half).min(far));
                }
            }
        }
    }
    out
}

/// Whether a raised platform, which nobody drives across, begins just past the
/// crosswalk of an arm.
fn platform_near(g: &RoadGraph, (mut node, mut edge): (NodeIx, EdgeIx)) -> bool {
    const NEAR: f64 = 20.0;
    let mut run = 0.0;
    while run < NEAR {
        let e = &g.edges[edge.ix()];
        if platform(e).is_some() {
            return true;
        }
        run += length(e).max(0.1);
        node = if e.from == node { e.to } else { e.from };
        match continuation(g, edge, node) {
            Some(next) => edge = next,
            None => return false,
        }
    }
    false
}

/// Arms which cars may leave by after they enter by arm `i`, and the edges
/// in between.
pub fn ways_out(
    g: &RoadGraph,
    j: &Junction,
    arms: &[(NodeIx, EdgeIx)],
    i: usize,
) -> Vec<(usize, Vec<EdgeIx>)> {
    let mut out = Vec::new();
    // Edges with the node at their end, and the step before.
    let mut seen = vec![(arms[i].1, arms[i].0, 0)];
    let mut next = 0;
    while let Some(&(from, node, _)) = seen.get(next) {
        let here = next;
        next += 1;
        for &e in &g.nodes[node.ix()].edges {
            let r = &g.edges[e.ix()];
            if e == from || !street(r.class) || g.forbids(from, node, e, false) {
                continue;
            }
            let forward = r.from == node;
            let open = r
                .lanes
                .iter()
                .any(|l| travel(l.kind) && l.forward == forward);
            if !open {
                continue;
            }
            let arm = arms.iter().position(|&a| a == (node, e));
            if let Some(k) = arm {
                let mut way = Vec::new();
                let mut at = here;
                while at > 0 {
                    way.push(seen[at].0);
                    at = seen[at].2;
                }
                out.push((k, way));
                continue;
            }
            // Between two nodes of the intersection, maybe past a crosswalk.
            let end = if forward { r.to } else { r.from };
            let inner = j.nodes.contains(&end) || continuation(g, e, end).is_some();
            let new = !seen.iter().any(|s| (s.0, s.1) == (e, end));
            if inner && new && seen.len() < 64 {
                seen.push((e, end, here));
            }
        }
    }
    out
}
