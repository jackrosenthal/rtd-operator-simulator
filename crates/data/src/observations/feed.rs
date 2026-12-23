//! Schedules as they were at each point in the observed history.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use glam::DVec2;
use rusqlite::Connection;

/// A period with one version of the static feed.
pub struct Epoch {
    /// Unix time when the snapshots first held this version.
    pub start: i64,
    pub end: i64,
    /// File name to blob id.
    files: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DayType {
    Weekday,
    Saturday,
    Sunday,
}

impl DayType {
    pub fn name(self) -> &'static str {
        match self {
            DayType::Weekday => "weekday",
            DayType::Saturday => "saturday",
            DayType::Sunday => "sunday",
        }
    }
}

pub struct Service {
    pub day_type: DayType,
    weekdays: [bool; 7],
    start: u32,
    end: u32,
    added: Vec<u32>,
    removed: Vec<u32>,
}

impl Service {
    pub fn runs(&self, date: u32) -> bool {
        let day = civil(date).weekday().to_monday_zero_offset() as usize;
        self.added.contains(&date)
            || (self.start..=self.end).contains(&date)
                && self.weekdays[day]
                && !self.removed.contains(&date)
    }
}

pub fn civil(date: u32) -> jiff::civil::Date {
    let (y, m, d) = (date / 10000, date / 100 % 100, date % 100);
    jiff::civil::date(y as i16, m as i8, d as i8)
}

#[derive(Clone, Copy, Debug)]
pub struct StopTime {
    seq: u16,
    pub stop: u32,
    pub arrive: i32,
    pub depart: i32,
    /// Meters along the shape.
    pub dist: f32,
    pub timepoint: bool,
}

pub struct Trip {
    pub route: Arc<str>,
    pub direction: u8,
    pub block: Arc<str>,
    pub service: Arc<str>,
    pub shape: u32,
    pub rail: bool,
    pub stops: Arc<Vec<StopTime>>,
}

pub struct Feed {
    pub trips: HashMap<u32, Trip>,
    pub shapes: HashMap<u32, Vec<(DVec2, f32)>>,
    pub services: HashMap<Arc<str>, Service>,
}

