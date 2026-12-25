//! SeniorShopper trips, which RTD's timetable feed leaves out, added to the
//! schedule.  `docs/research/senior-shopper.md` describes the service, and
//! `assets/service/senior_shopper.toml` lists the trips.

use std::hash::{Hash, Hasher};
use std::path::Path;

use anyhow::{Context, Result, ensure};
use glam::{DVec2, DVec3, Vec3};
use jiff::Span;
use jiff::civil::{Date, Weekday};
use rayon::prelude::*;
use rtd_core::network::*;
use rtd_core::time::ServiceTime;
use rtd_core::{assets, files, geo, pack};
use rtd_passengers::SHOPPER;
use rtd_schedule::curated::Assignment;
use rtd_schedule::{Confidence, Curated, DayType, calendar};
use rtd_world::{Driver, RoadPath, StreamConfig, World};
use rustc_hash::FxHasher;
use serde::{Deserialize, Serialize};

const TABLE: &str = "service/senior_shopper.toml";
/// Bump when the same table and roads give other ways.
const VERSION: u32 = 14;
/// Meters between the lane's center and a stop: the least leaves the bus clear
/// of whoever waits, and the most is how far a bus pulls over.
const ASIDE: (f64, f64) = (1.95, 4.5);
/// Meters of line before the first stop.
const RUN_IN: f32 = 20.0;

#[derive(Deserialize)]
struct Table {
    garage: String,
    vehicles: Vec<String>,
    alternates: Vec<String>,
    place: Vec<Place>,
    work: Vec<Work>,
}

#[derive(Deserialize)]
struct Place {
    id: String,
    name: String,
    at: [f64; 2],
    /// Points of the streets which the bus passes on the way there.
    #[serde(default)]
    by: Vec<[f64; 2]>,
    #[cfg(test)]
    building: [f64; 2],
}

