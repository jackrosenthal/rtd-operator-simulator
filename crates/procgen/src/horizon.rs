//! Land beyond the loaded tiles, out to the Continental Divide.

use std::ops::Range;
use std::sync::{Arc, Mutex};

use glam::{DVec2, DVec3, Vec2, Vec3, Vec4};
use rayon::prelude::*;
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::world::{Horizon, RoadClass, RoadEdge, RoadGraph};
use rtd_render::{Image, Lod, Material, MaterialId, MeshData, Shading, TextureId, Uploader};
use rtd_world::surface::SurfaceBuilder;
use rtd_world::surface::ribbon::street;
use rustc_hash::FxHashSet;

use crate::Placed;
use crate::front::{self, BUILT, FOREST, FRONT, Grid, ROCK, Sheet, metro};
use crate::landmarks;
use crate::noise::{unit, value};
use crate::paint::GroundMaterials;
use crate::sight::{EARTH, Sight};
use crate::trees::Species;

/// Snow and grass on the land in the distance.
#[derive(Clone, Copy, Debug)]
pub struct SnowLine {
    /// Meters above the sea where last season's snow lies; lower on slopes
    /// that face north.
    pub elevation: f32,
    /// 0..1: fresh snow on the plains, as after a storm.
    pub fresh: f32,
    /// 0..1: how far the grass has turned to straw.
    pub straw: f32,
    /// Day of the year, from 1.
    pub day: u32,
}

impl SnowLine {
    /// Typical snow line of the Front Range by day of the year, from 1.
    pub fn typical(day: u32) -> Self {
        const LINE: [(f32, f32); 9] = [
            (1.0, 2750.0),
            (75.0, 2700.0),
            (120.0, 3050.0),
            (165.0, 3600.0),
            (200.0, 4100.0),
            (265.0, 4250.0),
            (295.0, 3500.0),
            (330.0, 2950.0),
            (366.0, 2750.0),
        ];
        const STRAW: [(f32, f32); 6] = [
            (1.0, 1.0),
            (100.0, 0.9),
            (140.0, 0.1),
            (180.0, 0.2),
            (240.0, 0.75),
            (290.0, 1.0),
        ];
        let read = |table: &[(f32, f32)]| {
            let d = day as f32;
            let k = table
                .partition_point(|l| l.0 <= d)
                .clamp(1, table.len() - 1);
            let (a, b) = (table[k - 1], table[k]);
            a.1 + (b.1 - a.1) * ((d - a.0) / (b.0 - a.0)).clamp(0.0, 1.0)
        };
        Self {
            elevation: read(&LINE),
            fresh: 0.0,
            straw: read(&STRAW),
            day,
        }
    }
}

/// Cells of the pack's horizon along a block of the high country, and tiles.
const BLOCK: usize = 64;
const BLOCK_TILES: i32 = 8;
/// Radians by which the drawn land may miss the measured heights, about a
/// pixel.
const MISS: f64 = 0.0007;
/// Meters by which the metro area lies too low, so that the coarse land stays
/// below the streets of tiles which load later.
const SUNK: f32 = 3.0;
/// Beyond this, the image of the forest stands for the trees.
const TREES: f64 = 9500.0;

/// Rows of tiles or blocks that share an image.
const SLAB_ROWS: [Range<usize>; 2] = [0..8, 8..12];
const FRONT_ROWS: [Range<usize>; 3] = [0..16, 16..32, 32..38];
const VALLEY_ROWS: [Range<usize>; 3] = [0..16, 16..32, 32..38];
const RANGE_ROWS: [Range<usize>; 2] = [0..28, 28..55];

/// Everything in the distance which outlasts a change of the weather.
pub struct Backdrop {
    horizon: Arc<Horizon>,
    /// First column of the horizon where a block starts on the grid of tiles.
    skip: usize,
    /// The lowest and the highest land in cells of the horizon where a sheet
    /// has finer heights, or NaN.
    relief: Grid<[f32; 2]>,
    /// Tiles of rock faces without a street, drawn here even when loaded.
    claimed: FxHashSet<TileId>,
    /// Squares of the metro area: what covers each cell, and in the upper 4 bits
    /// the light of lamps.
    metro: Vec<Grid<u8>>,
    /// In the order of `Dress::sheets`, without the metro area.
    normals: Vec<TextureId>,
    /// As in `Budget`.
    shrink: usize,
    /// Materials which no dress uses any longer.
    spare: Mutex<Vec<MaterialId>>,
    up: Uploader,
}

/// Colors of the land in the distance under some snow.  Frees the images when
/// dropped, so remove the meshes first.
pub struct Dress {
    land: Arc<Backdrop>,
    /// Materials of the images of the slabs, the front, the valley, the range,
    /// and the metro area.
    sheets: [Vec<MaterialId>; 5],
    images: Vec<TextureId>,
    snow: SnowLine,
}

impl Drop for Backdrop {
    fn drop(&mut self) {
        self.normals.iter().for_each(|&i| self.up.free_image(i));
    }
}

impl Drop for Dress {
    fn drop(&mut self) {
        self.images.iter().for_each(|&i| self.land.up.free_image(i));
        let mut spare = self.land.spare.lock().expect("no panic");
        spare.extend(self.sheets.iter().flatten());
    }
}

/// How much to draw.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    /// Scales the errors of the land's shape.
    pub coarseness: f64,
    pub trees: usize,
    /// Texels of the full images that go into one, along each side.
    pub shrink: usize,
}

impl Budget {
    /// From `Settings::lod_bias`.
    pub fn new(lod_bias: f32) -> Self {
        Self {
            coarseness: f64::from(lod_bias).clamp(0.7, 1.6),
            trees: (36_000.0 / lod_bias.max(0.5).powf(1.5)) as usize,
            shrink: if lod_bias > 1.0 { 2 } else { 1 },
        }
    }

    fn for_mirrors(self) -> Self {
        Self {
            coarseness: self.coarseness * 3.0,
            trees: self.trees / 6,
            ..self
        }
    }
}

/// Vertices and triangles of a block of land.
#[derive(Default)]
struct Piece {
    material: Option<MaterialId>,
    points: Vec<(Vec3, Vec3, Vec2, [u8; 4])>,
    indices: Vec<u32>,
}

fn join(pieces: &[Piece]) -> MeshData {
    let mut out = MeshData::new();
    for p in pieces {
        let first = out.positions.len() as u32;
        for &(at, normal, uv, color) in &p.points {
            let k = out.vertex(at, normal, uv) as usize;
            out.colors[k] = color;
        }
        let indices: Vec<u32> = p.indices.iter().map(|i| i + first).collect();
        if let Some(material) = p.material {
            out.triangles(material, &indices);
        }
    }
    // Images of slopes hold directions in the world.
    out.tangents = vec![Vec4::new(1.0, 0.0, 0.0, 1.0); out.positions.len()];
    out
}

