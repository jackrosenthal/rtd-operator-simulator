//! What riders do from one step to the next.

use std::collections::VecDeque;
use std::f64::consts::PI;

use glam::{DVec3, Vec3};
use rand::RngExt;

use crate::activity::{Activity, ActivityKind, Place};
use crate::baggage::{Bag, BagPlace};
use crate::character::SituationKind;
use crate::crowding::{Fullness, PassUp, protected};
use crate::event::*;
use crate::interior::{BikeStorage, RACK_TRAYS, SeatKind};
use crate::mind::{Cause, Emotion};
use crate::person::*;
use crate::speech::Act;
use crate::trip::axes;
use crate::world::{Phase, VehicleInput, World, advance, hour_of};
use crate::{Rider, RiderId, VehicleId};

type Line = Vec<(f64, RiderId)>;

/// Who stands at each door, in order.
#[derive(Default)]
pub(crate) struct DoorQueue {
    off: Line,
    on: Line,
}

/// Indexed by cabin, car, and door.
pub(crate) type Queues = Vec<Vec<Vec<DoorQueue>>>;

/// Accelerations in m/s² below which nobody loses balance.
const NOTICEABLE: f32 = 1.8;
/// Meters short of the sign from which the stop is still served at the sign.
const AT_SIGN: f32 = 6.0;
/// Seconds over which one maneuver's peak is measured.
const SHOCK_WINDOW: f64 = 0.7;
/// Boarding slows once the vehicle is about this full.
const CROWDED: f32 = 0.85;
/// Meters per second of a wheelchair lift.  49 CFR 38.23 allows 6 inches.
const LIFT_SPEED: f32 = 0.12;

/// Seconds at the door of the last stop after which others lift a rider down who
/// cannot get off a train.
const LIFTED: f64 = 180.0;

/// Share of the usual pace on ramps and through doors.
const UP_AND_DOWN: f32 = 0.8;

/// Meters which a person with a bike on the right keeps to the left in a door.
const BIKE_ASIDE: f32 = 0.23;
/// Meters from the doorsill, outside and inside, where a person turns with a
/// bike, clear of the open leaves.
const BIKE_TURNS: [f32; 2] = [1.7, 0.95];
/// Share of the usual pace with a bike in a door.
const WITH_BIKE: f32 = 0.55;

/// A lift carries a rider between these points.
fn upright(from: DVec3, to: DVec3) -> bool {
    let way = to - from;
    way.truncate().length() < 0.01 && way.z.abs() > 0.001
}

impl World {
    pub(crate) fn roll(&mut self, i: usize, p: f32) -> bool {
        self.riders[i].plan.rng.random::<f32>() < p
    }

    pub(crate) fn position(&self, i: usize) -> DVec3 {
        match self.riders[i].place {
            Place::Ground { pos, .. } => pos,
            Place::Aboard { pos, .. } => pos.as_dvec3(),
        }
    }

    // ---- Vehicles ----

    pub(crate) fn update_vehicle(&mut self, v: &VehicleInput, dt: f32) {
        let clock = self.clock;
        let Some(c) = self.cabin_index(Some(v.id)) else {
            return;
        };
        let cabin = &mut self.cabins[c];
        cabin.states = v.cars.to_vec();
        cabin.motion = v.motion;
        cabin.temperature = v.cabin_temperature;
        cabin.dist = v.dist;
        cabin.speed = v.cars.first().map_or(0.0, |s| s.speed.abs());
        cabin.roughness *= 0.5_f32.powf(dt / 150.0);
        cabin.wet_floor *= 0.5_f32.powf(dt / 900.0);
        if cabin.speed < 1.0 {
            cabin.smooth_since += f64::from(dt);
        }

        let slack = if cabin.bus() { 25.0 } else { 40.0 };
        let next = cabin.plan.stops.get(cabin.next_stop).map(|s| s.dist);
        if cabin.berthed.is_none()
            && cabin.speed < 0.25
            && next.is_some_and(|d| (d - v.dist).abs() <= slack)
        {
            cabin.berthed = Some(cabin.next_stop);
            cabin.stopped_at = clock;
        }
        if cabin.berthed.is_some() && !cabin.served && cabin.any_door_open() {
            cabin.served = true;
            cabin.stop_requested = false;
            cabin.stopped_at = clock;
        }
        let expected = match cabin.berthed {
            Some(b) => {
                let s = &cabin.plan.stops[b];
                clock.clamp(
                    f64::from(s.arrival.0),
                    f64::from(s.departure.0.max(s.arrival.0)),
                )
            }
            None => cabin.plan.scheduled_at(v.dist),
        };
        cabin.delay = (clock - expected) as f32;

        let gone = match cabin.berthed {
            Some(b) if cabin.speed > 0.8 => {
                cabin.berthed = None;
                // A bus short of the sign may yet stop there.
                let short = cabin.bus() && cabin.plan.stops[b].dist - v.dist > AT_SIGN;
                (cabin.served && !short).then_some(b)
            }
            // Served from short of the sign, and now past the sign.
            None if cabin.served => next.filter(|d| v.dist > *d).map(|_| cabin.next_stop),
            _ => next.filter(|d| v.dist > d + slack).map(|_| cabin.next_stop),
        };
        if let Some(stop) = gone {
            self.depart(c, stop);
        }
        self.watch_motion(c);
        self.automatic_driver_talk(c);
        self.move_platform(c, v.lift_ground, dt);
    }

    /// The operator sends the platform of a lift to whoever needs it next.
    fn move_platform(&mut self, c: usize, ground: f32, dt: f32) {
        self.cabins[c].lift_ground = ground;
        let cabin = &self.cabins[c];
        let Some(door) = cabin.lift_door() else {
            return;
        };
        let floor = cabin.cars[0].doors[door].sill.z;
        let rest = cabin.rest();
        let ramp = cabin.states.first().map_or(0.0, |s| s.ramp);
        if ramp < 0.02 {
            self.cabins[c].platform = rest;
            return;
        }
        let of_cabin = |r: &&Rider| r.journey.vehicle == Some(cabin.id) && r.person.wheeled();
        let rides = |r: &Rider| matches!(r.activity.kind, ActivityKind::TravelRamp { .. });
        if ramp < 0.95 || self.riders.iter().filter(of_cabin).any(rides) {
            return;
        }
        let leaves = |r: &Rider| r.plan.phase == Phase::AtDoor && cabin.stands_for(r);
        let boards = |r: &Rider| r.plan.phase == Phase::ToVehicle && !r.plan.turned_away;
        let goal = if self.riders.iter().filter(of_cabin).any(leaves) {
            floor
        } else if self.riders.iter().filter(of_cabin).any(boards) {
            rest
        } else {
            return;
        };
        let way = LIFT_SPEED * dt;
        self.cabins[c].platform += (goal - self.cabins[c].platform).clamp(-way, way);
    }

    fn watch_motion(&mut self, c: usize) {
        let clock = self.clock;
        let cabin = &mut self.cabins[c];
        let m = cabin.motion;
        let (cause, peak) = if m.lateral.abs() > m.longitudinal.abs() {
            (Cause::SharpTurn, m.lateral.abs())
        } else if m.longitudinal < 0.0 {
            (Cause::HardBrake, -m.longitudinal)
        } else {
            (Cause::HardAcceleration, m.longitudinal)
        };
        match &mut cabin.last_shock {
            Some(s) if peak > s.2 => (s.1, s.2) = (cause, peak),
            Some(s) if clock >= s.0 => {
                let (_, cause, peak) = *s;
                cabin.last_shock = None;
                cabin.shock_after = clock + 2.5;
                cabin.smooth_since = clock;
                cabin.roughness += (peak - 1.4).min(3.0) * 0.45;
                self.shake(c, cause, peak);
            }
            None if peak > NOTICEABLE && clock >= cabin.shock_after => {
                cabin.last_shock = Some((clock + SHOCK_WINDOW, cause, peak));
            }
            _ => {}
        }
    }

    /// Every rider reacts to one harsh maneuver.
    fn shake(&mut self, c: usize, cause: Cause, peak: f32) {
        let id = self.cabins[c].id;
        let rough = self.cabins[c].roughness;
        let wet = self.cabins[c].wet_floor;
        let mut fell = Vec::new();
        for i in 0..self.riders.len() {
            let r = &self.riders[i];
            if !matches!(r.place, Place::Aboard { vehicle, .. } if vehicle == id)
                || matches!(r.plan.phase, Phase::Down | Phase::Emergency)
            {
                continue;
            }
            let p = &r.person;
            let settled = r.plan.phase == Phase::Riding;
            let seated = settled && (r.seat.is_some() || p.wheeled());
            // Karekla and Krašna et al.: walking people step or stumble near
            // 1.5 m/s², and people who hold on manage about twice as much.
            let mut limit = if p.wheeled() {
                if r.plan.strapped { 9.0 } else { 3.6 }
            } else if settled && r.seat.is_some() {
                6.5
            } else if settled || r.plan.phase == Phase::AtDoor {
                3.0
            } else {
                1.7
            };
            limit *= match p.age {
                75.. => 0.78,
                65.. => 0.86,
                _ => 1.0,
            };
            if p.mobility != Mobility::Unaided && !p.wheeled() {
                limit *= 0.82;
            }
            if p.pregnant || p.stroller() {
                limit *= 0.92;
            }
            limit *= 1.0 - 0.35 * p.condition.intoxication;
            if !seated {
                limit *= 1.0 - 0.15 * wet;
                if p.look.footwear == Footwear::SkiBoots {
                    limit *= 0.8;
                }
            }
            let excess = peak / limit - 1.0;

            let force = ((peak - NOTICEABLE) / 2.6 + 0.12).clamp(0.05, 1.0);
            let felt = force * if seated { 0.7 } else { 1.1 };
            self.feel(i, cause, Emotion::Afraid, 0.45 * felt);
            self.feel(
                i,
                cause,
                Emotion::Frustrated,
                0.32 * felt + 0.06 * rough.min(2.0),
            );
            if self.riders[i].plan.asleep {
                self.riders[i].plan.asleep = false;
            }
            if self.riders[i].person.stroller() || self.riders[i].person.is_child() {
                self.feel(i, cause, Emotion::Anxious, 0.2 * felt);
            }
            if self.riders[i].person.wheeled() && !self.riders[i].plan.strapped && peak > 2.6 {
                self.feel(i, Cause::NotSecured, Emotion::Afraid, 0.35);
            }
            if excess > 0.35 && self.roll(i, (excess - 0.3) * 0.7) {
                fell.push(i);
                self.fall(i, peak);
            } else if excess > 0.0 && !seated && self.roll(i, 0.25 + excess) {
                self.emit(i, EventKind::Stumbled);
                self.feel(i, Cause::Stumbled, Emotion::Embarrassed, 0.25);
                self.feel(i, Cause::Stumbled, Emotion::Afraid, 0.3);
                if settled {
                    self.set_activity(i, ActivityKind::Stumble, Some(1.4));
                }
                if self.roll(i, 0.35) {
                    self.say(i, Act::Ouch, None);
                }
            } else if settled && peak > 2.4 {
                self.set_activity(i, ActivityKind::Brace, Some(1.2));
            }
            let t = self.riders[i].person.personality;
            let fed_up = self.riders[i].mind.level(Emotion::Frustrated)
                + self.riders[i].mind.level(Emotion::Angry);
            if rough > 2.2
                && !self.riders[i].plan.complained
                && self.riders[i].person.age > 15
                && self.roll(i, 0.10 * t.assertiveness * fed_up)
            {
                self.complain(i, Topic::Driving);
            }
        }
        for f in fell {
            self.notice_fall(f, id);
        }
    }

    fn fall(&mut self, i: usize, peak: f32) {
        let frail = self.riders[i].person.age >= 65;
        let hurt = self.roll(i, if frail { 0.6 } else { 0.3 } * (peak / 5.0).min(1.0));
        let badly = hurt && self.roll(i, if frail { 0.25 } else { 0.06 });
        let injury = match (hurt, badly) {
            (_, true) => Injury::NeedsAmbulance,
            (true, _) => Injury::Bruised,
            _ => Injury::None,
        };
        if let Some(c) = self.cabin_index(self.riders[i].journey.vehicle) {
            self.release_place(i, c);
        }
        self.emit(i, EventKind::Fell { injury });
        self.emit(i, EventKind::AssistanceNeeded(Assistance::AfterFall));
        self.feel(
            i,
            Cause::FellDown,
            Emotion::Hurt,
            if hurt { 0.7 } else { 0.25 },
        );
        self.feel(i, Cause::FellDown, Emotion::Afraid, 0.45);
        self.feel(i, Cause::FellDown, Emotion::Embarrassed, 0.4);
        self.say(i, Act::Ouch, None);
        let r = &mut self.riders[i];
        r.plan.helped = false;
        (r.plan.phase, r.plan.timer) = match injury {
            Injury::None => (Phase::Down, 6.0),
            Injury::Bruised => (Phase::Down, 18.0),
            Injury::NeedsAmbulance => (Phase::Emergency, 0.0),
        };
        r.activity = Activity::new(ActivityKind::Fall, Some(1.2));
    }

    fn notice_fall(&mut self, who: usize, vehicle: VehicleId) {
        let at = self.position(who);
        let car = self.riders[who].plan.car;
        let id = self.riders[who].id;
        let mut asked = false;
        for i in 0..self.riders.len() {
            let r = &self.riders[i];
            let near = matches!(r.place, Place::Aboard { vehicle: v, pos, .. }
                if v == vehicle && (pos.as_dvec3() - at).length() < 5.0);
            if i == who || !near || r.plan.car != car {
                continue;
            }
            self.feel(i, Cause::SawFall, Emotion::Anxious, 0.3);
            let kind = self.riders[i].person.personality.kindness;
            if !asked && !self.riders[i].person.is_child() && self.roll(i, kind * 0.8) {
                asked = true;
                self.say(i, Act::AreYouOkay, Some(Listener::Rider(id)));
            }
        }
    }

