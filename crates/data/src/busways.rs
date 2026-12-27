//! Center-running bus lanes: joins their two directions at the median, and
//! gives Colfax's stations a platform between the bus lane and the other lanes.

use std::collections::HashMap;

use glam::DVec2;
use rtd_core::world::*;
use rtd_world::surface::ribbon::{self, Drift};

use crate::geom::{self, Seg};
use crate::roads::{Edge, Node, Roads};

/// LYNX stations on East Colfax, measured from project photos: a platform
/// beside a 3.5 m bus lane, which ends at a crosswalk.
const PLATFORM: f32 = 3.2;
const LENGTH: f64 = 45.0;
const BUS_LANE: f32 = 3.5;
/// Meters between the platform and the middle of the crosswalk.
const CROSSWALK: f64 = 3.0;
/// Meters over which the other lanes swing around a platform.
const TAPER: f64 = 10.0;

/// One direction of a street with a bus lane beside the median.
pub fn center_running(a: &RoadEdge) -> bool {
    let beside = |l: &&Lane| !matches!(l.kind, LaneKind::Median | LaneKind::Shoulder);
    let mut lanes = a.lanes.iter().filter(beside);
    a.class != RoadClass::Busway
        && a.lanes.iter().all(|l| l.forward)
        && lanes.next().is_some_and(|l| l.kind == LaneKind::Bus)
        && lanes.next().is_some_and(|l| l.kind == LaneKind::Drive)
}

/// Whether a platform stands to the right of the bus lane.
pub fn platform(a: &RoadEdge) -> bool {
    center_running(a) && a.lanes.get(1).is_some_and(|l| l.kind == LaneKind::Median)
}

fn direction(p: &[DVec2], i: usize) -> DVec2 {
    (p[(i + 1).min(p.len() - 1)] - p[i.saturating_sub(1)]).normalize_or(DVec2::X)
}

/// Moves each direction sideways until the bus lanes touch.
fn join(roads: &mut Roads) {
    // 16th Street lost its median in the rebuild finished in 2025.
    let rebuilt = |a: &RoadEdge| {
        a.class == RoadClass::Busway
            && a.lanes.len() == 1
            && a.name
                .is_some_and(|n| roads.names[n as usize] == "16th Street")
    };
    let ours: Vec<u32> = (0..roads.edges.len() as u32)
        .filter(|&i| {
            let a = &roads.edges[i as usize].attr;
            center_running(a) || rebuilt(a)
        })
        .collect();
    let index = geom::index(ours.iter().map(|&i| (i, &roads.edges[i as usize].pts[..])));
    let shift = |e: &Edge, p: DVec2, d: DVec2| -> Option<DVec2> {
        let opposite = |s: &Seg| (s.b - s.a).normalize_or_zero().dot(d) < -0.9;
        let (gap, other) = index
            .locate(geom::around(p, 16.0))
            .filter(|s| opposite(s))
            .map(|s| {
                let (dist, t) = geom::seg_dist(p, s.a, s.b);
                (dist, s.a.lerp(s.b, t))
            })
            .filter(|x| x.0 < 16.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))?;
        let left = geom::left(d);
        ((other - p).dot(left) > 0.0)
            .then(|| left * (gap / 2.0 - f64::from(e.attr.width()) / 2.0).clamp(-3.0, 3.0))
    };
    let moved: Vec<Vec<DVec2>> = ours
        .iter()
        .map(|&i| {
            let e = &roads.edges[i as usize];
            let by = |k| shift(e, e.pts[k], direction(&e.pts, k)).unwrap_or(DVec2::ZERO);
            (0..e.pts.len()).map(|k| e.pts[k] + by(k)).collect()
        })
        .collect();
    for (&i, pts) in ours.iter().zip(moved) {
        roads.edges[i as usize].pts = pts;
    }
    // Nodes follow the widest road there, and narrower ones run over to them.
    let mut node: HashMap<u32, (f64, Vec<DVec2>)> = HashMap::new();
    for &i in &ours {
        let e = &roads.edges[i as usize];
        let width = f64::from(e.attr.width());
        let ends = [
            (e.attr.from.0, e.pts[0]),
            (e.attr.to.0, e.pts[e.pts.len() - 1]),
        ];
        for (n, p) in ends {
            let (widest, places) = node.entry(n).or_default();
            if width > *widest + 0.02 {
                (*widest, *places) = (width, vec![]);
            }
            if width > *widest - 0.02 {
                places.push(p);
            }
        }
    }
    run_over(roads, &ours);
    for (n, (_, places)) in node {
        let p = places.iter().sum::<DVec2>() / places.len() as f64;
        roads.nodes[n as usize].p = p;
        for e in roads.nodes[n as usize].edges.clone() {
            let e = &mut roads.edges[e as usize];
            let last = e.pts.len() - 1;
            if e.attr.from.0 == n {
                e.pts[0] = p;
            }
            if e.attr.to.0 == n {
                e.pts[last] = p;
            }
        }
    }
}

