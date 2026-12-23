mod common;

use common::*;
use glam::{DVec2, DVec3};
use rtd_core::vehicle::{Controls, Gear, Powertrain};
use rtd_core::world::Surface;
use rtd_physics::collision::{Collider, Obstacles, Segment};
use rtd_physics::{Bus, DT, Ground, GroundSample, HarshEvent, Plane, RoadCondition};

const FORTY_FOOT: &str = "gillig-lf40-6500";
const ARTICULATED: &str = "newflyer-xd60-9300";
const COACH: &str = "mci-d4500ct-3600";
const ELECTRIC: &str = "byd-k10mr-1650";

fn run(bus: &mut Bus, controls: &Controls, ground: &impl Ground, seconds: f64) {
    for _ in 0..(seconds / DT).round() as usize {
        bus.step(controls, ground);
    }
}

fn speed(bus: &Bus) -> f64 {
    f64::from(bus.state().speed)
}

fn heading(bus: &Bus) -> f64 {
    let forward = bus.state().orientation * DVec3::X;
    forward.y.atan2(forward.x)
}

/// Holds a speed along the current lane with a proportional driver.
fn cruise(bus: &Bus, target: f64) -> Controls {
    let error = target - speed(bus);
    Controls {
        throttle: (0.3 + error).clamp(0.0, 1.0) as f32,
        ..drive_controls()
    }
}

#[test]
fn launch_times_match_transit_buses() {
    let bus = spec(FORTY_FOOT);
    let launch = bus_launch(&bus, seated(&bus), 0.0, 60.0);
    // Purchase specifications after APTA's allow 18 s and 60 s at gross
    // weight.
    assert!((9.0..16.0).contains(&launch.to_30), "{launch:?}");
    assert!((24.0..45.0).contains(&launch.to_50), "{launch:?}");
    assert!(launch.peak < 2.2, "{launch:?}");
}

#[test]
fn full_bus_climbs_a_steep_grade() {
    let bus = spec(FORTY_FOOT);
    let payload = f64::from(bus.gross_mass - bus.curb_mass);
    let climb = bus_launch(&bus, payload, 0.10, 60.0);
    assert!((7.0..25.0).contains(&(climb.top / MPH)), "{climb:?}");
}

#[test]
fn stopping_distances_follow_the_road() {
    const FEET: f64 = 3.28084;
    for id in [FORTY_FOOT, ARTICULATED, COACH] {
        let bus = spec(id);
        let payload = f64::from(bus.gross_mass - bus.curb_mass);
        let stop = |mph: f64, condition| bus_stop(&bus, payload, mph * MPH, 1.0, condition);
        // FMVSS 121 limits a loaded bus to 280 ft.
        let dry = stop(60.0, RoadCondition::Dry);
        assert!(
            (160.0..280.0).contains(&(dry.distance * FEET)),
            "{id} {dry:?}"
        );
        let wet = stop(40.0, RoadCondition::Wet);
        let snow = stop(40.0, RoadCondition::Snow);
        let ice = stop(20.0, RoadCondition::Ice);
        assert!((3.5..5.6).contains(&wet.mean), "{id} {wet:?}");
        assert!((1.4..2.6).contains(&snow.mean), "{id} {snow:?}");
        assert!((0.5..1.0).contains(&ice.mean), "{id} {ice:?}");
        // Anti-lock braking keeps the bus straight.
        for s in [dry, wet, snow, ice] {
            assert!(s.yaw < 0.05, "{id} {s:?}");
        }
    }
}

#[test]
fn turning_circles_match_specifications() {
    for id in [FORTY_FOOT, ARTICULATED, COACH, ELECTRIC] {
        let bus = spec(id);
        let radius = turning_radius(&bus);
        let expected = f64::from(bus.performance.turning_radius);
        assert!((radius / expected - 1.0).abs() < 0.05, "{id} {radius}");
    }
}

