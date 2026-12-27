//! The simulation of everybody waiting for, riding, or leaving the vehicles
//! that the host adds.

use std::collections::VecDeque;

use glam::{DQuat, DVec3, Vec3};
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;
use rtd_core::network::{Mode, StopIx};
use rtd_core::ridership::Basis;
use rtd_core::vehicle::{VehicleState, section_at};

use crate::activity::{Activity, ActivityKind, Place};
use crate::arrivals::{self, Arrival};
use crate::baggage::{self, Bag, BagKind, BayLine};
use crate::character::{Band, CabinTone, Characters, SituationKind};
use crate::conversation::Talk;
use crate::crowding::PassUp;
use crate::env::{Environment, Settings};
use crate::event::*;
use crate::generate::{self, Party};
use crate::interior::{BikeStorage, Doorway, Interior, SeatKind};
use crate::meal::Meal;
use crate::mind::{Cause, Emotion, Mind};
use crate::outing::{Member, Neighbor, Outing};
use crate::person::*;
use crate::porter::Attendant;
use crate::rest::Fixture;
use crate::rider::{Journey, Rider, Transfer};
use crate::speech::{self, Act, Words};
use crate::stroller::Stroller;
use crate::thoughts::{Recent, spoken_stop};
use crate::trip::{TripPlan, TripStop, axes};
use crate::ways::Solid;
use crate::{RiderId, VehicleId};

/// Strongest motion since the last step, in body axes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    /// Signed m/s²: positive forward.
    pub longitudinal: f32,
    /// Signed m/s²: positive to the left.
    pub lateral: f32,
    /// Largest magnitude in m/s³.
    pub jerk: f32,
}

pub struct VehicleInput<'a> {
    pub id: VehicleId,
    /// Meters along the trip's path.
    pub dist: f32,
    /// One entry per car, front to rear.
    pub cars: &'a [VehicleState],
    pub motion: Motion,
    /// Degrees Celsius inside.
    pub cabin_temperature: f32,
    /// Height of the ground under a wheelchair lift, in body axes.
    pub lift_ground: f32,
}

/// Meters from the sill to the middle of a lift's platform.
const LIFT_REACH: f32 = 0.78;
/// Height of a lift's platform above the ground that it rests on.
const PLATFORM: f32 = 0.06;

/// Whoever keeps a seat with [`World::hold_seat`].
pub(crate) const HOLDER: RiderId = RiderId(u64::MAX);

/// One vehicle's service, as riders use it.
#[derive(Clone, Debug)]
pub struct VehicleCabin {
    pub id: VehicleId,
    pub plan: TripPlan,
    pub cars: Vec<Interior>,
    /// Somebody has rung for the next stop.
    pub stop_requested: bool,
    /// Somebody in the wheelchair area of a train needs the bridge plate at the
    /// next stop.
    pub plate_requested: bool,
    /// When somebody at this stop last failed to get past the standees.
    pub(crate) crowd_noted: Option<f64>,
    /// Riders on board.
    pub load: usize,
    /// Index into `plan.stops` of the next stop to serve.
    pub next_stop: usize,
    /// The stop where the vehicle stands.
    pub berthed: Option<usize>,
    /// Seconds behind schedule; negative when early.
    pub delay: f32,
    /// A rider is in front of the bus with a bike.
    pub person_at_bike_rack: bool,
    pub(crate) seats: Vec<Vec<Option<RiderId>>>,
    pub(crate) stands: Vec<Vec<Option<RiderId>>>,
    pub(crate) areas: Vec<Vec<Option<RiderId>>>,
    pub(crate) bikes: Vec<RiderId>,
    pub(crate) door_free: Vec<Vec<f64>>,
    pub(crate) states: Vec<VehicleState>,
    pub(crate) motion: Motion,
    pub(crate) temperature: f32,
    pub(crate) dist: f32,
    pub(crate) speed: f32,
    pub(crate) served: bool,
    pub(crate) stopped_at: f64,
    pub(crate) roughness: f32,
    pub(crate) smooth_since: f64,
    pub(crate) shock_after: f64,
    pub(crate) announced: Option<usize>,
    pub(crate) departed: Vec<Option<f64>>,
    pub(crate) arrivals: VecDeque<Arrival>,
    /// End of the measuring window, cause, and peak so far.
    pub(crate) last_shock: Option<(f64, Cause, f32)>,
    /// Bags that riders left in the bays.
    pub forgotten_bags: Vec<Bag>,
    /// 0 (dry) to 1: melted snow on the floor.
    pub wet_floor: f32,
    pub(crate) bay_lines: Vec<BayLine>,
    pub(crate) attendant: Option<Attendant>,
    /// The operator is about to handle bags, or does so, and boards nobody.
    pub(crate) line_waits: bool,
    /// The operator loaded bags at this stop.
    pub(crate) bags_loaded: bool,
    /// Height of the ground under the lift, in body axes.
    pub(crate) lift_ground: f32,
    /// Height of the lift's platform while deployed, in body axes.
    pub(crate) platform: f32,
    /// Multiplier of average demand on this trip's day.
    pub(crate) demand: f32,
    /// Average anxiety, frustration, and happiness on board.
    pub(crate) mood: [f32; 3],
    /// Riders whom others notice.
    pub(crate) noticed: Vec<(RiderId, u8, Vec3, Disturbance)>,
    /// Those still due on a SeniorShopper trip.
    pub(crate) group: Vec<Member>,
}

impl VehicleCabin {
    /// Riders of the trip who have yet to reach their stops.
    pub fn still_to_come(&self) -> usize {
        self.arrivals.len()
    }

    pub fn seat_of(&self, car: usize, seat: usize) -> Option<RiderId> {
        *self.seats.get(car)?.get(seat)?
    }

    /// Whether a seat is up to make room for a mobility aid.
    pub fn folded(&self, car: usize, seat: usize) -> bool {
        let kind = self
            .cars
            .get(car)
            .and_then(|c| Some(c.seats.get(seat)?.kind));
        let Some(SeatKind::Flip(area)) = kind else {
            return false;
        };
        let taken = self.areas[car].get(usize::from(area));
        taken.is_some_and(Option::is_some)
    }

    pub fn bikes(&self) -> &[RiderId] {
        &self.bikes
    }

    /// Trains and the Free MallRide stop at every stop, so nobody asks.
    pub fn serves_every_stop(&self) -> bool {
        !self.bus() || self.plan.route == "FreeRide"
    }

    /// Whether the cord does anything now.
    pub fn may_ring(&self) -> bool {
        !self.serves_every_stop() && !self.stop_requested && self.berthed.is_none()
    }

    /// Seats in a car which [`World::hold_seat`] keeps.
    pub(crate) fn held(&self, car: usize) -> usize {
        let seats = self.seats[car].iter();
        seats.filter(|s| **s == Some(HOLDER)).count()
    }

    pub(crate) fn bus(&self) -> bool {
        self.plan.mode == Mode::Bus
    }

    /// A vehicle whose state lists no luggage doors has them open whenever
    /// somebody asks.
    pub(crate) fn bay_open(&self, bay: usize) -> bool {
        let door = self.cars[0].bays[bay].door;
        self.states
            .first()
            .and_then(|s| s.luggage_doors.get(door))
            .is_none_or(|open| *open > 0.98)
    }

    pub(crate) fn bay_shut(&self, bay: usize) -> bool {
        let door = self.cars[0].bays[bay].door;
        let doors = self.states.first().map(|s| &s.luggage_doors);
        doors
            .and_then(|d| d.get(door))
            .is_none_or(|open| *open < 0.02)
    }

    pub(crate) fn capacity(&self) -> usize {
        self.cars
            .iter()
            .map(|c| c.seats.len() + c.standing.len())
            .sum()
    }

    pub(crate) fn seat_count(&self) -> usize {
        self.cars.iter().map(|c| c.seats.len()).sum()
    }

    pub(crate) fn door_open(&self, car: usize, door: usize) -> bool {
        self.states
            .get(car)
            .and_then(|s| s.doors.get(door))
            .is_some_and(|d| *d > 0.85)
    }

    /// The door beside the stands for bikes, if the vehicle has stands inside.
    pub(crate) fn bike_door(&self) -> Option<usize> {
        let car = self.cars.first()?;
        let BikeStorage::Stands { first, .. } = car.bikes else {
            return None;
        };
        let away = |d: &Doorway| (d.sill.x - first.x).abs();
        let doors = car.doors.iter().enumerate();
        let near = doors.min_by(|a, b| away(a.1).total_cmp(&away(b.1)));
        near.map(|(n, _)| n)
    }

