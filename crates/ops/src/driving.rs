//! Turns observations of a bus into facts for the driving rules.

use glam::DVec3;
use rtd_core::vehicle::{Blinker, Gear, VehicleClass};

use crate::findings::Finding;
use crate::input::{Aspect, Event, Glance, Observation, RoadSurface, Struck, Traction};
use crate::plan::{ServiceClass, Vehicle};
use crate::rules::{Facts, Severity};
use crate::storm;

const MPH: f64 = 0.44704;
const FT: f64 = 0.3048;

/// Slope of a street where a parked bus could roll.
const HILL: f64 = 0.03;
/// Meters from the door to the curb of a bus which is parked at the curb.
const BESIDE: f32 = 1.5;
/// Angle of front wheels which would roll against a curb.
const TURNED: f32 = 0.17;

/// Facts for the rules of one trigger.
pub(crate) struct Check {
    pub trigger: &'static str,
    pub facts: Facts,
    pub adjust: Adjust,
}

/// Context which changes how a violation counts.
#[derive(Default)]
pub(crate) struct Adjust {
    pub excuse: Option<String>,
    /// Replaces the rule's class, and says whether RTD states the class.
    pub severity: Option<(Severity, bool)>,
    pub note: Option<String>,
    pub context: Option<String>,
}

impl Adjust {
    pub fn apply(&self, f: &mut Finding) {
        if let Some((severity, stated)) = self.severity {
            f.severity = severity;
            f.severity_stated = stated;
        }
        f.excused.clone_from(&self.excuse);
        f.notes.extend(self.note.clone());
        f.context.clone_from(&self.context);
    }
}

impl Check {
    pub fn new(trigger: &'static str, facts: Facts) -> Self {
        Self {
            trigger,
            facts,
            adjust: Adjust::default(),
        }
    }
}

/// What the driving rules need to know about the job.
#[derive(Clone, Copy)]
pub(crate) struct Job<'a> {
    pub vehicle: &'a Vehicle,
    pub class: Option<ServiceClass>,
    pub in_service: bool,
    /// Standing at a stop of the trip.
    pub at_stop: bool,
    /// On the mountain road of the trip.
    pub mountain: bool,
}

/// The speed which suits the road when dry.
pub(crate) fn dry_speed(o: &Observation<'_>) -> Option<f64> {
    let (limit, advisory) = (o.around.speed_limit, o.around.advisory_speed);
    match (limit, advisory) {
        (Some(l), Some(a)) => Some(l.min(a)),
        (l, a) => l.or(a),
    }
    .map(f64::from)
}

#[derive(Default)]
struct CrossingLog {
    id: u32,
    first: f64,
    hazards_from: Option<f64>,
    peak: f64,
    stopped_at: Option<f64>,
    standing_since: Option<f64>,
    looked: [bool; 2],
    crossed: bool,
}

struct Turn {
    peak: f64,
    signaled: Option<f64>,
    fast_road: bool,
}

#[derive(Default)]
struct Reverse {
    moving: bool,
    hazards: bool,
    horns: u32,
    /// Bus lengths since someone last checked behind the bus.
    unchecked: f64,
    worst_unchecked: f64,
}

/// The vehicle ahead when the operator stopped.
struct Standing {
    lead: u32,
    gap: f64,
    since: f64,
}

#[derive(Default)]
pub(crate) struct Driving {
    /// When the vehicle last came to a stop in traffic.
    halted: Option<f64>,
    odometer: f64,
    last_time: Option<f64>,
    blinker: (Blinker, f64),
    left_stop_at: Option<f64>,
    turned_at: Option<f64>,
    crossing: Option<CrossingLog>,
    turn: Option<Turn>,
    reverse: Option<Reverse>,
    standing: Option<Standing>,
    lead: Option<(u32, f64)>,
    hazard_until: f64,
    was_in_seat: Option<bool>,
    horn: bool,
    /// Glances since the doors last closed.
    glances: Vec<Glance>,
    /// The game reports glances at all.
    pub glances_known: bool,
    /// The operator got out to look since the last step.
    walk_check: bool,
    traction: Option<Traction>,
    /// Speed when automatic chains last switched, and until when to report.
    switched: Option<(f64, f64)>,
}

impl Driving {
    pub fn odometer(&self) -> f64 {
        self.odometer
    }

