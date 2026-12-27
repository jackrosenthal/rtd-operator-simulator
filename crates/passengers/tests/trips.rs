//! Whole trips with the scripted driver.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use glam::{DVec2, DVec3};
use rtd_core::assets;
use rtd_core::network::{Mode, Network, StopIx};
use rtd_core::pack;
use rtd_passengers::scripted::{ScriptedDriver, Style, sample_plan};
use rtd_passengers::*;

const START: i32 = 9 * 3600;
const BUS: VehicleId = VehicleId(1);

struct Run {
    plan: TripPlan,
    settings: Settings,
    env: Environment,
    spec: &'static str,
    cars: usize,
    style: Style,
    lateness: f64,
    skips: Option<usize>,
    deploys_ramp: bool,
    opens_both_sides: bool,
    lets_off: bool,
}

impl Default for Run {
    fn default() -> Self {
        Self {
            plan: sample_plan(START),
            settings: Settings {
                automatic_operator: true,
                ..Default::default()
            },
            env: Environment::default(),
            spec: "gillig-lf40-6500",
            cars: 1,
            style: Style::Careful,
            lateness: 0.0,
            skips: None,
            deploys_ramp: true,
            opens_both_sides: false,
            lets_off: true,
        }
    }
}

impl Run {
    fn seed(mut self, seed: u64) -> Self {
        self.settings.seed = seed;
        self
    }

    /// Calls `watch` after every step, and returns the events.
    fn go(self, mut watch: impl FnMut(&mut World)) -> Vec<Event> {
        let specs = assets::vehicle_specs().unwrap();
        let spec = specs.iter().find(|s| s.id == self.spec).unwrap();
        let mut world = World::new(self.settings, Characters::load().unwrap());
        let first = f64::from(self.plan.stops[0].departure.0);
        let mut clock = first - 900.0;
        let cars = vec![Interior::generic(spec); self.cars];
        world.begin_trip(BUS, self.plan.clone(), cars, clock, &self.env, 0);
        let mut driver = ScriptedDriver::new(BUS, spec, self.cars, &self.plan, 0);
        driver.style = self.style;
        driver.lateness = self.lateness;
        driver.skips = self.skips;
        driver.deploys_ramp = self.deploys_ramp;
        driver.opens_both_sides = self.opens_both_sides;
        driver.lets_off = self.lets_off;
        let mut events = Vec::new();
        let mut after = 600;
        while after > 0 && clock < first + 7200.0 {
            clock += 0.1;
            let cars = driver.step(&world, clock, 0.1);
            world.step(0.1, clock, &self.env, &[driver.input(&cars)]);
            events.extend(world.drain_events());
            watch(&mut world);
            after -= i32::from(driver.finished());
        }
        events
    }
}

fn valence(run: Run) -> f32 {
    let mut last = BTreeMap::new();
    run.go(|w| {
        for r in w.aboard(BUS) {
            last.insert(r.id, r.mind.valence());
        }
    });
    last.values().sum::<f32>() / last.len() as f32
}

#[test]
fn seeds_decide_everything() {
    let log = |seed| format!("{:?}", Run::default().seed(seed).go(|_| ()));
    let first = log(5);
    assert_eq!(first, log(5));
    assert_ne!(first, log(6));
}

#[test]
fn boardings_and_alightings_average_the_counts() {
    let plan = sample_plan(START);
    let expected: f32 = plan.stops.iter().map(|s| s.boardings).sum();
    let days = 40;
    let (mut on, mut off_midway) = (0, 0);
    for seed in 0..days {
        for e in Run::default().seed(seed).go(|_| ()) {
            match e.kind {
                EventKind::Boarded { .. } => on += 1,
                EventKind::Alighted { stop: Some(s), .. } if s.0 < 6 => off_midway += 1,
                _ => {}
            }
        }
    }
    let on = on as f32 / days as f32;
    let off = off_midway as f32 / days as f32;
    let expected_off: f32 = plan.stops[..6].iter().map(|s| s.alightings).sum();
    assert!((on / expected - 1.0).abs() < 0.15, "{on} of {expected}");
    assert!(
        (off / expected_off - 1.0).abs() < 0.2,
        "{off} of {expected_off}"
    );
}

