//! Sidewalks which cross a bridge beside the lanes.  OpenStreetMap draws each
//! as a bridge of its own, but one deck carries both.

use glam::DVec2;
use rtd_world::surface::{CROWN, CURB};

use crate::geom;
use crate::roads::{Roads, RoadsExt};

/// Meters from the pavement to the middle of the sidewalk.
const ASIDE: f64 = 5.0;
/// Meters over which stairs and paths meet a sidewalk which moved.
const RAMP: f64 = 12.0;

/// Puts them a curb above the lanes, and returns how many moved.
pub fn level(roads: &mut Roads) -> usize {
    let decks = geom::index(
        roads
            .edges
            .iter()
            .enumerate()
            .filter(|(_, e)| e.attr.bridge && e.attr.class.drivable())
            .map(|(i, e)| (i as u32, &e.pts[..])),
    );
    let beside = |p: DVec2, dir: DVec2, z: f64| {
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
                (along && gap < ASIDE && (top - z).abs() < 3.0).then_some((gap, curb))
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
                beside(e.pts[k], d.normalize_or_zero(), e.z[k])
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
    let count = moved.len();
    let mut nodes: Vec<(f64, f64)> = vec![(0.0, 0.0); roads.nodes.len()];
    for (i, z) in moved {
        let e = &mut roads.edges[i];
        for (n, z) in [(e.attr.from, z[0]), (e.attr.to, z[z.len() - 1])] {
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
    for e in &mut roads.edges {
        if e.attr.class.drivable() {
            continue;
        }
        let last = e.z.len() - 1;
        let a = roads.nodes[e.attr.from.ix()].z - e.z[0];
        let b = roads.nodes[e.attr.to.ix()].z - e.z[last];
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
