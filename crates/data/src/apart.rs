//! Moves ways apart where the map draws them so close that they would overlap:
//! the two halves of a divided street, e.g., where both pinch toward an
//! intersection, and footways beside a road.

use std::collections::{BTreeSet, HashMap};

use glam::DVec2;
use rayon::prelude::*;
use rtd_core::world::*;
use rtd_world::surface::ribbon::{Drift, FAST, travel};

use crate::geom::{self, SegIndex};
use crate::roads::{Edge, Roads, RoadsExt};

/// Meters between points where a half is measured.
const STEP: f64 = 5.0;
/// Meters between the lanes of the halves.
const GAP: f64 = 0.3;
/// Farthest that a half moves, in meters.
const MOST: f64 = 4.0;
/// Farthest that a road of a freeway, or a footway, moves off the road beside it.
const FREE: f64 = 6.0;
/// Meters between a road's lanes and a footway beside them.
const CURB: f64 = 0.3;
/// The same on a bridge, where the parapet stands between them.
const PARAPET: f64 = 0.75;
/// A part of a footway which would have to move farther was not meant to lie
/// beside the road.
const FAR: f64 = 5.0;
/// Meters over which a half goes back to a node which stays.
const TAPER: f64 = 18.0;
/// Times that footways move off the pavement.
const PASSES: usize = 3;
/// Sideways meters which an edge may gain per meter of length, so that short
/// edges at an intersection do not turn or fold.
const SKEW: f64 = 0.25;

fn moving(k: LaneKind) -> bool {
    matches!(k, LaneKind::Drive | LaneKind::Bus | LaneKind::Express)
}

/// Whether an edge may be half of a divided street.
fn half(e: &Edge) -> bool {
    let a = &e.attr;
    let mut lanes = a.lanes.iter().filter(|l| moving(l.kind));
    a.class < RoadClass::Service && a.from != a.to && lanes.all(|l| l.forward)
}

/// Meters from the centerline to the left side of the first lane which moves.
fn reach(e: &Edge) -> f64 {
    let still = e.attr.lanes.iter().take_while(|l| !moving(l.kind));
    e.attr.width() as f64 / 2.0 - still.map(|l| l.width as f64).sum::<f64>()
}

/// Asks for a value at even steps along an edge.
fn along(e: &Edge, f: impl Fn(DVec2, DVec2) -> f64) -> Vec<f64> {
    let cum = geom::cumulative(&e.pts);
    let total = cum[cum.len() - 1];
    let n = (total / STEP).ceil().max(1.0) as usize;
    let at = |k: usize| geom::point_at(&e.pts, &cum, total * k as f64 / n as f64);
    (0..=n).map(at).map(|(p, d)| f(p, d)).collect()
}

/// Holds the greatest nearby, and then smooths, so that lanes do not weave.
fn smooth(raw: &[f64]) -> Vec<f64> {
    let over = |v: &[f64], f: &dyn Fn(&[f64]) -> f64| -> Vec<f64> {
        (0..v.len())
            .map(|k| f(&v[k.saturating_sub(3)..(k + 4).min(v.len())]))
            .collect()
    };
    let held = over(raw, &|w| w.iter().copied().fold(0.0, f64::max));
    over(&held, &|w| w.iter().sum::<f64>() / w.len() as f64)
}

/// Meters to move half of a divided street right at even steps.
fn wanted(edges: &[Edge], index: &SegIndex, i: usize) -> Vec<f64> {
    let e = &edges[i];
    let raw = along(e, |p, d| {
        let near = index.locate(geom::around(p, 32.0)).filter_map(|s| {
            let o = &edges[s.id as usize];
            let way = (s.b - s.a).normalize_or_zero();
            if s.id as usize == i || way.dot(d) > -0.9 || o.attr.layer != e.attr.layer {
                return None;
            }
            // Beside `p`, not ahead or behind.
            let t = (p - s.a).dot(way);
            if !(-1.0..=s.a.distance(s.b) + 1.0).contains(&t) {
                return None;
            }
            let side = (s.a + way * t - p).dot(geom::left(d));
            let least = if o.attr.name == e.attr.name {
                -4.0
            } else {
                0.5
            };
            let short = reach(e) + reach(o) + GAP - side;
            (side > least && short > 0.0).then_some(short / 2.0)
        });
        near.fold(0.0, f64::max).min(MOST)
    });
    smooth(&raw)
}

