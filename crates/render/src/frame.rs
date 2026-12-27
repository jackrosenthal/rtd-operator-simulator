//! Bind groups shared by the passes: frame values, views, and samplers.

use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use wgpu::{BufferUsages, FilterMode, ShaderStages, TextureViewDimension as Dim};

use crate::camera::Camera;
use crate::draws::{Draws, split};
use crate::gpu::Gpu;
use crate::pass::{Res, Slot, bind, layout};

pub(crate) const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub(crate) const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

pub(crate) const FEATURE_AO: u32 = 1;
pub(crate) const FEATURE_REFLECTIONS: u32 = 2;
pub(crate) const FEATURE_VOLUMETRICS: u32 = 4;
pub(crate) const FEATURE_TEMPORAL: u32 = 8;
pub(crate) const FEATURE_PRECIPITATION_MAP: u32 = 16;
pub(crate) const FEATURE_PROBES: u32 = 32;
pub(crate) const FEATURE_RELIEF: u32 = 64;
pub(crate) const FEATURE_RAY_SUN: u32 = 128;
pub(crate) const FEATURE_RAY_LAMPS: u32 = 256;
pub(crate) const FEATURE_RAY_REFLECTIONS: u32 = 512;
pub(crate) const FEATURE_RAY_BOUNCES: u32 = 1024;
pub(crate) const FEATURE_FULL: u32 = 2048;
pub(crate) const FEATURE_RAYS_PARTIAL: u32 = 4096;

/// Clouds of mist per frame; matches `frame.wgsl`.
pub(crate) const SPRAYS: usize = 16;

/// Mirrors `Frame` in `frame.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct FrameUniform {
    pub sun_dir: [f32; 3],
    pub time: f32,
    pub moon_dir: [f32; 3],
    pub moon_phase: f32,
    pub stars: [[f32; 4]; 3],
    pub clouds: f32,
    pub cirrus: f32,
    pub visibility: f32,
    pub rain: f32,
    pub snow: f32,
    pub wetness: f32,
    pub snow_cover: f32,
    pub windows_lit: f32,
    pub wind: [f32; 2],
    pub cloud_offset: [f32; 2],
    pub cell: [i32; 3],
    pub index: u32,
    pub offset: [f32; 3],
    pub dt: f32,
    pub cascades: [Mat4; 4],
    pub cascade_texel: [f32; 4],
    pub cascade_depth: [f32; 4],
    pub spots: [Mat4; 8],
    pub precipitation: Mat4,
    pub cascade_count: u32,
    pub light_count: u32,
    pub features: u32,
    pub reset: u32,
    pub exposure_offset: f32,
    pub altitude: f32,
    pub windshield: [f32; 2],
    pub wiper_shape: [[f32; 4]; 2],
    pub wiper_sweep: [[f32; 4]; 2],
    pub sky_phase: u32,
    pub sky_phases: u32,
    pub motion_blur: f32,
    pub bloom: f32,
    pub sharpen: f32,
    pub volume_far: f32,
    pub precipitation_depth: f32,
    pub city_glow: f32,
    pub key_dir: [f32; 3],
    pub key_is_moon: f32,
    pub dormant: f32,
    pub grass: u32,
    /// Meters to the end of the lamp map's light, or 0 without any.
    pub lamps: u32,
    pub probe_turns: u32,
    pub probe_rays: u32,
    pub glint_count: u32,
    pub spray_count: u32,
    pub resized: f32,
    pub drawn: [f32; 2],
    pub drawn_before: [f32; 2],
    pub probe_origin: [[f32; 4]; 3],
    pub probe_before: [[f32; 4]; 3],
    pub probe_cell: [[i32; 4]; 3],
    pub relief: [f32; 4],
    pub cab_before: Mat4,
    pub cabin: Cabin,
    pub spray: [[[f32; 4]; 2]; SPRAYS],
}