/// Many more riders than places.
fn crush() -> Run {
    let mut run = Run::default().seed(3);
    let last = run.plan.stops.len() - 1;
    for s in &mut run.plan.stops[..last] {
        s.boardings = 25.0;
        s.alightings = 0.0;
    }
    run.settings.rates.variation = 0.0;
    run.settings.rates.mobility_aids = 4.0;
    run
}

#[test]
fn everybody_aboard_a_full_bus_has_a_place() {
    let mut fullest = Fullness::Seats;
    let mut unplaced = BTreeMap::new();
    let events = crush().go(|w| {
        let Some(cabin) = w.cabin(BUS) else { return };
        fullest = fullest.max(w.fullness(BUS).unwrap());
        for r in w.aboard(BUS) {
            let placed = r.seat.is_some() || r.standing.is_some() || r.securement.is_some();
            let leaving = usize::from(r.journey.destination) <= cabin.next_stop;
            let steps = unplaced.entry(r.id).or_insert(0);
            *steps = if placed || leaving { 0 } else { *steps + 1 };
            // Paying and folding a stroller take well below a minute.
            assert!(*steps < 600, "{:?} {:?}", r.id, r.activity.kind);
        }
    });
    assert_eq!(fullest, Fullness::Full);
    let full = |e: &Event| {
        matches!(
            e.kind,
            EventKind::LeftBehind {
                reason: LeftBehind::Full,
                ..
            }
        )
    };
    assert!(events.iter().any(full));
}

#[test]
fn a_crowd_leaves_a_held_seat_alone() {
    const SEAT: usize = 5;
    let mut begun = false;
    let mut fullest = Fullness::Seats;
    crush().go(|w| {
        if !begun {
            begun = w.hold_seat(BUS, Some((0, SEAT)));
            assert!(begun);
        }
        fullest = fullest.max(w.fullness(BUS).unwrap_or(Fullness::Seats));
        assert!(w.aboard(BUS).all(|r| r.seat != Some(SEAT as u16)));
    });
    assert_eq!(fullest, Fullness::Full);
}

#[test]
fn standees_move_back_when_asked() {
    let asked = |automatic_operator| {
        let mut run = crush();
        run.settings.automatic_operator = automatic_operator;
        let mut blocked = 0;
        let events = run.go(|w| {
            blocked += u32::from(w.fullness(BUS) == Some(Fullness::Blocked));
        });
        let calls = events
            .iter()
            .any(|e| e.kind == EventKind::AssistanceNeeded(Assistance::MoveBack));
        assert!(calls);
        blocked
    };
    assert!(2 * asked(true) < asked(false));
}

#[test]
fn a_pass_up_needs_a_full_bus_and_nobody_whom_rtd_protects() {
    let p = |riders, protected, served, fullness| {
        let stop = rtd_core::network::StopIx(0);
        PassUp {
            stop,
            riders,
            protected,
            served,
            fullness,
        }
        .verdict()
    };
    assert_eq!(p(2, 0, false, Fullness::Full), PassUpVerdict::Justified);
    assert_eq!(p(2, 1, false, Fullness::Full), PassUpVerdict::MustServe);
    assert_eq!(p(1, 1, true, Fullness::Full), PassUpVerdict::Justified);
    assert_eq!(p(2, 0, true, Fullness::Blocked), PassUpVerdict::AskFirst);
    assert_eq!(p(2, 0, false, Fullness::Seats), PassUpVerdict::Unjustified);
}

/// Seconds between boardings through one door, while the line lasts.
#[test]
fn boarding_takes_a_few_seconds_each() {
    let mut gaps = Vec::new();
    for seed in 0..8 {
        let mut run = Run::default().seed(seed);
        run.settings.rates.mobility_aids = 0.0;
        // A line forms when the bus is late.
        run.lateness = 400.0;
        let times: Vec<f64> = run
            .go(|_| ())
            .iter()
            .filter(|e| matches!(e.kind, EventKind::Boarded { .. }))
            .map(|e| e.time)
            .collect();
        gaps.extend(times.windows(2).map(|w| w[1] - w[0]).filter(|g| *g < 15.0));
    }
    let mean = gaps.iter().sum::<f64>() / gaps.len() as f64;
    // Published times run from 1.6 seconds without a fare to 4.6 with cash.
    assert!((1.6..4.6).contains(&mean), "{mean}");
}