    /// The vehicle has left the stop, or passed it.
    fn depart(&mut self, c: usize, stop: usize) {
        let clock = self.clock;
        for i in 0..self.riders.len() {
            let r = &self.riders[i];
            if r.journey.vehicle == Some(self.cabins[c].id) && r.steps_off() {
                self.alight(i, c);
            }
        }
        let cabin = &mut self.cabins[c];
        let served = cabin.served;
        cabin.departed[stop] = Some(clock);
        cabin.next_stop = stop + 1;
        cabin.berthed = None;
        cabin.served = false;
        cabin.stop_requested = false;
        cabin.plate_requested = false;
        cabin.crowd_noted = None;
        cabin.attendant = None;
        cabin.line_waits = false;
        cabin.bags_loaded = false;
        let id = cabin.id;
        self.leave_building(c, stop);
        let cabin = &self.cabins[c];
        let last = cabin.plan.stops.len() - 1;
        let site = cabin.plan.stops[stop].stop;
        let early = f64::from(cabin.plan.stops[stop].departure.0) - clock;
        self.leave_bags_outside(c);
        let mut left = Vec::new();
        for i in 0..self.riders.len() {
            let r = &self.riders[i];
            if r.journey.vehicle != Some(id) {
                continue;
            }
            let below = r.plan.bike_bay.is_some() && r.plan.phase == Phase::UnloadingBike;
            if below || r.plan.phase == Phase::Retrieving {
                self.bags_driven_off(i, c);
                continue;
            }
            match r.place {
                Place::Ground { .. }
                    if r.plan.other_route.is_none()
                        && usize::from(r.journey.origin) == stop
                        && r.journey.boarded.is_none() =>
                {
                    left.push((i, self.reason_left(i, c, served, early)));
                }
                Place::Aboard { .. }
                    if usize::from(r.journey.destination) <= stop
                        && !matches!(r.plan.phase, Phase::Down | Phase::Emergency) =>
                {
                    let ready = r.plan.rang
                        || matches!(
                            r.plan.phase,
                            Phase::ToDoor
                                | Phase::AtDoor
                                | Phase::ReleasingStraps
                                | Phase::UnloadingBike
                        );
                    let fault = if ready {
                        Fault::Operator
                    } else if r.plan.asleep {
                        Fault::Asleep
                    } else {
                        Fault::Distracted
                    };
                    self.riders[i].journey.destination = (stop + 1).min(last) as u16;
                    let r = &mut self.riders[i];
                    r.plan.missed = true;
                    r.plan.asleep = false;
                    r.plan.rang = false;
                    if r.leader.is_some() {
                        continue;
                    }
                    self.emit(i, EventKind::MissedStop { stop: site, fault });
                    match fault {
                        Fault::Operator => {
                            self.feel(i, Cause::StopSkipped, Emotion::Angry, 0.4);
                            self.feel(i, Cause::StopSkipped, Emotion::Frustrated, 0.45);
                            self.say(i, Act::MyStop, None);
                        }
                        Fault::Asleep => {
                            self.feel(i, Cause::MissedStopAsleep, Emotion::Anxious, 0.4);
                            self.feel(i, Cause::MissedStopAsleep, Emotion::Embarrassed, 0.2);
                        }
                        Fault::Distracted => {
                            self.feel(i, Cause::MissedStopDistracted, Emotion::Frustrated, 0.35);
                        }
                    }
                }
                _ => {}
            }
        }
        let fullness = self.fullness(id).unwrap_or(Fullness::Seats);
        let mut pass_up = PassUp {
            stop: site,
            riders: 0,
            protected: 0,
            served,
            fullness,
        };
        for (i, reason) in left {
            use LeftBehind::*;
            if !matches!(reason, LeftEarly | ArrivedLate | BikeRackFull) {
                pass_up.riders += 1;
                pass_up.protected += u16::from(protected(&self.riders[i]));
                if matches!(reason, Full | NoSecurement) {
                    // A party may need more places than are left.
                    pass_up.fullness = Fullness::Full;
                }
            }
            self.left_behind(i, c, stop, reason, early);
        }
        if pass_up.riders > 0 {
            self.pass_ups.push((id, pass_up));
        }
    }

    /// Why the vehicle leaves without somebody at the stop.
    fn reason_left(&self, i: usize, c: usize, served: bool, early: f64) -> LeftBehind {
        let r = &self.riders[i];
        let car = r.plan.car;
        if r.plan.phase == Phase::Arriving || r.plan.late {
            return if early > 60.0 {
                LeftBehind::LeftEarly
            } else {
                LeftBehind::ArrivedLate
            };
        }
        if r.person.bike() && (r.plan.left_behind || r.plan.phase == Phase::LoadingBike) {
            return LeftBehind::BikeRackFull;
        }
        match self.fits(i, c, car) {
            false if r.person.takes_area() => LeftBehind::NoSecurement,
            false => LeftBehind::Full,
            true if served && (r.person.wheeled() || self.goes_by_ramp(i)) => LeftBehind::NoRamp,
            true if self.blocked(c, car) => LeftBehind::AisleBlocked,
            true => LeftBehind::PassedUp,
        }
    }

    fn left_behind(&mut self, i: usize, c: usize, stop: usize, reason: LeftBehind, early: f64) {
        self.leave_bay_line(i, c);
        // Nobody else needs the stand which was meant for this bike.
        if self.riders[i].plan.tray.take().is_some() {
            let id = self.riders[i].id;
            self.cabins[c].bikes.retain(|b| *b != id);
        }
        let site = self.cabins[c].plan.stops[stop].stop;
        let wheeled = self.riders[i].person.wheeled();
        let minutes = (early / 60.0).round().max(1.0) as u16;
        let (cause, anger, frustration) = match reason {
            LeftBehind::LeftEarly => (Cause::BusLeftEarly { minutes }, 0.3, 0.5),
            LeftBehind::ArrivedLate => (Cause::JustMissed, 0.0, 0.45),
            LeftBehind::BikeRackFull => (Cause::BikeRackFull, 0.0, 0.4),
            LeftBehind::NoRamp => (Cause::RampRefused, 0.6, 0.5),
            LeftBehind::NoSecurement => (Cause::SecurementAreaTaken, 0.15, 0.5),
            LeftBehind::Full => (Cause::PassedUp { full: true }, 0.1, 0.45),
            LeftBehind::AisleBlocked => (Cause::PassedUp { full: true }, 0.3, 0.5),
            LeftBehind::PassedUp => (Cause::PassedUp { full: false }, 0.5, 0.5),
        };
        self.emit(i, EventKind::LeftBehind { stop: site, reason });
        self.lose_bags(i, c);
        self.feel(i, cause, Emotion::Angry, anger);
        self.feel(i, cause, Emotion::Frustrated, frustration);
        if wheeled {
            self.feel(i, cause, Emotion::Sad, 0.25);
        }
        if self.riders[i].journey.deadline.is_some() {
            self.feel(i, cause, Emotion::Anxious, 0.35);
        }
        let r = &mut self.riders[i];
        let wait = r.plan.rng.random_range(90.0..300.0);
        r.journey.vehicle = None;
        r.plan.left_behind = true;
        if r.plan.phase != Phase::Arriving {
            r.plan.phase = Phase::Waiting;
            r.plan.path.clear();
            r.activity = Activity::new(ActivityKind::Stand, None);
        }
        r.speed = 0.0;
        // By then a vehicle outside the scene has come.
        r.plan.timer = wait;
    }

    /// The coach left while riders waited at a bay for their bags.
    fn bags_driven_off(&mut self, i: usize, c: usize) {
        self.leave_bay_line(i, c);
        self.lose_bags(i, c);
        self.say(i, Act::WaitForMe, None);
        self.riders[i].journey.vehicle = None;
        self.walk_away(i, 0.0);
    }

    fn lose_bags(&mut self, i: usize, c: usize) {
        if !self.below(i) {
            return;
        }
        self.give_up_bags(i, c);
        self.feel(i, Cause::BagDrivenOff, Emotion::Angry, 0.6);
        self.feel(i, Cause::BagDrivenOff, Emotion::Afraid, 0.4);
    }

    pub(crate) fn queues(&self) -> Queues {
        let mut out: Queues = self
            .cabins
            .iter()
            .map(|c| {
                c.cars
                    .iter()
                    .map(|car| car.doors.iter().map(|_| DoorQueue::default()).collect())
                    .collect()
            })
            .collect();
        for r in &self.riders {
            let on = match r.plan.phase {
                Phase::ToVehicle => true,
                Phase::AtDoor if !r.steps_off() => false,
                _ => continue,
            };
            let Some(c) = self.cabin_index(r.journey.vehicle) else {
                continue;
            };
            let q = &mut out[c][r.plan.car][r.plan.door];
            let line = if on { &mut q.on } else { &mut q.off };
            line.push((r.plan.order, r.id));
        }
        for q in out.iter_mut().flatten().flatten() {
            for line in [&mut q.on, &mut q.off] {
                line.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            }
        }
        out
    }

    // ---- Riders ----

    pub(crate) fn update_rider(&mut self, i: usize, dt: f32, queues: &Queues) {
        let vehicle = self.riders[i].journey.vehicle;
        let c = self.cabin_index(vehicle);
        // Riders far from every vehicle move in steps of a second.
        let mut dt = dt;
        if let Place::Ground { .. } = self.riders[i].place {
            let near = c.is_some_and(|c| {
                let cabin = &self.cabins[c];
                let stop = &cabin.plan.stops[usize::from(self.riders[i].journey.origin)];
                (stop.dist - cabin.dist).abs() < 450.0
            });
            if !near && self.riders[i].plan.phase != Phase::Leaving {
                if !(self.ticks + self.riders[i].id.0).is_multiple_of(10) {
                    return;
                }
                dt *= 10.0;
            }
        }
        self.riders[i].activity.elapsed += dt;
        self.riders[i].plan.timer -= dt;
        if self.clock >= self.riders[i].plan.mind_at {
            self.riders[i].plan.mind_at = self.clock + 1.0;
            self.update_mind(i, c);
        }
        match (self.riders[i].plan.phase, c) {
            (Phase::Leaving, _) => self.leave(i, dt),
            (Phase::Arriving, _) => self.approach_stop(i, c, dt),
            (Phase::Waiting, _) if self.shift(i, dt) => {}
            (Phase::Waiting, _) => self.wait(i, c),
            (Phase::Gone, _) => {}
            (_, None) => self.riders[i].plan.phase = Phase::Leaving,
            (Phase::ToVehicle, Some(c)) => self.queue_up(i, c, dt, queues),
            (Phase::LoadingBike | Phase::UnloadingBike, Some(c)) => self.handle_bike(i, c, dt),
            (Phase::Stowing | Phase::Retrieving, Some(c)) => self.wait_at_bay(i, c, dt),
            (Phase::SteppingIn, Some(c)) => self.step_in(i, c, dt),
            (Phase::Paying, Some(c)) => self.finish_paying(i, c, dt),
            (Phase::AtFarebox, Some(c)) => {
                if self.riders[i].plan.timer <= 0.0 {
                    self.leave_farebox(i, c);
                }
            }
            (Phase::AwaitingTicket, Some(c)) => self.await_ticket(i, c),
            (Phase::ToFarebox, Some(c)) => self.go_to_farebox(i, c, dt),
            (Phase::Riding, Some(c)) if self.return_for_ticket(i, c) => {}
            (Phase::ToPlace, Some(c)) => self.go_to_place(i, c, dt),
            (Phase::ClearingArea, Some(c)) => self.await_area(i, c),
            (Phase::PositioningChair, Some(c)) => self.position_chair(i, c, dt),
            (Phase::AwaitingStraps, Some(c)) => {
                if self.riders[i].plan.timer <= 0.0 || self.cabins[c].speed > 1.0 {
                    self.feel(i, Cause::NotSecured, Emotion::Anxious, 0.4);
                    self.settle(i, c);
                }
            }
            (Phase::Strapping, Some(c)) => {
                if self.riders[i].plan.timer <= 0.0 {
                    self.riders[i].plan.strapped = true;
                    self.feel(i, Cause::SecuredWell, Emotion::Calm, 0.3);
                    self.feel(i, Cause::SecuredWell, Emotion::Grateful, 0.2);
                    self.settle(i, c);
                }
            }
            (Phase::Riding, Some(c)) => self.ride(i, c),
            (Phase::ToDoor, Some(c)) => self.go_to_door(i, c, dt),
            (Phase::AtDoor, Some(c)) => self.stand_at_door(i, c, dt, queues),
            (Phase::ReleasingStraps, Some(c)) => {
                if self.riders[i].plan.timer <= 0.0 {
                    self.riders[i].plan.strapped = false;
                    self.head_for_door(i, c);
                }
            }
            (Phase::Down, Some(c)) => self.lie(i, c),
            (Phase::Emergency, Some(c)) => self.wait_for_care(i, c),
        }
    }

    fn wait_for_care(&mut self, i: usize, c: usize) {
        let r = &self.riders[i];
        if r.activity.kind == ActivityKind::Fall && r.activity.progress() == Some(1.0) {
            self.set_activity(i, ActivityKind::OnFloor, None);
        }
        let plan = &self.riders[i].plan;
        let ready = self.cabins[c].speed < 0.2 && self.cabins[c].any_door_open();
        if !plan.helped || plan.timer > 0.0 || !ready {
            return;
        }
        if !plan.attended {
            // The caller of `World` did not show an ambulance.
            self.paramedics(self.cabins[c].id);
            return;
        }
        if self.riders[i].activity.kind == ActivityKind::OnFloor {
            self.set_activity(i, ActivityKind::GetUp, Some(4.0));
            self.riders[i].plan.timer = 4.0;
            return;
        }
        let vehicle = self.riders[i].journey.vehicle;
        let lead = self.riders[i].leader.unwrap_or(self.riders[i].id);
        for j in 0..self.riders.len() {
            let r = &self.riders[j];
            let comes = r.journey.vehicle == vehicle
                && (r.id == lead || r.leader == Some(lead))
                && matches!(r.plan.phase, Phase::Riding);
            if j == i || comes {
                self.riders[j].plan.missed = true;
                self.head_for_door(j, c);
            }
        }
    }

