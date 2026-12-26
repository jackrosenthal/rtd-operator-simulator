//! Runs lines from archived feeds beside today's, as `restored_lines.toml`
//! lists them.
//!
//! The lines ran beside other trains than today's.  Each direction of a line
//! moves by a few whole minutes, and then single trips move, until trains on
//! the same track have room.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Cursor;

use anyhow::{Context, Result};
use rtd_core::{assets, geo};
use serde::Deserialize;
use tracing::info;

use crate::gtfs::{CalendarRow, RouteRow, StopTimeRow, Tables, TripRow};

const LIST: &str = "service/restored_lines.toml";
const BLOCKS: &str = "service/high_blocks.toml";
const ARCHIVES: [(&str, &[u8]); 2] = [
    (
        "l-2025-12",
        include_bytes!("../../../assets/service/archive/l-2025-12.zip"),
    ),
    (
        "h-2026-06",
        include_bytes!("../../../assets/service/archive/h-2026-06.zip"),
    ),
];

/// Fewest light rail trips of a service that a restored line joins.  Smaller
/// services add a few trips to one date.
const FEWEST_TRIPS: usize = 40;
/// Seconds between trains that need no attention.
const ROOM: i32 = 180;
/// Seconds for a train to turn, unless the archive allows less.
const TURN: i32 = 180;
/// Seconds between a train that leaves single track and one that enters.
const MARGIN: i32 = 60;
/// Cost of what trains cannot do, e.g., pass one another.
const IMPOSSIBLE: f64 = 200.0;
/// Greatest shifts of a line, and of a trip from the line's, in minutes.
const LINE_SHIFT: i32 = 7;
const TRIP_SHIFT: i32 = 5;

#[derive(Deserialize)]
struct List {
    remove: Vec<String>,
    stop: Vec<Moved>,
    gate: Vec<Gate>,
    line: Vec<Line>,
}

/// A stop which the archive has in the wrong place.
#[derive(Deserialize)]
struct Moved {
    id: String,
    /// Only trips which begin here stand at this place.
    #[serde(default)]
    starts: bool,
    lat: f64,
    lon: f64,
}

/// A gate which the feed lacks.
#[derive(Deserialize)]
struct Gate {
    name: String,
    /// A stop at the same platform.
    beside: String,
    lat: f64,
    lon: f64,
}

#[derive(Deserialize)]
struct Blocks {
    block: Vec<Block>,
}

/// Where the front of a train stops, beside a high block.
#[derive(Deserialize)]
struct Block {
    stop: String,
    front: [f64; 2],
}

#[derive(Deserialize)]
struct Line {
    id: String,
    name: String,
    long_name: String,
    color: String,
    text_color: String,
    archive: String,
    #[serde(default)]
    headsigns: HashMap<String, String>,
    last_stop: Option<String>,
    #[serde(default)]
    single_track: Vec<[String; 2]>,
}

pub fn fingerprint() -> Result<String> {
    let mut h = DefaultHasher::new();
    assets::text(LIST)?.hash(&mut h);
    assets::text(BLOCKS)?.hash(&mut h);
    ARCHIVES.hash(&mut h);
    Ok(format!("{:x}", h.finish()))
}

fn weekdays(c: &CalendarRow) -> [u8; 7] {
    [
        c.monday,
        c.tuesday,
        c.wednesday,
        c.thursday,
        c.friday,
        c.saturday,
        c.sunday,
    ]
}

/// Whether two services run on a common regular date.
fn meet(a: &CalendarRow, b: &CalendarRow) -> bool {
    a.start_date <= b.end_date
        && b.start_date <= a.end_date
        && weekdays(a)
            .iter()
            .zip(weekdays(b))
            .any(|(a, b)| *a == 1 && b == 1)
}

