//! The automatic operator: does everything that a careful operator does, for
//! tests, demonstrations, and tired players.

use rtd_core::geo;
use rtd_core::vehicle::{Blinker, Gear, MobilityAid, VehicleClass};
use rtd_core::world::Control;
use rtd_ops::dispatch::{Canned, Instruction, Message, Reply, Topic};
use rtd_ops::incidents::Trouble;
use rtd_ops::input::{Action, Glance, Lead, PlatformSide, RailAspect, RoadSurface, Sign};
use rtd_ops::output::Phase;
use rtd_passengers::{
    Assistance, EventKind, Fullness, Injury, OperatorAction, PassUpVerdict, Rider, RiderId, Tone,
};
use rtd_physics::RoadCondition;
use rtd_traffic::{Aspect, VehicleId};
use rtd_world::Turn;

use super::course::{Course, RailCrossing, full_stop};
use super::leg::{LegKind, Line};
use super::pilot::{Bay, Goal, Pilot, overhang};
use super::shoulder::Bypass;
use super::street::{Ahead, ON_FOOT, Over, ROAD_WORK, Street, leaves_lane};
use super::{Ends, PLAYER, Player, Sim, TICK_DT, duty, shoulder};

/// Stop lines lie about this far before the first node of an intersection.
const STOP_LINE: f64 = 9.0;
/// Some ways into a left turn leave the lane this far before the intersection.
const EARLIEST: f64 = 25.0;
/// 15 to 50 feet from the nearest rail.
const CROSSING_LINE: f64 = 8.0;
/// Meters before the tracks where a bus which passed that line still stops.
const NEAREST: f64 = 3.0;
/// Meters past such a point at which a bus still counts as waiting there.
const SLACK: f64 = 1.0;
/// Leave the first stop with the doors open this long before departure.
const BOARDING: f64 = 150.0;
/// Four-way flashers go on this far before the rails.
const FLASHERS: f64 = 68.0;
/// Under 25 mph near a crossing.
const CROSSING_SPEED: f64 = 10.5;
/// Seconds ahead of the schedule which call for a slower pace.
const EARLY: f64 = 30.0;
/// Average speed between stops in m/s.
const CRUISE: f64 = 8.0;
/// Meters before a turn where the signal starts, a little over 200 ft.
const SIGNAL: f64 = 68.0;
/// Meters before the exit of a roundabout where the signal starts.
const LEAVING: f64 = 20.0;
/// Speed in m/s which needs no slowing at a yellow signal, 30 mph.
const EASY: f64 = 13.4;
/// Seconds without progress before the script gives up on an empty move.
const WEDGED: f64 = 240.0;
/// Seconds at a standing vehicle beside a front corner before going on.
const CORNERED: f64 = 30.0;
const CRAWL: f64 = 1.0;
/// Seconds at a red signal before a call to the control center.
const CALL: f64 = 40.0;
/// Riders pay and look for a place at most this long.
const SETTLE: f64 = 40.0;
/// Fast enough to clear an intersection before traffic arrives.
const GAP: f64 = 5.5;
/// Seconds without anyone at the doors before the operator leaves the seat.
const CALM: f64 = 5.0;
/// Drivers let a bus go after this long.
const YIELD: f64 = 60.0;
/// Seconds to wait before a right turn for room to swing to the left.
const CROWDED: f64 = 30.0;
/// Seconds to wait for vehicles in the oncoming lanes which a turn needs, about
/// one round of a signal.
const OPPOSED: f64 = 100.0;
/// Gap in seconds which the bus takes after such a wait.
const TIGHT: f64 = 3.5;
/// Seconds until the bus goes and trusts others to brake.
const STARVED: f64 = 240.0;
/// Seconds of yellow left to somebody who has just seen the light change.
const YELLOW: f64 = 2.4;
/// Seconds behind a standing vehicle before going around.
const QUEUE: f64 = 12.0;
/// Buses also serve a stop from behind another bus, this far short of the sign.
const SECOND: f64 = 28.0;
/// Farther short of the sign than this, customers may still wait there.
const AT_SIGN: f64 = 6.0;
/// Meters between the bus and a vehicle which the bus passes.
const BESIDE: f64 = 0.55;
/// Radius in meters of the front corner's path when the bus swings around.
const TURNING: f64 = 12.0;
/// Seconds after which a bus tries a way around with little room.
const STUCK: f64 = 240.0;
/// How far to the left of the lane a pass may lead, in meters.
const SWING: f64 = 4.2;
/// The same where the bus stays in the lane.
const CLOSE_BY: f64 = 0.3;
/// Speed in m/s with chains, below RTD's 25 mph.
const CHAINED: f64 = 10.5;
/// Braking in m/s² beyond which the bus goes on rather than stop.
const FIRM: f64 = 2.5;
/// Speed in m/s over the lane beside an express lane, below RTD's 15 mph.
const EXPRESS: f64 = 6.0;
/// Speed in m/s past a standing vehicle.
const PASSING: f64 = 5.5;
/// No visit to a stop takes longer, apart from a hold.
const PATIENCE: f64 = 150.0;
/// The same while the ramp or the lift is in use.
const AIDS: f64 = 600.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Task {
    #[default]
    Drive,
    /// At a stop with the doors open.
    Serve {
        stop: usize,
        since: f64,
        /// When nobody was moving anymore.
        quiet: Option<f64>,
    },
    /// The doors close, and the interlock releases.
    Leave { stop: usize, since: f64 },
}

/// How well the vehicle was driven.
#[derive(Clone, Debug, Default)]
pub struct Record {
    pub meters: f64,
    pub hardest_brake: f64,
    pub hardest_start: f64,
    pub hardest_turn: f64,
    pub worst_jerk: f64,
    jerk_squares: f64,
    samples: u64,
    /// Meters off the planned line.
    pub farthest_aside: f64,
    pub farthest_at: f64,
    pub longest_stall: f64,
    stalled: f64,
    /// Meters between the front and the stop's mark.
    pub stop_errors: Vec<f64>,
    /// Meters to the curb from the front door, and from the drive wheels.
    pub curb_gaps: Vec<f64>,
    pub rear_gaps: Vec<f64>,
    pub served: u32,
}

impl Record {
    pub fn jerk(&self) -> f64 {
        (self.jerk_squares / self.samples.max(1) as f64).sqrt()
    }
}

/// A disabled bus at the roadside.
#[derive(Clone, Copy, Debug)]
struct Disabled {
    since: f64,
    /// When the operator sent message 8.
    called: Option<f64>,
}

pub struct Autopilot {
    pilot: Pilot,
    goal: Goal,
    task: Task,
    /// The last stop served on the current leg.
    served: Option<usize>,
    /// The stop at which the bus stops a second time, at the sign.
    again: Option<usize>,
    /// The stop at which the bus lets time pass.  Braking uses up some of the
    /// time in hand, so the choice stands once made.
    waits_at: Option<usize>,
    bays: Vec<(usize, Bay)>,
    /// Where a way out of a stop along the curb ends.
    along: Option<f64>,
    /// Position along the leg of the last control obeyed.
    obeyed: f64,
    halted: f64,
    /// Meters along an empty leg, and the seconds since without progress or
    /// anyone ahead.
    wedged: (f64, f64),
    /// Seconds spent waiting for a standing vehicle at a front corner.
    cornered: f64,
    /// The next change of lanes, and seconds spent waiting for a gap there.
    over: Option<Over>,
    beside: f64,
    /// Who passes before the bus changes lanes, and where the bus waits.
    yields: Option<(VehicleId, f64)>,
    /// Seconds spent waiting for a gap in traffic.
    yielded: f64,
    /// Seconds behind a vehicle which stands.
    queued: f64,
    around: Option<Bay>,
    /// Meters along the leg and to the left of the path at the last decision.
    place: (f64, f64),
    /// The vehicle ahead, for the log.
    leader: u32,
    /// Told the control center about the accident.
    reported: bool,
    /// Someone aboard needs an ambulance.
    hurt: bool,
    /// Seconds since the bus last moved.
    stands: f64,
    /// The gap to the vehicle ahead when the bus stopped behind it.
    rest: Option<f64>,
    /// Fraction of the usual speed, less when ahead of schedule.
    pace: f64,
    /// Near a crossing where buses must stop.
    flashers: bool,
    /// When the next off-road duty is due.
    next_duty: f64,
    leg: Option<LegKind>,
    needs_ramp: bool,
    /// The stop where a customer with a mobility aid cannot board, and when the
    /// control center must have answered.
    refused: Option<(usize, f64)>,
    /// Where the bus stops between stops.
    roadside: Option<Bay>,
    /// An emergency aboard: the bus stands until dispatch clears it.
    standby: bool,
    /// Where a disabled bus waits for the mechanic.
    disabled: Option<Disabled>,
    /// The curb at the end of a drive without riders.
    arrival: Option<(LegKind, Bay)>,
    /// The way over a shoulder, past slow traffic.
    bypass: Option<Bypass>,
    /// Seconds of slow traffic beside a shoulder, or of fast traffic on one.
    crawled: f64,
    /// Seconds of waiting for room to swing.
    crowded: f64,
    /// Seconds of waiting for oncoming traffic before a wide turn.
    opposed: f64,
    /// The stop line of a yellow signal for which the bus brakes.
    halting: Option<f64>,
    late_reported: Option<usize>,
    glanced: f64,
    /// When the doors of the train closed.
    shut: Option<f64>,
    /// Seconds at a red rail signal.
    red: f64,
    /// A yellow signal passed, and the highest speed since.
    caution: Option<(u32, f64)>,
    pub record: Record,
}

impl Default for Autopilot {
    fn default() -> Self {
        Self {
            pilot: Pilot::default(),
            goal: Goal::default(),
            task: Task::default(),
            served: None,
            again: None,
            waits_at: None,
            bays: Vec::new(),
            along: None,
            obeyed: f64::NEG_INFINITY,
            halted: 0.0,
            wedged: (0.0, 0.0),
            cornered: 0.0,
            over: None,
            beside: 0.0,
            yields: None,
            yielded: 0.0,
            queued: 0.0,
            around: None,
            place: (0.0, 0.0),
            leader: 0,
            reported: false,
            hurt: false,
            stands: 0.0,
            rest: None,
            pace: 1.0,
            flashers: false,
            next_duty: f64::MIN,
            leg: None,
            needs_ramp: false,
            refused: None,
            roadside: None,
            standby: false,
            disabled: None,
            arrival: None,
            bypass: None,
            crawled: 0.0,
            halting: None,
            crowded: 0.0,
            opposed: 0.0,
            late_reported: None,
            glanced: f64::MIN,
            shut: None,
            red: 0.0,
            caution: None,
            record: Record::default(),
        }
    }
}

/// Seconds of free road which a driver wants after a wait, if any.
fn patient(waited: f64, gap: f64) -> Option<f64> {
    match waited {
        w if w < YIELD => Some(gap),
        w if w < STARVED => Some(gap.min(TIGHT)),
        _ => None,
    }
}

