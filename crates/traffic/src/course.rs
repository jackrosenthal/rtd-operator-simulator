//! The line a vehicle follows, and what the line passes.

use std::collections::VecDeque;
use std::sync::{Arc, OnceLock};

use glam::{DVec2, DVec3};
use rtd_core::world::{Control, EdgeIx, JunctionIx, RoadClass, RoadEdge, RoadGraph};
use rtd_world::surface::ribbon::{minor, street};
use rtd_world::{RoadPath, Turn};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::geom::Line;
use crate::shoulder::{Strip, strips};
use crate::streets::{Cut, Hub, Link, Move, Next, Road, Street, Streets};
use crate::vehicle::Kind;

/// An intersection on a course.  Distances are course meters.
#[derive(Clone, Debug)]
pub struct Gate {
    pub hub: Arc<Hub>,
    /// Position in [`Hub::moves`], when the graph has the move.
    pub mv: Option<u8>,
    pub arm: Option<u8>,
    /// Lane on the way out, when known.
    pub to: Option<u8>,
    pub control: Control,
    pub turn: Turn,
    /// Stop line, and the end of the intersection.
    pub enter: f64,
    pub exit: f64,
}

/// A fixed line: a scheduled shape, or a computed route.
#[derive(Debug)]
pub struct Track {
    /// Shoulders on which a bus may pass slow traffic.
    pub strips: Vec<Strip>,
    pub line: Line,
    /// Start of each stretch, its speed limit, and its road.
    limits: Vec<(f64, f64, Option<Road>)>,
    points: Vec<Point>,
    /// Curbs where the track enters a street from a driveway or a bus lane
    /// outside of any intersection, and where the track is across.
    joins: Vec<(f64, f64)>,
    /// Where a bus on a right turn needs lanes of traffic the other way, along
    /// the front axle.
    pub against: Vec<(f64, f64)>,
}

/// An intersection on a track, worked out when someone comes near.
#[derive(Debug)]
struct Point {
    at: f64,
    exit: f64,
    junction: JunctionIx,
    approach: EdgeIx,
    next: Option<EdgeIx>,
    control: Control,
    turn: Turn,
    gate: OnceLock<Gate>,
}

/// Intersections reach at most this far from their nodes.
const WIDEST: f64 = 65.0;

impl Track {
    pub fn new(graph: &RoadGraph, path: &RoadPath) -> Self {
        let line = Line::new(path.points.iter().copied());
        // Road paths measure in three dimensions.
        let scale = line.len() / path.length().max(1e-6);
        let mut points: Vec<Point> = Vec::new();
        for c in &path.controls {
            let Some(junction) = c.junction else { continue };
            let next = path.leg_at(c.exit + 0.5).and_then(|l| l.edge).map(EdgeIx);
            let (at, exit) = (c.dist * scale, c.exit * scale);
            // Another node of the same intersection.
            if let Some(p) = points.last_mut()
                && p.junction == junction
                && at - p.exit < WIDEST
            {
                (p.exit, p.next) = (exit, next);
                continue;
            }
            points.push(Point {
                at,
                exit,
                junction,
                approach: c.approach,
                next,
                control: c.control,
                turn: c.turn,
                gate: OnceLock::new(),
            });
        }
        let limits = path
            .legs
            .iter()
            .map(|l| {
                let road = l.edge.map(|e| Road::new(EdgeIx(e), l.forward));
                let speed = road.map_or(6.7, |r| graph.edges[r.edge().ix()].speed_limit as f64);
                (l.start as f64 * scale, speed, road)
            })
            .collect();
        let joins = path.legs.windows(2).filter_map(|w| {
            let [a, b] = [w[0], w[1]].map(|l| Some((&graph.edges[l.edge? as usize], l.forward)));
            join(graph, a?, b?).map(|half| {
                let x = w[1].start as f64 * scale;
                (x - half, x + half)
            })
        });
        let joins = joins.collect();
        Self {
            strips: strips(graph, &line),
            line,
            limits,
            points,
            joins,
            against: Vec::new(),
        }
    }

