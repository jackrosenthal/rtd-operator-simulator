//! Matches position reports to scheduled trips.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use glam::DVec2;
use rayon::prelude::*;
use rusqlite::Connection;

use super::feed::{DayType, Epoch, Feed, StopTime, Trip, civil};

/// Reports farther from the trip's path, in meters, are off route.
const OFF_ROUTE: f64 = 100.0;

/// Reports this close to a stop, in meters, are at the stop.  A train reports
/// from anywhere along the platform.
pub fn at_stop(rail: bool) -> f32 {
    if rail { 120.0 } else { 40.0 }
}

/// Longest time between the two reports used to estimate a passing time.
const MAX_GAP: i64 = 12 * 60;

#[derive(Clone, Copy)]
pub struct Ping {
    /// Index of the vehicle's label.
    pub vehicle: u32,
    pub time: i64,
    /// Zero when the vehicle has no trip.
    pub trip: u32,
    pub date: u32,
    pub stop: u32,
    pub pos: DVec2,
    pub occupancy: Option<u8>,
}

/// Labels, and every report in a period, sorted by vehicle and time.
pub fn load_pings(path: &Path, from: i64, to: i64) -> Result<(Vec<String>, Vec<Ping>)> {
    let db = Connection::open(path)?;
    let labels: Vec<String> = db
        // Steps through the index; DISTINCT would read the whole table.
        .prepare(
            "WITH RECURSIVE v(label) AS (
                 SELECT min(vehicle) FROM observation
                 UNION ALL
                 SELECT (SELECT min(vehicle) FROM observation WHERE vehicle > label)
                 FROM v WHERE label IS NOT NULL)
             SELECT label FROM v WHERE label IS NOT NULL",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let zone = jiff::tz::TimeZone::get("America/Denver")?;
    let pings: Vec<Vec<Ping>> = labels
        .par_iter()
        .enumerate()
        .map_init(
            || Connection::open(path),
            |db, (vehicle, label)| {
                let db = db.as_ref().map_err(|e| anyhow::anyhow!("{e}"))?;
                let mut query = db.prepare_cached(
                    "SELECT time, trip, start_date, stop, lat, lon, occupancy_percent
                     FROM observation WHERE vehicle = ? AND time BETWEEN ? AND ? AND lat > 38 ORDER BY time",
                )?;
                let rows = query.query_map((label, from, to), |r| {
                    let stop: Option<String> = r.get(3)?;
                    let time = r.get(0)?;
                    Ok(Ping {
                        vehicle: vehicle as u32,
                        time,
                        trip: r.get::<_, Option<u32>>(1)?.unwrap_or(0),
                        date: r
                            .get::<_, Option<u32>>(2)?
                            .unwrap_or_else(|| service_day(&zone, time)),
                        stop: stop.and_then(|s| s.parse().ok()).unwrap_or(0),
                        pos: rtd_core::geo::project(r.get(4)?, r.get(5)?),
                        occupancy: r.get::<_, Option<i64>>(6)?.map(|p| p.clamp(0, 255) as u8),
                    })
                })?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            },
        )
        .collect::<Result<_>>()?;
    Ok((labels, pings.concat()))
}