/// Changes the tables, and returns a list of the restored trips with their
/// shifts.
pub fn restore(feed: &mut Tables) -> Result<String> {
    let list: List = assets::load(LIST)?;
    let gone: HashSet<String> = feed
        .routes
        .iter()
        .filter(|r| r.route_type == 0 && list.remove.contains(&r.route_short_name))
        .map(|r| r.route_id.clone())
        .collect();
    feed.routes.retain(|r| !gone.contains(&r.route_id));
    let mut dropped: HashSet<String> = HashSet::new();
    feed.trips.retain(|t| {
        let keep = !gone.contains(&t.route_id);
        if !keep {
            dropped.insert(t.trip_id.clone());
        }
        keep
    });
    feed.times.retain(|t| !dropped.contains(&t.trip_id));

    let light: HashSet<&str> = feed
        .routes
        .iter()
        .filter(|r| r.route_type == 0)
        .map(|r| &*r.route_id)
        .collect();
    let mut trains: HashMap<&str, usize> = HashMap::new();
    for t in feed.trips.iter().filter(|t| light.contains(&*t.route_id)) {
        *trains.entry(&t.service_id).or_default() += 1;
    }
    let joined: Vec<CalendarRow> = feed
        .calendar
        .iter()
        .filter(|c| {
            trains
                .get(&*c.service_id)
                .is_some_and(|n| *n >= FEWEST_TRIPS)
        })
        .cloned()
        .collect();

    let mut added: Vec<(usize, TripRow, Vec<StopTimeRow>)> = vec![];
    for (i, line) in list.line.iter().enumerate() {
        let known = feed.routes.iter().find(|r| r.route_short_name == line.name);
        if known.is_some_and(|r| feed.trips.iter().any(|t| t.route_id == r.route_id)) {
            info!(
                "today's feed has the {} Line, so the archive's stays out",
                line.name
            );
            continue;
        }
        let trips = extract(feed, line)?;
        for (day, trip, times) in trips {
            for c in joined.iter().filter(|c| weekdays(c) == day) {
                let id = format!("{}-{}", trip.trip_id, c.service_id);
                let mut trip = trip.clone();
                trip.trip_id = id.clone();
                trip.service_id = c.service_id.clone();
                let mut times = times.clone();
                times.iter_mut().for_each(|t| t.trip_id = id.clone());
                added.push((i, trip, times));
            }
        }
    }
    let blocks: Blocks = assets::load(BLOCKS)?;
    for b in &blocks.block {
        let stop = feed.stops.iter_mut().find(|s| s.stop_id == b.stop);
        let stop = stop.with_context(|| format!("no stop {}", b.stop))?;
        [stop.stop_lat, stop.stop_lon] = b.front;
    }
    for m in &list.stop {
        if m.starts {
            let at = geo::project(m.lat, m.lon);
            feed.starts.insert(m.id.clone(), at);
            continue;
        }
        let stop = feed.stops.iter_mut().find(|s| s.stop_id == m.id);
        let stop = stop.with_context(|| format!("no stop {}", m.id))?;
        (stop.stop_lat, stop.stop_lon) = (m.lat, m.lon);
    }
    for g in list.gate {
        let beside = feed.stops.iter().find(|s| s.stop_id == g.beside);
        let mut stop = beside
            .with_context(|| format!("no stop {}", g.beside))?
            .clone();
        stop.stop_name = stop.stop_name.replace(&stop.platform_code, &g.name);
        stop.stop_id = format!("{}-{}", stop.parent_station, g.name);
        (stop.stop_lat, stop.stop_lon) = (g.lat, g.lon);
        stop.platform_code = g.name;
        feed.stops.push(stop);
    }

    let mut report = "service\tline\ttrip\theadsign\tarchived_start\tshift_minutes\n".to_owned();
    for c in &joined {
        let (mine, rest) = std::mem::take(&mut added)
            .into_iter()
            .partition(|(_, t, _)| t.service_id == c.service_id);
        let mut mine: Vec<_> = mine;
        added = rest;
        let shifts = space(feed, c, &list.line, &mine);
        for ((line, trip, times), shift) in mine.iter_mut().zip(shifts) {
            writeln!(
                report,
                "{}\t{}\t{}\t{}\t{}\t{shift:+}",
                c.service_id,
                list.line[*line].name,
                trip.trip_id,
                trip.trip_headsign,
                times[0].departure_time.context("a trip without a start")?,
            )?;
            for t in times {
                t.arrival_time = t.arrival_time.map(|x| x + shift * 60);
                t.departure_time = t.departure_time.map(|x| x + shift * 60);
            }
        }
        for (_, trip, times) in mine {
            feed.trips.push(trip);
            feed.times.extend(times);
        }
    }
    Ok(report)
}