#[test]
fn riders_walk_through_the_doors() {
    let mut out = [Vec::new(), Vec::new()];
    Run::default().seed(2).go(|w| {
        let edge = w.cabin(BUS).unwrap().cars[0].doors[0].sill.y.abs();
        for r in w.riders().iter().filter(|r| !r.person.wheeled()) {
            match (r.before.0, r.place) {
                (Place::Ground { .. }, Place::Aboard { pos, .. }) => {
                    out[0].push(pos.y.abs() - edge);
                }
                (Place::Aboard { pos, .. }, Place::Ground { .. }) => {
                    out[1].push(pos.y.abs() - edge);
                }
                _ => {}
            }
        }
    });
    for way in out {
        assert!(!way.is_empty() && way.iter().all(|m| *m > 0.15), "{way:?}");
    }
}

fn wheelchair_trip(deploys_ramp: bool) -> Vec<Event> {
    let needs = |e: &Event| matches!(e.kind, EventKind::AssistanceNeeded(Assistance::Ramp));
    (0..20)
        .map(|seed| {
            let mut run = Run::default().seed(seed);
            run.settings.rates.mobility_aids = 40.0;
            run.deploys_ramp = deploys_ramp;
            run.go(|_| ())
        })
        .find(|events| events.iter().any(needs))
        .expect("somebody needs the ramp")
}

#[test]
fn a_wheelchair_user_boards_by_ramp() {
    let events = wheelchair_trip(true);
    let asked = events
        .iter()
        .find(|e| matches!(e.kind, EventKind::AssistanceNeeded(Assistance::Ramp)))
        .expect("somebody needs the ramp");
    let boarded = events
        .iter()
        .find(|e| e.rider == asked.rider && matches!(e.kind, EventKind::Boarded { .. }))
        .expect("boards");
    assert!((5.0..60.0).contains(&(boarded.time - asked.time)));
}

const LOW: StopIx = StopIx(2);

/// A light rail line with straight and folded ramps, and none at `LOW`.
fn high_blocks(seed: u64) -> Run {
    let specs = assets::vehicle_specs().unwrap();
    let spec = specs.iter().find(|s| s.id == "siemens-sd160").unwrap();
    let door = Interior::generic(spec).doors[0].sill;
    let mut run = Run::default().seed(seed);
    run.spec = "siemens-sd160";
    run.plan.mode = Mode::LightRail;
    run.settings.rates.mobility_aids = 40.0;
    for (i, s) in run.plan.stops.iter_mut().enumerate() {
        let end = s.pos + DVec3::new(f64::from(door.x), 1.7 + f64::from(door.y) - 0.9, 0.89);
        let turn = end + DVec3::new(-6.0, 0.0, -0.4);
        let foot = turn + DVec3::new(6.0, -1.3, -0.49);
        s.high_block = match i {
            _ if s.stop == LOW => Vec::new(),
            i if i % 2 == 0 => vec![end + DVec3::new(-12.0, 0.0, -0.89), end],
            _ => vec![foot, turn - DVec3::Y * 1.3, turn, end],
        };
    }
    run
}

#[test]
fn riders_who_avoid_steps_take_the_high_block_of_a_train() {
    let (mut on, mut off) = (0, 0);
    for seed in 0..12 {
        let mut people = BTreeMap::new();
        let events = high_blocks(seed).go(|w| {
            for r in w.riders() {
                people.insert(r.id, (r.person.avoids_steps(), r.person.wheeled()));
            }
        });
        for e in events {
            let (door, low, count) = match e.kind {
                EventKind::Boarded { door } => (door, None, &mut on),
                EventKind::Alighted { door, stop } => (door, Some(stop == Some(LOW)), &mut off),
                _ => continue,
            };
            let (avoids, wheeled) = people[&e.rider];
            if wheeled {
                assert!(door == 0 && low != Some(true), "{e:?}");
                *count += 1;
            } else if !avoids && low == Some(false) {
                assert_ne!(door, 0, "{e:?}");
            }
        }
    }
    assert!(on > 0 && off > 0, "{on} on, {off} off");
}

#[test]
fn a_wheelchair_user_asks_for_the_plate_before_the_train_stops() {
    let mut asked = 0;
    for seed in 0..6 {
        high_blocks(seed).go(|w| {
            let cabin = w.cabin(BUS).unwrap();
            let on_the_way = cabin.plate_requested && cabin.berthed.is_none();
            asked += u32::from(on_the_way);
        });
    }
    assert!(asked > 0);
}

