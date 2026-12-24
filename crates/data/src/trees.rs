//! Finds every tree near the routes: crowns and heights from lidar, and
//! evergreens from photos taken before the leaves came out.  `build` reads the
//! results, so run it again afterward.

use std::collections::{BinaryHeap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};
use glam::{DVec2, IVec2};
use rstar::RTree;
use rstar::primitives::GeomWithData;
use rtd_core::network::Network;
use rtd_core::pack;
use serde::{Deserialize, Serialize};
use tracing::info;

use crate::imagery::Source;
use crate::imagery::leafless::{self, Leafless};
use crate::inspect;
use crate::landcover::{LandCover, class};
use crate::points::{BUILDING, GROUND, Lidar, Point};

const FOLDER: &str = "trees";
/// Meters from a driven path to the farthest tree measured.
const VIEW: f64 = 200.0;
/// Meters along the sides of the squares measured or left out as a whole.
const BLOCK: f64 = 128.0;
/// Blocks along each side of the area measured at once.
const SIDE: i32 = 16;
/// Meters around each block, so that crowns across a border come out whole.
const MARGIN: f64 = 12.0;
/// Meters between lidar points.
const SPACING: f64 = 1.1;
/// Meters along the sides of the cells in which heights are compared.
const CELL: f64 = 0.6;
/// Least height of a crown's top above the ground.
const LEAST: f32 = 2.2;
/// Areas measured side by side.
const HANDS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crown {
    pub center: DVec2,
    pub radius: f64,
    pub height: f64,
    /// `None` where no photo tells.
    pub evergreen: Option<bool>,
}

/// Units are 1/16 m for the place, and 1/4 m for the rest.
#[derive(Serialize, Deserialize)]
struct Stored {
    pos: [i32; 2],
    radius: u8,
    height: u8,
    evergreen: Option<bool>,
}

#[derive(Default, Serialize, Deserialize)]
struct Area {
    blocks: Vec<[i32; 2]>,
    crowns: Vec<Stored>,
}

pub struct Trees {
    blocks: HashSet<IVec2>,
    crowns: RTree<GeomWithData<[f64; 2], Crown>>,
}

fn block(p: DVec2) -> IVec2 {
    (p / BLOCK).floor().as_ivec2()
}

impl From<&Crown> for Stored {
    fn from(c: &Crown) -> Self {
        let quarters = |v: f64| (v * 4.0).round().clamp(0.0, 255.0) as u8;
        Self {
            pos: (c.center * 16.0).round().as_ivec2().to_array(),
            radius: quarters(c.radius),
            height: quarters(c.height),
            evergreen: c.evergreen,
        }
    }
}

impl From<Stored> for Crown {
    fn from(s: Stored) -> Self {
        Self {
            center: IVec2::from(s.pos).as_dvec2() / 16.0,
            radius: f64::from(s.radius) / 4.0,
            height: f64::from(s.height) / 4.0,
            evergreen: s.evergreen,
        }
    }
}

impl Trees {
    pub fn load(sources: &Path) -> Result<Self> {
        let mut blocks = HashSet::new();
        let mut crowns = Vec::new();
        for path in areas(sources)? {
            let area: Area = pack::load_source(&path)?;
            blocks.extend(area.blocks.into_iter().map(IVec2::from));
            crowns.extend(area.crowns.into_iter().map(|s| {
                let c = Crown::from(s);
                GeomWithData::new(c.center.to_array(), c)
            }));
        }
        if blocks.is_empty() {
            tracing::warn!("{FOLDER} is missing; run `rtd-data trees`");
        }
        Ok(Self {
            blocks,
            crowns: RTree::bulk_load(crowns),
        })
    }

    /// Whether the survey lists every tree around `p`.
    pub fn covers(&self, p: DVec2) -> bool {
        self.blocks.contains(&block(p))
    }

    /// Crowns whose centers lie from `lo` to `hi`.
    pub fn within(&self, lo: DVec2, hi: DVec2) -> impl Iterator<Item = &Crown> {
        let area = rstar::AABB::from_corners(lo.to_array(), hi.to_array());
        self.crowns.locate_in_envelope(area).map(|c| &c.data)
    }
}

fn areas(sources: &Path) -> Result<Vec<PathBuf>> {
    let dir = sources.join(FOLDER);
    if !dir.exists() {
        return Ok(vec![]);
    }
    let files = std::fs::read_dir(dir)?.map(|f| Ok(f?.path()));
    let mut files: Vec<PathBuf> = files.collect::<Result<_>>()?;
    files.retain(|f| f.extension().is_some_and(|e| e == "bin"));
    files.sort();
    Ok(files)
}

