//! Dense copies of the detailed parts of a livery image.
//!
//! One image cannot hold a whole vehicle sharply enough to read small print
//! beside the door, and most of a livery is plain color.  [`Tiles`] spends a
//! fixed number of pages on the cells of a [`Sheet`] which need them, and
//! [`Tiles::map`] cuts a mesh along the cells and points each piece at the
//! sharpest copy.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use glam::Vec2;
use rtd_render::{Image, MaterialId, MeshData};

use crate::skin::{Chart, Sheet};

/// Pixels of a page's side.
pub const PAGE: u32 = 2048;
const TILE: u32 = 256;
/// Copied from the neighbors, so that filtering stays inside the tile.
const GUTTER: u32 = 8;
const INNER: u32 = TILE - 2 * GUTTER;
const PER_ROW: u32 = PAGE / TILE;
const PER_PAGE: usize = (PER_ROW * PER_ROW) as usize;
/// Meters across a coarse tile and a fine one.
const COARSE: f32 = 0.5;
const FINE: f32 = 0.25;
/// Pixels per meter of the drawing which tiles are cut from.
const DENSITY: f32 = INNER as f32 / FINE;
/// Fine cells across each strip drawn at once.
const STRIP: u32 = 8;

const CHARTS: [Chart; 5] = [
    Chart::Left,
    Chart::Right,
    Chart::Front,
    Chart::Rear,
    Chart::Roof,
];

/// The grid of one face, in fine cells.
#[derive(Clone, Debug)]
struct Grid {
    /// Top left, in meters of the sheet.
    at: Vec2,
    size: Vec2,
    columns: u32,
    /// Tile of each fine cell, or of the coarse cell around the fine one.
    cells: Vec<Option<Slot>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    tile: u32,
    fine: bool,
}

#[derive(Clone, Debug)]
pub struct Tiles {
    sheet: Sheet,
    grids: Vec<Grid>,
    pub pages: Vec<Image>,
}

/// A tile which might be worth keeping.
struct Candidate {
    gain: f32,
    grid: usize,
    column: u32,
    row: u32,
    fine: bool,
    rgba: Vec<u8>,
}

/// A drawn rectangle of the sheet.
pub struct Drawing {
    pub width: u32,
    pub rgba: Vec<u8>,
}

impl Drawing {
    fn at(&self, x: u32, y: u32) -> [u8; 4] {
        let i = (y * self.width + x) as usize * 4;
        self.rgba[i..i + 4].try_into().expect("four channels")
    }

    /// Mean of a square of `n` pixels.
    fn mean(&self, x: u32, y: u32, n: u32) -> [f32; 4] {
        let mut sum = [0.0; 4];
        for dy in 0..n {
            for dx in 0..n {
                for (s, c) in sum.iter_mut().zip(self.at(x + dx, y + dy)) {
                    *s += f32::from(c);
                }
            }
        }
        sum.map(|s| s / (n * n) as f32)
    }

    /// Detail that a copy with pixels `n` wide loses in a square of `side`.
    fn loss(&self, x: u32, y: u32, side: u32, n: u32) -> f32 {
        let mut out = 0.0;
        for by in (0..side).step_by(n as usize) {
            for bx in (0..side).step_by(n as usize) {
                let mean = self.mean(x + bx, y + by, n);
                for dy in 0..n {
                    for dx in 0..n {
                        let p = self.at(x + bx + dx, y + by + dy);
                        // Alpha changes at every window, film or not.
                        let off: f32 = p[..3]
                            .iter()
                            .zip(mean)
                            .map(|(&c, m)| (f32::from(c) - m).abs())
                            .sum();
                        // Slight noise never shows.
                        out += (off - 12.0).max(0.0);
                    }
                }
            }
        }
        out
    }

    /// A tile whose top left inner pixel is at `x` and `y`.
    fn cut(&self, x: u32, y: u32, step: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity((TILE * TILE * 4) as usize);
        for ty in 0..TILE {
            for tx in 0..TILE {
                let (px, py) = (x + tx * step - GUTTER * step, y + ty * step - GUTTER * step);
                out.extend(self.mean(px, py, step).map(|c| c.round() as u8));
            }
        }
        out
    }
}

