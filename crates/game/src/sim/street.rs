//! The street around the player: signals, scheduled buses and trains, and
//! traffic.

use std::sync::Arc;

use glam::{DQuat, DVec2, DVec3};
use rtd_core::network::{StopIx, Swing};
use rtd_core::world::{Control, JunctionIx};
use rtd_ops::input::{Aspect as Shown, Event, Lead, RailAspect as Block, RailSignal, SignalAhead};
use rtd_passengers as people;
use rtd_physics::collision::{Body, Collider, Obstacles};
use rtd_physics::{Bus, DT};
use rtd_schedule::{Day, VehicleIx};
use rtd_traffic::{
    Activity, Aspect, BusAspect, Config, ELBOW_ROOM, Kind, Player, RailAspect, RailSignalAhead,
    RailSignalKind, Rect, Shape, Traffic, Turning, Vehicle, VehicleId, WalkerId, Weather,
};
use rtd_world::{ControlPoint, Turn, World};
use rustc_hash::{FxHashMap, FxHashSet};

use super::course::{Course, angle_between, full_stop};
use super::impact::{self, Blow, Contacted};
use super::leg::{Leg, Line};
use super::{PLAYER, TICK_DT};
use crate::weather;

/// `Lead::id` of cones and people, who are no vehicles.
pub const ROAD_WORK: u32 = u32::MAX;
pub const ON_FOOT: u32 = u32::MAX - 1;
/// Meters of height from which somebody is on another road, above or below.
const STOREY: f64 = 3.5;
/// Hardest braking for a yellow signal in m/s², with somebody standing, and
/// with everybody seated.
const COMFORT: [f64; 2] = [1.6, 3.0];
/// Highest speed in m/s at which a driver watches the front corners.
const MANEUVER: f64 = 7.0;
/// Vehicles within this distance can touch the player's.
const TOUCH: f64 = 30.0;

/// A traffic signal ahead.
#[derive(Clone, Copy, Debug)]
pub struct Light {
    pub junction: JunctionIx,
    /// Stop line and far side, in meters along the leg.
    pub line: f64,
    pub exit: f64,
    pub turn: Turn,
    pub aspect: Aspect,
    /// Seconds since the aspect began.
    pub since: f64,
    /// Where the approach has a bus priority signal.  With a vertical bar,
    /// `aspect` is a green arrow.
    pub bus: Option<BusAspect>,
}

/// Where the player is, and how fast.
#[derive(Clone, Copy, Debug)]
pub struct Here {
    pub time: f64,
    pub dist: f64,
    pub speed: f64,
    pub length: f64,
    pub width: f64,
    /// Somebody aboard has no seat.
    pub standees: bool,
}

/// Seconds which an operator needs to hear a siren, look, and stop.
const NOTICED: f64 = 8.0;

/// Whether a point lies in the stop at `mark`, in front of a bus at `dist`.
fn in_stop(course: &Course, dist: f64, mark: f64) -> impl Fn(DVec3) -> bool {
    const LONG: f64 = 26.0;
    let (sign, heading) = course.at(mark);
    let ahead = DVec2::from_angle(heading);
    move |p| {
        let r = (p - sign).truncate();
        let (along, left) = (r.dot(ahead), ahead.perp_dot(r));
        (-LONG..2.0).contains(&along)
            && mark + along > dist
            && (-4.5..1.5).contains(&left)
            && (p.z - sign.z).abs() < 3.0
    }
}

fn stands_in(v: &Vehicle, taken: &impl Fn(DVec3) -> bool) -> bool {
    v.speed < 0.5
        && v.presence > 0.5
        && v.sections.iter().any(|s| {
            let r = s.rect();
            let end = (r.axis * r.half.x).extend(0.0);
            let c = r.center.extend(s.pose.position.z);
            taken(c) || taken(c - end) || taken(c + end)
        })
}

fn siren_behind(v: &Vehicle, gap: DVec2, along: f64, axis: DVec2) -> bool {
    v.activity == Activity::Responding
        && gap.length() < 60.0
        && along < 0.0
        && gap.perp_dot(axis).abs() < 15.0
        && v.heading().dot(axis) > 0.7
}

/// A vehicle which the player overtakes, or which overtakes the player.
#[derive(Clone, Copy, Debug)]
struct Near {
    clearance: f64,
    slowest: f64,
    since: f64,
}

#[derive(Clone, Copy)]
struct Seen {
    /// A careful operator could stop, now or earlier.
    avoidable: bool,
    /// When somebody moved into the way right in front.
    cut_in: Option<f64>,
    gap: f64,
    last: f64,
}

/// An intersection where the player must give way to others.
#[derive(Clone, Copy, Debug)]
struct Entry {
    /// Stop line and far side, in meters along the leg.
    line: f64,
    exit: f64,
    /// Direction of the approach.
    heading: DVec2,
    /// Oncoming traffic has the right of way, instead of cross traffic.
    oncoming: bool,
    /// When the player pulled out.
    since: f64,
}

/// Where the way moves over into another lane.
#[derive(Clone, Copy, Debug)]
pub struct Over {
    /// The first and last meters along the leg.
    pub from: f64,
    pub to: f64,
    /// Meters to the left.
    pub left: f64,
    /// A point in the new lane, and the direction there.
    lane: (DVec3, DVec2),
}

impl Over {
    /// The next one within `ahead` meters which is not over at `dist`.
    pub fn find(course: &Course, dist: f64, ahead: f64) -> Option<Self> {
        const REACH: f64 = 45.0;
        const STEP: f64 = 5.0;
        // On a bend, the way moves sideways without leaving the lane.
        const STRAIGHT: f64 = 0.06;
        const LANE: f64 = 2.0;
        let start = |i: u32| dist - REACH + STEP * f64::from(i);
        let moved = |i: u32| {
            let ((a, from), (b, to)) = (course.at(start(i)), course.at(start(i) + REACH));
            let straight = angle_between(to, from).abs() < STRAIGHT;
            let way = DVec2::from_angle(to);
            straight.then(|| way.perp_dot((b - a).truncate()))
        };
        let wide = |i: &u32| moved(*i).is_some_and(|m| m.abs() > LANE);
        let first = (0..((REACH + ahead) / STEP) as u32).find(wide)?;
        // The lane is reached where the way has moved farthest.
        let far = |i: &u32| moved(*i).map_or(0.0, f64::abs);
        let most = (first..first + 6).max_by(|a, b| far(a).total_cmp(&far(b)))?;
        let (begin, left) = (start(most), moved(most)?);
        let ((old, _), (new, to)) = (course.at(begin), course.at(begin + REACH));
        let way = DVec2::from_angle(to);
        let aside = |s: f64| way.perp_dot((course.at(s).0 - old).truncate()) / left;
        let places = || (0..=REACH as u32).map(|i| begin + f64::from(i));
        let over = Self {
            from: places().find(|&s| aside(s) > 0.1)?,
            to: places().find(|&s| aside(s) > 0.9)?,
            left,
            lane: (new, way),
        };
        (over.to > dist).then_some(over)
    }
}

/// Where the way into a left turn leaves its lane, given where the way reaches
/// the intersection.  Some ways cut the corner up to 25 m before that.
pub fn leaves_lane(course: &Course, at: f64) -> f64 {
    const BEND: f64 = 0.015;
    (0..=25)
        .map(|i| at - f64::from(i))
        .take_while(|&s| s > 0.0 && course.curvature(s) > BEND)
        .last()
        .unwrap_or(at)
}

