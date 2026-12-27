//! Turns observations of a train into facts for the rail rules.

use crate::driving::{Check, Job};
use crate::input::{Event, Observation, PlatformSide, RailAspect, RailScene, Track};
use crate::rules::Facts;

const MPH: f64 = 0.44704;
/// A blast at least this long is long.  Rule 5.11 gives no seconds.
const LONG_BLAST: f64 = 0.8;
/// Blasts further apart belong to different signals.
const BLAST_GAP: f64 = 4.0;
/// Bell taps count toward "about to move" for this long.
const BELL_MEMORY: f64 = 10.0;
/// Stopping within this distance of a red signal is stopping for the signal.
const SIGNAL_RANGE: f64 = 150.0;

struct CrossingLog {
    id: u32,
    /// Time and distance of the first horn blast.
    first_blast: Option<(f64, f64)>,
    entered: Option<f64>,
    warned_before: bool,
    speed: f64,
    stopped: bool,
    gated: bool,
    quiet: Option<bool>,
}

struct RedHold {
    signal: u32,
    since: f64,
    called: Option<f64>,
    /// A train ahead explains the signal.
    explained: bool,
}

#[derive(Default)]
pub(crate) struct Rail {
    odometer: f64,
    last_time: Option<f64>,
    was_moving: bool,
    bell: bool,
    bells: Vec<f64>,
    horn_since: Option<f64>,
    /// Start and length of recent blasts.
    blasts: Vec<(f64, f64)>,
    crossing: Option<CrossingLog>,
    red: Option<RedHold>,
    yellow: Option<(f64, f64)>,
    /// Past an authorized stop signal, until the next signal.
    bypass: Option<f64>,
    ptc_since: Option<f64>,
    doors_open: Vec<bool>,
    /// The first movement after taking the train over.
    brake_test: Option<f64>,
    hazard_until: f64,
}

impl Rail {
    /// The next movement must include a brake test.
    pub fn took_over(&mut self) {
        self.brake_test = Some(self.odometer);
    }

    /// The operator called Control.
    pub fn called(&mut self, time: f64) {
        if let Some(r) = &mut self.red {
            r.called.get_or_insert(time);
        }
    }

    /// The last four blasts read long, long, short, long, and end at `until`.
    fn crossing_signal(&self) -> bool {
        let Some(last) = self.blasts.len().checked_sub(4) else {
            return false;
        };
        let b = &self.blasts[last..];
        let long = |i: usize| b[i].1 >= LONG_BLAST;
        let joined = b.windows(2).all(|w| w[1].0 - (w[0].0 + w[0].1) < BLAST_GAP);
        long(0) && long(1) && !long(2) && long(3) && joined
    }

    pub fn step(&mut self, o: &Observation<'_>, job: Job<'_>) -> Vec<Check> {
        let mut out = Vec::new();
        let speed = f64::from(o.vehicle.speed).abs();
        let dt = self.last_time.map_or(0.0, |t| o.time - t);
        self.last_time = Some(o.time);
        self.odometer += speed * dt;
        let scene = o.around.rail.unwrap_or_default();
        if o.around.hazard {
            self.hazard_until = o.time + 5.0;
        }

        if o.controls.bell && !self.bell {
            self.bells.push(o.time);
        }
        self.bell = o.controls.bell;
        self.bells.retain(|t| o.time - t < BELL_MEMORY);
        match (o.controls.horn, self.horn_since) {
            (true, None) => self.horn_since = Some(o.time),
            (false, Some(t)) => {
                self.blasts.push((t, o.time - t));
                self.horn_since = None;
            }
            _ => {}
        }
        self.blasts.retain(|b| o.time - b.0 < 60.0);

        let moving = speed > 0.3;
        if moving && !self.was_moving {
            out.push(Check::new(
                "train_start",
                Facts::new().bool("bell_short_short", self.bells.len() >= 2),
            ));
        }
        if !moving
            && self.was_moving
            && let Some(from) = self.brake_test.take()
        {
            out.push(Check::new(
                "train_takeover",
                Facts::new()
                    .number("coast_and_brake_test_distance", self.odometer - from)
                    .tag("relief_or_cars_changed", true),
            ));
        }
        self.was_moving = moving;

        self.doors(o, job, scene, speed, &mut out);
        self.signals(o, job, scene, speed, &mut out);
        self.crossing(o, scene, speed, &mut out);

        match (scene.train_control_warning, self.ptc_since) {
            (true, None) => self.ptc_since = Some(o.time),
            (false, Some(t)) => {
                self.ptc_since = None;
                out.push(Check::new(
                    "ptc_warning",
                    Facts::new().number("time_to_reduce_speed", o.time - t),
                ));
            }
            _ => {}
        }
        for e in o.events {
            if let Event::EmergencyVehicle { yielded } = e {
                out.push(Check::new(
                    "emergency_vehicle_near",
                    Facts::new()
                        .bool("stopped_clear_of_intersection", *yielded)
                        .tag("gated_crossing", o.around.crossing.map(|c| c.gated)),
                ));
            }
        }
        out
    }