#[test]
fn brakes_hold_on_a_grade_without_creep() {
    let ground = Plane {
        grade: 0.12,
        ..Plane::default()
    };
    for (id, controls) in [
        (
            FORTY_FOOT,
            Controls {
                parking_brake: true,
                ..Controls::default()
            },
        ),
        (
            ARTICULATED,
            Controls {
                brake: 0.7,
                ..drive_controls()
            },
        ),
    ] {
        let spec = spec(id);
        let mut bus = bus_at(&spec, seated(&spec), 0.0, &ground);
        run(&mut bus, &controls, &ground, 5.0);
        let start = bus.state().position;
        run(&mut bus, &controls, &ground, 60.0);
        let moved = bus.state().position.distance(start);
        assert!(moved < 0.01, "{id} moved {moved} m");
    }
}

#[test]
fn neutral_rolls_back_and_drive_creeps() {
    let hill = Plane {
        grade: 0.05,
        ..Plane::default()
    };
    let spec = spec(FORTY_FOOT);
    let mut bus = bus_at(&spec, 0.0, 0.0, &hill);
    let neutral = Controls::default();
    run(&mut bus, &neutral, &hill, 6.0);
    assert!(speed(&bus) < -1.0, "{}", speed(&bus));

    let flat = Plane::default();
    let mut bus = bus_at(&spec, 0.0, 0.0, &flat);
    run(&mut bus, &drive_controls(), &flat, 15.0);
    assert!((0.8..3.0).contains(&speed(&bus)), "{}", speed(&bus));
}

#[test]
fn highway_speed_is_stable_after_a_steering_pulse() {
    let ground = Plane::default();
    for id in [FORTY_FOOT, ARTICULATED, COACH] {
        let spec = spec(id);
        let target = 55.0 * MPH;
        let mut bus = bus_at(&spec, seated(&spec), target, &ground);
        for i in 0..(20.0 / DT) as usize {
            let mut controls = cruise(&bus, target);
            let time = i as f64 * DT;
            if (2.0..2.6).contains(&time) {
                controls.steering = 0.06;
            }
            bus.step(&controls, &ground);
        }
        let forward = bus.state().orientation * DVec3::X;
        let slide = bus.state().velocity.dot(forward.cross(DVec3::Z));
        assert!(slide.abs() < 0.1, "{id} slides at {slide} m/s");
        assert!(bus.state().articulation.abs() < 0.01, "{id}");
        assert!((speed(&bus) - target).abs() < 1.0, "{id} {}", speed(&bus));
    }
}

#[test]
fn cornering_leans_outward_and_folds_the_joint() {
    let ground = Plane::default();
    let spec = spec(ARTICULATED);
    let mut bus = bus_at(&spec, seated(&spec), 6.0, &ground);
    for _ in 0..(12.0 / DT) as usize {
        let controls = Controls {
            steering: -0.6,
            ..cruise(&bus, 6.0)
        };
        bus.step(&controls, &ground);
    }
    let state = bus.state();
    assert!(state.lateral_acceleration > 1.0, "turns left: {state:?}");
    let left = state.orientation * DVec3::Y;
    assert!(left.z > 0.01, "leans right: {left}");
    // The rear half trails toward the outside of a left turn.
    assert!((-0.8..-0.2).contains(&state.articulation), "{state:?}");
    let (joint, _) = bus.section_pose(1);
    let expected =
        state.position - state.orientation * DVec3::X * f64::from(spec.articulation.unwrap());
    assert!(joint.distance(expected) < 0.05, "{joint} {expected}");
}

#[test]
fn traction_control_limits_wheelspin_on_ice() {
    let ground = Plane {
        condition: RoadCondition::Ice,
        ..Plane::default()
    };
    let spec = spec(FORTY_FOOT);
    let mut bus = bus_at(&spec, 0.0, 0.0, &ground);
    let controls = Controls {
        throttle: 1.0,
        ..drive_controls()
    };
    let mut intervened = false;
    for _ in 0..(10.0 / DT) as usize {
        bus.step(&controls, &ground);
        intervened |= bus.telemetry().traction_control_active;
    }
    assert!(intervened);
    assert!((1.5..8.0).contains(&speed(&bus)), "{}", speed(&bus));
    assert!(heading(&bus).abs() < 0.05);
}