/// Whether a vehicle whose front is `along` meters ahead of the bumper, and
/// which gains `faster` m/s, is beside a bus of length `bus` in `seconds`, or
/// within the `after` seconds which follow.
fn meets(along: f64, vehicle: f64, faster: f64, seconds: f64, after: f64, bus: f64) -> bool {
    let then = along + faster * seconds;
    then + faster * after > -bus && then - vehicle < 3.0
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Threat {
    Vehicle(VehicleId),
    Walker(WalkerId),
}

pub struct Street {
    pub traffic: Traffic,
    pub light: Option<Light>,
    /// The signal after `light`, which may follow within a bus length.
    pub next_light: Option<Light>,
    signal: Option<RailSignalAhead>,
    /// The player's last standstill, in meters along the leg.
    halted: f64,
    /// The signal which is yellow, and whether the player could stop when the
    /// light changed.
    warned: Option<(JunctionIx, bool)>,
    /// The intersection which the player blocks, and since when.
    blocking: Option<(JunctionIx, f64)>,
    entry: Option<Entry>,
    /// Direction of the street, except in bends.
    street: Option<DVec2>,
    /// Where the front should be, and the direction of the way there.
    lane: Option<(DVec2, DVec2)>,
    beside: FxHashMap<VehicleId, Near>,
    shapes: Vec<Shape>,
    bodies: Vec<Body>,
    blows: Vec<Blow>,
    /// Vehicles ahead of the bumper, and whether the player had the time to
    /// stop behind each.
    threats: FxHashMap<Threat, Seen>,
    /// Somebody just came into the way, too close for a smooth stop.
    pub sudden: bool,
    /// When the player last touched each vehicle.
    touched: FxHashMap<VehicleId, f64>,
    /// Trips and stops of vehicles which opened their doors already.
    met: FxHashSet<(VehicleIx, usize, usize)>,
    /// Where and when customers last changed to the player's route.
    changed: Option<(StopIx, f64)>,
}

impl Street {
    /// `alone` keeps the trains of the schedule off the tracks.
    pub fn new(world: &World, day: Arc<Day>, seed: u64, density: f64, alone: bool) -> Self {
        let config = Config {
            seed,
            density,
            empty_tracks: alone,
            ..Config::default()
        };
        Self {
            traffic: Traffic::new(world, day, config),
            light: None,
            next_light: None,
            signal: None,
            halted: f64::NEG_INFINITY,
            warned: None,
            blocking: None,
            entry: None,
            street: None,
            lane: None,
            beside: FxHashMap::default(),
            shapes: Vec::new(),
            bodies: Vec::new(),
            blows: Vec::new(),
            threats: FxHashMap::default(),
            sudden: false,
            touched: FxHashMap::default(),
            met: FxHashSet::default(),
            changed: None,
        }
    }

    pub fn step(
        &mut self,
        world: &World,
        sky: &Weather,
        player: &Player,
        leg: &Leg,
        here: Here,
        events: &mut Vec<Event>,
    ) {
        self.traffic.step(world, here.time, sky, player);
        self.shapes.clear();
        let near = self.traffic.shapes_near(player.position.truncate(), TOUCH);
        self.shapes.extend(near);
        if here.speed.abs() < 0.2 {
            self.halted = here.dist;
        }
        self.watch_ahead(player, here);
        match &leg.line {
            Line::Road(course) => {
                self.watch_light(course, here, events);
                self.watch_entry(course, here);
                let ends = [-35.0, 35.0].map(|d| course.at(here.dist + d).1);
                let bend = angle_between(ends[1], ends[0]);
                self.street = (bend.abs() < 0.06).then(|| DVec2::from_angle(ends[0] + bend / 2.0));
                let (p, heading) = course.at(here.dist);
                self.lane = Some((p.truncate(), DVec2::from_angle(heading)));
                self.watch_neighbors(player, here, events);
            }
            Line::Rail(_) => self.watch_block(events),
        }
    }

    /// Notes who is in the way, and whether a careful operator could stop.
    fn watch_ahead(&mut self, player: &Player, here: Here) {
        /// Seconds to see, decide, and move the foot.
        const REACTION: f64 = 1.5;
        /// A firm stop which keeps standing riders on their feet, in m/s².
        const FIRM: f64 = 2.5;
        /// Seconds to remember whoever a curve hides.
        const MEMORY: f64 = 5.0;
        let time = here.time;
        let Some(front) = player.sections.first() else {
            return;
        };
        let nose = player.position.truncate();
        let half = here.width / 2.0 + 0.2;
        let ours = here.speed.max(0.0);
        let reach = 90.0 + 4.0 * ours;
        let mut seen = self.threats.clone();
        seen.retain(|_, s| time - s.last < MEMORY);
        let mut sudden = false;
        let mut note = |who, gap: f64, theirs: f64, moving: bool| {
            let stop = REACTION * (ours - theirs).max(0.0)
                + (ours * ours - theirs * theirs).max(0.0) / (2.0 * FIRM);
            let avoidable = stop < gap.max(0.1);
            // Whoever comes much closer than the player drove cut in again.
            let before = self.threats.get(&who).copied().filter(|b| {
                let driven = ours * (time - b.last);
                gap > b.gap - 2.0 * driven - 2.0
            });
            sudden |= !avoidable && before.is_none_or(|b| !b.avoidable) && ours > theirs + 0.5;
            let cut_in = match before {
                // Far ahead, a slight bend put the next lane in front, too.
                Some(b) if moving && gap < 15.0 && time - b.last > 0.5 => Some(time),
                Some(b) => b.cut_in,
                None => (moving && gap < 15.0).then_some(time),
            };
            let avoidable = avoidable || before.is_some_and(|b| b.avoidable);
            let now = Seen {
                avoidable,
                cut_in,
                gap,
                last: time,
            };
            seen.insert(who, now);
        };
        for v in self.traffic.vehicles() {
            if v.front().truncate().distance(nose) > reach + v.length() {
                continue;
            }
            let along = v.heading().dot(front.axis);
            let gap = v
                .sections
                .iter()
                .flat_map(|s| s.rect().corners())
                .filter_map(|c| {
                    let to = c - nose;
                    let x = to.dot(front.axis);
                    (x > -1.0 && front.axis.perp_dot(to).abs() < half).then_some(x)
                })
                .fold(f64::INFINITY, f64::min);
            if gap.is_infinite() {
                continue;
            }
            note(
                Threat::Vehicle(v.id),
                gap,
                (v.speed * along).max(0.0),
                v.speed > 0.5,
            );
        }
        for w in self.traffic.walkers().iter().filter(|w| w.presence > 0.5) {
            let to = w.position.truncate() - nose;
            let gap = to.dot(front.axis);
            // Whoever steps toward the way counts already.
            let aside = front.axis.perp_dot(to);
            let step = front.axis.perp_dot(DVec2::from_angle(w.heading)) * w.speed;
            let least = aside.abs().min((aside + step).abs());
            if (0.0..reach).contains(&gap) && least < half {
                note(Threat::Walker(w.id), gap, 0.0, true);
            }
        }
        self.threats = seen;
        self.sudden = sudden;
    }

    /// Whether the player could have avoided the contact.
    fn preventable(&self, hit: &Contacted, at: DVec2, velocity: DVec2, time: f64) -> bool {
        /// Half of a wide lane.
        const LANE: f64 = 1.85;
        const CUT_IN: f64 = 3.0;
        /// Seconds which others need to see a bus which pulls out, and to stop.
        const NOTICE: f64 = 5.0;
        let ours = velocity.dot(hit.toward);
        let theirs = -hit.velocity.dot(hit.toward);
        if velocity.length() < 0.5 {
            return false;
        }
        let pulled_out = self.entry.is_some_and(|e| {
            let same = hit.velocity.normalize_or_zero().dot(e.heading);
            let first = if e.oncoming { same < -0.7 } else { same < 0.7 };
            first && hit.velocity.length() > 0.5 && time - e.since < NOTICE
        });
        let parked = |v: &Vehicle| v.activity == Activity::Parked;
        // Whoever stood beside the bus did not come from the side.
        let beside = velocity.normalize().dot(hit.toward).abs() < 0.7;
        if beside && hit.velocity.length() < 0.1 {
            return true;
        }
        if pulled_out || self.traffic.vehicle(hit.vehicle).is_some_and(parked) {
            return true;
        }
        let strayed = self.lane.is_some_and(|(p, way)| {
            let to = at - p;
            let comes = |v: &Vehicle| v.heading().dot(way) < -0.7;
            way.dot(to).abs() < 3.0
                && way.perp_dot(to) > LANE
                && self.traffic.vehicle(hit.vehicle).is_some_and(comes)
        });
        if strayed {
            return true;
        }
        // Whoever changes lanes has to look first.
        let changed = self.street.is_some_and(|way| {
            let side = way.perp_dot(hit.toward);
            let aside = |v: DVec2| way.perp_dot(v) * side.signum();
            side.abs() > 0.7
                && aside(velocity) > 0.3
                && aside(velocity) > -aside(hit.velocity)
                && way.dot(hit.velocity) > 0.0
        });
        if changed {
            return true;
        }
        // Whoever goes faster came up from behind, or passed too close.
        let faster = hit.velocity.dot(velocity.normalize_or_zero()) > velocity.length();
        if theirs > ours || faster {
            return false;
        }
        // Whoever moves, and never was in front, came from the side.
        let threat = Threat::Vehicle(hit.vehicle);
        match self.threats.get(&threat) {
            // Nobody can make room for a vehicle which just cut in.
            Some(s) => s.avoidable && s.cut_in.is_none_or(|from| time - from > CUT_IN),
            None => hit.velocity.length() < 0.1,
        }
    }

    fn watch_light(&mut self, course: &Course, here: Here, events: &mut Vec<Event>) {
        let before = self.light.take();
        self.light = self.find_light(course, here.dist, here.dist);
        self.next_light = self
            .light
            .and_then(|l| self.find_light(course, here.dist, l.exit));
        let Some(light) = self.light else {
            self.blocking = None;
            return;
        };
        let left = light.line - here.dist;
        if !matches!(light.aspect, Aspect::Yellow | Aspect::YellowArrow) {
            self.warned = None;
        } else if self.warned.is_none_or(|w| w.0 != light.junction) {
            let brakes = COMFORT[usize::from(!here.standees)];
            let needed = here.speed * 1.0 + here.speed.powi(2) / (2.0 * brakes);
            let could_stop = left + here.speed * light.since > needed;
            self.warned = Some((light.junction, could_stop));
        }
        let crossed = before.is_some_and(|b| {
            // A better estimate of the line is not a crossing.
            b.junction == light.junction
                && (b.line - light.line).abs() < 1.5
                && b.line > here.dist - here.speed * TICK_DT
        });
        if crossed && left <= 0.0 {
            // The bar turns back once the bus is over the line.
            let ahead = before.filter(|b| b.bus == Some(BusAspect::Go));
            let light = ahead.map_or(light, |b| Light {
                aspect: b.aspect,
                ..light
            });
            let turning = matches!(light.turn, Turn::Left | Turn::UTurn);
            let oncoming = match light.aspect {
                Aspect::Red | Aspect::FlashingRed => Some(false),
                Aspect::GreenArrow | Aspect::YellowArrow => None,
                _ => turning.then_some(true),
            };
            self.entry = oncoming.map(|oncoming| Entry {
                line: light.line,
                exit: light.exit,
                heading: DVec2::from_angle(course.at(light.line).1),
                oncoming,
                since: here.time,
            });
            let halted = here.dist - self.halted < 15.0;
            let aspect = match light.aspect {
                Aspect::Red if halted && light.turn == Turn::Right => None,
                Aspect::Red => Some(Shown::Red),
                Aspect::FlashingRed if halted => None,
                Aspect::FlashingRed => Some(Shown::Red),
                Aspect::Yellow | Aspect::YellowArrow => Some(Shown::Yellow),
                _ => Some(Shown::Green),
            };
            if let Some(aspect) = aspect {
                events.push(Event::SignalEntered {
                    aspect,
                    could_stop: self.warned.is_some_and(|w| w.1),
                });
            }
        }
        let inside = left < -2.0 && here.dist - here.length < light.exit;
        if inside && light.aspect == Aspect::Red && here.speed.abs() < 0.2 {
            let since = match self.blocking {
                Some((j, t)) if j == light.junction => t,
                _ => here.time,
            };
            if (3.0..3.1).contains(&(here.time - since)) {
                events.push(Event::BlockedIntersection);
            }
            self.blocking = Some((light.junction, since));
        } else if !inside {
            self.blocking = None;
        }
    }

    /// Notes when the player pulls out where others have the right of way.
    fn watch_entry(&mut self, course: &Course, here: Here) {
        if let Some(e) = &mut self.entry {
            if !(e.line - 2.0..e.exit + here.length).contains(&here.dist) {
                self.entry = None;
            } else if here.speed.abs() < 0.2 {
                e.since = here.time;
            }
            return;
        }
        self.entry = course
            .controls_ahead(here.dist - 40.0, 60.0)
            .iter()
            .filter(|c| full_stop(c.control))
            .map(|c| (c, self.sign_line(c, here.dist).unwrap_or(c.dist - 6.0)))
            .find(|(c, line)| {
                let ran = self.halted < line - 8.0;
                (*line..c.exit).contains(&here.dist) && (c.control == Control::MinorStop || ran)
            })
            .map(|(c, line)| Entry {
                line,
                exit: c.exit,
                heading: DVec2::from_angle(course.at(line).1),
                oncoming: false,
                since: here.time,
            });
    }

    /// The first signal whose far side lies beyond `after`.
    fn find_light(&self, course: &Course, dist: f64, after: f64) -> Option<Light> {
        let point = course
            .controls_ahead(dist - 60.0, 260.0)
            .iter()
            .filter(|c| c.control == Control::Signal)
            .find(|c| c.exit > after)?;
        let junction = point.junction?;
        if let Some(l) = self.traffic.stop_line()
            && l.junction == junction
            && let Some(aspect) = l.aspect
        {
            return Some(Light {
                junction,
                line: dist + l.distance,
                exit: point.exit,
                turn: l.turn,
                aspect: match l.bus {
                    Some(BusAspect::Go) => Aspect::GreenArrow,
                    _ => aspect,
                },
                since: l.since,
                bus: l.bus,
            });
        }
        // Off the trip's path, look for the head which faces the approach.
        let (at, heading) = course.at(point.dist - 6.0);
        let head = self
            .traffic
            .heads_near(at.truncate(), 30.0)
            .into_iter()
            .filter(|h| h.id.junction == junction && (h.heading - heading).cos() > 0.7)
            .min_by(|a, b| {
                let d = |p: DVec2| p.distance(at.truncate());
                d(a.position).total_cmp(&d(b.position))
            })?;
        let shown = self.traffic.signal(head.id)?;
        let aspect = match point.turn {
            Turn::Left | Turn::UTurn => shown.left.or(shown.through),
            Turn::Right => shown.right.or(shown.through),
            Turn::Through => shown.through,
        }?;
        // The lanes of a skewed street end at different places, and only their
        // average is known.
        let line = course
            .path
            .project(head.position, point.dist - 40.0..point.dist + 5.0)
            .0
            - 4.0;
        Some(Light {
            junction,
            line,
            exit: point.exit,
            turn: point.turn,
            aspect,
            since: shown.since,
            bus: None,
        })
    }

    /// Stop line of a stop sign, in meters along the leg.
    pub fn sign_line(&self, point: &ControlPoint, dist: f64) -> Option<f64> {
        let l = self.traffic.stop_line()?;
        let line = dist + l.distance;
        (Some(l.junction) == point.junction && (line - point.dist).abs() < 25.0).then_some(line)
    }

    fn watch_block(&mut self, events: &mut Vec<Event>) {
        let next = self.traffic.rail_signal_ahead();
        if let Some(old) = self.signal
            && old.distance < 6.0
            && next.is_none_or(|n| n.signal != old.signal)
        {
            events.push(Event::RailSignal(RailSignal {
                aspect: block(old.aspect),
                street: old.kind == RailSignalKind::Street,
                authorized: false,
            }));
        }
        self.signal = next;
    }

    pub fn block_signal(&self) -> Option<SignalAhead> {
        self.signal.map(|s| SignalAhead {
            id: s.signal.0,
            distance: s.distance as f32,
            aspect: block(s.aspect),
            street: s.kind == RailSignalKind::Street,
        })
    }

    /// Bicycles which the player passes, and sirens which pass the player.
    fn watch_neighbors(&mut self, player: &Player, here: Here, events: &mut Vec<Event>) {
        let Some(front) = player.sections.first() else {
            return;
        };
        let nose = player.position.truncate();
        self.beside.retain(|&id, near| {
            let Some(v) = self.traffic.vehicle(id) else {
                return false;
            };
            let gap = v.front().truncate() - nose;
            let behind = gap.dot(front.axis) < -here.length - 3.0;
            let gone = gap.length() > 90.0;
            if v.kind == Kind::Bicycle && behind {
                events.push(Event::PassedBicyclist {
                    clearance: near.clearance as f32,
                });
                return false;
            }
            if v.activity == Activity::Responding {
                let passed = gap.dot(front.axis) > 3.0;
                if (gone || passed) && here.time - near.since > NOTICED {
                    events.push(Event::EmergencyVehicle {
                        yielded: near.slowest < 2.5,
                    });
                }
                return !gone && !passed;
            }
            !gone
        });
        for v in self.traffic.vehicles() {
            let gap = v.front().truncate() - nose;
            let along = gap.dot(front.axis);
            let aside = gap.perp_dot(front.axis).abs();
            let siren = siren_behind(v, gap, along, front.axis);
            let rider = v.kind == Kind::Bicycle
                && v.heading().dot(front.axis) > 0.7
                && here.speed > v.speed
                && (-here.length..0.0).contains(&along)
                && aside < 4.0;
            if siren || rider {
                let clearance = aside - here.width / 2.0 - v.sections[0].width / 2.0;
                let near = self.beside.entry(v.id).or_insert(Near {
                    clearance,
                    slowest: here.speed,
                    since: here.time,
                });
                near.clearance = near.clearance.min(clearance);
                near.slowest = near.slowest.min(here.speed);
            }
        }
    }

    /// Whether a vehicle with lights and siren has come up behind the player
    /// within the last `patience` seconds.
    pub fn siren(&self, time: f64, patience: f64) -> bool {
        self.beside.iter().any(|(&id, near)| {
            time - near.since < patience
                && self
                    .traffic
                    .vehicle(id)
                    .is_some_and(|v| v.activity == Activity::Responding)
        })
    }

    /// How far ahead a driver looks, in meters.
    pub fn sight(speed: f64) -> f64 {
        (10.0 * speed).clamp(130.0, 300.0)
    }

    /// The nearest vehicle, person, or cone in the way within `reach` meters along the leg.
    /// `shift` tells how far left of the course the player drives at a place.
    pub fn lead(
        &self,
        course: &Course,
        dist: f64,
        reach: f64,
        shift: impl Fn(f64) -> f64,
    ) -> Option<Ahead> {
        let (here, _) = course.at(dist);
        let here = here.truncate();
        let mut best: Option<Ahead> = None;
        for v in self.traffic.vehicles() {
            if v.front().truncate().distance(here) > reach + v.length() || v.presence < 0.5 {
                continue;
            }
            let ends = dist..dist + reach + v.length();
            let (front, _) = course.path.project(v.front().truncate(), ends);
            for s in &v.sections {
                let r = s.rect();
                for k in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                    let p = r.center + r.axis * (r.half.x * k);
                    let (at, left) = course.path.project(p, dist - 2.0..dist + reach);
                    let (on, heading) = course.at(at);
                    if (on.z - s.pose.position.z).abs() > STOREY
                        || p.distance(on.truncate()) > left.abs() + 1.0
                    {
                        continue;
                    }
                    let along = r.axis.dot(DVec2::from_angle(heading));
                    let half = r.half.y * along.abs() + 0.3 * (1.0 - along.abs());
                    let end = if k.abs() == 1.0 {
                        0.0
                    } else {
                        r.half.x / 4.0 * along.abs()
                    };
                    let end = end + r.half.y * (1.0 - along * along).max(0.0).sqrt();
                    let gap = at - dist - end;
                    if (left - shift(at)).abs() - half < ELBOW_ROOM
                        && gap > 0.0
                        && best.is_none_or(|b| gap < f64::from(b.lead.gap))
                    {
                        best = Some(Ahead {
                            length: v.length(),
                            far: front.max(at) - dist,
                            edge: left + half,
                            inner: left - half,
                            parked: v.activity == Activity::Parked,
                            stands: v.speed < 0.3
                                && !matches!(v.activity, Activity::Driving | Activity::Responding),
                            faces: along < -0.3,
                            lead: Lead {
                                id: v.id.0,
                                gap: gap as f32,
                                speed: (v.speed * along).max(0.0) as f32,
                            },
                        });
                    }
                }
            }
        }
        if let Some(b) = &mut best
            && let Some(v) = self.traffic.vehicle(VehicleId(b.lead.id))
        {
            for c in v.sections.iter().flat_map(|s| s.rect().corners()) {
                let left = course.path.project(c, dist - 2.0..dist + reach + 30.0).1;
                b.edge = b.edge.max(left);
                b.inner = b.inner.min(left);
            }
        }
        let mut small = |p: DVec3, id: u32, stands: bool| {
            if p.truncate().distance(here) > reach {
                return;
            }
            let (at, left) = course.path.project(p.truncate(), dist - 2.0..dist + reach);
            let (on, _) = course.at(at);
            let gap = at - dist - 0.3;
            if (on.z - p.z).abs() < STOREY
                && p.truncate().distance(on.truncate()) < left.abs() + 1.0
                && (left - shift(at)).abs() < if stands { ELBOW_ROOM + 0.3 } else { 1.5 }
                && gap > 0.0
                && best.is_none_or(|b| gap < f64::from(b.lead.gap))
            {
                best = Some(Ahead {
                    length: 0.6,
                    far: gap + 0.6,
                    edge: left + 0.3,
                    inner: left - 0.3,
                    parked: stands,
                    stands,
                    faces: false,
                    lead: Lead {
                        id,
                        gap: gap as f32,
                        speed: 0.0,
                    },
                });
            }
        };
        for prop in self.traffic.props() {
            small(prop.position, ROAD_WORK, true);
        }
        for w in self.traffic.walkers().iter().filter(|w| w.presence > 0.5) {
            small(w.position, ON_FOOT, false);
        }
        best
    }

    /// Meters from the course to the nearest vehicle which stands on the right,
    /// beside the front or a little ahead.
    pub fn beside(&self, course: &Course, dist: f64) -> Option<f64> {
        let along = dist - 2.0..dist + 14.0;
        let here = course.at(dist).0;
        let near = |v: &&Vehicle| v.speed < 0.5 && v.front().distance(here) < 40.0;
        let vehicles = self.traffic.vehicles().iter().filter(near);
        // In a bend, the middle of a bus's side comes closer than the corners.
        let edges = vehicles.flat_map(|v| {
            v.sections.iter().flat_map(|s| {
                let c = s.rect().corners();
                (0..4).flat_map(move |i| {
                    (0..8).map(move |k| c[i].lerp(c[(i + 1) % 4], f64::from(k) / 8.0))
                })
            })
        });
        edges
            .filter_map(|c| {
                let (at, left) = course.path.project(c, along.clone());
                let apart = c.distance(course.at(at).0.truncate());
                (left < 0.0 && apart < -left + 0.5).then_some(-left)
            })
            .reduce(f64::min)
    }

    /// Meters from the course to the nearest vehicle on the left which is beside
    /// the player in the next seconds, and whether that vehicle is parked.
    pub fn passing(
        &self,
        course: &Course,
        dist: f64,
        length: f64,
        speed: f64,
    ) -> Option<(f64, bool)> {
        const SOON: f64 = 2.0;
        let (here, heading) = course.at(dist);
        let way = DVec2::from_angle(heading);
        let near = |v: &&Vehicle| v.presence > 0.5 && v.front().distance(here) < 50.0;
        let vehicles = self.traffic.vehicles().iter().filter(near);
        let beside = vehicles.filter_map(|v| {
            let gain = (v.speed * v.heading().dot(way) - speed) * SOON;
            let corners = v.sections.iter().flat_map(|s| s.rect().corners());
            let mut reach = (f64::INFINITY, f64::NEG_INFINITY);
            let mut gap = f64::INFINITY;
            for c in corners {
                let span = dist - length - 40.0..dist + 40.0;
                let (at, left) = course.path.project(c, span);
                reach = (reach.0.min(at), reach.1.max(at));
                gap = gap.min(left);
            }
            let from = reach.0 + gain.min(0.0);
            let to = reach.1 + gain.max(0.0);
            let level = (v.front().z - here.z).abs() < STOREY;
            // Whoever overlaps the course is ahead or behind, and not beside.
            let meets = to > dist - length && from < dist + 6.0;
            (level && meets && (0.3..6.0).contains(&gap))
                .then_some((gap, v.activity == Activity::Parked))
        });
        beside.min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// Whether something stands in the stop at `mark`, so that the bus cannot
    /// come to the sign or to the curb.
    pub fn stop_taken(&self, course: &Course, dist: f64, mark: f64) -> bool {
        let taken = in_stop(course, dist, mark);
        let mut vehicles = self.traffic.vehicles().iter();
        vehicles.any(|v| stands_in(v, &taken))
            || self.traffic.props().iter().any(|p| taken(p.position))
    }

    /// Whether another bus in front serves the stop at `mark`.
    pub fn bus_ahead(&self, course: &Course, dist: f64, mark: f64) -> bool {
        let taken = in_stop(course, dist, mark);
        let mut vehicles = self.traffic.vehicles().iter();
        vehicles.any(|v| v.activity == Activity::Boarding && stands_in(v, &taken))
    }

    /// The speed which leaves room for a slower vehicle ahead in the next lane
    /// which signals toward the player's, if there is one.
    pub fn signaling(&self, course: &Course, dist: f64, speed: f64) -> Option<f64> {
        /// Whoever waits for a longer gap does not hold up the bus, in m/s.
        const PASSING: f64 = 4.5;
        const BRAKE: f64 = 1.0;
        let here = course.at(dist).0;
        let room = self.traffic.vehicles().iter().filter_map(|v| {
            let front = v.front();
            let toward = match v.lights.turning {
                Turning::Left => -1.0,
                Turning::Right => 1.0,
                Turning::Straight => return None,
            };
            let near = front.distance(here) < 70.0 + v.length() && v.presence > 0.5;
            if !near || v.activity != Activity::Driving || v.speed >= speed {
                return None;
            }
            let (at, left) = course.path.project(front.truncate(), dist..dist + 100.0);
            let (on, heading) = course.at(at);
            let gap = at - v.length() - dist - 5.0;
            let beside = (1.0..5.0).contains(&(left * toward));
            let along = v.heading().dot(DVec2::from_angle(heading)) > 0.7;
            (beside && along && gap > 0.0 && (on.z - front.z).abs() < STOREY)
                .then(|| (v.speed.powi(2) + 2.0 * BRAKE * gap).sqrt().max(PASSING))
        });
        room.min_by(f64::total_cmp)
    }

    /// The speed which lets a vehicle go first whose way joins the player's
    /// in the next seconds, if there is one.
    pub fn converging(
        &self,
        course: &Course,
        dist: f64,
        speed: f64,
        shift: impl Fn(f64) -> f64,
    ) -> Option<f64> {
        const BODY: f64 = 1.35;
        let here = course.at(dist).0;
        let mut slowest: Option<f64> = None;
        for v in self.traffic.vehicles() {
            let front = v.front();
            if v.speed < 1.0 || v.presence < 0.5 || front.distance(here) > 25.0 {
                continue;
            }
            let span = dist - 30.0..dist + 60.0;
            let (at, _) = course.path.project(front.truncate(), span.clone());
            let (on, heading) = course.at(at);
            let along = v.heading().dot(DVec2::from_angle(heading));
            if at < dist - 8.0 || along < 0.5 || (on.z - front.z).abs() > STOREY {
                continue;
            }
            // How far beside the way the nearest part is after `t` seconds.
            let beside = |t: f64| {
                let bumper = dist + speed * t;
                v.sections
                    .iter()
                    .flat_map(|s| {
                        let r = s.rect();
                        [-1.0, 0.0, 1.0].map(|k| (r.center + r.axis * (r.half.x * k), r.half.y))
                    })
                    .map(|(p, half)| {
                        let (at, left) = course
                            .path
                            .project(p + v.heading() * (v.speed * t), span.clone());
                        if (bumper - 12.0..bumper + 2.0).contains(&at) {
                            (left - shift(at)).abs() - half
                        } else {
                            f64::INFINITY
                        }
                    })
                    .fold(f64::INFINITY, f64::min)
            };
            let soon = [0.5, 1.0, 1.5, 2.0, 2.5, 3.0]
                .into_iter()
                .find(|&t| beside(t) < BODY);
            if let Some(soon) = soon {
                let less = if soon > 1.0 { 1.5 } else { 4.5 };
                let give = (v.speed * along - less).max(0.0);
                slowest = Some(slowest.map_or(give, |s| s.min(give)));
            }
        }
        slowest
    }

    /// Meters until the bus ahead of the rear axle, on the way from where the
    /// bus stands now back to the course, meets a vehicle, and whether that
    /// vehicle stands.
    pub fn nose(&self, course: &Course, dist: f64, bus: &Bus) -> Option<(f64, bool)> {
        const STEP: f64 = 0.25;
        const MARGIN: f64 = 0.15;
        let (spec, state) = (bus.spec(), bus.state());
        let speed = f64::from(state.speed);
        let base = f64::from(spec.axles.iter().find(|a| !a.steered)?.offset);
        let front = f64::from(spec.axles.iter().find(|a| a.steered)?.offset);
        if !(-0.1..MANEUVER).contains(&speed) {
            return None;
        }
        let (nose, rotation) = bus.section_pose(0);
        let ahead = (rotation * DVec3::X).truncate().normalize_or(DVec2::X);
        let body = |rear: DVec2, way: DVec2| Rect {
            center: rear + way * (base / 2.0),
            axis: way,
            half: DVec2::new(base, f64::from(spec.width)) / 2.0,
        };
        let mut rear = nose.truncate() - ahead * base;
        let mut heading = ahead.to_angle();
        let start = body(rear, ahead);
        let reach = 1.0 + 0.4 * speed.max(0.0) + speed * speed / 4.0;
        // Whoever touches already is no reason to stay.
        let mut near: Vec<Goer> = self
            .traffic
            .vehicles()
            .iter()
            .filter(|v| v.presence > 0.5)
            .filter(|v| v.front().distance(nose) < TOUCH + v.length())
            .filter(|v| {
                v.shapes()
                    .any(|s| s.z.0 < nose.z + STOREY && s.z.1 > nose.z)
            })
            .map(|v| Goer::new(&self.traffic, v, &start, reach / speed.max(1.0)))
            .collect();
        if near.is_empty() {
            return None;
        }
        let wheels = f64::from(state.steer_angle).tan() / (base - front);
        let lock = bus.max_steer().tan() / (base - front);
        for i in 1..=(reach / STEP) as u32 {
            let gone = STEP * f64::from(i);
            let at = dist - base + gone;
            // The wheels stay turned until the bus lines up with the course.
            let turn = angle_between(course.at(at).1, heading);
            let bend = course.curvature(at).clamp(-lock, lock);
            let bend = if turn * wheels > 0.0 && wheels.abs() > bend * wheels.signum() {
                wheels
            } else {
                bend
            };
            heading += bend * STEP;
            let way = DVec2::from_angle(heading);
            rear += way * STEP;
            let (here, time) = (body(rear, way), gone / speed.max(1.0));
            let met = near.iter_mut().find_map(|g| {
                g.advance(time);
                let meets = g.parts.iter().any(|(there, now)| {
                    let close = here.overlap(there);
                    *now < 0.0 && close > -MARGIN && close > now + 0.05
                });
                meets.then_some(g.vehicle)
            });
            if let Some(v) = met {
                return Some((gone, v.speed < 0.3));
            }
        }
        None
    }

    /// Meters until the bus would meet a vehicle in the oncoming lanes which a
    /// wide turn needs, if the bus goes on now.
    pub fn sweeps(
        &self,
        course: &Course,
        bus: &Bus,
        turn: &[Swing; 2],
    ) -> Option<(f64, VehicleId)> {
        const STEP: f64 = 0.5;
        const MARGIN: f64 = 0.3;
        /// Meters per second in the turn.
        const PACE: f64 = 2.5;
        /// Seconds by which either comes earlier or later than expected.
        const DOUBT: f64 = 1.0;
        const NEAR: f64 = 90.0;
        let to = f64::from(turn[1].end);
        let spec = bus.spec();
        let front = f64::from(spec.axles.iter().find(|a| a.steered)?.offset);
        let base = f64::from(spec.axles.iter().find(|a| !a.steered)?.offset) - front;
        let (nose, rotation) = bus.section_pose(0);
        let ahead = (rotation * DVec3::X).truncate().normalize_or(DVec2::X);
        let axle = nose.truncate() - ahead * front;
        let (from, _) = course.path.project(axle, to - 80.0..to);
        let pace = f64::from(bus.state().speed).clamp(PACE, 2.0 * PACE);
        let seconds = (to - from).max(STEP) / pace;
        let body = |axle: DVec2, way: DVec2| Rect {
            center: axle + way * ((front - base) / 2.0),
            axis: way,
            half: DVec2::new(front + base, f64::from(spec.width)) / 2.0,
        };
        let start = body(axle, ahead);
        let streets = [(turn[0], turn[0].start), (turn[1], turn[1].end)]
            .map(|(w, at)| (w.oncoming, DVec2::from_angle(course.at(at.into()).1)));
        let faces = |v: &Vehicle| {
            let heading = v.heading();
            (streets.iter()).any(|(oncoming, way)| *oncoming && heading.dot(*way) < -0.5)
        };
        let mut near: Vec<Goer> = self
            .traffic
            .vehicles()
            .iter()
            .filter(|v| v.presence > 0.5 && faces(v))
            .filter(|v| v.front().distance(nose) < NEAR)
            .filter(|v| (v.front().z - nose.z).abs() < STOREY)
            .map(|v| Goer::new(&self.traffic, v, &start, seconds))
            .collect();
        if near.is_empty() {
            return None;
        }
        let mut rear = axle - ahead * base;
        for i in 1..=((to - from) / STEP) as u32 {
            let gone = STEP * f64::from(i);
            let axle = course.at(from + gone).0.truncate();
            let way = (axle - rear).normalize_or(ahead);
            rear = axle - way * base;
            let here = body(axle, way);
            let met = near.iter_mut().find_map(|g| {
                g.advance(gone / pace);
                let doubt = DVec2::new(g.vehicle.speed * DOUBT, 0.0);
                let meets = g.parts.iter().any(|(there, now)| {
                    let half = there.half + doubt;
                    *now < 0.0 && here.overlap(&Rect { half, ..*there }) > -MARGIN
                });
                meets.then_some(g.vehicle.id)
            });
            if let Some(id) = met {
                return Some((gone, id));
            }
        }
        None
    }

    /// A vehicle or person who comes from the side and would be hit in the next
    /// seconds, with the gap to that place and the speed along the leg.
    pub fn crossing(&self, course: &Course, dist: f64, speed: f64) -> Option<Lead> {
        let here = course.at(dist).0;
        // In a slow queue, neighbors creep in.
        let (creep, sideways) = if speed < 3.0 { (0.4, 0.3) } else { (1.0, 0.7) };
        let mut nearest: Option<Lead> = None;
        let closer = |gap: f64, n: Option<Lead>| n.is_none_or(|n| gap < f64::from(n.gap));
        for v in self.traffic.vehicles() {
            let p = v.front();
            if v.speed < creep || v.presence < 0.5 || p.distance(here) > 10.0 + 4.0 * speed {
                continue;
            }
            let span = dist..dist + 5.0 * speed + 20.0;
            let (at, left) = course.path.project(p.truncate(), span.clone());
            let (on, heading) = course.at(at);
            if (on.z - p.z).abs() > STOREY {
                continue;
            }
            let way = DVec2::from_angle(heading);
            let across = way.perp_dot(v.heading()) * v.speed;
            // Whoever is still behind a curb may yet stop, and whoever changes
            // lanes keeps up.
            let slant = f64::max(sideways, 0.4 * v.speed);
            if left.abs() > 6.0 || across * left > 0.0 || across.abs() < slant {
                continue;
            }
            for k in 1..=8 {
                let t = 0.4 * f64::from(k);
                let q = p.truncate() + v.heading() * (v.speed * t);
                let (at, left) = course.path.project(q, span.clone());
                let bumper = dist + speed * t;
                let hit = (bumper - 12.0..bumper + 6.0).contains(&at);
                if left.abs() < 2.4 && hit && at > dist {
                    // The near side of the body comes before the front.
                    let side = v.heading().perp();
                    let half = v.sections[0].rect().half.y;
                    let corner = p.truncate() - side * (half * way.dot(side).signum());
                    let (back, ahead) = (v.length(), v.speed * t);
                    let steps = ((back + ahead) / 0.5) as u32;
                    let gap = (0..=steps)
                        .map(|i| corner + v.heading() * (0.5 * f64::from(i) - back))
                        .map(|c| course.path.project(c, span.clone()))
                        .filter(|&(at, left)| left.abs() < 1.5 && at > dist)
                        .fold(at, |near, (at, _)| near.min(at))
                        - dist;
                    if closer(gap, nearest) {
                        nearest = Some(Lead {
                            id: v.id.0,
                            gap: gap as f32,
                            speed: (way.dot(v.heading()) * v.speed).max(0.0) as f32,
                        });
                    }
                    break;
                }
            }
        }
        // People walk on without a look.
        for w in self.traffic.walkers() {
            let p = w.position;
            if w.speed < 0.4 || w.presence < 0.5 || p.distance(here) > 10.0 + 4.0 * speed {
                continue;
            }
            let span = dist..dist + 5.0 * speed + 20.0;
            let step = DVec2::from_angle(w.heading) * w.speed;
            let at = course.path.project(p.truncate(), span.clone()).0;
            if (course.at(at).0.z - p.z).abs() > STOREY {
                continue;
            }
            let reached = (at - dist) / speed.max(1.0);
            let meets = [0.0, 0.7, 1.4].iter().any(|late| {
                let q = p.truncate() + step * (reached + late).min(4.0);
                let (there, left) = course.path.project(q, span.clone());
                left.abs() < 1.9 && there > dist + 0.5
            });
            if meets && closer(at - dist, nearest) {
                nearest = Some(Lead {
                    id: ON_FOOT,
                    gap: (at - dist) as f32,
                    speed: 0.0,
                });
            }
        }
        nearest
    }

    /// Whether the player can move into the lane at the left for `reach`
    /// meters.
    pub fn lane_free(&self, course: &Course, dist: f64, reach: f64) -> bool {
        !self.traffic.vehicles().iter().any(|v| {
            let p = v.front().truncate();
            if p.distance(course.at(dist).0.truncate()) > 2.0 * reach {
                return false;
            }
            let (at, left) = course.path.project(p, dist - 60.0..dist + 2.0 * reach);
            let along = v.heading().dot(DVec2::from_angle(course.at(at).1));
            let beside = (1.6..6.0).contains(&left);
            // Behind and faster, or ahead and coming closer.
            beside
                && if v.speed < 0.5 {
                    left < 4.8 && (dist - 15.0..dist + reach + 5.0).contains(&at)
                } else if at < dist {
                    along > 0.5
                } else {
                    along < 0.5
                }
        })
    }

    /// The vehicle which will be beside the bus where the way moves over into
    /// its lane.  Whoever goes `after` the bus gives way while still behind.
    pub fn in_lane(
        &self,
        over: &Over,
        course: &Course,
        dist: f64,
        speed: f64,
        length: f64,
        after: impl Fn(VehicleId) -> bool,
    ) -> Option<&Vehicle> {
        let (lane, way) = over.lane;
        let (front, _) = course.at(dist);
        let seconds = (over.from - dist).max(0.0) / speed.max(1.0);
        self.traffic.vehicles().iter().find(|v| {
            let to = v.front() - front;
            let along = way.dot(to.truncate());
            let faster = (v.speed - speed).max(0.0);
            // Where all lanes shift, whoever is beside the bus shifts along.
            let arrives = || {
                let room = way.dot((lane - v.front()).truncate()).max(0.0);
                let then = self.traffic.way(v.id, room).unwrap_or(v.front());
                way.perp_dot((then - lane).truncate()).abs() < 1.8
            };
            v.presence > 0.5
                && to.z.abs() < STOREY
                && way.perp_dot(to.truncate()).abs() > 1.8
                && way.dot(v.heading()) > 0.7
                && if after(v.id) {
                    along > -length && meets(along, v.length(), faster, seconds, 0.0, length)
                } else {
                    meets(along, v.length(), faster, seconds, 3.0, length + 2.0)
                }
                && arrives()
        })
    }

    /// Whether a bus beside the lane of the course can move over into a gap.
    pub fn gap(&self, course: &Course, dist: f64, length: f64, speed: f64) -> bool {
        !self.traffic.vehicles().iter().any(|v| {
            let p = v.front().truncate();
            if p.distance(course.at(dist).0.truncate()) > 80.0 {
                return false;
            }
            let (at, left) = course.path.project(p, dist - 80.0..dist + 80.0);
            let along = v.heading().dot(DVec2::from_angle(course.at(at).1));
            let catches = 3.0 * (v.speed - speed).max(0.0);
            left.abs() < 1.8
                && along > 0.5
                && at > dist - length - 4.0 - catches
                && at - v.length() < dist + 3.0
        })
    }

    /// Whether somebody passes, or is about to pass, the vehicle at the curb.
    pub fn passed(&self, course: &Course, dist: f64, length: f64) -> bool {
        let here = course.at(dist).0.truncate();
        self.traffic.vehicles().iter().any(|v| {
            let p = v.front().truncate();
            if v.speed < 1.0 || p.distance(here) > 70.0 {
                return false;
            }
            let (at, left) = course.path.project(p, dist - 60.0..dist + 20.0);
            let along = v.heading().dot(DVec2::from_angle(course.at(at).1));
            let reach = at + v.speed * 3.0;
            along > 0.7
                && (-1.0..4.0).contains(&left)
                && at - v.length() < dist + 4.0
                && reach > dist - length
        })
    }

    /// Whether other traffic reaches the intersection within `seconds`, so
    /// that the player must wait.  With `oncoming`, only traffic from ahead
    /// counts.
    pub fn conflict(
        &self,
        course: &Course,
        c: &ControlPoint,
        seconds: f64,
        oncoming: bool,
    ) -> bool {
        let (middle, _) = course.at((c.dist + c.exit) / 2.0);
        let from = if oncoming {
            leaves_lane(course, c.dist)
        } else {
            c.dist
        };
        let (_, heading) = course.at(from - 6.0);
        let ahead = DVec2::from_angle(heading);
        let middle = middle.truncate();
        let size = (c.exit - c.dist) / 2.0 + 4.0;
        self.traffic.vehicles().iter().any(|v| {
            let gap = middle - v.front().truncate();
            let to = gap.dot(v.heading());
            let same = v.heading().dot(ahead);
            let wanted = if oncoming { same < -0.7 } else { same < 0.7 };
            wanted
                && v.speed > 1.0
                && gap.perp_dot(v.heading()).abs() < size + 6.0
                && to > -size - v.length()
                && to - size < v.speed * seconds
        })
    }

    /// Lets riders at the player's stops board other vehicles, and brings
    /// riders who transfer.  The player stands at `here`.
    pub fn meet(
        &mut self,
        day: &Day,
        riders: &mut people::World,
        here: Option<StopIx>,
        time: f64,
        events: &mut Vec<Event>,
    ) {
        let net = &day.schedule.net;
        for v in self.traffic.vehicles() {
            let Some(s) = v.service.as_ref().filter(|s| s.on_trip && v.doors > 0.9) else {
                continue;
            };
            if !self.met.insert((s.vehicle, s.trip, s.next_stop)) {
                continue;
            }
            let trip = &net.trips[day.vehicle(s.vehicle).trips[s.trip].ix()];
            let pattern = &net.patterns[trip.pattern.ix()];
            let Some(stop) = pattern.stops.get(s.next_stop).map(|s| s.stop) else {
                continue;
            };
            let out = v.heading().perp() * -(v.sections[0].width / 2.0 + 0.6);
            let door = v.front() + (out - v.heading() * 1.5).extend(0.0);
            let route = &net.routes[pattern.route.ix()].short_name;
            riders.serve_other(stop, route, door);
            let came = riders.transfer_in(stop, door, (v.look % 3) as usize);
            if let Some(here) = here.filter(|&h| day.schedule.same_place(h, stop)) {
                if came > 0 {
                    self.changed = Some((here, time));
                }
                let route = route.clone();
                events.push(Event::ConnectionMade { route });
            }
        }
    }

    /// Whether a vehicle of another route than `route` comes in to the
    /// player's stop or station, or its customers still walk over.
    pub fn connects(&self, day: &Day, stop: StopIx, route: &str, front: DVec2, time: f64) -> bool {
        const SIGHT: f64 = 150.0;
        /// Seconds from one vehicle to the other.
        const WALK: f64 = 30.0;
        if (self.changed).is_some_and(|(s, at)| s == stop && time - at < WALK) {
            return true;
        }
        let net = &day.schedule.net;
        self.traffic.vehicles().iter().any(|v| {
            let gap = v.front().truncate().distance(front);
            // Whoever waits in line for the stop comes no closer.
            if gap > SIGHT || v.speed < 0.5 && gap < 40.0 {
                return false;
            }
            let Some(s) = v.service.as_ref().filter(|s| s.on_trip) else {
                return false;
            };
            if self.met.contains(&(s.vehicle, s.trip, s.next_stop)) {
                return false;
            }
            let trip = &net.trips[day.vehicle(s.vehicle).trips[s.trip].ix()];
            let pattern = &net.patterns[trip.pattern.ix()];
            pattern.stops.get(s.next_stop).is_some_and(|to| {
                let [x, y, _] = net.stops[to.stop.ix()].pos.map(f64::from);
                to.drop_off
                    && day.schedule.same_place(to.stop, stop)
                    && net.routes[pattern.route.ix()].short_name != route
                    && v.front().truncate().distance(DVec2::new(x, y)) < SIGHT
            })
        })
    }

    /// The horn asks the vehicles at the player's stop or station to wait for
    /// riders who change to them.  `at` is the position in the trip's stops.
    pub fn call(
        &mut self,
        day: &Day,
        riders: &mut people::World,
        (at, stop): (usize, StopIx),
        front: DVec2,
        time: f64,
        events: &mut Vec<Event>,
    ) {
        const HEARD: f64 = 120.0;
        /// Seconds which the other operator gives the customers.
        const HOLD: f64 = 60.0;
        let net = &day.schedule.net;
        let mut waits = Vec::new();
        for v in self.traffic.vehicles() {
            let Some(s) = v.service.as_ref().filter(|s| s.on_trip && v.doors > 0.9) else {
                continue;
            };
            if v.front().truncate().distance(front) > HEARD {
                continue;
            }
            let trip = &net.trips[day.vehicle(s.vehicle).trips[s.trip].ix()];
            let pattern = &net.patterns[trip.pattern.ix()];
            let route = &net.routes[pattern.route.ix()].short_name;
            let there = (pattern.stops.get(s.next_stop))
                .is_some_and(|to| day.schedule.same_place(to.stop, stop));
            if there && riders.hold_connection(PLAYER, at, route, time + HOLD) > 0 {
                waits.push(v.id);
                let route = route.clone();
                events.push(Event::ConnectionHeld { route });
            }
        }
        for id in waits {
            self.traffic.hold_connection(id, time + HOLD);
        }
    }

    pub fn crossing_active(&self, at: DVec3) -> bool {
        self.traffic
            .crossings()
            .iter()
            .filter(|c| c.position.distance(at) < 30.0)
            .any(|c| c.active || c.gates > 0.05)
    }

    /// Pushes the player's bus out of other vehicles.  A bus which `yields` to
    /// everybody else answers for each contact, except from behind.
    pub fn collide(
        &mut self,
        bus: &mut Bus,
        collider: &mut Collider,
        still: &Obstacles,
        time: f64,
        yields: bool,
    ) -> Option<Hit> {
        let velocity = bus.state().velocity.truncate();
        for s in &mut self.shapes {
            s.rect.center += s.velocity * DT;
        }
        self.blows.clear();
        let (shapes, bodies) = (&mut self.shapes, &mut self.bodies);
        let hit = impact::resolve(bus, collider, still, shapes, bodies, &mut self.blows);
        for b in &self.blows {
            self.traffic.strike(b.vehicle, b.lost, b.closing);
        }
        let (contact, other) = hit?;
        let mut out = Hit {
            speed: contact.closing_speed,
            point: contact.point,
            vehicle: None,
            preventable: velocity.length() > 0.5,
            again: false,
        };
        if let Some(contacted) = other {
            out.vehicle = Some(contacted.vehicle);
            out.preventable = if yields {
                let behind = contacted.toward.dot(velocity) < -0.7 * velocity.length();
                velocity.length() > 0.5 && !behind
            } else {
                self.preventable(&contacted, contact.point, velocity, time)
            };
            let last = self.touched.insert(contacted.vehicle, time);
            out.again = last.is_some_and(|t| time - t < 30.0);
        }
        Some(out)
    }
}

/// A vehicle which goes on along the way its driver has planned.
struct Goer<'a> {
    vehicle: &'a Vehicle,
    /// Each section, and how far it overlapped the bus at first.
    parts: Vec<(Rect, f64)>,
    /// Places of the front, evenly spaced over `seconds`.
    way: [DVec2; 9],
    seconds: f64,
}

