//! Where the game keeps settings and saved shifts, and how files are written.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result};

/// `$RTD_SIM_CONFIG`, or `rtd-sim` under the platform's configuration
/// directory.
pub fn config_dir() -> PathBuf {
    if let Some(d) = KEPT_IN.get() {
        return d.clone();
    }
    if let Some(d) = std::env::var_os("RTD_SIM_CONFIG") {
        return d.into();
    }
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
pub fn career() -> PathBuf {
    config_dir().join("career.toml")
}

static KEPT_IN: OnceLock<PathBuf> = OnceLock::new();

/// Uses another folder instead of the player's.
pub fn keep_in(dir: PathBuf) {
    KEPT_IN.get_or_init(|| dir);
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
