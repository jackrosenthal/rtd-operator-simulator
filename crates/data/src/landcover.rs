//! DRCOG's land cover of 2020: what covers each 2 ft of the region, as seen
//! from above.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::os::unix::fs::FileExt;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use flate2::read::ZlibDecoder;
use glam::{DVec2, IVec2};
use rtd_core::geo;
use rtd_core::world::COVER_CELLS;
use tiff::decoder::{Decoder, Limits};
use tiff::tags::Tag;

use crate::imagery::project;

pub const ARCHIVE: &str = "drcog/landcover-2020.zip";
pub const URL: &str = "https://landcoverarchive.s3.amazonaws.com/2020/DRCOG_2020_Landcover.zip";
/// The survey at half its resolution, in blocks that load one by one.
const FILE: &str = "drcog/landcover/LULC_2020_DRCOG.tif.ovr";
/// Northwest corner, in feet.  Only the full image, which the program does not
/// need, records the place.
const CORNER: DVec2 = DVec2::new(2_877_391.75, 1_906_239.75);
/// Feet per pixel.
const STEP: f64 = 2.0;
const BLOCK: usize = 128;

pub mod class {
    pub const NONE: u8 = 0;
    pub const STRUCTURE: u8 = 1;
    pub const PAVED: u8 = 2;
    pub const PRAIRIE: u8 = 4;
    pub const CANOPY: u8 = 5;
    pub const TURF: u8 = 6;
    pub const BARE: u8 = 7;
    pub const CROPS: u8 = 8;
    pub const SHRUBS: u8 = 9;
}

/// Unpacks the part of the archive that the build reads.
pub fn unpack(sources: &Path) -> Result<()> {
    let dest = sources.join(FILE);
    let archive = sources.join(ARCHIVE);
    if dest.exists() || !archive.exists() {
        return Ok(());
    }
    fs::create_dir_all(dest.parent().context("bad path")?)?;
    let mut zip = zip::ZipArchive::new(BufReader::new(File::open(&archive)?))?;
    let name = dest.file_name().and_then(|n| n.to_str()).context("name")?;
    let part = dest.with_extension("part");
    std::io::copy(&mut zip.by_name(name)?, &mut File::create(&part)?)?;
    Ok(fs::rename(part, dest)?)
}

pub struct LandCover {
    file: File,
    offsets: Vec<u64>,
    counts: Vec<u64>,
    size: IVec2,
}

/// Classes on a square grid in world coordinates, in rows from the south.
pub struct Window {
    pub origin: DVec2,
    pub cell: f64,
    pub side: usize,
    pub classes: Vec<u8>,
}

impl LandCover {
    /// `None` when the survey was not downloaded.
    pub fn open(sources: &Path) -> Result<Option<Self>> {
        let path = sources.join(FILE);
        if !path.exists() {
            tracing::warn!("{FILE} is missing; run `rtd-data fetch`");
            return Ok(None);
        }
        let mut d =
            Decoder::new(BufReader::new(File::open(&path)?))?.with_limits(Limits::unlimited());
        let (w, h) = d.dimensions()?;
        ensure!(
            d.chunk_dimensions() == (BLOCK as u32, BLOCK as u32),
            "unexpected blocks in {FILE}"
        );
        Ok(Some(Self {
            offsets: d.get_tag_u64_vec(Tag::TileOffsets)?,
            counts: d.get_tag_u64_vec(Tag::TileByteCounts)?,
            size: IVec2::new(w as i32, h as i32),
            file: File::open(&path)?,
        }))
    }

    fn block(&self, b: IVec2) -> Vec<u8> {
        let across = (self.size.x as usize).div_ceil(BLOCK);
        let i = b.y as usize * across + b.x as usize;
        let mut raw = vec![0; self.counts[i] as usize];
        let mut out = Vec::with_capacity(BLOCK * BLOCK);
        let read = self.file.read_exact_at(&mut raw, self.offsets[i]);
        // A block without data has no bytes.
        if read.is_err() || ZlibDecoder::new(&raw[..]).read_to_end(&mut out).is_err() {
            out.clear();
        }
        out.resize(BLOCK * BLOCK, class::NONE);
        out
    }

