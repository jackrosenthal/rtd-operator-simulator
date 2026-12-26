//! Turns matched shapes into smooth vehicle paths: the right lane or bus lane
//! by default, turn lanes ahead of turns, and the curb at stops.

use std::collections::HashMap;

use glam::{DVec2, DVec3};
use rtd_core::curbs::{Bay, Curb, measured};
use rtd_core::geo::project;
use rtd_core::world::*;
use rtd_world::surface::ribbon::Drift;
use rtd_world::{Stretch, choose_lanes};

use crate::busways;
use crate::dem::Raster;
use crate::geom;
use crate::matching::{Leg, Matcher};
use crate::roads::Roads;

const STEP: f64 = 1.5;
/// Bus centerline to the curb while stopped.
const CURB_GAP: f64 = 1.45;
/// Meters over which a bend in the way through a bay rounds off.
const BAY: f64 = 1.6;

/// Slope of a bay below which a bus stands along the lane.
const SLIGHT: f64 = 0.06;

pub struct Path {
    pub pts: Vec<DVec3>,
    pub dist: Vec<f64>,
    /// `(leg, start, end)` in path meters.
    pub legs: Vec<(usize, f64, f64)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Move {
    Left,
    Right,
    KeepLeft,
    KeepRight,
}

struct LegGeom {
    /// Centerline in travel order, with elevation.
    pts: Vec<DVec3>,
    len: f64,
    start_dir: DVec2,
    end_dir: DVec2,
    edge: Option<(usize, bool)>,
    /// Meters along the edge's points at both ends.
    along: (f64, f64),
}

fn angle(a: DVec2, b: DVec2) -> f64 {
    a.perp_dot(b).atan2(a.dot(b))
}

const CORNER: f64 = 0.5;
/// How far past an exit the ramp and the road are apart for certain, in meters.
const FORK: f64 = 60.0;
/// Meters around a stop in which a bus stays in the lane at the curb.
const AT_STOP: f64 = 60.0;
/// Meters, for a turn at a corner.
const RADIUS: f64 = 13.0;

/// Right turns past a tight curb, where buses swing into the second lane.
const WIDE_TURNS: &[(f64, f64)] = &[
    // Out of Junction Place onto Pearl Parkway.
    (40.02367, -105.25204),
];
/// Meters after such a turn before a bus moves back to the right lane.
const SWING: f64 = 20.0;

/// Elevations along `z`, parallel to an edge's points.
fn leg_geometry(
    m: &Matcher,
    legs: &[Leg],
    z: &dyn Fn(usize) -> Vec<f64>,
    shape: &[DVec2],
    dem: &Raster,
) -> Vec<LegGeom> {
    let cum = geom::cumulative(shape);
    let mut out: Vec<LegGeom> = Vec::new();
    for l in legs {
        let mut along = (0.0, 0.0);
        let pts: Vec<DVec3> = match l.arc {
            Some(a) => {
                let i = a as usize / 2;
                let ez = z(i);
                let on = m.leg_points(l);
                along = (on[0].0, on[on.len() - 1].0);
                on.into_iter()
                    .map(|(s, p)| p.extend(geom::lerp_at(&m.edges[i].cum, &ez, s)))
                    .collect()
            }
            None => {
                let n = ((l.end - l.start) / 5.0).ceil().max(1.0) as usize;
                (0..=n)
                    .map(|k| {
                        let s = l.start + (l.end - l.start) * k as f64 / n as f64;
                        let p = geom::point_at(shape, &cum, s).0;
                        p.extend(dem.at(p))
                    })
                    .collect()
            }
        };
        let flat: Vec<DVec2> = pts.iter().map(|p| p.truncate()).collect();
        let c = geom::cumulative(&flat);
        let len = c[c.len() - 1];
        let reach = 7.0f64.min(len);
        let a = geom::point_at(&flat, &c, reach).0 - flat[0];
        let b = flat[flat.len() - 1] - geom::point_at(&flat, &c, len - reach).0;
        out.push(LegGeom {
            pts,
            len,
            start_dir: a.normalize_or(DVec2::X),
            end_dir: b.normalize_or(DVec2::X),
            edge: l.arc.map(|a| (a as usize / 2, a & 1 == 0)),
            along,
        });
    }
    // The terrain says little between two known roads, e.g., from a bridge to
    // the street below, so unmapped legs climb evenly.
    for i in 0..out.len() {
        if out[i].edge.is_some() {
            continue;
        }
        let a = i.checked_sub(1).map(|j| out[j].pts[out[j].pts.len() - 1].z);
        let b = out.get(i + 1).map(|g| g.pts[0].z);
        let g = &mut out[i];
        let n = g.pts.len() - 1;
        let (za, zb) = (a.unwrap_or(g.pts[0].z), b.unwrap_or(g.pts[n].z));
        let (da, db) = (za - g.pts[0].z, zb - g.pts[n].z);
        let follow = (g.len / 200.0).min(1.0);
        for (k, p) in g.pts.iter_mut().enumerate() {
            let t = k as f64 / n as f64;
            let even = za + (zb - za) * t;
            let ground = p.z + da * (1.0 - t) + db * t;
            p.z = even + (ground - even) * follow;
        }
    }
    out
}

/// The angle between leg `i` and the next, or 0 at the end, and where only a
/// kink in the map bends a street which goes straight on.
fn corner(g: &[LegGeom], i: usize) -> f64 {
    const AROUND: f64 = 25.0;
    let Some(next) = g.get(i + 1) else {
        return 0.0;
    };
    let node = next.pts[0].truncate();
    // The way to a place `AROUND` meters off, and the heading there.
    let far = |pts: &mut dyn Iterator<Item = DVec2>| {
        let (mut at, mut left, mut heading) = (node, AROUND, DVec2::ZERO);
        for p in pts {
            let step = at.distance(p);
            if step > 0.01 {
                heading = p - at;
            }
            if step >= left {
                at = at.lerp(p, left / step);
                break;
            }
            left -= step;
            at = p;
        }
        (at - node, heading)
    };
    let back = g[..=i].iter().rev().flat_map(|l| l.pts.iter().rev());
    let on = g[i + 1..].iter().flat_map(|l| &l.pts);
    let (from, before) = far(&mut back.map(|p| p.truncate()));
    let (to, after) = far(&mut on.map(|p| p.truncate()));
    let straight = |a: DVec2, b: DVec2| angle(-a, b).abs() < CORNER / 2.0;
    let a = angle(g[i].end_dir, next.start_dir);
    if straight(from, to) && straight(before, after) {
        0.0
    } else {
        a
    }
}

/// The way from the start of a line to the place `FORK` meters on.
fn onward(mut pts: impl Iterator<Item = DVec2>) -> DVec2 {
    let Some(start) = pts.next() else {
        return DVec2::X;
    };
    let (mut at, mut left) = (start, FORK);
    for p in pts {
        let step = at.distance(p);
        if step >= left {
            at = at.lerp(p, left / step);
            break;
        }
        left -= step;
        at = p;
    }
    (at - start).normalize_or(DVec2::X)
}

/// The points of a road and of the roads which carry on from its end, for at
/// least `FORK` meters where there are that many.
fn ahead_of(roads: &Roads, first: u32) -> Vec<DVec2> {
    let (mut pts, mut len, mut next) = (vec![], 0.0, Some(first));
    while let Some(e) = next.filter(|_| len < FORK) {
        let edge = &roads.edges[e as usize];
        pts.extend_from_slice(&edge.pts);
        len += edge
            .pts
            .windows(2)
            .map(|w| w[0].distance(w[1]))
            .sum::<f64>();
        next = (roads.nodes[edge.attr.to.0 as usize].edges.iter().copied()).find(|&o| {
            let o = &roads.edges[o as usize].attr;
            o.from == edge.attr.to && o.link == edge.attr.link && o.class == edge.attr.class
        });
    }
    pts
}

/// Lanes usable by a bus in the direction of travel, left to right, with
/// their offsets to the right of the centerline.
fn bus_lanes(e: &RoadEdge, forward: bool) -> Vec<(f64, Lane)> {
    let mut v: Vec<(f64, Lane)> = e
        .lanes
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            l.forward == forward
                && matches!(l.kind, LaneKind::Drive | LaneKind::Bus | LaneKind::Express)
        })
        .map(|(i, l)| {
            let o = e.lane_offset(i) as f64;
            (if forward { o } else { -o }, *l)
        })
        .collect();
    if !forward {
        v.reverse();
    }
    v
}

