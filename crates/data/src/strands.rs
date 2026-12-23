//! Chains graph edges into long strands through the straightest
//! continuations, and smooths their horizontal alignment.

use glam::DVec2;
use rayon::prelude::*;

/// Edge index, and whether the strand travels along the edge's points.
pub type Strand = Vec<(u32, bool)>;

pub struct End {
    pub from: u32,
    pub to: u32,
    /// Only edges of one group chain.
    pub group: u8,
    pub rank: u8,
    pub name: Option<u32>,
}

fn outward(p: &[DVec2], start: bool) -> DVec2 {
    let far = |it: &mut dyn Iterator<Item = &DVec2>, a: DVec2| {
        let mut last = a;
        for q in it {
            last = *q;
            if a.distance(*q) > 6.0 {
                break;
            }
        }
        (last - a).normalize_or(DVec2::X)
    };
    if start {
        far(&mut p.iter().skip(1), p[0])
    } else {
        far(&mut p.iter().rev().skip(1), p[p.len() - 1])
    }
}

pub fn build(nodes: usize, ends: &[End], pts: &[&[DVec2]], max_turn: f64) -> Vec<Strand> {
    // (edge, at its start) for each node.
    let mut at: Vec<Vec<(u32, bool)>> = vec![vec![]; nodes];
    for (i, e) in ends.iter().enumerate() {
        at[e.from as usize].push((i as u32, true));
        at[e.to as usize].push((i as u32, false));
    }
    let straight = max_turn.cos();
    let pairs: Vec<Vec<[(u32, bool); 2]>> = at
        .par_iter()
        .map(|l| {
            if l.len() < 2 {
                return vec![];
            }
            let dir: Vec<DVec2> = l
                .iter()
                .map(|&(e, s)| outward(pts[e as usize], s))
                .collect();
            let mut c = Vec::new();
            for i in 0..l.len() {
                for j in i + 1..l.len() {
                    let (a, b) = (&ends[l[i].0 as usize], &ends[l[j].0 as usize]);
                    let s = -dir[i].dot(dir[j]);
                    if a.group != b.group || s < straight || l[i].0 == l[j].0 {
                        continue;
                    }
                    let bonus = 0.12 * f64::from(a.name == b.name && a.name.is_some())
                        + 0.08 * f64::from(a.rank == b.rank);
                    c.push((s + bonus, i, j));
                }
            }
            c.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut used = vec![false; l.len()];
            let mut out = Vec::new();
            for (_, i, j) in c {
                if !used[i] && !used[j] {
                    (used[i], used[j]) = (true, true);
                    out.push([l[i], l[j]]);
                }
            }
            out
        })
        .collect();
    // next[edge][end] with end 0 = start, 1 = finish.
    let mut next = vec![[None; 2]; ends.len()];
    for [a, b] in pairs.into_iter().flatten() {
        next[a.0 as usize][usize::from(!a.1)] = Some(b);
        next[b.0 as usize][usize::from(!b.1)] = Some(a);
    }
    let mut seen = vec![false; ends.len()];
    let mut out = Vec::new();
    let mut walk = |e: u32, fwd: bool, seen: &mut Vec<bool>| {
        let mut s = Strand::new();
        let mut cur = Some((e, fwd));
        while let Some((e, fwd)) = cur {
            if seen[e as usize] {
                break;
            }
            seen[e as usize] = true;
            s.push((e, fwd));
            cur = next[e as usize][usize::from(fwd)];
        }
        out.push(s);
    };
    for e in 0..ends.len() as u32 {
        if !seen[e as usize] && next[e as usize][0].is_none() {
            walk(e, true, &mut seen);
        } else if !seen[e as usize] && next[e as usize][1].is_none() {
            walk(e, false, &mut seen);
        }
    }
    for e in 0..ends.len() as u32 {
        if !seen[e as usize] {
            walk(e, true, &mut seen);
        }
    }
    out
}

/// Replaces shallow polyline bends with curves through the same vertices, and
/// spaces points at most `step` meters apart.
pub fn curve(strand: &Strand, pts: &[Vec<DVec2>], step: f64) -> Vec<(u32, Vec<DVec2>)> {
    let mut all: Vec<DVec2> = Vec::new();
    let mut breaks = vec![0];
    for &(e, fwd) in strand {
        let p = &pts[e as usize];
        let it: Box<dyn Iterator<Item = &DVec2>> = if fwd {
            Box::new(p.iter())
        } else {
            Box::new(p.iter().rev())
        };
        all.extend(it.skip(usize::from(!all.is_empty())));
        breaks.push(all.len() - 1);
    }
    let n = all.len();
    let len: Vec<f64> = all.windows(2).map(|w| w[0].distance(w[1])).collect();
    let dir: Vec<DVec2> = all
        .windows(2)
        .map(|w| (w[1] - w[0]).normalize_or(DVec2::X))
        .collect();
    // Tangent at each vertex; `None` at corners.
    let tangent: Vec<Option<DVec2>> = (0..n)
        .map(|i| {
            if i == 0 || i == n - 1 || dir[i - 1].dot(dir[i]) < 0.8 {
                None
            } else {
                Some((dir[i - 1] + dir[i]).normalize())
            }
        })
        .collect();
    let mut out = Vec::with_capacity(strand.len());
    for (k, &(e, fwd)) in strand.iter().enumerate() {
        let (a, b) = (breaks[k], breaks[k + 1]);
        let mut v = vec![all[a]];
        for i in a..b {
            let (p, q, l) = (all[i], all[i + 1], len[i]);
            let t0 = tangent[i].unwrap_or(dir[i]);
            let t1 = tangent[i + 1].unwrap_or(dir[i]);
            let turn = t0.dot(dir[i]).min(t1.dot(dir[i])).clamp(-1.0, 1.0).acos();
            let near = |j: Option<usize>| j.and_then(|j| len.get(j)).copied().unwrap_or(l);
            let m0 = l.min(1.5 * near(i.checked_sub(1))).min(60.0).max(l * 0.1);
            let m1 = l.min(1.5 * near(Some(i + 1))).min(60.0).max(l * 0.1);
            let parts = ((l / step).ceil()).max(if l > 2.0 {
                (turn / 0.03).ceil().min(12.0)
            } else {
                1.0
            });
            for j in 1..parts as usize {
                let t = j as f64 / parts;
                let (t2, t3) = (t * t, t * t * t);
                v.push(
                    p * (2.0 * t3 - 3.0 * t2 + 1.0)
                        + t0 * m0 * (t3 - 2.0 * t2 + t)
                        + q * (-2.0 * t3 + 3.0 * t2)
                        + t1 * m1 * (t3 - t2),
                );
            }
            v.push(q);
        }
        if !fwd {
            v.reverse();
        }
        out.push((e, v));
    }
    out
}
