//! Small CPU canvas for generated textures and tree impostors.

use glam::{Vec2, Vec3};
use rtd_render::{Image, MeshData};

/// RGBA image under construction; `y` runs down.
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    /// Linear color and coverage.
    pub pixels: Vec<([f32; 3], f32)>,
}

/// Where and how [`Canvas::paste`] draws a part of an image.
pub struct Paste {
    /// Left, top, width, and height in the image.
    pub from: [usize; 4],
    /// Middle of the bottom edge on the canvas.
    pub foot: Vec2,
    pub size: Vec2,
    /// Factors for the color at the top and at the bottom.
    pub light: [f32; 2],
    /// Power of the way down, from 1 for an even change of light.
    pub fall: f32,
    /// Factor for the coverage.
    pub dense: f32,
}

impl Canvas {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![([0.0; 3], 0.0); width * height],
        }
    }

    fn over(&mut self, x: usize, y: usize, color: [f32; 3], a: f32) {
        let (c, b) = &mut self.pixels[y * self.width + x];
        let out = a + *b * (1.0 - a);
        if out > 0.0 {
            for i in 0..3 {
                c[i] = (color[i] * a + c[i] * *b * (1.0 - a)) / out;
            }
        }
        *b = out;
    }

    /// Fills where `distance`, in pixels, is negative inside the box around
    /// `c`.
    pub fn stamp(&mut self, c: Vec2, r: f32, color: [f32; 3], distance: impl Fn(Vec2) -> f32) {
        let clip = |v: f32, n: usize| v.clamp(0.0, n as f32) as usize;
        let (x0, x1) = (clip(c.x - r, self.width), clip(c.x + r + 1.0, self.width));
        let (y0, y1) = (clip(c.y - r, self.height), clip(c.y + r + 1.0, self.height));
        for y in y0..y1 {
            for x in x0..x1 {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let a = (0.5 - distance(p)).clamp(0.0, 1.0);
                if a > 0.0 {
                    self.over(x, y, color, a);
                }
            }
        }
    }

    /// Draws a part of an image over the canvas, at the same size or smaller.
    pub fn paste(&mut self, image: &Image, p: &Paste) {
        let [left, top, w, h] = p.from;
        let corner = p.foot - Vec2::new(p.size.x / 2.0, p.size.y);
        let lo = corner.max(Vec2::ZERO).as_usizevec2();
        let hi = (corner + p.size).ceil().as_usizevec2();
        let step = Vec2::new(w as f32, h as f32) / p.size;
        // Samples per pixel along each axis.
        const N: usize = 3;
        for y in lo.y..hi.y.min(self.height) {
            let down = ((y as f32 + 0.5 - corner.y) / p.size.y).clamp(0.0, 1.0);
            let light = p.light[1] + (p.light[0] - p.light[1]) * (1.0 - down).powf(p.fall);
            for x in lo.x..hi.x.min(self.width) {
                let (mut color, mut cover) = ([0.0; 3], 0.0);
                for i in 0..N * N {
                    let sub = Vec2::new((i % N) as f32 + 0.5, (i / N) as f32 + 0.5) / N as f32;
                    let q = (Vec2::new(x as f32, y as f32) + sub - corner) * step;
                    if q.x < 0.0 || q.y < 0.0 || q.x >= w as f32 || q.y >= h as f32 {
                        continue;
                    }
                    let at = (top + q.y as usize) * image.width as usize + left + q.x as usize;
                    let t = &image.rgba[at * 4..at * 4 + 4];
                    let a = f32::from(t[3]) / 255.0;
                    (0..3).for_each(|c| color[c] += decode(t[c]) * a);
                    cover += a;
                }
                if cover > 0.0 {
                    let color = color.map(|c| c / cover * light);
                    let a = (cover / (N * N) as f32 * p.dense).min(1.0);
                    self.over(x, y, color, a);
                }
            }
        }
    }

    /// Tapered stroke.
    pub fn stroke(&mut self, a: Vec2, b: Vec2, wa: f32, wb: f32, color: [f32; 3]) {
        let ab = b - a;
        let len = ab.length_squared().max(1e-6);
        let r = a.distance(b) / 2.0 + wa.max(wb) + 1.0;
        self.stamp((a + b) / 2.0, r, color, |p| {
            let t = ((p - a).dot(ab) / len).clamp(0.0, 1.0);
            p.distance(a + ab * t) - (wa + (wb - wa) * t) / 2.0
        });
    }

    /// Pointed leaf from `root`, `size` long and wide.
    pub fn leaf(&mut self, root: Vec2, dir: Vec2, size: Vec2, color: [f32; 3]) {
        let mid = root + dir * size.x / 2.0;
        let vein = color.map(|c| c * 1.18);
        self.stamp(mid, size.x / 2.0 + 1.0, color, |p| {
            let q = p - root;
            let t = q.dot(dir) / size.x;
            let half = size.y * 0.5 * (std::f32::consts::PI * t.clamp(0.0, 1.0).powf(0.8)).sin();
            let out = (t - 1.0).max(-t) * size.x;
            (q.dot(dir.perp()).abs() - half).max(out)
        });
        self.stroke(root, root + dir * size.x * 0.9, 0.7, 0.3, vein);
    }

    /// Spreads the average color under the transparent pixels, so that
    /// filtering does not darken the edges.
    pub fn finish(self) -> Image {
        let mut sum = [0.0f32; 3];
        let mut weight = 1e-6;
        for (c, a) in &self.pixels {
            for i in 0..3 {
                sum[i] += c[i] * a;
            }
            weight += a;
        }
        let mean = sum.map(|s| s / weight);
        let mut rgba = Vec::with_capacity(self.pixels.len() * 4);
        for (c, a) in &self.pixels {
            for i in 0..3 {
                rgba.push(encode(c[i] * a + mean[i] * (1.0 - a)));
            }
            rgba.push((a * 255.0) as u8);
        }
        Image {
            width: self.width as u32,
            height: self.height as u32,
            rgba,
        }
    }
}