/// Whether a bus can no longer stop before the tracks, and must clear them.
/// The brakes take hold after `delay` seconds.
fn committed(c: &RailCrossing, dist: f64, speed: f64, delay: f64) -> bool {
    speed * delay + speed * speed / (2.0 * FIRM) > c.dist - NEAREST + SLACK - dist
}

impl Autopilot {
    /// For a vehicle which somebody else drove so far.
    pub fn taking_over(sim: &Sim) -> Self {
        let served = match sim.leg.kind {
            LegKind::Trip(t) => sim
                .ops
                .trip_plan(t)
                .stops
                .iter()
                .rposition(|s| s.dist < sim.dist - 6.0),
            _ => None,
        };
        Self {
            leg: Some(sim.leg.kind),
            served,
            obeyed: f64::NEG_INFINITY,
            ..Self::default()
        }
    }

    pub fn reset(&mut self) {
        let record = std::mem::take(&mut self.record);
        *self = Self {
            record,
            late_reported: self.late_reported,
            ..Self::default()
        };
    }

    /// Hands and feet, every physics step.
    pub fn drive(&mut self, sim: &mut Sim) {
        match (&sim.player, &sim.leg.line) {
            (Player::Bus(bus), Line::Road(course)) => {
                self.pilot
                    .drive_bus(bus, course, sim.dist, &self.goal, &mut sim.controls);
            }
            (Player::Train(train), Line::Rail(track)) => {
                let brake = 0.75;
                let cruise = track.cruise(train.distance(), train.length(), brake);
                self.pilot
                    .drive_train(train, cruise, &self.goal, &mut sim.controls);
            }
            _ => {}
        }
        let secured = self.reported && sim.speed().abs() < 0.05;
        let ramp = self.needs_ramp && matches!(self.task, Task::Serve { .. });
        let bike = sim.riders.cabin(PLAYER);
        let bike = bike.is_some_and(|c| c.person_at_bike_rack);
        if self.parked(sim) || sim.porter.busy() || secured || ramp || bike {
            sim.controls.parking_brake = true;
        }
        if bike {
            sim.controls.gear = Gear::Neutral;
        }
        if self.disabled.is_some() {
            sim.controls.parking_brake = true;
            sim.idle_fast();
        }
    }

    fn parked(&self, sim: &Sim) -> bool {
        self.goal.hold
            && sim.speed().abs() < 0.05
            && !matches!(
                sim.ops.phase(),
                Phase::InService { .. } | Phase::PullOut | Phase::PullIn
            )
            && matches!(self.task, Task::Drive | Task::Serve { .. })
    }

    /// Decisions, ten times a second.
    pub fn decide(&mut self, sim: &mut Sim) {
        let (dist, aside) = std::mem::replace(&mut self.place, (sim.dist, sim.aside));
        if self.leg != Some(sim.leg.kind) {
            self.leg = Some(sim.leg.kind);
            self.task = Task::Drive;
            self.served = None;
            self.again = None;
            self.waits_at = None;
            self.bays.clear();
            self.along = None;
            self.obeyed = f64::NEG_INFINITY;
            // The next trip may begin beside the vehicle which the bus passes.
            let stays = (sim.aside - aside).abs() < 0.5;
            self.around = self.around.filter(|_| stays).map(|b| Bay {
                dist: b.dist + sim.dist - dist,
                ..b
            });
            self.bypass = None;
        }
        self.watch(sim);
        if sim.porter.busy() && matches!(self.task, Task::Drive) {
            self.goal.hold = true;
            return;
        }
        if sim.time.fract() < TICK_DT {
            let g = &self.goal;
            let (lat, lon) = geo::unproject(sim.player.lead().position.truncate());
            tracing::debug!(
                "{:.0} at {:.0} m, {:+.1} aside, {:.1} m/s; stop {:.0?}, lead {:.1?} {}, {:?}, \
                 pace {:.2?}, limit {:.1?}, around {:.0?}, light {:?}, near {lat:.5}, {lon:.5}",
                sim.time,
                sim.dist,
                sim.aside,
                sim.speed(),
                g.stop_at,
                g.lead,
                self.leader,
                self.task,
                g.pace,
                g.limit,
                g.around.map(|b| b.dist),
                sim.street
                    .as_ref()
                    .and_then(|s| s.light)
                    .map(|l| (l.aspect, l.line - sim.dist)),
            );
            tracing::debug!(
                "pedals {:.2} {:.2}, {:?}",
                sim.controls.throttle,
                sim.controls.brake,
                self.pilot
            );
        }
        if self.stands > 60.0
            && sim.time % 30.0 < TICK_DT
            && let Some(street) = &sim.street
        {
            if sim.rail() {
                tracing::debug!(why = street.traffic.explain_signal(), "held");
            }
            let at = sim.player.lead().position;
            for v in street.traffic.vehicles() {
                let parked = v.activity == rtd_traffic::Activity::Parked;
                if (!parked || v.id.0 == self.leader) && v.front().distance(at) < 200.0 {
                    let why = street.traffic.explain(v.id);
                    let to = (v.front() - at).truncate();
                    let (x, y) = (to.dot(v.heading()), to.perp_dot(v.heading()));
                    tracing::debug!(id = v.id.0, x, y, activity = ?v.activity, why, "stalled");
                }
            }
        }
        self.answer(sim);
        let speed = sim.speed().abs();
        self.stands = if speed < 0.3 {
            self.stands + TICK_DT
        } else {
            0.0
        };
        // Curbs count until the last wheels are past them.
        let rear = sim.spec.axles.iter().map(|a| a.offset).fold(8.0, f32::max);
        let behind = (rear / 2.0).ceil() as i32;
        let passing = match (&sim.leg.line, &sim.street) {
            (Line::Road(course), Some(street)) => {
                let bends = |i: i32| course.curvature(sim.dist + 3.0 * f64::from(i)) < -0.02;
                let length = f64::from(sim.spec.length);
                (-4..=5)
                    .any(bends)
                    .then(|| street.passing(course, sim.dist, length, speed))
                    .flatten()
            }
            _ => None,
        };
        // Whoever comes up on the left goes first, unless the wait is long.
        let crowded = self.pilot.crowded && passing.is_some_and(|p| !p.1);
        let held = self.goal.hold || (self.goal.stop_at).is_some_and(|m| m < sim.dist + 8.0);
        if crowded {
            self.crowded += if held { 0.0 } else { TICK_DT };
        } else if speed > 1.0 {
            self.crowded = 0.0;
        }
        let open = [Ends::OPEN; 2];
        let [left, right] = (-behind..=5)
            .map(|i| sim.sides(sim.dist + 2.0 * f64::from(i), 4.0))
            .fold(open, |[l, r], [a, b]| [l.min(a), r.min(b)]);
        self.goal = Goal {
            passing: passing.map(|p| p.0),
            limit: (crowded && self.crowded < CROWDED).then_some(0.0),
            headway: {
                let long = sim.spec.class == VehicleClass::ArticulatedBus;
                let usual = if long { 6.0 } else { 4.0 };
                let fast = f64::from(u8::from(speed > 17.0));
                match sim.road() {
                    RoadCondition::Dry if !sim.standees() => usual + fast,
                    RoadCondition::Dry | RoadCondition::Wet => usual + fast + 1.0,
                    _ => 8.5,
                }
            },
            care: match sim.road() {
                RoadCondition::Dry => 1.0,
                RoadCondition::Wet => 0.8,
                RoadCondition::Snow => 0.4,
                RoadCondition::Ice => 0.25,
            },
            room: (left.nearest(), right.nearest()),
            wall: right.solid,
            beside: match (&sim.leg.line, &sim.street) {
                (Line::Road(course), Some(street)) => street.beside(course, sim.dist),
                _ => None,
            },
            ..Goal::default()
        };
        self.chain_up(sim);
        let status = sim.ops.status();
        let trouble = status.trouble;
        if status.at_accident {
            self.stay(sim);
            return;
        }
        self.reported = false;
        if self.disabled.is_some() || trouble.is_some() {
            let stuck =
                matches!(self.task, Task::Leave { .. }) || sim.air().is_some_and(|p| p < 45.0);
            if trouble.is_some() && self.disabled.is_none() && stuck && speed < 0.05 {
                self.disabled = Some(Disabled {
                    since: sim.time,
                    called: None,
                });
            }
            if self.disabled.is_some() {
                self.wait_for_mechanic(sim, trouble);
                return;
            }
        }
        let leaves = matches!(self.task, Task::Leave { .. });
        let calm = matches!(self.task, Task::Serve { quiet: Some(t), .. } if sim.time - t > CALM);
        if status.spill && (leaves || calm) && speed < 0.05 {
            let open = |text: &str| {
                let mut duties = status.duties.iter();
                duties.any(|d| !d.done && d.text.starts_with(text))
            };
            let acts = open("Rope the spill off") || open("Call dispatch about");
            if acts {
                self.prepare(sim);
            }
            if acts || leaves && status.waits_for_supervisor {
                self.goal.hold = true;
                return;
            }
        }
        match sim.ops.phase() {
            Phase::Report | Phase::PreTrip => {
                self.goal.hold = true;
                self.prepare(sim);
                let start = f64::from(sim.ops.piece().starts_at().0);
                let ready = sim.ops.status().duties.iter().all(|d| d.done);
                if ready && sim.time >= start && sim.leg.kind == LegKind::PullOut {
                    self.goal.hold = false;
                    self.drive_empty(sim);
                } else if ready && sim.rail() {
                    // No tracks lead out of the yard yet.
                    sim.skip();
                }
            }
            Phase::TakeOver => {
                self.prepare(sim);
                self.serve_trip(sim, 0, speed);
            }
            Phase::Layover { trip } => {
                self.lay_over(sim);
                match sim.leg.kind {
                    LegKind::Trip(t) if t == trip => self.serve_trip(sim, trip, speed),
                    // The last riders still get off.
                    LegKind::Trip(_) => {
                        self.goal.hold = true;
                        self.offer_ramp(sim);
                    }
                    _ => self.drive_empty(sim),
                }
            }
            Phase::InService { trip } => {
                self.serve_trip(sim, trip, speed);
                let waits = self.goal.hold || self.goal.stop_at.is_some_and(|m| m - sim.dist < 1.0);
                if speed > 0.3 || waits && !matches!(self.task, Task::Leave { .. }) {
                    self.shut = None;
                } else if self.task == Task::Drive && !waits && !self.ring(sim) {
                    self.goal.hold = true;
                }
            }
            Phase::PullOut => self.drive_empty(sim),
            Phase::PullIn => {
                if let LegKind::Trip(_) = sim.leg.kind {
                    // Riders still get off.
                    self.goal.hold = true;
                    self.offer_ramp(sim);
                    let ends = matches!(sim.player, Player::Train(_)) || sim.world.is_none();
                    if ends && !sim.holds_doors {
                        sim.skip();
                    }
                } else {
                    self.duty(sim, |s| {
                        (s.ops.status().sign != Sign::Garage)
                            .then_some(Action::SetSign(Sign::Garage))
                    });
                    close_up(sim);
                    self.drive_empty(sim);
                    if sim.dist > sim.leg.line.length() - 4.0 && speed < 0.1 {
                        sim.skip();
                    }
                }
            }
            Phase::HandOver => {
                self.goal.hold = true;
                sim.skip();
            }
            Phase::PostTrip => {
                self.goal.hold = true;
                sim.engine_on = false;
                self.duty(sim, |s| {
                    let duties = s.ops.status().duties;
                    duty::action(s, &duties.iter().find(|d| !d.done)?.text)
                });
            }
            Phase::Break | Phase::Complete => {
                self.goal.hold = true;
                if sim.ops.phase() == Phase::Break {
                    sim.skip();
                }
            }
        }
        // Closed doors free the wheels only after a press on the brake.
        if !self.goal.hold && speed < 0.3 && sim.player.lead().interlock {
            close_up(sim);
            self.goal.hold = true;
        }
    }