    /// Meters driven with the current signal on.
    pub fn signal_run(&self, side: Blinker) -> Option<f64> {
        (self.blinker.0 == side).then_some(self.odometer - self.blinker.1)
    }

    pub fn emergency(&self, time: f64) -> bool {
        time < self.hazard_until
    }

    pub fn left_stop(&mut self) {
        self.left_stop_at = Some(self.odometer);
    }

    pub fn doors_closed(&mut self) {
        self.glances.clear();
    }

    pub fn walk_around(&mut self) {
        self.walk_check = true;
    }

    pub fn glances(&self, side: Glance) -> usize {
        self.glances.iter().filter(|&&g| g == side).count()
    }

    pub fn step(&mut self, o: &Observation<'_>, job: Job<'_>) -> Vec<Check> {
        let mut out = Vec::new();
        let speed = f64::from(o.vehicle.speed);
        let dt = self.last_time.map_or(0.0, |t| o.time - t);
        self.last_time = Some(o.time);
        self.odometer += speed.abs() * dt;
        if o.controls.blinker != self.blinker.0 {
            self.blinker = (o.controls.blinker, self.odometer);
        }
        let traction = o.around.traction;
        if self
            .traction
            .replace(traction)
            .is_some_and(|t| t != traction)
        {
            self.switched = Some((speed, o.time + 5.0));
        }
        if o.around.hazard {
            self.hazard_until = o.time + 5.0;
        }
        match (o.around.lead, self.lead) {
            (Some(l), Some((id, _))) if l.id == id => {}
            (lead, _) => self.lead = lead.map(|l| (l.id, o.time)),
        }

        if self.was_in_seat == Some(true) && !o.cabin.in_seat {
            let climb = (o.vehicle.orientation * DVec3::X).z;
            let right = -o.vehicle.steer_angle;
            let turned = if climb < 0.0 { right } else { -right };
            let beside_curb = o.around.curb_gap.is_some_and(|gap| gap < BESIDE);
            out.push(Check::new(
                "leave_driver_seat",
                Facts::new()
                    .bool("parking_brake_set", o.controls.parking_brake)
                    .bool("front_wheels_turned", turned > TURNED)
                    .tag("on_hill", beside_curb && climb.abs() > HILL),
            ));
        }
        self.was_in_seat = Some(o.cabin.in_seat);

        self.crossing(o, speed, &mut out);
        self.reverse(o, job, speed * dt, &mut out);
        self.stopped_gap(o, job, speed, &mut out);
        if let Some(t) = &mut self.turn {
            t.peak = t.peak.max(speed);
        }
        for e in o.events {
            self.event(o, e, &mut out);
        }
        self.horn = o.controls.horn;
        out
    }

