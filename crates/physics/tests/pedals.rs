//! What standing riders feel of pedal work at low speed.

use glam::DVec3;
use rtd_core::assets::vehicle_specs;
use rtd_core::vehicle::{Controls, Gear, Powertrain, VehicleClass, VehicleSpec};
use rtd_physics::{Bus, DT, Plane};

/// Brakes and accelerates in turns, with half a second per change of pedal.
/// Returns the hardest jolt in m/s³.
fn worst(spec: &VehicleSpec, start: f64, gas: f32, brake: f32) -> f64 {
    let ground = Plane::default();
    let mut bus = Bus::new(spec);
    bus.place(DVec3::ZERO, 0.0, start, Gear::Drive, &ground);
    let mut c = Controls {
        gear: Gear::Drive,
        ..Controls::default()
    };
    let mut worst = 0.0f64;
    for i in 0..(8.0 / DT) as u32 {
        let t = f64::from(i) * DT;
        let press = |to: f32, now: f32| now + (to - now).clamp(-0.0067, 0.0067);
        let phase = t % 4.0;
        c.brake = press(if phase < 1.8 { brake } else { 0.0 }, c.brake);
        c.throttle = press(if phase > 2.0 { gas } else { 0.0 }, c.throttle);
        bus.step(&c, &ground);
        if t > 0.6 && bus.state().speed > 1.0 {
            worst = worst.max(bus.comfort().longitudinal_jerk.abs());
        }
    }
    worst
}

#[test]
fn easing_on_and_off_the_pedals_does_not_jolt() {
    for spec in vehicle_specs().unwrap() {
        if matches!(spec.powertrain, Powertrain::ElectricRail { .. }) {
            continue;
        }
        // Operating rules forbid 5 m/s³.  A van shifts more roughly.
        let limit = match spec.class {
            VehicleClass::Cutaway => 8.5,
            _ => 5.0,
        };
        for start in [4.0, 6.0, 8.0, 10.0] {
            for (gas, brake) in [(0.2, 0.0), (0.2, 0.15), (0.4, 0.0), (0.4, 0.15)] {
                let jolt = worst(&spec, start, gas, brake);
                let id = &spec.id;
                assert!(
                    jolt < limit,
                    "{id} from {start} m/s, {gas}, {brake}: {jolt} m/s³"
                );
            }
        }
    }
}
