//! Paints images of materials, each with a map of normals.

use glam::{Vec2, Vec3};
use rtd_render::Image;

use crate::kit::rgb;
use crate::noise::unit;

pub struct Texel {
    pub color: Vec3,
    /// Meters.
    pub height: f32,
}

/// Noise that repeats after `period` cells.
pub fn wave(p: Vec2, period: i64, salt: u64) -> f32 {
    let i = p.floor();
    let f = p - i;
    let f = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let (x, y) = (i.x as i64, i.y as i64);
    let at = |a: i64, b: i64| unit((x + a).rem_euclid(period), (y + b).rem_euclid(period), salt);
    let low = at(0, 0) + (at(1, 0) - at(0, 0)) * f.x;
    let high = at(0, 1) + (at(1, 1) - at(0, 1)) * f.x;
    low + (high - low) * f.y
}

/// Rough noise in 0..1 which repeats with the image.
pub fn rough(uv: Vec2, cells: i64, octaves: u32, salt: u64) -> f32 {
    let (mut sum, mut weight, mut k) = (0.0, 0.5, cells);
    for o in 0..octaves {
        sum += weight * wave(uv * k as f32, k, salt + o as u64);
        weight *= 0.5;
        k *= 2;
    }
    sum / (1.0 - weight * 2.0)
}

/// The color at `share` in 0..1, when each color takes up its part in order.
pub fn pick(hues: &[(u32, f32)], share: f32) -> Vec3 {
    let mut left = share * hues.iter().map(|h| h.1).sum::<f32>();
    let hue = hues.iter().find(|h| {
        left -= h.1;
        left <= 0.0
    });
    let [r, g, b, _] = rgb(hue.unwrap_or(&hues[0]).0);
    Vec3::new(r.into(), g.into(), b.into()) / 255.0
}

/// Paints a square of `size` meters: color, and normals from the height.
pub fn paint(n: u32, size: f32, f: impl Fn(Vec2) -> Texel + Sync) -> [Image; 2] {
    let texel =
        |i: u32| f(Vec2::new((i % n) as f32 + 0.5, n as f32 - (i / n) as f32 - 0.5) / n as f32);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get() / 2);
    let rows = n.div_ceil(threads.clamp(1, 8) as u32);
    // No parallel iterator: a worker which waits for one may start on another
    // landmark, and wait there for this picture.
    let texels: Vec<Texel> = std::thread::scope(|s| {
        let texel = &texel;
        let parts: Vec<_> = (0..n)
            .step_by(rows as usize)
            .map(|y| {
                let part = y * n..(y + rows).min(n) * n;
                s.spawn(move || part.map(texel).collect::<Vec<_>>())
            })
            .collect();
        parts.into_iter().flat_map(|p| p.join().unwrap()).collect()
    });
    let at = |x: u32, y: u32| texels[((y % n) * n + x % n) as usize].height;
    let step = size / n as f32;
    let (mut color, mut normal) = (Vec::new(), Vec::new());
    for y in 0..n {
        for x in 0..n {
            let t = &texels[(y * n + x) as usize];
            color.extend(
                t.color
                    .to_array()
                    .map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8),
            );
            color.push(255);
            let dx = (at(x + 1, y) - at(x + n - 1, y)) / (2.0 * step);
            let dy = (at(x, y + n - 1) - at(x, y + 1)) / (2.0 * step);
            let v = Vec3::new(-dx, -dy, 1.0).normalize() * 0.5 + 0.5;
            normal.extend(v.to_array().map(|c| (c * 255.0) as u8));
            normal.push(255);
        }
    }
    [color, normal].map(|rgba| Image {
        width: n,
        height: n,
        rgba,
    })
}

pub fn smooth(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
