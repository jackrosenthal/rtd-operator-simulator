//! Granite broken into blocks along three sets of joints.

use std::f32::consts::FRAC_PI_4;

use glam::{DVec2, Vec2, Vec3};
use rayon::prelude::*;
use rtd_render::Image;

use crate::noise::{Dice, unit};

/// Meters per repeat of the images.
const REPEAT: f32 = 14.0;
const SIZE: usize = 1024;
const TEXEL: f32 = REPEAT / SIZE as f32;

/// The image on rock faces which look to the same eighth of the compass, where
/// the image goes on from face to face.
pub struct Side {
    origin: DVec2,
    out: DVec2,
    start: DVec2,
}

impl Side {
    pub fn new(origin: DVec2, normal: Vec3) -> Self {
        let side = (normal.truncate().to_angle() / FRAC_PI_4).round() * FRAC_PI_4;
        let out = DVec2::from_angle(side.into());
        let start = DVec2::new(origin.dot(out.perp()), -0.7 * origin.dot(out));
        Self {
            origin,
            out,
            start: (start / f64::from(REPEAT)).floor(),
        }
    }

    /// Image coordinates of a spot.  `v` points up the face.
    pub fn uv(&self, p: Vec3) -> Vec2 {
        let at = self.origin + p.truncate().as_dvec2();
        // Stretches gentle and upright faces by a fifth at most.
        let up = f64::from(p.z) - 0.7 * at.dot(self.out);
        (DVec2::new(at.dot(self.out.perp()), up) / f64::from(REPEAT) - self.start).as_vec2()
    }
}

/// Smooth noise in 0..1 which repeats with the image, by cells per repeat.
fn noise(p: Vec2, cells: i64, octaves: u32, salt: u64) -> f32 {
    let (mut sum, mut share, mut cells, mut total) = (0.0, 0.5, cells, 0.0);
    for k in 0..octaves {
        let q = p * cells as f32;
        let i = q.floor();
        let f = q - i;
        let f = f * f * (Vec2::splat(3.0) - 2.0 * f);
        let at = |x: i64, y: i64| {
            unit(
                (i.x as i64 + x).rem_euclid(cells),
                (i.y as i64 + y).rem_euclid(cells),
                salt + u64::from(k),
            )
        };
        let low = at(0, 0) + (at(1, 0) - at(0, 0)) * f.x;
        let high = at(0, 1) + (at(1, 1) - at(0, 1)) * f.x;
        sum += share * (low + (high - low) * f.y);
        total += share;
        share *= 0.5;
        cells *= 2;
    }
    sum / total
}

/// Heights in meters, and a number for the block at each texel.
struct Face {
    height: Vec<f32>,
    block: Vec<f32>,
    /// Texels moved a little, which roughens straight edges.
    at: Vec<Vec2>,
}

/// How many blocks of a size, and how they lie.
struct Lot {
    count: usize,
    radius: [f32; 2],
    height: f32,
    seed: u64,
}

struct Block {
    center: Vec2,
    top: f32,
    lean: Vec2,
    /// Weather rounds the edges.
    round: f32,
    /// Direction, steepness, and distance.
    sides: [(Vec2, f32, f32); 6],
    number: f32,
    /// Texels to each side.
    reach: i64,
}

impl Face {
    fn new() -> Self {
        let at = (0..SIZE * SIZE)
            .into_par_iter()
            .map(|i| {
                let p = spot(i);
                let bend = |salt| {
                    0.2 * (noise(p, 6, 5, salt) - 0.5) + 0.2 * (noise(p, 22, 4, salt + 1) - 0.5)
                };
                p * REPEAT + Vec2::new(bend(5), bend(15))
            })
            .collect();
        let mut face = Self {
            height: vec![-9.0; SIZE * SIZE],
            block: vec![0.0; SIZE * SIZE],
            at,
        };
        let lots = [
            (70, [1.5, 2.5], 0.0, 1),
            (170, [0.7, 1.4], 0.02, 2),
            (150, [0.25, 0.6], -0.06, 3),
        ];
        for (count, radius, height, seed) in lots {
            face.stamp(Lot {
                count,
                radius,
                height,
                seed: seed * 100_000,
            });
        }
        face
    }

