//! Expected riders for every trip in the current network.
//!
//! RTD's last published counts by trip and stop are averages for the
//! September 2024 schedule.  Each current trip takes its shape from counted
//! trips of the same route, direction, and day type, compared by the time of
//! day at each stop.  Demand is carried over as riders per hour, so a route
//! with more frequent service has fewer riders on each trip, not more riders
//! overall.  Every route is then scaled to RTD's latest boardings per day.
//!
//! Stops without counts on the route fall back, in order, to:
//!
//! 1. the route's nearest counted stop within 150 m;
//! 2. the average trip of all other routes at the stop;
//! 3. the average of the trip's remaining stops.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::io::Read as _;

use anyhow::{Context, Result};
use glam::DVec2;
use rtd_core::geo::project;
use rtd_core::network::{Mode, Network, Route, Service};
use rtd_core::ridership::{Basis, Ridership, StopRidership, TripRidership};

const SCHEDULE: &str = "202409";
const COUNTS: &[u8] = include_bytes!("../../../assets/passengers/ridership_202409.csv.gz");
const STOPS: &str = include_str!("../../../assets/passengers/ridership_202409_stops.csv");
const DAILY: &str = include_str!("../../../assets/passengers/route_boardings.csv");

/// Longest share of the day credited to one trip, in minutes.
const MAX_HEADWAY: f32 = 60.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Day {
    MondayToThursday,
    Friday,
    Saturday,
    Sunday,
}

impl Day {
    /// Days on which counts labeled `days` apply.
    fn counted(days: &str) -> &'static [Self] {
        match days {
            "WK" => &[Self::MondayToThursday, Self::Friday],
            "MT" => &[Self::MondayToThursday],
            "FR" => &[Self::Friday],
            "SA" => &[Self::Saturday],
            _ => &[Self::Sunday],
        }
    }

    fn of(s: &Service) -> Vec<Self> {
        let w = &s.weekdays;
        [
            (w[..4].contains(&true), Self::MondayToThursday),
            (w[4], Self::Friday),
            (w[5], Self::Saturday),
            (w[6], Self::Sunday),
        ]
        .into_iter()
        .filter_map(|(runs, d)| runs.then_some(d))
        .collect()
    }

    fn label(self) -> &'static str {
        match self {
            Self::MondayToThursday | Self::Friday => "weekday",
            Self::Saturday => "saturday",
            Self::Sunday => "sunday",
        }
    }
}

/// One vehicle's visit to a stop.
#[derive(Clone, Copy, Debug)]
struct Visit {
    /// Minutes since the service day began.
    time: f32,
    /// Minutes of demand the visit serves.
    headway: f32,
    on: f32,
    off: f32,
}

/// Sets each visit's headway to half the gap on either side.
fn set_headways(visits: &mut [Visit]) {
    visits.sort_by(|a, b| a.time.total_cmp(&b.time));
    let times: Vec<f32> = visits.iter().map(|v| v.time).collect();
    for (i, v) in visits.iter_mut().enumerate() {
        let before = i.checked_sub(1).map(|j| times[i] - times[j]);
        let after = times.get(i + 1).map(|t| t - times[i]);
        let gap = match (before, after) {
            (Some(b), Some(a)) => (b.min(MAX_HEADWAY) + a.min(MAX_HEADWAY)) / 2.0,
            (Some(g), None) | (None, Some(g)) => g,
            (None, None) => MAX_HEADWAY,
        };
        v.headway = gap.clamp(1.0, MAX_HEADWAY);
    }
}

type Line = (String, u8, Day);

struct Counts {
    /// Visits by route, direction, day, and stop, in order of time.
    line: HashMap<Line, HashMap<u32, Vec<Visit>>>,
    /// Visits of every route by stop and day.
    stop: HashMap<(u32, Day), Vec<Visit>>,
    places: HashMap<u32, DVec2>,
}