    /// The vehicle stands where the rider wants to get off.
    pub(crate) fn stands_for(&self, r: &Rider) -> bool {
        let missed = (r.plan.missed || r.plan.off_here.is_some()) && self.speed < 0.2;
        missed
            || self
                .berthed
                .is_some_and(|b| b >= usize::from(r.journey.destination))
    }

    pub(crate) fn any_door_open(&self) -> bool {
        self.states
            .iter()
            .any(|s| s.doors.iter().any(|d| *d > 0.85))
    }

    pub(crate) fn ramp_ready(&self, car: usize, door: usize) -> bool {
        let d = &self.cars[car].doors[door];
        let out = self.states.get(car).is_some_and(|s| s.ramp > 0.95);
        d.level || out && (d.ramp || self.landing(car, door).is_some())
    }

    pub(crate) fn to_world(&self, car: usize, p: Vec3) -> DVec3 {
        let (at, turn) = self.section(car, p.x);
        at + turn * p.as_dvec3()
    }

    pub(crate) fn to_car(&self, car: usize, p: DVec3) -> Vec3 {
        let local = |(at, turn): (DVec3, DQuat)| (turn.inverse() * (p - at)).as_vec3();
        let ahead = local(self.section(car, 0.0));
        local(self.section(car, ahead.x))
    }

    /// Of the section which holds `x`.
    pub(crate) fn heading(&self, car: usize, x: f32) -> f64 {
        let f = self.section(car, x).1 * DVec3::X;
        f.y.atan2(f.x)
    }

    fn section(&self, car: usize, x: f32) -> (DVec3, DQuat) {
        let joint = self.cars.get(car).and_then(|c| c.joint);
        let state = self.states.get(car);
        state.map_or((DVec3::ZERO, DQuat::IDENTITY), |s| {
            section_at((s.position, s.orientation), joint, s.articulation, x)
        })
    }

    /// In body axes, where riders step to and from a door, or walk on and off
    /// the ramp, at the sill's height.
    pub(crate) fn beside(&self, car: usize, door: usize) -> Vec3 {
        let sill = self.cars[car].doors[door].sill;
        let foot = self.ramp_foot(car, door);
        match foot.filter(|_| self.ramp_out(car, door)) {
            Some(foot) => foot.with_z(sill.z),
            None => sill + Vec3::Y * 0.7 * sill.y.signum(),
        }
    }

    /// Whether a ramp, and not a lift, lies before the door or is on the way.
    fn ramp_out(&self, car: usize, door: usize) -> bool {
        let d = &self.cars[car].doors[door];
        let moved = self.states.get(car).is_some_and(|s| s.ramp > 0.02);
        d.ramp && !d.level && moved && !self.lift(car, door)
    }

    /// In body axes, the first car's sill where the ramp is out.
    pub fn ramp_sill(&self) -> Option<Vec3> {
        let doors = &self.cars.first()?.doors;
        let n = (0..doors.len()).find(|&n| self.ramp_out(0, n) && self.ramp_ready(0, n))?;
        Some(doors[n].sill)
    }

    /// The same point on the ground.
    pub(crate) fn outside(&self, car: usize, door: usize) -> DVec3 {
        let mut p = self.to_world(car, self.beside(car, door));
        p.z = self.to_world(car, Vec3::ZERO).z;
        p
    }

    /// A platform carries wheelchairs up to this door, and nobody else uses it.
    pub(crate) fn lift(&self, car: usize, door: usize) -> bool {
        let d = &self.cars[car].doors[door];
        d.ramp && !d.level && d.sill.z >= 0.7
    }

    /// In body axes, where a wheelchair leaves a ramp or a lift, with room to
    /// turn.  `None` for level doors.
    pub(crate) fn ramp_foot(&self, car: usize, door: usize) -> Option<Vec3> {
        let d = &self.cars[car].doors[door];
        let z = if self.lift(car, door) {
            self.lift_ground
        } else {
            0.0
        };
        (d.ramp && !d.level).then(|| Vec3::new(d.sill.x, d.sill.y + 2.0 * d.sill.y.signum(), z))
    }

    /// In body axes, the way of a wheelchair from `ramp_foot` to the sill.
    pub(crate) fn way_up(&self, car: usize, door: usize) -> Vec<Vec3> {
        let sill = self.cars[car].doors[door].sill;
        if !self.lift(car, door) {
            return vec![sill];
        }
        let on = |z| Vec3::new(sill.x, sill.y + LIFT_REACH * sill.y.signum(), z);
        vec![on(self.rest()), on(sill.z), sill]
    }

    /// Height of the lift's platform on the ground, in body axes.
    pub(crate) fn rest(&self) -> f32 {
        self.lift_ground + PLATFORM
    }

    /// Whether a wheelchair can roll between this door's platform and the
    /// ground, or the floor.
    pub fn platform_at(&self, car: usize, door: usize, ground: bool) -> bool {
        let sill = self.cars[car].doors[door].sill;
        let goal = if ground { self.rest() } else { sill.z };
        !self.lift(car, door) || (self.platform - goal).abs() < 0.01
    }

    /// The door of the lift, in the first car.
    pub fn lift_door(&self) -> Option<usize> {
        let doors = &self.cars.first()?.doors;
        (0..doors.len()).find(|&n| self.lift(0, n))
    }

    /// Height of the lift's platform while deployed, in body axes.
    pub fn platform(&self) -> f32 {
        self.platform
    }

    pub(crate) fn bike_slots(&self) -> usize {
        self.cars.iter().map(|c| c.bikes.slots()).sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Phase {
    // On the ground.
    Arriving,
    Waiting,
    ToVehicle,
    LoadingBike,
    UnloadingBike,
    Leaving,
    /// At a luggage bay.
    Stowing,
    Retrieving,
    Gone,
    // Aboard.
    SteppingIn,
    Paying,
    AtFarebox,
    AwaitingTicket,
    ToFarebox,
    ToPlace,
    ClearingArea,
    PositioningChair,
    AwaitingStraps,
    Strapping,
    Riding,
    ToDoor,
    AtDoor,
    ReleasingStraps,
    Down,
    Emergency,
}

/// Moves `pos` along `path` by `left` meters.  Returns the direction of the
/// last step.
/// Before every clock.  Trips which began on the day before run below zero.
const LONG_AGO: f64 = f64::MIN;
/// Seconds from one vehicle to another at a stop.
pub(crate) const CHANGE: f64 = 45.0;

/// Hour of the day at a time on the clock.
pub(crate) fn hour_of(clock: f64) -> f64 {
    (clock / 3600.0).rem_euclid(24.0)
}

pub(crate) fn advance(pos: &mut DVec3, path: &mut VecDeque<DVec3>, left: f32) -> Option<f32> {
    let mut left = f64::from(left);
    let mut facing = None;
    while let Some(&to) = path.front() {
        let d = to - *pos;
        let n = d.length();
        if d.truncate().length() > 0.05 {
            facing = Some(d.y.atan2(d.x) as f32);
        }
        if n > left {
            *pos += d * (left / n);
            break;
        }
        *pos = to;
        left -= n;
        path.pop_front();
    }
    facing
}

/// Where a rider is on a winding mountain road.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum Canyon {
    Before,
    Inside,
    After,
}

/// Private state of the behavior model.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Plan {
    pub rng: Pcg32,
    pub phase: Phase,
    pub path: VecDeque<DVec3>,
    /// Where the rider goes straight, for lack of a way around the walls.
    pub straight: Option<DVec3>,
    /// Seconds left in a timed phase.
    pub timer: f32,
    pub mind_at: f64,
    pub think_at: f64,
    pub idle_at: f64,
    pub topic: Option<(Cause, Emotion, f32)>,
    pub own: Recent,
    pub car: usize,
    pub door: usize,
    pub order: f64,
    pub wait_mark: u16,
    pub late_mark: u16,
    pub spot_at: f64,
    pub signaled: bool,
    pub asked: bool,
    pub helped: bool,
    /// Paramedics are with the rider.
    pub attended: bool,
    /// Others help the rider down the steps.
    pub lifted: bool,
    pub rang: bool,
    pub missed: bool,
    pub shouted: bool,
    pub bike_loaded: bool,
    /// Takes the bike out of the stand for a while, for another one behind.
    pub makes_way: bool,
    /// On the front rack.
    pub tray: Option<u8>,
    /// The bay for a bike which found the front rack full.
    pub bike_bay: Option<u8>,
    pub strapped: bool,
    pub connection_worry: bool,
    pub crowd_noted: bool,
    /// Stands at the door, but the space left belongs to others.
    pub turned_away: bool,
    pub climate_noted: bool,
    pub rough_noted: bool,
    pub smooth_noted: bool,
    pub stop_name: String,
    pub complained: bool,
    pub moved_early: bool,
    /// Noise that the rider makes for others to hear.
    pub loud: Option<Disturbance>,
    pub meal: Meal,
    /// Sleeps on board, given a seat.
    pub sleepy: bool,
    pub uses_drugs: bool,
    pub ran: bool,
    /// Reached the stop after the doors had closed.
    pub late: bool,
    /// Where the rider sits or leans at the stop, or walks to.
    pub rest: Option<Fixture>,
    pub remarked: bool,
    pub bay: Option<u8>,
    /// When the rider brought the bags, or came for them.
    pub bag_since: f64,
    /// Since when the operator could have helped.
    pub bag_turn: f64,
    /// 0 calm, 1 has asked, and 2 has complained.
    pub bag_fretted: u8,
    /// Index of the bag on its way to or from a place on the ground.
    pub bag_slot: Option<(u8, DVec3)>,
    /// Set the bags down for the operator.
    pub presented: bool,
    /// Carries everything aboard.
    pub keeps_bags: bool,
    /// The answer about carrying small bags aboard.
    pub keeps_small: Option<bool>,
    /// The answer about standing.
    pub stands: Option<bool>,
    /// When the rider first joined the line to board.
    pub in_line: Option<f64>,
    /// Has thought of the bag in the bay.
    pub bag_minded: bool,
    pub canyon: Canyon,
    pub asleep: bool,
    pub left_behind: bool,
    pub question: Option<(Question, f64)>,
    /// Asked to get off between stops, or decided against asking.
    pub considered: bool,
    /// Gets off wherever the front door opens, until this time.
    pub off_here: Option<f64>,
    pub other_route: Option<String>,
    pub starts: Option<String>,
    pub emergency_at: Option<f64>,
    pub argue_until: f64,
    pub unruly_until: f64,
    pub stroller: Stroller,
    pub cooled_at: f64,
    /// Seat promised by a rider who is getting up.
    pub promised: Option<(usize, u16)>,
    pub ticket: crate::tickets::Errand,
    /// Position in `World::neighbors`, on SeniorShopper trips.
    pub neighbor: Option<usize>,
}