impl<'a> Goer<'a> {
    fn new(traffic: &Traffic, v: &'a Vehicle, bus: &Rect, seconds: f64) -> Self {
        let front = v.front().truncate();
        let start = traffic.way(v.id, 0.0);
        Self {
            vehicle: v,
            parts: v
                .sections
                .iter()
                .map(|s| (s.rect(), bus.overlap(&s.rect())))
                .collect(),
            way: std::array::from_fn(|i| {
                let time = seconds * i as f64 / 8.0;
                let then = traffic.way(v.id, v.speed * time).zip(start);
                front + then.map_or(v.velocity() * time, |(p, start)| (p - start).truncate())
            }),
            seconds,
        }
    }

    /// Moves on to `time` seconds from the start.
    fn advance(&mut self, time: f64) {
        let at = (time / self.seconds * 8.0).clamp(0.0, 8.0);
        let i = (at as usize).min(7);
        let mut front = self.way[i].lerp(self.way[i + 1], at - i as f64);
        for (part, _) in &mut self.parts {
            // The rear axle follows the front, as in the traffic.
            let axle = part.half.x * 2.0 * 0.78;
            let old = part.center + part.axis * (part.half.x - axle);
            part.axis = (front - old).normalize_or(part.axis);
            part.center = front - part.axis * part.half.x;
            front -= part.axis * (part.half.x * 2.0);
        }
    }
}

