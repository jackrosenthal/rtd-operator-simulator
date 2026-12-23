//! Drivable elevation profiles for roads and tracks, solved together so that
//! bridges clear what they cross, and level crossings meet.

use std::collections::HashMap;

use glam::DVec2;
use rayon::prelude::*;

use crate::dem::Raster;
use crate::geom::{self, Seg, SegIndex};
use crate::strands::Strand;

pub struct Line {
    pub from: u32,
    pub to: u32,
    pub pts: Vec<DVec2>,
    pub z: Vec<f64>,
    /// Lower ranks set the grade, and higher ranks meet them.
    pub rank: u8,
    /// Meters over which the grade averages out terrain noise.
    pub stiffness: f64,
    pub max_grade: f64,
    pub bridge: bool,
    pub tunnel: bool,
    pub layer: i8,
    /// Height that a structure's surface needs above this line.
    pub headroom: f64,
}

/// Two lines crossing in plan, `over` above `under`.
struct Crossing {
    over: (u32, u32, f64),
    under: (u32, u32, f64),
    need: f64,
    lift_over: f64,
}

pub struct Report {
    pub crossings: usize,
    /// Crossings short of their clearance by more than 0.3 m.
    pub short: Vec<(DVec2, f64)>,
    pub steep: usize,
}

const COVER: f64 = 6.0;

fn crossings(lines: &[Line], index: &SegIndex) -> Vec<Crossing> {
    lines
        .par_iter()
        .enumerate()
        .flat_map_iter(|(i, l)| {
            let mut out = Vec::new();
            for (k, w) in l.pts.windows(2).enumerate() {
                let probe = Seg {
                    a: w[0],
                    b: w[1],
                    id: 0,
                    i: 0,
                };

                for s in index.locate(probe.envelope()) {
                    let j = s.id as usize;
                    if j <= i {
                        continue;
                    }
                    let m = &lines[j];
                    let level = |l: &Line| (l.layer, i8::from(l.bridge) - i8::from(l.tunnel));
                    let (a, b) = (level(l), level(m));
                    if a == b {
                        continue;
                    }
                    let Some((t, u)) = geom::seg_cross(w[0], w[1], s.a, s.b) else {
                        continue;
                    };
                    // A shared end node is a junction, not a crossing.
                    let p = w[0].lerp(w[1], t);
                    let shared = [l.from, l.to].iter().any(|n| {
                        (*n == m.from || *n == m.to) && {
                            let q = if *n == l.from {
                                l.pts[0]
                            } else {
                                l.pts[l.pts.len() - 1]
                            };
                            q.distance(p) < 1.0
                        }
                    });
                    if shared {
                        continue;
                    }
                    let here = (i as u32, k as u32, t);
                    let there = (s.id, s.i, u);
                    let (over, under, o, n) = if a > b {
                        (here, there, l, m)
                    } else {
                        (there, here, m, l)
                    };
                    // Structures move; the ground does not.
                    let lift_over = match (o.bridge, n.tunnel) {
                        (true, false) => 1.0,
                        (false, true) => 0.0,
                        _ => 0.5,
                    };
                    out.push(Crossing {
                        over,
                        under,
                        need: n.headroom,
                        lift_over,
                    });
                }
            }
            out
        })
        .collect()
}

