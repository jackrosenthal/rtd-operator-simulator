//! Shortest routes over the road graph.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use glam::{DVec2, DVec3};
use rtd_core::network::PathLeg;
use rtd_core::world::*;
use rustc_hash::FxHashMap;

use crate::path::{RoadPath, Turn, arrival, headings};
use crate::{LaneHit, World, angle_between};

/// Faster than any speed limit in the district, in m/s.
const TOP_SPEED: f64 = 36.0;
/// Seconds that a forbidden turn costs, which leaves a way out of places where
/// the map is wrong.
const FORBIDDEN: f64 = 240.0;
/// Meters between two streets below which a bus cannot turn from one back along
/// the other.
const U_TURN: f32 = 32.0;
/// The same through a parking lot, whose aisles bend too tightly.
const LOT_TURN: f32 = 150.0;
/// Seconds of detour which a bus prefers to a way through a lot.
const THROUGH_LOT: f64 = 240.0;
/// Radians from which a bend is a corner, and from which no bus gets around in
/// one go.
const CORNER: f64 = 0.5;
const ACUTE: f64 = 2.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Driver {
    Car,
    /// Prefers arterials, avoids tight turns, and may use bus lanes and
    /// busways.
    Bus,
}

#[derive(Clone, Debug)]
pub struct Route {
    /// `(edge, forward)`, in travel order.
    pub edges: Vec<(EdgeIx, bool)>,
    /// Meters along the first edge's `points` to the start, and along the last
    /// edge's to the finish.
    pub from: f64,
    pub to: f64,
    /// Estimated seconds.
    pub time: f64,
    pub length: f64,
}

impl Route {
    /// Goes on with a route which starts where this one ends.
    fn join(mut self, next: Route) -> Option<Self> {
        if self.edges.last() != next.edges.first() {
            return None;
        }
        self.edges.extend(&next.edges[1..]);
        self.to = next.to;
        self.time += next.time;
        self.length += next.length;
        Some(self)
    }

    fn doubles(&self) -> bool {
        let mut edges: Vec<_> = self.edges.iter().map(|e| e.0).collect();
        edges.sort_unstable();
        edges.windows(2).any(|w| w[0] == w[1])
    }
}

/// Cost of using a road class, as a multiple of the travel time.  `None` bars
/// the driver.
fn preference(driver: Driver, class: RoadClass) -> Option<f64> {
    use RoadClass::*;
    let (car, bus) = match class {
        Motorway | Trunk | Primary | Secondary => (1.0, 1.0),
        Tertiary => (1.0, 1.2),
        Residential => (1.3, 3.0),
        Service => (2.0, 4.0),
        Alley | ParkingAisle => (4.0, 10.0),
        Busway => (0.0, 1.0),
        Pedestrian | Cycleway | Footway => (0.0, 0.0),
    };
    let cost = match driver {
        Driver::Car => car,
        Driver::Bus => bus,
    };
    (cost > 0.0).then_some(cost)
}

fn in_lot(class: RoadClass) -> bool {
    use RoadClass::{Alley, ParkingAisle, Service};
    matches!(class, Service | Alley | ParkingAisle)
}

fn usable(driver: Driver, lane: &Lane) -> bool {
    match lane.kind {
        LaneKind::Drive | LaneKind::Express => true,
        LaneKind::Bus => driver == Driver::Bus,
        _ => false,
    }
}

fn permits(driver: Driver, edge: &RoadEdge, forward: bool) -> bool {
    edge.lanes
        .iter()
        .any(|l| l.forward == forward && usable(driver, l))
}

