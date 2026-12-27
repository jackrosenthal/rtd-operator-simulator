//! Counts faults in the paint of junctions over the whole map.

use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::Result;
use clap::Parser;
use glam::DVec2;
use rayon::prelude::*;
use rtd_core::geo::{self, TileId};
use rtd_core::pack::{self, DataArgs};
use rtd_core::world::{EdgeIx, RailGraph, RoadClass, RoadEdge, RoadGraph, Tile};
use rtd_procgen::drape::Drape;
use rtd_procgen::markings::{self, Painter, Plan};
use rtd_procgen::paint::GroundMaterials;
use rtd_render::{MeshData, Uploader};
use rtd_world::surface::SurfaceBuilder;
use rtd_world::surface::ribbon::{Drift, Ribbon, street, xy};

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    data: DataArgs,
    /// Only within `--radius` meters of `lat,lon`.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    at: Vec<f64>,
    #[arg(long, default_value_t = 250.0)]
    radius: f64,
    /// How many of the worst places to list.
    #[arg(long, default_value_t = 20)]
    list: usize,
}

/// Square meters of one link's lines.
#[derive(Clone, Copy, Default)]
struct Lines {
    /// On the pavement of a street which the link joins.
    astray: f64,
    yellow: f64,
}

/// A street near a link.
struct Near {
    r: Ribbon,
    drift: Drift,
    e: EdgeIx,
}

impl Near {
    fn covers(&self, g: &RoadGraph, p: DVec2) -> bool {
        (1..self.r.p.len()).any(|k| {
            let (a, d) = (self.r.p[k - 1], self.r.p[k] - self.r.p[k - 1]);
            let t = (p - a).dot(d) / d.length_squared().max(1e-9);
            let s = self.r.s[k - 1] + t * d.length();
            // Lines which end at the edge of the street are right.
            let half = self.drift.half(&g.edges[self.e.ix()], s) - 0.5;
            (0.0..=1.0).contains(&t) && p.distance(a + d * t) < half
        })
    }
}

/// Streets which a turn lane or a ramp joins at an intersection.
fn joins(e: &RoadEdge) -> bool {
    street(e.class) && !e.link && e.class != RoadClass::Motorway
}

/// Paint of the links on a tile.
fn links(b: &SurfaceBuilder, id: TileId, m: &GroundMaterials, tile: &Tile) -> Vec<(u32, Lines)> {
    let g = &*b.roads;
    let origin = id.origin();
    let mut plan = Plan::new(b, origin);
    let edges = std::mem::take(&mut plan.edges);
    let link = |e: &EdgeIx| {
        let e = &g.edges[e.ix()];
        let one_way = e.lanes.iter().all(|l| l.forward == e.lanes[0].forward);
        e.link && one_way && street(e.class)
    };
    if !edges.iter().any(link) {
        return Vec::new();
    }
    plan.crosswalks.clear();
    let surface = b.build(tile);
    let mut out = Vec::new();
    for sheet in &surface.sheets {
        let drape = Drape::new(sheet);
        let mut paint = |edges: Vec<EdgeIx>| {
            plan.edges = edges;
            let mut mesh = MeshData::default();
            let mut painter = Painter {
                drape: &drape,
                out: &mut mesh,
            };
            markings::paint(&mut painter, b, &plan, sheet.part, false, m);
            mesh
        };
        let common = paint(Vec::new()).indices.len();
        for &ix in edges
            .iter()
            .filter(|e| link(e) && b.part(**e) == sheet.part)
        {
            let mesh = paint(vec![ix]);
            if mesh.indices.len() == common {
                continue;
            }
            let points = || g.edges[ix.ix()].points.iter().map(|p| xy(*p));
            let lo = points().reduce(DVec2::min).unwrap_or_default() - 20.0;
            let hi = points().reduce(DVec2::max).unwrap_or_default() + 20.0;
            let near: Vec<Near> = b
                .edges_within(lo, hi)
                .into_iter()
                .filter(|&o| {
                    let e = &g.edges[o.ix()];
                    joins(e) && b.part(o) == sheet.part
                })
                .map(|e| {
                    let drift = b.drift(e);
                    let r = Ribbon::new(g, e, origin, &drift, |_| false);
                    Near { r, drift, e }
                })
                .collect();
            let mut lines = Lines::default();
            for s in &mesh.sections {
                let range = s.indices.start as usize..s.indices.end as usize;
                for t in mesh.indices[range].as_chunks::<3>().0 {
                    let [p, q, r] = t.map(|i| mesh.positions[i as usize].truncate().as_dvec2());
                    let area = (q - p).perp_dot(r - p).abs() / 2.0;
                    let c = (p + q + r) / 3.0;
                    if near.iter().any(|n| n.covers(g, c)) {
                        lines.astray += area;
                    }
                    if s.material == m.yellow || s.material == m.new_yellow {
                        lines.yellow += area;
                    }
                }
            }
            out.push((ix.0, lines));
        }
    }
    out
}