/// Square grid of cells in rows from the south.
struct Grid {
    origin: DVec2,
    side: usize,
}

impl Grid {
    fn center(&self, i: usize) -> DVec2 {
        let (x, y) = (i % self.side, i / self.side);
        self.origin + (DVec2::new(x as f64, y as f64) + 0.5) * CELL
    }

    fn cell(&self, p: DVec2) -> Option<usize> {
        let q = ((p - self.origin) / CELL).floor().as_ivec2();
        let inside = q.min_element() >= 0 && q.max_element() < self.side as i32;
        inside.then(|| q.y as usize * self.side + q.x as usize)
    }

    fn step(&self, i: usize, x: i32, y: i32) -> Option<usize> {
        let q = IVec2::new((i % self.side) as i32 + x, (i / self.side) as i32 + y);
        let inside = q.min_element() >= 0 && q.max_element() < self.side as i32;
        inside.then(|| q.y as usize * self.side + q.x as usize)
    }

    /// Offsets to the cells within `r` cells.
    fn disk(r: i32) -> impl Iterator<Item = (i32, i32)> + Clone {
        let all = (-r..=r).flat_map(move |y| (-r..=r).map(move |x| (x, y)));
        all.filter(move |(x, y)| x * x + y * y <= r * r)
    }

    fn grow(&self, cells: &[bool], times: usize) -> Vec<bool> {
        let mut now = cells.to_vec();
        for _ in 0..times {
            let last = now.clone();
            for i in (0..last.len()).filter(|&i| last[i]) {
                for (x, y) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if let Some(k) = self.step(i, x, y) {
                        now[k] = true;
                    }
                }
            }
        }
        now
    }

    fn blur(&self, v: &[f32], sigma: f32) -> Vec<f32> {
        let r = (4.0 * sigma).round() as i32;
        let weight = |k: i32| (-0.5 * (k as f32 / sigma).powi(2)).exp();
        let total: f32 = (-r..=r).map(weight).sum();
        let kernel: Vec<f32> = (-r..=r).map(|k| weight(k) / total).collect();
        let n = self.side as i32;
        let pass = |v: &[f32], stride: usize, along: fn(usize, usize) -> usize| -> Vec<f32> {
            (0..v.len())
                .map(|i| {
                    let at = along(i, self.side) as i32;
                    let (from, to) = ((-r).max(-at), r.min(n - 1 - at));
                    (from..=to)
                        .map(|k| {
                            let j = i as i64 + i64::from(k) * stride as i64;
                            kernel[(k + r) as usize] * v[j as usize]
                        })
                        .sum()
                })
                .collect()
        };
        let rows = pass(v, 1, |i, n| i % n);
        pass(&rows, self.side, |i, n| i / n)
    }
}

/// Height of the ground, from its lowest points.
struct Ground {
    origin: DVec2,
    side: usize,
    z: Vec<f32>,
}

impl Ground {
    const CELL: f64 = 2.4;

    fn new(origin: DVec2, size: f64, points: &[Point]) -> Option<Self> {
        let side = (size / Self::CELL).ceil() as usize + 1;
        let mut z = vec![f32::NAN; side * side];
        for p in points.iter().filter(|p| p.class == GROUND) {
            let q = ((p.pos - origin) / Self::CELL).as_ivec2();
            if q.min_element() >= 0 && q.max_element() < side as i32 {
                let z = &mut z[q.y as usize * side + q.x as usize];
                *z = z.min(p.z as f32);
            }
        }
        fill(&mut z, side)?;
        Some(Self { origin, side, z })
    }

    fn at(&self, p: DVec2) -> f64 {
        let q = ((p - self.origin) / Self::CELL - 0.5)
            .clamp(DVec2::ZERO, DVec2::splat(self.side as f64 - 1.001));
        let (i, f) = (q.as_uvec2(), q.fract());
        let at = |x, y| f64::from(self.z[(i.y + y) as usize * self.side + (i.x + x) as usize]);
        let south = at(0, 0) + (at(1, 0) - at(0, 0)) * f.x;
        let north = at(0, 1) + (at(1, 1) - at(0, 1)) * f.x;
        south + (north - south) * f.y
    }
}