impl Backdrop {
    pub fn new(
        horizon: Arc<Horizon>,
        streets: &SurfaceBuilder,
        budget: Budget,
        up: &Uploader,
    ) -> Self {
        let claimed = (FRONT.slabs.ids())
            .filter(|&id| FRONT.slabs.find(id).is_some())
            .filter(|id| {
                let a = id.origin();
                let near = streets.edges_within(a - 8.0, a + TILE_SIZE + 8.0);
                !near
                    .iter()
                    .any(|e| street(streets.roads.edges[e.ix()].class))
            })
            .collect();
        let mut this = Self {
            skip: (-horizon.origin[0] / f64::from(horizon.cell)).rem_euclid(BLOCK as f64) as usize,
            relief: relief(f64::from(horizon.cell)),
            horizon,
            claimed,
            metro: lit(front::metro(), &streets.roads),
            normals: Vec::new(),
            shrink: budget.shrink,
            spare: Mutex::default(),
            up: up.clone(),
        };
        this.normals = this.bumps();
        this
    }

    /// Whether this draws a tile even when loaded.
    pub fn claims(&self, id: TileId) -> bool {
        self.claimed.contains(&id)
    }

    /// Directions of the measured slopes.  East and north are red and green.
    fn bumps(&self) -> Vec<TextureId> {
        let sheet = |s: &Sheet, rows: &[Range<usize>], skip: usize| -> Vec<Image> {
            let n = s.cover.width / s.tiles[0] / skip;
            let image = |r: &Range<usize>| {
                let from = r.start * n;
                paint(self.shrink, [s.tiles[0] * n, r.len() * n], |i, j| {
                    let (i, j) = (i * skip, (j + from) * skip);
                    let v = s.normal(i, j);
                    // Every crown leans the light another way.
                    let lean = match s.cover.at(i as i64, j as i64) {
                        FOREST => 1.1 / skip as f32,
                        ROCK => 0.22,
                        _ => 0.1,
                    };
                    direction(v, lean, i, j)
                })
            };
            rows.iter().map(image).collect()
        };
        let mut out = sheet(&FRONT.slabs, &SLAB_ROWS, 1);
        out.extend(sheet(&FRONT.front, &FRONT_ROWS, 2));
        out.extend(sheet(&FRONT.valley, &VALLEY_ROWS, 1));
        out.extend(RANGE_ROWS.iter().map(|r| {
            let from = r.start * BLOCK;
            paint(self.shrink, [FRONT.range.width, r.len() * BLOCK], |i, j| {
                direction(self.slope(i, j + from), 0.12, i, j)
            })
        }));
        self.send(out, true)
    }

    /// Compresses images, which takes a while, and hands them to the renderer.
    fn send(&self, images: Vec<Image>, normal: bool) -> Vec<TextureId> {
        let send = |i| self.up.create_compressed_image(i, normal);
        images.into_par_iter().map(send).collect()
    }

    /// Upward normal at a sample of the horizon.
    fn slope(&self, i: usize, j: usize) -> Vec3 {
        let h = &*self.horizon;
        let (w, t) = (h.width as usize, h.height as usize);
        let at = |i: usize, j: usize| h.elevation[j.min(t - 1) * w + i.min(w - 1)];
        let x = at(i + 1, j) - at(i.saturating_sub(1), j);
        let y = at(i, j + 1) - at(i, j.saturating_sub(1));
        Vec3::new(-x, -y, 2.0 * h.cell).normalize()
    }

    /// Paints the land for the season and the snow, and for a camera in the air
    /// when `high`.  Takes a second or more.
    pub fn dress(self: &Arc<Self>, snow: &SnowLine, high: bool) -> Dress {
        let mut images = Vec::new();
        let mut paint_sheet = |s: &Sheet, rows: &[Range<usize>]| {
            let n = s.cover.width / s.tiles[0];
            let crowns = density(&s.cover, (32.0 / s.cover.cell) as usize);
            for r in rows {
                let from = r.start * n;
                let image = paint(self.shrink, [s.cover.width, r.len() * n], |i, j| {
                    near_color(s, crowns[(j + from) * s.cover.width + i], i, j + from, snow)
                });
                images.push(image);
            }
        };
        paint_sheet(&FRONT.slabs, &SLAB_ROWS);
        paint_sheet(&FRONT.front, &FRONT_ROWS);
        paint_sheet(&FRONT.valley, &VALLEY_ROWS);
        let (h, range) = (&*self.horizon, &FRONT.range);
        for r in &RANGE_ROWS {
            let from = r.start * BLOCK;
            let image = paint(self.shrink, [range.width, r.len() * BLOCK], |i, j| {
                let j = j + from;
                let p = range.corner + DVec2::new(i as f64 + 0.5, j as f64 + 0.5) * range.cell;
                let z = h.elevation[j * h.width as usize + i];
                let kind = range.at(i as i64, j as i64);
                bytes(color(p, z, self.slope(i, j), Some(kind), snow))
            });
            images.push(image);
        }
        let colors = city_colors(snow, high);
        images.extend(self.metro.iter().map(|g| {
            paint(self.shrink, [g.width, g.height], |i, j| {
                let cell = g.values[j * g.width + i];
                let (i, j) = (i as i64, j as i64);
                let grain = (unit(i, j, 97) * GRAINS as f32) as usize;
                let [r, g, b] = colors[usize::from(standing(g, i, j))][grain];
                [r, g, b, (cell >> 4) * 17]
            })
        }));
        let images = self.send(images, false);
        let mut spare = self.spare.lock().expect("no panic");
        let mut materials = images.iter().enumerate().map(|(k, &c)| {
            let normal_map = self.normals.get(k).copied();
            let city = normal_map.is_none();
            let look = Material {
                weathered: false,
                roughness: 1.0,
                normal_map,
                shading: if city && high {
                    Shading::Rough { share: 0.65 }
                } else {
                    Shading::Standard
                },
                lit_by_alpha: city,
                emissive: if city { LAMPLIGHT } else { [0.0; 3] },
                ..Material::image(c)
            };
            match spare.pop() {
                Some(id) => {
                    self.up.update_material(id, &look);
                    id
                }
                None => self.up.add_material(&look),
            }
        });
        let mut take = |n: usize| materials.by_ref().take(n).collect();
        let sheets = [
            take(SLAB_ROWS.len()),
            take(FRONT_ROWS.len()),
            take(VALLEY_ROWS.len()),
            take(RANGE_ROWS.len()),
            take(self.metro.len()),
        ];
        drop(spare);
        Dress {
            land: self.clone(),
            sheets,
            images,
            snow: *snow,
        }
    }

    /// Land around `center`, without the `loaded` tiles.  Build again when the center moves.  Leaves out what
    /// no camera in the center sees up to `above` meters over the ground.
    pub fn build(
        &self,
        center: TileId,
        loaded: &FxHashSet<TileId>,
        above: Option<f64>,
        dress: &Dress,
        budget: Budget,
        m: &GroundMaterials,
    ) -> Placed {
        let middle = center.origin() + TILE_SIZE / 2.0;
        let loaded = |id: TileId| loaded.contains(&id) && !self.claims(id);
        let shown: Vec<TileId> = [&FRONT.front, &FRONT.valley]
            .into_iter()
            .flat_map(Sheet::ids)
            .filter(|&id| !loaded(id))
            .collect();
        let layers = [
            (&FRONT.slabs, &SLAB_ROWS[..]),
            (&FRONT.front, &FRONT_ROWS[..]),
            (&FRONT.valley, &VALLEY_ROWS[..]),
        ];
        // The drawn ridges may be lower than the measured ones by the error.
        let slack = budget.coarseness * MISS;
        let sight = above.map(|a| self.sight(center, a, slack));
        let level = |budget: Budget| {
            let view = View {
                middle,
                coarseness: budget.coarseness * MISS,
                sight: sight.as_ref(),
            };
            let land = |&id: &TileId| {
                let mut found = layers.iter().zip(&dress.sheets);
                found.find_map(|((sheet, rows), materials)| {
                    let at = sheet.find(id)?;
                    Some(tile(sheet, at, rows, materials, &view))
                })
            };
            let mut pieces = self.range(&view, dress, m, &loaded);
            pieces.par_extend(shown.par_iter().filter_map(land));
            pieces.push(self.trees(&shown, &view, dress, budget.trees, m));
            pieces.sort_by_key(|p| p.material);
            Lod {
                mesh: join(&pieces),
                screen_size: 0.0,
            }
        };
        Placed {
            lods: vec![level(budget), level(budget.for_mirrors())],
            origin: middle.extend(0.0),
            cast_shadows: false,
        }
    }

