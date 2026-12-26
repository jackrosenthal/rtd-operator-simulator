//! Times the scenery of single tiles on one thread, and counts triangles.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use clap::Parser;
use rtd_core::geo::TileId;
use rtd_core::pack::{self, DataArgs};
use rtd_core::world::{RailGraph, RoadGraph};
use rtd_procgen::facades::Detail;
use rtd_procgen::paint::GroundMaterials;
use rtd_procgen::palette::Palette;
use rtd_procgen::props::{self, Library};
use rtd_procgen::stations::Service;
use rtd_procgen::streets::Streets;
use rtd_procgen::{Placed, TileInput, buildings, ground};
use rtd_render::{Lod, Quality, Settings, Uploader};
use rtd_world::surface::SurfaceBuilder;

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    data: DataArgs,
    /// Tiles as `x,y`; by default, dense ones downtown and along Colfax.
    #[arg(allow_hyphen_values = true)]
    tiles: Vec<String>,
    /// Count the ground's triangles by material instead.
    #[arg(long)]
    ground: bool,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let roads: Arc<RoadGraph> = Arc::new(pack::load(&args.data.dir.join("pack/roads.bin"))?);
    let rails: Arc<RailGraph> = Arc::new(pack::load(&args.data.dir.join("pack/rails.bin"))?);
    let up = Uploader::default();
    let paint = GroundMaterials::new(&up);
    let palette = Arc::new(Palette::new(&up));
    // Christmas Eve, at the quality of a laptop.
    let library = Library::new(palette.clone(), 358).thinned(&Settings::new(Quality::Medium));
    let service = Service::new(&pack::load(&args.data.dir.join("pack/network.bin"))?);
    let streets = Streets::new(&roads, &rails);
    let horizon = pack::load(&args.data.dir.join("pack/horizon.bin"))?;
    let surfaces = SurfaceBuilder::new(roads.clone(), rails.clone())
        .with_horizon(Arc::new(horizon))
        .with_stored(&args.data.dir);
    let tiles = if args.tiles.is_empty() {
        ["1,-1", "0,-1", "4,-4", "4,-1", "4,-3", "14,-12", "-46,57"]
            .map(str::to_owned)
            .to_vec()
    } else {
        args.tiles
    };
    for t in tiles {
        let (x, y) = t.split_once(',').unwrap_or((&t, "0"));
        let id = TileId {
            x: x.parse()?,
            y: y.parse()?,
        };
        let Ok(tile) = pack::load(&pack::tile_path(&args.data.dir, id)) else {
            println!("{t}: no tile");
            continue;
        };
        let surface = surfaces.build(&tile);
        let input = TileInput {
            tile: &tile,
            roads: &roads,
            rails: &rails,
            surface: &surface,
        };
        if args.ground {
            pave(&t, &input, &surfaces, &paint);
            continue;
        }
        let furniture = [Detail::Near, Detail::Middle].map(|d| {
            let mut best = Duration::MAX;
            for _ in 0..12 {
                let start = cpu();
                std::hint::black_box(props::build(&library, &streets, &service, &input, d));
                best = best.min(cpu() - start);
            }
            best
        });
        print!(
            "{t}: furniture {:.1?}, farther {:.1?}; {} buildings",
            furniture[0],
            furniture[1],
            tile.buildings.len()
        );
        for d in [Detail::Near, Detail::Middle] {
            let mut best = Duration::MAX;
            let mut built = Vec::new();
            for _ in 0..12 {
                let start = cpu();
                built = buildings::build(&palette, &streets, &input, d).meshes;
                best = best.min(cpu() - start);
            }
            let (count, bytes) = size(&built);
            let count = count.map(|n| format!("{:.2}", n as f64 / 1e6)).join("/");
            print!(
                "; {d:?} {best:.0?}, {count} M triangles, {} MB",
                bytes >> 20
            );
        }
        println!();
    }
    Ok(())
}

/// Prints the pavement and land of a tile as drawn from far away, and close up.
fn pave(name: &str, input: &TileInput, surfaces: &SurfaceBuilder, m: &GroundMaterials) {
    let named = [
        ("asphalt", m.asphalt),
        ("lot", m.lot),
        ("highway", m.highway),
        ("concrete road", m.concrete_road),
        ("yard", m.yard),
        ("slabs", m.slabs),
        ("sidewalk", m.sidewalk),
        ("gravel", m.gravel),
        ("dirt", m.dirt),
        ("grass", m.grass),
        ("prairie", m.prairie),
        ("verge", m.verge),
        ("slope", m.slope),
        ("white paint", m.white),
        ("yellow paint", m.yellow),
        ("red lane", m.red_lane),
        ("brick", m.brick),
        ("curb", m.curb),
        ("sealant", m.sealant),
        ("seam", m.seam),
        ("stain", m.stain),
        ("patch", m.patch),
        ("fresh asphalt", m.fresh),
        ("new white paint", m.new_white),
        ("new yellow paint", m.new_yellow),
        ("tactile", m.tactile),
        ("mulch", m.mulch),
        ("wall", m.wall),
    ];
    for d in [Detail::Near, Detail::Middle, Detail::Far] {
        let start = cpu();
        let built = ground::build(input, surfaces, m, d);
        let took = cpu() - start;
        let held = |l: &Lod| l.mesh.indices.len() * 4 + l.mesh.positions.len() * 40;
        let bytes: usize = built.iter().flat_map(|p| &p.lods).map(held).sum();
        let ends = ["far", "close"];
        for end in &ends[..if d == Detail::Near { 2 } else { 1 }] {
            let mut count = HashMap::new();
            let drawn = built.iter().filter_map(|p| match *end {
                "far" => p.lods.last(),
                _ => p.lods.first(),
            });
            for s in drawn.flat_map(|l| &l.mesh.sections) {
                let name = named.iter().find(|n| n.1 == s.material);
                *count.entry(name.map_or("other", |n| n.0)).or_default() += s.indices.len() / 3;
            }
            let mut count: Vec<(&str, usize)> = count.into_iter().collect();
            count.sort_by_key(|c| std::cmp::Reverse(c.1));
            let total: usize = count.iter().map(|c| c.1).sum();
            println!(
                "{name} {d:?} {end}, {} ms, {} MB: {total} triangles, {count:?}",
                took.as_millis(),
                bytes >> 20
            );
        }
    }
}

/// Triangles per level, and bytes on the GPU.
fn size(built: &[Placed]) -> ([usize; 3], usize) {
    let mut count = [0; 3];
    let mut bytes = 0;
    for l in built.iter().flat_map(|p| p.lods.iter().rev().enumerate()) {
        count[2 - l.0] += l.1.mesh.indices.len() / 3;
        bytes += l.1.mesh.indices.len() * 4 + l.1.mesh.positions.len() * 40;
    }
    (count, bytes)
}

/// Time that this thread spent running, which holds up on a busy machine.
fn cpu() -> Duration {
    let stat = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    let ns = stat.split(' ').next().and_then(|s| s.parse().ok());
    Duration::from_nanos(ns.unwrap_or(0))
}
