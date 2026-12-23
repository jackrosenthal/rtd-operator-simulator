//! A bus on a straight street, driven by a script.
#![allow(dead_code)]

use glam::{DQuat, DVec3};
use rtd_core::network::Mode;
use rtd_core::time::ServiceTime;
use rtd_core::vehicle::{Blinker, Controls, Gear, VehicleClass, VehicleState};
use rtd_ops::input::*;
use rtd_ops::output::{Notice, NoticeKind};
use rtd_ops::plan::*;
use rtd_ops::{Operations, Setup, StartAt};

pub const DT: f64 = 0.1;
const MPH: f64 = 0.44704;

/// Seconds between stops, 500 meters apart.
pub const LEG: i32 = 75;
pub const SPACING: f64 = 500.0;

pub fn bus() -> Vehicle {
    Vehicle {
        number: "6501".into(),
        class: VehicleClass::TransitBus,
        length: 12.4,
        combustion: true,
        bike_rack: true,
        cars: 1,
        doors_right: vec![true, true],
        announcements: true,
    }
}

/// A trip along x, from `x` meters, with a timepoint at both ends and at every
/// third stop.
pub fn trip(route: &str, headsign: &str, x: f64, start: ServiceTime, names: &[&str]) -> TripPlan {
    let stops = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let t = start + LEG * i as i32;
            StopPlan {
                id: format!("{name}/{route}"),
                name: (*name).into(),
                gate: None,
                dist: 20.0 + SPACING * i as f64,
                arrival: t,
                departure: t,
                timepoint: i % 3 == 0 || i + 1 == names.len(),
                pickup: i + 1 < names.len(),
                drop_off: i > 0,
                bays_closed: false,
                placement: Placement::NearSide,
                announce: true,
                connections: Vec::new(),
                downtown: false,
                night_stop_core: false,
                free_running: FreeRunning::No,
            }
        })
        .collect();
    let length = 40.0 + SPACING * (names.len() - 1) as f64;
    TripPlan {
        id: format!("{route}-{start}"),
        trip: None,
        route: route.into(),
        headsign: headsign.into(),
        mode: Mode::Bus,
        class: ServiceClass::Local,
        path: vec![[x as f32, 0.0, 0.0], [(x + length) as f32, 0.0, 0.0]],
        path_dist: vec![0.0, length as f32],
        stops,
        mountain: None,
    }
}

pub fn assignment(trips: Vec<TripPlan>) -> Assignment {
    let first = trips[0].start();
    let last = trips[trips.len() - 1].end();
    Assignment {
        run: "1501".into(),
        employee: "21070".into(),
        pieces: vec![Piece {
            block: "15 1".into(),
            vehicle: bus(),
            start: Start::PullOut {
                division: "East Metro".into(),
                at: first + -600,
            },
            trips,
            end: End::PullIn {
                division: "East Metro".into(),
                at: last + 900,
            },
        }],
        rest_before: Some(12.0),
    }
}

pub struct Rig {
    pub ops: Operations,
    pub time: f64,
    pub x: f64,
    pub speed: f64,
    accel: f64,
    pub controls: Controls,
    pub vehicle: VehicleState,
    pub around: Surroundings,
    pub cabin: Cabin,
    pub events: Vec<Event>,
    pub notices: Vec<Notice>,
    /// Position of the first stop of each trip.
    origins: Vec<f64>,
}

impl Rig {
    pub fn new(setup: Setup, start: StartAt) -> Self {
        let origins = setup
            .assignment
            .pieces
            .iter()
            .flat_map(|p| &p.trips)
            .map(|t| f64::from(t.path[0][0]))
            .collect();
        let ops = Operations::new(setup, start).unwrap();
        let mut rig = Self {
            time: ops.time(),
            x: 0.0,
            speed: 0.0,
            accel: 0.0,
            controls: Controls {
                gear: Gear::Drive,
                interior_lights: true,
                headlights: true,
                deadman_held: true,
                doors_open: vec![false; 2],
                luggage_doors_open: vec![false; 4],
                ..Controls::default()
            },
            vehicle: VehicleState {
                position: DVec3::ZERO,
                orientation: DQuat::IDENTITY,
                velocity: DVec3::ZERO,
                speed: 0.0,
                acceleration: 0.0,
                lateral_acceleration: 0.0,
                articulation: 0.0,
                steer_angle: 0.0,
                wheel_rotation: Vec::new(),
                suspension: Vec::new(),
                doors: vec![0.0; 2],
                luggage_doors: vec![0.0; 4],
                kneel: 0.0,
                ramp: 0.0,
                engine_rpm: 700.0,
                gear_number: 1,
                air_pressure: [120.0; 2],
                interlock: false,
                wheel_slip: false,
                load_mass: 0.0,
            },
            around: Surroundings {
                speed_limit: Some((35.0 * MPH) as f32),
                curb_gap: Some(0.1),
                full_daylight: Some(true),
                air_temperature: Some(10.0),
                connection_in_sight: Some(false),
                ..Surroundings::default()
            },
            cabin: Cabin {
                seat_belt: Some(true),
                ..Cabin::default()
            },
            events: Vec::new(),
            notices: Vec::new(),
            origins,
            ops,
        };
        if let StartAt::Trip { trip, stop } = start {
            rig.x = rig.stop_x(trip, stop) - 0.9;
        }
        rig
    }

    pub fn stop_x(&self, trip: usize, stop: usize) -> f64 {
        self.origins[trip] + self.ops.trip_plan(trip).stops[stop].dist
    }