    /// Moves along the path.  Returns whether the end is reached.
    pub(crate) fn walk(&mut self, i: usize, speed: f32, dt: f32) -> bool {
        let mut pos = self.position(i);
        if let Place::Ground { .. } = self.riders[i].place
            && let Some(&to) = self.riders[i].plan.path.front()
        {
            let way = (self.riders[i].plan.straight != Some(to)).then(|| self.detour(pos, to));
            let plan = &mut self.riders[i].plan;
            match way {
                Some(Some(way)) => way.into_iter().rev().for_each(|p| plan.path.push_front(p)),
                Some(None) => plan.straight = Some(to),
                None => {}
            }
        }
        let r = &mut self.riders[i];
        if let Some(facing) = advance(&mut pos, &mut r.plan.path, speed * dt) {
            r.facing = facing;
        }
        match &mut r.place {
            Place::Ground { pos: p, .. } => *p = pos,
            Place::Aboard { pos: p, .. } => *p = pos.as_vec3(),
        }
        let done = r.plan.path.is_empty();
        r.speed = if done { 0.0 } else { speed };
        done
    }

    /// Walks, or rides a lift where the path goes straight up or down.
    fn travel(&mut self, i: usize, speed: f32, dt: f32) -> bool {
        let r = &self.riders[i];
        let (car, door) = (r.plan.car, r.plan.door);
        let lift = self
            .cabin_index(r.journey.vehicle)
            .filter(|&c| r.person.wheeled() && self.cabins[c].lift(car, door));
        let Some(c) = lift else {
            return self.walk(i, speed, dt);
        };
        let from = self.position(i);
        let mut path = r.plan.path.iter().copied();
        let (next, after) = (path.next(), path.next());
        let rides = next.is_some_and(|to| upright(from, to));
        let mut speed = if rides { LIFT_SPEED } else { speed };
        let turns = next.zip(after).is_some_and(|(a, b)| upright(a, b));
        if let Some(to) = next.filter(|_| rides || turns) {
            // A step ends where the lift starts or stops.
            speed = speed.min((to - from).length() as f32 / dt);
        }
        let done = self.walk(i, speed, dt);
        if rides {
            self.cabins[c].platform = self.position(i).z as f32;
        }
        done
    }

    pub(crate) fn moving(&mut self, i: usize) {
        let kind = if self.riders[i].person.wheeled() {
            ActivityKind::Roll
        } else {
            ActivityKind::Walk
        };
        self.set_activity(i, kind, None);
    }

    fn leave(&mut self, i: usize, dt: f32) {
        let pace = self.riders[i].person.body.pace;
        self.moving(i);
        if self.walk(i, pace, dt) {
            self.riders[i].plan.phase = Phase::Gone;
        }
    }

    /// `heading` has the vehicle on the left.
    pub(crate) fn walk_away(&mut self, i: usize, heading: f64) {
        self.riders[i].plan.rest = None;
        let pos = self.position(i);
        let mut down = self.down_ramp(pos);
        let pos = down.back().copied().unwrap_or(pos);
        let r = &mut self.riders[i];
        let (along, left) = axes(heading);
        let mut side = if r.plan.rng.random::<bool>() {
            1.0
        } else {
            -1.0
        };
        let far = r.plan.rng.random_range(25.0..45.0);
        if r.plan.attended {
            // The ambulance stands behind.
            side = -1.0;
        }
        let curb = (pos.truncate() - left * 1.6).extend(pos.z);
        down.extend([curb, curb + (along * side * far).extend(0.0)]);
        r.plan.phase = Phase::Leaving;
        let path = self.indoors(pos, side * far).unwrap_or(down);
        self.riders[i].plan.path = path;
    }

    fn approach_stop(&mut self, i: usize, c: Option<usize>, dt: f32) {
        let pace = self.riders[i].person.body.pace;
        let p = &self.riders[i].person;
        let able = p.age < 72 && p.mobility == Mobility::Unaided && !p.pregnant && !p.stroller();
        let origin = usize::from(self.riders[i].journey.origin);
        let here = c
            .filter(|_| self.riders[i].plan.other_route.is_none())
            .is_some_and(|c| {
                let cabin = &self.cabins[c];
                let left = cabin.plan.stops[origin].dist - cabin.dist;
                cabin.next_stop == origin
                    && match cabin.berthed {
                        // Nobody runs for a bus that waits for its time.
                        Some(b) => {
                            b == origin
                                && self.clock
                                    > f64::from(cabin.plan.stops[origin].departure.0) - 40.0
                        }
                        None => (0.0..160.0).contains(&left),
                    }
            });
        if here && able {
            self.set_activity(i, ActivityKind::Run, None);
            self.riders[i].plan.ran |= c.is_some_and(|c| self.cabins[c].berthed.is_some());
            if !self.riders[i].plan.shouted
                && c.is_some_and(|c| {
                    self.cabins[c].berthed.is_some() && !self.cabins[c].any_door_open()
                })
            {
                self.riders[i].plan.shouted = true;
                self.say(i, Act::WaitForMe, None);
            }
            self.riders[i].plan.signaled = true;
        } else {
            self.moving(i);
        }
        let speed = if here && able { 3.0 } else { pace };
        if self.walk(i, speed, dt) {
            let shut =
                here && c.is_some_and(|c| self.cabins[c].served && !self.cabins[c].any_door_open());
            let r = &mut self.riders[i];
            r.plan.late = shut;
            r.plan.phase = Phase::Waiting;
            r.activity = Activity::new(ActivityKind::Stand, None);
            // Rail riders tap at the platform.
            if c.is_some_and(|c| !self.cabins[c].bus() && !self.cabins[c].plan.fare_free) {
                self.present_fare(i);
            }
        }
    }

    fn wait(&mut self, i: usize, c: Option<usize>) {
        let Some(c) = c else {
            if self.riders[i].plan.timer <= 0.0 {
                self.walk_away(i, 0.0);
            }
            return;
        };
        let origin = usize::from(self.riders[i].journey.origin);
        let cabin = &self.cabins[c];
        let left = cabin.plan.stops[origin].dist - cabin.dist;
        let coming = cabin.next_stop == origin;
        let other = self.riders[i].plan.other_route.is_some();
        if other {
            let gone = cabin.departed[origin].is_some_and(|t| self.clock - t > 120.0);
            if gone {
                let heading = cabin.plan.stops[origin].heading_beside();
                self.walk_away(i, heading);
            } else if coming && left < 45.0 && cabin.bus() && !self.riders[i].plan.signaled {
                self.riders[i].plan.signaled = true;
                if self.roll(i, 0.5) {
                    self.set_activity(i, ActivityKind::WaveOff, Some(1.5));
                    if self.roll(i, 0.25) {
                        self.say(i, Act::NotMine, None);
                    }
                }
            }
            return;
        }
        if cabin.departed[origin].is_some() {
            // Reached the stop after the vehicle left.
            let early = f64::from(cabin.plan.stops[origin].departure.0)
                - cabin.departed[origin].unwrap_or(self.clock);
            self.riders[i].plan.phase = Phase::Arriving;
            let reason = self.reason_left(i, c, true, early);
            self.left_behind(i, c, origin, reason, early);
            self.riders[i].plan.phase = Phase::Waiting;
            return;
        }
        if !coming {
            return;
        }
        let bus = cabin.bus();
        let speed = cabin.speed;
        if left < 130.0 && !self.riders[i].plan.signaled && (speed > 0.5 || cabin.berthed.is_some())
        {
            self.riders[i].plan.signaled = true;
            if self.riders[i].plan.rest.is_some() {
                self.rise(i);
                return;
            }
            if bus && self.folds_unasked(i) {
                return;
            }
            let blind = matches!(self.riders[i].person.vision, Vision::Blind { .. });
            let eager = 0.3 + 0.5 * self.riders[i].person.personality.assertiveness;
            self.feel(i, Cause::BusInSight, Emotion::Relieved, 0.15);
            if bus
                && speed > 0.5
                && !blind
                && self.riders[i].leader.is_none()
                && self.roll(i, eager)
            {
                self.set_activity(i, ActivityKind::SignalVehicle, Some(4.0));
                let stop = self.cabins[c].plan.stops[origin].stop;
                self.emit(i, EventKind::Signaled { stop });
            } else {
                self.set_activity(i, ActivityKind::LookForVehicle, Some(6.0));
            }
        }
        if self.cabins[c].berthed == Some(origin) && self.finds_bus(i, c, left) {
            self.start_boarding(i, c);
        }
    }

    /// Customers who are blind stay at the sign while the bus stands `left`
    /// meters short, until somebody shows them the way.
    fn finds_bus(&self, i: usize, c: usize, left: f32) -> bool {
        const HELPED: f64 = 45.0;
        let (r, cabin) = (&self.riders[i], &self.cabins[c]);
        !matches!(r.person.vision, Vision::Blind { .. })
            || !cabin.bus()
            || left < AT_SIGN
            || r.leader.is_some()
            || self.riders.iter().any(|o| o.leader == Some(r.id))
            || cabin.served && self.clock - cabin.stopped_at > HELPED
    }

    fn start_boarding(&mut self, i: usize, c: usize) {
        if self.riders[i].plan.left_behind {
            return;
        }
        let since = *self.riders[i].plan.in_line.get_or_insert(self.clock);
        let plan = &self.riders[i].plan;
        let bike = self.riders[i].person.bike() && !plan.bike_loaded && plan.tray.is_none();
        if bike {
            let cabin = &self.cabins[c];
            if cabin.bikes.len() >= cabin.bike_slots() {
                if self.ask_for_bike_bay(i, c) {
                    return;
                }
                self.riders[i].plan.left_behind = true;
                self.feel(i, Cause::BikeRackFull, Emotion::Frustrated, 0.45);
                return;
            }
            let trays = match cabin.cars[0].bikes {
                BikeStorage::FrontRack { .. } if cabin.person_at_bike_rack => return,
                BikeStorage::FrontRack { .. } => RACK_TRAYS.len(),
                BikeStorage::Stands { slots, .. } => slots.into(),
                _ => 0,
            };
            let id = self.riders[i].id;
            if trays > 0 {
                let taken = |t: u8| {
                    let bikes = self.cabins[c].bikes.iter().filter_map(|b| self.index(*b));
                    bikes
                        .into_iter()
                        .any(|k| self.riders[k].plan.tray == Some(t))
                };
                let tray = (0..trays as u8).find(|&t| !taken(t));
                self.riders[i].plan.tray = Some(tray.unwrap_or(0));
                self.cabins[c].bikes.push(id);
            }
            if matches!(self.cabins[c].cars[0].bikes, BikeStorage::FrontRack { .. }) {
                let path = self.way_to_rack(i, c);
                let r = &mut self.riders[i];
                r.plan.path = path;
                r.plan.phase = Phase::LoadingBike;
                r.plan.rest = None;
                r.plan.timer = f32::INFINITY;
                return;
            }
            if trays == 0 {
                self.cabins[c].bikes.push(id);
                self.riders[i].plan.bike_loaded = true;
            }
        }
        if self.head_for_bay(i, c) {
            return;
        }
        let Some((car, door)) = self.boarding_door(i, c) else {
            return;
        };
        let at = self.cabins[c].outside(car, door);
        let away = (at - self.position(i)).length();
        let clock = self.clock;
        let r = &mut self.riders[i];
        r.plan.car = car;
        r.plan.door = door;
        // RTD's policy boards riders with mobility aids first.
        let first = if r.person.wheeled() { 100.0 } else { 0.0 };
        // Bringing a bag to the operator costs nobody a place in line.
        let since = if r.plan.presented { since } else { clock };
        r.plan.order = since + away / f64::from(r.person.body.pace) - first;
        r.plan.phase = Phase::ToVehicle;
        r.plan.path.clear();
        r.plan.rest = None;
        r.plan.timer = 6.0;
    }

    /// Nearest door that riders may enter, among the open ones on trains.
    fn boarding_door(&self, i: usize, c: usize) -> Option<(usize, usize)> {
        let cabin = &self.cabins[c];
        if self.riders[i].person.bike()
            && let Some(door) = cabin.bike_door()
        {
            return Some((0, door));
        }
        if self.riders[i].person.avoids_steps()
            && let Some(door) = cabin.door_at_ramp()
        {
            return Some((0, door));
        }
        let from = self.position(i);
        let wheeled = self.riders[i].person.wheeled();
        let mut best = None;
        for (k, car) in cabin.cars.iter().enumerate() {
            let full = cabin.cars.len() > 1 && !self.fits(i, c, k);
            let accessible = |d: &crate::Doorway| d.ramp || d.level;
            let by_ramp = wheeled && car.doors.iter().any(accessible);
            for (n, d) in car.doors.iter().enumerate() {
                let usable = if by_ramp { accessible(d) } else { d.entrance };
                let at_ramp = cabin.landing(k, n).is_some();
                if !usable || at_ramp || !(cabin.bus() || cabin.door_open(k, n)) {
                    continue;
                }
                let away = (cabin.outside(k, n) - from).length();
                if best.is_none_or(|(b, _)| (full, away) < b) {
                    best = Some(((full, away), (k, n)));
                }
            }
        }
        best.map(|b| b.1)
    }