    fn event(&mut self, o: &Observation<'_>, event: &Event, out: &mut Vec<Check>) {
        let speed = f64::from(o.vehicle.speed);
        match *event {
            Event::Glance(g) => {
                self.glances_known = true;
                self.glances.push(g);
                if let Some(c) = &mut self.crossing {
                    match g {
                        Glance::Left => c.looked[0] = true,
                        Glance::Right => c.looked[1] = true,
                        _ => {}
                    }
                }
            }
            Event::SignalEntered { aspect, could_stop } => out.push(Check::new(
                "signal_entry",
                Facts::new()
                    .bool("entered_on_red", aspect == Aspect::Red)
                    .bool(
                        "entered_on_yellow_when_able_to_stop",
                        aspect == Aspect::Yellow && could_stop,
                    ),
            )),
            Event::BlockedIntersection => out.push(Check::new(
                "signal_change",
                Facts::new().bool("stopped_in_intersection", true),
            )),
            Event::TurnBegan { left, fast_road } => {
                let side = if left { Blinker::Left } else { Blinker::Right };
                let run = self.signal_run(side).unwrap_or(0.0);
                let needed = if fast_road { 200.0 } else { 100.0 } * FT;
                // A corner just past a stop, or past another corner, leaves no
                // room for the full distance.
                let just = |at: Option<f64>| at.is_some_and(|at| self.odometer - at < needed);
                let no_room = run > 0.0 && just(self.left_stop_at) || just(self.turned_at);
                self.turn = Some(Turn {
                    peak: speed,
                    signaled: (!no_room).then_some(run),
                    fast_road,
                });
            }
            Event::TurnEnded => {
                self.turned_at = Some(self.odometer);
                if let Some(t) = self.turn.take() {
                    out.push(Check::new(
                        "intersection_turn",
                        Facts::new()
                            .number("turn_speed", t.peak)
                            .number("signal_distance", t.signaled)
                            .tag("speed_limit_over_40_or_four_lane_highway", t.fast_road),
                    ));
                }
            }
            Event::RightTurnMade { rear_gap } => out.push(Check::new(
                "right_turn_made",
                Facts::new().number("rear_gap_in_right_turn", f64::from(rear_gap)),
            )),
            Event::RoundaboutExited => out.push(Check::new(
                "roundabout_exit",
                Facts::new().bool("right_signal_on", self.signal_run(Blinker::Right).is_some()),
            )),
            Event::PassedBicyclist { clearance } => out.push(Check::new(
                "passing_bicyclist",
                Facts::new().number("lateral_clearance", f64::from(clearance)),
            )),
            Event::PassedFlashingVehicle {
                lanes_between,
                lane_change_possible,
            } => {
                let limit = o.around.speed_limit.map(f64::from);
                let mut facts = Facts::new()
                    .number("lanes_between", f64::from(lanes_between))
                    .number("speed", speed)
                    .number("speed_under_limit", limit.map(|l| l - speed))
                    .tag("lane_change_possible", lane_change_possible)
                    // An empty lane between satisfies the law by itself.
                    .tag(
                        "lane_change_impossible",
                        !lane_change_possible && lanes_between == 0,
                    );
                if let Some(l) = limit {
                    let fast = l >= 45.0 * MPH - 0.1;
                    facts = facts
                        .tag("speed_limit_45_or_more", fast)
                        .tag("speed_limit_under_45", !fast);
                }
                out.push(Check::new("passing_stationary_flashing_vehicle", facts));
            }
            Event::EmergencyVehicle { yielded } => out.push(Check::new(
                "emergency_vehicle_approaching",
                Facts::new().bool("pulled_right_and_stopped", yielded),
            )),
            Event::Pedestrian { yielded } => out.push(Check::new(
                "pedestrian_crossing",
                Facts::new().bool("yielded", yielded),
            )),
            Event::LaneChanged {
                crossed_double_white,
            } => out.push(Check::new(
                "lane_change",
                Facts::new().bool("crossed_double_white", crossed_double_white),
            )),
            Event::CurbStruck => out.push(Check::new(
                "tire_curb_contact",
                Facts::new().bool("curb_contact", true),
            )),
            Event::Collision(ref c) => {
                let mut check =
                    Check::new("collision", Facts::new().bool("preventable", c.preventable));
                let serious = c.with == Struck::Person
                    || c.with == Struck::VehicleAhead && (c.injury || c.impact_speed > 4.5);
                if serious {
                    check.adjust.severity = Some((Severity::ClassA, true));
                }
                out.push(check);
            }
            Event::RailSignal(_)
            | Event::ConnectionMade { .. }
            | Event::ConnectionHeld { .. }
            | Event::Rider(_) => {}
        }
    }

    fn crossing(&mut self, o: &Observation<'_>, speed: f64, out: &mut Vec<Check>) {
        let Some(c) = o.around.crossing else {
            self.crossing = None;
            return;
        };
        let distance = f64::from(c.distance);
        if self.crossing.as_ref().is_none_or(|l| l.id != c.id) {
            if !(0.0..100.0).contains(&distance) {
                return;
            }
            self.crossing = Some(CrossingLog {
                id: c.id,
                first: distance,
                ..CrossingLog::default()
            });
        }
        let Some(log) = &mut self.crossing else {
            return;
        };
        if log.crossed {
            return;
        }
        if distance > 0.0 {
            if o.controls.blinker == Blinker::Hazard {
                log.hazards_from.get_or_insert(distance);
            } else {
                log.hazards_from = None;
            }
            if distance <= 200.0 * FT {
                log.peak = log.peak.max(speed);
            }
            if speed < 0.1 {
                let since = *log.standing_since.get_or_insert(o.time);
                let in_range = |d: f64| (15.0 * FT..=50.0 * FT).contains(&d);
                if o.time - since >= 0.5 && !log.stopped_at.is_some_and(in_range) {
                    log.stopped_at = Some(distance);
                }
            } else {
                log.standing_since = None;
            }
            return;
        }
        log.crossed = true;
        // Turning onto the street inside 200 feet leaves no room.
        let hazards = match log.hazards_from {
            Some(d) if log.first < 200.0 * FT && log.first - d < 15.0 => None,
            other => Some(other.unwrap_or(0.0)),
        };
        out.push(Check::new(
            "railroad_crossing",
            Facts::new()
                .tag("railroad_stop_required", !c.stop_exempt)
                .number("hazards_on_distance", hazards)
                .number("approach_speed", log.peak)
                .number(
                    "stop_distance_to_nearest_rail",
                    Some(log.stopped_at.unwrap_or(0.0)),
                )
                .bool(
                    "looked_both_ways",
                    self.glances_known.then_some(log.looked == [true, true]),
                )
                .bool("entered_while_warning_active", c.warning_active),
        ));
    }

