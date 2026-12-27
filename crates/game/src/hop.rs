//! The HOP's trips, which RTD's timetable feed leaves out, added to the
//! schedule.  `docs/research/hop.md` describes the service, and
//! `assets/service/hop.toml` lists the stops and trips.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context, Result};
use jiff::civil::{Date, Weekday};
use rtd_core::network::*;
use rtd_core::ridership::{Basis, Ridership, StopRidership, TripRidership};
use rtd_core::time::ServiceTime;
use rtd_core::{assets, geo};
use rtd_passengers::demand;
use rtd_schedule::{DayType, calendar};
use rtd_world::World;
use serde::Deserialize;

use crate::added::{self, Point, Way};

const TABLE: &str = "service/hop.toml";
const ROUTE: &str = "HOP";
const DAYS: [DayType; 3] = [DayType::Weekday, DayType::Saturday, DayType::Sunday];

#[derive(Deserialize)]
struct Table {
    color: [u8; 3],
    breaks: Vec<(String, String)>,
    riders: Riders,
    places: HashMap<String, Kind>,
    line: Vec<Line>,
    block: Vec<Work>,
}

#[derive(Deserialize)]
struct Riders {
    weekday: f32,
    saturday: f32,
    sunday: f32,
    /// From [`Riders::FIRST`].
    hours: Vec<f32>,
}

/// Relative numbers of riders in the bands of [`Kind::band`].
#[derive(Deserialize)]
struct Kind {
    on: [f32; 4],
    off: [f32; 4],
}

#[derive(Deserialize)]
struct Line {
    id: String,
    sign: String,
    stops: Vec<Call>,
}

#[derive(Deserialize)]
struct Call {
    name: String,
    stop: String,
    at: [f64; 2],
    /// Compass direction of the bus, in degrees.
    bearing: f64,
    /// A place on the way to the stop.
    past: Option<[f64; 2]>,
    /// Where the bus stops, when not in the lane nearest to the stop.
    lane: Option<[f64; 2]>,
    /// After the start; `None` between timepoints.
    minute: Option<f64>,
    near: String,
    #[serde(default = "one")]
    busy: f32,
    /// First and last date, for a stop which moved.
    from: Option<Date>,
    until: Option<Date>,
}

fn one() -> f32 {
    1.0
}

/// One bus's trips on a day.
#[derive(Deserialize)]
struct Work {
    days: DayType,
    line: String,
    starts: Vec<String>,
}

impl Riders {
    const FIRST: i32 = 7;

    /// Boardings of all trips which start in an hour, in one direction.
    fn hourly(&self, day: DayType, hour: i32) -> f32 {
        let daily = match day {
            DayType::Weekday => self.weekday,
            DayType::Saturday => self.saturday,
            DayType::Sunday => self.sunday,
        };
        let share = usize::try_from(hour - Self::FIRST)
            .ok()
            .and_then(|i| self.hours.get(i));
        daily / 2.0 * share.copied().unwrap_or(0.0)
    }
}

impl Kind {
    fn band(hour: i32) -> usize {
        [10, 15, 19].iter().filter(|h| hour >= **h).count()
    }
}

impl Line {
    fn calls(&self, date: Date) -> Vec<&Call> {
        self.stops
            .iter()
            .filter(|c| c.from.is_none_or(|d| d <= date) && c.until.is_none_or(|d| date <= d))
            .collect()
    }
}

impl Table {
    /// First dates of the times between which stops move.
    fn seasons(&self) -> Vec<Date> {
        let stops = self.line.iter().flat_map(|l| &l.stops);
        let mut all: Vec<Date> = stops.filter_map(|c| c.from).collect();
        all.push(Date::MIN);
        all.sort();
        all.dedup();
        all
    }

    fn day(&self, net: &Network, date: Date) -> DayType {
        let today = format!("{:02}-{:02}", date.month(), date.day());
        let away = self.breaks.iter().any(|(a, b)| (a..=b).contains(&&today));
        match date.weekday() {
            _ if calendar::day_type(net, date) == Some(DayType::Sunday) => DayType::Sunday,
            Weekday::Sunday => DayType::Sunday,
            Weekday::Saturday => DayType::Saturday,
            _ if away => DayType::Saturday,
            _ => DayType::Weekday,
        }
    }