    fn queue_up(&mut self, i: usize, c: usize, dt: f32, queues: &Queues) {
        let id = self.riders[i].id;
        let (car, door) = (self.riders[i].plan.car, self.riders[i].plan.door);
        let q = &queues[c][car][door];
        let k = q.on.iter().position(|w| w.1 == id).unwrap_or(0);
        let cabin = &self.cabins[c];
        let sill = cabin.cars[car].doors[door].sill;
        let side = sill.y.signum();
        let mut spot = cabin.outside(car, door);
        if k > 0 {
            // The line leaves room for bags beside the bays.
            let (x, out) = match cabin.cars[car].bays.is_empty() {
                true => (-0.7 * k as f32, 1.1),
                false if k == 1 => (0.1, 1.45),
                false => (0.1 - 0.7 * (k - 2) as f32, if k > 4 { 3.6 } else { 2.2 }),
            };
            let p = Vec3::new(sill.x + x, sill.y + side * out, 0.0);
            spot = self.clear_of_solids(cabin.to_world(car, p));
        }
        if self.riders[i].person.wheeled()
            && let Some(foot) = cabin.ramp_foot(car, door)
        {
            // Out of the way of the ramp.
            spot = cabin.to_world(car, foot - Vec3::X * 0.8 * k.min(1) as f32);
        }
        let up = cabin.landing(car, door).map(|_| self.up_ramp(i, c, k));
        if let Some((place, _)) = &up {
            spot = *place;
        }
        let bike = self.pushes_bike(i);
        if bike && k == 0 {
            let at = self.in_door(i, c, true, BIKE_TURNS[0]).with_z(0.0);
            spot = cabin.to_world(car, at);
        }
        // Bikes start square to the door.
        let (near, at_door) = if bike { (0.03, 0.05) } else { (0.35, 0.5) };
        let bus = cabin.bus();
        let away = (spot - self.position(i)).length();
        if away > near {
            let hurry = if away > 15.0 { 1.5 } else { 1.1 };
            let pace = self.riders[i].person.body.pace * hurry;
            let path = &mut self.riders[i].plan.path;
            // The way around a column stays the same while the line stands.
            if path.back().is_none_or(|to| to.distance(spot) > 0.05) {
                *path = up.map_or_else(|| VecDeque::from([spot]), |u| u.1);
            }
            self.moving(i);
            self.walk(i, pace, dt);
        } else if self.riders[i].speed > 0.0 {
            self.riders[i].speed = 0.0;
            self.riders[i].plan.path.clear();
            let heading = self.cabins[c].heading(car, sill.x);
            self.riders[i].facing =
                (heading + f64::from(-side) * std::f64::consts::FRAC_PI_2) as f32;
            self.set_activity(i, ActivityKind::Stand, None);
        }

        let clock = self.clock;
        let p = &self.riders[i].person;
        let wheeled = p.wheeled();
        let cabin = &self.cabins[c];
        let assisted = wheeled || cabin.landing(car, door).is_some();
        let open = cabin.door_open(car, door);
        let ready = cabin.ramp_ready(car, door);
        let ramp = cabin.states.get(car).map_or(0.0, |s| s.ramp);
        let stowed = !cabin.cars[car].doors[door].ramp || ramp < 0.02;
        // The operator opens a lift's door only for a customer who asks.
        let served = open || cabin.lift(car, door) && cabin.any_door_open();
        if served && assisted && !ready && away < 4.0 {
            if !self.riders[i].plan.asked {
                self.riders[i].plan.asked = true;
                self.riders[i].plan.timer = 12.0;
                self.emit(i, EventKind::AssistanceNeeded(Assistance::Ramp));
                self.set_activity(i, ActivityKind::WaitForRamp, None);
                if ramp < 0.02 {
                    self.say(i, Act::RampPlease, None);
                }
            } else if self.riders[i].plan.timer <= 0.0 && ramp < 0.02 {
                self.riders[i].plan.timer = 15.0;
                self.feel(i, Cause::WaitingForRamp, Emotion::Anxious, 0.3);
                self.feel(i, Cause::WaitingForRamp, Emotion::Frustrated, 0.25);
            }
            return;
        }
        if open
            && !wheeled
            && self.riders[i].person.mobility != Mobility::Unaided
            && bus
            && away < 2.0
        {
            let kneeling = self.cabins[c].states[car].kneel > 0.5;
            if !kneeling && !ready && !self.riders[i].plan.asked {
                self.riders[i].plan.asked = true;
                self.emit(i, EventKind::AssistanceNeeded(Assistance::Kneel));
            }
        }

        let clear = q.off.is_empty() && !self.alighting(c, car, door);
        let cabin = &self.cabins[c];
        if !open
            && k == 0
            && away < 1.0
            && cabin.any_door_open()
            && cabin.bike_door() == Some(door)
            && !self.riders[i].plan.asked
            && self.riders[i].plan.timer <= 0.0
        {
            self.riders[i].plan.asked = true;
            self.say(i, Act::BackDoor, None);
        }
        if open && clear && away < 4.0 {
            let fits = self.fits(i, c, car);
            if !fits && self.riders[i].person.takes_area() && !self.riders[i].plan.turned_away {
                self.feel(i, Cause::SecurementAreaTaken, Emotion::Frustrated, 0.4);
            }
            self.riders[i].plan.turned_away = !fits;
            if !fits && self.try_another_car(i, c) {
                return;
            }
        }
        // Somebody waiting for the ramp does not hold up the rest.
        let ahead = q.on[..k].iter().any(|w| {
            self.index(w.1).is_some_and(|j| {
                let o = &self.riders[j];
                (!o.person.wheeled() || ready)
                    && o.plan.phase == Phase::ToVehicle
                    && !o.plan.turned_away
                    && (self.position(j) - self.position(i)).length() < 6.0
            })
        });
        let cabin = &self.cabins[c];
        if away < at_door
            && open
            && !cabin.line_waits
            && clear
            && !ahead
            && !self.riders[i].plan.turned_away
            && (ready || stowed)
            && (!wheeled || cabin.platform_at(car, door, true))
            && cabin.door_free[car][door] <= clock
        {
            if self.blocked(c, car) {
                self.meet_crowd(i, c);
                return;
            }
            if self.minds_stroller(i, c) {
                return;
            }
            self.board(i, c);
        }
    }

    /// Sends a rider who finds a car full to the nearest one with places.
    fn try_another_car(&mut self, i: usize, c: usize) -> bool {
        let Some((car, door)) = self.boarding_door(i, c) else {
            return false;
        };
        let plan = &mut self.riders[i].plan;
        if car == plan.car {
            return false;
        }
        (plan.car, plan.door) = (car, door);
        plan.turned_away = false;
        plan.path.clear();
        plan.order = self.clock;
        true
    }

    /// Riders are on the way to this door to get off.
    fn alighting(&self, c: usize, car: usize, door: usize) -> bool {
        let cabin = &self.cabins[c];
        self.clock - cabin.stopped_at < 12.0
            && self.riders.iter().any(|r| {
                r.journey.vehicle == Some(cabin.id)
                    && r.plan.phase == Phase::ToDoor
                    && (r.plan.car, r.plan.door) == (car, door)
                    && cabin.berthed == Some(usize::from(r.journey.destination))
                    && r.plan.path.len() < 3
            })
    }

    fn free_area(&self, c: usize, car: usize) -> Option<usize> {
        self.cabins[c].areas[car].iter().position(Option::is_none)
    }

    fn crowding(&self, c: usize) -> f32 {
        self.cabins[c].load as f32 / self.cabins[c].capacity().max(1) as f32
    }

    /// Slower than average, e.g., for age or an armful of bags.
    fn slowness(&self, i: usize) -> f32 {
        let p = &self.riders[i].person;
        let mut k = match p.age {
            0..6 => 1.3,
            75.. => 1.5,
            65.. => 1.2,
            _ => 1.0,
        };
        if p.mobility != Mobility::Unaided && !p.wheeled() {
            k *= 1.5;
        }
        if matches!(p.vision, Vision::Blind { .. }) {
            k *= 1.3;
        }
        if p.has(|i| matches!(i, Item::LargeBags { .. } | Item::FoldingCart)) {
            k *= 1.35;
        } else if p.has(|i| matches!(i, Item::GroceryBags { count: 2.. })) {
            k *= 1.15;
        }
        let in_hand = |b: &&Bag| b.place == BagPlace::Hand;
        let load: f32 = self.riders[i]
            .bags
            .iter()
            .filter(in_hand)
            .map(|b| b.mass)
            .sum();
        k *= 1.0 + 0.03 * load.min(20.0);
        k *= match p.look.footwear {
            Footwear::SkiBoots => 1.9,
            Footwear::SnowboardBoots => 1.3,
            _ => 1.0,
        };
        k
    }

    /// Seconds at the farebox, from the marginal boarding times that
    /// `docs/research/passengers.md` collects.
    fn fare_time(&mut self, i: usize) -> f32 {
        let f = self.riders[i].person.fare;
        let extra = self.riders[i].plan.rng.random_range(-0.35..0.35);
        extra
            + match f.media {
                FareMedia::Cash => 3.8 + if self.roll(i, 0.08) { 6.0 } else { 0.0 },
                FareMedia::PaperTicket | FareMedia::TicketBook | FareMedia::Coupon => 2.6,
                FareMedia::None if f.product == FareProduct::Unpaid => 2.2,
                FareMedia::None => 1.5,
                FareMedia::FlashPass => 2.1,
                _ => 2.3 + if self.roll(i, 0.03) { 3.0 } else { 0.0 },
            }
    }

    fn board(&mut self, i: usize, c: usize) {
        let clock = self.clock;
        let (car, door) = (self.riders[i].plan.car, self.riders[i].plan.door);
        let cabin = &self.cabins[c];
        let bus = cabin.bus();
        let sill = cabin.sill(car, door);
        let landing = cabin.landing(car, door);
        let farebox = cabin.cars[car].farebox;
        let pays = bus && farebox.is_some() && !cabin.plan.fare_free;
        let wheeled = self.riders[i].person.wheeled();
        let stroller = self.riders[i].person.stroller();
        let slow = self.slowness(i);
        let mut service = if pays { self.fare_time(i) } else { 1.4 };
        let paying = (service - 0.6).max(0.7);
        self.move_up_at_stands(i, c);
        let stand = self.beside_stand(i, c, 0.0);
        if stand.is_some() {
            // The rider pays later, on the way to a seat.
            service = 2.5;
        }
        service *= slow;
        if self.crowding(c) > CROWDED {
            service *= 1.2;
        }
        let mut step = 1.1 * slow;
        if stroller {
            step += 1.0;
            service += 1.0;
        }
        if wheeled {
            step = 5.5 / self.riders[i].person.body.pace + 1.5;
            if self.cabins[c].lift(car, door) {
                step += (sill.z - self.cabins[c].rest()) / LIFT_SPEED;
            }
            service += step + 2.0;
        }
        self.cabins[c].door_free[car][door] = clock + f64::from(service);
        self.cabins[c].load += 1;
        // Snow melts off boots.
        let boots = self.riders[i].person.look.footwear;
        let snowy = self.env.snowing || self.env.fresh_snow > 1.0;
        let from_slopes = self.riders[i].bags.iter().any(Bag::ski_gear);
        if self.env.temperature < 6.0 && (snowy || from_slopes) {
            let drip = if boots == Footwear::Shoes { 0.02 } else { 0.05 };
            let wet = &mut self.cabins[c].wet_floor;
            *wet += drip * (1.0 - *wet);
        }
        let vehicle = self.cabins[c].id;
        let cabin = &self.cabins[c];
        // At a lift, the operator takes the fare beside the door.
        let inside = farebox
            .filter(|_| cabin.cars[car].doors[door].entrance)
            .unwrap_or(Vec3::new(sill.x, 0.0, sill.z));
        let inside = stand.unwrap_or(inside);
        let foot = cabin.ramp_foot(car, door).filter(|_| wheeled);
        let from = cabin.to_car(car, self.position(i));
        let from = from.with_z(landing.map_or(sill.z, |l| l.z));
        let mut path = match foot {
            Some(_) => cabin.way_up(car, door),
            None => vec![self.in_door(i, c, true, 0.0)],
        };
        if stand.is_some() {
            path.push(self.in_door(i, c, true, -BIKE_TURNS[1]));
        }
        path.push(inside);
        let heading = cabin.heading(car, sill.x) as f32;
        let pace = self.door_pace(i);
        let r = &mut self.riders[i];
        if foot.is_none() {
            let starts = std::iter::once(&from).chain(&path);
            let way: f32 = starts.zip(&path).map(|(a, b)| a.distance(*b)).sum();
            step = step.max(way / pace);
        }
        if stand.is_some() {
            self.cabins[c].door_free[car][door] = clock + f64::from(step);
        }
        r.place = Place::Aboard {
            vehicle,
            car: car as u8,
            pos: foot.unwrap_or(from),
        };
        r.facing -= heading;
        r.journey.boarded = Some(clock);
        r.plan.path = path.iter().map(|p| p.as_dvec3()).collect();
        r.plan.phase = Phase::SteppingIn;
        r.plan.timer = step;
        r.plan.spot_at = f64::from(if pays { paying } else { 0.0 });
        r.plan.asked = false;
        r.plan.crowd_noted = false;
        r.plan.wait_mark = 0;
        r.speed = 0.6;
        let kind = if wheeled {
            ActivityKind::TravelRamp { boarding: true }
        } else if landing.is_some() {
            ActivityKind::Walk
        } else {
            ActivityKind::StepUp
        };
        self.set_activity(i, kind, Some(step));
        self.emit(i, EventKind::Boarded { door: door as u8 });
        if stroller && bus {
            let folded = self.riders[i].stroller_folded();
            let needed = self.riders[i].person.needs_stroller_open();
            self.emit(i, EventKind::StrollerBoarded { folded, needed });
        }
        self.on_boarding(i, c);
    }