    /// Rings the bell of a train twice, before moving.  True once done.
    fn ring(&mut self, sim: &mut Sim) -> bool {
        if !sim.rail() {
            return true;
        }
        let t = sim.time - *self.shut.get_or_insert(sim.time);
        sim.controls.bell = t < 0.3 || (0.6..0.9).contains(&t);
        t > 1.2
    }

    /// Does one thing which takes a few seconds.
    fn duty(&mut self, sim: &mut Sim, next: impl FnOnce(&Sim) -> Option<Action>) {
        if sim.time < self.next_duty {
            return;
        }
        if let Some(action) = next(sim) {
            sim.act(action);
            self.next_duty = sim.time + 8.0;
        }
    }

    fn prepare(&mut self, sim: &mut Sim) {
        self.duty(sim, |s| {
            let duties = s.ops.status().duties;
            duty::action(s, &duties.iter().find(|d| !d.done)?.text)
        });
    }

    fn lay_over(&mut self, sim: &mut Sim) {
        let empty = sim.riders.aboard(PLAYER).next().is_none();
        self.duty(sim, |s| {
            let duties = s.ops.status().duties;
            let open = duties.iter().find(|d| !d.done)?;
            let ready = open.text != "Walk through the vehicle" || empty && s.speed().abs() < 0.1;
            ready.then(|| duty::action(s, &open.text)).flatten()
        });
    }

    /// Drives a leg without riders to the end.
    fn drive_empty(&mut self, sim: &mut Sim) {
        let Line::Road(course) = &sim.leg.line else {
            self.goal.hold = true;
            return;
        };
        let end = course.length();
        self.goal.stop_at = Some(end - 1.0);
        let kind = sim.leg.kind;
        if kind != LegKind::PullIn && end - sim.dist < 60.0 {
            let known = self.arrival.filter(|a| a.0 == kind);
            // Three feet short of the sign, as on the trip.
            let arrival = known.unwrap_or_else(|| {
                let bay = sim.bay(end - 0.9);
                tracing::debug!("{end:.0} m without riders end at {bay:?}");
                (kind, bay)
            });
            self.arrival = Some(arrival);
            self.goal.bays[0] = Some(arrival.1);
        }
        self.obey(sim);
        // Nobody waits for an empty bus which cannot get out of a corner.
        let free = self.goal.stop_at.is_none_or(|m| m - sim.dist > 5.0);
        let (from, seconds) = &mut self.wedged;
        if !free || !(*from..*from + 2.0).contains(&sim.dist) {
            self.wedged = (sim.dist, 0.0);
        } else if self.goal.lead.is_none() {
            *seconds += TICK_DT;
        }
        if self.wedged.1 > WEDGED {
            self.wedged.1 = 0.0;
            sim.skip();
            return;
        }
        let signal = self.turn_signal(sim, None);
        sim.controls.blinker = signal;
        self.follow_lead(sim, None);
        sim.engine_on = true;
    }

    fn serve_trip(&mut self, sim: &mut Sim, trip: usize, speed: f64) {
        if sim.leg.kind != LegKind::Trip(trip) {
            // The last riders of the trip before still get off.
            self.goal.hold = true;
            return;
        }
        let plan = sim.ops.trip_plan(trip);
        let last = plan.stops.len() - 1;
        match self.task {
            Task::Drive => {
                let next = self.served.map_or(0, |s| s + 1);
                let Some(next) = (next..=last).find(|&i| plan.stops[i].dist > sim.dist - 6.0)
                else {
                    self.goal.hold = true;
                    return;
                };
                let stop = &plan.stops[next];
                // Three feet short of the sign.
                let short = if sim.rail() { -0.2 } else { 0.9 };
                let mark = (stop.dist - short).max(0.0);
                let left = mark - sim.dist;
                let ahead = f64::from(stop.departure.0) - sim.time;
                // Seconds in hand on arrival at the usual speed.
                let spare = ahead - left.max(0.0) / CRUISE;
                let ride = left.max(0.0) / CRUISE + 20.0;
                let early_by = if sim.rail() { 5.0 } else { EARLY };
                let pace = (ride / (ride + (spare - early_by).max(0.0))).max(0.65);
                self.pace += (pace - self.pace).clamp(-0.05 * TICK_DT, 0.05 * TICK_DT);
                self.goal.pace = Some(self.pace);
                // A request too late for a comfortable stop waits for the
                // next stop.
                let feasible = speed * speed / (2.0 * 1.5) < left + 2.0;
                let arrives = ahead - left.max(0.0) / speed.max(CRUISE);
                let early = stop.timepoint && arrives > 5.0 || spare > 2.0 * EARLY;
                let light = sim.street.as_ref().and_then(|s| s.light);
                if light.is_some_and(|l| {
                    (sim.dist..mark).contains(&l.line)
                        && matches!(l.aspect, Aspect::Red | Aspect::Yellow | Aspect::YellowArrow)
                }) {
                    // The signal may use up the time.
                    self.waits_at = None;
                } else if early && feasible && left < 150.0 {
                    self.waits_at = Some(next);
                }
                let needed = self.standby
                    || next == 0
                    || next == last
                    || self.waits_at == Some(next)
                    || sim.ops.status().hold.is_some_and(|h| h.stop == next)
                    || self.wanted(sim, next) && !sim.riders.may_pass(PLAYER, next);
                // The curb of a stop far ahead is not loaded yet.
                if left < 150.0 && !self.bays.iter().any(|b| b.0 == next) {
                    let bay = if sim.rail() {
                        Bay::curb(mark, 0.0)
                    } else {
                        sim.bay(mark)
                    };
                    self.bays.push((next, bay));
                    if self.bays.len() > 2 {
                        self.bays.remove(0);
                    }
                }
                if needed && feasible {
                    self.goal.stop_at = Some(mark);
                    if speed < 0.12 && left < 2.0 {
                        self.arrive(sim, next, left);
                        return;
                    }
                }
                self.set_bays(sim.dist, needed.then_some(next));
                let waits = self.standby || sim.ops.status().trouble.is_some();
                if self.stand_by(sim, left) || !waits && self.let_off(sim, left) {
                    return;
                }
                self.obey(sim);
                let signal = self.turn_signal(sim, needed.then_some(left));
                sim.controls.blinker = signal;
                self.follow_lead(sim, needed.then_some(mark));
                sim.engine_on = true;
                let behind = sim.ahead.is_some_and(|a| {
                    let gap = f64::from(a.lead.gap);
                    // No room for the bus between the other one and the sign.
                    let reach = SECOND.max(gap + a.length + f64::from(sim.spec.length));
                    a.stands && gap < 9.0 && (gap..reach).contains(&left)
                });
                if needed && behind && speed < 0.12 {
                    self.arrive(sim, next, left);
                }
            }
            Task::Serve { stop, since, quiet } => {
                self.goal.hold = true;
                self.set_bays(sim.dist, Some(stop));
                self.serve(sim, trip, stop, since, quiet);
            }
            Task::Leave { stop, since } => {
                let sign = plan.stops[stop].dist;
                self.goal.hold = true;
                self.set_bays(sim.dist, Some(stop));
                if sim.porter.busy() {
                    return;
                }
                close_up(sim);
                sim.controls.parking_brake = false;
                sim.controls.blinker = Blinker::Left;
                let state = sim.player.lead();
                let shut =
                    state.doors.iter().all(|&d| d < 0.01) && state.ramp < 0.01 && state.kneel < 0.1;
                let interlock = state.interlock;
                if shut && !self.ring(sim) {
                    return;
                }
                let bay = self.bays.iter().find(|b| b.0 == stop);
                let passed = sim.time - since < YIELD / 2.0
                    && bay.is_some_and(|b| b.1.right > 0.4)
                    && matches!((&sim.leg.line, &sim.street), (Line::Road(c), Some(s))
                        if s.passed(c, sim.dist, sim.spec.length.into()));
                if shut && sim.time - since > 2.0 && !interlock && !passed {
                    if stop == last {
                        self.goal.hold = true;
                        return;
                    }
                    let short = !sim.rail() && sign - sim.dist > AT_SIGN;
                    let waits = sim.around.next_stop.is_some_and(|s| {
                        s.stop == stop && (s.waiting > 0 || s.visually_impaired_waiting)
                    });
                    if short && waits && self.again != Some(stop) {
                        tracing::debug!(stop, "pulls forward to the sign");
                        self.again = Some(stop);
                    } else {
                        self.served = Some(stop);
                    }
                    self.task = Task::Drive;
                    if !sim.rail() {
                        sim.glance(Glance::RightMirror);
                        sim.glance(Glance::LeftMirror);
                        sim.glance(Glance::RightMirror);
                    }
                } else if !sim.rail() && sim.time > self.glanced + 0.7 {
                    self.glanced = sim.time;
                    sim.glance(Glance::RightMirror);
                    sim.glance(Glance::LeftMirror);
                }
            }
        }
    }

    fn arrive(&mut self, sim: &mut Sim, stop: usize, left: f64) {
        self.goal.hold = true;
        if left > AT_SIGN {
            let scene = sim.around.next_stop;
            tracing::debug!(stop, left, ?scene, "serves short of the sign");
        }
        self.record.stop_errors.push(left);
        self.record.served += 1;
        self.needs_ramp = false;
        self.task = Task::Serve {
            stop,
            since: sim.time,
            quiet: None,
        };
        if let Player::Train(_) = sim.player {
            let side = sim.platform_side(stop);
            if let Player::Train(t) = &mut sim.player {
                t.enable_doors(
                    matches!(side, PlatformSide::Left | PlatformSide::Both),
                    matches!(side, PlatformSide::Right | PlatformSide::Both),
                );
            }
        }
        if !sim.ops.announcements_work() {
            sim.act(Action::AnnounceStop(stop));
        }
    }

