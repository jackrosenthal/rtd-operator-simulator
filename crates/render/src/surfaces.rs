//! Texture arrays of the tiling surface library.

use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use anyhow::Result;
use block_compression::{BC7Settings, CompressionVariant, encode::compress_rgba8};
use rayon::prelude::*;
use rtd_core::{files, pack::data_dir};
use wgpu::{TextureFormat, TextureUsages, TextureViewDimension as Dim};

use crate::gpu::Gpu;
use crate::material::{Surface, srgb};
use crate::pass::view_of;
use crate::procedural;

/// Bump when the cooked bytes change for the same source.
const VERSION: u32 = 4;

/// One surface as square RGBA8 images: sRGB albedo, normal, and occlusion,
/// roughness, metallic, and height.
pub(crate) struct SurfaceImages {
    pub maps: [Vec<u8>; 3],
}

pub(crate) struct Library {
    pub views: [wgpu::TextureView; 3],
    pub bytes: u64,
}

impl Library {
    pub fn new(gpu: &Gpu, size: u32) -> Self {
        let size = size.next_power_of_two().max(4);
        let bc = gpu.caps.bc;
        let dir = data_dir();
        let cooked: Vec<Vec<u8>> = Surface::ALL
            .par_iter()
            .map(|&s| load(&dir, s, size, bc))
            .collect();
        let layers = Surface::ALL.len() as u32;
        let textures = [0, 1, 2].map(|map| {
            let side = map_size(map, size, bc);
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("surface library"),
                size: wgpu::Extent3d {
                    width: side,
                    height: side,
                    depth_or_array_layers: layers,
                },
                mip_level_count: side.ilog2() + 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: match (map, bc) {
                    (0, true) => TextureFormat::Bc7RgbaUnormSrgb,
                    (0, false) => TextureFormat::Rgba8UnormSrgb,
                    (1, true) => TextureFormat::Bc5RgUnorm,
                    (1, false) => TextureFormat::Rg8Unorm,
                    (_, true) => TextureFormat::Bc7RgbaUnorm,
                    (_, false) => TextureFormat::Rgba8Unorm,
                },
                usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                view_formats: &[],
            })
        });
        let mut bytes = 0;
        for (layer, data) in cooked.iter().enumerate() {
            let mut rest = data.as_slice();
            for (map, texture) in textures.iter().enumerate() {
                for mip in 0..texture.mip_level_count() {
                    let (side, row, len) = level(map, texture.width() >> mip, bc);
                    let (now, later) = rest.split_at(len);
                    rest = later;
                    gpu.queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture,
                            mip_level: mip,
                            origin: wgpu::Origin3d {
                                x: 0,
                                y: 0,
                                z: layer as u32,
                            },
                            aspect: wgpu::TextureAspect::All,
                        },
                        now,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(row),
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
            bytes += data.len() as u64;
        }
        let views = textures.map(|t| view_of(&t, Dim::D2Array, 0..t.mip_level_count(), 0..layers));
        Self { views, bytes }
    }
}

/// Without block compression, occlusion and roughness take half the size.
fn map_size(map: usize, size: u32, bc: bool) -> u32 {
    if map == 2 && !bc { size / 2 } else { size }
}

/// Side in texels, bytes per row, and bytes of a mip level.
fn level(map: usize, size: u32, bc: bool) -> (u32, u32, usize) {
    if bc {
        let blocks = size.div_ceil(4);
        (blocks * 4, blocks * 16, (blocks * blocks * 16) as usize)
    } else {
        let texel = if map == 1 { 2 } else { 4 };
        (size, size * texel, (size * size * texel) as usize)
    }
}

/// `rtd-sim` under the platform's cache directory.
fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .map(PathBuf::from)
        .or_else(|| {
            let folder = if cfg!(target_os = "macos") {
                "Library/Caches"
            } else {
                ".cache"
            };
            std::env::home_dir().map(|h| h.join(folder))
        })
        .unwrap_or_default()
        .join("rtd-sim")
}

/// Every mip level of the three maps in turn, from the cache when current.
fn load(data: &Path, s: Surface, size: u32, bc: bool) -> Vec<u8> {
    let source = data.join("assets/textures").join(s.name());
    let mut key = DefaultHasher::new();
    (VERSION, format!("{:?}", s.info())).hash(&mut key);
    for name in ["color", "normal", "orm"] {
        files::stamp(&source.join(format!("{name}.png"))).hash(&mut key);
    }
    let prefix = format!("{}-{size}-{}-", s.name(), if bc { "bc" } else { "rgba" });
    let dir = cache_dir().join("textures");
    let path = dir.join(format!("{prefix}{:016x}.bin", key.finish()));
    let len: usize = (0..3)
        .map(|map| {
            let side = map_size(map, size, bc);
            let mips = 0..=side.ilog2();
            mips.map(|m| level(map, side >> m, bc).2).sum::<usize>()
        })
        .sum();
    if let Ok(bytes) = fs::read(&path)
        && bytes.len() == len
    {
        return bytes;
    }
    let images = photographed(&source, s, size).unwrap_or_else(|e| {
        tracing::debug!("{} is procedural: {e}", s.name());
        procedural::generate(s, size)
    });
    let bytes = cook(images, size, bc);
    if let Err(e) = store(&dir, &prefix, &path, &bytes) {
        tracing::warn!("caching {}: {e}", s.name());
    }
    bytes
}

fn store(dir: &Path, prefix: &str, path: &PathBuf, bytes: &[u8]) -> Result<()> {
    fs::create_dir_all(dir)?;
    for old in fs::read_dir(dir)?.flatten() {
        if old.file_name().to_string_lossy().starts_with(prefix) {
            fs::remove_file(old.path())?;
        }
    }
    let part = path.with_extension(format!("{}.part", std::process::id()));
    fs::write(&part, bytes)?;
    Ok(fs::rename(part, path)?)
}

