//! The line a vehicle follows, and what the line passes.

use std::collections::VecDeque;
use std::sync::Arc;

use glam::{DVec2, DVec3};
use rtd_core::world::{Control, EdgeIx, JunctionIx};
use rtd_world::{RoadPath, Turn};

use crate::geom::Line;
use crate::streets::{Hub, Next, Road, Street, Streets};

/// An intersection on a course.  Distances are course meters.
#[derive(Clone, Debug)]
pub struct Gate {
    pub hub: Arc<Hub>,
    /// Position in [`Hub::moves`], when the graph has the move.
    pub mv: Option<u8>,
    pub arm: Option<u8>,
    pub control: Control,
    pub turn: Turn,
    /// Stop line, and the end of the intersection.
    pub enter: f64,
    pub exit: f64,
}

/// A fixed line: a scheduled shape, or a computed route.
#[derive(Clone, Debug)]
pub struct Track {
    pub line: Line,
    pub gates: Vec<Gate>,
    /// Start of each stretch, its speed limit, and its road.
    pub limits: Vec<(f64, f64, Option<Road>)>,
}

impl Track {
    pub fn new(streets: &mut Streets, path: &RoadPath) -> Self {
        let line = Line::new(path.points.iter().copied());
        // Road paths measure in three dimensions.
        let scale = line.len() / path.length().max(1e-6);
        let mut gates = Vec::new();
        for c in &path.controls {
            let Some(j) = c.junction else { continue };
            let hub = streets.hub(j);
            let arm = hub
                .arms
                .iter()
                .position(|a| a.edge == c.approach && a.entry.is_some());
            let (at, exit) = (c.dist * scale, c.exit * scale);
            let place = |cut: Option<crate::streets::Cut>, streets: &mut Streets, last: bool| {
                let s = streets.street(cut?.road)?;
                let l = &s.lanes[s.lanes.len() - 1].line;
                Some(l.at(if last { l.len() } else { 0.0 }).0.truncate())
            };
            let enter = arm
                .and_then(|a| place(hub.arms[a].entry, streets, true))
                .map(|p| line.project(p, (at - 60.0).max(0.0)..at).0)
                .unwrap_or((at - 6.0).max(0.0));
            let next = path
                .leg_at(c.exit + 0.5)
                .and_then(|l| l.edge)
                .and_then(|e| hub.arms.iter().position(|a| a.edge == EdgeIx(e)));
            let exit = next
                .and_then(|a| place(hub.arms[a].exit, streets, false))
                .map(|p| line.project(p, exit..exit + 60.0).0)
                .unwrap_or(exit + 6.0);
            let mv = arm.and_then(|a| hub.find(a, next?)).map(|m| m as u8);
            gates.push(Gate {
                control: arm.map_or(c.control, |a| hub.arms[a].control),
                turn: c.turn,
                hub,
                mv,
                arm: arm.map(|a| a as u8),
                enter,
                exit: exit.max(enter + 1.0),
            });
        }
        // Clusters which touch would otherwise overlap.
        for i in 1..gates.len() {
            let before = gates[i - 1].exit;
            if gates[i].enter < before {
                let mid = (gates[i].enter + before) / 2.0;
                gates[i - 1].exit = mid.max(gates[i - 1].enter + 1.0);
                gates[i].enter = mid;
                gates[i].exit = gates[i].exit.max(mid + 1.0);
            }
        }
        let limits = path
            .legs
            .iter()
            .map(|l| {
                let road = l.edge.map(|e| Road::new(EdgeIx(e), l.forward));
                let speed = road.map_or(6.7, |r| streets.edge(r).speed_limit as f64);
                (l.start as f64 * scale, speed, road)
            })
            .collect();
        Self {
            line,
            gates,
            limits,
        }
    }

    pub fn limit(&self, s: f64) -> (f64, Option<Road>) {
        let i = self.limits.partition_point(|l| l.0 <= s).max(1) - 1;
        self.limits.get(i).map_or((6.7, None), |l| (l.1, l.2))
    }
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
}

