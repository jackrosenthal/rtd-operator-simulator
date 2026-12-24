//! Even curves for mountain roads, which maps trace as short straight pieces.

use std::collections::HashMap;

use glam::DVec2;
use rayon::prelude::*;
use rtd_core::geo;

use crate::geom;
use crate::roads::{Roads, RoadsExt};
use crate::strands::Strand;

/// Longitude of the foothills' edge.
const FOOTHILLS: f64 = -105.285;
/// Farthest that a point moves, in meters.
const TOLERANCE: f64 = 1.3;
/// Meters between points.
const STEP: f64 = 4.0;
/// Bends shorter than about this many meters come out of the line.
const WAVE: f64 = 75.0;
/// Meters over which a side road follows the end that a node moved.
const TAPER: f64 = 18.0;

pub fn in_mountains(p: DVec2) -> bool {
    uphill(p) > 0.0
}

/// 0 on the plains, and rises to 1 over the first 100 m of the foothills.
pub fn uphill(p: DVec2) -> f64 {
    const RISE: f64 = 0.0012;
    ((FOOTHILLS - geo::unproject(p).1) / RISE).clamp(0.0, 1.0)
}

/// Smooths the line of every mountain road, and takes the nodes and the side
/// roads along.  Returns the number of edges changed.
pub fn ease(roads: &mut Roads, strands: &[Strand]) -> usize {
    let mountain = |e: u32| {
        let e = &roads.edges[e as usize];
        let middle = e.pts[e.pts.len() / 2];
        e.attr.class.street() && !e.attr.link && in_mountains(middle)
    };
    let runs: Vec<&[(u32, bool)]> = strands
        .iter()
        .flat_map(|s| s.chunk_by(|a, b| mountain(a.0) == mountain(b.0)))
        .filter(|r| mountain(r[0].0))
        .collect();
    let eased: Vec<Vec<(u32, Vec<DVec2>)>> = runs
        .par_iter()
        .map(|run| {
            let line = |&(e, forward): &(u32, bool)| {
                let mut p = roads.edges[e as usize].pts.clone();
                if !forward {
                    p.reverse();
                }
                p
            };
            // Nodes stay corners of the resampled line.
            let mut all: Vec<DVec2> = vec![line(&run[0])[0]];
            let mut breaks = vec![0];
            for piece in run.iter() {
                let p = line(piece);
                let cum = geom::cumulative(&p);
                let n = (cum[cum.len() - 1] / STEP).round().max(1.0) as usize;
                for k in 1..=n {
                    let d = cum[cum.len() - 1] * k as f64 / n as f64;
                    all.push(geom::point_at(&p, &cum, d).0);
                }
                breaks.push(all.len() - 1);
            }
            let all = smooth(&all);
            run.iter()
                .enumerate()
                .map(|(k, &(e, forward))| {
                    let mut p = all[breaks[k]..=breaks[k + 1]].to_vec();
                    if !forward {
                        p.reverse();
                    }
                    (e, p)
                })
                .collect()
        })
        .collect();
    let mut moved: HashMap<u32, DVec2> = HashMap::new();
    let mut count = 0;
    for (e, p) in eased.into_iter().flatten() {
        let edge = &mut roads.edges[e as usize];
        moved.entry(edge.attr.from.0).or_insert(p[0]);
        moved.entry(edge.attr.to.0).or_insert(p[p.len() - 1]);
        edge.pts = p;
        count += 1;
    }
    for (&n, &p) in &moved {
        roads.nodes[n as usize].p = p;
    }
    for e in &mut roads.edges {
        let ends = [e.attr.from.0, e.attr.to.0].map(|n| moved.get(&n).copied());
        for (start, to) in [true, false].into_iter().zip(ends) {
            let Some(to) = to else { continue };
            let at = if start { 0 } else { e.pts.len() - 1 };
            let by = to - e.pts[at];
            if by.length() < 1e-6 {
                continue;
            }
            let cum = geom::cumulative(&e.pts);
            let total = cum[cum.len() - 1];
            let last = e.pts.len() - 1;
            for (i, (p, s)) in e.pts.iter_mut().zip(&cum).enumerate() {
                let s = if start { *s } else { total - s };
                // The other end stays at its node.
                if i != last - at {
                    *p += by * (1.0 - s / TAPER.min(total)).max(0.0);
                }
            }
            e.pts[at] = to;
        }
    }
    count
}