/// The lane which a maneuver ahead or a stretch in express lanes asks for.
fn set_lane(e: &RoadEdge, forward: bool, ahead: Option<(Move, f64)>, express: bool) -> Option<f64> {
    let lanes = bus_lanes(e, forward);
    let find = |f: &dyn Fn(&Lane) -> bool| lanes.iter().rev().find(|(_, l)| f(l)).map(|l| l.0);
    let rightmost = lanes.last()?.0;
    let through = |l: &Lane| l.turns == 0 || l.turns & TURN_THROUGH != 0;
    let lane = match ahead {
        Some((Move::Left, d)) if d < 45.0 => {
            find(&|l| l.turns & TURN_LEFT != 0 && l.kind != LaneKind::Express).unwrap_or_else(
                || {
                    // A center turn lane doubles as the left-turn lane.
                    let center = (0..e.lanes.len())
                        .find(|&i| e.lanes[i].kind == LaneKind::CenterTurn)
                        .map(|i| e.lane_offset(i) as f64);
                    center.map_or(lanes[0].0, |o| if forward { o } else { -o })
                },
            )
        }
        Some((Move::Left, d)) if d < 170.0 => lanes
            .iter()
            .find(|(_, l)| l.kind == LaneKind::Drive && through(l))
            .map_or(lanes[0].0, |l| l.0),
        Some((Move::KeepLeft, d)) if d < 500.0 => lanes[0].0,
        Some((Move::Right, d)) if d < 45.0 => {
            find(&|l| l.turns & TURN_RIGHT != 0).unwrap_or(rightmost)
        }
        Some((Move::KeepRight, d)) if d < 700.0 => {
            if d < 120.0 {
                rightmost
            } else {
                find(&|l| l.kind == LaneKind::Drive).unwrap_or(rightmost)
            }
        }
        _ if express => find(&|l| l.kind == LaneKind::Express)?,
        _ => return None,
    };
    Some(lane)
}

/// The lane in which a bus stays near a stop, by position in `lanes`: a bus
/// lane, or the rightmost lane which goes on.
fn stop_lane(lanes: &[(f64, Lane)]) -> Option<usize> {
    let through = |l: &Lane| l.turns == 0 || l.turns & TURN_THROUGH != 0;
    let bus = |l: &Lane| l.kind == LaneKind::Bus && (through(l) || l.turns == TURN_RIGHT);
    let find = |f: &dyn Fn(&Lane) -> bool| lanes.iter().rposition(|(_, l)| f(l));
    find(&bus)
        .or_else(|| find(&|l| l.kind == LaneKind::Drive && through(l)))
        .or(lanes.len().checked_sub(1))
}

/// Drops places where a published shape runs back a little way and then forward
/// over the same street or track again.
pub fn unfold(shape: &[DVec2]) -> Vec<DVec2> {
    const LONGEST: f64 = 500.0;
    let mut pts = shape.to_vec();
    pts.dedup_by(|a, b| a.distance(*b) < 0.1);
    let turns_back = |pts: &[DVec2], i: usize| {
        let (a, b) = (pts[i] - pts[i - 1], pts[i + 1] - pts[i]);
        a.normalize_or_zero().dot(b.normalize_or_zero()) < -0.85
    };
    let mut i = 1;
    while i + 1 < pts.len() {
        let cum = geom::cumulative(&pts);
        let again = (i + 1..pts.len() - 1)
            .take_while(|&k| cum[k] - cum[i] < LONGEST)
            .find(|&k| turns_back(&pts, k));
        let (true, Some(k)) = (turns_back(&pts, i), again) else {
            i += 1;
            continue;
        };
        // Where the shape comes past the first turn again.
        let reach = cum[k] + 1.5 * (cum[k] - cum[i]) + 10.0;
        let past = (k..pts.len() - 1)
            .take_while(|&n| cum[n] < reach)
            .map(|n| (geom::seg_dist(pts[i], pts[n], pts[n + 1]).0, n + 1))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match past {
            Some((d, n)) if d < 10.0 => {
                pts.drain(i + 1..n);
                pts.dedup_by(|a, b| a.distance(*b) < 0.1);
            }
            _ => i += 1,
        }
    }
    pts
}

