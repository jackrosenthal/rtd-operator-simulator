//! DRCOG's pavement outlines, traced from the 2024 DRAPP photos: curb to curb
//! at the flowline, with medians and islands apart.  The same edges come a
//! second time as lines, which tell where there is a curb.  Another file has
//! the outlines of the sidewalks.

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

pub const LINES: &str = "drcog/edge_pavement_line_total.json";
pub const LINES_URL: &str = "https://rdcarchive.s3.us-east-2.amazonaws.com/geospatial_data/\
    planimetrics_2024_edge_pavement_line_total/planimetrics_2024_edge_pavement_line_total.json";

pub const WALKS: &str = "drcog/drcog-sidewalks.json";
pub const WALKS_URL: &str = "https://rdcarchive.s3.us-east-2.amazonaws.com/geospatial_data/\
    planimetrics_2024_polygon_sidewalks_total/planimetrics_2024_polygon_sidewalks_total.json";

/// Edges of the pavement in world meters, and whether each has a curb.
pub type Lines = Vec<(Vec<DVec2>, bool)>;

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
    #[serde(rename = "Curb")]
    curb: Option<String>,
}

#[derive(Deserialize)]
struct Geometry {
    #[serde(alias = "paths")]
    rings: Option<Vec<Vec<[f64; 2]>>>,
    #[serde(rename = "curveRings", alias = "curvePaths")]
    curves: Option<Vec<Vec<Vertex>>>,
}

impl Geometry {
    /// Rings or paths of at least `least` points, in world meters.
    fn parts(self, least: usize) -> Vec<Vec<DVec2>> {
        let parts = self.rings.unwrap_or_else(|| {
            let part = |r: Vec<Vertex>| {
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
            self.curves.into_iter().flatten().map(part).collect()
        });
        parts
            .into_iter()
            .filter(|r: &Vec<[f64; 2]>| r.len() >= least)
            .map(|r| r.into_iter().map(|p| from_state_plane(p.into())).collect())
            .collect()
    }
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

/// Identifies the files.
pub fn key(data: &Path) -> Result<String> {
    let [outlines, lines, walks] =
        [FILE, LINES, WALKS].map(|f| fingerprint(&data.join("sources").join(f)));
    Ok(format!("{} {} {}", outlines?, lines?, walks?))
}

fn read(path: &Path) -> Result<Vec<Feature>> {
    let all: Collection = serde_json::from_reader(BufReader::new(File::open(path)?))
        .with_context(|| format!("reading {}", path.display()))?;
    Ok(all.features)
}

pub fn load(data: &Path) -> Result<Shapes> {
    shapes(data, FILE, "pavement.bin")
}

/// Outlines of the sidewalks.
pub fn walks(data: &Path) -> Result<Shapes> {
    shapes(data, WALKS, "sidewalks.bin")
}

fn shapes(data: &Path, file: &str, cache: &str) -> Result<Shapes> {
    let path = data.join("sources").join(file);
    cached(data, cache, &fingerprint(&path)?, || {
        Ok(read(&path)?
            .into_par_iter()
            .filter_map(|f| {
                let rings = f.geometry?.parts(4);
                let median = f.attributes.kind.as_deref() == Some("Median");
                (!rings.is_empty()).then_some((rings, median))
            })
            .collect())
    })
}

pub fn lines(data: &Path) -> Result<Lines> {
    let path = data.join("sources").join(LINES);
    cached(data, "pavement-lines.bin", &fingerprint(&path)?, || {
        Ok(read(&path)?
            .into_par_iter()
            .filter_map(|f| {
                let curb = match f.attributes.curb?.as_str() {
                    "No curb" => false,
                    "Curb with pan" | "Curb without pan" => true,
                    _ => return None,
                };
                Some((f.geometry?.parts(2), curb))
            })
            .flat_map_iter(|(parts, curb)| parts.into_iter().map(move |p| (p, curb)))
            .collect())
    })
}
