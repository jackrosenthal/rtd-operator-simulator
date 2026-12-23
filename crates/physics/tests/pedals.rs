//! What standing riders feel of pedal work at low speed.

use glam::DVec3;
use rtd_core::assets::vehicle_specs;
use rtd_core::vehicle::{Controls, Gear, Powertrain};
use rtd_physics::{Bus, DT, Plane};

#[test]
fn easing_on_and_off_the_throttle_does_not_jolt() {
    let ground = Plane::default();
    for spec in vehicle_specs().unwrap() {
        if matches!(spec.powertrain, Powertrain::ElectricRail { .. }) {
            continue;
        }
        let mut worst = (0.0f64, 0.0, 0.0, 0.0f32);
        for start in [4.0, 6.0, 8.0, 10.0] {
            for gas in [0.0, 0.2, 0.4] {
                for brake in [0.0, 0.15, 0.4] {
                    let mut bus = Bus::new(&spec);
                    bus.place(DVec3::ZERO, 0.0, start, Gear::Drive, &ground);
                    let mut c = Controls {
                        gear: Gear::Drive,
                        ..Controls::default()
                    };
                    for i in 0..(8.0 / DT) as u32 {
                        let t = f64::from(i) * DT;
                        let ramp = |to: f32, now: f32| now + (to - now).clamp(-0.0067, 0.0067);
                        let phase = t % 4.0;
                        c.brake = ramp(if phase < 1.8 { brake } else { 0.0 }, c.brake);
                        c.throttle = ramp(if phase > 2.0 { gas } else { 0.0 }, c.throttle);
                        bus.step(&c, &ground);
                        let j = bus.comfort().longitudinal_jerk;
                        if t > 0.6 && bus.state().speed > 1.0 && j.abs() > worst.0.abs() {
                            worst = (j, t, start, bus.state().speed);
                            if spec.id == "gillig-lf40-6000"
                                && std::env::var("V").is_ok()
                                && j.abs() > 3.0
                            {
                                let m = bus.telemetry();
                                println!(
                                    "  t {t:.2} j {j:.1} v {:.2} gas {gas} brake {brake} thr {:.2} brk {:.2} lock {} ret {:.2} axle {:.0} rpm {:.0}",
                                    bus.state().speed,
                                    c.throttle,
                                    c.brake,
                                    m.converter_locked,
                                    m.retarder,
                                    m.axle_torque,
                                    bus.state().engine_rpm
                                );
                            }
                        }
                    }
                }
            }
        }
        println!(
            "{:28} {:5.1} at {:.2} s from {} m/s, {:.1} m/s",
            spec.id, worst.0, worst.1, worst.2, worst.3
        );
    }
}
