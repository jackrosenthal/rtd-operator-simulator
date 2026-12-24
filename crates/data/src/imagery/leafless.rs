//! Reads DRAPP's photos of early spring 2022, which show evergreens as the
//! only green trees, in rows far enough apart to survey the whole region.

use std::path::Path;

use anyhow::Result;
use glam::{DVec2, IVec2};
use rayon::prelude::*;
use rtd_core::geo;

use super::project;
use super::source::{BUCKET, DRAPP_ORIGIN, drapp_index, drapp_start, get, pooled};

/// Feet between samples.
const STEP: f64 = 4.0;

/// One file of the survey.
struct Sheet {
    name: String,
    feet: f64,
    /// First cell, and cells along each side.
    corner: IVec2,
    side: i32,
}

pub struct Leafless(Vec<Sheet>);

/// Red, green, blue, and infrared at every sample of a window.
pub struct Window {
    corner: IVec2,
    size: IVec2,
    colors: Vec<Option<[u8; 4]>>,
}

fn cell(p: DVec2) -> DVec2 {
    let (lat, lon) = geo::unproject(p);
    let q = (project::state_plane(lat, lon) - DRAPP_ORIGIN) / STEP;
    DVec2::new(q.x, -q.y)
}

impl Leafless {
    pub fn open(data: &Path) -> Result<Self> {
        let sheets = drapp_index(&data.join("sources/aerial/drapp-2022"))?;
        let sheet = |(name, feet, corner): (String, f64, DVec2)| {
            let q = (corner - DRAPP_ORIGIN) / STEP;
            // Files with coarse pixels cover a mile, and others half a mile.
            let side = if feet < 0.5 { 2640.0 } else { 5280.0 } / STEP;
            Sheet {
                name,
                feet,
                corner: DVec2::new(q.x, -q.y).round().as_ivec2(),
                side: side as i32,
            }
        };
        Ok(Self(sheets.into_iter().map(sheet).collect()))
    }

    /// Reads what covers `boxes`, given their least and greatest corners.
    pub fn read(&self, data: &Path, boxes: &[(DVec2, DVec2)]) -> Result<Window> {
        let dir = data.join("sources/aerial/drapp-2022");
        let boxes: Vec<(IVec2, IVec2)> = boxes
            .iter()
            .map(|&(a, b)| {
                let c = [a, DVec2::new(b.x, a.y), DVec2::new(a.x, b.y), b].map(cell);
                let (lo, hi) = crate::geom::bounds(c.into_iter());
                (lo.floor().as_ivec2(), hi.ceil().as_ivec2())
            })
            .collect();
        let lo = boxes.iter().fold(IVec2::MAX, |m, b| m.min(b.0));
        let hi = boxes.iter().fold(IVec2::MIN, |m, b| m.max(b.1));
        let size = (hi - lo).max(IVec2::ZERO);
        // Runs of samples along rows, as file, row, and columns.
        let mut runs = Vec::new();
        for s in &self.0 {
            for y in lo.y.max(s.corner.y)..hi.y.min(s.corner.y + s.side) {
                let row = boxes.iter().filter(|b| (b.0.y..b.1.y).contains(&y));
                let (from, to) = row.fold((i32::MAX, i32::MIN), |m, b| {
                    (m.0.min(b.0.x), m.1.max(b.1.x))
                });
                let (from, to) = (from.max(s.corner.x), to.min(s.corner.x + s.side));
                if from < to {
                    runs.push((s, y, from, to));
                }
            }
        }
        let rows: Vec<Vec<[u8; 4]>> = pooled(|| {
            runs.par_iter()
                .map(|&(s, y, from, to)| {
                    let step = (STEP / s.feet).round() as i32;
                    let width = i64::from(s.side * step);
                    let start = drapp_start(&dir, &s.name, width as i32)?;
                    let row = i64::from((y - s.corner.y) * step + step / 2);
                    let skip = (row * width + i64::from((from - s.corner.x) * step)) * 4;
                    let len = i64::from((to - from) * step) * 4;
                    let url = format!("{BUCKET}/{}.tif", s.name);
                    let bytes = get(&url, Some((start + skip as u64, len as u64)))?;
                    let mean = |c: &[u8]| {
                        let sum = |k| {
                            c.iter()
                                .skip(k)
                                .step_by(4)
                                .map(|v| i32::from(*v))
                                .sum::<i32>()
                        };
                        std::array::from_fn(|k| (sum(k) / step) as u8)
                    };
                    Ok(bytes.chunks(step as usize * 4).map(mean).collect())
                })
                .collect::<Result<_>>()
        })?;
        let mut colors = vec![None; (size.x * size.y) as usize];
        for (&(_, y, from, _), row) in runs.iter().zip(&rows) {
            let first = ((y - lo.y) * size.x + from - lo.x) as usize;
            for (to, c) in colors[first..].iter_mut().zip(row) {
                // Blank beyond the edge of the survey.
                *to = (*c != [0; 4] && *c != [255; 4]).then_some(*c).or(*to);
            }
        }
        Ok(Window {
            corner: lo,
            size,
            colors,
        })
    }
}

impl Window {
    /// Color around a place.
    pub fn sample(&self, p: DVec2) -> Option<[f32; 4]> {
        let q = cell(p) - self.corner.as_dvec2() - 0.5;
        let base = q.floor();
        let f = (q - base).as_vec2();
        let at = |x, y| {
            let c = base.as_ivec2() + IVec2::new(x, y);
            let inside = c.min_element() >= 0 && c.cmplt(self.size).all();
            let v = self.colors[inside.then(|| (c.y * self.size.x + c.x) as usize)?]?;
            Some(v.map(f32::from))
        };
        let (a, b, c, d) = (at(0, 0)?, at(1, 0)?, at(0, 1)?, at(1, 1)?);
        Some(std::array::from_fn(|i| {
            let top = a[i] + (b[i] - a[i]) * f.x;
            let low = c[i] + (d[i] - c[i]) * f.x;
            top + (low - top) * f.y
        }))
    }
}
