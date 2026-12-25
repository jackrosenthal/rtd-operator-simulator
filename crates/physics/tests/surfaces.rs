//! Grip, slides, and grades on winter roads.

mod common;

use common::*;
use glam::DVec3;
use rtd_core::vehicle::Controls;
use rtd_physics::{Bus, DT, Footing, Ground, Plane};

const FORTY_FOOT: &str = "gillig-lf40-6500";
const ARTICULATED: &str = "newflyer-xd60-9300";
const COACH: &str = "mci-d4500ct-3600";

fn surface(name: &str) -> Footing {
    let found = SURFACES.iter().find(|(n, _)| *n == name);
    found.unwrap_or_else(|| panic!("no surface {name}")).1
}

fn speed(bus: &Bus) -> f64 {
    f64::from(bus.state().speed)
}

/// Speed across the body at its front, and heading, in m/s and radians.
fn slide(bus: &Bus) -> (f64, f64) {
    let state = bus.state();
    let forward = state.orientation * DVec3::X;
    let across = state.velocity.dot(forward.cross(DVec3::Z)).abs();
    (across, forward.y.atan2(forward.x))
}

#[test]
fn anti_lock_brakes_use_most_of_the_grip() {
    for id in [FORTY_FOOT, ARTICULATED, COACH] {
        let spec = spec(id);
        let mut before = 0.0;
        for (name, footing) in SURFACES {
            let ground = Covered::new(footing);
            let stop = stop_on(&spec, seated(&spec), 30.0 * MPH, 1.0, &ground);
            let share = stop.mean / (f64::from(footing.friction) * 9.81);
            assert!((0.70..1.1).contains(&share), "{id} on {name}: {stop:?}");
            assert!(stop.distance > before, "{id} on {name}: {stop:?}");
            assert!(stop.yaw < 0.05, "{id} on {name}: {stop:?}");
            before = stop.distance;
        }
    }
}

#[test]
fn a_bus_starts_uphill_on_packed_snow_but_not_on_ice() {
    let spec = spec(FORTY_FOOT);
    let reach = |name| {
        let ground = Covered {
            plane: Plane {
                grade: 0.05,
                ..Plane::default()
            },
            footing: surface(name),
        };
        launch_on(&spec, seated(&spec), 15.0, &ground).top
    };
    assert!(reach("packed snow") > 3.0, "{}", reach("packed snow"));
    assert!(reach("sanded ice") > 1.5, "{}", reach("sanded ice"));
    assert!(reach("ice") < 1.5, "{}", reach("ice"));
}

#[test]
fn brakes_hold_a_bus_downhill_on_packed_snow() {
    let ground = Covered {
        plane: Plane {
            grade: -0.06,
            ..Plane::default()
        },
        footing: surface("packed snow"),
    };
    for id in [FORTY_FOOT, ARTICULATED, COACH] {
        let spec = spec(id);
        let stop = stop_on(&spec, seated(&spec), 20.0 * MPH, 0.6, &ground);
        assert!((25.0..60.0).contains(&stop.distance), "{id} {stop:?}");
        assert!(stop.yaw < 0.1, "{id} {stop:?}");
    }
}

/// Too much speed and throttle in a turn, then a driver who eases off, and
/// steers where the bus should go.
#[test]
fn slides_can_be_caught() {
    for id in [FORTY_FOOT, ARTICULATED, COACH] {
        for name in ["wet", "packed snow", "sanded ice"] {
            let spec = spec(id);
            let ground = Covered::new(surface(name));
            let grip = f64::from(ground.footing.friction) * 9.81;
            // Twice as tight as the grip allows.
            let entry = (0.5 * grip * 40.0).sqrt() + 3.0;
            let mut bus = bus_at(&spec, seated(&spec), entry, &ground);
            let mut widest = 0.0_f64;
            for i in 0..(15.0 / DT) as usize {
                let time = i as f64 * DT;
                let (_, heading) = slide(&bus);
                let controls = if time < 2.5 {
                    Controls {
                        steering: -0.5,
                        throttle: 0.8,
                        ..drive_controls()
                    }
                } else {
                    Controls {
                        steering: ((heading - 0.6) * 1.2).clamp(-0.5, 0.5) as f32,
                        throttle: 0.1,
                        ..drive_controls()
                    }
                };
                bus.step(&controls, &ground);
                widest = widest.max(bus.telemetry().tire_scrub);
            }
            let (across, heading) = slide(&bus);
            assert!(widest > 0.8, "{id} on {name} never slides: {widest}");
            assert!(across < 0.2, "{id} on {name} slides at {across} m/s");
            assert!((heading - 0.6).abs() < 0.1, "{id} on {name}: {heading}");
            assert!(bus.state().articulation.abs() < 0.1, "{id} on {name}");
            assert!(speed(&bus) > 2.0, "{id} on {name}");
        }
    }
}

