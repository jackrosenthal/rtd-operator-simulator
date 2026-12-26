//! Lists where barriers, walls, and rock stand closest to the lines which buses
//! drive.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use clap::Parser;
use glam::{DVec2, DVec3};
use rayon::prelude::*;
use rtd_core::geo::{self, TILE_SIZE, TileId};
use rtd_core::network::{Mode, Network};
use rtd_core::pack::{self, DataArgs};
use rtd_core::world::{Horizon, RailGraph, RoadGraph, Tile};
use rtd_procgen::solids::solids;
use rtd_procgen::stations::Service;
use rtd_world::surface::SurfaceBuilder;
use rtd_world::{Obstacle, ObstacleKind};

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    data: DataArgs,
    /// Meters from the middle of the bus below which to list a place.
    #[arg(long, default_value_t = 1.6)]
    room: f64,
    /// Only these routes, e.g., `FF1,NB1`.
    #[arg(long, value_delimiter = ',')]
    routes: Vec<String>,
    /// Print the solids within 60 m of these places instead, as
    /// `lat,lon,lat,lon`: kind, both ends, half the thickness, bottom, and top.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    near: Vec<f64>,
}

/// Meters between places to look at.
const STEP: f64 = 2.0;
/// Farthest solid to look at.
const REACH: f64 = 4.0;
/// Heights above the road between which a bus meets a solid.
const BODY: [f64; 2] = [0.4, 3.0];

struct Spot {
    p: DVec3,
    route: usize,
}

/// Room to a solid, in meters, its kind, and the place on the line.
type Near<'a> = (f64, ObstacleKind, &'a Spot);

fn main() -> Result<()> {
    let args = Args::parse();
    let file = |name: &str| args.data.dir.join("pack").join(name);
    let roads: Arc<RoadGraph> = Arc::new(pack::load(&file("roads.bin"))?);
    let rails: Arc<RailGraph> = Arc::new(pack::load(&file("rails.bin"))?);
    let horizon: Arc<Horizon> = Arc::new(pack::load(&file("horizon.bin"))?);
    let network: Network = pack::load(&file("network.bin"))?;
    let builder = SurfaceBuilder::new(roads, rails)
        .with_horizon(horizon)
        .with_stored(&args.data.dir);
    let service = Service::new(&network);
    if !args.near.is_empty() {
        return near(&args, &builder, &service);
    }
    let mut tiles: BTreeMap<(i32, i32), Vec<Spot>> = BTreeMap::new();
    let mut shapes: Vec<(usize, usize)> = network
        .patterns
        .iter()
        .map(|p| (p.shape.ix(), p.route.ix()))
        .filter(|&(_, r)| {
            let r = &network.routes[r];
            r.mode == Mode::Bus && (args.routes.is_empty() || args.routes.contains(&r.short_name))
        })
        .collect();
    shapes.sort_unstable();
    shapes.dedup_by_key(|s| s.0);
    for (shape, route) in shapes {
        for w in network.shapes[shape].path.windows(2) {
            let [a, b] = [w[0], w[1]].map(|p| DVec3::from(p.map(f64::from)));
            let count = (a.distance(b) / STEP).ceil().max(1.0);
            for i in 0..count as usize {
                let p = a.lerp(b, i as f64 / count);
                let [lo, hi] = [-REACH, REACH].map(|d| TileId::containing(p.truncate() + d));
                for (x, y) in (lo.x..=hi.x).flat_map(|x| (lo.y..=hi.y).map(move |y| (x, y))) {
                    tiles.entry((x, y)).or_default().push(Spot { p, route });
                }
            }
        }
    }
    let tiles: Vec<_> = tiles.into_iter().collect();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(8).build()?;
    let found: Vec<(Duration, usize, Vec<Near>)> = pool.install(|| {
        tiles
            .par_iter()
            .filter_map(|((x, y), spots)| {
                let id = TileId { x: *x, y: *y };
                let tile: Tile = pack::load(&pack::tile_path(&args.data.dir, id)).ok()?;
                let surface = builder.build(&tile);
                let start = Instant::now();
                let all = solids(&tile, &surface, &builder, &service).solids;
                let took = start.elapsed();
                let cells = cells(&all, id.origin());
                let near = spots.iter().filter_map(|s| {
                    let list = &cells[cell(s.p.truncate() - id.origin())];
                    let rooms = list.iter().filter_map(|&i| room(&all[i], s.p));
                    let (room, kind) = rooms.min_by(|a, b| a.0.total_cmp(&b.0))?;
                    (room < args.room).then_some((room, kind, s))
                });
                Some((took, all.len(), near.collect()))
            })
            .collect()
    });
    let mean = found.iter().map(|f| f.0).sum::<Duration>() / found.len().max(1) as u32;
    let most = found.iter().map(|f| f.0).max().unwrap_or_default();
    let count = found.iter().map(|f| f.1).max().unwrap_or_default();
    println!(
        "{} tiles, {mean:.1?} each, {most:.1?} at most, up to {count} solids",
        found.len()
    );
    let mut near: Vec<_> = found.into_iter().flat_map(|f| f.2).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut shown: Vec<(DVec3, ObstacleKind)> = Vec::new();
    for (room, kind, s) in near {
        if shown
            .iter()
            .any(|q| q.1 == kind && q.0.distance(s.p) < 40.0)
        {
            continue;
        }
        shown.push((s.p, kind));
        let (lat, lon) = geo::unproject(s.p.truncate());
        let route = &network.routes[s.route].short_name;
        println!("{room:.2} m\t{kind:?}\t{lat:.5},{lon:.5}\t{route}");
    }
    println!("{} places", shown.len());
    Ok(())
}

