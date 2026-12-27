//! Measures delays, jams, and the cost of a step around a place.
//!
//! ```sh
//! cargo run --release -p rtd-traffic --example measure -- \
//!     --at 39.7402,-104.9872 --time 17:00 --minutes 15 --seeds 2
//! ```

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use clap::Parser;
use glam::{DVec2, DVec3, Vec3};
use rtd_core::geo;
use rtd_core::pack::DataArgs;
use rtd_core::world::{LaneKind, RoadGraph};
use rtd_schedule::Schedule;
use rtd_traffic::{Activity, Config, DT, Kind, Player, Traffic, Vehicle, VehicleId, Weather};
use rtd_world::{StreamConfig, World};

/// Steps between two looks for touches.
const EVERY: usize = 5;

#[derive(Parser)]
struct Args {
    /// Latitude and longitude of the center.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    at: Vec<f64>,
    #[arg(long, default_value = "17:00")]
    time: String,
    #[arg(long, default_value = "2026-10-14")]
    date: jiff::civil::Date,
    #[arg(long, default_value_t = 15.0)]
    minutes: f64,
    #[arg(long, default_value_t = 1)]
    seeds: u64,
    /// Multiplies how far from the center traffic runs.
    #[arg(long, default_value_t = 1.0)]
    span: f64,
    /// Meters farther where RTD's buses and trains appear.
    #[arg(long, default_value_t = 0.0)]
    buses: f64,
    #[arg(long, default_value_t = 0.0)]
    trains: f64,
    /// Limit on vehicles apart from RTD's.
    #[arg(long, default_value_t = Config::default().vehicles)]
    vehicles: usize,
    /// Lists the longest waits, and the slowest steps.
    #[arg(long)]
    verbose: bool,
    /// Within this many meters of the center, counts vehicles which touch, and
    /// vehicles in lanes which run against them.
    #[arg(long)]
    check: Option<f64>,
    #[command(flatten)]
    data: DataArgs,
}

/// CPU time of this thread in milliseconds, which other programs hardly
/// change.  Zero where the system does not tell.
fn cpu() -> f64 {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    let nanos = text.split(' ').next().and_then(|t| t.parse::<f64>().ok());
    nanos.unwrap_or(0.0) / 1e6
}

/// Observed seconds between two stops on weekdays, by band.
fn observed() -> Result<HashMap<(String, String, String), f64>> {
    let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
    let text = std::fs::read_to_string(format!("{assets}/service/segment_speeds.csv"))?;
    let mut out = HashMap::new();
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        if let [from, to, "weekday", band, _, _, seconds, _] = f[..] {
            out.insert((from.into(), to.into(), band.into()), seconds.parse()?);
        }
    }
    Ok(out)
}

/// The parts of traffic lanes near a place.
struct Lanes(Vec<Piece>);

struct Piece {
    a: DVec3,
    z: DVec3,
    /// Unit vector the way traffic runs.
    way: DVec2,
    half: f64,
}

impl Lanes {
    fn near(roads: &RoadGraph, center: DVec2, reach: f64) -> Self {
        let mut out = Vec::new();
        for e in &roads.edges {
            for p in e.points.windows(2) {
                let [a, z] = [p[0], p[1]].map(|p| Vec3::from(p).as_dvec3());
                let along = (z - a).truncate().normalize_or_zero();
                let far = a.truncate().distance(center) > reach + a.distance(z);
                if far || along == DVec2::ZERO {
                    continue;
                }
                for (i, l) in e.lanes.iter().enumerate() {
                    if !matches!(l.kind, LaneKind::Drive | LaneKind::Bus | LaneKind::Express) {
                        continue;
                    }
                    let aside = (-along.perp() * f64::from(e.lane_offset(i))).extend(0.0);
                    out.push(Piece {
                        a: a + aside,
                        z: z + aside,
                        way: if l.forward { along } else { -along },
                        half: f64::from(l.width) / 2.0,
                    });
                }
            }
        }
        Self(out)
    }

    /// Whether every lane at a place runs against a heading.
    fn against(&self, at: DVec3, heading: DVec2) -> bool {
        let mut against = false;
        for l in &self.0 {
            let d = l.z - l.a;
            let t = (at - l.a).truncate().dot(d.truncate()) / d.truncate().length_squared();
            let gap = at - (l.a + d * t.clamp(0.0, 1.0));
            if gap.truncate().length() > l.half || gap.z.abs() > 3.0 {
                continue;
            }
            if l.way.dot(heading) > -0.6 {
                return false;
            }
            against = true;
        }
        against
    }
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    let last = sorted.len().saturating_sub(1);
    sorted
        .get((last as f64 * q) as usize)
        .copied()
        .unwrap_or(0.0)
}

