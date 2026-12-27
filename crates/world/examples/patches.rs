//! Lists the patches of pavement on bus streets which are made of something
//! other than the roads they belong to, the largest first, and counts the
//! asphalt which reaches into the lanes of concrete streets.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use glam::{DVec2, DVec3};
use rayon::prelude::*;
use rtd_core::geo::{self, TILE_SIZE, TileId};
use rtd_core::network::{Mode, Network};
use rtd_core::pack::{self, DataArgs};
use rtd_core::world::{RoadClass, RoadGraph, Surface, Tile};
use rtd_world::surface::{Ground, Sheet, SurfaceBuilder, ribbon};

#[derive(Parser)]
struct Args {
    /// Smallest patch to list, in square meters.
    #[arg(long, default_value_t = 0.5)]
    least: f64,
    /// Meters from the path of a bus.
    #[arg(long, default_value_t = 8.0)]
    reach: f64,
    /// How many patches to list.
    #[arg(long, default_value_t = 10)]
    count: usize,
    /// Only within `--radius` meters of places, as `lat,lon,lat,lon`.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    at: Vec<f64>,
    #[arg(long, default_value_t = 100.0)]
    radius: f64,
    /// Lay the ground out anew instead of reading the pack.
    #[arg(long)]
    fresh: bool,
    #[command(flatten)]
    data: DataArgs,
}

/// Meters between points along a path.
const EVERY: f64 = 2.0;
/// Meters of height between a path and the pavement below.
const LEVEL: f64 = 3.0;
/// Meters from a junction within which streets of two kinds may mix.
const JUNCTION: f64 = 25.0;

struct Patch {
    at: DVec2,
    area: f64,
    /// Meters between the points farthest apart.
    long: f64,
    made: Surface,
    street: Surface,
    name: String,
    routes: BTreeSet<String>,
}

/// Triangles of one kind of pavement which share sides.
fn groups(sheet: &Sheet) -> Vec<(Surface, Vec<usize>)> {
    let made = |i: usize| match sheet.triangles[i].ground {
        Ground::Road(s) => Some(s),
        _ => None,
    };
    let mut sides: HashMap<[u32; 2], Vec<usize>> = HashMap::new();
    for (i, t) in sheet.triangles.iter().enumerate() {
        if made(i).is_some() {
            for k in 0..3 {
                let (a, b) = (t.v[k], t.v[(k + 1) % 3]);
                sides.entry([a.min(b), a.max(b)]).or_default().push(i);
            }
        }
    }
    let mut seen = vec![false; sheet.triangles.len()];
    let mut out = Vec::new();
    for first in 0..sheet.triangles.len() {
        let Some(s) = made(first).filter(|_| !seen[first]) else {
            continue;
        };
        seen[first] = true;
        let mut group = vec![first];
        let mut next = 0;
        while let Some(&i) = group.get(next) {
            next += 1;
            let v = sheet.triangles[i].v;
            for k in 0..3 {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                for &j in &sides[&[a.min(b), a.max(b)]] {
                    if !seen[j] && made(j) == Some(s) {
                        seen[j] = true;
                        group.push(j);
                    }
                }
            }
        }
        out.push((s, group));
    }
    out
}

