//! Drivable elevation profiles for roads and tracks, solved together so that
//! bridges clear what they cross, and level crossings meet.

use std::collections::HashMap;

use glam::DVec2;
use rayon::prelude::*;
use rtd_core::world::RailKind;

use crate::dem::Raster;
use crate::ease;
use crate::geom::{self, Seg, SegIndex};
use crate::merges;
use crate::strands::Strand;

/// Ranks of ramps, and of the least important streets.
pub const RAMP: u8 = 7;
pub const STREET: u8 = 8;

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
    /// Half the width of a road's pavement, or 0.
    pub half: f64,
    pub bridge: bool,
    pub tunnel: bool,
    pub layer: i8,
    /// Height that a structure's surface needs above this line.
    pub headroom: f64,
    /// Inside a garage, where the levels stack closely.
    pub low: bool,
    /// In a cut or an unmarked underpass, which the terrain may lack.
    pub sunk: bool,
    /// Only for people on foot or on bicycles.
    pub walk: bool,
    pub track: Option<RailKind>,
    /// Samples beside a platform, or empty.
    pub platform: Vec<bool>,
    /// Samples where the terrain shows what stands over the line, or empty.
    pub covered: Vec<bool>,
    /// Surveyed heights, `NaN` where unknown, or empty.
    pub deck: Vec<f64>,
}

impl Line {
    /// Whether this line alone moves where the two cross.  Tracks stay level
    /// with each other at a station, so a path clears them.
    pub fn yields(&self, to: &Line) -> bool {
        self.walk && to.track.is_some()
    }
}

/// Holds a sample of a line near an elevation.
struct Pin {
    at: u32,
    z: f64,
    weight: f64,
}

const PIN: f64 = 5e3;
const SURVEYED: f64 = 2e4;
const FIXED: f64 = 1e7;
/// Height which a path with a surveyed floor needs below a street.
const SURVEYED_NEED: f64 = 2.8;
/// Meters from a structure within which the terrain counts less, and from a
/// tunnel for paths, whose way down the terrain leaves out.
const BLEND: (f64, f64) = (15.0, 40.0);
/// Stiffness which keeps one grade from end to end of a platform.
const STATION: f64 = 150.0;

/// A line, a segment, and a parameter along the segment.
type Point = (u32, u32, f64);

/// Two lines crossing in plan, `over` above `under`.
pub struct Crossing {
    pub over: (u32, u32, f64),
    pub under: (u32, u32, f64),
    pub need: f64,
    pub lift_over: f64,
}

pub struct Report {
    pub crossings: usize,
    /// Crossings short of their clearance by more than 0.3 m.
    pub short: Vec<Short>,
    pub steep: usize,
    /// Where a road came down or up to the one it joins, and by how much.
    pub merges: Vec<(DVec2, f64)>,
    /// Street samples at grade far from the terrain: line, place, and height.
    pub adrift: Vec<(u32, DVec2, f64)>,
}

pub struct Short {
    pub at: DVec2,
    pub gap: f64,
    /// Upper and lower lines, with their elevations.
    pub over: (u32, f64),
    pub under: (u32, f64),
    pub ground: f64,
}

/// Depth of a floor below the terrain, deep inside a tunnel.
const COVER: f64 = 6.3;
/// Meters from a portal before the floor reaches that depth.
const PORTAL: f64 = 25.0;