/// Fills gaps, e.g., under buildings, from means over ever wider squares.
fn fill(z: &mut [f32], side: usize) -> Option<()> {
    if z.iter().all(|z| !z.is_nan()) {
        return Some(());
    }
    if side == 1 {
        return None;
    }
    let half = side.div_ceil(2);
    let mut sums = vec![(0.0f64, 0u32); half * half];
    for (i, z) in z.iter().enumerate().filter(|(_, z)| !z.is_nan()) {
        let s = &mut sums[i / side / 2 * half + i % side / 2];
        *s = (s.0 + f64::from(*z), s.1 + 1);
    }
    let mean = |(sum, n): &(f64, u32)| (sum / f64::from(*n)) as f32;
    let mut wide: Vec<f32> = sums.iter().map(mean).collect();
    fill(&mut wide, half)?;
    for (i, z) in z.iter_mut().enumerate().filter(|(_, z)| z.is_nan()) {
        *z = wide[i / side / 2 * half + i % side / 2];
    }
    Some(())
}

/// Crowns in a grid of heights above the ground, `NAN` where no point fell.
fn crowns(grid: &Grid, heights: &[f32], leafy: impl Fn(usize) -> bool) -> Vec<Crown> {
    /// Taller than any tree around Denver.
    const MOST: f32 = 40.0;
    const LOW: f32 = 1.8;
    let cells = 0..heights.len();
    let high = |i: usize| heights[i] > LOW && heights[i] < MOST;
    let empty = |i: usize| heights[i].is_nan() || heights[i] >= MOST;
    // Points leave gaps, which take the height of the cells beside them.
    let tall: Vec<f32> = cells
        .clone()
        .map(|i| {
            let h = if high(i) {
                heights[i]
            } else if empty(i) {
                [(1, 0), (-1, 0), (0, 1), (0, -1)]
                    .into_iter()
                    .filter_map(|(x, y)| grid.step(i, x, y))
                    .filter(|&k| high(k))
                    .fold(0.0, |m, k| heights[k].max(m))
            } else {
                0.0
            };
            if h > 0.0 && leafy(i) { h } else { 0.0 }
        })
        .collect();
    // Wires and poles are thinner than two cells.
    let mut leaves = vec![false; heights.len()];
    for i in cells.clone().filter(|&i| tall[i] > 0.0) {
        let square = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| grid.step(i, x, y));
        if square.iter().all(|k| k.is_some_and(|k| tall[k] > 0.0)) {
            square.into_iter().flatten().for_each(|k| leaves[k] = true);
        }
    }
    let kept: Vec<f32> = cells
        .clone()
        .map(|i| if leaves[i] { tall[i] } else { 0.0 })
        .collect();
    let smooth = grid.blur(&kept, 1.3);
    // Taller trees have wider crowns, and so stand farther apart.
    let reach = |h: f32| match h {
        ..4.0 => 2,
        ..7.0 => 3,
        ..11.0 => 4,
        ..16.0 => 6,
        _ => 7,
    };
    let is_top = |i: usize| {
        let h = smooth[i];
        leaves[i]
            && h >= LEAST
            && Grid::disk(reach(h)).all(|(x, y)| {
                grid.step(i, x, y)
                    .is_none_or(|k| k == i || smooth[k] < h || smooth[k] == h && k > i)
            })
    };
    let tops: Vec<usize> = cells.filter(|&i| is_top(i)).collect();
    // Each cell belongs to the top which it leads up to.
    // Bits of positive numbers sort as the numbers do.
    let mut open: BinaryHeap<(u32, usize, usize)> = BinaryHeap::new();
    let mut seen = vec![false; heights.len()];
    for (top, &cell) in tops.iter().enumerate() {
        seen[cell] = true;
        open.push((smooth[cell].to_bits(), cell, top));
    }
    let mut found = vec![(0u32, 0.0f32); tops.len()];
    while let Some((_, cell, top)) = open.pop() {
        let f = &mut found[top];
        *f = (f.0 + 1, f.1.max(kept[cell]));
        for (x, y) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if let Some(k) = grid.step(cell, x, y).filter(|&k| leaves[k] && !seen[k]) {
                seen[k] = true;
                open.push((smooth[k].to_bits(), k, top));
            }
        }
    }
    let crown = |(&cell, (area, height)): (&usize, (u32, f32))| Crown {
        center: grid.center(cell),
        radius: (f64::from(area) * CELL * CELL / std::f64::consts::PI).sqrt(),
        height: height.into(),
        evergreen: None,
    };
    tops.iter().zip(found).map(crown).collect()
}

