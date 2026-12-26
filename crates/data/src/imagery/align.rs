//! Measures how far a photo lies from DRCOG's pavement outlines, or from
//! another photo.

use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use anyhow::Result;
use glam::DVec2;
use rayon::prelude::*;

use super::draw::Pavement;
use super::source::{Photo, Source};
use crate::pavement;

/// Meters between samples, and samples on a side.
const STEP: f64 = 0.5;
const SIDE: usize = 640;
/// Largest offset tried, in samples.
const REACH: i32 = 28;

/// Edge strength around a place, row-major from the northwest.
#[derive(Clone)]
pub struct Texture(Vec<f32>);

fn place(center: DVec2, i: usize) -> DVec2 {
    let half = SIDE as f64 / 2.0;
    let (x, y) = ((i % SIDE) as f64, (i / SIDE) as f64);
    center + DVec2::new(x - half, half - y) * STEP
}

fn corners(center: DVec2) -> [DVec2; 2] {
    let r = DVec2::splat(SIDE as f64 * STEP / 2.0 + 2.0);
    [center - r, center + r]
}

fn blur(v: &[f32]) -> Vec<f32> {
    let at = |x: i32, y: i32| {
        let c = |a: i32| a.clamp(0, SIDE as i32 - 1) as usize;
        v[c(y) * SIDE + c(x)]
    };
    (0..v.len())
        .into_par_iter()
        .map(|i| {
            let (x, y) = ((i % SIDE) as i32, (i / SIDE) as i32);
            let mut s = 0.0;
            for (dy, wy) in [(-1, 0.25), (0, 0.5), (1, 0.25)] {
                for (dx, wx) in [(-1, 0.25), (0, 0.5), (1, 0.25)] {
                    s += wx * wy * at(x + dx, y + dy);
                }
            }
            s
        })
        .collect()
}

fn normalized(v: Vec<f32>) -> Texture {
    let n = v.len() as f32;
    let mean = v.iter().sum::<f32>() / n;
    let sd = (v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / n)
        .sqrt()
        .max(1e-6);
    // Strong edges, e.g., of roofs, must not drown out the rest.
    Texture(v.iter().map(|x| ((x - mean) / sd).min(3.0)).collect())
}

/// Marks the samples on DRCOG's outlines.
fn curbs(pavement: &Pavement, center: DVec2) -> Vec<f32> {
    let mut v = vec![0.0; SIDE * SIDE];
    let half = SIDE as f64 / 2.0;
    for (rings, _) in pavement.near(center, half * STEP) {
        for w in rings.iter().flat_map(|r| r.windows(2)) {
            let n = (w[0].distance(w[1]) / STEP * 2.0).ceil().max(1.0) as usize;
            for k in 0..n {
                let p = (w[0].lerp(w[1], k as f64 / n as f64) - center) / STEP;
                let (x, y) = ((p.x + half).round(), (half - p.y).round());
                if x >= 0.0 && y >= 0.0 && x < SIDE as f64 && y < SIDE as f64 {
                    v[y as usize * SIDE + x as usize] = 1.0;
                }
            }
        }
    }
    v
}

impl Texture {
    pub fn photo(photo: &Photo, center: DVec2) -> Self {
        let gray: Vec<f32> = (0..SIDE * SIDE)
            .into_par_iter()
            .map(|i| {
                photo
                    .sample(photo.pixel(place(center, i)))
                    .map_or(0.0, |v| v[0] + v[1] + v[2])
            })
            .collect();
        let gray = blur(&gray);
        let slope = |i: usize| {
            let (x, y) = (i % SIDE, i / SIDE);
            if x == 0 || y == 0 || x + 1 == SIDE || y + 1 == SIDE {
                return 0.0;
            }
            (gray[i + 1] - gray[i - 1]).hypot(gray[i + SIDE] - gray[i - SIDE])
        };
        normalized((0..gray.len()).map(slope).collect())
    }

    pub fn outlines(pavement: &Pavement, center: DVec2) -> Self {
        normalized(blur(&curbs(pavement, center)))
    }

    /// Drops all but the ground beside the curbs, since roofs lean outward in
    /// a photo.
    pub fn at_curbs(mut self, pavement: &Pavement, center: DVec2) -> Self {
        const NEAR: usize = 8;
        let curbs = curbs(pavement, center);
        let across: Vec<bool> = (0..curbs.len())
            .into_par_iter()
            .map(|i| {
                let x = i % SIDE;
                let row = i - x;
                let span = row + x.saturating_sub(NEAR)..=row + (x + NEAR).min(SIDE - 1);
                curbs[span].iter().any(|v| *v > 0.0)
            })
            .collect();
        self.0.par_iter_mut().enumerate().for_each(|(i, v)| {
            let (x, y) = (i % SIDE, i / SIDE);
            let near =
                (y.saturating_sub(NEAR)..=(y + NEAR).min(SIDE - 1)).any(|y| across[y * SIDE + x]);
            if !near {
                *v = 0.0;
            }
        });
        self
    }

