use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use wgpu::ShaderStages;

use crate::camera::Camera;
use crate::cull::Culling;
use crate::draws::{CullView, Draws, split};
use crate::geometry::Geometry;
use crate::gpu::Gpu;
use crate::images::Images;
use crate::material::{Bucket, Surface, srgb};
use crate::mips::MipGenerator;
use crate::scene::Scene;
use crate::settings::Settings;
use crate::target::Target;
use crate::uploader::{Command, Uploader, Vertex};

pub use crate::uploader::MeshHandle;

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Counts for the last frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub instances: u32,
    /// Draws with at least one visible instance, over every view.
    pub draws: u32,
    pub triangles: u64,
    pub gpu_bytes: u64,
}

/// Passed to the UI callback, which draws over the finished frame.
pub struct Ui<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub target: Target<'a>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct ViewUniform {
    view_proj: Mat4,
    inv_view_proj: Mat4,
    clean_view_proj: Mat4,
    prev_view_proj: Mat4,
    rotation: Mat4,
    cell: [i32; 3],
    near: f32,
    offset: [f32; 3],
    tan_half_fov: f32,
    prev_cell: [i32; 3],
    aspect: f32,
    prev_offset: [f32; 3],
    kind: u32,
    size: [f32; 2],
    jitter: [f32; 2],
    pad: [f32; 4],
}

pub struct Renderer {
    gpu: Gpu,
    pub settings: Settings,
    uploader: Uploader,
    images: Images,
    mips: MipGenerator,
    geometry: Geometry,
    draws: Draws,
    culling: Culling,
    materials: wgpu::Buffer,
    pipelines: Option<(wgpu::TextureFormat, [wgpu::RenderPipeline; Bucket::COUNT])>,
    layouts: [wgpu::BindGroupLayout; 3],
    view_buffer: wgpu::Buffer,
    sun: wgpu::Buffer,
    surface_colors: wgpu::Buffer,
    depth: Option<wgpu::TextureView>,
    depth_size: (u32, u32),
}

