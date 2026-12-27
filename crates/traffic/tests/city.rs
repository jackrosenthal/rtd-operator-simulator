//! Long runs in real places.  Each needs the built packs, and passes without
//! them.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, OnceLock};

use glam::{DVec2, DVec3};
use rtd_core::{geo, pack};
use rtd_schedule::{Schedule, along};
use rtd_traffic::{
    Activity, Config, DT, Gait, Kind, Player, PlayerKind, RailAspect, Rect, Traffic, Vehicle,
    VehicleId, Weather,
};
use rtd_world::{RoadPath, StreamConfig, World};

struct Place {
    lat: f64,
    lon: f64,
    /// Hours.
    time: f64,
    minutes: f64,
}

fn data() -> Option<&'static (World, Arc<Schedule>)> {
    static DATA: OnceLock<Option<(World, Arc<Schedule>)>> = OnceLock::new();
    DATA.get_or_init(|| {
        let dir = pack::data_dir();
        if !dir.join("pack/roads.bin").exists() {
            eprintln!("skipped: no packs in {}", dir.display());
            return None;
        }
        let world = World::load(&dir, StreamConfig::default()).unwrap();
        Some((world, Schedule::load(&dir).unwrap()))
    })
    .as_ref()
}

fn overlap(a: &Vehicle, b: &Vehicle) -> f64 {
    let pairs = a
        .sections
        .iter()
        .flat_map(|x| b.sections.iter().map(move |y| (x, y)));
    pairs
        .filter(|(x, y)| (x.pose.position.z - y.pose.position.z).abs() < 3.0)
        .map(|(x, y)| x.rect().overlap(&y.rect()))
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Runs a place, and checks what must always hold.
fn run(p: Place, mut check: impl FnMut(&Traffic)) {
    let Some((world, schedule)) = data() else {
        return;
    };
    let day = Arc::new(schedule.day("2026-10-14".parse().unwrap()));
    let mut traffic = Traffic::new(world, day, Config::default());
    let player = Player::observer(geo::project(p.lat, p.lon).extend(1600.0));
    let mut touching: HashMap<(VehicleId, VehicleId), f64> = HashMap::new();
    let mut still: HashMap<VehicleId, f64> = HashMap::new();
    let mut worst: Vec<String> = Vec::new();
    let mut stuck = 0;
    let mut seen = HashSet::new();
    let mut struck = 0;
    let start = p.time * 3600.0;
    for tick in 0..(p.minutes * 60.0 / DT) as usize {
        let time = start + tick as f64 * DT;
        traffic.step(world, time, &Weather::default(), &player);
        check(&traffic);
        let all = traffic.vehicles();
        if tick % 10 != 0 {
            continue;
        }
        for w in traffic.walkers() {
            let feet = Rect {
                center: w.position.truncate(),
                axis: DVec2::X,
                half: DVec2::splat(0.2),
            };
            let near = |v: &&Vehicle| {
                let gap = v.front() - w.position;
                gap.length() < 35.0 && gap.z.abs() < 2.5
            };
            let hit = all.iter().filter(near).find(|v| {
                let mut sections = v.sections.iter();
                v.presence >= 1.0 && sections.any(|s| s.rect().overlap(&feet) > 0.1)
            });
            if let Some(v) = hit.filter(|_| w.presence >= 1.0)
                && seen.insert(w.id)
            {
                // The packs hold ways which share the pavement, so only people
                // who cross a street count, and brushing the side of a car which
                // crawls in a queue does not.
                let ahead = v.heading().dot((w.position - v.front()).truncate()) > -1.5;
                let hits = v.speed > if ahead { 1.0 } else { 2.5 }
                    && matches!(w.gait, Gait::Crossing { .. });
                let text = format!(
                    "{:.0} s: {} {:?} {:?} {:?} {:?} touches {} at {}: {}",
                    time - start,
                    if hits { "HIT" } else { "" },
                    w.id,
                    w.kind,
                    w.with,
                    w.gait,
                    describe(v),
                    place(v),
                    traffic.explain(v.id).unwrap_or_default()
                );
                worst.push(text);
                if hits {
                    struck += 1;
                }
            }
        }
        for (i, a) in all.iter().enumerate() {
            if a.presence < 1.0 {
                continue;
            }
            let idle = matches!(a.activity, Activity::Driving) && a.speed < 0.1;
            let s = still.entry(a.id).or_default();
            *s = if idle { *s + 1.0 } else { 0.0 };
            if *s == 240.0 {
                stuck += 1;
                worst.push(format!(
                    "{} at {} stands since 4 minutes: {}",
                    describe(a),
                    place(a),
                    traffic.explain(a.id).unwrap_or_default()
                ));
            }
            for b in &all[..i] {
                if b.presence < 1.0 || a.front().distance(b.front()) > 60.0 {
                    continue;
                }
                // The packs put both directions of commuter rail on one track.
                let trains = a.kind == Kind::Train && b.kind == Kind::Train;
                if trains && a.heading().dot(b.heading()) < 0.0 {
                    continue;
                }
                let depth = overlap(a, b);
                if depth > 0.5 {
                    let seen = touching.entry((a.id, b.id)).or_default();
                    if *seen == 0.0 {
                        worst.push(format!(
                            "{:.0} s: {} and {} overlap by {depth:.2} m at {}: {}; {}",
                            time - start,
                            describe(a),
                            describe(b),
                            place(a),
                            traffic.explain(a.id).unwrap_or_default(),
                            traffic.explain(b.id).unwrap_or_default()
                        ));
                    }
                    *seen += 1.0;
                }
            }
        }
    }
    for w in &worst {
        println!("{w}");
    }
    println!(
        "{} pairs touched; {} vehicles at the end",
        touching.len(),
        traffic.vehicles().len()
    );
    println!("{} people touched, {struck} hit", seen.len());
    assert_eq!(struck, 0, "people were hit");
    assert!(touching.is_empty(), "{} pairs overlap", touching.len());
    // A few wait long behind a double-parked truck or a layover bus.
    assert!(stuck <= 4, "{stuck} vehicles are stuck");
}

fn place(v: &Vehicle) -> String {
    let (lat, lon) = geo::unproject(v.front().truncate());
    format!("{lat:.5},{lon:.5}")
}

fn describe(v: &Vehicle) -> String {
    format!(
        "{:?} {} ({:?}, {:.1} m/s{})",
        v.kind,
        v.id.0,
        v.activity,
        v.speed,
        v.service.as_ref().map_or(String::new(), |s| format!(
            ", trip {} stop {}",
            s.trip, s.next_stop
        ))
    )
}

#[test]
fn colfax_and_broadway() {
    run(
        Place {
            lat: 39.74013,
            lon: -104.98754,
            time: 17.0,
            minutes: 12.0,
        },
        |_| {},
    );
}

#[test]
fn union_station() {
    run(
        Place {
            lat: 39.7535,
            lon: -105.0008,
            time: 17.0,
            minutes: 12.0,
        },
        |_| {},
    );
}

/// Buses of another operator serve stops at the station, too.
#[test]
fn boulder() {
    let mut served = HashSet::new();
    run(
        Place {
            lat: 40.0168,
            lon: -105.2767,
            time: 8.5,
            minutes: 12.0,
        },
        |t| {
            let boarding = |v: &&Vehicle| v.activity == Activity::Boarding;
            for v in t.vehicles().iter().filter(boarding) {
                if let Some(o) = v.visitor.as_ref().filter(|o| o.operator == "flex") {
                    served.insert((v.id, o.next_stop.clone()));
                }
            }
        },
    );
    if data().is_some() {
        println!("{served:?}");
        assert!(!served.is_empty(), "the FLEX missed the station");
    }
}

/// Buses never leave early, and traffic holds them up only a little.  Some come
/// into view late already, as in reality.
#[test]
fn buses_keep_their_schedule() {
    let mut serving: HashMap<VehicleId, (f64, usize)> = HashMap::new();
    let mut entered: HashMap<VehicleId, f64> = HashMap::new();
    let (mut late, mut gained) = (Vec::new(), Vec::new());
    run(
        Place {
            lat: 39.7401,
            lon: -104.9630,
            time: 12.0,
            minutes: 25.0,
        },
        |t| {
            for v in t.vehicles() {
                let Some(s) = v.service.as_ref().filter(|s| s.on_trip) else {
                    continue;
                };
                if v.kind != Kind::Bus {
                    continue;
                }
                let before = *entered.entry(v.id).or_insert(s.late);
                if v.activity == Activity::Boarding {
                    serving.insert(v.id, (s.late, s.next_stop));
                } else if let Some((l, _)) = serving.remove(&v.id) {
                    late.push(l);
                    gained.push(l - before);
                }
            }
        },
    );
    if data().is_some() {
        let at = |values: &mut Vec<f64>, q: f64| {
            values.sort_unstable_by(f64::total_cmp);
            values[((values.len() - 1) as f64 * q) as usize]
        };
        let early = at(&mut late, 0.1);
        let [half, most] = [0.5, 0.9].map(|q| at(&mut gained, q));
        println!(
            "{} stops: 10% {early:.0} s; gained: half {half:.0} s, 90% {most:.0} s",
            late.len()
        );
        assert!(late.len() > 25);
        assert!(early > -90.0 && half < 60.0 && most < 200.0);
    }
}

/// Gates are down, and have been for a while, before a train arrives.
#[test]
fn gates_close_before_trains() {
    let near = |r: &Rect, p: DVec3| r.contains(p.truncate(), 3.0);
    let mut passes = 0;
    let mut late = Vec::new();
    let mut inside = false;
    // Dahlia Street on the A Line.
    run(
        Place {
            lat: 39.776008,
            lon: -104.931718,
            time: 8.0,
            minutes: 25.0,
        },
        |t| {
            let Some(c) = t.crossings().iter().min_by(|a, b| {
                let gap = |c: &rtd_traffic::Crossing| {
                    let (lat, lon) = geo::unproject(c.position.truncate());
                    (lat - 39.776008).abs() + (lon + 104.931718).abs()
                };
                gap(a).total_cmp(&gap(b))
            }) else {
                return;
            };
            let there = t
                .vehicles()
                .iter()
                .filter(|v| v.kind == Kind::Train)
                .flat_map(|v| &v.sections)
                .any(|s| near(&s.rect(), c.position));
            if there && !inside {
                passes += 1;
                if c.gates < 1.0 || c.since < 20.0 {
                    late.push((c.gates, c.since));
                }
            }
            inside = there;
        },
    );
    if data().is_some() {
        assert!(passes >= 2, "only {passes} trains came");
        assert!(late.is_empty(), "gates were late: {late:?}");
    }
}

#[test]
fn turns_wait_for_trains_which_cross_an_intersection() {
    // The R Line at Sable Boulevard and Ellsworth Avenue, where the tracks
    // cross in a curve, inside the intersection.
    run(
        Place {
            lat: 39.71656,
            lon: -104.81947,
            time: 17.0,
            minutes: 9.0,
        },
        |_| {},
    );
}

#[test]
fn trains_lay_over_clear_of_through_tracks() {
    // Lincoln Station, where the first R Line trip starts at 4:52, 17 minutes
    // after the train comes in.
    let place = Place {
        lat: 39.545700,
        lon: -104.869700,
        time: 4.65,
        minutes: 6.0,
    };
    let mut held = false;
    run(place, |t| {
        for v in t.vehicles() {
            if v.kind == Kind::Train && v.activity == Activity::Layover {
                let mut sections = v.sections.iter();
                let south = |p: DVec3| geo::unproject(p.truncate()).0 < 39.5453;
                assert!(
                    sections.all(|s| south(s.pose.position)),
                    "{}",
                    self::place(v)
                );
                held = true;
            }
        }
    });
    assert!(held || data().is_none());
}

#[test]
fn parked_cars_leave_room_for_trains() {
    // Welton Street at 30th & Downing, where the L Line runs beside the curb.
    let place = Place {
        lat: 39.7583,
        lon: -104.9729,
        time: 13.3,
        minutes: 20.0,
    };
    let mut still: HashMap<VehicleId, f64> = HashMap::new();
    run(place, |t| {
        for v in t.vehicles().iter().filter(|v| v.kind == Kind::Train) {
            let stands = v.speed < 0.05 && v.activity == Activity::Driving;
            let long = still.entry(v.id).or_default();
            *long = if stands { *long + DT } else { 0.0 };
            assert!(*long < 400.0, "a train is held at {}", self::place(v));
        }
    });
}

#[test]
fn main_roads_have_parked_cars_only_where_people_park() {
    // Cars beside a road in the direction `along`, and not in its side streets.
    let parked = |lat, lon, along: DVec2| {
        let middle = geo::project(lat, lon);
        let place = Place {
            lat,
            lon,
            time: 13.0,
            minutes: 0.2,
        };
        let mut most = 0;
        run(place, |t| {
            let beside = |v: &&Vehicle| {
                let off = (v.front().truncate() - middle).perp_dot(along).abs();
                v.activity == Activity::Parked && off < 15.0
            };
            most = most.max(t.vehicles().iter().filter(beside).count());
        });
        most
    };
    if data().is_none() {
        return;
    }
    // The shoulder of SH 42 north of Baseline Road, and Colfax at Dayton Street.
    assert_eq!(parked(40.0095, -105.1311, DVec2::Y), 0);
    assert!(parked(39.7401, -104.8700, DVec2::X) > 0);
    // East 12th Avenue, where buses barely pass the parked cars.
    assert!(parked(39.7351, -104.9768, DVec2::X) > 0);
}

#[test]
fn trains_pass_a_player_who_rests_at_a_terminal() {
    let Some((world, schedule)) = data() else {
        return;
    };
    let day = Arc::new(schedule.day("2026-10-14".parse().unwrap()));
    // L Line trips which leave 30th & Downing around noon, past one switch and
    // along single track.
    let mut trips: Vec<_> = (day.ids())
        .flat_map(|v| (0..day.vehicle(v).trips.len()).map(move |k| (v, k)))
        .filter(|&(v, k)| {
            let pattern = day.timeline(v, k).pattern;
            let stop = &schedule.net.stops[pattern.stops[0].stop.ix()];
            schedule.net.routes[pattern.route.ix()].short_name == "L"
                && stop.name.contains("Downing")
                && (12..14).contains(&(day.timeline(v, k).start().0 / 3600))
        })
        .collect();
    trips.sort_by_key(|&(v, k)| day.timeline(v, k).start());
    let start = |i: usize| day.timeline(trips[i].0, trips[i].1).start().0 as f64;
    // The player rests at the platform for the second trip.
    let line = day.timeline(trips[1].0, trips[1].1);
    let dist = f64::from(line.pattern.stops[0].dist);
    let (front, _) = along(&schedule.net.shapes[line.pattern.shape.ix()], dist);
    let player = Player {
        kind: PlayerKind::Train,
        trip: Some(trips[1]),
        dist: Some(dist),
        ..Player::observer(front)
    };
    let watch = |from: f64, seconds: f64, see: &mut dyn FnMut(&Traffic, f64)| {
        let mut traffic = Traffic::new(world, day.clone(), Config::default());
        for tick in 0..(seconds / DT) as usize {
            let time = from + tick as f64 * DT;
            traffic.step(world, time, &Weather::default(), &player);
            see(&traffic, time);
        }
    };
    let trains = |t: &Traffic| -> Vec<_> {
        let trains = t.vehicles().iter().filter(|v| v.kind == Kind::Train);
        let gap = |v: &Vehicle| v.front().distance(front);
        trains
            .map(|v| (v.service.as_ref().map(|s| s.vehicle), gap(v)))
            .collect()
    };
    let mut away: f64 = 0.0;
    watch(start(0) - 60.0, 300.0, &mut |t, _| {
        let first = trains(t).into_iter().find(|v| v.0 == Some(trips[0].0));
        away = away.max(first.map_or(0.0, |v| v.1));
    });
    assert!(away > 400.0, "the train ahead came only {away:.0} m far");
    // The next train comes in on the other track just before the player leaves,
    // and must not keep the single track.
    let (mut near, mut clear) = (f64::INFINITY, false);
    // Seconds for which cars wait at the crossing ahead without a train on it.
    let (mut shut, mut longest) = (0.0, 0.0_f64);
    watch(start(1) - 420.0, 660.0, &mut |t, time| {
        near = trains(t).iter().fold(near, |n, v| n.min(v.1));
        let aspect = t.rail_signal_ahead().map(|s| s.aspect);
        let soon = time > start(1) && time < start(1) + 60.0;
        clear |= soon && aspect.is_some_and(|a| a != RailAspect::Stop);
        let (_, crossing) = t.crossing_ahead().expect("a crossing past the platform");
        let wait = crossing.active && !crossing.occupied;
        shut = if wait { shut + DT } else { 0.0 };
        longest = longest.max(shut);
    });
    assert!(near < 150.0, "no train came in");
    assert!(clear, "the player's signal stayed red");
    assert!(
        (20.0..100.0).contains(&longest),
        "cars waited {longest:.0} s"
    );
}

#[test]
fn no_train_appears_on_single_track_which_the_player_has() {
    let Some((world, schedule)) = data() else {
        return;
    };
    let day = Arc::new(schedule.day("2026-10-14".parse().unwrap()));
    // The N Line at 48th & Brighton, where single track begins to the north.
    let calls: Vec<_> = (day.ids())
        .flat_map(|v| (0..day.vehicle(v).trips.len()).map(move |k| (v, k)))
        .filter_map(|(v, k)| {
            let line = day.timeline(v, k);
            let stops = &line.pattern.stops;
            let name = |s: usize| &schedule.net.stops[stops[s].stop.ix()].name;
            let here = (0..stops.len()).find(|&s| name(s).starts_with("48th & Brighton"))?;
            let north = name(0).starts_with("Union Station");
            let n = schedule.net.routes[line.pattern.route.ix()].short_name == "N";
            let noon = (12..15).contains(&(line.start().0 / 3600));
            (n && noon).then(|| (v, k, here, north, line.departure(here).0 as f64))
        })
        .collect();
    let (north, south): (Vec<_>, Vec<_>) = calls.into_iter().partition(|c| c.3);
    assert!(!north.is_empty() && !south.is_empty());
    for &(v, k, here, _, leaves) in &north {
        let line = day.timeline(v, k);
        let dist = f64::from(line.pattern.stops[here].dist) + 50.0;
        let (front, _) = along(&schedule.net.shapes[line.pattern.shape.ix()], dist);
        let player = Player {
            kind: PlayerKind::Train,
            trip: Some((v, k)),
            dist: Some(dist),
            ..Player::observer(front)
        };
        let gap = |c: &&(_, _, _, _, f64)| (c.4 - leaves).abs();
        let next = south.iter().min_by(|a, b| gap(a).total_cmp(&gap(b)));
        let from = next.unwrap().4 - 300.0;
        let mut traffic = Traffic::new(world, day.clone(), Config::default());
        let mut clear = false;
        for tick in 0..(600.0 / DT) as usize {
            let time = from + tick as f64 * DT;
            traffic.step(world, time, &Weather::default(), &player);
            let aspect = traffic.rail_signal_ahead().map(|s| s.aspect);
            let stop = aspect == Some(RailAspect::Stop);
            assert!(!(clear && stop), "the signal fell to red at {time:.0}");
            clear |= aspect.is_some() && !stop;
        }
    }
}

#[test]
fn turning_cars_keep_clear_of_a_standing_bus() {
    let Some((world, schedule)) = data() else {
        return;
    };
    let day = Arc::new(schedule.day("2026-10-14".parse().unwrap()));
    let net = &schedule.net;
    let route = net.routes.iter().position(|r| r.short_name == "15");
    let route = route.expect("route 15 runs on Colfax");
    // Westbound stops past Colorado Boulevard and Quebec Street.
    let corners = [(39.7402, -104.9407), (39.7404, -104.9033)];
    let mut close = Vec::new();
    for (k, corner) in corners.into_iter().enumerate() {
        let corner = geo::project(corner.0, corner.1);
        let path = net
            .patterns
            .iter()
            .filter(|p| p.route.ix() == route)
            .map(|p| RoadPath::from_shape(&world.roads, &net.shapes[p.shape.ix()]))
            .min_by(|a, b| {
                let gap = |p: &RoadPath| p.at(p.project(corner, 0.0..p.length()).0).0;
                let gap = |p: &RoadPath| gap(p).truncate().distance(corner);
                gap(a).total_cmp(&gap(b))
            })
            .unwrap();
        let middle = path.project(corner, 0.0..path.length()).0;
        for clear in [6.0, 10.0, 15.0] {
            let (front, _) = path.at(middle + clear + 12.2);
            let (rear, _) = path.at(middle + clear);
            let axis = (front - rear).truncate().normalize();
            let bus = Rect {
                center: front.truncate() - axis * 6.1,
                axis,
                half: DVec2::new(6.1, 1.3),
            };
            let player = Player {
                kind: PlayerKind::Bus,
                sections: vec![bus],
                doors_open: true,
                ..Player::observer(front)
            };
            let config = Config {
                seed: k as u64,
                ..Config::default()
            };
            let mut traffic = Traffic::new(world, day.clone(), config);
            for tick in 0..(150.0 / DT) as usize {
                let time = 17.0 * 3600.0 + tick as f64 * DT;
                traffic.step(world, time, &Weather::default(), &player);
                for v in traffic.vehicles() {
                    let depth = v.sections.iter().map(|s| s.rect().overlap(&bus));
                    let depth = depth.fold(f64::NEG_INFINITY, f64::max);
                    if depth > -0.1 && v.presence >= 1.0 {
                        close.push((
                            v.id,
                            format!(
                                "{k} {clear} {:.1} s: {} is {:.2} m from the bus: {}",
                                tick as f64 * DT,
                                describe(v),
                                -depth,
                                traffic.explain(v.id).unwrap_or_default()
                            ),
                        ));
                    }
                }
            }
        }
    }
    close.dedup_by_key(|c| c.0);
    for c in &close {
        println!("{}", c.1);
    }
    assert!(close.is_empty(), "{} vehicles came too close", close.len());
}
