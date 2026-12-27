mod rig;

use rig::*;
use rtd_core::time::ServiceTime;
use rtd_core::vehicle::{Blinker, Gear};
use rtd_ops::career::Career;
use rtd_ops::dispatch::{Canned, Instruction, Message, Topic};
use rtd_ops::fares::FareEvent;
use rtd_ops::incidents::{Kind, Rates, Trouble};
use rtd_ops::input::*;
use rtd_ops::output::{NoticeKind, Phase};
use rtd_ops::plan::*;
use rtd_ops::rules::Severity;
use rtd_ops::storm::Storm;
use rtd_ops::tickets::TicketEvent;
use rtd_ops::{Setup, StartAt};

const NAMES: [&str; 5] = [
    "Colfax & Yosemite",
    "Colfax & Xenia",
    "Colfax & Verbena",
    "Colfax & Quebec",
    "Colfax & Oneida",
];

fn noon() -> ServiceTime {
    ServiceTime::hms(12, 0, 0)
}

fn setup(assignment: Assignment) -> Setup {
    Setup {
        assignment,
        date: "2026-12-22".parse().unwrap(),
        seed: 7,
        rates: Rates::NONE,
        storm: None,
    }
}

fn one_trip() -> Rig {
    let t = trip("15", "Union Station", 0.0, noon(), &NAMES);
    Rig::new(
        setup(assignment(vec![t])),
        StartAt::Trip { trip: 0, stop: 0 },
    )
}

#[test]
fn an_on_time_trip_is_clean() {
    let mut r = one_trip();
    r.begin(0);
    for s in 1..4 {
        r.serve(0, s);
    }
    r.finish(0);
    assert_eq!(r.broken(), [""; 0]);
    assert_eq!(r.ops.phase(), Phase::PullIn);
    let d = r.ops.debrief(&Career::default());
    assert_eq!((d.record.departures, d.record.on_time), (2, 2));
    assert_eq!(d.trips[0].tally.served, 5);
    assert_eq!(d.points, 0);
}