/// Floor elevations inside tunnels, away from the portals.
fn floors(lines: &[Line], nodes: usize, cross: &[Crossing], dem: &Raster) -> Vec<Vec<f64>> {
    // Under a deck, the terrain is the floor.
    let mut decked = vec![false; lines.len()];
    for c in cross {
        decked[c.under.0 as usize] |= lines[c.over.0 as usize].bridge;
    }
    let mut open = vec![false; nodes];
    let mut inside: Vec<Vec<u32>> = vec![vec![]; nodes];
    let mut tunnels = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        for n in [l.from, l.to] {
            if l.tunnel {
                inside[n as usize].push(i as u32);
            } else {
                open[n as usize] = true;
            }
        }
        if l.tunnel {
            tunnels.push(i as u32);
        }
    }
    let mut out = vec![vec![]; lines.len()];
    let mut seen = vec![false; lines.len()];
    let mut far = vec![f64::MAX; nodes];
    for &first in &tunnels {
        if seen[first as usize] {
            continue;
        }
        seen[first as usize] = true;
        let mut group = vec![first];
        let mut at = 0;
        while at < group.len() {
            let l = &lines[group[at] as usize];
            at += 1;
            for n in [l.from, l.to] {
                for &e in &inside[n as usize] {
                    if !std::mem::replace(&mut seen[e as usize], true) {
                        group.push(e);
                    }
                }
            }
        }
        let cum: Vec<Vec<f64>> = group
            .iter()
            .map(|&e| geom::cumulative(&lines[e as usize].pts))
            .collect();
        for &e in &group {
            for n in [lines[e as usize].from, lines[e as usize].to] {
                if open[n as usize] {
                    far[n as usize] = 0.0;
                }
            }
        }
        loop {
            let mut changed = false;
            for (&e, c) in group.iter().zip(&cum) {
                let (a, b) = (
                    lines[e as usize].from as usize,
                    lines[e as usize].to as usize,
                );
                let len = c[c.len() - 1];
                for (a, b) in [(a, b), (b, a)] {
                    if far[a] + len < far[b] {
                        far[b] = far[a] + len;
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let length = |all: bool| -> f64 {
            group
                .iter()
                .zip(&cum)
                .filter(|(e, _)| all || decked[**e as usize])
                .map(|(_, c)| c[c.len() - 1])
                .sum()
        };
        if length(false) > 0.4 * length(true) {
            continue;
        }
        let mut deep = Vec::new();
        for (&e, c) in group.iter().zip(&cum) {
            let l = &lines[e as usize];
            let len = c[c.len() - 1];
            out[e as usize] = l
                .pts
                .iter()
                .zip(c)
                .map(|(p, d)| {
                    let portal = (far[l.from as usize] + d).min(far[l.to as usize] + len - d);
                    if portal > PORTAL {
                        let z = dem.at(*p) - COVER;
                        deep.push((*p, z));
                        z
                    } else {
                        f64::NAN
                    }
                })
                .collect();
        }
        // A concourse has a level floor.
        if deep.is_empty() {
            continue;
        }
        let (lo, hi) = geom::bounds(deep.iter().map(|d| d.0));
        if lo.distance(hi) < 500.0 {
            let mut z: Vec<f64> = deep.iter().map(|d| d.1).collect();
            z.sort_by(f64::total_cmp);
            let mid = z[z.len() / 2];
            for &e in &group {
                for v in out[e as usize].iter_mut().filter(|v| !v.is_nan()) {
                    *v = mid;
                }
            }
        }
    }
    out
}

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
                    // Walkways meet the way below, unless either is a
                    // structure, whatever their layers say.
                    if o.walk && !o.bridge && !n.tunnel {
                        continue;
                    }
                    // Paths which cross tracks in a cut or at a gate carry a
                    // layer below the rails, too.
                    if n.walk && !n.tunnel && o.track.is_some() && !o.bridge {
                        continue;
                    }
                    // Structures move; the ground does not.
                    let lift_over = match (o.bridge, n.tunnel) {
                        _ if o.yields(n) => 1.0,
                        _ if n.yields(o) => 0.0,
                        // A garage's decks clear the track or street inside.
                        _ if o.low && !n.low => 1.0,
                        _ if n.sunk => 0.0,
                        (true, false) => 1.0,
                        (false, true) => 0.0,
                        _ => 0.5,
                    };
                    out.push(Crossing {
                        over,
                        under,
                        // Footbridges and garage floors are thinner than road
                        // bridges.
                        need: match (o.low, n.low) {
                            (true, true) => 3.2,
                            (true, false) => n.headroom - 0.7,
                            _ if o.walk => n.headroom - 0.6,
                            _ => n.headroom,
                        },
                        lift_over,
                    });
                }
            }
            out
        })
        .collect()
}

/// Sidewalks under a bridge which the map calls tunnels.  These lie on the
/// ground.
fn passages(lines: &[Line], cross: &[Crossing]) -> Vec<bool> {
    let mut decks = vec![[false; 2]; lines.len()];
    for c in cross {
        let bridge = lines[c.over.0 as usize].bridge;
        decks[c.under.0 as usize][usize::from(!bridge)] = true;
    }
    let ways = lines.iter().zip(&decks);
    ways.map(|(l, d)| l.walk && l.tunnel && *d == [true, false])
        .collect()
}