/// Points spaced evenly, with the least change of curvature that keeps each
/// within the tolerance.
fn smooth(line: &[DVec2]) -> Vec<DVec2> {
    if line.len() < 5 {
        return line.to_vec();
    }
    let stiff = (WAVE / (std::f64::consts::TAU * STEP)).powi(6);
    let mut weight = vec![1.0; line.len()];
    let n = line.len();
    (weight[0], weight[n - 1]) = (1e7, 1e7);
    let mut out = line.to_vec();
    for _ in 0..12 {
        out = solve(line, &weight, stiff, out);
        let mut far = false;
        for i in 1..n - 1 {
            let off = out[i].distance(line[i]);
            if off > TOLERANCE {
                weight[i] *= (off / TOLERANCE).powi(2).min(6.0) * 1.2;
                far = true;
            }
        }
        if !far {
            break;
        }
    }
    (out[0], out[n - 1]) = (line[0], line[n - 1]);
    out
}

/// Minimizes the weighted distance to `line` plus `stiff` times the squared
/// third differences, by conjugate gradients from `x`.
fn solve(line: &[DVec2], weight: &[f64], stiff: f64, mut x: Vec<DVec2>) -> Vec<DVec2> {
    const D: [f64; 4] = [-1.0, 3.0, -3.0, 1.0];
    let n = line.len();
    let mut diagonal = weight.to_vec();
    for i in 0..n - 3 {
        for (k, d) in D.iter().enumerate() {
            diagonal[i + k] += stiff * d * d;
        }
    }
    let apply = |x: &[DVec2]| {
        let mut y: Vec<DVec2> = x.iter().zip(weight).map(|(x, w)| *x * *w).collect();
        for i in 0..n - 3 {
            let d: DVec2 = D.iter().zip(&x[i..]).map(|(d, x)| *x * *d).sum();
            for (k, c) in D.iter().enumerate() {
                y[i + k] += d * *c * stiff;
            }
        }
        y
    };
    // Offsets from the line keep the numbers small.
    let a = apply(line);
    let target: Vec<DVec2> = (0..n).map(|i| line[i] * weight[i] - a[i]).collect();
    for (x, l) in x.iter_mut().zip(line) {
        *x -= *l;
    }
    let first = apply(&x);
    let mut r: Vec<DVec2> = (0..n).map(|i| target[i] - first[i]).collect();
    let mut z: Vec<DVec2> = (0..n).map(|i| r[i] / diagonal[i]).collect();
    let mut p = z.clone();
    let dot = |a: &[DVec2], b: &[DVec2]| a.iter().zip(b).map(|(a, b)| a.dot(*b)).sum::<f64>();
    let mut rz = dot(&r, &z);
    for _ in 0..4000 {
        if rz < 1e-9 {
            break;
        }
        let ap = apply(&p);
        let alpha = rz / dot(&p, &ap);
        for i in 0..n {
            x[i] += p[i] * alpha;
            r[i] -= ap[i] * alpha;
            z[i] = r[i] / diagonal[i];
        }
        let next = dot(&r, &z);
        let beta = next / rz;
        for i in 0..n {
            p[i] = z[i] + p[i] * beta;
        }
        rz = next;
    }
    x.iter().zip(line).map(|(x, l)| *x + *l).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_traced_curve_loses_the_corners() {
        // A curve with a radius of 80 m, traced every 20 degrees.
        let at = |a: f64| DVec2::from_angle(a.to_radians()) * 80.0;
        let trace: Vec<DVec2> = (0..=9).map(|k| at(20.0 * k as f64)).collect();
        let cum = geom::cumulative(&trace);
        let total = cum[cum.len() - 1];
        let n = (total / STEP) as usize;
        let line: Vec<DVec2> = (0..=n)
            .map(|k| geom::point_at(&trace, &cum, total * k as f64 / n as f64).0)
            .collect();
        let turn = |p: &[DVec2]| {
            p.windows(3)
                .map(|w| (w[1] - w[0]).angle_to(w[2] - w[1]).abs().to_degrees())
                .fold(0.0, f64::max)
        };
        let out = smooth(&line);
        assert!(turn(&line) > 15.0);
        // An even curve turns by 2.9 degrees at each point.
        assert!(turn(&out) < 5.0, "{}", turn(&out));
        for (a, b) in line.iter().zip(&out) {
            assert!(a.distance(*b) < TOLERANCE * 1.3);
        }
        assert_eq!((out[0], out[n]), (line[0], line[n]));
    }
}
