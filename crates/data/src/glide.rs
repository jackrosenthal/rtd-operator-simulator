//! Straightens the lanes of freeways.  The map's centerlines and the fit
//! between the curbs step sideways here and there, and at speed even half a
//! meter throws a bus aside.

use std::collections::HashMap;

use glam::DVec2;
use rayon::prelude::*;
use rtd_core::world::*;
use rtd_world::surface::ribbon::{Drift, onward};

use crate::geom;
use crate::roads::Roads;

const STEP: f64 = 5.0;
/// Farthest that a lane moves, in meters.
const MOST: f64 = 2.5;
/// Meters over which a move fades at the end of a freeway, and along ramps.
const FADE: f64 = 80.0;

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

/// Moves freeways so that their lanes bend gently, and returns how many.
/// `graph` holds the same roads.
pub fn straighten(roads: &mut Roads, graph: &RoadGraph) -> usize {
    let next: HashMap<u32, u32> = (0..graph.edges.len() as u32)
        .into_par_iter()
        .filter_map(|e| Some((e, onward(graph, EdgeIx(e), graph.edges[e as usize].to)?.0)))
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
    let roads_now = &*roads;
    let moved: Vec<Vec<Moved>> = firsts
        .par_iter()
        .map(|&first| {
            let chain: Vec<u32> =
                std::iter::successors(Some(first), |e| next.get(e).copied()).collect();
            glide(roads_now, graph, &chain)
        })
        .collect();
    let mut shifts: HashMap<u32, DVec2> = HashMap::new();
    let mut count = 0;
    let mut done = vec![false; roads.edges.len()];
    for (e, pts, [a, b]) in moved.into_iter().flatten() {
        let edge = &mut roads.edges[e as usize];
        edge.pts = pts;
        done[e as usize] = true;
        shifts.insert(edge.attr.from.0, a);
        shifts.insert(edge.attr.to.0, b);
        count += 1;
    }
    // Ramps and side roads follow.
    let zero = DVec2::ZERO;
    for (edge, _) in roads.edges.iter_mut().zip(done).filter(|(_, done)| !done) {
        let at = |n: NodeIx| shifts.get(&n.0).copied().unwrap_or(zero);
        let (a, b) = (at(edge.attr.from), at(edge.attr.to));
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

fn glide(roads: &Roads, graph: &RoadGraph, chain: &[u32]) -> Vec<Moved> {
    let mut samples: Vec<Sample> = Vec::new();
    let mut lane = 0.0;
    for &e in chain {
        let edge = &roads.edges[e as usize];
        let drift = Drift::new(graph, EdgeIx(e));
        let travel = |l: &Lane| matches!(l.kind, LaneKind::Drive | LaneKind::Express);
        let of = edge.attr.lanes.iter().position(travel).unwrap_or(0);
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
    let total = s[n - 1];
    let w: Vec<f64> = (0..n)
        .map(|i| (s[(i + 1).min(n - 1)] - s[i.saturating_sub(1)]) / 2.0)
        .collect();
    let k: Vec<f64> = samples
        .iter()
        .map(|q| (0.6 * q.speed).min(20.0).powi(4))
        .collect();
    let xs: Vec<f64> = line.iter().map(|p| p.x).collect();
    let ys: Vec<f64> = line.iter().map(|p| p.y).collect();
    let (xs, ys) = (geom::smooth(&s, &xs, &w, &k), geom::smooth(&s, &ys, &w, &k));
    let mut by: Vec<DVec2> = (0..n)
        .map(|i| {
            let q = &samples[i];
            let aside = (DVec2::new(xs[i], ys[i]) - line[i]).dot(q.left);
            let fade = ease(s[i].min(total - s[i]) / FADE);
            q.left * aside.clamp(-MOST, MOST) * fade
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