    /// Depths, 0..1, of long joints which cross many blocks.
    fn joints(&self) -> Vec<f32> {
        let mut dice = Dice::new(900_000);
        let lines: Vec<_> = (0..9)
            .map(|i| {
                let turn = [66.0, -20.0, 122.0, -28.0][i % 4] + dice.range(-10.0, 10.0);
                let c = Vec2::new(dice.roll(), dice.roll()) * REPEAT;
                (c, Vec2::from_angle(turn.to_radians()), dice.range(1.5, 4.0))
            })
            .collect();
        (0..SIZE * SIZE)
            .into_par_iter()
            .map(|i| {
                let p = spot(i);
                let bend = |salt| 0.3 * (noise(p, 13, 4, salt) - 0.5);
                let at = self.at[i] + Vec2::new(bend(31), bend(33));
                let gape = 0.055 * (noise(p, 15, 3, 35) * 2.6 - 0.75).clamp(0.0, 1.3);
                let depth = lines.iter().map(|&(c, out, long)| {
                    let d = at - c;
                    let d = d - (d / REPEAT).round() * REPEAT;
                    let along = out.perp_dot(d) / long;
                    let wide = gape * (1.0 - along * along);
                    if wide < 0.004 {
                        return 0.0;
                    }
                    (1.2 - out.dot(d).abs() / wide).clamp(0.0, 1.0)
                });
                depth.fold(0.0, f32::max)
            })
            .collect()
    }

    /// Adds blocks, each with a flat, leaning top and sides along
    /// the joints.  The highest block shows.
    fn stamp(&mut self, lot: Lot) {
        /// Degrees; the second set makes the ledges.
        const JOINTS: [f32; 3] = [66.0, -20.0, 122.0];
        const STEEP: [f32; 4] = [1.3, 2.2, 3.8, 6.0];
        let mut dice = Dice::new(lot.seed);
        let blocks = (0..lot.count).map(|_| {
            let center = Vec2::new(dice.roll(), dice.roll()) * REPEAT;
            let r = dice.range(lot.radius[0], lot.radius[1]);
            let top = lot.height + dice.range(-0.5, 0.5);
            let lean = Vec2::new(dice.range(-0.39, 0.45), dice.range(-0.54, 0.3));
            let mut sides = [(Vec2::X, 0.0, 0.0); 6];
            for (i, side) in sides.iter_mut().enumerate() {
                let joint = JOINTS[i / 2];
                let turn = (joint + dice.range(-20.0, 20.0)).to_radians();
                let out = Vec2::from_angle(turn) * if i % 2 == 0 { 1.0 } else { -1.0 };
                let steep = STEEP[(dice.roll() * 4.0) as usize % 4];
                let long = [1.15, 0.8, 1.05][i / 2];
                *side = (out, steep, r * dice.range(0.45, 1.0) * long);
            }
            Block {
                center,
                top,
                lean,
                round: 0.1 * r,
                sides,
                number: dice.roll(),
                reach: (r * 1.9 / TEXEL) as i64,
            }
        });
        let blocks: Vec<_> = blocks.collect();
        let rows = self.height.par_chunks_mut(SIZE);
        let rows = rows.zip(self.block.par_chunks_mut(SIZE));
        let rows = rows.zip(self.at.par_chunks(SIZE));
        rows.enumerate().for_each(|(j, ((height, number), at))| {
            for b in &blocks {
                b.stamp(j as i64, height, number, at);
            }
        });
    }
}

impl Block {
    /// Adds the part of the block in row `j`.
    fn stamp(&self, j: i64, height: &mut [f32], number: &mut [f32], at: &[Vec2]) {
        let size = SIZE as i64;
        let middle = (self.center / TEXEL).as_ivec2();
        let from_low = (j - i64::from(middle.y) + self.reach).rem_euclid(size);
        if from_low > 2 * self.reach {
            return;
        }
        for x in -self.reach..=self.reach {
            let i = (i64::from(middle.x) + x).rem_euclid(size) as usize;
            let d = at[i] - self.center;
            let d = d - (d / REPEAT).round() * REPEAT;
            let mut h = self.top + self.lean.dot(d);
            for (out, steep, far) in self.sides {
                let side = self.top - steep * (out.dot(d) - far);
                let near = (self.round - (h - side).abs()).max(0.0);
                h = h.min(side) - near * near / (4.0 * self.round);
            }
            if h > height[i] {
                (height[i], number[i]) = (h, self.number);
            }
        }
    }
}

/// Place of a texel, 0..1.
fn spot(i: usize) -> Vec2 {
    (Vec2::new((i % SIZE) as f32, (i / SIZE) as f32) + 0.5) / SIZE as f32
}

/// Mean over a square which reaches `r` texels to each side.
fn blur(from: &[f32], r: usize) -> Vec<f32> {
    // Each pass blurs the rows and swaps rows with columns.
    let pass = |from: &[f32]| {
        let mut out = vec![0.0; from.len()];
        for (j, row) in from.as_chunks::<SIZE>().0.iter().enumerate() {
            let at = |i: usize| row[i % SIZE];
            let mut sum: f32 = (0..=2 * r).map(|i| at(SIZE - r + i)).sum();
            for i in 0..SIZE {
                out[i * SIZE + j] = sum / (2 * r + 1) as f32;
                sum += at(i + r + 1) - at(SIZE + i - r);
            }
        }
        out
    };
    pass(&pass(from))
}