    /// Works out the intersections on a stretch.  [`Self::gate`] knows only
    /// those.
    pub fn prepare(&self, streets: &mut Streets, from: f64, to: f64) {
        let first = self.points.partition_point(|p| p.exit < from - WIDEST);
        for p in &self.points[first..] {
            if p.at > to + WIDEST {
                break;
            }
            p.gate.get_or_init(|| self.cross(p, streets));
        }
    }

    fn cross(&self, p: &Point, streets: &mut Streets) -> Gate {
        let hub = streets.hub(p.junction);
        let arm = hub
            .arms
            .iter()
            .position(|a| a.edge == p.approach && a.entry.is_some());
        let place = |cut: Option<Cut>, streets: &mut Streets, last: bool| {
            let s = streets.street(cut?.road)?;
            let l = &s.lanes[s.lanes.len() - 1].line;
            Some(l.at(if last { l.len() } else { 0.0 }).0.truncate())
        };
        let line = &self.line;
        let enter = arm
            .and_then(|a| place(hub.arms[a].entry, streets, true))
            .map(|q| line.project(q, (p.at - 60.0).max(0.0)..p.at).0)
            .unwrap_or_else(|| {
                let curb = curb(&streets.graph, p) + 1.0;
                (p.at - curb.max(6.0)).max(0.0)
            });
        let next = p
            .next
            .and_then(|e| hub.arms.iter().position(|a| a.edge == e));
        let exit = next
            .and_then(|a| place(hub.arms[a].exit, streets, false))
            .map(|q| line.project(q, p.exit..p.exit + 60.0).0)
            .unwrap_or(p.exit + 6.0);
        let mv = arm.and_then(|a| hub.find(a, next?)).map(|m| m as u8);
        Gate {
            control: arm.map_or(p.control, |a| hub.arms[a].control),
            turn: mv.map_or(p.turn, |m| hub.moves[m as usize].turn),
            hub,
            mv,
            arm: arm.map(|a| a as u8),
            to: None,
            enter,
            exit: exit.max(enter + 1.0),
        }
    }

    /// The first intersection which ends beyond `x` and starts before `end`.
    fn gate(&self, x: f64, end: f64) -> Option<Gate> {
        let known = |i: usize| self.points.get(i).and_then(|p| p.gate.get());
        let first = self.points.partition_point(|p| p.exit < x - WIDEST);
        for (i, p) in self.points.iter().enumerate().skip(first) {
            if p.at > end + WIDEST {
                break;
            }
            let Some(g) = known(i) else { continue };
            let (mut enter, mut exit) = (g.enter, g.exit);
            // Clusters which touch would otherwise overlap.
            if let Some(b) = i.checked_sub(1).and_then(known)
                && b.exit > enter
            {
                enter = (enter + b.exit) / 2.0;
            }
            if let Some(n) = known(i + 1)
                && n.enter < exit
            {
                exit = (n.enter + exit) / 2.0;
            }
            exit = exit.max(enter + 0.5);
            if exit > x && enter < end {
                return Some(Gate {
                    enter,
                    exit,
                    ..g.clone()
                });
            }
        }
        None
    }

    /// Where a bus stands to serve a stop at `x`: behind the stop line when
    /// the stop lies right there.  Knows only prepared intersections.
    pub fn stand(&self, x: f64) -> f64 {
        /// Closer to the line, a bus counts as waiting for a green light.
        const BEHIND: f64 = 1.5;
        const BEYOND: f64 = 5.0;
        let line = self.gate(x, x + BEHIND).map(|g| g.enter);
        let x = match line {
            Some(line) if x - line < BEYOND => line - BEHIND,
            _ => x,
        };
        // Drivers of traffic halt this far from the end of a course.
        x.min(self.line.len() - 0.5)
    }

    pub fn limit(&self, s: f64) -> (f64, Option<Road>) {
        let i = self.limits.partition_point(|l| l.0 <= s).max(1) - 1;
        self.limits.get(i).map_or((6.7, None), |l| (l.1, l.2))
    }
}

/// Meters from the curb of the widest street at an intersection to the node
/// which the track reaches first.
fn curb(graph: &RoadGraph, p: &Point) -> f64 {
    let approach = &graph.edges[p.approach.ix()];
    let ends = [approach.from, approach.to].map(|n| &graph.nodes[n.ix()]);
    ends.iter()
        .filter(|n| n.junction == Some(p.junction))
        .flat_map(|n| &n.edges)
        .map(|e| &graph.edges[e.ix()])
        .filter(|e| street(e.class))
        .map(|e| f64::from(e.width()) / 2.0)
        .fold(0.0, f64::max)
}