/// Drops crossings between ways which meet so close by that a vehicle could not
/// climb from one level to the other, e.g., where the lanes of a turn cross
/// beside an intersection.
fn drop_level(lines: &[Line], nodes: usize, cross: &mut Vec<Crossing>) {
    /// Meters needed to climb from under a bridge onto the bridge.
    const CLIMB: f64 = 55.0;
    let level = |l: &Line| !l.walk && !l.low;
    let lens: Vec<f64> = lines.iter().map(|l| geom::length(&l.pts)).collect();
    let mut at: Vec<Vec<u32>> = vec![vec![]; nodes];
    for (i, l) in lines.iter().enumerate().filter(|(_, l)| level(l)) {
        at[l.from as usize].push(i as u32);
        at[l.to as usize].push(i as u32);
    }
    // The nodes at both ends of a line, with the meters from a point there.
    let ends = |c: &(u32, u32, f64)| {
        let l = &lines[c.0 as usize];
        let k = c.1 as usize;
        let before = geom::length(&l.pts[..=k]) + l.pts[k].distance(l.pts[k + 1]) * c.2;
        [(l.from, before), (l.to, lens[c.0 as usize] - before)]
    };
    let near = |c: &Crossing| {
        let goal = ends(&c.under);
        let mut best: HashMap<u32, f64> = HashMap::new();
        let mut open: Vec<(u32, f64)> = ends(&c.over).to_vec();
        while let Some((n, d)) = open.pop() {
            if d > CLIMB || best.get(&n).is_some_and(|b| *b <= d) {
                continue;
            }
            if goal.iter().any(|g| g.0 == n && g.1 + d < CLIMB) {
                return true;
            }
            best.insert(n, d);
            for &e in &at[n as usize] {
                let l = &lines[e as usize];
                let next = if l.from == n { l.to } else { l.from };
                open.push((next, d + lens[e as usize]));
            }
        }
        false
    };
    let keep: Vec<bool> = cross
        .par_iter()
        .map(|c| {
            let both = [c.over.0, c.under.0].map(|l| &lines[l as usize]);
            !both.into_iter().all(level) || !near(c)
        })
        .collect();
    let mut keep = keep.into_iter();
    cross.retain(|_| keep.next().expect("one for each crossing"));
}

/// Points on other tracks of the same kind straight across from a sample, up to
/// the far side of a platform.
fn abreast(lines: &[Line], index: &SegIndex, i: usize, k: usize) -> Vec<Point> {
    const REACH: f64 = 16.0;
    let l = &lines[i];
    let p = l.pts[k];
    let (a, b) = (k.saturating_sub(1), (k + 1).min(l.pts.len() - 1));
    let dir = (l.pts[b] - l.pts[a]).normalize_or_zero();
    let mut sides = vec![0.0];
    let mut out = Vec::new();
    for s in index.locate(geom::around(p, REACH)) {
        let along = (s.b - s.a).normalize_or_zero().dot(dir).abs();
        if s.id as usize == i || lines[s.id as usize].track != l.track || along < 0.97 {
            continue;
        }
        let (_, t) = geom::seg_dist(p, s.a, s.b);
        let q = s.a.lerp(s.b, t) - p;
        let side = dir.perp_dot(q);
        // Ahead or behind, another piece of the same track follows.
        if q.dot(dir).abs() < 0.5
            && side.abs() < REACH
            && sides.iter().all(|o: &f64| (o - side).abs() > 2.0)
        {
            sides.push(side);
            out.push((s.id, s.i, t));
        }
    }
    out
}

/// Gives tracks side by side the same ground.  A hillside or a cut in the
/// terrain reaches from one track to the next, but the rails lie level.
fn level_across(lines: &[Line], index: &SegIndex, ground: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    let at_grade = |l: &Line| l.track.is_some() && !l.bridge && !l.tunnel;
    lines
        .par_iter()
        .enumerate()
        .map(|(i, l)| {
            if !at_grade(l) {
                return ground[i].clone();
            }
            let across = |k: usize| {
                let mut z = vec![ground[i][k]];
                for (o, j, t) in abreast(lines, index, i, k) {
                    if at_grade(&lines[o as usize]) {
                        let (g, j) = (&ground[o as usize], j as usize);
                        z.push(g[j] + (g[j + 1] - g[j]) * t);
                    }
                }
                z.iter().sum::<f64>() / z.len() as f64
            };
            (0..l.pts.len()).map(across).collect()
        })
        .collect()
}