/// Seconds for the turn from one edge to the next, or `None` when no lane
/// permits the turn.
fn turn_cost(
    driver: Driver,
    a: (&RoadEdge, bool),
    b: (&RoadEdge, bool),
    dead_end: bool,
) -> Option<f64> {
    let angle = angle_between(headings(b.0, b.1).0, headings(a.0, a.1).1);
    let turn = Turn::from_angle(angle);
    let marked =
        a.0.lanes
            .iter()
            .filter(|l| l.forward == a.1 && usable(driver, l))
            .try_fold(0, |all, l| (l.turns != 0).then_some(all | l.turns));
    // Markings bind only when every lane has one.  Short edges inside an
    // intersection carry partial markings, so a violation is a cost.
    let banned = marked.is_some_and(|m| {
        let needs = match turn {
            Turn::Through => return false,
            Turn::Left => TURN_LEFT,
            Turn::Right => TURN_RIGHT,
            Turn::UTurn => TURN_UTURN | TURN_LEFT,
        };
        m & needs == 0
    });
    let base = match (turn, driver) {
        // Even a loop through a parking lot is better than backing up.
        (Turn::UTurn, Driver::Bus) if dead_end => 50.0 * FORBIDDEN,
        (Turn::UTurn, Driver::Bus) => return None,
        (Turn::UTurn, Driver::Car) => 60.0,
        (Turn::Left, _) => 10.0,
        (Turn::Right, _) => 5.0,
        (Turn::Through, _) => 0.0,
    };
    let sharp = driver == Driver::Bus && angle.abs() > 2.1 && !dead_end;
    let wait = match arrival(a.0, a.1).1 {
        Control::Signal => 8.0,
        Control::AllWayStop | Control::MinorStop => 6.0,
        _ => 0.0,
    };
    let sign = if banned { FORBIDDEN } else { 0.0 };
    Some(base + wait + sign + if sharp { 60.0 } else { 0.0 })
}

struct Open {
    /// Cost so far plus the least remaining cost.
    total: f64,
    state: u32,
}

impl PartialEq for Open {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Open {}
impl PartialOrd for Open {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Open {
    fn cmp(&self, o: &Self) -> Ordering {
        // Reversed: `BinaryHeap` pops the greatest.
        (o.total.total_cmp(&self.total)).then(o.state.cmp(&self.state))
    }
}

impl World {
    /// The lane nearest to a point which the driver may use, within 100 m.
    pub fn lane_for(&self, p: DVec3, heading: Option<f64>, driver: Driver) -> Option<LaneHit> {
        let roads = &*self.roads;
        self.lanes.nearest(roads, p, heading, 100.0, |e, kind| {
            preference(driver, roads.edges[e.ix()].class).is_some()
                && (matches!(kind, LaneKind::Drive | LaneKind::Express)
                    || kind == LaneKind::Bus && driver == Driver::Bus)
        })
    }

    /// Fastest route between two points, or `None` when no road lies within
    /// 100 m or no route exists.  Takes about 10 ms across town, and up to a
    /// second across the district, so call from a background thread.
    pub fn route(&self, from: DVec3, to: DVec3, driver: Driver) -> Option<Route> {
        self.route_between(from, None, to, None, driver)
    }

    /// Like [`World::route`], leaving in the direction of `heading`, and
    /// giving up on ways longer than `most` seconds.
    pub fn route_from(
        &self,
        from: DVec3,
        heading: Option<f64>,
        to: DVec3,
        most: f64,
        driver: Driver,
    ) -> Option<Route> {
        self.search(from, heading, to, None, most, driver)
    }

    /// Like [`World::route`], leaving in the direction of `heading`, and
    /// arriving in the direction of `facing`.
    pub fn route_between(
        &self,
        from: DVec3,
        heading: Option<f64>,
        to: DVec3,
        facing: Option<f64>,
        driver: Driver,
    ) -> Option<Route> {
        self.search(from, heading, to, facing, f64::INFINITY, driver)
    }