fn main() -> Result<()> {
    let args = Args::parse();
    let load = |name: &str| args.data.dir.join("pack").join(name);
    let roads: Arc<RoadGraph> = Arc::new(pack::load(&load("roads.bin"))?);
    let rails: Arc<RailGraph> = Arc::new(pack::load(&load("rails.bin"))?);
    let center = match args.at[..] {
        [lat, lon] => Some(geo::project(lat, lon)),
        _ => None,
    };
    let within = |p: DVec2| center.is_none_or(|c| c.distance(p) < args.radius);
    let mut ids: Vec<TileId> = roads
        .edges
        .iter()
        .filter(|e| e.link && street(e.class))
        .flat_map(|e| e.points.iter().map(|p| xy(*p)))
        .filter(|p| within(*p))
        .map(TileId::containing)
        .collect();
    ids.sort_by_key(|i| (i.x, i.y));
    ids.dedup();
    let materials = GroundMaterials::new(&Uploader::default());
    let surfaces = SurfaceBuilder::new(roads.clone(), rails).with_stored(&args.data.dir);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    let found: Vec<(u32, Lines)> = pool.install(|| {
        ids.par_iter()
            .flat_map_iter(|id| {
                let tile = pack::load::<Tile>(&pack::tile_path(&args.data.dir, *id));
                tile.map_or_else(
                    |_| Vec::new(),
                    |mut t| {
                        rtd_world::correct(&mut t);
                        links(&surfaces, *id, &materials, &t)
                    },
                )
            })
            .collect()
    });
    let mut all: BTreeMap<u32, Lines> = BTreeMap::new();
    for (e, l) in found {
        let sum = all.entry(e).or_default();
        sum.astray += l.astray;
        sum.yellow += l.yellow;
    }
    // Meters of a line 12 cm wide.
    let meters = |area: f64| area / 0.12;
    let astray = all.values().filter(|l| meters(l.astray) > 1.0).count();
    let sum: f64 = all.values().map(|l| meters(l.astray)).sum();
    let meets = |e: &u32| {
        let e = &roads.edges[*e as usize];
        [e.from, e.to].iter().any(|n| {
            let mut edges = roads.nodes[n.ix()].edges.iter();
            edges.any(|o| joins(&roads.edges[o.ix()]))
        })
    };
    let yellow = |(e, l): &(&u32, &Lines)| meets(e) && meters(l.yellow) > 1.0;
    let yellow = all.iter().filter(yellow).count();
    println!("{} links with lines", all.len());
    println!("{astray} with lines out in a street, {sum:.0} m in all");
    println!("{yellow} which meet a street with a yellow line");
    let mut worst: Vec<_> = all.iter().collect();
    worst.sort_by(|a, b| b.1.astray.total_cmp(&a.1.astray));
    for (e, l) in worst.into_iter().take(args.list) {
        let points = &roads.edges[*e as usize].points;
        let (lat, lon) = geo::unproject(xy(points[points.len() / 2]));
        println!(
            "{lat:.6},{lon:.6} edge {e}: {:.0} m in a street, {:.0} m yellow",
            meters(l.astray),
            meters(l.yellow)
        );
    }
    Ok(())
}
