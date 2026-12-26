mod common;

use common::*;
use glam::DVec3;
use rtd_core::vehicle::{Controls, Gear};
use rtd_physics::collision::{Collider, Obstacles};
use rtd_physics::{BrakeState, Bus, ConstantTrack, DT, Plane, Train};

const LIGHT: &str = "siemens-sd160";
const COMMUTER: &str = "rotem-silverliner-v";

fn run(train: &mut Train, controls: &Controls, track: &ConstantTrack, seconds: f64) {
    for _ in 0..(seconds / DT).round() as usize {
        train.step(controls, track);
    }
}

fn master(master: f32) -> Controls {
    Controls {
        master,
        ..drive_controls()
    }
}

#[test]
fn acceleration_and_braking_match_specifications() {
    let track = ConstantTrack::default();
    for id in [LIGHT, COMMUTER, "siemens-sd100"] {
        let spec = spec(id);
        let performance = spec.performance;
        let launch = train_launch(&spec, 2, seated(&spec), &track);
        let peak = launch.peak / f64::from(performance.acceleration);
        assert!((0.9..1.1).contains(&peak), "{id} {launch:?}");
        let top = launch.top / f64::from(performance.top_speed);
        assert!((0.97..1.03).contains(&top), "{id} {launch:?}");
        for (emergency, expected) in [
            (false, performance.service_brake),
            (true, performance.emergency_brake),
        ] {
            let stop = train_stop(&spec, 2, 15.0, emergency, &track);
            let mean = stop.mean / f64::from(expected);
            assert!((0.75..1.1).contains(&mean), "{id} {emergency} {stop:?}");
            let peak = stop.peak / f64::from(expected);
            assert!((0.9..1.2).contains(&peak), "{id} {emergency} {stop:?}");
        }
    }
}

#[test]
fn master_controller_limits_jerk() {
    let track = ConstantTrack::default();
    let mut train = Train::new(&spec(LIGHT), 3, 0.0);
    let mut worst = 0.0_f64;
    for step in 0..(30.0 / DT) as usize {
        let notch = if step as f64 * DT < 15.0 { 1.0 } else { -1.0 };
        // The last moments before a stop release the brakes' load at once.
        if step > 0 && train.speed() < 1.0 && notch < 0.0 {
            break;
        }
        train.step(&master(notch), &track);
        worst = worst.max(train.comfort(0).longitudinal_jerk.abs());
    }
    assert!((0.8..2.0).contains(&worst), "{worst}");
}

/// RTD's light rail design criteria (2024), section 13.2.6.
#[test]
fn light_rail_meets_design_criteria() {
    let track = ConstantTrack::default();
    let spec = spec(LIGHT);
    for speed in [15.0, 24.0] {
        let stop = train_stop(&spec, 2, speed, true, &track);
        let least = 2.5 - 0.006 * speed * 3.6;
        assert!(
            (least..1.3 * least).contains(&stop.mean),
            "{speed} m/s: {stop:?}"
        );
    }
    let hill = ConstantTrack {
        grade: 0.05,
        ..track
    };
    let climb = train_launch(&spec, 2, seated(&spec), &hill);
    assert!(climb.top > 40.0 * MPH, "{climb:?}");
}

#[test]
fn effort_pauses_between_power_and_braking() {
    let track = ConstantTrack::default();
    let mut train = Train::new(&spec(LIGHT), 1, 0.0);
    train.place(0.0, 15.0, &track);
    let coasting = |train: &mut Train, notch| {
        let mut seconds = 0.0;
        for _ in 0..(6.0 / DT) as usize {
            train.step(&master(notch), &track);
            let effort = train.telemetry().tractive_effort;
            seconds += if effort.abs() < 1.0 { DT } else { 0.0 };
        }
        seconds
    };
    coasting(&mut train, -0.3);
    let to_power = coasting(&mut train, 0.5);
    let to_brake = coasting(&mut train, -0.5);
    assert!((0.5..1.0).contains(&to_power), "{to_power}");
    assert!((0.2..0.5).contains(&to_brake), "{to_brake}");
}

/// Crushed leaves leave as little as 0.04 to 0.05.
#[test]
fn sand_and_slide_control_stop_a_train_on_leaves() {
    for id in [LIGHT, COMMUTER] {
        let spec = spec(id);
        let track = ConstantTrack {
            adhesion: 0.05,
            ..ConstantTrack::default()
        };
        let stop = train_stop(&spec, 2, 15.0, false, &track);
        // Beyond what the bare rail gives, and short of the dry rate.
        assert!((0.6..1.1).contains(&stop.mean), "{id} {stop:?}");
    }
}