    fn search(
        &self,
        from: DVec3,
        heading: Option<f64>,
        to: DVec3,
        facing: Option<f64>,
        most: f64,
        driver: Driver,
    ) -> Option<Route> {
        let roads = &*self.roads;
        let near = |p, heading| self.lane_for(p, heading, driver);
        let (start, goal) = (near(from, heading)?, near(to, facing)?);
        let arriving = roads.edges[goal.edge.ix()].lanes[goal.lane].forward;
        let ends = |forward: bool| facing.is_none() || forward == arriving;

        let lengths = &self.lengths;
        let travel = |e: u32, meters: f64| {
            let edge = &roads.edges[e as usize];
            let factor = preference(driver, edge.class).unwrap_or(1.0);
            (meters / (edge.speed_limit as f64).clamp(3.0, TOP_SPEED) * factor).max(0.0)
        };
        let target = to.truncate();
        let at = |state: u32| {
            let edge = &roads.edges[(state / 2) as usize];
            let p = roads.nodes[arrival(edge, state % 2 == 1).0.ix()].pos;
            DVec2::new(p[0] as f64, p[1] as f64)
        };
        // State: twice the edge, plus one when traveling forward.  The cost
        // covers the whole edge.
        let mut best: FxHashMap<u32, (f64, u32)> = FxHashMap::default();
        let mut open = BinaryHeap::new();
        let mut found: Option<(f64, u32)> = None;
        let first = &roads.edges[start.edge.ix()];
        for forward in [true, false] {
            let leaving = roads.edges[start.edge.ix()].lanes[start.lane].forward;
            if !permits(driver, first, forward) || heading.is_some() && forward != leaving {
                continue;
            }
            let state = start.edge.0 * 2 + forward as u32;
            let whole = lengths[start.edge.ix()] as f64;
            let ahead = goal.dist - start.dist;
            if goal.edge == start.edge && (ahead >= 0.0) == forward && ends(forward) {
                let time = travel(start.edge.0, ahead.abs());
                if found.is_none_or(|f| time < f.0) {
                    found = Some((time, state));
                }
            }
            let left = if forward {
                whole - start.dist
            } else {
                start.dist
            };
            let cost = travel(start.edge.0, left);
            best.insert(state, (cost, u32::MAX));
            open.push(Open {
                total: cost + at(state).distance(target) / TOP_SPEED,
                state,
            });
        }
        let direct = found.is_some();
        while let Some(Open { total, state }) = open.pop() {
            if total > most || found.is_some_and(|f| total >= f.0) {
                break;
            }
            let cost = best[&state].0;
            if total > cost + at(state).distance(target) / TOP_SPEED + 1e-6 {
                continue;
            }
            let (e, forward) = (state / 2, state % 2 == 1);
            let edge = &roads.edges[e as usize];
            let node = &roads.nodes[arrival(edge, forward).0.ix()];
            let exits = || {
                node.edges.iter().flat_map(|&n| {
                    let next = &roads.edges[n.ix()];
                    let node = arrival(edge, forward).0;
                    [(true, next.from == node), (false, next.to == node)]
                        .into_iter()
                        .filter(move |x| x.1)
                        .map(move |x| (n, x.0))
                        .filter(|&(n, f)| {
                            let next = &roads.edges[n.ix()];
                            preference(driver, next.class).is_some() && permits(driver, next, f)
                        })
                })
            };
            let dead_end = exits().all(|(n, _)| n.0 == e);
            for (n, f) in exits() {
                if n.0 == e && !dead_end {
                    continue;
                }
                let next = &roads.edges[n.ix()];
                let Some(mut turn) = turn_cost(driver, (edge, forward), (next, f), dead_end) else {
                    continue;
                };
                let via = arrival(edge, forward).0;
                if roads.forbids(EdgeIx(e), via, n, driver == Driver::Bus) {
                    turn += FORBIDDEN;
                }
                if driver == Driver::Bus {
                    turn += self.turning_back(&best, state, headings(next, f).0);
                    if in_lot(next.class) && !in_lot(edge.class) {
                        turn += THROUGH_LOT;
                    }
                }
                let whole = lengths[n.ix()] as f64;
                if n == goal.edge && ends(f) {
                    let part = if f { goal.dist } else { whole - goal.dist };
                    let time = cost + turn + travel(n.0, part);
                    if found.is_none_or(|b| time < b.0) {
                        found = Some((time, n.0 * 2 + f as u32));
                        best.insert(u32::MAX, (time, state));
                    }
                }
                let reached = cost + turn + travel(n.0, whole);
                let key = n.0 * 2 + f as u32;
                if best.get(&key).is_none_or(|b| reached < b.0) {
                    best.insert(key, (reached, state));
                    open.push(Open {
                        total: reached + at(key).distance(target) / TOP_SPEED,
                        state: key,
                    });
                }
            }
        }
        let (time, last) = found?;
        let mut edges = vec![(EdgeIx(last / 2), last % 2 == 1)];
        // `best[MAX]` holds the state before the goal, unless the start edge
        // leads straight to the goal.
        if let Some(&(t, mut state)) = best.get(&u32::MAX)
            && (!direct || t == time)
        {
            while state != u32::MAX {
                edges.push((EdgeIx(state / 2), state % 2 == 1));
                state = best[&state].1;
            }
        }
        edges.reverse();
        let (from, to) = (start.dist, goal.dist);
        let length = if edges.len() == 1 {
            (to - from).abs()
        } else {
            let end = edges.len() - 1;
            let whole = |i: usize| lengths[edges[i].0.ix()] as f64;
            let first = if edges[0].1 { whole(0) - from } else { from };
            let last = if edges[end].1 { to } else { whole(end) - to };
            first + last + (1..end).map(whole).sum::<f64>()
        };
        Some(Route {
            edges,
            from,
            to,
            time,
            length,
        })
    }

