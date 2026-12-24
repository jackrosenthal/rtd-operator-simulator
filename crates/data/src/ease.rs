//! Spreads grades that are too steep along the lines around them, while
//! holding the clearance of crossings.

use rayon::prelude::*;

use crate::geom;
use crate::strands::Strand;
use crate::vertical::{Crossing, Line};

const ROUNDS: usize = 240;
/// Meters over which the grade changes afterward.
const CURVE: f64 = 9.0;
const FIXED: f64 = 1e7;
/// Meters of clearance beyond the need, for the curves to use up.
const SPARE: f64 = 0.12;

/// How far a line moves for its share of a correction.
fn give(l: &Line) -> f64 {
    match l {
        _ if l.bridge || l.tunnel => 1.0,
        _ if l.sunk => 0.5,
        _ if l.layer != 0 => 0.3,
        _ => 0.06,
    }
}

struct Shape {
    /// Lengths and greatest climbs of the segments.
    run: Vec<f64>,
    climb: Vec<f64>,
}

/// `ground` holds the terrain under each sample, and `held` marks lines that
/// others follow.
pub fn ease(
    lines: &mut [Line],
    strands: &[Strand],
    nodes: usize,
    cross: &[Crossing],
    ground: &[Vec<f64>],
    held: &[bool],
) {
    let shapes: Vec<Shape> = lines
        .par_iter()
        .zip(ground)
        .map(|(l, g)| {
            let cum = geom::cumulative(&l.pts);
            let last = cum.len() - 1;
            // Average climb from `reach` meters before a segment to `reach`
            // meters after, where the line is that long.
            let slope = |z: &[f64], i: usize, reach: f64| {
                let a = cum.partition_point(|&c| c < cum[i] - reach).min(i);
                let b = cum
                    .partition_point(|&c| c < cum[i + 1] + reach)
                    .clamp(i + 1, last);
                let run = cum[b] - cum[a];
                if run < reach {
                    return 0.0;
                }
                ((z[b] - z[a]) / run).abs()
            };
            let run: Vec<f64> = cum.windows(2).map(|w| w[1] - w[0]).collect();
            let climb = (0..last)
                .map(|i| {
                    // Streets at grade may climb as the land does.
                    let land = if l.bridge || l.tunnel {
                        0.0
                    } else {
                        slope(g, i, 12.0).max(slope(&l.z, i, 50.0) * 1.05)
                    };
                    l.max_grade.max(land) * run[i] + 0.01
                })
                .collect();
            Shape { run, climb }
        })
        .collect();

    let mut at_node: Vec<Vec<u32>> = vec![vec![]; nodes];
    let mut node_give = vec![1.0_f64; nodes];
    let mut node_z = vec![0.0; nodes];
    for (i, l) in lines.iter().enumerate() {
        let g = if held[i] { 0.01 } else { give(l) };
        for (n, z) in [(l.from, l.z[0]), (l.to, l.z[l.z.len() - 1])] {
            at_node[n as usize].push(i as u32);
            node_give[n as usize] = node_give[n as usize].min(g);
            node_z[n as usize] = z;
        }
    }
    let mut crossing_of: Vec<Vec<u32>> = vec![vec![]; lines.len()];
    for (i, c) in cross.iter().enumerate() {
        crossing_of[c.over.0 as usize].push(i as u32);
        crossing_of[c.under.0 as usize].push(i as u32);
    }

    // Leaves the ground, and the levels of an interchange, about where they were.
    let first: Vec<Vec<f64>> = lines.iter().map(|l| l.z.clone()).collect();
    let first_node = node_z.clone();
    let farthest = |give: f64| if give < 0.2 { 1.2 } else { 3.5 };

    let height = |lines: &[Line], (e, k, t): (u32, u32, f64)| {
        let z = &lines[e as usize].z;
        z[k as usize] + (z[k as usize + 1] - z[k as usize]) * t
    };
    let mut moved = vec![false; lines.len()];
    let mut now: Vec<u32> = lines
        .par_iter()
        .zip(&shapes)
        .enumerate()
        .filter(|(i, (l, s))| {
            let steep = (0..s.run.len()).any(|k| (l.z[k + 1] - l.z[k]).abs() > 1.3 * s.climb[k]);
            let short = crossing_of[*i].iter().any(|&c| {
                let c = &cross[c as usize];
                height(lines, c.over) - height(lines, c.under) < c.need - 0.2
            });
            steep || short
        })
        .map(|(i, _)| i as u32)
        .collect();

    for round in 0..ROUNDS {
        // Clearance wins where the approaches are too short for both.
        let slack = 1.0 + 0.7 * (round as f64 / ROUNDS as f64);
        if now.is_empty() {
            break;
        }
        let mut next: Vec<u32> = Vec::new();
        for &e in &now {
            let i = e as usize;
            let (from, to) = (lines[i].from as usize, lines[i].to as usize);
            let own = if held[i] { 0.01 } else { give(&lines[i]) };
            let last = lines[i].z.len() - 1;
            let mut changed = false;
            {
                let l = &mut lines[i];
                l.z[0] = node_z[from];
                l.z[last] = node_z[to];
                let give_at = |k: usize| match k {
                    0 => node_give[from],
                    k if k == last => node_give[to],
                    _ => own,
                };
                let mut limit = |k: usize| {
                    let d = l.z[k + 1] - l.z[k];
                    let over = d.abs() - shapes[i].climb[k] * slack;
                    if over > 0.002 {
                        let (a, b) = (give_at(k), give_at(k + 1));
                        let by = over * d.signum() / (a + b);
                        l.z[k] += by * a;
                        l.z[k + 1] -= by * b;
                        changed = true;
                    }
                };
                (0..last).for_each(&mut limit);
                (0..last).rev().for_each(&mut limit);
            }
            if changed {
                let far = farthest(own);
                for (z, first) in lines[i].z.iter_mut().zip(&first[i]) {
                    *z = z.clamp(first - far, first + far);
                }
                for (n, k) in [(from, 0), (to, last)] {
                    let far = farthest(node_give[n]);
                    let z = &mut lines[i].z[k];
                    *z = z.clamp(first_node[n] - far, first_node[n] + far);
                }
                node_z[from] = lines[i].z[0];
                node_z[to] = lines[i].z[last];
                moved[i] = true;
                next.push(e);
                next.extend(at_node[from].iter().chain(&at_node[to]));
            }
            for &c in &crossing_of[i] {
                let c = &cross[c as usize];
                let gap = c.need + SPARE - (height(lines, c.over) - height(lines, c.under));
                if gap < 0.01 {
                    continue;
                }
                let ends = [(c.over, 1.0), (c.under, -1.0)];
                let (over, under) = (&lines[c.over.0 as usize], &lines[c.under.0 as usize]);
                let share = match (over.yields(under), under.yields(over)) {
                    (true, _) => [1.0, 0.0],
                    (_, true) => [0.0, 1.0],
                    _ => [give(over), give(under)],
                };
                for (((e, k, t), sign), g) in ends.into_iter().zip(share) {
                    let (l, k) = (&mut lines[e as usize], k as usize);
                    let by = sign * gap * g / (share[0] + share[1]);
                    // The point between two samples moves by the whole step.
                    let norm = (1.0 - t) * (1.0 - t) + t * t;
                    l.z[k] += by * (1.0 - t) / norm;
                    l.z[k + 1] += by * t / norm;
                    if k == 0 {
                        node_z[l.from as usize] = l.z[0];
                        next.extend(&at_node[l.from as usize]);
                    }
                    if k + 2 == l.z.len() {
                        node_z[l.to as usize] = l.z[k + 1];
                        next.extend(&at_node[l.to as usize]);
                    }
                    moved[e as usize] = true;
                    next.push(e);
                }
            }
        }
        next.sort_unstable();
        next.dedup();
        now = next;
    }
    round_off(lines, strands, &moved, &mut node_z);
    lines.par_iter_mut().for_each(|l| {
        let last = l.z.len() - 1;
        l.z[0] = node_z[l.from as usize];
        l.z[last] = node_z[l.to as usize];
    });
}

