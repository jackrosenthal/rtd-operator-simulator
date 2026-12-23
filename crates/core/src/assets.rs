//! Curated TOML under `assets/`.  Release builds embed the files; debug builds
//! read them from the source tree.  Paths are relative to `assets/`.

use anyhow::{Context, Result};
use rust_embed::RustEmbed;
use serde::de::DeserializeOwned;

use crate::vehicle::VehicleSpec;

#[derive(RustEmbed)]
#[folder = "../../assets"]
#[include = "*.toml"]
struct Assets;

pub fn exists(path: &str) -> bool {
    Assets::get(path).is_some()
}

/// Parses one file, e.g., `service/operating_rules.toml`.
pub fn load<T: DeserializeOwned>(path: &str) -> Result<T> {
    let file = Assets::get(path).with_context(|| format!("no asset {path}"))?;
    let text = std::str::from_utf8(&file.data).with_context(|| path.to_owned())?;
    toml::from_str(text).with_context(|| format!("parsing {path}"))
}

/// Every `assets/vehicles/<id>.toml`, sorted by id.
pub fn vehicle_specs() -> Result<Vec<VehicleSpec>> {
    let mut paths: Vec<_> = Assets::iter()
        .filter(|p| p.starts_with("vehicles/"))
        .collect();
    paths.sort();
    paths.iter().map(|p| load(p)).collect()
}