    /// Seconds which a bus pays when the way to `state`, and out along `heading`,
    /// makes a U-turn in several steps, e.g., through the crossing of a divided
    /// street or a parking lot.  `best` holds the state before each.
    fn turning_back(&self, best: &FxHashMap<u32, (f64, u32)>, mut state: u32, heading: f64) -> f64 {
        let edge = |state: u32| &self.roads.edges[(state / 2) as usize];
        let back = |before: f64| angle_between(heading, before).abs() > ACUTE;
        let cost = 3.0 * FORBIDDEN;
        let (mut meters, mut most) = (0.0, U_TURN);
        loop {
            if in_lot(edge(state).class) {
                most = LOT_TURN;
            }
            // The end of a turn lane may bend.
            let points = &edge(state).points;
            let point = |i: usize| {
                let i = if state % 2 == 1 {
                    points.len() - 1 - i
                } else {
                    i
                };
                DVec2::new(points[i][0].into(), points[i][1].into())
            };
            let mut left = f64::from(U_TURN - meters);
            for i in 1..points.len() {
                let step = point(i - 1) - point(i);
                if left < 0.0 {
                    break;
                }
                if i > 1 && back(step.to_angle()) {
                    return cost;
                }
                left -= step.length();
            }
            meters += self.lengths[(state / 2) as usize];
            state = best[&state].1;
            if meters > most || state == u32::MAX {
                return 0.0;
            }
            if back(headings(edge(state), state % 2 == 1).1) {
                return cost;
            }
        }
    }

    /// Like [`World::route_between`], through places in order, each passed in
    /// the direction given.  Leaves out places which would take the route over
    /// a street twice.
    pub fn route_via(
        &self,
        (from, heading): (DVec3, Option<f64>),
        via: &[(DVec3, f64)],
        (to, facing): (DVec3, Option<f64>),
        driver: Driver,
    ) -> Option<Route> {
        let mut ways: Vec<((DVec3, Option<f64>), Route)> = Vec::new();
        let onward = |ways: &[((DVec3, Option<f64>), Route)], to: DVec3, facing| {
            let Some(((p, h), way)) = ways.last() else {
                return self.route_between(from, heading, to, facing, driver);
            };
            let next = self.route_between(*p, *h, to, facing, driver)?;
            way.clone().join(next).filter(|w| !w.doubles())
        };
        for &(p, h) in via {
            if let Some(way) = onward(&ways, p, Some(h)) {
                ways.push(((p, Some(h)), way));
            }
        }
        loop {
            let way = onward(&ways, to, facing);
            if way.is_some() || ways.pop().is_none() {
                return way;
            }
        }
    }

    /// The line to drive past places in order, and the distance of each along
    /// the line.  Reaches a place in the direction given where possible.
    pub fn path_past(
        &self,
        places: &[(DVec3, Option<f64>)],
        driver: Driver,
    ) -> Option<(RoadPath, Vec<f64>)> {
        let mut whole: Option<Route> = None;
        let mut along = vec![0.0];
        let (mut from, mut heading) = *places.first()?;
        // The edge with each place, and the meters along the edge's `points`.
        let mut calls = Vec::new();
        for &(to, facing) in &places[1..] {
            let leg = self
                .route_between(from, heading, to, facing, driver)
                .or_else(|| self.route_between(from, heading, to, None, driver))?;
            let path = self.route_path(&leg, driver);
            let end = path.length();
            along.push(along[along.len() - 1] + end);
            let (p, h) = path.at(end);
            (from, heading) = (p, Some(h));
            whole = Some(match whole {
                None => leg,
                Some(mut w) => {
                    let joined = w.edges.last() == leg.edges.first();
                    w.edges.extend(&leg.edges[usize::from(joined)..]);
                    w.to = leg.to;
                    w
                }
            });
            if let Some(w) = &whole {
                if calls.is_empty() {
                    calls.push((0, w.from));
                }
                calls.push((w.edges.len() - 1, w.to));
            }
        }
        let path = self.path_calling(&whole?, driver, &calls);
        let scale = path.length() / along[along.len() - 1].max(1.0);
        let mut last = 0.0;
        for (d, (p, _)) in along.iter_mut().zip(places) {
            let guess = *d * scale;
            let within = (guess - 60.0).max(last)..(guess + 60.0).max(last + 1.0);
            *d = path.project(p.truncate(), within).0.max(last);
            last = *d;
        }
        Some((path, along))
    }

