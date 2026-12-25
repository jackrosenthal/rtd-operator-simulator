//! Lays a road which joins or leaves another at a small angle, e.g., a ramp,
//! level with the other for as long as their pavements touch.

use glam::DVec2;

use crate::geom;
use crate::strands::Strand;
use crate::vertical::{Line, STREET};

/// Farthest from the node that pavements touch, in meters.
const REACH: f64 = 400.0;
/// Meters between pavements which still lie at one height.
const NEAR: f64 = 0.5;
/// Change of grade where the roads part.
const PART: f64 = 0.025;

/// Points of a strand, with the vertices at nodes.
struct Path {
    rank: u8,
    pts: Vec<DVec2>,
    cum: Vec<f64>,
    z: Vec<f64>,
    half: Vec<f64>,
    surveyed: Vec<bool>,
    /// Node, and vertex.
    nodes: Vec<(u32, usize)>,
}

impl Path {
    fn new(lines: &[Line], strand: &Strand) -> Self {
        let (mut pts, mut z, mut half, mut nodes) = (vec![], vec![], vec![], vec![]);
        let mut surveyed: Vec<bool> = vec![];
        let mut rank = u8::MAX;
        for &(e, forward) in strand {
            let l = &lines[e as usize];
            rank = rank.min(l.rank);
            let skip = usize::from(!pts.is_empty());
            let n = l.pts.len();
            let order = (0..n).map(|i| if forward { i } else { n - 1 - i });
            let (a, b) = if forward {
                (l.from, l.to)
            } else {
                (l.to, l.from)
            };
            if skip == 0 {
                nodes.push((a, 0));
            }
            for i in order.skip(skip) {
                pts.push(l.pts[i]);
                z.push(l.z[i]);
                half.push(l.half);
                surveyed.push(l.deck.get(i).is_some_and(|z| z.is_finite()));
            }
            nodes.push((b, pts.len() - 1));
        }
        Self {
            rank,
            cum: geom::cumulative(&pts),
            pts,
            z,
            half,
            surveyed,
            nodes,
        }
    }

    /// Vertices from `from` on, in one direction.
    fn walk(&self, from: usize, ahead: bool) -> Box<dyn Iterator<Item = usize>> {
        if ahead {
            Box::new(from..self.pts.len())
        } else {
            Box::new((0..=from).rev())
        }
    }

    fn away(&self, from: usize, ahead: bool) -> Option<DVec2> {
        let far = self
            .walk(from, ahead)
            .find(|&i| (self.cum[i] - self.cum[from]).abs() > 20.0)?;
        Some((self.pts[far] - self.pts[from]).normalize_or_zero())
    }

