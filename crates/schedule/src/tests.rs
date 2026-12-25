use std::sync::Arc;

use jiff::civil::date;
use rtd_core::assets;
use rtd_core::network::*;
use rtd_core::time::ServiceTime;

use crate::curated::{Assignment, Garage, Line};
use crate::punctuality::Punctuality;
use crate::{Confidence, Curated, DayType, GarageIx, Schedule};

const GARAGES: &str = r#"
runboard = 20260927
route = [
  { route = "1", day = "weekday", garages = { platte = 1.0 } },
  { route = "1", day = "saturday", garages = { boulder = 1.0 } },
]
block = [{ block = "1 1", day = "weekday", garage = "boulder" }]
"#;

const TRAINS: &str = r#"
[[period]]
first_day = "2026-06-07"
line = [{ line = "E", day = "weekday", bands = { midday = { 4 = 1.0 }, pm = { 2 = 1.0 } } }]
[[period]]
first_day = "2025-03-18"
line = [{ line = "E", day = "weekday", bands = { pm = { 1 = 1.0 } } }]
"#;

const PUNCTUALITY: &str = r#"
total.bus.delay = [0, 1, 2, 3, 4]
total.rail.delay = [5, 6, 7, 8, 9]
[delays]
route = [
  { route = "1", direction = 0, day = "weekday", band = "am", delay = [10, 11, 12, 13, 14] },
  { route = "1", direction = 0, day = "weekday", band = "evening", delay = [20, 21, 22, 23, 24] },
]
"#;

const WEEKDAY: ServiceIx = ServiceIx(0);
const SATURDAY: ServiceIx = ServiceIx(1);
const NEXT_RUNBOARD: ServiceIx = ServiceIx(2);

const ROUTE_1: usize = 0;
const ROUTE_2: usize = 1;
const E_LINE: usize = 2;

/// A block for each entry, with one trip.
fn schedule(blocks: &[(&str, usize, ServiceIx, i32)]) -> Arc<Schedule> {
    let mut net = Network::default();
    let (weekday, saturday) = ([1, 1, 1, 1, 1, 0, 0], [0, 0, 0, 0, 0, 1, 0]);
    for (days, start_date, end_date) in [
        (weekday, 20260927, 20270102),
        (saturday, 20260927, 20270102),
        (weekday, 20270103, 20270327),
    ] {
        net.services.push(Service {
            id: String::new(),
            weekdays: days.map(|d| d == 1),
            start_date,
            end_date,
            added: vec![],
            removed: vec![],
        });
    }
    for x in [0.0, 3000.0] {
        net.stops.push(Stop {
            id: x.to_string(),
            name: String::new(),
            desc: String::new(),
            pos: [x, 0.0, 0.0],
            gate: None,
            parent: None,
            is_station: false,
            wheelchair: true,
        });
    }
    net.shapes.push(Shape {
        id: String::new(),
        path: vec![[0.0; 3], [3000.0, 0.0, 0.0]],
        dist: vec![0.0, 3000.0],
        legs: vec![],
        swings: vec![],
    });
    net.timings.push(Timing(vec![(0, 0), (600, 600)]));
    let routes = [("1", Mode::Bus), ("2", Mode::Bus), ("E", Mode::LightRail)];
    for (i, (name, mode)) in routes.into_iter().enumerate() {
        net.routes.push(Route {
            id: name.into(),
            short_name: name.into(),
            long_name: String::new(),
            mode,
            color: [0; 3],
            text_color: [0; 3],
        });
        let stops = (0..2).map(|s| PatternStop {
            stop: StopIx(s),
            dist: s as f32 * 3000.0,
            timepoint: true,
            pickup: true,
            drop_off: true,
        });
        net.patterns.push(Pattern {
            route: RouteIx(i as _),
            direction: 0,
            headsign: String::new(),
            shape: ShapeIx(0),
            stops: stops.collect(),
        });
    }
    for (i, &(label, route, service, hour)) in blocks.iter().enumerate() {
        net.trips.push(Trip {
            id: String::new(),
            pattern: PatternIx(route as u32),
            timing: TimingIx(0),
            start: ServiceTime::hms(hour, 0, 0),
            service,
            block: BlockIx(i as u32),
        });
        net.blocks.push(Block {
            label: label.into(),
            services: vec![service],
            trips: vec![TripIx(i as u32)],
        });
    }

    let mut curated = Curated {
        specs: assets::vehicle_specs().unwrap(),
        punctuality: Punctuality::new(toml::from_str(PUNCTUALITY).unwrap()),
        ..Default::default()
    };
    for id in ["platte", "boulder", "longmont"] {
        curated.garages.push(Garage {
            mode: Mode::Bus,
            id: id.into(),
            name: id.into(),
            pos: Default::default(),
            confidence: Confidence::Confirmed,
        });
    }
    for route in ["1", "2"] {
        let assignment = Assignment {
            garage: Some(GarageIx(2)),
            vehicles: vec![],
            alternates: vec![],
            confidence: Confidence::Confirmed,
        };
        curated.routes.insert(route.into(), assignment);
    }
    let line = Line {
        cars: vec![1],
        max: 3,
        confidence: Confidence::Confirmed,
    };
    curated.lines.insert("E".into(), line);
    let garages = &curated.garages;
    let find = |id: &str| Some(GarageIx(garages.iter().position(|g| g.id == id)? as u16));
    let observed = &mut curated.observed;
    observed.read_garages(toml::from_str(GARAGES).unwrap(), find);
    observed.read_trains(toml::from_str(TRAINS).unwrap());
    Schedule::new(net, curated)
}