    /// The lane for each edge of a route, at the least cost in meters of driving
    /// left of the rightmost lane.
    fn choose_lanes(
        &self,
        route: &Route,
        driver: Driver,
        calls: &[(usize, f64)],
    ) -> Vec<Option<usize>> {
        /// Cost of one meter to the side, so that an extra lane on the right is
        /// worthwhile from about 250 m.
        const SHIFT: f64 = 36.0;
        const WRONG: f64 = 600.0;
        /// Cost of a merge out of a lane which ends.
        const MERGE: f64 = 250.0;
        /// Meters before a right turn, and around a stop, in the right lane.
        const RIGHT: f64 = 200.0;
        const STOP: f64 = 60.0;
        let edge = |i: usize| &self.roads.edges[route.edges[i].0.ix()];
        let length = |i: usize| f64::from(self.lengths[route.edges[i].0.ix()]);
        let n = route.edges.len();
        // From right to left, with the offsets to the right of the centerline.
        let choices: Vec<Vec<(usize, f64)>> = (0..n)
            .map(|i| {
                let (e, forward) = (edge(i), route.edges[i].1);
                let lanes = (0..e.lanes.len())
                    .filter(|&l| e.lanes[l].forward == forward && usable(driver, &e.lanes[l]));
                let offset = |l| f64::from(e.lane_offset(l));
                // Lanes run left to right along `points`.
                if forward {
                    lanes.rev().map(|l| (l, offset(l))).collect()
                } else {
                    lanes.map(|l| (l, -offset(l))).collect()
                }
            })
            .collect();
        let turns: Vec<Turn> = (1..n)
            .map(|i| {
                let (_, before) = headings(edge(i - 1), route.edges[i - 1].1);
                let (after, _) = headings(edge(i), route.edges[i].1);
                Turn::from_angle(angle_between(after, before))
            })
            .collect();
        // Lanes for turns only, except for buses in bus lanes.
        let leaves = |i: usize, k: usize| {
            let lane = &edge(i).lanes[choices[i][k].0];
            let turns = lane.turns & (TURN_LEFT | TURN_THROUGH | TURN_RIGHT);
            lane.kind != LaneKind::Bus && turns != 0 && turns & TURN_THROUGH == 0
        };
        let general = |i: usize| {
            let (e, choices) = (edge(i), &choices[i]);
            let lanes = (0..choices.len()).rev();
            lanes.filter(move |&k| e.lanes[choices[k].0].kind != LaneKind::Bus)
        };
        // Lanes of edge `i` with those of the next edge which they lead to.  The
        // traffic links lanes in the same way.
        let onto = |i: usize| -> Vec<(usize, usize)> {
            let from: Vec<usize> = general(i).filter(|&k| !leaves(i, k)).collect();
            let to: Vec<usize> = general(i + 1).collect();
            let pairs = |skip: usize| -> Vec<(usize, usize)> {
                let more = from.len() > to.len();
                let (a, b) = if more { (skip, 0) } else { (0, skip) };
                let ahead = to.iter().skip(b).copied();
                from.iter().skip(a).copied().zip(ahead).collect()
            };
            let aside = |p: &(usize, usize)| (choices[i][p.0].1 - choices[i + 1][p.1].1).abs();
            (0..=from.len().abs_diff(to.len()))
                .map(pairs)
                .min_by(|a, b| {
                    let [a, b] = [a, b].map(|p| p.iter().map(aside).sum::<f64>());
                    a.total_cmp(&b)
                })
                .unwrap_or_default()
        };
        let mut held = vec![false; n];
        for &(c, at) in calls {
            held[c] = true;
            let ahead = if route.edges[c].1 { length(c) - at } else { at };
            let before = (0..c).rev().collect::<Vec<_>>();
            for (mut gone, others) in [(length(c) - ahead, before), (ahead, (c + 1..n).collect())] {
                for i in others {
                    if gone > STOP {
                        break;
                    }
                    held[i] = true;
                    gone += length(i);
                }
            }
        }
        // Meters from the end of each edge to a right turn.
        let mut to_right = f64::INFINITY;
        let mut best: Vec<Vec<(f64, usize)>> = vec![Vec::new(); n];
        for i in (0..n).rev() {
            let turn = turns.get(i);
            to_right = match turn {
                Some(Turn::Right) => 0.0,
                Some(Turn::Through) => to_right + length(i + 1),
                _ => f64::INFINITY,
            };
            let right = held[i] || to_right < RIGHT;
            let through = turn == Some(&Turn::Through);
            let links = if through { onto(i) } else { Vec::new() };
            best[i] = (choices[i].iter().enumerate())
                .map(|(k, &(l, offset))| {
                    let mut cost = k as f64 * if right { WRONG } else { length(i) };
                    if through && !right && leaves(i, k) {
                        cost += WRONG;
                    }
                    let ends = through
                        && edge(i).lanes[l].kind != LaneKind::Bus
                        && !links.iter().any(|p| p.0 == k);
                    if ends {
                        cost += MERGE;
                    }
                    let next = choices.get(i + 1).into_iter().flatten().enumerate();
                    let onward = next.map(|(m, &(_, o))| {
                        let shift = if through { (o - offset).abs() } else { 0.0 };
                        (best[i + 1][m].0 + SHIFT * shift, m)
                    });
                    let (rest, m) = onward
                        .min_by(|a, b| a.0.total_cmp(&b.0))
                        .unwrap_or_default();
                    (cost + rest, m)
                })
                .collect();
        }
        let first = best.first().into_iter().flatten().enumerate();
        let mut at = first
            .min_by(|a, b| a.1.0.total_cmp(&b.1.0))
            .map_or(0, |b| b.0);
        (0..n)
            .map(|i| {
                let lane = choices[i].get(at).map(|c| c.0);
                at = best[i].get(at).map_or(0, |b| b.1);
                lane
            })
            .collect()
    }

