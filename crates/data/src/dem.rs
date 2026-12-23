//! Elevation rasters.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use anyhow::{Context, Result, bail};
use glam::{DVec2, IVec2};
use rayon::prelude::*;
use rtd_core::geo;
use rtd_core::world::Horizon;
use serde::{Deserialize, Serialize};
use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::tags::Tag;

use crate::osm::Bounds;
use crate::sources::{DEM_COARSE, DEM_FINE};

struct GeoTiff {
    width: usize,
    height: usize,
    west: f64,
    north: f64,
    step: f64,
    data: Vec<f32>,
}

impl GeoTiff {
    fn open(path: &Path) -> Result<Self> {
        let open = || -> Result<_> {
            Ok(Decoder::new(BufReader::new(File::open(path)?))?.with_limits(Limits::unlimited()))
        };
        let mut d = open()?;
        let (w, h) = d.dimensions()?;
        let (cw, ch) = d.chunk_dimensions();
        let scale = d.get_tag_f64_vec(Tag::ModelPixelScaleTag)?;
        let tie = d.get_tag_f64_vec(Tag::ModelTiepointTag)?;
        let (across, down) = (w.div_ceil(cw), h.div_ceil(ch));
        let rows: Vec<Vec<f32>> = (0..down)
            .into_par_iter()
            .map_init(
                || open().ok(),
                |d, row| -> Result<Vec<f32>> {
                    let d = d.as_mut().context("reopening TIFF")?;
                    let rh = ch.min(h - row * ch) as usize;
                    let mut out = vec![0.0; rh * w as usize];
                    for col in 0..across {
                        let DecodingResult::F32(v) = d.read_chunk(row * across + col)? else {
                            bail!("expected 32-bit float samples");
                        };
                        let x0 = (col * cw) as usize;
                        let n = cw.min(w - col * cw) as usize;
                        for y in 0..rh {
                            out[y * w as usize + x0..][..n].copy_from_slice(&v[y * n..][..n]);
                        }
                    }
                    Ok(out)
                },
            )
            .collect::<Result<_>>()
            .with_context(|| format!("reading {}", path.display()))?;
        Ok(Self {
            width: w as usize,
            height: h as usize,
            west: tie[3] + scale[0] / 2.0 - tie[0] * scale[0],
            north: tie[4] - scale[1] / 2.0 + tie[1] * scale[1],
            step: scale[0],
            data: rows.concat(),
        })
    }

    /// Catmull-Rom sample.
    fn sample(&self, lat: f64, lon: f64) -> Option<f32> {
        let x = (lon - self.west) / self.step;
        let y = (self.north - lat) / self.step;
        if x < 1.0 || y < 1.0 || x > self.width as f64 - 3.0 || y > self.height as f64 - 3.0 {
            return None;
        }
        let (ix, iy) = (x as usize, y as usize);
        let weights = |t: f64| {
            let (t2, t3) = (t * t, t * t * t);
            [
                -0.5 * t3 + t2 - 0.5 * t,
                1.5 * t3 - 2.5 * t2 + 1.0,
                -1.5 * t3 + 2.0 * t2 + 0.5 * t,
                0.5 * t3 - 0.5 * t2,
            ]
        };
        let (wx, wy) = (weights(x - ix as f64), weights(y - iy as f64));
        let mut z = 0.0;
        for (j, wy) in wy.iter().enumerate() {
            for (i, wx) in wx.iter().enumerate() {
                let v = self.data[(iy + j - 1) * self.width + ix + i - 1];
                if v < -1000.0 {
                    return None;
                }
                z += wy * wx * v as f64;
            }
        }
        Some(z as f32)
    }
}

/// Bare-earth elevation on world grid lines.
#[derive(Serialize, Deserialize)]
pub struct Raster {
    /// Grid coordinates of the southwest sample.
    pub min: IVec2,
    pub width: usize,
    pub height: usize,
    pub cell: f64,
    pub z: Vec<f32>,
}

/// Barker Dam's crest from the north, along the water.
pub fn dam_crest() -> [DVec2; 7] {
    [
        (39.967189, -105.482613),
        (39.966925, -105.482538),
        (39.966581, -105.482455),
        (39.966212, -105.482381),
        (39.965866, -105.482312),
        (39.965566, -105.482284),
        (39.965277, -105.482247),
    ]
    .map(|(lat, lon)| geo::project(lat, lon))
}

impl Raster {
    fn build(files: &[GeoTiff], bounds: Bounds, cell: f64) -> Self {
        let min = (bounds.0 / cell).floor().as_ivec2();
        let max = (bounds.1 / cell).ceil().as_ivec2();
        let (width, height) = ((max.x - min.x + 1) as usize, (max.y - min.y + 1) as usize);
        let mut z = vec![0.0f32; width * height];
        z.par_chunks_mut(width).enumerate().for_each(|(j, row)| {
            // Latitude and longitude vary smoothly, so interpolate between
            // exact values every 16 columns.
            const N: usize = 16;
            let at = |i: usize| {
                geo::unproject(DVec2::new(
                    (min.x as f64 + i as f64) * cell,
                    (min.y as f64 + j as f64) * cell,
                ))
            };
            let knots: Vec<_> = (0..=width / N + 1).map(|k| at(k * N)).collect();
            let mut last = 0;
            for (i, v) in row.iter_mut().enumerate() {
                let (a, b) = (knots[i / N], knots[i / N + 1]);
                let t = (i % N) as f64 / N as f64;
                let (lat, lon) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                *v = files[last].sample(lat, lon).unwrap_or_else(|| {
                    files
                        .iter()
                        .enumerate()
                        .find_map(|(k, f)| {
                            let z = f.sample(lat, lon)?;
                            last = k;
                            Some(z)
                        })
                        .unwrap_or(0.0)
                });
            }
        });
        Self {
            min,
            width,
            height,
            cell,
            z,
        }
    }

