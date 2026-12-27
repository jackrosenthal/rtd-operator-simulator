//! Center-running bus lanes: joins their two directions at the median, and
//! gives Colfax's stations a platform between the bus lane and the other lanes.

use std::collections::HashMap;

use glam::DVec2;
use rtd_core::geo;
use rtd_core::world::*;
use rtd_world::surface::ribbon::{self, Drift, SWING};

use crate::geom::{self, Seg};
use crate::roads::{Edge, Node, Roads};

/// LYNX stations on East Colfax, measured from project photos and aerial
/// imagery of fall 2025: a platform beside a 3.5 m bus lane, which ends at a
/// crosswalk.  The width includes 0.3 m of pavement on each side.
const PLATFORM: f32 = 4.6;
const LENGTH: f64 = 62.0;
const BUS_LANE: f32 = 3.5;
/// Meters between the platform and the middle of the crosswalk.
const CROSSWALK: f64 = 3.0;
/// From the middle of a crosswalk which the map lacks to the middle of the cross
/// street, and to the middle of Colfax's nearer half.
const BESIDE: f64 = 4.5;
const ACROSS: f64 = 10.0;
/// Meters past the crosswalk beyond a station until the lanes have closed in.
const CLOSES: f64 = 7.0;
/// The same past the end of a platform which faces the station.
const FACING: f64 = 6.0;

/// Meters by which the yellow line moves away from a platform, with the
/// longitude of the platform's middle.  The line at other platforms, which stood
/// behind fences in the imagery, moves by `ASIDE`.
const YELLOW: [(f64, f64); 9] = [
    (-104.98153, 0.0),
    (-104.98053, 3.5),
    (-104.97380, 0.3),
    (-104.97260, 3.5),
    (-104.96895, 0.3),
    (-104.96785, 3.5),
    (-104.96026, 3.3),
    (-104.94125, 2.2),
    (-104.94007, 2.4),
];
const ASIDE: f64 = 2.0;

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

/// Streets with a bus lane beside the median.
fn halves(roads: &Roads) -> Vec<u32> {
    (0..roads.edges.len() as u32)
        .filter(|&i| center_running(&roads.edges[i as usize].attr))
        .collect()
}

/// Left edges of the bus lanes, where the yellow line lies.
fn borders(roads: &Roads, halves: &[u32]) -> Vec<Vec<DVec2>> {
    let graph = crate::build::pack_roads(roads);
    let border = |&i: &u32| {
        let e = &roads.edges[i as usize];
        let drift = Drift::new(&graph, EdgeIx(i));
        let cum = geom::cumulative(&e.pts);
        let half = f64::from(e.attr.width()) / 2.0;
        let at =
            |k: usize| e.pts[k] + geom::left(direction(&e.pts, k)) * (half - drift.lane(0, cum[k]));
        (0..e.pts.len()).map(at).collect()
    };
    halves.iter().map(border).collect()
}

/// Moves streets sideways until their bus lanes begin at `lines` again, since
/// the lanes drift otherwise on the parts of an edge than on the whole.
fn straighten(roads: &mut Roads, lines: &[Vec<DVec2>]) {
    /// Farthest that a street moves.
    const MOST: f64 = 1.5;
    let halves = halves(roads);
    let index = geom::index((0..).zip(lines.iter().map(|l| &l[..])));
    let now = borders(roads, &halves);
    for (&i, border) in halves.iter().zip(&now) {
        let pts = &roads.edges[i as usize].pts;
        let by = |k: usize| {
            let (p, d) = (border[k], direction(pts, k));
            let along = |s: &Seg| (s.b - s.a).normalize_or_zero().dot(d) > 0.9;
            let near = index.locate(geom::around(p, MOST)).filter(|s| along(s));
            let near = near.map(|s| {
                let (dist, t) = geom::seg_dist(p, s.a, s.b);
                (dist, s.a.lerp(s.b, t))
            });
            let near = near.min_by(|a, b| a.0.total_cmp(&b.0));
            let left = geom::left(d);
            near.map_or(DVec2::ZERO, |(_, q)| left * (q - p).dot(left))
        };
        let last = pts.len() - 1;
        let ends = [
            roads.edges[i as usize].attr.from,
            roads.edges[i as usize].attr.to,
        ];
        let free = ends.map(|n| roads.nodes[n.ix()].edges.len() == 2);
        let moved: Vec<DVec2> = (0..=last)
            .map(|k| {
                let fixed = k == 0 && !free[0] || k == last && !free[1];
                if fixed { pts[k] } else { pts[k] + by(k) }
            })
            .collect();
        roads.edges[i as usize].pts = moved;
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
        .filter(|(_, e)| e.attr.traced.is_none())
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
/// lane runs straight, and the lanes beyond swing out and back, as [`Drift`]
/// has them.  The strip runs on for `before` and `after` meters past the ends of
/// the edge.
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
            q - geom::left(d) * ribbon::opened(near) * f64::from(PLATFORM) / 2.0
        })
        .collect();
}