    fn sight(&self, center: TileId, above: f64, slack: f64) -> Sight {
        let h = &*self.horizon;
        let (corner, cell) = (DVec2::from(h.origin), f64::from(h.cell));
        let shift = ((self.relief.corner - corner) / cell).round();
        let (left, low) = (shift.x as usize, shift.y as usize);
        let width = h.width as usize;
        let heights = |i: usize, j: usize| {
            let r = &self.relief;
            let (x, y) = (i.wrapping_sub(left), j.wrapping_sub(low));
            if x < r.width && y < r.height {
                let fine = r.values[y * r.width + x];
                if !fine[0].is_nan() {
                    return fine;
                }
            }
            let k = j * width + i;
            let z = [k, k + 1, k + width, k + width + 1].map(|k| h.elevation[k]);
            z.iter()
                .fold([f32::MAX, f32::MIN], |a, z| [a[0].min(*z), a[1].max(*z)])
        };
        let size = [width - 1, h.height as usize - 1];
        // Each eye stands for a ninth of the tile and a strip around, over the
        // highest land there.  A camera which leaves the tile sees the strip
        // until the next land is ready.
        const STRIP: f64 = 128.0;
        let eyes: Vec<DVec3> = (0..9)
            .map(|k| {
                let side = (TILE_SIZE + 2.0 * STRIP) / 3.0;
                let part = DVec2::new(f64::from(k % 3), f64::from(k / 3));
                let from = center.origin() - STRIP + part * side;
                let near = (0..16).map(|n| {
                    let step = DVec2::new(f64::from(n % 4), f64::from(n / 4));
                    self.ground(from + step * side / 3.0)
                });
                let top = near.fold(f32::MIN, f32::max);
                (from + side / 2.0).extend(f64::from(top) + above)
            })
            .collect();
        Sight::new(corner, cell, size, heights, &eyes, slack)
    }