    fn reverse(&mut self, o: &Observation<'_>, job: Job<'_>, moved: f64, out: &mut Vec<Check>) {
        if o.controls.gear != Gear::Reverse {
            if let Some(r) = self.reverse.take()
                && r.worst_unchecked > 0.05
            {
                out.push(Check::new(
                    "reverse",
                    Facts::new()
                        .bool("hazards_on", r.hazards)
                        .number("horn_taps_before_moving", f64::from(r.horns))
                        .number("distance_since_walk_check", r.worst_unchecked),
                ));
            }
            return;
        }
        let r = self.reverse.get_or_insert_with(|| Reverse {
            hazards: true,
            ..Reverse::default()
        });
        if std::mem::take(&mut self.walk_check) {
            r.unchecked = 0.0;
        }
        if moved < -0.01 {
            r.moving = true;
            r.hazards &= o.controls.blinker == Blinker::Hazard;
            r.unchecked -= moved / f64::from(job.vehicle.length);
            r.worst_unchecked = r.worst_unchecked.max(r.unchecked);
        }
        if o.controls.horn && !self.horn && !r.moving {
            r.horns += 1;
        }
    }

    fn stopped_gap(&mut self, o: &Observation<'_>, job: Job<'_>, speed: f64, out: &mut Vec<Check>) {
        let place = o.around.place;
        if job.at_stop || place.station || place.division {
            self.standing = None;
            return;
        }
        if speed.abs() < 0.1 {
            // Whoever moves in front of a standing vehicle chose the gap.
            let halted = *self.halted.get_or_insert(o.time);
            match (&self.standing, o.around.lead) {
                (None, Some(l)) if o.time - halted < 1.0 && l.speed.abs() < 0.3 && l.gap < 30.0 => {
                    self.standing = Some(Standing {
                        lead: l.id,
                        gap: f64::from(l.gap),
                        since: o.time,
                    });
                }
                _ => {}
            }
            return;
        }
        if speed <= 0.3 {
            return;
        }
        self.halted = None;
        if let Some(s) = self.standing.take()
            && o.time - s.since > 2.0
        {
            let growth = o
                .around
                .lead
                .filter(|l| l.id == s.lead)
                .map(|l| f64::from(l.gap) - s.gap);
            out.push(Check::new(
                "stopped_behind_vehicle",
                Facts::new()
                    .number("gap_when_stopped", s.gap)
                    .number("gap_growth_before_moving", growth),
            ));
        }
    }