pub fn epochs(db: &Connection) -> Result<Vec<Epoch>> {
    let mut query = db.prepare("SELECT time, name, blob FROM feed_file ORDER BY time")?;
    let mut rows = query.query([])?;
    let mut epochs: Vec<Epoch> = vec![];
    while let Some(r) = rows.next()? {
        let (start, name, blob): (i64, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
        if epochs.last().is_none_or(|e| e.start != start) {
            let files = epochs.last().map(|e| e.files.clone()).unwrap_or_default();
            if let Some(e) = epochs.last_mut() {
                e.end = start;
            }
            epochs.push(Epoch {
                start,
                end: i64::MAX,
                files,
            });
        }
        epochs.last_mut().unwrap().files.insert(name, blob);
    }
    // While the history is partly extracted, some versions lack files.
    epochs.retain(|e| {
        [
            "calendar.txt",
            "calendar_dates.txt",
            "routes.txt",
            "shapes.txt",
            "stop_times.txt",
            "trips.txt",
        ]
        .iter()
        .all(|f| e.files.contains_key(*f))
    });
    Ok(epochs)
}

impl Epoch {
    fn csv(&self, feeds: &Path, name: &str) -> Result<Vec<u8>> {
        let blob = self.files.get(name).with_context(|| format!("no {name}"))?;
        let path = feeds.join(format!("{blob}.zst"));
        let file = std::fs::File::open(&path).with_context(|| path.display().to_string())?;
        Ok(zstd::decode_all(file)?)
    }

    pub fn trips_blob(&self) -> &str {
        &self.files["trips.txt"]
    }

    pub fn trip_ids(&self, feeds: &Path) -> Result<HashSet<u32>> {
        let mut ids = HashSet::new();
        read(&self.csv(feeds, "trips.txt")?, ["trip_id"], |[id]| {
            ids.insert(id.parse()?);
            Ok(())
        })?;
        Ok(ids)
    }

    /// First day of the service period, which identifies the runboard.
    pub fn runboard(&self, feeds: &Path) -> Result<u32> {
        let mut date = 0;
        read(
            &self.csv(feeds, "feed_info.txt")?,
            ["feed_start_date"],
            |[d]| {
                date = d.parse()?;
                Ok(())
            },
        )?;
        Ok(date)
    }

    pub fn load(&self, feeds: &Path) -> Result<Feed> {
        let mut services: HashMap<Arc<str>, Service> = HashMap::new();
        let columns = ["service_id", "start_date", "end_date", "monday", "tuesday"];
        let calendar = self.csv(feeds, "calendar.txt")?;
        let mut days: HashMap<String, Vec<bool>> = HashMap::new();
        let names = [
            "service_id",
            "wednesday",
            "thursday",
            "friday",
            "saturday",
            "sunday",
        ];
        read(&calendar, names, |[id, rest @ ..]| {
            days.insert(id.to_owned(), rest.iter().map(|d| *d == "1").collect());
            Ok(())
        })?;
        read(&calendar, columns, |[id, start, end, mon, tue]| {
            let rest = &days[id];
            let weekdays = [
                mon == "1",
                tue == "1",
                rest[0],
                rest[1],
                rest[2],
                rest[3],
                rest[4],
            ];
            services.insert(
                id.into(),
                Service {
                    day_type: match weekdays {
                        [.., false, false] => DayType::Weekday,
                        [.., true, false] => DayType::Saturday,
                        _ => DayType::Sunday,
                    },
                    weekdays,
                    start: start.parse()?,
                    end: end.parse()?,
                    added: vec![],
                    removed: vec![],
                },
            );
            Ok(())
        })?;
        read(
            &self.csv(feeds, "calendar_dates.txt")?,
            ["service_id", "date", "exception_type"],
            |[id, date, kind]| {
                if let Some(s) = services.get_mut(id) {
                    let list = if kind == "1" {
                        &mut s.added
                    } else {
                        &mut s.removed
                    };
                    list.push(date.parse()?);
                }
                Ok(())
            },
        )?;

        let mut names: HashSet<Arc<str>> = HashSet::new();
        let mut intern = |s: &str| match names.get(s) {
            Some(n) => n.clone(),
            None => {
                names.insert(s.into());
                names.get(s).unwrap().clone()
            }
        };
        let mut rail: HashSet<String> = HashSet::new();
        let routes = self.csv(feeds, "routes.txt")?;
        read(&routes, ["route_id", "route_type"], |[id, kind]| {
            if kind != "3" {
                rail.insert(id.to_owned());
            }
            Ok(())
        })?;
        let mut trips = HashMap::new();
        read(
            &self.csv(feeds, "trips.txt")?,
            [
                "trip_id",
                "route_id",
                "direction_id",
                "block_id",
                "service_id",
                "shape_id",
            ],
            |[id, route, direction, block, service, shape]| {
                let block = block.split_whitespace().collect::<Vec<_>>().join(" ");
                let trip = Trip {
                    route: intern(route),
                    direction: direction.parse().unwrap_or(0),
                    block: intern(&block),
                    service: intern(service),
                    shape: shape.parse().unwrap_or(0),
                    rail: rail.contains(route),
                    stops: Arc::default(),
                };
                trips.insert(id.parse()?, trip);
                Ok(())
            },
        )?;
        read(
            &self.csv(feeds, "stop_times.txt")?,
            [
                "trip_id",
                "stop_sequence",
                "stop_id",
                "arrival_time",
                "departure_time",
                "shape_dist_traveled",
                "timepoint",
            ],
            |[trip, seq, stop, arrive, depart, dist, timepoint]| {
                if let Some(t) = trips.get_mut(&trip.parse()?) {
                    Arc::get_mut(&mut t.stops).unwrap().push(StopTime {
                        seq: seq.parse()?,
                        stop: stop_number(stop)?,
                        arrive: clock_or_blank(arrive)?,
                        depart: clock_or_blank(depart)?,
                        dist: dist.parse().unwrap_or(f32::NAN),
                        timepoint: timepoint == "1",
                    });
                }
                Ok(())
            },
        )?;
        for t in trips.values_mut() {
            Arc::get_mut(&mut t.stops).unwrap().sort_by_key(|s| s.seq);
        }
        trips.retain(|_, t| t.stops.len() > 1);

        let mut points: HashMap<u32, Vec<(u32, DVec2, f32)>> = HashMap::new();
        read(
            &self.csv(feeds, "shapes.txt")?,
            [
                "shape_id",
                "shape_pt_sequence",
                "shape_pt_lat",
                "shape_pt_lon",
                "shape_dist_traveled",
            ],
            |[shape, seq, lat, lon, dist]| {
                points.entry(shape.parse()?).or_default().push((
                    seq.parse()?,
                    rtd_core::geo::project(lat.parse()?, lon.parse()?),
                    dist.parse().unwrap_or(f32::NAN),
                ));
                Ok(())
            },
        )?;
        let shapes: HashMap<u32, Vec<(DVec2, f32)>> = points
            .into_iter()
            .map(|(id, mut points)| {
                points.sort_by_key(|p| p.0);
                let mut shape: Vec<_> = points.into_iter().map(|p| (p.1, p.2)).collect();
                if shape.iter().any(|p| p.1.is_nan()) {
                    shape[0].1 = 0.0;
                    for i in 1..shape.len() {
                        let (from, dist) = shape[i - 1];
                        shape[i].1 = dist + from.distance(shape[i].0) as f32;
                    }
                }
                (id, shape)
            })
            .collect();

        let mut positions: HashMap<u32, DVec2> = HashMap::new();
        if trips
            .values()
            .any(|t| t.stops.iter().any(|s| s.dist.is_nan()))
        {
            read(
                &self.csv(feeds, "stops.txt")?,
                ["stop_id", "stop_lat", "stop_lon"],
                |[id, lat, lon]| {
                    let pos = rtd_core::geo::project(lat.parse()?, lon.parse()?);
                    positions.insert(stop_number(id)?, pos);
                    Ok(())
                },
            )?;
        }
        let mut placed: HashMap<(u32, Vec<u32>), Option<Vec<f32>>> = HashMap::new();
        trips.retain(|_, t| {
            let stops = Arc::get_mut(&mut t.stops).unwrap();
            if stops.iter().any(|s| s.dist.is_nan()) {
                let key = (t.shape, stops.iter().map(|s| s.stop).collect());
                let dists = placed.entry(key).or_insert_with_key(|(shape, stops)| {
                    let stops: Option<Vec<_>> =
                        stops.iter().map(|s| positions.get(s).copied()).collect();
                    place(shapes.get(shape)?, &stops?)
                });
                let Some(dists) = dists else { return false };
                for (s, d) in stops.iter_mut().zip(dists) {
                    s.dist = *d;
                }
            }
            fill_blanks(stops);
            true
        });
        Ok(Feed {
            trips,
            shapes,
            services,
        })
    }
}

/// Distance of each stop along the shape.  Of the places where the shape passes
/// near each stop, chooses the closest set which keeps the stops in order.
fn place(shape: &[(DVec2, f32)], stops: &[DVec2]) -> Option<Vec<f32>> {
    // (distance along, cost of the best path here, index of the path's last place)
    let mut places: Vec<Vec<(f32, f64, usize)>> = vec![];
    for stop in stops {
        let near: Vec<(f32, f64)> = shape
            .windows(2)
            .map(|w| {
                let along = w[1].0 - w[0].0;
                let t = (*stop - w[0].0).dot(along) / along.length_squared().max(1e-9);
                let t = t.clamp(0.0, 1.0);
                let dist = w[0].1 + (w[1].1 - w[0].1) * t as f32;
                (dist, stop.distance_squared(w[0].0 + along * t))
            })
            .collect();
        let least = near.iter().map(|n| n.1).fold(f64::MAX, f64::min);
        let mut options = vec![];
        for (i, n) in near.iter().enumerate() {
            let lower = |j: Option<&(f32, f64)>| j.is_some_and(|m| m.1 < n.1);
            let local =
                !lower(i.checked_sub(1).and_then(|i| near.get(i))) && !lower(near.get(i + 1));
            if !local || n.1.sqrt() > least.sqrt() + 100.0 {
                continue;
            }
            let from = match places.last() {
                None => Some((0.0, 0)),
                Some(before) => before
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.0 <= n.0 + 1.0)
                    .map(|(j, p)| (p.1, j))
                    .min_by(|a, b| a.0.total_cmp(&b.0)),
            };
            if let Some((cost, j)) = from {
                options.push((n.0, cost + n.1, j));
            }
        }
        places.push(options);
    }
    let last = places.last()?.iter().enumerate();
    let mut i = last.min_by(|a, b| a.1.1.total_cmp(&b.1.1))?.0;
    let mut dists = vec![];
    for options in places.iter().rev() {
        dists.push(options[i].0);
        i = options[i].2;
    }
    dists.reverse();
    Some(dists)
}