/// Reads the images that `rtd-data` writes, and shifts the averages to the
/// surface's color and roughness.
fn photographed(dir: &Path, s: Surface, size: u32) -> Result<SurfaceImages> {
    let read = |name: &str| -> Result<Vec<u8>> {
        let mut image =
            image::load_from_memory(&files::read(&dir.join(format!("{name}.png")))?)?.into_rgba8();
        if image.dimensions() != (size, size) {
            image = image::imageops::thumbnail(&image, size, size);
        }
        Ok(image.into_raw())
    };
    let info = s.info();
    let (mut color, normal, mut orm) = (read("color")?, read("normal")?, read("orm")?);
    let count = (size * size) as f32;
    let linear: Vec<f32> = (0..256).map(|v| srgb(v)[2]).collect();
    let goal = srgb(info.color);
    // The photo shows a polished floor, blotchier than cast walls and ceilings.
    let contrast = if s == Surface::ConcreteWall { 0.4 } else { 1.0 };
    for (c, goal) in goal.iter().enumerate() {
        let texels = || color.iter().skip(c).step_by(4);
        let mean = texels().map(|&v| linear[v as usize]).sum::<f32>() / count;
        let table: Vec<u8> = linear
            .iter()
            .map(|v| encode((mean + (v - mean) * contrast) * goal / mean.max(1e-3)))
            .collect();
        for v in color.iter_mut().skip(c).step_by(4) {
            *v = table[*v as usize];
        }
    }
    let texels = orm.as_chunks_mut::<4>().0;
    let rough = texels.iter().map(|t| f32::from(t[1])).sum::<f32>() / count / 255.0;
    let (lo, hi) = texels
        .iter()
        .fold((255, 0), |(lo, hi), t| (t[3].min(lo), t[3].max(hi)));
    let span = f32::from(hi - lo.min(hi)).max(1.0);
    for t in texels {
        t[1] = (f32::from(t[1]) * info.rough / rough.max(0.05)).min(255.0) as u8;
        if info.metal == 0.0 {
            t[2] = 0;
        }
        t[3] = (f32::from(t[3] - lo) / span * 255.0) as u8;
    }
    Ok(SurfaceImages {
        maps: [color, normal, orm],
    })
}

/// Linear light to an sRGB byte.
pub(crate) fn encode(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let v = if c < 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (v * 255.0 + 0.5) as u8
}

fn cook(images: SurfaceImages, size: u32, bc: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for (map, mut image) in images.maps.into_iter().enumerate() {
        let mut side = size;
        let variant = match map {
            0 => CompressionVariant::BC7(BC7Settings::opaque_ultra_fast()),
            1 => CompressionVariant::BC5,
            _ => CompressionVariant::BC7(BC7Settings::alpha_ultrafast()),
        };
        if map_size(map, size, bc) < size {
            image = halve(&image, side as usize, false);
            side /= 2;
        }
        loop {
            if bc {
                out.extend(compress(&image, [side; 2], variant));
            } else if map == 1 {
                out.extend(image.as_chunks::<4>().0.iter().flat_map(|t| [t[0], t[1]]));
            } else {
                out.extend(&image);
            }
            if side == 1 {
                break;
            }
            image = halve(&image, side as usize, map == 0);
            side /= 2;
        }
    }
    out
}

/// A mip chain of BC5 blocks for normals, or BC3 blocks for colors.  Strips
/// end at one row of blocks.
pub(crate) fn compress_mips(mut rgba: Vec<u8>, size: [u32; 2], normal: bool) -> Vec<u8> {
    let [mut width, mut height] = size;
    let variant = match normal {
        true => CompressionVariant::BC5,
        false => CompressionVariant::BC3,
    };
    let last = if width == height { 1 } else { 4 };
    let mut out = Vec::with_capacity((width * height) as usize * 4 / 3 + 64);
    loop {
        out.extend(compress(&rgba, [width, height], variant));
        if height == last {
            return out;
        }
        rgba = halve(&rgba, width as usize, !normal);
        width /= 2;
        height /= 2;
    }
}

fn compress(rgba: &[u8], [w, h]: [u32; 2], variant: CompressionVariant) -> Vec<u8> {
    // Levels below one block repeat to fill the block.
    let (width, height) = (w.max(4), h.max(4));
    let mut blocks = vec![0; variant.blocks_byte_size(width, height)];
    let mut run = |data: &[u8]| {
        compress_rgba8(variant, data, &mut blocks, width, height, width * 4);
    };
    if (w, h) == (width, height) {
        run(rgba);
    } else {
        let texel = |i: u32| {
            let (x, y) = (i % width % w, i / width % h);
            let at = ((y * w + x) * 4) as usize;
            [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
        };
        run(&(0..width * height).flat_map(texel).collect::<Vec<u8>>());
    }
    blocks
}

/// Averages 2 x 2 texels of an image `size` wide, in linear light when `srgb`.
fn halve(src: &[u8], size: usize, srgb: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(src.len() / 4);
    for y in 0..src.len() / size / 8 {
        for x in 0..size / 2 {
            for c in 0..4 {
                let at =
                    |dx: usize, dy: usize| src[((y * 2 + dy) * size + x * 2 + dx) * 4 + c] as f32;
                let four = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
                // A gamma of 2 is close enough to sRGB for averaging.
                let v = if srgb && c < 3 {
                    (four.iter().map(|v| v * v).sum::<f32>() / 4.0).sqrt()
                } else {
                    four.iter().sum::<f32>() / 4.0
                };
                out.push((v + 0.5) as u8);
            }
        }
    }
    out
}
