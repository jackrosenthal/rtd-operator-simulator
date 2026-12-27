//! Operator flows, through keys, touches, and events.

use rtd_cabui::light_rail::{AnnouncementPanel, ConsoleButton, ConsoleButtons, TrainCodePanel};
use rtd_cabui::rail::{ControlDisplay, RailInput};
use rtd_cabui::signs::{Odk, Sign, SignKind, SoftKey};
use rtd_cabui::{
    Block, Device, DeviceInput, Event, FareClass, FareResult, Farebox, FareboxKey, Key, Occurrence,
    Operator, PrinterState, Progress, Sound, StopPlan, Terminal, TripPlan, Validator,
};
use rtd_core::time::ServiceTime;

const LEFT_BUTTON: (f32, f32) = (135.0, 445.0);
const MIDDLE_BUTTON: (f32, f32) = (260.0, 445.0);
const HOME_TAB: (f32, f32) = (580.0, 150.0);
const PRIORITY_TAB: (f32, f32) = (580.0, 430.0);

fn scenario() -> DeviceInput {
    let trip = |hour: i32| TripPlan {
        route: "1".to_owned(),
        headsign: "Lakewood Commons".to_owned(),
        stops: ["First", "Second", "Third"]
            .iter()
            .zip([0, 20, 50])
            .map(|(name, minute)| StopPlan {
                name: (*name).to_owned(),
                arrival: ServiceTime::hms(hour, minute, 0),
                departure: ServiceTime::hms(hour, minute, 0),
                timepoint: true,
                transfers: Vec::new(),
            })
            .collect(),
    };
    DeviceInput {
        time: 9.0 * 3600.0,
        vehicle: "6671".to_owned(),
        operators: vec![Operator {
            employee: "13186".to_owned(),
            name: "R. Alvarez".to_owned(),
        }],
        blocks: vec![Block {
            route: "1".to_owned(),
            radio_route: 1,
            number: 1,
            trips: vec![trip(9), trip(10)],
        }],
        ..DeviceInput::default()
    }
}

/// Runs for a time, and takes the events which are not sounds.
fn run(device: &mut impl Device, input: &DeviceInput, seconds: f32) -> Vec<Event> {
    for _ in 0..(seconds / 0.05).ceil() as usize {
        device.update(input, 0.05);
    }
    let mut events = device.events();
    events.retain(|e| !matches!(e, Event::Sound(_)));
    events
}

fn tap(device: &mut impl Device, input: &DeviceInput, (x, y): (f32, f32)) -> Vec<Event> {
    let mut events = run(device, input, 0.2);
    device.touch(x, y);
    device.release();
    events.extend(run(device, input, 0.3));
    events
}

fn enter(t: &mut Terminal, input: &DeviceInput, digits: &[u8]) -> Vec<Event> {
    for &d in digits {
        t.key(Key::Digit(d));
    }
    t.key(Key::Enter);
    run(t, input, 0.3)
}

/// Signs the operator on, up to the block screen.
fn sign_on(input: &DeviceInput) -> Terminal {
    let mut t = Terminal::booted();
    run(&mut t, input, 0.1);
    assert_eq!(enter(&mut t, input, &[1, 3, 1, 8, 6]), []);
    assert_eq!(
        tap(&mut t, input, LEFT_BUTTON),
        [Event::OperatorLoggedOn {
            employee: "13186".to_owned()
        }],
    );
    tap(&mut t, input, MIDDLE_BUTTON);
    t
}

#[test]
fn an_unknown_operator_stays_logged_off() {
    let input = scenario();
    let mut t = Terminal::booted();
    run(&mut t, &input, 0.1);
    assert_eq!(enter(&mut t, &input, &[9, 9, 9]), []);
    assert_eq!(tap(&mut t, &input, LEFT_BUTTON), []);
}

#[test]
fn a_block_needs_the_right_numbers() {
    let input = scenario();
    let mut t = sign_on(&input);
    run(&mut t, &input, 5.0);
    enter(&mut t, &input, &[1]);
    assert_eq!(enter(&mut t, &input, &[7]), []);
    assert_eq!(tap(&mut t, &input, LEFT_BUTTON), []);

    run(&mut t, &input, 5.0);
    enter(&mut t, &input, &[1]);
    enter(&mut t, &input, &[1]);
    let mut events = tap(&mut t, &input, LEFT_BUTTON);
    events.extend(tap(&mut t, &input, LEFT_BUTTON));
    assert_eq!(events, [Event::BlockLoggedOn { block: 0, trip: 0 }]);
}

