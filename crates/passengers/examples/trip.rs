//! Simulates one trip, and prints what its riders do and think.
//!
//! ```sh
//! cargo run --example trip -p rtd-passengers -- --route 15 --start 23:00
//! ```
//!
//! Without a network pack, the trip follows a short built-in pattern.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use anyhow::{Context, Result};
use clap::Parser;
use rtd_core::assets;
use rtd_core::network::{Network, TripIx};
use rtd_core::pack::{self, DataArgs};
use rtd_core::time::ServiceTime;
use rtd_passengers::scripted::{ScriptedDriver, Style, sample_plan};
use rtd_passengers::*;

#[derive(Parser)]
struct Args {
    #[arg(long, default_value = "15")]
    route: String,
    /// The first trip at or after this time.
    #[arg(long, default_value = "07:30")]
    start: String,
    #[arg(long, default_value_t = 0)]
    direction: u8,
    /// 0 is Monday.
    #[arg(long, default_value_t = 1)]
    weekday: u8,
    #[arg(long, default_value_t = 9)]
    month: u8,
    #[arg(long, default_value_t = 15)]
    day: u8,
    #[arg(long)]
    harsh: bool,
    /// Minutes behind schedule.
    #[arg(long, default_value_t = 0.0)]
    late: f64,
    #[arg(long, default_value_t = 16.0)]
    temperature: f32,
    /// Centimeters of new snow, and still snowing.
    #[arg(long, default_value_t = 0.0)]
    snow: f32,
    #[arg(long, default_value_t = 1)]
    seed: u64,
    #[arg(long, default_value_t = 1.0)]
    incidents: f32,
    /// Multiplier of average demand.
    #[arg(long, default_value_t = 1.0)]
    demand: f32,
    /// Print this many riders' whole trips.
    #[arg(long, default_value_t = 6)]
    watch: usize,
    #[arg(long, default_value = "gillig-lf40-6500")]
    vehicle: String,
    #[arg(long, default_value_t = 1)]
    cars: usize,
    #[command(flatten)]
    data: DataArgs,
}

fn find_trip(net: &Network, a: &Args, start: i32) -> Option<TripIx> {
    (0..net.trips.len())
        .filter(|i| {
            let t = &net.trips[*i];
            let p = &net.patterns[t.pattern.ix()];
            net.routes[p.route.ix()].short_name == a.route
                && p.direction == a.direction
                && net.services[t.service.ix()].weekdays[usize::from(a.weekday)]
                && t.start.0 >= start
        })
        .min_by_key(|i| net.trips[*i].start.0)
        .map(|i| TripIx(i as u32))
}

