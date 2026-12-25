use std::sync::Arc;

use jiff::civil::date;
use rtd_core::assets;
use rtd_core::network::*;
use rtd_core::time::ServiceTime;
use rtd_schedule::{Curated, DayType, LegKind, Schedule, calendar};

const WK: ServiceIx = ServiceIx(0);
const SU: ServiceIx = ServiceIx(1);
/// Weekdays of the next runboard, which starts before `WK` ends.
const WK_NEXT: ServiceIx = ServiceIx(2);

fn service(id: &str, weekdays: [u8; 7], start_date: u32, end_date: u32) -> Service {
    Service {
        id: id.into(),
        weekdays: weekdays.map(|d| d == 1),
        start_date,
        end_date,
        added: vec![],
        removed: vec![],
    }
}

/// One route between two stops 6 km apart, with a timepoint halfway.  Trips
/// alternate directions, and take 10 minutes, with a minute at the middle stop.
fn schedule(trips: &[(ServiceIx, usize, ServiceTime)]) -> Arc<Schedule> {
    schedule_with(trips, Curated::default())
}

fn schedule_with(trips: &[(ServiceIx, usize, ServiceTime)], curated: Curated) -> Arc<Schedule> {
    let weekday = [1, 1, 1, 1, 1, 0, 0];
    let mut net = Network {
        services: vec![
            service("WK", weekday, 20261201, 20270108),
            service("SU", [0, 0, 0, 0, 0, 0, 1], 20261201, 20270108),
            service("WK2", weekday, 20270104, 20270301),
        ],
        ..Default::default()
    };
    net.services[0].removed.push(20261225);
    net.services[1].added.push(20261225);
    net.routes.push(Route {
        id: "15".into(),
        short_name: "15".into(),
        long_name: "East Colfax".into(),
        mode: Mode::Bus,
        color: [0; 3],
        text_color: [255; 3],
    });
    for x in [0.0, 3000.0, 6000.0] {
        net.stops.push(Stop {
            id: format!("{x}"),
            name: format!("Stop {x}"),
            desc: String::new(),
            pos: [x, 0.0, 0.0],
            gate: None,
            parent: None,
            is_station: false,
            wheelchair: true,
        });
    }
    for (direction, ends, stops) in [(0, [0.0, 6000.0], [0, 1, 2]), (1, [6000.0, 0.0], [2, 1, 0])] {
        net.shapes.push(Shape {
            id: direction.to_string(),
            path: ends.map(|x| [x, 0.0, 0.0]).to_vec(),
            dist: vec![0.0, 6000.0],
            legs: vec![],
            swings: vec![],
        });
        let stop = |i: usize| PatternStop {
            stop: StopIx(stops[i]),
            dist: i as f32 * 3000.0,
            timepoint: true,
            pickup: true,
            drop_off: true,
        };
        net.patterns.push(Pattern {
            route: RouteIx(0),
            direction,
            headsign: format!("Direction {direction}"),
            shape: ShapeIx(direction as u32),
            stops: (0..3).map(stop).collect(),
        });
    }
    net.timings
        .push(Timing(vec![(0, 0), (270, 330), (600, 600)]));
    for (i, &(service, block, start)) in trips.iter().enumerate() {
        net.trips.push(Trip {
            id: format!("t{i}"),
            pattern: PatternIx(i as u32 % 2),
            timing: TimingIx(0),
            start,
            service,
            block: BlockIx(block as u32),
        });
        while net.blocks.len() <= block {
            net.blocks.push(Block {
                label: format!("15 {}", net.blocks.len()),
                services: vec![],
                trips: vec![],
            });
        }
        net.blocks[block].trips.push(TripIx(i as u32));
    }
    Schedule::new(net, curated)
}

#[test]
fn a_holiday_runs_sunday_service() {
    let s = schedule(&[
        (WK, 0, ServiceTime::hms(8, 0, 0)),
        (SU, 1, ServiceTime::hms(9, 0, 0)),
    ]);
    let day = s.day(date(2026, 12, 25));
    assert_eq!(day.day_type, Some(DayType::Sunday));
    assert!(day.holiday);
    assert_eq!(day.vehicles.len(), 1);
    assert_eq!(day.vehicles[0].block, BlockIx(1));
    assert_eq!(
        s.next_date(DayType::Weekday, date(2026, 12, 25)),
        Some(date(2026, 12, 28))
    );
}

#[test]
fn the_newer_runboard_wins_when_both_send_a_vehicle_out() {
    let eight = ServiceTime::hms(8, 0, 0);
    let s = schedule(&[
        (WK, 0, eight),
        (WK, 0, eight + 1200),
        (WK_NEXT, 0, eight + 300),
        (WK_NEXT, 0, eight + 1500),
    ]);
    let trips = |d| s.day(d).vehicles[0].trips.clone();
    assert_eq!(trips(date(2026, 12, 22)), [TripIx(0), TripIx(1)]);
    assert_eq!(trips(date(2027, 1, 5)), [TripIx(2), TripIx(3)]);
}

#[test]
fn a_trip_after_midnight_continues_into_the_next_date() {
    let s = schedule(&[
        (WK, 0, ServiceTime::hms(23, 45, 0)),
        (WK, 0, ServiceTime::hms(24, 10, 0)),
    ]);
    let place = |day: &rtd_schedule::Day, t| day.place(day.active(t).next().unwrap(), t).unwrap();
    // Saturday has no service, except the end of Friday's.
    let saturday = s.day(date(2026, 12, 19));
    assert_eq!(saturday.vehicles.len(), 1);
    let p = place(&saturday, 900.0);
    assert_eq!(p.leg, LegKind::Trip(1));
    let friday = s.day(date(2026, 12, 18));
    assert_eq!(place(&friday, 87_300.0).pos, p.pos);
    let last = saturday.calls_at(StopIx(0)).last().unwrap();
    assert_eq!(last.arrival, ServiceTime(1200));
}