#[test]
fn retarder_and_regeneration_slow_the_bus() {
    let ground = Plane::default();
    for id in [FORTY_FOOT, ELECTRIC] {
        let spec = spec(id);
        let mut bus = bus_at(&spec, 0.0, 15.0, &ground);
        let before = bus.telemetry().energy_kwh;
        let light = Controls {
            brake: 0.2,
            ..drive_controls()
        };
        run(&mut bus, &light, &ground, 5.0);
        assert!(bus.telemetry().retarder > 0.5, "{id}");
        assert!(speed(&bus) < 13.0, "{id} {}", speed(&bus));
        if id == ELECTRIC {
            assert!(bus.telemetry().energy_kwh < before);
        }
    }
}

#[test]
fn open_doors_and_kneeling_hold_the_bus() {
    let ground = Plane::default();
    let spec = spec(FORTY_FOOT);
    let mut bus = bus_at(&spec, 0.0, 0.0, &ground);
    let mut controls = Controls {
        doors_open: vec![true, false],
        kneel: true,
        ramp: true,
        ..drive_controls()
    };
    run(&mut bus, &controls, &ground, 10.0);
    let state = bus.state();
    assert_eq!((state.doors[0], state.doors[1]), (1.0, 0.0));
    assert_eq!((state.kneel, state.ramp), (1.0, 1.0));
    assert!(state.interlock);
    let floor = state.position.z;
    assert!((-0.11..-0.06).contains(&floor), "kneeled to {floor}");

    // The door waits for the ramp, and the throttle does nothing.
    let start = state.position;
    controls.throttle = 1.0;
    run(&mut bus, &controls, &ground, 5.0);
    assert!(bus.state().position.distance(start) < 0.02);
    controls.doors_open = vec![false, false];
    controls.throttle = 0.0;
    run(&mut bus, &controls, &ground, 1.0);
    assert_eq!(bus.state().doors[0], 1.0);

    controls.ramp = false;
    controls.kneel = false;
    run(&mut bus, &controls, &ground, 10.0);
    assert!(bus.state().interlock, "waits for the brake pedal");
    controls.brake = 0.3;
    run(&mut bus, &controls, &ground, 0.5);
    assert!(!bus.state().interlock);
    controls.brake = 0.0;
    controls.throttle = 0.5;
    run(&mut bus, &controls, &ground, 4.0);
    assert!(speed(&bus) > 1.0);

    controls.doors_open = vec![true, true];
    run(&mut bus, &controls, &ground, 2.0);
    assert_eq!(bus.state().doors, [0.0, 0.0], "doors stay shut in motion");
}

#[test]
fn interlock_holds_a_full_bus_on_a_hill_and_lets_go_gently() {
    // Georgia's purchase specifications, after APTA's, ask for a 6% grade.
    let hill = Plane {
        grade: 0.06,
        ..Plane::default()
    };
    for (id, too_light, enough) in [(FORTY_FOOT, 0.15, 0.35), (ARTICULATED, 0.45, 0.62)] {
        let spec = spec(id);
        let payload = f64::from(spec.gross_mass - spec.curb_mass);
        let mut bus = bus_at(&spec, payload, 0.0, &hill);
        let mut controls = drive_controls();
        controls.doors_open = vec![true; spec.doors.len()];
        run(&mut bus, &controls, &hill, 3.0);
        let start = bus.state().position;
        run(&mut bus, &controls, &hill, 10.0);
        let rolled = bus.state().position.distance(start);
        assert!(rolled < 0.02, "{id} rolled {rolled} m");

        controls.doors_open.fill(false);
        controls.brake = too_light;
        run(&mut bus, &controls, &hill, 5.0);
        assert!(bus.state().interlock, "{id}");
        controls.brake = enough;
        run(&mut bus, &controls, &hill, 0.5);
        assert!(!bus.state().interlock, "{id}");

        // The foot moves to the throttle.
        let start = bus.state().position.x;
        let (mut back, mut jolt) = (0.0_f64, 0.0_f64);
        for i in 0..(4.0 / DT) as usize {
            let time = i as f32 * DT as f32;
            controls.brake = (enough - 3.0 * time).max(0.0);
            controls.throttle = ((time - 0.3) * 0.8).clamp(0.0, 0.7);
            bus.step(&controls, &hill);
            back = back.max(start - bus.state().position.x);
            jolt = jolt.max(bus.comfort().longitudinal_jerk.abs());
        }
        assert!(back < 0.05, "{id} rolled back {back} m");
        assert!(jolt < HarshEvent::Jerk.limit(), "{id} jolts at {jolt}");
        assert!(speed(&bus) > 1.0, "{id} {}", speed(&bus));
    }
}