fn patches(
    args: &Args,
    roads: &RoadGraph,
    sheet: &Sheet,
    origin: DVec2,
    paths: &[(DVec3, String)],
) -> Vec<Patch> {
    let mut out = Vec::new();
    for (made, group) in groups(sheet) {
        let mut area = 0.0;
        let mut middle = DVec3::ZERO;
        let mut by_edge: HashMap<u32, f64> = HashMap::new();
        let mut points: Vec<DVec3> = Vec::new();
        for &i in &group {
            let t = &sheet.triangles[i];
            let p = t.v.map(|v| sheet.positions[v as usize].as_dvec3());
            let a = (p[1] - p[0])
                .truncate()
                .perp_dot((p[2] - p[0]).truncate())
                .abs()
                / 2.0;
            area += a;
            middle += (p[0] + p[1] + p[2]) / 3.0 * a;
            if let Some(e) = t.edge {
                *by_edge.entry(e.0).or_default() += a;
            }
            points.extend(p);
        }
        if area < args.least {
            continue;
        }
        let same: f64 = by_edge
            .iter()
            .filter(|(e, _)| roads.edges[**e as usize].surface == made)
            .map(|(_, a)| a)
            .sum();
        let owner = by_edge
            .iter()
            .filter(|(e, _)| roads.edges[**e as usize].surface != made)
            .max_by(|a, b| a.1.total_cmp(b.1));
        let Some((&owner, _)) = owner.filter(|_| same < area / 2.0) else {
            continue;
        };
        let road = &roads.edges[owner as usize];
        // Drives are laid as asphalt whatever the map says.
        if matches!(
            road.class,
            RoadClass::Service | RoadClass::ParkingAisle | RoadClass::Alley
        ) {
            continue;
        }
        let origin = origin.extend(0.0);
        let routes: BTreeSet<String> = paths
            .iter()
            .filter(|(q, _)| {
                points.iter().any(|p| {
                    let d = *p + origin - *q;
                    d.truncate().length() < args.reach && d.z.abs() < LEVEL
                })
            })
            .map(|p| p.1.clone())
            .collect();
        if routes.is_empty() {
            continue;
        }
        let far = |from: DVec3| {
            let by = |p: &&DVec3| p.truncate().distance_squared(from.truncate());
            let p = points.iter().max_by(|a, b| by(a).total_cmp(&by(b)));
            p.map_or(from, |p| *p)
        };
        let end = far(points[0]);
        out.push(Patch {
            at: (middle / area + origin).truncate(),
            area,
            long: far(end).truncate().distance(end.truncate()),
            made,
            street: road.surface,
            name: road
                .name
                .map_or_else(String::new, |n| roads.names[n as usize].clone()),
            routes,
        });
    }
    out
}

/// Square meters of asphalt in the lanes of each concrete street, away from
/// junctions.
fn wedges(surfaces: &SurfaceBuilder, sheet: &Sheet, origin: DVec2) -> Vec<(u32, f64)> {
    let roads = &surfaces.roads;
    let near = surfaces.edges_within(origin, origin + DVec2::splat(TILE_SIZE));
    let streets = near.into_iter().filter(|e| {
        let e = &roads.edges[e.ix()];
        ribbon::street(e.class) && !e.link && e.surface == Surface::Concrete
    });
    let asphalt: Vec<(DVec3, f64)> = sheet
        .triangles
        .iter()
        .filter(|t| t.ground == Ground::Road(Surface::Asphalt))
        .map(|t| {
            let p = t.v.map(|v| sheet.positions[v as usize].as_dvec3());
            let area = (p[1] - p[0]).cross(p[2] - p[0]).length() / 2.0;
            ((p[0] + p[1] + p[2]) / 3.0 + origin.extend(0.0), area)
        })
        .collect();
    let mut out = Vec::new();
    for ix in streets {
        let e = &roads.edges[ix.ix()];
        let half = e.width() as f64 / 2.0 - 0.4;
        let crossings: Vec<DVec2> = [e.from, e.to]
            .iter()
            .map(|n| &roads.nodes[n.ix()])
            .filter(|n| n.junction.is_some())
            .map(|n| ribbon::xy(n.pos))
            .collect();
        let inside = |p: DVec3| {
            let q = p.truncate();
            let clear = crossings.iter().all(|c| c.distance(q) > JUNCTION);
            clear
                && e.points.windows(2).any(|w| {
                    let [a, b] = [w[0], w[1]].map(|v| DVec3::from(v.map(f64::from)));
                    let d = (b - a).truncate();
                    let t = (q - a.truncate()).dot(d) / d.length_squared().max(1e-9);
                    let on = a.lerp(b, t);
                    (0.0..=1.0).contains(&t)
                        && on.truncate().distance(q) < half
                        && (on.z - p.z).abs() < LEVEL
                })
        };
        let area: f64 = asphalt.iter().filter(|a| inside(a.0)).map(|a| a.1).sum();
        if area > 0.0 {
            out.push((ix.0, area));
        }
    }
    out
}

