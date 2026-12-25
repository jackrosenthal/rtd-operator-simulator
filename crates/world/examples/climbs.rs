//! Lists the places where the pavement rises abruptly under the wheels of a bus
//! on a route, so that a bus could not start there.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use glam::{DVec2, DVec3};
use rayon::prelude::*;
use rtd_core::geo::{self, TileId};
use rtd_core::network::{Mode, Network};
use rtd_core::pack;
use rtd_core::world::Tile;
use rtd_world::surface::{Ground, SurfaceBuilder};

#[derive(Parser)]
struct Args {
    /// Data directory that holds `pack/`.
    #[arg(long, default_value_os_t = pack::data_dir())]
    data: PathBuf,
    /// Least rise within a meter, in meters.
    #[arg(long, default_value_t = 0.15)]
    step: f64,
    /// Least grade over the length between the axles, in percent.
    #[arg(long, default_value_t = 15.0)]
    grade: f64,
    /// Only within `--radius` meters of places, as `lat,lon,lat,lon`.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    at: Vec<f64>,
    #[arg(long, default_value_t = 60.0)]
    radius: f64,
    /// Print the heights under the wheels instead.
    #[arg(long)]
    show: bool,
    /// Lay the ground out anew instead of reading the pack.
    #[arg(long)]
    fresh: bool,
    /// Only this route.
    #[arg(long)]
    route: Option<String>,
}

/// Meters between points along a path.
const EVERY: f64 = 0.5;
/// Meters from the middle of a bus to the tires.
const WHEEL: f64 = 1.05;
/// Points between the axles.
const AXLES: usize = 12;
/// How far up a wheel finds ground.
const REACH: f64 = 0.6;

/// Points of a path which lie in one tile, and the routes there.
type Run = (Vec<DVec3>, BTreeSet<String>);

#[derive(Default)]
struct Place {
    at: DVec2,
    step: f64,
    grade: f64,
    routes: BTreeSet<String>,
}

fn paved(g: Ground) -> bool {
    matches!(
        g,
        Ground::Road(_) | Ground::Gutter | Ground::TrackSlab | Ground::BusPad
    )
}

