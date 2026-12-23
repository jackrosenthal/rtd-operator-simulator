//! Lays out the finished ground of every tile ahead of time.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use rayon::prelude::*;
use rtd_core::pack;
use rtd_core::world::Tile;
use rtd_world::surface::SurfaceBuilder;
use tracing::info;

/// Works from the packs alone, and skips tiles that are up to date.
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
    let bytes = AtomicU64::new(0);
    tiles.par_iter().try_for_each(|path| -> Result<()> {
        let tile: Tile = pack::load(path)?;
        bytes.fetch_add(builder.store(&tile, data)?, Ordering::Relaxed);
        Ok(())
    })?;
    info!(
        "ground of {} tiles, {} MB",
        tiles.len(),
        bytes.into_inner() / 1_000_000
    );
    Ok(())
}