#[test]
fn riders_find_the_high_block_on_the_left_of_a_train_open_on_both_sides() {
    const LEFT_FRONT: u8 = 1;
    let mut off = 0;
    for seed in 0..6 {
        let mut run = high_blocks(seed);
        run.opens_both_sides = true;
        let end = run.plan.stops.last_mut().unwrap();
        let (track, stop) = (end.pos.y + 1.7, end.stop);
        for p in &mut end.high_block {
            p.y = 2.0 * track - p.y;
        }
        let mut aboard = 0;
        let events = run.go(|w| aboard = w.aboard(BUS).count());
        assert_eq!(aboard, 0, "seed {seed}");
        let left = EventKind::Alighted {
            door: LEFT_FRONT,
            stop: Some(stop),
        };
        off += events.iter().filter(|e| e.kind == left).count();
    }
    assert!(off > 0, "nobody took the high block");
}

#[test]
fn wheelchair_users_who_find_a_car_full_take_the_next() {
    let mut left = 0;
    for seed in 0..6 {
        let mut run = Run::default().seed(seed);
        run.spec = "rotem-silverliner-v";
        run.cars = 2;
        run.plan.mode = Mode::CommuterRail;
        run.settings.rates.mobility_aids = 40.0;
        for s in &mut run.plan.stops[..3] {
            s.boardings = 25.0;
        }
        let mut free = Vec::new();
        let start = f64::from(run.plan.stops[0].departure.0) - 900.0;
        for e in run.go(|w| free.push(w.free_areas(BUS))) {
            let reason = LeftBehind::NoSecurement;
            if matches!(e.kind, EventKind::LeftBehind { reason: r, .. } if r == reason) {
                let step = ((e.time - start) / 0.1).round() as usize;
                assert_eq!(free[step - 1], 0, "seed {seed}: {e:?}");
                left += 1;
            }
        }
    }
    assert!(left > 0, "every rider found a place");
}

#[test]
fn only_wheelchair_users_take_the_lift_of_a_coach() {
    const LIFT: u8 = 1;
    let (mut on, mut off) = (0, 0);
    for seed in 0..12 {
        let mut run = Run::default().seed(seed);
        run.spec = "mci-d4500cl-1500";
        run.settings.rates.mobility_aids = 40.0;
        let mut wheeled = BTreeMap::new();
        let events = run.go(|w| {
            let cabin = w.cabin(BUS).unwrap();
            let edge = cabin.cars[0].doors[usize::from(LIFT)].sill.y;
            for r in w.aboard(BUS) {
                wheeled.insert(r.id, r.person.wheeled());
                if let Place::Aboard { pos, .. } = r.place
                    && r.person.wheeled()
                    && (pos.y - edge + 0.78).abs() < 0.01
                {
                    let gap = pos.z - cabin.platform();
                    assert!(gap.abs() < 0.02, "{gap} m above the platform");
                }
            }
        });
        for e in events {
            let (door, count) = match e.kind {
                EventKind::Boarded { door } => (door, &mut on),
                EventKind::Alighted { door, .. } => (door, &mut off),
                _ => continue,
            };
            let by_lift = wheeled[&e.rider];
            assert_eq!(door == LIFT, by_lift, "{e:?}");
            *count += u32::from(by_lift);
        }
    }
    assert!(on > 0 && off > 0, "{on} on, {off} off");
}

#[test]
fn a_refused_ramp_leaves_the_rider_behind() {
    let events = wheelchair_trip(false);
    assert!(events.iter().any(|e| matches!(
        e.kind,
        EventKind::LeftBehind {
            reason: LeftBehind::NoRamp,
            ..
        }
    )));
}

#[test]
fn a_skipped_stop_carries_riders_past_and_leaves_others() {
    let mut run = Run::default().seed(2);
    run.skips = Some(3);
    let events = run.go(|_| ());
    let missed = events
        .iter()
        .find(|e| matches!(e.kind, EventKind::MissedStop { .. }))
        .expect("somebody wanted the stop");
    assert!(events.iter().any(|e| {
        e.rider == missed.rider
            && e.time > missed.time
            && matches!(e.kind, EventKind::Alighted { .. })
    }));
    assert!(events.iter().any(|e| matches!(
        e.kind,
        EventKind::LeftBehind {
            reason: LeftBehind::PassedUp,
            ..
        }
    )));
}