pub struct World {
    pub settings: Settings,
    pub(crate) characters: Characters,
    pub(crate) clock: f64,
    pub(crate) env: Environment,
    pub(crate) riders: Vec<Rider>,
    pub(crate) cabins: Vec<VehicleCabin>,
    pub(crate) events: Vec<Event>,
    pub(crate) pass_ups: Vec<(VehicleId, PassUp)>,
    pub(crate) shared: Recent,
    pub(crate) talks: Vec<Talk>,
    /// Conversations heard lately.
    pub(crate) said: VecDeque<usize>,
    pub(crate) rng: Pcg32,
    pub(crate) next_id: u64,
    pub(crate) ticks: u64,
    /// The automatic operator's intentions.
    pub(crate) due: Vec<(f64, VehicleId, OperatorAction)>,
    pub(crate) fixtures: Vec<Fixture>,
    /// Shoppers of the day, between trips too.
    pub(crate) neighbors: Vec<Neighbor>,
    pub(crate) solids: Vec<Solid>,
    /// Vehicle, car, and seat which riders leave alone.
    held: Option<(VehicleId, usize, usize)>,
    /// Every ramp that `set_ramp` named.
    pub(crate) ramps: Vec<Vec<DVec3>>,
}

impl World {
    pub fn new(settings: Settings, characters: Characters) -> Self {
        Self {
            rng: Pcg32::seed_from_u64(settings.seed),
            settings,
            characters,
            clock: 0.0,
            env: Environment::default(),
            riders: Vec::new(),
            cabins: Vec::new(),
            events: Vec::new(),
            pass_ups: Vec::new(),
            shared: Recent::default(),
            talks: Vec::new(),
            said: VecDeque::new(),
            next_id: 1,
            ticks: 0,
            due: Vec::new(),
            fixtures: Vec::new(),
            neighbors: Vec::new(),
            solids: Vec::new(),
            held: None,
            ramps: Vec::new(),
        }
    }

    /// Keeps the seat `(car, seat)` free of riders, on this trip and later
    /// ones, and lets go of the seat held before.  Returns whether the seat was
    /// free; otherwise, the seat held before stays.
    pub fn hold_seat(&mut self, vehicle: VehicleId, place: Option<(usize, usize)>) -> bool {
        if let Some(cabin) = self.cabins.iter_mut().find(|c| c.id == vehicle) {
            if let Some((car, seat)) = place
                && (cabin.folded(car, seat)
                    || cabin.seat_of(car, seat).is_some_and(|r| r != HOLDER))
            {
                return false;
            }
            for seat in cabin.seats.iter_mut().flatten() {
                seat.take_if(|r| *r == HOLDER);
            }
            if let Some((car, seat)) = place {
                cabin.seats[car][seat] = Some(HOLDER);
            }
        }
        self.held = place.map(|(car, seat)| (vehicle, car, seat));
        true
    }

    /// Somebody other than a rider pulls the cord.  Returns whether that
    /// requested the stop.
    pub fn ring(&mut self, vehicle: VehicleId) -> bool {
        let cabin = self.cabins.iter_mut().find(|c| c.id == vehicle);
        let Some(cabin) = cabin.filter(|c| c.may_ring()) else {
            return false;
        };
        cabin.stop_requested = true;
        self.events.push(Event {
            time: self.clock,
            rider: HOLDER,
            vehicle: Some(vehicle),
            kind: EventKind::StopRequest,
        });
        true
    }

    /// Everybody, in order of id.
    pub fn riders(&self) -> &[Rider] {
        &self.riders
    }

    pub fn rider(&self, id: RiderId) -> Option<&Rider> {
        self.index(id).map(|i| &self.riders[i])
    }

    pub fn aboard(&self, vehicle: VehicleId) -> impl Iterator<Item = &Rider> {
        self.riders
            .iter()
            .filter(move |r| matches!(r.place, Place::Aboard { vehicle: v, .. } if v == vehicle))
    }

    /// Whether `rider` travels without company, apart from small children.
    pub fn rides_alone(&self, rider: RiderId) -> bool {
        let with = |r: &Rider| r.leader == Some(rider) && r.person.age >= 8;
        self.rider(rider).is_some_and(|r| r.leader.is_none()) && !self.riders.iter().any(with)
    }

    /// Someone who waits at the front door to get off between stops.
    pub fn off_here(&self, vehicle: VehicleId) -> Option<RiderId> {
        self.aboard(vehicle)
            .find(|r| r.plan.off_here.is_some() && r.leader.is_none())
            .map(|r| r.id)
    }

    /// Riders at a stop, and those who come to the stop.
    pub fn waiting(&self, stop: StopIx) -> impl Iterator<Item = &Rider> {
        self.riders.iter().filter(move |r| {
            matches!(r.place, Place::Ground { stop: Some(s), .. } if s == stop)
                && r.plan.phase != Phase::Leaving
        })
    }

    pub fn cabin(&self, vehicle: VehicleId) -> Option<&VehicleCabin> {
        self.cabins.iter().find(|c| c.id == vehicle)
    }

    /// Paramedics step aboard to everybody for whom the operator called.  Each
    /// patient gets off with them a few minutes later, while a door is open.
    pub fn paramedics(&mut self, vehicle: VehicleId) {
        const CARE: std::ops::Range<f32> = 90.0..180.0;
        let open = self
            .cabin(vehicle)
            .is_some_and(|c| c.speed < 0.2 && c.any_door_open());
        for r in &mut self.riders {
            if open && r.journey.vehicle == Some(vehicle) && r.help_called() && !r.plan.attended {
                r.plan.attended = true;
                r.plan.timer = r.plan.rng.random_range(CARE);
            }
        }
    }

    /// Riders still finding a place, for whom a careful operator waits.
    pub fn unsettled(&self, vehicle: VehicleId) -> usize {
        self.aboard(vehicle)
            .filter(|r| {
                !matches!(
                    r.plan.phase,
                    Phase::Riding
                        | Phase::ToDoor
                        | Phase::AtDoor
                        | Phase::UnloadingBike
                        | Phase::Emergency
                )
            })
            .count()
    }

    /// Riders aboard for whom an operator has to wait: whoever still pays, and
    /// vulnerable customers without a place.
    pub fn awaited(&self, vehicle: VehicleId) -> usize {
        self.aboard(vehicle)
            .filter(|r| match r.plan.phase {
                Phase::ToPlace => r.person.needs_priority_seat() || r.person.stroller(),
                Phase::UnloadingBike => r.activity.kind == ActivityKind::UnloadBike,
                Phase::Riding | Phase::ToDoor | Phase::AtDoor | Phase::Emergency => false,
                _ => true,
            })
            .count()
    }