impl Tiles {
    /// Cuts up to `pages` pages.  `draw` paints a rectangle of the sheet, from
    /// a corner and a size in meters, at a number of pixels per meter.
    pub fn new(
        sheet: Sheet,
        pages: usize,
        draw: impl Fn(Vec2, Vec2, f32) -> Drawing + Sync,
    ) -> Self {
        let mut grids = Vec::new();
        let mut jobs = Vec::new();
        for chart in CHARTS {
            let ([lo, hi], _) = sheet.face(chart);
            let size = hi - lo;
            // Whole coarse cells, so that a fine cell always has one around.
            let n = (size / COARSE).ceil() * 2.0;
            jobs.extend(
                (0..n.x as u32)
                    .step_by(STRIP as usize)
                    .map(|c| (grids.len(), c)),
            );
            grids.push(Grid {
                at: lo,
                size,
                columns: n.x as u32,
                cells: vec![None; (n.x * n.y) as usize],
            });
        }
        let next = AtomicUsize::new(0);
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
        let found = Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    while let Some(&(grid, first)) = jobs.get(next.fetch_add(1, Relaxed)) {
                        let list = strip(&grids, grid, first, &draw);
                        let mut found = found.lock().expect("no panics while locked");
                        found.extend(list);
                        // Threads finish in any order.
                        found.sort_by(|a: &Candidate, b: &Candidate| {
                            let key = |c: &Candidate| (c.grid, c.row, c.column, c.fine);
                            b.gain.total_cmp(&a.gain).then_with(|| key(a).cmp(&key(b)))
                        });
                        found.truncate(pages * PER_PAGE);
                    }
                });
            }
        });
        let mut found = found.into_inner().expect("no panics while locked");
        // Fine tiles cover coarse ones.
        found.sort_by_key(|c| c.fine);

        let used = found.len().div_ceil(PER_PAGE);
        let mut images = vec![
            Image {
                width: PAGE,
                height: PAGE,
                rgba: vec![0; (PAGE * PAGE * 4) as usize],
            };
            used
        ];
        for (tile, c) in found.iter().enumerate() {
            let slot = Slot {
                tile: tile as u32,
                fine: c.fine,
            };
            let n = if c.fine { 1 } else { 2 };
            let g = &mut grids[c.grid];
            for y in c.row..c.row + n {
                for x in c.column..c.column + n {
                    g.cells[(y * g.columns + x) as usize] = Some(slot);
                }
            }
            let (page, corner) = place(tile as u32);
            for (y, row) in c
                .rgba
                .as_chunks::<{ (TILE * 4) as usize }>()
                .0
                .iter()
                .enumerate()
            {
                let i = (((corner.1 + y as u32) * PAGE + corner.0) * 4) as usize;
                images[page].rgba[i..i + row.len()].copy_from_slice(row);
            }
        }
        Self {
            sheet,
            grids,
            pages: images,
        }
    }

    /// Cuts `mesh`, whose UVs span the livery image, along the tiles.
    /// `materials` holds the material of the whole image, and then one for
    /// each page.
    pub fn map(&self, mesh: &MeshData, materials: &[MaterialId]) -> MeshData {
        let size = self.sheet.size();
        let mut pieces: Vec<Vec<[Corner; 3]>> = vec![Vec::new(); materials.len()];
        for t in mesh.indices.as_chunks::<3>().0 {
            let t = t.map(|i| Corner::of(mesh, i as usize));
            let at = t.map(|c| c.uv * size);
            let middle = (at[0] + at[1] + at[2]) / 3.0;
            let grid = self.grids.iter().find(|g| {
                let p = middle - g.at;
                p.min_element() >= 0.0 && p.x < g.size.x && p.y < g.size.y
            });
            let flat = (at[1] - at[0]).perp_dot(at[2] - at[0]).abs() < 1e-9;
            let Some(g) = grid.filter(|_| !flat) else {
                pieces[0].push(t);
                continue;
            };
            let poly = t
                .map(|c| Corner {
                    uv: (c.uv * size - g.at) / FINE,
                    ..c
                })
                .to_vec();
            let lo = poly.iter().fold(Vec2::INFINITY, |a, c| a.min(c.uv));
            let hi = poly.iter().fold(Vec2::NEG_INFINITY, |a, c| a.max(c.uv));
            let rows = g.cells.len() as u32 / g.columns;
            let side = g.columns.max(rows).next_power_of_two();
            self.divide(g, poly, [lo, hi], (0, 0), side, &mut pieces);
        }
        let mut out = MeshData::new();
        out.skin = mesh.skin.as_ref().map(|_| rtd_render::Skin::default());
        for (list, &material) in pieces.iter().zip(materials) {
            let mut seen = HashMap::new();
            let indices: Vec<u32> = list
                .iter()
                .flatten()
                .map(|c| *seen.entry(c.bits()).or_insert_with(|| c.push(&mut out)))
                .collect();
            if !indices.is_empty() {
                out.triangles(material, &indices);
            }
        }
        out
    }

    /// Splits a polygon in cell coordinates until each piece has one tile, or
    /// lies where no tile is.
    fn divide(
        &self,
        g: &Grid,
        poly: Vec<Corner>,
        [lo, hi]: [Vec2; 2],
        (x, y): (u32, u32),
        side: u32,
        out: &mut [Vec<[Corner; 3]>],
    ) {
        let (a, b) = (
            Vec2::new(x as f32, y as f32),
            Vec2::new((x + side) as f32, (y + side) as f32),
        );
        if poly.len() < 3 || lo.x >= b.x || lo.y >= b.y || hi.x <= a.x || hi.y <= a.y {
            return;
        }
        let rows = g.cells.len() as u32 / g.columns;
        let cell = |cx: u32, cy: u32| {
            (cx < g.columns && cy < rows)
                .then(|| g.cells[(cy * g.columns + cx) as usize])
                .flatten()
        };
        let first = cell(x, y);
        let same = (y..y + side).all(|cy| (x..x + side).all(|cx| cell(cx, cy) == first));
        if !same {
            let h = side / 2;
            for (cx, cy) in [(x, y), (x + h, y), (x, y + h), (x + h, y + h)] {
                self.divide(g, poly.clone(), [lo, hi], (cx, cy), h, out);
            }
            return;
        }
        let mut poly = poly;
        for (axis, at, keep) in [(0, a.x, 1.0), (0, b.x, -1.0), (1, a.y, 1.0), (1, b.y, -1.0)] {
            poly = clip(&poly, axis, at, keep);
            if poly.len() < 3 {
                return;
            }
        }
        let size = self.sheet.size();
        let page = match first {
            Some(slot) => {
                let (page, corner) = place(slot.tile);
                let (span, start) = if slot.fine {
                    (1.0, a)
                } else {
                    (2.0, Vec2::new((x / 2 * 2) as f32, (y / 2 * 2) as f32))
                };
                let corner = Vec2::new(corner.0 as f32, corner.1 as f32) + GUTTER as f32;
                for c in &mut poly {
                    c.uv = (corner + (c.uv - start) / span * INNER as f32) / PAGE as f32;
                }
                page + 1
            }
            None => {
                for c in &mut poly {
                    c.uv = (c.uv * FINE + g.at) / size;
                }
                0
            }
        };
        for k in 1..poly.len() - 1 {
            let t = [poly[0], poly[k], poly[k + 1]];
            let area = (t[1].position - t[0].position)
                .cross(t[2].position - t[0].position)
                .length();
            if area > 1e-9 {
                out[page].push(t);
            }
        }
    }
}

