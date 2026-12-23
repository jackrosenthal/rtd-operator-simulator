//! Images of any size, packed into a few texture arrays so that every
//! material shares one bind group.

use std::collections::HashMap;

use crate::gpu::Gpu;
use crate::material::Image;
use crate::mips::MipGenerator;
use crate::uploader::Blocks;
use wgpu::TextureFormat::{Bc3RgbaUnorm, Bc5RgUnorm, Rgba8Unorm};

/// Largest last, except for the strips which hold wide signs.
const SIZES: [[u32; 2]; 5] = [[256; 2], [512; 2], [1024; 2], [LARGEST; 2], STRIP];
const LARGEST: u32 = 2048;
const STRIP: [u32; 2] = [2048, 512];
/// Sizes of the block-compressed classes: colors, then normals, after the
/// plain ones.
pub(crate) const PACKED: [u32; 2] = [512, 1024];

/// Bytes in one texture array.  Software Vulkan refuses more.
const MOST: u64 = 1 << 31;

pub(crate) struct Images {
    classes: Vec<Class>,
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

fn mip_count(width: u32) -> u32 {
    width.ilog2() + 1
}

impl Class {
    fn new(gpu: &Gpu, [width, height]: [u32; 2], layers: u32, format: wgpu::TextureFormat) -> Self {
        let mut usage = wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC;
        if !format.is_compressed() {
            usage |= wgpu::TextureUsages::RENDER_ATTACHMENT;
        }
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("images"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: layers,
            },
            mip_level_count: mip_count(width),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[format.add_srgb_suffix()],
        });
        Self {
            texture,
            free: (0..layers).rev().collect(),
        }
    }

    fn size(&self) -> [u32; 2] {
        [self.texture.width(), self.texture.height()]
    }

    fn packed(&self) -> bool {
        self.texture.format().is_compressed()
    }

    /// Bytes of each layer, with the smaller levels.
    fn layer_bytes(&self) -> u64 {
        let [w, h] = self.size().map(u64::from);
        let texel = if self.packed() { 1 } else { 4 };
        w * h * texel * 4 / 3 + 1
    }

    /// Layers which the class can grow to.
    fn most(&self, gpu: &Gpu) -> u32 {
        let fit = (MOST - 1) / self.layer_bytes();
        (fit as u32).min(gpu.device.limits().max_texture_array_layers)
    }

    fn full(&self, gpu: &Gpu) -> bool {
        self.free.is_empty() && self.texture.depth_or_array_layers() >= self.most(gpu)
    }

    fn grow(&mut self, gpu: &Gpu) {
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let [width, height] = self.size();
        let old = self.texture.depth_or_array_layers();
        let max = self.most(gpu);
        assert!(old < max, "out of {width}-pixel image layers");
        tracing::debug!(width, height, layers = old, format = ?self.texture.format(), "images grow");
        let mut new = Self::new(
            gpu,
            [width, height],
            (old + old.min(32)).min(max),
            self.texture.format(),
        );
        let block = self.texture.format().block_dimensions().0;
        for mip in 0..mip_count(width) {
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
                    width: (width >> mip).max(block),
                    height: (height >> mip).max(block),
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
        // Without block compression, tiny stand-ins fill the unused bindings.
        let bc = gpu.caps.bc;
        let packed = |format| {
            PACKED.map(|s| match bc {
                true => Class::new(gpu, [s; 2], 1, format),
                false => Class::new(gpu, [4; 2], 1, Rgba8Unorm),
            })
        };
        let plain = SIZES.map(|s| Class::new(gpu, s, 2, Rgba8Unorm));
        let packed = [packed(Bc3RgbaUnorm), packed(Bc5RgUnorm)];
        Self {
            classes: plain
                .into_iter()
                .chain(packed.into_iter().flatten())
                .collect(),
            placed: HashMap::new(),
            table: gpu.buffer("image table", 16 * 256, wgpu::BufferUsages::STORAGE),
            entries: Vec::new(),
            generation: 0,
        }
    }

    /// sRGB views, then linear views.
    pub fn views(&self) -> Vec<wgpu::TextureView> {
        [true, false]
            .iter()
            .flat_map(|&srgb| {
                let (plain, packed) = self.classes.split_at(SIZES.len());
                let (colors, normals) = packed.split_at(PACKED.len());
                let packed = if srgb { colors } else { normals };
                plain.iter().chain(packed).map(move |c| {
                    let mut format = c.texture.format();
                    if srgb {
                        format = format.add_srgb_suffix();
                    }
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
        let mut image = fit(image);
        let (class, layer) = match self.placed.get(&id) {
            Some(&(class, layer)) => {
                while !holds(class, &image) {
                    image = halve(image);
                }
                (class, layer)
            }
            None => {
                let mut class = class_of(&image);
                while class > 0 && self.classes[class].full(gpu) {
                    image = halve(image);
                    class = class_of(&image);
                }
                self.place(gpu, id, class, [image.width, image.height])
            }
        };
        let [width, height] = SIZES[class];
        let texture = &self.classes[class].texture;
        let padded = pad(&image, SIZES[class]);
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
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        mips.generate(gpu, &mut encoder, texture, layer);
        gpu.queue.submit([encoder.finish()]);
    }

    pub fn write_blocks(&mut self, gpu: &Gpu, id: u32, blocks: &Blocks) {
        let class = PACKED.iter().position(|&s| s == blocks.size).unwrap();
        let kind = if blocks.normal { PACKED.len() } else { 0 };
        let class = SIZES.len() + kind + class;
        let (class, layer) = self.place(gpu, id, class, [blocks.size; 2]);
        let mut rest = blocks.levels.as_slice();
        for mip in 0..mip_count(blocks.size) {
            let side = (blocks.size >> mip).max(4);
            let (now, later) = rest.split_at((side * side) as usize);
            rest = later;
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.classes[class].texture,
                    mip_level: mip,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                now,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(side * 4),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// Reserves a layer for a new image.
    fn place(&mut self, gpu: &Gpu, id: u32, class: usize, used: [u32; 2]) -> (usize, u32) {
        if self.classes[class].free.is_empty() {
            self.classes[class].grow(gpu);
            self.generation += 1;
        }
        let layer = self.classes[class].free.pop().unwrap();
        self.placed.insert(id, (class, layer));
        self.set_entry(gpu, id, class, layer, used);
        (class, layer)
    }

    fn set_entry(&mut self, gpu: &Gpu, id: u32, class: usize, layer: u32, used: [u32; 2]) {
        let ix = id as usize;
        if self.entries.len() <= ix {
            self.entries.resize(ix + 1, [0.0; 4]);
        }
        let [width, height] = self.classes[class].size();
        // Colors and normals share numbers, since the shader knows which.
        let views = SIZES.len() + PACKED.len();
        self.entries[ix] = [
            used[0] as f32 / width as f32,
            used[1] as f32 / height as f32,
            f32::from_bits(if class < views {
                class
            } else {
                class - PACKED.len()
            } as u32),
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
            .map(|c| c.layer_bytes() * u64::from(c.texture.depth_or_array_layers()))
            .sum()
    }
}

/// Shrinks images larger than the largest class.
fn fit(image: Image) -> Image {
    let long = image.width.max(image.height);
    if long <= LARGEST {
        return image;
    }
    shrink(image, LARGEST as f32 / long as f32)
}

fn halve(image: Image) -> Image {
    shrink(image, 0.5)
}

fn shrink(image: Image, scale: f32) -> Image {
    let [w, h] = [image.width, image.height].map(|s| ((s as f32 * scale) as u32).max(1));
    let src = image::RgbaImage::from_raw(image.width, image.height, image.rgba).unwrap();
    let out = image::imageops::resize(&src, w, h, image::imageops::FilterType::Triangle);
    Image {
        width: w,
        height: h,
        rgba: out.into_raw(),
    }
}

fn holds(class: usize, image: &Image) -> bool {
    SIZES[class][0] >= image.width && SIZES[class][1] >= image.height
}

/// The smallest class which holds an image.
fn class_of(image: &Image) -> usize {
    (0..SIZES.len())
        .filter(|&c| holds(c, image))
        .min_by_key(|&c| SIZES[c][0] * SIZES[c][1])
        .unwrap()
}

/// Extends edge pixels to fill a layer, so filtering does not bleed.
fn pad(image: &Image, size: [u32; 2]) -> Vec<u8> {
    let (w, h) = (image.width as usize, image.height as usize);
    let [width, height] = size.map(|s| s as usize);
    if w == width && h == height {
        return image.rgba.clone();
    }
    let mut out = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        let row = &image.rgba[y.min(h - 1) * w * 4..][..w * 4];
        out.extend_from_slice(row);
        for _ in w..width {
            out.extend_from_slice(&row[(w - 1) * 4..]);
        }
    }
    out
}