#[test]
fn harsh_events_follow_the_scored_limits() {
    let rules: toml::Table = rtd_core::assets::load("service/operating_rules.toml").unwrap();
    let rules = rules["rule"].as_array().unwrap();
    for (id, event) in [
        ("smooth-acceleration", HarshEvent::Acceleration),
        ("smooth-braking", HarshEvent::Braking),
        ("smooth-cornering", HarshEvent::Cornering),
        ("smooth-jerk", HarshEvent::Jerk),
    ] {
        let rule = rules.iter().find(|r| r["id"].as_str() == Some(id)).unwrap();
        assert_eq!(rule["bands"]["harsh"].as_float(), Some(event.limit()));
    }

    let ground = Plane::default();
    let spec = spec(FORTY_FOOT);
    let events = |pedal: f32| {
        let mut bus = bus_at(&spec, seated(&spec), 13.0, &ground);
        let mut seen = Vec::new();
        for i in 0..(8.0 / DT) as usize {
            // Half a second from the first touch, and easing off to stop.
            let rise = pedal * (i as f32 * DT as f32 / 0.5).min(1.0);
            let controls = Controls {
                brake: if speed(&bus) < 1.5 {
                    rise.min(0.2)
                } else {
                    rise
                },
                ..drive_controls()
            };
            bus.step(&controls, &ground);
            seen.extend(bus.comfort().harsh);
        }
        seen
    };
    assert_eq!(events(0.3), []);
    let hard = events(1.0);
    assert!(hard.len() <= 4, "each event counts once: {hard:?}");
    assert!(
        hard.contains(&HarshEvent::Braking) || hard.contains(&HarshEvent::Jerk),
        "{hard:?}"
    );
}

#[test]
fn rear_corners_swing_out_of_a_tight_turn() {
    for spec in vehicle_specs().unwrap().iter().filter(|s| !is_rail(s)) {
        let swing = tail_swing(spec);
        assert!((0.1..0.9).contains(&swing), "{} {swing}", spec.id);
    }
}

#[test]
fn spring_brakes_set_when_air_runs_out() {
    let ground = Plane::default();
    let spec = spec(FORTY_FOOT);
    let mut bus = bus_at(&spec, 0.0, 10.0, &ground);
    bus.set_engine_running(false);
    bus.set_air_pressure([30.0, 30.0]);
    run(&mut bus, &drive_controls(), &ground, 8.0);
    assert!(speed(&bus).abs() < 0.01, "{}", speed(&bus));
    assert!(bus.air().is_some_and(|air| air.low_air()));
}

/// A road with a 15 cm sidewalk north of `y = 1.6`.
struct Curb;

impl Ground for Curb {
    fn sample(&self, x: f64, y: f64, near_z: f64) -> GroundSample {
        let mut sample = Plane::default().sample(x, y, near_z);
        if y > 1.6 {
            sample.height += 0.15;
            sample.surface = Surface::Concrete;
        }
        sample
    }
}

