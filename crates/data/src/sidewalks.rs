//! Sidewalks which cross a bridge beside the lanes.  OpenStreetMap draws each
//! as a bridge of its own, but one deck carries both.

use std::collections::HashSet;

use glam::DVec2;
use rtd_core::world::NodeIx;
use rtd_world::surface::{CROWN, CURB};

use crate::geom;
use crate::roads::{Roads, RoadsExt};

/// Meters from the pavement to the middle of the sidewalk.
const ASIDE: f64 = 5.0;
/// Meters over which stairs and paths meet a sidewalk which moved.
const RAMP: f64 = 12.0;
/// Meters past a bridge over which the walk stays beside the lanes, where the
/// terrain already falls to what the bridge crosses.
const PAST: f64 = 40.0;

/// Puts them a curb above the lanes, and returns how many moved.
pub fn level(roads: &mut Roads) -> usize {
    let decks = geom::index(
        roads
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.attr.class.drivable())
            .map(|(i, e)| (i as u32, &e.pts[..])),
    );
    let beside = |p: DVec2, dir: DVec2, z: f64, bridge: bool| {
        decks
            .locate(geom::around(p, ASIDE + 16.0))
            .filter_map(|s| {
                let e = &roads.edges[s.id as usize];
                let (d, t) = geom::seg_dist(p, s.a, s.b);
                let i = s.i as usize;
                let top = e.z[i] + (e.z[i + 1] - e.z[i]) * t;
                let half = f64::from(e.attr.width()) / 2.0;
                let (gap, curb) = (d - half, top - CROWN * half + CURB);
                let along = (s.b - s.a).normalize_or_zero().dot(dir).abs() > 0.94;
                // The sidewalk's bridge may start before the road's.
                let far = if e.attr.bridge || !bridge { 3.0 } else { 1.0 };
                (along && gap < ASIDE && (top - z).abs() < far).then_some((gap, curb))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|b| b.1)
    };
    let mut moved: Vec<(usize, Vec<f64>)> = Vec::new();
    for (i, e) in roads.edges.iter().enumerate() {
        if !e.attr.bridge || e.attr.class.drivable() {
            continue;
        }
        let n = e.pts.len();
        let mut tops: Vec<Option<f64>> = (0..n)
            .map(|k| {
                let d = e.pts[(k + 1).min(n - 1)] - e.pts[k.saturating_sub(1)];
                beside(e.pts[k], d.normalize_or_zero(), e.z[k], true)
            })
            .collect();
        if tops.iter().flatten().count() * 10 < n * 7 {
            continue;
        }
        for k in 1..n {
            tops[k] = tops[k].or(tops[k - 1]);
        }
        for k in (1..n).rev() {
            tops[k - 1] = tops[k - 1].or(tops[k]);
        }
        moved.push((i, tops.into_iter().flatten().collect()));
    }
    let ends = moved.iter().flat_map(|(i, _)| {
        let a = &roads.edges[*i].attr;
        [a.from, a.to]
    });
    let ends: HashSet<NodeIx> = ends.collect();
    for (i, e) in roads.edges.iter().enumerate() {
        if e.attr.bridge || e.attr.class.drivable() {
            continue;
        }
        let cum = geom::cumulative(&e.pts);
        let n = e.pts.len();
        let mut z = e.z.clone();
        for (node, back) in [(e.attr.from, false), (e.attr.to, true)] {
            if !ends.contains(&node) {
                continue;
            }
            let mut lift = 0.0;
            let mut last = 0.0;
            for k in (0..n).map(|k| if back { n - 1 - k } else { k }) {
                let s = if back { cum[n - 1] - cum[k] } else { cum[k] };
                let d = e.pts[(k + 1).min(n - 1)] - e.pts[k.saturating_sub(1)];
                let top = beside(e.pts[k], d.normalize_or_zero(), e.z[k], false);
                if let Some(top) = top.filter(|_| s < PAST && s - last < RAMP) {
                    (lift, last) = (top - e.z[k], s);
                }
                z[k] += lift * (1.0 - (s - last) / RAMP).max(0.0);
            }
        }
        if z != e.z {
            moved.push((i, z));
        }
    }
    // An upper level at an elevator does not meet its node.
    let meets: Vec<[bool; 2]> = roads
        .edges
        .iter()
        .map(|e| {
            let at = |n: NodeIx, z: f64| (roads.nodes[n.ix()].z - z).abs() < 0.01;
            [at(e.attr.from, e.z[0]), at(e.attr.to, e.z[e.z.len() - 1])]
        })
        .collect();
    let count = moved.len();
    let mut nodes: Vec<(f64, f64)> = vec![(0.0, 0.0); roads.nodes.len()];
    for (i, z) in moved {
        let e = &mut roads.edges[i];
        let ends = [(e.attr.from, z[0]), (e.attr.to, z[z.len() - 1])];
        for ((n, z), _) in ends.into_iter().zip(meets[i]).filter(|m| m.1) {
            let s = &mut nodes[n.ix()];
            *s = (s.0 + z, s.1 + 1.0);
        }
        e.z = z;
    }
    for (n, (sum, count)) in roads.nodes.iter_mut().zip(nodes) {
        let street = |&e: &u32| roads.edges[e as usize].attr.class.drivable();
        if count > 0.0 && !n.edges.iter().any(street) {
            n.z = sum / count;
        }
    }
    for (e, meets) in roads.edges.iter_mut().zip(meets) {
        if e.attr.class.drivable() {
            continue;
        }
        let last = e.z.len() - 1;
        let to_node = |n: NodeIx, z: f64, meets| match meets {
            true => roads.nodes[n.ix()].z - z,
            false => 0.0,
        };
        let a = to_node(e.attr.from, e.z[0], meets[0]);
        let b = to_node(e.attr.to, e.z[last], meets[1]);
        if a.abs().max(b.abs()) < 0.005 {
            continue;
        }
        let cum = geom::cumulative(&e.pts);
        let ramp = RAMP.min(cum[last]).max(0.1);
        for (z, c) in e.z.iter_mut().zip(&cum) {
            *z += a * (1.0 - c / ramp).max(0.0) + b * (1.0 - (cum[last] - c) / ramp).max(0.0);
        }
    }
    count
}
