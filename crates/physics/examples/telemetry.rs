//! Prints measured performance for every vehicle in `assets/vehicles`.
//!
//! `cargo run --release -p rtd-physics --example telemetry [id]` also prints a
//! full-throttle and full-brake trace for one vehicle.

#[path = "../tests/common/mod.rs"]
mod common;

use common::*;
use rtd_core::vehicle::{Controls, VehicleSpec};
use rtd_physics::{ConstantTrack, DT, Plane, RoadCondition, Train};

fn main() -> anyhow::Result<()> {
    let specs = vehicle_specs()?;
    if let Some(id) = std::env::args().nth(1) {
        let spec = specs.iter().find(|s| s.id == id);
        trace(spec.ok_or_else(|| anyhow::anyhow!("no vehicle {id}"))?);
        return Ok(());
    }

    println!("Buses with every seat taken, 1600 m elevation, level dry road unless noted");
    println!(
        "{:<22}{:>6}{:>7}{:>7}{:>7}{:>7}{:>7}{:>9}{:>9}{:>9}{:>9}{:>13}",
        "vehicle",
        "peak",
        "0-20",
        "0-30",
        "0-50",
        "top",
        "6% top",
        "20 mph",
        "60 mph",
        "wet 40",
        "snow 30",
        "turn/spec"
    );
    println!(
        "{:<22}{:>6}{:>7}{:>7}{:>7}{:>7}{:>7}{:>9}{:>9}{:>9}{:>9}{:>13}",
        "", "m/s²", "s", "s", "s", "mph", "mph", "stop ft", "stop ft", "stop ft", "stop ft", "m"
    );
    report(specs.iter().filter(|s| !is_rail(s)), bus_row);

    println!("\nTrains with every seat taken, 2 cars, level dry track");
    println!(
        "{:<22}{:>6}{:>7}{:>7}{:>7}{:>7}{:>12}{:>12}{:>14}{:>14}",
        "vehicle",
        "peak",
        "0-20",
        "0-30",
        "0-50",
        "top",
        "service",
        "emergency",
        "35 mph stop",
        "55 mph stop"
    );
    println!(
        "{:<22}{:>6}{:>7}{:>7}{:>7}{:>7}{:>12}{:>12}{:>14}{:>14}",
        "", "m/s²", "s", "s", "s", "mph", "m/s²", "m/s²", "svc/emg ft", "svc/emg ft"
    );
    report(specs.iter().filter(|s| is_rail(s)), train_row);
    Ok(())
}

fn report<'a>(specs: impl Iterator<Item = &'a VehicleSpec>, row: fn(&VehicleSpec) -> String) {
    std::thread::scope(|scope| {
        let rows: Vec<_> = specs.map(|s| scope.spawn(move || row(s))).collect();
        for r in rows {
            println!("{}", r.join().expect("simulation finishes"));
        }
    });
}

const FEET: f64 = 3.28084;

fn bus_row(spec: &VehicleSpec) -> String {
    let load = seated(spec);
    let flat = bus_launch(spec, load, 0.0, 120.0);
    let hill = bus_launch(spec, load, 0.06, 90.0);
    let stop =
        |mph: f64, condition| bus_stop(spec, load, mph * MPH, 1.0, condition).distance * FEET;
    format!(
        "{:<22}{:>6.2}{:>7.1}{:>7.1}{:>7.1}{:>7.1}{:>7.1}{:>9.0}{:>9.0}{:>9.0}{:>9.0}{:>7.1}/{:<5.1}",
        spec.id,
        flat.peak,
        flat.to_20,
        flat.to_30,
        flat.to_50,
        flat.top / MPH,
        hill.top / MPH,
        stop(20.0, RoadCondition::Dry),
        stop(60.0, RoadCondition::Dry),
        stop(40.0, RoadCondition::Wet),
        stop(30.0, RoadCondition::Snow),
        turning_radius(spec),
        spec.performance.turning_radius,
    )
}

fn train_row(spec: &VehicleSpec) -> String {
    let track = ConstantTrack::default();
    let launch = train_launch(spec, 2, seated(spec), &track);
    let stop = |mph: f64, emergency| train_stop(spec, 2, mph * MPH, emergency, &track);
    let (service, emergency) = (stop(35.0, false), stop(35.0, true));
    format!(
        "{:<22}{:>6.2}{:>7.1}{:>7.1}{:>7.1}{:>7.1}{:>7.2}/{:<4.2}{:>7.2}/{:<4.2}{:>8.0}/{:<5.0}{:>8.0}/{:<5.0}",
        spec.id,
        launch.peak,
        launch.to_20,
        launch.to_30,
        launch.to_50,
        launch.top / MPH,
        service.peak,
        spec.performance.service_brake,
        emergency.peak,
        spec.performance.emergency_brake,
        service.distance * FEET,
        emergency.distance * FEET,
        stop(55.0, false).distance * FEET,
        stop(55.0, true).distance * FEET,
    )
}

fn trace(spec: &VehicleSpec) {
    let phase = |time: f64| if time < 45.0 { 1.0 } else { -1.0_f32 };
    println!("  time    mph   m/s²  gear    rpm   psi  other");
    if is_rail(spec) {
        let track = ConstantTrack::default();
        let mut train = Train::new(spec, 2, 0.0);
        for i in 0..(75.0 / DT) as usize {
            let time = i as f64 * DT;
            let controls = Controls {
                master: phase(time),
                ..drive_controls()
            };
            train.step(&controls, &track);
            if i % 60 == 0 || time > 63.0 && i % 12 == 0 {
                let t = train.telemetry();
                println!(
                    "{time:6.1} {:6.1} {:6.2}  {:?} {:.0} A, {:.0} V, {:.0}% dynamic",
                    train.speed() / MPH,
                    train.states()[0].acceleration,
                    t.brake,
                    t.line_current,
                    t.line_voltage,
                    t.dynamic_share * 100.0,
                );
            }
        }
        return;
    }
    let ground = Plane::default();
    let mut bus = bus_at(spec, seated(spec), 0.0, &ground);
    for i in 0..(60.0 / DT) as usize {
        let time = i as f64 * DT;
        let controls = Controls {
            throttle: phase(time).max(0.0),
            brake: (-0.4 * phase(time)).max(0.0),
            ..drive_controls()
        };
        bus.step(&controls, &ground);
        if i % 30 == 0 {
            let (s, t) = (bus.state(), bus.telemetry());
            println!(
                "{time:6.1} {:6.1} {:6.2} {:5} {:6.0} {:5.0}  {}{:.0} N·m, retarder {:.2}, pitch {:.4}, z {:.3}, {:?}",
                f64::from(s.speed) / MPH,
                s.acceleration,
                s.gear_number,
                s.engine_rpm,
                s.air_pressure[0],
                if t.converter_locked { "locked, " } else { "" },
                t.axle_torque,
                t.retarder,
                (s.orientation * glam::DVec3::X).z,
                s.position.z,
                s.suspension,
            );
        }
    }
}