impl Counts {
    fn read() -> Result<Self> {
        let mut text = String::new();
        flate2::read::GzDecoder::new(COUNTS).read_to_string(&mut text)?;
        let mut line: HashMap<Line, HashMap<u32, Vec<Visit>>> = HashMap::new();
        let mut stop: HashMap<(u32, Day), Vec<Visit>> = HashMap::new();
        for row in csv::Reader::from_reader(text.as_bytes()).deserialize() {
            let (branch, days, direction, start, minutes, stops): (
                String,
                String,
                u8,
                f32,
                f32,
                String,
            ) = row?;
            let cells: Vec<&str> = stops.split(' ').collect();
            for (i, cell) in cells.iter().enumerate() {
                let mut f = cell.split(':');
                let id: u32 = f.next().unwrap_or_default().parse()?;
                let mut count =
                    || f.next().unwrap_or_default().parse::<f32>().unwrap_or(0.0) / 100.0;
                let visit = Visit {
                    time: start + minutes * i as f32 / (cells.len() - 1).max(1) as f32,
                    headway: 0.0,
                    on: count(),
                    off: count(),
                };
                for day in Day::counted(&days) {
                    line.entry((branch.clone(), direction, *day))
                        .or_default()
                        .entry(id)
                        .or_default()
                        .push(visit);
                    stop.entry((id, *day)).or_default().push(visit);
                }
            }
        }
        line.values_mut()
            .flat_map(HashMap::values_mut)
            .chain(stop.values_mut())
            .for_each(|v| set_headways(v));

        let places = csv::Reader::from_reader(STOPS.as_bytes())
            .deserialize()
            .map(|r| {
                let (id, lat, lon): (u32, f64, f64) = r?;
                Ok((id, project(lat, lon)))
            })
            .collect::<Result<_>>()?;
        Ok(Self { line, stop, places })
    }

    fn nearest(&self, stops: &HashMap<u32, Vec<Visit>>, at: DVec2) -> Option<u32> {
        stops
            .keys()
            .filter_map(|id| Some((*id, self.places.get(id)?.distance(at))))
            .filter(|(_, d)| *d < 150.0)
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
            .map(|(id, _)| id)
    }

    /// Average trip at the stop within an hour of `time`, or over the day.
    fn typical(&self, stop: u32, day: Day, time: f32) -> Option<(f32, f32)> {
        let visits = self.stop.get(&(stop, day))?;
        let near: Vec<&Visit> = visits
            .iter()
            .filter(|v| (v.time - time).abs() < 60.0)
            .collect();
        let near = if near.is_empty() {
            visits.iter().collect()
        } else {
            near
        };
        let n = near.len() as f32;
        Some((
            near.iter().map(|v| v.on).sum::<f32>() / n,
            near.iter().map(|v| v.off).sum::<f32>() / n,
        ))
    }
}

/// `(boardings, alightings)` at a visit, and whether one counted trip supplies
/// both directly.
fn estimate(counted: &[Visit], time: f32, headway: f32) -> (f32, f32, bool) {
    let after = counted.partition_point(|v| v.time < time);
    let pair = [after.checked_sub(1), Some(after)].map(|i| i.and_then(|i| counted.get(i)));
    let nearest = pair
        .into_iter()
        .flatten()
        .min_by(|a, b| (a.time - time).abs().total_cmp(&(b.time - time).abs()));
    if let Some(v) = nearest
        && (v.time - time).abs() <= 5.0
        && (v.headway / headway - 1.0).abs() < 0.25
    {
        return (v.on, v.off, true);
    }
    let rate = |v: &Visit| (v.on / v.headway, v.off / v.headway);
    let (on, off) = match pair {
        [Some(a), Some(b)] => {
            let f = (time - a.time) / (b.time - a.time).max(0.1);
            let ((ao, af), (bo, bf)) = (rate(a), rate(b));
            (ao + (bo - ao) * f, af + (bf - af) * f)
        }
        [Some(v), None] | [None, Some(v)] => rate(v),
        [None, None] => (0.0, 0.0),
    };
    (on * headway, off * headway, false)
}