/// Something in the player's way.
#[derive(Clone, Copy, Debug)]
pub struct Ahead {
    pub lead: Lead,
    pub length: f64,
    /// Meters along the leg to the far end.
    pub far: f64,
    /// How far the vehicle, with any trailer, reaches to the left of the leg's
    /// line, in meters.
    pub edge: f64,
    /// The same to the right, less than 0.
    pub inner: f64,
    /// Without a driver.
    pub parked: bool,
    /// Stopped for a while, e.g., at a bus stop or with a breakdown.
    pub stands: bool,
    /// Pointed toward the player, e.g., at the stop line of the street which
    /// the player turns into.
    pub faces: bool,
}

/// A contact of the player's vehicle.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub speed: f64,
    pub point: DVec2,
    /// Who was hit, unless something fixed.
    pub vehicle: Option<VehicleId>,
    /// A careful operator would have avoided the contact.
    pub preventable: bool,
    /// The same two vehicles touched a moment ago.
    pub again: bool,
}

fn block(aspect: RailAspect) -> Block {
    match aspect {
        RailAspect::Stop => Block::Stop,
        RailAspect::Approach => Block::Approach,
        RailAspect::Clear => Block::Clear,
    }
}

pub fn sky(day: &weather::Day, time: f64) -> Weather {
    let s = day.sky(time);
    let road = day.road(time);
    let hour = (time / 3600.0).rem_euclid(24.0);
    Weather {
        rain: s.rain.into(),
        snow: s.snow.into(),
        snow_cover: if road == rtd_physics::RoadCondition::Snow {
            1.0
        } else {
            0.0
        },
        ice: if road == rtd_physics::RoadCondition::Ice {
            1.0
        } else {
            0.0
        },
        visibility: s.visibility.into(),
        daylight: ((hour - 6.5).min(17.8 - hour) * 1.5).clamp(0.0, 1.0),
        temperature: day.temperature(time).into(),
    }
}