    /// Riders in line at the doors or at the bike rack, or running for the doors.
    /// Leaves out those for whom the vehicle has no room, or no way in or out.
    pub fn at_doors(&self, vehicle: VehicleId) -> impl Iterator<Item = &Rider> {
        let cabin = self.cabin(vehicle);
        self.riders
            .iter()
            .filter_map(move |r| Some((r, cabin?)))
            .filter(move |(r, _)| {
                r.journey.vehicle == Some(vehicle) && r.plan.other_route.is_none()
            })
            .filter(|(r, cabin)| !cabin.strands(r))
            .filter(|(r, cabin)| match r.plan.phase {
                _ if r.steps_off() => true,
                Phase::ToVehicle => !r.plan.turned_away,
                Phase::Stowing | Phase::Retrieving | Phase::LoadingBike => true,
                // Takes the bike off the rack, or out of a bay.
                Phase::UnloadingBike if matches!(r.place, Place::Ground { .. }) => true,
                Phase::ToDoor | Phase::AtDoor | Phase::ReleasingStraps | Phase::UnloadingBike => {
                    let here = cabin
                        .berthed
                        .is_some_and(|b| b >= usize::from(r.journey.destination));
                    // E.g., a patient whom paramedics lead out.
                    here || cabin.any_door_open() && cabin.stands_for(r)
                }
                // The bags are aboard, so the rider means to follow.
                Phase::Waiting => r.plan.presented,
                Phase::Arriving => {
                    cabin.berthed == Some(usize::from(r.journey.origin)) && r.speed > 2.0
                }
                _ => false,
            })
            .map(|(r, _)| r)
    }

    /// Somebody with a bike waits at the shut door beside the stands for bikes.
    pub fn bike_door_wanted(&self, vehicle: VehicleId) -> bool {
        let Some(cabin) = self.cabin(vehicle) else {
            return false;
        };
        cabin.bike_door().is_some_and(|door| {
            !cabin.door_open(0, door)
                && self.at_doors(vehicle).any(|r| {
                    r.person.bike()
                        && r.plan.door == door
                        && matches!(r.plan.phase, Phase::ToVehicle | Phase::AtDoor)
                })
        })
    }

    /// Somebody who boards or leaves needs the ramp.
    pub fn ramp_wanted(&self, vehicle: VehicleId) -> bool {
        self.riders.iter().any(|r| {
            r.journey.vehicle == Some(vehicle)
                && r.person.wheeled()
                && match r.plan.phase {
                    Phase::ToVehicle => !r.plan.turned_away,
                    Phase::AtDoor => true,
                    Phase::SteppingIn => r.plan.timer > 0.0,
                    _ => false,
                }
        })
    }