type Archived = ([u8; 7], TripRow, Vec<StopTimeRow>);

/// Adds a line's route, stops, and shapes to the feed, and returns the trips
/// with the weekdays they run.
fn extract(feed: &mut Tables, line: &Line) -> Result<Vec<Archived>> {
    let (_, zip) = ARCHIVES
        .iter()
        .find(|a| a.0 == line.archive)
        .with_context(|| format!("no archive {}", line.archive))?;
    let old = Tables::read(Cursor::new(zip))?;
    feed.routes.retain(|r| r.route_short_name != line.name);
    feed.routes.push(RouteRow {
        route_id: line.id.clone(),
        route_short_name: line.name.clone(),
        route_long_name: line.long_name.clone(),
        route_type: 0,
        route_color: line.color.clone(),
        route_text_color: line.text_color.clone(),
    });
    let place: HashMap<String, glam::DVec2> = old
        .stops
        .iter()
        .map(|s| (s.stop_id.clone(), geo::project(s.stop_lat, s.stop_lon)))
        .collect();
    let have: HashSet<String> = feed.stops.iter().map(|s| s.stop_id.clone()).collect();
    let new = old.stops.into_iter().filter(|s| !have.contains(&s.stop_id));
    feed.stops.extend(new);

    let name = |shape: &str| format!("{} {shape}", line.name);
    let end = line.last_stop.as_ref().and_then(|s| place.get(s));
    let mut shapes: BTreeMap<String, Vec<_>> = BTreeMap::new();
    for mut s in old.shapes {
        s.shape_id = name(&s.shape_id);
        shapes.entry(s.shape_id.clone()).or_default().push(s);
    }
    let day: HashMap<&str, [u8; 7]> = old
        .calendar
        .iter()
        .map(|c| (&*c.service_id, weekdays(c)))
        .collect();
    let mut times: HashMap<String, Vec<StopTimeRow>> = HashMap::new();
    for t in old.times {
        times.entry(t.trip_id.clone()).or_default().push(t);
    }
    let mut out = vec![];
    let mut cut: HashSet<String> = HashSet::new();
    for mut trip in old.trips {
        let mut at = times.remove(&trip.trip_id).unwrap_or_default();
        at.sort_by_key(|t| t.stop_sequence);
        // One platform may have two stop IDs, which a trip lists in turn.
        at.dedup_by(|b, a| {
            let same = place[&a.stop_id].distance(place[&b.stop_id]) < 5.0;
            if same {
                a.departure_time = b.departure_time;
            }
            same
        });
        let last = (line.last_stop.as_ref())
            .and_then(|s| at.iter().position(|t| t.stop_id == *s))
            .filter(|&k| k > 0);
        trip.shape_id = name(&trip.shape_id);
        if let Some(last) = last {
            at.truncate(last + 1);
            cut.insert(trip.shape_id.clone());
        }
        trip.route_id = line.id.clone();
        if let Some(h) = line.headsigns.get(&trip.trip_headsign) {
            trip.trip_headsign = h.clone();
        }
        let day = *day.get(&*trip.service_id).context("an unknown service")?;
        out.push((day, trip, at));
    }
    for (id, mut points) in shapes {
        points.sort_by_key(|p| p.shape_pt_sequence);
        if let (true, Some(end)) = (cut.contains(&id), end) {
            let away = |k: usize| {
                geo::project(points[k].shape_pt_lat, points[k].shape_pt_lon).distance(*end)
            };
            let nearest = (0..points.len()).min_by(|&a, &b| away(a).total_cmp(&away(b)));
            points.truncate(nearest.context("an empty shape")? + 2);
        }
        feed.shapes.extend(points);
    }
    Ok(out)
}

/// A train's times, and what else limits when the train may run.
struct Train<'a> {
    /// `None` for the trains of today's feed, which stay on time.
    line: Option<usize>,
    direction: u8,
    block: &'a str,
    stops: Vec<(&'a str, i32)>,
    /// While the train is on single track.
    single: Option<(i32, i32)>,
}

