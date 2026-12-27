//! USGS's survey of the land every meter, around mountain roads.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use glam::{DVec2, IVec2};
use rayon::prelude::*;
use rtd_core::geo::{self, TILE_SIZE, TileId};
use rtd_core::world::{TERRAIN_CELLS, Tile};
use rtd_world::surface::{RELIEF_SIDE, Relief};
use tiff::decoder::{Decoder, DecodingResult, Limits};
use tiff::tags::Tag;

use crate::dem::dam_crest;
use crate::geom;
use crate::imagery::project::utm;

/// Blocks of 10 km: first those with the canyons that buses climb, and then those
/// with underpasses for paths alone.
const BLOCKS: [&str; 7] = [
    "x45y443", "x46y443", "x47y443", "x46y444", "x47y444", "x48y443", "x48y444",
];
const CANYONS: usize = 5;
const FOLDER: &str = "dem/1m";
const URL: &str =
    "https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/1m/Projects/CO_DRCOG_2020_B20/TIFF";

/// Addresses and files to download.
pub fn downloads(sources: &Path) -> impl Iterator<Item = (String, PathBuf)> {
    BLOCKS
        .map(|b| (format!("{URL}/{}", name(b)), path(sources, b)))
        .into_iter()
}

fn name(block: &str) -> String {
    format!("USGS_1M_13_{block}_CO_DRCOG_2020_B20.tif")
}

fn path(sources: &Path, block: &str) -> PathBuf {
    sources.join(FOLDER).join(name(block))
}

/// Least difference in height within a tile, in meters, for the survey to
/// matter.
const RUGGED: f32 = 60.0;
/// Meters over which the survey gives way to a tile without one.
const FADE: f64 = 32.0;

struct Block {
    path: PathBuf,
    /// Middle of the northwest pixel, in UTM.
    corner: DVec2,
    size: IVec2,
}

pub struct Lidar {
    blocks: Vec<Block>,
    /// Tiles that take their heights from the survey.
    covered: HashSet<TileId>,
}

fn open(path: &Path) -> Result<Decoder<BufReader<File>>> {
    Ok(Decoder::new(BufReader::new(File::open(path)?))?.with_limits(Limits::unlimited()))
}

/// World meters to pixels of a block.
fn pixel(b: &Block, p: DVec2) -> DVec2 {
    let (lat, lon) = geo::unproject(p);
    let q = utm(lat, lon) - b.corner;
    DVec2::new(q.x, -q.y)
}

fn holds(blocks: &[Block], id: TileId) -> bool {
    let o = id.origin();
    let corners = [DVec2::ZERO, DVec2::X, DVec2::Y, DVec2::ONE].map(|c| o + c * TILE_SIZE);
    corners.iter().all(|&c| {
        blocks.iter().any(|b| {
            let q = pixel(b, c);
            q.cmpge(DVec2::splat(2.0)).all() && q.cmple(b.size.as_dvec2() - 3.0).all()
        })
    })
}

impl Lidar {
    pub fn open(sources: &Path) -> Result<Self> {
        let mut blocks = Vec::new();
        for path in BLOCKS.map(|b| path(sources, b)) {
            ensure!(
                path.exists(),
                "{} is missing; run `rtd-data fetch`",
                path.display()
            );
            let mut d = open(&path)?;
            let (w, h) = d.dimensions()?;
            let scale = d.get_tag_f64_vec(Tag::ModelPixelScaleTag)?;
            let tie = d.get_tag_f64_vec(Tag::ModelTiepointTag)?;
            ensure!(scale[0] == 1.0, "{} is not in meters", path.display());
            blocks.push(Block {
                path,
                corner: DVec2::new(tie[3] + 0.5, tie[4] - 0.5),
                size: IVec2::new(w as i32, h as i32),
            });
        }
        Ok(Self {
            blocks,
            covered: HashSet::new(),
        })
    }