#[test]
fn dispatch_assigns_a_block() {
    let input = DeviceInput {
        assigned_block: Some(0),
        ..scenario()
    };
    let mut t = sign_on(&input);
    let mut events = run(&mut t, &input, 5.0);
    events.extend(tap(&mut t, &input, LEFT_BUTTON));
    events.extend(tap(&mut t, &input, LEFT_BUTTON));
    assert_eq!(events, [Event::BlockLoggedOn { block: 0, trip: 0 }]);
}

fn progress(trip: usize) -> Progress {
    Progress {
        block: 0,
        trip,
        next_stop: Some(1),
        distance: 100.0,
        deviation: Some(0.0),
        off_route: false,
        maneuver: None,
    }
}

fn redraws(device: &mut impl Device) -> bool {
    let mut image = device.image();
    device.draw(&mut image)
}

#[test]
fn the_next_trip_replaces_the_header() {
    let mut input = scenario();
    input.assigned_block = Some(0);
    input.blocks[0].trips[1].headsign = "Civic Center Stn".to_owned();
    let mut t = sign_on(&input);
    run(&mut t, &input, 5.0);
    tap(&mut t, &input, LEFT_BUTTON);
    tap(&mut t, &input, LEFT_BUTTON);
    input.progress = Some(progress(0));
    run(&mut t, &input, 0.3);
    redraws(&mut t);
    assert!(!redraws(&mut t));
    input.progress = Some(progress(1));
    run(&mut t, &input, 0.3);
    assert!(redraws(&mut t));
}

#[test]
fn a_priority_message_blocks_other_pages_until_acknowledged() {
    let mut input = scenario();
    let mut t = sign_on(&input);
    input.events = vec![Occurrence::Message {
        text: "Hold at next zone".to_owned(),
        priority: true,
    }];
    t.update(&input, 0.05);
    input.events.clear();
    run(&mut t, &input, 0.3);
    redraws(&mut t);
    assert_eq!(tap(&mut t, &input, HOME_TAB), []);
    assert_eq!(tap(&mut t, &input, PRIORITY_TAB), []);
    assert!(!redraws(&mut t));
    let events = tap(&mut t, &input, MIDDLE_BUTTON);
    assert_eq!(events, [Event::MessageAcknowledged]);
}

fn tapped(message: &str) -> Occurrence {
    Occurrence::Tapped(FareResult {
        message: message.to_owned(),
        media: "MYRIDE".to_owned(),
        cents: 0,
        expires: None,
    })
}

#[test]
fn the_validator_answers_by_ribbon() {
    for (message, sound) in [
        ("fare", Sound::ValidatorValid),
        ("show-id", Sound::ValidatorAttention),
        ("expired", Sound::ValidatorInvalid),
        ("no-such-message", Sound::ValidatorInvalid),
    ] {
        let mut input = scenario();
        let mut v = Validator::booted();
        v.update(&input, 0.05);
        input.events = vec![tapped(message)];
        v.update(&input, 0.05);
        input.events.clear();
        for _ in 0..20 {
            v.update(&input, 0.05);
        }
        assert_eq!(v.events(), [Event::Sound(sound)], "{message}");
    }
}

#[test]
fn a_booting_validator_ignores_taps() {
    let mut input = scenario();
    let mut v = Validator::default();
    input.events = vec![tapped("fare")];
    for _ in 0..40 {
        v.update(&input, 0.05);
    }
    assert_eq!(v.events(), []);
}

#[test]
fn the_farebox_takes_the_sign_on_steps() {
    let input = scenario();
    let mut f = Farebox::default();
    run(&mut f, &input, 0.1);
    f.press(FareboxKey::Hash);
    // The display still flashes, so the first key has no effect.
    f.press(FareboxKey::Digit(3));
    run(&mut f, &input, 1.2);
    f.press(FareboxKey::Digit(1));
    f.press(FareboxKey::Hash);
    for (entry, end) in [
        (&[1u8, 3, 1, 8, 6][..], FareboxKey::Hash),
        (&[1], FareboxKey::Hash),
        (&[1, 7], FareboxKey::Hash),
        (&[9, 2, 5], FareboxKey::Dump),
    ] {
        for &d in entry {
            f.press(FareboxKey::Digit(d));
        }
        f.press(end);
    }
    assert_eq!(
        run(&mut f, &input, 0.1),
        [Event::FareboxProgrammed {
            cents: 275,
            employee: "13186".to_owned(),
            route: "1".to_owned(),
            run: "17".to_owned(),
            trip: "925".to_owned(),
        }],
    );
}