impl Renderer {
    pub fn new(gpu: Gpu, settings: Settings) -> Self {
        let s = wgpu::BufferUsages::STORAGE;
        let u = wgpu::BufferUsages::UNIFORM;
        let storage = |b, vis| {
            buffer_entry(
                b,
                vis,
                wgpu::BufferBindingType::Storage { read_only: true },
                false,
            )
        };
        let both = ShaderStages::VERTEX_FRAGMENT;
        let uniform = wgpu::BufferBindingType::Uniform;
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            gpu.device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some(label),
                    entries,
                })
        };
        let layouts = [
            layout(
                "frame",
                &[buffer_entry(0, both, uniform, false), storage(1, both)],
            ),
            layout(
                "view",
                &[
                    buffer_entry(0, both, uniform, false),
                    buffer_entry(
                        1,
                        ShaderStages::VERTEX,
                        wgpu::BufferBindingType::Storage { read_only: true },
                        true,
                    ),
                ],
            ),
            layout(
                "scene",
                &(0..9).map(|b| storage(b, both)).collect::<Vec<_>>(),
            ),
        ];
        let colors: Vec<[f32; 4]> = Surface::ALL
            .iter()
            .map(|s| {
                let c = srgb(s.info().color);
                [c[0], c[1], c[2], 1.0]
            })
            .collect();
        let surface_colors = gpu.buffer("surface colors", colors.len() as u64 * 16, s);
        gpu.queue
            .write_buffer(&surface_colors, 0, bytemuck::cast_slice(&colors));
        Self {
            uploader: Uploader::default(),
            images: Images::new(&gpu),
            mips: MipGenerator::new(&gpu),
            geometry: Geometry::new(&gpu),
            draws: Draws::new(&gpu),
            culling: Culling::new(&gpu),
            materials: gpu.buffer("materials", 65536, s),
            pipelines: None,
            layouts,
            view_buffer: gpu.buffer("view", size_of::<ViewUniform>() as u64, u),
            sun: gpu.buffer("sun", 16, u),
            surface_colors,
            depth: None,
            depth_size: (0, 0),
            gpu,
            settings,
        }
    }

    pub fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    /// Clone to register materials and meshes from other threads.
    pub fn uploader(&self) -> &Uploader {
        &self.uploader
    }

    /// Uploads everything queued, ignoring the budget; for captures and
    /// loading screens.
    pub fn flush_uploads(&mut self) {
        self.upload(u64::MAX);
    }

    fn upload(&mut self, budget: u64) {
        for command in self.uploader.take(budget) {
            match command {
                Command::Mesh(id, mesh) => self.geometry.insert(&self.gpu, id, mesh),
                Command::FreeMesh(id) => self.geometry.remove(id),
                Command::Image(id, image) => self.images.write(&self.gpu, &self.mips, id, image),
                Command::FreeImage(id) => self.images.free(id),
            }
        }
        let materials = self.uploader.materials();
        crate::draws::ensure(
            &self.gpu,
            &mut self.materials,
            size_of_val(&*materials) as u64,
        );
        self.gpu
            .queue
            .write_buffer(&self.materials, 0, bytemuck::cast_slice(&materials));
    }

    /// Renders one frame.  `dt` is the seconds since the previous frame; `ui`
    /// draws on top, e.g., with `egui_wgpu::Renderer`.
    pub fn render(
        &mut self,
        scene: &mut Scene,
        camera: &Camera,
        dt: f32,
        target: Target<'_>,
        ui: impl FnOnce(&mut Ui<'_>),
    ) {
        let _ = dt;
        self.upload(self.settings.upload_budget);
        self.draws.update(&self.gpu, scene, &mut self.geometry);
        let gpu = self.gpu.clone();
        let aspect = target.width as f32 / target.height as f32;
        let mut views = [CullView::new(
            camera.position,
            &camera.planes(aspect),
            &Bucket::ALL,
            camera.position,
            1.0 / (camera.fov_y * 0.5).tan(),
        )];
        self.draws.prepare_views(&gpu, &mut views);
        let uniform = view_uniform(camera, camera, aspect, [target.width, target.height]);
        gpu.queue
            .write_buffer(&self.view_buffer, 0, bytemuck::bytes_of(&uniform));
        let sun = scene.environment.celestial().sun;
        gpu.queue
            .write_buffer(&self.sun, 0, bytemuck::bytes_of(&sun.extend(0.0)));

        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        if gpu.caps.gpu_culling {
            self.culling.run(&gpu, &mut encoder, &self.draws, 1, None);
        } else {
            self.draws.cull_on_cpu(&gpu, scene, &self.geometry, &views);
        }
        self.forward(&gpu, &mut encoder, target);
        ui(&mut Ui {
            device: &gpu.device,
            queue: &gpu.queue,
            encoder: &mut encoder,
            target,
        });
        gpu.queue.submit([encoder.finish()]);
        scene.lines.clear();
    }

    fn forward(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, target: Target<'_>) {
        if self.depth.is_none() || self.depth_size != (target.width, target.height) {
            self.depth_size = (target.width, target.height);
            let t = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("depth"),
                size: wgpu::Extent3d {
                    width: target.width,
                    height: target.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            self.depth = Some(t.create_view(&Default::default()));
        }
        if self.pipelines.as_ref().is_none_or(|p| p.0 != target.format) {
            self.pipelines = Some((target.format, self.build_pipelines(target.format)));
        }
        let bind = |layout, entries: &[wgpu::BindGroupEntry<'_>]| {
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout,
                entries,
            })
        };
        let d = &self.draws;
        let frame = bind(
            &self.layouts[0],
            &buffers(&[&self.sun, &self.surface_colors]),
        );
        let view = bind(
            &self.layouts[1],
            &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.view_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &d.visible,
                        offset: 0,
                        size: wgpu::BufferSize::new(d.visible_size()),
                    }),
                },
            ],
        );
        let scene = bind(
            &self.layouts[2],
            &buffers(&[
                &d.instances,
                &d.lods,
                &self.materials,
                &self.images.table,
                self.geometry.skin(),
                self.geometry.morphs(),
                &d.poses,
                &d.bones,
                &d.figures,
            ]),
        );
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("forward"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.5,
                        g: 0.68,
                        b: 0.9,
                        a: 1.0,
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: self.depth.as_ref().unwrap(),
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_bind_group(0, &frame, &[]);
        pass.set_bind_group(1, &view, &[0]);
        pass.set_bind_group(2, &scene, &[]);
        pass.set_vertex_buffer(0, self.geometry.vertices().slice(..));
        pass.set_index_buffer(self.geometry.indices().slice(..), wgpu::IndexFormat::Uint32);
        for b in Bucket::ALL {
            pass.set_pipeline(&self.pipelines.as_ref().unwrap().1[b as usize]);
            self.draws.draw(gpu, &mut pass, 0, b);
        }
    }

    fn build_pipelines(
        &self,
        format: wgpu::TextureFormat,
    ) -> [wgpu::RenderPipeline; Bucket::COUNT] {
        let source = [
            include_str!("shaders/view.wgsl"),
            include_str!("shaders/scene.wgsl"),
            include_str!("shaders/simple.wgsl"),
        ]
        .concat();
        let module = self
            .gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("simple"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
        let [a, b, c] = &self.layouts;
        let layout = self
            .gpu
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("simple"),
                bind_group_layouts: &[Some(a), Some(b), Some(c)],
                immediate_size: 0,
            });
        Bucket::ALL.map(|bucket| {
            self.gpu
                .device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("simple"),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some("vs"),
                        compilation_options: Default::default(),
                        buffers: &[Some(VERTEX_LAYOUT)],
                    },
                    primitive: wgpu::PrimitiveState {
                        cull_mode: (bucket != Bucket::Cutout).then_some(wgpu::Face::Back),
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: DEPTH,
                        depth_write_enabled: Some(matches!(
                            bucket,
                            Bucket::Opaque | Bucket::Cutout
                        )),
                        depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some("fs"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
        })
    }

    pub fn stats(&self) -> Stats {
        let d = self.draws.stats;
        Stats {
            instances: d.instances,
            draws: d.draws,
            triangles: d.triangles,
            gpu_bytes: self.geometry.bytes() + self.draws.bytes() + self.images.bytes(),
        }
    }
}

