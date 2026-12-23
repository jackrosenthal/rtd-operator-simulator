//! Creases, folds, and spots of age for heads photographed young.

use image::{GrayImage, Luma, Rgba, RgbaImage};

use crate::noise::{lerp, noise, smoothstep};

const SIZE: usize = 512;

/// Light and dark lines, as logarithms, and the relief of an old face.  All
/// heads of the library share the layout of the image.
pub(crate) struct Wrinkles {
    lines: Vec<f32>,
    folds: RgbaImage,
}

/// How much of a point's lines are creases, and not eyes, brows, or lips.
fn window(u: f32, v: f32) -> f32 {
    let spot = |x: f32, y: f32, rx: f32, ry: f32| {
        let d = |x: f32| ((u - x) / rx).powi(2) + ((v - y) / ry).powi(2);
        d(x).min(d(1.0 - x)).sqrt()
    };
    let face = smoothstep(1.0, 0.72, spot(0.5, 0.30, 0.20, 0.225));
    [
        spot(0.428, 0.279, 0.046, 0.021),
        spot(0.424, 0.245, 0.064, 0.016),
        spot(0.5, 0.347, 0.038, 0.022),
        spot(0.5, 0.405, 0.074, 0.018),
    ]
    .into_iter()
    .fold(face, |k, d| k * smoothstep(0.95, 1.35, d))
}

impl Wrinkles {
    pub fn new(lines: &RgbaImage, folds: RgbaImage) -> Self {
        let n = SIZE as u32;
        let small = image::imageops::thumbnail(lines, n, n);
        let light = |p: &Rgba<u8>| (p.0[1] as f32 + 8.0).ln();
        let logs: Vec<f32> = small.pixels().map(light).collect();
        let (low, high) = (4.5, 5.8);
        let gray = GrayImage::from_fn(n, n, |x, y| {
            let l = logs[(y * n + x) as usize];
            Luma([((l - low) / (high - low) * 255.0) as u8])
        });
        let smooth = image::imageops::fast_blur(&gray, 7.0);
        let lines = logs
            .iter()
            .zip(smooth.pixels())
            .map(|(l, s)| {
                let mean = low + f32::from(s.0[0]) / 255.0 * (high - low);
                // Creases, and not the grain of one man's skin.
                let l = l - mean;
                (l + 0.018).clamp(-0.45, 0.0) + (l - 0.06).clamp(0.0, 0.08)
            })
            .collect();
        Self { lines, folds }
    }

    fn line(&self, u: f32, v: f32) -> f32 {
        let at = |x: usize, y: usize| self.lines[y.min(SIZE - 1) * SIZE + x.min(SIZE - 1)];
        let (x, y) = (
            (u * SIZE as f32 - 0.5).max(0.0),
            (v * SIZE as f32 - 0.5).max(0.0),
        );
        let (i, k) = (x as usize, y as usize);
        let (fx, fy) = (x.fract(), y.fract());
        lerp(
            lerp(at(i, k), at(i + 1, k), fx),
            lerp(at(i, k + 1), at(i + 1, k + 1), fx),
            fy,
        )
    }

    /// Ages a head's images.  The alpha of `color` tells the skin from the
    /// hair.
    pub fn add(&self, color: &mut RgbaImage, normal: Option<&mut RgbaImage>, depth: f32) {
        let (w, h) = color.dimensions();
        let skin: Vec<f32> = color
            .enumerate_pixels()
            .map(|(x, y, p)| {
                let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
                window(u, v) * (1.0 - f32::from(p.0[3]) / 255.0)
            })
            .collect();
        for (x, y, p) in color.enumerate_pixels_mut() {
            let k = skin[(y * w + x) as usize];
            if k < 0.004 {
                continue;
            }
            let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            let at = glam::Vec3::new(u * 30.0, v * 30.0, 0.0);
            let spots = smoothstep(0.45, 0.75, noise(at, 7)) * 0.035 + 0.02 * noise(at * 0.3, 9);
            let shade = (k * depth * (2.3 * self.line(u, v) - spots)).exp();
            for (c, warm) in p.0[..3].iter_mut().zip([0.8, 1.0, 1.1]) {
                *c = (f32::from(*c) * shade.powf(warm)).min(255.0) as u8;
            }
        }
        let Some(normal) = normal else { return };
        let (nw, nh) = normal.dimensions();
        let (fw, fh) = self.folds.dimensions();
        for (x, y, p) in normal.enumerate_pixels_mut() {
            let (u, v) = ((x as f32 + 0.5) / nw as f32, (y as f32 + 0.5) / nh as f32);
            let texel = |s: f32, n: u32| ((s * n as f32) as u32).min(n - 1);
            let k = skin[(texel(v, h) * w + texel(u, w)) as usize] * depth.min(1.0) * 0.85;
            let old = self.folds.get_pixel(texel(u, fw), texel(v, fh));
            for (i, (c, o)) in p.0[..3].iter_mut().zip(old.0).enumerate() {
                // Deeper folds than the model's, who was 67.
                let deep = if i < 2 { 1.0 + 0.5 * depth } else { 1.0 };
                let o = 127.5 + (f32::from(o) - 127.5) * deep;
                *c = lerp(f32::from(*c), o, k).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}
