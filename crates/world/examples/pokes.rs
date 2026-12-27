//! Counts triangles of the ground which belong to one road, but reach over the
//! lanes of another road beside.  The wear of the wrong road shows there.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use glam::{DVec2, DVec3};
use rayon::prelude::*;
use rtd_core::geo::{self, TILE_SIZE, TileId};
use rtd_core::pack::{self, DataArgs};
use rtd_core::world::{EdgeIx, LaneKind, RoadClass, RoadEdge, RoadGraph, Tile};
use rtd_world::surface::{Ground, SurfaceBuilder, ribbon};

#[derive(Parser)]
struct Args {
    /// Smallest part of a triangle to count, in square meters.
    #[arg(long, default_value_t = 0.5)]
    least: f64,
    /// How many roads to list.
    #[arg(long, default_value_t = 20)]
    count: usize,
    /// Only tiles which contain these places, as `lat,lon,lat,lon`.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    at: Vec<f64>,
    /// Lay the ground out anew instead of reading the pack.
    #[arg(long)]
    fresh: bool,
    #[command(flatten)]
    data: DataArgs,
}

/// Points along each side of a triangle to test.
const STEPS: usize = 6;
/// Meters of height between a road and the ground on the road.
const LEVEL: f64 = 2.0;
/// Meters by which a point must lie inside or outside.
const MARGIN: f64 = 0.4;

struct Road<'a> {
    ix: u32,
    e: &'a RoadEdge,
    points: Vec<DVec3>,
    lo: DVec2,
    hi: DVec2,
    /// Meters from the centerline to the outsides of the lanes with traffic,
    /// positive to the right.
    lanes: (f64, f64),
}

impl<'a> Road<'a> {
    fn new(ix: EdgeIx, e: &'a RoadEdge, origin: DVec2) -> Option<Self> {
        let points: Vec<DVec3> = e
            .points
            .iter()
            .map(|p| DVec3::from(p.map(f64::from)) - origin.extend(0.0))
            .collect();
        let wide = f64::from(e.width());
        let flat = || points.iter().map(|p| p.truncate());
        let lanes = e.lanes.iter().enumerate();
        let lanes = lanes
            .filter(|(_, l)| matches!(l.kind, LaneKind::Drive | LaneKind::Bus | LaneKind::Express));
        let lanes = lanes.map(|(i, l)| {
            let (mid, half) = (f64::from(e.lane_offset(i)), f64::from(l.width) / 2.0);
            (mid - half, mid + half)
        });
        Some(Self {
            ix: ix.0,
            e,
            lo: flat().fold(DVec2::INFINITY, DVec2::min) - wide,
            hi: flat().fold(DVec2::NEG_INFINITY, DVec2::max) + wide,
            lanes: lanes.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?,
            points,
        })
    }

    fn near(&self, p: DVec2) -> bool {
        p.cmpge(self.lo).all() && p.cmple(self.hi).all()
    }

    /// Meters to the right of the centerline, and the road's direction.
    fn place(&self, p: DVec3) -> Option<(f64, DVec2)> {
        let mut best: Option<(f64, DVec2)> = None;
        for w in self.points.windows(2) {
            let d = (w[1] - w[0]).truncate();
            let long = d.length().max(1e-6);
            let from = p.truncate() - w[0].truncate();
            let t = from.dot(d) / (long * long);
            if !(0.0..=1.0).contains(&t) || (w[0].lerp(w[1], t).z - p.z).abs() > LEVEL {
                continue;
            }
            let right = -d.perp_dot(from) / long;
            if best.is_none_or(|b| right.abs() < b.0.abs()) {
                best = Some((right, d / long));
            }
        }
        best
    }
}