/// Whether an edge is a road of a freeway or highway, ramps aside.
fn main_road(a: &RoadEdge) -> bool {
    let mut lanes = a.lanes.iter().filter(|l| travel(l.kind));
    a.speed_limit > FAST
        && a.class <= RoadClass::Trunk
        && !a.link
        && a.from != a.to
        && lanes.next().is_some()
        && lanes.all(|l| l.forward)
}

/// Where the lanes of a road lie, in meters right of the centerline.
fn span(a: &RoadEdge, drift: &Drift, s: f64) -> (f64, f64) {
    let edge = |i: usize, half: f64| {
        (a.lane_offset(i) + a.lanes[i].width * half as f32) as f64 + drift.lane(i, s)
    };
    let mut lanes = (0..a.lanes.len()).filter(|&i| travel(a.lanes[i].kind));
    let first = lanes.next().unwrap_or(0);
    (
        edge(first, -0.5),
        edge(lanes.next_back().unwrap_or(first), 0.5),
    )
}

/// Meters to move a road right at even steps, away from a road beside it with
/// more lanes in the same direction.
fn beside(edges: &[Edge], index: &SegIndex, drifts: &HashMap<u32, Drift>, i: usize) -> Vec<f64> {
    /// Meters over which roads which part at a node start to move.
    const FORK: f64 = 60.0;
    let e = &edges[i];
    let count = |e: &Edge| e.attr.lanes.iter().filter(|l| travel(l.kind)).count();
    let mine = count(e);
    let cum = geom::cumulative(&e.pts);
    let total = cum[cum.len() - 1];
    let n = (total / STEP).ceil().max(1.0) as usize;
    let at = |k: usize| total * k as f64 / n as f64;
    let mut near: BTreeSet<u32> = BTreeSet::new();
    for k in 0..=n {
        let p = geom::point_at(&e.pts, &cum, at(k)).0;
        near.extend(index.locate(geom::around(p, 30.0)).map(|s| s.id));
    }
    let mut out = vec![0.0_f64; n + 1];
    for id in near {
        let o = &edges[id as usize];
        let in_line = o.attr.from == e.attr.to || o.attr.to == e.attr.from;
        let theirs = count(o);
        if id as usize == i || in_line || theirs < mine || o.attr.layer != e.attr.layer {
            continue;
        }
        let along = geom::cumulative(&o.pts);
        // Where the other road runs beside each step, and how far left.
        let sides: Vec<Option<(f64, f64)>> = (0..=n)
            .map(|k| {
                let (p, d) = geom::point_at(&e.pts, &cum, at(k));
                let segs = o.pts.windows(2).zip(&along);
                let best = segs.map(|(w, s)| {
                    let (far, t) = geom::seg_dist(p, w[0], w[1]);
                    (
                        far,
                        s + t * w[0].distance(w[1]),
                        w[1] - w[0],
                        w[0].lerp(w[1], t),
                    )
                });
                let (far, s, way, q) = best.min_by(|a, b| a.0.total_cmp(&b.0))?;
                let ahead = (q - p).dot(d).abs();
                let same = way.normalize_or_zero().dot(d) > 0.95;
                (far < 30.0 && ahead < 1.0 && same).then(|| (s, (q - p).dot(geom::left(d))))
            })
            .collect();
        let sum: f64 = sides.iter().flatten().map(|s| s.1).sum();
        let sign = if sum > 0.0 { 1.0 } else { -1.0 };
        let raw: Vec<f64> = sides
            .iter()
            .enumerate()
            .map(|(k, side)| {
                let Some((s, side)) = *side else { return 0.0 };
                let (a, b) = (
                    span(&e.attr, &drifts[&(i as u32)], at(k)),
                    span(&o.attr, &drifts[&id], s),
                );
                // The other road lies left or right of this one.
                let over = if sign > 0.0 {
                    (b.1 - side) - a.0
                } else {
                    a.1 - (b.0 - side)
                };
                let over = (over + GAP).clamp(0.0, FREE);
                if theirs == mine { over / 2.0 } else { over }
            })
            .collect();
        let held = smooth(&raw);
        for (k, by) in held.into_iter().enumerate() {
            let fork = |shared: bool, d: f64| if shared { ease(d / FORK) } else { 1.0 };
            let by = by
                * fork(o.attr.from == e.attr.from, at(k))
                * fork(o.attr.to == e.attr.to, total - at(k));
            if by > out[k].abs() {
                out[k] = by * sign;
            }
        }
    }
    out
}

fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Moves the roads of freeways apart where they run beside each other in one
/// direction, e.g., an express lane which leaves the others.  `graph` holds the
/// same roads.  Returns how many edges moved more than half a meter.
pub fn part_lanes(r: &mut Roads, graph: &RoadGraph) -> usize {
    let mains: Vec<bool> = r.edges.iter().map(|e| main_road(&e.attr)).collect();
    let drifts: HashMap<u32, Drift> = (0..r.edges.len() as u32)
        .filter(|&i| mains[i as usize])
        .map(|i| (i, Drift::new(graph, EdgeIx(i))))
        .collect();
    let lines = r.edges.iter().enumerate().filter(|(i, _)| mains[*i]);
    let index = geom::index(lines.map(|(i, e)| (i as u32, &e.pts[..])));
    shift(r, &mains, |edges, i| beside(edges, &index, &drifts, i))
}

/// The move which best agrees with every half at a node, each as the way to
/// the right and the meters wanted.
fn agree(halves: &[(DVec2, f64)]) -> DVec2 {
    // Least squares, with a slight pull toward no move.
    let (mut a, mut b, mut c, mut v) = (0.05, 0.0, 0.05, DVec2::ZERO);
    for (r, m) in halves {
        a += r.x * r.x;
        b += r.x * r.y;
        c += r.y * r.y;
        v += *r * *m;
    }
    let det = a * c - b * b;
    (DVec2::new(c * v.x - b * v.y, a * v.y - b * v.x) / det).clamp_length_max(FREE)
}

/// Meters from a footway to the pavement's edge of the road beside, at even
/// steps: positive where the road lies to the left, and 0 off the pavement.
fn on_road(edges: &[Edge], index: &SegIndex, i: usize) -> Vec<f64> {
    let e = &edges[i];
    let half = e.attr.width() as f64 / 2.0;
    let room = if e.attr.bridge { PARAPET } else { CURB };
    along(e, |p, d| {
        let near = index.locate(geom::around(p, 20.0)).filter_map(|s| {
            let o = &edges[s.id as usize].attr;
            let way = (s.b - s.a).normalize_or_zero();
            let level =
                (o.layer, o.bridge, o.tunnel) == (e.attr.layer, e.attr.bridge, e.attr.tunnel);
            let t = (p - s.a).dot(way);
            if !level || way.dot(d).abs() < 0.9 || !(-1.0..=s.a.distance(s.b) + 1.0).contains(&t) {
                return None;
            }
            let side = (s.a + way * t - p).dot(geom::left(d));
            let short = o.width() as f64 / 2.0 + half + room - side.abs();
            (short > 0.0).then_some(short.copysign(side))
        });
        near.max_by(|a, b| a.abs().total_cmp(&b.abs()))
            .unwrap_or(0.0)
    })
}