/// Whether a road without a sign or a signal ends at, or runs across, a street:
/// meters along the road from the curb to the middle of the street.
fn join(graph: &RoadGraph, from: (&RoadEdge, bool), to: (&RoadEdge, bool)) -> Option<f64> {
    let lesser = |e: &RoadEdge| minor(e.class) || e.class == RoadClass::Busway;
    let through = |e: &RoadEdge| street(e.class) && !lesser(e) && !e.link;
    let (e, forward) = from;
    let node = if forward { e.to } else { e.from };
    let n = &graph.nodes[node.ix()];
    if !lesser(e) || n.junction.is_some() || !(lesser(to.0) || through(to.0)) {
        return None;
    }
    // Away from the node.
    let heading = |e: &RoadEdge, start: bool| {
        let p = |i: usize| DVec2::new(e.points[i][0].into(), e.points[i][1].into());
        let last = e.points.len() - 1;
        let (a, b) = if start { (0, 1) } else { (last, last - 1) };
        (p(b) - p(a)).normalize_or_zero()
    };
    let mine = heading(e, !forward);
    let mut streets = n.edges.iter().map(|e| &graph.edges[e.ix()]);
    let first = streets.by_ref().find(|e| through(e))?;
    // Where the street only starts, there is nobody to wait for.
    let second = streets.find(|e| through(e))?;
    if first.class == RoadClass::Motorway || second.class == RoadClass::Motorway {
        return None;
    }
    let sine = mine.perp_dot(heading(first, first.from == node)).abs();
    let half = f64::from(first.width().max(second.width())) / 2.0;
    (sine > 0.3).then(|| half / sine + 1.0)
}

#[derive(Clone, Debug)]
pub enum Place {
    /// A lane, by position in [`Street::lanes`].
    Lane(Arc<Street>, u8),
    /// The link out of a street's lane, by position in [`Street::onward`].
    Onward(Arc<Street>, u8),
    /// A link through an intersection: positions of the move and the link.
    Cross(Arc<Hub>, u8, u8),
    Track(Arc<Track>),
    /// A place to stand.
    Fixed(Arc<Line>),
}

/// Meters per second above which roads have no tight corners.
const FAST: f64 = 18.0;

impl Place {
    fn fast(&self) -> bool {
        match self {
            Self::Lane(s, _) | Self::Onward(s, _) => s.speed > FAST,
            Self::Cross(h, m, _) => {
                let m = &h.moves[*m as usize];
                let speed = |a: u8| h.arms[a as usize].speed;
                h.merge && speed(m.from).min(speed(m.to)) > FAST
            }
            Self::Track(_) | Self::Fixed(_) => false,
        }
    }

