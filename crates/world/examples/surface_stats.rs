//! Times the surface build for every tile near a place, and checks the seams.
//!
//! `surface_stats <lat> <lon> [radius in tiles]`.  With `STORED=1`, reads the
//! surfaces from the pack instead, as the game does.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use glam::DVec2;
use rtd_core::geo::{TILE_SIZE, TileId, project};
use rtd_core::pack;
use rtd_world::surface::SurfaceBuilder;

/// Seconds this thread has spent on a CPU, which a busy machine does not
/// inflate.
fn cpu() -> f64 {
    let s = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap_or_default();
    s.split(' ')
        .next()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(0.0)
        / 1e9
}

fn main() -> anyhow::Result<()> {
    let a: Vec<f64> = std::env::args()
        .skip(1)
        .map(|s| s.parse())
        .collect::<Result<_, _>>()?;
    let dir = pack::data_dir();
    let t = Instant::now();
    let roads = Arc::new(pack::load(&dir.join("pack/roads.bin"))?);
    let rails = Arc::new(pack::load(&dir.join("pack/rails.bin"))?);
    let load = t.elapsed();
    let t = Instant::now();
    let mut b = SurfaceBuilder::new(roads, rails);
    if std::env::var_os("STORED").is_some() {
        b = b.with_stored(&dir);
    }
    println!("load {load:.0?}, index {:.0?}", t.elapsed());
    let c = TileId::containing(project(a[0], a[1]));
    let r = a.get(2).copied().unwrap_or(0.0) as i32;
    let mut built = BTreeMap::new();
    for y in c.y - r..=c.y + r {
        for x in c.x - r..=c.x + r {
            let id = TileId { x, y };
            let Ok(tile) = pack::load(&pack::tile_path(&dir, id)) else {
                continue;
            };
            let t = cpu();
            let s = b.build(&tile);
            let full = cpu() - t;
            println!(
                "{x},{y}: {:.1} ms, {} triangles, {} sheets, {} coarse",
                full * 1e3,
                s.sheets.iter().map(|s| s.triangles.len()).sum::<usize>(),
                s.sheets.len(),
                s.coarse.iter().map(|s| s.triangles.len()).sum::<usize>(),
            );
            built.insert((x, y), s);
        }
    }
    // Heights just inside both tiles of a border.
    let mut worst = (0.0, DVec2::ZERO);
    for ((x, y), s) in &built {
        for (dx, dy) in [(1, 0), (0, 1)] {
            let Some(o) = built.get(&(x + dx, y + dy)) else {
                continue;
            };
            for i in 0..5120 {
                let along = (i as f64 + 0.5) * TILE_SIZE / 5120.0;
                let side = DVec2::new(dx as f64, dy as f64);
                let p = o.id.origin() + side.perp().abs() * along;
                let e = side * 1e-3;
                let hits = (s.at(p - e, 1e4, 0.0), o.at(p + e, 1e4, 0.0));
                if let (Some(a), Some(b)) = hits
                    && (a.z - b.z).abs() > worst.0
                {
                    worst = ((a.z - b.z).abs(), p);
                }
            }
        }
    }
    println!("largest step at a seam: {:.4} m at {:?}", worst.0, worst.1);
    Ok(())
}
