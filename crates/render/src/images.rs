//! Images of any size, packed into a few texture arrays so that every
//! material shares one bind group.

use std::collections::HashMap;

use crate::geometry::reserve;
use crate::gpu::Gpu;
use crate::material::Image;
use crate::mips::MipGenerator;
use crate::uploader::Blocks;
use wgpu::TextureFormat::{Bc3RgbaUnorm, Bc5RgUnorm, Rgba8Unorm};

const SIZES: [u32; 4] = [256, 512, 1024, 2048];
/// Sizes of the block-compressed classes: colors, then normals, after the
/// plain ones.
pub(crate) const PACKED: [u32; 3] = [512, 1024, 2048];
/// Bytes that a class grows by, unless an eighth is more.  Integrated graphics
/// share memory with everything else.
const STEP: u64 = 16 << 20;
/// Bytes in one texture array.  Software Vulkan refuses more.
const MOST: u64 = 1 << 31;
/// Most strips in a layer, as a power of two.
const STRIPS: u32 = 4;

pub(crate) struct Images {
    classes: Vec<Class>,
    placed: HashMap<u32, Place>,
    pub table: wgpu::Buffer,
    entries: Vec<[f32; 4]>,
    /// Bumped when a view must be bound again.
    pub generation: u32,
    /// Bytes copied to larger textures so far.
    pub copied: u64,
}

/// One of the `1 << split` strips, from the top, of a layer.
#[derive(Clone, Copy)]
struct Place {
    class: usize,
    layer: u32,
    split: u32,
    strip: u32,
}

struct Class {
    texture: wgpu::Texture,
    free: Vec<u32>,
    /// Free strips as `(layer, strip)`, by split.
    strips: [Vec<(u32, u32)>; STRIPS as usize + 1],
}

fn mip_count(size: u32) -> u32 {
    size.ilog2() + 1
}

fn name(size: u32, format: wgpu::TextureFormat) -> String {
    match format.is_compressed() {
        true => format!("compressed {size} px images"),
        false => format!("{size} px images"),
    }
}

/// How many times to halve a layer for an image of this height.
pub(crate) fn split(size: u32, height: u32) -> u32 {
    (size / height.next_power_of_two()).ilog2().min(STRIPS)
}

impl Class {
    fn new(gpu: &Gpu, size: u32, layers: u32, format: wgpu::TextureFormat) -> Self {
        let mut usage = wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::COPY_SRC;
        if !format.is_compressed() {
            usage |= wgpu::TextureUsages::RENDER_ATTACHMENT;
        }
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&name(size, format)),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: layers,
            },
            mip_level_count: mip_count(size),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[format.add_srgb_suffix()],
        });
        Self {
            texture,
            free: (0..layers).rev().collect(),
            strips: Default::default(),
        }
    }

    /// Bytes of a layer.
    fn layer(&self) -> u64 {
        let texel = if self.texture.format().is_compressed() {
            1
        } else {
            4
        };
        u64::from(self.texture.width()).pow(2) * texel * 4 / 3
    }

    /// A free layer and strip, or `None` when the class is full.
    fn take(&mut self, split: u32) -> Option<(u32, u32)> {
        let strips = &mut self.strips[split as usize];
        if strips.is_empty() {
            let layer = self.free.pop()?;
            strips.extend((0..1 << split).rev().map(|s| (layer, s)));
        }
        strips.pop()
    }

    /// Layers which the class can grow to.
    fn most(&self, gpu: &Gpu) -> u32 {
        let fit = (MOST - 1) / (self.layer() + 1);
        (fit as u32).min(gpu.device.limits().max_texture_array_layers)
    }

    fn full(&self, gpu: &Gpu, split: u32) -> bool {
        self.strips[split as usize].is_empty()
            && self.free.is_empty()
            && self.texture.depth_or_array_layers() >= self.most(gpu)
    }

    fn give(&mut self, p: Place) {
        let strips = &mut self.strips[p.split as usize];
        strips.push((p.layer, p.strip));
        if strips.iter().filter(|s| s.0 == p.layer).count() == 1 << p.split {
            strips.retain(|s| s.0 != p.layer);
            self.free.push(p.layer);
        }
    }

    fn grow(&mut self, gpu: &Gpu, more: u32) {
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let size = self.texture.width();
        let old = self.texture.depth_or_array_layers();
        let max = self.most(gpu);
        assert!(old < max, "out of {size}-pixel image layers");
        let mut new = Self::new(gpu, size, (old + more).min(max), self.texture.format());
        let block = self.texture.format().block_dimensions().0;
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
                    width: (size >> mip).max(block),
                    height: (size >> mip).max(block),
                    depth_or_array_layers: old,
                },
            );
        }
        gpu.queue.submit([encoder.finish()]);
        new.free.retain(|&l| l >= old);
        new.free.append(&mut self.free);
        new.strips = std::mem::take(&mut self.strips);
        *self = new;
    }
}