/// Share of light that leaves turn back beyond the visible: about 0 for bare
/// ground, and 0.4 for a green crown.
fn greenness([red, _, _, infrared]: [f32; 4]) -> f32 {
    (infrared - red) / (infrared + red + 1.0)
}

/// Offsets by which a crown may miss its place in a photo, where trees lean.
fn aside(step: f64) -> impl Iterator<Item = DVec2> {
    let around = (0..8).map(|k| DVec2::from_angle(f64::from(k) * std::f64::consts::FRAC_PI_4));
    std::iter::once(DVec2::ZERO).chain(around.map(move |d| d * step))
}

/// Whether photos newer than the lidar still show a crown, given the greenness
/// of places in summer and in early spring.
fn stands(
    c: &Crown,
    summer: impl Fn(DVec2) -> Option<f32>,
    spring: impl Fn(DVec2) -> Option<f32>,
) -> bool {
    let mean = |photo: &dyn Fn(DVec2) -> Option<f32>, center: DVec2, radius: f64| {
        let (mut n, mut sum) = (0.0, 0.0);
        for (x, y) in Grid::disk((radius / CELL).round() as i32) {
            sum += photo(center + DVec2::new(x.into(), y.into()) * CELL)?;
            n += 1.0;
        }
        Some(sum / n)
    };
    let most = |photo: &dyn Fn(DVec2) -> Option<f32>| {
        let radius = (0.6 * c.radius).max(1.0);
        aside(1.8)
            .filter_map(|d| mean(photo, c.center + d, radius))
            .reduce(f32::max)
    };
    let Some(leaves) = most(&summer) else {
        return true;
    };
    if leaves < 0.05 {
        return false;
    }
    if leaves >= 0.22 || most(&spring).is_none_or(|g| g >= 0.1) {
        return true;
    }
    // Brown crowns differ from the ground around them, but grass where a tree
    // was cut does not.
    let radius = (0.7 * c.radius).max(1.2);
    let inside = mean(&summer, c.center, radius);
    let around = mean(&summer, c.center, 2.5 * radius + 1.0);
    inside
        .zip(around)
        .is_none_or(|(inside, around)| inside - around >= 0.045)
}

/// Whether a crown was green while other trees stood bare.  The weights fit
/// 1,315 trees which Denver and Boulder list by species, and name 93% of those
/// correctly.
fn evergreen(c: &Crown, photo: &leafless::Window) -> Option<bool> {
    let cells = ((0.75 * c.radius).max(1.0) / CELL) as i32;
    let median = |mut v: Vec<f32>| {
        let middle = v.len() / 2;
        *v.select_nth_unstable_by(middle, f32::total_cmp).1
    };
    let score = |center: DVec2| {
        let mut greens = Vec::new();
        let mut lights = Vec::new();
        for (x, y) in Grid::disk(cells) {
            let color = photo.sample(center + DVec2::new(x.into(), y.into()) * CELL)?;
            greens.push(greenness(color));
            lights.push((color[0] + color[1] + color[2] + 1.0).ln());
        }
        Some(17.5 * median(greens) - 4.3 * median(lights) + 18.3)
    };
    aside(1.2)
        .filter_map(|d| score(c.center + d))
        .reduce(f32::max)
        .map(|s| s > 0.0)
}

struct Survey<'a> {
    data: &'a Path,
    lidar: Lidar,
    leafless: Leafless,
    cover: LandCover,
}