#[test]
fn harsh_late_trips_sour_moods() {
    for seed in 0..3 {
        let good = valence(Run::default().seed(seed));
        let bad = valence(Run {
            style: Style::Harsh,
            lateness: 540.0,
            ..Run::default().seed(seed)
        });
        assert!(good > bad + 0.3, "{good} against {bad}");
    }
}

/// A coach to the airport, with every stop's riders flying out.
fn airport_run(automatic_operator: bool, seed: u64, demand: f32) -> Vec<Event> {
    let mut run = Run::default().seed(seed);
    run.settings.rates.demand = demand;
    run.spec = "mci-d4500cl-1500";
    run.settings.automatic_operator = automatic_operator;
    run.plan.route = "AB1".to_owned();
    let last = run.plan.stops.len() - 1;
    run.plan.stops[last].name = "Denver Airport Station Gate 6".to_owned();
    for s in &mut run.plan.stops[1..last] {
        s.alightings = 0.0;
    }
    run.go(|_| ())
}

#[test]
fn bags_ride_below_and_come_back() {
    let events = airport_run(true, 1, 1.0);
    let mut stowed: Vec<RiderId> = Vec::new();
    let mut back = 0;
    for e in &events {
        match e.kind {
            EventKind::BagStowed { .. } => stowed.push(e.rider),
            EventKind::BagRetrieved { .. } => {
                assert!(stowed.contains(&e.rider));
                back += 1;
            }
            EventKind::BagForgotten { .. } => back += 1,
            _ => {}
        }
    }
    assert!(!stowed.is_empty());
    assert_eq!(stowed.len(), back);
}

#[test]
fn a_full_coach_leaves_without_strangers_bags() {
    let events = airport_run(true, 1, 8.0);
    let left: Vec<RiderId> = events
        .iter()
        .filter(|e| matches!(e.kind, EventKind::LeftBehind { .. }))
        .map(|e| e.rider)
        .collect();
    assert!(!left.is_empty());
    assert!(
        !events
            .iter()
            .any(|e| matches!(e.kind, EventKind::BagStowed { .. }) && left.contains(&e.rider))
    );
}

#[test]
fn only_the_operator_loads_bags() {
    let runs = |works: bool| (0..6).flat_map(move |s| airport_run(works, s, 1.0));
    let tips = |e: &Event| matches!(e.kind, EventKind::TipOffered { .. });
    assert!(runs(true).any(|e| tips(&e)));
    let alone: Vec<_> = runs(false).collect();
    let moved = |e: &&Event| tips(e) || matches!(e.kind, EventKind::BagStowed { .. });
    assert_eq!(alone.iter().find(moved), None);
    let left = |e: &Event| {
        matches!(
            e.kind,
            EventKind::BagLeftOutside { .. } | EventKind::BagRefused
        )
    };
    assert!(alone.iter().any(left));
}

#[test]
fn bikes_beyond_the_rack_ride_in_a_bay() {
    let mut most = 0;
    for seed in 0..6 {
        let mut run = Run::default().seed(seed);
        run.spec = "mci-d4500cl-1500";
        run.settings.rates.bikes = 30.0;
        let mut aboard = 0;
        for e in run.go(|_| ()) {
            match e.kind {
                EventKind::BikeLoaded => aboard += 1,
                EventKind::BikeUnloaded => aboard -= 1,
                _ => {}
            }
            most = most.max(aboard);
        }
        assert_eq!(aboard, 0);
    }
    assert_eq!(most, 4);
}

#[test]
fn bikes_ride_inside_beside_the_rear_door() {
    let mut most = 0;
    for seed in 0..6 {
        let mut run = Run::default().seed(seed);
        run.spec = "newflyer-xd60-9300-colfax";
        run.settings.rates.bikes = 30.0;
        let mut owners = BTreeSet::new();
        let mut aboard = 0;
        let events = run.go(|w| {
            let bikes = w.aboard(BUS).filter(|r| r.person.bike());
            owners.extend(bikes.map(|r| r.id));
        });
        for e in events {
            match e.kind {
                EventKind::BikeLoaded => aboard += 1,
                EventKind::BikeUnloaded => aboard -= 1,
                EventKind::Boarded { door } | EventKind::Alighted { door, .. }
                    if owners.contains(&e.rider) =>
                {
                    assert_eq!(door, 1);
                }
                _ => {}
            }
            most = most.max(aboard);
        }
        assert_eq!(aboard, 0);
    }
    assert_eq!(most, 2);
}