fn main() -> Result<()> {
    let args = Args::parse();
    let dir = &args.data.dir;
    let load = |name: &str| dir.join("pack").join(name);
    let net: Network = pack::load(&load("network.bin"))?;
    let roads: Arc<RoadGraph> = Arc::new(pack::load(&load("roads.bin"))?);
    let rails = Arc::new(pack::load(&load("rails.bin"))?);
    let places = args.at.as_chunks::<2>().0;
    let centers: Vec<DVec2> = places.iter().map(|p| geo::project(p[0], p[1])).collect();
    let mut tiles: HashMap<TileId, HashMap<([i64; 3], u32), DVec3>> = HashMap::new();
    let mut seen = BTreeSet::new();
    for p in &net.patterns {
        let route = &net.routes[p.route.ix()];
        if route.mode != Mode::Bus || !seen.insert((p.shape.0, p.route.0)) {
            continue;
        }
        for w in net.shapes[p.shape.ix()].path.windows(2) {
            let [a, b] = [w[0], w[1]].map(|q| DVec3::from(q.map(f64::from)));
            let n = (a.distance(b) / EVERY).ceil().max(1.0);
            for q in (0..n as usize).map(|i| a.lerp(b, i as f64 / n)) {
                let near = |c: &DVec2| c.distance(q.truncate()) < args.radius;
                if centers.is_empty() || centers.iter().any(near) {
                    let cell = (q / EVERY).round().to_array().map(|v| v as i64);
                    let tile = tiles.entry(TileId::containing(q.truncate())).or_default();
                    tile.entry((cell, p.route.0)).or_insert(q);
                }
            }
        }
    }
    let mut surfaces = SurfaceBuilder::new(roads.clone(), rails);
    if !args.fresh {
        surfaces = surfaces.with_stored(dir);
    }
    // Asphalt is what pavement is made of where the roads say little, so tiles
    // of asphalt alone cannot hold a wrong patch.
    let mixed = |id: &TileId| {
        let lo = id.origin();
        let near = surfaces.edges_within(lo, lo + DVec2::splat(TILE_SIZE));
        near.iter()
            .map(|e| &roads.edges[e.ix()])
            .any(|e| e.surface != Surface::Asphalt && e.class as u8 <= RoadClass::Busway as u8)
    };
    type Found = (Vec<Patch>, Vec<(u32, f64)>);
    let found: Vec<Found> = tiles
        .par_iter()
        .filter(|(id, _)| mixed(id))
        .map(|(id, paths)| {
            let Ok(tile) = pack::load::<Tile>(&pack::tile_path(dir, *id)) else {
                return Default::default();
            };
            let paths: Vec<(DVec3, String)> = paths
                .iter()
                .map(|((_, r), q)| (*q, net.routes[*r as usize].short_name.clone()))
                .collect();
            let built = surfaces.build(&tile);
            let of = |s| patches(&args, &roads, s, id.origin(), &paths);
            let inside = |s| wedges(&surfaces, s, id.origin());
            let sheets = built.sheets.iter();
            (
                sheets.clone().flat_map(of).collect(),
                sheets.flat_map(inside).collect(),
            )
        })
        .collect();
    println!(
        "{} tiles with bus streets, {} mixed",
        tiles.len(),
        found.len()
    );
    let (found, inside): (Vec<_>, Vec<_>) = found.into_iter().unzip();
    let mut found: Vec<Patch> = found.into_iter().flatten().collect();
    found.sort_by(|a, b| b.area.total_cmp(&a.area));
    println!(
        "{} patches, {:.0} m2; {} over 2 m2, {} over 10 m2",
        found.len(),
        found.iter().map(|p| p.area).sum::<f64>(),
        found.iter().filter(|p| p.area > 2.0).count(),
        found.iter().filter(|p| p.area > 10.0).count(),
    );
    println!("area_m2\tlong_m\tlat\tlon\tmade_of\tstreet_is\tstreet\troutes");
    for p in found.iter().take(args.count) {
        let (lat, lon) = geo::unproject(p.at);
        let routes: Vec<&str> = p.routes.iter().map(String::as_str).collect();
        println!(
            "{:.1}\t{:.1}\t{lat:.6}\t{lon:.6}\t{:?}\t{:?}\t{}\t{}",
            p.area,
            p.long,
            p.made,
            p.street,
            p.name,
            routes.join(" ")
        );
    }
    // Streets cross the borders of tiles.
    let mut streets: HashMap<u32, f64> = HashMap::new();
    for (e, area) in inside.into_iter().flatten() {
        *streets.entry(e).or_default() += area;
    }
    let mut streets: Vec<(u32, f64)> = streets.into_iter().filter(|s| s.1 > 2.0).collect();
    streets.sort_by(|a, b| b.1.total_cmp(&a.1));
    println!(
        "asphalt in the lanes of {} pieces of concrete streets, {:.0} m2",
        streets.len(),
        streets.iter().map(|s| s.1).sum::<f64>(),
    );
    for (e, area) in streets.iter().take(args.count) {
        let e = &roads.edges[*e as usize];
        let middle = e.points[e.points.len() / 2];
        let (lat, lon) = geo::unproject(ribbon::xy(middle));
        let name = e.name.map_or("", |n| roads.names[n as usize].as_str());
        println!("{area:.1}\t{lat:.6}\t{lon:.6}\t{name}");
    }
    Ok(())
}