/// Stop positions along a polyline: near each stop, in order, and close to
/// the schedule's hint (a fraction of the total length).
pub fn locate(pts: &[DVec2], cum: &[f64], stops: &[(DVec2, f64)]) -> Vec<f64> {
    let total = cum[cum.len() - 1];
    let cands: Vec<Vec<(f64, f64)>> = stops
        .iter()
        .map(|&(p, hint)| {
            // Local minima of the distance to the polyline.
            let d: Vec<(f64, f64)> = pts
                .windows(2)
                .enumerate()
                .map(|(i, w)| {
                    let (d, t) = geom::seg_dist(p, w[0], w[1]);
                    (d, cum[i] + (cum[i + 1] - cum[i]) * t)
                })
                .collect();
            let mut v: Vec<(f64, f64)> = (0..d.len())
                .filter(|&i| {
                    (i == 0 || d[i].0 <= d[i - 1].0) && (i + 1 == d.len() || d[i].0 <= d[i + 1].0)
                })
                .map(|i| d[i])
                .collect();
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            let best = v[0].0;
            v.retain(|c| c.0 < best + 60.0);
            v.truncate(12);
            v.into_iter()
                .map(|(d, s)| {
                    let off = if hint >= 0.0 {
                        (s - hint * total).abs()
                    } else {
                        0.0
                    };
                    (s, d * d / 50.0 + off / 40.0)
                })
                .collect()
        })
        .collect();
    let mut cost: Vec<Vec<(f64, usize)>> = Vec::new();
    for (i, c) in cands.iter().enumerate() {
        let row = c
            .iter()
            .map(|&(s, e)| {
                if i == 0 {
                    return (e, 0);
                }
                cost[i - 1]
                    .iter()
                    .enumerate()
                    .map(|(k, &(v, _))| {
                        let back = (cands[i - 1][k].0 - s).max(0.0);
                        (v + e + if back > 0.0 { 50.0 + back } else { 0.0 }, k)
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .unwrap()
            })
            .collect();
        cost.push(row);
    }
    let mut out = vec![0.0; stops.len()];
    let Some(last) = cost.last() else {
        return out;
    };
    let mut k = (0..last.len())
        .min_by(|&a, &b| last[a].0.total_cmp(&last[b].0))
        .unwrap();
    for i in (0..stops.len()).rev() {
        out[i] = cands[i][k].0;
        k = cost[i][k].1;
    }
    for i in 1..out.len() {
        out[i] = f64::max(out[i], out[i - 1]);
    }
    out
}

#[derive(Clone, Copy)]
struct Control {
    p: DVec2,
    z: f64,
    leg: usize,
    /// Offset polylines meet at a corner here.
    corner: f64,
    /// Of the turn at the corner.
    radius: f64,
    /// The bus steers hard at walking speed.
    tight: bool,
    /// A bus stands here before the trip begins.
    stands: bool,
}

/// Meters from the front of a bus to the steered axle, which follows the path.
/// A bus which stands in a bay steers out from there.
const AXLE: f64 = 2.4;

/// Meters of straight way for a bus which stands where a trip begins.
const LENGTH: f64 = 19.0;

/// Whether buses wait beside the lane of a busway.
fn gate_lane(e: &RoadEdge) -> bool {
    e.class == RoadClass::Busway && e.lanes.iter().any(|l| l.kind == LaneKind::Parking)
}

/// How a bus gets to a stop beside the lane.
enum Way {
    /// Along the curb for this many meters.
    Curb(f64),
    /// Straight in along the line of a bay, at an angle with this slope.
    /// In a hall for coaches, also the place along the road where the turn into
    /// the hall ends.
    Bay(f64, Bay, Option<f64>),
}

/// A stop beside the lane, in meters along the road.
struct Bump {
    at: f64,
    /// Where the stop stands along its street.
    stop: f64,
    /// Meters right of the lane.
    shift: f64,
    /// Meters before the stop where the bus begins to move over.
    far: f64,
    way: Way,
}

fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Bump {
    /// Slope of the way out of a bay, past the curb ahead.
    const OUT: f64 = 0.36;

    fn new(at: f64, stop: f64, shift: f64, far: f64, way: Way) -> Self {
        Self {
            at,
            stop,
            shift,
            far,
            way,
        }
    }

    /// Meters right of the lane at `s`, where the lane is at `p` and leads
    /// toward `dir`.
    fn offset(&self, s: f64, p: DVec2, dir: DVec2) -> f64 {
        let d = s - self.at;
        match &self.way {
            Way::Curb(near) if d < -near => self.shift * ease((d + self.far) / (self.far - near)),
            Way::Curb(_) => self.shift * ease(1.0 - (d - 1.0) / 16.0),
            Way::Bay(slope, bay, hall) => {
                let across = -geom::left(dir).perp_dot(bay.along);
                if d < -self.far - 10.0 || across < 0.7 {
                    return 0.0;
                }
                let line = (bay.front - p).perp_dot(bay.along) / across;
                let out = (d + AXLE).max(0.0);
                let left = if hall.is_some() {
                    full_lock(*slope, out)
                } else {
                    Self::OUT * out
                };
                // The rear has to clear the corner before the bus moves over.
                let clear = hall.map_or(f64::INFINITY, |turn| 0.45 * (s - turn - 9.0));
                (line - slope * out - left).min(clear).max(0.0)
            }
        }
    }
}

/// Meters which the front axle of a 45 ft coach gets to the left of its place in
/// a bay, `x` meters along the road, with the wheels turned as far as possible.
fn full_lock(slope: f64, x: f64) -> f64 {
    const WHEELBASE: f64 = 8.08;
    const RADIUS: f64 = 13.3;
    /// Then the driver begins to straighten out.
    const STEEPEST: f64 = std::f64::consts::FRAC_PI_4;
    let from = (WHEELBASE / RADIUS).asin() - slope.atan();
    let to = (x / RADIUS + from.sin()).min(STEEPEST.sin()).asin();
    let straight = x - RADIUS * (to.sin() - from.sin());
    RADIUS * (from.cos() - to.cos()) + straight * to.tan()
}

/// Whether coaches stand in slanted bays beside a road, which has room to pass
/// them.
fn coach_bays(e: &RoadEdge) -> bool {
    e.class == RoadClass::Busway && e.lanes.len() == 1
}

/// `drifts` holds an entry for every edge of the legs, and `patterns` lists
/// each pattern's stops as `(position, hint)`.
pub fn bus_path(
    m: &Matcher,
    roads: &Roads,
    drifts: &HashMap<usize, Drift>,
    legs: &[Leg],
    shape: &[DVec2],
    dem: &Raster,
    patterns: &[Vec<(DVec2, f64)>],
) -> Path {
    let g = leg_geometry(m, legs, &|i| roads.edges[i].z.clone(), shape, dem);
    let n = g.len();
    let attr = |i: usize| g[i].edge.map(|(e, f)| (&roads.edges[e].attr, f));

    let corners: Vec<f64> = (0..n).map(|i| corner(&g, i)).collect();
    // The maneuver at the end of each leg.
    let moves: Vec<Option<Move>> = (0..n)
        .map(|i| {
            g.get(i + 1)?;
            let a = corners[i];
            if a.abs() > CORNER {
                return Some(if a > 0.0 { Move::Left } else { Move::Right });
            }
            let ((cur, fwd), (nx, _)) = (attr(i)?, attr(i + 1)?);
            if !nx.link || cur.link {
                return None;
            }
            // A ramp: compare with the road's continuation.
            let node = if fwd { cur.to.0 } else { cur.from.0 };
            let (ei, en) = (g[i].edge?.0 as u32, g[i + 1].edge?.0 as u32);
            roads.nodes[node as usize]
                .edges
                .iter()
                .filter(|&&e| e != ei && e != en)
                .find(|&&e| {
                    let e = &roads.edges[e as usize].attr;
                    e.class.drivable_here() && e.from.0 == node
                })
                .map(|&e| {
                    let ramp = g[i + 1..].iter().flat_map(|l| &l.pts);
                    let ramp = onward(ramp.map(|p| p.truncate()));
                    if angle(onward(ahead_of(roads, e).into_iter()), ramp) > 0.0 {
                        Move::KeepLeft
                    } else {
                        Move::KeepRight
                    }
                })
                .or(Some(Move::KeepRight))
        })
        .collect();
    // The next maneuver, with the distance from the end of the leg.
    let mut ahead: Vec<Option<(Move, f64)>> = vec![None; n];
    let mut carry: Option<(Move, f64)> = None;
    for i in (0..n).rev() {
        carry = match moves[i] {
            Some(m) => Some((m, 0.0)),
            None => carry,
        };
        ahead[i] = carry;
        carry = carry.map(|(m, d)| (m, d + g[i].len));
    }
    // Long freeway runs use the express lanes between ramps.
    let mut express = vec![false; n];
    let freeway =
        |i: usize| attr(i).is_some_and(|(e, _)| e.class == RoadClass::Motorway && !e.link);
    let mut i = 0;
    while i < n {
        if !freeway(i) {
            i += 1;
            continue;
        }
        let mut j = i;
        while j < n && freeway(j) {
            j += 1;
        }
        let total: f64 = g[i..j].iter().map(|l| l.len).sum();
        let mut at = 0.0;
        if total > 3000.0 {
            for k in i..j {
                let mid = at + g[k].len / 2.0;
                express[k] = mid > 700.0 && total - mid > 900.0;
                at += g[k].len;
            }
        }
        i = j;
    }

    // Stops along the whole centerline.
    let center: Vec<DVec2> = g
        .iter()
        .flat_map(|l| l.pts.iter().map(|p| p.truncate()))
        .collect();
    let center_cum = geom::cumulative(&center);
    let mut leg_start = Vec::with_capacity(n + 1);
    let mut k = 0;
    for l in &g {
        leg_start.push(center_cum[k]);
        k += l.pts.len();
    }
    leg_start.push(center_cum[center_cum.len() - 1]);
    let placed: Vec<Vec<f64>> = (patterns.iter())
        .map(|stops| locate(&center, &center_cum, stops))
        .collect();
    let stops_at = |i: usize| {
        let near = leg_start[i] - AT_STOP..leg_start[i + 1] + AT_STOP;
        placed.iter().flatten().any(|s| near.contains(s))
    };

    let set: Vec<Option<f64>> = (0..n)
        .map(|i| attr(i).and_then(|(e, f)| set_lane(e, f, ahead[i], express[i])))
        .collect();
    let way: Vec<Stretch> = (0..n)
        .map(|i| {
            let lanes = attr(i).map_or(vec![], |(e, f)| bus_lanes(e, f));
            let off = |k: usize, to: f64| (lanes[k].0 - to).abs();
            let keep = match set[i] {
                Some(to) => (0..lanes.len()).min_by(|&a, &b| off(a, to).total_cmp(&off(b, to))),
                None if stops_at(i) => stop_lane(&lanes),
                None => None,
            };
            Stretch {
                length: g[i].len,
                through: moves[i].is_none(),
                keep,
                lanes,
            }
        })
        .collect();
    let chosen = choose_lanes(&way);
    let mut base: Vec<f64> = (0..n)
        .map(|i| {
            let lane = set[i].or(chosen[i].map(|k| way[i].lanes[k].0));
            let lane = lane.unwrap_or(0.0);
            past_bays(&g[i], lane, attr(i).is_some_and(|(e, _)| coach_bays(e)))
        })
        .collect();

    for i in 0..n {
        let node = g[i].pts[g[i].pts.len() - 1].truncate();
        let at = |p: &(f64, f64)| project(p.0, p.1).distance(node) < 15.0;
        if corners[i] > -CORNER || !WIDE_TURNS.iter().any(at) {
            continue;
        }
        let mut out = 0.0;
        for k in i + 1..n {
            let Some((e, forward)) = attr(k).filter(|_| out < SWING) else {
                break;
            };
            if let [.., second, _] = bus_lanes(e, forward)[..] {
                base[k] = second.0;
            }
            out += g[k].len;
        }
    }

    // How far the lane of a leg has moved aside, `s` meters into the leg.
    let lanes: Vec<Option<usize>> = (0..n)
        .map(|i| {
            let (e, forward) = attr(i)?;
            let right = if forward { base[i] } else { -base[i] };
            let off = |l: usize| (f64::from(e.lane_offset(l)) - right).abs();
            (0..e.lanes.len()).min_by(|&a, &b| off(a).total_cmp(&off(b)))
        })
        .collect();
    let along = |i: usize, s: f64| {
        let (from, to) = g[i].along;
        from + (to - from) * s / g[i].len.max(0.1)
    };
    let aside = |i: usize, s: f64| -> f64 {
        let (Some((e, forward)), Some(lane)) = (g[i].edge, lanes[i]) else {
            return 0.0;
        };
        let by = drifts[&e].lane(lane, along(i, s));
        if forward { by } else { -by }
    };

    let mut bumps: Vec<Bump> = Vec::new();
    for (stops, placed) in patterns.iter().zip(&placed) {
        for (&s, &(p, _)) in placed.iter().zip(stops) {
            let i = (leg_start.partition_point(|&a| a <= s).max(1) - 1).min(n - 1);
            let Some((e, _)) = attr(i) else {
                continue;
            };
            if e.class == RoadClass::Motorway && !e.link {
                continue;
            }
            let (q, d) = geom::point_at(&center, &center_cum, s);
            let right = -d.perp_dot(p - q);
            // The rear has to clear the corner of a right turn before the bus
            // moves over.
            let turn = (0..i).rev().find(|&k| corners[k].abs() > CORNER);
            let room = match turn {
                Some(k) if corners[k] < 0.0 => (s - leg_start[k + 1] - 4.0).max(14.0),
                _ => f64::INFINITY,
            };
            let to_curb = |far: f64, near: f64| {
                let far = far.min(room);
                (far, near.min(far - 12.0).max(2.0))
            };
            let into = s - leg_start[i];
            let lane = base[i] + aside(i, into);
            if let Some(bay) = bay_at(p) {
                let slope = -d.perp_dot(bay.along) / d.dot(bay.along).max(0.5);
                let shift = right - lane;
                if slope < SLIGHT {
                    let (far, near) = to_curb(36.0, 14.0);
                    bumps.push(Bump::new(s, s, shift.max(0.0), far, Way::Curb(near)));
                    continue;
                }
                if shift > 0.1 {
                    let far = shift / slope;
                    let at = s + (p - q).dot(d);
                    let turned = turn.map_or(f64::NEG_INFINITY, |k| leg_start[k + 1]);
                    let hall = coach_bays(e).then_some(turned);
                    bumps.push(Bump::new(
                        at,
                        s,
                        shift,
                        far,
                        Way::Bay(slope, bay.clone(), hall),
                    ));
                    continue;
                }
            }
            // The pavement widens toward a wider road ahead.
            let wide = g[i].edge.map(|(e, _)| &drifts[&e]);
            let half = wide.map_or(0.0, |w| w.half(e, along(i, into)));
            let shift = if busways::platform(e) {
                // Up to the platform at the right of the bus lane.
                e.lanes[0].width as f64 / 2.0 - CURB_GAP
            } else if busways::center_running(e) && right < half + 1.0 {
                continue;
            } else {
                half - CURB_GAP - lane
            };
            if (right > 0.5 || busways::platform(e)) && (0.1..7.0).contains(&shift) {
                // Bays follow closely, and buses pass those which stand there.
                let (far, near) = if gate_lane(e) {
                    (24.0, 7.0)
                } else {
                    (36.0, 14.0)
                };
                let (far, near) = to_curb(far, near);
                bumps.push(Bump::new(s, s, shift, far, Way::Curb(near)));
            }
        }
    }
    bumps.sort_by(|a, b| a.at.total_cmp(&b.at));
    bumps.dedup_by(|a, b| (a.at - b.at).abs() < 1.0);
    let bumps_near = |s: f64| {
        let from = bumps.partition_point(|b| b.at < s - 20.0);
        bumps[from..].iter().take_while(move |b| b.at < s + 45.0)
    };
    // Only for stops on the same street, between the corners at `s0` and `s1`.
    let bump_at = |s: f64, p: DVec2, dir: DVec2, (s0, s1): (f64, f64)| {
        let here = bumps_near(s).filter(|b| (s0..=s1).contains(&b.stop));
        here.map(|b| b.offset(s, p, dir)).fold(0.0, f64::max)
    };
    let in_bay = |s: f64| {
        bumps_near(s).any(|b| match b.way {
            Way::Bay(.., hall) => {
                (-12.0..if hall.is_some() { 20.0 } else { 10.0 }).contains(&(s - b.at))
            }
            Way::Curb(_) => false,
        })
    };

    // A left turn across a divided road begins at the stop line, and passes
    // to the left of whoever turns left from the other side.
    let radius = |i: usize| {
        if corners[i] < CORNER {
            return RADIUS;
        }
        let inside = |k: usize| {
            attr(k).is_some_and(|(e, _)| {
                let [a, b] = [e.from, e.to].map(|n| roads.nodes[n.ix()].junction);
                a.is_some() && a == b
            })
        };
        let length = |legs: &mut dyn Iterator<Item = usize>| {
            let within = legs.take_while(|&k| inside(k));
            within.map(|k| g[k].len).sum::<f64>()
        };
        let room = length(&mut (0..=i).rev()).min(length(&mut (i + 1..n)));
        let turn = (corners[i] / 2.0).tan();
        ((room + 6.0) / turn).clamp(RADIUS, 28.0)
    };

    // Runs of legs between corners become offset polylines, joined where
    // they intersect.
    let mut runs: Vec<(Vec<Control>, f64)> = Vec::new();
    let mut i = 0;
    while i < n {
        let mut j = i;
        while j + 1 < n && corners[j].abs() <= CORNER {
            j += 1;
        }
        let (s0, s1) = (leg_start[i], leg_start[j + 1]);
        // Lane changes as eased steps.
        let mut steps: Vec<(f64, f64, f64, usize)> = Vec::new();
        for k in i..j {
            let d = base[k + 1] + aside(k + 1, 0.0) - base[k] - aside(k, g[k].len);
            if d.abs() < 0.01 {
                continue;
            }
            let fast = attr(k).is_some_and(|(e, _)| e.speed_limit > 20.0);
            let want = d.abs() * if fast { 24.0 } else { 10.0 };
            let at = leg_start[k + 1];
            let into_turn = matches!(ahead[k + 1], Some((_, d)) if d < 45.0);
            let len = want.clamp(12.0, 110.0);
            // Meters for which the bus keeps about the same lane.
            let stays = |legs: &mut dyn Iterator<Item = usize>, lane: f64| {
                legs.take_while(|&l| (base[l] - lane).abs() < 2.0)
                    .map(|l| g[l].len)
                    .sum::<f64>()
            };
            let behind = 0.9 * stays(&mut (i..=k).rev(), base[k]);
            let room = stays(&mut (k + 1..=j), base[k + 1]);
            let stop = bumps.partition_point(|b| b.at < at);
            // The bus leaves a stop, or pulls up to one, in one lane.
            let left = stop.checked_sub(1).map_or(s0, |s| bumps[s].at + 2.0);
            let next = bumps.get(stop).map_or(s1, |b| b.at - b.far);
            let (a, b) = if into_turn {
                let b = at + len.min((0.6 * room).max(8.0));
                // Several lanes take more room than the last block has.
                ((at - 6.0).min((b - 6.0 * d.abs()).max(at - behind)), b)
            } else {
                let a = (at - (len / 2.0).min(behind)).max(left.min(at - 2.0));
                (a, (a + len).min(at + 0.9 * room).min(next.max(at + 6.0)))
            };
            steps.push((a, b.max(a + 4.0), d, k));
        }
        let mut run = Vec::new();
        for leg in i..=j {
            let l = &g[leg];
            let flat: Vec<DVec2> = l.pts.iter().map(|p| p.truncate()).collect();
            let cum = geom::cumulative(&flat);
            let zs: Vec<f64> = l.pts.iter().map(|p| p.z).collect();
            let count = (l.len / STEP).ceil().max(1.0) as usize;
            for k in usize::from(leg > i)..=count {
                let s = l.len * k as f64 / count as f64;
                let (p, _) = geom::point_at(&flat, &cum, s);
                // Average the heading so that offsets turn bends smoothly.
                let a = geom::point_at(&flat, &cum, (s - 2.0).max(0.0)).0;
                let b = geom::point_at(&flat, &cum, (s + 2.0).min(l.len)).0;
                let mut d = (b - a).normalize_or(l.start_dir);
                if s < 2.0 && leg > i {
                    d = (d + g[leg - 1].end_dir).normalize_or(d);
                } else if l.len - s < 2.0 && leg < j {
                    d = (d + g[leg + 1].start_dir).normalize_or(d);
                }
                let at = (leg_start[leg] + s).clamp(s0, s1);
                let lane = base[leg]
                    + aside(leg, s)
                    + steps
                        .iter()
                        .map(|&(a, b, d, k)| {
                            let there = if leg > k { 1.0 } else { 0.0 };
                            d * (ease((at - a) / (b - a)) - there)
                        })
                        .sum::<f64>();
                let p = p - geom::left(d) * lane;
                run.push(Control {
                    p: p - geom::left(d) * bump_at(at, p, d, (s0, s1)),
                    z: geom::lerp_at(&cum, &zs, s),
                    leg,
                    corner: 0.0,
                    radius: RADIUS,
                    tight: in_bay(at),
                    stands: false,
                });
            }
        }
        runs.push((run, if i > 0 { radius(i - 1) } else { RADIUS }));
        i = j + 1;
    }
    let mut ctl: Vec<Control> = Vec::new();
    for (run, radius) in runs {
        join(&mut ctl, run, radius);
    }
    let end = |last: bool| {
        let stops = patterns.first()?;
        let stop = if last { stops.last() } else { stops.first() };
        bay_at(stop?.0)
    };
    // Some shapes begin where the bus waits before the first stop.
    let at_stop = |b: &&Bay| {
        ctl.first().is_some_and(|c| {
            let q = c.p - b.front;
            q.perp_dot(b.along).abs() < 12.0 && q.length() < 60.0
        })
    };
    // Others begin on the street above, and come down to the bay.
    let above = |b: &&Bay| {
        let high = ctl.first().map_or(0.0, |c| c.z);
        ctl.iter()
            .any(|c| c.p.distance(b.front) < 4.0 && high - c.z > 2.0)
    };
    if let Some(bay) = end(false).filter(at_stop).filter(|b| !above(b)) {
        back_up(&mut ctl, bay);
    } else if attr(0).is_some_and(|(e, _)| gate_lane(e))
        && bumps.first().is_some_and(|b| b.at < 1.0)
        && let Some(&Control { p, leg, .. }) = ctl.first()
    {
        stand(&mut ctl, p, g[0].start_dir, STEP, leg);
    }
    // A path cut to a small build may end far from the last stop.
    let near = |b: &&Bay| ctl.last().is_some_and(|c| c.p.distance(b.front) < 200.0);
    if let Some(bay) = end(true).filter(near) {
        let ahead = |c: &Control| (c.p - bay.front).dot(bay.along);
        while ctl.last().is_some_and(|c| ahead(c) > -AXLE) {
            ctl.pop();
        }
        if let Some(last) = ctl.last().copied() {
            ctl.extend([-1.6, -0.8, 0.0, 0.7, 1.4].map(|s| Control {
                p: bay.front + bay.along * s,
                ..last
            }));
        }
    }
    // At speed, even a small shift takes a long way.
    finish(ctl, 6.0, |leg| {
        let speed = attr(leg).map_or(0.0, |(e, _)| f64::from(e.speed_limit));
        if speed > 20.0 {
            (0.6 * speed).min(20.0)
        } else {
            6.0
        }
    })
}

fn bay_at(stop: DVec2) -> Option<&'static Bay> {
    let bays = &measured().bays;
    bays.iter().find(|b| b.mark().distance(stop) < 0.01)
}

/// Moves a lane, in meters right of the centerline, off to the left of buses
/// which stand in slanted bays there or a little farther on.
fn past_bays(leg: &LegGeom, lane: f64, coaches: bool) -> f64 {
    const HALF: f64 = 1.3;
    let (length, room) = if coaches { (13.84, 1.5) } else { (12.2, 0.35) };
    let pts: Vec<DVec2> = leg.pts.iter().map(|p| p.truncate()).collect();
    let beside = |bay: &Bay| {
        let rear = bay.front - bay.along * length + geom::left(bay.along) * HALF;
        let near = pts.windows(2).map(|w| {
            let (off, t) = geom::seg_dist(rear, w[0], w[1]);
            (off, w[0].lerp(w[1], t), (w[1] - w[0]).normalize_or_zero())
        });
        let (_, q, d) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let right = -d.perp_dot(rear - q);
        let along = d.dot(rear - q).abs() < 20.0
            && d.dot(bay.along) > 0.8
            && -d.perp_dot(bay.along) > SLIGHT;
        (along && right.abs() < 12.0).then_some(right - HALF - room)
    };
    let least = measured().bays.iter().filter_map(beside);
    least.fold(lane, f64::min).max(lane - 3.5)
}

/// Begins the way at a bay a bus length before the stop, so that the bus stands
/// at the angle of the bay.
fn back_up(ctl: &mut Vec<Control>, bay: &Bay) {
    let ahead = |c: &Control| (c.p - bay.front).dot(bay.along);
    // The lane may begin a little farther back.
    let Some(first) = ctl.first().copied().filter(|c| ahead(c) > -LENGTH - 5.0) else {
        return;
    };
    let from = ctl.iter().position(|c| ahead(c) > -AXLE + 0.8);
    let from = from.unwrap_or(0);
    ctl.drain(..from);
    stand(ctl, bay.front, bay.along, AXLE, first.leg);
}

/// Begins the way with a straight line `along` a standing bus, from the rear to
/// `reach` meters behind the front.
fn stand(ctl: &mut Vec<Control>, front: DVec2, along: DVec2, reach: f64, leg: usize) {
    let next = ctl[0];
    let far = ctl[8.min(ctl.len() - 1)];
    let grade = (far.z - next.z) / far.p.distance(next.p).max(5.0);
    let count = ((LENGTH - reach) / STEP).ceil() as usize;
    let behind = (0..=count).rev().map(|k| {
        let back = reach + (LENGTH - reach) * k as f64 / count as f64;
        Control {
            p: front - along * back,
            z: next.z - grade * back,
            leg,
            corner: 0.0,
            tight: true,
            stands: true,
            ..next
        }
    });
    ctl.splice(0..0, behind);
}

trait Drivable {
    fn drivable_here(self) -> bool;
}
impl Drivable for RoadClass {
    fn drivable_here(self) -> bool {
        self <= RoadClass::Tertiary
    }
}

/// Appends `b` to `a`, cutting both at the point where they cross.
fn join(a: &mut Vec<Control>, mut b: Vec<Control>, radius: f64) {
    const REACH: usize = 27;
    if a.is_empty() {
        *a = b;
        return;
    }
    if b.len() < 2 || a.len() < 2 {
        a.append(&mut b);
        return;
    }
    let na = a.len();
    let da = (a[na - 1].p - a[na - 2].p).normalize_or_zero();
    let db = (b[1].p - b[0].p).normalize_or_zero();
    let turn = angle(da, db).abs();
    let mut tail: Vec<DVec2> = a[na.saturating_sub(REACH)..].iter().map(|c| c.p).collect();
    let tail_from = na - tail.len();
    tail.push(a[na - 1].p + da * 25.0);
    let mut head: Vec<DVec2> = vec![b[0].p - db * 25.0];
    head.extend(b.iter().take(REACH).map(|c| c.p));
    let mut best: Option<(f64, usize, usize, DVec2)> = None;
    for i in 0..tail.len() - 1 {
        for j in 0..head.len() - 1 {
            if let Some((t, _)) = geom::seg_cross(tail[i], tail[i + 1], head[j], head[j + 1]) {
                let x = tail[i].lerp(tail[i + 1], t);
                let d = x.distance(a[na - 1].p) + x.distance(b[0].p);
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, i, j, x));
                }
            }
        }
    }
    let (z, leg) = (a[na - 1].z, a[na - 1].leg);
    let corner = if turn < 2.6 {
        (turn / 2.0).tan().min(1.4)
    } else {
        1.2
    };
    if let Some((_, i, j, x)) = best {
        a.truncate(tail_from + i + 1);
        // Head index 0 is the extension before the first point.
        b.drain(..j);
        // Fill the extensions, so that spacing stays even.
        let from = a[a.len() - 1].p;
        fill(a, from, x, z, leg);
        a.push(Control {
            p: x,
            z,
            leg,
            corner,
            radius,
            tight: false,
            stands: false,
        });
        let to = b.first().map(|c| (c.p, c.z, c.leg));
        if let Some((to, z, leg)) = to {
            fill(a, x, to, z, leg);
        }
    } else {
        let to = b[0].p;
        let from = a[na - 1].p;
        (a[na - 1].corner, a[na - 1].radius) = (corner, radius);
        fill(a, from, to, z, leg);
        (b[0].corner, b[0].radius) = (corner, radius);
    }
    a.append(&mut b);
}

