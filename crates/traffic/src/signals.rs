//! Phase plans for signalized intersections, and the controllers that run
//! them.  No agency publishes its timing, so every plan is generated from the
//! intersection's shape by the usual engineering rules.

use glam::DVec2;
use rtd_core::world::{LaneKind, RoadClass};
use rtd_world::Turn;

use crate::geom::angle;
use crate::streets::{Hub, Street};

/// What a bus priority signal shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusAspect {
    /// Horizontal bar.
    Stop,
    /// Vertical bar: one bus goes ahead of the other traffic.
    Go,
}

/// What a signal head shows a lane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Aspect {
    #[default]
    Red,
    Yellow,
    /// Proceed, yielding to opposing traffic when turning left, and to people
    /// in the crosswalk.
    Green,
    /// Proceed: conflicting traffic has a red.
    GreenArrow,
    YellowArrow,
    /// Turn left after yielding.
    FlashingYellowArrow,
    /// Stop, and then take turns.
    FlashingRed,
    /// Proceed with care; the cross street has a flashing red.
    FlashingYellow,
}

impl Aspect {
    pub fn go(self) -> bool {
        matches!(
            self,
            Self::Green | Self::GreenArrow | Self::FlashingYellowArrow | Self::FlashingYellow
        )
    }

    pub fn clearing(self) -> bool {
        matches!(self, Self::Yellow | Self::YellowArrow)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WalkSign {
    #[default]
    DontWalk,
    Walk,
    /// Flashing hand: finish crossing, but do not start.
    Clearing {
        seconds: u8,
    },
}

/// Movements which run together.
#[derive(Clone, Debug, Default)]
pub struct Phase {
    /// Positions in [`Hub::moves`] with the right of way.
    pub protected: Vec<u8>,
    /// Left turns which yield to opposing traffic.
    pub permissive: Vec<u8>,
    /// Arms whose crosswalk runs with the phase.
    pub walks: Vec<u8>,
    pub min: f64,
    /// Green in the fixed-time plan.
    pub split: f64,
    pub yellow: f64,
    pub all_red: f64,
    /// Seconds of flashing hand.
    pub clearance: f64,
    /// Seconds by which the walk sign leads the green.
    pub lead: f64,
}

impl Phase {
    fn change(&self) -> f64 {
        self.yellow + self.all_red
    }
}

const WALK: f64 = 7.0;
/// Pedestrian design speed, 3.5 feet per second.
const WALK_SPEED: f64 = 1.07;

/// Phases which run side by side, one per ring, until all are done.
#[derive(Clone, Debug)]
struct Stage([Option<u8>; 2]);

#[derive(Clone, Debug)]
pub struct Plan {
    pub phases: Vec<Phase>,
    stages: Vec<Stage>,
    /// Stages of the coordinated street, which rest in green.
    main: usize,
    /// Whether that street keeps its green while nobody comes.
    rests: bool,
    pub cycle: f64,
    pub offset: f64,
    /// Walk signs come up every cycle, without a button.
    pub recall: bool,
    pub flash: bool,
    /// Moves which follow the main street in night flash.
    major: Vec<bool>,
    /// Arm by which each move leaves.
    /// Phase of each move while protected, and while permissive.
    pub protected_in: Vec<Option<u8>>,
    pub permissive_in: Vec<Option<u8>>,
    walk_in: Vec<Option<u8>>,
}

/// Part of the week, for choosing timing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Period {
    Night,
    Morning,
    Midday,
    Evening,
    Late,
}

impl Period {
    pub fn at(time: f64, weekday: bool) -> Self {
        match (time / 3600.0).rem_euclid(24.0) {
            h if !(5.5..23.5).contains(&h) => Self::Night,
            h if weekday && (6.5..9.0).contains(&h) => Self::Morning,
            h if weekday && (15.0..18.5).contains(&h) => Self::Evening,
            h if !(6.0..20.0).contains(&h) => Self::Late,
            _ => Self::Midday,
        }
    }
}

/// Distance from Denver Union Station within which signals run fixed time.
pub fn downtown(p: DVec2) -> bool {
    p.distance(DVec2::new(900.0, -700.0)) < 1500.0
}

impl Plan {
    /// `streets` holds the entry lanes of each arm, and `crowded` the pairs of
    /// opposing left turns which need the same room.
    pub fn new(
        hub: &Hub,
        entries: &[Option<std::sync::Arc<Street>>],
        crowded: &[(u8, u8)],
        period: Period,
    ) -> Self {
        let arms = &hub.arms;
        let central = downtown(hub.center);
        let enters: Vec<usize> = (0..arms.len())
            .filter(|&i| hub.moves.iter().any(|m| m.from as usize == i))
            .collect();
        let weight = |i: usize| {
            let lanes = entries[i]
                .as_ref()
                .map_or(1, |s| s.car_lanes().count().max(1));
            let class = match arms[i].class {
                RoadClass::Motorway | RoadClass::Trunk => 9.0,
                RoadClass::Primary => 8.0,
                RoadClass::Secondary => 6.0,
                RoadClass::Tertiary => 3.5,
                RoadClass::Residential => 1.5,
                RoadClass::Busway => 1.0,
                _ => 1.0,
            };
            class * lanes as f64
        };
        // Group approaches into streets by direction, the busiest first.
        let mut left = enters.clone();
        left.sort_by(|&a, &b| weight(b).total_cmp(&weight(a)).then(a.cmp(&b)));
        let mut axes: Vec<[Vec<usize>; 2]> = Vec::new();
        while let Some(&first) = left.first() {
            let mut sides = [vec![], vec![]];
            left.retain(|&i| {
                let turn = angle(arms[first].dir, arms[i].dir).abs();
                let side = match turn.to_degrees() {
                    a if a < 40.0 => 0,
                    a if a > 140.0 => 1,
                    _ => return true,
                };
                sides[side].push(i);
                false
            });
            axes.push(sides);
        }
        let mut plan = Self {
            phases: vec![],
            stages: vec![],
            main: 0,
            rests: true,
            cycle: 0.0,
            offset: 0.0,
            recall: central,
            flash: false,
            major: hub
                .moves
                .iter()
                .map(|m| {
                    axes.first()
                        .is_some_and(|a| a.iter().any(|s| s.contains(&(m.from as usize))))
                })
                .collect(),
            protected_in: vec![None; hub.moves.len()],
            permissive_in: vec![None; hub.moves.len()],
            walk_in: vec![None; arms.len()],
        };
        let moves = |side: &[usize], left: bool| -> Vec<u8> {
            (0..hub.moves.len())
                .filter(|&m| {
                    side.contains(&(hub.moves[m].from as usize))
                        && !hub.moves[m].banned
                        && (hub.moves[m].turn == Turn::Left) == left
                })
                .map(|m| m as u8)
                .collect()
        };
        let clash = |x: &[u8], y: &[u8]| {
            x.iter()
                .any(|&p| y.iter().any(|&q| hub.conflict(p as usize, q as usize)))
        };
        let apart = |x: &[u8], y: &[u8]| {
            let pair = |p, q| crowded.contains(&(p, q)) || crowded.contains(&(q, p));
            clash(x, y) || x.iter().any(|&p| y.iter().any(|&q| pair(p, q)))
        };
        let approach = |i: usize| [moves(&[i], false), moves(&[i], true)].concat();
        let mut weights = Vec::new();
        // Phase and stage of the approaches which run one after the other.
        let mut turns: Vec<(u8, usize)> = vec![];
        for (a, sides) in axes.iter().enumerate() {
            // E.g., a ramp's right turn at a diverging diamond, which runs with
            // the half of the street which does not cross the ramp's way.
            if let [i] = sides.concat()[..] {
                let own = approach(i);
                let open = |t: &&(u8, usize)| !apart(&plan.phases[t.0 as usize].protected, &own);
                if let Some((phase, stage)) = turns.iter().find(open).copied() {
                    plan.join(phase, own);
                    weights[stage] = weight(i).max(weights[stage]);
                    continue;
                }
            }
            let lefts = [moves(&sides[0], true), moves(&sides[1], true)];
            let rest = [moves(&sides[0], false), moves(&sides[1], false)];
            let busy = sides
                .iter()
                .flatten()
                .map(|&i| weight(i))
                .fold(0.0, f64::max);
            // Whether a side's left turns need an arrow.
            let pocket = |k: usize| -> (bool, bool) {
                let mut lanes = 0;
                let mut transit = false;
                for &i in &sides[k] {
                    let Some(s) = &entries[i] else { continue };
                    let own = |m: &&u8| hub.moves[**m as usize].from as usize == i;
                    lanes += lefts[k]
                        .iter()
                        .filter(own)
                        .map(|&m| hub.moves[m as usize].links.len())
                        .max()
                        .unwrap_or(0)
                        * usize::from(s.lanes.len() > 1);
                    // Turning cars would cross a center bus lane.
                    transit |= s.lanes.first().is_some_and(|l| l.kind == LaneKind::Bus);
                }
                let marked = sides[k].iter().any(|&i| {
                    entries[i].as_ref().is_some_and(|s| {
                        s.lanes.iter().any(|l| {
                            l.turns & rtd_core::world::TURN_LEFT != 0
                                && l.turns & rtd_core::world::TURN_THROUGH == 0
                        })
                    })
                });
                let only = lanes > 1 || transit;
                (only || marked && busy >= 6.0, only)
            };
            let opposed = !rest[0].is_empty() && !rest[1].is_empty()
                || clash(&lefts[0], &rest[1])
                || clash(&lefts[1], &rest[0]);
            let first = plan.stages.len();
            // Approaches on one side which cannot run together.
            let all = |k: usize| [&rest[k][..], &lefts[k][..]].concat();
            let split = (0..2).any(|k| clash(&all(k), &all(k)));
            let crowds = crowded.iter().any(|(p, q)| {
                let turns = |k: usize, m| lefts[k].contains(m);
                turns(0, p) && turns(1, q) || turns(0, q) && turns(1, p)
            });
            if split
                || crowds && !opposed
                || clash(&lefts[0], &lefts[1])
                || clash(&rest[0], &rest[1])
            {
                // One after the other.
                for &i in sides.iter().flatten() {
                    let own = approach(i);
                    if own.is_empty() {
                        continue;
                    }
                    let open =
                        |t: &&(u8, usize)| !apart(&plan.phases[t.0 as usize].protected, &own);
                    match turns.iter().find(open).copied() {
                        Some((phase, stage)) => {
                            plan.join(phase, own);
                            weights[stage] = weight(i).max(weights[stage]);
                        }
                        None => {
                            let ix = plan.add(own, vec![]);
                            turns.push((ix, plan.stages.len()));
                            plan.stages.push(Stage([Some(ix), None]));
                            weights.push(weight(i));
                        }
                    }
                }
                plan.rests &= a > 0 || turns.len() < 2;
            } else {
                let mut kinds = [(false, false); 2];
                if opposed {
                    kinds = [pocket(0), pocket(1)];
                }
                // Each left turn shares a ring with the traffic it crosses.
                let mut arrows = Stage([None, None]);
                for k in 0..2 {
                    if kinds[k].0 && !lefts[k].is_empty() {
                        arrows.0[k] = Some(plan.add(lefts[k].clone(), vec![]));
                    }
                }
                let turns = match arrows {
                    Stage([Some(a), Some(b)]) if crowds => {
                        vec![Stage([Some(a), None]), Stage([None, Some(b)])]
                    }
                    Stage([None, None]) => vec![],
                    _ => vec![arrows],
                };
                for stage in turns {
                    plan.stages.push(stage);
                    weights.push(busy * 0.35);
                }
                let mut through = Stage([None, None]);
                for (k, slot) in through.0.iter_mut().enumerate() {
                    let other = 1 - k;
                    let mut protected = rest[other].clone();
                    let mut permissive = vec![];
                    if !opposed {
                        protected.extend(&lefts[other]);
                    } else if !kinds[other].1 {
                        permissive = lefts[other].clone();
                    }
                    if protected.is_empty() && permissive.is_empty() {
                        continue;
                    }
                    *slot = Some(plan.add(protected, permissive));
                }
                if through.0.iter().any(Option::is_some) {
                    plan.stages.push(through);
                    weights.push(busy);
                }
            }
            if a == 0 {
                plan.main = plan.stages.len().saturating_sub(1).max(first);
            }
        }
        // Whoever may ignore a ban goes with the rest of the approach.
        for m in (0..hub.moves.len()).filter(|&m| hub.moves[m].banned) {
            let own = |&p: &u8| hub.moves[p as usize].from == hub.moves[m].from;
            if let Some(p) = plan.phases.iter().position(|p| p.protected.iter().any(own)) {
                plan.phases[p].permissive.push(m as u8);
                plan.permissive_in[m] = Some(p as u8);
            }
        }
        plan.assign_walks(hub);
        // Where traffic of every phase uses an arm, people cross alone.
        let alone: Vec<u8> = (0..hub.arms.len())
            .filter(|&k| hub.arms[k].crosswalk.is_some() && plan.walk_in[k].is_none())
            .map(|k| k as u8)
            .collect();
        if !alone.is_empty() && !plan.stages.is_empty() {
            let ix = plan.add(vec![], vec![]);
            for &k in &alone {
                plan.walk_in[k as usize] = Some(ix);
            }
            plan.phases[ix as usize].walks = alone;
            plan.stages.push(Stage([Some(ix), None]));
            weights.push(0.0);
        }
        plan.time(hub, &weights, period, central);
        plan
    }

