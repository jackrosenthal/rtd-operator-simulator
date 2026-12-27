//! Textures sized to a view.

use wgpu::{TextureFormat, TextureUsages, TextureViewDimension as Dim};

use crate::frame::{DEPTH, HDR};
use crate::gpu::Gpu;
use crate::pass::{TextureSpec, view, view_of};

pub(crate) const ALBEDO: TextureFormat = TextureFormat::Rgba8UnormSrgb;
pub(crate) const NORMAL: TextureFormat = TextureFormat::Rgba16Float;
pub(crate) const MATERIAL: TextureFormat = TextureFormat::Rgba8Unorm;
pub(crate) const RAY_SHADOW: TextureFormat = TextureFormat::Rgba8Unorm;
pub(crate) const MOTION: TextureFormat = TextureFormat::Rg16Float;

pub(crate) struct Surfaces {
    pub size: (u32, u32),
    pub albedo: wgpu::TextureView,
    pub normal: wgpu::TextureView,
    pub material: wgpu::TextureView,
    pub motion: wgpu::TextureView,
    /// Light which surfaces give off, until the lighting pass has read that;
    /// then a copy of `hdr` that glass refracts.
    pub emissive_texture: wgpu::Texture,
    pub emissive: wgpu::TextureView,
    pub depth: wgpu::TextureView,
    pub hdr_texture: wgpu::Texture,
    pub hdr: wgpu::TextureView,
}

impl Surfaces {
    pub fn new(gpu: &Gpu, (w, h): (u32, u32)) -> Self {
        let target = |format, label| {
            view(
                &TextureSpec::new(w, h, format, TextureUsages::RENDER_ATTACHMENT)
                    .create(gpu, label),
            )
        };
        let copy = |label, usage| {
            TextureSpec::new(w, h, HDR, TextureUsages::RENDER_ATTACHMENT | usage).create(gpu, label)
        };
        let hdr_texture = copy("hdr", TextureUsages::COPY_SRC);
        let emissive_texture = copy("emissive", TextureUsages::COPY_DST);
        Self {
            size: (w, h),
            albedo: target(ALBEDO, "albedo"),
            normal: target(NORMAL, "normal"),
            material: target(MATERIAL, "material"),
            motion: target(MOTION, "motion"),
            emissive: view(&emissive_texture),
            emissive_texture,
            depth: target(DEPTH, "depth"),
            hdr: view(&hdr_texture),
            hdr_texture,
        }
    }
}

/// The last two finished pictures, at the size of the output.
pub(crate) struct History {
    pub size: (u32, u32),
    pub images: [wgpu::TextureView; 2],
}

impl History {
    pub fn new(gpu: &Gpu, size: (u32, u32)) -> Self {
        let attach = TextureUsages::RENDER_ATTACHMENT;
        Self {
            size,
            images: ["history a", "history b"]
                .map(|l| view(&TextureSpec::new(size.0, size.1, HDR, attach).create(gpu, l))),
        }
    }
}

pub(crate) const BLOOM_LEVELS: u32 = 6;

/// Targets of the ray-traced passes.
pub(crate) struct RayTargets {
    /// Shares of the sun and of lamps that arrive.
    pub shadow: [wgpu::TextureView; 2],
    /// Bounced light at half resolution: new, blurred, and gathered over
    /// frames, whose alpha counts the frames.
    pub gather: [wgpu::TextureView; 2],
    pub kept: [wgpu::TextureView; 2],
    /// Reflections averaged over frames, for this frame and the last in turns.
    pub mirrored: [wgpu::TextureView; 2],
}

/// Extra targets of the main view.
pub(crate) struct Screen {
    pub ao: [wgpu::TextureView; 2],
    pub reflections: [wgpu::TextureView; 2],
    pub rays: Option<RayTargets>,
    pub bloom: Vec<wgpu::TextureView>,
    pub bloom_size: (u32, u32),
    pub fog: wgpu::TextureView,
    pub fog_size: (u32, u32, u32),
}

impl Screen {
    pub fn new(gpu: &Gpu, (w, h): (u32, u32), rays: bool) -> Self {
        let attach = TextureUsages::RENDER_ATTACHMENT;
        let make =
            |w, h, format, label| view(&TextureSpec::new(w, h, format, attach).create(gpu, label));
        let half = (w.div_ceil(2), h.div_ceil(2));
        let bloom = TextureSpec {
            mips: BLOOM_LEVELS.min(half.0.max(half.1).ilog2()),
            ..TextureSpec::new(half.0, half.1, HDR, attach)
        }
        .create(gpu, "bloom");
        let bloom: Vec<_> = (0..bloom.mip_level_count())
            .map(|i| view_of(&bloom, Dim::D2, i..i + 1, 0..1))
            .collect();
        // Sharing the first level of bloom is a suspect for seams on AMD.
        let spare = make(half.0, half.1, HDR, "blur");
        let fog_size = (w.div_ceil(12), h.div_ceil(12), 48);
        let fog = TextureSpec {
            size: fog_size,
            volume: true,
            ..TextureSpec::new(1, 1, HDR, TextureUsages::STORAGE_BINDING)
        }
        .create(gpu, "fog");
        Self {
            ao: [make(half.0, half.1, HDR, "ao"), spare.clone()],
            reflections: [spare, make(half.0, half.1, HDR, "reflections")],
            rays: rays.then(|| RayTargets {
                shadow: ["ray shadow", "ray shadow blur"].map(|l| make(w, h, RAY_SHADOW, l)),
                gather: ["bounces", "bounces blur"].map(|l| make(half.0, half.1, HDR, l)),
                kept: ["bounces a", "bounces b"].map(|l| make(half.0, half.1, HDR, l)),
                mirrored: ["mirrored a", "mirrored b"].map(|l| make(half.0, half.1, HDR, l)),
            }),
            bloom,
            bloom_size: half,
            fog: view(&fog),
            fog_size,
        }
    }
}