    /// The high country and the plains, around the front.
    fn range(
        &self,
        view: &View<'_>,
        dress: &Dress,
        m: &GroundMaterials,
        loaded: &(dyn Fn(TileId) -> bool + Sync),
    ) -> Vec<Piece> {
        let h = &*self.horizon;
        let cell = f64::from(h.cell);
        let columns = (h.width as usize - self.skip - 1) / BLOCK;
        let rows = (h.height as usize - 1) / BLOCK;
        let taken = |id: TileId| {
            let sheets = [&FRONT.front, &FRONT.valley];
            sheets.iter().any(|s| s.find(id).is_some()) || loaded(id)
        };
        // Land under landmarks on a hillside, which a miss would bury.
        let exact: Vec<TileId> = (landmarks::entries().iter())
            .filter(|e| e.on_hillside())
            .map(|e| TileId::containing(e.plan()))
            .collect();
        let close = View {
            coarseness: 0.0,
            ..*view
        };
        let block = |k: usize| {
            let (i, j) = (self.skip + k % columns * BLOCK, k / columns * BLOCK);
            let corner = DVec2::from(h.origin) + DVec2::new(i as f64, j as f64) * cell;
            let id = TileId::containing(corner + 1.0);
            let part = RANGE_ROWS.iter().position(|r| r.contains(&(j / BLOCK)));
            let painted = part.filter(|_| i + BLOCK <= FRONT.range.width);
            let square = self.metro.iter().position(|g| {
                let at = (corner + 1.0 - g.corner) / (g.width as f64 * g.cell);
                at.floor() == DVec2::ZERO
            });
            let patch = |i: usize, j: usize, n: usize, view: &View<'_>| {
                let corner = DVec2::from(h.origin) + DVec2::new(i as f64, j as f64) * cell;
                let at = |x: usize, y: usize| {
                    let z = h.elevation[(j + y) * h.width as usize + i + x];
                    if square.is_some() { z - SUNK } else { z }
                };
                if let Some(k) = square {
                    let g = &self.metro[k];
                    let from = corner - g.corner;
                    let point = |x: usize, y: usize| {
                        let p = from + DVec2::new(x as f64, y as f64) * cell;
                        let uv = p / (g.width as f64 * g.cell);
                        (self.slope(i + x, j + y), uv.as_vec2(), [255; 4])
                    };
                    let material = dress.sheets[4][k];
                    return mesh(at, n, corner, cell, view, 0.12, material, point);
                }
                let Some(part) = painted else {
                    // Colors at the corners need triangles of some size.
                    let point = |x: usize, y: usize| {
                        let p = corner + DVec2::new(x as f64, y as f64) * cell;
                        let n = self.slope(i + x, j + y);
                        let c = color(p, at(x, y), n, None, &dress.snow);
                        (n, Vec2::ZERO, bytes(c))
                    };
                    return mesh(at, n, corner, cell, view, 0.12, m.horizon, point);
                };
                let rows = &RANGE_ROWS[part];
                let size = Vec2::new(FRONT.range.width as f32, (rows.len() * BLOCK) as f32);
                let from = Vec2::new(i as f32, (j - rows.start * BLOCK) as f32);
                let point = |x: usize, y: usize| {
                    let uv = (from + Vec2::new(x as f32, y as f32)) / size;
                    (Vec3::Z, uv, [255; 4])
                };
                let material = dress.sheets[3][part];
                mesh(at, n, corner, cell, view, f64::MAX, material, point)
            };
            let inner: Vec<TileId> = (0..BLOCK_TILES * BLOCK_TILES)
                .map(|t| TileId {
                    x: id.x + t % BLOCK_TILES,
                    y: id.y + t / BLOCK_TILES,
                })
                .collect();
            if !inner.iter().any(|&t| taken(t) || exact.contains(&t)) {
                return vec![patch(i, j, BLOCK, view)];
            }
            let step = BLOCK / BLOCK_TILES as usize;
            let left = inner.iter().filter(|&&t| !taken(t));
            left.map(|t| {
                let (x, y) = ((t.x - id.x) as usize, (t.y - id.y) as usize);
                let view = if exact.contains(t) { &close } else { view };
                patch(i + x * step, j + y * step, step, view)
            })
            .collect()
        };
        let blocks = (0..columns * rows).into_par_iter();
        blocks.flat_map_iter(block).collect()
    }

    /// Height of the land, to a few meters.
    pub fn ground(&self, p: DVec2) -> f32 {
        let near = |g: &Grid<f32>| {
            let q = (p - g.corner) / g.cell;
            let inside = q.cmpge(DVec2::ZERO).all()
                && q.x < g.width as f64 - 1.0
                && q.y < g.height as f64 - 1.0;
            inside.then(|| g.at(q.x.round() as i64, q.y.round() as i64))
        };
        let sheets = near(&FRONT.front.heights).or_else(|| near(&FRONT.valley.heights));
        sheets.unwrap_or_else(|| {
            let h = &*self.horizon;
            let q = (p - DVec2::from(h.origin)) / f64::from(h.cell);
            let top = DVec2::new(f64::from(h.width) - 1.0, f64::from(h.height) - 1.0);
            let q = q.round().clamp(DVec2::ZERO, top);
            h.elevation[q.y as usize * h.width as usize + q.x as usize]
        })
    }

    /// Height of the land at full detail, where no sheet covers it.
    pub fn land(&self, p: DVec2) -> f32 {
        let h = &*self.horizon;
        let (width, cell) = (h.width as usize, f64::from(h.cell));
        let top = DVec2::new(f64::from(h.width), f64::from(h.height)) - 2.0;
        let q = (p - DVec2::from(h.origin)) / cell;
        let low = q.floor().clamp(DVec2::ZERO, top);
        let f = (q - low).as_vec2();
        let first = low.y as usize * width + low.x as usize;
        let [a, b, c, d] = [0, 1, width, width + 1].map(|k| h.elevation[first + k]);
        // The smallest triangles of `mesh` meet at every second corner.
        let square = (p / cell).floor();
        if (square.x + square.y).rem_euclid(2.0) < 0.5 {
            let (side, rest) = if f.x > f.y {
                (b, f.x - f.y)
            } else {
                (c, f.y - f.x)
            };
            a + (side - a) * rest + (d - a) * f.min_element()
        } else if f.x + f.y < 1.0 {
            a + (b - a) * f.x + (c - a) * f.y
        } else {
            d + (c - d) * (1.0 - f.x) + (b - d) * (1.0 - f.y)
        }
    }

    /// Trees that the camera can see, first those on ridges and at the edges of
    /// rock, and then a share of the rest which falls with the distance.
    fn trees(
        &self,
        shown: &[TileId],
        view: &View<'_>,
        dress: &Dress,
        most: usize,
        m: &GroundMaterials,
    ) -> Piece {
        const PITCH: i64 = 8;
        let eye = view
            .middle
            .extend(f64::from(self.ground(view.middle)) + 12.0);
        let covered = |p: DVec2, c: &Grid<u8>| {
            let q = (p - c.corner) / c.cell;
            c.at(q.x as i64, q.y as i64) == FOREST
        };
        let stand = |id: &TileId| -> Vec<(f32, DVec3)> {
            let o = id.origin();
            if (o + TILE_SIZE / 2.0).distance(view.middle) > TREES {
                return Vec::new();
            }
            let sheets = [&FRONT.slabs, &FRONT.front, &FRONT.valley];
            let Some(sheet) = sheets.into_iter().find(|s| s.find(*id).is_some()) else {
                return Vec::new();
            };
            let side = TILE_SIZE as i64 / PITCH;
            let mut out = Vec::new();
            for k in 0..side * side {
                let (x, y) = (o.x as i64 + k % side * PITCH, o.y as i64 + k / side * PITCH);
                let shift = DVec2::new(unit(x, y, 81).into(), unit(x, y, 82).into());
                let p = DVec2::new(x as f64, y as f64) + shift * PITCH as f64;
                if !covered(p, &sheet.cover) {
                    continue;
                }
                let z = f64::from(self.ground(p));
                let d = p.distance(view.middle);
                let toward = (view.middle - p) / d;
                let rise = (eye.z - z - 9.0) / d;
                let hidden = [30.0, 60.0, 110.0, 180.0, 280.0, 420.0, 620.0, 900.0, 1300.0]
                    .into_iter()
                    .chain([1900.0, 2800.0, 4100.0, 6000.0])
                    .take_while(|s| *s < d * 0.95)
                    .any(|s| f64::from(self.ground(p + toward * s)) > z + 9.0 + rise * s);
                if hidden {
                    continue;
                }
                let behind = f64::from(self.ground(p - toward * 70.0));
                let edge = behind < z - (eye.z - z) / d * 70.0 - 6.0;
                let share = (1500.0 / d).powi(2).min(1.0) as f32;
                let rank = if edge { 1.0 } else { 0.0 } + share / unit(x, y, 83).max(1e-3);
                out.push((rank, p.extend(z)));
            }
            out
        };
        let mut all: Vec<(f32, DVec3)> = shown.par_iter().flat_map_iter(stand).collect();
        if all.len() > most {
            all.select_nth_unstable_by(most, |a, b| b.0.total_cmp(&a.0));
            all.truncate(most);
        }
        let mut out = Piece {
            material: Some(m.horizon),
            ..Piece::default()
        };
        for (_, p) in all {
            let (x, y) = (p.x as i64, p.y as i64);
            let d = p.truncate().distance(view.middle);
            let tall = 8.0 + 7.0 * unit(x, y, 84);
            // Far away, one tree stands for a group.
            let wide = tall * (0.22 + 0.16 * (d / 5000.0).min(1.0) as f32);
            let foot = view.place(p.truncate(), p.z as f32 - 2.0);
            let c = crown(unit(x, y, 85), p.z as f32, &dress.snow);
            let turn = unit(x, y, 86) * std::f32::consts::TAU;
            // Height and width of rings around the crown.  Pines taper from
            // the ground, and leafy crowns bulge.
            let rings: &[(f32, f32)] = match (p.z < 1770.0, d < 2500.0) {
                (false, _) => &[(0.0, 1.0)],
                (true, false) => &[(0.0, 0.4), (0.55, 1.7)],
                (true, true) => &[(0.1, 0.7), (0.35, 1.8), (0.75, 1.4)],
            };
            let sides = match d {
                ..2500.0 => 6,
                ..5500.0 => 4,
                _ => 3,
            };
            let first = out.points.len() as u32;
            for (j, &(up, out_by)) in rings.iter().enumerate() {
                for k in 0..sides {
                    let around = k as f32 / sides as f32 * std::f32::consts::TAU;
                    let r = Vec2::from_angle(turn + around);
                    // Limbs of uneven length roughen the outline.
                    let limb = unit(x + i64::from(k), y + j as i64, 87);
                    let out_by = out_by * (0.65 + 0.6 * limb);
                    let n = (r * 0.85).extend(up.max(0.3)).normalize();
                    let at = foot + (r * wide * out_by).extend(tall * up);
                    let shade = (0.6 + 0.5 * up.max(0.4)) * (0.75 + 0.4 * limb);
                    out.points.push((at, n, Vec2::ZERO, bytes(c * shade)));
                }
            }
            let top = out.points.len() as u32;
            let peak = foot + Vec3::Z * (tall + 2.0);
            out.points
                .push((peak, Vec3::Z, Vec2::ZERO, bytes(c * 1.12)));
            for k in 0..sides {
                let next = (k + 1) % sides;
                for low in (first..top - sides).step_by(sides as usize) {
                    let q = [low + k, low + next, low + sides + next, low + sides + k];
                    out.indices.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
                }
                out.indices
                    .extend([top - sides + k, top - sides + next, top]);
            }
        }
        out
    }
}

struct View<'a> {
    /// Center of the camera's tile, and of the mesh.
    middle: DVec2,
    /// Meters of error per meter of distance.
    coarseness: f64,
    /// Without, everything counts as seen.
    sight: Option<&'a Sight>,
}

