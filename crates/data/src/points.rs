//! Reads USGS's lidar surveys of 2020 from their public point clouds.

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use glam::DVec2;
use rayon::prelude::*;
use rtd_core::geo;
use serde::Deserialize;

use crate::imagery::project::mercator;
use crate::imagery::source::{get, pooled};

const BUCKET: &str = "https://s3-us-west-2.amazonaws.com/usgs-lidar-public";
/// The surveys split the region along flight lines.
const SURVEYS: [&str; 3] = ["CO_DRCOG_1_2020", "CO_DRCOG_2_2020", "CO_DRCOG_3_2020"];
/// Meters around the equator.
const EQUATOR: f64 = 40_075_016.685_578_49;

pub const GROUND: u8 = 2;
pub const BUILDING: u8 = 6;
/// Birds, haze, and echoes below the ground.
const NOISE: [u8; 2] = [7, 18];

/// Depth, column, row, and layer of a cube of points.
type Key = [i64; 4];
type Counts = HashMap<String, i64>;

pub struct Point {
    pub pos: DVec2,
    pub z: f64,
    pub class: u8,
}

#[derive(Deserialize)]
struct Layout {
    /// Least and greatest corner of the cube at depth 0, in Web Mercator.
    bounds: [f64; 6],
    /// Cells along each side of every cube, with about one point in each.
    span: f64,
}

struct Survey {
    name: &'static str,
    layout: Layout,
    /// Points in each cube, by the page which lists them.
    pages: Mutex<HashMap<Key, Arc<Counts>>>,
}

pub struct Lidar(Vec<Survey>);

fn json<T: serde::de::DeserializeOwned>(path: &str) -> Result<T> {
    let bytes = get(&format!("{BUCKET}/{path}"), None)?;
    serde_json::from_slice(&bytes).with_context(|| format!("bad {path}"))
}

fn name([d, x, y, z]: Key) -> String {
    format!("{d}-{x}-{y}-{z}")
}

fn to_mercator(p: DVec2) -> DVec2 {
    let (lat, lon) = geo::unproject(p);
    let q = mercator(lat, lon);
    DVec2::new(q.x - 0.5, 0.5 - q.y) * EQUATOR
}

fn from_mercator(q: DVec2) -> DVec2 {
    let q = q / EQUATOR;
    let lat = (std::f64::consts::TAU * q.y).sinh().atan();
    geo::project(lat.to_degrees(), q.x * 360.0)
}

impl Lidar {
    pub fn open() -> Result<Self> {
        let survey = |name| {
            Ok(Survey {
                name,
                layout: json(&format!("{name}/ept.json"))?,
                pages: Mutex::default(),
            })
        };
        SURVEYS
            .into_iter()
            .map(survey)
            .collect::<Result<_>>()
            .map(Self)
    }

    /// Points about `spacing` meters apart, or closer, around the `boxes`
    /// within one from `lo` to `hi`.
    pub fn read(
        &self,
        lo: DVec2,
        hi: DVec2,
        boxes: &[(DVec2, DVec2)],
        spacing: f64,
    ) -> Result<Vec<Point>> {
        let bound = |lo: DVec2, hi: DVec2| {
            let c = [lo, DVec2::new(hi.x, lo.y), DVec2::new(lo.x, hi.y), hi].map(to_mercator);
            crate::geom::bounds(c.into_iter())
        };
        let (a, b) = bound(lo, hi);
        // The two projections bend apart by centimeters across so small an area.
        let corner = |x, y| from_mercator(DVec2::new(x, y));
        let (sw, se) = (corner(a.x, a.y), corner(b.x, a.y));
        let (nw, ne) = (corner(a.x, b.y), corner(b.x, b.y));
        let place = |q: DVec2| {
            let t = (q - a) / (b - a);
            sw.lerp(se, t.x).lerp(nw.lerp(ne, t.x), t.y)
        };
        let boxes: Vec<_> = boxes.iter().map(|&(lo, hi)| bound(lo, hi)).collect();
        // Mercator stretches the region by this much.
        let stretch = (b - a).x / (hi - lo).x;
        let mut cubes = Vec::new();
        for s in &self.0 {
            for k in s.cubes(&boxes, spacing * stretch)? {
                cubes.push(format!("{BUCKET}/{}/ept-data/{}.laz", s.name, name(k)));
            }
        }
        let files: Vec<Vec<u8>> = pooled(|| {
            cubes
                .par_iter()
                .map(|c| get(c, None))
                .collect::<Result<_>>()
        })?;
        let mut out = Vec::new();
        for file in files {
            let points = las::Reader::new(Cursor::new(file))?.read_all()?;
            let xy = points.x().zip(points.y()).map(|(x, y)| DVec2::new(x, y));
            for ((q, z), class) in xy.zip(points.z()).zip(points.classification()) {
                let inside = q.cmpge(a).all() && q.cmple(b).all();
                if inside && !NOISE.contains(&class) {
                    let pos = place(q);
                    out.push(Point { pos, z, class });
                }
            }
        }
        Ok(out)
    }
}

impl Survey {
    fn page(&self, k: Key) -> Result<Arc<Counts>> {
        if let Some(p) = self.pages.lock().unwrap().get(&k) {
            return Ok(p.clone());
        }
        let path = format!("{}/ept-hierarchy/{}.json", self.name, name(k));
        let page: Arc<Counts> = Arc::new(json(&path)?);
        self.pages.lock().unwrap().insert(k, page.clone());
        Ok(page)
    }

    /// Cubes which touch any of `boxes`, down to points `spacing` apart.
    fn cubes(&self, boxes: &[(DVec2, DVec2)], spacing: f64) -> Result<Vec<Key>> {
        let [x, y, _, far, ..] = self.layout.bounds;
        let corner = DVec2::new(x, y);
        let side = far - x;
        let depth = (side / self.layout.span / spacing).log2().ceil() as i64;
        let mut out = Vec::new();
        let mut open = vec![([0; 4], self.page([0; 4])?)];
        while let Some((k, mut page)) = open.pop() {
            let [d, x, y, z] = k;
            let s = side / (1i64 << d) as f64;
            let lo = corner + DVec2::new(x as f64, y as f64) * s;
            let touches = |&(a, b): &(DVec2, DVec2)| lo.cmple(b).all() && (lo + s).cmpge(a).all();
            if !boxes.iter().any(touches) {
                continue;
            }
            match page.get(&name(k)) {
                None => continue,
                Some(-1) => page = self.page(k)?,
                Some(_) => {}
            }
            if page.get(&name(k)).is_some_and(|n| *n > 0) {
                out.push(k);
            }
            if d < depth {
                for i in 0..8 {
                    let half = [i & 1, i >> 1 & 1, i >> 2];
                    let next = [d + 1, 2 * x + half[0], 2 * y + half[1], 2 * z + half[2]];
                    open.push((next, page.clone()));
                }
            }
        }
        Ok(out)
    }
}
