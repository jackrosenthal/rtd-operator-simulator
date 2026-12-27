//! Granite of 16th Street, in stepped diamonds of two grays, the banded
//! concrete pavers behind Union Station, and plain pavers.

use glam::{DVec2, Vec2};
use rtd_render::Image;

use crate::noise::unit;

/// Meters per repeat of the image.
const REPEAT: f64 = 3.2;
/// Pavers per repeat.
const PAVERS: i64 = 16;
const SIZE: u32 = 512;

/// Image coordinates at a point, along downtown's street grid.
pub fn uv(p: DVec2) -> DVec2 {
    DVec2::from_angle(std::f64::consts::FRAC_PI_4).rotate(p) / REPEAT
}

pub fn granite() -> Image {
    let cell = SIZE as i64 / PAVERS;
    // Steps from the closest diamond's center.
    let steps = |x: i64, y: i64, c: i64| {
        let d = |v: i64| (v - c + PAVERS / 2).rem_euclid(PAVERS) - PAVERS / 2;
        d(x).abs() + d(y).abs()
    };
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE as i64 {
        for x in 0..SIZE as i64 {
            let (i, j) = (x / cell, y / cell);
            let (a, b) = (steps(i, j, 0), steps(i, j, PAVERS / 2));
            let base = if a <= 1 {
                [0.47, 0.41, 0.39]
            } else if a.min(b) <= 5 {
                [0.57, 0.56, 0.54]
            } else {
                [0.36, 0.36, 0.37]
            };
            let (u, v) = (x % cell, y % cell);
            let edge = u.min(v).min(cell - 1 - u).min(cell - 1 - v);
            let joint = [0.62, 0.9, 1.0][edge.min(2) as usize];
            let speckle = 0.86 + 0.28 * unit(x / 2, y / 2, 71);
            let k = joint * speckle * (0.93 + 0.14 * unit(i, j, 72));
            rgba.extend(base.map(|c: f32| (c * k * 255.0).min(255.0) as u8));
            rgba.push(255);
        }
    }
    Image {
        width: SIZE,
        height: SIZE,
        rgba,
    }
}

/// Pavers in running bond, 0.3 m along `u` and 0.15 m wide, nearly white.
pub fn running() -> Image {
    const COURSES: i64 = 16;
    let (long, wide) = (SIZE as i64 / 8, SIZE as i64 / COURSES);
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE as i64 {
        for x in 0..SIZE as i64 {
            let j = y / wide;
            // Layers do not keep the half bond exactly.
            let shift = (unit(j, 3, 81) * 0.3 + (j % 2) as f32 * 0.5) * long as f32;
            let x = (x + shift as i64) % SIZE as i64;
            let (i, u, v) = (x / long, x % long, y % wide);
            let edge = u.min(v).min(long - 1 - u).min(wide - 1 - v);
            let joint = [0.7, 0.95, 1.0][edge.min(2) as usize];
            let speckle = 0.93 + 0.14 * unit(x, y, 82);
            let tone = 0.9 + 0.12 * unit(i, j, 83);
            let warm = 0.03 * (unit(i, j, 84) - 0.5);
            let k = joint * speckle * tone * 225.0;
            rgba.extend([1.0 + warm, 1.0, 1.0 - warm].map(|c| (k * c).min(255.0) as u8));
            rgba.push(255);
        }
    }
    Image {
        width: SIZE,
        height: SIZE,
        rgba,
    }
}

/// Pavers of 0.2 m by 0.1 m in a herringbone, nearly white.
pub fn herringbone() -> Image {
    /// Paver widths across the image.
    const WIDTHS: i64 = 16;
    let wide = SIZE as i64 / WIDTHS;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE as i64 {
        for x in 0..SIZE as i64 {
            let (i, j) = (x / wide, y / wide);
            let (u, v) = (x % wide, y % wide);
            // Each step up moves the pattern of two flat and two upright halves
            // over by one.
            let k = (i - j).rem_euclid(4);
            let (flat, half) = (k < 2, [0, 1, 1, 0][k as usize]);
            let (at, first) = if flat {
                ([u + half * wide, v], [i - half, j])
            } else {
                ([v + half * wide, u], [i, j - half])
            };
            let edge = at[0]
                .min(2 * wide - 1 - at[0])
                .min(at[1])
                .min(wide - 1 - at[1]);
            let joint = [0.7, 0.95, 1.0][edge.min(2) as usize];
            let [a, b] = first.map(|c| c.rem_euclid(WIDTHS));
            let tone = 0.88 + 0.16 * unit(a, b, 86);
            let warm = 0.05 * (unit(a, b, 87) - 0.5);
            let k = joint * tone * (0.93 + 0.14 * unit(x, y, 88)) * 225.0;
            rgba.extend([1.0 + warm, 1.0, 1.0 - warm].map(|c| (k * c).min(255.0) as u8));
            rgba.push(255);
        }
    }
    Image {
        width: SIZE,
        height: SIZE,
        rgba,
    }
}

/// Meters per repeat of [`bands`].
pub const BANDS: f32 = 8.0;

