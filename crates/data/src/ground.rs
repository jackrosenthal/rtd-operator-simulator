//! Lays out the finished ground of every tile ahead of time.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use rayon::prelude::*;
use rtd_core::geo::TileId;
use rtd_core::pack;
use rtd_core::world::Tile;
use rtd_world::surface::SurfaceBuilder;
use tracing::info;

use crate::lidar::Lidar;

/// The tile that a file of the pack holds.
fn id(path: &Path) -> Option<TileId> {
    let (x, y) = path.file_stem()?.to_str()?.split_once('_')?;
    Some(TileId {
        x: x.parse().ok()?,
        y: y.parse().ok()?,
    })
}

/// Works from the packs and the survey of the mountains, and skips tiles that
/// are up to date.
pub fn build(data: &Path) -> Result<()> {
    let pack_dir = data.join("pack");
    let builder = SurfaceBuilder::new(
        Arc::new(pack::load(&pack_dir.join("roads.bin"))?),
        Arc::new(pack::load(&pack_dir.join("rails.bin"))?),
    );
    let tiles = fs::read_dir(pack_dir.join("tiles"))?
        .map(|f| Ok(f?.path()))
        .collect::<Result<Vec<_>>>()?;
    for old in fs::read_dir(pack_dir.join("ground")).into_iter().flatten() {
        let old = old?;
        if !pack_dir.join("tiles").join(old.file_name()).exists() {
            fs::remove_file(old.path())?;
        }
    }
    let mut lidar = Lidar::open(&data.join("sources"))?;
    let surveyed: Vec<Tile> = tiles
        .par_iter()
        .filter(|p| id(p).is_some_and(|id| lidar.holds(id)))
        .map(|p| pack::load(p))
        .collect::<Result<_>>()?;
    lidar.cover(surveyed.iter());
    let bytes = AtomicU64::new(0);
    tiles.par_iter().try_for_each(|path| -> Result<()> {
        let tile: Tile = pack::load(path)?;
        bytes.fetch_add(
            builder.store(&tile, lidar.relief(&tile)?.as_ref(), data)?,
            Ordering::Relaxed,
        );
        Ok(())
    })?;
    info!(
        "ground of {} tiles, {} MB",
        tiles.len(),
        bytes.into_inner() / 1_000_000
    );
    Ok(())
}