impl View<'_> {
    fn place(&self, p: DVec2, z: f32) -> Vec3 {
        let o = p - self.middle;
        let drop = o.length_squared() / (2.0 * EARTH);
        Vec3::new(o.x as f32, o.y as f32, z - drop as f32)
    }
}

/// One tile of a sheet.
fn tile(
    s: &Sheet,
    [i, j]: [usize; 2],
    rows: &[Range<usize>],
    materials: &[MaterialId],
    view: &View<'_>,
) -> Piece {
    let n = s.per_tile();
    let (h, (x0, y0)) = (&s.heights, (i * n, j * n));
    let part = rows.iter().position(|r| r.contains(&j)).expect("image");
    let size = Vec2::new((s.tiles[0] * n) as f32, (rows[part].len() * n) as f32);
    let from = Vec2::new(x0 as f32, (y0 - rows[part].start * n) as f32);
    let corner = h.corner + DVec2::new(x0 as f64, y0 as f64) * h.cell;
    mesh(
        |x, y| h.values[(y0 + y) * h.width + x0 + x],
        n,
        corner,
        h.cell,
        view,
        f64::MAX,
        materials[part],
        |x, y| {
            let uv = (from + Vec2::new(x as f32, y as f32)) / size;
            (Vec3::Z, uv, [255; 4])
        },
    )
}

/// The land between the samples of the sheets, in cells of `cell` meters.
fn relief(cell: f64) -> Grid<[f32; 2]> {
    let sheets = [&FRONT.slabs, &FRONT.front, &FRONT.valley];
    let ids = || {
        [&FRONT.front, &FRONT.valley]
            .into_iter()
            .flat_map(Sheet::ids)
    };
    let low = ids().fold(DVec2::MAX, |a, id| a.min(id.origin()));
    let high = ids().fold(DVec2::MIN, |a, id| a.max(id.origin() + TILE_SIZE));
    let [width, height] = ((high - low) / cell).to_array().map(|n| n as usize);
    let square = |k: usize| {
        let from = low + DVec2::new((k % width) as f64, (k / width) as f64) * cell;
        let id = TileId::containing(from + 1.0);
        let Some(s) = sheets.iter().find(|s| s.find(id).is_some()) else {
            return [f32::NAN; 2];
        };
        let h = &s.heights;
        let steps = (cell / h.cell).ceil() as i64;
        let first = ((from - h.corner) / h.cell).floor().as_i64vec2();
        let near = (0..=steps).flat_map(|y| (0..=steps).map(move |x| (x, y)));
        let z = near.map(|(x, y)| h.at(first.x + x, first.y + y));
        z.filter(|z| *z != 0.0)
            .fold([f32::NAN; 2], |a, z| [a[0].min(z), a[1].max(z)])
    };
    Grid {
        corner: low,
        cell,
        width,
        height,
        values: (0..width * height).into_par_iter().map(square).collect(),
    }
}

/// Square of `n` cells as right triangles, split until the error is out of
/// sight, with a curtain around the edge that hides cracks.  `n` is a power of
/// 2.  Triangles also split until the legs are below `spread` of the distance.
/// Leaves out triangles which nobody sees.
#[allow(clippy::too_many_arguments)]
fn mesh(
    z: impl Fn(usize, usize) -> f32,
    n: usize,
    corner: DVec2,
    cell: f64,
    view: &View<'_>,
    spread: f64,
    material: MaterialId,
    point: impl Fn(usize, usize) -> (Vec3, Vec2, [u8; 4]),
) -> Piece {
    let far = corner + n as f64 * cell;
    let away = (view.middle.clamp(corner, far) - view.middle).length();
    let error = ((away * view.coarseness) as f32).max(0.4);
    let legs = ((away * spread).max(256.0) / cell).min(n as f64) as usize;
    let side = n + 1;
    let place = |[x, y]: [usize; 2]| corner + DVec2::new(x as f64, y as f64) * cell;
    let seen: Vec<bool> = (0..side * side)
        .map(|k| {
            view.sight
                .is_none_or(|s| s.sees(place([k % side, k / side])))
        })
        .collect();
    let mut out = Piece {
        material: Some(material),
        ..Piece::default()
    };
    if !seen.contains(&true) {
        return out;
    }
    let seen = |[x, y]: [usize; 2]| seen[y * side + x];
    let errors = errors(&z, &seen, n);
    let mut index = vec![u32::MAX; side * side];
    let drop = 6.0 + 3.0 * error;
    let mut waiting = vec![[[0, 0], [n, n], [n, 0]], [[n, n], [0, 0], [0, n]]];
    while let Some([a, b, c]) = waiting.pop() {
        let mid = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
        let leg = a[0].abs_diff(c[0]) + a[1].abs_diff(c[1]);
        let miss = errors[mid[1] * side + mid[0]];
        if leg > 1 && miss < 0.0 || leg == 1 && ![a, b, c].into_iter().any(seen) {
            continue;
        }
        if leg > 1 && (miss > error || leg > legs) {
            waiting.push([c, a, mid]);
            waiting.push([b, c, mid]);
            continue;
        }
        let corners = [a, c, b];
        let ids = corners.map(|[x, y]| {
            let k = &mut index[y * side + x];
            if *k == u32::MAX {
                *k = out.points.len() as u32;
                let (normal, uv, color) = point(x, y);
                let at = view.place(place([x, y]), z(x, y));
                out.points.push((at, normal, uv, color));
            }
            *k
        });
        out.indices.extend(ids);
        for k in 0..3 {
            let (p, q) = (corners[k], corners[(k + 1) % 3]);
            let border = (0..2).any(|d| p[d] == q[d] && (p[d] == 0 || p[d] == n));
            if border {
                let (i, j) = (ids[k], ids[(k + 1) % 3]);
                let low = [i, j].map(|v| {
                    let mut v = out.points[v as usize];
                    v.0.z -= drop;
                    out.points.push(v);
                    out.points.len() as u32 - 1
                });
                out.indices.extend([low[0], low[1], j, low[0], j, i]);
            }
        }
    }
    out
}

/// For the middle of each triangle's long side, how far the land lies from the
/// side, there or in any smaller triangle inside, counting only triangles which
/// hold a point in sight.  Negative without any such point.
fn errors(
    z: &impl Fn(usize, usize) -> f32,
    seen: &impl Fn([usize; 2]) -> bool,
    n: usize,
) -> Vec<f32> {
    let side = n + 1;
    let mut out = vec![-1f32; side * side];
    let count = 2 * n * n - 2;
    let parents = count - n * n;
    // Smallest first.  The bits of the number tell the way down to a triangle.
    for t in (0..count).rev() {
        let mut id = t + 2;
        let (mut a, mut b, mut c) = if id & 1 == 1 {
            ([0, 0], [n, n], [n, 0])
        } else {
            ([n, n], [0, 0], [0, n])
        };
        loop {
            id >>= 1;
            if id <= 1 {
                break;
            }
            let mid = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
            (a, b, c) = if id & 1 == 1 {
                (c, a, mid)
            } else {
                (b, c, mid)
            };
        }
        let mid = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
        let k = mid[1] * side + mid[0];
        let line = (z(a[0], a[1]) + z(b[0], b[1])) / 2.0;
        let inside = if t < parents {
            let inner = |p: [usize; 2]| out[(p[1] + c[1]) / 2 * side + (p[0] + c[0]) / 2];
            inner(a).max(inner(b))
        } else {
            -1.0
        };
        if inside >= 0.0 || [a, b, c, mid].into_iter().any(seen) {
            let miss = (line - z(mid[0], mid[1])).abs();
            out[k] = out[k].max(miss).max(inside);
        }
    }
    out
}