    /// The line to drive along a route.  Keeps right, except where a lane is for
    /// turns only, or soon ends.
    pub fn route_path(&self, route: &Route, driver: Driver) -> RoadPath {
        self.path_calling(
            route,
            driver,
            &[(0, route.from), (route.edges.len() - 1, route.to)],
        )
    }

    /// The same, in the rightmost lane around the places in `calls`: an edge of
    /// the route, and the meters along the edge's `points`.
    fn path_calling(&self, route: &Route, driver: Driver, calls: &[(usize, f64)]) -> RoadPath {
        let roads = &*self.roads;
        let last = route.edges.len() - 1;
        let lanes = self.choose_lanes(route, driver, calls);
        let mut lines: Vec<Vec<DVec3>> = Vec::with_capacity(route.edges.len());
        for (i, &(e, forward)) in route.edges.iter().enumerate() {
            let edge = &roads.edges[e.ix()];
            let whole = self.lengths[e.ix()] as f64;
            let start = if i == 0 {
                route.from
            } else if forward {
                0.0
            } else {
                whole
            };
            let end = if i == last {
                route.to
            } else if forward {
                whole
            } else {
                0.0
            };
            let right = lanes[i].map_or(0.0, |l| edge.lane_offset(l) as f64);
            let mut line = slice(edge, start, end, right);
            line.dedup_by(|b, a| a.distance(*b) < 1e-3);
            lines.push(corners(line));
        }
        // One curve bridges the short edges within an intersection.
        let mut kept = vec![0];
        for i in 1..=last {
            let from = kept[kept.len() - 1];
            if i == last || length(&lines[i]) > SHORT || !smooth(&lines[from], &lines[i + 1]) {
                kept.push(i);
            }
        }
        let mut bends = Vec::with_capacity(kept.len());
        let slight: Vec<bool> = kept
            .windows(2)
            .map(|w| {
                let (a, b) = (&lines[w[0]], &lines[w[1]]);
                smooth(a, b) && turn(a, b) < CORNER
            })
            .collect();
        for (n, w) in kept.windows(2).enumerate() {
            // The next bend needs the rest of an edge between two bends, and a
            // corner needs more than a slight bend.
            let share = |i: usize, slight: bool| match i {
                _ if i == 0 || i == last => 0.95,
                _ if slight => 0.8,
                _ => 0.48,
            };
            let corner = !slight[n];
            let before = corner && n > 0 && slight[n - 1];
            let after = corner && slight.get(n + 1) == Some(&true);
            let room =
                [(w[0], before), (w[1], after)].map(|(k, s)| length(&lines[k]) * share(k, s));
            let (before, after) = lines.split_at_mut(w[1]);
            bends.push(bend(&mut before[w[0]], &mut after[0], room));
        }
        let mut points: Vec<DVec3> = Vec::new();
        let mut dist: Vec<f64> = Vec::new();
        let mut add = |list: &[DVec3]| -> f64 {
            for &p in list {
                let step = points.last().map_or(0.0, |q| q.distance(p));
                if points.is_empty() || step > 0.01 {
                    dist.push(dist.last().copied().unwrap_or(0.0) + step);
                    points.push(p);
                }
            }
            dist.last().copied().unwrap_or(0.0)
        };
        let mut legs = Vec::with_capacity(route.edges.len());
        let mut start = 0.0;
        for (n, &i) in kept.iter().enumerate() {
            add(&lines[i]);
            let next = kept.get(n + 1).copied().unwrap_or(i + 1);
            let bend = bends.get(n).map_or(&[][..], |b| b);
            // The edges share the curve between them.
            let parts = next - i + 1;
            for (k, &(e, forward)) in route.edges[i..next].iter().enumerate() {
                let share = |k: usize| k * bend.len() / parts;
                let end = add(&bend[share(k)..share(k + 1)]);
                legs.push(PathLeg {
                    edge: Some(e.0),
                    forward,
                    start: start as f32,
                    end: end as f32,
                });
                start = end;
            }
            add(&bend[(parts - 1) * bend.len() / parts..]);
        }
        if points.len() == 1 {
            points.push(points[0]);
            dist.push(0.0);
        }
        RoadPath::new(roads, points, dist, legs)
    }
}

fn length(line: &[DVec3]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Bends the corners within an edge.
fn corners(line: Vec<DVec3>) -> Vec<DVec3> {
    let mut parts = vec![Vec::new()];
    for (i, &p) in line.iter().enumerate() {
        if let Some(part) = parts.last_mut() {
            part.push(p);
        }
        if i > 0 && i + 1 < line.len() {
            let (before, after) = ((p - line[i - 1]).truncate(), (line[i + 1] - p).truncate());
            if (CORNER..ACUTE).contains(&before.angle_to(after).abs()) {
                parts.push(vec![p]);
            }
        }
    }
    let room: Vec<f64> = parts.iter().map(|p| length(p) * 0.48).collect();
    let mut out = Vec::new();
    let mut parts = parts.into_iter();
    let mut a = parts.next().unwrap_or_default();
    for (mut b, room) in parts.zip(room.windows(2)) {
        let curve = bend(&mut a, &mut b, [room[0], room[1]]);
        out.extend(a);
        out.extend(curve);
        a = b;
    }
    out.extend(a);
    out
}

/// Edges at most this long may lie within an intersection.
const SHORT: f64 = 20.0;

/// Lanes meet this far before the middle of a wide intersection.
const OVERLAP: f64 = 20.0;

/// Radians between the end of `a` and the start of `b`.
fn turn(a: &[DVec3], b: &[DVec3]) -> f64 {
    match (a, b) {
        ([.., p, q], [r, s, ..]) => (*q - *p).truncate().angle_to((*s - *r).truncate()).abs(),
        _ => 0.0,
    }
}

/// Whether one curve can lead from the end of `a` to the start of `b`.
fn smooth(a: &[DVec3], b: &[DVec3]) -> bool {
    let ([.., p, q], [r, s, ..]) = (a, b) else {
        return false;
    };
    let da = (*q - *p).truncate().normalize_or_zero();
    let db = (*s - *r).truncate().normalize_or_zero();
    let gap = (*r - *q).truncate();
    let turn = turn(a, b);
    if gap.length() > 45.0 {
        return false;
    }
    if turn > CORNER {
        // From the end of `a` to where the lines cross, and on to `b`.
        let along = gap.perp_dot(db) / da.perp_dot(db);
        let onward = -gap.perp_dot(da) / da.perp_dot(db);
        turn < ACUTE && along.min(onward) > -OVERLAP
    } else {
        da.dot(gap).min(db.dot(gap)) > -OVERLAP && da.perp_dot(gap).abs() < 6.0
    }
}

/// Shortens the end of a line by `cut` meters, or lengthens the line.
fn trim(line: &mut Vec<DVec3>, mut cut: f64) {
    while let [.., p, q] = line[..] {
        let step = q.distance(p);
        if cut < step || line.len() == 2 {
            let f = cut / step.max(1e-6);
            *line.last_mut().expect("two points") = q.lerp(p, f.min(0.98));
            return;
        }
        cut -= step;
        line.pop();
    }
}

/// Where the lines of two edges meet, cuts both back by at most `room`
/// meters, and returns a smooth way across.
fn bend(a: &mut Vec<DVec3>, b: &mut Vec<DVec3>, room: [f64; 2]) -> Vec<DVec3> {
    /// Turning radius along the line.
    const RADIUS: f64 = 13.0;
    /// Meters forward for every meter to the side.
    const EASE: f64 = 6.0;
    let ([.., p, q], [r, s, ..]) = (&a[..], &b[..]) else {
        return Vec::new();
    };
    let (q, r) = (*q, *r);
    let da = (q - p).truncate().normalize_or_zero();
    let db = (s - r).truncate().normalize_or_zero();
    let turn = da.perp_dot(db).atan2(da.dot(db)).abs();
    let gap = (r - q).truncate();
    let cuts = if turn > 2.6 {
        return Vec::new();
    } else if turn > CORNER {
        // The lines cross `along` meters past the end of the first.
        let along = gap.perp_dot(db) / da.perp_dot(db);
        let behind = gap.perp_dot(da) / da.perp_dot(db);
        let cut = RADIUS * (turn / 2.0).tan().min(1.4);
        [cut - along, cut + behind]
    } else {
        let aside = da.perp_dot(gap).abs();
        let overlap = -da.dot(gap).min(0.0);
        if aside < 0.05 && turn < 0.03 && overlap < 0.05 {
            return Vec::new();
        }
        let ease = (EASE * aside / 2.0 + 2.0).max(RADIUS * (turn / 2.0).tan());
        [ease + overlap / 2.0; 2]
    };
    trim(a, cuts[0].min(room[0]));
    b.reverse();
    trim(b, cuts[1].min(room[1]));
    b.reverse();
    let (from, to) = (a[a.len() - 1], b[0]);
    let reach = from.distance(to);
    // Close to an arc.
    let handle = if turn > 0.2 {
        reach * (turn / 4.0).tan() / (1.5 * (turn / 2.0).sin())
    } else {
        reach / 3.0
    };
    let (c, d) = (from + da.extend(0.0) * handle, to - db.extend(0.0) * handle);
    let n = (reach / 1.5).ceil().max(2.0) as usize;
    (1..n)
        .map(|k| {
            let t = k as f64 / n as f64;
            let u = 1.0 - t;
            let p =
                from * u.powi(3) + c * (3.0 * u * u * t) + d * (3.0 * u * t * t) + to * t.powi(3);
            p.truncate().extend(from.z + (to.z - from.z) * t)
        })
        .collect()
}

/// Points of an edge from one distance to another, in either order, shifted
/// `right` meters to the right of the edge's own direction.
fn slice(edge: &RoadEdge, start: f64, end: f64, right: f64) -> Vec<DVec3> {
    let p = |i: usize| DVec3::from(edge.points[i].map(f64::from));
    let (lo, hi) = (start.min(end), start.max(end));
    let mut out = Vec::new();
    let mut last: Option<DVec2> = None;
    let mut at = 0.0;
    for i in 1..edge.points.len() {
        let (a, d) = (p(i - 1), p(i) - p(i - 1));
        let length = d.truncate().length();
        if length < 1e-6 {
            continue;
        }
        let (f0, f1) = ((lo - at) / length, (hi - at) / length);
        at += length;
        if f0 > 1.0 || f1 < 0.0 {
            continue;
        }
        let (f0, f1) = (f0.max(0.0), f1.min(1.0));
        if hi - lo > 1e-3 && (f1 - f0) * length < 1e-3 {
            continue;
        }
        let side = DVec2::new(d.y, -d.x) / length;
        let from = match last.replace(side) {
            // The shifted lines meet at one point.
            Some(before) if before.angle_to(side).abs() < 2.0 => {
                out.pop();
                let corner = (before + side) / (1.0 + before.dot(side));
                let meet = (a + d * f0).truncate() + corner * right;
                // Inside a bend, the shift may turn short segments around.
                let backward = |q: &DVec3| {
                    let step = meet - q.truncate();
                    step.length() < 10.0 && step.dot(before.perp()) < 0.0
                };
                while out.last().is_some_and(backward) {
                    out.pop();
                }
                corner
            }
            _ => side,
        };
        out.push(a + d * f0 + (from * right).extend(0.0));
        out.push(a + d * f1 + (side * right).extend(0.0));
    }
    if start > end {
        out.reverse();
    }
    out
}