/// Each trip's boardings in the shared packs, when this machine has them.
#[test]
fn trips_average_the_ridership_pack() {
    let data = pack::data_dir();
    let Ok(net) = pack::load::<Network>(&data.join("pack/network.bin")) else {
        return;
    };
    let Some(counts) = demand::load(&data, &net) else {
        return;
    };
    let specs = assets::vehicle_specs().unwrap();
    let spec = specs.iter().find(|s| s.id == "gillig-lf40-6500").unwrap();
    let (mut simulated, mut expected) = (0.0, 0.0);
    let trips = net.trips.len();
    for t in (0..trips).step_by(trips / 40) {
        let trip = rtd_core::network::TripIx(t as u32);
        let plan = TripPlan::from_network(&net, Some(&counts), trip, |_| None);
        expected += counts
            .trip(&net, trip)
            .map_or(0.0, |r| r.stops.iter().map(|s| s.boardings).sum::<f32>());
        let days = 25;
        let mut world = World::new(Settings::default(), Characters::default());
        for _ in 0..days {
            let start = f64::from(plan.stops[0].departure.0);
            let cars = vec![Interior::generic(spec)];
            world.begin_trip(
                BUS,
                plan.clone(),
                cars,
                start - 900.0,
                &Environment::default(),
                0,
            );
            simulated += world.cabin(BUS).unwrap().still_to_come() as f32 / days as f32;
        }
    }
    assert!(
        (simulated / expected - 1.0).abs() < 0.08,
        "{simulated} of {expected}"
    );
}

/// Riders who boarded, who asked to get off between stops, who did so, and who
/// got off at a stop, over twelve trips.
fn night(start: i32, lets_off: bool) -> [usize; 4] {
    let mut counts = [0; 4];
    for seed in 0..12 {
        let run = Run {
            plan: sample_plan(start),
            lets_off,
            ..Default::default()
        };
        for e in run.seed(seed).go(|_| ()) {
            match e.kind {
                EventKind::Boarded { .. } => counts[0] += 1,
                EventKind::Spoke(s) if s.question == Some(Question::LetMeOffHere) => counts[1] += 1,
                EventKind::Alighted { stop: None, .. } => counts[2] += 1,
                EventKind::Alighted { .. } => counts[3] += 1,
                _ => {}
            }
        }
    }
    counts
}

#[test]
fn customers_alone_at_night_ask_for_the_corner() {
    let [_, asked, off, _] = night(22 * 3600, true);
    assert!(
        asked > 0 && off >= asked,
        "{asked} asked, and {off} got off"
    );
    assert_eq!(night(START, true)[1..3], [0, 0]);
}

#[test]
fn a_customer_refused_the_corner_rides_to_a_stop() {
    let [boarded, asked, off, at_stops] = night(22 * 3600, false);
    assert!(asked > 0);
    assert_eq!((off, at_stops), (0, boarded));
}

/// Such trips run on a clock below zero.
#[test]
fn trips_of_the_day_before_go_like_any_other() {
    const DAY: i32 = 86_400;
    let [boarded, asked, off, at_stops] = night(START - DAY, true);
    assert!(boarded > 0);
    assert_eq!((asked, off, at_stops), (0, 0, boarded));
    assert!(night(22 * 3600 - DAY, true)[2] > 0);
}

/// A busy stop where no bus has come yet, and the places of the riders there.
struct Waiting {
    world: World,
    clock: f64,
    site: StopIx,
}

impl Waiting {
    fn new() -> Self {
        Self::beside(false)
    }

    fn beside(platform_left: bool) -> Self {
        let specs = assets::vehicle_specs().unwrap();
        let spec = specs.iter().find(|s| s.id == "gillig-lf40-6500").unwrap();
        let mut plan = sample_plan(START);
        plan.stops[0].boardings = 25.0;
        plan.stops[0].platform_left = platform_left;
        let mut settings = Settings {
            seed: 3,
            ..Default::default()
        };
        settings.rates.variation = 0.0;
        let mut world = World::new(settings, Characters::load().unwrap());
        let departure = f64::from(plan.stops[0].departure.0);
        let site = plan.stops[0].stop;
        let cars = vec![Interior::generic(spec)];
        let clock = departure - 900.0;
        world.begin_trip(BUS, plan, cars, clock, &Environment::default(), 0);
        let mut waiting = Self { world, clock, site };
        waiting.pass(900.0);
        waiting
    }

