//! Drives a vehicle along its trip plan without physics, for examples, tests,
//! and vehicles out of sight.

use glam::{DQuat, DVec3};
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;
use rtd_core::network::{Mode, StopIx};
use rtd_core::ridership::Basis;
use rtd_core::time::ServiceTime;
use rtd_core::vehicle::{VehicleSpec, VehicleState};

use crate::trip::axes;
use crate::{Amenities, Motion, TripPlan, TripStop, VehicleId, VehicleInput, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Gentle, and waits until riders are settled.
    Careful,
    /// Brakes and turns hard, and pulls out while riders look for seats.
    Harsh,
}

/// Seven stops on Colfax with invented counts, for use without a network pack.
pub fn sample_plan(start: i32) -> TripPlan {
    let names = [
        ("Union Station", 9.0, 0.0),
        ("Colfax Ave & Broadway", 5.0, 2.0),
        ("E Colfax Ave & N Downing St", 4.0, 2.0),
        ("E Colfax Ave & N York St", 3.0, 3.0),
        ("E Colfax Ave & Colorado Blvd", 3.0, 4.0),
        ("E Colfax Ave & Quebec St", 2.0, 5.0),
        ("E Colfax Ave & Peoria St", 0.0, 10.0),
    ];
    let mut load = 0.0;
    let stops = names
        .iter()
        .enumerate()
        .map(|(i, (name, on, off))| {
            load += on - off;
            let dist = 1100.0 * i as f32;
            let time = ServiceTime(start + 210 * i as i32);
            TripStop {
                stop: StopIx(i as u32),
                name: (*name).to_owned(),
                pos: DVec3::new(f64::from(dist), 0.0, 0.0),
                heading: 0.0,
                dist,
                arrival: time,
                departure: time,
                pickup: true,
                bays_closed: false,
                platform_left: false,
                high_block: Vec::new(),
                drop_off: true,
                boardings: *on,
                alightings: *off,
                load,
                amenities: Amenities {
                    shelter: i % 2 == 0,
                    bench: i % 2 == 0,
                    lit: true,
                    ..Default::default()
                },
                connections: if i % 2 == 0 {
                    vec!["40".to_owned()]
                } else {
                    Vec::new()
                },
            }
        })
        .collect();
    TripPlan {
        route: "15".to_owned(),
        headsign: "Peoria".to_owned(),
        mode: Mode::Bus,
        headway: 900.0,
        basis: Basis::Modeled,
        fare_free: false,
        outing: None,
        stops,
    }
}

pub struct ScriptedDriver {
    pub id: VehicleId,
    pub style: Style,
    /// Seconds behind schedule that the driver never makes up.
    pub lateness: f64,
    pub cabin_temperature: f32,
    /// Drives past this stop, whoever wants it.
    pub skips: Option<usize>,
    pub deploys_ramp: bool,
    /// Opens a train to platforms on both sides.
    pub opens_both_sides: bool,
    /// Stops for customers who ask to get off between stops.
    pub lets_off: bool,
    plan: TripPlan,
    doors: Vec<bool>,
    car_length: f64,
    cars: usize,
    dist: f32,
    speed: f32,
    door: f32,
    ramp: f32,
    kneel: f32,
    bay: f32,
    bays: usize,
    /// Next stop, or the stop where the vehicle stands.
    stop: usize,
    standing: Option<f64>,
    leaving: bool,
    corner: f32,
    motion: Motion,
    rng: Pcg32,
}

impl ScriptedDriver {
    /// Starts at `plan.stops[from]`.
    pub fn new(
        id: VehicleId,
        spec: &VehicleSpec,
        cars: usize,
        plan: &TripPlan,
        from: usize,
    ) -> Self {
        let bus = plan.mode == Mode::Bus;
        Self {
            id,
            style: Style::Careful,
            lateness: 0.0,
            cabin_temperature: 21.0,
            skips: None,
            deploys_ramp: true,
            opens_both_sides: false,
            lets_off: true,
            doors: spec.doors.iter().map(|d| bus || d.right_side).collect(),
            car_length: f64::from(spec.length),
            cars,
            dist: plan.stops[from].dist,
            plan: plan.clone(),
            speed: 0.0,
            door: 0.0,
            ramp: 0.0,
            kneel: 0.0,
            bay: 0.0,
            bays: spec.luggage_doors.len(),
            stop: from,
            standing: Some(f64::NEG_INFINITY),
            leaving: false,
            corner: 400.0,
            motion: Motion::default(),
            rng: Pcg32::seed_from_u64(u64::from(id.0) + 77),
        }
    }

