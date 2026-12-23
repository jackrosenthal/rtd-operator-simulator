//! Reads downloaded GeoJSON layers.

use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use flate2::read::MultiGzDecoder;
use glam::DVec2;
use rayon::prelude::*;
use rtd_core::geo;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::sources::MS_QUADKEYS;

type Pos = Vec<f64>;

#[derive(Deserialize)]
#[serde(tag = "type", content = "coordinates")]
enum Geometry {
    Point(Pos),
    MultiPoint(Vec<Pos>),
    LineString(Vec<Pos>),
    MultiLineString(Vec<Vec<Pos>>),
    Polygon(Vec<Vec<Pos>>),
    MultiPolygon(Vec<Vec<Vec<Pos>>>),
}

#[derive(Deserialize)]
struct RawFeature {
    geometry: Option<Geometry>,
    #[serde(default)]
    properties: Map<String, Value>,
}

#[derive(Deserialize)]
struct Collection {
    features: Vec<RawFeature>,
}

pub struct Feature {
    /// Points, lines, or a polygon's rings (outer ring first), in world
    /// meters.
    pub parts: Vec<Vec<DVec2>>,
    pub props: Map<String, Value>,
}

impl Feature {
    pub fn text(&self, k: &str) -> &str {
        self.props.get(k).and_then(Value::as_str).unwrap_or("")
    }
    pub fn num(&self, k: &str) -> Option<f64> {
        self.props.get(k).and_then(Value::as_f64)
    }
}

fn convert(f: RawFeature) -> Vec<Feature> {
    let ring = |r: Vec<Pos>| -> Vec<DVec2> {
        r.iter()
            .filter(|p| p.len() >= 2)
            .map(|p| geo::project(p[1], p[0]))
            .collect()
    };
    let shapes: Vec<Vec<Vec<DVec2>>> = match f.geometry {
        None => vec![],
        Some(Geometry::Point(p)) => vec![vec![ring(vec![p])]],
        Some(Geometry::MultiPoint(p) | Geometry::LineString(p)) => vec![vec![ring(p)]],
        Some(Geometry::MultiLineString(l)) => vec![l.into_iter().map(ring).collect()],
        Some(Geometry::Polygon(l)) => vec![l.into_iter().map(ring).collect()],
        Some(Geometry::MultiPolygon(m)) => m
            .into_iter()
            .map(|l| l.into_iter().map(ring).collect())
            .collect(),
    };
    shapes
        .into_iter()
        .filter(|p| p.iter().all(|r| !r.is_empty()) && !p.is_empty())
        .map(|parts| Feature {
            parts,
            props: f.properties.clone(),
        })
        .collect()
}

/// Every feature of a layer; empty when the layer was not downloaded.
/// Identifies the downloaded copies of `names`.
pub fn fingerprint(sources: &Path, names: &[&str]) -> String {
    names
        .iter()
        .flat_map(|n| fs::read_dir(sources.join(n)).into_iter().flatten())
        .filter_map(|f| f.ok()?.metadata().ok())
        .filter_map(|m| m.modified().ok()?.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .max()
        .unwrap_or(0)
        .to_string()
}

pub fn read(sources: &Path, name: &str) -> Result<Vec<Feature>> {
    let dir = sources.join(name);
    if !dir.exists() {
        tracing::warn!("{name} is missing; run `rtd-data fetch`");
        return Ok(vec![]);
    }
    let mut files: Vec<_> = fs::read_dir(&dir)?
        .filter_map(|f| Some(f.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "geojson"))
        .collect();
    files.sort();
    let parts: Vec<Vec<Feature>> = files
        .par_iter()
        .map(|p| -> Result<_> {
            let c: Collection = serde_json::from_slice(&fs::read(p)?)
                .with_context(|| format!("parsing {}", p.display()))?;
            Ok(c.features.into_iter().flat_map(convert).collect())
        })
        .collect::<Result<_>>()?;
    Ok(parts.into_iter().flatten().collect())
}

/// A footprint's rings, outer first, and height.
type Sized = (Vec<Vec<DVec2>>, Option<f64>);

/// Microsoft building footprints that pass `keep`.
pub fn ms_buildings(sources: &Path, keep: impl Fn(DVec2) -> bool + Sync) -> Result<Vec<Sized>> {
    let parts: Vec<Vec<_>> = MS_QUADKEYS
        .par_iter()
        .map(|q| -> Result<_> {
            let path = sources.join(format!("ms-buildings/{q}.csv.gz"));
            if !path.exists() {
                return Ok(vec![]);
            }
            let r = BufReader::new(MultiGzDecoder::new(File::open(path)?));
            let mut out = Vec::new();
            for line in r.lines() {
                let Ok(raw) = serde_json::from_str::<RawFeature>(&line?) else {
                    continue;
                };
                for f in convert(raw) {
                    if keep(f.parts[0][0]) {
                        let h = f.num("height").filter(|h| *h > 1.0);
                        out.push((f.parts, h));
                    }
                }
            }
            Ok(out)
        })
        .collect::<Result<_>>()?;
    Ok(parts.into_iter().flatten().collect())
}
