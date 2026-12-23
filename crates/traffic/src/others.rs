//! Buses of other operators which share streets and stops with RTD, as a
//! schedule like RTD's.  The times come from the operators' public
//! timetables, and the way between stops is computed.

use std::sync::Arc;

use anyhow::{Context, Result};
use glam::{DVec2, DVec3};
use jiff::civil::Date;
use rtd_core::geo;
use rtd_core::network::*;
use rtd_core::time::ServiceTime;
use rtd_schedule::curated::{Assignment, Garage};
use rtd_schedule::{Confidence, Curated, Day, GarageIx, Schedule};
use rtd_world::{Driver as Router, RoadPath, World};
use serde::Deserialize;

/// A bus of another operator.
#[derive(Clone, Debug, PartialEq)]
pub struct Visitor {
    /// `hop` or `flex`.
    pub operator: String,
    pub route: String,
    pub sign: String,
    pub color: [u8; 3],
    /// Name of the stop being served or approached.
    pub next_stop: String,
}

impl Visitor {
    pub(crate) fn new(net: &Network, trip: TripIx) -> Self {
        let pattern = &net.patterns[net.trips[trip.ix()].pattern.ix()];
        let route = &net.routes[pattern.route.ix()];
        Self {
            operator: route.long_name.clone(),
            route: route.short_name.clone(),
            sign: pattern.headsign.clone(),
            color: route.color,
            next_stop: String::new(),
        }
    }

    pub(crate) fn follow(&mut self, net: &Network, trip: TripIx, stop: usize) {
        let pattern = &net.patterns[net.trips[trip.ix()].pattern.ix()];
        let name = &net.stops[pattern.stops[stop].stop.ix()].name;
        if self.sign != pattern.headsign {
            *self = Self::new(net, trip);
        }
        if self.next_stop != *name {
            self.next_stop.clone_from(name);
        }
    }
}

#[derive(Deserialize)]
struct File {
    operator: Vec<Operator>,
    line: Vec<Line>,
    block: Vec<Trips>,
}