    /// Facts for the rules which hold continuously, by trigger.
    pub fn continuous(&self, o: &Observation<'_>, job: Job<'_>) -> Vec<(&'static str, Facts)> {
        let around = o.around;
        let place = around.place;
        let speed = f64::from(o.vehicle.speed).abs();
        let doors_open = o.vehicle.doors.iter().any(|&d| d > 0.1);
        let limit = around.speed_limit.map(f64::from);
        let riding = o.cabin.aboard > 0;
        let ride = |v: f32| riding.then_some(f64::from(v));
        let regional = job
            .class
            .map(|c| matches!(c, ServiceClass::Regional | ServiceClass::Airport));
        let dry = around.surface == RoadSurface::Dry;
        let slick = storm::slick(around.surface);
        let bay_open = o.vehicle.luggage_doors.iter().any(|&d| d > 0.1);
        let switched = self.switched.filter(|s| o.time < s.1).map(|s| s.0);
        let over_dry = dry_speed(o).map(|l| speed / l.max(1.0));
        let mut out = vec![(
            "continuous",
            Facts::new()
                .bool("phone_in_use", o.cabin.phone_in_use)
                .tag("in_driver_seat", o.cabin.in_seat)
                .number("speed_with_door_open", if doors_open { speed } else { 0.0 })
                .number("speed_over_limit", limit.map(|l| speed - l))
                .number("speed_with_bay_open", if bay_open { speed } else { 0.0 })
                .number("speed_when_switching", switched)
                .tag("automatic_chains_switched", switched.is_some())
                .number("speed_over_dry_speed", over_dry)
                .tag("road_dry", dry)
                .tag("road_wet", around.surface == RoadSurface::Wet)
                .tag(
                    "road_packed_snow",
                    around.surface == RoadSurface::PackedSnow,
                )
                .tag("road_icy", around.surface == RoadSurface::Ice)
                .number("speed", speed)
                .tag("tire_chains_on", around.traction == Traction::Chains)
                .tag("autosock_on", around.traction == Traction::AutoSock)
                .number("forward_acceleration", ride(o.ride.longitudinal.max(0.0)))
                .number("deceleration", ride((-o.ride.longitudinal).max(0.0)))
                .number("longitudinal_jerk", ride(o.ride.jerk.abs()))
                .number("lateral_acceleration", ride(o.ride.lateral.abs()))
                .tag(
                    "emergency",
                    self.emergency(o.time) || o.controls.emergency_brake,
                )
                .bool("interior_lights_on", o.controls.interior_lights)
                .tag("full_daylight", around.full_daylight)
                .tag("regional_service", regional)
                .tag("freeway_deadhead", place.freeway && !job.in_service),
        )];
        if speed > 1.0 {
            out.push((
                "vehicle_moving",
                Facts::new().bool("seat_belt_fastened", o.cabin.seat_belt),
            ));
        }
        if around.chain_law && speed > 1.0 {
            let chained = if around.traction == Traction::Tires {
                0.0
            } else {
                2.0
            };
            out.push((
                "chain_law_active",
                Facts::new().number("drive_tires_chained", chained),
            ));
        }
        if job.mountain && slick {
            out.push((
                "mountain_road_slick",
                Facts::new()
                    .number("speed_over_dry_speed", over_dry)
                    .tag(
                        "road_packed_snow",
                        around.surface == RoadSurface::PackedSnow,
                    )
                    .tag("road_icy", around.surface == RoadSurface::Ice),
            ));
        }
        if place.station {
            out.push(("in_station", Facts::new().number("speed", speed)));
        }
        if place.sixteenth_street {
            out.push(("on_16th_street", Facts::new().number("speed", speed)));
        }
        let traffic = around.adjacent_traffic_speed.map(f64::from);
        if place.bus_shoulder {
            out.push((
                "on_us36_shoulder",
                Facts::new()
                    .number("general_traffic_speed", traffic)
                    .number("speed", speed)
                    .number("speed_over_general_traffic", traffic.map(|t| speed - t))
                    .tag("general_traffic_stopped", traffic.map(|t| t < 1.0))
                    // The left signal announces the way back.
                    .bool(
                        "hazards_on",
                        matches!(o.controls.blinker, Blinker::Hazard | Blinker::Left),
                    )
                    .bool(
                        "shoulder_snow_or_ice",
                        matches!(around.surface, RoadSurface::PackedSnow | RoadSurface::Ice),
                    ),
            ));
        }
        if place.express_lane {
            out.push((
                "in_express_lane",
                Facts::new()
                    .number("speed_over_adjacent_lane", traffic.map(|t| speed - t))
                    .tag("barrier_separated", place.barrier_separated),
            ));
        }
        if let (Some(lead), Some((_, since))) = (around.lead, self.lead) {
            // After a car cuts in, or while the gap reopens, the operator is
            // already doing the right thing.
            let restoring =
                o.time - since < 10.0 || f64::from(lead.speed) > speed + 0.5 || around.hazard;
            if speed > 10.0 * MPH && !restoring {
                let fast = speed > 40.0 * MPH;
                out.push((
                    "following_vehicle",
                    Facts::new()
                        .number("headway", f64::from(lead.gap) / speed)
                        .tag(
                            "articulated",
                            job.vehicle.class == VehicleClass::ArticulatedBus,
                        )
                        .tag("road_slick", slick)
                        .tag(
                            "extra_room",
                            around.surface == RoadSurface::Wet || o.cabin.standees,
                        )
                        .tag("speed_over_40", fast)
                        .tag("speed_40_or_less", !fast),
                ));
            }
        }
        out
    }
}