pub(crate) const VERTEX_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<Vertex>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![
        0 => Float32x3, 1 => Snorm16x2, 2 => Snorm16x2, 3 => Float32x2, 4 => Unorm8x4, 5 => Uint32
    ],
};

fn buffer_entry(
    binding: u32,
    visibility: ShaderStages,
    ty: wgpu::BufferBindingType,
    has_dynamic_offset: bool,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset,
            min_binding_size: None,
        },
        count: None,
    }
}

fn buffers<'a>(list: &[&'a wgpu::Buffer]) -> Vec<wgpu::BindGroupEntry<'a>> {
    list.iter()
        .enumerate()
        .map(|(i, b)| wgpu::BindGroupEntry {
            binding: i as u32,
            resource: b.as_entire_binding(),
        })
        .collect()
}

fn view_uniform(camera: &Camera, prev: &Camera, aspect: f32, size: [u32; 2]) -> ViewUniform {
    let rotation = camera.view();
    let view_proj = camera.projection(aspect) * rotation;
    let (cell, offset) = split(camera.position);
    let (prev_cell, prev_offset) = split(prev.position);
    ViewUniform {
        view_proj,
        inv_view_proj: view_proj.inverse(),
        clean_view_proj: view_proj,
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
        size: size.map(|s| s as f32),
        jitter: [0.0; 2],
        pad: [0.0; 4],
    }
}