/// Meters to move right at even steps along a footway which is mapped on the
/// pavement beside it.
fn off_road(edges: &[Edge], index: &SegIndex, i: usize) -> Vec<f64> {
    let mut raw = on_road(edges, index, i);
    for part in raw.chunk_by_mut(|a, b| a * b > 0.0) {
        if part.iter().any(|m| m.abs() > FAR) {
            part.fill(0.0);
        }
    }
    let side = |sign: f64| smooth(&raw.iter().map(|m| (m * sign).max(0.0)).collect::<Vec<_>>());
    side(1.0)
        .iter()
        .zip(side(-1.0))
        .map(|(l, r)| l - r)
        .collect()
}

fn roadway(r: &Roads) -> SegIndex {
    let road = |e: &Edge| e.attr.class.street() || e.attr.class == RoadClass::Busway;
    let lines = r.edges.iter().enumerate().filter(|(_, e)| road(e));
    geom::index(lines.map(|(i, e)| (i as u32, &e.pts[..])))
}

/// Moves footways, and other paths on bridges, off the pavement of the road
/// beside them.  Returns how many moved more than half a meter.
pub fn clear_walks(r: &mut Roads) -> usize {
    let index = roadway(r);
    let walk = |e: &Edge| {
        let a = &e.attr;
        a.class == RoadClass::Footway || a.bridge && a.class == RoadClass::Cycleway
    };
    let walks: Vec<bool> = r.edges.iter().map(walk).collect();
    // Nodes which stay hold short pieces back, so each pass gains a part.
    let passes = (0..PASSES).map(|_| shift(r, &walks, |edges, i| off_road(edges, &index, i)));
    passes.max().unwrap_or(0)
}

/// Returns how many edges moved more than half a meter.
pub fn part(r: &mut Roads) -> usize {
    let halves: Vec<bool> = r.edges.iter().map(half).collect();
    let lines = r.edges.iter().enumerate().filter(|(i, _)| halves[*i]);
    let index = geom::index(lines.map(|(i, e)| (i as u32, &e.pts[..])));
    shift(r, &halves, |edges, i| wanted(edges, &index, i))
}

/// Brings the moves of nodes joined by a short edge together.  Nodes which are
/// held stay.
fn join(edges: &[Edge], held: &[bool], moves: &mut [DVec2]) {
    let short: Vec<(usize, usize, f64)> = edges
        .iter()
        .map(|e| {
            let len = e.pts[0].distance(e.pts[e.pts.len() - 1]);
            (e.attr.from.ix(), e.attr.to.ix(), len * SKEW)
        })
        .filter(|&(a, b, most)| a != b && most < 2.0 * MOST)
        .collect();
    for _ in 0..40 {
        let mut worst: f64 = 0.0;
        for &(a, b, most) in &short {
            let apart = moves[b] - moves[a];
            let over = apart.length() - most;
            if over <= 0.01 {
                continue;
            }
            let fix = apart.normalize() * over;
            match (held[a], held[b]) {
                (true, true) => continue,
                (true, false) => moves[b] -= fix,
                (false, true) => moves[a] += fix,
                (false, false) => {
                    moves[a] += fix / 2.0;
                    moves[b] -= fix / 2.0;
                }
            }
            worst = worst.max(over);
        }
        if worst < 0.05 {
            break;
        }
    }
}

