//! Shapes which the Denver Regional Council of Governments (DRCOG) traces from
//! aerial photos of the whole region every two years.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use glam::DVec2;
use rayon::prelude::*;
use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::imagery::project;

pub const BUILDINGS: &str = "drcog/drcog-buildings.json";
pub const PARKING: &str = "drcog/drcog-parking.json";
pub const DRIVEWAYS: &str = "drcog/drcog-driveways.json";

const ARCHIVE: &str = "https://rdcarchive.s3.us-east-2.amazonaws.com/geospatial_data";

/// Where to download each file.
pub fn downloads() -> impl Iterator<Item = (String, &'static str)> {
    [
        ("planimetrics_2024_building_roofprints_total", BUILDINGS),
        ("planimetrics_2024_paved_parking_total", PARKING),
        ("planimetrics_2024_polygon_driveways_total", DRIVEWAYS),
    ]
    .into_iter()
    .map(|(layer, file)| (format!("{ARCHIVE}/{layer}/{layer}.json"), file))
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Attributes {
    /// Feet from the ground to the highest point.
    #[serde(rename = "Bldg_Height")]
    pub height: Option<f64>,
    #[serde(rename = "Bldg_Type")]
    pub building: Option<String>,
    /// `Impervious`, `Pervious`, or `Mixed`, for a parking lot.
    #[serde(rename = "Type")]
    pub surface: Option<String>,
    /// Shared by the levels of one building; 0 where unknown.
    #[serde(rename = "Building_ID")]
    pub id: Option<i64>,
}

#[derive(Deserialize)]
struct Geometry {
    /// Absent from the few shapes with curved edges.
    #[serde(default)]
    rings: Vec<Vec<[f64; 2]>>,
}

#[derive(Deserialize)]
struct Raw {
    attributes: Attributes,
    geometry: Option<Geometry>,
}

#[derive(Deserialize)]
struct Collection {
    #[serde(default, rename = "fields")]
    _fields: IgnoredAny,
    features: Vec<Raw>,
}

pub struct Shape {
    /// In world meters, the outline first, and then holes.
    pub rings: Vec<Vec<DVec2>>,
    pub attributes: Attributes,
}

/// Every shape of a layer that starts where `keep` holds; empty when the
/// layer was not downloaded.
pub fn read(sources: &Path, file: &str, keep: impl Fn(DVec2) -> bool + Sync) -> Result<Vec<Shape>> {
    let path = sources.join(file);
    if !path.exists() {
        tracing::warn!("{file} is missing; run `rtd-data fetch`");
        return Ok(vec![]);
    }
    let raw = fs::read(&path)?;
    let c: Collection =
        serde_json::from_slice(&raw).with_context(|| format!("parsing {}", path.display()))?;
    drop(raw);
    Ok(c.features
        .into_par_iter()
        .flat_map_iter(|f| {
            let rings = f.geometry.map(|g| g.rings).unwrap_or_default();
            let near = rings
                .first()
                .and_then(|r| r.first())
                .is_some_and(|p| keep(project::from_state_plane(DVec2::from(*p))));
            near.then(|| split(rings, f.attributes))
                .into_iter()
                .flatten()
        })
        .collect())
}

/// One shape for each outline.  Outlines run clockwise in the source, and
/// holes the other way.
fn split(rings: Vec<Vec<[f64; 2]>>, a: Attributes) -> Vec<Shape> {
    let mut out: Vec<Shape> = Vec::new();
    for r in rings {
        let flat: Vec<DVec2> = r.into_iter().map(DVec2::from).collect();
        let hole = crate::geom::signed_area(&flat) > 0.0;
        let ring = flat.into_iter().map(project::from_state_plane).collect();
        match out.last_mut() {
            Some(s) if hole => s.rings.push(ring),
            _ => out.push(Shape {
                rings: vec![ring],
                attributes: Attributes {
                    height: a.height,
                    building: a.building.clone(),
                    surface: a.surface.clone(),
                    id: a.id,
                },
            }),
        }
    }
    out
}