    /// Events since the last call, in order of time.
    pub fn drain_events(&mut self) -> std::vec::Drain<'_, Event> {
        self.events.drain(..)
    }

    /// Starts a trip.  `from` is the next stop to serve; riders who boarded
    /// before it are already on board, and riders due at later stops arrive
    /// as the schedule approaches.
    pub fn begin_trip(
        &mut self,
        id: VehicleId,
        plan: TripPlan,
        cars: Vec<Interior>,
        clock: f64,
        env: &Environment,
        from: usize,
    ) {
        self.end_trip(id);
        self.clock = clock;
        self.env.clone_from(env);
        let mut plan = plan;
        let group = plan
            .outing
            .map_or_else(Vec::new, |way| self.gather(&plan, way));
        let character = self.characters.route(&plan.route);
        if let Some(r) = character
            && plan.basis == Basis::Modeled
            && plan.outing.is_none()
        {
            arrivals::follow_destinations(&mut plan, r, clock);
        }
        let demand = self.settings.rates.demand * character.map_or(1.0, |r| r.demand(env));
        let variation = self.settings.rates.variation;
        let counts = if plan.outing.is_some() {
            let mut counts = vec![0; plan.stops.len()];
            for m in &group {
                counts[m.origin] += 1;
            }
            counts
        } else {
            arrivals::counts(&mut self.rng, &plan, demand, variation)
        };
        let mut due = Vec::new();
        for (stop, n) in counts.iter().enumerate().skip(from) {
            let together = arrivals::crowd_at(&mut self.rng, &plan, stop, character, env);
            for _ in 0..*n {
                let time = match together {
                    Some(t) => t + self.rng.random_range(0.0..50.0),
                    None => arrivals::arrival_time(&mut self.rng, &plan, stop),
                };
                due.push(Arrival { time, stop });
            }
        }
        // Latecomers, who run for the bus or watch it leave.
        for (stop, s) in plan.stops.iter().enumerate().skip(from) {
            if s.pickup && self.rng.random::<f32>() < 0.03 * s.boardings.min(4.0) {
                let time = f64::from(s.departure.0) + self.rng.random_range(-25.0..40.0);
                due.push(Arrival { time, stop });
            }
        }
        due.sort_by(|a, b| a.time.total_cmp(&b.time).then(a.stop.cmp(&b.stop)));
        let sized = |f: fn(&Interior) -> usize| -> Vec<Vec<Option<RiderId>>> {
            cars.iter().map(|c| vec![None; f(c)]).collect()
        };
        self.cabins.push(VehicleCabin {
            id,
            stop_requested: false,
            plate_requested: false,
            crowd_noted: None,
            load: 0,
            next_stop: from,
            berthed: None,
            delay: 0.0,
            person_at_bike_rack: false,
            seats: sized(|c| c.seats.len()),
            stands: sized(|c| c.standing.len()),
            areas: sized(|c| c.securements.len()),
            bikes: Vec::new(),
            door_free: cars.iter().map(|c| vec![LONG_AGO; c.doors.len()]).collect(),
            states: Vec::new(),
            motion: Motion::default(),
            temperature: 21.0,
            dist: from
                .checked_sub(1)
                .map_or(-1000.0, |i| plan.stops[i].dist + 60.0),
            speed: 0.0,
            served: false,
            stopped_at: clock,
            roughness: 0.0,
            smooth_since: clock,
            shock_after: LONG_AGO,
            announced: None,
            departed: vec![None; plan.stops.len()],
            arrivals: due.into(),
            last_shock: None,
            forgotten_bags: Vec::new(),
            wet_floor: 0.0,
            attendant: None,
            line_waits: false,
            bags_loaded: false,
            bay_lines: cars
                .first()
                .map_or(Vec::new(), |c| vec![BayLine::default(); c.bays.len()]),
            lift_ground: 0.0,
            platform: PLATFORM,
            demand,
            mood: [0.0; 3],
            noticed: Vec::new(),
            group,
            cars,
            plan,
        });
        let c = self.cabins.len() - 1;
        if let Some((v, car, seat)) = self.held
            && v == id
            && let Some(s) = self.cabins[c]
                .seats
                .get_mut(car)
                .and_then(|s| s.get_mut(seat))
        {
            *s = Some(HOLDER);
        }
        self.seat_earlier_riders(c, &counts, from);
    }

    fn seat_earlier_riders(&mut self, c: usize, counts: &[usize], from: usize) {
        for (stop, n) in counts.iter().enumerate().take(from) {
            let mut left = *n;
            while left > 0 {
                let boarded = f64::from(self.cabins[c].plan.stops[stop].departure.0);
                let Some((destination, range)) = self.next_party(c, stop, boarded, left) else {
                    break;
                };
                left = left.saturating_sub(range.len());
                if destination < from {
                    self.riders.truncate(range.start);
                    continue;
                }
                // Those without a place took another bus.
                let cars = &self.cabins[c].cars;
                // The plate to a high block is in the first car.
                let plates = cars[0].doors.iter().any(|d| d.plate.is_some());
                let first = plates
                    && self.riders[range.clone()]
                        .iter()
                        .any(|r| r.person.wheeled());
                let cars = 0..if first { 1 } else { cars.len() };
                let roomy: Vec<usize> = cars.filter(|k| self.fits(range.start, c, *k)).collect();
                let Some(&car) = roomy.choose(&mut self.rng) else {
                    self.riders.truncate(range.start);
                    continue;
                };
                for i in range {
                    self.place_aboard(i, c, car);
                    self.riders[i].journey.boarded = Some(boarded);
                }
            }
        }
    }

    /// Removes the vehicle, everybody on board, and everybody waiting for it.
    pub fn end_trip(&mut self, id: VehicleId) {
        self.riders.retain(|r| {
            let aboard = matches!(r.place, Place::Aboard { vehicle, .. } if vehicle == id);
            !aboard && r.journey.vehicle != Some(id)
        });
        self.cabins.retain(|c| c.id != id);
    }

    /// Brings riders due at `stop` early, off a connecting vehicle at `at`.
    /// Returns how many came.
    pub fn transfer_in(&mut self, stop: StopIx, at: DVec3, riders: usize) -> usize {
        let mut came = 0;
        for c in 0..self.cabins.len() {
            while came < riders {
                let cabin = &mut self.cabins[c];
                let plan = &cabin.plan;
                let Some(k) = cabin
                    .arrivals
                    .iter()
                    .position(|a| plan.stops[a.stop].stop == stop)
                else {
                    break;
                };
                let Some(a) = cabin.arrivals.remove(k) else {
                    break;
                };
                let range = self.arrive(c, a.stop, self.clock);
                for i in range.clone() {
                    self.riders[i].place = Place::Ground {
                        stop: Some(stop),
                        pos: at,
                    };
                }
                came += range.len();
            }
        }
        came
    }

    /// A vehicle of `route` waits until `departs` for riders who get off
    /// `vehicle` at its stop `stop`.  Returns how many would have missed the
    /// connection.
    pub fn hold_connection(
        &mut self,
        vehicle: VehicleId,
        stop: usize,
        route: &str,
        departs: f64,
    ) -> usize {
        let soon = self.clock + CHANGE;
        let mut held = 0;
        for r in &mut self.riders {
            let aboard = matches!(r.place, Place::Aboard { vehicle: v, .. } if v == vehicle);
            if aboard
                && usize::from(r.journey.destination) == stop
                && let Some(t) = &mut r.journey.transfer
                && t.route == route
                && t.departs < soon
            {
                t.departs = departs;
                held += 1;
            }
        }
        held
    }

    /// A vehicle that the host does not simulate here serves `route`: its
    /// riders at the stop walk to `door`, and leave the scene.
    pub fn serve_other(&mut self, stop: StopIx, route: &str, door: DVec3) {
        for r in &mut self.riders {
            let here = matches!(r.place, Place::Ground { stop: Some(s), .. } if s == stop);
            if here && r.plan.other_route.as_deref() == Some(route) {
                r.plan.phase = Phase::Leaving;
                r.plan.path = VecDeque::from([door]);
            }
        }
    }

    /// Advances to `clock`, in seconds since the service day began.  Call at
    /// 10 Hz.
    pub fn step(&mut self, dt: f32, clock: f64, env: &Environment, vehicles: &[VehicleInput]) {
        self.clock = clock;
        self.env.clone_from(env);
        for r in &mut self.riders {
            r.before = (r.place, r.facing);
        }
        for a in self.cabins.iter_mut().filter_map(|c| c.attendant.as_mut()) {
            a.before = (a.pos, a.facing);
        }
        let from = self.events.len();
        self.ticks += 1;
        if self.ticks.is_multiple_of(10) {
            self.survey_cabins();
            self.shuffle_back();
            self.carry_on_talks();
        }
        for v in vehicles {
            self.update_vehicle(v, dt);
        }
        let due: Vec<_> = self.due.extract_if(.., |d| d.0 <= clock).collect();
        for (_, vehicle, action) in due {
            self.act(vehicle, action);
        }
        self.admit_arrivals();
        let queues = self.queues();
        for i in 0..self.riders.len() {
            self.update_rider(i, dt, &queues);
        }
        for c in 0..self.cabins.len() {
            if self.settings.automatic_operator {
                self.attend(self.cabins[c].id, dt);
            }
            self.work_bags(c, dt);
        }
        self.riders.retain(|r| r.plan.phase != Phase::Gone);
        self.reply_automatically(from);
    }

    pub(crate) fn index(&self, id: RiderId) -> Option<usize> {
        self.riders.binary_search_by_key(&id, |r| r.id).ok()
    }

    pub(crate) fn cabin_index(&self, id: Option<VehicleId>) -> Option<usize> {
        let id = id?;
        self.cabins.iter().position(|c| c.id == id)
    }

    fn admit_arrivals(&mut self) {
        for c in 0..self.cabins.len() {
            while self.cabins[c]
                .arrivals
                .front()
                .is_some_and(|a| a.time <= self.clock)
            {
                let Some(a) = self.cabins[c].arrivals.pop_front() else {
                    break;
                };
                // After the bus leaves, riders come for the next one, except
                // those who just miss this one or whom an early bus left.
                let due = f64::from(self.cabins[c].plan.stops[a.stop].departure.0);
                let gone = self.cabins[c].departed[a.stop];
                if gone.is_some_and(|t| a.time > t + 40.0 && a.time > due) {
                    continue;
                }
                self.arrive(c, a.stop, a.time);
            }
            self.admit_extra(c);
        }
    }

    /// While the vehicle runs late, riders who meant to take the next one keep
    /// coming.
    fn admit_extra(&mut self, c: usize) {
        let cabin = &self.cabins[c];
        let i = cabin.next_stop;
        let Some(s) = cabin.plan.stops.get(i) else {
            return;
        };
        let late = self.clock - f64::from(s.departure.0);
        if late > 60.0 && late < f64::from(cabin.plan.headway) && cabin.departed[i].is_none() {
            let rate = s.boardings * cabin.demand / cabin.plan.headway;
            if self.rng.random::<f32>() < rate * 0.1 {
                self.arrive(c, i, self.clock);
            }
        }
    }

    fn arrive(&mut self, c: usize, stop: usize, time: f64) -> std::ops::Range<usize> {
        let plan = &self.cabins[c].plan;
        if stop + 1 >= plan.stops.len() {
            let n = self.riders.len();
            return n..n;
        }
        // Companions come out of the same count.
        let due = self.cabins[c]
            .arrivals
            .iter()
            .filter(|a| a.stop == stop)
            .count();
        let Some((_, range)) = self.next_party(c, stop, time, due + 1) else {
            let n = self.riders.len();
            return n..n;
        };
        for _ in 1..range.len() {
            let arrivals = &mut self.cabins[c].arrivals;
            if let Some(k) = arrivals.iter().position(|a| a.stop == stop) {
                arrivals.remove(k);
            }
        }
        for i in range.clone() {
            self.start_waiting(i, c, stop, time);
        }
        range
    }

    /// Adds the next party to board at `origin`, and returns where they get off
    /// and who they are.  `None` when everybody of a SeniorShopper group came.
    fn next_party(
        &mut self,
        c: usize,
        origin: usize,
        time: f64,
        room: usize,
    ) -> Option<(usize, std::ops::Range<usize>)> {
        if self.cabins[c].plan.outing.is_some() {
            return self.next_member(c, origin, time);
        }
        let destination = arrivals::destination(&mut self.rng, &self.cabins[c].plan, origin);
        let range = self.spawn(c, origin, destination, time, room, None);
        Some((destination, range))
    }

    /// Adds one party, up to `room` riders, without placing it.  `known` rides
    /// alone.
    pub(crate) fn spawn(
        &mut self,
        c: usize,
        origin: usize,
        destination: usize,
        time: f64,
        room: usize,
        known: Option<Person>,
    ) -> std::ops::Range<usize> {
        let cabin = &self.cabins[c];
        let cased = cabin.bus() && cabin.cars[0].bays.is_empty();
        let plan = &cabin.plan;
        let context = generate::Context {
            time,
            env: &self.env,
            rates: &self.settings.rates,
            plan,
            origin: &plan.stops[origin],
            destination: &plan.stops[destination],
            character: self.characters.route(&plan.route),
            baseline: self.characters.baseline.get(&Band::at(time)),
        };
        let Party { leader, companions } = match known {
            Some(leader) => Party {
                leader,
                companions: Vec::new(),
            },
            None => generate::party(&mut self.rng, &context, room - 1),
        };
        let to = &plan.stops[destination];
        let stop_name = spoken_stop(&to.name);
        let hour = hour_of(time) as f32;
        let heads = Heading::of(&context, &leader);
        let going_to = match plan.outing {
            Some(Outing::ToStore) => "the store".to_owned(),
            Some(Outing::Home) => "home".to_owned(),
            None => going_to(&mut self.rng, &leader, hour, heads),
        };
        let due = f64::from(to.arrival.0);
        let (deadline, starts) = deadline(&mut self.rng, &leader, &going_to, due);
        let connects = match self.characters.route(&plan.route) {
            Some(r) if r.destination(&to.name).is_some_and(|d| d.transfer()) => 0.75,
            Some(_) => 0.3,
            None => 0.45,
        };
        let flying = leader.purpose == Purpose::AirportDeparture && to.name.contains("Airport");
        let transfer = (!flying
            && !to.connections.is_empty()
            && self.rng.random::<f32>() < connects)
            .then(|| Transfer {
                route: to.connections[self.rng.random_range(0..to.connections.len())].clone(),
                departs: due + self.rng.random_range(100.0..720.0),
                minutes_to_next: [15, 15, 30, 30, 60][self.rng.random_range(0..5)],
            });
        let character = self.characters.route(&plan.route);
        let rate = |k| character.map_or(1.0, |r| r.situation(k, time));
        let noise = character.map_or(1.0, |r| r.crowd_noise)
            * match character.and_then(|r| r.tone(time)) {
                Some(CabinTone::Quiet) => 0.4,
                Some(CabinTone::Lively) => 1.4,
                None => 1.0,
            };
        let start = self.riders.len();
        let vehicle = cabin.id;
        let route = plan.route.clone();
        let place = Place::Ground {
            stop: Some(plan.stops[origin].stop),
            pos: plan.stops[origin].pos,
        };
        let leader_id = RiderId(self.next_id);
        for person in std::iter::once(leader).chain(companions) {
            let id = RiderId(self.next_id);
            self.next_id += 1;
            let mut rng =
                Pcg32::seed_from_u64(self.settings.seed ^ id.0.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let unwell = person.condition.unwell;
            let plan = Plan {
                phase: Phase::Waiting,
                path: VecDeque::new(),
                timer: 0.0,
                mind_at: self.clock + rng.random::<f64>(),
                think_at: self.clock + rng.random_range(3.0..30.0),
                idle_at: self.clock + rng.random_range(2.0..12.0),
                topic: None,
                own: Recent::default(),
                car: 0,
                door: 0,
                order: 0.0,
                wait_mark: 0,
                late_mark: 0,
                spot_at: 0.0,
                signaled: false,
                asked: false,
                helped: false,
                attended: false,
                lifted: false,
                rang: false,
                missed: false,
                shouted: false,
                bike_loaded: false,
                makes_way: false,
                tray: None,
                bike_bay: None,
                strapped: false,
                connection_worry: false,
                crowd_noted: false,
                turned_away: false,
                climate_noted: false,
                rough_noted: false,
                smooth_noted: false,
                stop_name: stop_name.clone(),
                complained: false,
                moved_early: false,
                meal: Meal::of(&person),
                loud: {
                    let grown = !person.is_child();
                    let roll = rng.random::<f32>() / noise;
                    let media = 0.003 * rate(SituationKind::LoudMedia);
                    if grown && roll < media {
                        Some(Disturbance::LoudMedia)
                    } else if grown && roll < media + 0.004 * rate(SituationKind::LoudCall) {
                        Some(Disturbance::LoudCall)
                    } else {
                        None
                    }
                },
                sleepy: rng.random::<f32>()
                    < 0.004
                        * rate(SituationKind::SleepingRider)
                        * (0.4 + 1.8 * person.condition.fatigue),
                uses_drugs: person.age > 17
                    && rng.random::<f32>()
                        < 0.0003 * rate(SituationKind::DrugUse) * self.settings.rates.incidents,
                ran: false,
                late: false,
                rest: None,
                remarked: false,
                bay: None,
                bag_since: 0.0,
                bag_turn: 0.0,
                bag_fretted: 0,
                bag_slot: None,
                presented: false,
                keeps_bags: false,
                keeps_small: None,
                stands: None,
                in_line: None,
                straight: None,
                bag_minded: false,
                canyon: Canyon::Before,
                asleep: false,
                left_behind: false,
                question: None,
                considered: false,
                off_here: None,
                other_route: None,
                starts: starts.clone(),
                emergency_at: unwell.then(|| time + rng.random_range(240.0..1500.0)),
                argue_until: LONG_AGO,
                cooled_at: LONG_AGO,
                unruly_until: LONG_AGO,
                stroller: Stroller::default(),
                promised: None,
                ticket: Default::default(),
                neighbor: None,
                rng,
            };
            self.riders.push(Rider {
                id,
                leader: (id != leader_id).then_some(leader_id),
                place,
                facing: 0.0,
                before: (place, 0.0),
                speed: 0.0,
                activity: Activity::new(ActivityKind::Stand, None),
                cues: Default::default(),
                seat: None,
                standing: None,
                securement: None,
                mind: Mind::new(&person),
                journey: Journey {
                    vehicle: Some(vehicle),
                    route: route.clone(),
                    origin: origin as u16,
                    destination: destination as u16,
                    going_to: going_to.clone(),
                    deadline,
                    transfer: transfer.clone(),
                    arrived: time,
                    boarded: None,
                },
                bags: baggage::pack(&mut self.rng, &person, cased),
                person,
                plan,
            });
        }
        start..self.riders.len()
    }

    fn start_waiting(&mut self, i: usize, c: usize, stop: usize, time: f64) {
        if self.goes_by_ramp(i) {
            self.riders[i].plan.order = time;
            self.wait_on_ramp(i, c, stop, self.clock - time > 30.0);
            return;
        }
        let s = &self.cabins[c].plan.stops[stop];
        let along = axes(s.heading).0;
        let heading = s.heading_beside();
        let left = axes(heading).1;
        let site = s.stop;
        let origin = s.pos;
        let bus = self.cabins[c].bus();
        let connections = s.connections.clone();
        let r = &self.riders[i];
        let group = r.leader.map_or(r.id.0, |l| l.0);
        // Companions share the leader's spot.
        let mut spot = Pcg32::seed_from_u64(group);
        let reach = if bus { 3.5 } else { 45.0 };
        let x = -1.0 - spot.random_range(0.0..reach);
        let y = -0.9 - spot.random_range(0.0..2.2);
        let nudge = (r.id.0 - group) as f64 * 0.7;
        let at = self.clear_of_fixtures(
            origin + (along * (x - nudge) + left * y).extend(0.0),
            (along * 0.35).extend(0.0),
        );
        let at = self.clear_of_solids(at);
        let side = if spot.random::<bool>() { 1.0 } else { -1.0 };
        let far = side * spot.random_range(22.0..40.0);
        let end = at + (along * far - left * 1.5).extend(0.0);
        let path = self.indoors(at, far);
        let mut path = path.unwrap_or_else(|| [self.set_out(end, at)].into());
        path.push_front(at);
        let from = path.pop_back().unwrap_or(at);
        path.make_contiguous().reverse();
        let r = &mut self.riders[i];
        r.plan.order = time;
        let early = self.clock - time > 30.0;
        r.place = Place::Ground {
            stop: Some(site),
            pos: if early { at } else { from },
        };
        r.facing = heading as f32 + std::f32::consts::FRAC_PI_2;
        if early {
            r.plan.phase = Phase::Waiting;
        } else {
            r.plan.phase = Phase::Arriving;
            r.plan.path = path;
            let kind = if r.person.wheeled() {
                ActivityKind::Roll
            } else {
                ActivityKind::Walk
            };
            r.activity = Activity::new(kind, None);
        }
        // Some of those at a shared stop want another route.  They come on top
        // of the trip's riders.
        if !connections.is_empty()
            && self.riders[i].leader.is_none()
            && self.rng.random::<f32>() < 0.12 * connections.len().min(3) as f32
        {
            let destination = arrivals::destination(&mut self.rng, &self.cabins[c].plan, stop);
            let extra = self.spawn(c, stop, destination, time, 1, None).start;
            let route = connections[self.rng.random_range(0..connections.len())].clone();
            let step = (along * 0.35).extend(0.0);
            let pos = self.clear_of_fixtures(at - step * 4.0, step);
            let pos = self.clear_of_solids(pos);
            let r = &mut self.riders[extra];
            r.journey.route.clone_from(&route);
            r.plan.other_route = Some(route);
            r.plan.order = time;
            r.place = Place::Ground {
                stop: Some(site),
                pos,
            };
        }
    }

    pub(crate) fn emit(&mut self, i: usize, kind: EventKind) {
        let r = &self.riders[i];
        let vehicle = match r.place {
            Place::Aboard { vehicle, .. } => Some(vehicle),
            Place::Ground { .. } => r.journey.vehicle.filter(|_| {
                !matches!(
                    r.plan.phase,
                    Phase::Arriving | Phase::Waiting | Phase::Leaving | Phase::Gone
                )
            }),
        };
        self.events.push(Event {
            time: self.clock,
            rider: r.id,
            vehicle,
            kind,
        });
    }

    pub(crate) fn say(&mut self, i: usize, act: Act, to: Option<Listener>) {
        self.ask(i, act, to, None);
    }

    pub(crate) fn ask(
        &mut self,
        i: usize,
        act: Act,
        to: Option<Listener>,
        question: Option<Question>,
    ) {
        let hour = hour_of(self.clock) as f32;
        let r = &mut self.riders[i];
        let words = Words {
            stop: r.plan.stop_name.clone(),
            route: r.journey.route.clone(),
            other: r
                .plan
                .other_route
                .clone()
                .or_else(|| r.journey.transfer.as_ref().map(|t| t.route.clone())),
            bag: r
                .bags
                .iter()
                .find(|b| b.kind != BagKind::SkiPoles)
                .map(Bag::mine),
            small: r
                .bags
                .iter()
                .find(|b| b.kind == BagKind::CarryOn)
                .map(Bag::mine),
            ticket: r.plan.ticket.due(),
            hour,
        };
        let chatter = matches!(act, Act::PhoneChat | Act::SmallTalk | Act::Muse);
        if let Some(s) = speech::say(&mut r.plan.rng, &r.person, act, to, question, &words) {
            if chatter {
                if r.plan.own.contains(&s.text) || self.shared.contains(&s.text) {
                    return;
                }
                r.plan.own.keep(&s.text);
                self.shared.remember(&s.text);
            }
            self.emit(i, EventKind::Spoke(s));
        }
    }

    /// Multiplier of a situation's average rate on the rider's route.
    pub(crate) fn rate(&self, i: usize, kind: SituationKind) -> f32 {
        self.characters
            .route(&self.riders[i].journey.route)
            .map_or(1.0, |r| r.situation(kind, self.clock))
    }

    /// Something that riders of the route talk about, to follow `about`.
    pub(crate) fn topic(&mut self, i: usize) -> Option<String> {
        let r = &mut self.riders[i];
        let topics = &self.characters.route(&r.journey.route)?.topics;
        let t = topics.get(r.plan.rng.random_range(0..topics.len().max(1)))?;
        if t.text.contains("morning") && hour_of(self.clock) > 12.0 {
            return None;
        }
        Some(mid_sentence(&t.text))
    }

    /// Records an appraisal, in proportion to temperament.  In a storm, riders
    /// forgive lateness.
    pub(crate) fn feel(&mut self, i: usize, cause: Cause, emotion: Emotion, delta: f32) {
        let r = &mut self.riders[i];
        let t = r.person.personality;
        let k = match emotion {
            Emotion::Frustrated | Emotion::Angry | Emotion::Bored => 1.4 - 0.8 * t.patience,
            Emotion::Anxious | Emotion::Afraid | Emotion::Embarrassed => 0.65 + 0.7 * t.worry,
            Emotion::Grateful => 0.6 + 0.6 * t.kindness,
            _ => 1.0,
        };
        let storm = self.env.slick()
            && matches!(
                cause,
                Cause::BusLate { .. }
                    | Cause::RunningLate { .. }
                    | Cause::Storm { .. }
                    | Cause::ArrivingLate { .. }
            );
        let delta = delta * k * if storm { 0.45 } else { 1.0 };
        r.mind.feel(self.clock, cause, emotion, delta);
        let salience = delta.abs();
        if salience > 0.05 && r.plan.topic.is_none_or(|t| salience >= t.2) {
            r.plan.topic = Some((cause, emotion, salience));
            let soon = self.clock + r.plan.rng.random_range(0.4..2.8);
            r.plan.think_at = r.plan.think_at.min(soon);
        }
    }

    pub(crate) fn set_activity(&mut self, i: usize, kind: ActivityKind, duration: Option<f32>) {
        let r = &mut self.riders[i];
        if r.activity.kind != kind || duration.is_some() {
            r.activity = Activity::new(kind, duration);
        }
    }

    /// Puts a rider straight into a seat or a standing spot.
    fn place_aboard(&mut self, i: usize, c: usize, car: usize) {
        let vehicle = self.cabins[c].id;
        let r = &mut self.riders[i];
        r.plan.car = car;
        r.plan.phase = Phase::Riding;
        r.place = Place::Aboard {
            vehicle,
            car: car as u8,
            pos: Vec3::ZERO,
        };
        self.cabins[c].load += 1;
        if self.riders[i].person.bike() {
            let last = match self.cabins[c].bike_door() {
                Some(_) => self.cabins[c].bike_slots().max(1) - 1,
                None => crate::interior::RACK_TRAYS.len() - 1,
            };
            self.riders[i].plan.tray = Some(self.cabins[c].bikes.len().min(last) as u8);
            self.cabins[c].bikes.push(self.riders[i].id);
            self.riders[i].plan.bike_loaded = true;
        }
        if self.riders[i].person.stroller() {
            self.riders[i].plan.stroller = if self.riders[i].person.needs_stroller_open() {
                Stroller::Allowed
            } else {
                Stroller::Folded
            };
        }
        if self.riders[i].person.takes_area() {
            let id = self.riders[i].id;
            if let Some(k) = self.cabins[c].areas[car].iter().position(Option::is_none) {
                self.cabins[c].areas[car][k] = Some(id);
                let area = self.cabins[c].cars[car].securements[k];
                let bus = self.cabins[c].bus();
                let r = &mut self.riders[i];
                r.securement = Some(k as u8);
                r.plan.strapped = bus && r.person.securement == SecurementPreference::Straps;
                r.place = Place::Aboard {
                    vehicle,
                    car: car as u8,
                    pos: area.pos,
                };
                self.settle(i, c);
                for j in self.in_area(c, car, k) {
                    self.claim_place(j, c, true);
                }
                return;
            }
        }
        self.claim_place(i, c, true);
        self.settle(i, c);
    }

    /// Takes the seat or spot that suits the rider best.  Returns where it is.
    pub(crate) fn claim_place(&mut self, i: usize, c: usize, teleport: bool) -> Vec3 {
        let car = self.riders[i].plan.car;
        self.release_place(i, c);
        let id = self.riders[i].id;
        let seat = self.riders[i]
            .plan
            .promised
            .take()
            .filter(|(k, s)| *k == car && self.cabins[c].seats[car][usize::from(*s)].is_none())
            .map(|(_, s)| usize::from(s))
            .or_else(|| self.choose_seat(i, c, true));
        let stand = if seat.is_none() {
            self.choose_stand(i, c)
        } else {
            None
        };
        let seat = match stand {
            Some(_) => None,
            None => seat.or_else(|| self.choose_seat(i, c, false)),
        };
        let pos = if let Some(s) = seat {
            self.cabins[c].seats[car][s] = Some(id);
            self.riders[i].seat = Some(s as u16);
            self.cabins[c].cars[car].seats[s].pos
        } else if let Some(s) = stand {
            self.cabins[c].stands[car][s] = Some(id);
            self.riders[i].standing = Some(s as u16);
            self.cabins[c].cars[car].standing[s].pos
        } else {
            // Carried past the stop, after somebody else took the place.
            let Place::Aboard { pos, .. } = self.riders[i].place else {
                return Vec3::ZERO;
            };
            pos
        };
        if teleport && let Place::Aboard { pos: p, .. } = &mut self.riders[i].place {
            *p = pos;
        }
        pos
    }

    pub(crate) fn release_place(&mut self, i: usize, c: usize) {
        let r = &mut self.riders[i];
        let car = r.plan.car;
        let cabin = &mut self.cabins[c];
        if let Some(s) = r.seat.take() {
            cabin.seats[car][usize::from(s)] = None;
        }
        if let Some(s) = r.standing.take() {
            cabin.stands[car][usize::from(s)] = None;
        }
        if let Some(s) = r.securement.take() {
            cabin.areas[car][usize::from(s)] = None;
        }
    }

    /// `picky` riders may prefer to stand.
    fn choose_seat(&mut self, i: usize, c: usize, picky: bool) -> Option<usize> {
        let car = self.riders[i].plan.car;
        let cabin = &self.cabins[c];
        let interior = &cabin.cars[car];
        let taken = &cabin.seats[car];
        let companion_seat = self.riders[i]
            .leader
            .and_then(|l| self.index(l))
            .and_then(|l| self.riders[l].seat);
        let r = &self.riders[i];
        let Place::Aboard { pos: from, .. } = r.place else {
            return None;
        };
        let needs = r.person.needs_priority_seat();
        let stroller = r.person.stroller();
        let free = taken.iter().filter(|s| s.is_none()).count();
        let stops_left = usize::from(r.journey.destination).saturating_sub(cabin.next_stop);
        let mut rng = r.plan.rng.clone();
        let restless = picky && !needs && !r.person.is_child() && r.person.condition.fatigue < 0.5;
        if restless && (rng.random::<f32>() < if stops_left <= 2 { 0.25 } else { 0.03 }) {
            self.riders[i].plan.rng = rng;
            return None;
        }
        let mut best: Option<(f32, usize)> = None;
        for (s, seat) in interior.seats.iter().enumerate() {
            if taken[s].is_some() {
                continue;
            }
            if cabin.folded(car, s) {
                continue;
            }
            let distance = (seat.pos.x - from.x).abs();
            let near = needs || stroller;
            let mut score = -if near { 0.45 } else { 0.10 } * distance;
            if seat.window {
                score += 0.4;
            }
            if let Some(b) = seat.beside {
                match taken[usize::from(b)] {
                    Some(_) if companion_seat == Some(b) => score += 4.0,
                    Some(_) => score -= 1.8 - 0.8 * r.person.personality.sociability,
                    None if companion_seat.is_none() => score += 0.3,
                    None => {}
                }
            }
            match seat.kind {
                SeatKind::Priority if needs => score += 2.0,
                SeatKind::Priority => score -= 1.4 * r.person.personality.kindness,
                SeatKind::Flip(_) if needs => score += 0.6,
                SeatKind::Flip(_) => score -= 0.9,
                SeatKind::Regular => {}
            }
            // Strollers go behind the priority seats.
            if stroller && seat.kind != SeatKind::Regular {
                score -= 4.0;
            }
            score += 0.6 * rng.random::<f32>();
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, s));
            }
        }
        let (score, s) = best?;
        self.riders[i].plan.rng = rng;
        // Rather than squeeze in beside a stranger, some would stand.
        if restless && free < 6 && score < -2.6 {
            return None;
        }
        Some(s)
    }

    fn choose_stand(&mut self, i: usize, c: usize) -> Option<usize> {
        let car = self.riders[i].plan.car;
        let Place::Aboard { pos, .. } = self.riders[i].place else {
            return None;
        };
        let cabin = &self.cabins[c];
        let rng = &mut self.riders[i].plan.rng;
        let spots = &cabin.cars[car].standing;
        let farther = rng.random_range(1.0..6.0);
        spots
            .iter()
            .enumerate()
            .filter(|(s, _)| cabin.stands[car][*s].is_none())
            .min_by(|a, b| {
                let d = |p: Vec3| ((pos.x - p.x).abs() - farther).abs();
                d(a.1.pos).total_cmp(&d(b.1.pos))
            })
            .map(|(s, _)| s)
    }
}