#[test]
fn a_partial_fare_waits_for_the_operator() {
    let mut input = scenario();
    let mut f = Farebox::default();
    f.update(&input, 0.05);
    input.events = vec![Occurrence::CashInserted { cents: 100 }];
    f.update(&input, 0.05);
    input.events.clear();
    assert_eq!(run(&mut f, &input, 1.0), []);
    f.press(FareboxKey::Digit(6));
    assert_eq!(
        run(&mut f, &input, 0.1),
        [Event::FareRecorded {
            class: FareClass::Partial,
            cents: 100
        }],
    );
}

#[test]
fn the_sign_controller_checks_codes() {
    let input = scenario();
    let mut o = Odk::default();
    run(&mut o, &input, 0.1);
    let mut events = Vec::new();
    for code in [[9, 9, 9, 9], [0, 7, 2, 8]] {
        o.press(SoftKey::DestA);
        for d in code {
            o.key(Key::Digit(d));
        }
        o.key(Key::Enter);
        events.extend(run(&mut o, &input, 8.0));
    }
    assert_eq!(
        events,
        [Event::SignOverride {
            second: false,
            code: Some("0728".to_owned()),
        }],
    );
}

#[test]
fn a_typed_code_replaces_the_trip_on_the_signs() {
    let mut input = scenario();
    input.sign.trip = Some(("1".to_owned(), "Lakewood Commons".to_owned()));
    let mut rear = Sign::new(SignKind::Rear);
    rear.update(&input, 0.1);
    assert!(rear.dots().lit.contains(&true));
    input.sign.codes[0] = Some("0728".to_owned());
    rear.update(&input, 0.1);
    assert!(!rear.dots().lit.contains(&true));
}

#[test]
fn train_control_takes_an_acknowledgment_only_after_a_warning() {
    let mut input = scenario();
    input.rail = Some(RailInput::default());
    let mut c = ControlDisplay::default();
    run(&mut c, &input, 0.1);
    c.key(Key::Enter);
    assert_eq!(run(&mut c, &input, 0.1), []);
    input.rail.as_mut().expect("a train").warning = Some(8.0);
    run(&mut c, &input, 0.1);
    c.key(Key::Enter);
    assert_eq!(run(&mut c, &input, 0.1), [Event::TrainControlAcknowledged]);
}

#[test]
fn a_manual_announcement_returns_to_the_next_stop() {
    let mut input = scenario();
    input.rail = Some(RailInput::default());
    input.progress = Some(progress(0));
    let mut p = AnnouncementPanel::default();
    run(&mut p, &input, 0.1);
    // The trip ends one stop later.
    for _ in 0..3 {
        p.key(Key::Digit(2));
        run(&mut p, &input, 0.1);
    }
    p.key(Key::Digit(3));
    assert_eq!(run(&mut p, &input, 0.1), [Event::StationAnnounced(2)]);
    input.progress.as_mut().expect("a trip").next_stop = Some(0);
    run(&mut p, &input, 0.1);
    p.key(Key::Digit(3));
    assert_eq!(run(&mut p, &input, 0.1), [Event::StationAnnounced(0)]);
}

#[test]
fn thumbwheels_wrap_and_keys_send_both_numbers() {
    let input = scenario();
    let mut p = TrainCodePanel::new(79, 20);
    // Up from 9, and down from 0.
    p.touch(89.0, 95.0);
    p.touch(157.0, 165.0);
    assert_eq!((p.route(), p.train()), (70, 29));
    p.touch(230.0, 120.0);
    assert!(matches!(
        run(&mut p, &input, 0.1)[..],
        [Event::TrainCode {
            route: 70,
            train: 29,
            ..
        }]
    ));
}

#[test]
fn the_lamp_test_lights_every_button() {
    let mut input = scenario();
    input.rail = Some(RailInput {
        lamps: vec![ConsoleButton::Bell],
        ..RailInput::default()
    });
    let mut b = ConsoleButtons::default();
    run(&mut b, &input, 0.1);
    let lit = |b: &ConsoleButtons| {
        let lit = ConsoleButton::ALL.into_iter().filter(|&c| b.is_lit(c));
        lit.count()
    };
    assert_eq!(lit(&b), 1);
    b.press(ConsoleButton::TestLamp);
    assert_eq!(lit(&b), ConsoleButton::ALL.len());
    b.release();
    assert_eq!(lit(&b), 1);
}