    fn add(&mut self, protected: Vec<u8>, permissive: Vec<u8>) -> u8 {
        let ix = self.phases.len() as u8;
        for &m in &protected {
            self.protected_in[m as usize] = Some(ix);
        }
        for &m in &permissive {
            self.permissive_in[m as usize] = Some(ix);
        }
        self.phases.push(Phase {
            protected,
            permissive,
            ..Phase::default()
        });
        ix
    }

    fn join(&mut self, phase: u8, moves: Vec<u8>) {
        for &m in &moves {
            self.protected_in[m as usize] = Some(phase);
        }
        self.phases[phase as usize].protected.extend(moves);
    }

    /// Lets people cross an arm beside the parallel through traffic, clear of
    /// arrows into or out of the arm.
    fn assign_walks(&mut self, hub: &Hub) {
        for (k, arm) in hub.arms.iter().enumerate() {
            if arm.crosswalk.is_none() {
                continue;
            }
            let arrows_in = |p: &Phase| {
                p.protected.iter().any(|&m| {
                    let m = &hub.moves[m as usize];
                    m.from as usize == k || m.to as usize == k && m.turn == Turn::Through
                })
            };
            let best = (0..self.phases.len())
                .filter(|&p| !arrows_in(&self.phases[p]))
                .filter_map(|p| {
                    // Every phase which may run at the same time.
                    let stage = self.stages.iter().find(|s| s.0.contains(&Some(p as u8)))?;
                    let beside = stage.0.iter().flatten().filter(|&&q| q != p as u8);
                    if beside
                        .into_iter()
                        .any(|&q| arrows_in(&self.phases[q as usize]))
                    {
                        return None;
                    }
                    let parallel = self.phases[p]
                        .protected
                        .iter()
                        .filter(|&&m| hub.moves[m as usize].turn == Turn::Through)
                        .map(|&m| {
                            let d = hub.arms[hub.moves[m as usize].from as usize].dir;
                            d.perp_dot(arm.dir).abs()
                        })
                        .fold(0.1, f64::max);
                    // The ring whose arrow leads into the arm comes first in
                    // the same ring, so the arrow is over before the walk.
                    let turns_in = self.phases[p].protected.iter().any(|&m| {
                        let m = &hub.moves[m as usize];
                        m.to as usize == k && m.turn == Turn::Right
                    });
                    Some((p, parallel + if turns_in { 0.5 } else { 0.0 }))
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((p, _)) = best {
                self.phases[p].walks.push(k as u8);
                self.walk_in[k] = Some(p as u8);
            }
        }
    }

    fn time(&mut self, hub: &Hub, weights: &[f64], period: Period, central: bool) {
        let stages = self.stages.clone();
        for (s, stage) in stages.iter().enumerate() {
            for &p in stage.0.iter().flatten() {
                let phase = &mut self.phases[p as usize];
                let all: Vec<u8> = phase
                    .protected
                    .iter()
                    .chain(&phase.permissive)
                    .copied()
                    .collect();
                let speed = all
                    .iter()
                    .map(|&m| hub.arms[hub.moves[m as usize].from as usize].speed)
                    .fold(8.0, f64::max);
                let turning = all
                    .iter()
                    .all(|&m| hub.moves[m as usize].turn == Turn::Left);
                let width = all
                    .iter()
                    .map(|&m| hub.moves[m as usize].line().len())
                    .fold(10.0, f64::max);
                // The Institute of Transportation Engineers' formula: a second
                // to react, and 10 ft/s2 to stop.
                let speed = if turning { 9.0 } else { speed };
                phase.yellow = ((1.0 + speed / (2.0 * 3.05)) * 2.0)
                    .round()
                    .clamp(6.0, 11.0)
                    / 2.0;
                phase.all_red = (((width + 5.0) / speed.max(9.0)) * 2.0)
                    .round()
                    .clamp(2.0, 7.0)
                    / 2.0;
                let crossing = phase
                    .walks
                    .iter()
                    .filter_map(|&k| hub.arms[k as usize].crosswalk)
                    .map(|(a, b)| a.distance(b))
                    .fold(0.0, f64::max);
                phase.clearance = (crossing / WALK_SPEED).ceil();
                phase.lead = if central && !phase.walks.is_empty() && !all.is_empty() {
                    3.0
                } else {
                    0.0
                };
                phase.min = if turning {
                    5.0
                } else if s == self.main {
                    12.0
                } else {
                    7.0
                };
            }
        }
        let big = weights.iter().copied().fold(0.0, f64::max);
        let target = match (central, period) {
            (true, Period::Night) => 60.0,
            (true, Period::Late) => 75.0,
            (true, _) => 90.0,
            (_, Period::Night) => 60.0,
            (_, Period::Late) => 80.0,
            (_, Period::Midday) if big >= 12.0 => 100.0,
            (_, Period::Morning | Period::Evening) if big >= 12.0 => 120.0,
            _ => 80.0,
        };
        let floor = |plan: &Self, s: &Stage| {
            s.0.iter()
                .flatten()
                .map(|&p| {
                    let p = &plan.phases[p as usize];
                    let walk = if p.walks.is_empty() || !plan.recall && !central {
                        0.0
                    } else {
                        WALK + p.clearance + p.lead - p.yellow
                    };
                    p.min.max(walk)
                })
                .fold(0.0, f64::max)
        };
        let change: f64 = stages.iter().map(|s| self.change(s)).sum();
        let floors: Vec<f64> = stages.iter().map(|s| floor(self, s)).collect();
        let total: f64 = weights.iter().sum();
        // Downtown cycles stay equal so that streets stay in step.
        let least = change + floors.iter().sum::<f64>();
        self.cycle = if least > target {
            (least / 10.0).ceil() * 10.0
        } else {
            target
        };
        let spare = self.cycle - least;
        for (i, stage) in stages.iter().enumerate() {
            let split = floors[i] + spare * weights[i] / total.max(1e-9);
            let change = self.change(stage);
            for &p in stage.0.iter().flatten() {
                let p = &mut self.phases[p as usize];
                p.split = split + change - p.change();
            }
        }
        self.offset = self.offset_for(hub);
        let quiet = weights.iter().skip(1).copied().fold(0.0, f64::max) < 4.0;
        self.flash = period == Period::Night && !central && quiet && hub.ix.0.is_multiple_of(7);
    }

    fn change(&self, s: &Stage) -> f64 {
        s.0.iter()
            .flatten()
            .map(|&p| self.phases[p as usize].change())
            .fold(0.0, f64::max)
    }

    /// Starts the main green when a platoon arrives which passes the other
    /// signals of a straight street on green.
    fn offset_for(&self, hub: &Hub) -> f64 {
        /// Seconds of the main phase where two busy streets cross.
        const PLATOON: f64 = 36.0;
        let Some(stage) = self.stages.get(self.main) else {
            return 0.0;
        };
        let mut heads: Vec<(DVec2, f64)> = Vec::new();
        for &p in stage.0.iter().flatten() {
            for &m in &self.phases[p as usize].protected {
                let arm = &hub.arms[hub.moves[m as usize].from as usize];
                if hub.moves[m as usize].turn == Turn::Through {
                    heads.push((-arm.dir, arm.speed));
                }
            }
        }
        let Some(&(dir, speed)) = heads.first() else {
            return 0.0;
        };
        // One axis for both directions, so neighbors agree on the sign.
        let two_way = heads.iter().any(|h| h.0.dot(dir) < -0.5);
        let snapped = {
            let step = std::f64::consts::PI / 36.0;
            DVec2::from_angle((dir.to_angle() / step).round() * step)
        };
        let travel = hub.center.dot(snapped) / (speed * 0.9);
        let before: f64 = self.stages[..self.main]
            .iter()
            .map(|s| self.length(s))
            .sum();
        let start = if two_way {
            let half = self.cycle / 2.0;
            (travel / half).round().rem_euclid(2.0) * half
        } else {
            // A longer green begins sooner, not ends later.  The short street
            // ahead then empties before others turn into it.
            travel - (self.length(stage) - PLATOON).max(0.0)
        };
        (start - before).rem_euclid(self.cycle)
    }

    fn length(&self, s: &Stage) -> f64 {
        let p =
            s.0.iter()
                .flatten()
                .next()
                .map(|&p| &self.phases[p as usize]);
        p.map_or(0.0, |p| p.split + p.change())
    }

    /// Shifts the timing so that the plan starts at another time.
    fn local(&self, time: f64) -> f64 {
        (time - self.offset).rem_euclid(self.cycle)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Light {
    Red,
    Green,
    Yellow,
    /// All red after yellow.
    Clear,
    /// Finished, and waiting for the other ring.
    Done,
}

#[derive(Clone, Copy, Debug)]
struct Ring {
    light: Light,
    since: f64,
}

/// A running signal.
#[derive(Clone, Debug)]
pub struct Controller {
    stage: usize,
    rings: [Ring; 2],
    /// The walk sign came on in this stage.
    walking: bool,
    /// When each phase last changed its light.
    changed: Vec<f64>,
    now: f64,
    /// Seconds of priority given in this cycle.
    extended: f64,
    hurried: bool,
    /// When a train closed each move.
    closed: Vec<Option<f64>>,
    /// Until when people clear each crosswalk which a train has closed.
    clearing: Vec<Option<f64>>,
    /// Phase in which a bus starts ahead of other traffic, and whether that bus
    /// has left.
    ahead: Option<(u8, bool)>,
}

/// What detectors report for one step.
#[derive(Clone, Debug, Default)]
pub struct Demand {
    /// Traffic waits or approaches, per phase.
    pub calls: Vec<bool>,
    /// Everyone with a green waits for room beyond the intersection, per
    /// phase.
    pub full: Vec<bool>,
    /// Someone waits or approaches whose way out has room, per phase.
    pub free: Vec<bool>,
    /// Someone waits to cross, per arm.
    pub buttons: Vec<bool>,
    /// Phase wanted by a bus with priority.
    pub transit: Option<u8>,
    /// Phase of a bus which waits at a bus priority signal, and of one which has
    /// just left the stop line there.
    pub bus: Option<u8>,
    pub left: Option<u8>,
    /// Moves which a train closes; empty when open.
    pub held: Vec<bool>,
    /// Arms whose crosswalk a train closes; empty when open.
    pub held_walks: Vec<bool>,
}

/// Seconds of green a bus may gain.
const PRIORITY: f64 = 10.0;

/// Seconds which a bus priority signal comes on ahead of the green.
const HEAD_START: f64 = 4.0;

/// Seconds of yellow when a train closes an arm.
const CLOSING: f64 = 3.6;

impl Controller {
    /// Joins the fixed-time plan at a time.
    pub fn new(plan: &Plan, time: f64) -> Self {
        let mut c = Self {
            stage: 0,
            rings: [Ring {
                light: Light::Red,
                since: time,
            }; 2],
            walking: true,
            changed: vec![time - 30.0; plan.phases.len()],
            now: time,
            extended: 0.0,
            hurried: false,
            closed: vec![],
            clearing: vec![],
            ahead: None,
        };
        let mut into = plan.local(time);
        for (i, s) in plan.stages.iter().enumerate() {
            let length = plan.length(s);
            if into >= length && i + 1 < plan.stages.len() {
                into -= length;
                continue;
            }
            c.stage = i;
            for (r, p) in s.0.iter().enumerate() {
                let Some(p) = p else {
                    c.rings[r].light = Light::Done;
                    continue;
                };
                let phase = &plan.phases[*p as usize];
                let (light, ago) = if into < phase.split {
                    (Light::Green, into)
                } else if into < phase.split + phase.yellow {
                    (Light::Yellow, into - phase.split)
                } else {
                    (Light::Clear, into - phase.split - phase.yellow)
                };
                c.rings[r] = Ring {
                    light,
                    since: time - ago,
                };
                c.changed[*p as usize] = time - ago;
            }
            break;
        }
        c
    }

    pub fn step(&mut self, plan: &Plan, time: f64, demand: &Demand) {
        self.advance(plan, time, demand);
        self.close_walks(plan, demand);
    }

    /// A lit walk sign counts down in full for a train, and stays off until
    /// the first walk that begins after the train.
    fn close_walks(&mut self, plan: &Plan, demand: &Demand) {
        let before = std::mem::take(&mut self.clearing);
        self.clearing = (0..plan.walk_in.len())
            .map(|k| {
                let held = demand.held_walks.get(k).copied().unwrap_or(false);
                let sign = self.timed_walk(plan, k);
                match before.get(k).copied().flatten() {
                    Some(end) if held || self.now < end || sign != WalkSign::DontWalk => Some(end),
                    None if held => {
                        let left = match (sign, plan.walk_in[k]) {
                            (WalkSign::Walk, Some(p)) => plan.phases[p as usize].clearance,
                            (WalkSign::Clearing { seconds }, _) => seconds.into(),
                            _ => 0.0,
                        };
                        Some(self.now + left)
                    }
                    _ => None,
                }
            })
            .collect();
    }

    /// Seconds until people have cleared the crosswalk of an arm which a train
    /// closed.
    pub fn walk_clears(&self, arm: usize) -> f64 {
        let end = self.clearing.get(arm).copied().flatten();
        end.map_or(0.0, |end| (end - self.now).max(0.0))
    }

    fn advance(&mut self, plan: &Plan, time: f64, demand: &Demand) {
        self.now = time;
        let before = std::mem::take(&mut self.closed);
        self.closed = demand
            .held
            .iter()
            .enumerate()
            .map(|(a, h)| h.then(|| before.get(a).copied().flatten().unwrap_or(time)))
            .collect();
        if plan.stages.is_empty() || plan.flash {
            return;
        }
        if let Some((p, gone)) = &mut self.ahead {
            *gone |= demand.left == Some(*p);
        }
        let stage = &plan.stages[self.stage];
        let called = |s: &Stage| {
            s.0.iter().flatten().any(|&p| {
                let phase = &plan.phases[p as usize];
                plan.recall
                    || demand.calls.get(p as usize).copied().unwrap_or(false)
                    || phase
                        .walks
                        .iter()
                        .any(|&k| demand.buttons.get(k as usize).copied().unwrap_or(false))
            })
        };
        let elsewhere = (0..plan.stages.len()).any(|i| i != self.stage && called(&plan.stages[i]));
        // Whoever needs the same full street gains nothing from a green.
        let frees = (0..plan.stages.len()).any(|i| {
            let mut phases = plan.stages[i].0.iter().flatten();
            i != self.stage && phases.any(|&p| demand.free.get(p as usize) == Some(&true))
        });
        let main = self.stage == plan.main;
        let local = plan.local(time);
        let ends: f64 = plan.stages[..=self.stage]
            .iter()
            .map(|s| plan.length(s))
            .sum::<f64>()
            - plan.change(stage);
        let wanted = demand.transit.is_some_and(|p| stage.0.contains(&Some(p)));
        // A bus waits at red elsewhere: shorten the others' greens.
        if demand.transit.is_some() && !wanted && self.extended == 0.0 {
            self.hurried = true;
        }
        let mut finish = [false; 2];
        for (r, p) in stage.0.iter().enumerate() {
            let Some(p) = p else { continue };
            let phase = &plan.phases[*p as usize];
            let ring = self.rings[r];
            if ring.light != Light::Green {
                continue;
            }
            let green = time - ring.since;
            let walk = if self.walking && !phase.walks.is_empty() {
                self.lead(plan, *p) + WALK + phase.clearance - phase.yellow
            } else {
                0.0
            };
            let least = phase.min.max(walk);
            let calls = demand.calls.get(*p as usize).copied().unwrap_or(false);
            let full = demand.full.get(*p as usize).copied().unwrap_or(false);
            let over = if full && frees || main && !plan.rests && !calls {
                elsewhere
            } else if main {
                // The coordinated street gives up its green only at its place
                // in the cycle.
                let past = (local - ends).rem_euclid(plan.cycle);
                elsewhere && past < plan.cycle / 2.0
            } else {
                let share = if self.hurried { 0.6 } else { 1.0 };
                green >= phase.split * share || !calls && !plan.recall
            };
            finish[r] = green >= least && over;
        }
        // A bus about to arrive keeps the green.
        if wanted && !self.hurried && self.extended < PRIORITY && finish.iter().any(|f| *f) {
            self.extended += 0.1;
            finish = [false; 2];
        }
        // Through phases end together, so a left turn never faces traffic
        // which still has green.
        let permissive = stage
            .0
            .iter()
            .flatten()
            .any(|&p| !plan.phases[p as usize].permissive.is_empty());
        let green = |r: usize| self.rings[r].light == Light::Green;
        if (main || permissive || plan.recall) && (0..2).any(|r| green(r) && !finish[r]) {
            finish = [false; 2];
        }
        for (r, p) in stage.0.iter().enumerate() {
            let Some(p) = p else { continue };
            let phase = &plan.phases[*p as usize];
            let ring = &mut self.rings[r];
            let age = time - ring.since;
            let next = match ring.light {
                Light::Green if finish[r] => Light::Yellow,
                Light::Yellow if age >= phase.yellow - 1e-6 => Light::Clear,
                Light::Clear if age >= phase.all_red - 1e-6 => Light::Done,
                _ => continue,
            };
            *ring = Ring {
                light: next,
                since: time,
            };
            self.changed[*p as usize] = time;
        }
        if !self.rings.iter().all(|r| r.light == Light::Done) {
            return;
        }
        let n = plan.stages.len();
        let next = (1..n)
            .map(|k| (self.stage + k) % n)
            .find(|&i| i == plan.main || called(&plan.stages[i]))
            .unwrap_or(plan.main);
        if next <= self.stage {
            self.extended = 0.0;
            self.hurried = false;
        }
        self.stage = next;
        let waits = demand
            .bus
            .filter(|p| plan.stages[next].0.contains(&Some(*p)));
        self.ahead = waits.map(|p| (p, false));
        self.walking = plan.recall
            || plan.stages[next].0.iter().flatten().any(|&p| {
                plan.phases[p as usize]
                    .walks
                    .iter()
                    .any(|&k| demand.buttons.get(k as usize).copied().unwrap_or(false))
            })
            || next == plan.main;
        for (r, p) in plan.stages[next].0.iter().enumerate() {
            self.rings[r] = Ring {
                light: if p.is_some() {
                    Light::Green
                } else {
                    Light::Done
                },
                since: time,
            };
            if let Some(p) = p {
                self.changed[*p as usize] = time;
            }
        }
    }

    /// Seconds for which other traffic still has a red in a phase.
    fn lead(&self, plan: &Plan, phase: u8) -> f64 {
        let lead = plan.phases[phase as usize].lead;
        match self.ahead {
            Some((p, _)) if p == phase => lead.max(HEAD_START),
            _ => lead,
        }
    }

    /// What a bus priority signal shows for a move, and seconds since then.
    pub fn bus_aspect(&self, plan: &Plan, mv: usize) -> (BusAspect, f64) {
        let phase = plan.protected_in[mv].or(plan.permissive_in[mv]);
        let closed = self.closed.get(mv).copied().flatten().is_some();
        let Some(p) = phase.filter(|_| !plan.flash && !closed) else {
            return (BusAspect::Stop, 0.0);
        };
        let since = self.now - self.changed[p as usize];
        let green = self.light(plan, p).0 == Light::Green;
        let lead = self.lead(plan, p);
        let aspect = match self.ahead {
            Some((q, false)) if q == p && green && since < lead => BusAspect::Go,
            _ => BusAspect::Stop,
        };
        (aspect, since)
    }

    fn light(&self, plan: &Plan, phase: u8) -> (Light, f64) {
        let Some(stage) = plan.stages.get(self.stage) else {
            return (Light::Red, 0.0);
        };
        match stage.0.iter().position(|p| *p == Some(phase)) {
            Some(r) => (self.rings[r].light, self.now - self.rings[r].since),
            None => (Light::Red, 0.0),
        }
    }

    /// What a move sees, and seconds since the aspect began.
    pub fn aspect(&self, plan: &Plan, mv: usize) -> (Aspect, f64) {
        let (aspect, since) = self.phased(plan, mv);
        let Some(closed) = self.closed.get(mv).copied().flatten() else {
            return (aspect, since);
        };
        let age = self.now - closed;
        match aspect {
            Aspect::Red => (aspect, since),
            _ if age >= CLOSING => (Aspect::Red, (age - CLOSING).min(since)),
            Aspect::GreenArrow | Aspect::FlashingYellowArrow => (Aspect::YellowArrow, age),
            Aspect::Green | Aspect::FlashingYellow => (Aspect::Yellow, age),
            _ => (aspect, since),
        }
    }

    fn phased(&self, plan: &Plan, mv: usize) -> (Aspect, f64) {
        if plan.flash {
            let a = if plan.major[mv] {
                Aspect::FlashingYellow
            } else {
                Aspect::FlashingRed
            };
            return (a, 600.0);
        }
        let since = |p: u8| self.now - self.changed[p as usize];
        if let Some(p) = plan.protected_in[mv] {
            let (light, _) = self.light(plan, p);
            let lead = self.lead(plan, p);
            let leading = lead > since(p) && light == Light::Green;
            let own = plan.permissive_in[mv].is_some() || plan.phases[p as usize].walks.is_empty();
            match light {
                Light::Green if leading => return (Aspect::Red, since(p)),
                Light::Green if own => return (Aspect::GreenArrow, since(p)),
                Light::Green => return (Aspect::Green, since(p) - lead),
                Light::Yellow if own => return (Aspect::YellowArrow, since(p)),
                Light::Yellow => return (Aspect::Yellow, since(p)),
                _ if plan.permissive_in[mv].is_none() => return (Aspect::Red, since(p)),
                _ => {}
            }
        }
        let Some(p) = plan.permissive_in[mv] else {
            return (Aspect::Red, 0.0);
        };
        let lead = self.lead(plan, p);
        match self.light(plan, p).0 {
            Light::Green if since(p) < lead => (Aspect::Red, since(p)),
            Light::Green if plan.protected_in[mv].is_some() => {
                (Aspect::FlashingYellowArrow, since(p) - lead)
            }
            Light::Green => (Aspect::Green, since(p) - lead),
            Light::Yellow => (Aspect::Yellow, since(p)),
            _ => (Aspect::Red, since(p)),
        }
    }

    /// The pedestrian signal across an arm.
    pub fn walk(&self, plan: &Plan, arm: usize) -> WalkSign {
        if self.clearing.get(arm).copied().flatten().is_none() {
            return self.timed_walk(plan, arm);
        }
        match self.walk_clears(arm).ceil() as u8 {
            0 => WalkSign::DontWalk,
            seconds => WalkSign::Clearing { seconds },
        }
    }

    fn timed_walk(&self, plan: &Plan, arm: usize) -> WalkSign {
        let Some(p) = plan.walk_in[arm] else {
            return WalkSign::DontWalk;
        };
        let phase = &plan.phases[p as usize];
        let lead = self.lead(plan, p);
        if plan.flash || !self.walking {
            return WalkSign::DontWalk;
        }
        let since = self.now - self.changed[p as usize];
        let (light, _) = self.light(plan, p);
        let rest = self.stage == plan.main && !plan.recall;
        match light {
            Light::Green if since < lead + WALK => WalkSign::Walk,
            Light::Green if since < lead + WALK + phase.clearance => WalkSign::Clearing {
                seconds: (lead + WALK + phase.clearance - since).ceil() as u8,
            },
            Light::Yellow if !rest || since < phase.yellow => {
                let left = phase.yellow - since;
                WalkSign::Clearing {
                    seconds: left.ceil().max(0.0) as u8,
                }
            }
            _ => WalkSign::DontWalk,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::streets::Streets;
    use crate::traffic::entries;
    use rand::{RngExt, SeedableRng};
    use rtd_core::pack;
    use rtd_core::world::{Control, JunctionIx, RoadGraph};

    /// Trains close crosswalks at every point of the cycle.
    #[test]
    fn trains_get_the_crosswalk_after_a_full_countdown() {
        let path = pack::data_dir().join("pack/roads.bin");
        if !path.exists() {
            return eprintln!("skipped: no {}", path.display());
        }
        let graph: RoadGraph = pack::load(&path).unwrap();
        let signals: Vec<JunctionIx> = (0..graph.junctions.len() as u32)
            .map(JunctionIx)
            .filter(|j| graph.junctions[j.ix()].control == Control::Signal)
            .step_by(97)
            .collect();
        let mut streets = Streets::new(graph.into());
        let mut cut_off = 0;
        for j in signals {
            let hub = streets.hub(j);
            let plan = Plan::new(&hub, &entries(&hub, &mut streets), &[], Period::Midday);
            let mut c = Controller::new(&plan, 40_000.0);
            let mut demand = Demand {
                calls: vec![true; plan.phases.len()],
                buttons: vec![true; hub.arms.len()],
                ..Demand::default()
            };
            let mut before = vec![WalkSign::DontWalk; hub.arms.len()];
            // Every hold begins 7 s later in the cycle than the last.
            for tick in 0..12_000 {
                let held = tick % 1270 >= 900;
                demand.held_walks = vec![held; hub.arms.len()];
                c.step(&plan, 40_000.0 + tick as f64 * 0.1, &demand);
                for (k, last) in before.iter_mut().enumerate() {
                    let sign = c.walk(&plan, k);
                    assert!(!held || sign != WalkSign::Walk, "{j:?}, arm {k}");
                    if held && *last == WalkSign::Walk {
                        let p = plan.walk_in[k].unwrap() as usize;
                        assert!((c.walk_clears(k) - plan.phases[p].clearance).abs() < 1e-6);
                        cut_off += 1;
                    }
                    *last = sign;
                }
            }
        }
        assert!(cut_off > 0);
    }

    /// Runs real intersections with random demand.
    #[test]
    fn conflicting_moves_never_share_a_green() {
        let path = pack::data_dir().join("pack/roads.bin");
        if !path.exists() {
            return eprintln!("skipped: no {}", path.display());
        }
        let graph: RoadGraph = pack::load(&path).unwrap();
        let signals: Vec<JunctionIx> = (0..graph.junctions.len() as u32)
            .map(JunctionIx)
            .filter(|j| graph.junctions[j.ix()].control == Control::Signal)
            .step_by(23)
            .collect();
        assert!(signals.len() > 50);
        let mut streets = Streets::new(graph.into());
        let mut rng = rand_pcg::Pcg32::seed_from_u64(1);
        let mut greens = 0;
        let mut barred = vec![];
        let mut bad = std::collections::BTreeSet::new();
        for j in signals {
            let hub = streets.hub(j);
            let n = hub.moves.len();
            let entries = entries(&hub, &mut streets);
            // Right turns into the same road yield.
            let firm = |m: usize| hub.moves[m].turn != Turn::Right && !hub.moves[m].yields;
            let lefts = |&(a, b): &(usize, usize)| {
                let way = |m: usize| hub.arms[hub.moves[m].from as usize].dir;
                let left = |m: usize| hub.moves[m].turn == Turn::Left;
                left(a) && left(b) && way(a).dot(way(b)) < -0.6
            };
            let crowds = j.0 % 2 == 0;
            let pairs: Vec<(usize, usize)> = (0..n)
                .flat_map(|a| (0..n).map(move |b| (a, b)))
                .filter(|&(a, b)| a != b && firm(a) && firm(b))
                .filter(|p| hub.conflict(p.0, p.1) || crowds && lefts(p))
                .collect();
            let crowded: Vec<(u8, u8)> = pairs
                .iter()
                .filter(|p| lefts(p))
                .map(|&(a, b)| (a as u8, b as u8))
                .collect();
            for period in [Period::Morning, Period::Midday, Period::Late] {
                let plan = Plan::new(&hub, &entries, &crowded, period);
                if plan.flash {
                    continue;
                }
                let mut c = Controller::new(&plan, 40_000.0);
                let mut walked = vec![false; hub.arms.len()];
                let all = Demand {
                    calls: vec![true; plan.phases.len()],
                    buttons: vec![true; hub.arms.len()],
                    ..Demand::default()
                };
                for tick in 0..3000 {
                    c.step(&plan, 40_000.0 + tick as f64 * 0.1, &all);
                    for (k, w) in walked.iter_mut().enumerate() {
                        *w |= c.walk(&plan, k) == WalkSign::Walk;
                    }
                }
                let crosses = |k: &usize| hub.arms[*k].crosswalk.is_some() && !walked[*k];
                barred.extend((0..walked.len()).filter(crosses).map(|k| (j, k)));
                let mut c = Controller::new(&plan, 40_000.0);
                // When each move last had the right of way.
                let mut ended = vec![f64::NEG_INFINITY; n];
                let mut demand = Demand::default();
                for tick in 0..4000 {
                    let t = 40_000.0 + tick as f64 * 0.1;
                    if tick % 50 == 0 {
                        demand.calls = plan.phases.iter().map(|_| rng.random_bool(0.5)).collect();
                        demand.buttons = hub.arms.iter().map(|_| rng.random_bool(0.2)).collect();
                        let mut phase = |odds| {
                            rng.random_bool(odds)
                                .then(|| rng.random_range(0..plan.phases.len().max(1)) as u8)
                        };
                        demand.transit = phase(0.1);
                        demand.bus = phase(0.5);
                        demand.left = phase(0.1);
                    }
                    if tick % 600 == 0 {
                        let closed = rng.random_bool(0.2);
                        demand.held = hub.moves.iter().map(|_| closed && rng.random()).collect();
                    }
                    c.step(&plan, t, &demand);
                    let rights: Vec<bool> = (0..n)
                        .map(|m| match c.aspect(&plan, m).0 {
                            Aspect::GreenArrow => true,
                            // Ends a green arrow, or a flashing yellow one.
                            Aspect::YellowArrow => t - ended[m] < 0.15,
                            Aspect::Green | Aspect::Yellow => hub.moves[m].turn != Turn::Left,
                            _ if c.bus_aspect(&plan, m).0 == BusAspect::Go => {
                                hub.moves[m].turn != Turn::Left
                            }
                            _ => false,
                        })
                        .collect();
                    for &(a, b) in &pairs {
                        if !rights[a] {
                            continue;
                        }
                        greens += 1;
                        let gap = t - ended[b];
                        if gap < 0.9 && bad.insert((j, a.min(b), a.max(b))) {
                            let c = streets.graph.junctions[j.ix()].center;
                            let at = rtd_core::geo::unproject(DVec2::new(c[0].into(), c[1].into()));
                            println!("{at:?} {period:?}: {a} came {gap:.1} s after {b}");
                        }
                    }
                    for m in (0..n).filter(|&m| rights[m]) {
                        ended[m] = t;
                    }
                }
            }
        }
        assert!(greens > 0);
        assert!(bad.is_empty(), "{} conflicts", bad.len());
        assert!(barred.is_empty(), "no walk signs: {barred:?}");
    }
}
