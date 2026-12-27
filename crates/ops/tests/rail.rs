mod rig;

use rig::*;
use rtd_core::network::Mode;
use rtd_core::time::ServiceTime;
use rtd_core::vehicle::VehicleClass;
use rtd_ops::dispatch::{Message, Topic};
use rtd_ops::incidents::Rates;
use rtd_ops::input::*;
use rtd_ops::plan::Assignment;
use rtd_ops::{Setup, StartAt};

fn train(class: VehicleClass) -> Rig {
    let names = ["Alameda", "Broadway", "Osage", "Auraria"];
    let start = ServiceTime::hms(9, 0, 0);
    let mut t = trip("D", "18th & California", 0.0, start, &names);
    t.mode = if class == VehicleClass::LightRail {
        Mode::LightRail
    } else {
        Mode::CommuterRail
    };
    let mut assignment: Assignment = assignment(vec![t]);
    let v = &mut assignment.pieces[0].vehicle;
    v.class = class;
    v.combustion = false;
    v.cars = 3;
    v.doors_right = vec![true, false];
    let mut r = Rig::new(
        Setup {
            assignment,
            date: "2026-12-22".parse().unwrap(),
            seed: 1,
            rates: Rates::NONE,
            storm: None,
        },
        StartAt::Trip { trip: 0, stop: 0 },
    );
    r.around.rail = Some(RailScene {
        platform: Some(PlatformSide::Right),
        berth_offset: Some(0.2),
        train_control_active: Some(true),
        ..RailScene::default()
    });
    r.around.speed_limit = Some(24.0);
    r
}

fn right_doors(r: &mut Rig, open: bool) {
    r.controls.doors_open[0] = open;
    r.tick();
}

fn bell(r: &mut Rig) {
    for on in [true, false, true, false] {
        r.controls.bell = on;
        r.wait(0.3);
    }
}

/// Leaves the first station on time.
fn leave(r: &mut Rig, dwell: f64) {
    right_doors(r, true);
    r.wait(dwell);
    right_doors(r, false);
    bell(r);
    r.drive(r.x + 40.0, 25.0, false);
}

#[test]
fn starting_without_the_bell_is_noted() {
    for rings in [true, false] {
        let mut r = train(VehicleClass::LightRail);
        right_doors(&mut r, true);
        r.wait(20.0);
        right_doors(&mut r, false);
        if rings {
            bell(&mut r);
        }
        r.drive(r.x + 100.0, 25.0, false);
        assert_eq!(r.broken().is_empty(), rings, "{:?}", r.broken());
    }
}

#[test]
fn doors_open_only_beside_the_platform() {
    let mut r = train(VehicleClass::LightRail);
    leave(&mut r, 40.0);
    r.drive(r.stop_x(0, 1), 25.0, true);
    r.controls.doors_open[1] = true;
    r.tick();
    let broken = r.broken();
    assert_eq!(broken.len(), 1, "{broken:?}");
    assert!(broken[0].contains("door"), "{broken:?}");
}

#[test]
fn a_red_signal_needs_permission() {
    for authorized in [true, false] {
        let mut r = train(VehicleClass::LightRail);
        leave(&mut r, 40.0);
        r.drive(r.x + 30.0, 8.0, true);
        if authorized {
            r.act(Action::Send(Message::RequestToTalk(Some(Topic::Other))));
        }
        bell(&mut r);
        r.events.push(Event::RailSignal(RailSignal {
            aspect: RailAspect::Stop,
            street: false,
            authorized,
        }));
        r.drive(r.x + 60.0, 9.0, false);
        r.events.push(Event::RailSignal(RailSignal {
            aspect: RailAspect::Clear,
            street: false,
            authorized: false,
        }));
        r.drive(r.x + 10.0, 9.0, false);
        assert_eq!(
            r.broken().contains(&"lr-red-signal"),
            !authorized,
            "{:?}",
            r.broken()
        );
    }
}

/// Crosses at 25 mph, and sounds blasts of the given lengths, which end in
/// the crossing.
fn cross(class: VehicleClass, blasts: &[f64], quiet_zone: Option<bool>) -> Vec<String> {
    let mut r = train(class);
    leave(&mut r, 40.0);
    r.around.crossing = Some(Crossing {
        id: 4,
        distance: 300.0,
        warning_active: true,
        stop_exempt: false,
        gated: true,
        quiet_zone,
    });
    let mps = 25.0 * 0.44704;
    let total: f64 = blasts.iter().map(|b| b + 1.0).sum();
    r.drive(r.x + 300.0 - (total - 1.5) * mps, 25.0, false);
    for &b in blasts {
        for (on, length) in [(true, b), (false, 1.0)] {
            r.controls.horn = on;
            r.drive(r.x + length * mps, 25.0, false);
        }
    }
    r.drive(r.x + 120.0, 25.0, false);
    r.broken().into_iter().map(String::from).collect()
}

#[test]
fn the_horn_pattern_ends_in_the_crossing() {
    use VehicleClass::*;
    let good = [4.0, 4.0, 0.5, 4.5];
    let loud = Some(false);
    assert_eq!(cross(CommuterRail, &good, loud), [""; 0]);
    assert_eq!(cross(CommuterRail, &[4.0, 4.0], loud), ["cr-crossing-horn"]);
    assert_eq!(cross(CommuterRail, &[], Some(true)), [""; 0]);
    assert_eq!(cross(CommuterRail, &good, Some(true)), ["cr-quiet-zone"]);
}

#[test]
fn nobody_judges_the_horn_where_a_quiet_zone_is_unconfirmed() {
    use VehicleClass::*;
    for class in [LightRail, CommuterRail] {
        for blasts in [&[][..], &[4.0], &[4.0, 4.0, 0.5, 4.5]] {
            assert_eq!(cross(class, blasts, None), [""; 0]);
        }
    }
}

#[test]
fn a_train_never_leaves_a_station_early() {
    let mut r = train(VehicleClass::LightRail);
    leave(&mut r, 5.0);
    // An ordinary stop, and not a timepoint.
    r.drive(r.stop_x(0, 1), 45.0, true);
    right_doors(&mut r, true);
    r.wait(5.0);
    right_doors(&mut r, false);
    bell(&mut r);
    r.drive(r.x + 100.0, 25.0, false);
    assert_eq!(r.broken(), ["lr-no-early-departure"]);
}

#[test]
fn a_red_signal_is_long_only_once_the_doors_close() {
    for (open, closed) in [(100.0, 5.0), (5.0, 100.0)] {
        let mut r = train(VehicleClass::LightRail);
        leave(&mut r, 40.0);
        r.drive(r.stop_x(0, 1), 45.0, true);
        r.around.rail.as_mut().unwrap().signal = Some(SignalAhead {
            id: 7,
            distance: 10.0,
            aspect: RailAspect::Stop,
            street: false,
        });
        r.wait(1.0);
        right_doors(&mut r, true);
        r.wait(open);
        right_doors(&mut r, false);
        r.wait(closed);
        r.around.rail.as_mut().unwrap().signal = None;
        bell(&mut r);
        r.drive(r.x + 40.0, 25.0, false);
        let long = r.broken().contains(&"lr-red-signal-call");
        assert_eq!(long, closed > open, "{:?}", r.broken());
    }
}