#[test]
fn slippery_rail_lengthens_stops() {
    let spec = spec(LIGHT);
    let stop = |adhesion| {
        let track = ConstantTrack {
            adhesion,
            ..ConstantTrack::default()
        };
        train_stop(&spec, 2, 15.0, false, &track).distance
    };
    let (dry, icy) = (stop(0.30), stop(0.07));
    assert!((1.2..4.0).contains(&(icy / dry)), "{dry} {icy}");

    let track = ConstantTrack {
        adhesion: 0.06,
        ..ConstantTrack::default()
    };
    let mut train = Train::new(&spec, 1, 0.0);
    let mut sanded = false;
    for _ in 0..(5.0 / DT) as usize {
        train.step(&master(1.0), &track);
        sanded |= train.states()[0].wheel_slip && train.telemetry().sanding;
    }
    assert!(sanded);
}

#[test]
fn deadman_and_emergency_latch_until_the_train_stops() {
    let track = ConstantTrack::default();
    let mut train = Train::new(&spec(LIGHT), 2, 0.0);
    train.place(0.0, 15.0, &track);
    let mut controls = master(0.0);
    controls.deadman_held = false;
    run(&mut train, &controls, &track, 1.0);
    assert!(train.telemetry().deadman_warning);
    assert_eq!(train.telemetry().brake, BrakeState::Released);
    run(&mut train, &controls, &track, 1.0);
    assert_eq!(train.telemetry().brake, BrakeState::Emergency);
    controls.deadman_held = true;
    controls.master = 1.0;
    run(&mut train, &controls, &track, 15.0);
    assert_eq!(train.speed(), 0.0);
    assert_eq!(train.telemetry().brake, BrakeState::Emergency);
    controls.master = 0.0;
    run(&mut train, &controls, &track, 0.5);
    controls.master = 1.0;
    run(&mut train, &controls, &track, 3.0);
    assert!(train.speed() > 1.0);
}

#[test]
fn grade_starts_do_not_roll_back() {
    let track = ConstantTrack {
        grade: 0.05,
        ..ConstantTrack::default()
    };
    let spec = spec(LIGHT);
    let mut train = Train::new(&spec, 3, 0.0);
    run(&mut train, &master(0.0), &track, 60.0);
    assert!(train.distance().abs() < 0.02, "{}", train.distance());
    let mut lowest = train.distance();
    for _ in 0..(10.0 / DT) as usize {
        train.step(&master(1.0), &track);
        lowest = lowest.min(train.distance());
    }
    assert!(lowest > -0.03, "rolled back to {lowest}");
    assert!(train.speed() > 3.0, "{}", train.speed());
}

#[test]
fn dead_sections_interrupt_traction() {
    let track = ConstantTrack {
        dead: Some((200.0, 260.0)),
        ..ConstantTrack::default()
    };
    let mut train = Train::new(&spec(COMMUTER), 2, 0.0);
    train.place(170.0, 20.0, &track);
    let mut dark = false;
    let mut slowest = 20.0_f64;
    for _ in 0..(20.0 / DT) as usize {
        train.step(&master(1.0), &track);
        dark |= train.telemetry().line_voltage == 0.0;
        slowest = slowest.min(train.speed());
    }
    assert!(dark, "both pantographs pass the section");
    assert!(slowest > 19.0, "coasts through at {slowest}");
    assert!(train.telemetry().line_current > 20.0);
    assert!(train.speed() > 21.0, "{}", train.speed());
}

#[test]
fn doors_open_only_on_the_enabled_side_and_block_traction() {
    let track = ConstantTrack::default();
    let spec = spec(LIGHT);
    let mut train = Train::new(&spec, 2, 0.0);
    train.enable_doors(false, true);
    let mut controls = master(0.0);
    controls.doors_open = vec![true; spec.doors.len()];
    run(&mut train, &controls, &track, 5.0);
    for state in train.states() {
        for (opening, door) in state.doors.iter().zip(&spec.doors) {
            assert_eq!(*opening > 0.5, door.right_side);
        }
    }
    controls.master = 1.0;
    run(&mut train, &controls, &track, 5.0);
    assert_eq!(train.speed(), 0.0);
    controls.doors_open = vec![false; spec.doors.len()];
    run(&mut train, &controls, &track, 8.0);
    assert!(train.speed() > 1.0);
}

#[test]
fn the_plate_needs_an_open_front_door_and_holds_the_door() {
    let track = ConstantTrack::default();
    let spec = spec(LIGHT);
    let mut train = Train::new(&spec, 2, 0.0);
    let mut controls = Controls {
        ramp: true,
        doors_open: vec![false; spec.doors.len()],
        ..drive_controls()
    };
    run(&mut train, &controls, &track, 10.0);
    assert_eq!(train.states()[0].ramp, 0.0);
    controls.doors_open.fill(true);
    run(&mut train, &controls, &track, 12.0);
    let ramps = [0, 1].map(|car| train.states()[car].ramp);
    assert_eq!(ramps, [1.0, 0.0]);
    controls.doors_open.fill(false);
    run(&mut train, &controls, &track, 5.0);
    let doors = |train: &Train| [0, 2].map(|i| train.states()[0].doors[i]);
    assert_eq!(doors(&train), [1.0, 0.0]);
    controls.ramp = false;
    run(&mut train, &controls, &track, 12.0);
    assert_eq!(doors(&train), [0.0, 0.0]);
}