/// Page of a tile, and the top left pixel.
fn place(tile: u32) -> (usize, (u32, u32)) {
    let i = tile % PER_PAGE as u32;
    (
        tile as usize / PER_PAGE,
        (i % PER_ROW * TILE, i / PER_ROW * TILE),
    )
}

/// Draws the cells of a grid from column `first`, and lists those with detail.
fn strip(
    grids: &[Grid],
    grid: usize,
    first: u32,
    draw: &(impl Fn(Vec2, Vec2, f32) -> Drawing + Sync),
) -> Vec<Candidate> {
    let mut out = Vec::new();
    let g = &grids[grid];
    let rows = g.cells.len() as u32 / g.columns;
    let columns = STRIP.min(g.columns - first);
    let border = 2 * GUTTER;
    let edge = border as f32 / DENSITY;
    let from = g.at + Vec2::new(first as f32 * FINE, 0.0) - edge;
    let size = Vec2::new(columns as f32, rows as f32) * FINE + 2.0 * edge;
    let d = draw(from, size, DENSITY);
    let at = |c: u32| border + c * INNER;
    for row in (0..rows).step_by(2) {
        for column in (0..columns).step_by(2) {
            let (x, y) = (at(column), at(row));
            // The base image has pixels about 6 mm wide.
            let whole = d.loss(x, y, 2 * INNER, 6);
            if whole <= 0.0 {
                continue;
            }
            let mut left = 0.0;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (x, y) = (at(column + dx), at(row + dy));
                let gain = d.loss(x, y, INNER, 2);
                left += gain;
                if gain > 0.0 {
                    out.push(Candidate {
                        gain,
                        grid,
                        column: first + column + dx,
                        row: row + dy,
                        fine: true,
                        rgba: d.cut(x, y, 1),
                    });
                }
            }
            out.push(Candidate {
                gain: whole - left,
                grid,
                column: first + column,
                row,
                fine: false,
                rgba: d.cut(x, y, 2),
            });
        }
    }
    out
}

#[derive(Clone, Copy, Debug)]
struct Corner {
    position: glam::Vec3,
    normal: glam::Vec3,
    uv: Vec2,
    color: [u8; 4],
    /// Occlusion, and indoor light.
    light: [u8; 2],
    /// Bone of a skinned mesh, the same for all corners of a triangle.
    bone: u8,
}