fn fill(a: &mut Vec<Control>, from: DVec2, to: DVec2, z: f64, leg: usize) {
    let n = (from.distance(to) / STEP) as usize;
    for k in 1..n {
        a.push(Control {
            p: from.lerp(to, k as f64 / n as f64),
            z,
            leg,
            corner: 0.0,
            radius: RADIUS,
            tight: false,
            stands: false,
        });
    }
}

fn bends_right(p: &[DVec2], i: usize) -> bool {
    let (a, b) = (p[i.saturating_sub(4)], p[(i + 4).min(p.len() - 1)]);
    (p[i] - a).perp_dot(b - p[i]) < 0.0
}

/// Meters over which the path spreads a change of direction: `stiffness` near
/// corners, and `cruise` of the leg elsewhere.
fn finish(ctl: Vec<Control>, stiffness: f64, cruise: impl Fn(usize) -> f64) -> Path {
    let mut ctl = ctl;
    let first = ctl[0].leg;
    ctl.dedup_by(|b, a| {
        let close = a.p.distance(b.p) < 0.2;
        if close && b.corner > a.corner {
            (a.corner, a.radius) = (b.corner, b.radius);
        }
        close
    });
    let p: Vec<DVec2> = ctl.iter().map(|c| c.p).collect();
    let s = geom::cumulative(&p);
    let n = p.len();
    if n < 3 {
        let pts: Vec<DVec3> = ctl.iter().map(|c| c.p.extend(c.z)).collect();
        let total = s[n - 1];
        return Path {
            pts,
            dist: s,
            legs: vec![(first, 0.0, total)],
        };
    }
    let mut w: Vec<f64> = (0..n)
        .map(|i| {
            let length = (s[(i + 1).min(n - 1)] - s[i.saturating_sub(1)]) / 2.0;
            // The way out must not pull the standing bus off the curb.
            if ctl[i].stands {
                100.0 * length
            } else {
                length
            }
        })
        .collect();
    let corners: Vec<usize> = (0..n).filter(|&i| ctl[i].corner > 0.0).collect();
    let to_corner = |i: usize| {
        let k = corners.partition_point(|&c| c < i);
        let near = [k.checked_sub(1), Some(k)].into_iter().flatten();
        near.filter_map(|k| corners.get(k))
            .map(|&c| (s[c] - s[i]).abs())
            .fold(f64::INFINITY, f64::min)
    };
    let mut k4: Vec<f64> = (0..n)
        .map(|i| {
            if ctl[i].tight {
                return BAY.powi(4);
            }
            let far = ((to_corner(i) - 30.0) / 60.0).clamp(0.0, 1.0);
            (stiffness + (cruise(ctl[i].leg) - stiffness) * far).powi(4)
        })
        .collect();
    for (c, &i) in corners.iter().enumerate() {
        let room = [
            c.checked_sub(1)
                .map_or(s[i], |j| (s[i] - s[corners[j]]) * 0.55),
            corners
                .get(c + 1)
                .map_or(s[n - 1] - s[i], |&j| (s[j] - s[i]) * 0.55),
        ];
        // The bus swings wide around a curb which reaches out past the lanes.
        let curbs = &measured().curbs;
        let squeezed = |c: &Curb| c.line.iter().any(|q| q.distance(p[i]) < 11.0);
        let radius = ctl[i].radius;
        let (radius, stiffness) = if bends_right(&p, i) && curbs.iter().any(squeezed) {
            (radius * 0.54, 3.0)
        } else {
            (radius, stiffness)
        };
        let free = radius * ctl[i].corner;
        for (side, room) in room.into_iter().enumerate() {
            let free = free.min(room).max(0.5);
            let range: Box<dyn Iterator<Item = usize>> = if side == 0 {
                Box::new((0..=i).rev())
            } else {
                Box::new(i..n)
            };
            for k in range {
                let d = (s[k] - s[i]).abs();
                if d > free * 1.3 || ctl[k].stands {
                    break;
                }
                let f = ((d / free - 0.8) / 0.5).clamp(0.0, 1.0);
                w[k] *= 1e-4 + f * f;
                k4[k] = stiffness.powi(4);
            }
        }
    }
    let xs: Vec<f64> = p.iter().map(|p| p.x).collect();
    let ys: Vec<f64> = p.iter().map(|p| p.y).collect();
    let zs: Vec<f64> = ctl.iter().map(|c| c.z).collect();
    let flat = vec![1.0; n];
    let (x, y, z) = (
        geom::smooth(&s, &xs, &w, &k4),
        geom::smooth(&s, &ys, &w, &k4),
        geom::smooth(&s, &zs, &flat, &vec![100.0; n]),
    );
    let full: Vec<DVec3> = (0..n).map(|i| DVec3::new(x[i], y[i], z[i])).collect();
    let flat: Vec<DVec2> = full.iter().map(|p| p.truncate()).collect();
    let cum = geom::cumulative(&flat);
    let mut legs: Vec<(usize, f64, f64)> = Vec::new();
    for (c, &d) in ctl.iter().zip(&cum) {
        match legs.last_mut() {
            Some(l) if l.0 >= c.leg => l.2 = d,
            Some(l) => {
                let start = l.2;
                legs.push((c.leg, start, d));
            }
            None => legs.push((c.leg, 0.0, d)),
        }
    }
    let keep = geom::simplify(&full, 0.02, 0.03, 25.0);
    let pts: Vec<DVec3> = keep.iter().map(|&i| full[i]).collect();
    // Distances of the simplified line, with leg extents rescaled to match.
    let flat: Vec<DVec2> = pts.iter().map(|p| p.truncate()).collect();
    let dist = geom::cumulative(&flat);
    let old: Vec<f64> = keep.iter().map(|&i| cum[i]).collect();
    for l in &mut legs {
        l.1 = geom::lerp_at(&old, &dist, l.1);
        l.2 = geom::lerp_at(&old, &dist, l.2);
    }
    Path { pts, dist, legs }
}