    /// How well the two agree at each offset, from 0 to 1.
    pub fn compare(&self, other: &Self) -> Scores {
        let score = |i: i32| {
            let (dx, dy) = (i % ACROSS - REACH, i / ACROSS - REACH);
            let r = REACH as usize;
            let mut s = 0.0;
            for y in (r..SIDE - r).step_by(2) {
                let a = &self.0[y * SIDE + r..(y + 1) * SIDE - r];
                let from = (y as i32 + dy) as usize * SIDE + (r as i32 + dx) as usize;
                s += a
                    .iter()
                    .zip(&other.0[from..])
                    .map(|(a, b)| a * b)
                    .sum::<f32>();
            }
            s / ((SIDE - 2 * r) * (SIDE - 2 * r) / 2) as f32
        };
        Scores((0..ACROSS * ACROSS).into_par_iter().map(score).collect())
    }
}

const ACROSS: i32 = 2 * REACH + 1;

/// Agreement by offset, which may be summed over places.
pub struct Scores(Vec<f32>);

impl Scores {
    pub fn add(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(&other.0) {
            *a += b;
        }
    }

    /// Meters east and north from the first texture to the second, and how
    /// many standard deviations the best offset stands above the others.
    pub fn best(&self) -> (DVec2, f32) {
        let v = &self.0;
        let get =
            |x: i32, y: i32| v[(y.clamp(0, ACROSS - 1) * ACROSS + x.clamp(0, ACROSS - 1)) as usize];
        let best = (0..v.len())
            .max_by(|&a, &b| v[a].total_cmp(&v[b]))
            .unwrap_or(0) as i32;
        let (x, y) = (best % ACROSS, best / ACROSS);
        let peak = |l: f32, c: f32, r: f32| {
            let d = l - 2.0 * c + r;
            if d.abs() < 1e-9 {
                0.0
            } else {
                f64::from((l - r) / (2.0 * d)).clamp(-0.5, 0.5)
            }
        };
        let c = get(x, y);
        let fx = f64::from(x - REACH) + peak(get(x - 1, y), c, get(x + 1, y));
        let fy = f64::from(y - REACH) + peak(get(x, y - 1), c, get(x, y + 1));
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        let sd = (v.iter().map(|s| (s - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
        (DVec2::new(fx, -fy) * STEP, (c - mean) / sd.max(1e-9))
    }
}

pub fn read(source: Source, data: &Path, center: DVec2) -> Result<Texture> {
    let photo = source.read(data, &corners(center), 0.3)?;
    Ok(Texture::photo(&photo, center))
}

/// Median offset of Esri over 814 cells.
const ESRI: DVec2 = DVec2::new(-1.2, 1.4);

/// Offset of a source near a place, measured against NAIP once per 300 m, and
/// kept.  DRAPP and NAIP agree with our map to about a meter.  Over fields, water,
/// and tall buildings the best match is chance, so the usual offset stands in.
pub fn local_shift(source: Source, data: &Path, p: DVec2) -> Result<DVec2> {
    if source != Source::Esri {
        return Ok(source.offset());
    }
    let cell = (p / 300.0).round();
    let path = data.join(format!("sources/aerial/esri/shifts/{}_{}", cell.x, cell.y));
    let likely = |v: DVec2| {
        if v.distance(ESRI) < 1.5 { v } else { ESRI }
    };
    if let Ok(v) = serde_json::from_slice(&fs::read(&path).unwrap_or_default()) {
        return Ok(likely(v));
    }
    let c = cell * 300.0;
    static PAVEMENT: OnceLock<Pavement> = OnceLock::new();
    let pavement = match PAVEMENT.get() {
        Some(p) => p,
        None => {
            let shapes = pavement::load(data)?;
            PAVEMENT.get_or_init(|| Pavement::new(shapes))
        }
    };
    let naip = read(Source::Naip, data, c)?.at_curbs(pavement, c);
    let (shift, _) = naip.compare(&read(source, data, c)?).best();
    let shift = shift + Source::Naip.offset();
    super::source::store(&path, &serde_json::to_vec(&shift)?)?;
    Ok(likely(shift))
}