/// One stop of one observed trip.  Times are seconds of the service day.
#[derive(Clone, Copy, Debug)]
pub struct Passing {
    pub index: u16,
    pub stop: u32,
    pub timepoint: bool,
    pub schedule: i32,
    /// Actual minus scheduled seconds.
    pub arrive: Option<i32>,
    pub depart: Option<i32>,
    /// Left more than 1 minute early.
    pub early: bool,
    /// Arrived, or left the first stop, more than 5 minutes late.
    pub late: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Located {
    pub time: i32,
    pub dist: f32,
    pub delay: i32,
    /// Stop the vehicle approaches, or stands at.
    pub next: u16,
    pub occupancy: Option<u8>,
    pub waiting: bool,
}

/// One vehicle's reports on one trip of one day.
pub struct Run {
    pub vehicle: u32,
    pub trip: u32,
    pub date: u32,
    pub route: Arc<str>,
    pub direction: u8,
    pub block: Arc<str>,
    pub day_type: DayType,
    pub runboard: u32,
    pub rail: bool,
    pub start: i32,
    pub end: i32,
    pub pings: usize,
    pub off_route: usize,
    pub stops: Arc<Vec<StopTime>>,
    pub located: Vec<Located>,
    pub passings: Vec<Passing>,
}

pub struct Scheduled {
    pub date: u32,
    pub trip: u32,
    pub route: Arc<str>,
    pub direction: u8,
    pub block: Arc<str>,
    pub day_type: DayType,
    pub runboard: u32,
    pub start: i32,
    pub end: i32,
}

/// Service day of a report without `start_date`, as in feeds before late August
/// 2026.  Few trips run around 3 a.m.
fn service_day(zone: &jiff::tz::TimeZone, time: i64) -> u32 {
    let time = jiff::Timestamp::from_second(time - 3 * 3600).expect("valid time");
    let day = zone.to_datetime(time).date();
    (i32::from(day.year()) * 10000 + i32::from(day.month()) * 100 + i32::from(day.day())) as u32
}

/// Unix time of the start of a service day: noon less 12 hours.
pub fn midnight(date: u32) -> i64 {
    let zone = jiff::tz::TimeZone::get("America/Denver").expect("time zone data");
    let noon = civil(date).at(12, 0, 0, 0);
    zone.to_timestamp(noon).expect("noon exists").as_second() - 12 * 3600
}

pub struct Matched {
    pub runs: Vec<Run>,
    pub scheduled: Vec<Scheduled>,
    /// Trips absent from every feed version.
    pub unknown_trips: usize,
}

/// Matches the reports of some service days.  `dates` must be sorted.
pub fn match_trips(
    pings: &[Ping],
    epochs: &[Epoch],
    feeds: &Path,
    dates: &[u32],
) -> Result<Matched> {
    /// Vehicle, trip, and service day.
    type Key = (u32, u32, u32);
    let mut groups: HashMap<Key, Vec<&Ping>> = HashMap::new();
    let covered = |p: &&Ping| p.trip != 0 && dates.binary_search(&p.date).is_ok();
    for p in pings.iter().filter(covered) {
        groups
            .entry((p.vehicle, p.trip, p.date))
            .or_default()
            .push(p);
    }
    let mut blobs: Vec<&str> = epochs.iter().map(|e| e.trips_blob()).collect();
    blobs.sort();
    blobs.dedup();
    let ids: HashMap<&str, HashSet<u32>> = blobs
        .par_iter()
        .map(|b| {
            let epoch = epochs.iter().find(|e| e.trips_blob() == *b).unwrap();
            Ok((*b, epoch.trip_ids(feeds)?))
        })
        .collect::<Result<_>>()?;

    // The realtime feed switches schedules a little before or after the static feed.
    let mut by_epoch: Vec<Vec<(Key, Vec<&Ping>)>> = vec![vec![]; epochs.len()];
    let mut unknown_trips = 0;
    for (key, group) in groups {
        let i = epochs.partition_point(|e| e.start <= group[0].time).max(1) - 1;
        let mut near: Vec<usize> = (0..epochs.len()).collect();
        near.sort_by_key(|j| j.abs_diff(i));
        match near
            .into_iter()
            .find(|j| ids[epochs[*j].trips_blob()].contains(&key.1))
        {
            Some(j) => by_epoch[j].push((key, group)),
            None => unknown_trips += 1,
        }
    }
    drop(ids);

    let results: Vec<(Vec<Run>, Vec<Scheduled>)> = epochs
        .par_iter()
        .zip(by_epoch)
        .with_max_len(1)
        .map(|(epoch, groups)| {
            let dates: Vec<u32> = dates
                .iter()
                .copied()
                .filter(|d| (epoch.start..epoch.end).contains(&(midnight(*d) + 12 * 3600)))
                .collect();
            if groups.is_empty() && dates.is_empty() {
                return Ok((vec![], vec![]));
            }
            let feed = epoch.load(feeds)?;
            let runboard = epoch.runboard(feeds)?;
            let mut midnights = HashMap::new();
            let mut runs = vec![];
            for ((vehicle, id, date), pings) in groups {
                let Some(trip) = feed.trips.get(&id) else {
                    continue;
                };
                let midnight = *midnights.entry(date).or_insert_with(|| midnight(date));
                let mut run = Run {
                    vehicle,
                    trip: id,
                    date,
                    route: trip.route.clone(),
                    direction: trip.direction,
                    block: trip.block.clone(),
                    day_type: day_type(&feed, trip).context("trip without service")?,
                    runboard,
                    rail: trip.rail,
                    start: trip.stops[0].depart,
                    end: trip.stops[trip.stops.len() - 1].arrive,
                    pings: pings.len(),
                    off_route: 0,
                    stops: trip.stops.clone(),
                    located: vec![],
                    passings: vec![],
                };
                locate(&feed, trip, &pings, midnight, &mut run);
                run.passings = passings(trip, &run.located);
                runs.push(run);
            }
            let mut scheduled = vec![];
            for date in dates {
                for (id, trip) in &feed.trips {
                    if feed
                        .services
                        .get(&trip.service)
                        .is_some_and(|s| s.runs(date))
                    {
                        scheduled.push(Scheduled {
                            date,
                            trip: *id,
                            route: trip.route.clone(),
                            direction: trip.direction,
                            block: trip.block.clone(),
                            day_type: day_type(&feed, trip).unwrap(),
                            runboard,
                            start: trip.stops[0].depart,
                            end: trip.stops[trip.stops.len() - 1].arrive,
                        });
                    }
                }
            }
            Ok((runs, scheduled))
        })
        .collect::<Result<_>>()?;
    let (runs, scheduled): (Vec<_>, Vec<_>) = results.into_iter().unzip();
    Ok(Matched {
        runs: runs.into_iter().flatten().collect(),
        scheduled: scheduled.into_iter().flatten().collect(),
        unknown_trips,
    })
}

fn day_type(feed: &Feed, trip: &Trip) -> Option<DayType> {
    feed.services.get(&trip.service).map(|s| s.day_type)
}

/// Nearest point of `shape` within `range`: distance along, and distance away.
fn project(shape: &[(DVec2, f32)], range: (f32, f32), pos: DVec2) -> Option<(f32, f64)> {
    let from = shape.partition_point(|p| p.1 < range.0).max(1) - 1;
    let to = (shape.partition_point(|p| p.1 <= range.1) + 1).min(shape.len());
    shape[from..to]
        .windows(2)
        .map(|w| {
            let along = w[1].0 - w[0].0;
            let t = ((pos - w[0].0).dot(along) / along.length_squared().max(1e-9)).clamp(0.0, 1.0);
            let away = pos.distance(w[0].0 + along * t);
            (w[0].1 + (w[1].1 - w[0].1) * t as f32, away)
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Scheduled arrival and departure at a distance along the trip.
fn scheduled_at(stops: &[StopTime], dist: f32, close: f32) -> (f32, f32) {
    let next = stops.partition_point(|s| s.dist < dist);
    let near = |s: &&StopTime| (s.dist - dist).abs() < close;
    let candidates = [next.checked_sub(1), Some(next)];
    let at = candidates
        .iter()
        .flatten()
        .filter_map(|i| stops.get(*i))
        .filter(near);
    if let Some(s) = at.min_by(|a, b| (a.dist - dist).abs().total_cmp(&(b.dist - dist).abs())) {
        return (s.arrive as f32, s.depart as f32);
    }
    if next == 0 {
        return (stops[0].arrive as f32, stops[0].depart as f32);
    }
    let Some(b) = stops.get(next) else {
        let last = stops[stops.len() - 1];
        return (last.arrive as f32, last.depart as f32);
    };
    let a = stops[next - 1];
    let t = (dist - a.dist) / (b.dist - a.dist).max(1.0);
    let time = a.depart as f32 + (b.arrive - a.depart) as f32 * t;
    (time, time)
}

fn locate(feed: &Feed, trip: &Trip, pings: &[&Ping], midnight: i64, run: &mut Run) {
    let Some(shape) = feed.shapes.get(&trip.shape) else {
        return;
    };
    let stops = &trip.stops;
    let close = at_stop(trip.rail);
    let mut from = 0.0_f32;
    for p in pings {
        let time = (p.time - midnight) as i32;
        // A loop may serve the stop twice, so prefer the visit nearest in time.
        let next = (0..stops.len())
            .filter(|k| stops[*k].stop == p.stop)
            .min_by_key(|k| (stops[*k].arrive - time).abs());
        let Some(k) = next else {
            run.off_route += 1;
            continue;
        };
        let range = (
            stops[k.saturating_sub(1)].dist - close,
            stops[(k + 1).min(stops.len() - 1)].dist + close,
        );
        let Some((dist, away)) = project(shape, range, p.pos) else {
            continue;
        };
        if away > OFF_ROUTE {
            run.off_route += 1;
            continue;
        }
        let dist = dist.max(from);
        from = dist;
        let (arrive, depart) = scheduled_at(stops, dist, close);
        let t = time as f32;
        run.located.push(Located {
            time,
            dist,
            delay: (t - t.clamp(arrive, depart)) as i32,
            next: k as u16,
            occupancy: p.occupancy,
            waiting: dist < stops[0].dist + close,
        });
    }
}

fn passings(trip: &Trip, located: &[Located]) -> Vec<Passing> {
    let last = trip.stops.len() - 1;
    let close = at_stop(trip.rail);
    let mut passings = vec![];
    for (index, s) in trip.stops.iter().enumerate() {
        let a = located.partition_point(|l| l.dist < s.dist - close);
        let b = located.partition_point(|l| l.dist <= s.dist + close);
        let (before, at) = (a.checked_sub(1).map(|i| located[i]), &located[a..b]);
        let after = located.get(b).copied();
        let gap = |x: i32, y: i32| i64::from(y - x) <= MAX_GAP;

        let interpolated = before
            .zip(after)
            .filter(|(x, y)| gap(x.time, y.time))
            .map(|(x, y)| {
                let t = (s.dist - x.dist) / (y.dist - x.dist).max(1.0);
                x.delay as f32 + (y.delay - x.delay) as f32 * t
            });
        let arrive = match (before, at.first()) {
            (Some(x), Some(y)) if gap(x.time, y.time) => Some(x.delay.min(y.time - s.arrive)),
            (Some(x), None) if index == last && i64::from(s.arrive + x.delay - x.time) < 300 => {
                Some(x.delay)
            }
            (_, None) => interpolated.map(|d| d as i32),
            _ => None,
        };
        let depart = match (at.last(), after) {
            _ if index == last => None,
            // Vehicles leave on time and then outrun the schedule, so only a
            // report from before the leave time shows an early start.
            (_, Some(y)) if index == 0 && y.delay < 0 && y.time >= s.depart => Some(0),
            // Back up from the next report at the scheduled pace.
            (Some(x), Some(y)) if gap(x.time, y.time) => Some(y.delay.max(x.time - s.depart)),
            (None, Some(y)) if index > 0 => interpolated
                .map(|d| {
                    // An early bus waits for the leave time.
                    if s.timepoint && d < 0.0 {
                        d.max(y.delay.min(0) as f32)
                    } else {
                        d
                    }
                })
                .map(|d| d as i32),
            // Many buses get their trip only after leaving the first stop.
            (None, Some(y)) if index == 0 && gap(s.depart, y.time) => Some(y.delay),
            _ => None,
        };
        let early = index != last && depart.is_some_and(|d| d < -60);
        let late = if index == 0 {
            depart
        } else {
            arrive.or(depart)
        }
        .is_some_and(|d| d > 300);
        if arrive.is_some() || depart.is_some() {
            passings.push(Passing {
                index: index as u16,
                stop: s.stop,
                timepoint: s.timepoint,
                schedule: s.depart,
                arrive,
                depart,
                early,
                late,
            });
        }
    }
    passings
}