    /// `side` cells of `cell` meters, from the southwest corner `origin`.
    pub fn window(&self, origin: DVec2, cell: f64, side: usize) -> Window {
        let pixel = |p: DVec2| {
            let (lat, lon) = geo::unproject(p);
            let q = (project::state_plane(lat, lon) - CORNER) / STEP;
            DVec2::new(q.x, -q.y)
        };
        // The two grids turn against each other by a hair, and evenly across
        // so small an area.
        let o = pixel(origin + cell / 2.0);
        let far = (side - 1).max(1) as f64;
        let x = (pixel(origin + cell / 2.0 + DVec2::X * far * cell) - o) / far;
        let y = (pixel(origin + cell / 2.0 + DVec2::Y * far * cell) - o) / far;
        let mut blocks: HashMap<IVec2, Vec<u8>> = HashMap::new();
        let mut classes = Vec::with_capacity(side * side);
        for j in 0..side {
            for i in 0..side {
                let p = (o + x * i as f64 + y * j as f64).floor().as_ivec2();
                if p.min_element() < 0 || p.x >= self.size.x || p.y >= self.size.y {
                    classes.push(class::NONE);
                    continue;
                }
                let b = p / BLOCK as i32;
                let q = p % BLOCK as i32;
                let block = blocks.entry(b).or_insert_with(|| self.block(b));
                classes.push(block[q.y as usize * BLOCK + q.x as usize]);
            }
        }
        Window {
            origin,
            cell,
            side,
            classes,
        }
    }
}

impl Window {
    /// Paves the ground under crowns, and brick which the survey takes for soil,
    /// in blocks where the ground in sight is mostly paved.
    pub fn pave_blocks(&mut self) {
        /// Meters around a cell which tell about the ground there, and about the
        /// buildings.
        const REACH: [f64; 2] = [20.0, 40.0];
        /// Crowns side by side hide yards, and lone crowns hide sidewalks.
        const HIDDEN: f32 = 0.35;
        const GREEN: f32 = 0.2;
        /// Less marks rail yards and vacant land.
        const BUILT: f32 = 0.12;
        const KINDS: usize = 5;
        let n = self.side;
        // Cells of each kind to the south and west.
        let mut sums = vec![[0u32; KINDS]; (n + 1) * (n + 1)];
        for y in 0..n {
            let mut row = [0; KINDS];
            for x in 0..n {
                let kind = match self.classes[y * n + x] {
                    class::TURF | class::PRAIRIE | class::SHRUBS | class::CROPS => Some(0),
                    class::PAVED => Some(1),
                    class::BARE => Some(2),
                    class::CANOPY => Some(3),
                    class::STRUCTURE => Some(4),
                    _ => None,
                };
                if let Some(k) = kind {
                    row[k] += 1;
                }
                let below = sums[y * (n + 1) + x + 1];
                sums[(y + 1) * (n + 1) + x + 1] = std::array::from_fn(|k| below[k] + row[k]);
            }
        }
        let around = |x: usize, y: usize, reach: f64| -> [f32; KINDS] {
            let r = (reach / self.cell) as usize;
            let [w, s] = [x, y].map(|v| v.saturating_sub(r));
            let [e, t] = [x, y].map(|v| (v + r + 1).min(n));
            let at = |x: usize, y: usize| sums[y * (n + 1) + x];
            let [a, b, c, d] = [at(w, s), at(e, s), at(w, t), at(e, t)];
            std::array::from_fn(|k| (d[k] + a[k] - b[k] - c[k]) as f32)
        };
        let paved = |i: usize, c: u8| {
            if c != class::CANOPY && c != class::BARE {
                return false;
            }
            let (x, y) = (i % n, i / n);
            let [green, paved, bare, canopy, _] = around(x, y, REACH[0]);
            if green + HIDDEN * canopy >= GREEN * (green + paved + bare + canopy) {
                return false;
            }
            let near = around(x, y, REACH[1]);
            c == class::CANOPY || near[4] > BUILT * near.iter().sum::<f32>()
        };
        let classes = self.classes.iter().enumerate();
        self.classes = classes
            .map(|(i, &c)| if paved(i, c) { class::PAVED } else { c })
            .collect();
    }