#[test]
fn curbs_resist_a_scrape_and_yield_to_a_steep_approach() {
    let spec = spec(FORTY_FOOT);
    let mut bus = Bus::new(&spec);
    bus.place(DVec3::ZERO, 0.05, 3.0, Gear::Drive, &Curb);
    let mut strike = 0.0_f64;
    for _ in 0..(6.0 / DT) as usize {
        bus.step(&cruise(&bus, 3.0), &Curb);
        strike = strike.max(bus.telemetry().curb_strike);
    }
    // Closing speed across the curb line: 3 m/s at 0.05 rad.
    assert!((0.05..0.6).contains(&strike), "{strike}");
    assert!(
        bus.state().position.z.abs() < 0.05,
        "stays on the road: {:?}",
        bus.state()
    );

    let mut bus = Bus::new(&spec);
    bus.place(DVec3::ZERO, 0.6, 4.0, Gear::Drive, &Curb);
    let mut bounce = 0.0_f64;
    for _ in 0..(6.0 / DT) as usize {
        bus.step(&cruise(&bus, 4.0), &Curb);
        bounce = bounce.max(bus.comfort().vertical.abs());
    }
    assert!(
        (bus.state().position.z - 0.15).abs() < 0.04,
        "{:?}",
        bus.state()
    );
    assert!((1.0..40.0).contains(&bounce), "{bounce}");
}

#[test]
fn walls_stop_and_deflect_buses() {
    let ground = Plane::default();
    let wall = |a: DVec2, b: DVec2| {
        Obstacles::new(vec![Segment {
            a,
            b,
            radius: 0.1,
            z: (0.0, 3.0),
        }])
    };
    let head_on = wall(DVec2::new(15.0, -20.0), DVec2::new(15.0, 20.0));
    let glancing = wall(DVec2::new(0.0, 1.6), DVec2::new(200.0, 1.6));
    for (id, obstacles, angle, stops) in [
        (FORTY_FOOT, &head_on, 0.0, true),
        (ARTICULATED, &head_on, 0.0, true),
        (FORTY_FOOT, &glancing, 0.05, false),
        (ARTICULATED, &glancing, 0.05, false),
    ] {
        let spec = spec(id);
        let mut bus = Bus::new(&spec);
        bus.place(DVec3::ZERO, angle, 12.0, Gear::Drive, &ground);
        let mut collider = Collider::new();
        let mut bodies = Vec::new();
        let mut hardest = 0.0_f64;
        let coast = Controls {
            throttle: if stops { 1.0 } else { 0.3 },
            ..drive_controls()
        };
        for _ in 0..(6.0 / DT) as usize {
            bus.step(&coast, &ground);
            bodies.clear();
            bus.collision_bodies(1, &mut bodies);
            for c in collider.step(&mut bodies, obstacles) {
                hardest = hardest.max(c.closing_speed);
            }
            bus.apply_collision(&bodies);
            assert!(
                speed(&bus).abs() < 14.0,
                "{id} gained speed: {}",
                speed(&bus)
            );
        }
        let position = bus.state().position;
        if stops {
            assert!((11.0..13.0).contains(&hardest), "{id} {hardest}");
            assert!(speed(&bus).abs() < 0.5, "{id} {}", speed(&bus));
            assert!(position.x < 15.2, "{id} {position}");
        } else {
            assert!(position.x > 40.0, "{id} {position}");
            assert!(position.y < 1.6, "{id} {position}");
            assert!(heading(&bus).abs() < 0.1, "{id} {}", heading(&bus));
        }
    }
}

#[test]
fn identical_inputs_repeat_exactly() {
    let spec = spec(ARTICULATED);
    let drive = || {
        let mut bus = bus_at(&spec, 1500.0, 0.0, &Curb);
        for i in 0..(20.0 / DT) as usize {
            let t = i as f32 * DT as f32;
            let controls = Controls {
                steering: (t * 0.7).sin() * 0.3,
                throttle: (t * 0.3).cos().max(0.0),
                brake: (-(t * 0.3).cos() * 0.4).max(0.0),
                ..drive_controls()
            };
            bus.step(&controls, &Curb);
        }
        format!("{:?}", bus.state())
    };
    assert_eq!(drive(), drive());
}

