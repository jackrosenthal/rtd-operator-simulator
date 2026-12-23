//! Road and track tests shared by the integration tests and the telemetry
//! example.
#![allow(dead_code)]

use glam::{DVec2, DVec3};
pub use rtd_core::assets::vehicle_specs;
use rtd_core::vehicle::{Controls, Gear, Powertrain, VehicleSpec};
use rtd_physics::{
    Bus, ConstantTrack, DT, Footing, Ground, GroundSample, Plane, RoadCondition, Train,
};

pub const MPH: f64 = 0.44704;

pub fn spec(id: &str) -> VehicleSpec {
    let specs = vehicle_specs().expect("vehicle specs parse");
    let found = specs.into_iter().find(|s| s.id == id);
    found.unwrap_or_else(|| panic!("no vehicle {id}"))
}

pub fn is_rail(spec: &VehicleSpec) -> bool {
    matches!(spec.powertrain, Powertrain::ElectricRail { .. })
}

pub fn drive_controls() -> Controls {
    Controls {
        gear: Gear::Drive,
        deadman_held: true,
        ..Controls::default()
    }
}

/// A slope covered evenly, e.g., by snow.
#[derive(Clone, Copy, Debug)]
pub struct Covered {
    pub plane: Plane,
    pub footing: Footing,
}

impl Covered {
    pub fn new(footing: Footing) -> Self {
        Self {
            plane: Plane::default(),
            footing,
        }
    }
}

impl Ground for Covered {
    fn sample(&self, x: f64, y: f64, near_z: f64) -> GroundSample {
        self.plane.sample(x, y, near_z)
    }

    fn footing(&self, _x: f64, _y: f64, _sample: &GroundSample) -> Footing {
        self.footing
    }

    fn altitude(&self, z: f64) -> f64 {
        self.plane.altitude(z)
    }
}

/// Asphalt as `rtd_world::Cover` describes the winter road, slickest last.
pub const SURFACES: [(&str, Footing); 8] = {
    const fn of(friction: f32, wet: f32, loose: f32) -> Footing {
        Footing {
            friction,
            wet,
            loose,
        }
    }
    [
        ("dry", of(0.80, 0.0, 0.0)),
        ("wet", of(0.56, 1.0, 0.0)),
        ("slush", of(0.36, 1.0, 0.02)),
        ("sanded packed snow", of(0.29, 0.0, 0.0)),
        ("loose snow, 5 cm", of(0.27, 0.0, 0.05)),
        ("packed snow", of(0.23, 0.0, 0.0)),
        ("sanded ice", of(0.17, 0.0, 0.0)),
        ("ice", of(0.10, 0.0, 0.0)),
    ]
};

/// Seated passengers at 70 kg each.
pub fn seated(spec: &VehicleSpec) -> f64 {
    f64::from(spec.seats) * 70.0
}