/// Fills heights which are not numbers from those before and after.  `None` where
/// a line has no other.
fn bridged(l: &Line, mut z: Vec<f64>) -> Option<Vec<f64>> {
    let known: Vec<usize> = (0..z.len()).filter(|&i| !z[i].is_nan()).collect();
    if known.len() == z.len() {
        return Some(z);
    }
    let (first, last) = (*known.first()?, *known.last()?);
    let cum = geom::cumulative(&l.pts);
    for i in 0..z.len() {
        let next = known.partition_point(|&k| k < i);
        if known.get(next) == Some(&i) {
            continue;
        }
        let a = next.checked_sub(1).map_or(first, |k| known[k]);
        let b = known.get(next).copied().unwrap_or(last);
        let t = (cum[i] - cum[a]) / (cum[b] - cum[a]).max(1e-9);
        z[i] = if a == b {
            z[a]
        } else {
            z[a] + (z[b] - z[a]) * t
        };
    }
    Some(z)
}

/// `follow` ties samples of one line to a point along another, for tracks
/// laid in a street, and sidewalks on a road's bridge:
/// `(line, sample) -> (line, segment, parameter)`.
///
/// `ground` returns the height of the land under a road, or not a number where
/// that is unknown.
pub fn solve(
    dem: &Raster,
    ground: impl Fn(DVec2) -> f64 + Sync,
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
    let mut cross = crossings(lines, &index);
    drop_level(lines, nodes, &mut cross);
    // What passes under a surveyed deck fits there.
    cross.retain(|c| lines[c.over.0 as usize].deck.is_empty());
    let passage = passages(lines, &cross);
    for c in cross.iter_mut().filter(|c| passage[c.under.0 as usize]) {
        c.lift_over = 1.0;
    }
    for c in &mut cross {
        let under = &lines[c.under.0 as usize];
        if under.walk && !under.deck.is_empty() {
            c.need = c.need.min(SURVEYED_NEED);
        }
    }
    tracing::debug!("crossings {:?}", t0.elapsed());
    let ground: Vec<Vec<f64>> = lines
        .par_iter()
        .map(|l| {
            let z = l.pts.iter().map(|p| ground(*p)).collect();
            bridged(l, z).unwrap_or_else(|| l.pts.iter().map(|p| dem.at(*p)).collect())
        })
        .collect();
    let ground = level_across(lines, &index, ground);
    // Tracks at a station pull on each other, since each has bridges and
    // crossings of its own on the way there.
    let level: Vec<(u32, u32, Vec<Point>)> = lines
        .iter()
        .enumerate()
        .flat_map(|(i, l)| {
            let (lines, index) = (&*lines, &index);
            (0..l.platform.len())
                .filter(|&k| l.platform[k])
                .map(move |k| (i as u32, k as u32, abreast(lines, index, i, k)))
        })
        .filter(|l| !l.2.is_empty())
        .collect();
    drop(index);
    let floor = floors(lines, nodes, &cross, dem);
    let mut share: Vec<f64> = cross.iter().map(|c| c.lift_over).collect();
    let mut weight: Vec<Vec<f64>> = lines
        .par_iter()
        .zip(&passage)
        .map(|(l, passage)| {
            let w: f64 = match l {
                _ if *passage => 1.0,
                _ if l.bridge || l.tunnel => 1e-4,
                _ if l.sunk => 0.03,
                _ => 1.0,
            };
            let under = |k| l.covered.get(k) == Some(&true);
            (0..l.pts.len())
                .map(|k| if under(k) { w.min(1e-3) } else { w })
                .collect()
        })
        .collect();
    // Terrain beside a portal or an abutment blends both levels.
    let mut near_structure = vec![false; nodes];
    let mut underpass = vec![false; nodes];
    for l in lines.iter().filter(|l| l.bridge || l.tunnel) {
        for n in [l.from, l.to] {
            near_structure[n as usize] = true;
            underpass[n as usize] |= l.walk && l.tunnel;
        }
    }
    lines.par_iter().zip(&mut weight).for_each(|(l, w)| {
        if l.bridge || l.tunnel {
            return;
        }
        let cum = geom::cumulative(&l.pts);
        let total = cum[cum.len() - 1];
        for (i, w) in w.iter_mut().enumerate() {
            let mut share: f64 = 1.0;
            for (n, d) in [(l.from, cum[i]), (l.to, total - cum[i])] {
                if near_structure[n as usize] {
                    let down = l.walk && underpass[n as usize];
                    share = share.min(d / if down { BLEND.1 } else { BLEND.0 });
                }
            }
            *w *= share.max(0.05);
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
        let early = r <= RAMP || s.iter().any(|&(e, _)| crossed[e as usize]);
        by_rank[r as usize].push((s, early));
    }
    let mut pins: HashMap<u32, Vec<Pin>> = HashMap::new();
    let mut raised = vec![[f64::NAN; 2]; cross.len()];
    let mut grip = vec![PIN; cross.len()];

    let run = |lines: &mut [Line],
               weight: &[Vec<f64>],
               pins: &HashMap<u32, Vec<Pin>>,
               node_pins: &HashMap<u32, f64>,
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
                            &floor,
                            weight,
                            pins,
                            node_pins,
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
    const ROUNDS: usize = 8;
    // Meters that clearance may move a line; a street at grade stays near the
    // terrain however the levels of a garage beside it are stacked.
    let reach = |l: &Line| match l {
        _ if l.bridge || l.tunnel || l.layer != 0 => 30.0,
        _ if l.sunk => 12.0,
        // Freeways pass under streets in cuts, which older surveys lack.
        _ if l.rank == 0 => 7.0,
        _ if l.rank <= STREET => 2.5,
        _ => 4.0,
    };
    let mut node_reach = vec![3.0; nodes];
    for l in lines.iter().filter(|l| reach(l) > 10.0) {
        node_reach[l.from as usize] = 12.0;
        node_reach[l.to as usize] = 12.0;
    }
    // A garage's ramp does not pull the street at its door along.
    let mut street = vec![u8::MAX; nodes];
    for l in lines.iter().filter(|l| reach(l) < 10.0) {
        for n in [l.from, l.to] {
            street[n as usize] = street[n as usize].min(l.rank);
        }
    }
    let node_reach = |n: u32, l: &Line| match street[n as usize] {
        r if r <= STREET && r < l.rank => 1.0,
        _ => node_reach[n as usize],
    };
    let mut base: Vec<[f64; 2]> = vec![];
    let mut node_pins: HashMap<u32, f64> = HashMap::new();
    for round in 0..ROUNDS {
        run(lines, &weight, &pins, &node_pins, round + 1 == ROUNDS);
        tracing::debug!("round {round} {:?}", t0.elapsed());
        if round + 1 == ROUNDS {
            break;
        }
        if round == 0 {
            base = cross
                .iter()
                .map(|c| [z_at(lines, c.over), z_at(lines, c.under)])
                .collect();
        }
        for ((((c, r), share), base), grip) in cross
            .iter()
            .zip(&mut raised)
            .zip(&mut share)
            .zip(&base)
            .zip(&mut grip)
        {
            let (zo, zu) = (z_at(lines, c.over), z_at(lines, c.under));
            let gap = c.need - (zo - zu);
            if gap > 0.02 || !r[0].is_nan() {
                // Lets go of a line which other crossings hold high enough.
                *grip = match gap {
                    g if g > 0.0 => PIN,
                    g if g < -0.1 && round < ROUNDS - 4 => *grip * 0.1,
                    _ => *grip,
                };
                let gap = gap.max(-3.0);
                let (o, u) = (&lines[c.over.0 as usize], &lines[c.under.0 as usize]);
                let yields = o.yields(u) || u.yields(o);
                let (o, u) = (reach(o), reach(u));
                if gap > 0.2 && !r[0].is_nan() {
                    // A line held by its neighbors leaves the rest to the
                    // other line, and to the nodes that hold them.
                    if zo < r[0] - 0.2 {
                        if !yields {
                            *share = (*share - 0.25).max(0.25);
                        }
                        push_ends(
                            lines,
                            &ground,
                            &node_reach,
                            c.over,
                            gap * 0.7,
                            &mut node_pins,
                        );
                    }
                    if zu > r[1] + 0.2 {
                        if !yields {
                            *share = (*share + 0.25).min(1.0);
                        }
                        push_ends(
                            lines,
                            &ground,
                            &node_reach,
                            c.under,
                            -gap * 0.7,
                            &mut node_pins,
                        );
                    }
                }
                r[0] = (zo + gap * *share * 1.05).clamp(base[0] - o, base[0] + o);
                r[1] = (zu - gap * (1.0 - *share) * 1.05).clamp(base[1] - u, base[1] + u);
            }
        }
        pins.clear();
        for (((c, r), share), &weight) in cross.iter().zip(&raised).zip(&share).zip(&grip) {
            if r[0].is_nan() {
                continue;
            }
            for ((e, k, t), z, share) in [(c.over, r[0], *share), (c.under, r[1], 1.0 - *share)] {
                if share > 0.0 {
                    let k = if t < 0.5 { k } else { k + 1 };
                    pins.entry(e).or_default().push(Pin { at: k, z, weight });
                }
            }
        }
        for (e, k, others) in &level {
            let own = lines[*e as usize].z[*k as usize];
            let sum = own + others.iter().map(|o| z_at(lines, *o)).sum::<f64>();
            pins.entry(*e).or_default().push(Pin {
                at: *k,
                z: sum / (1 + others.len()) as f64,
                weight: 20.0,
            });
        }
        relax_steep(lines, &mut weight);
    }

    let mut held: Vec<bool> = lines.iter().map(|l| !l.deck.is_empty()).collect();
    for ((line, _), (street, _, _)) in follow {
        held[*line as usize] = true;
        held[*street as usize] |= !lines[*line as usize].walk;
    }
    let merges = merges::level(lines, strands, nodes);
    ease::ease(lines, strands, nodes, &cross, &ground, &held);
    merges::level(lines, strands, nodes);
    tracing::debug!("eased {:?}", t0.elapsed());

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
            let (zo, zu) = (z_at(lines, c.over), z_at(lines, c.under));
            let gap = c.need - (zo - zu);
            let (e, k, t) = c.over;
            let p = &lines[e as usize].pts;
            let at = p[k as usize].lerp(p[k as usize + 1], t);
            (gap > 0.3).then(|| Short {
                at,
                gap,
                over: (e, zo),
                under: (c.under.0, zu),
                ground: dem.at(at),
            })
        })
        .collect();
    let adrift = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.bridge && !l.tunnel && l.rank <= STREET)
        .filter_map(|(i, l)| {
            let (k, d) = (0..l.z.len())
                .map(|k| (k, l.z[k] - ground[i][k]))
                .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
            (d.abs() > 5.0).then(|| (i as u32, l.pts[k], d))
        })
        .collect();
    Report {
        adrift,
        crossings: cross.len(),
        short,
        steep,
        merges,
    }
}