fn near(args: &Args, builder: &SurfaceBuilder, service: &Service) -> Result<()> {
    const AROUND: f64 = 60.0;
    for at in args.near.as_chunks::<2>().0 {
        let p = geo::project(at[0], at[1]);
        let [lo, hi] = [-AROUND, AROUND].map(|d| TileId::containing(p + d));
        for (x, y) in (lo.x..=hi.x).flat_map(|x| (lo.y..=hi.y).map(move |y| (x, y))) {
            let tile: Tile = pack::load(&pack::tile_path(&args.data.dir, TileId { x, y }))?;
            for o in solids(&tile, &builder.build(&tile), builder, service).solids {
                let d = o.b - o.a;
                let t = ((p - o.a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
                if (o.a + d * t).distance(p) < AROUND {
                    let [a, b] = [o.a, o.b].map(geo::unproject);
                    println!(
                        "{:.5},{:.5}\t{:?}\t{:.7},{:.7}\t{:.7},{:.7}\t{:.2}\t{:.1}\t{:.1}",
                        at[0], at[1], o.kind, a.0, a.1, b.0, b.1, o.radius, o.z.0, o.z.1
                    );
                }
            }
        }
    }
    Ok(())
}

/// Meters from the line to a solid at the height of a bus.
fn room(o: &Obstacle, p: DVec3) -> Option<(f64, ObstacleKind)> {
    let high = o.z.0 > p.z + BODY[1] || o.z.1 < p.z + BODY[0];
    let d = o.b - o.a;
    let t = ((p.truncate() - o.a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0);
    let room = (o.a + d * t).distance(p.truncate()) - o.radius;
    (!high).then_some((room, o.kind))
}

const CELL: f64 = 16.0;
const CELLS: usize = (TILE_SIZE / CELL) as usize;

fn cell(p: DVec2) -> usize {
    let c = (p / CELL)
        .floor()
        .clamp(DVec2::ZERO, DVec2::splat(CELLS as f64 - 1.0));
    c.y as usize * CELLS + c.x as usize
}

/// Solids within reach of each cell.
fn cells(all: &[Obstacle], origin: DVec2) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new(); CELLS * CELLS];
    for (i, o) in all.iter().enumerate() {
        let at = |p: DVec2| cell(p - origin);
        let (lo, hi) = (at(o.a.min(o.b) - REACH), at(o.a.max(o.b) + REACH));
        for y in lo / CELLS..=hi / CELLS {
            for x in lo % CELLS..=hi % CELLS {
                out[y * CELLS + x].push(i);
            }
        }
    }
    out
}
