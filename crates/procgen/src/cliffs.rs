//! Bare, broken rock where the survey shows steep land.

use std::collections::HashSet;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo::TILE_SIZE;
use rtd_render::MeshData;
use rtd_world::surface::SurfaceBuilder;
use rtd_world::surface::ribbon::{street, xy};
use rustc_hash::FxHashMap;

use crate::kit::Color;
use crate::noise::value;
use crate::props::canyon;
use crate::{TileInput, fracture, rocks};

const CELLS: usize = 64;
const CELL: f32 = TILE_SIZE as f32 / CELLS as f32;
/// Meters from a road within which the surveyed shape is worth breaking up.
const SEEN: f32 = 90.0;
/// The shortest edge, in meters, of the largest pieces of rock anywhere.
const LEAST: f32 = 2.4;
/// Meters from a photo which shows blasted rock beside the road.
const CANYON: f64 = 450.0;

/// How [`rocks::stone`] looks, by the bits of the place and of the normal.
pub type Stones = FxHashMap<([u32; 3], [u32; 3]), (f32, Color)>;

pub struct Cliffs {
    /// Meters from each cell to the nearest road, up to [`SEEN`].
    road: Vec<f32>,
    /// Places in Boulder Canyon nearby, relative to the tile.
    canyon: Vec<Vec2>,
}

/// A corner of the ground, relative to the tile.
#[derive(Clone, Copy)]
pub struct Corner {
    pub p: Vec3,
    /// Rounded normal.
    pub n: Vec3,
    /// 0 where the rock meets other ground, which stays in place.
    pub free: f32,
    /// Soil and shade, which darken the rock.
    pub dark: f32,
}

impl Corner {
    fn middle(self, o: Self) -> Self {
        Self {
            p: (self.p + o.p) * 0.5,
            n: (self.n + o.n).normalize_or(self.n),
            free: (self.free + o.free) * 0.5,
            dark: (self.dark + o.dark) * 0.5,
        }
    }
}

/// Corners of the pieces of one triangle.
#[derive(Default)]
pub struct Pieces {
    pub rock: Vec<u32>,
    /// Nearly flat pieces at the foot of a wall beside a road, where broken rock
    /// and grit collect.
    pub rubble: Vec<u32>,
}

/// How many times more an image is stretched on a triangle in one direction than
/// in the other.
pub fn smear(p: [Vec3; 3], uv: [Vec2; 3]) -> f32 {
    let (a, b) = (p[1] - p[0], p[2] - p[0]);
    let (c, d) = (uv[1] - uv[0], uv[2] - uv[0]);
    let sum = d.length_squared() * a.length_squared() - 2.0 * c.dot(d) * a.dot(b)
        + c.length_squared() * b.length_squared();
    // The mean of the ratio and its inverse.
    let mean = sum / (2.0 * a.cross(b).length() * c.perp_dot(d).abs());
    mean + (mean * mean - 1.0).max(0.0).sqrt()
}

/// Sky seen by a slope, 255 at most.  The winter sun melts snow on slopes that
/// face south, and less sky keeps the snow thin.
pub fn sky(n: Vec3) -> u8 {
    const NOON: Vec3 = Vec3::new(0.0, -0.89, 0.45);
    let k = ((n.dot(NOON) - 0.55) / 0.35).clamp(0.0, 1.0);
    (255.0 * (1.0 - 0.38 * k)) as u8
}

impl Cliffs {
    /// `None` where no survey shows the shape of the land.
    pub fn new(input: &TileInput, b: &SurfaceBuilder) -> Option<Self> {
        if !input.surface.surveyed {
            return None;
        }
        let origin = input.tile.id.origin();
        let margin = f64::from(SEEN);
        let mut stops = HashSet::new();
        for e in b.edges_within(origin - margin, origin + TILE_SIZE + margin) {
            let e = &b.roads.edges[e.ix()];
            if !street(e.class) || e.tunnel {
                continue;
            }
            for w in e.points.windows(2) {
                let (p, q) = (xy(w[0]) - origin, xy(w[1]) - origin);
                let n = (p.distance(q) / f64::from(CELL)).ceil().max(1.0);
                stops.extend((0..=n as usize).map(|k| {
                    let at = p.lerp(q, k as f64 / n) / f64::from(CELL);
                    at.floor().as_ivec2()
                }));
            }
        }
        let road = (0..CELLS * CELLS)
            .map(|i| {
                let c = glam::IVec2::new((i % CELLS) as i32, (i / CELLS) as i32);
                stops
                    .iter()
                    .map(|s| (*s - c).length_squared())
                    .min()
                    .map_or(SEEN, |d| ((d as f32).sqrt() * CELL).min(SEEN))
            })
            .collect();
        let middle = origin + TILE_SIZE / 2.0;
        let canyon = canyon::places(middle, TILE_SIZE + CANYON)
            .map(|p| (p - origin).as_vec2())
            .collect();
        Some(Self { road, canyon })
    }