    pub fn district(sources: &Path, bounds: Bounds, cell: f64) -> Result<Self> {
        let files = load(sources, "13", &DEM_FINE)?;
        Ok(Self::build(&files, bounds, cell))
    }

    /// Barker Dam, which the survey left out and smeared into a slope: brings
    /// the reservoir up to the crest, and clears the valley below.
    pub fn restore_dam(&mut self) {
        /// Meters from the crest to land that the survey shows as built.
        const ABOVE: f64 = 45.0;
        const BELOW: f64 = 46.0;
        let line = dam_crest();
        let (first, last) = (line[0], line[6]);
        let out = (last - first).perp().normalize();
        let (lo, hi) = (first.min(last) - 60.0, first.max(last) + 60.0);
        let old = |p: DVec2| self.at(p) as f32;
        let mut fixed = Vec::new();
        for j in (lo.y / self.cell) as i32..=(hi.y / self.cell) as i32 {
            for i in (lo.x / self.cell) as i32 - 1..=(hi.x / self.cell) as i32 {
                let p = DVec2::new(i as f64, j as f64) * self.cell;
                let near = line.windows(2).find_map(|w| {
                    let t = (p - w[0]).dot(w[1] - w[0]) / w[0].distance_squared(w[1]);
                    (0.0..1.0).contains(&t).then(|| w[0].lerp(w[1], t))
                });
                let Some(crest) = near else { continue };
                let z = self.at(p) as f32;
                let d = (p - crest).dot(out);
                if (-ABOVE..-6.0).contains(&d) {
                    fixed.push((i, j, z.max(old(crest - out * ABOVE))));
                } else if (-6.0..BELOW).contains(&d) {
                    let slope = 0.2 * (BELOW - d) as f32;
                    fixed.push((i, j, z.min(old(crest + out * BELOW) + slope)));
                }
            }
        }
        for (i, j, z) in fixed {
            let (x, y) = (i - self.min.x, j - self.min.y);
            let inside = 0..self.width as i32;
            if inside.contains(&x) && (0..self.height as i32).contains(&y) {
                self.z[y as usize * self.width + x as usize] = z;
            }
        }
    }

    pub fn get(&self, i: i32, j: i32) -> f32 {
        let x = (i - self.min.x).clamp(0, self.width as i32 - 1) as usize;
        let y = (j - self.min.y).clamp(0, self.height as i32 - 1) as usize;
        self.z[y * self.width + x]
    }

    /// Changes a sample at grid coordinates which the raster holds.
    pub fn set(&mut self, i: i32, j: i32, z: f32) {
        let (x, y) = (i - self.min.x, j - self.min.y);
        if (0..self.width as i32).contains(&x) && (0..self.height as i32).contains(&y) {
            self.z[y as usize * self.width + x as usize] = z;
        }
    }

    /// Bilinear elevation.
    pub fn at(&self, p: DVec2) -> f64 {
        let g = p / self.cell;
        let f = g.floor();
        let t = g - f;
        let (i, j) = (f.x as i32, f.y as i32);
        let z = |a, b| self.get(i + a, j + b) as f64;
        (z(0, 0) * (1.0 - t.x) + z(1, 0) * t.x) * (1.0 - t.y)
            + (z(0, 1) * (1.0 - t.x) + z(1, 1) * t.x) * t.y
    }
}

fn load(sources: &Path, res: &str, tiles: &[&str]) -> Result<Vec<GeoTiff>> {
    tiles
        .iter()
        .map(|t| GeoTiff::open(&sources.join(format!("dem/USGS_{res}_{t}.tif"))))
        .collect()
}

pub fn horizon(sources: &Path) -> Result<Horizon> {
    const CELL: f64 = 64.0;
    let mut files = load(sources, "13", &DEM_FINE)?;
    files.extend(load(sources, "1", &DEM_COARSE)?);
    let corner = |lat, lon| geo::project(lat, lon);
    let bounds = (
        DVec2::new(corner(39.0, -106.4).x, corner(38.72, -105.0).y),
        DVec2::new(corner(39.8, -104.25).x, corner(40.75, -105.0).y),
    );
    let mut r = Raster::build(&files, bounds, CELL);
    // Rows outside every tile (corners of the box) keep the nearest value.
    for y in 0..r.height {
        let row = &mut r.z[y * r.width..][..r.width];
        for x in 1..row.len() {
            if row[x] == 0.0 {
                row[x] = row[x - 1];
            }
        }
        for x in (1..row.len()).rev() {
            if row[x - 1] == 0.0 {
                row[x - 1] = row[x];
            }
        }
    }
    for y in 1..r.height {
        for x in 0..r.width {
            if r.z[y * r.width + x] == 0.0 {
                r.z[y * r.width + x] = r.z[(y - 1) * r.width + x];
            }
        }
    }
    Ok(Horizon {
        origin: (r.min.as_dvec2() * CELL).to_array(),
        cell: CELL as f32,
        width: r.width as u32,
        height: r.height as u32,
        elevation: r.z.iter().map(|z| (z * 4.0).round() / 4.0).collect(),
    })
}