/// Image of `size` texels, averaged over squares of `n`.
fn paint(n: usize, size: [usize; 2], texel: impl Fn(usize, usize) -> [u8; 4] + Sync) -> Image {
    let [w, h] = size.map(|s| s / n);
    let mut rgba = vec![0u8; w * h * 4];
    rgba.par_chunks_mut(w * 4).enumerate().for_each(|(j, row)| {
        for (i, t) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let mut sum = [0; 4];
            for k in 0..n * n {
                let c = texel(i * n + k % n, j * n + k / n);
                (0..4).for_each(|b| sum[b] += usize::from(c[b]));
            }
            *t = sum.map(|v| (v / (n * n)) as u8);
        }
    });
    Image {
        width: w as u32,
        height: h as u32,
        rgba,
    }
}

fn bytes(c: Vec3) -> [u8; 4] {
    let c = (c.clamp(Vec3::ZERO, Vec3::ONE) * 255.0).round();
    [c.x as u8, c.y as u8, c.z as u8, 255]
}

/// A normal as an image holds one, leaning up to half of `lean` at random.
fn direction(n: Vec3, lean: f32, i: usize, j: usize) -> [u8; 4] {
    let (i, j) = (i as i64, j as i64);
    let tilt = Vec3::new(unit(i, j, 87) - 0.5, unit(i, j, 88) - 0.5, 0.0);
    bytes((n + tilt * lean).normalize() * 0.5 + 0.5)
}

/// Share of forest within `r` cells.
fn density(c: &Grid<u8>, r: usize) -> Vec<f32> {
    let (w, h) = (c.width, c.height);
    // Sums along rows, and then along columns.
    let mut rows = vec![0f32; w * h];
    rows.par_chunks_mut(w).enumerate().for_each(|(j, row)| {
        let tree = |i: usize| f32::from(u8::from(c.values[j * w + i] == FOREST));
        let mut sum: f32 = (0..r).map(tree).sum();
        for (i, v) in row.iter_mut().enumerate() {
            if i + r < w {
                sum += tree(i + r);
            }
            if i > r {
                sum -= tree(i - r - 1);
            }
            *v = sum / (2 * r + 1) as f32;
        }
    });
    let mut out = vec![0f32; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(j, line)| {
        let around = j.saturating_sub(r)..(j + r + 1).min(h);
        let count = around.len() as f32;
        for k in around {
            for (v, s) in line.iter_mut().zip(&rows[k * w..]) {
                *v += s / count;
            }
        }
    });
    out
}

fn hex(c: u32) -> Vec3 {
    Vec3::new(
        (c >> 16 & 255) as f32,
        (c >> 8 & 255) as f32,
        (c & 255) as f32,
    ) / 255.0
}

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    ((x - a) / (b - a)).clamp(0.0, 1.0)
}

/// The middle of the University of Colorado, in the world.
const CAMPUS: DVec2 = DVec2::new(-23_050.0, 28_350.0);

const SNOW: Vec3 = Vec3::new(0.93, 0.945, 0.97);

/// Crown of a tree at elevation `z`: ponderosa and fir on the mountains, and
/// mostly leafy trees in town, bare in winter.  `k` in 0..1 picks a tree.  Snow
/// stays on boughs for a day at most, so the forest looks dark over white ground.
fn crown(k: f32, z: f32, snow: &SnowLine) -> Vec3 {
    let hold = snow.fresh * (0.12 + 0.2 * ramp(0.6, 0.9, snow.fresh)) * (0.6 + 0.8 * k);
    let needles = hex(0x141c18).lerp(hex(0x283323), k);
    let leafy = (1.0 - ramp(1740.0, 1800.0, z)) * ramp(0.15, 0.3, k);
    let leaves = hex(0x1d2917).lerp(hex(0x384626), k);
    let twigs = hex(0x38322c).lerp(hex(0x544c43), k);
    let town = leaves.lerp(twigs, ramp(0.8, 0.98, snow.straw));
    needles.lerp(town, leafy).lerp(SNOW, hold.min(0.9))
}

/// Color of a cell of the front, in sRGB.  `crowns` is the share of forest
/// around.
fn near_color(s: &Sheet, crowns: f32, i: usize, j: usize, snow: &SnowLine) -> [u8; 4] {
    let c = &s.cover;
    let kind = c.at(i as i64, j as i64);
    let p = c.corner + DVec2::new(i as f64 + 0.5, j as f64 + 0.5) * c.cell;
    let n = s.normal(i, j);
    let k = c.cell / s.heights.cell;
    let (x, y) = ((i as f64 * k) as i64, (j as f64 * k) as i64);
    let z = s.heights.at(x, y);
    let grain = unit(i as i64, j as i64, 95);
    let patch = value(p, 70.0, 94);
    let wide = value(p, 700.0, 93);
    let closed = ramp(0.06, 0.38, crowns);
    let land = match kind {
        FOREST => crown(
            grain * 0.7 + patch * 0.3,
            z,
            &SnowLine {
                fresh: 0.0,
                ..*snow
            },
        ),
        ROCK => {
            // Water leaves dark streaks down the dip, which falls to the east.
            let streak = value(DVec2::new(p.x / 9.0, p.y), 7.0, 96);
            let k = 0.6 * streak + 0.25 * patch + 0.15 * grain;
            hex(0x4a4540).lerp(hex(0x877c71), k)
        }
        // Red tile covers the roofs of the University of Colorado.
        BUILT if grain > 0.45 && p.distance(CAMPUS) < 750.0 => hex(0x8a5a48),
        BUILT => hex(0x5c6352).lerp(hex(0xa39e94), grain * 0.8),
        _ => {
            let green = hex(0x4c5230).lerp(hex(0x67613f), 0.6 * patch + 0.4 * wide);
            let straw = hex(0x6d5f41).lerp(hex(0x80704f), 0.6 * patch + 0.4 * wide);
            let open = green.lerp(straw, (snow.straw + 0.3 * (wide - 0.5)).clamp(0.0, 1.0));
            // Trees hide the ground between from anyone below.
            open.lerp(hex(0x20291c), closed * 0.92)
        }
    };
    // Gullies between the slabs see less of the sky.
    let r = (24.0 / s.heights.cell) as i64;
    let around = [(r, 0), (-r, 0), (0, r), (0, -r)].map(|(a, b)| s.heights.at(x + a, y + b));
    let hollow = around.iter().sum::<f32>() / 4.0 - z;
    let land = if around.contains(&0.0) {
        land
    } else {
        land * (1.0 - 0.38 * ramp(0.0, 9.0, hollow))
    };
    let line = snow.elevation - 420.0 * n.y + 420.0 * (0.5 * patch + 0.5 * wide - 0.5);
    let old = ramp(line - 60.0, line + 260.0, z);
    // Thin snow leaves tufts and slopes to the sun bare.
    let fresh = ramp(0.04, 0.42, snow.fresh + 0.25 * (patch - 0.5) + 0.2 * n.y)
        * f32::from(snow.fresh > 0.0);
    let white = old.max(fresh);
    let cover = match kind {
        FOREST => return bytes(land.lerp(crown(grain, z, snow), ramp(0.0, 0.1, white))),
        // Snow stays on ledges and gentle faces.
        ROCK => {
            white * (0.1 + 0.75 * ramp(0.62, 0.9, n.z) * ramp(0.3, 0.6, patch * 0.5 + grain * 0.5))
        }
        BUILT => white * (0.7 - 0.4 * closed),
        _ => white * (1.0 - 0.8 * closed),
    };
    bytes(land.lerp(SNOW, cover))
}