    /// Leaves out `margin` cells along each side.
    pub fn inside(&self, margin: usize) -> Self {
        let side = self.side - 2 * margin;
        let rows = self.classes.chunks(self.side).skip(margin).take(side);
        Self {
            origin: self.origin + margin as f64 * self.cell,
            cell: self.cell,
            side,
            classes: rows
                .flat_map(|r| &r[margin..margin + side])
                .copied()
                .collect(),
        }
    }

    /// [`rtd_core::world::Tile::cover`] of a window over one tile.
    pub fn cover(&self) -> Vec<u8> {
        const N: usize = COVER_CELLS;
        let per = self.side / N;
        // Sum of values and weight of open ground, and weight of pavement.
        // Soil most often lies under a tree, but only the ground beside the
        // tree is certain.
        const SURE: u32 = 3;
        let mut sums = vec![[0u32; 3]; N * N];
        for (i, c) in self.classes.iter().enumerate() {
            let (x, y) = (i % self.side / per, i / self.side / per);
            let (v, weight) = match *c {
                class::TURF => (255, SURE),
                class::PRAIRIE | class::SHRUBS | class::CROPS => (128, SURE),
                class::BARE => (1, SURE),
                class::CANOPY => (140, 1),
                class::PAVED => {
                    sums[y * N + x][2] += SURE;
                    continue;
                }
                _ => continue,
            };
            let s = &mut sums[y * N + x];
            *s = [s[0] + v * weight, s[1] + weight, s[2]];
        }
        // Beside buildings, the closest ground in sight tells.
        const REACH: i32 = 3;
        let at = |x: i32, y: i32| {
            let inside = (0..N as i32).contains(&x) && (0..N as i32).contains(&y);
            inside.then(|| sums[y as usize * N + x as usize])
        };
        (0..(N * N) as i32)
            .map(|i| {
                let (x, y) = (i % N as i32, i / N as i32);
                (0..=REACH)
                    .find_map(|r| {
                        let mut s = [0; 3];
                        for (dx, dy) in (-r..=r).flat_map(|a| (-r..=r).map(move |b| (a, b))) {
                            if dx.abs().max(dy.abs()) == r
                                && let Some(v) = at(x + dx, y + dy)
                            {
                                s = std::array::from_fn(|k| s[k] + v[k]);
                            }
                        }
                        let [sum, open, paved] = s;
                        if open + paved < 2 * SURE {
                            return None;
                        }
                        // Steps of 1/16 compress better.
                        let grown = open * 5 > paved * 2;
                        Some(if grown {
                            ((sum / open) as u8 / 16 * 16) | 8
                        } else {
                            0
                        })
                    })
                    .unwrap_or(0)
            })
            .collect()
    }

    /// Meters from each cell of `class` to the nearest cell of another class.
    /// Outside the window counts as the same class.
    fn depth(&self, class: u8) -> Vec<f32> {
        let n = self.side;
        let far = (n * n * 2) as f32;
        let mut d: Vec<f32> = self
            .classes
            .iter()
            .map(|c| if *c == class { far } else { 0.0 })
            .collect();
        let mut line = vec![0.0; n];
        for row in d.chunks_mut(n) {
            line.copy_from_slice(row);
            parabolas(&line, row);
        }
        let mut out = vec![0.0; n];
        for i in 0..n {
            for j in 0..n {
                line[j] = d[j * n + i];
            }
            parabolas(&line, &mut out);
            for j in 0..n {
                d[j * n + i] = out[j];
            }
        }
        d.iter()
            .map(|v| (v.sqrt() - 0.5).max(0.0) * self.cell as f32)
            .collect()
    }