    /// Picks the tiles whose heights come from the survey.
    pub fn cover<'a>(&mut self, tiles: impl Iterator<Item = &'a Tile>) {
        let rugged = |t: &Tile| {
            let ends = |f: fn(f32, f32) -> f32, z| t.terrain.iter().copied().fold(z, f);
            ends(f32::max, f32::MIN) - ends(f32::min, f32::MAX) > RUGGED
        };
        let covered: HashSet<TileId> = tiles
            .filter(|t| rugged(t) && holds(&self.blocks[..CANYONS], t.id))
            .map(|t| t.id)
            .collect();
        self.covered = covered;
    }

    pub fn holds(&self, id: TileId) -> bool {
        holds(&self.blocks, id)
    }

    /// Heights for a tile, which meet the terrain of neighbors without any.
    pub fn relief(&self, tile: &Tile) -> Result<Option<Relief>> {
        if !self.covered.contains(&tile.id) {
            return Ok(None);
        }
        let origin = tile.id.origin();
        let mut z = vec![f32::NAN; RELIEF_SIDE * RELIEF_SIDE];
        for b in &self.blocks {
            sample(b, origin, &mut z)?;
        }
        let bare: Vec<(DVec2, DVec2)> = (-1..=1)
            .flat_map(|y| (-1..=1).map(move |x| IVec2::new(x, y)))
            .filter(|d| {
                let id = TileId {
                    x: tile.id.x + d.x,
                    y: tile.id.y + d.y,
                };
                !self.covered.contains(&id)
            })
            .map(|d| {
                let lo = d.as_dvec2() * TILE_SIZE;
                (lo, lo + TILE_SIZE)
            })
            .collect();
        let crest = dam_crest().map(|p| p - origin);
        for (k, z) in z.iter_mut().enumerate() {
            let p = DVec2::new((k % RELIEF_SIDE) as f64, (k / RELIEF_SIDE) as f64);
            let away = bare
                .iter()
                .map(|&(lo, hi)| p.distance(p.clamp(lo, hi)))
                .fold(f64::MAX, f64::min);
            // The survey leaves out Barker Dam, which the terrain restores.
            let dam = crest
                .windows(2)
                .map(|w| geom::seg_dist(p, w[0], w[1]).0)
                .fold(f64::MAX, f64::min);
            let w = (away / FADE).min((dam - 60.0) / FADE).clamp(0.0, 1.0);
            if w < 1.0 || z.is_nan() {
                let base = terrain(tile, p);
                *z = if z.is_nan() {
                    base
                } else {
                    base + (*z - base) * w as f32
                };
            }
        }
        Ok(Some(Relief(z)))
    }
}

/// The survey in tiles that mountain roads cross.
pub struct Roadbeds(HashMap<TileId, Vec<f32>>);

impl Roadbeds {
    pub fn load(lidar: &Lidar, points: impl Iterator<Item = DVec2>) -> Result<Self> {
        let crest = dam_crest();
        let tiles: HashSet<TileId> = points
            .filter(|p| crest.iter().all(|c| c.distance(*p) > 60.0))
            .map(TileId::containing)
            .collect();
        let load = |id: TileId| {
            let mut z = vec![f32::NAN; RELIEF_SIDE * RELIEF_SIDE];
            for b in &lidar.blocks {
                sample(b, id.origin(), &mut z)?;
            }
            Ok((id, z))
        };
        let tiles: Vec<TileId> = tiles.into_iter().filter(|&t| lidar.holds(t)).collect();
        Ok(Self(
            tiles.into_par_iter().map(load).collect::<Result<_>>()?,
        ))
    }

    /// Heights at `p`, and at the corners of a square around.
    fn around(&self, p: DVec2, half: f64) -> Option<[f64; 5]> {
        let id = TileId::containing(p);
        let z = self.0.get(&id)?;
        let corners = [
            (0.0, 0.0),
            (1.0, 1.0),
            (-1.0, 1.0),
            (-1.0, -1.0),
            (1.0, -1.0),
        ];
        Some(corners.map(|d| {
            let q = (p - id.origin() + DVec2::from(d) * half)
                .round()
                .clamp(DVec2::ZERO, DVec2::splat(TILE_SIZE));
            f64::from(z[q.y as usize * RELIEF_SIDE + q.x as usize])
        }))
    }

