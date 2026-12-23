//! DRCOG's pavement outlines, traced from the 2024 DRAPP photos: curb to curb
//! at the flowline, with medians and islands apart.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use anyhow::{Context, Result};
use glam::DVec2;
use rayon::prelude::*;
use serde::Deserialize;

use crate::build::{cached, fingerprint};
use crate::imagery::project::from_state_plane;

pub const FILE: &str = "drcog/edge_pavement_polygon_total.json";
pub const URL: &str = "https://rdcarchive.s3.us-east-2.amazonaws.com/geospatial_data/\
    planimetrics_2024_edge_pavement_polygon_total/planimetrics_2024_edge_pavement_polygon_total.json";

/// Outlines in world meters, each an outer ring and its holes, and whether the
/// shape is a median or an island.
pub type Shapes = Vec<(Vec<Vec<DVec2>>, bool)>;

#[derive(Deserialize)]
struct Collection {
    features: Vec<Feature>,
}

#[derive(Deserialize)]
struct Feature {
    attributes: Attributes,
    geometry: Option<Geometry>,
}

#[derive(Deserialize)]
struct Attributes {
    #[serde(rename = "Type")]
    kind: Option<String>,
}

#[derive(Deserialize)]
struct Geometry {
    rings: Option<Vec<Vec<[f64; 2]>>>,
    #[serde(rename = "curveRings")]
    curves: Option<Vec<Vec<Vertex>>>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Vertex {
    Point([f64; 2]),
    /// An arc's end, and a point on the arc.
    Arc {
        c: [[f64; 2]; 2],
    },
    /// Part of an ellipse, always short: its end, and how to draw the curve.
    Ellipse {
        a: Vec<serde_json::Value>,
    },
}

pub fn key(data: &Path) -> Result<String> {
    fingerprint(&data.join("sources").join(FILE))
}

pub fn load(data: &Path) -> Result<Shapes> {
    let path = data.join("sources").join(FILE);
    let key = key(data)?;
    cached(data, "pavement.bin", &key, || {
        let all: Collection = serde_json::from_reader(BufReader::new(File::open(&path)?))
            .with_context(|| format!("reading {}", path.display()))?;
        Ok(all
            .features
            .into_par_iter()
            .filter_map(|f| {
                let g = f.geometry?;
                let rings = g.rings.unwrap_or_else(|| {
                    let ring = |r: Vec<Vertex>| {
                        r.into_iter()
                            .flat_map(|v| match v {
                                Vertex::Point(p) => vec![p],
                                Vertex::Arc { c: [end, through] } => vec![through, end],
                                Vertex::Ellipse { a } => a
                                    .into_iter()
                                    .take(1)
                                    .filter_map(|end| serde_json::from_value(end).ok())
                                    .collect(),
                            })
                            .collect()
                    };
                    g.curves.into_iter().flatten().map(ring).collect()
                });
                let rings: Vec<Vec<DVec2>> = rings
                    .into_iter()
                    .filter(|r: &Vec<[f64; 2]>| r.len() > 3)
                    .map(|r| r.into_iter().map(|p| from_state_plane(p.into())).collect())
                    .collect();
                let median = f.attributes.kind.as_deref() == Some("Median");
                (!rings.is_empty()).then_some((rings, median))
            })
            .collect())
    })
}