    /// Riders by stop on one of the trips which start in an hour.
    fn riders(&self, calls: &[&Call], day: DayType, hour: i32, trips: usize) -> Vec<StopRidership> {
        let total = self.riders.hourly(day, hour) / trips.max(1) as f32;
        let band = Kind::band(hour);
        demand::spread(total, calls.len(), |i| {
            let kind = &self.places[&calls[i].near];
            (
                calls[i].busy * kind.on[band],
                calls[i].busy * kind.off[band],
            )
        })
    }
}

/// Adds the trips to the schedule, and their riders to the counts, when the
/// counts cover every other trip.  Without roads, adds nothing.
pub fn join(dir: &Path, net: &mut Network, ridership: Option<&mut Ridership>) -> Result<()> {
    let text = assets::text(TABLE)?;
    let table: Table = toml::from_str(&text).with_context(|| format!("parsing {TABLE}"))?;
    let shared = shared(net);
    // By season, and then by line.
    let ways = added::cached(dir, "hop.bin", &text, |world| {
        let season = |date| {
            let lines = table.line.iter();
            let ways = lines.map(|l| lay(&l.calls(date), net, &shared, world));
            ways.collect::<Result<Vec<Way>>>()
        };
        let seasons = table.seasons().into_iter();
        seasons.map(season).collect::<Result<Vec<_>>>()
    })?;
    add(&table, ways, net, &shared, ridership)
}

/// Stops which stay where RTD's feed has them: those with RTD's service, and
/// the gates of stations.
fn shared(net: &Network) -> HashMap<String, StopIx> {
    let mut out: HashMap<String, StopIx> = HashMap::new();
    let calls = net.patterns.iter().flat_map(|p| &p.stops);
    let served = calls.map(|s| s.stop);
    let gates = (0..net.stops.len() as u32).map(StopIx);
    let gates = gates.filter(|s| net.stops[s.ix()].gate.is_some());
    for s in served.chain(gates) {
        out.insert(net.stops[s.ix()].id.clone(), s);
    }
    out
}

fn lay(
    calls: &[&Call],
    net: &Network,
    shared: &HashMap<String, StopIx>,
    world: &World,
) -> Result<Way> {
    let ground = |at: [f64; 2]| {
        let at = geo::project(at[0], at[1]);
        at.extend(world.horizon_height(at).unwrap_or(0.0))
    };
    let (mut points, mut calling): (Vec<Point>, Vec<usize>) = Default::default();
    for c in calls {
        points.extend(c.past.map(|at| (ground(at), None)));
        calling.push(points.len());
        let at = match (c.lane, shared.get(&c.stop)) {
            (Some(at), _) => ground(at),
            (None, Some(s)) => net.stops[s.ix()].pos.map(f64::from).into(),
            (None, None) => ground(c.at),
        };
        points.push((at, Some((90.0 - c.bearing).to_radians())));
    }
    Way::along(world, &points, &calling).context("no way for the HOP")
}