fn main() -> Result<()> {
    let args = Args::parse();
    let load = |name: &str| args.data.join("pack").join(name);
    let net: Network = pack::load(&load("network.bin"))?;
    let places = args.at.as_chunks::<2>().0;
    let centers: Vec<DVec2> = places.iter().map(|p| geo::project(p[0], p[1])).collect();
    let mut tiles: HashMap<TileId, BTreeMap<[i64; 7], Run>> = HashMap::new();
    let mut seen = BTreeSet::new();
    for p in &net.patterns {
        let route = &net.routes[p.route.ix()];
        if route.mode != Mode::Bus
            || args.route.as_ref().is_some_and(|r| *r != route.short_name)
            || !seen.insert((p.shape.0, p.route.0))
        {
            continue;
        }
        let path = &net.shapes[p.shape.ix()].path;
        let points = path.windows(2).flat_map(|w| {
            let [a, b] = [w[0], w[1]].map(|q| DVec3::from(q.map(f64::from)));
            let n = (a.truncate().distance(b.truncate()) / EVERY)
                .round()
                .max(1.0);
            (0..n as usize).map(move |i| a.lerp(b, i as f64 / n))
        });
        let mut runs: Vec<(TileId, Vec<DVec3>)> = Vec::new();
        for q in points {
            let near = |c: &DVec2| c.distance(q.truncate()) < args.radius;
            if !centers.is_empty() && !centers.iter().any(near) {
                continue;
            }
            let id = TileId::containing(q.truncate());
            match runs.last_mut() {
                Some((last, run)) if *last == id && run[run.len() - 1].distance(q) < 5.0 => {
                    run.push(q);
                }
                _ => runs.push((id, vec![q])),
            }
        }
        for (id, run) in runs {
            let near = |q: DVec3| [q.x, q.y].map(|v| v.round() as i64);
            let ([a, b], [c, d]) = (near(run[0]), near(run[run.len() / 2]));
            let [e, f] = near(run[run.len() - 1]);
            let key = [a, b, c, d, e, f, run.len() as i64 / 10];
            let runs = tiles.entry(id).or_default();
            let run = runs.entry(key).or_insert_with(|| (run, BTreeSet::new()));
            run.1.insert(route.short_name.clone());
        }
    }
    let roads = Arc::new(pack::load(&load("roads.bin"))?);
    let rails = Arc::new(pack::load(&load("rails.bin"))?);
    let mut surfaces = SurfaceBuilder::new(roads, rails);
    if !args.fresh {
        surfaces = surfaces.with_stored(&args.data);
    }
    let mut places: BTreeMap<(i64, i64), Place> = BTreeMap::new();
    let found: Vec<Vec<Place>> = tiles
        .par_iter()
        .map(|(id, runs)| {
            let Ok(tile) = pack::load::<Tile>(&pack::tile_path(&args.data, *id)) else {
                return vec![];
            };
            let surface = surfaces.build(&tile);
            let mut out = vec![];
            for (run, routes) in runs.values() {
                for side in [-WHEEL, WHEEL] {
                    let mut last = None;
                    let mut edges = vec![];
                    let z: Vec<(f64, bool)> = (0..run.len())
                        .map(|i| {
                            let (a, b) =
                                (run[i.saturating_sub(2)], run[(i + 2).min(run.len() - 1)]);
                            let across = -(b - a).truncate().normalize_or_zero().perp();
                            let q = run[i].truncate() + across * side;
                            let hit = match last {
                                Some(z) => surface.at(q, z, REACH),
                                None => surface.at(q, run[i].z, 1.5),
                            };
                            last = hit.map(|h| h.z);
                            edges.push(hit.map(|h| (h.edge, h.level, h.ground)));
                            hit.map_or((f64::NAN, false), |h| (h.z, paved(h.ground)))
                        })
                        .collect();
                    if args.show {
                        let name = if side < 0.0 { "left" } else { "right" };
                        println!("{name} wheels, routes {routes:?}, {:?}", id);
                        for ((q, (z, on)), e) in run.iter().zip(&z).zip(&edges).step_by(4) {
                            let (lat, lon) = geo::unproject(q.truncate());
                            println!(
                                "{lat:.6}\t{lon:.6}\tpath {:.2}\tground {z:.2}\t{on}\t{e:?}",
                                q.z
                            );
                        }
                        continue;
                    }
                    let rise = |i: usize, n: usize| match z.get(i + n) {
                        Some(b) if z[i].1 && b.1 => b.0 - z[i].0,
                        _ => 0.0,
                    };
                    for (i, at) in run.iter().enumerate() {
                        let step = rise(i, (1.0 / EVERY) as usize);
                        let grade = 100.0 * rise(i, AXLES) / (AXLES as f64 * EVERY);
                        if step >= args.step || grade >= args.grade {
                            out.push(Place {
                                at: at.truncate(),
                                step,
                                grade,
                                routes: routes.clone(),
                            });
                        }
                    }
                }
            }
            out
        })
        .collect();
    for p in found.into_iter().flatten() {
        let near = |v: f64| (v / 40.0).round() as i64;
        let to = places.entry((near(p.at.x), near(p.at.y))).or_default();
        if p.step.max(p.grade / 100.0) > to.step.max(to.grade / 100.0) {
            to.at = p.at;
        }
        to.step = to.step.max(p.step);
        to.grade = to.grade.max(p.grade);
        to.routes.extend(p.routes);
    }
    if args.show {
        return Ok(());
    }
    let mut places: Vec<Place> = places.into_values().collect();
    places.sort_by(|a, b| {
        b.step
            .max(b.grade / 100.0)
            .total_cmp(&a.step.max(a.grade / 100.0))
    });
    println!("rise_m\tgrade_pct\tlat\tlon\troutes");
    for p in places {
        let (lat, lon) = geo::unproject(p.at);
        let routes: Vec<&str> = p.routes.iter().map(String::as_str).collect();
        println!(
            "{:.2}\t{:.0}\t{lat:.6}\t{lon:.6}\t{}",
            p.step,
            p.grade,
            routes.join(" ")
        );
    }
    Ok(())
}