pub fn rail_path(
    m: &Matcher,
    z: &dyn Fn(usize) -> Vec<f64>,
    legs: &[Leg],
    shape: &[DVec2],
    dem: &Raster,
) -> Path {
    let mut ctl = Vec::new();
    for (leg, l) in leg_geometry(m, legs, z, shape, dem).iter().enumerate() {
        let flat: Vec<DVec2> = l.pts.iter().map(|p| p.truncate()).collect();
        let cum = geom::cumulative(&flat);
        let zs: Vec<f64> = l.pts.iter().map(|p| p.z).collect();
        let n = (l.len / 2.5).ceil().max(1.0) as usize;
        for k in usize::from(leg > 0)..=n {
            let s = l.len * k as f64 / n as f64;
            ctl.push(Control {
                p: geom::point_at(&flat, &cum, s).0,
                z: geom::lerp_at(&cum, &zs, s),
                leg,
                corner: 0.0,
                radius: RADIUS,
                tight: false,
                stands: false,
            });
        }
    }
    finish(ctl, 5.0, |_| 5.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bus_turns_out_of_a_bay_at_the_front_axle() {
        let bay = Bay {
            stop_id: String::new(),
            front: DVec2::new(3.0, 100.0),
            along: DVec2::new(0.2, 1.0).normalize(),
            sign: DVec2::ZERO,
        };
        let bay = Bump::new(100.0, 100.0, 3.0, 15.0, Way::Bay(0.2, bay, None));
        let offset = |s: f64| bay.offset(s, DVec2::Y * s, DVec2::Y);
        assert_eq!(offset(80.0), 0.0);
        let slope = |s: f64| (offset(s + 0.1) - offset(s)) / 0.1;
        assert!((slope(90.0) - 0.2).abs() < 1e-6);
        assert!((slope(100.0 - AXLE + 0.1) + Bump::OUT).abs() < 1e-6);
        assert_eq!(offset(110.0), 0.0);
    }

    #[test]
    fn a_coach_leaves_a_bay_on_the_circle_of_the_front_axle() {
        let slope = 0.2;
        let (w, r) = (8.08, 13.3);
        let steer = f64::asin(w / r) - f64::atan(slope);
        let left = |x: f64| full_lock(slope, x);
        assert_eq!(left(0.0), 0.0);
        assert!((left(0.001) / 0.001 - steer.tan()).abs() < 1e-3);
        // The center of the circle, seen from the start.
        let (x, y) = (-r * steer.sin(), r * steer.cos());
        assert!(((3.0 - x).hypot(left(3.0) - y) - r).abs() < 1e-9);
        assert!((left(21.0) - left(20.0) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_kink_is_no_corner() {
        let legs = |points: &[(f64, f64)]| -> Vec<LegGeom> {
            let points = points.windows(2).map(|w| {
                let [a, b] = [w[0], w[1]].map(|(x, y)| DVec2::new(x, y));
                let dir = (b - a).normalize();
                LegGeom {
                    pts: vec![a.extend(0.0), b.extend(0.0)],
                    len: a.distance(b),
                    start_dir: dir,
                    end_dir: dir,
                    edge: None,
                    along: (0.0, 0.0),
                }
            });
            points.collect()
        };
        // The street jogs by two meters at a crossing.
        let jog = legs(&[
            (0.0, 0.0),
            (60.0, 0.0),
            (66.0, 2.0),
            (72.0, -1.5),
            (130.0, 0.0),
        ]);
        assert!(angle(jog[1].end_dir, jog[2].start_dir).abs() > CORNER);
        assert_eq!(corner(&jog, 1), 0.0);
        // A turn whose corner is cut by a short leg.
        let turn = legs(&[(0.0, 0.0), (60.0, 0.0), (66.0, 6.0), (66.0, 70.0)]);
        assert!(corner(&turn, 0) > CORNER && corner(&turn, 1) > CORNER);
        // A turn over a gap which the map leaves in the new street.
        let mut gap = legs(&[(0.0, 0.0), (60.0, 0.0), (62.0, 0.0), (60.0, 90.0)]);
        gap.remove(1);
        gap[1].pts[0].x = 60.0;
        gap[1].pts[0].y = 22.0;
        assert!(corner(&gap, 0) > CORNER);
    }

    #[test]
    fn unfolding_keeps_a_vehicle_going_forward() {
        let line = |xs: &[f64]| -> Vec<DVec2> { xs.iter().map(|&x| DVec2::new(x, 0.0)).collect() };
        let folded = line(&[0.0, 500.0, 700.0, 450.0, 700.0, 450.0, 710.0, 1500.0]);
        let out = unfold(&folded);
        assert!(out.windows(2).all(|w| w[0].x < w[1].x), "{out:?}");
        assert_eq!((out[0].x, out[out.len() - 1].x), (0.0, 1500.0));
        // A line may end where it turns back.
        let end = line(&[0.0, 5000.0, 3000.0]);
        assert_eq!(unfold(&end), end);
    }
}