fn add(
    table: &Table,
    ways: Vec<Vec<Way>>,
    net: &mut Network,
    shared: &HashMap<String, StopIx>,
    ridership: Option<&mut Ridership>,
) -> Result<()> {
    let mut counts = ridership.filter(|r| r.trips.len() == net.trips.len());
    let days: Vec<(Date, DayType)> = added::dates(net).map(|d| (d, table.day(net, d))).collect();
    let route = RouteIx(net.routes.len() as u32);
    net.routes.push(Route {
        id: ROUTE.into(),
        short_name: ROUTE.into(),
        long_name: "Downtown / CU / Twenty Ninth Street".into(),
        mode: Mode::Bus,
        color: table.color,
        text_color: [255; 3],
    });
    let seasons = table.seasons();
    let mut stops: HashMap<&str, StopIx> = HashMap::new();
    for (k, ways) in ways.into_iter().enumerate() {
        let next = seasons.get(k + 1);
        let within = |d: Date| d >= seasons[k] && next.is_none_or(|n| d < *n);
        let days: Vec<_> = days.iter().filter(|(d, _)| within(*d)).copied().collect();
        let (Some((first, _)), Some((last, _))) = (days.first(), days.last()) else {
            continue;
        };
        let services = DAYS.map(|day| {
            let weekdays = match day {
                DayType::Weekday => [true, true, true, true, true, false, false],
                DayType::Saturday => [false, false, false, false, false, true, false],
                DayType::Sunday => [false, false, false, false, false, false, true],
            };
            let usual = |d: Date| weekdays[d.weekday().to_monday_zero_offset() as usize];
            let dates = |added: bool| {
                let all = days.iter().filter(|(d, t)| {
                    let runs = *t == day;
                    runs != usual(*d) && runs == added
                });
                all.map(|(d, _)| calendar::ymd(*d)).collect()
            };
            net.services.push(Service {
                id: format!("{ROUTE} {day:?} {first}"),
                weekdays,
                start_date: calendar::ymd(*first),
                end_date: calendar::ymd(*last),
                added: dates(true),
                removed: dates(false),
            });
            ServiceIx(net.services.len() as u32 - 1)
        });
        let patterns = PatternIx(net.patterns.len() as u32);
        let timings = TimingIx(net.timings.len() as u32);
        let calls: Vec<Vec<&Call>> = table.line.iter().map(|l| l.calls(seasons[k])).collect();
        for (i, (way, calls)) in ways.into_iter().zip(&calls).enumerate() {
            let line = &table.line[i];
            net.timings.push(Timing(times(calls, &way.along)?));
            let at = |i: usize| -> PatternStop {
                let c = calls[i];
                let stop = *stops
                    .entry(&c.stop)
                    .or_insert_with(|| stop(c, way.stops[i], net, shared));
                PatternStop {
                    stop,
                    dist: way.along[i],
                    timepoint: c.minute.is_some(),
                    pickup: true,
                    drop_off: true,
                }
            };
            let stops = (0..calls.len()).map(at).collect();
            net.patterns.push(Pattern {
                route,
                direction: i as u8,
                headsign: line.sign.clone(),
                shape: ShapeIx(net.shapes.len() as u32),
                stops,
            });
            net.shapes.push(Shape {
                id: format!("{ROUTE} {} {first}", line.id),
                path: way.path,
                dist: way.dist,
                legs: way.legs,
                swings: Vec::new(),
            });
        }
        let mut numbers = [0; DAYS.len()];
        for w in &table.block {
            let line = table.line.iter().position(|l| l.id == w.line);
            let line = line.with_context(|| format!("no line {}", w.line))?;
            let day = w.days as usize;
            numbers[day] += 1;
            let service = services[day];
            let block = BlockIx(net.blocks.len() as u32);
            let mut trips = Vec::new();
            for start in &w.starts {
                let start = clock(start)?;
                let hour = start.0 / 3600;
                if let Some(counts) = &mut counts {
                    let trips = table
                        .block
                        .iter()
                        .filter(|o| o.days == w.days && o.line == w.line)
                        .flat_map(|o| &o.starts)
                        .filter(|s| clock(s).is_ok_and(|s| s.0 / 3600 == hour))
                        .count();
                    counts.trips.push(TripRidership {
                        basis: Basis::Modeled,
                        stops: table.riders(&calls[line], w.days, hour, trips),
                    });
                }
                trips.push(TripIx(net.trips.len() as u32));
                net.trips.push(Trip {
                    id: format!("{ROUTE} {} {:?} {start} {first}", w.line, w.days),
                    pattern: PatternIx(patterns.0 + line as u32),
                    timing: TimingIx(timings.0 + line as u32),
                    start,
                    service,
                    block,
                });
            }
            net.blocks.push(Block {
                label: format!("{ROUTE} {}", numbers[day]),
                services: vec![service],
                trips,
            });
        }
    }
    Ok(())
}

/// The stop of a call: RTD's, moved to `pos` unless `shared`, or a new one.
fn stop(call: &Call, pos: [f32; 3], net: &mut Network, shared: &HashMap<String, StopIx>) -> StopIx {
    if let Some(s) = shared.get(&call.stop) {
        return *s;
    }
    let known = net.stops.iter().position(|s| s.id == call.stop);
    let i = known.unwrap_or_else(|| {
        net.stops.push(Stop {
            id: call.stop.clone(),
            name: String::new(),
            desc: String::new(),
            pos,
            gate: None,
            parent: None,
            is_station: false,
            wheelchair: true,
        });
        net.stops.len() - 1
    });
    net.stops[i].name.clone_from(&call.name);
    net.stops[i].pos = pos;
    StopIx(i as u32)
}