/// Moves edges to the right by the meters that `want` returns at even steps,
/// together with the ends of whatever meets them.
fn shift(
    r: &mut Roads,
    movers: &[bool],
    want: impl Fn(&[Edge], usize) -> Vec<f64> + Sync,
) -> usize {
    let shifts: Vec<Vec<f64>> = (0..r.edges.len())
        .into_par_iter()
        .map(|i| {
            let shift = if movers[i] { want(&r.edges, i) } else { vec![] };
            let any = shift.iter().any(|s| s.abs() > 0.05);
            if any { shift } else { vec![] }
        })
        .collect();
    let mut ends: Vec<Vec<(DVec2, f64)>> = vec![vec![]; r.nodes.len()];
    for (i, e) in r.edges.iter().enumerate().filter(|(i, _)| movers[*i]) {
        let n = e.pts.len();
        let right = |a: DVec2, b: DVec2| -geom::left((b - a).normalize_or_zero());
        let at = |k: Option<&f64>| k.copied().unwrap_or(0.0);
        let (first, last) = (right(e.pts[0], e.pts[1]), right(e.pts[n - 2], e.pts[n - 1]));
        ends[e.attr.from.ix()].push((first, at(shifts[i].first())));
        ends[e.attr.to.ix()].push((last, at(shifts[i].last())));
    }
    // Roads stay where a footway crosses.
    let drivable = |e: &u32| r.edges[*e as usize].attr.class < RoadClass::Pedestrian;
    let walks = movers
        .iter()
        .zip(&r.edges)
        .any(|(m, e)| *m && e.attr.class == RoadClass::Footway);
    let held: Vec<bool> = r
        .nodes
        .iter()
        .map(|n| walks && n.edges.iter().any(drivable))
        .collect();
    let mut moves: Vec<DVec2> = ends
        .iter()
        .zip(&held)
        .map(|(h, held)| if *held { DVec2::ZERO } else { agree(h) })
        .collect();
    join(&r.edges, &held, &mut moves);
    let new: Vec<Option<Vec<DVec2>>> = r
        .edges
        .par_iter()
        .zip(&shifts)
        .map(|(e, shift)| {
            let (a, b) = (moves[e.attr.from.ix()], moves[e.attr.to.ix()]);
            if shift.is_empty() && a.length() < 0.01 && b.length() < 0.01 {
                return None;
            }
            let cum = geom::cumulative(&e.pts);
            let total = cum[cum.len() - 1].max(1e-6);
            let mut stations = cum.clone();
            let steps = (total / STEP).ceil().max(1.0) as usize;
            let even = (1..steps).map(|k| total * k as f64 / steps as f64);
            let near = if walks { STEP / 2.0 } else { 1.0 };
            stations.extend(even.filter(|s| cum.iter().all(|c| (c - s).abs() > near)));
            stations.sort_by(f64::total_cmp);
            let taper = TAPER.min(total / 2.0).max(0.1);
            // A short edge follows the nodes.
            let free = (total / (2.0 * TAPER)).min(1.0);
            let ease = |s: f64| {
                let t = (1.0 - s / taper).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            };
            let line = stations.iter().map(|&s| {
                let (p, d) = geom::point_at(&e.pts, &cum, s);
                let k = s / total * (shift.len().max(2) - 1) as f64;
                let own = match shift.len() {
                    0 => 0.0,
                    n => {
                        let i = (k as usize).min(n - 2);
                        shift[i] + (shift[i + 1] - shift[i]) * (k - i as f64)
                    }
                };
                let (x, y) = (ease(s), ease(total - s));
                let mid = -geom::left(d) * own * free + a.lerp(b, s / total) * (1.0 - free);
                p + a * x + b * y + mid * (1.0 - x - y).max(0.0)
            });
            Some(line.collect())
        })
        .collect();
    let mut count = 0;
    for ((e, pts), shift) in r.edges.iter_mut().zip(new).zip(&shifts) {
        if let Some(pts) = pts {
            let far = shift.iter().any(|s| s.abs() > 0.5);
            count += far as usize;
            e.pts = pts;
        }
    }
    for (n, m) in r.nodes.iter_mut().zip(&moves) {
        n.p += *m;
    }
    for j in &mut r.junctions {
        let all: DVec2 = j.nodes.iter().map(|n| moves[n.ix()]).sum();
        let mean = all / j.nodes.len().max(1) as f64;
        j.center[0] += mean.x as f32;
        j.center[1] += mean.y as f32;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_agree_on_a_move() {
        let (x, y) = (DVec2::X, DVec2::Y);
        // The far end of both halves of a street stays.
        assert!(agree(&[(x, 2.0), (-x, 2.0)]).length() < 1e-6);
        // Halves of two streets which cross both get their way.
        let both = agree(&[(x, 2.0), (x, 2.0), (y, 1.0), (y, 1.0)]);
        assert!((both - DVec2::new(2.0, 1.0)).length() < 0.1);
    }
}