impl<'a> Train<'a> {
    fn new(
        line: Option<usize>,
        lines: &[Line],
        trip: &'a TripRow,
        times: impl Iterator<Item = &'a StopTimeRow>,
    ) -> Self {
        let stops: Vec<(&str, i32)> = times
            .filter_map(|t| Some((&*t.stop_id, t.departure_time?.0)))
            .collect();
        let at = |s: &str| stops.iter().find(|x| x.0 == s).map(|x| x.1);
        let single = line.and_then(|l| {
            let ends = &lines[l].single_track;
            ends.iter().find_map(|[a, b]| Some((at(a)?, at(b)?)))
        });
        Self {
            line,
            direction: trip.direction_id,
            block: &trip.block_id,
            stops,
            single,
        }
    }

    fn ends(&self) -> (i32, i32) {
        (self.stops[0].1, self.stops[self.stops.len() - 1].1)
    }
}

/// How the times of two trains depend on the shift between them.
struct Pair {
    other: usize,
    /// Seconds from the other train to this one at each shared stop.
    gaps: Vec<i32>,
    /// Shifts between the two, in seconds, that put both on single track.
    single: Option<(i32, i32)>,
    /// Least shift between the two that leaves time to turn around, when this
    /// train's trip follows the other's.
    turn: Option<i32>,
}

impl Pair {
    /// Cost when this train moves by `d` seconds more than the other.
    fn cost(&self, d: i32) -> f64 {
        let close: f64 = self
            .gaps
            .iter()
            .map(|g| ((ROOM - (g + d).abs()).max(0) as f64 / 60.0).powi(2))
            .sum();
        let passes = self
            .gaps
            .windows(2)
            .filter(|w| (w[0] + d).signum() * (w[1] + d).signum() < 1)
            .count() as f64;
        let meets = self.single.is_some_and(|(a, b)| d > a && d < b);
        let late = self.turn.is_some_and(|t| d < t);
        close + IMPOSSIBLE * (passes + meets as u8 as f64 + late as u8 as f64)
    }
}