/// `follow` ties samples of one line to a point along another, for tracks
/// laid in a street: `(line, sample) -> (line, segment, parameter)`.
pub fn solve(
    dem: &Raster,
    lines: &mut [Line],
    strands: &[Strand],
    nodes: usize,
    follow: &HashMap<(u32, u32), (u32, u32, f64)>,
) -> Report {
    let t0 = std::time::Instant::now();
    let index = geom::index(
        lines
            .iter()
            .enumerate()
            .map(|(i, l)| (i as u32, &l.pts[..])),
    );
    tracing::debug!("index {:?}", t0.elapsed());
    let cross = crossings(lines, &index);
    tracing::debug!("crossings {:?}", t0.elapsed());
    drop(index);

    let ground: Vec<Vec<f64>> = lines
        .par_iter()
        .map(|l| l.pts.iter().map(|p| dem.at(*p)).collect())
        .collect();
    let mut weight: Vec<Vec<f64>> = lines
        .par_iter()
        .map(|l| vec![if l.bridge || l.tunnel { 1e-4 } else { 1.0 }; l.pts.len()])
        .collect();
    // Terrain beside a portal or an abutment blends both levels.
    let mut near_structure = vec![false; nodes];
    for l in lines.iter().filter(|l| l.bridge || l.tunnel) {
        near_structure[l.from as usize] = true;
        near_structure[l.to as usize] = true;
    }
    lines.par_iter().zip(&mut weight).for_each(|(l, w)| {
        if l.bridge || l.tunnel {
            return;
        }
        let cum = geom::cumulative(&l.pts);
        let total = cum[cum.len() - 1];
        for (i, w) in w.iter_mut().enumerate() {
            let mut d = f64::MAX;
            if near_structure[l.from as usize] {
                d = d.min(cum[i]);
            }
            if near_structure[l.to as usize] {
                d = d.min(total - cum[i]);
            }
            *w *= (d / 15.0).clamp(0.05, 1.0);
        }
    });

    let max_rank = lines.iter().map(|l| l.rank).max().unwrap_or(0);
    // Strands without crossings do not affect the others when minor, so the
    // last round alone solves them.
    let mut crossed = vec![false; lines.len()];
    for c in &cross {
        crossed[c.over.0 as usize] = true;
        crossed[c.under.0 as usize] = true;
    }
    let mut by_rank: Vec<Vec<(&Strand, bool)>> = vec![vec![]; max_rank as usize + 1];
    for s in strands {
        let r = s
            .iter()
            .map(|&(e, _)| lines[e as usize].rank)
            .min()
            .unwrap();
        let early = r <= 7 || s.iter().any(|&(e, _)| crossed[e as usize]);
        by_rank[r as usize].push((s, early));
    }
    // Pins at crossings: line -> (sample, weight share, elevation).
    let mut pins: HashMap<u32, Vec<(u32, f64)>> = HashMap::new();
    let mut raised = vec![[f64::NAN; 2]; cross.len()];

    let run = |lines: &mut [Line],
               weight: &[Vec<f64>],
               pins: &HashMap<u32, Vec<(u32, f64)>>,
               last: bool| {
        let mut node_z = vec![f64::NAN; nodes];
        let mut soft = vec![f64::NAN; nodes];
        let mut sum = vec![(0.0, 0.0); nodes];
        for strands in &by_rank {
            let strands: Vec<&Strand> = strands
                .iter()
                .filter(|s| s.1 || last)
                .map(|s| s.0)
                .collect();
            let mut touched: Vec<u32> = Vec::new();
            for pass in 0..2 {
                let solved: Vec<Vec<f64>> = strands
                    .par_iter()
                    .map(|s| {
                        solve_strand(
                            s,
                            lines,
                            &ground,
                            weight,
                            pins,
                            follow,
                            &node_z,
                            &soft,
                            pass == 1,
                        )
                    })
                    .collect();
                if pass == 1 {
                    let split: Vec<Vec<(u32, Vec<f64>)>> = strands
                        .par_iter()
                        .zip(&solved)
                        .map(|(s, z)| {
                            let mut at = 0;
                            s.iter()
                                .map(|&(e, fwd)| {
                                    let n = lines[e as usize].pts.len();
                                    let mut v = z[at..at + n].to_vec();
                                    if !fwd {
                                        v.reverse();
                                    }
                                    at += n - 1;
                                    (e, v)
                                })
                                .collect()
                        })
                        .collect();
                    for (e, z) in split.into_iter().flatten() {
                        lines[e as usize].z = z;
                    }
                    for n in touched.drain(..) {
                        if node_z[n as usize].is_nan() {
                            node_z[n as usize] = soft[n as usize];
                        }
                    }
                    continue;
                }
                for (s, z) in strands.iter().zip(&solved) {
                    let mut at = 0;
                    for (k, &(e, fwd)) in s.iter().enumerate() {
                        let l = &lines[e as usize];
                        let n = l.pts.len();
                        let (a, b) = if fwd { (l.from, l.to) } else { (l.to, l.from) };
                        // A passing strand outweighs one which ends here.
                        let wa = if k == 0 { 1.0 } else { 4.0 };
                        let wb = if k + 1 == s.len() { 1.0 } else { 4.0 };
                        for (node, z, w) in [(a, z[at], wa), (b, z[at + n - 1], wb)] {
                            let v = &mut sum[node as usize];
                            if v.1 == 0.0 {
                                touched.push(node);
                            }
                            v.0 += z * w;
                            v.1 += w;
                        }
                        at += n - 1;
                    }
                }
                for &n in &touched {
                    let (z, w) = std::mem::take(&mut sum[n as usize]);
                    soft[n as usize] = z / w;
                }
            }
        }
        // Pins hold ends to within millimeters; make them exact.
        lines.par_iter_mut().for_each(|l| {
            if l.z.is_empty() {
                return;
            }
            let n = l.z.len() - 1;
            l.z[0] = node_z[l.from as usize];
            l.z[n] = node_z[l.to as usize];
        });
    };

    let z_at = |lines: &[Line], (e, k, t): (u32, u32, f64)| {
        let z = &lines[e as usize].z;
        z[k as usize] + (z[k as usize + 1] - z[k as usize]) * t
    };
    const ROUNDS: usize = 7;
    for round in 0..ROUNDS {
        run(lines, &weight, &pins, round + 1 == ROUNDS);
        tracing::debug!("round {round} {:?}", t0.elapsed());
        if round + 1 == ROUNDS {
            break;
        }
        for (c, r) in cross.iter().zip(&mut raised) {
            let (zo, zu) = (z_at(lines, c.over), z_at(lines, c.under));
            let gap = c.need - (zo - zu);
            if gap > 0.02 || !r[0].is_nan() {
                let gap = gap.max(-0.5);
                r[0] = zo + gap * c.lift_over * 1.05;
                r[1] = zu - gap * (1.0 - c.lift_over) * 1.05;
            }
        }
        pins.clear();
        for (c, r) in cross.iter().zip(&raised) {
            if r[0].is_nan() {
                continue;
            }
            for ((e, k, t), z, share) in [
                (c.over, r[0], c.lift_over),
                (c.under, r[1], 1.0 - c.lift_over),
            ] {
                if share > 0.0 {
                    let k = if t < 0.5 { k } else { k + 1 };
                    pins.entry(e).or_default().push((k, z));
                }
            }
        }
        relax_steep(lines, &mut weight);
    }

    let steep = lines
        .iter()
        .filter(|l| {
            let cum = geom::cumulative(&l.pts);
            let long = cum[cum.len() - 1] > 20.0;
            long && (0..l.z.len()).any(|i| {
                let j = cum.partition_point(|&c| c < cum[i] + 15.0);
                j < l.z.len() && ((l.z[j] - l.z[i]) / (cum[j] - cum[i])).abs() > l.max_grade * 1.5
            })
        })
        .count();
    let short = cross
        .iter()
        .filter_map(|c| {
            let gap = c.need - (z_at(lines, c.over) - z_at(lines, c.under));
            let (e, k, t) = c.over;
            let p = &lines[e as usize].pts;
            (gap > 0.3).then(|| (p[k as usize].lerp(p[k as usize + 1], t), gap))
        })
        .collect();
    Report {
        crossings: cross.len(),
        short,
        steep,
    }
}