fn encode(c: f32) -> u8 {
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0) as u8
}

fn decode(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// How `picture` colors one of a mesh's materials.
pub enum Paint<'a> {
    Flat([f32; 3]),
    Image(&'a Image),
}

/// Draws `mesh` onto `canvas` as seen level from `azimuth`, `span` meters wide
/// and tall, with the ground at the bottom edge.
pub fn picture<'a>(
    canvas: &mut Canvas,
    x0: usize,
    size: [usize; 2],
    span: Vec2,
    azimuth: f32,
    mesh: &MeshData,
    paint: impl Fn(rtd_render::MaterialId) -> Paint<'a>,
) {
    let (sin, cos) = azimuth.sin_cos();
    let right = Vec3::new(-sin, cos, 0.0);
    let toward = Vec3::new(cos, sin, 0.0);
    // Supersample, since leaves are smaller than a pixel.
    const S: usize = 3;
    let (w, h) = (size[0] * S, size[1] * S);
    let mut depth = vec![f32::NEG_INFINITY; w * h];
    let mut color = vec![[0.0f32; 3]; w * h];
    let scale = Vec2::new(w as f32 / span.x, h as f32 / span.y);
    for section in &mesh.sections {
        let paint = paint(section.material);
        for t in mesh.indices[section.indices.start as usize..section.indices.end as usize]
            .as_chunks::<3>()
            .0
        {
            let v = t.map(|i| i as usize);
            let p = v.map(|i| {
                let q = mesh.positions[i];
                let s = Vec2::new(
                    (q.dot(right) + span.x / 2.0) * scale.x,
                    h as f32 - q.z * scale.y,
                );
                (s, q.dot(toward))
            });
            let (a, b, c) = (p[0].0, p[1].0, p[2].0);
            let area = (b - a).perp_dot(c - a);
            if area.abs() < 1e-6 {
                continue;
            }
            let lo = a.min(b).min(c).max(Vec2::ZERO);
            let hi = a.max(b).max(c).min(Vec2::new(w as f32, h as f32));
            for y in lo.y as usize..hi.y.ceil().max(0.0) as usize {
                for x in lo.x as usize..hi.x.ceil().max(0.0) as usize {
                    let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let k = [
                        (b - q).perp_dot(c - q) / area,
                        (c - q).perp_dot(a - q) / area,
                        (a - q).perp_dot(b - q) / area,
                    ];
                    if k.iter().any(|&k| k < 0.0) {
                        continue;
                    }
                    let d = k[0] * p[0].1 + k[1] * p[1].1 + k[2] * p[2].1;
                    let at = y * w + x;
                    if d <= depth[at] {
                        continue;
                    }
                    let base = match &paint {
                        Paint::Flat(c) => *c,
                        Paint::Image(image) => {
                            let uv = mesh.uvs[v[0]] * k[0]
                                + mesh.uvs[v[1]] * k[1]
                                + mesh.uvs[v[2]] * k[2];
                            let (iw, ih) = (image.width as usize, image.height as usize);
                            let ix = (uv.x.clamp(0.0, 0.9999) * iw as f32) as usize;
                            let iy = (uv.y.clamp(0.0, 0.9999) * ih as f32) as usize;
                            let i = (iy * iw + ix) * 4;
                            if image.rgba[i + 3] < 128 {
                                continue;
                            }
                            [0, 1, 2].map(|c| decode(image.rgba[i + c]))
                        }
                    };
                    let tint = [0, 1, 2].map(|c| -> f32 {
                        (0..3).map(|i| k[i] * decode(mesh.colors[v[i]][c])).sum()
                    });
                    let open: f32 = (0..3).map(|i| k[i] * mesh.occlusion[v[i]] as f32).sum();
                    let sky = 0.35 + 0.65 * open / 255.0;
                    depth[at] = d;
                    color[at] = [0, 1, 2].map(|c| base[c] * tint[c] * sky);
                }
            }
        }
    }
    for y in 0..size[1] {
        for x in 0..size[0] {
            let (mut sum, mut n) = ([0.0; 3], 0.0);
            for i in 0..S * S {
                let at = (y * S + i / S) * w + x * S + i % S;
                if depth[at] > f32::NEG_INFINITY {
                    (0..3).for_each(|c| sum[c] += color[at][c]);
                    n += 1.0;
                }
            }
            if n > 0.0 {
                let cover = n / (S * S) as f32;
                canvas.pixels[y * canvas.width + x0 + x] = (sum.map(|s| s / n), cover);
            }
        }
    }
}