    pub fn finished(&self) -> bool {
        self.stop + 1 == self.plan.stops.len() && self.leaving
    }

    pub fn dist(&self) -> f32 {
        self.dist
    }

    /// Advances the vehicle, and then the world, by one step.
    pub fn step(&mut self, world: &World, clock: f64, dt: f32) -> Vec<VehicleState> {
        self.motion = Motion::default();
        if let Some(since) = self.standing {
            self.stand(world, clock, since, dt);
        } else {
            self.drive(world, clock, dt);
        }
        self.states()
    }

    pub fn input<'a>(&self, cars: &'a [VehicleState]) -> VehicleInput<'a> {
        VehicleInput {
            id: self.id,
            dist: self.dist,
            cars,
            motion: self.motion,
            cabin_temperature: self.cabin_temperature,
            lift_ground: 0.0,
        }
    }

    fn stand(&mut self, world: &World, clock: f64, since: f64, dt: f32) {
        let s = &self.plan.stops[self.stop];
        let departs = f64::from(s.departure.0) + self.lateness;
        // A real operator comes before the doors move.
        let bay = match world.bay_in_hand(self.id) {
            Some((_, opens)) => f32::from(u8::from(opens)),
            None if world.attendant(self.id).is_some() => self.bay.round(),
            None => f32::from(u8::from(world.bags_wait(self.id))),
        };
        self.bay += (bay - self.bay).clamp(-dt / 1.6, dt / 1.6);
        let first = since == f64::NEG_INFINITY;
        if first && clock < departs - 240.0 {
            return;
        }
        let wanted = world.ramp_wanted(self.id) || world.plate_wanted(self.id);
        let needs_ramp = self.deploys_ramp && wanted;
        let patient = self.patient(world);
        self.leaving &= !patient;
        if self.leaving {
            // The ramp stows before the doors close.
            self.ramp = (self.ramp - dt / 6.0).max(0.0);
            self.kneel = (self.kneel - dt / 3.0).max(0.0);
            if self.ramp <= 0.0 {
                self.door = (self.door - dt / 2.0).max(0.0);
            }
            if self.door <= 0.0 && self.stop + 1 < self.plan.stops.len() {
                self.standing = None;
                self.leaving = false;
                self.stop += 1;
                self.corner = self.rng.random_range(250.0..900.0);
            }
            return;
        }
        self.door = (self.door + dt / 1.5).min(1.0);
        self.kneel = (self.kneel + dt / 3.0).min(1.0);
        if needs_ramp && self.door >= 1.0 {
            self.ramp = (self.ramp + dt / 6.0).min(1.0);
        }
        let dwell = clock - since;
        let busy = match self.style {
            Style::Careful => world.at_doors(self.id).count() + world.unsettled(self.id),
            Style::Harsh => world.at_doors(self.id).count(),
        };
        let blocked = needs_ramp
            || patient
            || world.person_at_bay(self.id)
            || world.settings.automatic_operator && world.bags_wait(self.id)
            || world.attendant(self.id).is_some()
            || world.cabin(self.id).is_some_and(|c| c.person_at_bike_rack);
        let early = departs - clock > if first { 0.0 } else { 45.0 };
        let last = self.stop + 1 == self.plan.stops.len();
        let done = busy == 0 && !blocked && dwell > 4.0 && (last || !early);
        if done || (dwell > 480.0 && !first && !patient) {
            self.leaving = true;
        }
    }

    /// Somebody hurt has yet to leave with the paramedics.
    fn patient(&self, world: &World) -> bool {
        world.aboard(self.id).any(|r| r.hurt() || r.plan.attended)
    }

    /// Whether anybody wants the stop.
    fn wanted(&self, world: &World, stop: usize) -> bool {
        if self.skips == Some(stop) {
            return false;
        }
        let last = stop + 1 == self.plan.stops.len();
        if !last && world.may_pass(self.id, stop) {
            return false;
        }
        let Some(cabin) = world.cabin(self.id) else {
            return last;
        };
        last || cabin.serves_every_stop()
            || (cabin.stop_requested && cabin.next_stop == stop)
            || world.waiting(self.plan.stops[stop].stop).any(|r| {
                r.journey.vehicle == Some(self.id) && usize::from(r.journey.origin) == stop
            })
    }

    fn drive(&mut self, world: &World, clock: f64, dt: f32) {
        let harsh = self.style == Style::Harsh;
        let (gain, brake) = if harsh { (1.7, 3.1) } else { (0.95, 1.0) };
        let target = &self.plan.stops[self.stop];
        let left = target.dist - self.dist;
        let time = f64::from(target.arrival.0) + self.lateness - clock;
        let needed = f64::from(left) / (time - 6.0).max(4.0);
        let top = if left > 2500.0 { 29.0 } else { 15.6 };
        let cruise = (needed as f32 * 1.15).clamp(6.0, top);
        let before = self.speed;
        let lets_off = self.lets_off && world.off_here(self.id).is_some() || self.patient(world);
        if lets_off || self.door > 0.0 {
            self.speed = (self.speed - brake * dt).max(0.0);
            let open = lets_off && self.speed == 0.0;
            let swing = if open { dt / 1.5 } else { -dt / 2.0 };
            self.door = (self.door + swing).clamp(0.0, 1.0);
            self.dist += 0.5 * (before + self.speed) * dt;
            self.motion.longitudinal = (self.speed - before) / dt;
            return;
        }
        let stopping = self.speed * self.speed / (2.0 * brake);
        if left <= stopping + 0.5 && self.wanted(world, self.stop) {
            // Ends at the stop, and eases off at the last.
            let need = self.speed * self.speed / (2.0 * left.max(0.3));
            self.speed = (self.speed - need.min(brake * 1.1) * dt).max(0.0);
            if self.speed < 0.25 || left < 0.05 {
                self.motion.longitudinal = (self.speed - before) / dt;
                self.speed = 0.0;
                self.standing = Some(clock);
                return;
            }
        } else if left <= 0.0 {
            // Nobody wants the stop.
            if self.stop + 1 < self.plan.stops.len() {
                self.stop += 1;
            }
        } else if self.speed < cruise {
            self.speed = (self.speed + gain * dt).min(cruise);
        } else {
            self.speed = (self.speed - 0.6 * dt).max(cruise);
        }
        self.dist += 0.5 * (before + self.speed) * dt;
        self.motion.longitudinal = (self.speed - before) / dt;
        self.corner -= self.speed * dt;
        if self.corner < 0.0 {
            // Each corner lasts about 25 meters.
            self.motion.lateral = if harsh { 2.7 } else { 1.1 };
            if self.corner < -25.0 {
                self.corner = self.rng.random_range(250.0..900.0);
            }
        }
    }

    fn states(&self) -> Vec<VehicleState> {
        let stops = &self.plan.stops;
        let near = stops.iter().min_by(|a, b| {
            (a.dist - self.dist)
                .abs()
                .total_cmp(&(b.dist - self.dist).abs())
        });
        let Some(s) = near else { return Vec::new() };
        // Straight past the nearest stop, with the curb side at the stop.
        let (along, left) = axes(s.heading);
        let front = s.pos.truncate() + along * f64::from(self.dist - s.dist) + left * 1.7;
        (0..self.cars)
            .map(|k| VehicleState {
                position: (front - along * self.car_length * k as f64).extend(s.pos.z),
                orientation: DQuat::from_rotation_z(s.heading),
                velocity: DVec3::ZERO,
                speed: self.speed,
                acceleration: self.motion.longitudinal,
                lateral_acceleration: self.motion.lateral,
                articulation: 0.0,
                steer_angle: 0.0,
                wheel_rotation: Vec::new(),
                suspension: Vec::new(),
                doors: self
                    .doors
                    .iter()
                    .map(|d| {
                        if *d || self.opens_both_sides {
                            self.door
                        } else {
                            0.0
                        }
                    })
                    .collect(),
                luggage_doors: vec![self.bay; self.bays],
                kneel: self.kneel,
                ramp: self.ramp,
                engine_rpm: 0.0,
                gear_number: 0,
                air_pressure: [120.0; 2],
                interlock: self.door > 0.0,
                wheel_slip: false,
                load_mass: 0.0,
            })
            .collect()
    }
}