    /// Meters to the nearest road.
    pub fn road(&self, p: Vec2) -> f32 {
        let q = (p / CELL - 0.5).clamp(Vec2::ZERO, Vec2::splat(CELLS as f32 - 1.001));
        let (i, f) = (q.as_uvec2(), q.fract());
        let at = |x: u32, y: u32| self.road[(i.y + y) as usize * CELLS + (i.x + x) as usize];
        let low = at(0, 0) + (at(1, 0) - at(0, 0)) * f.x;
        let high = at(0, 1) + (at(1, 1) - at(0, 1)) * f.x;
        low + (high - low) * f.y
    }

    /// Longest edge of a piece of rock.  Changes by little from place to place,
    /// since the splitting would never end beside a jump.
    fn block(&self, origin: DVec2, p: Vec3) -> f32 {
        let ramp = |v: f32, from: f32, to: f32| ((v - from) / (to - from)).clamp(0.0, 1.0);
        let at = origin + p.truncate().as_dvec2() + f64::from(p.z) * 0.7;
        let road = self.road(p.truncate());
        // Large blocks stand among smaller ones.
        let near = LEAST + 2.2 * ramp(value(at, 16.0, 87), 0.3, 0.7);
        near + (4.6 - near) * ramp(road, 16.0, 32.0) + 9.4 * ramp(road, 36.0, 76.0)
    }

    /// Above 0 where land is bare rock, by the upright part of the normal.
    /// Roads cut into the slopes beside them, so rock shows there at lower
    /// angles.  Soil holds on steeper slopes under the `wooded` share.
    pub fn bare(&self, origin: DVec2, p: Vec2, upright: f32, wooded: f32) -> f32 {
        let at = origin + p.as_dvec2();
        let patchy =
            0.5 * value(at, 14.0, 81) + 0.3 * value(at, 5.0, 82) + 0.2 * value(at, 1.9, 89) - 0.5;
        let cut = 1.0 - (self.road(p) / 40.0).min(1.0);
        // Ribs break through gentler slopes.
        let rib = 0.65 * value(at, 46.0, 94) + 0.35 * value(at, 13.0, 95);
        let rib = ((rib - 0.6) / 0.15).clamp(0.0, 1.0) * (1.0 - 0.6 * wooded);
        // The survey rounds off the walls blasted beside the canyon's highway.
        let far = self.canyon.iter().map(|c| c.distance(p));
        let far = far.fold(f32::MAX, f32::min);
        let blasted = ((CANYON as f32 - far) / 100.0).clamp(0.0, 1.0);
        let cut_slope = 0.075 + 0.045 * blasted;
        let most =
            0.785 + cut_slope * cut + 0.16 * patchy + 0.12 * rib - 0.13 * wooded * (1.0 - cut);
        most.min(0.92) - upright
    }