/// Where the body of a section points, for drawing.
pub fn rotation(pose: &rtd_traffic::Pose) -> DQuat {
    DQuat::from_rotation_z(pose.heading) * DQuat::from_rotation_y(-pose.pitch)
}

/// What a driver calls a kind of vehicle.
pub fn name(kind: Kind) -> &'static str {
    match kind {
        Kind::Sedan | Kind::Hatchback | Kind::Suv | Kind::Minivan => "a car",
        Kind::Pickup => "a pickup truck",
        Kind::CargoVan => "a van",
        Kind::DeliveryTruck | Kind::GarbageTruck | Kind::DumpTruck | Kind::Semi => "a truck",
        Kind::SchoolBus => "a school bus",
        Kind::Motorcycle => "a motorcycle",
        Kind::Scooter => "a scooter",
        Kind::Bicycle => "a bicycle",
        Kind::PoliceCar => "a police car",
        Kind::FireEngine => "a fire engine",
        Kind::Ambulance => "an ambulance",
        Kind::Snowplow => "a snowplow",
        Kind::Train => "a train",
        _ => "a bus",
    }
}

#[cfg(test)]
mod tests {
    use rtd_world::RoadPath;

    use super::*;

    fn course(way: impl Fn(f64) -> DVec2) -> Course {
        let points: Vec<DVec3> = (0..=300).map(|i| way(f64::from(i)).extend(0.0)).collect();
        let mut dist = vec![0.0];
        for p in points.windows(2) {
            dist.push(dist[dist.len() - 1] + p[0].distance(p[1]));
        }
        let path = RoadPath {
            points,
            dist,
            legs: Vec::new(),
            controls: Vec::new(),
        };
        Course::new(None, path, &[])
    }

