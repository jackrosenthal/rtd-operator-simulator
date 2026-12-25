//! Where the game keeps settings and saved shifts, and how files are written.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result};

/// `rtd-sim` under the platform's configuration directory.  The player can
/// choose another folder; see [`crate::config::Flags`].
pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .or_else(|| {
            let folder = if cfg!(target_os = "macos") {
                "Library/Application Support"
            } else {
                ".config"
            };
            std::env::home_dir().map(|h| h.join(folder))
        })
        .unwrap_or_default()
        .join("rtd-sim")
}

/// The career record, which outlives the packs.
pub fn career(folder: &Path) -> PathBuf {
    folder.join("career.toml")
}

static PROTECTED: AtomicBool = AtomicBool::new(false);

/// Leaves the player's files alone from now on, for runs without a player.
pub fn protect() {
    PROTECTED.store(true, Ordering::Relaxed);
}

pub fn protected() -> bool {
    PROTECTED.load(Ordering::Relaxed)
}

/// Replaces a file so that a crash leaves either the old or the new content.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if protected() {
        return Ok(());
    }
    let write = || -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let part = path.with_extension("part");
        let mut file = std::fs::File::create(&part)?;
        std::io::Write::write_all(&mut file, bytes)?;
        file.sync_all()?;
        std::fs::rename(&part, path)
    };
    write().with_context(|| format!("writing {}", path.display()))
}
