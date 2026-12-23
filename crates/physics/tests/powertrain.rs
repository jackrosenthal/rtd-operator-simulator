//! Shifts, engine brakes, and thin air.

mod common;

use common::*;
use rtd_core::vehicle::{Controls, Powertrain, VehicleSpec};
use rtd_physics::{Bus, DT, Plane};

const COACH: &str = "mci-d4500ct-3600";

fn geared() -> Vec<VehicleSpec> {
    let mut specs = vehicle_specs().unwrap();
    specs.retain(|s| matches!(s.powertrain, Powertrain::Diesel { .. }));
    specs
}

/// Pedals of a driver who works in bursts to hold a speed.
struct Bursts {
    target: f64,
    effort: f32,
}

impl Bursts {
    fn controls(&mut self, bus: &Bus) -> Controls {
        let error = self.target - f64::from(bus.state().speed);
        if error > 0.3 {
            self.effort = 0.7;
        } else if error < -0.3 {
            self.effort = -0.3;
        } else if error.abs() < 0.05 {
            self.effort = 0.0;
        }
        Controls {
            throttle: self.effort.max(0.0),
            brake: (-self.effort).max(0.0),
            ..drive_controls()
        }
    }
}

#[test]
fn transmissions_settle_at_a_held_speed() {
    let specs = geared();
    std::thread::scope(|scope| {
        for spec in &specs {
            scope.spawn(move || {
                for grade in [0.03, 0.0, -0.03, -0.06] {
                    for target in [9.0, 16.0] {
                        let ground = Plane {
                            grade,
                            ..Plane::default()
                        };
                        let mut bus = bus_at(spec, seated(spec), target, &ground);
                        let mut driver = Bursts {
                            target,
                            effort: 0.0,
                        };
                        let mut shifts = 0;
                        for i in 0..(50.0 / DT) as usize {
                            let before = bus.state().gear_number;
                            bus.step(&driver.controls(&bus), &ground);
                            let settled = i as f64 * DT > 10.0;
                            let shifted = bus.state().gear_number != before;
                            shifts += i32::from(settled && shifted);
                        }
                        assert!(
                            shifts <= 3,
                            "{} shifts {shifts} times at {target} m/s on {grade}",
                            spec.id
                        );
                    }
                }
            });
        }
    });
}

/// The driver lets the bus roll from 9 m/s, and brakes lightly above 11 m/s.
#[test]
fn low_gears_hold_a_bus_back_downhill() {
    let ground = Plane {
        grade: -0.06,
        ..Plane::default()
    };
    for spec in geared() {
        if spec.class == rtd_core::vehicle::VehicleClass::Cutaway {
            continue;
        }
        let mut bus = bus_at(&spec, seated(&spec), 9.0, &ground);
        let mut braked = 0.0;
        let seconds = 60.0;
        let mut braking = false;
        for _ in 0..(seconds / DT) as usize {
            let speed = f64::from(bus.state().speed);
            braking = if braking { speed > 9.0 } else { speed > 11.0 };
            let controls = Controls {
                brake: if braking { 0.25 } else { 0.0 },
                ..drive_controls()
            };
            bus.step(&controls, &ground);
            braked += if braking { DT } else { 0.0 };
        }
        let state = bus.state();
        assert!(state.gear_number <= 3, "{} {state:?}", spec.id);
        assert!(state.speed < 12.0, "{} {state:?}", spec.id);
        assert!(braked < seconds / 2.0, "{} brakes {braked} s", spec.id);
    }
}

#[test]
fn thin_air_costs_a_turbo_diesel_little_and_a_gasoline_engine_much() {
    let climb = |spec: &VehicleSpec, altitude| {
        let ground = Plane {
            grade: 0.06,
            altitude,
            ..Plane::default()
        };
        launch_on(spec, seated(spec), 60.0, &ground).top
    };
    let loss = |id| {
        let spec = spec(id);
        1.0 - climb(&spec, 2500.0) / climb(&spec, 0.0)
    };
    let (diesel, gasoline) = (loss(COACH), loss("ford-e450-cutaway"));
    assert!((0.005..0.10).contains(&diesel), "{diesel}");
    assert!((0.05..0.30).contains(&gasoline), "{gasoline}");
}

/// Boulder Canyon's steeper parts reach 7% near Nederland, at 2,500 m.
#[test]
fn a_seated_coach_climbs_boulder_canyon() {
    let ground = Plane {
        grade: 0.07,
        altitude: 2400.0,
        ..Plane::default()
    };
    let spec = spec(COACH);
    let mut bus = bus_at(&spec, seated(&spec), 15.0, &ground);
    let climb = Controls {
        throttle: 1.0,
        ..drive_controls()
    };
    for _ in 0..(60.0 / DT) as usize {
        bus.step(&climb, &ground);
    }
    let gear = bus.state().gear_number;
    let mut shifts = 0;
    for _ in 0..(60.0 / DT) as usize {
        let before = bus.state().gear_number;
        bus.step(&climb, &ground);
        shifts += i32::from(bus.state().gear_number != before);
    }
    let mph = f64::from(bus.state().speed) / MPH;
    assert!((28.0..45.0).contains(&mph), "{mph} mph in gear {gear}");
    assert_eq!(shifts, 0);
}

/// 49 CFR 665.27: 40 mph on 2.5%, and 10 mph on 10%, at gross weight.
#[test]
fn full_buses_climb_federal_test_grades() {
    let specs = vehicle_specs().unwrap();
    std::thread::scope(|scope| {
        for spec in specs.iter().filter(|s| !is_rail(s)) {
            scope.spawn(move || {
                let payload = f64::from(spec.gross_mass - spec.curb_mass);
                let top = |grade| bus_launch(spec, payload, grade, 90.0).top / MPH;
                let (gentle, steep) = (top(0.025), top(0.10));
                assert!(gentle > 39.0, "{}: {gentle} mph", spec.id);
                assert!(steep > 10.0, "{}: {steep} mph", spec.id);
            });
        }
    });
}