/// Makes everybody who boards get off, and nobody get off before boarding.
fn balance(stops: &mut [StopRidership]) {
    let Some(last) = stops.len().checked_sub(1) else {
        return;
    };
    stops[0].alightings = 0.0;
    stops[last].boardings = 0.0;
    let on: f32 = stops.iter().map(|s| s.boardings).sum();
    let off: f32 = stops.iter().map(|s| s.alightings).sum();
    let ratio = if off > 0.0 { on / off } else { 0.0 };
    let (mut load, mut owed) = (0.0_f32, 0.0_f32);
    for (i, s) in stops.iter_mut().enumerate() {
        let want = s.alightings * ratio + owed;
        s.alightings = if i == last { load } else { want.min(load) };
        owed = want - s.alightings;
        load += s.boardings - s.alightings;
        s.load = load.max(0.0);
    }
}

fn answers_to(route: &Route, branch: &str) -> bool {
    route.id == branch || route.short_name == branch
}

/// Name of the route in the 2024 counts.
fn counted_name(route: &Route) -> &str {
    match route.id.as_str() {
        "FREE" => "MALL",
        _ if route.mode == Mode::Bus => &route.id,
        _ => &route.short_name,
    }
}

struct Daily {
    route: String,
    branches: Vec<String>,
    day: String,
    boardings: f32,
}

fn daily() -> Result<Vec<Daily>> {
    csv::ReaderBuilder::new()
        .comment(Some(b'#'))
        .from_reader(DAILY.as_bytes())
        .deserialize()
        .map(|r| {
            let (route, branches, day, boardings, _month): (String, String, String, f32, String) =
                r?;
            Ok(Daily {
                route,
                branches: branches.split(' ').map(str::to_owned).collect(),
                day,
                boardings,
            })
        })
        .collect()
}