/// The road which each triangle covers in part, with the square meters there.
fn pokes(surfaces: &SurfaceBuilder, tile: &Tile, least: f64) -> Vec<(u32, f64)> {
    let origin = tile.id.origin();
    let near = surfaces.edges_within(origin, origin + DVec2::splat(TILE_SIZE));
    let roads: Vec<Road> = near
        .into_iter()
        .map(|ix| (ix, &surfaces.roads.edges[ix.ix()]))
        .filter(|(_, e)| ribbon::street(e.class))
        .filter_map(|(ix, e)| Road::new(ix, e, origin))
        .collect();
    let by_edge: HashMap<u32, usize> = roads.iter().enumerate().map(|(i, r)| (r.ix, i)).collect();
    let mut out = Vec::new();
    for sheet in &surfaces.build(tile).sheets {
        for t in &sheet.triangles {
            let Some(&owner) = t.edge.and_then(|e| by_edge.get(&e.0)) else {
                continue;
            };
            if !matches!(t.ground, Ground::Road(_)) {
                continue;
            }
            let v = t.v.map(|v| sheet.positions[v as usize].as_dvec3());
            let area = (v[1] - v[0]).cross(v[2] - v[0]).length() / 2.0;
            let mid = ((v[0] + v[1] + v[2]) / 3.0).truncate();
            if area < least {
                continue;
            }
            let mine = &roads[owner];
            let others: Vec<&Road> = roads
                .iter()
                .filter(|o| {
                    o.ix != mine.ix && (v.iter().any(|p| o.near(p.truncate())) || o.near(mid))
                })
                .collect();
            if others.is_empty() {
                continue;
            }
            let (mut all, mut wrong) = (0u32, HashMap::<u32, u32>::new());
            for i in 0..=STEPS {
                for j in 0..=STEPS - i {
                    let (a, b) = (i as f64 / STEPS as f64, j as f64 / STEPS as f64);
                    let p = v[0] + (v[1] - v[0]) * a + (v[2] - v[0]) * b;
                    all += 1;
                    let Some((x, dir)) = mine.place(p) else {
                        continue;
                    };
                    if x.abs() < f64::from(mine.e.width()) / 2.0 + MARGIN {
                        continue;
                    }
                    let over = others.iter().find(|o| {
                        o.place(p).is_some_and(|(x, d)| {
                            let lanes = o.lanes.0 + MARGIN..o.lanes.1 - MARGIN;
                            lanes.contains(&x) && d.dot(dir).abs() > 0.7
                        })
                    });
                    if let Some(o) = over {
                        *wrong.entry(o.ix).or_default() += 1;
                    }
                }
            }
            for (o, n) in wrong {
                let part = area * f64::from(n) / f64::from(all);
                if part >= least {
                    out.push((o, part));
                }
            }
        }
    }
    out
}

fn main() -> Result<()> {
    let args = Args::parse();
    let dir = &args.data.dir;
    let load = |name: &str| dir.join("pack").join(name);
    let roads: Arc<RoadGraph> = Arc::new(pack::load(&load("roads.bin"))?);
    let rails = Arc::new(pack::load(&load("rails.bin"))?);
    let places = args.at.as_chunks::<2>().0;
    let mut tiles: BTreeSet<TileId> = places
        .iter()
        .map(|p| TileId::containing(geo::project(p[0], p[1])))
        .collect();
    if tiles.is_empty() {
        let streets = roads.edges.iter().filter(|e| ribbon::street(e.class));
        tiles.extend(
            streets
                .flat_map(|e| &e.points)
                .map(|&p| TileId::containing(ribbon::xy(p))),
        );
    }
    let mut surfaces = SurfaceBuilder::new(roads.clone(), rails);
    if !args.fresh {
        surfaces = surfaces.with_stored(dir);
    }
    let found: Vec<Vec<(u32, f64)>> = tiles
        .par_iter()
        .filter_map(|id| pack::load::<Tile>(&pack::tile_path(dir, *id)).ok())
        .map(|tile| pokes(&surfaces, &tile, args.least))
        .collect();
    println!("{} tiles of {}", found.len(), tiles.len());
    let found: Vec<(u32, f64)> = found.into_iter().flatten().collect();
    let freeway = |e: &u32| roads.edges[*e as usize].class == RoadClass::Motorway;
    for (name, fast) in [("freeways", true), ("other streets", false)] {
        let some = || found.iter().filter(|f| freeway(&f.0) == fast);
        println!(
            "{name}: {} triangles, {:.0} m2",
            some().count(),
            some().map(|f| f.1).sum::<f64>()
        );
    }
    let mut by_road: HashMap<u32, (usize, f64)> = HashMap::new();
    for (e, area) in found {
        let r = by_road.entry(e).or_default();
        *r = (r.0 + 1, r.1 + area);
    }
    let mut by_road: Vec<(u32, (usize, f64))> = by_road.into_iter().collect();
    by_road.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
    println!("m2\ttriangles\tlat\tlon\troad");
    for (e, (n, area)) in by_road.iter().take(args.count) {
        let e = &roads.edges[*e as usize];
        let (lat, lon) = geo::unproject(ribbon::xy(e.points[e.points.len() / 2]));
        let name = e.name.map_or("", |n| roads.names[n as usize].as_str());
        println!("{area:.0}\t{n}\t{lat:.6}\t{lon:.6}\t{name}");
    }
    Ok(())
}