/// The cabin nearest the main camera, with the image that [`Room`] describes.
///
/// [`Room`]: crate::Room
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Cabin {
    /// Rows which take camera-relative positions into the mesh, with y from
    /// the middle of the room.
    pub space: [[f32; 4]; 3],
    /// Back, half of the width, floor, and ceiling.
    pub room: [f32; 4],
    /// Along x and z.
    pub center: [f32; 2],
    /// `NONE` far from any cabin.
    pub image: u32,
    /// Brightness of the lamps.
    pub lamps: f32,
}

impl Cabin {
    /// `None` far from any cabin.
    pub fn matrix(&self) -> Option<Mat4> {
        let [x, y, z] = self.space;
        let m = Mat4::from_cols_array_2d(&[x, y, z, [0.0, 0.0, 0.0, 1.0]]).transpose();
        (m.determinant() != 0.0).then_some(m)
    }
}

/// Mirrors `View` in `view.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct ViewUniform {
    pub view_proj: Mat4,
    pub inv_view_proj: Mat4,
    pub clean_view_proj: Mat4,
    pub prev_view_proj: Mat4,
    pub rotation: Mat4,
    pub cell: [i32; 3],
    pub near: f32,
    pub offset: [f32; 3],
    pub tan_half_fov: f32,
    pub prev_cell: [i32; 3],
    pub aspect: f32,
    pub prev_offset: [f32; 3],
    pub kind: u32,
    pub size: [f32; 2],
    pub jitter: [f32; 2],
    pub to_main: [f32; 3],
    pub footprint: f32,
}

impl ViewUniform {
    /// `jitter` in pixels.
    pub fn camera(
        camera: &Camera,
        prev: &Camera,
        aspect: f32,
        size: (u32, u32),
        jitter: [f32; 2],
    ) -> Self {
        let rotation = camera.view();
        let clean = camera.projection(aspect) * rotation;
        let nudge = Mat4::from_translation(glam::Vec3::new(
            jitter[0] * 2.0 / size.0 as f32,
            -jitter[1] * 2.0 / size.1 as f32,
            0.0,
        ));
        let view_proj = nudge * clean;
        let (cell, offset) = split(camera.position);
        let (prev_cell, prev_offset) = split(prev.position);
        Self {
            view_proj,
            inv_view_proj: view_proj.inverse(),
            clean_view_proj: clean,
            prev_view_proj: prev.projection(aspect) * prev.view(),
            rotation,
            cell: cell.to_array(),
            near: camera.near,
            offset: offset.to_array(),
            tan_half_fov: (camera.fov_y * 0.5).tan(),
            prev_cell: prev_cell.to_array(),
            aspect,
            prev_offset: prev_offset.to_array(),
            kind: 0,
            size: [size.0 as f32, size.1 as f32],
            jitter,
            to_main: [0.0; 3],
            footprint: 1.0,
        }
    }

    /// Orthographic or spot light view from `origin`.
    pub fn light(origin: glam::DVec3, matrix: Mat4) -> Self {
        let camera = Camera {
            position: origin,
            ..Camera::default()
        };
        Self {
            view_proj: matrix,
            clean_view_proj: matrix,
            inv_view_proj: Mat4::IDENTITY,
            kind: 2,
            ..Self::camera(&camera, &camera, 1.0, (1, 1), [0.0; 2])
        }
    }
}

pub(crate) const VIEW_STRIDE: u64 = 512;
pub(crate) const STATE_SIZE: u64 = 16 * 14;

pub(crate) struct Shared {
    pub uniform: wgpu::Buffer,
    /// Read by shaders.
    pub state: wgpu::Buffer,
    /// Written by compute, then copied to `state`.
    pub state_out: wgpu::Buffer,
    pub views: wgpu::Buffer,
    pub frame_layout: wgpu::BindGroupLayout,
    pub view_layout: wgpu::BindGroupLayout,
    clamp: wgpu::Sampler,
    repeat: wgpu::Sampler,
    shadow: wgpu::Sampler,
    point: wgpu::Sampler,
    surface: wgpu::Sampler,
}