    #[test]
    fn waits_only_for_whoever_is_beside_the_bus_at_the_change() {
        let meets = |along, faster| meets(along, 5.0, faster, 4.0, 3.0, 15.0);
        assert!(meets(0.0, 0.0), "stays beside the bus");
        assert!(!meets(0.0, 6.0), "is past by then");
        assert!(meets(-40.0, 6.0), "comes up by then");
        assert!(!meets(-80.0, 6.0), "comes later");
    }

    #[test]
    fn finds_where_a_left_turn_leaves_the_lane() {
        let turn = course(|s| {
            let a = ((s - 100.0) / 25.0).max(0.0);
            DVec2::new(s.min(100.0) + 25.0 * a.sin(), 25.0 * (1.0 - a.cos()))
        });
        assert!((97.0..103.0).contains(&leaves_lane(&turn, 115.0)));
        assert_eq!(leaves_lane(&turn, 80.0), 80.0);
    }

    #[test]
    fn tells_a_change_of_lanes_from_a_bend() {
        let change = course(|s| DVec2::new(s, 3.6 * ((s - 100.0) / 30.0).clamp(0.0, 1.0)));
        assert!(Over::find(&change, 20.0, 40.0).is_none());
        let over = Over::find(&change, 60.0, 80.0).unwrap();
        assert!((over.left - 3.6).abs() < 0.3, "{over:?}");
        assert!((95.0..110.0).contains(&over.from), "{over:?}");
        assert!((120.0..135.0).contains(&over.to), "{over:?}");
        assert!(Over::find(&change, 140.0, 80.0).is_none());

        let bend = course(|s| {
            let a = s / 200.0;
            200.0 * DVec2::new(a.sin(), 1.0 - a.cos())
        });
        for dist in [0.0, 60.0, 120.0] {
            assert!(Over::find(&bend, dist, 80.0).is_none());
        }
    }
}