    fn doors(
        &mut self,
        o: &Observation<'_>,
        job: Job<'_>,
        scene: RailScene,
        speed: f64,
        out: &mut Vec<Check>,
    ) {
        let open: Vec<bool> = o.vehicle.doors.iter().map(|&d| d > 0.1).collect();
        let opened = |i: usize| open[i] && !self.doors_open.get(i).copied().unwrap_or(false);
        let mut correct = None;
        for i in (0..open.len()).filter(|&i| opened(i)) {
            let right = job.vehicle.doors_right.get(i).copied().unwrap_or(true);
            let ok = match scene.platform {
                Some(PlatformSide::Both) => true,
                Some(PlatformSide::Right) => right,
                Some(PlatformSide::Left) => !right,
                None => false,
            };
            correct = Some(correct.unwrap_or(true) && ok);
        }
        if let Some(ok) = correct {
            // Without any platform nearby, the game may not know the side.
            let side = (scene.platform.is_some() || !job.at_stop).then_some(ok);
            out.push(Check::new(
                "doors_opened",
                Facts::new()
                    .bool("train_stopped", speed < 0.1)
                    .bool("platform_on_door_side", side),
            ));
        }
        self.doors_open = open;
    }

    fn signals(
        &mut self,
        o: &Observation<'_>,
        job: Job<'_>,
        scene: RailScene,
        speed: f64,
        out: &mut Vec<Check>,
    ) {
        if let Some(peak) = &mut self.bypass {
            *peak = peak.max(speed);
        }
        if let Some((passed, at)) = self.yellow
            && (o.time - passed > 15.0 || speed < 0.9 * at)
        {
            // Restricted speed already counts as reduced.
            let reduced = speed < 0.9 * at || at <= 30.0 * MPH;
            self.yellow = None;
            out.push(Check::new(
                "yellow_signal_passed",
                Facts::new().bool("speed_reduced", reduced),
            ));
        }
        // Holding at a red signal.
        // Before departure, a red signal delays nobody.
        let ready = job.in_service && self.doors_open.iter().all(|open| !open);
        if let Some(r) = self.red.as_mut().filter(|_| !ready) {
            (r.since, r.called) = (o.time, None);
        }
        match scene.signal {
            Some(s)
                if matches!(s.aspect, RailAspect::Stop | RailAspect::Dark)
                    && !s.street
                    && speed < 0.1
                    && ready
                    && f64::from(s.distance) < SIGNAL_RANGE =>
            {
                if self.red.as_ref().is_none_or(|r| r.signal != s.id) {
                    self.red = Some(RedHold {
                        signal: s.id,
                        since: o.time,
                        called: None,
                        explained: o.around.lead.is_some(),
                    });
                    let trigger = if s.aspect == RailAspect::Dark {
                        "signal_dark"
                    } else {
                        "red_signal"
                    };
                    out.push(Check::new(
                        trigger,
                        Facts::new().bool("stopped_before_signal", true),
                    ));
                }
            }
            _ if self.red.is_some() && (speed > 0.5 || scene.signal.is_none()) => {
                if let Some(r) = self.red.take() {
                    let held = o.time - r.since;
                    let call = r.called.map(|t| t - r.since);
                    // Nobody needs to call about a signal which clears within
                    // a minute.
                    if held > 60.0 || call.is_some() {
                        out.push(Check::new(
                            "held_at_red_signal",
                            Facts::new()
                                .number("time_to_call_control", call.unwrap_or(held))
                                .tag("cause_unknown", !r.explained),
                        ));
                    }
                }
            }
            _ => {}
        }
        for e in o.events {
            let Event::RailSignal(s) = e else { continue };
            if let Some(peak) = self.bypass.take() {
                out.push(Check::new(
                    "red_signal_passed",
                    Facts::new()
                        .bool("control_permission", true)
                        .number("speed", peak)
                        .tag("before_next_favorable_signal", true),
                ));
            }
            if s.street {
                out.push(Check::new(
                    "street_intersection",
                    Facts::new().bool("vertical_bar_shown", s.aspect == RailAspect::Clear),
                ));
                continue;
            }
            match s.aspect {
                RailAspect::Approach => self.yellow = Some((o.time, speed)),
                RailAspect::Stop if s.authorized => self.bypass = Some(speed),
                RailAspect::Stop => out.push(Check::new(
                    "red_signal",
                    Facts::new().bool("stopped_before_signal", false),
                )),
                RailAspect::Dark if s.authorized => self.bypass = Some(speed),
                RailAspect::Dark => out.push(Check::new(
                    "signal_dark",
                    Facts::new()
                        .bool("stopped_before_signal", false)
                        .bool("reported_to_control", false),
                )),
                RailAspect::Clear => {}
            }
        }
    }