/// What the stops at either end say about the direction of the errand.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Heading {
    Outbound,
    Homeward,
    Unknown,
    /// Up to the ski area, or back from it.
    Eldora,
}

impl Heading {
    fn of(c: &generate::Context, p: &Person) -> Self {
        let airport = |s: &TripStop| s.name.contains("Airport");
        let draws = |s: &TripStop| {
            c.character
                .and_then(|r| r.destination(&s.name))
                .is_some_and(|d| d.draws(p.purpose))
        };
        let bought = p.has(|i| matches!(i, Item::GroceryBags { .. } | Item::FoldingCart));
        // Nobody goes home from school or work at the start of the day.
        let starting = matches!(
            p.purpose,
            Purpose::School | Purpose::College | Purpose::WorkCommute
        ) && c.time < 11.0 * 3600.0;
        let shopped = p.purpose == Purpose::Shopping && p.has(|i| *i == Item::ToteBag);
        if c.origin.name.contains("Eldora Mountain")
            || airport(c.origin)
            || (bought && p.purpose == Purpose::Groceries)
            || shopped
        {
            Self::Homeward
        } else if c.destination.name.contains("Eldora Mountain")
            && p.purpose != Purpose::WorkCommute
        {
            Self::Eldora
        } else if airport(c.destination) || (draws(c.destination) && !draws(c.origin)) || starting {
            Self::Outbound
        } else if draws(c.origin) && !draws(c.destination) {
            Self::Homeward
        } else {
            Self::Unknown
        }
    }
}