/// One bus's trips on a morning.
#[derive(Deserialize)]
struct Work {
    day: Day,
    /// Weeks of the month, from 1.  Every week when absent.
    #[serde(default)]
    weeks: Vec<i8>,
    trips: Vec<Run>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Day {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
}

/// Places with times, e.g., `cathedral-plaza 9:00`.
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Run {
    Out(Vec<String>),
    Home(Vec<String>),
}

/// The line of a trip.
#[derive(Serialize, Deserialize)]
struct Way {
    path: Vec<[f32; 3]>,
    dist: Vec<f32>,
    legs: Vec<PathLeg>,
    /// Of each stop, along the path.
    along: Vec<f32>,
    /// Beside the curb.
    stops: Vec<[f32; 3]>,
}

impl Way {
    /// Begins the line before the first stop, since a bus takes up the trip on
    /// the way there.
    fn run_in(&mut self) {
        let [from, to] = [self.path[0], self.path[1]].map(Vec3::from);
        let ahead = (to - from).truncate().normalize_or_zero();
        let start = from - (ahead * RUN_IN).extend(0.0);
        self.dist.iter_mut().for_each(|d| *d += RUN_IN);
        self.along.iter_mut().for_each(|d| *d += RUN_IN);
        for l in &mut self.legs {
            (l.start, l.end) = (l.start + RUN_IN, l.end + RUN_IN);
        }
        if let Some(l) = self.legs.first_mut() {
            l.start = 0.0;
        }
        self.path.insert(0, start.to_array());
        self.dist.insert(0, 0.0);
    }
}

impl Run {
    fn calls(&self) -> &[String] {
        let (Self::Out(calls) | Self::Home(calls)) = self;
        calls
    }
}

impl Work {
    fn runs_on(&self, date: Date) -> bool {
        let week = (date.day() - 1) / 7 + 1;
        let day = match self.day {
            Day::Monday => Weekday::Monday,
            Day::Tuesday => Weekday::Tuesday,
            Day::Wednesday => Weekday::Wednesday,
            Day::Thursday => Weekday::Thursday,
            Day::Friday => Weekday::Friday,
        };
        date.weekday() == day && (self.weeks.is_empty() || self.weeks.contains(&week))
    }
}

impl Table {
    /// Position in `place`, and the time.
    fn call(&self, text: &str) -> Result<(usize, ServiceTime)> {
        let bad = || format!("a known place and a time instead of `{text}`");
        let (id, clock) = text.split_once(' ').with_context(bad)?;
        let (h, m) = clock.split_once(':').with_context(bad)?;
        let place = self.place.iter().position(|p| p.id == id);
        Ok((
            place.with_context(bad)?,
            ServiceTime::hms(h.parse()?, m.parse()?, 0),
        ))
    }
}

/// Adds the trips to the schedule.  Without roads, adds nothing.
pub fn join(dir: &Path, net: &mut Network, curated: &mut Curated) -> Result<()> {
    let text = assets::text(TABLE)?;
    let table: Table = toml::from_str(&text).with_context(|| format!("parsing {TABLE}"))?;
    let roads = files::stamp(&dir.join("pack/roads.bin")).context("no roads")?;
    let mut key = FxHasher::default();
    (VERSION, &text, roads).hash(&mut key);
    let key = key.finish();
    let cache = rtd_render::cache_dir().join("shopper.bin");
    let ways = match pack::load::<(u64, Vec<Vec<Way>>)>(&cache) {
        Ok((of, ways)) if of == key => ways,
        _ => {
            let world = World::load(dir, StreamConfig::default())?;
            let ways = lay(&table, &world);
            if let Err(e) = pack::save(&cache, &(key, &ways)) {
                tracing::warn!("the SeniorShopper ways were not saved: {e:#}");
            }
            ways
        }
    };
    add(&table, ways, net, curated)
}

/// Computes the ways of every work's trips, none for work which the streets do
/// not allow.
fn lay(table: &Table, world: &World) -> Vec<Vec<Way>> {
    let faced = |[lat, lon]: [f64; 2]| {
        let at = geo::project(lat, lon);
        let at = at.extend(world.horizon_height(at).unwrap_or(0.0));
        let lane = world.lane_for(at, None, Driver::Bus);
        (at, lane.map(|l| l.heading))
    };
    let way = |run: &Run| -> Result<Way> {
        let calls = run.calls();
        let (mut points, mut calling) = (Vec::new(), Vec::new());
        for c in calls {
            let place = &table.place[table.call(c)?.0];
            if !points.is_empty() {
                points.extend(place.by.iter().map(|&p| faced(p)));
            }
            calling.push(points.len());
            points.push(faced(place.at));
        }
        let (path, passed) = world
            .path_past(&points, Driver::Bus)
            .with_context(|| format!("no way along {calls:?}"))?;
        let along: Vec<f64> = calling.iter().map(|&i| passed[i]).collect();
        let mut way = Way {
            path: path.points.iter().map(|p| p.as_vec3().to_array()).collect(),
            dist: path.dist.iter().map(|&d| d as f32).collect(),
            along: along.iter().map(|&d| d as f32).collect(),
            stops: along
                .iter()
                .zip(&calling)
                .map(|(&d, &i)| curb(world, &path, d, points[i].0).as_vec3().to_array())
                .collect(),
            legs: path.legs,
        };
        way.run_in();
        Ok(way)
    };
    table
        .work
        .par_iter()
        .map(|w| {
            let ways: Result<_> = w.trips.iter().map(&way).collect();
            ways.unwrap_or_else(|e| {
                tracing::warn!("SeniorShopper: {e:#}");
                Vec::new()
            })
        })
        .collect()
}

/// The edge of the street, right of the path, or `place` where the pavement
/// reaches farther than the lanes, e.g., in front of a store.
fn curb(world: &World, path: &RoadPath, dist: f64, place: DVec3) -> DVec3 {
    let (p, heading) = path.at(dist);
    let right = world
        .lane_for(p, Some(heading), Driver::Bus)
        .map_or(3.0, |hit| {
            let edge = &world.roads.edges[hit.edge.ix()];
            let half = f64::from(edge.width()) / 2.0;
            let lane = f64::from(edge.lane_offset(hit.lane));
            let forward = edge.lanes[hit.lane].forward;
            half - if forward { lane } else { -lane }
        });
    let left = DVec2::from_angle(heading).perp();
    let aside = (p - place).truncate().dot(left);
    p - (left * right.max(aside.clamp(ASIDE.0, ASIDE.1))).extend(0.0)
}

fn add(table: &Table, ways: Vec<Vec<Way>>, net: &mut Network, curated: &mut Curated) -> Result<()> {
    let specs = |ids: &[String]| ids.iter().filter_map(|id| curated.spec(id)).collect();
    let assignment = Assignment {
        garage: curated.garage(&table.garage),
        vehicles: specs(&table.vehicles),
        alternates: specs(&table.alternates),
        confidence: Confidence::Inferred,
    };
    curated.routes.insert(SHOPPER.into(), assignment);
    // The color of RTD's local routes.
    let local = net.routes.iter().find(|r| r.short_name == "15");
    let (color, text_color) = local.map_or(([0, 76, 151], [255; 3]), |r| (r.color, r.text_color));
    let route = RouteIx(net.routes.len() as u32);
    net.routes.push(Route {
        id: SHOPPER.into(),
        short_name: SHOPPER.into(),
        long_name: "SeniorShopper: senior residences and grocery stores".into(),
        mode: Mode::Bus,
        color,
        text_color,
    });
    let weekdays: Vec<Date> = dates(net)
        .filter(|&d| calendar::day_type(net, d) == Some(DayType::Weekday))
        .collect();
    let mut stops: Vec<Option<StopIx>> = vec![None; table.place.len()];
    let mut works = [0; 5];
    for (w, ways) in table.work.iter().zip(ways) {
        let day = w.day as usize;
        works[day] += 1;
        let number = 10 * (day + 1) + works[day];
        if ways.is_empty() {
            continue;
        }
        let added: Vec<u32> = weekdays
            .iter()
            .filter(|d| w.runs_on(**d))
            .map(|d| calendar::ymd(*d))
            .collect();
        let (Some(&start_date), Some(&end_date)) = (added.first(), added.last()) else {
            continue;
        };
        let service = ServiceIx(net.services.len() as u32);
        net.services.push(Service {
            id: format!("{SHOPPER} {number}"),
            weekdays: [false; 7],
            start_date,
            end_date,
            added,
            removed: Vec::new(),
        });
        let block = BlockIx(net.blocks.len() as u32);
        let mut trips = Vec::new();
        for (k, (run, way)) in w.trips.iter().zip(ways).enumerate() {
            let calls = run
                .calls()
                .iter()
                .map(|c| table.call(c))
                .collect::<Result<Vec<_>>>()?;
            ensure!(calls.len() == way.along.len() && calls.len() > 1);
            let last = calls.len() - 1;
            // Stores end the way out, and begin the way home.
            let store = |i: usize| table.place[calls[i].0].id.starts_with("store-");
            let home = matches!(run, Run::Home(_));
            let pattern = PatternIx(net.patterns.len() as u32);
            net.patterns.push(Pattern {
                route,
                direction: home.into(),
                headsign: table.place[calls[last].0].name.clone(),
                shape: ShapeIx(net.shapes.len() as u32),
                stops: calls
                    .iter()
                    .enumerate()
                    .map(|(i, &(place, _))| {
                        let stop = *stops[place].get_or_insert_with(|| {
                            let p = &table.place[place];
                            net.stops.push(Stop {
                                id: format!("{SHOPPER} {}", p.id),
                                name: p.name.clone(),
                                desc: String::new(),
                                pos: way.stops[i],
                                gate: None,
                                parent: None,
                                is_station: false,
                                wheelchair: true,
                            });
                            StopIx(net.stops.len() as u32 - 1)
                        });
                        PatternStop {
                            stop,
                            dist: way.along[i],
                            // RTD's later pickups leave too little time to
                            // hold a bus to them.
                            timepoint: i == 0,
                            pickup: store(i) == home,
                            drop_off: store(i) != home,
                        }
                    })
                    .collect(),
            });
            net.shapes.push(Shape {
                id: format!("{SHOPPER} {number}-{k}"),
                path: way.path,
                dist: way.dist,
                legs: way.legs,
                swings: Vec::new(),
            });
            let start = calls[0].1;
            let timing = TimingIx(net.timings.len() as u32);
            let offsets = calls.iter().map(|(_, t)| (*t - start, *t - start));
            net.timings.push(Timing(offsets.collect()));
            trips.push(TripIx(net.trips.len() as u32));
            net.trips.push(Trip {
                id: format!("{SHOPPER} {number}-{k}"),
                pattern,
                timing,
                start,
                service,
                block,
            });
        }
        net.blocks.push(Block {
            label: format!("{SHOPPER} {number}"),
            services: vec![service],
            trips,
        });
    }
    Ok(())
}

/// Every date of the feed.
fn dates(net: &Network) -> impl Iterator<Item = Date> + use<> {
    let ends = |pick: fn(&Service) -> u32| {
        let days = net.services.iter().map(pick);
        let (a, b) = days.fold((u32::MAX, 0), |(a, b), d| (a.min(d), b.max(d)));
        (calendar::from_ymd(a), calendar::from_ymd(b))
    };
    let (first, last) = (ends(|s| s.start_date).0, ends(|s| s.end_date).1);
    first.into_iter().flat_map(move |d| {
        d.series(Span::new().days(1))
            .take_while(move |d| last.is_some_and(|l| *d <= l))
    })
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use glam::Vec2;
    use rtd_core::world::{RoadClass, RoadGraph};
    use rtd_schedule::Schedule;

    use super::*;

    /// Meters per second between calls, which no bus keeps up in town.
    const HASTY: f32 = 17.0;

    #[test]
    fn every_trip_follows_the_streets_on_time() {
        let dir = pack::data_dir();
        let Ok(mut net) = pack::load::<Network>(&dir.join("pack/network.bin")) else {
            return;
        };
        let (before, blocks) = (net.trips.len(), net.blocks.len());
        let mut curated = Curated::load().unwrap();
        join(&dir, &mut net, &mut curated).unwrap();
        let table: Table = assets::load(TABLE).unwrap();
        assert_eq!(net.blocks.len() - blocks, table.work.len());
        let mut bad = Vec::new();
        for t in &net.trips[before..] {
            let p = &net.patterns[t.pattern.ix()];
            let timing = &net.timings[t.timing.ix()].0;
            for (w, t2) in p.stops.windows(2).zip(timing.windows(2)) {
                let (length, time) = (w[1].dist - w[0].dist, (t2[1].0 - t2[0].1) as f32);
                let ends = w.iter().map(|s| net.stops[s.stop.ix()].name.as_str());
                let ends: Vec<_> = ends.collect();
                let leg = format!("{} {ends:?}: {length:.0} m in {time} s", t.id);
                println!("{leg}");
                let straight = {
                    let [a, b] = [0, 1].map(|i| {
                        let [x, y, _] = net.stops[w[i].stop.ix()].pos;
                        Vec2::new(x, y)
                    });
                    a.distance(b)
                };
                // The longest honest detour goes around a park.
                let direct = length < 2.5 * straight + 2500.0;
                if !(length > 0.0 && length / time < HASTY && direct) {
                    bad.push(leg);
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
        stands_beside_buildings(&dir, &table, &net, before);
        let route = RouteIx(net.routes.len() as u32 - 1);
        let schedule = Schedule::new(net, curated);
        // The first Tuesday of the month, and a Saturday.
        for (day, runs) in [(2, true), (6, false)] {
            let day = schedule.day(jiff::civil::date(2027, 2, day));
            assert_eq!(day.routes(None).contains(&route), runs);
        }
    }

    /// Fails when somebody has to cross a street between a bus and a building,
    /// or when the doors open away from the building.
    fn stands_beside_buildings(dir: &Path, table: &Table, net: &Network, before: usize) {
        let roads: RoadGraph = pack::load(&dir.join("pack/roads.bin")).unwrap();
        let flat = |p: [f32; 3]| Vec2::new(p[0], p[1]);
        let mut bad = BTreeSet::new();
        let mut walks = BTreeMap::new();
        for t in &net.trips[before..] {
            let p = &net.patterns[t.pattern.ix()];
            let shape = &net.shapes[p.shape.ix()];
            for s in &p.stops {
                let stop = &net.stops[s.stop.ix()];
                let mut places = table.place.iter();
                let place = places.find(|p| stop.id == format!("{SHOPPER} {}", p.id));
                let [lat, lon] = place.unwrap().building;
                let (from, to) = (flat(stop.pos), geo::project(lat, lon).as_vec2());
                walks.insert(stop.name.as_str(), (from, to));
                let last = shape.path.len() - 1;
                let i = shape.dist.partition_point(|d| *d <= s.dist).clamp(1, last);
                let ahead = flat(shape.path[i]) - flat(shape.path[i - 1]);
                if ahead.perp_dot(to - from) >= 0.0 {
                    bad.insert(format!("{}: the doors open away", stop.name));
                }
            }
        }
        for e in &roads.edges {
            if e.class > RoadClass::Residential && e.class != RoadClass::Busway {
                continue;
            }
            let line: Vec<Vec2> = e.points.iter().map(|p| flat(*p)).collect();
            let low = line.iter().copied().fold(Vec2::MAX, Vec2::min);
            let high = line.iter().copied().fold(Vec2::MIN, Vec2::max);
            for (name, &(from, to)) in &walks {
                let near = from.min(to).cmple(high).all() && from.max(to).cmpge(low).all();
                if near && line.windows(2).any(|w| cross(from, to, w[0], w[1])) {
                    let street = e.name.map(|n| &roads.names[n as usize]);
                    bad.insert(format!("{name}: across {street:?}"));
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    /// Whether the line from `a` to `b` crosses the line from `c` to `d`.
    fn cross(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> bool {
        let parts = |a: Vec2, b: Vec2, c: Vec2, d: Vec2| {
            (b - a).perp_dot(c - a) * (b - a).perp_dot(d - a) < 0.0
        };
        parts(a, b, c, d) && parts(c, d, a, b)
    }
}