impl Survey<'_> {
    /// Trees in `blocks`, and which of those the lidar reached.
    fn measure(&self, area: IVec2, blocks: &[IVec2]) -> Result<Area> {
        let lo = (area * SIDE).as_dvec2() * BLOCK - MARGIN;
        let size = f64::from(SIDE) * BLOCK + 2.0 * MARGIN;
        let boxes: Vec<(DVec2, DVec2)> = blocks
            .iter()
            .map(|b| {
                let o = b.as_dvec2() * BLOCK;
                (o - MARGIN, o + BLOCK + MARGIN)
            })
            .collect();
        let points = self.lidar.read(lo, lo + size, &boxes, SPACING)?;
        let grid = Grid {
            origin: lo,
            side: (size / CELL).ceil() as usize,
        };
        let Some(ground) = Ground::new(lo, size, &points) else {
            return Ok(Area::default());
        };
        let mut heights = vec![f32::NAN; grid.side * grid.side];
        let mut roofs = vec![false; heights.len()];
        for p in &points {
            if let Some(i) = grid.cell(p.pos) {
                heights[i] = heights[i].max((p.z - ground.at(p.pos)) as f32);
                roofs[i] |= p.class == BUILDING;
            }
        }
        drop(points);
        let mut reached: HashMap<IVec2, usize> = HashMap::new();
        for i in (0..heights.len()).filter(|&i| !heights[i].is_nan()) {
            *reached.entry(block(grid.center(i))).or_default() += 1;
        }
        // Water and glass return few points.
        let enough = ((BLOCK / CELL).powi(2) * 0.5) as usize;
        let wanted: HashSet<IVec2> = blocks
            .iter()
            .copied()
            .filter(|b| reached.get(b).is_some_and(|&n| n > enough))
            .collect();
        let cover = self.cover.window(lo, CELL, grid.side).classes;
        let of = |k: u8| cover.iter().map(|c| *c == k).collect::<Vec<_>>();
        let canopy = of(class::CANOPY);
        let near = grid.grow(&canopy, 1);
        let shrubs = grid.grow(&of(class::SHRUBS), 2);
        let structures = of(class::STRUCTURE);
        roofs.iter_mut().zip(structures).for_each(|(r, s)| *r |= s);
        let roofs = grid.grow(&roofs, 1);
        let summer = Source::Naip.read(self.data, &[lo, lo + size], CELL)?;
        let spring = self.leafless.read(self.data, &boxes)?;
        let in_summer = |p: DVec2| summer.sample(summer.pixel(p)).map(greenness);
        let in_spring = |p: DVec2| spring.sample(p).map(greenness);
        let cross = [DVec2::ZERO, DVec2::X, DVec2::Y, -DVec2::X, -DVec2::Y].map(|d| d * CELL);
        let green = |p: DVec2| {
            let seen = cross.into_iter().filter_map(|d| in_summer(p + d));
            let (n, sum) = seen.fold((0.0, 0.0), |(n, sum), g| (n + 1.0, sum + g));
            if n > 0.0 { sum / n } else { 0.0 }
        };
        let evergreen_at = |p: DVec2| cross.iter().any(|&d| in_spring(p + d) > Some(0.2));
        let mut found = crowns(&grid, &heights, |i| {
            if canopy[i] || roofs[i] {
                return canopy[i];
            }
            // Conifers turn gray in a dry September.
            let p = grid.center(i);
            let g = green(p);
            near[i] || shrubs[i] || g > 0.18 || g > 0.1 && evergreen_at(p)
        });
        found.retain(|c| wanted.contains(&block(c.center)) && stands(c, in_summer, in_spring));
        for c in &mut found {
            c.evergreen = evergreen(c, &spring);
        }
        let mut blocks: Vec<[i32; 2]> = wanted.iter().map(|b| b.to_array()).collect();
        blocks.sort();
        Ok(Area {
            blocks,
            crowns: found.iter().map(Stored::from).collect(),
        })
    }
}