/// Potholes, ledges, and side slopes, with patches of ice.
struct Rubble;

impl Ground for Rubble {
    fn sample(&self, x: f64, y: f64, _near_z: f64) -> GroundSample {
        let ledge = if (x / 7.0).sin() * (y / 5.0).cos() > 0.6 {
            0.22
        } else {
            0.0
        };
        let icy = (x / 23.0).sin() > 0.5;
        let slope = 0.12 * (x / 40.0).cos();
        GroundSample {
            height: 4.8 * (x / 40.0).sin() + ledge,
            normal: DVec3::new(-slope, 0.0, 1.0).normalize(),
            friction: if icy { 0.1 } else { 0.8 },
            surface: Surface::Dirt,
        }
    }
}

#[test]
fn abuse_never_destabilizes_a_bus() {
    for spec in vehicle_specs().unwrap().iter().filter(|s| !is_rail(s)) {
        for seed in 0..4 {
            let mut bus = Bus::new(spec);
            bus.set_load(f64::from(spec.gross_mass - spec.curb_mass) * f64::from(seed) / 3.0);
            bus.place(DVec3::ZERO, f64::from(seed), 0.0, Gear::Drive, &Rubble);
            let mut random = 0x9E37_79B9_u32 + seed;
            let mut controls = drive_controls();
            for i in 0..(60.0 / DT) as usize {
                if i % 90 == 0 {
                    let mut draw = || {
                        random ^= random << 13;
                        random ^= random >> 17;
                        random ^= random << 5;
                        random as f32 / u32::MAX as f32
                    };
                    controls.steering = draw() * 2.0 - 1.0;
                    controls.throttle = draw() * 1.5;
                    controls.brake = (draw() * 4.0 - 3.0).max(0.0);
                    controls.gear = if draw() < 0.15 {
                        Gear::Reverse
                    } else {
                        Gear::Drive
                    };
                }
                bus.step(&controls, &Rubble);
                let state = bus.state();
                let up = state.orientation * DVec3::Z;
                assert!(
                    state.position.is_finite() && up.z > 0.75,
                    "{} {state:?}",
                    spec.id
                );
                assert!(state.velocity.length() < 45.0, "{} {state:?}", spec.id);
                assert!(state.articulation.abs() < 1.1, "{} {state:?}", spec.id);
            }
        }
    }
}

#[test]
fn hybrids_launch_like_diesels_and_recover_energy() {
    let mut spec = spec(FORTY_FOOT);
    spec.powertrain = Powertrain::DieselHybrid {
        engine: "Cummins ISB6.7".into(),
        power: 209e3,
        motor_power: 200e3,
        system: "BAE HybriDrive series".into(),
    };
    let launch = bus_launch(&spec, seated(&spec), 0.0, 60.0);
    assert!((9.0..16.0).contains(&launch.to_30), "{launch:?}");
    let stop = bus_stop(&spec, seated(&spec), 15.0, 0.5, RoadCondition::Dry);
    assert!((1.0..4.0).contains(&stop.mean), "{stop:?}");
}

#[test]
fn transmission_does_not_hunt_on_a_grade() {
    let spec = spec(FORTY_FOOT);
    for grade in [0.02, 0.04, 0.06, 0.08] {
        let ground = Plane {
            grade,
            ..Plane::default()
        };
        let mut bus = bus_at(&spec, seated(&spec), 0.0, &ground);
        let controls = Controls {
            throttle: 1.0,
            ..drive_controls()
        };
        run(&mut bus, &controls, &ground, 60.0);
        let mut shifts = 0;
        for _ in 0..(60.0 / DT) as usize {
            let before = bus.state().gear_number;
            bus.step(&controls, &ground);
            shifts += i32::from(bus.state().gear_number != before);
        }
        assert!(shifts <= 2, "{shifts} shifts at {grade}");
    }
}