/// Moves the middle of roads with fewer lanes than the next one, e.g., before a
/// turn lane, as far as the lanes drift there, so that the bus lane runs
/// straight on.
fn run_over(roads: &mut Roads, ours: &[u32]) {
    let graph = crate::build::pack_roads(roads);
    for &i in ours {
        let (ix, a) = (EdgeIx(i), &graph.edges[i as usize]);
        let goes_on = [a.from, a.to].map(|n| {
            ribbon::partner(&graph, ix, n).is_some_and(|o| center_running(&graph.edges[o.ix()]))
        });
        let drift = Drift::new(&graph, ix).toward(goes_on);
        if drift.widest().is_none() {
            continue;
        }
        let e = &mut roads.edges[i as usize];
        let cum = geom::cumulative(&e.pts);
        let total = cum[cum.len() - 1];
        let n = (total / 2.0).ceil().max(1.0) as usize;
        e.pts = (0..=n)
            .map(|k| {
                let s = total * k as f64 / n as f64;
                let (p, d) = geom::point_at(&e.pts, &cum, s);
                p + geom::left(d) * drift.lane(0, s)
            })
            .collect();
    }
}

/// Splits edge `i` at `s` meters, and returns the later part.
pub fn split(roads: &mut Roads, i: u32, s: f64) -> u32 {
    let (n, new) = (roads.nodes.len() as u32, roads.edges.len() as u32);
    let e = &mut roads.edges[i as usize];
    let cum = geom::cumulative(&e.pts);
    let p = geom::point_at(&e.pts, &cum, s).0;
    let k = cum.partition_point(|c| *c < s);
    let mut tail = vec![p];
    tail.extend(e.pts[k..].iter().filter(|q| q.distance(p) > 0.1));
    let to = e.attr.to;
    let mut attr = e.attr.clone();
    attr.from = NodeIx(n);
    attr.control_from = Control::None;
    e.pts.truncate(k);
    e.pts.retain(|q| q.distance(p) > 0.1);
    e.pts.push(p);
    e.attr.to = NodeIx(n);
    e.attr.control_to = Control::None;
    let tail = Edge {
        attr,
        pts: tail,
        z: vec![],
        way: e.way,
        destination: e.destination.clone(),
        exit: e.exit.clone(),
    };
    roads.edges.push(tail);
    let list = &mut roads.nodes[to.ix()].edges;
    if let Some(x) = list.iter_mut().find(|x| **x == i) {
        *x = new;
    }
    roads.nodes.push(Node {
        // Not an OpenStreetMap node; ids count down from the top.
        osm: u32::MAX - n,
        p,
        z: 0.0,
        control: Control::None,
        junction: None,
        crosswalk: false,
        edges: vec![i, new],
    });
    new
}

/// Nearest bus lane to a stop, along the direction of travel: edge, meters along the edge, and its length.
fn serving(roads: &Roads, (p, dir): (DVec2, DVec2)) -> Option<(u32, f64, f64)> {
    roads
        .edges
        .iter()
        .enumerate()
        .filter(|(_, e)| center_running(&e.attr) && e.pts[0].distance(p) < 400.0)
        .filter_map(|(i, e)| {
            let cum = geom::cumulative(&e.pts);
            let (d, s) = e
                .pts
                .windows(2)
                .zip(&cum)
                .filter(|(w, _)| (w[1] - w[0]).normalize_or_zero().dot(dir) > 0.7)
                .map(|(w, c)| {
                    let (d, t) = geom::seg_dist(p, w[0], w[1]);
                    (d, c + t * w[0].distance(w[1]))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))?;
            (d < 9.0).then_some((d, i as u32, s, cum[cum.len() - 1]))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, i, s, total)| (i, s, total))
}

/// Adds a platform, or flat pavement as wide, along part of an edge.  The bus
/// lane runs straight, and the lanes beyond swing out and back `before` and
/// `after` meters past the ends of the edge.
fn widen(e: &mut Edge, kind: LaneKind, before: f64, after: f64) {
    if ribbon::spread(&e.attr).is_some() {
        return;
    }
    let mut strip = e.attr.lanes[0];
    (strip.kind, strip.width, strip.turns) = (kind, PLATFORM, 0);
    e.attr.lanes.insert(1, strip);
    let cum = geom::cumulative(&e.pts);
    let total = cum[cum.len() - 1];
    let n = (total / 2.0).ceil().max(1.0) as usize;
    e.pts = (0..=n)
        .map(|k| {
            let s = total * k as f64 / n as f64;
            let (q, d) = geom::point_at(&e.pts, &cum, s);
            let near = f64::min(before + s, after + total - s);
            q - geom::left(d) * (near / TAPER).min(1.0) * f64::from(PLATFORM) / 2.0
        })
        .collect();
}