fn main() -> Result<()> {
    let args = Args::parse();
    let [lat, lon] = args.at[..] else {
        bail!("--at takes a latitude and a longitude");
    };
    let data = args.data.dir.clone();
    if args.verbose {
        // Says which vehicles leave a jam.
        tracing_subscriber::fmt()
            .with_env_filter("rtd_traffic::traffic=debug")
            .without_time()
            .with_ansi(false)
            .init();
    }
    let world = World::load(&data, StreamConfig::default())?;
    let schedule = Schedule::load(&data)?;
    let observed = observed()?;
    let day = Arc::new(schedule.day(args.date));
    let net = &schedule.net;
    let center: DVec2 = geo::project(lat, lon);
    let (h, m) = args
        .time
        .split_once(':')
        .context("--time takes hours and minutes")?;
    let start = h.parse::<f64>()? * 3600.0 + m.parse::<f64>()? * 60.0;
    let band = match start / 3600.0 {
        h if h < 6.0 => "early",
        h if h < 9.0 => "am",
        h if h < 15.0 => "midday",
        h if h < 19.0 => "pm",
        h if h < 22.0 => "evening",
        _ => "night",
    };
    let player = Player::observer(center.extend(1600.0));
    let lanes = args
        .check
        .map(|reach| (reach, Lanes::near(&world.roads, center, reach)));
    let place = |p: DVec2| {
        let (lat, lon) = geo::unproject(p);
        format!("{lat:.5},{lon:.5}")
    };
    for seed in 1..=args.seeds {
        let config = Config {
            seed,
            span: args.span,
            buses: args.buses,
            trains: args.trains,
            vehicles: args.vehicles,
            ..Config::default()
        };
        let mut traffic = Traffic::new(&world, day.clone(), config);
        let mut steps = Vec::new();
        let (mut removed, mut count, mut hours) = (0, 0, 0.0);
        // Seconds of standing in traffic, with the place.
        let mut waits: HashMap<VehicleId, (f64, DVec2, Kind)> = HashMap::new();
        let mut long: Vec<(f64, DVec2, Kind, VehicleId)> = Vec::new();
        // What each vehicle said a minute into the wait.
        let mut why: HashMap<VehicleId, String> = HashMap::new();
        let mut last: HashMap<VehicleId, (String, usize, f64)> = HashMap::new();
        let mut legs: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
        // Vehicles which passed the place, and the seconds of touches and of
        // driving against the lanes.
        let mut seen: HashSet<VehicleId> = HashSet::new();
        let mut touches: BTreeMap<(u32, u32), (f64, String)> = BTreeMap::new();
        let mut wrong: BTreeMap<u32, (f64, String)> = BTreeMap::new();
        for tick in 0..(args.minutes * 60.0 / DT) as usize {
            let time = start + tick as f64 * DT;
            let before = cpu();
            traffic.step(&world, time, &Weather::default(), &player);
            steps.push((cpu() - before, tick));
            removed += traffic.work().jams;
            count += traffic.vehicles().len();
            hours += traffic.vehicles().len() as f64 * DT / 3600.0;
            if let Some((reach, lanes)) = &lanes
                && tick % EVERY == 0
            {
                let here: Vec<&Vehicle> = (traffic.vehicles().iter())
                    .filter(|v| v.presence >= 1.0)
                    .filter(|v| v.front().truncate().distance(center) < *reach)
                    .collect();
                let step = EVERY as f64 * DT;
                for (i, v) in here.iter().enumerate() {
                    seen.insert(v.id);
                    let middle = v.sections[0].rect().center.extend(v.front().z);
                    if v.activity == Activity::Driving && lanes.against(middle, v.heading()) {
                        let say =
                            || format!("{:?} {} at {}", v.kind, v.id.0, place(middle.truncate()));
                        wrong.entry(v.id.0).or_insert_with(|| (0.0, say())).0 += step;
                    }
                    for o in &here[..i] {
                        if (v.front().z - o.front().z).abs() > 3.0 {
                            continue;
                        }
                        let deep = v.sections.iter().flat_map(|a| {
                            o.sections.iter().map(move |b| a.rect().overlap(&b.rect()))
                        });
                        if deep.fold(f64::NEG_INFINITY, f64::max) < 0.0 {
                            continue;
                        }
                        let say = || {
                            format!(
                                "{:?} {} and {:?} {} at {}, {:.1} and {:.1} m/s",
                                v.kind,
                                v.id.0,
                                o.kind,
                                o.id.0,
                                place(v.front().truncate()),
                                v.speed,
                                o.speed
                            )
                        };
                        let pair = (o.id.0.min(v.id.0), o.id.0.max(v.id.0));
                        touches.entry(pair).or_insert_with(|| (0.0, say())).0 += step;
                    }
                }
            }
            for v in traffic.vehicles() {
                let drives = v.activity == Activity::Driving && v.kind != Kind::Train;
                let w = waits
                    .entry(v.id)
                    .or_insert((0.0, v.front().truncate(), v.kind));
                if drives && v.front().truncate().distance(w.1) < 6.0 {
                    w.0 += DT;
                    if args.verbose && w.0 > 60.0 && w.0 - DT <= 60.0 {
                        why.insert(v.id, traffic.explain(v.id).unwrap_or_default());
                    }
                } else {
                    if w.0 > 60.0 {
                        long.push((w.0, w.1, w.2, v.id));
                    }
                    *w = (0.0, v.front().truncate(), v.kind);
                }
                let Some(s) = v.service.as_ref().filter(|s| s.on_trip) else {
                    continue;
                };
                if v.kind != Kind::Bus {
                    continue;
                }
                let trip = &net.trips[day.vehicle(s.vehicle).trips[s.trip].ix()];
                let stops = &net.patterns[trip.pattern.ix()].stops;
                match last.get(&v.id) {
                    Some((t, k, since)) if *t == trip.id && *k != s.next_stop => {
                        // The first change ends a part of a leg.
                        let whole = since.is_finite() && s.next_stop == k + 1 && s.next_stop >= 2;
                        if whole {
                            let id = |k: usize| net.stops[stops[k].stop.ix()].id.clone();
                            let key = (id(k - 1), id(*k), band.to_owned());
                            if let Some(&o) = observed.get(&key) {
                                let route = &net.patterns[trip.pattern.ix()].route;
                                legs.entry(net.routes[route.ix()].short_name.clone())
                                    .or_default()
                                    .push((time - since, o));
                            }
                        }
                        last.insert(v.id, (trip.id.clone(), s.next_stop, time));
                    }
                    Some((t, ..)) if *t == trip.id => {}
                    _ => {
                        last.insert(v.id, (trip.id.clone(), s.next_stop, f64::NAN));
                    }
                }
            }
        }
        long.extend(
            waits
                .iter()
                .filter(|w| w.1.0 > 60.0)
                .map(|(id, w)| (w.0, w.1, w.2, *id)),
        );
        long.sort_by(|a, b| b.0.total_cmp(&a.0));
        let over = |s: f64| long.iter().filter(|w| w.0 > s).count();
        println!(
            "seed {seed}: {removed} vehicles removed from jams in {hours:.0} vehicle hours, \
             {} vehicles on average",
            count / steps.len()
        );
        println!(
            "  waits over 60 s: {}, 120 s: {}, 200 s: {}, longest {:.0} s",
            over(60.0),
            over(120.0),
            over(200.0),
            long.first().map_or(0.0, |w| w.0)
        );
        if let Some((reach, _)) = &lanes {
            // Crossing a line for a moment is not driving on the wrong side.
            wrong.retain(|_, w| w.0 > 1.0);
            println!(
                "  within {reach:.0} m: {} vehicles, {} pairs touched, {} drove against the lanes",
                seen.len(),
                touches.len(),
                wrong.len()
            );
            for (s, text) in touches.values().chain(wrong.values()) {
                println!("    {s:.1} s: {text}");
            }
        }
        let (ours, theirs) = legs
            .values()
            .flatten()
            .fold((0.0, 0.0), |s, l| (s.0 + l.0, s.1 + l.1));
        println!(
            "  buses: {} legs between stops took {:.2} of the observed time",
            legs.values().map(Vec::len).sum::<usize>(),
            ours / f64::max(theirs, 1.0)
        );
        let opening = steps.remove(0).0;
        steps.sort_by(|a, b| a.0.total_cmp(&b.0));
        let times: Vec<f64> = steps.iter().map(|s| s.0).collect();
        println!(
            "  CPU ms per step: median {:.2}, 90% {:.2}, 99% {:.2}, 99.9% {:.2}, most {:.2}; \
             {} over 5; first {opening:.0}",
            quantile(&times, 0.5),
            quantile(&times, 0.9),
            quantile(&times, 0.99),
            quantile(&times, 0.999),
            quantile(&times, 1.0),
            times.iter().filter(|t| **t > 5.0).count()
        );
        if args.verbose {
            for (s, p, kind, id) in long.iter().take(60) {
                let why = why.get(id).map_or("", |w| w.trim());
                println!(
                    "  {kind:?} {} waited {s:.0} s at {}: {why}",
                    id.0,
                    place(*p)
                );
            }
            for (route, l) in &legs {
                let (a, b) = l.iter().fold((0.0, 0.0), |s, l| (s.0 + l.0, s.1 + l.1));
                println!("  route {route}: {} legs, {:.2}", l.len(), a / b);
            }
            for (ms, tick) in steps.iter().rev().take(20) {
                println!("  {ms:.1} ms at {:.1} s", *tick as f64 * DT);
            }
        }
    }
    Ok(())
}
