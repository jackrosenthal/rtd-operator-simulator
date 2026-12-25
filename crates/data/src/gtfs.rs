//! Reads the GTFS feed, and compiles the scheduled network.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek};
use std::path::Path;

use anyhow::{Context, Result};
use glam::DVec2;
use rtd_core::geo;
use rtd_core::network::*;
use rtd_core::time::ServiceTime;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

use crate::restored;

fn time<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ServiceTime>, D::Error> {
    Ok(ServiceTime::parse(&String::deserialize(d)?))
}

fn blank_as_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Deserialize)]
struct FeedInfo {
    feed_version: String,
}

#[derive(Clone, Deserialize)]
pub struct RouteRow {
    pub route_id: String,
    pub route_short_name: String,
    pub route_long_name: String,
    pub route_type: u32,
    pub route_color: String,
    pub route_text_color: String,
}

#[derive(Clone, Deserialize)]
pub struct StopRow {
    pub stop_id: String,
    pub stop_name: String,
    #[serde(default)]
    pub stop_desc: String,
    pub stop_lat: f64,
    pub stop_lon: f64,
    #[serde(deserialize_with = "blank_as_default")]
    pub location_type: u8,
    pub parent_station: String,
    #[serde(deserialize_with = "blank_as_default")]
    pub wheelchair_boarding: u8,
    #[serde(default)]
    pub platform_code: String,
}

#[derive(Clone, Deserialize)]
pub struct ShapeRow {
    pub shape_id: String,
    pub shape_pt_lat: f64,
    pub shape_pt_lon: f64,
    pub shape_pt_sequence: u32,
    pub shape_dist_traveled: Option<f64>,
}

#[derive(Clone, Deserialize)]
pub struct TripRow {
    pub route_id: String,
    pub service_id: String,
    pub trip_id: String,
    pub trip_headsign: String,
    #[serde(deserialize_with = "blank_as_default")]
    pub direction_id: u8,
    pub block_id: String,
    pub shape_id: String,
}

#[derive(Clone, Deserialize)]
pub struct StopTimeRow {
    pub trip_id: String,
    #[serde(deserialize_with = "time")]
    pub arrival_time: Option<ServiceTime>,
    #[serde(deserialize_with = "time")]
    pub departure_time: Option<ServiceTime>,
    pub stop_id: String,
    pub stop_sequence: u32,
    #[serde(deserialize_with = "blank_as_default")]
    pub pickup_type: u8,
    #[serde(deserialize_with = "blank_as_default")]
    pub drop_off_type: u8,
    pub shape_dist_traveled: Option<f64>,
    #[serde(deserialize_with = "blank_as_default")]
    pub timepoint: u8,
}

#[derive(Clone, Deserialize)]
pub struct CalendarRow {
    pub service_id: String,
    pub monday: u8,
    pub tuesday: u8,
    pub wednesday: u8,
    pub thursday: u8,
    pub friday: u8,
    pub saturday: u8,
    pub sunday: u8,
    pub start_date: u32,
    pub end_date: u32,
}

#[derive(Clone, Deserialize)]
pub struct CalendarDateRow {
    pub service_id: String,
    pub date: u32,
    pub exception_type: u8,
}

/// A shape before map matching.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RawShape {
    pub id: String,
    pub mode: Mode,
    pub points: Vec<DVec2>,
    /// GTFS `shape_dist_traveled` of each point.
    pub traveled: Vec<f64>,
}

/// Schedule with 2D stops.  `shapes[i].path` and pattern stop distances are
/// filled in after matching.
#[derive(Serialize, Deserialize)]
pub struct Feed {
    pub network: Network,
    pub shapes: Vec<RawShape>,
    /// GTFS `shape_dist_traveled` per pattern stop.
    pub traveled: Vec<Vec<f64>>,
    pub stop_pos: Vec<DVec2>,
    /// Where trips which begin at a stop stand instead.
    pub starts: HashMap<StopIx, DVec2>,
}

/// The tables of a feed.
pub struct Tables {
    pub version: String,
    pub routes: Vec<RouteRow>,
    pub stops: Vec<StopRow>,
    pub calendar: Vec<CalendarRow>,
    pub dates: Vec<CalendarDateRow>,
    /// Where trips which begin at a stop stand instead, by stop ID.
    pub starts: HashMap<String, DVec2>,
    pub shapes: Vec<ShapeRow>,
    pub trips: Vec<TripRow>,
    pub times: Vec<StopTimeRow>,
}