    /// Whether anybody wants to get on or off.
    fn wanted(&self, sim: &Sim, stop: usize) -> bool {
        let Some(cabin) = sim.riders.cabin(PLAYER) else {
            return false;
        };
        let Some(s) = cabin.plan.stops.get(stop) else {
            return false;
        };
        cabin.stop_requested
            || cabin.serves_every_stop()
            || sim
                .riders
                .waiting(s.stop)
                .any(|r| r.journey.vehicle == Some(PLAYER))
    }

    fn serve(&mut self, sim: &mut Sim, trip: usize, stop: usize, since: f64, quiet: Option<f64>) {
        let now = sim.time;
        let plan = sim.ops.trip_plan(trip);
        let last = plan.stops.len() - 1;
        let departure = f64::from(plan.stops[stop].departure.0);
        let sign = plan.stops[stop].dist;
        let hold = sim
            .ops
            .status()
            .hold
            .filter(|h| h.stop == stop)
            .map_or(f64::NEG_INFINITY, |h| h.until);
        // Trains leave no station early.
        let timed = plan.stops[stop].timepoint || stop == 0 || sim.rail();
        let release = if stop == last {
            f64::NEG_INFINITY
        } else if timed {
            departure
        } else {
            departure - EARLY
        }
        .max(hold);
        // Doors stay shut in the cold until boarding time.
        let doors = stop != 0 || release - now < BOARDING;
        if doors && !sim.porter.busy() {
            for (open, door) in sim.controls.doors_open.iter_mut().zip(&sim.spec.doors) {
                *open = self.needs_ramp || door.mobility_aid != Some(MobilityAid::Lift);
            }
        }
        // The engine rests at a long layover until the riders board.
        let duties = sim.ops.status().duties;
        let shut_down = duties
            .iter()
            .find(|d| d.text.ends_with("hut the engine down"));
        let on = shut_down.is_none_or(|d| {
            let cools = if d.text.starts_with("Idle") {
                32.0
            } else {
                3.0
            };
            stop != 0 || release - since < 180.0 || release - now < BOARDING || now - since < cools
        });
        if on != sim.engine_on {
            tracing::debug!(on, since = now - since, "engine");
        }
        sim.engine_on = on;
        if !sim.rail()
            && !sim.ops.announcements_work()
            && (3.0..3.0 + TICK_DT).contains(&(now - since))
        {
            sim.act(Action::AnnounceRoute);
        }
        let open = self.offer_ramp(sim);
        if !self.needs_ramp {
            sim.controls.blinker = Blinker::Off;
        }
        if self.record.curb_gaps.len() < self.record.stop_errors.len() && open {
            let (front, rear) = sim.curb_gaps();
            let meters = |gap: Option<f32>| gap.map_or(f64::NAN, f64::from);
            self.record.curb_gaps.push(meters(front));
            self.record.rear_gaps.push(meters(rear));
        }

        let leaving = sim
            .riders
            .aboard(PLAYER)
            .any(|r| usize::from(r.journey.destination) <= stop && !sim.riders.stranded(r));
        let settling = sim.riders.awaited(PLAYER) > 0 && now - since < SETTLE;
        // The bus in front leaves first.  Behind a parked car, whoever cannot
        // see the bus needs time to come.
        let scene = sim.around.next_stop.filter(|s| s.stop == stop);
        let short = !sim.rail() && sign - sim.dist > AT_SIGN;
        let blocked = sim.ahead.is_some_and(|a| a.stands && a.lead.gap < 9.0);
        let shared =
            short && scene.is_some_and(|s| s.bus_ahead || blocked && s.visually_impaired_waiting);
        let busy = sim.riders.at_doors(PLAYER).next().is_some()
            || shared
            || leaving
            || settling
            || sim.riders.awaiting_ticket(PLAYER).is_some()
            || sim.porter.busy();
        // A tap for the operators of connecting buses.
        let changes = |r: &Rider| {
            usize::from(r.journey.destination) == stop
                && (r.journey.transfer.as_ref()).is_some_and(|t| (t.departs - now).abs() < 60.0)
        };
        sim.controls.horn =
            !sim.rail() && now - since < 0.5 && sim.riders.aboard(PLAYER).any(changes);
        let connects = scene.is_some() && sim.around.connection_in_sight == Some(true);
        // Several mobility aids take minutes to board.
        let patience = if self.needs_ramp { AIDS } else { PATIENCE };
        let quiet = if busy && now - since < patience + (release - since).max(0.0) {
            None
        } else {
            quiet.or(Some(now))
        };
        self.task = Task::Serve { stop, since, quiet };
        if busy && now - since > 60.0 && now % 30.0 < TICK_DT {
            let slow: Vec<_> = sim
                .riders
                .at_doors(PLAYER)
                .chain(
                    sim.riders
                        .aboard(PLAYER)
                        .filter(|r| usize::from(r.journey.destination) <= stop),
                )
                .collect();
            tracing::debug!(leaving, settling, ?slow, "waits for riders");
        }
        let least = match sim.spec.class {
            VehicleClass::CommuterRail => 37.0,
            VehicleClass::LightRail => 20.0,
            _ => 4.0,
        };
        let settled =
            quiet.is_some_and(|q| now - q > 1.5) && now - since > least && !sim.holds_doors;
        if settled && stop == last {
            // The next trip, or the pull-in, chooses what follows.
            sim.controls.doors_open.fill(false);
            sim.controls.ramp = false;
            if matches!(sim.ops.phase(), Phase::PullIn) {
                self.goal.hold = true;
            }
        } else if settled
            && now >= release
            && !connects
            && !self.standby
            && !self.refuses(sim, stop)
        {
            self.task = Task::Leave { stop, since: now };
            if let Some(s) = sim
                .riders
                .cabin(PLAYER)
                .and_then(|c| c.plan.stops.get(stop))
            {
                let route = sim.ops.tracker().map(|t| &t.trip.route);
                let ours = |r: &&Rider| {
                    r.journey.vehicle == Some(PLAYER)
                        && Some(&r.journey.route) == route
                        && !r.arriving()
                };
                for rider in sim.riders.waiting(s.stop).filter(ours) {
                    tracing::debug!(?rider, "leaves behind");
                }
            }
        }
    }

    /// Kneels, and puts out the ramp for whoever needs the ramp.  Returns
    /// whether a door is open.
    fn offer_ramp(&self, sim: &mut Sim) -> bool {
        let state = sim.player.lead();
        let open = state.doors.iter().any(|&d| d > 0.95);
        if self.needs_ramp && open && !sim.rail() {
            sim.controls.kneel = true;
            sim.controls.parking_brake = true;
            sim.controls.ramp = state.kneel > 0.95;
            sim.controls.blinker = Blinker::Hazard;
        }
        open
    }

    /// Honors a request to get off between stops.  True while the bus stands
    /// for the customer.
    fn let_off(&mut self, sim: &mut Sim, left: f64) -> bool {
        let Some(rider) = sim.riders.off_here(PLAYER) else {
            if self.roadside.take().is_some() {
                close_up(sim);
            }
            return false;
        };
        match self.pull_over(sim, left) {
            Some(stands) => {
                sim.controls.doors_open[0] |= stands;
                stands
            }
            None => {
                sim.talk(OperatorAction::Refuse { rider });
                false
            }
        }
    }

    /// Stops for an emergency aboard, and opens every door.  True while the
    /// bus stands.
    fn stand_by(&mut self, sim: &mut Sim, left: f64) -> bool {
        if sim.ops.status().trouble.is_some() {
            let stands = self.pull_over(sim, left) == Some(true);
            if stands {
                self.disabled = Some(Disabled {
                    since: sim.time,
                    called: None,
                });
            }
            return stands;
        }
        let stands = self.standby && self.pull_over(sim, left) == Some(true);
        if stands {
            sim.controls.doors_open.fill(true);
            sim.controls.parking_brake = true;
        }
        stands
    }

    /// Heads for a safe place between stops, and returns whether the bus
    /// stands there.  `None` when the next stop, `left` meters ahead, comes
    /// first.
    fn pull_over(&mut self, sim: &mut Sim, left: f64) -> Option<bool> {
        const PAST: f64 = 6.0;
        const RETURN: f64 = 30.0;
        let (dist, speed) = (sim.dist, sim.speed());
        self.roadside.take_if(|b| dist > b.dist + 2.0);
        if self.roadside.is_none() {
            let Line::Road(course) = &sim.leg.line else {
                return None;
            };
            let length = f64::from(sim.spec.length);
            let nearest = dist + speed * speed / (2.0 * 1.2) + 10.0;
            // The far side of an intersection is safest, and no bus stands in
            // one.
            let clear = |mark: f64| {
                course
                    .controls_ahead(dist - 40.0, left + 80.0)
                    .iter()
                    .all(|c| {
                        // The bus needs room to come back from the curb.
                        let turns = course.turn(c) != Turn::Through;
                        let short = if turns { RETURN } else { PAST };
                        mark < c.dist - short || mark - length > c.exit
                    })
            };
            let marks = || {
                (0..)
                    .map(|i| nearest + 4.0 * f64::from(i))
                    .take_while(|m| *m < dist + left - 60.0)
                    .filter(|&m| clear(m))
            };
            let first = marks().next()?;
            // Between parked cars, the bus stops in the lane.
            let free = |m: &f64| {
                sim.street.as_ref().is_none_or(|s| {
                    [-14.0, 0.0, 24.0]
                        .iter()
                        .all(|on| !s.stop_taken(course, dist, m + on))
                })
            };
            let at_curb = marks().take_while(|m| *m < first + 150.0).find(free);
            let bay = at_curb.map_or(Bay::curb(first, 0.0), |m| sim.bay(m));
            self.roadside = Some(bay);
        }
        let bay = self.roadside?;
        self.goal.bays[1] = Some(bay);
        self.goal.stop_at = Some(self.goal.stop_at.map_or(bay.dist, |s| s.min(bay.dist)));
        let stands = speed < 0.12 && (bay.dist - dist).abs() < 2.0;
        if stands {
            self.goal.hold = true;
            sim.controls.blinker = Blinker::Hazard;
        }
        Some(stands)
    }

    /// Reports a customer with a mobility aid who cannot board, and waits for
    /// the control center's answer.
    fn refuses(&mut self, sim: &mut Sim, stop: usize) -> bool {
        const ANSWER: f64 = 120.0;
        if sim.rail() {
            return false;
        }
        if let Some((at, until)) = self.refused
            && at == stop
        {
            return sim.time < until;
        }
        let waits = sim.trip_plan().and_then(|trip| {
            sim.riders
                .waiting(sim.standing_at()?)
                .find(|r| {
                    r.journey.vehicle == Some(PLAYER)
                        && !r.arriving()
                        && r.person.takes_area()
                        && r.journey.route == trip.route
                })
                .map(|r| r.id)
        });
        let Some(rider) = waits else { return false };
        self.refused = Some((stop, sim.time + ANSWER));
        sim.act(Action::Send(Message::Canned(Canned::AdaPassUp)));
        sim.act(Action::GivePassUpForm(rider.0));
        true
    }

