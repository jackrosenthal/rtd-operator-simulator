//! Granite of 16th Street, in stepped diamonds of two grays, and the banded
//! concrete pavers behind Union Station.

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
