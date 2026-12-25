//! Prints departure boards and vehicle blocks from the built packs.

use std::collections::BTreeMap;
use std::time::Instant;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use jiff::civil::Date;
use rtd_core::network::*;
use rtd_core::pack::DataArgs;
use rtd_core::time::ServiceTime;
use rtd_schedule::{Day, LegKind, Schedule, VehicleIx};

#[derive(Parser)]
struct Args {
    #[arg(long)]
    date: Date,
    #[command(subcommand)]
    command: Command,
    #[command(flatten)]
    data: DataArgs,
}

#[derive(Subcommand)]
enum Command {
    /// Departures from a stop or a station.
    Board {
        place: String,
        /// H:MM:SS
        time: String,
        #[arg(default_value_t = 30)]
        minutes: i32,
    },
    /// The working day of the vehicle on a block or a GTFS trip.
    Block { name: String },
    /// Stop times and connections of a GTFS trip.
    Trip { id: String },
    /// Speed limits along a GTFS rail trip.
    Speeds { id: String },
    /// Generated equipment by garage and type.
    Fleet,
    /// GTFS id, start, and end in seconds of every trip.
    Trips,
    /// Counts of scheduled vehicles through the day, and query costs.
    Stats,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let schedule = Schedule::load(&args.data.dir)?;
    let t = Instant::now();
    let day = schedule.day(args.date);
    println!(
        "{} {:?}{}, {} vehicles, compiled in {:.0?}",
        args.date.strftime("%a %F"),
        day.day_type,
        if day.holiday { " (holiday)" } else { "" },
        day.vehicles.len(),
        t.elapsed()
    );
    match args.command {
        Command::Board {
            place,
            time,
            minutes,
        } => board(
            &day,
            &place,
            ServiceTime::parse(&time).context("bad time")?,
            minutes,
        ),
        Command::Block { name } => {
            for v in day.ids().filter(|&v| {
                let vehicle = day.vehicle(v);
                day.schedule.net.blocks[vehicle.block.ix()].label == name
                    || vehicle
                        .trips
                        .iter()
                        .any(|t| day.schedule.net.trips[t.ix()].id == name)
            }) {
                block(&day, v);
            }
            Ok(())
        }
        Command::Trip { id } => trip(&day, &id),
        Command::Speeds { id } => {
            let net = &day.schedule.net;
            let trip = net
                .trips
                .iter()
                .find(|t| t.id == id)
                .context("no such trip")?;
            for z in day.schedule.speed_zones(trip.pattern) {
                println!(
                    "{:6.0} - {:6.0} m  {:.0} mph {:?}",
                    z.start,
                    z.end,
                    z.speed / 0.44704,
                    z.confidence
                );
            }
            Ok(())
        }
        Command::Fleet => {
            fleet(&day);
            Ok(())
        }
        Command::Trips => {
            for v in day.ids() {
                for (i, t) in day.vehicle(v).trips.iter().enumerate() {
                    let line = day.timeline(v, i);
                    let id = &day.schedule.net.trips[t.ix()].id;
                    println!("{id} {} {}", line.start().0, line.end().0);
                }
            }
            Ok(())
        }
        Command::Stats => {
            stats(&day);
            Ok(())
        }
    }
}

fn board(day: &Day, place: &str, at: ServiceTime, minutes: i32) -> Result<()> {
    let net = &day.schedule.net;
    let ix = net
        .stops
        .iter()
        .position(|s| s.id == place)
        .or_else(|| {
            net.stops
                .iter()
                .position(|s| s.is_station && s.name.contains(place))
        })
        .context("no such place")?;
    println!("{} at {at}", net.stops[ix].name);
    for c in day.departures(StopIx(ix as u32), at, at + minutes * 60) {
        let pattern = day.pattern_of(&c);
        let stop = &net.stops[pattern.stops[c.seq as usize].stop.ix()];
        println!(
            "{}  {:5} {:32} {:6} {}",
            c.departure,
            day.route_of(&c).short_name,
            pattern.headsign,
            stop.gate.as_deref().unwrap_or(""),
            stop.name,
        );
    }
    Ok(())
}