#[test]
fn braking_in_a_curve_keeps_the_curve() {
    let turn = |spec: &_, ground: &Covered, brake| {
        let mut bus = bus_at(spec, seated(spec), 7.0, ground);
        let steering = -0.2;
        let mut turned = 0.0;
        for i in 0..(6.0 / DT) as usize {
            let controls = Controls {
                steering,
                brake: if i as f64 * DT > 2.0 { brake } else { 0.0 },
                throttle: 0.1,
                ..drive_controls()
            };
            bus.step(&controls, ground);
            let (across, heading) = slide(&bus);
            assert!(across < 2.0, "{across}");
            turned = heading;
        }
        (turned, bus)
    };
    for id in [FORTY_FOOT, ARTICULATED] {
        let spec = spec(id);
        let ground = Covered::new(surface("packed snow"));
        let (turned, bus) = turn(&spec, &ground, 1.0);
        assert!(speed(&bus).abs() < 0.5, "{id} {}", speed(&bus));
        assert!((0.15..1.5).contains(&turned), "{id} turned {turned}");
        assert!(bus.state().articulation.abs() < 0.5, "{id}");
    }
}

#[test]
fn deep_snow_drags() {
    let spec = spec(FORTY_FOOT);
    let coast = |loose| {
        let ground = Covered::new(Footing {
            friction: 0.27,
            wet: 0.0,
            loose,
        });
        let mut bus = bus_at(&spec, 0.0, 10.0, &ground);
        for _ in 0..(5.0 / DT) as usize {
            bus.step(&drive_controls(), &ground);
        }
        speed(&bus)
    };
    assert!(coast(0.0) - coast(0.10) > 1.0);
}

/// Half of the road is ice.
#[derive(Default)]
struct Split(Plane);

impl Ground for Split {
    fn sample(&self, x: f64, y: f64, near_z: f64) -> rtd_physics::GroundSample {
        self.0.sample(x, y, near_z)
    }

    fn footing(&self, _x: f64, y: f64, _sample: &rtd_physics::GroundSample) -> Footing {
        surface(if y > 0.0 { "ice" } else { "wet" })
    }
}

#[test]
fn one_icy_side_pulls_the_bus_but_a_driver_can_hold_it() {
    let spec = spec(FORTY_FOOT);
    let ground = Split::default();
    let mut bus = bus_at(&spec, seated(&spec), 13.0, &ground);
    let mut turned = 0.0_f64;
    let mut seconds = 0.0;
    while speed(&bus) > 0.2 && seconds < 20.0 {
        let (_, heading) = slide(&bus);
        turned = turned.max(heading.abs());
        let aside = bus.state().position.y;
        let controls = Controls {
            steering: (heading * 2.0 + aside * 0.15).clamp(-1.0, 1.0) as f32,
            brake: 1.0,
            ..drive_controls()
        };
        bus.step(&controls, &ground);
        seconds += DT;
    }
    assert!((3.0..9.0).contains(&seconds), "{seconds}");
    assert!(turned < 0.25, "{turned}");
}

/// The wheels with grip get half of the axle torque.  In first gear, that
/// carries the seated load up 15% on the 40-foot bus (10.0 kN·m), 12% on the
/// coach (10.5 kN·m), and 10% on the articulated bus (10.7 kN·m), counting
/// rolling resistance and the pull of the wheels on ice.  The grade is 80% of
/// the last.
#[test]
fn the_wheel_with_grip_pulls_the_bus_uphill() {
    let ground = Split(Plane {
        grade: 0.08,
        ..Plane::default()
    });
    for id in [FORTY_FOOT, ARTICULATED, COACH] {
        let spec = spec(id);
        let mut bus = bus_at(&spec, seated(&spec), 0.0, &ground);
        for _ in 0..(15.0 / DT) as usize {
            let (_, heading) = slide(&bus);
            let aside = bus.state().position.y;
            let controls = Controls {
                steering: (heading * 2.0 + aside * 0.15).clamp(-1.0, 1.0) as f32,
                throttle: 0.8,
                ..drive_controls()
            };
            bus.step(&controls, &ground);
        }
        assert!(speed(&bus) > 1.0, "{id} {}", speed(&bus));
    }
}