    fn crossing(
        &mut self,
        o: &Observation<'_>,
        scene: RailScene,
        speed: f64,
        out: &mut Vec<Check>,
    ) {
        let current = o.around.crossing;
        // The vehicle has left the crossing once the next one, or none, is
        // ahead.
        if let Some(log) = &self.crossing
            && log.entered.is_some_and(|t| o.time - t > 5.0)
        {
            let log = self.crossing.take().expect("checked above");
            self.judge_crossing(o, scene, &log, out);
            return;
        }
        let Some(c) = current else {
            if self.crossing.as_ref().is_some_and(|l| l.entered.is_none()) {
                self.crossing = None;
            }
            return;
        };
        let distance = f64::from(c.distance);
        if self.crossing.as_ref().is_none_or(|l| l.id != c.id) {
            if distance <= 0.0 || self.crossing.as_ref().is_some_and(|l| l.entered.is_some()) {
                return;
            }
            self.crossing = Some(CrossingLog {
                id: c.id,
                first_blast: None,
                entered: None,
                warned_before: false,
                speed: 0.0,
                stopped: false,
                gated: c.gated,
                quiet: c.quiet_zone,
            });
        }
        let log = self.crossing.as_mut().expect("set above");
        if log.entered.is_none() {
            if o.controls.horn && distance < 600.0 {
                log.first_blast.get_or_insert((o.time, distance));
            }
            if speed < 0.1 && distance < 60.0 {
                log.stopped = true;
            }
            log.warned_before = c.warning_active;
            log.speed = speed;
            if distance <= 0.0 {
                log.entered = Some(o.time);
            }
        }
    }