    pub fn tick(&mut self) {
        self.time += DT;
        self.x += self.speed * DT;
        self.vehicle.position.x = self.x;
        self.vehicle.speed = self.speed as f32;
        for (d, &open) in self.vehicle.doors.iter_mut().zip(&self.controls.doors_open) {
            *d = f32::from(u8::from(open));
        }
        for (d, &open) in
            (self.vehicle.luggage_doors.iter_mut()).zip(&self.controls.luggage_doors_open)
        {
            *d = f32::from(u8::from(open));
        }
        self.vehicle.kneel = f32::from(u8::from(self.controls.kneel));
        self.vehicle.ramp = f32::from(u8::from(self.controls.ramp));
        let events = std::mem::take(&mut self.events);
        let new = self.ops.step(&Observation {
            time: self.time,
            controls: &self.controls,
            vehicle: &self.vehicle,
            ride: Ride {
                longitudinal: self.accel as f32,
                ..Ride::default()
            },
            around: &self.around,
            cabin: &self.cabin,
            events: &events,
        });
        self.notices.extend(new);
    }

    pub fn wait(&mut self, seconds: f64) {
        let until = self.time + seconds;
        while self.time < until - DT / 2.0 {
            self.tick();
        }
    }

    pub fn wait_until(&mut self, time: f64) {
        while self.time < time - DT / 2.0 {
            self.tick();
        }
    }

    pub fn act(&mut self, a: Action) {
        let new = self.ops.act(a);
        self.notices.extend(new);
    }

    pub fn rider(&mut self, rider: u64, kind: RiderEventKind) {
        self.events.push(Event::Rider(RiderEvent { rider, kind }));
    }

    /// Drives to `x`, and stops there when `stop` is set.
    pub fn drive(&mut self, x: f64, mph: f64, stop: bool) {
        let cruise = mph * MPH;
        while self.x < x - 0.05 {
            let left = x - self.x;
            let wish = if stop {
                cruise.min((2.0 * 0.8 * left).sqrt()).max(0.3)
            } else {
                cruise
            };
            let want = ((wish - self.speed) / 0.8).clamp(-1.4, 0.95);
            self.accel += (want - self.accel).clamp(-0.12, 0.12);
            self.speed = (self.speed + self.accel * DT).max(0.0);
            if let Some(c) = &mut self.around.crossing {
                c.distance -= (self.speed * DT) as f32;
            }
            self.tick();
        }
        if stop {
            self.x = x;
            self.speed = 0.0;
            self.accel = 0.0;
            self.tick();
        }
    }

    /// Brakes at a constant rate to a stop.
    pub fn hard_brake(&mut self, rate: f64) {
        self.accel = -rate;
        while self.speed > 0.0 {
            self.speed = (self.speed - rate * DT).max(0.0);
            self.tick();
        }
        self.accel = 0.0;
        self.tick();
    }

    /// Stands in the street.
    pub fn pause(&mut self, seconds: f64) {
        self.drive(self.x + 120.0, 28.0, true);
        self.wait(seconds);
    }

    /// Pulls up to a stop, with the right signal on for the last 100 feet.
    pub fn pull_up(&mut self, trip: usize, stop: usize) {
        self.pull_up_at(trip, stop, 28.0);
    }

    pub fn pull_up_at(&mut self, trip: usize, stop: usize, mph: f64) {
        let x = self.stop_x(trip, stop) - 0.9;
        self.drive(x - 31.0, mph, false);
        self.controls.blinker = Blinker::Right;
        self.drive(x, mph, true);
    }

    pub fn open(&mut self) {
        self.controls.doors_open.fill(true);
        self.tick();
    }

    pub fn close(&mut self) {
        self.controls.doors_open.fill(false);
        self.controls.blinker = Blinker::Left;
        for g in [Glance::RightMirror, Glance::LeftMirror, Glance::RightMirror] {
            self.tick();
            self.events.push(Event::Glance(g));
        }
        self.tick();
    }

    /// Rolls 40 meters, and cancels the signal.
    pub fn pull_away(&mut self) {
        self.drive(self.x + 40.0, 28.0, false);
        self.controls.blinker = Blinker::Off;
    }

    /// Serves a stop, and leaves at the scheduled time or after ten seconds.
    pub fn serve(&mut self, trip: usize, stop: usize) {
        self.pull_up(trip, stop);
        self.open();
        self.wait(10.0);
        let due = f64::from(self.ops.trip_plan(trip).stops[stop].departure.0);
        if self.ops.trip_plan(trip).stops[stop].timepoint {
            self.wait_until(due);
        }
        self.close();
        self.pull_away();
    }

    pub fn finish(&mut self, trip: usize) {
        let last = self.ops.trip_plan(trip).stops.len() - 1;
        self.pull_up(trip, last);
        self.controls.blinker = Blinker::Off;
        self.open();
        self.cabin.aboard = 0;
        self.controls.parking_brake = true;
        self.wait(5.0);
        self.vehicle.engine_rpm = 0.0;
        self.tick();
    }

    /// Leaves the first stop of a trip on time.
    pub fn begin(&mut self, trip: usize) {
        let due = f64::from(self.ops.trip_plan(trip).start().0);
        self.open();
        self.wait_until(due);
        self.vehicle.engine_rpm = 700.0;
        self.controls.parking_brake = false;
        self.close();
        self.pull_away();
    }

    /// Rules with a finding that counts.
    pub fn broken(&self) -> Vec<&str> {
        self.ops
            .ledger
            .findings
            .iter()
            .filter(|f| f.counts())
            .map(|f| f.rule.as_str())
            .collect()
    }

    pub fn received(&self) -> usize {
        self.notices
            .iter()
            .filter(|n| matches!(n.kind, NoticeKind::Received(_)))
            .count()
    }
}