fn block(day: &Day, v: VehicleIx) {
    let schedule = &day.schedule;
    let net = &schedule.net;
    let vehicle = day.vehicle(v);
    let garage = vehicle
        .garage
        .map(|g| &*schedule.curated.garages[g.0 as usize].name);
    let spec = vehicle
        .equipment
        .spec
        .map(|s| &*schedule.curated.specs[s.0 as usize].name);
    println!(
        "\nblock {} of {}, garage {garage:?}, generated equipment {spec:?} {:?}",
        net.blocks[vehicle.block.ix()].label,
        vehicle.date,
        vehicle.equipment.fleet_numbers
    );
    for leg in vehicle.legs() {
        let what = match leg.kind {
            LegKind::Trip(i) => {
                let line = day.timeline(v, i as usize);
                let route = &net.routes[line.pattern.route.ix()];
                let stop = |s: &PatternStop| &*net.stops[s.stop.ix()].name;
                let stops = &line.pattern.stops;
                format!(
                    "{} to {}: {} -> {} (trip {})",
                    route.short_name,
                    line.pattern.headsign,
                    stop(&stops[0]),
                    stop(&stops[stops.len() - 1]),
                    net.trips[vehicle.trips[i as usize].ix()].id
                )
            }
            other => format!("  {other:?}"),
        };
        println!("{} - {}  {what}", leg.start, leg.end);
    }
    for p in day.pieces(v) {
        println!(
            "generated piece {}: {} - {}, trips {:?}",
            if p.relieves {
                "by relief"
            } else {
                "from pull-out"
            },
            p.start,
            p.end,
            p.trips
        );
    }
}

fn trip(day: &Day, id: &str) -> Result<()> {
    let net = &day.schedule.net;
    let (v, i) = day
        .ids()
        .find_map(|v| {
            let trips = &day.vehicle(v).trips;
            Some((v, trips.iter().position(|t| net.trips[t.ix()].id == id)?))
        })
        .context("the trip does not run on the date")?;
    let line = day.timeline(v, i);
    let connections = day.connections(v, i, 900);
    println!(
        "{} {}",
        net.routes[line.pattern.route.ix()].short_name,
        line.pattern.headsign
    );
    for (seq, s) in line.pattern.stops.iter().enumerate() {
        println!(
            "{} {}{:7.0} m  {}",
            line.departure(seq),
            if s.timepoint { "*" } else { " " },
            s.dist,
            net.stops[s.stop.ix()].name
        );
        for c in connections.iter().filter(|c| c.from_seq as usize == seq) {
            let p = day.pattern_of(&c.to);
            println!(
                "              {} {} {}: {} s to spare after {:.0} m",
                c.to.departure,
                day.route_of(&c.to).short_name,
                p.headsign,
                c.slack,
                c.walk
            );
        }
    }
    Ok(())
}

fn fleet(day: &Day) {
    let curated = &day.schedule.curated;
    let mut counts = BTreeMap::new();
    let mut numbers = BTreeMap::new();
    for v in &day.vehicles {
        let garage = v.garage.map_or("?", |g| &curated.garages[g.0 as usize].id);
        let spec = v
            .equipment
            .spec
            .map_or("?", |s| &curated.specs[s.0 as usize].id);
        *counts.entry((garage, spec)).or_insert(0) += 1;
        for n in &v.equipment.fleet_numbers {
            numbers.entry(*n).or_insert_with(Vec::new).push(v);
        }
        if v.equipment.fleet_numbers.is_empty() {
            println!(
                "no vehicle for {}",
                day.schedule.net.blocks[v.block.ix()].label
            );
        }
    }
    for ((garage, spec), n) in counts {
        println!("{garage:34} {spec:22} {n}");
    }
    let mut clashes = 0;
    for vehicles in numbers.values_mut() {
        vehicles.sort_by_key(|v| v.pull_out());
        let mut pairs = vehicles.windows(2);
        clashes += pairs.any(|w| w[1].pull_out() < w[0].pull_in()) as usize;
    }
    println!("fleet numbers in two places at once: {clashes}");
}

fn stats(day: &Day) {
    for hour in 0..28 {
        let t = hour as f64 * 3600.0;
        let mut moving = 0;
        let active = day
            .active(t)
            .filter_map(|v| day.place(v, t))
            .inspect(|p| moving += matches!(p.leg, LegKind::Trip(_)) as usize)
            .count();
        println!("{hour:2}:00  {active:4} out, {moving:4} on trips");
    }
    let mut out = Vec::new();
    for radius in [500.0, 2000.0, 1e6] {
        // The fastest of ten batches, since other programs share the machine.
        let batch = |i: i32| {
            let t = Instant::now();
            for j in 0..100 {
                let now = 61_200.0 + (i * 100 + j) as f64 * 0.1;
                day.near(glam::DVec3::ZERO, radius, now, &mut out);
            }
            t.elapsed() / 100
        };
        let best = (0..10).map(batch).min().unwrap_or_default();
        println!(
            "near {radius} m: {best:.1?} per query, {} vehicles",
            out.len()
        );
    }
}