impl Shared {
    pub fn new(gpu: &Gpu, anisotropy: u16) -> Self {
        let sampler = |address, filter, compare, anisotropy_clamp| {
            gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: address,
                address_mode_v: address,
                address_mode_w: address,
                mag_filter: filter,
                min_filter: filter,
                mipmap_filter: match filter {
                    FilterMode::Linear => wgpu::MipmapFilterMode::Linear,
                    FilterMode::Nearest => wgpu::MipmapFilterMode::Nearest,
                },
                compare,
                anisotropy_clamp,
                ..Default::default()
            })
        };
        use wgpu::AddressMode::{ClampToEdge, Repeat};
        let all = ShaderStages::all();
        let all = all & (ShaderStages::VERTEX_FRAGMENT | ShaderStages::COMPUTE);
        let state = |label| {
            let b = gpu.buffer(label, STATE_SIZE, BufferUsages::STORAGE);
            let mut init = [0f32; 48];
            init[0] = 1e-3;
            init[1] = 1e-3;
            init[3] = 1.0;
            gpu.queue.write_buffer(&b, 0, bytemuck::cast_slice(&init));
            b
        };
        Self {
            uniform: gpu.buffer(
                "frame",
                size_of::<FrameUniform>() as u64,
                BufferUsages::UNIFORM,
            ),
            state: state("state"),
            state_out: state("state out"),
            views: gpu.buffer("views", VIEW_STRIDE * 32, BufferUsages::UNIFORM),
            frame_layout: layout(
                gpu,
                "frame",
                all,
                &[
                    Slot::Uniform,
                    Slot::Storage,
                    Slot::Filtering,
                    Slot::Filtering,
                    Slot::Comparison,
                    Slot::Nearest,
                    Slot::Filtering,
                    Slot::Tex(Dim::D3),
                    Slot::Depth(Dim::D2),
                    Slot::Tex(Dim::D2),
                ],
            ),
            view_layout: layout(gpu, "view", all, &[Slot::UniformAt, Slot::StorageAt]),
            clamp: sampler(ClampToEdge, FilterMode::Linear, None, 1),
            repeat: sampler(Repeat, FilterMode::Linear, None, 1),
            shadow: sampler(
                ClampToEdge,
                FilterMode::Linear,
                Some(wgpu::CompareFunction::GreaterEqual),
                1,
            ),
            point: sampler(ClampToEdge, FilterMode::Nearest, None, 1),
            surface: sampler(Repeat, FilterMode::Linear, None, anisotropy.max(1)),
        }
    }

    pub fn frame_group(
        &self,
        gpu: &Gpu,
        noise: &wgpu::TextureView,
        [precipitation, cover]: [&wgpu::TextureView; 2],
    ) -> wgpu::BindGroup {
        bind(
            gpu,
            &self.frame_layout,
            &[
                Res::Buf(&self.uniform),
                Res::Buf(&self.state),
                Res::Samp(&self.clamp),
                Res::Samp(&self.repeat),
                Res::Samp(&self.shadow),
                Res::Samp(&self.point),
                Res::Samp(&self.surface),
                Res::View(noise),
                Res::View(precipitation),
                Res::View(cover),
            ],
        )
    }

    pub fn view_group(&self, gpu: &Gpu, draws: &Draws) -> wgpu::BindGroup {
        bind(
            gpu,
            &self.view_layout,
            &[
                Res::Window(&self.views, size_of::<ViewUniform>() as u64),
                Res::Window(&draws.visible, draws.visible_size()),
            ],
        )
    }

    pub fn publish_state(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.copy_buffer_to_buffer(&self.state_out, 0, &self.state, 0, STATE_SIZE);
    }
}

/// Dynamic offsets of the view group.
pub(crate) fn offsets(draws: &Draws, view: usize) -> [u32; 2] {
    [view as u32 * VIEW_STRIDE as u32, draws.visible_offset(view)]
}