/// Color with shaded joints, and the normal map.  Rows run up the face.
pub fn granite() -> [Image; 2] {
    let face = Face::new();
    let joints = face.joints();
    let Face { height, block, .. } = face;
    let height: Vec<f32> = (0..SIZE * SIZE)
        .into_par_iter()
        .map(|i| {
            // Shallow scoops between ridges, where flakes broke away.
            let chips = |cells, octaves, salt| {
                0.5 - 2.0 * (2.0 * noise(spot(i), cells, octaves, salt) - 1.0).abs()
            };
            let rough =
                0.13 * chips(10, 2, 41) + 0.085 * chips(24, 2, 43) + 0.042 * chips(57, 3, 45);
            height[i] + rough - 0.09 * joints[i]
        })
        .collect();
    let mut light = vec![1.0f32; SIZE * SIZE];
    for (r, k) in [(3, 4.0), (9, 2.1), (26, 1.2)] {
        for ((l, h), mean) in light.iter_mut().zip(&height).zip(blur(&height, r)) {
            *l *= (1.0 - k * (mean - h).max(0.0)).clamp(0.22, 1.0);
        }
    }
    let texel = |i: usize| {
        let (x, y) = (i % SIZE, i / SIZE);
        let at = |dx: usize, dy: usize| height[(y + dy) % SIZE * SIZE + (x + dx) % SIZE];
        let slope =
            Vec2::new(at(1, 0) - at(SIZE - 1, 0), at(0, 1) - at(0, SIZE - 1)) / (2.0 * TEXEL);
        let n = (-slope.clamp_length_max(2.4)).extend(1.0).normalize();
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0) as u8;
        let normal = [byte(n.x * 0.5 + 0.5), byte(n.y * 0.5 + 0.5), byte(n.z), 255];

        // Ledges above keep the sun off.
        let ledge = (2..64)
            .step_by(3)
            .map(|d| at(0, d) - height[i] - d as f32 * TEXEL * 1.2)
            .fold(0.0, f32::max);
        let light = light[i] * (1.0 - 0.5 * (ledge / 0.1).min(1.0));
        let (p, id) = (spot(i), block[i]);
        let gray = Vec3::new(0.62, 0.61, 0.60);
        let buff = Vec3::new(0.76, 0.70, 0.60);
        let fresh = Vec3::new(0.89, 0.86, 0.80);
        let rust = Vec3::new(0.72, 0.55, 0.38);
        let some = |v: f32, over: f32, k: f32| ((v - over) * k).clamp(0.0, 1.0);
        let warm = (noise(p, 3, 4, 91) - 0.45) * 3.0 + (id - 0.5) * 0.9;
        let c = gray.lerp(buff, warm.clamp(0.0, 1.0));
        let c = c.lerp(fresh, some((id * 7.0).fract(), 0.7, 1.6));
        let iron = some(noise(p, 6, 5, 95), 0.56, 5.0) * some((id * 13.0).fract(), 0.0, 1.6);
        let c = c.lerp(rust, 0.6 * iron);
        let lichen = some(noise(p, 20, 5, 99), 0.5, 9.0) * some(noise(p, 4, 3, 55), 0.43, 6.0);
        let c = c.lerp(Vec3::new(0.36, 0.37, 0.33), 0.5 * lichen);
        // Water runs down from the joints, and leaves dark streaks.
        let across = Vec2::new(p.x + 0.03 * (noise(p, 4, 3, 98) - 0.5), 0.5);
        let run = some(noise(across, 20, 4, 97), 0.52, 5.0)
            * some(noise(p, 4, 5, 77), 0.47, 5.0)
            * (0.6 + 0.8 * noise(p, 28, 3, 78));
        let grain = 0.78 + 0.44 * noise(p, 56, 4, 103);
        let tone = 0.82 + 0.36 * (id * 23.0).fract();
        let c = c * (1.0 - 0.25 * run) * (1.0 - 0.75 * joints[i]) * grain * tone * light;
        [[byte(c.x), byte(c.y), byte(c.z), 255], normal]
    };
    let texels: Vec<[[u8; 4]; 2]> = (0..SIZE * SIZE).into_par_iter().map(texel).collect();
    [0, 1].map(|k| Image {
        width: SIZE as u32,
        height: SIZE as u32,
        rgba: texels.iter().flat_map(|t| t[k]).collect(),
    })
}