#[test]
fn cars_overhang_curves_and_stay_coupled() {
    let radius = 30.0;
    let track = ConstantTrack {
        curvature: 1.0 / radius,
        ..ConstantTrack::default()
    };
    let spec = spec(LIGHT);
    let mut train = Train::new(&spec, 4, 100.0);
    train.place(100.0, 4.0, &track);
    run(&mut train, &master(0.0), &track, 2.0);
    let center = DVec3::new(0.0, radius, 0.0);
    let length = f64::from(spec.length);
    for state in train.states() {
        // The nose swings outside of the rails, and the joint rides on its
        // bogie.
        let nose = state.position.distance(center);
        assert!((radius + 0.2..radius + 2.0).contains(&nose), "{nose}");
        let joint =
            state.position - state.orientation * DVec3::X * f64::from(spec.articulation.unwrap());
        assert!((joint.distance(center) - radius).abs() < 0.1);
        assert!(
            (-0.5..-0.1).contains(&state.articulation),
            "{}",
            state.articulation
        );
        // On a steady curve, the trucks share the joint's angle.
        let steer = state.steer_angle + state.articulation / 2.0;
        assert!(steer.abs() < 0.02, "{} at the truck", state.steer_angle);
    }
    assert!((train.length() - 4.0 * length).abs() < 0.05);
}

#[test]
fn superelevation_balances_a_curve() {
    let speed = 20.0_f64;
    let curvature = 1.0 / 400.0;
    let mut lateral = [0.0; 2];
    for (slot, cant) in lateral.iter_mut().zip([0.0, 0.08]) {
        let track = ConstantTrack {
            curvature,
            cant,
            ..ConstantTrack::default()
        };
        let mut train = Train::new(&spec(COMMUTER), 2, 0.0);
        train.place(0.0, speed, &track);
        run(&mut train, &master(0.0), &track, 2.0);
        *slot = f64::from(train.states()[0].lateral_acceleration);
    }
    assert!(
        (lateral[0] - speed * speed * curvature).abs() < 0.05,
        "{lateral:?}"
    );
    assert!(
        (lateral[0] - lateral[1] - 0.08 * 9.81).abs() < 0.05,
        "{lateral:?}"
    );
}

#[test]
fn identical_inputs_repeat_exactly() {
    let track = ConstantTrack {
        adhesion: 0.12,
        ..ConstantTrack::default()
    };
    let spec = spec(LIGHT);
    let drive = || {
        let mut train = Train::new(&spec, 3, 0.0);
        for i in 0..(40.0 / DT) as usize {
            let notch = (i as f32 * DT as f32 * 0.4).sin();
            let controls = Controls {
                gear: Gear::Drive,
                ..master(notch)
            };
            train.step(&controls, &track);
        }
        format!("{:?}", train.states())
    };
    assert_eq!(drive(), drive());
}

#[test]
fn reverse_backs_up() {
    let track = ConstantTrack::default();
    let mut train = Train::new(&spec(LIGHT), 2, 0.0);
    let mut controls = master(0.4);
    controls.gear = Gear::Reverse;
    run(&mut train, &controls, &track, 10.0);
    assert!(train.speed() < -2.0, "{}", train.speed());
    controls.master = -1.0;
    run(&mut train, &controls, &track, 10.0);
    assert_eq!(train.speed(), 0.0);
}

#[test]
fn a_train_pushes_a_bus_off_a_crossing() {
    let track = ConstantTrack::default();
    let ground = Plane::default();
    let mut train = Train::new(&spec(LIGHT), 2, 0.0);
    train.place(0.0, 12.0, &track);
    let mut bus = Bus::new(&spec("gillig-lf40-6500"));
    let across = std::f64::consts::FRAC_PI_2;
    bus.place(
        DVec3::new(20.0, 4.0, 0.0),
        across,
        0.0,
        Gear::Neutral,
        &ground,
    );
    let mut collider = Collider::new();
    let mut bodies = Vec::new();
    let (mut impulse, mut slowest) = (0.0_f64, 12.0_f64);
    for _ in 0..(3.0 / DT) as usize {
        train.step(&master(0.0), &track);
        bus.step(&Controls::default(), &ground);
        bodies.clear();
        train.collision_bodies(1, &mut bodies);
        let cars = bodies.len();
        bus.collision_bodies(2, &mut bodies);
        for contact in collider.step(&mut bodies, &Obstacles::default()) {
            impulse = impulse.max(contact.impulse);
        }
        train.apply_collision(&bodies[..cars]);
        bus.apply_collision(&bodies[cars..]);
        slowest = slowest.min(train.speed());
    }
    assert!((3e4..2.5e5).contains(&impulse), "{impulse}");
    assert!((6.0..11.9).contains(&slowest), "{slowest}");
    assert!(bus.state().position.x > 25.0, "{:?}", bus.state());
}
