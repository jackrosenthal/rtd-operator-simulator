//! What stands at each bus stop, from RTD's Bus Stop Inventory of April 2026.

use std::collections::HashMap;

use anyhow::{Context, Result};
use glam::DVec2;
use rtd_core::assets;
use rtd_core::geo::project;
use serde::Deserialize;

const INVENTORY: &str = include_str!("../../../assets/service/stop_amenities.csv");

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Shelter {
    #[default]
    Missing,
    /// A bus shelter on the sidewalk.
    Removable,
    /// Part of a building or a station's canopy.
    Permanent,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Amenities {
    pub shelter: Shelter,
    pub bench: bool,
    pub trash: bool,
    /// Middle of the shelter and the way the open front faces, where measured.
    pub place: Option<(DVec2, DVec2)>,
}

#[derive(Deserialize)]
struct Row {
    stop_id: String,
    shelter: String,
    bench: String,
    trash: String,
}

#[derive(Deserialize)]
struct Measured {
    shelter: Vec<Place>,
}

#[derive(Deserialize)]
struct Place {
    stop_id: String,
    at: [f64; 2],
    faces: f64,
}

/// Amenities by stop ID.  Stops newer than the inventory are missing, unless
/// their shelter was measured.
pub fn load() -> Result<HashMap<String, Amenities>> {
    let mut out = HashMap::new();
    for row in csv::Reader::from_reader(INVENTORY.as_bytes()).deserialize() {
        let r: Row = row.context("reading stop_amenities.csv")?;
        let shelter = match r.shelter.as_str() {
            "" => Shelter::Missing,
            "removable" => Shelter::Removable,
            "permanent" => Shelter::Permanent,
            other => anyhow::bail!("stop {}: unknown shelter `{other}`", r.stop_id),
        };
        let amenities = Amenities {
            shelter,
            bench: r.bench == "yes",
            trash: r.trash == "yes",
            place: None,
        };
        out.insert(r.stop_id, amenities);
    }
    let measured: Measured = assets::load("service/stop_shelters.toml")?;
    for m in measured.shelter {
        let a = out.entry(m.stop_id).or_insert(Amenities {
            shelter: Shelter::Removable,
            trash: true,
            ..Default::default()
        });
        let faces = m.faces.to_radians();
        a.place = Some((
            project(m.at[0], m.at[1]),
            DVec2::new(faces.sin(), faces.cos()),
        ));
    }
    Ok(out)
}