/// Moves the nodes near a crossing which hold a line out of clearance.
fn push_ends(
    lines: &[Line],
    ground: &[Vec<f64>],
    reach: &impl Fn(u32, &Line) -> f64,
    (e, k, t): (u32, u32, f64),
    by: f64,
    node_pins: &mut HashMap<u32, f64>,
) {
    let l = &lines[e as usize];
    let cum = geom::cumulative(&l.pts);
    let at = cum[k as usize] + (cum[k as usize + 1] - cum[k as usize]) * t;
    let last = l.z.len() - 1;
    let g = &ground[e as usize];
    for (n, d, z, g) in [
        (l.from, at, l.z[0], g[0]),
        (l.to, cum[last] - at, l.z[last], g[last]),
    ] {
        if d < 60.0 {
            let r = reach(n, l);
            let target = (z + by * (1.0 - d / 80.0)).clamp(g - r, g + r);
            let v = node_pins.entry(n).or_insert(target);
            *v = if by > 0.0 {
                v.max(target)
            } else {
                v.min(target)
            };
        }
    }
}

/// Trusts the terrain less where following it needs too steep a grade.
fn relax_steep(lines: &[Line], weight: &mut [Vec<f64>]) {
    lines.par_iter().zip(weight).for_each(|(l, w)| {
        if l.z.is_empty() || l.bridge || l.tunnel {
            return;
        }
        // Weaker than this, a street floats off the terrain altogether.
        let floor = 0.03;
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
                *w = (*w * 0.4).max(floor);
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn solve_strand(
    strand: &Strand,
    lines: &[Line],
    ground: &[Vec<f64>],
    floor: &[Vec<f64>],
    weight: &[Vec<f64>],
    pins: &HashMap<u32, Vec<Pin>>,
    node_pins: &HashMap<u32, f64>,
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
            let tie = follow.get(&(e, o as u32));
            if let Some(&(m, seg, u)) = tie {
                let z = &lines[m as usize].z;
                if !z.is_empty() {
                    target = z[seg as usize] + (z[seg as usize + 1] - z[seg as usize]) * u;
                    wt = 50.0 * span;
                }
            }
            // The road's deck clears what passes below.
            let clear = l.walk && tie.is_some();
            if let Some(z) = floor[e as usize].get(o).filter(|z| !z.is_nan() && !clear) {
                target = *z;
                wt = 0.05 * span;
            }
            if let Some(z) = l.deck.get(o).filter(|z| !z.is_nan()) {
                (target, wt) = (*z, SURVEYED);
            }
            let stiff = match l.platform.get(o) {
                Some(true) => STATION.powi(4),
                _ => l.stiffness.powi(4),
            };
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
            for pin in p {
                let i = pin.at as usize;
                let j = base + if fwd { i } else { count - 1 - i };
                if pin.weight > w[j] {
                    (t[j], w[j]) = (pin.z, pin.weight);
                }
            }
        }
        let (a, b) = if fwd { (l.from, l.to) } else { (l.to, l.from) };
        hold.push((base, a));
        hold.push((base + count - 1, b));
    }
    for (j, node) in hold {
        let fixed = node_z[node as usize];
        if !fixed.is_nan() {
            (t[j], w[j]) = (fixed, FIXED);
        } else if firm && !soft[node as usize].is_nan() {
            (t[j], w[j]) = (soft[node as usize], FIXED);
        } else if let Some(z) = node_pins.get(&node) {
            (t[j], w[j]) = (*z, PIN);
        }
    }
    if s.len() < 3 {
        return t;
    }
    // Where fixed nodes demand too steep a grade, the line kinks; a curve would
    // overshoot far beyond them.
    let max_grade = strand
        .iter()
        .map(|&(e, _)| lines[e as usize].max_grade)
        .fold(f64::MAX, f64::min);
    let mut last: Option<usize> = None;
    for j in (0..s.len()).filter(|&j| w[j] >= FIXED) {
        if let Some(i) = last
            && (t[j] - t[i]).abs() > 1.3 * max_grade * (s[j] - s[i]) + 0.05
        {
            k[i..=j].iter_mut().for_each(|k| *k *= 1e-5);
        }
        last = Some(j);
    }
    geom::smooth(&s, &t, &w, &k)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(from: u32, to: u32, a: DVec2, b: DVec2, bridge: bool) -> Line {
        let n = (a.distance(b) / 8.0).ceil() as usize;
        Line {
            from,
            to,
            pts: (0..=n).map(|i| a.lerp(b, i as f64 / n as f64)).collect(),
            z: vec![],
            rank: 6,
            stiffness: 35.0,
            max_grade: 0.08,
            half: 0.0,
            bridge,
            tunnel: false,
            layer: i8::from(bridge),
            headroom: 6.3,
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
    fn bridge_rises_over_a_street_which_stays_on_the_terrain() {
        let dem = Raster {
            min: glam::IVec2::splat(-100),
            width: 201,
            height: 201,
            cell: 8.0,
            z: vec![1600.0; 201 * 201],
        };
        let x = |x: f64| DVec2::new(x, 0.0);
        let mut lines = vec![
            line(0, 1, x(-600.0), x(-40.0), false),
            line(1, 2, x(-40.0), x(40.0), true),
            line(2, 3, x(40.0), x(600.0), false),
            line(4, 5, DVec2::new(1.0, -301.0), DVec2::new(1.0, 300.0), false),
        ];
        let strands = vec![vec![(0, true), (1, true), (2, true)], vec![(3, true)]];
        let r = solve(
            &dem,
            |p| dem.at(p),
            &mut lines,
            &strands,
            6,
            &HashMap::new(),
        );
        assert_eq!((r.crossings, r.short.len(), r.steep), (1, 0, 0));
        let far = |z: &f64| (z - 1600.0).abs();
        assert!(lines[3].z.iter().map(far).fold(0.0, f64::max) < 0.2);
        assert!(far(&lines[0].z[0]) < 0.5 && far(&lines[2].z[70]) < 0.5);
    }
}