#[test]
fn a_clean_trip_earns_praise() {
    let names: Vec<String> = (0..13).map(|i| format!("Colfax & {i}th")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let run = |late: f64| {
        let t = trip("15", "Union Station", 0.0, noon(), &names);
        let mut r = Rig::new(
            setup(assignment(vec![t])),
            StartAt::Trip { trip: 0, stop: 0 },
        );
        r.begin(0);
        r.wait(late);
        for s in 1..12 {
            r.serve(0, s);
        }
        r.finish(0);
        let praise = r.ops.ledger.commendations.iter();
        praise.map(|c| c.title.clone()).collect::<Vec<_>>()
    };
    let praise = run(0.0);
    assert!(praise.iter().any(|t| t == "By the book"));
    assert!(praise.iter().any(|t| t == "On time"));
    assert!(!run(900.0).iter().any(|t| t == "On time"));
}

#[test]
fn leaving_a_timepoint_early_counts_and_repeats_escalate() {
    let mut r = one_trip();
    r.begin(0);
    r.serve(0, 1);
    // Skipping the second stop, where nobody waits, gains time.
    r.pull_up(0, 3);
    r.open();
    r.wait(3.0);
    r.close();
    r.pull_away();
    assert_eq!(r.broken(), ["timepoint-early"]);
    let f = &r.ops.ledger.findings[0];
    assert!(!f.severity_stated && f.measured[0].observed < -10.0);
    let first = r.ops.debrief(&Career::default());
    assert_eq!(first.record.charges[0].severity, Severity::ClassC);
    assert_eq!(first.points, 2);
    let career = Career {
        shifts: vec![first.record],
    };
    let second = r.ops.debrief(&career);
    assert_eq!(second.record.charges[0].severity, Severity::ClassB);
    assert_eq!(second.points, 6);
}

#[test]
fn free_running_allows_early_departures() {
    for (free, expected) in [
        (FreeRunning::Yes, None),
        (FreeRunning::Unknown, Some(Severity::Advice)),
    ] {
        let mut t = trip("15", "Union Station", 0.0, noon(), &NAMES);
        t.stops[3].free_running = free;
        let mut r = Rig::new(
            setup(assignment(vec![t])),
            StartAt::Trip { trip: 0, stop: 0 },
        );
        r.begin(0);
        r.drive(r.stop_x(0, 3) + 60.0, 30.0, false);
        let early = r
            .ops
            .ledger
            .findings
            .iter()
            .find(|f| f.rule == "timepoint-early");
        assert_eq!(early.map(|f| f.severity), expected);
    }
}

#[test]
fn passing_a_waiting_customer_depends_on_the_reason() {
    let pass = |full: bool, report: bool, visually_impaired: bool| {
        let mut r = one_trip();
        r.begin(0);
        r.around.next_stop = Some(StopScene {
            stop: 1,
            waiting: 2,
            visually_impaired_waiting: visually_impaired,
            ..StopScene::default()
        });
        r.cabin.full = full;
        r.drive(r.stop_x(0, 1) + 60.0, 28.0, false);
        if report {
            r.act(Action::Send(Message::Canned(Canned::FullBus)));
        }
        r.pause(200.0);
        r.broken().into_iter().map(String::from).collect::<Vec<_>>()
    };
    assert_eq!(pass(false, false, false), ["pass-up"]);
    assert_eq!(pass(true, true, false), [""; 0]);
    assert_eq!(pass(true, false, false), ["pass-up-full-report"]);
    // Even a full bus stops for a customer with a visual impairment.
    assert_eq!(pass(true, true, true), ["pass-up"]);
}

#[test]
fn a_vehicle_which_appears_farther_on_heads_for_the_stop_ahead() {
    let mut r = one_trip();
    let next = |r: &Rig| r.ops.tracker().and_then(|t| t.next_stop());
    r.x = r.stop_x(0, 2) - 60.0;
    let dist = r.ops.trip_plan(0).stops[2].dist - 60.0;
    r.ops.resume(dist, r.time);
    r.tick();
    assert_eq!(next(&r), Some(2));
    assert_eq!(r.ops.phase(), Phase::InService { trip: 0 });
    r.serve(0, 2);
    assert_eq!(next(&r), Some(3));
}

#[test]
fn a_missed_request_ends_at_the_next_stop_served() {
    for serve_next in [true, false] {
        let mut r = one_trip();
        r.begin(0);
        r.cabin.stop_requested = true;
        r.drive(r.stop_x(0, 1) + 60.0, 28.0, false);
        r.cabin.stop_requested = false;
        if serve_next {
            r.serve(0, 2);
        }
        r.pause(100.0);
        assert_eq!(r.broken().contains(&"missed-stop"), !serve_next);
    }
}

#[test]
fn a_shared_stop_takes_a_second_stop_for_whoever_cannot_see_the_bus() {
    let serve = |waits: bool, again: bool| {
        let mut r = one_trip();
        r.begin(0);
        let scene = StopScene {
            stop: 1,
            waiting: 1,
            visually_impaired_waiting: true,
            obstructed: true,
            bus_ahead: true,
            ..StopScene::default()
        };
        r.around.next_stop = Some(scene);
        let sign = r.stop_x(0, 1);
        r.drive(sign - 45.0, 28.0, false);
        r.controls.blinker = Blinker::Right;
        r.drive(sign - 14.0, 28.0, true);
        r.open();
        r.wait(8.0);
        if waits {
            r.around.next_stop = Some(StopScene {
                bus_ahead: false,
                ..scene
            });
        }
        r.close();
        if again {
            r.drive(sign - 0.9, 10.0, true);
            r.open();
            r.wait(8.0);
            r.around.next_stop = Some(StopScene {
                stop: 1,
                ..StopScene::default()
            });
            r.close();
        }
        r.pull_away();
        let praise = r.ops.ledger.commendations.iter();
        let praised = praise
            .filter(|c| c.title == "Stopped a second time")
            .count();
        let broken: Vec<_> = r.broken().into_iter().map(String::from).collect();
        (broken, praised)
    };
    assert_eq!(serve(true, true), (vec![], 1));
    assert_eq!(serve(true, false), (vec!["second-stop".into()], 0));
    let (broken, _) = serve(false, false);
    assert_eq!(broken, ["shared-stop", "second-stop"]);
}

fn ramp_boarding(r: &mut Rig, by_the_book: bool) {
    r.begin(0);
    r.around.next_stop = Some(StopScene {
        stop: 1,
        waiting: 2,
        mobility_aid_waiting: true,
        ..StopScene::default()
    });
    r.pull_up(0, 1);
    r.open();
    if !by_the_book {
        r.rider(5, RiderEventKind::Boarded);
    }
    r.controls.parking_brake = by_the_book;
    r.controls.kneel = true;
    r.controls.blinker = Blinker::Hazard;
    r.controls.ramp = true;
    r.wait(20.0);
    r.rider(4, RiderEventKind::MobilityAidBoarded);
    r.tick();
    if by_the_book {
        r.act(Action::OfferSecurement(4));
        r.rider(5, RiderEventKind::Boarded);
    }
    r.controls.ramp = false;
    r.controls.kneel = false;
    r.wait(10.0);
    r.controls.parking_brake = false;
    r.close();
    r.pull_away();
}

#[test]
fn ramp_boarding_by_the_book_earns_a_commendation() {
    let mut r = one_trip();
    ramp_boarding(&mut r, true);
    assert_eq!(r.broken(), [""; 0]);
    assert_eq!(
        r.ops.ledger.commendations[0].title,
        "Ramp boarding by the book"
    );
}

#[test]
fn ramp_boarding_checks_order_brake_and_securement() {
    let mut r = one_trip();
    ramp_boarding(&mut r, false);
    assert_eq!(
        r.broken(),
        ["ramp-kneel", "mobility-aid-first", "securement-offered"]
    );
}

#[test]
fn a_mobility_aid_left_behind_needs_dispatch() {
    for by_the_book in [true, false] {
        let mut r = one_trip();
        r.begin(0);
        r.pull_up(0, 1);
        r.open();
        r.rider(4, RiderEventKind::MobilityAidNotBoarded);
        r.tick();
        if by_the_book {
            r.act(Action::Send(Message::Canned(Canned::AdaPassUp)));
            r.act(Action::GivePassUpForm(4));
            let before = r.received();
            while r.received() == before {
                r.tick();
            }
        }
        r.close();
        r.pull_away();
        assert_eq!(r.broken().contains(&"mobility-aid-pass-up"), !by_the_book);
    }
}

#[test]
fn an_aggressive_animal_needs_a_stop_and_dispatch() {
    for by_the_book in [true, false] {
        let mut r = one_trip();
        r.begin(0);
        r.pull_up(0, 1);
        r.open();
        r.rider(4, RiderEventKind::AnimalUnruly);
        r.tick();
        r.act(Action::ControlAnimal);
        r.act(Action::Send(Message::Canned(Canned::AggressivePet)));
        if by_the_book {
            r.wait(700.0);
        }
        r.close();
        r.pull_away();
        assert_eq!(r.broken().contains(&"aggressive-animal"), !by_the_book);
        if by_the_book {
            // The wait for the police excuses the late departure.
            r.serve(0, 2);
            r.serve(0, 3);
            let d = r.ops.debrief(&Career::default());
            let t = &d.trips[0].tally;
            assert_eq!((t.late, t.late_with_cause), (1, 1));
        }
    }
}

fn cross(r: &mut Rig, stop_short: Option<f64>, active: bool) {
    r.begin(0);
    r.around.crossing = Some(Crossing {
        id: 1,
        distance: 120.0,
        warning_active: active,
        stop_exempt: false,
        gated: true,
        quiet_zone: false,
    });
    let rail = r.x + 120.0;
    r.drive(rail - 70.0, 20.0, false);
    r.controls.blinker = Blinker::Hazard;
    if let Some(d) = stop_short {
        r.drive(rail - d, 20.0, true);
        r.events
            .extend([Event::Glance(Glance::Left), Event::Glance(Glance::Right)]);
        r.wait(3.0);
    }
    r.drive(rail + 20.0, 20.0, false);
}

#[test]
fn railroad_crossings_need_a_stop_within_range() {
    for (stop, active, expected) in [
        (Some(8.0), false, &[][..]),
        (Some(30.0), false, &["railroad-stop"]),
        (None, false, &["railroad-stop"]),
        // Entering against the lights is the greater violation.
        (None, true, &["railroad-active"]),
    ] {
        let mut r = one_trip();
        cross(&mut r, stop, active);
        assert_eq!(r.broken(), expected, "{stop:?}, {active}");
    }
}

#[test]
fn an_exempt_crossing_needs_no_stop() {
    let mut r = one_trip();
    r.begin(0);
    r.around.crossing = Some(Crossing {
        id: 1,
        distance: 90.0,
        warning_active: false,
        stop_exempt: true,
        gated: true,
        quiet_zone: false,
    });
    r.drive(r.x + 120.0, 28.0, false);
    assert_eq!(r.broken(), [""; 0]);
}

#[test]
fn an_interline_changes_the_route_and_the_sign() {
    let first = trip("15", "Union Station", 0.0, noon(), &NAMES);
    let start = first.end() + 600;
    // The next trip starts 200 meters away.
    let mut second = trip("20", "Fitzsimons", 2240.0, start, &NAMES);
    second.stops[0].name = "Oneida & Colfax".into();
    let mut r = Rig::new(
        setup(assignment(vec![first, second])),
        StartAt::Trip { trip: 0, stop: 0 },
    );
    r.begin(0);
    for s in 1..4 {
        r.serve(0, s);
    }
    r.finish(0);
    assert_eq!(r.ops.phase(), Phase::Layover { trip: 1 });
    assert_eq!(r.ops.status().sign, Sign::Interline);
    r.controls.doors_open.fill(false);
    r.controls.parking_brake = false;
    r.vehicle.engine_rpm = 700.0;
    r.pull_up(1, 0);
    let s = r.ops.status();
    assert_eq!(
        s.sign,
        Sign::Trip {
            route: "20".into(),
            headsign: "Fitzsimons".into()
        }
    );
    assert_eq!(s.trip.unwrap().route, "20");
    r.vehicle.engine_rpm = 0.0;
    r.begin(1);
    assert_eq!(r.ops.phase(), Phase::InService { trip: 1 });
    assert_eq!(r.broken(), [""; 0]);
}

#[test]
fn a_hot_engine_cools_before_the_shutdown() {
    let layover = |temperature: f32, runs: f64| {
        let first = trip("15", "Union Station", 0.0, noon(), &NAMES);
        let second = trip("15", "Billings", 2000.0, first.end() + 600, &NAMES);
        let mut r = Rig::new(
            setup(assignment(vec![first, second])),
            StartAt::Trip { trip: 0, stop: 0 },
        );
        r.around.air_temperature = Some(temperature);
        r.begin(0);
        for s in 1..4 {
            r.serve(0, s);
        }
        r.pull_up(0, 4);
        r.open();
        r.controls.parking_brake = true;
        r.wait(runs);
        r.vehicle.engine_rpm = 0.0;
        r.wait(240.0);
        r.begin(1);
        r.pull_up(1, 1);
        r.broken().contains(&"idle-shutdown")
    };
    let broken = [(20.0, 10.0), (20.0, 45.0), (32.0, 10.0), (32.0, 45.0)]
        .map(|(temperature, runs)| layover(temperature, runs));
    assert_eq!(broken, [false, true, true, false]);
}

fn relief_shift() -> Assignment {
    let t = trip("15", "Union Station", 0.0, noon(), &NAMES);
    let mut a = assignment(vec![t]);
    a.pieces[0].start = Start::Relief {
        place: "Colfax & Yosemite".into(),
        at: noon() + -300,
        stop: 0,
    };
    a.pieces[0].end = End::Relief {
        place: "Colfax & Quebec".into(),
        at: noon() + 3 * LEG,
        stop: 3,
    };
    a
}

fn take_over(r: &mut Rig) {
    r.time = f64::from(noon().0 - 400);
    r.x = r.stop_x(0, 0) - 0.9;
    r.tick();
    r.act(Action::SignIn);
    r.wait(60.0);
    r.act(Action::ChangeOperator);
    r.act(Action::WalkAround);
    r.act(Action::LogOn {
        employee: "21070".into(),
        block: "15 1".into(),
    });
    r.act(Action::ProgramFarebox);
}

#[test]
fn a_relief_takes_over_and_hands_over() {
    let mut r = Rig::new(setup(relief_shift()), StartAt::Report);
    assert_eq!(r.ops.phase(), Phase::TakeOver);
    take_over(&mut r);
    r.begin(0);
    assert_eq!(r.ops.phase(), Phase::InService { trip: 0 });
    r.serve(0, 1);
    r.serve(0, 2);
    r.pull_up(0, 3);
    r.open();
    assert_eq!(r.ops.phase(), Phase::HandOver);
    r.act(Action::BriefRelief);
    r.act(Action::ChangeOperator);
    assert_eq!(r.ops.phase(), Phase::Complete);
    assert_eq!(r.broken(), [""; 0]);
}

#[test]
fn a_missing_relief_means_message_22_and_three_minutes() {
    for wait in [185.0, 20.0] {
        let mut s = setup(relief_shift());
        s.rates.no_relief = 1.0;
        let mut r = Rig::new(s, StartAt::Report);
        take_over(&mut r);
        r.begin(0);
        r.serve(0, 1);
        r.serve(0, 2);
        r.pull_up(0, 3);
        r.open();
        r.act(Action::ChangeOperator);
        assert_eq!(r.ops.phase(), Phase::HandOver, "nobody is there");
        r.wait_until(f64::from(noon().0 + 3 * LEG));
        r.act(Action::Send(Message::Canned(Canned::NoRelief)));
        r.wait(wait);
        r.close();
        r.pull_away();
        assert_eq!(r.ops.phase(), Phase::InService { trip: 0 });
        assert_eq!(r.broken().contains(&"no-relief-operator"), wait < 180.0);
        // The relief meets the bus at the end of the line.
        r.finish(0);
        assert_eq!(r.ops.phase(), Phase::HandOver);
        r.act(Action::ChangeOperator);
        assert_eq!(r.ops.phase(), Phase::Complete);
    }
}

#[test]
fn brief_speeding_is_ignored_and_long_speeding_counts_once() {
    let mut r = one_trip();
    r.begin(0);
    r.around.speed_limit = Some(11.0);
    r.drive(r.x + 150.0, 24.0, false);
    r.around.speed_limit = Some(9.0);
    r.wait(2.0);
    r.around.speed_limit = Some(11.0);
    r.wait(10.0);
    assert_eq!(r.broken(), [""; 0]);
    r.around.speed_limit = Some(8.0);
    r.wait(6.0);
    // A dip below the limit does not start a second violation.
    r.around.speed_limit = Some(11.0);
    r.wait(2.0);
    r.around.speed_limit = Some(8.0);
    r.wait(6.0);
    r.around.speed_limit = Some(11.0);
    r.wait(10.0);
    assert_eq!(r.broken(), ["speed-limit"]);
    let f = &r.ops.ledger.findings[0];
    assert!(f.severity_stated && f.end - f.start > 10.0 && !f.evidence.is_empty());
}

#[test]
fn a_collision_absorbs_its_cause() {
    let mut r = one_trip();
    r.begin(0);
    r.events.push(Event::SignalEntered {
        aspect: Aspect::Red,
        could_stop: true,
    });
    r.tick();
    r.events.push(Event::Collision(Collision {
        with: Struck::Person,
        impact_speed: 5.0,
        preventable: true,
        injury: true,
        what: "someone".into(),
    }));
    r.tick();
    assert_eq!(r.broken(), ["preventable-collision"]);
    r.speed = 0.0;
    r.controls.parking_brake = true;
    r.act(Action::Send(Message::Canned(Canned::AccidentInjury)));
    r.tick();
    r.act(Action::HandOutWitnessCards);
    r.wait(2400.0);
    r.act(Action::FileAccidentReport);
    r.ops.close();
    assert_eq!(r.broken(), ["preventable-collision"]);
    let d = r.ops.debrief(&Career::default());
    assert_eq!(d.record.charges[0].severity, Severity::ClassA);
    assert_eq!(d.points, 8);
}

#[test]
fn low_air_needs_a_stop_and_a_call_when_the_leak_persists() {
    for (fills, calls) in [(true, false), (false, true), (false, false)] {
        let mut r = one_trip();
        r.begin(0);
        r.ops
            .plan_incident(r.time, Kind::Breakdown(Trouble::LowAir));
        r.vehicle.air_pressure = [55.0; 2];
        r.wait(2.0);
        assert_eq!(r.ops.status().trouble, Some(Trouble::LowAir));
        r.speed = 0.0;
        r.controls.parking_brake = true;
        r.controls.gear = Gear::Neutral;
        r.controls.blinker = Blinker::Hazard;
        r.wait(60.0);
        if fills {
            r.vehicle.air_pressure = [110.0; 2];
            r.wait(1.0);
            assert_eq!(r.ops.status().trouble, None);
        }
        if calls {
            r.act(Action::Send(Message::Canned(
                Canned::MechanicalOutOfService,
            )));
            r.act(Action::SetReflectors(true));
            r.wait(2400.0);
            assert_eq!(r.ops.status().trouble, None);
        }
        r.controls.parking_brake = false;
        r.controls.gear = Gear::Drive;
        r.controls.blinker = Blinker::Off;
        r.speed = 5.0;
        r.wait(10.0);
        let broken = r.broken().contains(&"disabled-bus");
        assert_eq!(broken, !fills && !calls);
    }
}

#[test]
fn a_soiled_seat_brings_a_trade_bus_to_the_terminal() {
    for roped in [true, false] {
        let first = trip("15", "Union Station", 0.0, noon(), &NAMES);
        let second = trip("15", "Tower", 2000.0, first.end() + 600, &NAMES);
        let mut r = Rig::new(
            setup(assignment(vec![first, second])),
            StartAt::Trip { trip: 0, stop: 0 },
        );
        r.begin(0);
        r.ops.plan_incident(r.time, Kind::Spill { blood: false });
        r.pull_up(0, 1);
        r.open();
        assert!(r.ops.status().spill);
        if roped {
            r.act(Action::RopeOff);
        }
        r.act(Action::Send(Message::RequestToTalk(None)));
        r.close();
        r.pull_away();
        r.serve(0, 2);
        r.act(Action::TradeBus("9999".into()));
        assert_ne!(r.ops.status().vehicle, "9999");
        r.serve(0, 3);
        r.finish(0);
        r.wait(120.0);
        r.act(Action::SweepInterior);
        r.act(Action::TradeBus("9999".into()));
        let s = r.ops.status();
        assert_eq!((s.vehicle.as_str(), s.spill), ("9999", false));
        assert!(s.operator.is_none() && !s.farebox_on);
        let broken = r.broken();
        assert!(!broken.contains(&"bus-trade"));
        assert_eq!(broken.contains(&"spill-aboard"), !roped);
    }
}

#[test]
fn hard_braking_for_a_hazard_is_excused() {
    for hazard in [true, false] {
        let mut r = one_trip();
        r.cabin.aboard = 10;
        r.begin(0);
        r.around.hazard = hazard;
        r.tick();
        r.around.hazard = false;
        // `drive` smooths braking, so supply the reading directly.
        r.hard_brake(3.0);
        r.wait(5.0);
        assert_eq!(r.broken().contains(&"smooth-braking"), !hazard);
    }
}

#[test]
fn late_running_needs_message_18() {
    for sends in [true, false] {
        let first = trip("15", "Union Station", 0.0, noon(), &NAMES);
        let second = trip("15", "Aurora Metro", 2020.0, first.end() + 300, &NAMES);
        let mut r = Rig::new(
            setup(assignment(vec![first, second])),
            StartAt::Trip { trip: 0, stop: 0 },
        );
        r.begin(0);
        r.pull_up(0, 1);
        r.open();
        r.wait(650.0);
        if sends {
            r.act(Action::Send(Message::RequestToTalk(Some(
                Topic::LateDeparture,
            ))));
        }
        r.wait(350.0);
        if sends {
            r.act(Action::Send(Message::Canned(Canned::LateOver15)));
        }
        r.wait(300.0);
        let late = r
            .broken()
            .iter()
            .filter(|b| b.starts_with("report-late"))
            .count();
        assert_eq!(late == 0, sends);
        assert_eq!(r.received() > 0, sends);
    }
}

#[test]
fn an_unpaid_fare_is_stated_once_and_recorded() {
    let mut r = one_trip();
    r.begin(0);
    r.rider(9, RiderEventKind::Fare(FareEvent::Unpaid));
    r.tick();
    let script = r.ops.status().fares[0].script.clone().unwrap();
    assert!(script.contains("$2.75"));
    r.act(Action::StateFare(9));
    r.act(Action::Send(Message::Canned(Canned::FareUnpaid)));
    r.pause(100.0);
    assert_eq!(r.broken(), [""; 0]);
    r.rider(10, RiderEventKind::Fare(FareEvent::Unpaid));
    r.tick();
    r.act(Action::DetainCustomer(10));
    r.pause(100.0);
    assert_eq!(r.broken(), ["fare-ask-once"]);
}

#[test]
fn a_shift_starts_with_an_inspection() {
    for thorough in [true, false] {
        let t = trip("15", "Union Station", 200.0, noon(), &NAMES);
        let mut r = Rig::new(setup(assignment(vec![t])), StartAt::Report);
        r.ops
            .inspection
            .add_defect("rear-lights", "The left brake light is out.");
        r.time = f64::from(noon().0 - 600 - 960);
        r.around.place.division = true;
        r.tick();
        r.act(Action::SignIn);
        if thorough {
            let ids: Vec<String> = r
                .ops
                .inspection
                .list
                .items()
                .map(|i| i.id.clone())
                .collect();
            for id in ids {
                r.act(Action::Inspect(id));
            }
            r.act(Action::ResolveDefect("rear-lights".into()));
        }
        r.act(Action::LogOn {
            employee: "21070".into(),
            block: "15 1".into(),
        });
        r.act(Action::ProgramFarebox);
        r.controls.parking_brake = true;
        r.wait_until(f64::from(noon().0 - 600));
        r.controls.parking_brake = false;
        // The way through a large garage does not make the pull-out late.
        r.drive(100.0, 2.0, false);
        r.around.place.division = false;
        r.drive(150.0, 20.0, false);
        r.pull_up(0, 0);
        assert_eq!(r.ops.phase(), Phase::Layover { trip: 0 });
        // Skipping the inspection covers skipping the ramp.
        let expected: &[&str] = if thorough { &[] } else { &["pretrip-complete"] };
        assert_eq!(r.broken(), expected);
        let d = r.ops.debrief(&Career::default());
        assert_eq!(d.defects_caught.len(), usize::from(thorough));
        assert_eq!(d.defects_missed.len(), usize::from(!thorough));
    }
}

#[test]
fn a_detour_excuses_closed_stops() {
    let mut s = setup(assignment(vec![{
        let names: Vec<String> = (0..12).map(|i| format!("Stop {i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut t = trip("15", "Union Station", 0.0, noon(), &names);
        for s in &mut t.stops[1..11] {
            s.timepoint = false;
        }
        t
    }]));
    // Certain to happen soon after the start.
    s.rates.detour = 1000.0;
    let mut r = Rig::new(s, StartAt::Trip { trip: 0, stop: 0 });
    r.begin(0);
    r.wait(60.0);
    let closed: Vec<usize> = r
        .notices
        .iter()
        .find_map(|n| match &n.kind {
            NoticeKind::Incident(rtd_ops::incidents::Incident::Detour { stops }) => {
                Some(stops.clone())
            }
            _ => None,
        })
        .unwrap();
    for i in 1..11 {
        r.around.next_stop = Some(StopScene {
            stop: i,
            waiting: 1,
            ..StopScene::default()
        });
        if closed.contains(&i) {
            r.drive(r.stop_x(0, i) + 60.0, 28.0, false);
        } else {
            r.serve(0, i);
        }
    }
    assert!(!r.broken().contains(&"pass-up"));
}

fn airport_trip() -> Rig {
    let mut t = trip("AB1", "Denver Airport", 0.0, noon(), &NAMES);
    t.class = ServiceClass::Airport;
    Rig::new(
        setup(assignment(vec![t])),
        StartAt::Trip { trip: 0, stop: 0 },
    )
}

fn load_bags(r: &mut Rig, seconds: f64) {
    r.controls.parking_brake = true;
    r.controls.doors_open.fill(false);
    r.rider(1, RiderEventKind::BagStowRequested { bags: 2 });
    r.wait(2.0);
    r.cabin.in_seat = false;
    r.controls.luggage_doors_open[0] = true;
    r.wait(seconds / 2.0);
    r.rider(1, RiderEventKind::BagStowed { seat: true });
    r.wait(seconds / 2.0);
    r.rider(1, RiderEventKind::BagStowed { seat: true });
    r.wait(2.0);
}

fn shut_bays(r: &mut Rig) {
    r.controls.luggage_doors_open.fill(false);
    r.tick();
    r.act(Action::CheckBays);
    r.cabin.in_seat = true;
    r.controls.parking_brake = false;
    r.tick();
}

#[test]
fn bags_excuse_the_delay_they_cause() {
    let mut r = airport_trip();
    r.begin(0);
    r.pull_up(0, 1);
    r.open();
    load_bags(&mut r, 400.0);
    shut_bays(&mut r);
    r.close();
    r.pull_away();
    r.serve(0, 2);
    r.serve(0, 3);
    assert_eq!(r.broken(), [""; 0]);
    let d = r.ops.debrief(&Career::default());
    let t = &d.trips[0].tally;
    assert_eq!((t.late, t.late_with_cause, t.bags_loaded), (1, 1, 2));
    assert!((400.0..420.0).contains(&t.baggage_time));
}

#[test]
fn the_bays_are_checked_before_leaving() {
    // Bay left open, customer left waiting, latches unchecked, a customer
    // served out of turn, a bag moved aside, a bag taken without a seat, and
    // boarding before the bays close.
    for (case, expected) in [
        ("turn", "bay-turn"),
        ("order", "bay-order"),
        ("seat", "bay-seats"),
        ("boarding", "bay-boarding"),
        ("entrance", "bay-entrance"),
        ("open", "bay-closed"),
        ("waiting", "bay-customer"),
        ("unchecked", "bay-check"),
    ] {
        let mut r = airport_trip();
        r.begin(0);
        r.pull_up(0, 1);
        r.open();
        load_bags(&mut r, 20.0);
        use RiderEventKind as K;
        let stowed = K::BagStowed {
            seat: case != "seat",
        };
        let deeds = match case {
            "turn" => vec![
                (2, K::BagStowRequested { bags: 1 }),
                (3, K::BagStowRequested { bags: 1 }),
                (2, K::BagSetDown),
                (3, stowed.clone()),
                (2, stowed),
            ],
            "order" => vec![(1, K::BagSetOut { claimed: false }), (1, stowed)],
            "seat" => vec![(2, K::BagStowRequested { bags: 1 }), (2, stowed)],
            "boarding" => vec![(1, K::Boarded)],
            "entrance" => {
                r.open();
                r.wait(2.0);
                vec![(2, K::BagStowRequested { bags: 1 }), (2, stowed)]
            }
            _ => Vec::new(),
        };
        let checked = !deeds.is_empty();
        for (rider, deed) in deeds {
            r.rider(rider, deed);
            r.tick();
        }
        if checked {
            shut_bays(&mut r);
        }
        match case {
            _ if checked => {}
            "open" => {
                r.cabin.in_seat = true;
                r.controls.parking_brake = false;
            }
            "waiting" => {
                r.rider(2, RiderEventKind::BagRetrievalRequested { bags: 1 });
                r.wait(1.0);
                shut_bays(&mut r);
            }
            _ => {
                r.controls.luggage_doors_open.fill(false);
                r.cabin.in_seat = true;
                r.controls.parking_brake = false;
            }
        }
        r.controls.doors_open.fill(false);
        r.controls.blinker = Blinker::Left;
        r.pull_away();
        r.controls.luggage_doors_open.fill(false);
        r.pause(20.0);
        let mut broken = r.broken();
        // The script skips the mirrors, which would count as a look.
        broken.retain(|b| *b != "departure-checks");
        assert_eq!(broken, [expected], "{case}");
    }
}

#[test]
fn tips_are_tallied_without_changing_the_score() {
    let mut r = airport_trip();
    r.begin(0);
    r.pull_up(0, 1);
    r.open();
    for (rider, extra_effort, accepted, advice) in [
        (5, true, true, 0),
        (6, false, false, 0),
        (7, false, true, 1),
    ] {
        r.rider(
            rider,
            RiderEventKind::TipOffered {
                cents: 300,
                extra_effort,
            },
        );
        r.tick();
        r.act(Action::ReplyToTip { rider, accepted });
        let d = r.ops.debrief(&Career::default());
        let given = d.advice.iter().filter(|c| c.rule == "tip-ordinary");
        assert_eq!(given.count(), advice);
    }
    let d = r.ops.debrief(&Career::default());
    assert_eq!(d.trips[0].tally.tips, [300, 300]);
    assert_eq!(d.points, 0);
}

/// Drives a snowy canyon between the second and fourth stops at a share of
/// the limit.
fn canyon(share: f64, chains: bool, rates: Rates) -> Rig {
    let mut t = trip("NB", "Nederland", 0.0, noon(), &NAMES);
    // A longer canyon, on a dry-road schedule.
    for (i, s) in t.stops.iter_mut().enumerate().skip(2) {
        s.dist += 2500.0 * (i.min(3) - 1) as f64;
        s.arrival = s.arrival + 180 * (i.min(3) - 1) as i32;
        s.departure = s.arrival;
    }
    let length = t.stops[4].dist + 20.0;
    t.path[1][0] = length as f32;
    t.path_dist[1] = length as f32;
    t.mountain = Some(MountainRoad {
        name: "Boulder Canyon".into(),
        from: 1,
        to: 3,
    });
    let mut s = setup(assignment(vec![t]));
    s.storm = Some(Storm { severity: 1.0 });
    s.rates = rates;
    let mut r = Rig::new(s, StartAt::Trip { trip: 0, stop: 0 });
    r.begin(0);
    r.pull_up(0, 1);
    r.open();
    if chains {
        r.around.traction = Traction::Chains;
    }
    r.wait(10.0);
    r.close();
    r.pull_away();
    r.around.surface = RoadSurface::PackedSnow;
    r.around.chain_law = true;
    let mph = 35.0 * share;
    r.drive(r.stop_x(0, 3) - 60.0, mph, false);
    r.pull_up_at(0, 3, mph);
    r.open();
    r.wait(10.0);
    r.close();
    r.drive(r.x + 40.0, mph, false);
    r
}

#[test]
fn a_careful_late_trip_in_snow_beats_a_fast_one() {
    let careful = canyon(0.45, true, Rates::NONE);
    let fast = canyon(0.95, false, Rates::NONE);
    assert_eq!(careful.broken(), [""; 0]);
    assert!(
        careful
            .ops
            .ledger
            .commendations
            .iter()
            .any(|c| c.title == "Careful in the snow")
    );
    let career = Career::default();
    let (careful, mut fast) = (careful.ops.debrief(&career), fast);
    fast.ops.close();
    let broken = fast.broken().join(" ");
    let fast = fast.ops.debrief(&career);
    assert_eq!(careful.trips[0].tally.late_with_cause, 1);
    assert_eq!(careful.points, 0);
    assert!(fast.points >= 6, "{broken}");
    assert!(broken.contains("speed-mountain-snow") && broken.contains("chain-law"));
}

#[test]
fn a_closed_canyon_ends_the_trip_early() {
    for enters in [false, true] {
        let mut rates = Rates::NONE;
        rates.road_closure = 1.0;
        let mut t = trip("NB", "Nederland", 0.0, noon(), &NAMES);
        t.mountain = Some(MountainRoad {
            name: "Boulder Canyon".into(),
            from: 2,
            to: 4,
        });
        let mut s = setup(assignment(vec![t]));
        s.storm = Some(Storm { severity: 1.0 });
        s.rates = rates;
        let mut r = Rig::new(s, StartAt::Trip { trip: 0, stop: 0 });
        r.begin(0);
        r.pull_up(0, 1);
        r.open();
        r.wait(80.0);
        r.close();
        r.pull_away();
        r.pull_up(0, 2);
        r.open();
        if enters {
            r.close();
            r.drive(r.x + 200.0, 15.0, false);
            assert_eq!(r.broken(), ["road-closed"]);
        } else {
            r.act(Action::TurnShort);
            assert_eq!(r.broken(), [""; 0]);
            assert_eq!(r.ops.phase(), Phase::PullIn);
        }
    }
}

#[test]
fn only_airport_rides_cost_the_airport_fare() {
    for (kind, fare) in [
        (RiderEventKind::Fare(FareEvent::Unpaid), "$2.75"),
        (RiderEventKind::AirportFare(FareEvent::Unpaid), "$10"),
    ] {
        let mut r = airport_trip();
        r.begin(0);
        r.rider(3, kind);
        r.tick();
        let script = r.ops.status().fares[0].script.clone().unwrap();
        assert!(script.contains(fare), "{script}");
    }
}

#[test]
fn the_way_to_the_first_stop_can_use_the_route() {
    let t = trip("15", "Union Station", 200.0, noon(), &NAMES);
    let mut r = Rig::new(setup(assignment(vec![t])), StartAt::Report);
    r.time = f64::from(noon().0 - 600 - 960);
    r.around.place.division = true;
    r.tick();
    r.act(Action::SignIn);
    r.act(Action::LogOn {
        employee: "21070".into(),
        block: "15 1".into(),
    });
    r.act(Action::ProgramFarebox);
    r.wait_until(f64::from(noon().0 - 600));
    r.around.place.division = false;
    r.around.to_first_stop = Some(900.0);
    r.drive(r.stop_x(0, 0) + 250.0, 28.0, false);
    assert_eq!(r.ops.phase(), Phase::PullOut);
    // Around the block, and back.
    r.x = r.stop_x(0, 0) - 120.0;
    r.around.to_first_stop = Some(4.0);
    r.pull_up(0, 0);
    assert_eq!(r.ops.phase(), Phase::Layover { trip: 0 });
}

#[test]
fn leaving_customers_at_a_stop_depends_on_the_room() {
    let leave = |room: Room| {
        let mut r = one_trip();
        r.begin(0);
        r.serve(0, 1);
        r.rider(0, RiderEventKind::LeftAtStop { customers: 2, room });
        r.pause(200.0);
        r.broken().into_iter().map(String::from).collect::<Vec<_>>()
    };
    assert_eq!(leave(Room::Full), ["pass-up-full-report"]);
    assert_eq!(leave(Room::BehindStandees), ["pass-up"]);
    assert_eq!(leave(Room::Free), ["pass-up"]);
}

#[test]
fn dispatch_clears_the_scene_after_the_patient_leaves() {
    let mut r = one_trip();
    r.begin(0);
    r.pull_up(0, 1);
    r.open();
    r.rider(4, RiderEventKind::MedicalEmergency);
    r.tick();
    r.act(Action::Send(Message::PriorityRequest(Topic::Medical)));
    let cleared = |r: &Rig| {
        let inbox = r.ops.status().radio.inbox;
        inbox
            .iter()
            .any(|m| m.instruction == Some(Instruction::ClearToDepart))
    };
    r.wait(1200.0);
    assert!(!cleared(&r));
    r.rider(4, RiderEventKind::LeftForCare);
    r.wait(60.0);
    assert!(cleared(&r));
    r.close();
    r.pull_away();
    r.serve(0, 2);
    r.serve(0, 3);
    let d = r.ops.debrief(&Career::default());
    let t = &d.trips[0].tally;
    assert_eq!((t.late, t.late_with_cause), (1, 1));
}

#[test]
fn tickets_go_to_those_who_paid_and_asked() {
    use TicketEvent::*;
    let taken = |right, paid| Taken {
        count: 1,
        right,
        paid,
    };
    let cases: [(&[TicketEvent], &[&str]); 6] = [
        (&[Requested, taken(true, true)], &[]),
        (&[Requested, Forgotten], &["ticket-on-request"]),
        (&[Requested, Excused, Forgotten], &[]),
        // Whoever kept quiet leaves no trace but the tally.
        (&[Forgotten], &[]),
        (&[taken(true, false)], &["ticket-for-fare"]),
        (&[taken(false, true)], &["ticket-kind"]),
    ];
    for (events, broken) in cases {
        let mut r = one_trip();
        r.begin(0);
        r.pull_up(0, 1);
        r.open();
        for &e in events {
            r.rider(5, RiderEventKind::Ticket(e));
        }
        r.tick();
        r.close();
        r.pull_away();
        assert_eq!(r.broken(), broken, "{events:?}");
    }
}