    fn set_bays(&mut self, dist: f64, wanted: Option<usize>) {
        let mut out = [None; 2];
        for (slot, (stop, bay)) in out.iter_mut().zip(&self.bays) {
            // Pull out of the last stop's bay, and into a bay only to serve
            // the stop.
            if dist > bay.dist - 3.0 && Some(*stop) == self.served || Some(*stop) == wanted {
                *slot = Some(*bay);
            }
        }
        self.goal.bays = out;
    }

    /// Stops at stop signs and rail crossings.
    fn obey(&mut self, sim: &mut Sim) {
        let (dist, speed) = (sim.dist, sim.speed());
        let Line::Road(course) = &sim.leg.line else {
            let signal = sim.around.rail.and_then(|r| r.signal);
            if let Some(s) = signal.filter(|s| s.aspect == RailAspect::Stop) {
                let mark = (dist + f64::from(s.distance) - 6.0).max(dist);
                self.goal.stop_at = Some(self.goal.stop_at.map_or(mark, |s| s.min(mark)));
            }
            match signal {
                Some(s) if s.aspect == RailAspect::Approach && s.distance < 40.0 => {
                    if self.caution.is_none_or(|c| c.0 != s.id) {
                        self.caution = Some((s.id, 0.8 * speed.max(EASY)));
                    }
                }
                Some(s) if s.aspect == RailAspect::Clear && s.distance < 300.0 => {
                    self.caution = None;
                }
                _ => {}
            }
            if let Some((_, v)) = self.caution {
                self.goal.limit = Some(v);
            }
            return;
        };
        let sign = course
            .controls_ahead(dist - 3.0, 160.0)
            .iter()
            .filter(|c| full_stop(c.control))
            .map(|c| {
                let line = sim
                    .street
                    .as_ref()
                    .and_then(|s| s.sign_line(c, dist))
                    .map_or(c.dist - STOP_LINE, |l| l - 0.8);
                (c.dist, line, 1.6, false)
            });
        let rails = course
            .crossing_ahead(dist, 0.0)
            .filter(|c| !c.exempt && c.dist - dist < 160.0 || self.closed(sim))
            .map(|c| (c.dist, c.dist - CROSSING_LINE, 3.0, true));
        let next = sign
            .chain(rails)
            .filter(|&(at, line, ..)| {
                at > self.obeyed + 0.5 && dist <= line.max(self.obeyed + 1.0) + 4.0
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        self.flashers = course
            .crossing_ahead(dist, 0.0)
            .is_some_and(|c| !c.exempt && c.dist - dist < FLASHERS);
        if self.flashers {
            self.goal.limit = Some(
                self.goal
                    .limit
                    .map_or(CROSSING_SPEED, |l| l.min(CROSSING_SPEED)),
            );
        }
        self.obey_light(sim);
        let filled = self.filled(sim, course);
        if let Some(mark) = filled {
            self.goal.stop_at = Some(self.goal.stop_at.map_or(mark, |s| s.min(mark)));
        }
        if let Some(street) = &sim.street
            && street.siren(sim.time, YIELD)
            && !street
                .light
                .is_some_and(|l| (l.line - 2.0..l.exit).contains(&dist))
        {
            self.goal.limit = Some(0.0);
        }
        if let Some((curb, false)) = sim.street.as_ref().and_then(|s| s.traffic.joining())
            && self.stands < YIELD
            && speed * speed < 2.0 * FIRM * curb.max(0.1)
        {
            let mark = (dist + curb - 1.0).max(dist);
            self.goal.stop_at = Some(self.goal.stop_at.map_or(mark, |s| s.min(mark)));
        }
        let Some((at, line, pause, rails)) = next else {
            return;
        };
        let mark = line.max(self.obeyed + 1.0);
        self.goal.stop_at = Some(self.goal.stop_at.map_or(mark, |s| s.min(mark)));
        if speed.abs() < 0.12 && mark - dist < 1.5 {
            if rails && self.halted == 0.0 {
                sim.glance(Glance::Left);
                sim.glance(Glance::Right);
            }
            self.halted += TICK_DT;
            let wait = if rails {
                // The lights may start to flash while the queue moves up.
                self.closed(sim) || filled.is_some()
            } else {
                self.crossed(sim, at)
            };
            if self.halted > pause && !wait {
                self.obeyed = at;
                self.halted = 0.0;
            }
        }
    }

    /// Where to wait while the queue or a red signal beyond the first of the next
    /// tracks leaves no room for the whole bus.
    fn filled(&self, sim: &Sim, course: &Course) -> Option<f64> {
        let (dist, speed) = (sim.dist, sim.speed());
        let c = course.crossing_ahead(dist, 0.0)?;
        let length = f64::from(sim.spec.length);
        let mut line = c.dist - CROSSING_LINE;
        let light = sim.street.as_ref().and_then(|s| s.light);
        if let Some(l) = light
            && (l.line..l.exit + length).contains(&line)
        {
            // Short of the tracks, the bus would block the intersection.
            line = l.line - 1.0;
        }
        if committed(c, dist, speed, self.pilot.delay()) {
            return None;
        }
        if line < c.dist - NEAREST && speed * speed / (2.0 * 1.8) > line + SLACK - dist {
            let reach = dist + speed * self.pilot.delay() + speed * speed / (2.0 * FIRM);
            line = reach.clamp(c.dist - NEAREST, c.dist - NEAREST + SLACK);
        }
        let red = light.is_some_and(|l| {
            matches!(l.aspect, Aspect::Red | Aspect::Yellow | Aspect::YellowArrow)
                && (c.dist - 2.0..c.end + length + 1.0).contains(&(l.line - 1.0))
        });
        let ahead = sim.ahead.filter(|a| !a.parked && a.lead.id < ON_FOOT);
        let queued = ahead.is_some_and(|a| {
            let (gap, v) = (f64::from(a.lead.gap), f64::from(a.lead.speed));
            let rests = dist + gap + v * v / 2.0;
            v < 3.0 && dist + gap > line && rests < c.end + length + 3.0
        });
        (red || queued).then_some(line.max(dist))
    }

    /// Whether lights flash at the next crossing.
    fn closed(&self, sim: &Sim) -> bool {
        let c = sim.around.crossing;
        c.is_some_and(|c| c.warning_active && (0.0..160.0).contains(&c.distance))
    }

    /// Whether cross traffic comes at the stop sign `at` meters along the leg.
    fn crossed(&self, sim: &Sim, at: f64) -> bool {
        let (Line::Road(course), Some(street)) = (&sim.leg.line, &sim.street) else {
            return false;
        };
        let point = course.path.controls.iter().find(|c| c.dist == at);
        point.is_some_and(|c| {
            let gap = if c.control == Control::AllWayStop {
                1.0
            } else {
                GAP
            };
            patient(self.halted, gap).is_some_and(|g| street.conflict(course, c, g, false))
        })
    }

    fn obey_light(&mut self, sim: &Sim) {
        let (Line::Road(course), Some(street)) = (&sim.leg.line, &sim.street) else {
            return;
        };
        let Some(light) = street.light else {
            self.give_way(sim.dist, sim.speed(), course, street);
            return;
        };
        let (dist, speed) = (sim.dist, sim.speed());
        let after = street.next_light.filter(|n| {
            matches!(n.aspect, Aspect::Red | Aspect::Yellow | Aspect::YellowArrow)
                && speed * speed / (2.0 * 1.8) < n.line - dist
        });
        if let Some(n) = after {
            let mark = n.line - 1.0;
            self.goal.stop_at = Some(self.goal.stop_at.map_or(mark, |s| s.min(mark)));
        }
        let left = light.line - dist;
        // Some stops lie just past the line.
        if light.aspect == Aspect::Red && (-4.0..=-1.0).contains(&left) && speed < 0.5 {
            self.goal.hold = true;
            return;
        }
        if left < -1.0 {
            self.yielded = 0.0;
            return;
        }
        let point = course
            .path
            .controls
            .iter()
            .find(|c| c.junction == Some(light.junction) && c.exit == light.exit);
        let turning = matches!(light.turn, Turn::Left | Turn::UTurn);
        let must_yield = turning && light.aspect != Aspect::GreenArrow;
        let comes = |oncoming| {
            let gap = patient(self.yielded, GAP);
            point.is_some_and(|c| gap.is_some_and(|g| street.conflict(course, c, g, oncoming)))
        };
        // At the line, the rear of the bus would stand on these tracks.
        let length = f64::from(sim.spec.length);
        let tracks = course.crossing_ahead(dist, 0.0).filter(|c| {
            c.dist < light.line
                && light.line - 1.0 - length < c.end + 1.0
                && !committed(c, dist, speed, self.pilot.delay())
        });
        // The far side must have room for the whole bus once whoever is ahead
        // stops.  People soon walk on, but nobody waits for them on tracks.
        let blocks = if tracks.is_some() { ROAD_WORK } else { ON_FOOT };
        let full = sim.ahead.is_some_and(|a| {
            let (gap, v) = (f64::from(a.lead.gap), f64::from(a.lead.speed));
            v < 3.0
                && a.lead.id < blocks
                && !a.faces
                && gap + v * v / 2.0 < light.exit - dist + length + 3.0
                && gap > left
        }) && speed * speed / (2.0 * 1.8) < left;
        let stop = match light.aspect {
            // A bus too close to stop on yellow clears the intersection.
            Aspect::Red => speed * speed / (2.0 * 3.5) < left + 1.0,
            Aspect::Yellow | Aspect::YellowArrow => {
                let need = |room: f64| speed * speed / (2.0 * room.max(0.1));
                let late = left > speed * YELLOW;
                let halts = match late {
                    // Nobody changes their mind while braking.
                    _ if self.halting.is_some_and(|l| (l - light.line).abs() < 5.0) => {
                        need(left) < 3.5
                    }
                    true => need(left) < 2.6,
                    false => {
                        need(left - 1.0 - self.pilot.delay() * speed) < 1.8
                            && !course.crossing_ahead(dist, 0.0).is_some_and(|c| {
                                committed(c, dist, speed, self.pilot.delay())
                                    && c.dist - 2.0 < light.line - 1.0
                            })
                    }
                };
                self.halting = halts.then_some(light.line);
                // Gentle braking from a walking pace would roll over the line.
                self.goal.halt |= halts && left < 1.0 && speed < 1.5;
                halts
            }
            Aspect::FlashingRed => speed > 0.2 || comes(false),
            _ => full || (left < 25.0 || tracks.is_some()) && must_yield && comes(true),
        };
        if !stop {
            self.goal.clear = matches!(light.aspect, Aspect::Yellow | Aspect::YellowArrow);
            return;
        }
        if speed < 0.2 && light.aspect != Aspect::Red {
            self.yielded += TICK_DT;
        }
        let line = match tracks {
            Some(c) => c.dist - CROSSING_LINE.min((c.dist - dist).max(NEAREST)),
            None => light.line - 1.0,
        };
        let mark = line.max(dist);
        self.goal.stop_at = Some(self.goal.stop_at.map_or(mark, |s| s.min(mark)));
    }

    /// Waits for a gap at yield signs, and before left turns where oncoming
    /// traffic has no sign or signal.
    fn give_way(&mut self, dist: f64, speed: f64, course: &Course, street: &Street) {
        let ahead = f64::max(25.0, speed * speed / (2.0 * 1.8));
        let wait = course
            .controls_ahead(dist, ahead + EARLIEST)
            .iter()
            .filter_map(|c| match (c.control, c.turn) {
                (Control::Yield, _) => Some((c, false)),
                (Control::None, Turn::Left | Turn::UTurn) => Some((c, true)),
                _ => None,
            })
            .map(|(c, oncoming)| {
                let line = street.sign_line(c, dist).unwrap_or(c.dist - STOP_LINE);
                let first = match oncoming {
                    true => leaves_lane(course, c.dist).min(line),
                    false => line,
                };
                (c, first, line - first, oncoming)
            })
            .find(|(_, line, ..)| (-1.0..ahead).contains(&(line - dist)));
        let Some((c, line, early, oncoming)) = wait else {
            self.yielded = 0.0;
            return;
        };
        // A bus which waits farther back takes longer to clear the intersection.
        let gap = patient(self.yielded, GAP + early / 5.0);
        if gap.is_some_and(|g| street.conflict(course, c, g, oncoming)) {
            if speed < 0.2 {
                self.yielded += TICK_DT;
            }
            let mark = (line - 1.0).max(dist);
            self.goal.stop_at = Some(self.goal.stop_at.map_or(mark, |s| s.min(mark)));
        }
    }

    fn turn_signal(&self, sim: &Sim, stop: Option<f64>) -> Blinker {
        if self.flashers {
            return Blinker::Hazard;
        }
        if let Some(b) = &self.bypass {
            return if sim.shoulder.is_some_and(|s| s.on) && b.back(sim.dist) > 50.0 {
                Blinker::Hazard
            } else if b.enters(sim.dist) {
                Blinker::Right
            } else {
                Blinker::Left
            };
        }
        if let Some((_, bay)) = self.bays.iter().find(|b| Some(b.0) == self.served)
            && (-SECOND - 1.0..25.0).contains(&(sim.dist - bay.dist))
        {
            return Blinker::Left;
        }
        if let Line::Road(course) = &sim.leg.line {
            let leaves =
                |&(from, to): &(f64, f64)| (from.max(to - LEAVING)..to + 4.0).contains(&sim.dist);
            if course.roundabouts.iter().any(leaves) {
                return Blinker::Right;
            }
            for c in course.controls_ahead(sim.dist - 40.0, 40.0 + SIGNAL) {
                if c.exit < sim.dist {
                    continue;
                }
                match course.turn(c) {
                    Turn::Left | Turn::UTurn => return Blinker::Left,
                    Turn::Right => return Blinker::Right,
                    Turn::Through => {}
                }
            }
        }
        let notice = 15.0 + 4.0 * sim.speed();
        if let Some(o) = self.over.filter(|o| sim.dist > o.from - notice) {
            return if o.left > 0.0 {
                Blinker::Left
            } else {
                Blinker::Right
            };
        }
        if stop.is_some_and(|left| left < 36.0) && !sim.rail() {
            return Blinker::Right;
        }
        Blinker::Off
    }

    /// Passes slow traffic on the shoulders of US 36, and yields there to
    /// everybody else.  Returns whether the bus is on the way over one.
    fn use_shoulder(&mut self, sim: &Sim) -> bool {
        /// Traffic slow enough for the trouble, in m/s, and for how long.
        const SLOW: f64 = 11.0;
        const LASTS: f64 = 25.0;
        /// Seconds of signaling before moving over.
        const NOTICE: f64 = 3.0;
        self.goal.shift = None;
        let (Some(street), Line::Road(course)) = (&sim.street, &sim.leg.line) else {
            return false;
        };
        let (all, dist, speed) = (&sim.shoulders, sim.dist, sim.speed());
        let Some(bypass) = &mut self.bypass else {
            let icy = matches!(
                sim.around.surface,
                RoadSurface::PackedSnow | RoadSurface::Ice
            );
            let Some(at) = sim.shoulder.filter(|s| {
                let slow = |v: Option<f64>| v.is_some_and(|v| v < SLOW);
                !s.on && !icy && self.around.is_none() && slow(s.traffic) && slow(s.farther)
            }) else {
                self.crawled = 0.0;
                return false;
            };
            self.crawled += TICK_DT;
            if self.crawled < LASTS || speed > shoulder::OPEN {
                return false;
            }
            self.crawled = 0.0;
            let taken = street.lead(course, dist, 300.0, |s| {
                all.right(at.strip, course, s).map_or(0.0, |r| -r)
            });
            if taken.is_none_or(|a| a.lead.speed > 3.0) {
                self.bypass = Bypass::plan(all, course, dist, dist + NOTICE * speed + 5.0, at);
                tracing::debug!("over the shoulder: {:?}", self.bypass);
            }
            return false;
        };
        if bypass.over(dist) {
            self.bypass = None;
            return false;
        }
        let at = sim.shoulder;
        // Somebody broke down on the shoulder, or traffic runs again.
        let blocked = sim.ahead.is_some_and(|a| a.stands && a.lead.gap < 120.0);
        let fast = at.is_some_and(|s| s.traffic.is_none_or(|v| v > shoulder::OPEN));
        self.crawled = if fast { self.crawled + TICK_DT } else { 0.0 };
        if !bypass.enters(dist) && (self.crawled > 4.0 || blocked) {
            bypass.end(dist);
        }
        self.goal.around = None;
        self.goal.shift = Some(bypass.shift(all, course, dist));
        let shift = |s: f64| -bypass.right(all, course, s);
        let mut limit = at.map_or(shoulder::OPEN, |s| s.limit());
        if let Some(v) = street.converging(course, dist, speed, shift) {
            limit = limit.min(v);
        }
        self.goal.limit = Some(self.goal.limit.map_or(limit, |l| l.min(limit)));
        let lead = street.lead(course, dist, Street::sight(speed), shift);
        self.leader = lead.map_or(0, |a| a.lead.id);
        if let Some(a) = lead {
            self.goal.lead = Some((a.lead.speed.into(), a.lead.gap.into()));
        }
        // Goes on until there is a gap, and waits at the end of the shoulder.
        let back = bypass.back(dist);
        let length = f64::from(sim.spec.length);
        if (0.0..speed * speed / 2.0 + 10.0).contains(&back)
            && !street.gap(course, dist, length, speed)
            && !bypass.stay(dist + speed * speed / 2.0)
        {
            let line = dist + back;
            self.goal.stop_at = Some(self.goal.stop_at.map_or(line, |m| m.min(line)));
        }
        true
    }

    /// Stops before a front corner meets a vehicle, e.g., while swinging wide.
    fn mind_corners(&mut self, sim: &Sim) {
        let (Player::Bus(bus), Some(street), Line::Road(course)) =
            (&sim.player, &sim.street, &sim.leg.line)
        else {
            return;
        };
        let Some((gap, stands)) = street.nose(course, sim.dist, bus) else {
            self.cornered = 0.0;
            return;
        };
        if stands && sim.speed() < 0.1 {
            self.cornered += TICK_DT;
        }
        // Both would wait forever.
        if self.cornered > CORNERED {
            self.goal.limit = Some(self.goal.limit.map_or(CRAWL, |l| l.min(CRAWL)));
            return;
        }
        let mark = sim.dist + (gap - 0.5).max(0.0);
        self.goal.stop_at = Some(self.goal.stop_at.map_or(mark, |m| m.min(mark)));
    }

    /// Waits before a turn which takes the bus into oncoming lanes, while
    /// somebody comes or stands there.
    fn mind_oncoming(&mut self, sim: &Sim) {
        const AHEAD: f64 = 40.0;
        /// Braking in m/s² for somebody who has just come into sight.
        const BRAKES: f64 = 2.0;
        let (Player::Bus(bus), Some(street), Line::Road(course)) =
            (&sim.player, &sim.street, &sim.leg.line)
        else {
            return;
        };
        let front = sim.spec.axles.iter().find(|a| a.steered);
        let front = front.map_or(0.0, |a| f64::from(a.offset));
        let (dist, speed) = (sim.dist, sim.speed().max(0.0));
        let met = course.sweep(dist - front, AHEAD).and_then(|turn| {
            let from = turn.iter().find(|w| w.oncoming)?.start;
            Some((f64::from(from) + front, street.sweeps(course, bus, &turn)?))
        });
        let Some((from, (gone, id))) = met else {
            if speed > 1.0 {
                self.opposed = 0.0;
            }
            return;
        };
        if self.opposed > OPPOSED {
            return;
        }
        let stops = dist + speed * speed / (2.0 * BRAKES);
        let light = street
            .light
            .map(|l| l.line - 1.0)
            .filter(|l| *l < from + 10.0);
        let line = light.unwrap_or(from).min(from);
        // Past the line, the bus still waits short of the other lanes.
        let mark = if stops < line + 0.5 {
            line.max(dist)
        } else {
            (dist + gone - 2.0).max(dist)
        };
        if mark < stops - 0.5 {
            return;
        }
        if speed < 0.1 {
            self.opposed += TICK_DT;
            // Nobody drives around whoever waits at the other line.
            self.queued = 0.0;
        }
        if sim.time.fract() < TICK_DT {
            tracing::debug!("waits for {} in the oncoming lane", id.0);
        }
        self.goal.stop_at = Some(self.goal.stop_at.map_or(mark, |m| m.min(mark)));
    }

    /// Waits for a gap before the way moves over into another lane.
    fn change_lanes(&mut self, sim: &Sim) {
        /// Meters into the change by which the bus either stops or goes on.
        const LATEST: f64 = 3.0;
        /// As far into the change, a bus which would brake hard may stop.
        const DEEPEST: f64 = 8.0;
        /// Braking in m/s² which standing customers bear.
        const GENTLY: f64 = 1.3;
        const FIRMLY: f64 = 1.8;
        /// Faster than this, a stop would endanger those behind.
        const FAST: f64 = 18.0;
        let (Some(street), Line::Road(course)) = (&sim.street, &sim.leg.line) else {
            return;
        };
        let (dist, speed) = (sim.dist, sim.speed().max(0.0));
        let ahead = (speed * speed / 2.0 + 15.0).min(150.0);
        self.over = Over::find(course, dist, ahead);
        let yields = self.yields.take();
        let latest = |o: &Over| yields.map_or(o.from + LATEST, |(_, mark)| mark + 0.5);
        let Some(over) = self.over.filter(|o| dist < latest(o)) else {
            self.beside = 0.0;
            return;
        };
        let near = over.from + LATEST;
        let close = speed * speed > 2.0 * GENTLY * (near - dist).max(0.1);
        let length = sim.spec.length.into();
        let first = yields.map(|(id, _)| id);
        let after = |id| close && first != Some(id);
        let Some(v) = street.in_lane(&over, course, dist, speed, length, after) else {
            self.beside = 0.0;
            return;
        };
        if speed < 0.1 && v.speed < 0.1 {
            self.beside += TICK_DT;
        }
        // Somebody who stands there as well may be letting the bus in.
        if self.beside > CORNERED {
            return;
        }
        if speed > FAST {
            let slower = (v.speed - 3.0).max(0.6 * speed);
            self.goal.limit = Some(self.goal.limit.map_or(slower, |l| l.min(slower)));
            return;
        }
        let mark = yields.map_or_else(
            || (dist + speed * speed / (2.0 * FIRMLY)).clamp(near, over.from + DEEPEST),
            |(_, mark)| mark,
        );
        if first != Some(v.id) {
            tracing::debug!(
                "waits for {} at {:.1} m/s in the other lane, {:.1} m before {mark:.1} m",
                v.id.0,
                v.speed,
                mark - dist
            );
        }
        self.yields = Some((v.id, mark));
        self.goal.stop_at = Some(self.goal.stop_at.map_or(mark, |m| m.min(mark)));
    }

    /// Keeps a distance, and goes around vehicles which stand.
    /// `mark` is where the next stop is served.
    fn follow_lead(&mut self, sim: &Sim, mark: Option<f64>) {
        self.mind_corners(sim);
        self.change_lanes(sim);
        self.mind_oncoming(sim);
        if self.use_shoulder(sim) {
            return;
        }
        if self.around.is_some_and(|b| sim.dist > b.dist + b.leave) {
            self.around = None;
        }
        if self.around.is_some() {
            self.goal.limit = Some(self.goal.limit.map_or(PASSING, |l| l.min(PASSING)));
        }
        let place = &sim.around.place;
        if place.express_lane
            && !place.barrier_separated
            && let Some(beside) = sim.around.adjacent_traffic_speed
        {
            let v = f64::from(beside) + EXPRESS;
            self.goal.limit = Some(self.goal.limit.map_or(v, |l| l.min(v)));
        }
        self.goal.around = self.around;
        if let (Some(street), Line::Road(course)) = (&sim.street, &sim.leg.line)
            && sim.speed() > 0.3
        {
            if let Some(Lead { gap, id, speed }) = street.crossing(course, sim.dist, sim.speed()) {
                if self.leader != id && tracing::enabled!(tracing::Level::DEBUG) {
                    let id = VehicleId(id);
                    let v = street.traffic.vehicle(id);
                    let to = v.map(|v| (v.front() - sim.player.lead().position).truncate());
                    let turned = v.map(|v| v.heading().to_angle() - course.at(sim.dist).1);
                    let why = street.traffic.explain(id);
                    tracing::debug!(
                        "crosses: {} in {gap:.1} m, {to:?}, {turned:?}, {why:?}",
                        id.0
                    );
                }
                self.leader = id;
                self.goal.lead = Some((speed.into(), gap.into()));
                return;
            }
            let bays = self.goal.bays.iter().chain([&self.around]).flatten();
            let bays: Vec<Bay> = bays.copied().collect();
            let shift = |at: f64| -bays.iter().map(|b| b.offset(at).0).sum::<f64>();
            let (dist, speed) = (sim.dist, sim.speed());
            let joins = street.converging(course, dist, speed, shift);
            let signals = street.signaling(course, dist, speed);
            if let Some(v) = joins.into_iter().chain(signals).reduce(f64::min) {
                self.goal.limit = Some(self.goal.limit.map_or(v, |l| l.min(v)));
            }
        }
        self.along = self.along.filter(|end| sim.dist < *end);
        let along = self.along.map(|_| self.goal.bays);
        let ahead = match (self.around, along, &sim.street, &sim.leg.line) {
            (Some(b), _, Some(street), Line::Road(course)) => {
                street.lead(course, sim.dist, 60.0, |at| -b.offset(at).0)
            }
            (None, Some(bays), Some(street), Line::Road(course)) => {
                street.lead(course, sim.dist, 60.0, |at| {
                    -bays.iter().flatten().map(|b| b.offset(at).0).sum::<f64>()
                })
            }
            _ => sim.ahead,
        };
        let ahead = match (&sim.street, &sim.leg.line) {
            (Some(street), Line::Road(course)) if self.along.is_none() => {
                let over = |at: f64| overhang(&sim.spec, course, at);
                let bay = |at: f64| self.around.map_or(0.0, |b| b.offset(at).0);
                let gap = |a: &Ahead| f64::from(a.lead.gap);
                let fits = |a: &Ahead| {
                    let side = beside(a, sim) + f64::from(sim.spec.width) / 2.0 + 0.3;
                    sim.room_within(sim.dist + gap(a), 7.0).0 > side
                };
                let bends = (0..=12).any(|k| over(sim.dist + 5.0 * f64::from(k)) > 0.1);
                let parked = bends
                    .then(|| street.lead(course, sim.dist, 60.0, |at| -bay(at) - over(at)))
                    .flatten()
                    .filter(|a| a.parked && fits(a));
                (ahead.into_iter().chain(parked)).min_by(|a, b| gap(a).total_cmp(&gap(b)))
            }
            _ => ahead,
        };
        self.leader = ahead.map_or(0, |a| a.lead.id);
        let Some(ahead) = ahead else {
            self.queued = 0.0;
            self.rest = None;
            return;
        };
        let (speed, gap) = (f64::from(ahead.lead.speed), f64::from(ahead.lead.gap));
        if let Some(b) = self.around {
            let end = sim.dist + gap + ahead.length + f64::from(sim.spec.length) + 1.0;
            let aside = beside(&ahead, sim);
            // Pass a whole row in one go.
            if b.right < 0.0 && ahead.stands && gap < 40.0 && aside < SWING {
                let end = end.max(b.dist);
                let longer = Bay {
                    dist: end,
                    length: b.length + end - b.dist,
                    right: b.right.min(-aside),
                    ..b
                };
                self.around = Some(longer);
                self.goal.around = self.around;
            } else {
                self.goal.lead = Some((speed, gap));
            }
            return;
        }
        if !ahead.stands {
            self.queued = 0.0;
            self.goal.lead = Some((speed, gap));
            // Let the queue open up before moving along.
            if sim.speed() < 0.1 {
                let rest = *self.rest.get_or_insert(gap);
                self.goal.hold |= gap < rest + 2.0 && gap < 12.0;
            } else {
                self.rest = None;
            }
            return;
        }
        if self.keep_along(sim, &ahead) {
            return;
        }
        // Past the end of the vehicle ahead there is no room to pull in again.
        let end = sim.dist + gap + ahead.length + f64::from(sim.spec.length);
        let serves = mark.is_some_and(|m| m < end + 10.0);
        let aside = beside(&ahead, sim);
        // From the curb, the way around is long.
        let over = if sim.aside < -1.0 {
            aside - sim.aside
        } else {
            0.0
        };
        let swing = (over * (4.0 * TURNING - over)).max(0.0).sqrt();
        // Leave room to steer out, unless the stop is right behind.
        let room = if mark.is_some_and(|m| m < sim.dist + gap + SECOND) {
            0.0
        } else {
            let gentle = sim.speed().powi(2) / 1.6 + 4.5;
            (gap - gentle).clamp(0.0, 13.0).max(swing.min(gap))
        };
        self.goal.lead = Some((speed, gap - room));
        if sim.speed() < 1.0 && gap < 40.0 {
            self.queued += TICK_DT;
        }
        let Line::Road(course) = &sim.leg.line else {
            return;
        };
        let clear = sim
            .street
            .as_ref()
            .is_some_and(|s| s.lane_free(course, sim.dist, gap + ahead.length + 60.0));
        // A bus parked close ahead leaves in time; swinging out from right
        // behind takes a long wait and a sharp turn.
        let tight = gap < 13.0 || serves;
        let patience = match (ahead.parked, tight) {
            (true, _) => 0.0,
            (false, false) => QUEUE,
            (false, true) => 6.0 * QUEUE,
        };
        // Somebody across the street may leave room on the right.
        let half = f64::from(sim.spec.width) / 2.0;
        let over = half + BESIDE + 0.1 - ahead.inner;
        let reach = (0..=((gap + 8.0) / 4.0) as u32).map(|k| 4.0 * f64::from(k));
        if (0.0..1.2).contains(&over)
            && self.queued >= patience
            && reach
                .map(|s| sim.room_within(sim.dist + s, 7.0).1)
                .all(|room| room > over + half + 0.3)
        {
            self.queued = 0.0;
            self.around = Some(Bay {
                dist: sim.dist + gap + 3.0 + f64::from(sim.spec.length),
                length: 6.0 + f64::from(sim.spec.length),
                enter: (gap - 2.0).clamp(6.0, 15.0),
                leave: 15.0,
                right: over,
            });
            self.goal.around = self.around;
            return;
        }
        let side = aside + f64::from(sim.spec.width) / 2.0 + 0.3;
        let steps = ((gap + ahead.length) / 4.0).ceil() as u32;
        // One narrow spot may be a flaw of the map.
        let narrow = || {
            (0..=steps)
                .map(|k| sim.room_within(sim.dist + 4.0 * f64::from(k), 7.0).0)
                .filter(|&room| room < side)
                .count()
        };
        if self.queued > 0.0 && sim.time % 30.0 < TICK_DT {
            tracing::debug!(
                self.queued,
                patience,
                clear,
                side,
                narrow = narrow(),
                "waits"
            );
        }
        // A small shift stays inside the lane.
        if self.queued >= patience
            && (gap > 0.75 * swing || self.queued > STUCK && gap > 6.0)
            && (clear || aside < 0.8)
            && aside < SWING
            && gap < 45.0
            && narrow() < 2
        {
            self.queued = 0.0;
            self.around = Some(Bay {
                dist: sim.dist + gap + ahead.length + f64::from(sim.spec.length) + 1.0,
                length: ahead.length + f64::from(sim.spec.length) + 2.0,
                enter: (gap + 2.0).clamp(8.0, 15.0),
                leave: 20.0,
                right: -aside,
            });
            self.goal.around = self.around;
        }
    }

    /// Leaves a stop along the curb as far as the front of a vehicle which
    /// stands in the lane beside.  Returns whether there is room.
    fn keep_along(&mut self, sim: &Sim, ahead: &Ahead) -> bool {
        let half = f64::from(sim.spec.width) / 2.0;
        let right = half + CLOSE_BY + 0.2 - ahead.inner;
        let served = self.served;
        let Some((_, bay)) = self.bays.iter_mut().find(|b| Some(b.0) == served) else {
            return false;
        };
        let steps = (ahead.far / 2.0).ceil() as u32;
        let room = || {
            (0..=steps)
                .map(|k| sim.room_within(sim.dist + 2.0 * f64::from(k), 7.0).1)
                .all(|room| room > right + half + 0.15)
        };
        if self.along.is_some() || sim.speed() > 1.0 || -sim.aside < right || !room() {
            return false;
        }
        bay.keep(right, sim.dist + ahead.far + 1.0 - bay.dist);
        self.along = Some(bay.dist + bay.leave);
        true
    }

    /// Automatic chains go on for snow, and come off on a clear road.
    fn chain_up(&mut self, sim: &mut Sim) {
        let slick = matches!(sim.road(), RoadCondition::Snow | RoadCondition::Ice);
        if sim.automatic_chains() && slick != sim.chains && sim.speed().abs() < 3.5 {
            sim.switch_chains();
        }
        if sim.chains {
            self.goal.limit = Some(self.goal.limit.map_or(CHAINED, |l| l.min(CHAINED)));
        }
    }

    /// Secures a disabled bus, calls when the trouble lasts, and drives on once
    /// the trouble is over.
    fn wait_for_mechanic(&mut self, sim: &mut Sim, trouble: Option<Trouble>) {
        /// Seconds of fast idling before the operator calls about low air.
        const TRIES: f64 = 180.0;
        /// Seconds from the call until the reflectors stand.
        const SETS: f64 = 120.0;
        self.goal.hold = true;
        self.goal.halt = true;
        let Some(d) = &mut self.disabled else { return };
        let Some(trouble) = trouble else {
            if sim.ops.status().reflectors_out {
                sim.act(Action::SetReflectors(false));
            }
            self.disabled = None;
            self.roadside = None;
            close_up(sim);
            return;
        };
        sim.controls.blinker = Blinker::Hazard;
        let lasts = trouble == Trouble::FlatTire || sim.time - d.since > TRIES;
        match d.called {
            None if lasts => {
                d.called = Some(sim.time);
                sim.act(Action::Send(Message::Canned(
                    Canned::MechanicalOutOfService,
                )));
            }
            Some(at) if sim.time - at > SETS && !sim.ops.status().reflectors_out => {
                sim.act(Action::SetReflectors(true));
            }
            _ => {}
        }
    }

    /// Secures the vehicle after an accident, and reports.
    fn stay(&mut self, sim: &mut Sim) {
        self.goal.hold = true;
        self.goal.halt = true;
        if sim.speed().abs() > 0.05 {
            return;
        }
        sim.controls.parking_brake = true;
        sim.controls.blinker = Blinker::Hazard;
        if !std::mem::replace(&mut self.reported, true) {
            let message = if std::mem::take(&mut self.hurt) || sim.ops.status().injury {
                Canned::AccidentInjury
            } else {
                Canned::AccidentNoInjury
            };
            sim.act(Action::Send(Message::Canned(message)));
            sim.act(Action::FileAccidentReport);
            self.next_duty = sim.time + 60.0;
        }
        // Only the duties at the scene, and none before the call.
        self.duty(sim, |s| {
            let status = s.ops.status();
            let mut open = status.duties.iter().filter(|d| !d.done);
            let warn = status.trouble.is_some() && !status.reflectors_out;
            open.find_map(|d| match duty::action(s, &d.text)? {
                a @ (Action::ExchangeInformation | Action::HandOutWitnessCards) => Some(a),
                _ => None,
            })
            .or_else(|| warn.then_some(Action::SetReflectors(true)))
        });
    }

    /// Answers riders and the control center.
    fn answer(&mut self, sim: &mut Sim) {
        let status = sim.ops.status();
        let cleared = |m: &Reply| m.instruction == Some(Instruction::ClearToDepart);
        if let Some((_, until)) = &mut self.refused
            && status.radio.inbox.iter().any(cleared)
        {
            *until = sim.time;
        }
        if self.standby && status.radio.inbox.iter().any(cleared) {
            self.standby = false;
            sim.controls.parking_brake = false;
        }
        if !status.radio.inbox.is_empty() {
            sim.act(Action::AcknowledgeMessage);
        }
        for f in &status.fares {
            if f.record {
                sim.act(Action::Send(Message::Canned(Canned::FareUnpaid)));
            } else if f.script.is_some() {
                sim.act(Action::StateFare(f.rider));
            }
        }
        if let (Phase::InService { trip }, Some(t)) = (sim.ops.phase(), &status.trip)
            && t.deviation > if sim.rail() { 120.0 } else { 900.0 }
            && self.late_reported != Some(trip)
            && self.disabled.is_none()
            && !status.at_accident
        {
            self.late_reported = Some(trip);
            sim.act(Action::Send(if sim.rail() {
                Message::RequestToTalk(Some(Topic::LateDeparture))
            } else {
                Message::Canned(Canned::LateOver15)
            }));
        }
        let emergency = sim.heard.iter().any(|e| {
            matches!(
                e.kind,
                EventKind::MedicalEmergency
                    | EventKind::Fell {
                        injury: Injury::NeedsAmbulance
                    }
            )
        });
        if emergency {
            self.hurt = true;
            self.standby = true;
            sim.act(Action::Send(Message::PriorityRequest(Topic::Medical)));
        }
        if sim.heard.iter().any(|e| e.kind == EventKind::AnimalUnruly) {
            self.standby = true;
            sim.act(Action::ControlAnimal);
            sim.act(Action::Send(Message::Canned(Canned::AggressivePet)));
        }
        let red = sim.around.rail.and_then(|r| r.signal);
        let red = red.is_some_and(|s| s.aspect == RailAspect::Stop && s.distance < 150.0);
        let red = red && sim.speed().abs() < 0.1;
        self.red = if red { self.red + TICK_DT } else { 0.0 };
        if (CALL..CALL + TICK_DT).contains(&self.red) {
            sim.act(Action::Send(Message::Canned(Canned::RedSignal)));
        }
        let wants_ramp: Vec<RiderId> = sim
            .heard
            .iter()
            .filter(|e| {
                matches!(
                    e.kind,
                    EventKind::AssistanceNeeded(Assistance::Ramp | Assistance::Kneel)
                )
            })
            .filter(|e| {
                let rider = sim.riders.rider(e.rider);
                !rider.is_some_and(|r| sim.riders.stranded(r))
            })
            .map(|e| e.rider)
            .collect();
        self.needs_ramp |= !wants_ramp.is_empty();
        let straps: Vec<RiderId> = sim
            .heard
            .iter()
            .filter(|e| e.kind == EventKind::AssistanceNeeded(Assistance::Straps))
            .map(|e| e.rider)
            .collect();
        let wheeled: Vec<RiderId> = sim
            .heard
            .iter()
            .filter(|e| matches!(e.kind, EventKind::Boarded { .. }))
            .filter(|e| {
                let r = sim.riders.rider(e.rider);
                r.is_some_and(|r| r.person.wheeled())
            })
            .map(|e| e.rider)
            .collect();
        for r in wheeled {
            sim.act(Action::OfferSecurement(r.0));
        }
        for r in straps {
            sim.talk(OperatorAction::Secure { rider: r });
        }
        let eats = (sim.heard.iter())
            .find(|e| e.kind == EventKind::EatsAboard)
            .map(|e| e.rider);
        if let Some(rider) = eats {
            tracing::debug!(?rider, "eats");
            sim.talk(OperatorAction::Remind {
                rider,
                tone: Tone::Warm,
            });
        }
        if sim
            .heard
            .iter()
            .any(|e| e.kind == EventKind::AssistanceNeeded(Assistance::ClearSecurementArea))
        {
            sim.act(Action::ClearSecurementArea);
        }
        if sim
            .heard
            .iter()
            .any(|e| e.kind == EventKind::AssistanceNeeded(Assistance::MoveBack))
        {
            sim.talk(OperatorAction::AskToMove {
                rider: None,
                tone: Tone::Neutral,
            });
        }
        if !sim.rail()
            && sim
                .left
                .iter()
                .any(|p| p.verdict() == PassUpVerdict::Justified)
        {
            sim.act(Action::Send(Message::Canned(Canned::FullBus)));
        }
        if sim.time % 1.0 < TICK_DT {
            show_full(sim, &status.sign);
        }
    }

    fn watch(&mut self, sim: &Sim) {
        let r = &mut self.record;
        let speed = sim.speed().abs();
        r.meters += speed * TICK_DT;
        let m = &sim.peak;
        r.hardest_brake = r.hardest_brake.max(-f64::from(m.longitudinal));
        r.hardest_start = r.hardest_start.max(f64::from(m.longitudinal));
        r.hardest_turn = r.hardest_turn.max(f64::from(m.lateral.abs()));
        r.worst_jerk = r.worst_jerk.max(f64::from(m.jerk));
        if speed > 0.5 {
            r.samples += 1;
            r.jerk_squares += f64::from(m.jerk).powi(2);
        }
        if sim.aside.abs() > r.farthest_aside && speed > 1.0 {
            r.farthest_aside = sim.aside.abs();
            r.farthest_at = sim.dist;
        }
        if speed > 0.1 || self.goal.hold {
            self.halted = if speed > 0.5 { 0.0 } else { self.halted };
            r.stalled = 0.0;
        } else {
            r.stalled += TICK_DT;
            r.longest_stall = r.longest_stall.max(r.stalled);
        }
    }
}

fn close_up(sim: &mut Sim) {
    let c = &mut sim.controls;
    c.doors_open.fill(false);
    c.ramp = false;
    c.kneel = false;
    if c.gear == Gear::Neutral {
        c.gear = Gear::Drive;
    }
}

/// Tells people outside that the bus is full, and shows the trip again once
/// there is room.
fn show_full(sim: &mut Sim, shown: &Sign) {
    let Phase::InService { trip } = sim.ops.phase() else {
        return;
    };
    let full = sim.riders.fullness(PLAYER) == Some(Fullness::Full);
    if !sim.rail() && full != (*shown == Sign::BusFull) {
        let plan = sim.ops.trip_plan(trip);
        let sign = if full {
            Sign::BusFull
        } else {
            Sign::Trip {
                route: plan.route.clone(),
                headsign: plan.headsign.clone(),
            }
        };
        sim.act(Action::SetSign(sign));
    }
}

/// Meters to move to the left of the leg's line to pass a standing vehicle.
fn beside(ahead: &Ahead, sim: &Sim) -> f64 {
    let over = match &sim.leg.line {
        Line::Road(course) if ahead.parked => {
            let from = sim.dist + f64::from(ahead.lead.gap);
            (0..=(ahead.length / 2.0) as u32)
                .map(|k| overhang(&sim.spec, course, from + 2.0 * f64::from(k)))
                .fold(0.0, f64::max)
        }
        _ => 0.0,
    };
    let touching = ahead.edge + over + f64::from(sim.spec.width) / 2.0;
    if ahead.parked && touching + CLOSE_BY < 0.5 {
        // Stay in the lane, since a bus may come the other way.
        (touching + CLOSE_BY).max(0.0)
    } else {
        (touching + BESIDE).max(0.0)
    }
}