/// Measures what earlier runs did not finish.  To measure an area again,
/// delete its file.
pub fn run(data: &Path, at: Option<&str>) -> Result<()> {
    let net: Network = pack::load(&data.join("pack/network.bin"))?;
    let at = at.map(|a| inspect::center(&net, a)).transpose()?;
    let mut blocks: HashSet<IVec2> = HashSet::new();
    let reach = (VIEW / BLOCK).ceil() as i32;
    for s in &net.shapes {
        let path: Vec<DVec2> = s
            .path
            .iter()
            .map(|p| DVec2::new(p[0].into(), p[1].into()))
            .collect();
        for w in path.windows(2) {
            let n = (w[0].distance(w[1]) / 32.0).ceil().max(1.0) as i32;
            for k in 0..=n {
                let p = w[0].lerp(w[1], f64::from(k) / f64::from(n));
                let b = block(p);
                for d in Grid::disk(2 * reach).filter(|d| d.0.abs().max(d.1.abs()) <= reach) {
                    let b = b + IVec2::from(d);
                    let lo = b.as_dvec2() * BLOCK;
                    if p.distance(p.clamp(lo, lo + BLOCK)) < VIEW {
                        blocks.insert(b);
                    }
                }
            }
        }
    }
    let mut groups: HashMap<IVec2, Vec<IVec2>> = HashMap::new();
    for b in blocks {
        groups
            .entry(b.div_euclid(IVec2::splat(SIDE)))
            .or_default()
            .push(b);
    }
    let dir = data.join("sources").join(FOLDER);
    std::fs::create_dir_all(&dir)?;
    let file = |a: IVec2| dir.join(format!("{}_{}.bin", a.x, a.y));
    let mut groups: Vec<(IVec2, Vec<IVec2>)> = groups.into_iter().collect();
    if let Some(p) = at {
        groups.retain(|g| g.0 == block(p).div_euclid(IVec2::splat(SIDE)));
    }
    let total = groups.len();
    groups.retain(|g| !file(g.0).exists());
    groups.sort_by_key(|g| (g.0.x, g.0.y));
    let survey = Survey {
        data,
        lidar: Lidar::open()?,
        leafless: Leafless::open(data)?,
        cover: LandCover::open(&data.join("sources"))?.context("no land cover")?,
    };
    info!("measuring trees in {} of {total} areas", groups.len());
    let next = AtomicUsize::new(0);
    let failed = Mutex::new(None);
    // Threads of the shared pool would take up more areas while they wait for
    // downloads, and run out of memory.
    std::thread::scope(|scope| {
        for _ in 0..HANDS {
            scope.spawn(|| {
                while let Some((area, blocks)) = groups.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let done = survey.measure(*area, blocks).and_then(|found| {
                        let (n, all) = (found.blocks.len(), blocks.len());
                        info!(
                            "area {area}: {n} of {all} blocks, {} trees",
                            found.crowns.len()
                        );
                        pack::save_source(&file(*area), &found)
                    });
                    if let Err(e) = done {
                        *failed.lock().unwrap() = Some(e.context(format!("area {area}")));
                        return;
                    }
                }
            });
        }
    });
    failed.into_inner().unwrap().map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trees as cones on flat ground, given as center, radius, and height.
    fn find(trees: &[(DVec2, f64, f64)], hidden: impl Fn(DVec2) -> bool) -> Vec<Crown> {
        let grid = Grid {
            origin: DVec2::ZERO,
            side: 80,
        };
        let height = |i: usize| {
            let p = grid.center(i);
            let cone = |&(c, r, h): &(DVec2, f64, f64)| {
                let t = p.distance(c) / r;
                if t < 1.0 {
                    h * (1.0 - 0.6 * t * t)
                } else {
                    0.0
                }
            };
            trees.iter().map(cone).fold(0.0, f64::max) as f32
        };
        let heights: Vec<f32> = (0..80 * 80)
            .map(|i| if i % 3 == 0 { f32::NAN } else { height(i) })
            .collect();
        crowns(&grid, &heights, |i| !hidden(grid.center(i)))
    }

    #[test]
    fn a_wide_crown_is_one_tree() {
        let c = DVec2::splat(24.0);
        let found = find(&[(c, 8.0, 15.0)], |_| false);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].center.distance(c) < 1.0 && (found[0].radius - 8.0).abs() < 0.8);
        assert!((found[0].height - 15.0).abs() < 0.5);
    }

    #[test]
    fn touching_crowns_split_between_their_tops() {
        let row = [10.0, 18.0, 26.0, 34.0].map(|x| (DVec2::new(x, 24.0), 4.5, 9.0));
        assert_eq!(find(&row, |_| false).len(), 4);
    }

    #[test]
    fn grass_where_a_tree_was_cut_is_not_a_crown() {
        let c = Crown {
            center: DVec2::ZERO,
            radius: 2.5,
            height: 8.0,
            evergreen: None,
        };
        let grass = |_| Some(0.19);
        let crown = |green: f32| move |p: DVec2| Some(if p.length() < 2.5 { green } else { 0.05 });
        let bare = |_| Some(0.05);
        assert!(!stands(&c, grass, bare));
        assert!(stands(&c, crown(0.18), bare), "brown leaves");
        assert!(stands(&c, grass, crown(0.3)), "a gray conifer");
        assert!(stands(&c, grass, |_| None), "no photo in spring");
    }

    #[test]
    fn roofs_are_not_trees() {
        let two = [
            (DVec2::splat(12.0), 4.0, 8.0),
            (DVec2::splat(34.0), 4.0, 8.0),
        ];
        assert_eq!(find(&two, |p| p.x < 24.0).len(), 1);
    }
}