/// Returns the pack, and a report of its coverage.
pub fn build(net: &Network) -> Result<(Ridership, String)> {
    let counts = Counts::read().context("reading the ridership counts")?;

    // Services of overlapping date ranges form one schedule.  Services that
    // run for a few days only do not add to the schedule's daily totals.
    let span = |s: &Service| (s.start_date, s.end_date);
    let mut periods: Vec<(u32, u32)> = net
        .services
        .iter()
        .filter(|s| s.end_date - s.start_date > 14)
        .map(span)
        .collect();
    periods.sort_unstable();
    periods.dedup();
    let period_of: Vec<Option<usize>> = net
        .services
        .iter()
        .map(|s| {
            periods
                .iter()
                .position(|(a, b)| s.start_date <= *b && s.end_date >= *a)
        })
        .collect();

    // Current visits by route, direction, day, schedule, and stop.
    type Key = (u32, u8, Day, usize, u32);
    let mut visits: HashMap<Key, Vec<Visit>> = HashMap::new();
    for t in &net.trips {
        let Some(period) = period_of[t.service.ix()] else {
            continue;
        };
        let p = &net.patterns[t.pattern.ix()];
        for day in Day::of(&net.services[t.service.ix()]) {
            for (s, (arrive, _)) in p.stops.iter().zip(&net.timings[t.timing.ix()].0) {
                visits
                    .entry((p.route.0, p.direction, day, period, s.stop.0))
                    .or_default()
                    .push(Visit {
                        time: (t.start.0 + arrive) as f32 / 60.0,
                        headway: 0.0,
                        on: 0.0,
                        off: 0.0,
                    });
            }
        }
    }
    visits.values_mut().for_each(|v| set_headways(v));

    let ids: Vec<u32> = net
        .stops
        .iter()
        .map(|s| s.id.parse().unwrap_or(0))
        .collect();
    let mut nearest: HashMap<(u32, u8, Day, u32), Option<u32>> = HashMap::new();
    let mut trips = Vec::with_capacity(net.trips.len());
    for t in &net.trips {
        let p = &net.patterns[t.pattern.ix()];
        let route = &net.routes[p.route.ix()];
        let day = Day::of(&net.services[t.service.ix()])
            .first()
            .copied()
            .unwrap_or(Day::Sunday);
        let line = counts
            .line
            .get(&(counted_name(route).to_owned(), p.direction, day));
        let (mut matched, mut interpolated) = (0, 0);
        let mut found: Vec<Option<(f32, f32)>> = Vec::with_capacity(p.stops.len());
        for (s, (arrive, _)) in p.stops.iter().zip(&net.timings[t.timing.ix()].0) {
            let time = (t.start.0 + arrive) as f32 / 60.0;
            let id = ids[s.stop.ix()];
            let counted = line.and_then(|stops| {
                stops.get(&id).or_else(|| {
                    let at = net.stops[s.stop.ix()].pos;
                    let at = DVec2::new(at[0].into(), at[1].into());
                    let near = nearest
                        .entry((p.route.0, p.direction, day, s.stop.0))
                        .or_insert_with(|| counts.nearest(stops, at));
                    near.and_then(|id| stops.get(&id))
                })
            });
            found.push(match counted {
                Some(counted) => {
                    let headway = period_of[t.service.ix()]
                        .and_then(|n| visits.get(&(p.route.0, p.direction, day, n, s.stop.0)))
                        .and_then(|v| v.iter().find(|v| v.time == time))
                        .map_or(MAX_HEADWAY, |v| v.headway);
                    let (on, off, direct) = estimate(counted, time, headway);
                    if direct {
                        matched += 1;
                    } else {
                        interpolated += 1;
                    }
                    Some((on, off))
                }
                None => counts.typical(id, day, time),
            });
        }
        let known: Vec<(f32, f32)> = found.iter().flatten().copied().collect();
        let n = known.len().max(1) as f32;
        let mean = if known.is_empty() {
            (0.5, 0.5)
        } else {
            (
                known.iter().map(|k| k.0).sum::<f32>() / n,
                known.iter().map(|k| k.1).sum::<f32>() / n,
            )
        };
        let mut stops: Vec<StopRidership> = p
            .stops
            .iter()
            .zip(found)
            .map(|(s, f)| {
                let (on, off) = f.unwrap_or(mean);
                StopRidership {
                    boardings: if s.pickup { on } else { 0.0 },
                    alightings: if s.drop_off { off } else { 0.0 },
                    load: 0.0,
                }
            })
            .collect();
        balance(&mut stops);
        let total = p.stops.len() as f32;
        trips.push(TripRidership {
            basis: if matched as f32 >= 0.8 * total {
                Basis::Matched
            } else if (matched + interpolated) as f32 >= 0.7 * total {
                Basis::Interpolated
            } else {
                Basis::Modeled
            },
            stops,
        });
    }

    let mut report = String::new();
    scale(net, &periods, &period_of, &mut trips, &mut report)?;
    summarize(net, &trips, &mut report);
    Ok((
        Ridership {
            feed_version: net.feed_version.clone(),
            schedule: SCHEDULE.to_owned(),
            trips,
        },
        report,
    ))
}

fn boardings(t: &TripRidership) -> f32 {
    t.stops.iter().map(|s| s.boardings).sum()
}