    fn pass(&mut self, seconds: f64) {
        let until = self.clock + seconds;
        while self.clock < until {
            self.clock += 0.1;
            let env = Environment::default();
            self.world.step(0.1, self.clock, &env, &[]);
        }
    }

    fn places(&self) -> Vec<DVec3> {
        let ground = self.world.waiting(self.site).filter_map(|r| match r.place {
            Place::Ground { pos, .. } => Some(pos),
            Place::Aboard { .. } => None,
        });
        ground.collect()
    }
}

fn seat(pos: DVec3) -> Fixture {
    Fixture {
        kind: FixtureKind::Seat,
        pos,
        facing: 0.0,
    }
}

#[test]
fn riders_wait_on_the_side_of_the_platform() {
    for left in [false, true] {
        let places = Waiting::beside(left).places();
        assert!(places.len() > 3);
        // The sample trip runs east.
        assert!(places.iter().all(|p| (p.y > 0.0) == left), "{places:?}");
    }
}

#[test]
fn riders_make_room_for_benches_which_load_later() {
    let mut waiting = Waiting::new();
    let benches = waiting.places();
    assert!(benches.len() > 3);
    let seats = benches.iter().map(|&pos| seat(pos));
    waiting.world.set_fixtures(seats.collect());
    for p in waiting.places() {
        assert!(
            benches.iter().all(|b| b.distance(p) > 0.6),
            "{p} in a bench"
        );
    }
}

#[test]
fn nobody_sits_where_no_seat_is() {
    let mut waiting = Waiting::new();
    let beside = |p: &DVec3| seat(*p + DVec3::new(1.5, 1.5, 0.0));
    let seats: Vec<Fixture> = waiting.places().iter().map(beside).collect();
    // On the street above a bus hall.
    let above = |f: &Fixture| seat(f.pos + DVec3::new(-1.0, 0.0, 6.4));
    let upstairs = seats.iter().map(above);
    waiting
        .world
        .set_fixtures(seats.iter().copied().chain(upstairs).collect());
    let mut sat = 0;
    for _ in 0..60 {
        waiting.pass(5.0);
        for r in waiting.world.waiting(waiting.site) {
            let Place::Ground { pos, .. } = r.place else {
                continue;
            };
            if r.rests().is_some() {
                sat += 1;
                assert!(seats.iter().any(|f| f.pos.distance(pos) < 0.1), "{pos}");
            }
        }
    }
    assert!(sat > 0);
    // The scenery unloads, or comes back with other benches.
    waiting.world.set_fixtures(Vec::new());
    let mut all = waiting.world.waiting(waiting.site);
    assert!(all.all(|r| r.rests().is_none()));
}

#[test]
fn riders_go_to_benches_in_a_hall_through_the_door() {
    let mut waiting = Waiting::new();
    let plan = sample_plan(START);
    let stop = &plan.stops[0];
    let along = DVec2::from_angle(stop.heading);
    let sill = stop.pos - (along.perp() * 8.0).extend(0.0);
    let place = |f: f64, inside: f64| sill + (along * f - along.perp() * inside).extend(0.0);
    let door = Fixture {
        kind: FixtureKind::Door,
        pos: sill,
        facing: stop.heading + std::f64::consts::FRAC_PI_2,
    };
    let seats = (0..8).map(|i| seat(place(f64::from(i) - 9.0, 2.0)));
    waiting.world.set_fixtures(seats.chain([door]).collect());
    let inside = |p: DVec3| (sill - p).truncate().dot(along.perp()) > 0.0;
    let mut before: HashMap<RiderId, DVec3> = HashMap::new();
    let mut crossed = 0;
    for _ in 0..3000 {
        waiting.pass(0.1);
        for r in waiting.world.waiting(waiting.site) {
            let Place::Ground { pos, .. } = r.place else {
                continue;
            };
            let last = before.insert(r.id, pos);
            if last.is_some_and(|p| inside(p) != inside(pos)) {
                crossed += 1;
                let away = (pos - sill).truncate().dot(along).abs();
                assert!(away < 0.4, "{away} m from the door");
            }
        }
    }
    assert!(crossed > 0);
}