/// Trusts the terrain less where following it needs too steep a grade.
fn relax_steep(lines: &[Line], weight: &mut [Vec<f64>]) {
    lines.par_iter().zip(weight).for_each(|(l, w)| {
        if l.z.is_empty() {
            return;
        }
        let cum = geom::cumulative(&l.pts);
        let steep: Vec<f64> = (1..l.z.len())
            .filter(|&i| {
                let h = (cum[i] - cum[i - 1]).max(1.0);
                ((l.z[i] - l.z[i - 1]) / h).abs() > l.max_grade
            })
            .map(|i| cum[i])
            .collect();
        if steep.is_empty() {
            return;
        }
        for (i, w) in w.iter_mut().enumerate() {
            let k = steep.partition_point(|&s| s < cum[i]);
            let d = [k.checked_sub(1).map(|k| steep[k]), steep.get(k).copied()]
                .into_iter()
                .flatten()
                .map(|s| (s - cum[i]).abs())
                .fold(f64::MAX, f64::min);
            if d < 30.0 {
                *w = (*w * 0.4).max(1e-4);
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn solve_strand(
    strand: &Strand,
    lines: &[Line],
    ground: &[Vec<f64>],
    weight: &[Vec<f64>],
    pins: &HashMap<u32, Vec<(u32, f64)>>,
    follow: &HashMap<(u32, u32), (u32, u32, f64)>,
    node_z: &[f64],
    soft: &[f64],
    firm: bool,
) -> Vec<f64> {
    let (mut s, mut t, mut w, mut k) = (vec![], vec![], vec![], vec![]);
    let mut dist = 0.0;
    let mut hold: Vec<(usize, u32)> = Vec::new();
    for (n, &(e, fwd)) in strand.iter().enumerate() {
        let l = &lines[e as usize];
        let count = l.pts.len();
        let cum = geom::cumulative(&l.pts);
        let total = cum[count - 1];
        let long_tunnel = l.tunnel && total > 60.0;
        let base = t.len() - usize::from(n > 0);
        for i in 0..count {
            let o = if fwd { i } else { count - 1 - i };
            let along = if fwd { cum[o] } else { total - cum[o] };
            let span = {
                let a = cum[o.saturating_sub(1)];
                let b = cum[(o + 1).min(count - 1)];
                ((b - a) / 2.0).max(0.05)
            };
            let (mut target, mut wt) = (ground[e as usize][o], weight[e as usize][o] * span);
            if let Some(&(m, seg, u)) = follow.get(&(e, o as u32)) {
                let z = &lines[m as usize].z;
                if !z.is_empty() {
                    target = z[seg as usize] + (z[seg as usize + 1] - z[seg as usize]) * u;
                    wt = 50.0 * span;
                }
            }
            if long_tunnel && along.min(total - along) > 25.0 {
                target -= COVER;
                wt = 0.05 * span;
            }
            let stiff = l.stiffness.powi(4);
            if n > 0 && i == 0 {
                // The shared vertex belongs to both edges.
                let j = base;
                let sum = w[j] + wt;
                t[j] = (t[j] * w[j] + target * wt) / sum;
                w[j] = sum;
                k[j] = f64::min(k[j], stiff);
                continue;
            }
            s.push(dist + along);
            t.push(target);
            w.push(wt);
            k.push(stiff);
        }
        dist += total;
        if let Some(p) = pins.get(&e) {
            for &(i, z) in p {
                let i = i as usize;
                let j = base + if fwd { i } else { count - 1 - i };
                (t[j], w[j]) = (z, 5e3);
            }
        }
        let (a, b) = if fwd { (l.from, l.to) } else { (l.to, l.from) };
        hold.push((base, a));
        hold.push((base + count - 1, b));
    }
    for (j, node) in hold {
        let fixed = node_z[node as usize];
        if !fixed.is_nan() {
            (t[j], w[j]) = (fixed, 1e7);
        } else if firm && !soft[node as usize].is_nan() {
            (t[j], w[j]) = (soft[node as usize], 1e7);
        }
    }
    if s.len() < 3 {
        return t;
    }
    geom::smooth(&s, &t, &w, &k)
}