impl Corner {
    fn of(m: &MeshData, i: usize) -> Self {
        Self {
            position: m.positions[i],
            normal: m.normals[i],
            uv: m.uvs[i],
            color: m.colors[i],
            light: [m.occlusion[i], m.indoor[i]],
            bone: m.skin.as_ref().map_or(0, |s| s.joints[i][0]),
        }
    }

    fn mix(&self, o: &Self, t: f32) -> Self {
        let byte = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Self {
            position: self.position.lerp(o.position, t),
            normal: self.normal.lerp(o.normal, t).normalize_or(self.normal),
            uv: self.uv.lerp(o.uv, t),
            color: std::array::from_fn(|k| byte(self.color[k], o.color[k])),
            light: std::array::from_fn(|k| byte(self.light[k], o.light[k])),
            bone: self.bone,
        }
    }

    fn bits(&self) -> ([u32; 8], [u8; 7]) {
        let (p, n, u, c) = (self.position, self.normal, self.uv, self.color);
        (
            [p.x, p.y, p.z, n.x, n.y, n.z, u.x, u.y].map(f32::to_bits),
            [
                c[0],
                c[1],
                c[2],
                c[3],
                self.light[0],
                self.light[1],
                self.bone,
            ],
        )
    }

    fn push(&self, m: &mut MeshData) -> u32 {
        let i = m.vertex(self.position, self.normal, self.uv);
        m.colors[i as usize] = self.color;
        [m.occlusion[i as usize], m.indoor[i as usize]] = self.light;
        if let Some(s) = &mut m.skin {
            s.joints.push([self.bone, 0, 0, 0]);
            s.weights.push([255, 0, 0, 0]);
        }
        i
    }
}

/// Part of a polygon where the UV's `axis` is above `at`, or below for a
/// negative `keep`.
fn clip(poly: &[Corner], axis: usize, at: f32, keep: f32) -> Vec<Corner> {
    let side = |c: &Corner| (c.uv[axis] - at) * keep;
    let mut out = Vec::with_capacity(poly.len() + 1);
    for (i, a) in poly.iter().enumerate() {
        let b = &poly[(i + 1) % poly.len()];
        let (da, db) = (side(a), side(b));
        if da >= 0.0 {
            out.push(*a);
        }
        if da > 0.0 && db < 0.0 || da < 0.0 && db > 0.0 {
            // The same end first from both sides, so that neighbors agree.
            let ordered = a.position.to_array() < b.position.to_array();
            let (p, q, dp, dq) = if ordered {
                (a, b, da, db)
            } else {
                (b, a, db, da)
            };
            let mut c = p.mix(q, dp / (dp - dq));
            c.uv[axis] = at;
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtd_render::MaterialId;

    #[test]
    fn mapped_meshes_keep_their_area_and_find_the_detail() {
        let shell = crate::bus::gillig::shell(12.4);
        let sheet = Sheet::new(12.4, &shell, &shell);
        // A small black mark on the left side, on white.
        let mark = sheet.place(Chart::Left, Vec2::new(3.0, 1.0));
        let draw = |from: Vec2, size: Vec2, density: f32| {
            let n = (size * density).round();
            let (w, h) = (n.x as u32, n.y as u32);
            let rgba = (0..w * h)
                .flat_map(|i| {
                    let p = from + Vec2::new((i % w) as f32, (i / w) as f32) / density;
                    let v = if (p - mark).abs().max_element() < 0.02 {
                        0
                    } else {
                        255
                    };
                    [v, v, v, 255]
                })
                .collect();
            Drawing { width: w, rgba }
        };
        let tiles = Tiles::new(sheet, 1, draw);
        let mut m = MeshData::new();
        let corner = |x: f32, z: f32| {
            let view = Vec2::new(x, z);
            (glam::Vec3::new(-x, 0.0, z), sheet.uv(Chart::Left, view))
        };
        let q = [(1.0, 0.5), (6.0, 0.5), (6.0, 2.0), (1.0, 2.0)].map(|(x, z)| corner(x, z));
        m.quad_uv(MaterialId(0), q.map(|c| c.0), q.map(|c| c.1));
        let out = tiles.map(&m, &[MaterialId(0), MaterialId(1)]);
        let area = |s: &rtd_render::Section| -> f32 {
            out.indices[s.indices.start as usize..s.indices.end as usize]
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| {
                    let p = t.map(|i| out.positions[i as usize]);
                    (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5
                })
                .sum()
        };
        let [plain, sharp] = [0, 1].map(|i| area(&out.sections[i]));
        assert!((plain + sharp - 7.5).abs() < 1e-3, "{plain} {sharp}");
        assert!(sharp > 0.0 && sharp <= 1.0, "{sharp}");
    }
}