impl Images {
    pub fn new(gpu: &Gpu) -> Self {
        // Without block compression, tiny stand-ins fill the unused bindings.
        let bc = gpu.caps.bc;
        let packed = |format| {
            PACKED.map(|s| match bc {
                true => Class::new(gpu, s, 1, format),
                false => Class::new(gpu, 4, 1, Rgba8Unorm),
            })
        };
        let packed = [packed(Bc3RgbaUnorm), packed(Bc5RgUnorm)];
        let plain = SIZES.map(|s| Class::new(gpu, s, 1, Rgba8Unorm));
        Self {
            classes: plain
                .into_iter()
                .chain(packed.into_iter().flatten())
                .collect(),
            placed: HashMap::new(),
            table: gpu.buffer("image table", 16 * 256, wgpu::BufferUsages::STORAGE),
            entries: Vec::new(),
            generation: 0,
            copied: 0,
        }
    }

    /// sRGB views, then linear views.
    pub fn views(&self) -> Vec<wgpu::TextureView> {
        let view = |c: &Class, srgb: bool| {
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
        };
        let (plain, packed) = self.classes.split_at(SIZES.len());
        let (colors, normals) = packed.split_at(PACKED.len());
        let linear = plain.iter().chain(normals);
        let srgb = plain.iter().chain(colors).map(|c| view(c, true));
        srgb.chain(linear.map(|c| view(c, false))).collect()
    }