/// Moves a street's middle away from one platform.
struct Bow {
    /// Both ends of the platform.
    from: DVec2,
    to: DVec2,
    by: f64,
}

impl Bow {
    /// Meters over which the middle moves over before the platform, and back
    /// past the crosswalk.
    const EASE: [f64; 2] = [40.0, SWING];
    /// Meters from the platform within which roads move along, and beyond which
    /// they stay.
    const SIDE: [f64; 2] = [12.0, 36.0];

    fn new(from: DVec2, to: DVec2) -> Self {
        let middle = (from + to) / 2.0;
        let off = |lon: f64| (geo::project(39.74, lon).x - middle.x).abs();
        let near = YELLOW.iter().map(|y| (off(y.0), y.1));
        let by = near
            .filter(|y| y.0 < 30.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(ASIDE, |y| y.1);
        Self { from, to, by }
    }

    /// Meters to a platform which faces this one across the cross street, and
    /// meters until the strip has closed when the lanes for cars close in as the
    /// middle moves toward them, and so run nearly straight.
    fn facing(&self, bows: &[Self]) -> Option<(f64, f64)> {
        const HALF: f64 = SWING / 2.0;
        let along = (self.to - self.from).normalize_or_zero();
        let facing = bows.iter().filter_map(|b| {
            let across = b.to - self.to;
            let gap = across.dot(along);
            let faces = (b.to - b.from).dot(along) < 0.0
                && across.perp_dot(along).abs() < 20.0
                && (0.0..60.0).contains(&gap);
            faces.then_some((gap, b.by))
        });
        let (gap, by) = facing.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let middle = (self.by * HALF + by * (gap - HALF)) / (self.by + by);
        Some((gap, (middle + HALF).max(SWING)))
    }

    /// Whether any of a line may move.
    fn reaches(&self, line: &[DVec2]) -> bool {
        const FAR: f64 = 120.0;
        let middle = (self.from + self.to) / 2.0;
        line.windows(2)
            .any(|w| geom::seg_dist(middle, w[0], w[1]).0 < FAR)
    }

    fn shift(&self, p: DVec2) -> DVec2 {
        let along = (self.to - self.from).normalize_or_zero();
        let left = geom::left(along);
        let s = (p - self.from).dot(along);
        let past = s - self.from.distance(self.to);
        let ends = [-s / Self::EASE[0], past / Self::EASE[1]];
        let [near, far] = Self::SIDE;
        let aside = ((p - self.from).dot(left).abs() - near) / (far - near);
        let part = ends
            .into_iter()
            .chain([aside])
            .map(|x| 1.0 - ribbon::smooth(x));
        left * self.by * part.product::<f64>()
    }
}

fn bend(roads: &mut Roads, bows: &[Bow]) {
    const STEP: f64 = 3.0;
    let shift = |p: DVec2| bows.iter().map(|b| b.shift(p)).sum::<DVec2>();
    let road = |e: &Edge| e.attr.class <= RoadClass::Busway;
    let moved: Vec<DVec2> = roads
        .nodes
        .iter()
        .map(|n| {
            let mut edges = n.edges.iter().map(|&e| &roads.edges[e as usize]);
            if edges.any(road) {
                shift(n.p)
            } else {
                DVec2::ZERO
            }
        })
        .collect();
    for (n, by) in roads.nodes.iter_mut().zip(&moved) {
        n.p += *by;
    }
    for e in &mut roads.edges {
        if !bows.iter().any(|b| b.reaches(&e.pts)) {
            continue;
        }
        let ends = [e.attr.from, e.attr.to].map(|n| moved[n.ix()]);
        let cum = geom::cumulative(&e.pts);
        let total = cum[cum.len() - 1];
        let mut inner: Vec<DVec2> = e.pts[1..e.pts.len() - 1].to_vec();
        if road(e) {
            let steps = (1..(total / STEP).ceil() as usize).map(|k| k as f64 * STEP);
            let mut stops: Vec<f64> = steps
                .filter(|s| cum.iter().all(|c| (c - s).abs() > 1.0))
                .filter(|&s| shift(geom::point_at(&e.pts, &cum, s).0).length() > 0.001)
                .chain(cum[1..cum.len() - 1].iter().copied())
                .collect();
            stops.sort_by(f64::total_cmp);
            let at = |s: f64| geom::point_at(&e.pts, &cum, s).0;
            inner = stops.into_iter().map(at).map(|p| p + shift(p)).collect();
        }
        let (first, last) = (e.pts[0] + ends[0], e.pts[e.pts.len() - 1] + ends[1]);
        e.pts = [first].into_iter().chain(inner).chain([last]).collect();
    }
}

/// The edge on which a bus lane in the middle runs on, past the end or the
/// start of edge `i`.
fn next(roads: &Roads, i: u32, ahead: bool) -> Option<u32> {
    let a = &roads.edges[i as usize].attr;
    let n = if ahead { a.to } else { a.from };
    roads.nodes[n.ix()].edges.iter().copied().find(|&j| {
        let b = &roads.edges[j as usize].attr;
        j != i && center_running(b) && (if ahead { b.from } else { b.to }) == n
    })
}

fn length(roads: &Roads, i: u32) -> f64 {
    geom::length(&roads.edges[i as usize].pts)
}

/// Whether people or traffic cross the bus lanes at a node, so that no platform
/// runs past.
fn crossed(roads: &Roads, n: NodeIx) -> bool {
    let node = &roads.nodes[n.ix()];
    let signal = |j: JunctionIx| roads.junctions[j.ix()].control == Control::Signal;
    // A road between both halves of the street.
    let across = |&e: &u32| {
        let a = &roads.edges[e as usize].attr;
        let far = if a.from == n { a.to } else { a.from };
        let mut there = roads.nodes[far.ix()].edges.iter();
        a.class <= RoadClass::Residential
            && !center_running(a)
            && there.any(|&o| center_running(&roads.edges[o as usize].attr))
    };
    node.crosswalk
        || node.control == Control::Signal
        || node.junction.is_some_and(signal)
        || node.edges.iter().any(across)
}

/// Adds a crosswalk `s` meters along an edge.
fn cross(roads: &mut Roads, i: u32, s: f64) {
    split(roads, i, s);
    if let Some(n) = roads.nodes.last_mut() {
        n.crosswalk = true;
    }
}

/// Adds crosswalks over the cross street at a station, unless the map shows some
/// at the intersection.
fn cross_sides(roads: &mut Roads, j: JunctionIx) {
    const NEAR: f64 = 25.0;
    let mut sides = Vec::new();
    for &n in &roads.junctions[j.ix()].nodes {
        for &e in &roads.nodes[n.ix()].edges {
            let a = &roads.edges[e as usize].attr;
            let far = if a.from == n { a.to } else { a.from };
            let far = &roads.nodes[far.ix()];
            if a.class > RoadClass::Residential || far.junction == Some(j) {
                continue;
            }
            let total = length(roads, e);
            let traced = a.traced.as_ref();
            if traced.is_some_and(|t| t.crosswalks[usize::from(a.from != n)].is_some())
                || far.crosswalk && total < NEAR
            {
                return;
            }
            if !center_running(a) && traced.is_none() && total > ACROSS + 2.0 {
                let s = if a.from == n { ACROSS } else { total - ACROSS };
                sides.push((e, s));
            }
        }
    }
    for (e, s) in sides {
        cross(roads, e, s);
    }
}

/// Edges which make up `need` meters of a bus lane back from the end of edge
/// `i`, or fewer, up to a node where `stop` holds, given the edge which starts
/// there and the meters still missing.
fn back(
    roads: &mut Roads,
    mut i: u32,
    mut need: f64,
    stop: impl Fn(&Roads, u32, f64) -> bool,
) -> Vec<u32> {
    let mut out = Vec::new();
    loop {
        let total = length(roads, i);
        if total - need > 2.0 {
            out.push(split(roads, i, total - need));
            return out;
        }
        out.push(i);
        need -= total;
        if need < 3.0 || stop(roads, i, need) {
            return out;
        }
        let Some(j) = next(roads, i, false) else {
            return out;
        };
        i = j;
    }
}

/// Edges from the platform that ends with edge `i` to the last leg of the cross
/// street, and the meters from there past the crosswalk beyond.
fn legs(roads: &Roads, i: u32) -> (Vec<u32>, f64) {
    let mut out = vec![i];
    let (mut legs, mut run) = (0, 0.0);
    let mut crossing = None;
    while let Some(j) = next(roads, out[out.len() - 1], true) {
        let n = &roads.nodes[roads.edges[j as usize].attr.to.ix()];
        run += length(roads, j);
        if crossing.is_some() && n.junction != crossing || run > 80.0 {
            break;
        }
        crossing = n.junction;
        out.push(j);
        let crosses = |&e: &u32| {
            let a = &roads.edges[e as usize].attr;
            a.class <= RoadClass::Residential && !center_running(a)
        };
        if crossing.is_some() && n.edges.iter().any(crosses) {
            legs = out.len() - 1;
        }
    }
    out.truncate(legs + 1);
    let mut at = out[legs];
    // Half a street, where the map shows no crosswalk.
    let mut walk = 6.0;
    let mut run = 0.0;
    while let Some(j) = next(roads, at, true) {
        run += length(roads, j);
        if run > 20.0 {
            break;
        }
        if roads.nodes[roads.edges[j as usize].attr.to.ix()].crosswalk {
            walk = run;
            break;
        }
        at = j;
    }
    let done: f64 = out[1..].iter().map(|&j| length(roads, j)).sum();
    (out, (walk + CLOSES).max(SWING - done))
}

/// Edges which carry the strip past the platform that ends with edge `i`, given
/// what [`Bow::facing`] found.
fn past(roads: &mut Roads, i: u32, facing: Option<(f64, f64)>) -> Vec<u32> {
    /// Farthest that the strip runs on beside a platform across the street.
    const BEYOND: f64 = 15.0;
    let (mut beyond, mut need) = legs(roads, i);
    if let Some((gap, straight)) = facing {
        let done: f64 = beyond[1..].iter().map(|&j| length(roads, j)).sum();
        if done + need > gap + BEYOND {
            (beyond, need) = (vec![i], straight);
        } else {
            need = need.max(gap + FACING - done);
        }
    }
    let mut at = beyond[beyond.len() - 1];
    while let Some(j) = next(roads, at, true).filter(|_| need > 2.0) {
        let total = length(roads, j);
        if total - need > 2.0 {
            let ends = |a: &RoadEdge| [a.from, a.to].map(|n| roads.nodes[n.ix()].junction);
            let [from, to] = ends(&roads.edges[j as usize].attr);
            split(roads, j, need);
            if let Some(inside) = from.filter(|_| from == to) {
                let n = roads.nodes.len() - 1;
                roads.nodes[n].junction = Some(inside);
                roads.junctions[inside.ix()].nodes.push(NodeIx(n as u32));
            }
        }
        beyond.push(j);
        need -= total;
        at = j;
    }
    beyond.split_off(1)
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
    let mut lines = borders(roads, &halves(roads));
    let mut bows: Vec<Bow> = Vec::new();
    let mut platforms: Vec<[Vec<u32>; 2]> = Vec::new();
    for &p in stations {
        let Some((mut i, s, mut total)) = serving(roads, p) else {
            continue;
        };
        let e = &roads.edges[i as usize].pts;
        let at = geom::point_at(e, &geom::cumulative(e), s).0;
        let built = |b: &Bow| geom::seg_dist(at, b.from, b.to).0 < 2.0;
        if bows.iter().any(built) {
            continue;
        }
        // Ahead to the crosswalk, and then back over the platform's length.
        let stops_at = |roads: &Roads, n: NodeIx| {
            let n = &roads.nodes[n.ix()];
            n.crosswalk || n.junction.is_some()
        };
        let start = (i, total);
        let mut ahead = total - s;
        let mut end = loop {
            if stops_at(roads, roads.edges[i as usize].attr.to) && ahead < 35.0 {
                let end = roads.edges[i as usize].attr.to;
                if !roads.nodes[end.ix()].crosswalk {
                    if let Some(j) = roads.nodes[end.ix()].junction {
                        cross_sides(roads, j);
                    }
                    total = (total - BESIDE).max(total / 2.0);
                    cross(roads, i, total);
                }
                break total - CROSSWALK;
            }
            match next(roads, i, true) {
                Some(j) if ahead < 35.0 => {
                    i = j;
                    total = length(roads, i);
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
            total = length(roads, i);
            end += total;
        }
        if total - end > 1.0 {
            split(roads, i, end);
        }
        let from = |roads: &Roads, i: u32| roads.edges[i as usize].attr.from;
        // A short piece past the place where turn lanes open would leave the
        // lanes no room to move over.
        let opens = |r: &Roads, i: u32| {
            let width = |i: u32| r.edges[i as usize].attr.width();
            next(r, i, false).is_none_or(|j| (width(j) - width(i)).abs() > 0.1)
        };
        let platform = back(roads, i, LENGTH, |r, i, need| {
            crossed(r, from(r, i)) || need < SWING / 2.0 && opens(r, i)
        });
        let last = platform[platform.len() - 1];
        let mut approach = Vec::new();
        if !crossed(roads, from(roads, last))
            && let Some(j) = next(roads, last, false)
        {
            approach = back(roads, j, SWING, |r, i, need| {
                let n = &r.nodes[from(r, i).ix()];
                let signal = |j: JunctionIx| r.junctions[j.ix()].control == Control::Signal;
                n.crosswalk || n.junction.is_some_and(signal) || need < SWING / 3.0 && opens(r, i)
            });
        }
        let start = roads.edges[last as usize].pts[0];
        let front = &roads.edges[platform[0] as usize].pts;
        bows.push(Bow::new(start, front[front.len() - 1]));
        platforms.push([platform, approach]);
    }
    let mut strips: Vec<Vec<(u32, LaneKind)>> = Vec::new();
    for (bow, [platform, approach]) in bows.iter().zip(platforms) {
        // From the far end back.
        let flat = |i: u32| (i, LaneKind::Shoulder);
        let ahead = past(roads, platform[0], bow.facing(&bows));
        let raised = platform.into_iter().map(|i| (i, LaneKind::Median));
        strips.push(
            ahead
                .into_iter()
                .rev()
                .map(flat)
                .chain(raised)
                .chain(approach.into_iter().map(flat))
                .collect(),
        );
    }
    bend(roads, &bows);
    for strip in &strips {
        let mut after = 0.0;
        let mut before: f64 = strip.iter().map(|&(i, _)| length(roads, i)).sum();
        for &(i, kind) in strip {
            let here = length(roads, i);
            before -= here;
            widen(&mut roads.edges[i as usize], kind, before, after);
            after += here;
        }
    }
    for p in lines.iter_mut().flatten() {
        *p += bows.iter().map(|b| b.shift(*p)).sum::<DVec2>();
    }
    straighten(roads, &lines);
    strips.len()
}