    pub fn line(&self) -> &Line {
        match self {
            Self::Lane(s, l) => &s.lanes[*l as usize].line,
            Self::Onward(s, l) => &s.onward[*l as usize].line,
            Self::Cross(h, m, l) => &h.moves[*m as usize].links[*l as usize].line,
            Self::Track(t) => &t.line,
            Self::Fixed(l) => l,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Seg {
    pub place: Place,
    /// Position on the place's line where the segment starts.
    pub from: f64,
    /// Course meters where the segment starts and ends.
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Course {
    pub segs: VecDeque<Seg>,
}

impl Course {
    pub fn end(&self) -> f64 {
        self.segs.back().map_or(0.0, |s| s.end)
    }

    /// Appends the part of a line between two of its distances.
    pub fn push(&mut self, place: Place, from: f64, to: f64) {
        let start = self.end();
        self.segs.push_back(Seg {
            place,
            from,
            start,
            end: start + (to - from).max(0.0),
        });
    }

    fn index(&self, x: f64) -> usize {
        self.segs
            .iter()
            .position(|s| x < s.end)
            .unwrap_or(self.segs.len() - 1)
    }

    pub fn seg(&self, x: f64) -> &Seg {
        &self.segs[self.index(x)]
    }

    pub fn at(&self, x: f64) -> (DVec3, DVec2) {
        let s = self.seg(x);
        s.place.line().at(s.from + x - s.start)
    }

    /// Works out the intersections ahead on a fixed track.
    pub fn prepare(&self, streets: &mut Streets, x: f64) {
        if let Some(Seg {
            place: Place::Track(t),
            from,
            start,
            ..
        }) = self.segs.back()
        {
            let at = from + x - start;
            t.prepare(streets, at - 40.0, at + 260.0);
        }
    }

    /// Forgets what lies behind.
    pub fn trim(&mut self, x: f64) {
        while self.segs.len() > 1 && self.segs[0].end < x {
            self.segs.pop_front();
        }
    }

    /// Tight spots within `range` meters: distance ahead and radius.  On fast
    /// roads, a shift to the side is a lane change and no curve.
    pub fn bends(&self, x: f64, range: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.segs
            .iter()
            .filter(move |s| s.end > x && s.start < x + range)
            .flat_map(move |s| {
                let (lo, hi) = (s.from + (x - s.start).max(0.0), s.from + s.end - s.start);
                let bends = &s.place.line().bends;
                let first = bends.partition_point(|b| b.s < lo);
                let fast = s.place.fast();
                bends[first..]
                    .iter()
                    .take_while(move |b| b.s <= hi && b.s - s.from + s.start < x + range)
                    .map(move |b| {
                        let radius = if fast { b.overall } else { b.radius };
                        (b.s - s.from + s.start - x, radius)
                    })
            })
    }

    /// The first intersection which ends beyond `x` and starts before
    /// `x + range`.
    pub fn gate(&self, x: f64, range: f64) -> Option<Gate> {
        for s in &self.segs {
            if s.end <= x {
                continue;
            }
            if s.start > x + range {
                break;
            }
            match &s.place {
                Place::Cross(h, m, l) => {
                    let mv = &h.moves[*m as usize];
                    let arm = &h.arms[mv.from as usize];
                    return Some(Gate {
                        hub: h.clone(),
                        mv: Some(*m),
                        arm: Some(mv.from),
                        to: Some(mv.links[*l as usize].to),
                        control: arm.control,
                        turn: mv.turn,
                        enter: s.start - s.from,
                        exit: s.end,
                    });
                }
                Place::Track(t) => {
                    let shift = s.start - s.from;
                    if let Some(g) = t.gate(x - shift, (x + range).min(s.end) - shift) {
                        return Some(Gate {
                            enter: g.enter + shift,
                            exit: g.exit + shift,
                            ..g
                        });
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// The intersection whose signs and signals count at `x`: like
    /// [`Self::gate`], but the next one as soon as a vehicle is well inside the
    /// current one, when the next stop line follows right behind and is within
    /// the way to stop from `speed`.
    pub fn coming(&self, x: f64, range: f64, speed: f64) -> Option<Gate> {
        /// Meters past a stop line.
        const INSIDE: f64 = 4.0;
        const BEHIND: f64 = 10.0;
        let g = self.gate(x, range)?;
        if g.enter > x - INSIDE || g.turn == Turn::Left {
            return Some(g);
        }
        let reach = (g.exit + BEHIND).min(x + speed * (speed / 3.0 + 1.0) + 10.0);
        let next = self.gate(g.exit + 0.01, reach - g.exit);
        Some(next.filter(|n| n.enter < reach).unwrap_or(g))
    }

    /// The next street within `range` meters which the course joins or crosses
    /// without a sign or a signal: the curb, and where the course is across.
    pub fn join(&self, x: f64, range: f64) -> Option<(f64, f64)> {
        let s = self.seg(x);
        let Place::Track(t) = &s.place else {
            return None;
        };
        let shift = s.start - s.from;
        let i = t.joins.partition_point(|j| j.0 + shift < x);
        let (enter, exit) = t.joins.get(i)?;
        (enter + shift < (x + range).min(s.end)).then_some((enter + shift, exit + shift))
    }

    /// Whether `x` lies on a street which [`Self::join`] tells of, past the
    /// curb.
    pub fn joining(&self, x: f64) -> bool {
        let s = self.seg(x);
        let Place::Track(t) = &s.place else {
            return false;
        };
        let x = x - s.start + s.from;
        t.joins.iter().any(|j| j.0 < x && x < j.1)
    }

    /// The stretches of [`Track::against`] which end beyond `x` and start before
    /// `end`.
    pub fn against(&self, x: f64, end: f64) -> impl Iterator<Item = (f64, f64)> {
        let s = self.seg(x);
        let all = match &s.place {
            Place::Track(t) => &t.against[..],
            _ => &[],
        };
        let shift = s.start - s.from;
        all.iter()
            .map(move |w| (w.0 + shift, w.1 + shift))
            .filter(move |w| w.1 > x && w.0 < end.min(s.end))
    }

    /// Speed limit and road at a distance.
    pub fn limit(&self, x: f64) -> (f64, Option<Road>) {
        let s = self.seg(x);
        match &s.place {
            Place::Lane(st, _) | Place::Onward(st, _) => (st.speed, Some(st.road)),
            Place::Cross(h, m, _) => {
                let mv = &h.moves[*m as usize];
                let speed = |a: u8| h.arms[a as usize].speed;
                (speed(mv.from).min(speed(mv.to)), None)
            }
            Place::Track(t) => t.limit(s.from + x - s.start),
            Place::Fixed(_) => (0.0, None),
        }
    }

    /// The way beside the current one which the current one squeezes into
    /// within `range` meters.
    pub fn squeeze(&self, x: f64, range: f64) -> Option<&Line> {
        let i = self.index(x);
        let beside = |links: &'_ [Link], l: u8| {
            let link = &links[l as usize];
            let k = links.iter().position(|o| o.to == link.to && !o.ends);
            k.filter(|_| link.ends)
        };
        let joins = |p: &Place| match p {
            Place::Onward(s, l) => beside(&s.onward, *l),
            Place::Cross(h, m, l) => beside(&h.moves[*m as usize].links, *l),
            _ => None,
        };
        match &self.segs[i].place {
            Place::Lane(street, _) => {
                let next = self.segs.get(i + 1).filter(|n| n.start < x + range)?;
                let k = joins(&next.place)?;
                let from = match &next.place {
                    Place::Onward(s, _) => s.onward[k].from,
                    Place::Cross(h, m, _) => h.moves[*m as usize].links[k].from,
                    _ => return None,
                };
                Some(&street.lanes[from as usize].line)
            }
            p @ Place::Onward(s, _) => joins(p).map(|k| &s.onward[k].line),
            p @ Place::Cross(h, m, _) => joins(p).map(|k| &h.moves[*m as usize].links[k].line),
            _ => None,
        }
    }

    /// The lane at a distance, with meters to its end.
    pub fn lane(&self, x: f64) -> Option<(&Arc<Street>, usize, f64)> {
        let s = self.seg(x);
        match &s.place {
            Place::Lane(st, l) => Some((st, *l as usize, s.end - x)),
            _ => None,
        }
    }
}

/// Picks a way on for a driver without a destination.
pub struct Choice<'a> {
    /// From 0 to 1.
    pub roll: f64,
    /// Allows roads only for buses.
    pub bus: bool,
    /// How much of each road slow traffic fills, from 0 to 1.
    pub crowds: &'a FxHashMap<Road, f64>,
    /// Roads closed at this hour.
    pub shut: &'a FxHashSet<Road>,
    /// The driver's vehicle.
    pub kind: Kind,
}

/// How a course goes on.
pub enum Extension {
    Added,
    /// The road ends.
    End,
}

/// Preference for leaving an intersection on a road.
fn appeal(h: &Hub, m: usize) -> f64 {
    use rtd_core::world::RoadClass::*;
    let mv = &h.moves[m];
    if mv.banned {
        return 0.0;
    }
    let (from, to) = (&h.arms[mv.from as usize], &h.arms[mv.to as usize]);
    let class = match to.class {
        Motorway | Trunk | Primary => 1.0,
        Secondary => 0.8,
        Tertiary => 0.45,
        Residential => 0.12,
        Busway | Pedestrian | Cycleway | Footway => 0.0,
        _ => 0.05,
    };
    let same = if to.name.is_some() && to.name == from.name {
        2.0
    } else {
        1.0
    };
    let turn = match mv.turn {
        Turn::Through => 4.0,
        Turn::Right => 1.0,
        Turn::Left => 0.9,
        Turn::UTurn => 0.0,
    };
    let back = if mv.back { 0.02 } else { 1.0 };
    class * same * turn * back
}

/// Whether cars find a way on from the end of a road, instead of a dead end or
/// a street for buses only.
pub(crate) fn leads_on(streets: &mut Streets, road: Road) -> bool {
    if let Some(known) = streets.leads.get(&road) {
        return *known;
    }
    let leads = way_on(streets, road, 3);
    streets.leads.insert(road, leads);
    leads
}

fn way_on(streets: &mut Streets, road: Road, hops: u8) -> bool {
    if let Some(known) = streets.leads.get(&road) {
        return *known;
    }
    let Some(s) = streets.street(road) else {
        return false;
    };
    let Some(hops) = hops.checked_sub(1) else {
        return true;
    };
    match s.next {
        Next::End => false,
        Next::Road(next) => way_on(streets, next, hops),
        Next::Hub(j, arm) => {
            let hub = streets.hub(j);
            (0..hub.moves.len()).any(|m| {
                let mv = &hub.moves[m];
                let goes = mv.from == arm && !mv.back && appeal(&hub, m) > 0.0;
                let exit = hub.arms[mv.to as usize].exit;
                goes && exit.is_some_and(|c| way_on(streets, c.road, hops))
            })
        }
    }
}

/// How many drivers want to go where a lane leads at the next intersection,
/// for a comparison with the lanes beside.
fn demand(streets: &mut Streets, road: Road, lane: u8, hops: u8) -> Option<f64> {
    let s = streets.street(road)?;
    match s.next {
        Next::End => None,
        Next::Road(next) => {
            let hops = hops.checked_sub(1)?;
            let on = s.onward.iter().filter(|l| l.from == lane);
            on.map(|l| demand(streets, next, l.to, hops)).sum()
        }
        Next::Hub(j, arm) => {
            let hub = streets.hub(j);
            let moves = hub.moves.iter().enumerate().filter(|(_, m)| m.from == arm);
            let share = |(m, mv): (usize, &Move)| {
                let from = mv.links.iter().filter(|l| l.from == lane).count();
                appeal(&hub, m) * from as f64 / mv.links.len().max(1) as f64
            };
            Some(moves.map(share).sum())
        }
    }
}

impl Course {
    /// Adds the next lane, or the way through the next intersection.
    pub fn extend(&mut self, streets: &mut Streets, choice: &Choice) -> Extension {
        let Some(last) = self.segs.back() else {
            return Extension::End;
        };
        let (street, lane) = match &last.place {
            Place::Track(_) | Place::Fixed(_) => return Extension::End,
            Place::Lane(s, l) => (s.clone(), *l),
            Place::Onward(s, l) => {
                let link = &s.onward[*l as usize];
                let (to, enter) = (link.to, link.enter);
                let Next::Road(r) = s.next else {
                    return Extension::End;
                };
                return self.enter(streets, r, to, enter);
            }
            Place::Cross(h, m, l) => {
                let mv = &h.moves[*m as usize];
                let link = &mv.links[*l as usize];
                let (to, enter) = (link.to, link.enter);
                let Some(cut) = h.arms[mv.to as usize].exit else {
                    return Extension::End;
                };
                return self.enter(streets, cut.road, to, enter);
            }
        };
        match street.next {
            Next::End => Extension::End,
            Next::Road(_) => {
                let mut options: Vec<usize> = (0..street.onward.len())
                    .filter(|&i| street.onward[i].from == lane)
                    .collect();
                let reserved = |i: &usize| street.onward[*i].reserved && !choice.bus;
                if !options.iter().all(reserved) {
                    options.retain(|i| !reserved(i));
                }
                if options.is_empty() {
                    return Extension::End;
                }
                let i = if let [only] = options[..] {
                    only
                } else {
                    // Turn lanes open here.
                    let Next::Road(next) = street.next else {
                        return Extension::End;
                    };
                    let shares: Option<Vec<f64>> = options
                        .iter()
                        .map(|&i| demand(streets, next, street.onward[i].to, 4))
                        .collect();
                    let shares = shares.filter(|s| s.iter().sum::<f64>() > 0.0);
                    let shares = shares.unwrap_or_else(|| {
                        let rest = 0.35 / (options.len() - 1) as f64;
                        (0..options.len())
                            .map(|k| if k == 0 { 0.65 } else { rest })
                            .collect()
                    });
                    let mut left = choice.roll * shares.iter().sum::<f64>();
                    let pick = shares.iter().position(|s| {
                        left -= s;
                        left <= 0.0
                    });
                    options[pick.unwrap_or(0)]
                };
                let leave = street.onward[i].leave;
                self.shorten(leave);
                let length = street.onward[i].line.len();
                self.push(Place::Onward(street, i as u8), 0.0, length);
                Extension::Added
            }
            Next::Hub(j, arm) => {
                let hub = streets.hub(j);
                let mut options: Vec<(usize, usize, f64)> = Vec::new();
                for (m, mv) in hub.moves.iter().enumerate() {
                    let exit = hub.arms[mv.to as usize].exit.as_ref();
                    if mv.from != arm || exit.is_some_and(|c| choice.shut.contains(&c.road)) {
                        continue;
                    }
                    for (l, link) in mv.links.iter().enumerate() {
                        if link.from == lane {
                            // Drivers avoid a street which is backed up.
                            let full = exit.and_then(|c| choice.crowds.get(&c.road));
                            let room: f64 = 1.0 - full.unwrap_or(&0.0);
                            options.push((m, l, appeal(&hub, m) * room.max(0.1).powi(2)));
                        }
                    }
                }
                let reserved =
                    |o: &(usize, usize, f64)| hub.moves[o.0].links[o.1].reserved && !choice.bus;
                if !options.iter().all(reserved) {
                    options.retain(|o| !reserved(o));
                }
                if options.len() > 1 {
                    let fits = |o: &(usize, usize, f64)| {
                        let mv = &hub.moves[o.0];
                        let width = street.lanes[lane as usize].width;
                        mv.turn != Turn::Right || choice.kind.rounds(&mv.links[o.1].line, width)
                    };
                    let ways: Vec<_> = options.iter().copied().filter(fits).collect();
                    if ways.iter().any(|o| o.2 > 0.0) {
                        options = ways;
                    }
                }
                if !choice.bus && options.len() > 1 {
                    let on = |o: &(usize, usize, f64)| {
                        let exit = hub.arms[hub.moves[o.0].to as usize].exit;
                        o.2 > 0.0 && exit.is_some_and(|c| leads_on(streets, c.road))
                    };
                    let ways: Vec<_> = options.iter().copied().filter(on).collect();
                    if !ways.is_empty() {
                        options = ways;
                    }
                }
                let total: f64 = options.iter().map(|o| o.2).sum();
                if options.is_empty() || total <= 0.0 && !choice.bus {
                    return Extension::End;
                }
                let mut left = choice.roll * total;
                let pick = options
                    .iter()
                    .find(|o| {
                        left -= o.2;
                        left <= 0.0
                    })
                    .unwrap_or(&options[0]);
                let link = &hub.moves[pick.0].links[pick.1];
                let (leave, length) = (link.leave, link.line.len());
                self.shorten(leave);
                self.push(Place::Cross(hub, pick.0 as u8, pick.1 as u8), 0.0, length);
                Extension::Added
            }
        }
    }

    fn shorten(&mut self, by: f64) {
        if let Some(s) = self.segs.back_mut() {
            s.end = (s.end - by).max(s.start + 0.01);
        }
    }

    fn enter(&mut self, streets: &mut Streets, road: Road, lane: u8, at: f64) -> Extension {
        match streets.street(road) {
            Some(s) if (lane as usize) < s.lanes.len() => {
                let length = s.lanes[lane as usize].line.len();
                self.push(Place::Lane(s, lane), at, length);
                Extension::Added
            }
            _ => Extension::End,
        }
    }

    /// Starts over on another lane of the same street, keeping the odometer.
    pub fn switch(&mut self, x: f64, street: Arc<Street>, lane: usize, at: f64) {
        self.segs.clear();
        let length = street.lanes[lane].line.len();
        self.segs.push_back(Seg {
            place: Place::Lane(street, lane as u8),
            from: at,
            start: x,
            end: x + (length - at).max(0.01),
        });
    }
}