    fn step_in(&mut self, i: usize, c: usize, dt: f32) {
        let r = &self.riders[i];
        let mut from = self.position(i);
        let (mut left, mut rise) = (0.0, 0.0);
        for &to in &r.plan.path {
            let leg = (to - from).length() as f32;
            if upright(from, to) {
                rise += leg;
            } else {
                left += leg;
            }
            from = to;
        }
        let speed = left / (r.plan.timer - rise / LIFT_SPEED).max(0.1);
        self.travel(i, speed.min(4.0), dt);
        let (car, door) = (self.riders[i].plan.car, self.riders[i].plan.door);
        if !self.cabins[c].door_open(car, door) && !self.riders[i].plan.moved_early {
            self.riders[i].plan.moved_early = true;
            self.feel(i, Cause::DoorsClosedOnMe, Emotion::Afraid, 0.35);
            self.feel(i, Cause::DoorsClosedOnMe, Emotion::Frustrated, 0.35);
        }
        if self.riders[i].plan.timer > 0.0 {
            return;
        }
        if self.beside_stand(i, c, 0.0).is_some() {
            self.riders[i].plan.phase = Phase::LoadingBike;
            self.riders[i].plan.timer = f32::INFINITY;
            return;
        }
        self.pay(i, c);
    }

    /// Pays at the farebox, or looks for a place where nobody pays.
    fn pay(&mut self, i: usize, c: usize) {
        let paying = self.riders[i].plan.spot_at as f32;
        if paying > 0.0 {
            let f = self.riders[i].person.fare;
            let kind = match f.media {
                FareMedia::Cash | FareMedia::TicketBook | FareMedia::Coupon => {
                    ActivityKind::PayCash
                }
                FareMedia::FlashPass => ActivityKind::ShowPass,
                FareMedia::None if f.valid => ActivityKind::Walk,
                FareMedia::None => ActivityKind::SearchForFare,
                media => ActivityKind::Tap { media },
            };
            self.riders[i].plan.phase = Phase::Paying;
            self.riders[i].plan.timer = paying;
            self.set_activity(i, kind, Some(paying));
        } else {
            self.find_place(i, c);
        }
    }

    fn present_fare(&mut self, i: usize) {
        let f = self.riders[i].person.fare;
        let kind = match (f.product, f.media) {
            (FareProduct::Unpaid, _) => EventKind::FareMissing { explained: false },
            (product, FareMedia::FlashPass) => EventKind::PassShown { product },
            (product, FareMedia::Cash) => EventKind::CashInserted {
                cents: f.cash,
                due: f.due(),
                product,
            },
            (product, media @ (FareMedia::TicketBook | FareMedia::Coupon)) => {
                EventKind::TicketInserted { product, media }
            }
            (_, FareMedia::None) => return,
            (product, media) => EventKind::TapAttempt {
                product,
                media,
                valid: f.valid,
            },
        };
        self.emit(i, kind);
    }

    fn finish_paying(&mut self, i: usize, c: usize, dt: f32) {
        self.moved_too_soon(i, c);
        self.walk(i, 0.6, dt);
        if self.riders[i].plan.timer > 0.0 {
            return;
        }
        let f = self.riders[i].person.fare;
        let speaks = !self.riders[i].person.is_child();
        let hold = if f.product == FareProduct::Unpaid {
            let explains = self.roll(i, 0.55);
            self.emit(
                i,
                EventKind::FareMissing {
                    explained: explains,
                },
            );
            if explains {
                // Another operator forgot the ticket.
                let act = if self.roll(i, 0.2) {
                    Act::LastDriverForgot
                } else {
                    Act::NoFare
                };
                self.say(i, act, None);
                self.feel(i, Cause::FareProblem, Emotion::Embarrassed, 0.3);
            }
            explains.then_some(4.0)
        } else {
            self.present_fare(i);
            (!f.valid).then(|| {
                let act = if f.media == FareMedia::Cash {
                    Act::FareShort
                } else {
                    Act::FareNotWorking
                };
                self.say(i, act, None);
                self.feel(i, Cause::FareProblem, Emotion::Embarrassed, 0.3);
                self.feel(i, Cause::FareProblem, Emotion::Frustrated, 0.2);
                4.0
            })
        };
        let hold = hold.or_else(|| {
            if speaks {
                self.ask_on_boarding(i, c)
            } else {
                None
            }
        });
        let (car, door) = (self.riders[i].plan.car, self.riders[i].plan.door);
        if let Some(t) = hold {
            let free = &mut self.cabins[c].door_free[car][door];
            *free = free.max(self.clock + f64::from(t) * 0.8);
            self.riders[i].plan.phase = Phase::AtFarebox;
            self.riders[i].plan.timer = t;
            self.set_activity(i, ActivityKind::TalkToOperator, Some(t));
        } else {
            self.leave_farebox(i, c);
        }
    }

    fn ask_on_boarding(&mut self, i: usize, c: usize) -> Option<f32> {
        let r = &self.riders[i];
        if r.leader.is_some() || !self.cabins[c].bus() {
            return None;
        }
        let p = &r.person;
        let blind = matches!(p.vision, Vision::Blind { .. });
        let lost = p.familiarity < 0.3;
        let stop = self.cabins[c].plan.stops[usize::from(r.journey.destination)].stop;
        let asks = self.rate(i, SituationKind::AsksDirections).min(3.0);
        let leaves_early = r.journey.transfer.as_ref().is_some_and(|t| {
            let due = self.cabins[c].plan.stops[usize::from(r.journey.destination)]
                .arrival
                .0;
            f64::from(due) + f64::from(self.cabins[c].delay) + 60.0 > t.departs
        });
        let (act, q) = if blind && self.roll(i, 0.6) || needs_reminder(self, i) && self.roll(i, 0.4)
        {
            (Act::AskTellMe, Question::TellMeWhen(stop))
        } else if lost && self.roll(i, 0.3 * asks) {
            (Act::AskGoesTo, Question::DoesThisGoTo(stop))
        } else if lost && self.roll(i, 0.12) {
            (Act::AskFare, Question::HowMuch)
        } else if leaves_early && self.roll(i, 0.12) {
            (Act::AskConnection, Question::WhenIsTheConnection)
        } else {
            return None;
        };
        self.riders[i].plan.question = Some((q, self.clock + 12.0));
        self.ask(i, act, None, Some(q));
        Some(3.0)
    }

    /// Walks to a seat, a standing spot, or the securement area.
    pub(crate) fn find_place(&mut self, i: usize, c: usize) {
        if self.riders[i].person.takes_area() {
            let car = self.riders[i].plan.car;
            let Some(k) = self.free_area(c, car) else {
                self.settle(i, c);
                return;
            };
            self.cabins[c].areas[car][k] = Some(self.riders[i].id);
            self.riders[i].securement = Some(k as u8);
            self.riders[i].plan.phase = Phase::ClearingArea;
            self.riders[i].plan.timer = 10.0;
            let sitting = self.in_area(c, car, k);
            if !sitting.is_empty() {
                self.emit(
                    i,
                    EventKind::AssistanceNeeded(Assistance::ClearSecurementArea),
                );
                self.feel(i, Cause::SecurementAreaTaken, Emotion::Anxious, 0.2);
                if self.riders[i].person.personality.assertiveness > 0.45 {
                    self.say(i, Act::AreaPlease, Some(Listener::Everyone));
                }
                for j in sitting {
                    // Most riders move without being asked.
                    let kind = self.riders[j].person.personality.kindness;
                    if self.roll(j, 0.45 + 0.55 * kind) {
                        self.give_way(j, c);
                    }
                }
            }
            return;
        }
        let needy = self.riders[i].person.needs_priority_seat();
        if needy && self.riders[i].plan.promised.is_none() {
            self.offer_seat(i, c);
        }
        let to = self.claim_place(i, c, false);
        self.route_inside(i, c, to);
        self.riders[i].plan.phase = Phase::ToPlace;
        self.moving(i);
    }

    pub(crate) fn in_area(&self, c: usize, car: usize, area: usize) -> Vec<usize> {
        let cabin = &self.cabins[c];
        cabin.cars[car]
            .seats
            .iter()
            .zip(&cabin.seats[car])
            .filter(|(s, _)| s.kind == SeatKind::Flip(area as u8))
            .filter_map(|(_, r)| self.index((*r)?))
            .collect()
    }

    /// Leaves the seat for another place.
    pub(crate) fn give_way(&mut self, i: usize, c: usize) {
        let to = self.claim_place(i, c, false);
        self.route_inside(i, c, to);
        self.riders[i].plan.phase = Phase::ToPlace;
        self.riders[i].plan.asleep = false;
        self.set_activity(i, ActivityKind::GiveUpSeat, None);
    }

    /// Somebody in a priority seat may stand up for rider `i`.
    fn offer_seat(&mut self, i: usize, c: usize) {
        let car = self.riders[i].plan.car;
        let cabin = &self.cabins[c];
        let mut givers = Vec::new();
        for (s, seat) in cabin.cars[car].seats.iter().enumerate() {
            let priority = seat.kind != SeatKind::Regular;
            match cabin.seats[car][s] {
                None if priority => return,
                Some(r) if priority => givers.extend(self.index(r).map(|j| (j, s))),
                _ => {}
            }
        }
        let helps = self.rate(i, SituationKind::RiderHelpsRider);
        for (j, s) in givers {
            let p = &self.riders[j].person;
            let able = !p.needs_priority_seat() && !p.is_older() && !p.is_child() && !p.stroller();
            let sees = !self.riders[j].plan.asleep;
            let chance = helps * p.personality.kindness * (0.5 + 0.5 * p.personality.attention);
            if able && sees && self.riders[j].plan.phase == Phase::Riding && self.roll(j, chance) {
                self.stand_for(j, i, s, c);
                return;
            }
        }
    }

    /// `j` gives seat `s` to `i`.
    pub(crate) fn stand_for(&mut self, j: usize, i: usize, s: usize, c: usize) {
        let (from, to) = (self.riders[j].id, self.riders[i].id);
        if self.roll(j, 0.6) {
            self.say(j, Act::OfferSeat, Some(Listener::Rider(to)));
        }
        self.emit(j, EventKind::SeatGivenTo { rider: to });
        // The giver moves first, and must not take the same seat back.
        self.riders[i].plan.promised = Some((self.riders[i].plan.car, s as u16));
        self.cabins[c].seats[self.riders[j].plan.car][s] = Some(to);
        self.riders[j].seat = None;
        self.give_way(j, c);
        self.cabins[c].seats[self.riders[i].plan.car][s] = None;
        self.feel(j, Cause::GaveSeat, Emotion::Happy, 0.15);
        self.feel(i, Cause::SeatOffered, Emotion::Grateful, 0.4);
        if self.roll(i, 0.8) {
            self.say(i, Act::AcceptSeat, Some(Listener::Rider(from)));
        }
    }