/// Seconds after the start at every call, which between timepoints follow from
/// the distance.
fn times(calls: &[&Call], along: &[f32]) -> Result<Vec<(i32, i32)>> {
    let timed: Vec<(f64, f64)> = along
        .iter()
        .zip(calls)
        .filter_map(|(&d, c)| Some((f64::from(d), c.minute? * 60.0)))
        .collect();
    anyhow::ensure!(timed.len() > 1, "a line needs two timepoints");
    let at = |&d: &f32| {
        let d = f64::from(d);
        let i = timed
            .partition_point(|t| t.0 <= d)
            .clamp(1, timed.len() - 1);
        let ((a, s), (b, e)) = (timed[i - 1], timed[i]);
        let t = (s + (e - s) * (d - a) / (b - a).max(1.0)).round() as i32;
        (t, t)
    };
    Ok(along.iter().map(at).collect())
}

fn clock(text: &str) -> Result<ServiceTime> {
    let bad = || format!("a time instead of `{text}`");
    let (h, m) = text.split_once(':').with_context(bad)?;
    Ok(ServiceTime::hms(h.parse()?, m.parse()?, 0))
}

#[cfg(test)]
mod tests {
    use glam::Vec3;
    use jiff::civil::date;
    use rtd_core::pack;
    use rtd_schedule::{Curated, Schedule, VehicleIx};

    use super::*;

    /// Meters per second between timepoints, which no bus keeps up in town.
    const HASTY: f32 = 11.0;

    #[test]
    fn runs_all_day_from_vias_garage() {
        let dir = pack::data_dir();
        let Ok(mut net) = pack::load::<Network>(&dir.join("pack/network.bin")) else {
            return;
        };
        let mut ridership = demand::load(&dir, &net);
        let first = net.patterns.len();
        join(&dir, &mut net, ridership.as_mut()).unwrap();
        if let Some(r) = &ridership {
            assert_eq!(r.trips.len(), net.trips.len());
        }
        let mut bad = Vec::new();
        for p in &net.patterns[first..] {
            let timing = net
                .trips
                .iter()
                .find(|t| net.patterns[t.pattern.ix()].shape == p.shape);
            let timing = &net.timings[timing.unwrap().timing.ix()].0;
            for (w, t) in p.stops.windows(2).zip(timing.windows(2)) {
                let [a, b] = [0, 1].map(|i| &net.stops[w[i].stop.ix()]);
                let (length, time) = (w[1].dist - w[0].dist, (t[1].0 - t[0].0) as f32);
                let straight = Vec3::from(a.pos).distance(Vec3::from(b.pos));
                let leg = format!(
                    "{} {} to {}: {length:.0} m, {straight:.0} m straight, in {time} s",
                    p.headsign, a.name, b.name
                );
                println!("{leg}");
                if !(length > 0.0 && length / time < HASTY && length < 1.8 * straight + 150.0) {
                    bad.push(leg);
                }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
        let schedule = Schedule::new(net, Curated::load().unwrap());
        let gate = |trip: TripIx| {
            let net = &schedule.net;
            let p = &net.patterns[net.trips[trip.ix()].pattern.ix()];
            p.stops.iter().any(|s| net.stops[s.stop.ix()].id == "19825")
        };
        for (date, trips, moved) in [
            // An ordinary weekday, before and after the stop at 14th Street
            // moved to Gate J, a weekday in a break, and a holiday.
            (date(2026, 10, 14), 134, false),
            (date(2027, 1, 20), 134, true),
            (date(2026, 12, 22), 112, true),
            (date(2026, 12, 25), 82, true),
        ] {
            let day = schedule.day(date);
            let hop = |v: &VehicleIx| {
                let label = &schedule.net.blocks[day.vehicle(*v).block.ix()].label;
                label.starts_with(ROUTE) && day.vehicle(*v).date == date
            };
            let buses: Vec<_> = day.ids().filter(hop).map(|v| day.vehicle(v)).collect();
            let all: Vec<_> = buses.iter().flat_map(|v| &v.trips).copied().collect();
            assert_eq!(all.len(), trips, "{date}");
            assert_eq!(all.into_iter().any(gate), moved, "{date}");
            for v in buses {
                let garage = v.garage.expect("a garage");
                assert_eq!(schedule.curated.garages[garage.0 as usize].id, "via");
                assert_eq!(v.equipment.fleet_numbers.len(), 1, "{date}");
            }
        }
    }
}
