//! Drives RTD buses along whole trips by the rules, and lists whoever touches
//! them, or holds them up.
//!
//! ```sh
//! cargo run --release -p rtd-traffic --example trips -- --routes 15,NB1 --time 8:00
//! ```

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use clap::Parser;
use driver::Drive;
use rtd_core::geo;
use rtd_core::pack::DataArgs;
use rtd_schedule::Schedule;
use rtd_world::{StreamConfig, World};

#[path = "../tests/driver/mod.rs"]
mod driver;

#[derive(Parser)]
struct Args {
    /// Public names.  Drives every bus route by default.
    #[arg(long, value_delimiter = ',')]
    routes: Vec<String>,
    /// Drives the first trip in each direction after this time.
    #[arg(long, default_value = "8:00")]
    time: String,
    #[arg(long, default_value = "2026-10-14")]
    date: jiff::civil::Date,
    /// How many random seeds each trip is driven with.
    #[arg(long, default_value_t = 1)]
    seeds: u64,
    #[arg(long, default_value_t = 6)]
    threads: usize,
    /// Drives only the stretch around a place: latitude, longitude, and
    /// meters.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    near: Vec<f64>,
    /// Lists when the bus comes to each stop.
    #[arg(long)]
    stops: bool,
    #[command(flatten)]
    data: DataArgs,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let data = args.data.dir.clone();
    let world = World::load(&data, StreamConfig::default())?;
    let schedule = Schedule::load(&data)?;
    let day = Arc::new(schedule.day(args.date));
    let (h, m) = args
        .time
        .split_once(':')
        .context("--time takes hours and minutes")?;
    let start = h.parse::<f64>()? * 3600.0 + m.parse::<f64>()? * 60.0;
    let near = match args.near[..] {
        [lat, lon, reach] => Some((geo::project(lat, lon), reach)),
        _ => None,
    };
    let drives: Vec<(String, Drive)> = driver::first_trips(&day, start)
        .into_iter()
        .filter(|t| args.routes.is_empty() || args.routes.contains(&t.route))
        .flat_map(|t| {
            let name = format!("{}/{}", t.route, t.direction);
            let (vehicle, trip) = (t.vehicle, t.trip);
            let (world, day) = (&world, &day);
            (1..=args.seeds).map(move |seed| {
                let drive = Drive {
                    world,
                    day,
                    vehicle,
                    trip,
                    seed,
                    near,
                };
                (format!("{name} seed {seed}"), drive)
            })
        })
        .collect();
    let net = &schedule.net;
    let next = AtomicUsize::new(0);
    let lock = Mutex::new(());
    std::thread::scope(|s| {
        for _ in 0..args.threads {
            s.spawn(|| {
                while let Some((name, d)) = drives.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let Some(r) = d.run() else { continue };
                    let _held = lock.lock();
                    for t in &r.touches {
                        let side = if t.across { "ACROSS" } else { "ALONG" };
                        print!(
                            "{name}: TOUCH {side} {:?} {:.1} {}",
                            t.kind, t.speed, t.text
                        );
                    }
                    for h in &r.holds {
                        println!("{name}: HELD {h}");
                    }
                    let trip = &net.trips[day.vehicle(d.vehicle).trips[d.trip].ix()];
                    let all = &net.patterns[trip.pattern.ix()].stops;
                    for (k, came, due) in r.stops.iter().filter(|_| args.stops) {
                        let stop = &net.stops[all[*k].stop.ix()];
                        println!("{name}: STOP {came:.0} {due:.0} {} {}", stop.id, stop.name);
                    }
                    println!(
                        "{name}: {:.1} km in {:.0} min, {:.0} s late, {} touches, {} holds",
                        r.kilometers,
                        r.minutes,
                        r.late,
                        r.touches.len(),
                        r.holds.len()
                    );
                }
            });
        }
    });
    Ok(())
}