/// Concrete pavers in running bond, in bands of buff, red, pale green, and
/// purple gray.
pub fn bands() -> Image {
    /// Meters across a paver, and along its course.
    const PAVER: Vec2 = Vec2::new(0.16, 0.32);
    /// Courses in each band.
    const COURSES: [(usize, [f32; 3]); 4] = [
        (15, [0.62, 0.58, 0.515]),
        (7, [0.53, 0.445, 0.405]),
        (12, [0.585, 0.585, 0.555]),
        (16, [0.47, 0.455, 0.455]),
    ];
    const PIXELS: u32 = 1024;
    let courses: Vec<[f32; 3]> = COURSES
        .iter()
        .flat_map(|&(n, c)| std::iter::repeat_n(c, n))
        .collect();
    let along = (BANDS / PAVER.y) as i64;
    let mut rgba = Vec::with_capacity((PIXELS * PIXELS * 4) as usize);
    for y in 0..PIXELS as i64 {
        for x in 0..PIXELS as i64 {
            let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
            let mut q = at * BANDS / PIXELS as f32 / PAVER;
            let i = q.x as usize;
            q.y += 0.5 * (i % 2) as f32;
            let j = (q.y as i64).rem_euclid(along);
            let d = (q.fract().min(1.0 - q.fract()) * PAVER).min_element();
            let joint = if d < 0.005 { 0.62 } else { 1.0 };
            let tone = 0.9 + 0.2 * unit(i as i64, j, 81);
            let speckle = 0.92 + 0.16 * unit(x / 2, y / 2, 82);
            let k = joint * tone * speckle;
            rgba.extend(courses[i].map(|c| (c * k * 255.0).min(255.0) as u8));
            rgba.push(255);
        }
    }
    Image {
        width: PIXELS,
        height: PIXELS,
        rgba,
    }
}

/// Meters across a tile of [`planks`].
pub const PLANKS: f32 = 3.6;

/// Porcelain planks, 0.9 m along `u` and 0.3 m wide, in three grays.
pub fn planks() -> Image {
    const COURSES: i64 = 12;
    const LONG: i64 = 4;
    const TONES: [[f32; 3]; 3] = [[0.74, 0.73, 0.71], [0.63, 0.61, 0.58], [0.51, 0.48, 0.455]];
    bond(COURSES, LONG, |i, j, joint, grain| {
        let pick = unit(i, j, 91);
        let tone = TONES[[0.52, 0.76, 1.0].partition_point(|&s| s < pick).min(2)];
        let k = if joint { 0.62 } else { 0.96 + 0.08 * grain };
        tone.map(|c| c * k)
    })
}

/// Meters across a tile of [`blocks`].
pub const BLOCKS: f32 = 2.4;

/// Smooth concrete blocks, 0.6 m along `u` and 0.2 m high, with pale joints.
pub fn blocks() -> Image {
    bond(12, 4, |i, j, joint, grain| {
        let tone = 0.71 + 0.04 * unit(i, j, 92);
        [if joint {
            1.0
        } else {
            tone * (0.95 + 0.08 * grain)
        }; 3]
    })
}

/// Courses of pieces with uneven joints.  `color` takes the piece, the course,
/// whether the pixel lies in a joint, and noise from 0 to 1.
fn bond(courses: i64, along: i64, color: impl Fn(i64, i64, bool, f32) -> [f32; 3]) -> Image {
    let size = i64::from(SIZE);
    let long = size / along;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..size {
        let j = y * courses / size;
        let inside = y - (j * size + courses - 1) / courses;
        // Thirds of a piece, never the same in two courses.
        let shift = (j + j / 3) % 3 * long / 3;
        for x in 0..size {
            let x = (x + shift) % size;
            let joint = inside < 2 || x % long < 2;
            let c = color(x / long, j, joint, unit(x / 2, y / 2, 93));
            rgba.extend(c.map(|c| (c * 255.0).min(255.0) as u8));
            rgba.push(255);
        }
    }
    Image {
        width: SIZE,
        height: SIZE,
        rgba,
    }
}

/// Meters across a tile of [`domes`].
pub const TILE: f32 = 0.61;

/// Faded yellow warning tile with rows of domes.
pub fn domes() -> Image {
    const PIXELS: u32 = 160;
    const ROWS: f32 = 10.0;
    let mut rgba = Vec::with_capacity((PIXELS * PIXELS * 4) as usize);
    for y in 0..PIXELS {
        for x in 0..PIXELS {
            let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * ROWS / PIXELS as f32;
            let r = (q.fract() - 0.5).length();
            // Dirt stays around the foot of each dome.
            let shade = match r {
                r if r < 0.24 => 1.06,
                r if r < 0.36 => 0.8,
                _ => 0.96,
            };
            let seam = x.min(y) < 1;
            let k = shade * if seam { 0.7 } else { 1.0 };
            let k = k * (0.95 + 0.1 * unit(x.into(), y.into(), 85));
            rgba.extend([216.0, 183.0, 118.0].map(|c: f32| (c * k).min(255.0) as u8));
            rgba.push(255);
        }
    }
    Image {
        width: PIXELS,
        height: PIXELS,
        rgba,
    }
}
