//! Land beyond the loaded tiles, out to the Front Range.

use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::world::Horizon;
use rtd_render::{Lod, MeshData};

use crate::Placed;
use crate::noise::value;
use crate::paint::GroundMaterials;

/// Snow on the land in the distance.
#[derive(Clone, Copy, Debug)]
pub struct SnowLine {
    /// Meters above the sea where last season's snow lies; lower on slopes
    /// that face north.
    pub elevation: f32,
    /// 0..1: fresh snow on the plains, as after a storm.
    pub fresh: f32,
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
        let d = day as f32;
        let k = LINE.partition_point(|l| l.0 <= d).clamp(1, LINE.len() - 1);
        let (a, b) = (LINE[k - 1], LINE[k]);
        let t = ((d - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
        Self {
            elevation: a.1 + (b.1 - a.1) * t,
            fresh: 0.0,
        }
    }
}

/// Radius of the earth, enlarged for the light that air bends.
const EARTH: f64 = 7_430_000.0;
/// Rings of cells double in size outward.
const RINGS: usize = 6;
/// Cells from the center to the edge of a ring.
const REACH: i64 = 48;

/// Land around `center`, with a hole where the tiles within `tiles` of the
/// center are loaded.  Build again when the center moves.
pub fn build(
    h: &Horizon,
    center: TileId,
    tiles: u32,
    snow: &SnowLine,
    m: &GroundMaterials,
) -> Placed {
    let middle = center.origin() + TILE_SIZE / 2.0;
    let hole = (tiles as f64 + 0.5) * TILE_SIZE;
    let mut out = MeshData::new();
    // The first ring's cells are eighths of tiles, so the hole follows them.
    let cell = |ring: usize| TILE_SIZE / 4.0 * (1u64 << ring) as f64;
    let first = (0..RINGS)
        .find(|&r| cell(r) * REACH as f64 / 2.0 >= hole)
        .unwrap_or(RINGS - 1);
    let mut inner = hole;
    for ring in first..first + RINGS {
        let size = cell(ring);
        let outer = size * REACH as f64;
        let side = (2 * REACH + 1) as usize;
        let mut index = vec![u32::MAX; side * side];
        let mut at = |out: &mut MeshData, i: i64, j: i64| {
            let k = &mut index[(j + REACH) as usize * side + (i + REACH) as usize];
            if *k == u32::MAX {
                let o = DVec2::new(i as f64, j as f64) * size;
                *k = vertex(out, h, middle, o, size, hole, snow);
            }
            *k
        };
        let mut triangles = Vec::new();
        for j in -REACH..REACH {
            for i in -REACH..REACH {
                let mid = DVec2::new(i as f64 + 0.5, j as f64 + 0.5) * size;
                // Rings overlap by one cell, which hides the cracks.
                if mid.abs().max_element() < inner - size || !inside(h, middle + mid) {
                    continue;
                }
                let q = [
                    at(&mut out, i, j),
                    at(&mut out, i + 1, j),
                    at(&mut out, i + 1, j + 1),
                    at(&mut out, i, j + 1),
                ];
                triangles.extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
            }
        }
        out.triangles(m.horizon, &triangles);
        inner = outer;
    }
    Placed {
        lods: vec![Lod {
            mesh: out,
            screen_size: 0.0,
        }],
        origin: middle.extend(0.0),
        cast_shadows: false,
    }
}

fn inside(h: &Horizon, p: DVec2) -> bool {
    let q = (p - DVec2::from(h.origin)) / h.cell as f64;
    q.cmpge(DVec2::ZERO).all() && q.x < h.width as f64 - 1.0 && q.y < h.height as f64 - 1.0
}

/// Bilinear elevation, averaged over `size` meters.
fn elevation(h: &Horizon, p: DVec2, size: f64) -> f32 {
    let one = |p: DVec2| {
        let q = ((p - DVec2::from(h.origin)) / h.cell as f64).clamp(
            DVec2::ZERO,
            DVec2::new(h.width as f64 - 1.001, h.height as f64 - 1.001),
        );
        let (x, y, f) = (q.x as usize, q.y as usize, q.fract().as_vec2());
        let w = h.width as usize;
        let at = |x: usize, y: usize| h.elevation[y * w + x];
        let low = at(x, y) + (at(x + 1, y) - at(x, y)) * f.x;
        let high = at(x, y + 1) + (at(x + 1, y + 1) - at(x, y + 1)) * f.x;
        low + (high - low) * f.y
    };
    if size < 2.0 * h.cell as f64 {
        return one(p);
    }
    // Keep ridges: averages alone would flatten the skyline.
    let s = size / 4.0;
    let around = [(-s, -s), (s, -s), (-s, s), (s, s)].map(|(x, y)| one(p + DVec2::new(x, y)));
    let mean = around.iter().sum::<f32>() / 4.0;
    mean.max(one(p)) * 0.5 + around.into_iter().fold(mean, f32::max) * 0.5
}

fn vertex(
    out: &mut MeshData,
    h: &Horizon,
    middle: DVec2,
    o: DVec2,
    size: f64,
    hole: f64,
    snow: &SnowLine,
) -> u32 {
    let p = middle + o;
    let z = elevation(h, p, size);
    let d = size.max(h.cell as f64);
    let slope = |v: DVec2| elevation(h, p + v * d, size) - elevation(h, p - v * d, size);
    let n = Vec3::new(-slope(DVec2::X), -slope(DVec2::Y), 2.0 * d as f32).normalize();
    // Stay below the tiles' finer ground near the hole.
    let near = ((o.abs().max_element() - hole) / 1500.0).clamp(0.0, 1.0) as f32;
    let low = if near < 1.0 {
        (0..16)
            .map(|k| {
                let r = if k % 2 == 0 { d } else { 0.5 * d };
                p + DVec2::from_angle(k as f64 * std::f64::consts::FRAC_PI_8) * r
            })
            .map(|q| elevation(h, q, 0.0))
            .fold(z, f32::min)
            - 12.0
    } else {
        z
    };
    let drop = (o.length_squared() / (2.0 * EARTH)) as f32;
    let at = Vec3::new(o.x as f32, o.y as f32, low + (z - low) * near - drop);
    let k = out.vertex(at, n, Vec2::ZERO);
    let c = color(p, z, n, snow);
    out.colors[k as usize] = [c.x, c.y, c.z, 1.0].map(|v| (v * 255.0) as u8);
    k
}

/// Land cover by elevation and slope, in sRGB.
fn color(p: DVec2, z: f32, n: Vec3, snow: &SnowLine) -> Vec3 {
    let ramp = |a: f32, b: f32, x: f32| ((x - a) / (b - a)).clamp(0.0, 1.0);
    let wide = value(p, 5200.0, 90);
    let fine = value(p, 900.0, 91);
    let patchy = 0.6 * wide + 0.4 * fine;
    let prairie = Vec3::new(0.56, 0.50, 0.37).lerp(Vec3::new(0.47, 0.45, 0.33), patchy);
    // Roofs, streets, and trees of the metro area, seen from afar.
    let city = Vec3::new(0.36, 0.38, 0.33).lerp(Vec3::new(0.47, 0.46, 0.43), fine);
    let town = ramp(
        27_000.0,
        14_000.0,
        p.length() as f32 + 9000.0 * (wide - 0.5),
    ) * (1.0 - ramp(1780.0, 1850.0, z));
    let prairie = prairie.lerp(city, town);
    let forest = Vec3::new(0.19, 0.24, 0.19).lerp(Vec3::new(0.26, 0.29, 0.22), fine);
    let tundra = Vec3::new(0.45, 0.42, 0.36);
    let rock = Vec3::new(0.44, 0.41, 0.39);
    // Ponderosa starts at the foothills, thicker on slopes that face north.
    let north = n.y;
    let trees = ramp(1780.0, 2150.0, z + 500.0 * north + 260.0 * (patchy - 0.5))
        * (1.0 - ramp(3380.0, 3560.0, z + 200.0 * (fine - 0.5)))
        * (0.72 + 0.5 * (fine - 0.3)).clamp(0.0, 1.0);
    let high = ramp(3300.0, 3550.0, z);
    let steep = ramp(0.87, 0.72, n.z);
    let bare = prairie.lerp(tundra, high).lerp(rock, steep);
    let land = bare.lerp(forest, trees * (1.0 - 0.6 * steep));
    let line = snow.elevation - 420.0 * north + 420.0 * (patchy - 0.5);
    let old = ramp(line - 120.0, line + 380.0, z) * (1.0 - 0.55 * ramp(0.75, 0.55, n.z));
    let white = old.max(snow.fresh * (1.0 - 0.3 * steep));
    // Snow slides off the trees, and shows between them.
    let cover = white * (1.0 - 0.62 * trees);
    land.lerp(Vec3::new(0.93, 0.945, 0.97), cover)
}