    /// Distance to the closest point on one side of a vertex, with height and
    /// half width there.
    fn beside(&self, from: usize, ahead: bool, p: DVec2) -> Option<(f64, f64, f64)> {
        let near = |i: &usize| (self.cum[*i] - self.cum[from]).abs() < REACH + 50.0;
        let side: Vec<usize> = self.walk(from, ahead).take_while(near).collect();
        side.windows(2)
            .map(|w| {
                let (d, t) = geom::seg_dist(p, self.pts[w[0]], self.pts[w[1]]);
                let z = self.z[w[0]] + (self.z[w[1]] - self.z[w[0]]) * t;
                (d, z, self.half[w[0]].max(self.half[w[1]]))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }
}

/// A path, a vertex, and whether to go on toward the path's end.
type Way = (usize, usize, bool);

/// Lays a path level with another from their node on, for as long as the
/// pavements touch.  Returns the heights, with the vertex and the size of the
/// greatest change.
fn follow(
    paths: &[Path],
    at: &[Vec<(u32, u32)>],
    (i, from, ahead): Way,
    (m, v, to): Way,
) -> (Vec<f64>, (usize, f64)) {
    let p = &paths[i];
    // The next place which another road or the survey holds.
    let held = p
        .walk(from, ahead)
        .skip(1)
        .find(|&k| {
            let n = p.nodes.iter().find(|n| n.1 == k);
            p.surveyed[k] || n.is_some_and(|n| at[n.0 as usize].iter().any(|o| o.0 as usize != i))
        })
        .map_or(f64::MAX, |k| (p.cum[k] - p.cum[from]).abs());
    let mut z = p.z.clone();
    let mut left: Option<(f64, f64)> = None;
    let mut most = (from, 0.0_f64);
    for k in p.walk(from, ahead).skip(1) {
        let d = (p.cum[k] - p.cum[from]).abs();
        if d >= held.min(REACH) {
            break;
        }
        if left.is_none() {
            let Some((far, high, half)) = paths[m].beside(v, to, p.pts[k]) else {
                break;
            };
            let by = high - p.z[k];
            // A held node ahead takes up what is left.
            let room = by.abs() / PART;
            if far < half + p.half[k] + NEAR && held - d > room.min(held / 2.0) {
                z[k] = high;
                if by.abs() > most.1.abs() {
                    most = (k, by);
                }
                continue;
            }
            left = Some((d, by));
        }
        let (start, by) = left.unwrap_or_default();
        let over = (1.5 * by.abs() / PART).clamp(15.0, 150.0).min(held - start);
        let t = ((d - start) / over).clamp(0.0, 1.0);
        if t >= 1.0 {
            break;
        }
        z[k] = p.z[k] + by * (1.0 - t * t * (3.0 - 2.0 * t));
    }
    (z, most)
}

/// Returns the greatest change at each merge, with the place.
pub fn level(lines: &mut [Line], strands: &[Strand], nodes: usize) -> Vec<(DVec2, f64)> {
    let order: Vec<&Strand> = strands
        .iter()
        .filter(|s| {
            s.iter()
                .all(|&(e, _)| lines[e as usize].half > 0.0 && lines[e as usize].rank <= STREET)
        })
        .collect();
    let mut paths: Vec<Path> = order.iter().map(|s| Path::new(lines, s)).collect();
    let mut by: Vec<usize> = (0..paths.len()).collect();
    by.sort_by_key(|&i| paths[i].rank);
    let mut turn = vec![0; paths.len()];
    for (k, &i) in by.iter().enumerate() {
        turn[i] = k;
    }
    let mut at: Vec<Vec<(u32, u32)>> = vec![vec![]; nodes];
    for (i, p) in paths.iter().enumerate() {
        for &(n, v) in &p.nodes {
            at[n as usize].push((i as u32, v as u32));
        }
    }
    let mut out = vec![];
    let mut changed = vec![false; paths.len()];
    let end = |p: &Path, ahead: bool| match ahead {
        true => p.nodes[0],
        false => p.nodes[p.nodes.len() - 1],
    };
    // A road beside a surveyed ramp follows the ramp.
    for i in 0..paths.len() {
        for ahead in [true, false] {
            let (node, from) = end(&paths[i], ahead);
            let Some(way) = paths[i].away(from, ahead) else {
                continue;
            };
            if !paths[i].surveyed[from] {
                continue;
            }
            for &(m, v) in &at[node as usize] {
                let (m, v) = (m as usize, v as usize);
                for to in [true, false] {
                    let beside = paths[m].away(v, to).is_some_and(|d| d.dot(way) > 0.9);
                    if m == i || paths[m].surveyed[v] || !beside {
                        continue;
                    }
                    let (z, most) = follow(&paths, &at, (m, v, to), (i, from, ahead));
                    if most.1 != 0.0 {
                        out.push((paths[m].pts[most.0], most.1));
                        paths[m].z = z;
                        changed[m] = true;
                    }
                }
            }
        }
    }
    for i in by {
        for ahead in [true, false] {
            let p = &paths[i];
            let (node, from) = end(p, ahead);
            if p.surveyed[from] {
                continue;
            }
            let Some(way) = p.away(from, ahead) else {
                continue;
            };
            let master = at[node as usize]
                .iter()
                .filter(|&&(m, v)| {
                    let (m, v) = (m as usize, v as usize);
                    // Of equal roads, the one which goes on past the node leads.
                    let past = v > 0 && v + 1 < paths[m].pts.len();
                    turn[m] < turn[i] || m != i && past && paths[m].rank == p.rank
                })
                .flat_map(|&(m, v)| {
                    [
                        (m as usize, v as usize, true),
                        (m as usize, v as usize, false),
                    ]
                })
                .filter_map(|(m, v, to)| Some((paths[m].away(v, to)?.dot(way), m, v, to)))
                .max_by(|a, b| a.0.total_cmp(&b.0))
                .filter(|m| m.0 > 0.9);
            let Some((_, m, v, to)) = master else {
                continue;
            };
            let (z, most) = follow(&paths, &at, (i, from, ahead), (m, v, to));
            if most.1 != 0.0 {
                out.push((p.pts[most.0], most.1));
                paths[i].z = z;
                changed[i] = true;
            }
        }
    }
    let mut done = vec![false; lines.len()];
    let mut shift = vec![0.0; nodes];
    for ((strand, path), _) in order.iter().zip(paths).zip(changed).filter(|(_, c)| *c) {
        let mut base = 0;
        for &(e, forward) in *strand {
            let l = &mut lines[e as usize];
            let n = l.z.len();
            let old = [l.z[0], l.z[n - 1]];
            for i in 0..n {
                let k = if forward { i } else { n - 1 - i };
                l.z[k] = path.z[base + i];
            }
            shift[l.from as usize] = l.z[0] - old[0];
            shift[l.to as usize] = l.z[n - 1] - old[1];
            done[e as usize] = true;
            base += n - 1;
        }
    }
    // Driveways and paths follow.
    for (l, _) in lines.iter_mut().zip(done).filter(|(_, done)| !done) {
        let (a, b) = (shift[l.from as usize], shift[l.to as usize]);
        if a == 0.0 && b == 0.0 {
            continue;
        }
        let cum = geom::cumulative(&l.pts);
        let total = cum[cum.len() - 1].max(0.1);
        for (z, s) in l.z.iter_mut().zip(&cum) {
            let far = total.min(40.0);
            *z += a * (1.0 - s / far).max(0.0) + b * (1.0 - (total - s) / far).max(0.0);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(from: u32, to: u32, a: DVec2, b: DVec2, rank: u8, z: [f64; 2]) -> Line {
        let n = (a.distance(b) / 5.0).round() as usize;
        let t = |i: usize| i as f64 / n as f64;
        Line {
            from,
            to,
            pts: (0..=n).map(|i| a.lerp(b, t(i))).collect(),
            z: (0..=n).map(|i| z[0] + (z[1] - z[0]) * t(i)).collect(),
            rank,
            stiffness: 40.0,
            max_grade: 0.08,
            half: 6.0,
            bridge: false,
            tunnel: false,
            layer: 0,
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
    fn a_ramp_lies_level_with_the_lanes_it_touches() {
        let v = DVec2::new;
        let mut lines = vec![
            line(0, 1, v(-400.0, 0.0), v(0.0, 0.0), 0, [0.0, 0.0]),
            line(1, 2, v(0.0, 0.0), v(200.0, 0.0), 0, [0.0, 0.0]),
            // Touches the freeway for the last 125 m.
            line(3, 1, v(-400.0, -40.0), v(0.0, 0.0), 7, [16.0, 0.0]),
        ];
        let strands = vec![vec![(0, true), (1, true)], vec![(2, true)]];
        let found = level(&mut lines, &strands, 4);
        assert_eq!(found.len(), 1);
        let ramp = &lines[2];
        for (p, z) in ramp.pts.iter().zip(&ramp.z) {
            if p.y.abs() < 12.0 {
                assert!(z.abs() < 0.01, "{z} at {p}");
            }
        }
        assert_eq!(ramp.z[0], 16.0);
        assert!(lines[0].z.iter().all(|z| *z == 0.0));
        let steps = ramp.z.windows(2).map(|w| (w[1] - w[0]).abs() / 5.0);
        assert!(steps.fold(0.0, f64::max) < 0.1);
    }

    #[test]
    fn a_freeway_lies_level_with_a_surveyed_ramp() {
        let v = DVec2::new;
        let mut lines = vec![
            line(0, 1, v(-400.0, 0.0), v(0.0, 0.0), 0, [0.0, 0.0]),
            line(1, 2, v(0.0, 0.0), v(200.0, 0.0), 0, [0.0, 0.0]),
            line(3, 1, v(-400.0, -40.0), v(0.0, 0.0), 7, [8.0, 0.0]),
        ];
        lines[2].deck = lines[2].z.clone();
        let strands = vec![vec![(0, true), (1, true)], vec![(2, true)]];
        level(&mut lines, &strands, 4);
        assert_eq!(lines[2].z, lines[2].deck);
        let main = &lines[0];
        for (p, z) in main.pts.iter().zip(&main.z).filter(|(p, _)| p.x > -115.0) {
            assert!((z + p.x / 50.0).abs() < 0.05, "{z} at {p}");
        }
        assert_eq!(main.z[0], 0.0);
        assert!(lines[1].z.iter().all(|z| *z == 0.0));
    }
}