#[test]
fn a_shortcut_prints_with_either_tab_unless_the_printer_fails() {
    let mut input = DeviceInput {
        assigned_block: Some(0),
        ..scenario()
    };
    let mut t = sign_on(&input);
    run(&mut t, &input, 5.0);
    t.quick_print("standard-3-hour");
    assert_eq!(run(&mut t, &input, 0.3), []);
    tap(&mut t, &input, LEFT_BUTTON);
    tap(&mut t, &input, LEFT_BUTTON);
    for product in ["standard-3-hour", "airport-day", "discount-day"] {
        t.quick_print(product);
        let events = run(&mut t, &input, 0.3);
        let printed = |e: &Event| matches!(e, Event::PassesPrinted { product: p, quantity: 1 } if p == product);
        assert!(events.iter().any(printed), "{product}: {events:?}");
    }
    input.printer = PrinterState::PaperJam;
    t.quick_print("standard-3-hour");
    assert_eq!(run(&mut t, &input, 0.3), []);
}

#[test]
fn a_highlight_reaches_every_ticket_and_prints() {
    let input = DeviceInput {
        assigned_block: Some(0),
        ..scenario()
    };
    let mut t = sign_on(&input);
    run(&mut t, &input, 5.0);
    tap(&mut t, &input, LEFT_BUTTON);
    tap(&mut t, &input, LEFT_BUTTON);
    t.open_print();
    run(&mut t, &input, 0.1);
    t.steer(0.0, 0.0);
    t.steer(1.0, 0.0);
    t.press_cursor(true);
    t.press_cursor(false);
    let events = run(&mut t, &input, 0.3);
    assert!(
        matches!(&events[..], [Event::PassesPrinted { product, .. }] if product == "discount-3-hour"),
        "{events:?}"
    );
}

/// How often the terminal beeped to remind the operator.
fn reminders(t: &mut Terminal, input: &mut DeviceInput, seconds: f64) -> usize {
    let mut count = 0;
    for _ in 0..(seconds / 0.5) as usize {
        input.time += 0.5;
        t.update(input, 0.5);
        let sounds = t.events();
        count += sounds
            .iter()
            .filter(|e| **e == Event::Sound(Sound::TerminalReminder))
            .count();
    }
    count
}

fn on_block(input: &mut DeviceInput) -> Terminal {
    input.assigned_block = Some(0);
    let mut t = sign_on(input);
    run(&mut t, input, 5.0);
    tap(&mut t, input, LEFT_BUTTON);
    tap(&mut t, input, LEFT_BUTTON);
    t
}

#[test]
fn the_terminal_beeps_every_minute_from_the_departure_until_the_bus_leaves() {
    let mut input = scenario();
    let mut t = on_block(&mut input);
    input.departure = Some(input.time + 30.0);
    assert_eq!(reminders(&mut t, &mut input, 29.0), 0);
    assert_eq!(reminders(&mut t, &mut input, 10.0), 1);
    assert_eq!(reminders(&mut t, &mut input, 120.0), 2);
    input.departure = None;
    assert_eq!(reminders(&mut t, &mut input, 120.0), 0);
}

#[test]
fn a_departure_held_past_its_time_beeps_when_released() {
    let mut input = scenario();
    let mut t = on_block(&mut input);
    let due = input.time;
    assert_eq!(reminders(&mut t, &mut input, 25.0), 0);
    input.departure = Some(due);
    assert_eq!(reminders(&mut t, &mut input, 1.0), 1);
}

#[test]
fn the_terminal_beeps_once_before_the_last_stop_of_each_trip() {
    let mut input = scenario();
    let mut t = on_block(&mut input);
    let near = |trip, stop| Progress {
        next_stop: Some(stop),
        ..progress(trip)
    };
    input.progress = Some(near(0, 1));
    assert_eq!(reminders(&mut t, &mut input, 2.0), 0);
    input.progress = Some(near(0, 2));
    assert_eq!(reminders(&mut t, &mut input, 90.0), 1);
    input.progress = Some(near(1, 2));
    assert_eq!(reminders(&mut t, &mut input, 2.0), 1);
}

#[test]
fn reminders_can_be_off() {
    let mut input = scenario();
    let mut t = on_block(&mut input);
    input.reminders = false;
    input.departure = Some(input.time);
    input.progress = Some(Progress {
        next_stop: Some(2),
        ..progress(0)
    });
    assert_eq!(reminders(&mut t, &mut input, 5.0), 0);
}