const BLANK: i32 = i32::MIN;

fn clock_or_blank(text: &str) -> Result<i32> {
    if text.is_empty() {
        Ok(BLANK)
    } else {
        clock(text)
    }
}

/// Some versions give times only at timepoints.  Fills the others by distance.
fn fill_blanks(stops: &mut [StopTime]) {
    let mut last = 0;
    for i in 1..stops.len() {
        if stops[i].arrive == BLANK {
            continue;
        }
        let (a, b) = (stops[last], stops[i]);
        for s in &mut stops[last + 1..i] {
            let t = (s.dist - a.dist) / (b.dist - a.dist).max(1.0);
            s.arrive = a.depart + ((b.arrive - a.depart) as f32 * t) as i32;
            s.depart = s.arrive;
        }
        last = i;
    }
}

/// Reads a stop id.  A few versions of the feed carry ids such as
/// `11056_merged_115532088`.
fn stop_number(id: &str) -> Result<u32> {
    Ok(id.split('_').next().unwrap_or(id).parse()?)
}

/// Seconds since the service day began.
fn clock(text: &str) -> Result<i32> {
    let mut parts = text.trim().splitn(3, ':').map(|p| p.parse::<i32>());
    let mut next = || parts.next().context("time")?.context("time");
    Ok(next()? * 3600 + next()? * 60 + next()?)
}