    pub(crate) fn route_inside(&mut self, i: usize, c: usize, to: Vec3) {
        let car = self.riders[i].plan.car;
        let aisle = &self.cabins[c].cars[car].aisle;
        let at = |x: f32| -> DVec3 {
            let k = aisle.windows(2).position(|w| w[0].x >= x && x >= w[1].x);
            let p = match k {
                Some(k) => {
                    let (a, b) = (aisle[k], aisle[k + 1]);
                    a.lerp(b, (a.x - x) / (a.x - b.x).max(0.01))
                }
                None => {
                    let ends = [aisle.first(), aisle.last()];
                    let near = ends
                        .into_iter()
                        .flatten()
                        .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()));
                    near.copied().unwrap_or(to)
                }
            };
            Vec3::new(x, p.y, p.z).as_dvec3()
        };
        let from = self.position(i).x as f32;
        let mut path = VecDeque::from([at(from)]);
        let between: Vec<Vec3> = aisle
            .iter()
            .copied()
            .filter(|p| (p.x > from.min(to.x)) && (p.x < from.max(to.x)))
            .collect();
        if from > to.x {
            path.extend(between.iter().map(|p| p.as_dvec3()));
        } else {
            path.extend(between.iter().rev().map(|p| p.as_dvec3()));
        }
        path.push_back(at(to.x));
        path.push_back(to.as_dvec3());
        self.riders[i].plan.path = path;
    }

    fn aisle_pace(&self, i: usize, c: usize) -> f32 {
        let full = self.crowding(c);
        let boots = match self.riders[i].person.look.footwear {
            Footwear::SkiBoots => 0.6,
            _ => 1.0,
        };
        self.riders[i].person.body.pace * boots * if full > CROWDED { 0.4 } else { 0.68 }
    }

    fn moved_too_soon(&mut self, i: usize, c: usize) {
        if self.cabins[c].speed < 1.2 || self.riders[i].plan.moved_early {
            return;
        }
        self.riders[i].plan.moved_early = true;
        let p = &self.riders[i].person;
        let frail = p.is_older() || p.mobility != Mobility::Unaided || p.pregnant;
        let k = if frail || matches!(p.vision, Vision::Blind { .. }) {
            1.0
        } else {
            0.25
        };
        self.feel(i, Cause::MovedBeforeSettled, Emotion::Afraid, 0.35 * k);
        self.feel(i, Cause::MovedBeforeSettled, Emotion::Frustrated, 0.35 * k);
    }

    fn go_to_place(&mut self, i: usize, c: usize, dt: f32) {
        self.moved_too_soon(i, c);
        let pace = self.aisle_pace(i, c);
        if !self.walk(i, pace, dt) {
            return;
        }
        self.settle(i, c);
        let seated = self.riders[i].seat.is_some();
        if seated {
            self.set_activity(i, ActivityKind::SitDown, Some(1.2));
        }
        self.on_settling(i, c);
    }

    fn await_area(&mut self, i: usize, c: usize) {
        let (car, k) = (
            self.riders[i].plan.car,
            self.riders[i].securement.map_or(0, usize::from),
        );
        let sitting = self.in_area(c, car, k);
        if sitting.is_empty() {
            let pos = self.cabins[c].cars[car].securements[k].pos;
            self.route_inside(i, c, pos);
            self.riders[i].plan.phase = Phase::PositioningChair;
            self.riders[i].plan.timer = f32::INFINITY;
            self.moving(i);
            return;
        }
        if self.riders[i].plan.timer <= 0.0 {
            // The rest get the hint.
            for j in sitting {
                self.give_way(j, c);
            }
            self.feel(i, Cause::HoldingUpTheBus, Emotion::Embarrassed, 0.2);
        }
    }

    fn position_chair(&mut self, i: usize, c: usize, dt: f32) {
        self.moved_too_soon(i, c);
        let pace = self.riders[i].person.body.pace * 0.6;
        if self.riders[i].plan.timer == f32::INFINITY {
            if self.walk(i, pace, dt) {
                let t = match self.riders[i].person.mobility {
                    Mobility::ManualWheelchair => 7.0,
                    Mobility::PowerWheelchair => 9.0,
                    Mobility::Scooter => 12.0,
                    _ => 3.0,
                };
                self.riders[i].plan.timer = t;
                let kind = if self.riders[i].person.wheeled() {
                    ActivityKind::PositionChair
                } else {
                    ActivityKind::Stand
                };
                self.set_activity(i, kind, Some(t));
            }
            return;
        }
        if self.riders[i].plan.timer > 0.0 {
            return;
        }
        // RTD secures nobody on trains.
        let straps = self.riders[i].person.securement == SecurementPreference::Straps;
        if straps && self.cabins[c].bus() {
            self.riders[i].plan.phase = Phase::AwaitingStraps;
            self.riders[i].plan.timer = 45.0;
            self.emit(i, EventKind::AssistanceNeeded(Assistance::Straps));
            self.say(i, Act::StrapsPlease, None);
        } else {
            let wheeled = self.riders[i].person.wheeled();
            if wheeled && self.cabins[c].bus() && self.roll(i, 0.5) {
                self.say(i, Act::NoStraps, None);
            }
            self.settle(i, c);
        }
    }

    /// The rider has arrived in a place, and rides.
    pub(crate) fn settle(&mut self, i: usize, c: usize) {
        let car = self.riders[i].plan.car;
        let interior = &self.cabins[c].cars[car];
        let r = &mut self.riders[i];
        r.plan.phase = Phase::Riding;
        r.plan.path.clear();
        r.speed = 0.0;
        r.plan.spot_at = self.clock;
        let kind = if let Some(k) = r.securement {
            let rear_facing = r.person.securement == SecurementPreference::RearFacing
                && interior.securements[usize::from(k)].rear_facing;
            r.facing = if rear_facing {
                std::f32::consts::PI
            } else {
                0.0
            };
            if !r.person.wheeled() {
                ActivityKind::HoldOn
            } else if r.plan.strapped || rear_facing {
                ActivityKind::RideSecured { rear_facing }
            } else {
                ActivityKind::RideUnsecured
            }
        } else if let Some(s) = r.seat {
            r.facing = interior.seats[usize::from(s)].facing;
            ActivityKind::Sit
        } else {
            if r.standing.is_some() {
                // Toward the windows, or ahead.
                let k = r.person.look.seed % 5;
                let y = match r.place {
                    Place::Aboard { pos, .. } => pos.y,
                    Place::Ground { .. } => 0.0,
                };
                let side = if y < 0.0 { -1.0 } else { 1.0 };
                r.facing = side * [1.3, 1.7, 0.5, -1.2, 1.1][k as usize];
            }
            ActivityKind::HoldOn
        };
        r.activity = Activity::new(kind, None);
    }

    fn ride(&mut self, i: usize, c: usize) {
        let r = &self.riders[i];
        if r.activity.duration.is_some_and(|d| r.activity.elapsed >= d) {
            let phase_time = self.riders[i].plan.spot_at;
            self.settle(i, c);
            self.riders[i].plan.spot_at = phase_time;
        }
        if self.riders[i]
            .plan
            .emergency_at
            .is_some_and(|t| self.clock >= t)
        {
            self.start_emergency(i, c);
            return;
        }
        let cabin = &self.cabins[c];
        let destination = usize::from(self.riders[i].journey.destination);
        let r = &self.riders[i];
        if r.leader.is_some() {
            // Companions follow the rider who decides.
            let follows = r.leader.and_then(|l| self.index(l)).is_none_or(|l| {
                !matches!(self.riders[l].place, Place::Aboard { .. })
                    || matches!(self.riders[l].plan.phase, Phase::ToDoor | Phase::AtDoor)
            });
            if follows && cabin.next_stop >= destination {
                self.head_for_door(i, c);
            }
            return;
        }
        if cabin.next_stop < destination {
            return;
        }
        let berthed = cabin.berthed.is_some_and(|b| b >= destination);
        if r.plan.rang {
            let p = &r.person;
            let careful = p.is_older()
                || p.mobility != Mobility::Unaided
                || p.pregnant
                || matches!(p.vision, Vision::Blind { .. });
            let left = cabin.plan.stops[destination].dist - cabin.dist;
            let early = !careful && left < 90.0 && !r.plan.asked;
            let speed = cabin.speed;
            if berthed && speed < 0.3 {
                self.prepare_to_leave(i, c);
            } else if early && speed > 1.0 {
                self.riders[i].plan.asked = true;
                if self.roll(i, 0.45) {
                    self.head_for_door(i, c);
                }
            }
        }
    }

    /// Whether the rider realizes that the stop is near.  Runs once a second.
    pub(crate) fn watch_for_stop(&mut self, i: usize, c: usize) {
        let cabin = &self.cabins[c];
        let r = &self.riders[i];
        let destination = usize::from(r.journey.destination);
        if r.plan.rang || r.leader.is_some() || cabin.next_stop < destination {
            return;
        }
        let left = cabin.plan.stops[destination].dist - cabin.dist;
        let p = &r.person;
        let ahead = 170.0 + 280.0 * p.personality.worry + if p.wheeled() { 120.0 } else { 0.0 };
        let announced = cabin.announced == Some(destination) && p.hearing != Hearing::Deaf;
        if left > ahead && !announced && !(cabin.berthed.is_some_and(|b| b >= destination)) {
            return;
        }
        let last = destination + 1 == cabin.plan.stops.len();
        let blind = matches!(p.vision, Vision::Blind { .. });
        let missed = r.plan.missed;
        let mut chance = if r.plan.asleep {
            if announced { 0.3 } else { 0.02 }
        } else if announced || missed {
            0.75
        } else if blind {
            0.04 + 0.25 * p.familiarity
        } else {
            (0.08 + 0.5 * p.familiarity) * (0.4 + 0.6 * p.personality.attention)
        };
        if last && cabin.berthed.is_some() {
            chance = if r.plan.asleep { 0.05 } else { 0.9 };
        }
        chance *= 1.0 - 0.5 * p.condition.intoxication;
        if !self.roll(i, chance) {
            return;
        }
        self.riders[i].plan.rang = true;
        self.riders[i].plan.asleep = false;
        self.feel(i, Cause::MyStopSoon, Emotion::Calm, 0.06);
        self.ask_for_plate(i, c);
        // Only a newcomer asks for the end of the line.
        let asks = !last || self.riders[i].person.familiarity < 0.3;
        let cabin = &self.cabins[c];
        let rings = asks && !cabin.serves_every_stop() && !cabin.stop_requested;
        if rings && self.cabins[c].berthed.is_none() {
            self.cabins[c].stop_requested = true;
            self.emit(i, EventKind::StopRequest);
            self.set_activity(i, ActivityKind::PullCord, Some(1.5));
        }
    }

    /// Presses the switch beside the wheelchair area of a car with steps.
    fn ask_for_plate(&mut self, i: usize, c: usize) {
        let (r, cabin) = (&self.riders[i], &mut self.cabins[c]);
        let beside = r.plan.car == 0 && r.securement.is_some() && r.person.avoids_steps();
        if beside && cabin.has_plates() && !cabin.plate_requested {
            cabin.plate_requested = true;
            self.emit(i, EventKind::AssistanceNeeded(Assistance::Plate));
            self.set_activity(i, ActivityKind::PullCord, Some(1.5));
        }
    }

    /// Asks for a night stop, between two stops far apart.  Runs once a second.
    pub(crate) fn ask_off_between_stops(&mut self, i: usize, c: usize) {
        // RTD publishes no count of requests, so the share is an assumption.
        const SHARE: f32 = 0.06;
        /// Seconds until a customer gives up, and rides to the stop.
        const PATIENCE: f64 = 90.0;
        let cabin = &self.cabins[c];
        let r = &self.riders[i];
        let destination = usize::from(r.journey.destination);
        let night = !(5.0..19.0).contains(&hour_of(self.clock));
        if !night
            || !cabin.bus()
            || r.plan.considered
            || r.plan.phase != Phase::Riding
            || r.plan.asleep
            || r.person.wheeled()
            || r.person.is_child()
            || cabin.berthed.is_some()
            || cabin.next_stop != destination
            || destination == 0
            || !self.rides_alone(r.id)
        {
            return;
        }
        let stops = &cabin.plan.stops;
        let gap = stops[destination].dist - stops[destination - 1].dist;
        let left = stops[destination].dist - cabin.dist;
        if gap < 300.0 || !(150.0..0.7 * gap).contains(&left) {
            return;
        }
        self.riders[i].plan.considered = true;
        if !self.roll(i, SHARE) {
            return;
        }
        let id = self.riders[i].id;
        let q = Question::LetMeOffHere;
        let until = self.clock + PATIENCE;
        self.riders[i].plan.question = Some((q, until));
        self.ask(i, Act::AskOffHere, None, Some(q));
        for j in 0..self.riders.len() {
            if self.riders[j].leader == Some(id) || j == i {
                self.riders[j].plan.off_here = Some(until);
                self.go_out_by(j, c, 0);
            }
        }
    }

    fn prepare_to_leave(&mut self, i: usize, c: usize) {
        if self.riders[i].plan.strapped {
            if self.riders[i].plan.helped {
                return;
            }
            self.riders[i].plan.helped = true;
            self.emit(i, EventKind::AssistanceNeeded(Assistance::ReleaseStraps));
            self.say(i, Act::ReleasePlease, None);
            self.riders[i].plan.phase = Phase::ReleasingStraps;
            // Without the operator, riders and neighbors undo the straps.
            self.riders[i].plan.timer = 40.0;
            self.set_activity(i, ActivityKind::RideSecured { rear_facing: false }, None);
            return;
        }
        self.head_for_door(i, c);
    }

    fn head_for_door(&mut self, i: usize, c: usize) {
        if self.riders[i].plan.bike_loaded
            && let Some(stand) = self.beside_stand(i, c, 1.0)
        {
            self.release_place(i, c);
            self.route_inside(i, c, stand);
            let r = &mut self.riders[i];
            r.plan.phase = Phase::UnloadingBike;
            r.plan.timer = f32::INFINITY;
            r.plan.asleep = false;
            r.plan.asked = false;
            self.moving(i);
            return;
        }
        let car = self.riders[i].plan.car;
        let cabin = &self.cabins[c];
        let from = self.position(i).x as f32;
        let p = &self.riders[i].person;
        let ramp = p.wheeled();
        let front = p.bike() || (p.mobility != Mobility::Unaided && !p.wheeled());
        let moving = cabin.berthed.is_none();
        let stop = cabin
            .berthed
            .unwrap_or(self.riders[i].journey.destination.into());
        let high_block =
            car == 0 && (cabin.plan.stops.get(stop)).is_some_and(|s| !s.high_block.is_empty());
        // Both front doors have a plate, and a train between two platforms opens
        // both.
        let at_ramp = cabin.door_at_ramp().filter(|_| car == 0);
        let mut best: Option<(f32, usize)> = None;
        for (n, d) in cabin.cars[car].doors.iter().enumerate() {
            let shut = !cabin.bus() && !moving && cabin.any_door_open() && !cabin.door_open(car, n);
            let plate = high_block && d.plate.is_some();
            if shut || !ramp && cabin.lift(car, n) || plate && !p.avoids_steps() {
                continue;
            }
            let mut cost = (d.sill.x - from).abs();
            if high_block && p.avoids_steps() && at_ramp.map_or(!plate, |a| a != n) {
                cost += 100.0;
            }
            if ramp && !(d.ramp || d.level) {
                cost += 100.0;
            }
            if front && cabin.bus() && n > 0 {
                cost += 6.0;
            }
            // RTD asks riders to leave by the rear door.
            if cabin.bus() && n == 0 {
                cost += 1.5;
            }
            if best.is_none_or(|b| cost < b.0) {
                best = Some((cost, n));
            }
        }
        let door = best.map_or(0, |b| b.1);
        self.go_out_by(i, c, door);
    }

    pub(crate) fn go_out_by(&mut self, i: usize, c: usize, door: usize) {
        let car = self.riders[i].plan.car;
        let sill = self.cabins[c].cars[car].doors[door].sill;
        self.release_place(i, c);
        self.riders[i].plan.door = door;
        if self.pushes_bike(i) {
            let to = self.in_door(i, c, false, -BIKE_TURNS[1]);
            if self.cabins[c].bike_door() == Some(door) {
                self.riders[i].plan.path = VecDeque::from([to.as_dvec3()]);
            } else {
                self.route_inside(i, c, to);
            }
        } else {
            // Beside the steps, until the cover lies there.
            let plate = self.cabins[c].cars[car].doors[door].plate;
            let plate = plate.filter(|_| car == 0 && self.riders[i].person.avoids_steps());
            let to = match plate {
                Some(z) => Vec3::new(sill.x, sill.y * 0.2, z),
                None => Vec3::new(sill.x, sill.y * 0.5, sill.z),
            };
            self.route_inside(i, c, to);
        }
        let r = &mut self.riders[i];
        r.plan.phase = Phase::ToDoor;
        r.plan.strapped = false;
        r.plan.asleep = false;
        self.moving(i);
    }

    fn go_to_door(&mut self, i: usize, c: usize, dt: f32) {
        let pace = self.aisle_pace(i, c)
            * if self.riders[i].person.wheeled() {
                0.8
            } else {
                1.0
            };
        if !self.walk(i, pace, dt) {
            return;
        }
        let r = &mut self.riders[i];
        r.plan.phase = Phase::AtDoor;
        r.plan.order = self.clock;
        r.plan.timer = 5.0;
        r.plan.asked = false;
        r.activity = Activity::new(ActivityKind::WaitAtDoor, None);
        if self.crowding(c) > CROWDED && self.roll(i, 0.4) {
            self.say(i, Act::Excuse, None);
        }
    }

    fn stand_at_door(&mut self, i: usize, c: usize, dt: f32, queues: &Queues) {
        let clock = self.clock;
        if !self.riders[i].plan.path.is_empty() {
            let pace = self.door_pace(i);
            if self.travel(i, pace, dt) {
                self.alight(i, c);
                let r = &mut self.riders[i];
                if r.plan.phase == Phase::Leaving {
                    r.speed = pace;
                }
            }
            return;
        }
        let id = self.riders[i].id;
        let (car, door) = (self.riders[i].plan.car, self.riders[i].plan.door);
        let cabin = &self.cabins[c];
        let plan = &self.riders[i].plan;
        if !cabin.stands_for(&self.riders[i]) {
            self.riders[i].plan.timer = 5.0;
            return;
        }
        let wheeled = self.riders[i].person.wheeled();
        let landing = cabin.landing(car, door);
        let by_ramp = self.riders[i].person.avoids_steps();
        let elsewhere = car == 0 && cabin.door_at_ramp().is_some_and(|d| d != door);
        if landing.is_some() && !by_ramp || elsewhere && by_ramp {
            self.head_for_door(i, c);
            return;
        }
        let ends = cabin
            .berthed
            .is_some_and(|b| b + 1 == cabin.plan.stops.len());
        if ends && !cabin.bus() && clock - plan.order > LIFTED && !plan.lifted {
            let stop = cabin.plan.stops.last().map(|s| s.stop);
            tracing::warn!(?stop, car, door, "a rider had to be lifted off a train");
            self.riders[i].plan.lifted = true;
        }
        let plan = &self.riders[i].plan;
        let assisted = wheeled || landing.is_some();
        let asks = wheeled && !plan.attended && cabin.lift(car, door) && cabin.any_door_open();
        if cabin.door_open(car, door) || asks {
            let ready = cabin.ramp_ready(car, door);
            let ramp = cabin.states[car].ramp;
            // Paramedics carry a wheelchair down without the ramp.
            if assisted && !ready && !plan.attended && !plan.lifted {
                if !self.riders[i].plan.asked {
                    self.riders[i].plan.asked = true;
                    self.emit(i, EventKind::AssistanceNeeded(Assistance::Ramp));
                    self.set_activity(i, ActivityKind::WaitForRamp, None);
                }
                return;
            }
            if wheeled && ready && !cabin.platform_at(car, door, false) {
                return;
            }
            let q = &queues[c][car][door].off;
            let first = q.iter().find(|w| {
                self.index(w.1).is_some_and(|j| {
                    let r = &self.riders[j];
                    let steps = landing.is_none() && !r.person.wheeled();
                    let able = ready || r.plan.attended || r.plan.lifted || steps;
                    // Some stand up early for the next stop.
                    able && cabin.stands_for(r)
                })
            });
            let ramp_still = ready || !cabin.cars[car].doors[door].ramp || ramp < 0.02;
            if first.is_some_and(|w| w.1 == id) && cabin.door_free[car][door] <= clock && ramp_still
            {
                if let Some(landing) = landing.filter(|_| ready) {
                    let sill = self.cabins[c].sill(car, door);
                    let path = [sill, landing].map(|p| p.as_dvec3());
                    self.riders[i].plan.path = path.into();
                    if wheeled {
                        let kind = ActivityKind::TravelRamp { boarding: false };
                        self.set_activity(i, kind, None);
                    } else {
                        self.moving(i);
                    }
                    self.cabins[c].door_free[car][door] = clock + 6.0;
                    return;
                }
                let foot = self.cabins[c]
                    .ramp_foot(car, door)
                    .filter(|_| wheeled && ready);
                if let Some(foot) = foot {
                    let mut path = self.cabins[c].way_up(car, door);
                    path.reverse();
                    path.push(foot);
                    let r = &mut self.riders[i];
                    r.plan.path = path.iter().map(|p| p.as_dvec3()).collect();
                    let kind = ActivityKind::TravelRamp { boarding: false };
                    self.set_activity(i, kind, None);
                    self.cabins[c].door_free[car][door] = clock + 6.0;
                    return;
                }
                if wheeled {
                    self.alight(i, c);
                } else {
                    self.step_off(i, c);
                }
            }
        } else if !cabin.bus() && cabin.any_door_open() {
            // The platform is at the other side.
            self.head_for_door(i, c);
        } else if cabin.bus() && self.riders[i].plan.timer <= 0.0 && cabin.any_door_open() {
            if !self.riders[i].plan.shouted {
                self.riders[i].plan.shouted = true;
                self.riders[i].plan.timer = 7.0;
                self.feel(i, Cause::DoorNotOpened, Emotion::Frustrated, 0.2);
                self.say(i, Act::BackDoor, None);
            } else {
                let cabin = &self.cabins[c];
                let open = (0..cabin.cars[car].doors.len())
                    .find(|&d| cabin.door_open(car, d) && (wheeled || !cabin.lift(car, d)));
                if let Some(d) = open {
                    self.riders[i].plan.shouted = false;
                    self.go_out_by(i, c, d);
                }
            }
        }
    }

    fn pushes_bike(&self, i: usize) -> bool {
        self.riders[i].person.bike() && !self.riders[i].plan.bike_loaded
    }

    fn door_pace(&self, i: usize) -> f32 {
        let share = if self.pushes_bike(i) {
            WITH_BIKE
        } else {
            UP_AND_DOWN
        };
        share * self.riders[i].person.body.pace
    }

    /// In body axes, the way of a rider on foot through the door, `out` meters
    /// outside of the sill.
    fn in_door(&self, i: usize, c: usize, inward: bool, out: f32) -> Vec3 {
        let plan = &self.riders[i].plan;
        let sill = self.cabins[c].sill(plan.car, plan.door);
        let side = sill.y.signum();
        let at = sill + Vec3::Y * side * out;
        if !self.pushes_bike(i) {
            return at;
        }
        let ahead = if inward { -side } else { side };
        at - Vec3::X * ahead * BIKE_ASIDE
    }

    fn step_off(&mut self, i: usize, c: usize) {
        let (car, door) = (self.riders[i].plan.car, self.riders[i].plan.door);
        let time = self.time_to_alight(i, c);
        let sill = self.in_door(i, c, false, 0.0);
        let out = if self.pushes_bike(i) {
            self.in_door(i, c, false, BIKE_TURNS[0])
        } else {
            self.cabins[c].beside(car, door)
        };
        self.cabins[c].door_free[car][door] = self.clock + f64::from(time);
        let path = [sill, out];
        self.riders[i].plan.path = path.map(|p| p.as_dvec3()).into();
        self.set_activity(i, ActivityKind::StepOff, Some(time));
    }

    /// Seconds until the next rider can follow.
    fn time_to_alight(&self, i: usize, c: usize) -> f32 {
        let door = self.riders[i].plan.door;
        let bus = self.cabins[c].bus();
        let mut time = if bus && door > 0 { 0.95 } else { 1.3 } * self.slowness(i);
        if self.crowding(c) > CROWDED {
            time *= 1.2;
        }
        let r = &self.riders[i];
        if r.person.stroller() {
            time += 1.0;
        }
        if self.pushes_bike(i) {
            time += 2.0;
        }
        if self.riders[i].person.wheeled() {
            time = 4.5 / self.riders[i].person.body.pace + 2.0;
        }
        time
    }

    fn alight(&mut self, i: usize, c: usize) {
        let (car, door) = (self.riders[i].plan.car, self.riders[i].plan.door);
        let wheeled = self.riders[i].person.wheeled();
        let time = self.time_to_alight(i, c);
        if wheeled {
            self.cabins[c].door_free[car][door] = self.clock + f64::from(time);
        }
        self.cabins[c].load -= 1;
        let cabin = &self.cabins[c];
        let ready = cabin.ramp_ready(car, door);
        let landing = cabin.landing(car, door).filter(|_| ready);
        let foot = cabin.ramp_foot(car, door).filter(|_| wheeled);
        let foot = landing.or(foot);
        let out = match foot {
            Some(foot) => cabin.to_world(car, foot),
            None if self.pushes_bike(i) => {
                let at = self.in_door(i, c, false, BIKE_TURNS[0]).with_z(0.0);
                cabin.to_world(car, at)
            }
            None => cabin.outside(car, door),
        };
        let berth = cabin.berthed;
        let site = berth.map(|b| cabin.plan.stops[b].stop);
        let sill = cabin.cars[car].doors[door].sill;
        let heading = cabin.heading(car, sill.x);
        self.riders[i].plan.off_here = None;
        self.riders[i].plan.question = None;
        self.on_alighting(i, c);
        self.emit(
            i,
            EventKind::Alighted {
                stop: site,
                door: door as u8,
            },
        );
        if self.riders[i].plan.attended {
            self.emit(i, EventKind::LeftForCare);
        }
        self.riders[i].place = Place::Ground {
            stop: site,
            pos: out,
        };
        self.riders[i].facing += heading as f32;
        let kind = if wheeled {
            ActivityKind::TravelRamp { boarding: false }
        } else {
            ActivityKind::StepOff
        };
        if foot.is_some() {
            self.moving(i);
        } else {
            self.set_activity(i, kind, Some(time));
        }
        let rack = matches!(self.cabins[c].cars[0].bikes, BikeStorage::FrontRack { .. });
        if self.riders[i].plan.bike_loaded {
            if let Some(bay) = self.riders[i].plan.bike_bay {
                self.wait_with_bike(i, c, bay, Phase::UnloadingBike);
                return;
            }
            if rack {
                let path = self.way_to_rack(i, c);
                let r = &mut self.riders[i];
                r.plan.path = path;
                r.plan.phase = Phase::UnloadingBike;
                r.plan.timer = f32::INFINITY;
                self.say(i, Act::BikeOff, None);
                return;
            }
        }
        // Whoever leaves in an emergency takes the bike along, too.
        let id = self.riders[i].id;
        self.riders[i].plan.tray = None;
        self.cabins[c].bikes.retain(|b| *b != id);
        if self.fetch_from_bay(i, c) {
            return;
        }
        let back = if sill.y > 0.0 { PI } else { 0.0 };
        self.walk_away(i, heading + back);
        self.riders[i].journey.vehicle = None;
    }

    /// Around the corner of the bus, to a step in front of the outermost bike
    /// on the rack.
    fn way_to_rack(&self, i: usize, c: usize) -> VecDeque<DVec3> {
        let cabin = &self.cabins[c];
        let bikes = cabin.bikes.iter().filter_map(|b| self.index(*b));
        let trays = bikes.filter_map(|k| self.riders[k].plan.tray);
        let tray = trays.chain(self.riders[i].plan.tray).max().unwrap_or(0);
        let x = RACK_TRAYS[usize::from(tray)] + 0.72;
        [-1.9, 0.0]
            .map(|y| cabin.to_world(0, Vec3::new(x, y, 0.0)))
            .into()
    }

    /// Puts a bike on the front rack, or takes one off.
    fn handle_bike(&mut self, i: usize, c: usize, dt: f32) {
        if let Some(bay) = self.riders[i].plan.bike_bay {
            self.handle_bike_below(i, c, bay.into(), dt);
            return;
        }
        if self.cabins[c].bike_door().is_some() {
            self.handle_bike_inside(i, c, dt);
            return;
        }
        let loading = self.riders[i].plan.phase == Phase::LoadingBike;
        self.cabins[c].person_at_bike_rack = true;
        let done = loading == self.riders[i].plan.bike_loaded;
        if self.riders[i].plan.timer == f32::INFINITY {
            self.moving(i);
            if self.walk(i, 1.5, dt) {
                if done {
                    self.leave_rack(i, c, loading);
                    return;
                }
                self.riders[i].facing =
                    (self.cabins[c].heading(0, 0.0) + std::f64::consts::PI) as f32;
                let t = self.riders[i].plan.rng.random_range(6.0..11.0);
                self.riders[i].plan.timer = t;
                let kind = if loading {
                    ActivityKind::LoadBike
                } else {
                    ActivityKind::UnloadBike
                };
                self.set_activity(i, kind, Some(t));
            }
            return;
        }
        if self.riders[i].plan.timer > 0.0 {
            return;
        }
        self.emit(
            i,
            if loading {
                EventKind::BikeLoaded
            } else {
                EventKind::BikeUnloaded
            },
        );
        let corner = self.way_to_rack(i, c)[0];
        let r = &mut self.riders[i];
        r.plan.bike_loaded = loading;
        r.plan.path = VecDeque::from([corner]);
        r.plan.timer = f32::INFINITY;
        self.moving(i);
    }

    /// Where a rider loads or unloads a bike at a stand inside the bus.  `s` is
    /// as for [`BikeStorage::moved`].
    fn beside_stand(&self, i: usize, c: usize, s: f32) -> Option<Vec3> {
        let plan = &self.riders[i].plan;
        let bikes = self.cabins[c].cars.first()?.bikes;
        bikes.beside(plan.tray?.into(), plan.makes_way, s)
    }

    /// Others with a place for a bike in the vehicle.
    fn others_with_bikes(&self, i: usize, c: usize) -> impl Iterator<Item = usize> {
        let bikes = self.cabins[c].bikes.iter().filter_map(|b| self.index(*b));
        bikes.filter(move |&k| k != i)
    }

    /// The bikes fill the stands from the window, whoever comes first.
    fn move_up_at_stands(&mut self, i: usize, c: usize) {
        if self.cabins[c].bike_door().is_none() || self.riders[i].plan.tray.is_none() {
            return;
        }
        let tray = |k: usize| self.riders[k].plan.tray;
        let outside = |k: &usize| matches!(self.riders[*k].place, Place::Ground { .. });
        let free = self.others_with_bikes(i, c).filter(outside);
        let first = free.min_by_key(|&k| tray(k)).filter(|&k| tray(k) < tray(i));
        if let Some(k) = first {
            let (mine, other) = (tray(i), tray(k));
            self.riders[i].plan.tray = other;
            self.riders[k].plan.tray = mine;
        }
    }

    /// Whether a rider at the stands has to wait for somebody else's bike.  Asks
    /// the owner of a bike in the way to make way.
    fn waits_at_stands(&mut self, i: usize, c: usize) -> bool {
        let mine = &self.riders[i].plan;
        let mut asked = None;
        let mut waits = false;
        for k in self.others_with_bikes(i, c) {
            let r = &self.riders[k];
            let works = matches!(
                r.activity.kind,
                ActivityKind::LoadBike | ActivityKind::UnloadBike
            );
            let blocks = mine.bike_loaded && r.plan.bike_loaded && r.plan.tray > mine.tray;
            // Who made way goes first, once the other bike is out.
            let back = !mine.bike_loaded && r.plan.makes_way;
            waits |= works || blocks || back;
            if blocks && r.plan.phase == Phase::Riding {
                asked = Some(k);
            }
        }
        if mine.makes_way && !mine.bike_loaded {
            let leaves = |r: &Rider| matches!(r.plan.phase, Phase::ToDoor | Phase::AtDoor);
            waits = self.riders.iter().any(|r| {
                r.journey.vehicle == Some(self.cabins[c].id)
                    && matches!(r.place, Place::Aboard { .. })
                    && r.person.bike()
                    && (leaves(r) && !r.plan.bike_loaded || r.plan.phase == Phase::UnloadingBike)
            });
        }
        if let Some(k) = asked {
            self.riders[k].plan.makes_way = !self.cabins[c].stands_for(&self.riders[k]);
            self.head_for_door(k, c);
        }
        waits
    }

    /// Puts a bike in a stand inside the bus, or takes one out while the bus
    /// stands.
    fn handle_bike_inside(&mut self, i: usize, c: usize, dt: f32) {
        let loading = self.riders[i].plan.phase == Phase::LoadingBike;
        let makes_way = self.riders[i].plan.makes_way;
        if self.riders[i].plan.timer == f32::INFINITY {
            let pace = self.aisle_pace(i, c);
            if !self.riders[i].plan.path.is_empty() && !self.walk(i, pace, dt) {
                return;
            }
            if loading && self.riders[i].plan.bike_loaded {
                self.pay(i, c);
                return;
            }
            let cabin = &self.cabins[c];
            let here = cabin.stands_for(&self.riders[i]);
            if cabin.speed > 0.1 || !loading && !here && !makes_way {
                self.set_activity(i, ActivityKind::Stand, None);
                return;
            }
            if self.waits_at_stands(i, c) {
                if !loading {
                    // Behind the door, out of the way.
                    let cabin = &self.cabins[c];
                    let door = cabin.bike_door().unwrap_or(0);
                    let door = cabin.cars[0].doors[door].sill;
                    let to = Vec3::new(door.x - 0.6, 0.0, door.z).as_dvec3();
                    if to.distance(self.position(i)) > 0.05 {
                        self.riders[i].plan.path = VecDeque::from([to]);
                        self.moving(i);
                        return;
                    }
                }
                self.set_activity(i, ActivityKind::Stand, None);
                return;
            }
            if loading && makes_way && here {
                self.leave_with_bike(i, c);
                return;
            }
            let start = if loading { 0.0 } else { 1.0 };
            let to = self.beside_stand(i, c, start).map(|p| p.as_dvec3());
            if let Some(to) = to.filter(|p| p.distance(self.position(i)) > 0.05) {
                self.riders[i].plan.path = VecDeque::from([to]);
                self.moving(i);
                return;
            }
            // The front wheels point to the rear.
            self.riders[i].facing = std::f32::consts::PI;
            let mut t = self.riders[i].plan.rng.random_range(6.0..11.0);
            if makes_way {
                t += 3.0;
            }
            self.riders[i].plan.timer = t;
            let kind = if loading {
                ActivityKind::LoadBike
            } else {
                self.say(i, Act::BikeInside, None);
                ActivityKind::UnloadBike
            };
            self.set_activity(i, kind, Some(t));
            return;
        }
        self.roll_bike(i, c, loading, dt);
        if self.riders[i].plan.timer > 0.0 {
            return;
        }
        self.riders[i].plan.bike_loaded = loading;
        if makes_way {
            if loading {
                self.riders[i].plan.makes_way = false;
                self.find_place(i, c);
            } else {
                // The other bike's place is free from now on.
                let plan = &mut self.riders[i].plan;
                plan.tray = plan.tray.map(|t| t.saturating_sub(1));
                plan.phase = Phase::LoadingBike;
                plan.timer = f32::INFINITY;
                self.set_activity(i, ActivityKind::Stand, None);
            }
            return;
        }
        if !loading {
            self.leave_with_bike(i, c);
            return;
        }
        self.emit(i, EventKind::BikeLoaded);
        let farebox = self.cabins[c].cars[0].farebox;
        if let Some(to) = farebox.filter(|_| self.riders[i].plan.spot_at > 0.0) {
            self.route_inside(i, c, to);
            self.riders[i].plan.timer = f32::INFINITY;
            self.moving(i);
        } else {
            self.find_place(i, c);
        }
    }

    fn leave_with_bike(&mut self, i: usize, c: usize) {
        self.emit(i, EventKind::BikeUnloaded);
        let id = self.riders[i].id;
        self.riders[i].plan.tray = None;
        self.riders[i].plan.makes_way = false;
        self.cabins[c].bikes.retain(|b| *b != id);
        let door = self.cabins[c].bike_door().unwrap_or(0);
        self.go_out_by(i, c, door);
    }

    /// Walks the last steps to a stand with the bike, or backward from there.
    fn roll_bike(&mut self, i: usize, c: usize, loading: bool, dt: f32) {
        let a = &self.riders[i].activity;
        let s = a.duration.map_or(1.0, |t| a.elapsed / t);
        let s = if loading { s } else { 1.0 - s };
        let Some(to) = self.beside_stand(i, c, s) else {
            return;
        };
        let r = &mut self.riders[i];
        let Place::Aboard { pos, .. } = &mut r.place else {
            return;
        };
        r.speed = (pos.x - to.x) / dt;
        *pos = to.with_z(pos.z);
    }

    /// With the rack full, a bike may ride in a coach's bay.
    fn ask_for_bike_bay(&mut self, i: usize, c: usize) -> bool {
        const MOST: usize = 2;
        let cabin = &self.cabins[c];
        let j = &self.riders[i].journey;
        let stop = |s: u16| &cabin.plan.stops[usize::from(s)];
        let ours = self
            .riders
            .iter()
            .filter(|r| r.journey.vehicle == Some(cabin.id));
        if cabin.cars[0].bays.is_empty()
            || stop(j.origin).bays_closed
            || stop(j.destination).bays_closed
            || ours.filter(|r| r.plan.bike_bay.is_some()).count() >= MOST
        {
            return false;
        }
        // The rearmost bay, away from the line at the entrance.
        let bays = cabin.cars[0].bays.iter().enumerate();
        let rear = bays.min_by(|a, b| a.1.sill.x.total_cmp(&b.1.sill.x));
        let bay = rear.map_or(0, |b| b.0) as u8;
        self.feel(i, Cause::BikeRackFull, Emotion::Anxious, 0.15);
        self.wait_with_bike(i, c, bay, Phase::LoadingBike);
        true
    }

    fn wait_with_bike(&mut self, i: usize, c: usize, bay: u8, phase: Phase) {
        let id = self.riders[i].id;
        self.cabins[c].bay_lines[usize::from(bay)]
            .waiting
            .push_back(id);
        let r = &mut self.riders[i];
        r.plan.bike_bay = Some(bay);
        r.plan.phase = phase;
        r.plan.rest = None;
        r.plan.path.clear();
        r.plan.timer = f32::INFINITY;
        r.plan.asked = false;
    }

    /// The rider lays a bike in a bay, or takes one out, once the operator
    /// stands by with the bay open and no bags left to move.
    fn handle_bike_below(&mut self, i: usize, c: usize, bay: usize, dt: f32) {
        let loading = self.riders[i].plan.phase == Phase::LoadingBike;
        if self.riders[i].plan.timer == f32::INFINITY {
            let id = self.riders[i].id;
            let cabin = &self.cabins[c];
            let mut line = cabin.bay_lines[bay].waiting.iter();
            let place = line.position(|w| *w == id).unwrap_or(0);
            let sill = cabin.cars[0].bays[bay].sill;
            let supervised = cabin.attendant.as_ref().is_some_and(|a| !a.busy());
            let ready = place == 0
                && cabin.bay_open(bay)
                && supervised
                && self.next_bag(cabin.id).is_none();
            let (x, out) = if ready {
                (0.0, 1.05)
            } else {
                (-0.7 - 0.65 * place as f32, 2.9)
            };
            let spot = Vec3::new(sill.x + x, sill.y + sill.y.signum() * out, 0.0);
            let spot = self.cabins[c].to_world(0, spot);
            if !self.stand_at(i, c, spot, dt) {
                return;
            }
            if !self.riders[i].plan.asked {
                self.riders[i].plan.asked = true;
                self.say(i, Act::BikeBelow, None);
            }
            if ready {
                let t = self.riders[i].plan.rng.random_range(7.0..12.0);
                self.riders[i].plan.timer = t;
                let kind = if loading {
                    ActivityKind::LoadBike
                } else {
                    ActivityKind::UnloadBike
                };
                self.set_activity(i, kind, Some(t));
            }
            return;
        }
        if self.riders[i].plan.timer > 0.0 {
            return;
        }
        self.leave_bay_line(i, c);
        let r = &mut self.riders[i];
        r.plan.bike_loaded = loading;
        r.plan.asked = false;
        r.plan.timer = 0.0;
        if loading {
            r.plan.phase = Phase::Waiting;
            self.emit(i, EventKind::BikeLoaded);
            return;
        }
        r.plan.bike_bay = None;
        self.emit(i, EventKind::BikeUnloaded);
        if !self.fetch_from_bay(i, c) {
            let heading = self.cabins[c].heading(0, 0.0);
            self.walk_away(i, heading);
            self.riders[i].journey.vehicle = None;
        }
    }

    fn leave_rack(&mut self, i: usize, c: usize, loading: bool) {
        self.cabins[c].person_at_bike_rack = false;
        if loading {
            self.riders[i].plan.phase = Phase::Waiting;
            self.riders[i].plan.timer = 0.0;
        } else {
            let id = self.riders[i].id;
            self.riders[i].plan.tray = None;
            self.cabins[c].bikes.retain(|b| *b != id);
            let heading = self.cabins[c].heading(0, 0.0);
            self.walk_away(i, heading);
            self.riders[i].journey.vehicle = None;
        }
    }

    fn lie(&mut self, i: usize, c: usize) {
        let r = &self.riders[i];
        if r.activity.kind == ActivityKind::Fall && r.activity.progress() == Some(1.0) {
            self.set_activity(i, ActivityKind::OnFloor, None);
        }
        if self.riders[i].plan.timer <= 0.0 {
            self.set_activity(i, ActivityKind::GetUp, Some(2.0));
            self.find_place(i, c);
        }
    }

    pub(crate) fn start_emergency(&mut self, i: usize, c: usize) {
        self.riders[i].plan.phase = Phase::Emergency;
        self.riders[i].plan.emergency_at = None;
        self.riders[i].plan.helped = false;
        self.set_activity(i, ActivityKind::MedicalEmergency, None);
        self.emit(i, EventKind::MedicalEmergency);
        let who = self.riders[i].id;
        let vehicle = self.cabins[c].id;
        let car = self.riders[i].plan.car;
        let mut called = false;
        for j in 0..self.riders.len() {
            let r = &self.riders[j];
            if j == i
                || r.plan.car != car
                || !matches!(r.place, Place::Aboard { vehicle: v, .. } if v == vehicle)
            {
                continue;
            }
            self.feel(j, Cause::MedicalEmergency { who }, Emotion::Afraid, 0.35);
            self.feel(j, Cause::MedicalEmergency { who }, Emotion::Anxious, 0.35);
            if !called
                && self.riders[j].person.age > 12
                && self.riders[j].person.hearing != Hearing::Deaf
            {
                called = true;
                self.say(j, Act::CallForHelp, None);
            }
        }
    }
}

fn needs_reminder(w: &World, i: usize) -> bool {
    w.riders[i].person.cognition.is_some() && w.riders[i].person.familiarity < 0.6
}