    /// Height of the land across the middle of a road.
    pub fn at(&self, p: DVec2) -> Option<f64> {
        let z = self.around(p, 1.5)?;
        let sum: f64 = z.iter().sum();
        sum.is_finite().then_some(sum / z.len() as f64)
    }

    /// Height of a narrow path between walls or banks.
    pub fn floor(&self, p: DVec2) -> Option<f64> {
        let low = self.around(p, 0.7)?.into_iter().reduce(f64::min);
        low.filter(|z| z.is_finite())
    }
}

fn terrain(tile: &Tile, p: DVec2) -> f32 {
    let side = TERRAIN_CELLS + 1;
    let q = (p / (TILE_SIZE / TERRAIN_CELLS as f64)).min(DVec2::splat(TERRAIN_CELLS as f64 - 1e-6));
    let (i, j, f) = (q.x as usize, q.y as usize, q.fract().as_vec2());
    let at = |i: usize, j: usize| tile.terrain[j * side + i];
    let low = at(i, j) + (at(i + 1, j) - at(i, j)) * f.x;
    let high = at(i, j + 1) + (at(i + 1, j + 1) - at(i, j + 1)) * f.x;
    low + (high - low) * f.y
}

/// Fills in what a block knows about a tile.
fn sample(b: &Block, origin: DVec2, z: &mut [f32]) -> Result<()> {
    // The two grids differ by a scale of 0.9996 alone.
    let o = pixel(b, origin);
    let step = pixel(b, origin + TILE_SIZE) - o;
    let step = step / TILE_SIZE;
    let (lo, hi) = (o.min(o + step * TILE_SIZE), o.max(o + step * TILE_SIZE));
    let size = b.size.as_dvec2();
    if hi.min_element() < 1.0 || lo.x > size.x - 2.0 || lo.y > size.y - 2.0 {
        return Ok(());
    }
    let mut d = open(&b.path)?;
    let (cw, ch) = d.chunk_dimensions();
    let across = (b.size.x as u32).div_ceil(cw);
    let mut chunks: HashMap<u32, (usize, Vec<f32>)> = HashMap::new();
    let mut at = |x: i32, y: i32| -> Result<f32> {
        let (x, y) = (x as u32, y as u32);
        let k = y / ch * across + x / cw;
        if let std::collections::hash_map::Entry::Vacant(e) = chunks.entry(k) {
            let DecodingResult::F32(v) = d.read_chunk(k).context("reading the survey")? else {
                bail!("expected 32-bit float samples");
            };
            // Blocks at the edge are cut short.
            e.insert((d.chunk_data_dimensions(k).0 as usize, v));
        }
        let (w, v) = &chunks[&k];
        Ok(v[(y % ch) as usize * w + (x % cw) as usize])
    };
    for (k, z) in z.iter_mut().enumerate().filter(|(_, z)| z.is_nan()) {
        let p = DVec2::new((k % RELIEF_SIDE) as f64, (k / RELIEF_SIDE) as f64);
        let q = o + step * p;
        if q.min_element() < 0.0 || q.x > size.x - 2.0 || q.y > size.y - 2.0 {
            continue;
        }
        let (c, f) = (q.as_ivec2(), q.fract().as_vec2());
        let low = [at(c.x, c.y)?, at(c.x + 1, c.y)?];
        let high = [at(c.x, c.y + 1)?, at(c.x + 1, c.y + 1)?];
        if low.iter().chain(&high).any(|z| *z < -1000.0) {
            continue;
        }
        let row = |r: [f32; 2]| r[0] + (r[1] - r[0]) * f.x;
        *z = row(low) + (row(high) - row(low)) * f.y;
    }
    Ok(())
}