impl Tables {
    pub fn read(zip: impl Read + Seek) -> Result<Self> {
        let zip = &mut zip::ZipArchive::new(zip)?;
        Ok(Self {
            version: rows::<FeedInfo>(zip, "feed_info.txt")?
                .pop()
                .map_or(String::new(), |f| f.feed_version),
            routes: rows(zip, "routes.txt")?,
            stops: rows(zip, "stops.txt")?,
            calendar: rows(zip, "calendar.txt")?,
            dates: rows(zip, "calendar_dates.txt")?,
            starts: HashMap::new(),
            shapes: rows(zip, "shapes.txt")?,
            trips: rows(zip, "trips.txt")?,
            times: rows(zip, "stop_times.txt")?,
        })
    }
}

fn rows<T: DeserializeOwned>(
    dir: &mut zip::ZipArchive<impl Read + Seek>,
    name: &str,
) -> Result<Vec<T>> {
    let f = dir.by_name(name).with_context(|| name.to_owned())?;
    csv::ReaderBuilder::new()
        .from_reader(f)
        .deserialize()
        .collect::<Result<_, _>>()
        .with_context(|| format!("parsing {name}"))
}

fn color(s: &str, default: [u8; 3]) -> [u8; 3] {
    u32::from_str_radix(s.trim(), 16)
        .map_or(default, |v| [(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn days_from_civil(ymd: u32) -> i64 {
    let (y, m, d) = (
        (ymd / 10000) as i64,
        (ymd / 100 % 100) as i64,
        (ymd % 100) as i64,
    );
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

impl Feed {
    /// Reads today's feed, and restores the lines of `restored_lines.toml`.
    /// Lists the new times of restored trips in `report`.
    pub fn read(path: &Path, report: &Path) -> Result<Self> {
        let mut tables = Tables::read(File::open(path)?)?;
        fs::write(report, restored::restore(&mut tables)?)?;
        Self::compile(tables)
    }

    fn compile(tables: Tables) -> Result<Self> {
        let mut net = Network {
            feed_version: tables.version,
            ..Default::default()
        };

        let mut route_ix = HashMap::new();
        for r in tables.routes {
            route_ix.insert(r.route_id.clone(), RouteIx(net.routes.len() as u32));
            net.routes.push(Route {
                mode: match r.route_type {
                    0 | 1 => Mode::LightRail,
                    2 => Mode::CommuterRail,
                    _ => Mode::Bus,
                },
                id: r.route_id,
                short_name: r.route_short_name,
                long_name: r.route_long_name,
                color: color(&r.route_color, [0, 0x76, 0xCE]),
                text_color: color(&r.route_text_color, [255; 3]),
            });
        }

        let stop_rows: Vec<_> = tables
            .stops
            .into_iter()
            .filter(|s| s.location_type <= 1)
            .collect();
        let stop_ix: HashMap<_, _> = stop_rows
            .iter()
            .enumerate()
            .map(|(i, s)| (s.stop_id.clone(), StopIx(i as u32)))
            .collect();
        let starts = (tables.starts.iter())
            .filter_map(|(id, p)| Some((*stop_ix.get(id)?, *p)))
            .collect();
        let mut stop_pos = Vec::new();
        for s in stop_rows {
            let p = geo::project(s.stop_lat, s.stop_lon);
            stop_pos.push(p);
            net.stops.push(Stop {
                id: s.stop_id,
                name: s.stop_name,
                desc: s.stop_desc,
                pos: [p.x as f32, p.y as f32, 0.0],
                gate: Some(s.platform_code).filter(|g| !g.is_empty()),
                parent: stop_ix.get(&s.parent_station).copied(),
                is_station: s.location_type == 1,
                wheelchair: s.wheelchair_boarding == 1,
            });
        }

        let mut service_ix = HashMap::new();
        let mut service = |net: &mut Network, id: &str| {
            *service_ix.entry(id.to_owned()).or_insert_with(|| {
                net.services.push(Service {
                    id: id.to_owned(),
                    weekdays: [false; 7],
                    start_date: 0,
                    end_date: 0,
                    added: vec![],
                    removed: vec![],
                });
                ServiceIx(net.services.len() as u32 - 1)
            })
        };
        for c in tables.calendar {
            let s = service(&mut net, &c.service_id);
            let s = &mut net.services[s.ix()];
            s.weekdays = [
                c.monday,
                c.tuesday,
                c.wednesday,
                c.thursday,
                c.friday,
                c.saturday,
                c.sunday,
            ]
            .map(|d| d == 1);
            (s.start_date, s.end_date) = (c.start_date, c.end_date);
        }
        for c in tables.dates {
            let s = service(&mut net, &c.service_id);
            let s = &mut net.services[s.ix()];
            if c.exception_type == 1 {
                s.added.push(c.date);
            } else {
                s.removed.push(c.date);
            }
        }

        let mut shape_rows: HashMap<String, Vec<(u32, DVec2, f64)>> = HashMap::new();
        for s in tables.shapes {
            shape_rows.entry(s.shape_id).or_default().push((
                s.shape_pt_sequence,
                geo::project(s.shape_pt_lat, s.shape_pt_lon),
                s.shape_dist_traveled.unwrap_or(0.0),
            ));
        }

        let mut times: HashMap<String, Vec<StopTimeRow>> = HashMap::new();
        for t in tables.times {
            times.entry(t.trip_id.clone()).or_default().push(t);
        }

        let mut shapes: Vec<RawShape> = Vec::new();
        let mut shape_ix: HashMap<String, ShapeIx> = HashMap::new();
        let mut same_shape: HashMap<_, ShapeIx> = HashMap::new();
        let mut patterns: HashMap<_, PatternIx> = HashMap::new();
        let mut timings: HashMap<Timing, TimingIx> = HashMap::new();
        let mut traveled = Vec::new();
        let mut trip_rows = tables.trips;
        trip_rows.sort_by(|a, b| {
            (&a.route_id, a.direction_id, &a.trip_id).cmp(&(
                &b.route_id,
                b.direction_id,
                &b.trip_id,
            ))
        });
        // Trips by block label, resolved into blocks below.
        let mut labels: HashMap<String, Vec<TripIx>> = HashMap::new();
        for t in trip_rows {
            let Some(mut st) = times.remove(&t.trip_id) else {
                continue;
            };
            st.sort_by_key(|s| s.stop_sequence);
            if st.len() < 2 {
                continue;
            }
            let route = *route_ix.get(&t.route_id).context("trip without a route")?;
            let mode = net.routes[route.ix()].mode;
            let shape = match shape_ix.get(&t.shape_id) {
                Some(&s) => s,
                None => {
                    let mut pts = shape_rows.remove(&t.shape_id).unwrap_or_default();
                    pts.sort_by_key(|p| p.0);
                    pts.dedup_by(|a, b| a.1.distance(b.1) < 0.05);
                    if pts.len() < 2 {
                        pts = st
                            .iter()
                            .map(|s| (0, stop_pos[stop_ix[&s.stop_id].ix()], 0.0))
                            .collect();
                    }
                    let line: Vec<_> = pts
                        .iter()
                        .map(|p| [(p.1.x * 10.0) as i64, (p.1.y * 10.0) as i64])
                        .collect();
                    // A bus path pulls into the gates at its ends, and trips
                    // from other gates must pass those by.
                    let ends = (mode == Mode::Bus)
                        .then(|| [&st[0], &st[st.len() - 1]].map(|s| s.stop_id.clone()));
                    let s = *same_shape.entry((mode, line, ends)).or_insert_with(|| {
                        shapes.push(RawShape {
                            id: t.shape_id.clone(),
                            mode,
                            points: pts.iter().map(|p| p.1).collect(),
                            traveled: pts.iter().map(|p| p.2).collect(),
                        });
                        ShapeIx(shapes.len() as u32 - 1)
                    });
                    shape_ix.insert(t.shape_id.clone(), s);
                    s
                }
            };

            let key = (
                route,
                t.direction_id,
                t.trip_headsign.clone(),
                shape,
                st.iter()
                    .map(|s| {
                        (
                            stop_ix[&s.stop_id],
                            s.timepoint == 1,
                            s.pickup_type != 1,
                            s.drop_off_type != 1,
                        )
                    })
                    .collect::<Vec<_>>(),
            );
            let pattern = match patterns.get(&key) {
                Some(&p) => p,
                None => {
                    let p = PatternIx(net.patterns.len() as u32);
                    net.patterns.push(Pattern {
                        route,
                        direction: t.direction_id,
                        headsign: t.trip_headsign,
                        shape,
                        stops: key
                            .4
                            .iter()
                            .map(|&(stop, timepoint, pickup, drop_off)| PatternStop {
                                stop,
                                dist: 0.0,
                                timepoint,
                                pickup,
                                drop_off,
                            })
                            .collect(),
                    });
                    traveled.push(
                        st.iter()
                            .map(|s| s.shape_dist_traveled.unwrap_or(-1.0))
                            .collect(),
                    );
                    patterns.insert(key, p);
                    p
                }
            };

            let parsed: Vec<_> = st
                .iter()
                .map(|s| Some((s.arrival_time?, s.departure_time?)))
                .collect();
            let start = parsed[0].context("trip without a start time")?.1;
            let timing = Timing(fill_times(&parsed, start));
            let timing = *timings.entry(timing).or_insert_with_key(|k| {
                net.timings.push(k.clone());
                TimingIx(net.timings.len() as u32 - 1)
            });
            let trip = TripIx(net.trips.len() as u32);
            let label = t.block_id.split_whitespace().collect::<Vec<_>>().join(" ");
            let label = if label.is_empty() {
                format!("trip {}", t.trip_id)
            } else {
                label
            };
            labels.entry(label).or_default().push(trip);
            let service = service(&mut net, &t.service_id);
            net.trips.push(Trip {
                id: t.trip_id,
                pattern,
                timing,
                start,
                service,
                block: BlockIx(0),
            });
        }
        build_blocks(&mut net, labels);
        Ok(Self {
            network: net,
            shapes,
            traveled,
            stop_pos,
            starts,
        })
    }
}

/// Offsets from `start`, interpolating stops without times.
fn fill_times(
    parsed: &[Option<(ServiceTime, ServiceTime)>],
    start: ServiceTime,
) -> Vec<(i32, i32)> {
    let mut out: Vec<(i32, i32)> = Vec::with_capacity(parsed.len());
    for (i, p) in parsed.iter().enumerate() {
        let v = p.map(|(a, d)| (a - start, d - start)).unwrap_or_else(|| {
            let prev = out[i - 1].1;
            match parsed[i..].iter().position(Option::is_some) {
                Some(n) => {
                    let next = parsed[i + n].unwrap().0 - start;
                    let t = prev + (next - prev) / (n as i32 + 1);
                    (t, t)
                }
                None => (prev, prev),
            }
        });
        out.push(v);
    }
    out
}

/// Splits each block label into groups of services that run on a common date.
fn build_blocks(net: &mut Network, labels: HashMap<String, Vec<TripIx>>) {
    let days: BTreeSet<i64> = net
        .services
        .iter()
        .flat_map(|s| {
            let range = (s.start_date > 0)
                .then(|| days_from_civil(s.start_date)..=days_from_civil(s.end_date));
            range
                .into_iter()
                .flatten()
                .chain(s.added.iter().map(|&d| days_from_civil(d)))
        })
        .collect();
    let active: HashSet<Vec<usize>> = days
        .iter()
        .map(|&day| {
            // 1970-01-01 was a Thursday.
            let dow = (day + 3).rem_euclid(7) as usize;
            net.services
                .iter()
                .enumerate()
                .filter(|(_, s)| {
                    let is = |l: &[u32]| l.iter().any(|&d| days_from_civil(d) == day);
                    let regular = s.start_date > 0
                        && (days_from_civil(s.start_date)..=days_from_civil(s.end_date))
                            .contains(&day)
                        && s.weekdays[dow];
                    is(&s.added) || (regular && !is(&s.removed))
                })
                .map(|(i, _)| i)
                .collect()
        })
        .collect();

    let mut labels: Vec<_> = labels.into_iter().collect();
    labels.sort();
    for (label, trips) in labels {
        let used: BTreeSet<usize> = trips
            .iter()
            .map(|t| net.trips[t.ix()].service.ix())
            .collect();
        let mut group: HashMap<usize, usize> = used.iter().map(|&s| (s, s)).collect();
        for day in &active {
            let on: Vec<_> = day.iter().filter(|s| used.contains(s)).collect();
            if let Some(first) = on.first() {
                let to = group[*first];
                for s in &on {
                    let from = group[*s];
                    group
                        .values_mut()
                        .filter(|g| **g == from)
                        .for_each(|g| *g = to);
                }
            }
        }
        let roots: BTreeSet<usize> = group.values().copied().collect();
        for root in roots {
            let ix = BlockIx(net.blocks.len() as u32);
            let mut mine: Vec<TripIx> = trips
                .iter()
                .copied()
                .filter(|t| group[&net.trips[t.ix()].service.ix()] == root)
                .collect();
            mine.sort_by_key(|t| (net.trips[t.ix()].start, t.0));
            for t in &mine {
                net.trips[t.ix()].block = ix;
            }
            net.blocks.push(Block {
                label: label.clone(),
                services: used
                    .iter()
                    .filter(|s| group[s] == root)
                    .map(|&s| ServiceIx(s as u32))
                    .collect(),
                trips: mine,
            });
        }
    }
}