impl Place {
    pub fn line(&self) -> &Line {
        match self {
            Self::Lane(s, l) => &s.lanes[*l as usize].line,
            Self::Onward(s, l) => &s.onward[*l as usize].line,
            Self::Cross(h, m, l) => &h.moves[*m as usize].links[*l as usize].line,
            Self::Track(t) => &t.line,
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

    /// Forgets what lies behind.
    pub fn trim(&mut self, x: f64) {
        while self.segs.len() > 1 && self.segs[0].end < x {
            self.segs.pop_front();
        }
    }

    /// Tight spots within `range` meters: distance ahead and radius.
    pub fn bends(&self, x: f64, range: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.segs
            .iter()
            .filter(move |s| s.end > x && s.start < x + range)
            .flat_map(move |s| {
                let (lo, hi) = (s.from + (x - s.start).max(0.0), s.from + s.end - s.start);
                let bends = &s.place.line().bends;
                let first = bends.partition_point(|b| b.0 < lo);
                bends[first..]
                    .iter()
                    .take_while(move |b| b.0 <= hi && b.0 - s.from + s.start < x + range)
                    .map(move |b| (b.0 - s.from + s.start - x, b.1))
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
                Place::Cross(h, m, _) => {
                    let mv = &h.moves[*m as usize];
                    let arm = &h.arms[mv.from as usize];
                    return Some(Gate {
                        hub: h.clone(),
                        mv: Some(*m),
                        arm: Some(mv.from),
                        control: arm.control,
                        turn: mv.turn,
                        enter: s.start - s.from,
                        exit: s.end,
                    });
                }
                Place::Track(t) => {
                    let shift = s.start - s.from;
                    let i = t.gates.partition_point(|g| g.exit + shift <= x);
                    if let Some(g) = t.gates.get(i)
                        && g.enter + shift < (x + range).min(s.end)
                    {
                        return Some(Gate {
                            enter: g.enter + shift,
                            exit: g.exit + shift,
                            ..g.clone()
                        });
                    }
                }
                _ => {}
            }
        }
        None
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
pub struct Choice {
    /// From 0 to 1.
    pub roll: f64,
    /// Allows roads only for buses.
    pub bus: bool,
}

/// How a course goes on.
pub enum Extension {
    Added,
    /// The lane ends, but the street goes on: change lanes.
    LaneEnds,
    /// The road ends.
    End,
}

/// Preference for leaving an intersection on a road.
fn appeal(h: &Hub, m: usize) -> f64 {
    use rtd_core::world::RoadClass::*;
    let mv = &h.moves[m];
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
    class * same * turn
}

impl Course {
    /// Adds the next lane, or the way through the next intersection.
    pub fn extend(&mut self, streets: &mut Streets, choice: &Choice) -> Extension {
        let Some(last) = self.segs.back() else {
            return Extension::End;
        };
        let (street, lane) = match &last.place {
            Place::Track(_) => return Extension::End,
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
                let options: Vec<usize> = (0..street.onward.len())
                    .filter(|&i| street.onward[i].from == lane)
                    .collect();
                if options.is_empty() {
                    return Extension::LaneEnds;
                }
                // Most traffic keeps to the first lane; the rest opens a turn
                // lane.
                let i = if options.len() == 1 || choice.roll < 0.65 {
                    options[0]
                } else {
                    options[1 + ((choice.roll - 0.65) / 0.35 * (options.len() - 1) as f64) as usize]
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
                    if mv.from != arm {
                        continue;
                    }
                    for (l, link) in mv.links.iter().enumerate() {
                        if link.from == lane {
                            options.push((m, l, appeal(&hub, m)));
                        }
                    }
                }
                let total: f64 = options.iter().map(|o| o.2).sum();
                if options.is_empty() {
                    return Extension::LaneEnds;
                }
                if total <= 0.0 && !choice.bus {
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

    pub fn passes(&self, x: f64, hub: JunctionIx) -> bool {
        self.gate(x, 200.0).is_some_and(|g| g.hub.ix == hub)
    }
}
