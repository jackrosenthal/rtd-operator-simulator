//! Curated TOML, the ads, and the pictures of the places, under `assets/`.
//! Release builds embed the files; debug builds read them from the source tree.
//! Paths are relative to `assets/`.

use anyhow::{Context, Result};
use rust_embed::RustEmbed;
use serde::de::DeserializeOwned;

use crate::vehicle::VehicleSpec;

#[derive(RustEmbed)]
#[folder = "../../assets"]
#[include = "*.toml"]
#[include = "liveries/ads/*.svg"]
#[include = "menu/places/*.jpg"]
struct Assets;

pub fn exists(path: &str) -> bool {
    Assets::get(path).is_some()
}

pub fn bytes(path: &str) -> Result<Vec<u8>> {
    let file = Assets::get(path).with_context(|| format!("no asset {path}"))?;
    Ok(file.data.into_owned())
}

pub fn text(path: &str) -> Result<String> {
    String::from_utf8(bytes(path)?).with_context(|| path.to_owned())
}

/// Parses one file, e.g., `service/operating_rules.toml`.
pub fn load<T: DeserializeOwned>(path: &str) -> Result<T> {
    toml::from_str(&text(path)?).with_context(|| format!("parsing {path}"))
}

/// Parses every TOML file below a folder, e.g., `facades/`, sorted by path.
pub fn load_all<T: DeserializeOwned>(folder: &str) -> Result<Vec<T>> {
    let mut paths: Vec<_> = Assets::iter()
        .filter(|p| p.starts_with(folder) && p.ends_with(".toml"))
        .collect();
    paths.sort();
    paths.iter().map(|p| load(p)).collect()
}

/// Every `assets/vehicles/<id>.toml`, sorted by id.
pub fn vehicle_specs() -> Result<Vec<VehicleSpec>> {
    load_all("vehicles/")
}