    /// Adds one triangle of rock.  Edges split by length and place alone, so that
    /// neighbors fit together.
    /// `stones` keeps what triangles side by side have in common.
    pub fn lay(
        &self,
        out: &mut MeshData,
        origin: DVec2,
        t: [Corner; 3],
        broken: bool,
        stones: &mut Stones,
    ) -> Pieces {
        // The rounded normals can point away from the face, which would smear the
        // image.
        let land = (t[1].p - t[0].p).cross(t[2].p - t[0].p);
        let side = fracture::Side::new(origin, land * land.z.signum());
        let mut pieces = Pieces::default();
        let mut left = vec![t];
        while let Some(t) = left.pop() {
            let long = (0..3)
                .filter_map(|k| {
                    let (a, b) = (t[k].p, t[(k + 1) % 3].p);
                    let long = a.distance(b);
                    (broken && long > LEAST).then(|| (k, long / self.block(origin, (a + b) * 0.5)))
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((k, _)) = long.filter(|l| l.1 > 1.0) {
                let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                // The same bits come out from either side.
                let m = if a.p.to_array() < b.p.to_array() {
                    a.middle(b)
                } else {
                    b.middle(a)
                };
                left.extend([[a, m, c], [m, b, c]]);
                continue;
            }
            let faces = t.map(|c| {
                let key = (
                    c.p.to_array().map(f32::to_bits),
                    c.n.to_array().map(f32::to_bits),
                );
                *stones
                    .entry(key)
                    .or_insert_with(|| rocks::stone(origin, c.p, c.n))
            });
            let p = [0, 1, 2].map(|k| {
                let push = if broken { faces[k].0 * t[k].free } else { 0.0 };
                let d = t[k].n * push;
                // Rock which sinks at its foot leaves a pit beside the road.
                t[k].p + d.with_z(d.z.max(0.0))
            });
            let moved = (p[1] - p[0]).cross(p[2] - p[0]);
            let flat = moved.normalize_or(t[0].n);
            // The corners before the move keep the image whole from piece to
            // piece, but smear the image where the move turned the piece.
            let mut uv = t.map(|c| side.uv(c.p));
            if smear(p, uv) > 1.6 {
                let side = fracture::Side::new(origin, moved * moved.z.signum());
                uv = p.map(|p| side.uv(p));
            }
            // Faces differ in age and lichen, which shows from far away.
            let middle = (p[0] + p[1] + p[2]) / 3.0;
            let at = origin + middle.truncate().as_dvec2() + f64::from(middle.z) * 0.6;
            let age = ((value(at, 7.0, 83) - 0.5) * 1.8).clamp(-0.5, 0.5);
            let age = 1.0 + if broken { 0.2 } else { 0.4 } * age;
            // Eyes in the shade by the road see sunlit slopes washed out.
            let far = ((self.road(middle.truncate()) - 30.0) / 50.0).clamp(0.0, 1.0);
            let age = age * (1.0 - 0.18 * far);
            let free = t.iter().fold(1.0, |free: f32, c| free.min(c.free));
            let z = p.map(|p| p.z);
            let high = z[0].max(z[1]).max(z[2]) - z[0].min(z[1]).min(z[2]);
            // Low steps at the edge would show a strip of rock amid the rubble.
            let low = flat.z > 0.75 + 0.13 * free || free == 0.0 && high < 0.7;
            let list = if broken && low && self.road(middle.truncate()) < 16.0 {
                &mut pieces.rubble
            } else {
                &mut pieces.rock
            };
            list.extend([0, 1, 2].map(|k| {
                // Rounder where the rock meets other ground, or a single steep
                // face there would stay bare in snow.
                let round = 0.6 + 1.4 * (1.0 - t[k].free);
                let n = (flat + round * t[k].n).normalize_or(flat);
                let i = out.vertex(p[k], n, uv[k]);
                out.occlusion[i as usize] = sky(t[k].n);
                let [r, g, b, a] = faces[k].1;
                let shade = |c: u8, k: f32| (f32::from(c) * k) as u8;
                let d = t[k].dark;
                out.colors[i as usize] = [
                    shade(r, age * (1.0 - 0.45 * d)),
                    shade(g, age * (1.0 - 0.50 * d)),
                    shade(b, age * (1.0 - 0.58 * d)),
                    a,
                ];
                i
            }));
        }
        pieces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rock_breaks_into_a_limited_number_of_pieces() {
        // A road along the tile's western edge.
        let road = (0..CELLS * CELLS)
            .map(|i| ((i % CELLS) as f32 * CELL).min(SEEN))
            .collect();
        let cliffs = Cliffs {
            road,
            canyon: Vec::new(),
        };
        let corner = |x: f32, y: f32| Corner {
            p: Vec3::new(x, y, 1.3 * x),
            n: Vec3::new(-0.8, 0.0, 0.6),
            free: 1.0,
            dark: 0.0,
        };
        for k in 0..60 {
            let (x, y) = ((k % 6) as f32 * 14.0, k as f32 * 8.0);
            let t = [corner(x, y), corner(x + 16.0, y), corner(x + 9.0, y + 16.0)];
            let mut out = MeshData::new();
            let pieces = cliffs
                .lay(&mut out, DVec2::ZERO, t, true, &mut Stones::default())
                .rock
                .len()
                / 3;
            assert!((4..2000).contains(&pieces), "{pieces} at {x}, {y}");
        }
    }
}