pub fn bus_at(spec: &VehicleSpec, load: f64, speed: f64, ground: &impl Ground) -> Bus {
    let mut bus = Bus::new(spec);
    bus.set_load(load);
    let parked = Controls {
        parking_brake: true,
        ..Controls::default()
    };
    let z = ground.sample(0.0, 0.0, 0.0).height;
    bus.place(DVec3::new(0.0, 0.0, z), 0.0, 0.0, Gear::Neutral, ground);
    for _ in 0..(15.0 / DT) as usize {
        bus.step(&parked, ground);
    }
    let z = bus.state().position.z;
    bus.place(DVec3::new(0.0, 0.0, z), 0.0, speed, Gear::Drive, ground);
    bus
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Launch {
    pub to_20: f64,
    pub to_30: f64,
    pub to_50: f64,
    pub peak: f64,
    /// Highest speed reached within the time limit.
    pub top: f64,
}

/// Full throttle from rest.
pub fn bus_launch(spec: &VehicleSpec, load: f64, grade: f64, limit: f64) -> Launch {
    let ground = Plane {
        grade,
        ..Plane::default()
    };
    launch_on(spec, load, limit, &ground)
}

pub fn launch_on(spec: &VehicleSpec, load: f64, limit: f64, ground: &impl Ground) -> Launch {
    let mut bus = bus_at(spec, load, 0.0, ground);
    let controls = Controls {
        throttle: 1.0,
        ..drive_controls()
    };
    let mut launch = Launch::default();
    for i in 0..(limit / DT) as usize {
        bus.step(&controls, ground);
        record(
            &mut launch,
            i,
            f64::from(bus.state().speed),
            f64::from(bus.state().acceleration),
        );
    }
    launch
}

fn record(launch: &mut Launch, step: usize, speed: f64, acceleration: f64) {
    let time = (step + 1) as f64 * DT;
    for (mph, slot) in [
        (20.0, &mut launch.to_20),
        (30.0, &mut launch.to_30),
        (50.0, &mut launch.to_50),
    ] {
        if *slot == 0.0 && speed >= mph * MPH {
            *slot = time;
        }
    }
    launch.peak = launch.peak.max(acceleration);
    launch.top = launch.top.max(speed);
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stop {
    pub distance: f64,
    pub time: f64,
    /// Mean deceleration over the distance.
    pub mean: f64,
    pub peak: f64,
    /// Largest heading change.
    pub yaw: f64,
}

pub fn bus_stop(
    spec: &VehicleSpec,
    load: f64,
    speed: f64,
    pedal: f32,
    condition: RoadCondition,
) -> Stop {
    let ground = Plane {
        condition,
        ..Plane::default()
    };
    stop_on(spec, load, speed, pedal, &ground)
}

pub fn stop_on(
    spec: &VehicleSpec,
    load: f64,
    speed: f64,
    pedal: f32,
    ground: &impl Ground,
) -> Stop {
    let mut bus = bus_at(spec, load, speed, ground);
    for _ in 0..60 {
        bus.step(&drive_controls(), ground);
    }
    let entry = f64::from(bus.state().speed);
    let start = bus.state().position;
    let controls = Controls {
        brake: pedal,
        ..drive_controls()
    };
    let mut stop = Stop::default();
    while f64::from(bus.state().speed) > 0.02 && stop.time < 120.0 {
        bus.step(&controls, ground);
        stop.time += DT;
        stop.peak = stop.peak.max(-f64::from(bus.state().acceleration));
        let forward = bus.state().orientation * DVec3::X;
        stop.yaw = stop.yaw.max(forward.y.atan2(forward.x).abs());
    }
    stop.distance = bus.state().position.distance(start);
    stop.mean = entry * entry / (2.0 * stop.distance);
    stop
}

/// Radius swept by the outside front wheel at full lock and walking speed.
pub fn turning_radius(spec: &VehicleSpec) -> f64 {
    let ground = Plane::default();
    let mut bus = bus_at(spec, 0.0, 2.0, &ground);
    let mut points = Vec::new();
    for i in 0..(90.0 / DT) as usize {
        let speed = f64::from(bus.state().speed);
        let controls = Controls {
            steering: -1.0,
            throttle: ((2.0 - speed) * 0.4).clamp(0.0, 1.0) as f32,
            brake: ((speed - 2.3) * 0.2).clamp(0.0, 1.0) as f32,
            ..drive_controls()
        };
        bus.step(&controls, &ground);
        if i as f64 * DT > 30.0 && i % 60 == 0 {
            let axle = spec.axles.iter().find(|a| a.steered).expect("steered axle");
            let local = DVec3::new(-f64::from(axle.offset), -f64::from(axle.track) / 2.0, 0.0);
            let wheel = bus.state().position + bus.state().orientation * local;
            points.push(wheel.truncate());
        }
    }
    circle_radius(&points)
}

/// Greatest lateral acceleration, in m/s², which the ground gives a bus that
/// winds the wheel in slowly at a constant speed.
pub fn cornering_limit(spec: &VehicleSpec, speed: f64, ground: &impl Ground) -> f64 {
    let mut bus = bus_at(spec, seated(spec), speed, ground);
    let mut most = 0.0_f64;
    for i in 0..(14.0 / DT) as usize {
        let error = speed - f64::from(bus.state().speed);
        let controls = Controls {
            steering: -(i as f64 * DT * 0.05) as f32,
            throttle: (0.2 + 0.5 * error).clamp(0.0, 0.6) as f32,
            ..drive_controls()
        };
        bus.step(&controls, ground);
        most = most.max(bus.comfort().lateral);
    }
    most
}

/// Farthest that the outside rear corner moves past the bus's side during a
/// full-lock right turn from a straight line.
pub fn tail_swing(spec: &VehicleSpec) -> f64 {
    let ground = Plane::default();
    let mut bus = bus_at(spec, 0.0, 1.5, &ground);
    let half = f64::from(spec.width) / 2.0;
    let controls = Controls {
        steering: 1.0,
        ..drive_controls()
    };
    let mut widest = 0.0_f64;
    for _ in 0..(15.0 / DT) as usize {
        bus.step(&controls, &ground);
        let last = bus.section_count() - 1;
        let start = if last == 0 {
            0.0
        } else {
            f64::from(spec.articulation.unwrap_or(0.0))
        };
        let (pose, rotation) = bus.section_pose(last);
        let corner = DVec3::new(start - f64::from(spec.length), half, 0.0);
        widest = widest.max((pose + rotation * corner).y - half);
    }
    widest
}

/// Mean circumradius of widely spaced point triples.
fn circle_radius(points: &[DVec2]) -> f64 {
    let gap = points.len() / 6;
    let radii = points.iter().enumerate().filter_map(|(i, &a)| {
        let (b, c) = (*points.get(i + gap)?, *points.get(i + 2 * gap)?);
        let area = (b - a).perp_dot(c - a).abs();
        Some(a.distance(b) * b.distance(c) * c.distance(a) / (2.0 * area))
    });
    let (sum, count) = radii.fold((0.0, 0.0), |(s, n), r| (s + r, n + 1.0));
    sum / count
}

pub fn train_launch(spec: &VehicleSpec, cars: usize, load: f64, track: &ConstantTrack) -> Launch {
    let mut train = Train::new(spec, cars, 0.0);
    for car in 0..cars {
        train.set_load(car, load);
    }
    let controls = Controls {
        master: 1.0,
        ..drive_controls()
    };
    let mut launch = Launch::default();
    for i in 0..(150.0 / DT) as usize {
        train.step(&controls, track);
        record(
            &mut launch,
            i,
            train.speed(),
            f64::from(train.states()[0].acceleration),
        );
    }
    launch
}

pub fn train_stop(
    spec: &VehicleSpec,
    cars: usize,
    speed: f64,
    emergency: bool,
    track: &ConstantTrack,
) -> Stop {
    let mut train = Train::new(spec, cars, 0.0);
    for car in 0..cars {
        train.set_load(car, seated(spec));
    }
    train.place(0.0, speed, track);
    let controls = Controls {
        master: -1.0,
        emergency_brake: emergency,
        ..drive_controls()
    };
    let mut stop = Stop::default();
    while train.speed() > 0.02 && stop.time < 200.0 {
        train.step(&controls, track);
        stop.time += DT;
        stop.peak = stop.peak.max(-f64::from(train.states()[0].acceleration));
    }
    stop.distance = train.distance();
    stop.mean = speed * speed / (2.0 * stop.distance);
    stop
}