    pub fn write(&mut self, gpu: &Gpu, mips: &MipGenerator, id: u32, image: Image) {
        let mut image = fit(image);
        let (class, split) = loop {
            let need = image.width.max(image.height);
            let class = SIZES.iter().position(|&s| s >= need).unwrap();
            let split = split(SIZES[class], image.height);
            let here = self.placed.get(&id);
            let here = here.is_some_and(|p| (p.class, p.split) == (class, split));
            if here || class == 0 || !self.classes[class].full(gpu, split) {
                break (class, split);
            }
            image = shrink(image, 0.5);
        };
        let size = SIZES[class];
        let p = self.place(gpu, id, class, split, [image.width, image.height]);
        let texture = &self.classes[class].texture;
        let height = size >> split;
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: p.strip * height,
                    z: p.layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &pad(&image, [size, height]),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: size,
                height,
                depth_or_array_layers: 1,
            },
        );
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        let rows = p.strip * height..(p.strip + 1) * height;
        mips.generate(gpu, &mut encoder, texture, p.layer, rows);
        gpu.queue.submit([encoder.finish()]);
    }

    pub fn write_blocks(&mut self, gpu: &Gpu, id: u32, blocks: &Blocks) {
        let size = blocks.size;
        let class = PACKED.iter().position(|&s| s == size).unwrap();
        let kind = if blocks.normal { PACKED.len() } else { 0 };
        let class = SIZES.len() + kind + class;
        let split = split(size, blocks.height);
        let p = self.place(gpu, id, class, split, blocks.used);
        let mut rest = blocks.levels.as_slice();
        let mut mip = 0;
        while !rest.is_empty() {
            let side = (size >> mip).max(4);
            let height = (blocks.height >> mip).max(4);
            let (now, later) = rest.split_at((side * height) as usize);
            rest = later;
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.classes[class].texture,
                    mip_level: mip,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: p.strip * height,
                        z: p.layer,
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
                    height,
                    depth_or_array_layers: 1,
                },
            );
            mip += 1;
        }
    }

    /// Reserves room for an image, unless the image already has such room.
    fn place(&mut self, gpu: &Gpu, id: u32, class: usize, split: u32, used: [u32; 2]) -> Place {
        if let Some(&p) = self.placed.get(&id) {
            if (p.class, p.split) == (class, split) {
                return p;
            }
            self.free(id);
        }
        let c = &mut self.classes[class];
        let (layer, strip) = c.take(split).unwrap_or_else(|| {
            let old = c.texture.depth_or_array_layers();
            self.copied += c.layer() * u64::from(old);
            c.grow(
                gpu,
                old.min((old / 8).max((STEP / c.layer()) as u32).max(1)),
            );
            self.generation += 1;
            c.take(split).expect("the class just grew")
        });
        let p = Place {
            class,
            layer,
            split,
            strip,
        };
        self.placed.insert(id, p);
        self.set_entry(gpu, id, p, used);
        p
    }

    fn set_entry(&mut self, gpu: &Gpu, id: u32, p: Place, used: [u32; 2]) {
        let ix = id as usize;
        if self.entries.len() <= ix {
            self.entries.resize(ix + 1, [0.0; 4]);
        }
        let size = self.classes[p.class].texture.width() as f32;
        // Colors and normals share numbers, since the shader knows which.
        let views = SIZES.len() + PACKED.len();
        let view = if p.class < views {
            p.class
        } else {
            p.class - PACKED.len()
        } as u32;
        self.entries[ix] = [
            used[0] as f32 / size,
            used[1] as f32 / size,
            f32::from_bits(view | p.split << 8 | p.strip << 16),
            f32::from_bits(p.layer),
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
        if let Some(p) = self.placed.remove(&id) {
            self.classes[p.class].give(p);
        }
    }

    /// See [`crate::Renderer::reserve`].
    pub fn reserve(&mut self, gpu: &Gpu) {
        for c in &mut self.classes {
            let layers = c.texture.depth_or_array_layers();
            let free = c.free.len() as u32;
            let room = reserve(u64::from(layers - free) * c.layer()) / c.layer();
            let more = (room as u32).saturating_sub(free);
            if more > 0 && layers < c.most(gpu) {
                self.copied += c.layer() * u64::from(layers);
                c.grow(gpu, more);
                self.generation += 1;
            }
        }
    }

    pub fn bytes(&self) -> u64 {
        let layers = |c: &Class| u64::from(c.texture.depth_or_array_layers());
        self.classes.iter().map(|c| c.layer() * layers(c)).sum()
    }

    /// Bytes of layers that hold no image.
    pub fn spare(&self) -> impl Iterator<Item = (String, u64)> {
        self.classes.iter().map(|c| {
            let name = name(c.texture.width(), c.texture.format());
            (name, c.layer() * c.free.len() as u64)
        })
    }
}

/// Shrinks images larger than the largest class.
pub(crate) fn fit(image: Image) -> Image {
    let max = SIZES[SIZES.len() - 1];
    let long = image.width.max(image.height);
    if long <= max {
        return image;
    }
    shrink(image, max as f32 / long as f32)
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

/// Extends edge pixels to fill a larger image, so filtering does not bleed.
pub(crate) fn pad(image: &Image, [width, height]: [u32; 2]) -> Vec<u8> {
    let (w, h) = (image.width as usize, image.height as usize);
    let (width, height) = (width as usize, height as usize);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_suit_the_height() {
        assert_eq!([341, 96, 20].map(|h| split(2048, h)), [2, 4, 4]);
        assert_eq!([2048, 1100, 1024].map(|h| split(2048, h)), [0, 0, 1]);
    }
}
