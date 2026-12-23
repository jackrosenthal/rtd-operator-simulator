//! Prints measured performance for every vehicle in `assets/vehicles`.
//!
//! `cargo run --release -p rtd-physics --example telemetry [id]` also prints a
//! full-throttle and full-brake trace for one vehicle.

#[path = "../tests/common/mod.rs"]
mod common;

use common::*;
use rtd_core::vehicle::{Controls, VehicleSpec};
use rtd_physics::{ConstantTrack, DT, Footing, Plane, RoadCondition, Train};

fn main() -> anyhow::Result<()> {
    let specs = vehicle_specs()?;
    if let Some(id) = std::env::args().nth(1) {
        let spec = specs.iter().find(|s| s.id == id);
        trace(spec.ok_or_else(|| anyhow::anyhow!("no vehicle {id}"))?);
        return Ok(());
    }

    println!("Buses at 1600 m elevation, on a level dry road unless noted");
    println!(
        "{:<27}{:>6}{:>6}{:>6}{:>6}{:>6}{:>7}{:>6}{:>9}{:>9}{:>8}{:>8}{:>8}",
        "vehicle",
        "peak",
        "0-20",
        "0-30",
        "0-50",
        "top",
        "7% top",
        "coast",
        "half svc",
        "60 mph",
        "wet 40",
        "snow 30",
        "ice 20"
    );
    println!(
        "{:<27}{:>6}{:>6}{:>6}{:>6}{:>6}{:>7}{:>6}{:>9}{:>9}{:>8}{:>8}{:>8}",
        "", "m/s²", "s", "s", "s", "mph", "mph", "m/s²", "m/s²", "ft", "ft", "ft", "ft"
    );
    let buses = || specs.iter().filter(|s| !is_rail(s));
    report(buses(), |s| bus_row(s, 0.0, "empty"));
    report(buses(), |s| bus_row(s, seated(s), "seats"));

    println!("\nBuses at gross weight; climbs in mph, and the canyon with seats taken at 2400 m");
    println!(
        "{:<27}{:>6}{:>6}{:>8}{:>8}{:>8}{:>12}",
        "vehicle", "0-30", "0-50", "2.5%", "10%", "16%", "canyon 7%"
    );
    report(buses(), gross_row);

    println!("\nTurns at walking speed, in meters");
    println!(
        "{:<27}{:>8}{:>8}{:>12}",
        "vehicle", "radius", "spec", "tail swing"
    );
    report(buses(), |spec| {
        format!(
            "{:<27}{:>8.1}{:>8.1}{:>12.2}",
            spec.id,
            turning_radius(spec),
            spec.performance.turning_radius,
            tail_swing(spec)
        )
    });

    for id in ["gillig-lf40-6500", "newflyer-xd60-9300"] {
        let spec = spec(id);
        println!("\n{id} with every seat taken, 1600 m elevation");
        println!(
            "{:<22}{:>11}{:>11}{:>8}{:>10}{:>12}{:>10}",
            "surface", "30 mph ft", "mean m/s²", "0-20 s", "5% 0-20 s", "steepest %", "corner g"
        );
        let rows: Vec<_> = std::thread::scope(|scope| {
            let spec = &spec;
            SURFACES
                .map(|s| scope.spawn(move || surface_row(spec, s)))
                .into_iter()
                .map(|r| r.join().expect("simulation finishes"))
                .collect()
        });
        println!("{}", rows.join("\n"));
    }

    println!("\nTrains with every seat taken, 2 cars, level dry track unless noted");
    println!(
        "{:<22}{:>6}{:>6}{:>6}{:>6}{:>6}{:>7}{:>7}{:>12}{:>12}{:>11}{:>11}{:>12}",
        "vehicle",
        "peak",
        "0-20",
        "0-30",
        "0-50",
        "top",
        "5% top",
        "coast",
        "service",
        "emergency",
        "35 mph",
        "55 mph",
        "wet/leaf 35"
    );
    println!(
        "{:<22}{:>6}{:>6}{:>6}{:>6}{:>6}{:>7}{:>7}{:>12}{:>12}{:>11}{:>11}{:>12}",
        "",
        "m/s²",
        "s",
        "s",
        "s",
        "mph",
        "mph",
        "m/s²",
        "m/s²",
        "m/s²",
        "svc/emg ft",
        "svc/emg ft",
        "svc ft"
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

fn bus_row(spec: &VehicleSpec, load: f64, name: &str) -> String {
    let flat = bus_launch(spec, load, 0.0, 90.0);
    let hill = bus_launch(spec, load, 0.07, 80.0);
    let stop = |mph: f64, pedal, condition| bus_stop(spec, load, mph * MPH, pedal, condition);
    let feet = |mph, condition| stop(mph, 1.0, condition).distance * FEET;
    format!(
        "{:<27}{:>6.2}{:>6.1}{:>6.1}{:>6.1}{:>6.1}{:>7.1}{:>6.2}{:>9.2}{:>9.0}{:>8.0}{:>8.0}{:>8.0}",
        format!("{} {name}", spec.id),
        flat.peak,
        flat.to_20,
        flat.to_30,
        flat.to_50,
        flat.top / MPH,
        hill.top / MPH,
        bus_coast(spec, load, 40.0 * MPH),
        stop(30.0, 0.5, RoadCondition::Dry).mean,
        feet(60.0, RoadCondition::Dry),
        feet(40.0, RoadCondition::Wet),
        feet(30.0, RoadCondition::Snow),
        feet(20.0, RoadCondition::Ice),
    )
}

fn gross_row(spec: &VehicleSpec) -> String {
    let payload = f64::from(spec.gross_mass - spec.curb_mass);
    let flat = bus_launch(spec, payload, 0.0, 90.0);
    let top = |grade| bus_launch(spec, payload, grade, 90.0).top / MPH;
    let canyon = Plane {
        grade: 0.07,
        altitude: 2400.0,
        ..Plane::default()
    };
    format!(
        "{:<27}{:>6.1}{:>6.1}{:>8.1}{:>8.1}{:>8.1}{:>12.1}",
        spec.id,
        flat.to_30,
        flat.to_50,
        top(0.025),
        top(0.10),
        top(0.16),
        launch_on(spec, seated(spec), 90.0, &canyon).top / MPH,
    )
}

fn surface_row(spec: &VehicleSpec, (name, footing): (&str, Footing)) -> String {
    let level = Covered::new(footing);
    let slope = |grade| Covered {
        plane: Plane {
            grade,
            ..Plane::default()
        },
        footing,
    };
    let load = seated(spec);
    let stop = stop_on(spec, load, 30.0 * MPH, 1.0, &level);
    let steepest = (1..=20)
        .take_while(|&percent| {
            launch_on(spec, load, 12.0, &slope(f64::from(percent) / 100.0)).top > 1.5
        })
        .last();
    format!(
        "{name:<22}{:>11.0}{:>11.2}{:>8.1}{:>10.1}{:>12}{:>10.2}",
        stop.distance * FEET,
        stop.mean,
        launch_on(spec, load, 60.0, &level).to_20,
        launch_on(spec, load, 60.0, &slope(0.05)).to_20,
        steepest.unwrap_or(0),
        cornering_limit(spec, 12.0, &level) / 9.81,
    )
}

/// Mean deceleration over 10 s with both feet off the pedals.
fn bus_coast(spec: &VehicleSpec, load: f64, speed: f64) -> f64 {
    let ground = Plane::default();
    let mut bus = bus_at(spec, load, speed, &ground);
    for _ in 0..(10.0 / DT) as usize {
        bus.step(&drive_controls(), &ground);
    }
    (speed - f64::from(bus.state().speed)) / 10.0
}

fn train_row(spec: &VehicleSpec) -> String {
    let track = ConstantTrack::default();
    let launch = train_launch(spec, 2, seated(spec), &track);
    let hill = ConstantTrack {
        grade: 0.05,
        ..track
    };
    let climb = train_launch(spec, 2, seated(spec), &hill);
    let stop = |mph: f64, emergency| train_stop(spec, 2, mph * MPH, emergency, &track);
    let slick = |adhesion| {
        let track = ConstantTrack { adhesion, ..track };
        train_stop(spec, 2, 35.0 * MPH, false, &track).distance * FEET
    };
    let mut coasting = Train::new(spec, 2, 0.0);
    coasting.place(0.0, 20.0, &track);
    for _ in 0..(20.0 / DT) as usize {
        coasting.step(&drive_controls(), &track);
    }
    let (service, emergency) = (stop(35.0, false), stop(35.0, true));
    format!(
        "{:<22}{:>6.2}{:>6.1}{:>6.1}{:>6.1}{:>6.1}{:>7.1}{:>7.3}{:>7.2}/{:<4.2}{:>7.2}/{:<4.2}{:>6.0}/{:<4.0}{:>6.0}/{:<4.0}{:>7.0}/{:<4.0}",
        spec.id,
        launch.peak,
        launch.to_20,
        launch.to_30,
        launch.to_50,
        launch.top / MPH,
        climb.top / MPH,
        (20.0 - coasting.speed()) / 20.0,
        service.peak,
        spec.performance.service_brake,
        emergency.peak,
        spec.performance.emergency_brake,
        service.distance * FEET,
        emergency.distance * FEET,
        stop(55.0, false).distance * FEET,
        stop(55.0, true).distance * FEET,
        slick(0.18),
        slick(0.05),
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