/// Brings each route's average day to RTD's latest figure.
fn scale(
    net: &Network,
    periods: &[(u32, u32)],
    period_of: &[Option<usize>],
    trips: &mut [TripRidership],
    report: &mut String,
) -> Result<()> {
    let daily = daily()?;
    let group: Vec<Option<usize>> = net
        .routes
        .iter()
        .map(|r| {
            let of = |d: &Daily| d.branches.iter().any(|b| answers_to(r, b));
            daily.iter().position(of)
        })
        .collect();
    let mut sums: BTreeMap<(usize, &str, usize), f32> = BTreeMap::new();
    let key = |i: usize| {
        let t = &net.trips[i];
        let route = net.patterns[t.pattern.ix()].route;
        let day = *Day::of(&net.services[t.service.ix()]).first()?;
        Some((group[route.ix()]?, day.label(), period_of[t.service.ix()]?))
    };
    for (i, t) in trips.iter().enumerate() {
        let service = &net.services[net.trips[i].service.ix()];
        let Some(k) = key(i) else { continue };
        if !periods.contains(&(service.start_date, service.end_date)) {
            continue;
        }
        let share: f32 = Day::of(service)
            .iter()
            .map(|d| match d {
                Day::MondayToThursday => 0.8,
                Day::Friday => 0.2,
                Day::Saturday | Day::Sunday => 1.0,
            })
            .sum();
        *sums.entry(k).or_default() += boardings(t) * share;
    }
    let mut factors: HashMap<(usize, &str, usize), f32> = HashMap::new();
    for ((g, day, period), sum) in sums {
        let target = daily
            .iter()
            .find(|d| d.route == daily[g].route && d.day == day);
        if let Some(d) = target
            && sum > 0.0
        {
            let f = d.boardings / sum;
            if !(0.5..2.0).contains(&f) {
                writeln!(
                    report,
                    "route {} {day}: scaled {sum:.0} to {:.0} boardings per day",
                    d.route, d.boardings
                )?;
            }
            factors.insert((g, day, period), f);
        }
    }
    for (i, t) in trips.iter_mut().enumerate() {
        let Some(f) = key(i).and_then(|k| factors.get(&k)) else {
            continue;
        };
        for s in &mut t.stops {
            s.boardings *= f;
            s.alightings *= f;
            s.load *= f;
        }
    }
    let unscaled: Vec<&str> = net
        .routes
        .iter()
        .zip(&group)
        .filter_map(|(r, g)| g.is_none().then_some(r.short_name.as_str()))
        .collect();
    writeln!(
        report,
        "routes without a current total: {}",
        unscaled.join(", ")
    )?;
    Ok(())
}

fn summarize(net: &Network, trips: &[TripRidership], report: &mut String) {
    for basis in [Basis::Matched, Basis::Interpolated, Basis::Modeled] {
        let of: Vec<f32> = trips
            .iter()
            .filter(|t| t.basis == basis)
            .map(boardings)
            .collect();
        let _ = writeln!(
            report,
            "{basis:?}: {} trips ({:.1}%), {:.1}% of boardings",
            of.len(),
            100.0 * of.len() as f32 / trips.len().max(1) as f32,
            100.0 * of.iter().sum::<f32>() / trips.iter().map(boardings).sum::<f32>().max(1.0),
        );
    }
    let mut modeled: Vec<&str> = net
        .trips
        .iter()
        .zip(trips)
        .filter(|(_, t)| t.basis == Basis::Modeled)
        .map(|(t, _)| {
            net.routes[net.patterns[t.pattern.ix()].route.ix()]
                .short_name
                .as_str()
        })
        .collect();
    modeled.sort_unstable();
    modeled.dedup();
    let _ = writeln!(report, "routes with modeled trips: {}", modeled.join(", "));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visits(headway: f32, on: f32) -> Vec<Visit> {
        let mut v: Vec<Visit> = (0..10)
            .map(|i| Visit {
                time: 400.0 + headway * i as f32,
                headway: 0.0,
                on,
                off: on / 2.0,
            })
            .collect();
        set_headways(&mut v);
        v
    }

    #[test]
    fn frequency_changes_conserve_riders_per_hour() {
        let counted = visits(30.0, 6.0);
        let (on, off, direct) = estimate(&counted, 460.0, 15.0);
        assert!(!direct);
        assert!((on - 3.0).abs() < 1e-3 && (off - 1.5).abs() < 1e-3);
    }

    #[test]
    fn unchanged_trips_keep_their_counts() {
        assert_eq!(estimate(&visits(30.0, 6.0), 461.0, 30.0), (6.0, 3.0, true));
    }

    #[test]
    fn balanced_trips_empty_by_the_last_stop() {
        let mut stops: Vec<StopRidership> = [(1.0, 0.0), (0.0, 3.0), (4.0, 1.0), (1.0, 0.0)]
            .into_iter()
            .map(|(boardings, alightings)| StopRidership {
                boardings,
                alightings,
                load: 0.0,
            })
            .collect();
        balance(&mut stops);
        assert!(stops.iter().all(|s| s.load >= 0.0 && s.alightings >= 0.0));
        let on: f32 = stops.iter().map(|s| s.boardings).sum();
        let off: f32 = stops.iter().map(|s| s.alightings).sum();
        assert!((on - off).abs() < 1e-4 && stops[3].load.abs() < 1e-4);
    }
}