fn going_to(rng: &mut Pcg32, p: &Person, hour: f32, heads: Heading) -> String {
    if heads == Heading::Eldora {
        return "Eldora".to_owned();
    }
    let late = hour > 13.0;
    let home = |rng: &mut Pcg32, chance: f32| rng.random::<f32>() < chance;
    let pick = |rng: &mut Pcg32, list: &[&str]| list[rng.random_range(0..list.len())].to_owned();
    let homeward = match p.purpose {
        Purpose::Shelter => return "nowhere in particular".to_owned(),
        Purpose::AirportDeparture => false,
        Purpose::AirportArrival => home(rng, 0.5),
        Purpose::AirportWork if heads != Heading::Unknown => heads == Heading::Homeward,
        Purpose::Leisure if heads == Heading::Homeward => true,
        _ if heads == Heading::Homeward => home(rng, 0.92),
        _ if heads == Heading::Outbound => home(rng, 0.08),
        Purpose::WorkCommute | Purpose::School | Purpose::College | Purpose::AirportWork => {
            home(rng, if late { 0.85 } else { 0.06 })
        }
        Purpose::NightShift => home(
            rng,
            // Night shifts start in the evening and end in the morning.
            if (4.5..14.0).contains(&hour) {
                0.97
            } else {
                0.05
            },
        ),
        Purpose::Sightseeing => home(rng, if late { 0.4 } else { 0.0 }),
        Purpose::JobInterview => home(rng, 0.4),
        // Nobody starts a visit or an errand late at night.
        _ if !(5.0..21.0).contains(&hour) => home(rng, 0.96),
        _ => home(rng, if late { 0.6 } else { 0.25 }),
    };
    if homeward {
        return "home".to_owned();
    }
    match p.purpose {
        Purpose::WorkCommute | Purpose::NightShift | Purpose::AirportWork => "work".to_owned(),
        Purpose::School => "school".to_owned(),
        Purpose::College => "class".to_owned(),
        Purpose::Medical => pick(
            rng,
            &[
                "my appointment",
                "the clinic",
                "physical therapy",
                "the lab",
            ],
        ),
        Purpose::Groceries => pick(rng, &["the store", "King Soopers", "the market"]),
        Purpose::Shopping => pick(rng, &["the mall", "the thrift store", "the shoe store"]),
        Purpose::Errand => pick(
            rng,
            &[
                "the bank",
                "the DMV",
                "the post office",
                "the library",
                "the pharmacy",
            ],
        ),
        Purpose::Visiting => pick(
            rng,
            &[
                "my sister's",
                "my mom's",
                "a friend's place",
                "my grandson's",
            ],
        ),
        Purpose::Leisure => pick(rng, &["dinner", "the movies", "a show", "the park"]),
        Purpose::SportsEvent => "the game".to_owned(),
        Purpose::AirportDeparture => "my flight".to_owned(),
        Purpose::AirportArrival => "the hotel".to_owned(),
        Purpose::Sightseeing => pick(rng, &["the museum", "Union Station", "the art museum"]),
        Purpose::JobInterview => "the interview".to_owned(),
        Purpose::Worship => pick(rng, &["church", "the service"]),
        Purpose::Shelter => "nowhere in particular".to_owned(),
    }
}