/// Turns the corners that the limits leave into vertical curves.
fn round_off(lines: &mut [Line], strands: &[Strand], moved: &[bool], node_z: &mut [f64]) {
    let mut loose = vec![true; node_z.len()];
    for (l, _) in lines.iter().zip(moved).filter(|(_, m)| !**m) {
        loose[l.from as usize] = false;
        loose[l.to as usize] = false;
    }
    let mut work: Vec<&Strand> = strands
        .iter()
        .filter(|s| s.iter().any(|&(e, _)| moved[e as usize]))
        .collect();
    work.sort_by_key(|s| s.iter().map(|&(e, _)| lines[e as usize].rank).min());
    for strand in work {
        let (mut s, mut t, mut w, mut stiff) = (vec![], vec![], vec![], vec![]);
        let mut start = Vec::new();
        let mut dist = 0.0;
        for (n, &(e, fwd)) in strand.iter().enumerate() {
            let l = &lines[e as usize];
            let cum = geom::cumulative(&l.pts);
            let last = cum.len() - 1;
            let base = s.len() - usize::from(n > 0);
            start.push(base);
            for i in 0..=last {
                let o = if fwd { i } else { last - i };
                let node = match o {
                    0 => Some(l.from as usize),
                    o if o == last => Some(l.to as usize),
                    _ => None,
                };
                let fixed = node.map_or(!moved[e as usize], |n| !loose[n]);
                if n > 0 && i == 0 {
                    continue;
                }
                s.push(dist + if fwd { cum[o] } else { cum[last] - cum[o] });
                t.push(node.map_or(l.z[o], |n| node_z[n]));
                w.push(if fixed { FIXED } else { 4.0 });
                stiff.push(4.0 * CURVE.min(l.stiffness / 2.5).powi(3));
            }
            dist += cum[last];
        }
        if s.len() < 3 {
            continue;
        }
        let z = geom::smooth(&s, &t, &w, &stiff);
        for (&(e, fwd), &base) in strand.iter().zip(&start) {
            let l = &mut lines[e as usize];
            let count = l.z.len();
            for i in 0..count {
                let o = if fwd { i } else { count - 1 - i };
                l.z[o] = z[base + i];
            }
            for (n, z) in [(l.from, l.z[0]), (l.to, l.z[count - 1])] {
                node_z[n as usize] = z;
                loose[n as usize] = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use glam::DVec2;

    use super::*;

    fn line(from: u32, to: u32, a: DVec2, b: DVec2, z: impl Fn(f64) -> f64, bridge: bool) -> Line {
        let n = (a.distance(b) / 5.0).round() as usize;
        let t = |i: usize| i as f64 / n as f64;
        Line {
            from,
            to,
            pts: (0..=n).map(|i| a.lerp(b, t(i))).collect(),
            z: (0..=n).map(|i| z(t(i))).collect(),
            rank: 2,
            stiffness: 40.0,
            max_grade: 0.08,
            half: 0.0,
            bridge,
            tunnel: false,
            layer: i8::from(bridge),
            headroom: 5.8,
            low: false,
            sunk: false,
            walk: false,
            track: None,
            platform: vec![],
            covered: vec![],
            deck: vec![],
        }
    }

    #[test]
    fn spreads_a_steep_climb_and_holds_clearance() {
        // A ramp rises 6 m over a road within 30 m, then runs level.
        let v = |x: f64, y: f64| DVec2::new(x, y);
        let climb = |t: f64| 6.0 * (t * 100.0 / 30.0).min(1.0);
        let mut lines = vec![
            line(0, 1, v(-150.0, 0.0), v(-50.0, 0.0), |_| 0.0, true),
            line(1, 2, v(-50.0, 0.0), v(50.0, 0.0), climb, true),
            line(3, 4, v(20.0, -50.0), v(20.0, 50.0), |_| 0.0, false),
        ];
        let cross = [Crossing {
            over: (1, 14, 0.0),
            under: (2, 10, 0.0),
            need: 5.8,
            lift_over: 1.0,
        }];
        let ground: Vec<Vec<f64>> = lines.iter().map(|l| vec![0.0; l.z.len()]).collect();
        let strands = vec![vec![(0, true), (1, true)], vec![(2, true)]];
        ease(&mut lines, &strands, 5, &cross, &ground, &[false; 3]);
        let grade = |l: &Line| {
            let step = |w: &[f64]| (w[1] - w[0]).abs() / 5.0;
            l.z.windows(2).map(step).fold(0.0, f64::max)
        };
        assert!(grade(&lines[0]) < 0.12 && grade(&lines[1]) < 0.12);
        assert!(lines[1].z[14] - lines[2].z[10] > 5.6);
        assert_eq!(lines[0].z.last(), lines[1].z.first());
    }
}
