//! Measures streaming and queries on the built packs.

use std::hint::black_box;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use clap::Parser;
use glam::{DVec2, DVec3};
use rtd_core::geo::TileId;
use rtd_core::network::{Mode, Network};
use rtd_core::pack::{self, DataArgs};
use rtd_core::world::*;
use rtd_world::*;

#[derive(Parser)]
struct Args {
    /// Focus, in world meters.
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    x: f64,
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    y: f64,
    #[arg(long, default_value_t = 1500.0)]
    radius: f64,
    #[command(flatten)]
    data: DataArgs,
}

/// Prints the time of `f` per query.  Asks eight times around each point, as
/// the wheels of a bus would.  Reports the fastest of many short batches, since
/// other programs share the machine.
fn measure(name: &str, points: &[DVec3], mut f: impl FnMut(DVec3) -> bool) {
    let mut hits = 0;
    let best = points
        .chunks(100)
        .map(|batch| {
            let t = Instant::now();
            for &p in batch {
                for i in 0..8 {
                    let shift = DVec3::new((i / 2) as f64 * 1.5, (i % 2) as f64 * 0.5, 0.0);
                    hits += black_box(f(p + shift)) as usize;
                }
            }
            t.elapsed().as_nanos() / (8 * batch.len() as u128)
        })
        .min();
    println!(
        "{name:28} {:6} ns, {:3}% hit",
        best.unwrap_or(0),
        hits * 100 / (8 * points.len())
    );
}

fn main() -> Result<()> {
    let args = Args::parse();
    let dir = args.data.dir.clone();
    let t = Instant::now();
    let mut world = World::load(&dir, StreamConfig::default())?;
    println!(
        "graphs: {:.1?}, {} edges, {} rail edges",
        t.elapsed(),
        world.roads.edges.len(),
        world.rails.edges.len()
    );
    let center = DVec2::new(args.x, args.y);
    let t = Instant::now();
    world.finish(&[Focus {
        pos: center,
        radius: args.radius,
    }]);
    println!("{} tiles: {:.1?}", world.tiles().count(), t.elapsed());

    // Points on roads near the focus, as wheels would ask.
    let near = |p: [f32; 3]| {
        let p = DVec3::from(p.map(f64::from));
        (p.truncate().distance(center) < args.radius * 0.9).then_some(p)
    };
    let mut points: Vec<DVec3> = (world.roads.edges.iter())
        .filter(|e| e.class <= RoadClass::Residential)
        .flat_map(|e| e.points.windows(2))
        .flat_map(|w| [0.2, 0.5, 0.8].map(|f| [0, 1, 2].map(|a| w[0][a] + (w[1][a] - w[0][a]) * f)))
        .filter_map(near)
        .collect();
    // A stride makes every batch a sample of the whole area.
    let count = points.len();
    points = (0..count.min(50_000))
        .map(|i| points[i * 7919 % count])
        .collect();
    let mut gaps: Vec<f64> = points
        .iter()
        .filter_map(|p| Some(world.ground(p.truncate(), p.z)?.z - p.z))
        .collect();
    gaps.sort_by(f64::total_cmp);
    if !gaps.is_empty() {
        let q = |f: f64| gaps[((gaps.len() - 1) as f64 * f) as usize];
        println!(
            "ground minus centerline: {:.2} m at 1%, {:.2} m median, {:.2} m at 99%",
            q(0.01),
            q(0.5),
            q(0.99)
        );
    }
    measure("ground", &points, |p| {
        world.ground(p.truncate(), p.z).is_some()
    });
    measure("nearest lane within 5 m", &points, |p| {
        world
            .nearest_lane(p, Some(1.0), 5.0, |_, k| k == LaneKind::Drive)
            .is_some()
    });
    measure("nearest walkway within 5 m", &points, |p| {
        world.nearest_walk(p, 5.0).is_some()
    });
    measure("obstacles within 15 m", &points, |p| {
        let mut n = 0;
        world.obstacles_near(p.truncate(), 15.0, |_| n += 1);
        n > 0
    });

    let far: Vec<_> = points
        .iter()
        .step_by(points.len() / 41 + 1)
        .copied()
        .collect();
    for driver in [Driver::Car, Driver::Bus] {
        let t = Instant::now();
        let routes: Vec<_> = far
            .windows(2)
            .map(|w| (w[0].distance(w[1]), world.route(w[0], w[1], driver)))
            .collect();
        let found: Vec<_> = routes
            .iter()
            .filter_map(|r| Some((r.0, r.1.as_ref()?)))
            .collect();
        let sum = |f: &dyn Fn(&(f64, &Route)) -> f64| found.iter().map(f).sum::<f64>();
        println!(
            "{driver:?} routes: {}/{} found, {:.1?} each, detour factor {:.2}, {:.1} m/s",
            found.len(),
            routes.len(),
            t.elapsed() / routes.len() as u32,
            sum(&|r| r.1.length) / sum(&|r| r.0),
            sum(&|r| r.1.length) / sum(&|r| r.1.time),
        );
    }

    let net: Network = pack::load(&dir.join("pack/network.bin"))?;
    shapes(&world, &net)?;
    drive(&mut world, &net)
}