#[derive(Deserialize)]
struct Operator {
    id: String,
    name: String,
    night: [f64; 2],
    confidence: Confidence,
    /// First and last month and day of times when the Saturday trips run on
    /// weekdays.
    #[serde(default)]
    breaks: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct Line {
    id: String,
    operator: String,
    route: String,
    sign: String,
    color: [u8; 3],
    confidence: Confidence,
    stops: Vec<Call>,
}

#[derive(Deserialize)]
struct Call {
    name: String,
    at: [f64; 2],
    /// After the start; `None` between timepoints.
    minute: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Days {
    Weekday,
    Saturday,
    Sunday,
}

#[derive(Deserialize)]
struct Trips {
    days: Days,
    /// Line and start, e.g., `hop-cw 07:00`.
    trips: Vec<String>,
}

impl Operator {
    fn days(&self, date: Date, holiday: bool) -> Days {
        let today = format!("{:02}-{:02}", date.month(), date.day());
        let away = self.breaks.iter().any(|(a, b)| (a..=b).contains(&&today));
        match date.weekday().to_monday_zero_offset() {
            6 => Days::Sunday,
            _ if holiday => Days::Sunday,
            5 => Days::Saturday,
            _ if away => Days::Saturday,
            _ => Days::Weekday,
        }
    }
}

/// Everything other operators run on the date of RTD's day.
pub(crate) fn day(world: &World, rtd: &Day) -> Result<Arc<Day>> {
    let file: File = rtd_core::assets::load("traffic/others.toml")?;
    let mut net = Network::default();
    net.services.push(Service {
        id: "today".into(),
        weekdays: [true; 7],
        start_date: 0,
        end_date: 99_999_999,
        added: vec![],
        removed: vec![],
    });
    let mut curated = Curated::load()?;
    curated.garages.clear();
    curated.specs.clear();
    for o in &file.operator {
        curated.garages.push(Garage {
            mode: Mode::Bus,
            id: o.id.clone(),
            name: o.name.clone(),
            pos: geo::project(o.night[0], o.night[1]).extend(0.0),
            confidence: o.confidence,
        });
    }
    let mut known = vec![];
    for l in &file.line {
        let operator = file
            .operator
            .iter()
            .position(|o| o.id == l.operator)
            .with_context(|| format!("no operator {}", l.operator))?;
        let today = file.operator[operator].days(rtd.date, rtd.holiday);
        known.push(today);
        curated.routes.insert(
            l.id.clone(),
            Assignment {
                garage: Some(GarageIx(operator as u16)),
                vehicles: vec![],
                alternates: vec![],
                confidence: l.confidence,
            },
        );
        l.lay(world, rtd, &mut net)
            .with_context(|| format!("no way along {}", l.id))?;
    }
    for (k, b) in file.block.iter().enumerate() {
        let block = BlockIx(net.blocks.len() as u32);
        let mut trips = vec![];
        for t in &b.trips {
            let bad = || format!("a trip like {t}");
            let (id, clock) = t.split_once(' ').with_context(bad)?;
            let (h, m) = clock.split_once(':').with_context(bad)?;
            let line = file.line.iter().position(|l| l.id == id);
            let line = line.with_context(bad)?;
            if known[line] != b.days {
                continue;
            }
            trips.push(TripIx(net.trips.len() as u32));
            net.trips.push(Trip {
                id: format!("{k} {t}"),
                pattern: PatternIx(line as u32),
                timing: TimingIx(line as u32),
                start: ServiceTime((h.parse::<i32>()? * 60 + m.parse::<i32>()?) * 60),
                service: ServiceIx(0),
                block,
            });
        }
        if !trips.is_empty() {
            net.blocks.push(Block {
                label: format!("{k}"),
                services: vec![ServiceIx(0)],
                trips,
            });
        }
    }
    Ok(Arc::new(Schedule::new(net, curated).day(rtd.date)))
}

impl Line {
    /// Adds the route, stops, shape, pattern, and timing.
    fn lay(&self, world: &World, rtd: &Day, net: &mut Network) -> Option<()> {
        let stops = &rtd.schedule.net.stops;
        let places: Vec<DVec3> = self
            .stops
            .iter()
            .map(|c| {
                let p = geo::project(c.at[0], c.at[1]);
                let away = |s: &Stop| DVec2::new(s.pos[0] as f64, s.pos[1] as f64).distance(p);
                let near = stops
                    .iter()
                    .min_by(|a, b| away(a).total_cmp(&away(b)))
                    .map_or(0.0, |s| s.pos[2] as f64);
                p.extend(near)
            })
            .collect();
        let (path, along) = way(world, &places)?;
        let first = net.stops.len() as u32;
        let ix = net.patterns.len() as u32;
        net.stops
            .extend(self.stops.iter().zip(&places).map(|(c, p)| Stop {
                id: c.name.clone(),
                name: c.name.clone(),
                desc: String::new(),
                pos: p.as_vec3().to_array(),
                gate: None,
                parent: None,
                is_station: false,
                wheelchair: true,
            }));
        net.routes.push(Route {
            id: self.id.clone(),
            short_name: self.route.clone(),
            long_name: self.operator.clone(),
            mode: Mode::Bus,
            color: self.color,
            text_color: [255; 3],
        });
        net.shapes.push(Shape {
            id: self.id.clone(),
            path: path.points.iter().map(|p| p.as_vec3().to_array()).collect(),
            dist: path.dist.iter().map(|&d| d as f32).collect(),
            legs: path.legs.clone(),
        });
        net.patterns.push(Pattern {
            route: RouteIx(ix),
            direction: 0,
            headsign: self.sign.clone(),
            shape: ShapeIx(ix),
            stops: (first..)
                .zip(&along)
                .zip(&self.stops)
                .map(|((s, &dist), c)| PatternStop {
                    stop: StopIx(s),
                    dist: dist as f32,
                    timepoint: c.minute.is_some(),
                    pickup: true,
                    drop_off: true,
                })
                .collect(),
        });
        let timed: Vec<(f64, f64)> = along
            .iter()
            .zip(&self.stops)
            .filter_map(|(&d, c)| Some((d, c.minute? * 60.0)))
            .collect();
        net.timings.push(Timing(
            along
                .iter()
                .map(|&d| {
                    let i = timed
                        .partition_point(|t| t.0 <= d)
                        .clamp(1, timed.len() - 1);
                    let ((a, s), (b, e)) = (timed[i - 1], timed[i]);
                    let t = (s + (e - s) * (d - a) / (b - a).max(1.0)) as i32;
                    (t, t)
                })
                .collect(),
        ));
        Some(())
    }
}

/// The way past places in order, and the distance of each.
fn way(world: &World, places: &[DVec3]) -> Option<(RoadPath, Vec<f64>)> {
    let mut whole: Option<rtd_world::Route> = None;
    let mut along = vec![0.0];
    let mut heading = None;
    let mut from = places[0];
    for &to in &places[1..] {
        let leg = world.route_from(from, heading, to, Router::Bus)?;
        let path = world.route_path(&leg, Router::Bus);
        let end = path.length();
        along.push(along[along.len() - 1] + end);
        let (p, h) = path.at(end);
        (from, heading) = (p, Some(h));
        whole = Some(match whole {
            None => leg,
            Some(mut w) => {
                let joined = w.edges.last() == leg.edges.first();
                w.edges.extend(&leg.edges[usize::from(joined)..]);
                w.to = leg.to;
                w
            }
        });
    }
    let path = world.route_path(&whole?, Router::Bus);
    let scale = path.length() / along[along.len() - 1].max(1.0);
    let mut last = 0.0;
    for (d, p) in along.iter_mut().zip(places) {
        let guess = *d * scale;
        let within = (guess - 60.0).max(last)..(guess + 60.0).max(last + 1.0);
        *d = path.project(p.truncate(), within).0.max(last);
        last = *d;
    }
    Some((path, along))
}