/// Lowers the first letter, except in a name.
fn mid_sentence(text: &str) -> String {
    const NAMES: &[&str] = &[
        "Bears",
        "Bound",
        "Casa",
        "Cherry",
        "Clear",
        "East",
        "Grant",
        "Knights",
        "Longmont",
        "Montbello",
        "Northfield",
        "Saturday",
        "Sunday",
        "Tuesday",
        "Water",
    ];
    let word = text.split([' ', ',']).next().unwrap_or(text);
    let shouted = word.len() > 1
        && word
            .chars()
            .skip(1)
            .any(|c| c.is_uppercase() || c.is_numeric());
    let named = NAMES.contains(&word) && !text.starts_with("Bears in");
    if shouted || named || text.starts_with("A Line") || text.starts_with("C or") {
        return text.to_owned();
    }
    let mut chars = text.chars();
    chars
        .next()
        .map_or(String::new(), |c| c.to_lowercase().chain(chars).collect())
}

/// When the rider must reach the stop, and when the appointment starts.
fn deadline(
    rng: &mut Pcg32,
    p: &Person,
    going_to: &str,
    due: f64,
) -> (Option<f64>, Option<String>) {
    let strict = match p.purpose {
        Purpose::WorkCommute | Purpose::AirportWork => 0.75,
        Purpose::NightShift | Purpose::School | Purpose::JobInterview => 0.95,
        Purpose::College | Purpose::AirportDeparture => 0.8,
        Purpose::Medical if going_to != "the lab" => 0.9,
        Purpose::Worship | Purpose::SportsEvent => 0.6,
        _ => 0.0,
    };
    if going_to == "home" || rng.random::<f32>() >= strict {
        return (None, None);
    }
    let flying = p.purpose == Purpose::AirportDeparture;
    // Bags close 45 minutes before a flight.
    let walk = if flying {
        2700.0
    } else {
        rng.random_range(120.0..420.0)
    };
    // Careful people leave more of a margin.
    let margin = 60.0 + 1500.0 * rng.random::<f64>().powi(2) * f64::from(0.6 + p.personality.worry);
    let (margin, step) = if flying {
        (margin + rng.random_range(900.0..5400.0), 300.0)
    } else {
        (margin, 900.0)
    };
    let starts = ((due + walk + margin) / step).ceil() * step;
    let clock = (starts as i64 / 60).rem_euclid(24 * 60);
    let hour = (clock / 60 + 11) % 12 + 1;
    (
        Some(starts - walk),
        Some(format!("{hour}:{:02}", clock % 60)),
    )
}
