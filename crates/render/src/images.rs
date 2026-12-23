//! Images of any size, packed into a few texture arrays so that every
//! material shares one bind group.

use std::collections::HashMap;

use crate::gpu::Gpu;
use crate::material::Image;
use crate::mips::MipGenerator;

const SIZES: [u32; 4] = [256, 512, 1024, 2048];

pub(crate) struct Images {
    classes: [Class; SIZES.len()],
    /// Texture id to `(class, layer)`.
    placed: HashMap<u32, (usize, u32)>,
    pub table: wgpu::Buffer,
    entries: Vec<[f32; 4]>,
    /// Bumped when a view must be bound again.
    pub generation: u32,
}

struct Class {
    texture: wgpu::Texture,
    free: Vec<u32>,
}

fn mip_count(size: u32) -> u32 {
    size.ilog2() + 1
}

impl Class {
    fn new(gpu: &Gpu, size: u32, layers: u32) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("images"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: layers,
            },
            mip_level_count: mip_count(size),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb],
        });
        Self {
            texture,
            free: (0..layers).rev().collect(),
        }
    }

    fn grow(&mut self, gpu: &Gpu) {
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let size = self.texture.width();
        let old = self.texture.depth_or_array_layers();
        let max = gpu.device.limits().max_texture_array_layers;
        assert!(old < max, "out of {size}-pixel image layers");
        let mut new = Self::new(gpu, size, (old * 2).min(max));
        for mip in 0..mip_count(size) {
            let copy = |texture| wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: mip,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            };
            encoder.copy_texture_to_texture(
                copy(&self.texture),
                copy(&new.texture),
                wgpu::Extent3d {
                    width: size >> mip,
                    height: size >> mip,
                    depth_or_array_layers: old,
                },
            );
        }
        gpu.queue.submit([encoder.finish()]);
        new.free.retain(|&l| l >= old);
        *self = new;
    }
}

impl Images {
    pub fn new(gpu: &Gpu) -> Self {
        Self {
            classes: SIZES.map(|s| Class::new(gpu, s, 2)),
            placed: HashMap::new(),
            table: gpu.buffer("image table", 16 * 256, wgpu::BufferUsages::STORAGE),
            entries: Vec::new(),
            generation: 0,
        }
    }

    /// sRGB views, then linear views.
    pub fn views(&self) -> Vec<wgpu::TextureView> {
        [
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureFormat::Rgba8Unorm,
        ]
        .iter()
        .flat_map(|&format| {
            self.classes.iter().map(move |c| {
                c.texture.create_view(&wgpu::TextureViewDescriptor {
                    format: Some(format),
                    usage: Some(wgpu::TextureUsages::TEXTURE_BINDING),
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                })
            })
        })
        .collect()
    }

    pub fn write(&mut self, gpu: &Gpu, mips: &MipGenerator, id: u32, image: Image) {
        let image = fit(image);
        let (class, layer) = match self.placed.get(&id) {
            Some(&p) => p,
            None => {
                let need = image.width.max(image.height);
                let class = SIZES.iter().position(|&s| s >= need).unwrap();
                if self.classes[class].free.is_empty() {
                    self.classes[class].grow(gpu);
                    self.generation += 1;
                }
                let layer = self.classes[class].free.pop().unwrap();
                self.placed.insert(id, (class, layer));
                self.set_entry(gpu, id, class, layer, &image);
                (class, layer)
            }
        };
        let size = SIZES[class];
        let texture = &self.classes[class].texture;
        let padded = pad(&image, size);
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &padded,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
        );
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        mips.generate(gpu, &mut encoder, texture, layer);
        gpu.queue.submit([encoder.finish()]);
    }

    fn set_entry(&mut self, gpu: &Gpu, id: u32, class: usize, layer: u32, image: &Image) {
        let ix = id as usize;
        if self.entries.len() <= ix {
            self.entries.resize(ix + 1, [0.0; 4]);
        }
        let size = SIZES[class] as f32;
        self.entries[ix] = [
            image.width as f32 / size,
            image.height as f32 / size,
            f32::from_bits(class as u32),
            f32::from_bits(layer),
        ];
        let bytes = bytemuck::cast_slice(&self.entries);
        if self.table.size() < bytes.len() as u64 {
            self.table = gpu.buffer(
                "image table",
                bytes.len() as u64 * 2,
                wgpu::BufferUsages::STORAGE,
            );
            self.generation += 1;
        }
        gpu.queue.write_buffer(&self.table, 0, bytes);
    }

    pub fn free(&mut self, id: u32) {
        if let Some((class, layer)) = self.placed.remove(&id) {
            self.classes[class].free.push(layer);
        }
    }

    pub fn bytes(&self) -> u64 {
        self.classes
            .iter()
            .map(|c| {
                let s = c.texture.width() as u64;
                s * s * 4 * c.texture.depth_or_array_layers() as u64 * 4 / 3
            })
            .sum()
    }
}

/// Shrinks images larger than the largest class.
fn fit(image: Image) -> Image {
    let max = SIZES[SIZES.len() - 1];
    if image.width.max(image.height) <= max {
        return image;
    }
    let scale = max as f32 / image.width.max(image.height) as f32;
    let (w, h) = (
        ((image.width as f32 * scale) as u32).max(1),
        ((image.height as f32 * scale) as u32).max(1),
    );
    let src = image::RgbaImage::from_raw(image.width, image.height, image.rgba).unwrap();
    let out = image::imageops::resize(&src, w, h, image::imageops::FilterType::Triangle);
    Image {
        width: w,
        height: h,
        rgba: out.into_raw(),
    }
}

/// Extends edge pixels to fill a square layer, so filtering does not bleed.
fn pad(image: &Image, size: u32) -> Vec<u8> {
    let (w, h, size) = (image.width as usize, image.height as usize, size as usize);
    if w == size && h == size {
        return image.rgba.clone();
    }
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        let row = &image.rgba[y.min(h - 1) * w * 4..][..w * 4];
        out.extend_from_slice(row);
        for _ in w..size {
            out.extend_from_slice(&row[(w - 1) * 4..]);
        }
    }
    out
}
