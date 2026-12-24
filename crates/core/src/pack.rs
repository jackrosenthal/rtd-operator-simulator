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

use crate::files;
use crate::geo::TileId;

/// Bump on any change to a packed type.
pub const FORMAT_VERSION: u32 = 7;
/// Bump on any change to a type in a file which `rtd-data build` does not
/// write, i.e., `voice.bin`, `sources/roofs.bin`, and `sources/trees`.
pub const SOURCE_VERSION: u32 = 5;
const MAGIC: &[u8; 4] = b"RTDP";

#[derive(clap::Args, Clone, Debug)]
pub struct DataArgs {
    /// Folder with the data packs.
    #[arg(id = "data", long = "data", global = true, value_name = "FOLDER", default_value_os_t = data_dir())]
    pub dir: PathBuf,
}

/// The archive in a release, `data` beside the program where a package has
/// packs, or `rtd-sim` under the platform's data directory.  Read with
/// [`files`], since the result may be an archive.  Programs take [`DataArgs`]
/// instead.
pub fn data_dir() -> PathBuf {
    if let Some(archive) = files::archive_path() {
        return archive;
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
        .or_else(|| {
            let folder = if cfg!(target_os = "macos") {
                "Library/Application Support"
            } else {
                ".local/share"
            };
            std::env::home_dir().map(|h| h.join(folder))
        })
        .unwrap_or_default()
        .join("rtd-sim")
}

pub fn tile_path(data_dir: &Path, id: TileId) -> PathBuf {
    data_dir.join(format!("pack/tiles/{}_{}.bin", id.x, id.y))
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    write(path, value, FORMAT_VERSION)
}

/// Like `save`, for a file which stays when the packs are built again.
pub fn save_source<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    write(path, value, SOURCE_VERSION)
}

fn write<T: Serialize>(path: &Path, value: &T, version: u32) -> Result<()> {
    let mut out = MAGIC.to_vec();
    out.extend(version.to_le_bytes());
    out.extend(zstd::encode_all(postcard::to_stdvec(value)?.as_slice(), 9)?);
    replace(path, &out)
}

/// Writes a file whole.  Takes the place of a link, so that scratch packs which
/// link to the shared ones leave those alone.
pub fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let write = || {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Builds may run side by side.
        let part = path.with_added_extension(format!("part{}", std::process::id()));
        std::fs::write(&part, bytes)?;
        std::fs::rename(&part, path)
    };
    write().with_context(|| format!("writing {}", path.display()))
}

pub fn load<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let (version, body) = read(path)?;
    let remedy = if version < FORMAT_VERSION {
        "rebuild the packs with `rtd-data build`"
    } else {
        "update this checkout, e.g., with `git rebase main`, and compile again"
    };
    ensure!(
        version == FORMAT_VERSION,
        "{} has format {version}, but this program reads format {FORMAT_VERSION}: {remedy}",
        path.display()
    );
    decode(&body)
}

/// Like `load`, for a file from `save_source`.
pub fn load_source<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let (version, body) = read(path)?;
    ensure!(
        version == SOURCE_VERSION,
        "{} has source format {version}, but this program reads source format {SOURCE_VERSION}",
        path.display()
    );
    decode(&body)
}

fn read(path: &Path) -> Result<(u32, Vec<u8>)> {
    let mut raw = files::read(path).with_context(|| format!("reading {}", path.display()))?;
    ensure!(
        raw.len() > 8 && &raw[..4] == MAGIC,
        "{} is not a data pack",
        path.display()
    );
    let body = raw.split_off(8);
    Ok((u32::from_le_bytes(raw[4..8].try_into()?), body))
}

fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T> {
    Ok(postcard::from_bytes(&zstd::decode_all(body)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn saving_over_a_link_keeps_the_file_behind() {
        let dir = std::env::temp_dir().join(format!("rtd-pack-{}", std::process::id()));
        let (shared, scratch) = (dir.join("shared.bin"), dir.join("scratch.bin"));
        save(&shared, &1).unwrap();
        std::os::unix::fs::symlink(&shared, &scratch).unwrap();
        save(&scratch, &2).unwrap();
        assert_eq!(load::<i32>(&shared).unwrap(), 1);
        assert_eq!(load::<i32>(&scratch).unwrap(), 2);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
