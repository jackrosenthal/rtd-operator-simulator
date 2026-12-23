//! On-disk layout of the data packs that `rtd-data` builds.
//!
//! ```text
//! <data dir>/pack/network.bin      network::Network
//! <data dir>/pack/roads.bin        world::RoadGraph
//! <data dir>/pack/rails.bin        world::RailGraph
//! <data dir>/pack/horizon.bin      world::Horizon
//! <data dir>/pack/ridership.bin    ridership::Ridership, when the source is present
//! <data dir>/pack/tiles/X_Y.bin    world::Tile
//! <data dir>/pack/ground/X_Y.bin   the tile's surface, from rtd_world::surface
//! <data dir>/pack/people.bin       people::Pack, which has a layout of its own
//! ```

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use serde::{Serialize, de::DeserializeOwned};

use crate::geo::TileId;

/// Bump on any change to a packed type.
pub const FORMAT_VERSION: u32 = 4;
const MAGIC: &[u8; 4] = b"RTDP";

/// `$RTD_SIM_DATA`, `data` beside the program where a release bundles packs, or
/// `rtd-sim` under the XDG data directory.
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("RTD_SIM_DATA") {
        return d.into();
    }
    let bundled = std::env::current_exe().map(|p| p.with_file_name("data"));
    if let Ok(d) = bundled
        && d.join("pack").is_dir()
    {
        return d;
    }
    std::env::var_os("XDG_DATA_HOME")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|h| h.join(".local/share")))
        .unwrap_or_default()
        .join("rtd-sim")
}

pub fn tile_path(data_dir: &Path, id: TileId) -> PathBuf {
    data_dir.join(format!("pack/tiles/{}_{}.bin", id.x, id.y))
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut out = MAGIC.to_vec();
    out.extend(FORMAT_VERSION.to_le_bytes());
    out.extend(zstd::encode_all(postcard::to_stdvec(value)?.as_slice(), 9)?);
    std::fs::write(path, out).with_context(|| format!("writing {}", path.display()))
}

pub fn load<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let raw = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    ensure!(
        raw.len() > 8 && &raw[..4] == MAGIC,
        "{} is not a data pack",
        path.display()
    );
    let version = u32::from_le_bytes(raw[4..8].try_into()?);
    let remedy = if version < FORMAT_VERSION {
        "rebuild the packs with `rtd-data build`"
    } else {
        "update this checkout, e.g., with `git rebase main`, and compile again"
    };
    ensure!(
        version == FORMAT_VERSION,
        "{} has format {version}, but this program reads format {FORMAT_VERSION}: {remedy}, \
         or set RTD_SIM_DATA to a directory with packs of format {FORMAT_VERSION}",
        path.display()
    );
    Ok(postcard::from_bytes(&zstd::decode_all(&raw[8..])?)?)
}