#[test]
fn service_days_stretch_when_clocks_change() {
    assert_eq!(calendar::service_day_length(date(2026, 10, 30)), 86_400);
    assert_eq!(calendar::service_day_length(date(2026, 10, 31)), 90_000);
}

#[test]
fn placement_passes_every_stop_on_time() {
    let start = ServiceTime::hms(8, 0, 0);
    let s = schedule(&[(WK, 0, start), (WK, 0, start + 1800)]);
    let day = s.day(date(2026, 12, 22));
    let v = day.ids().next().unwrap();
    let at = |t: i32| day.place(v, (start.0 + t) as f64).unwrap();
    assert!(at(0).pos.x < 1.0);
    assert_eq!((at(270).pos.x, at(329).pos.x), (3000.0, 3000.0));
    assert!(at(300).at_stop && !at(100).at_stop);
    assert_eq!(at(600).pos.x, 6000.0);
    let x: Vec<f64> = (0..600).map(|t| at(t).pos.x).collect();
    assert!(x.windows(2).all(|w| w[1] >= w[0]));
    // The vehicle turns around during the layover.
    assert_eq!(at(1700).leg, LegKind::Layover(1));
    assert!((at(1700).heading.abs() - std::f64::consts::PI).abs() < 1e-6);
}

#[test]
fn near_agrees_with_every_vehicle() {
    let trips: Vec<_> = (0..60)
        .map(|i| (WK, i / 6, ServiceTime::hms(8, i as i32 % 6 * 15, i as i32)))
        .collect();
    let s = schedule(&trips);
    let day = s.day(date(2026, 12, 22));
    let center = glam::DVec3::new(2000.0, 0.0, 0.0);
    let mut out = Vec::new();
    for t in (28_000..35_000).step_by(37) {
        day.near(center, 700.0, t as f64, &mut out);
        let mut found: Vec<_> = out.iter().map(|p| p.vehicle).collect();
        found.sort();
        let all = day.ids().filter(|&v| {
            day.place(v, t as f64)
                .is_some_and(|p| p.pos.distance(center) <= 700.0)
        });
        assert_eq!(found, all.collect::<Vec<_>>(), "at {t}");
    }
}

#[test]
fn deviation_is_negative_when_early() {
    let start = ServiceTime::hms(8, 0, 0);
    let s = schedule(&[(WK, 0, start)]);
    let day = s.day(date(2026, 12, 22));
    let line = day.timeline(day.ids().next().unwrap(), 0);
    let at = |dist, t: i32| line.deviation(dist, (start.0 + t) as f64);
    assert_eq!(at(1500.0, 135), 0.0);
    assert_eq!(at(1500.0, 75), -60.0);
    assert_eq!(at(3000.0, 200), -70.0);
    // Waiting for the departure is on time.
    assert_eq!(at(3000.0, 300), 0.0);
    assert_eq!(at(3000.0, 390), 60.0);
    assert_eq!(line.next_timepoint(3001.0), Some(2));
}

#[test]
fn long_blocks_divide_into_legal_work() {
    let trips: Vec<_> = (0..40)
        .map(|i| (WK, 0, ServiceTime::hms(5, 0, 0) + i * 1800))
        .collect();
    let s = schedule(&trips);
    let day = s.day(date(2026, 12, 22));
    let pieces = day.pieces(day.ids().next().unwrap());
    assert!(pieces.len() > 1);
    assert!(pieces.iter().all(|p| p.end - p.start <= 10 * 3600));
    assert_eq!(pieces[0].trips.start, 0);
    assert_eq!(pieces[pieces.len() - 1].trips.end, 40);
    assert!(
        pieces
            .windows(2)
            .all(|w| w[0].trips.end == w[1].trips.start)
    );
}

#[test]
fn a_vehicle_works_one_block_at_a_time() {
    let trips: Vec<_> = (0..90)
        .map(|i| {
            // The last trips end after the next date's first trips begin.
            let hour = [3, 12, 27][i % 3];
            (WK, i, ServiceTime::hms(hour, i as i32 % 20, 0))
        })
        .collect();
    let s = schedule_with(&trips, Curated::load().unwrap());
    let fleet: toml::Table = assets::load("service/fleet_garages.toml").unwrap();
    let parked: Vec<u32> = ["idle", "retired"]
        .iter()
        .flat_map(|k| fleet[*k].as_array().unwrap())
        .flat_map(|row| row["numbers"].as_array().unwrap())
        .flat_map(|range| {
            let range = range.as_str().unwrap();
            let (a, b) = range.split_once('-').unwrap_or((range, range));
            a.parse::<u32>().unwrap()..=b.parse().unwrap()
        })
        .collect();
    // Each day also holds the last returns of the date before.
    for d in [date(2026, 12, 16), date(2026, 12, 17), date(2027, 1, 1)] {
        let day = s.day(d);
        let mut work: Vec<_> = day
            .vehicles
            .iter()
            .flat_map(|v| {
                let number = v.equipment.fleet_numbers.iter();
                number.map(|&n| (n, v.pull_out(), v.pull_in()))
            })
            .collect();
        work.sort();
        assert!(work.len() > 90, "{d}: {} vehicles", work.len());
        assert!(work.iter().all(|w| !parked.contains(&w.0)));
        for w in work.windows(2) {
            assert!(w[0].0 != w[1].0 || w[0].2 <= w[1].1, "{d}: {w:?}");
        }
    }
}