#[test]
fn paramedics_take_everybody_who_is_hurt() {
    let mut taken = 0;
    for seed in 0..40 {
        let mut run = Run::default().seed(seed);
        run.style = Style::Harsh;
        run.settings.rates.incidents = 1500.0;
        let mut hurt = 0;
        let events = run.go(|w| hurt = w.aboard(BUS).filter(|r| r.hurt()).count());
        let left = events
            .iter()
            .filter(|e| e.kind == EventKind::LeftForCare)
            .count();
        let patients = events.iter().filter(|e| {
            let badly = EventKind::Fell {
                injury: Injury::NeedsAmbulance,
            };
            e.kind == badly || e.kind == EventKind::MedicalEmergency
        });
        assert_eq!((left, hurt), (patients.count(), 0), "{seed}");
        taken += left;
    }
    assert!(taken > 0);
}

/// Counts what became of the riders who waited for tickets, over some trips.
fn tickets(automatic: bool, mut operator: impl FnMut(&mut World, Awaiting)) -> [usize; 5] {
    let mut counts = [0; 5];
    for seed in 0..12 {
        let mut run = Run::default().seed(seed);
        run.settings.automatic_tickets = automatic;
        let events = run.go(|w| {
            if let Some(a) = w.awaiting_ticket(BUS).filter(|a| a.paid && a.asked) {
                operator(w, a);
            }
        });
        for e in events {
            let k = match e.kind {
                EventKind::TicketAwaited { .. } => 0,
                EventKind::TicketTaken {
                    fit: Fit::Right, ..
                } => 1,
                EventKind::TicketForgotten { .. } => 2,
                EventKind::TicketDeclined { .. } => 3,
                EventKind::TicketReturned { .. } => 4,
                _ => continue,
            };
            counts[k] += 1;
        }
    }
    counts
}

#[test]
fn riders_go_on_without_the_tickets_nobody_prints() {
    let [waited, taken, forgotten, declined, _] = tickets(false, |_, _| ());
    assert_eq!(taken, 0);
    assert!(waited > 10 && forgotten > 0 && declined > 0);
    let [waited, taken, forgotten, ..] = tickets(true, |_, _| ());
    assert!(taken > waited * 3 / 4, "{taken} of {waited}");
    assert!(forgotten < waited / 10, "{forgotten} of {waited}");
}

#[test]
fn a_worse_ticket_comes_back_and_the_right_one_settles() {
    let [_, taken, _, _, returned] = tickets(false, |w, a| {
        let wrong = a.ticket == Ticket::ThreeHour && a.waited < 4.0;
        let ticket = match wrong {
            true => Ticket::DiscountThreeHour,
            false => a.ticket,
        };
        let (rider, count) = (a.rider, a.count);
        w.act(
            BUS,
            OperatorAction::IssueTickets {
                rider,
                ticket,
                count,
            },
        );
    });
    assert!(taken > 5 && returned > 0, "{taken} taken, {returned} back");
}

#[test]
fn strollers_board_folded_unless_somebody_needs_them_open() {
    let (mut ordinary, mut needed) = (0, 0);
    for seed in 0..40 {
        let mut run = Run::default().seed(seed);
        run.settings.rates.demand = 2.0;
        run.settings.rates.mobility_aids = 10.0;
        let mut open = Vec::new();
        let events = run.go(|w| {
            let secured = w.aboard(BUS).filter(|r| r.person.needs_stroller_open());
            open.extend(secured.filter(|r| r.securement.is_some()).map(|r| r.id));
        });
        for e in &events {
            match e.kind {
                EventKind::StrollerBoarded {
                    folded,
                    needed: true,
                } => {
                    assert!(!folded && open.contains(&e.rider), "{seed} {:?}", e.rider);
                    needed += 1;
                }
                EventKind::StrollerBoarded { folded, .. } => {
                    assert!(folded, "{seed} {:?}", e.rider);
                    ordinary += 1;
                }
                _ => {}
            }
        }
    }
    assert!(needed > 0 && ordinary > 0, "{needed} of {ordinary}");
}