    fn judge_crossing(
        &self,
        o: &Observation<'_>,
        scene: RailScene,
        log: &CrossingLog,
        out: &mut Vec<Check>,
    ) {
        let Some(entered) = log.entered.filter(|_| log.gated) else {
            return;
        };
        let signal = self.crossing_signal();
        let last_inside = self
            .blasts
            .last()
            .is_some_and(|b| b.0 + b.1 >= entered - 0.5);
        if !log.warned_before {
            out.push(Check::new(
                "crossing_warning_failed",
                Facts::new()
                    .bool("stopped_before_crossing", log.stopped)
                    .bool("horn_long_long_short_long", signal)
                    .number("speed", log.speed)
                    // The simulation posts no flaggers.
                    .tag("not_flagged", true),
            ));
        }
        let fast = log.speed > 60.0 * MPH;
        out.push(Check::new(
            "gated_crossing",
            Facts::new()
                .bool("gates_down_before_entry", log.warned_before)
                .bool("horn_long_long_short_long", signal)
                .bool("last_blast_in_crossing", last_inside)
                .number(
                    "horn_lead_time",
                    log.first_blast.map_or(0.0, |(t, _)| entered - t),
                )
                .number(
                    "horn_lead_distance",
                    log.first_blast.map_or(0.0, |(_, d)| d),
                )
                .tag("quiet_zone", log.quiet)
                .tag("speed_over_60", fast)
                .tag("speed_60_or_less", !fast),
        ));
        if log.quiet == Some(true) {
            out.push(Check::new(
                "quiet_zone_crossing",
                Facts::new()
                    .bool("horn_sounded", log.first_blast.is_some())
                    .tag(
                        "no_hazard",
                        o.time >= self.hazard_until && log.warned_before,
                    )
                    .tag("train_control_working", scene.train_control_active),
            ));
        }
    }

    pub fn continuous(&self, o: &Observation<'_>) -> Vec<(&'static str, Facts)> {
        let speed = f64::from(o.vehicle.speed).abs();
        let scene = o.around.rail.unwrap_or_default();
        let riding = o.cabin.aboard > 0;
        let limit = o.around.speed_limit.map(f64::from);
        let emergency =
            o.time < self.hazard_until || o.controls.emergency_brake || scene.penalty_braking;
        let at = |v: f64| {
            Facts::new()
                .number("speed", v)
                .tag("on_curve", scene.on_curve)
        };
        let mut out = vec![(
            "continuous",
            Facts::new()
                .bool("phone_in_use", o.cabin.phone_in_use)
                .tag("in_driver_seat", o.cabin.in_seat)
                .number("speed", speed)
                .number("speed_over_limit", limit.map(|l| speed - l))
                .number(
                    "longitudinal_accel",
                    riding.then_some(f64::from(o.ride.longitudinal.abs())),
                )
                .number("jerk", riding.then_some(f64::from(o.ride.jerk.abs())))
                .tag("emergency", emergency),
        )];
        match scene.track {
            Track::Main => {}
            Track::Downtown => out.push(("downtown_track", at(speed))),
            Track::Crossover => out.push(("crossover", at(speed))),
            Track::Auxiliary => out.push((
                "auxiliary_track",
                at(speed).tag("no_other_limit_posted", limit.is_none()),
            )),
            Track::Yard => out.push(("yard_track", at(speed))),
        }
        if scene.restricted {
            out.push(("restricted_speed_in_effect", at(speed)));
        }
        if speed > 0.3 {
            let street = scene.track == Track::Downtown;
            out.push((
                "train_moving",
                Facts::new()
                    .bool("deadman_held", o.controls.deadman_held)
                    .bool("headlights_on", o.controls.headlights)
                    .bool(
                        "low_beams_on",
                        o.controls.headlights && !o.controls.high_beams,
                    )
                    .bool("interior_lights_on", o.controls.interior_lights)
                    .tag("night", o.around.full_daylight.map(|d| !d))
                    .tag("on_street", street),
            ));
        }
        out
    }
}

/// Facts about a station stop, from where the train stands.
pub(crate) fn berth(scene: RailScene) -> Facts {
    Facts::new()
        .number(
            "front_door_to_high_block_offset",
            scene.berth_offset.map(|b| f64::from(b.abs())),
        )
        .bool("stopped_at_station", true)
}