/// Follows the FF1 for 10 km at 500 m/s, far faster than a bus, while tiles
/// stream.
fn drive(world: &mut World, net: &Network) -> Result<()> {
    let pattern = net
        .patterns
        .iter()
        .find(|p| net.routes[p.route.ix()].short_name == "FF1")
        .context("no FF1")?;
    let path = RoadPath::from_shape(&world.roads, &net.shapes[pattern.shape.ix()]);
    let ends = (path.at(0.0).0, path.at(path.length()).0);
    let t = Instant::now();
    let route = world
        .route(ends.0, ends.1, Driver::Bus)
        .context("no route")?;
    println!(
        "FF1 end to end by road: {:.1} km against {:.1} km, {:.0} min, found in {:.1?}",
        route.length / 1000.0,
        path.length() / 1000.0,
        route.time / 60.0,
        t.elapsed()
    );
    let focus = |d| Focus {
        pos: path.at(d).0.truncate(),
        radius: 1500.0,
    };
    world.finish(&[focus(0.0)]);
    let (mut updates, mut events, mut missing) = (Vec::new(), 0, 0);
    for i in 0..5000 {
        let d = i as f64 * 2.0;
        let t = Instant::now();
        events += world.update(&[focus(d)]).len();
        updates.push(t.elapsed());
        let p = path.at(d).0;
        missing += world.tile(TileId::containing(p.truncate())).is_none() as usize;
        std::thread::sleep(Duration::from_millis(4));
    }
    updates.sort();
    println!(
        "drive: {events} tile events, tile missing under the bus {missing} times, update {:.0?} median, {:.0?} at 99%",
        updates[2500], updates[4950]
    );
    Ok(())
}

fn shapes(world: &World, net: &Network) -> Result<()> {
    for name in ["15", "FF1", "E", "A"] {
        let route = net.routes.iter().position(|r| r.short_name == name);
        let route = route.context("no such route")?;
        let pattern = net
            .patterns
            .iter()
            .filter(|p| p.route.ix() == route)
            .max_by_key(|p| p.stops.len())
            .context("no pattern")?;
        let shape = &net.shapes[pattern.shape.ix()];
        let matched: f32 = shape
            .legs
            .iter()
            .filter(|l| l.edge.is_some())
            .map(|l| l.end - l.start)
            .sum();
        let share = matched / shape.dist[shape.dist.len() - 1] * 100.0;
        print!("{name} to {}: {share:.0}% on the graph, ", pattern.headsign);
        if net.routes[route].mode == Mode::Bus {
            let path = RoadPath::from_shape(&world.roads, shape);
            let count = |c| path.controls.iter().filter(|x| x.control == c).count();
            let turns = path.controls.iter().filter(|x| x.turn != Turn::Through);
            println!(
                "{:.1} km, {} controls, {} signals, {} turns",
                path.length() / 1000.0,
                path.controls.len(),
                count(Control::Signal),
                turns.count()
            );
        } else {
            let t = Instant::now();
            let track = RailPath::from_shape(&world.rails, shape);
            let built = t.elapsed();
            let at: Vec<_> = (0..track.length as usize)
                .map(|d| track.at(d as f64))
                .collect();
            let most = |f: &dyn Fn(&TrackPoint) -> f64| at.iter().map(f).fold(0.0, f64::max);
            println!(
                "{:.1} km, sampled in {built:.1?}, tightest curve {:.0} m, steepest {:.1}%, cant to {:.1} deg, {} switches",
                track.length / 1000.0,
                1.0 / most(&|p| p.curvature.abs()),
                most(&|p| p.grade.abs()) * 100.0,
                most(&|p| p.cant.abs()).to_degrees(),
                track.switches.len()
            );
            let points: Vec<_> = (0..20_000)
                .map(|i| DVec3::X * (i as f64 * 97.3 % track.length))
                .collect();
            measure("track", &points, |p| track.at(p.x).tangent.x > 0.0);
        }
    }
    Ok(())
}