/// Luminance of 8 m with a lamp inside, seen from afar, in cd/m^2.
const LAMPLIGHT: [f32; 3] = [1.6, 1.2, 0.75];

/// Variants of each color of the city.
const GRAINS: usize = 16;

/// Kind of a cell which holds a road cut into a slope, after those of `metro`.
const BANK: u8 = metro::KINDS as u8;

/// Colors of what covers the metro area, in sRGB, as seen from far above.  From
/// a camera in the air, trees take the colors of those near by, and walls show.
fn city_colors(snow: &SnowLine, high: bool) -> [[[u8; 3]; GRAINS]; metro::KINDS + 1] {
    // Lawns fade after the leaves, and turn green again in April.
    let winter = ramp(3300.0, 2900.0, snow.elevation);
    let grass = PRAIRIE[0].lerp(PRAIRIE[1], snow.straw);
    let color = |kind: u8, k: f32| {
        let turf = hex(0x51613a).lerp(hex(0x67754a), k);
        let turf = turf.lerp(hex(0x7d7355), 0.75 * winter);
        let (land, hold) = match kind {
            metro::TURF => (turf, 1.0),
            // Yards show between the crowns.
            metro::TREES if high && k > 0.15 => {
                let (leaves, share) = Species::leaves((k * 15.0) as usize, snow.day);
                let [r, g, b, _] = leaves.map(|c| f32::from(c) / 255.0);
                // Leaves shade each other, and bare twigs hide less of a yard.
                let leaves = Vec3::new(r, g, b) * 0.8;
                let twigs = hex(0x5e554b).lerp(turf, 0.2);
                (twigs.lerp(leaves.lerp(turf, 0.15), share), 0.25)
            }
            metro::TREES => (crown(k, 1600.0, snow).lerp(turf, 0.25), 0.25),
            metro::SOIL => (hex(0x85775f).lerp(hex(0xa09077), k), 1.0),
            metro::WATER => (hex(0x34434b), 0.0),
            metro::CROPS => (hex(0x6b6a42).lerp(hex(0x8a7c58), snow.straw), 1.0),
            metro::BRUSH => (grass * (0.72 + 0.16 * k), 0.8),
            BANK => ((grass * 0.8).lerp(hex(0x85775f), 0.3), 0.8),
            // Plows and tires clear the streets.
            metro::ASPHALT => (hex(0x5c5c5a).lerp(hex(0x72716e), k), 0.3),
            metro::CONCRETE => (hex(0x8c8982).lerp(hex(0xa6a29a), k), 0.3),
            // Walls stay dark below the snow.
            metro::DARK_ROOF => (hex(0x4b4744).lerp(hex(0x69635d), k), 0.55),
            metro::ROOF => (hex(0x79736b).lerp(hex(0x928b81), k), 0.55),
            metro::PALE_ROOF => (hex(0xb7b3ab).lerp(hex(0xd1cec7), k), 0.55),
            _ => (grass * (1.0 - 0.14 * k), 1.0),
        };
        let land = if high && (metro::DARK_ROOF..BANK).contains(&kind) {
            const WALLS: [u32; 4] = [0x7a4c3c, 0x9c8769, 0x8f8b84, 0x6f6257];
            land.lerp(hex(WALLS[(k * 15.0) as usize % 4]), 0.5)
        } else {
            land
        };
        let fresh = ramp(0.04, 0.42, snow.fresh + 0.25 * (k - 0.5));
        let white = if snow.fresh > 0.0 { fresh * hold } else { 0.0 };
        let [r, g, b, _] = bytes(land.lerp(SNOW, white));
        [r, g, b]
    };
    std::array::from_fn(|kind| {
        std::array::from_fn(|k| color(kind as u8, k as f32 / (GRAINS - 1) as f32))
    })
}

/// What a cell shows from a low angle, where crowns and roofs hide much of the
/// ground around them.
fn standing(g: &Grid<u8>, i: i64, j: i64) -> u8 {
    let stands = |kind| kind == metro::TREES || kind >= metro::DARK_ROOF;
    let kind = g.at(i, j) & 15;
    if stands(kind) || kind == metro::WATER {
        return kind;
    }
    let reach = |salt| (unit(i, j, salt) * 7.0) as i64 - 3;
    let around = |k| g.at(i + reach(k), j + reach(k + 1)) & 15;
    let found = [98, 100, 102].map(around);
    // Below a road across a slope, the bank and the brush hide the pavement.
    if [metro::ASPHALT, metro::CONCRETE].contains(&kind) {
        const RING: [(i64, i64); 8] = [
            (3, 0),
            (2, 2),
            (0, 3),
            (-2, 2),
            (-3, 0),
            (-2, -2),
            (0, -3),
            (2, -2),
        ];
        let brush = |&&(x, y): &&(i64, i64)| g.at(i + x, j + y) & 15 == metro::BRUSH;
        if RING.iter().filter(brush).count() >= 5 {
            return BANK;
        }
    }
    found.into_iter().find(|&k| stands(k)).unwrap_or(kind)
}

/// Adds the light of lamps, by the kinds of roads.
fn lit(mut squares: Vec<Grid<u8>>, roads: &RoadGraph) -> Vec<Grid<u8>> {
    /// Cells across a block in which roofs count.
    const YARD: usize = 8;
    squares.par_iter_mut().for_each(|g| {
        let across = g.width / YARD;
        let mut roofs = vec![0u16; across * g.height / YARD];
        for (k, _) in (g.values.iter().enumerate()).filter(|(_, v)| **v >= metro::DARK_ROOF) {
            roofs[k / g.width / YARD * across + k % g.width / YARD] += 1;
        }
        // Mountain and prairie roads are dark.  Main roads stay lit past parks.
        let settled = |at: DVec2, class: RoadClass| {
            let reach = match class {
                RoadClass::Motorway => return true,
                RoadClass::Trunk | RoadClass::Primary | RoadClass::Secondary => 2,
                _ => 1,
            };
            let mid = ((at - g.corner) / (g.cell * YARD as f64))
                .floor()
                .as_ivec2();
            let around = |v: i32, n: usize| {
                (v - reach).clamp(0, n as i32) as usize..(v + reach + 1).clamp(0, n as i32) as usize
            };
            let rows = around(mid.y, roofs.len() / across);
            let found = rows.flat_map(|j| &roofs[j * across..][around(mid.x, across)]);
            i32::from(found.sum::<u16>()) >= 8 * reach
        };
        let mut light = vec![0f32; g.values.len()];
        let size = DVec2::new(g.width as f64, g.height as f64) * g.cell;
        let near = |e: &&RoadEdge| {
            e.points.iter().any(|&[x, y, _]| {
                let p = DVec2::new(x.into(), y.into()) - g.corner;
                p.cmpge(DVec2::ZERO).all() && p.cmplt(size).all()
            })
        };
        let lamps = |e| lamps(e).into_iter().filter(move |l| settled(l.0, e.class));
        for (at, bright) in roads.edges.iter().filter(near).flat_map(lamps) {
            let q = (at - g.corner) / g.cell - 0.5;
            let low = q.floor();
            let f = (q - low).as_vec2();
            // The share of the light in each of the four cells around.
            for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (i, j) = (low.x as i64 + x, low.y as i64 + y);
                if (0..g.width as i64).contains(&i) && (0..g.height as i64).contains(&j) {
                    let part = [1.0 - f.x, f.x][x as usize] * [1.0 - f.y, f.y][y as usize];
                    light[j as usize * g.width + i as usize] += bright * part;
                }
            }
        }
        for (v, l) in g.values.iter_mut().zip(light) {
            *v |= ((l * 15.0).round().min(15.0) as u8) << 4;
        }
    });
    squares
}