/// Calls `visit` with the named columns of each row.
fn read<const N: usize>(
    data: &[u8],
    columns: [&str; N],
    mut visit: impl FnMut([&str; N]) -> Result<()>,
) -> Result<()> {
    let mut reader = csv::Reader::from_reader(data);
    let header = reader.headers()?.clone();
    let mut index = [0; N];
    for (i, c) in index.iter_mut().zip(columns) {
        *i = header
            .iter()
            .position(|h| h == c)
            .with_context(|| format!("no column {c}"))?;
    }
    let mut row = csv::StringRecord::new();
    while reader.read_record(&mut row)? {
        visit(index.map(|i| &row[i])).with_context(|| format!("{row:?}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_keep_their_order_on_a_shape_which_doubles_back() {
        let shape = [
            (DVec2::new(0.0, 0.0), 0.0),
            (DVec2::new(1000.0, 0.0), 1000.0),
            (DVec2::new(1000.0, 10.0), 1010.0),
            (DVec2::new(0.0, 10.0), 2010.0),
        ];
        // The first and last stops stand together, nearer the outbound side.
        let stops = [
            DVec2::new(200.0, -5.0),
            DVec2::new(900.0, 15.0),
            DVec2::new(200.0, -5.0),
        ];
        assert_eq!(place(&shape, &stops).unwrap(), [200.0, 1110.0, 1810.0]);
    }

    #[test]
    fn blank_times_follow_distance() {
        let stop = |dist, arrive, depart| StopTime {
            seq: 0,
            stop: 0,
            arrive,
            depart,
            dist,
            timepoint: false,
        };
        let mut stops = [
            stop(0.0, 100, 100),
            stop(250.0, BLANK, BLANK),
            stop(500.0, BLANK, BLANK),
            stop(1000.0, 500, 560),
            stop(1100.0, 600, 600),
        ];
        fill_blanks(&mut stops);
        let times: Vec<_> = stops.iter().map(|s| (s.arrive, s.depart)).collect();
        assert_eq!(
            times,
            [(100, 100), (200, 200), (300, 300), (500, 560), (600, 600)]
        );
    }
}