/// Minutes by which to move each restored trip of a service.
fn space(
    feed: &Tables,
    service: &CalendarRow,
    lines: &[Line],
    mine: &[(usize, TripRow, Vec<StopTimeRow>)],
) -> Vec<i32> {
    let with: HashSet<&str> = feed
        .calendar
        .iter()
        .filter(|c| meet(c, service))
        .map(|c| &*c.service_id)
        .collect();
    let light: HashSet<&str> = feed
        .routes
        .iter()
        .filter(|r| r.route_type == 0)
        .map(|r| &*r.route_id)
        .collect();
    let mut trains: Vec<Train> = mine
        .iter()
        .map(|(l, trip, times)| Train::new(Some(*l), lines, trip, times.iter()))
        .collect();
    let today: HashMap<&str, &TripRow> = feed
        .trips
        .iter()
        .filter(|t| light.contains(&*t.route_id) && with.contains(&*t.service_id))
        .map(|t| (&*t.trip_id, t))
        .collect();
    let mut times: BTreeMap<&str, Vec<&StopTimeRow>> = BTreeMap::new();
    for t in feed
        .times
        .iter()
        .filter(|t| today.contains_key(&*t.trip_id))
    {
        times.entry(&t.trip_id).or_default().push(t);
    }
    for (id, mut at) in times {
        at.sort_by_key(|t| t.stop_sequence);
        trains.push(Train::new(None, lines, today[id], at.into_iter()));
    }

    let pairs: Vec<Vec<Pair>> = (0..mine.len()).map(|i| pairs(&trains, i)).collect();
    let mut shift = vec![0; trains.len()];
    let cost = |i: usize, d: i32, shift: &[i32]| -> f64 {
        pairs[i]
            .iter()
            .map(|p| p.cost((d - shift[p.other]) * 60))
            .sum()
    };

    for _ in 0..4 {
        for line in 0..lines.len() {
            let own: Vec<usize> = (0..mine.len())
                .filter(|&i| trains[i].line == Some(line))
                .collect();
            let mut best = (f64::MAX, [0; 2]);
            for a in -LINE_SHIFT..=LINE_SHIFT {
                for b in (a - 2).max(-LINE_SHIFT)..=(a + 2).min(LINE_SHIFT) {
                    let to = [a, b];
                    for &i in &own {
                        shift[i] = to[trains[i].direction as usize & 1];
                    }
                    let c: f64 = own.iter().map(|&i| cost(i, shift[i], &shift)).sum::<f64>()
                        + 0.1 * own.len() as f64 * (a.abs() + b.abs()) as f64;
                    if c < best.0 {
                        best = (c, to);
                    }
                }
            }
            for &i in &own {
                shift[i] = best.1[trains[i].direction as usize & 1];
            }
        }
    }
    let usual = shift.clone();
    for _ in 0..12 {
        let mut moved = false;
        for i in 0..mine.len() {
            let price = |d: i32| cost(i, d, &shift) + 0.6 * (d - usual[i]).abs() as f64;
            let best = (usual[i] - TRIP_SHIFT..=usual[i] + TRIP_SHIFT)
                .min_by(|a, b| price(*a).total_cmp(&price(*b)))
                .unwrap();
            if price(best) < price(shift[i]) {
                shift[i] = best;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }

    for (l, line) in lines.iter().enumerate() {
        let own = || (0..mine.len()).filter(|&i| trains[i].line == Some(l));
        let of = |d: u8| own().find(|&i| trains[i].direction == d).map(|i| usual[i]);
        let single = own().filter(|&i| shift[i] != usual[i]).count();
        let gaps = |i: usize| {
            let at = &shift;
            let moved = |p: &Pair| (at[i] - at[p.other]) * 60;
            let gaps = pairs[i].iter().map(move |p| {
                let d = moved(p);
                p.gaps
                    .iter()
                    .map(|g| (g + d).abs())
                    .min()
                    .unwrap_or(i32::MAX)
            });
            gaps.min().unwrap_or(i32::MAX)
        };
        let close = |s: i32| own().filter(|&i| gaps(i) < s).count();
        let bad = own()
            .filter(|&i| cost(i, shift[i], &shift) >= IMPOSSIBLE)
            .count();
        info!(
            "{} Line, service {}: {} trips, shifted {:?} and {:?} min, {single} more by \
             themselves; {} within 1 min of a train, {} within 2, {bad} in conflict",
            line.name,
            service.service_id,
            own().count(),
            of(0).unwrap_or(0),
            of(1).unwrap_or(0),
            close(60),
            close(120),
        );
    }
    shift.truncate(mine.len());
    shift
}

/// The trains which may get in the way of train `i`.
fn pairs(trains: &[Train], i: usize) -> Vec<Pair> {
    let a = &trains[i];
    let at: HashMap<&str, i32> = a.stops.iter().copied().collect();
    let (start, end) = a.ends();
    let mut out = vec![];
    for (other, b) in trains.iter().enumerate().filter(|(k, _)| *k != i) {
        let far = 30 * 60;
        let (from, to) = b.ends();
        if from > end + far || to < start - far {
            continue;
        }
        let gaps: Vec<i32> = (b.stops.iter())
            .filter_map(|(s, t)| Some(at.get(s)? - t))
            .collect();
        let family = a.line.is_some() && a.line == b.line;
        // Trains in opposite directions stop at different platforms.
        let single = (family && a.direction != b.direction)
            .then(|| a.single.zip(b.single))
            .flatten()
            .map(|((x0, x1), (y0, y1))| (y0 - x1 - MARGIN, y1 - x0 + MARGIN));
        let turn = (family && a.block == b.block)
            .then(|| start - to)
            .filter(|gap| *gap >= 0)
            .map(|gap| TURN.min(gap) - gap);
        // The same rule, seen from the earlier of the two trips.
        if family && a.block == b.block && from >= end {
            let gap = from - end;
            out.push(Pair {
                other,
                gaps: vec![],
                single: Some((gap - TURN.min(gap), i32::MAX)),
                turn: None,
            });
        }
        if gaps.iter().any(|g| g.abs() < far) || single.is_some() || turn.is_some() {
            out.push(Pair {
                other,
                gaps,
                single,
                turn,
            });
        }
    }
    out
}