    /// Crowns that together cover the canopy: center and radius, largest
    /// first.  Canopy wider than `most` meters belongs to several trees.  The
    /// least distance between two trees is `gaps` times the radii of the wider
    /// and the narrower.
    pub fn crowns(&self, most: f64, gaps: [f64; 2]) -> Vec<(DVec2, f64)> {
        /// Smallest crown worth a tree.
        const LEAST: f32 = 1.1;
        const REACH: f64 = 18.0;
        let depth = self.depth(class::CANOPY);
        let mut order: Vec<usize> = (0..depth.len()).filter(|&i| depth[i] >= LEAST).collect();
        // Crowns of a wide canopy vary in size, so the depth is capped at a
        // height that differs from place to place.
        let radius = |i: usize| {
            let p = self.center(i);
            let k = crate::geom::hash01((p.x / 7.0) as i64, (p.y / 7.0) as i64, 71);
            f64::from(depth[i]).min(most * (1.0 - 0.4 * k))
        };
        order.sort_by(|&a, &b| radius(b).total_cmp(&radius(a)).then(a.cmp(&b)));
        let mut out: Vec<(DVec2, f64)> = Vec::new();
        let mut near: HashMap<IVec2, Vec<usize>> = HashMap::new();
        for i in order {
            let (p, r) = (self.center(i), radius(i));
            let key = (p / REACH).floor().as_ivec2();
            let clear = (-1..=1)
                .flat_map(|y| (-1..=1).map(move |x| IVec2::new(x, y)))
                .filter_map(|d| near.get(&(key + d)))
                .flatten()
                .all(|&k| p.distance(out[k].0) > gaps[0] * out[k].1 + gaps[1] * r);
            if clear {
                near.entry(key).or_default().push(out.len());
                out.push((p, r));
            }
        }
        out
    }

    pub fn center(&self, i: usize) -> DVec2 {
        let (x, y) = (i % self.side, i / self.side);
        self.origin + (DVec2::new(x as f64, y as f64) + 0.5) * self.cell
    }
}

/// Squared distance to the nearest zero along a line, given the squared
/// distance across (Felzenszwalb and Huttenlocher).
fn parabolas(f: &[f32], out: &mut [f32]) {
    let n = f.len();
    let (mut v, mut z) = (vec![0usize; n], vec![0.0f32; n + 1]);
    let mut k = 0;
    (z[0], z[1]) = (f32::NEG_INFINITY, f32::INFINITY);
    let meet = |a: usize, b: usize| {
        ((f[b] + (b * b) as f32) - (f[a] + (a * a) as f32)) / (2 * (b - a)) as f32
    };
    for q in 1..n {
        let mut s = meet(v[k], q);
        while k > 0 && s <= z[k] {
            k -= 1;
            s = meet(v[k], q);
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f32::INFINITY;
    }
    k = 0;
    for (q, o) in out.iter_mut().enumerate() {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let d = q.abs_diff(v[k]);
        *o = (d * d) as f32 + f[v[k]];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(side: usize, canopy: impl Fn(DVec2) -> bool) -> Window {
        let mut w = Window {
            origin: DVec2::ZERO,
            cell: 0.5,
            side,
            classes: vec![class::TURF; side * side],
        };
        for i in 0..side * side {
            if canopy(w.center(i)) {
                w.classes[i] = class::CANOPY;
            }
        }
        w
    }

    #[test]
    fn a_round_crown_is_one_tree() {
        let c = DVec2::new(20.0, 22.0);
        let trees = window(100, |p| p.distance(c) < 3.0).crowns(9.0, [1.05, 0.8]);
        assert_eq!(trees.len(), 1, "{trees:?}");
        assert!(trees[0].0.distance(c) < 0.6 && (trees[0].1 - 3.0).abs() < 0.7);
    }

    #[test]
    fn a_grove_is_many_trees() {
        let n = window(100, |p| p.distance(DVec2::splat(25.0)) < 20.0)
            .crowns(5.6, [1.05, 0.8])
            .len();
        assert!((8..40).contains(&n), "{n}");
    }

    /// Classes under a crown and on a patch of soil, on a walk between a
    /// building and `beside`.
    fn block(beside: u8) -> [u8; 2] {
        let mut w = window(120, |_| false);
        let [crown, soil] = [DVec2::new(30.0, 20.0), DVec2::new(30.0, 40.0)];
        for i in 0..w.classes.len() {
            let p = w.center(i);
            w.classes[i] = match p.x {
                _ if p.distance(crown) < 3.0 => class::CANOPY,
                _ if p.distance(soil) < 2.0 => class::BARE,
                ..25.0 => class::STRUCTURE,
                ..36.0 => class::PAVED,
                _ => beside,
            };
        }
        w.pave_blocks();
        [crown, soil].map(|p| {
            let c = (p / w.cell).as_uvec2();
            w.classes[c.y as usize * w.side + c.x as usize]
        })
    }

    #[test]
    fn crowns_and_brick_downtown_are_paved() {
        assert_eq!(block(class::PAVED), [class::PAVED; 2]);
        assert_eq!(block(class::TURF), [class::CANOPY, class::BARE]);
    }
}