fn time(clock: f64) -> String {
    let s = clock as i64;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn who(r: &Rider) -> String {
    let p = &r.person;
    let bags: Vec<String> = r.bags.iter().map(|b| format!("{:?}", b.kind)).collect();
    format!(
        "{} {}, {}, {:?} to {}{}{}{}",
        p.given_name,
        p.family_name,
        p.age,
        p.purpose,
        r.journey.going_to,
        if p.mobility == Mobility::Unaided {
            String::new()
        } else {
            format!(", {:?}", p.mobility)
        },
        if p.vision == Vision::Typical {
            String::new()
        } else {
            format!(", {:?}", p.vision)
        },
        if bags.is_empty() {
            String::new()
        } else {
            format!(", bags {}", bags.join("+"))
        },
    )
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    let a = Args::parse();
    let start = ServiceTime::parse(&format!("{}:00", a.start))
        .context("--start takes HH:MM")?
        .0;
    let data = a.data.dir.clone();
    let net = pack::load::<Network>(&data.join("pack/network.bin")).ok();
    let plan = match &net {
        Some(net) => {
            let counts = demand::load(&data, net);
            let trip = find_trip(net, &a, start).context("no such trip")?;
            TripPlan::from_network(net, counts.as_ref(), trip, |_| None)
        }
        None => sample_plan(start),
    };
    let specs = assets::vehicle_specs()?;
    let spec = specs
        .iter()
        .find(|s| s.id == a.vehicle)
        .context("no such vehicle")?;
    let mut env = Environment {
        weekday: a.weekday,
        temperature: a.temperature,
        snowing: a.snow > 0.0,
        fresh_snow: a.snow,
        precipitation: if a.snow > 0.0 { 1.0 } else { 0.0 },
        event: None,
        ..Default::default()
    };
    env.set_season(a.month, a.day);
    let hour = start / 3600 % 24;
    env.dark = !(7..18).contains(&hour);
    let characters = Characters::load()?;
    let first = f64::from(plan.stops[0].departure.0);
    println!(
        "Route {} to {}, {}, {:?} counts, every {:.0} minutes, {:.1} average boardings, factor {:.2}",
        plan.route,
        plan.headsign,
        time(first),
        plan.basis,
        plan.headway / 60.0,
        plan.stops.iter().map(|s| s.boardings).sum::<f32>(),
        characters
            .route(&plan.route)
            .map_or(1.0, |r| r.demand(&env)),
    );
    if let Some(m) = characters.route(&plan.route).and_then(|r| r.mood(first)) {
        println!("Mood: {}", m.text);
    }

    let settings = Settings {
        seed: a.seed,
        rates: Rates {
            incidents: a.incidents,
            demand: a.demand,
            ..Default::default()
        },
        automatic_operator: true,
        automatic_tickets: true,
    };
    let mut world = World::new(settings, characters);
    let id = VehicleId(1);
    let mut clock = first - 900.0;
    world.begin_trip(
        id,
        plan.clone(),
        vec![Interior::generic(spec); a.cars],
        clock,
        &env,
        0,
    );
    let mut driver = ScriptedDriver::new(id, spec, a.cars, &plan, 0);
    driver.lateness = a.late * 60.0;
    if a.harsh {
        driver.style = Style::Harsh;
    }

    let mut log: BTreeMap<RiderId, Vec<String>> = BTreeMap::new();
    let mut names: BTreeMap<RiderId, String> = BTreeMap::new();
    let mut tally: BTreeMap<String, usize> = BTreeMap::new();
    let mut purposes: BTreeMap<String, usize> = BTreeMap::new();
    let mut last_thought: BTreeMap<RiderId, f64> = BTreeMap::new();
    let mut valence: BTreeMap<RiderId, f32> = BTreeMap::new();
    let mut wall = std::time::Duration::ZERO;
    let mut steps = 0;
    let mut most = 0;
    let mut until = None;
    while until.is_none_or(|t| clock < t) && clock < first + 4.0 * 3600.0 {
        clock += 0.1;
        let cars = driver.step(&world, clock, 0.1);
        let begin = std::time::Instant::now();
        world.step(0.1, clock, &env, &[driver.input(&cars)]);
        wall += begin.elapsed();
        steps += 1;
        most = most.max(world.riders().len());
        if driver.finished() && until.is_none() {
            until = Some(clock + 60.0);
        }
        let events: Vec<Event> = world.drain_events().collect();
        for r in world.riders() {
            if let Entry::Vacant(e) = names.entry(r.id) {
                e.insert(who(r));
                if r.journey.route == plan.route {
                    *purposes
                        .entry(format!("{:?}", r.person.purpose))
                        .or_default() += 1;
                }
            }
            valence.insert(r.id, r.mind.valence());
            if let Some(t) = r.mind.thoughts().next_back()
                && last_thought.get(&r.id) != Some(&t.time)
            {
                last_thought.insert(r.id, t.time);
                let line = format!(
                    "{}  thinks  \"{}\"  [{:?}, {:?}]",
                    time(t.time),
                    t.text,
                    t.cause,
                    r.mind.dominant()
                );
                log.entry(r.id).or_default().push(line);
            }
        }
        for e in events {
            let text = match &e.kind {
                EventKind::Spoke(s) => {
                    let gloss = s
                        .gloss
                        .as_ref()
                        .map_or(String::new(), |g| format!(" ({g})"));
                    format!("says    \"{}\"{gloss}  to {:?}", s.text, s.to)
                }
                EventKind::Alighted { stop, .. } => {
                    let name = plan
                        .stops
                        .iter()
                        .find(|s| Some(s.stop) == *stop)
                        .map_or("nowhere", |s| s.name.as_str());
                    format!("alights at {name}")
                }
                EventKind::Signaled { .. } => "signals the vehicle".to_owned(),
                other => format!("does    {other:?}"),
            };
            let kind = format!("{:?}", e.kind);
            let kind = kind
                .split([' ', '(', '{'])
                .next()
                .unwrap_or_default()
                .to_owned();
            *tally.entry(kind).or_default() += 1;
            log.entry(e.rider)
                .or_default()
                .push(format!("{}  {text}", time(e.time)));
        }
    }
    println!("Purposes: {purposes:?}");
    println!("Events: {tally:?}");
    let last = plan.stops.last().map_or(0.0, |s| f64::from(s.arrival.0));
    let mean = valence.values().sum::<f32>() / valence.len().max(1) as f32;
    println!(
        "Finished {:+.1} minutes from schedule.  Last valence averages {mean:.2}.  {:.0} us per step, {most} riders at most.\n",
        (clock - 60.0 - last) / 60.0,
        wall.as_secs_f64() / f64::from(steps) * 1e6,
    );
    let mut by_length: Vec<_> = log.iter().collect();
    by_length.sort_by_key(|(_, l)| std::cmp::Reverse(l.len()));
    // Every third rider among the busiest, for variety.
    for (r, lines) in by_length.iter().step_by(3).take(a.watch) {
        println!("== {}", names.get(r).map_or("", String::as_str));
        for l in lines.iter() {
            println!("   {l}");
        }
    }
    Ok(())
}