#[test]
fn garages_fall_back_from_the_block_to_the_route() {
    let s = schedule(&[
        ("1 1", ROUTE_1, WEEKDAY, 8),
        ("1 2", ROUTE_1, WEEKDAY, 8),
        ("1 1", ROUTE_1, SATURDAY, 8),
        ("1 1", ROUTE_1, NEXT_RUNBOARD, 8),
        ("2 1", ROUTE_2, WEEKDAY, 8),
    ]);
    let garage = |block| {
        let g = s.curated.garage_for(&s.net, BlockIx(block)).unwrap();
        &*s.curated.garages[g.0 as usize].id
    };
    assert_eq!(garage(0), "boulder");
    assert_eq!(garage(1), "platte");
    assert_eq!(garage(2), "boulder");
    assert_eq!(garage(3), "platte", "labels change between runboards");
    assert_eq!(garage(4), "longmont");
}

#[test]
fn a_route_is_listed_at_every_garage_with_a_block() {
    let s = schedule(&[
        ("1 1", ROUTE_1, WEEKDAY, 8),
        ("1 2", ROUTE_1, WEEKDAY, 8),
        ("2 1", ROUTE_2, WEEKDAY, 8),
    ]);
    let day = s.day(date(2026, 12, 16));
    let routes = |id| day.routes(s.curated.garage(id));
    let route_1 = RouteIx(ROUTE_1 as _);
    assert_eq!(routes("boulder"), [route_1]);
    assert_eq!(routes("platte"), [route_1]);
    assert_eq!(routes("longmont"), [RouteIx(ROUTE_2 as _)]);
}

#[test]
fn train_lengths_come_from_the_latest_period() {
    let s = schedule(&[
        ("E 1", E_LINE, WEEKDAY, 10),
        ("E 2", E_LINE, WEEKDAY, 16),
        ("E 3", E_LINE, WEEKDAY, 23),
    ]);
    let day = s.day(date(2026, 12, 16));
    let cars = |i: usize| day.vehicles[i].equipment.fleet_numbers.len();
    assert_eq!(cars(0), 3, "the line's longest train");
    assert_eq!(cars(1), 2);
    assert_eq!(cars(2), 1, "the usual length at an unobserved time");
}

#[test]
fn delays_fall_back_to_the_nearest_time_and_then_the_mode() {
    let s = schedule(&[]);
    let median = |route: usize, direction, day, hour| {
        let time = ServiceTime::hms(hour, 0, 0);
        s.typical_delay(RouteIx(route as _), direction, day, time)
            .median()
    };
    assert_eq!(median(ROUTE_1, 0, DayType::Weekday, 7), 12.0);
    assert_eq!(median(ROUTE_1, 0, DayType::Weekday, 5), 12.0);
    assert_eq!(median(ROUTE_1, 0, DayType::Weekday, 25), 22.0);
    assert_eq!(median(ROUTE_1, 1, DayType::Weekday, 7), 2.0);
    assert_eq!(median(ROUTE_1, 0, DayType::Sunday, 7), 2.0);
    assert_eq!(median(E_LINE, 0, DayType::Weekday, 7), 7.0);
}