/// Lamps along a road, and the pavement between, with 1 for the brightest.
fn lamps(e: &RoadEdge) -> Vec<(DVec2, f32)> {
    /// Meters between two points on the pavement.
    const STEP: f64 = 8.0;
    // Steps between lamps, the light of a lamp, and that of the pavement.
    let (apart, lamp, pavement) = match e.class {
        RoadClass::Motorway | RoadClass::Trunk => (8, 1.2, 0.12),
        RoadClass::Primary | RoadClass::Secondary => (6, 1.2, 0.17),
        RoadClass::Tertiary => (8, 0.9, 0.12),
        RoadClass::ParkingAisle => (5, 0.6, 0.25),
        RoadClass::Residential => (10, 0.6, 0.06),
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    if e.tunnel {
        return out;
    }
    let mut next = STEP / 2.0;
    for p in e.points.windows(2) {
        let [a, b] = [p[0], p[1]].map(|[x, y, _]| DVec2::new(x.into(), y.into()));
        let length = a.distance(b);
        while next < length {
            let burns = out.len() % apart == apart / 2;
            let light = pavement + if burns { lamp } else { 0.0 };
            out.push((a.lerp(b, next / length), light));
            next += STEP;
        }
        next -= length;
    }
    out
}

/// Dry grass on the plains, green and as straw.
const PRAIRIE: [Vec3; 2] = [Vec3::new(0.29, 0.31, 0.19), Vec3::new(0.41, 0.37, 0.26)];

/// Land cover by elevation and slope, in sRGB.  `kind` is the surveyed cover.
fn color(p: DVec2, z: f32, n: Vec3, kind: Option<u8>, snow: &SnowLine) -> Vec3 {
    let wide = value(p, 5200.0, 90);
    let fine = value(p, 900.0, 91);
    let patchy = 0.6 * wide + 0.4 * fine;
    let grass = PRAIRIE[0].lerp(PRAIRIE[1], snow.straw);
    let prairie = grass.lerp(grass * 0.86, patchy);
    // Roofs, streets, and trees of the metro area, seen from afar.
    let city = Vec3::new(0.36, 0.38, 0.33).lerp(Vec3::new(0.47, 0.46, 0.43), fine);
    let town = ramp(
        27_000.0,
        14_000.0,
        p.length() as f32 + 9000.0 * (wide - 0.5),
    ) * (1.0 - ramp(1780.0, 1850.0, z));
    let town = match kind {
        Some(BUILT) => 1.0,
        _ => town,
    };
    let prairie = prairie.lerp(city, town);
    // Brush, stumps, and rock among the grass of the foothills.
    let prairie = prairie.lerp(Vec3::new(0.30, 0.28, 0.21), ramp(1800.0, 2100.0, z) * 0.75);
    let forest = Vec3::new(0.10, 0.14, 0.11).lerp(Vec3::new(0.16, 0.20, 0.14), fine);
    let tundra = Vec3::new(0.45, 0.42, 0.36);
    let rock = Vec3::new(0.44, 0.41, 0.39);
    let north = n.y;
    let trees = match kind {
        Some(FOREST) => 0.92,
        Some(ROCK) => 0.0,
        Some(BUILT) => 0.35,
        // Shrubs dot the dry foothills, and groves the meadows higher up.
        Some(_) => (0.1 + 0.35 * ramp(2250.0, 2700.0, z)) * (1.0 - ramp(3250.0, 3450.0, z)),
        // Ponderosa starts at the foothills, thicker on slopes that face north.
        None => {
            ramp(1780.0, 2150.0, z + 500.0 * north + 260.0 * (patchy - 0.5))
                * (1.0 - ramp(3380.0, 3560.0, z + 200.0 * (fine - 0.5)))
                * (0.72 + 0.5 * (fine - 0.3)).clamp(0.0, 1.0)
        }
    };
    let high = ramp(3300.0, 3550.0, z);
    let steep = match kind {
        Some(ROCK) => 1.0,
        _ => ramp(0.87, 0.72, n.z),
    };
    let bare = prairie.lerp(tundra, high).lerp(rock, steep);
    let land = bare.lerp(forest, trees * (1.0 - 0.6 * ramp(0.87, 0.72, n.z)));
    let line = snow.elevation - 420.0 * north + 420.0 * (patchy - 0.5);
    let old = ramp(line - 120.0, line + 380.0, z) * (1.0 - 0.55 * ramp(0.75, 0.55, n.z));
    let fresh = ramp(0.04, 0.5, snow.fresh);
    let white = old.max(fresh * (1.0 - 0.3 * steep));
    // Snow slides off the trees, and shows between them.
    let cover = white * (1.0 - trees * (0.85 - 0.2 * ramp(0.6, 0.9, snow.fresh)));
    land.lerp(SNOW, cover)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_metro_area_lies_where_blocks_of_land_do() {
        let block = f64::from(BLOCK_TILES) * TILE_SIZE;
        let squares = front::metro();
        for g in &squares {
            assert_eq!(g.corner % block, DVec2::ZERO);
            assert_eq!(g.width as f64 * g.cell % block, 0.0);
        }
        // Sloan's Lake.
        let water = squares.iter().any(|g| {
            let q = (DVec2::new(-4000.0, -500.0) - g.corner) / g.cell;
            q.min_element() >= 0.0
                && q.max_element() < g.width as f64
                && g.at(q.x as i64, q.y as i64) == metro::WATER
        });
        assert!(water);
    }

    #[test]
    fn triangles_cover_a_square_and_follow_a_spike() {
        let spike = |x: usize, y: usize| if (x, y) == (5, 9) { 40.0 } else { 0.0 };
        let view = View {
            middle: DVec2::ZERO,
            coarseness: 0.0,
            sight: None,
        };
        let flat = |_, _| (Vec3::Z, Vec2::ZERO, [255; 4]);
        let m = MaterialId(0);
        let piece = mesh(spike, 16, DVec2::ZERO, 10.0, &view, f64::MAX, m, flat);
        let area: f32 = piece
            .indices
            .chunks(3)
            .map(|t| {
                let [a, b, c] = [0, 1, 2].map(|k| piece.points[t[k] as usize].0.truncate());
                (b - a).perp_dot(c - a) / 2.0
            })
            .sum();
        assert!((area - 160.0 * 160.0).abs() < 1.0, "{area}");
        let top = piece.points.iter().map(|p| p.0.z).fold(0.0, f32::max);
        assert!((top - 40.0).abs() < 0.1);
        // Far from the spike, large triangles are enough.
        assert!(piece.points.len() < 200, "{}", piece.points.len());
    }
}