/// `stations` are the stops on median platforms, with the direction of travel.
/// Returns how many got one.
pub fn build(roads: &mut Roads, stations: &[(DVec2, DVec2)]) -> usize {
    for e in roads.edges.iter_mut().filter(|e| center_running(&e.attr)) {
        for l in &mut e.attr.lanes {
            match l.kind {
                LaneKind::Bus => l.width = BUS_LANE,
                // Drivers may turn left only at signals, as Denver's Colfax BRT
                // project page says.
                LaneKind::Drive if l.turns == 0 && e.attr.control_to != Control::Signal => {
                    l.turns = TURN_THROUGH | TURN_RIGHT;
                }
                _ => {}
            }
        }
    }
    join(roads);
    let mut built = 0;
    for &p in stations {
        let Some((mut i, s, mut total)) = serving(roads, p) else {
            continue;
        };
        // Ahead to the crosswalk, and then back over the platform's length.
        let stops_at = |roads: &Roads, n: NodeIx| {
            let n = &roads.nodes[n.ix()];
            n.crosswalk || n.junction.is_some()
        };
        let next = |roads: &Roads, i: u32, ahead: bool| {
            let a = &roads.edges[i as usize].attr;
            let n = if ahead { a.to } else { a.from };
            roads.nodes[n.ix()].edges.iter().copied().find(|&j| {
                let b = &roads.edges[j as usize].attr;
                j != i && center_running(b) && (if ahead { b.from } else { b.to }) == n
            })
        };
        let start = (i, total);
        let mut ahead = total - s;
        let mut end = loop {
            if stops_at(roads, roads.edges[i as usize].attr.to) && ahead < 35.0 {
                break total - CROSSWALK;
            }
            match next(roads, i, true) {
                Some(j) if ahead < 35.0 => {
                    i = j;
                    total = geom::length(&roads.edges[i as usize].pts);
                    ahead += total;
                }
                _ => {
                    (i, total) = start;
                    break (s + 10.0).min(total);
                }
            }
        };
        // The last piece may be shorter than the way to the crosswalk.
        while end < 1.0 {
            let Some(j) = next(roads, i, false) else {
                end = total.min(1.0);
                break;
            };
            i = j;
            total = geom::length(&roads.edges[i as usize].pts);
            end += total;
        }
        let mut chain = Vec::new();
        let mut need = LENGTH;
        loop {
            if total - end > 1.0 {
                split(roads, i, end);
                total = end;
            }
            if total - need > 2.0 {
                i = split(roads, i, total - need);
                chain.push(i);
                break;
            }
            chain.push(i);
            need -= total;
            let from = roads.edges[i as usize].attr.from;
            if need < 4.0 || roads.nodes[from.ix()].junction.is_some() {
                break;
            }
            let Some(j) = next(roads, i, false) else {
                break;
            };
            i = j;
            total = geom::length(&roads.edges[i as usize].pts);
            end = total;
        }
        // The curb runs straight on to the last leg of the cross street.
        let mut beyond = vec![chain[0]];
        let (mut legs, mut run) = (0, 0.0);
        let mut crossing = None;
        while let Some(j) = next(roads, beyond[beyond.len() - 1], true) {
            let n = &roads.nodes[roads.edges[j as usize].attr.to.ix()];
            run += geom::length(&roads.edges[j as usize].pts);
            if crossing.is_some() && n.junction != crossing || run > 80.0 {
                break;
            }
            crossing = n.junction;
            beyond.push(j);
            let crosses = |&e: &u32| {
                let a = &roads.edges[e as usize].attr;
                a.class <= RoadClass::Residential && !center_running(a)
            };
            if crossing.is_some() && n.edges.iter().any(crosses) {
                legs = beyond.len() - 1;
            }
        }
        let past = beyond[1..=legs].iter().rev();
        let all: Vec<(u32, LaneKind)> = past
            .map(|&i| (i, LaneKind::Shoulder))
            .chain(chain.into_iter().map(|i| (i, LaneKind::Median)))
            .collect();
        let mut after = 0.0;
        let length = |roads: &Roads, i: u32| geom::length(&roads.edges[i as usize].pts);
        let mut before: f64 = all.iter().map(|&(i, _)| length(roads, i)).sum();
        for (i, kind) in all {
            let here = length(roads, i);
            before -= here;
            widen(&mut roads.edges[i as usize], kind, before, after);
            after += here;
        }
        built += 1;
    }
    built
}
