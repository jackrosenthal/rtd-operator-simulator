//! Small helpers over wgpu's descriptors.

use std::borrow::Cow;

use wgpu::{
    BindingType, BufferBindingType, SamplerBindingType, ShaderStages, TextureFormat,
    TextureSampleType, TextureViewDimension as Dim,
};

use crate::gpu::Gpu;
use crate::timer::{Pass, Recorder};

macro_rules! shaders {
    ($($name:literal),*) => {
        fn builtin(name: &str) -> &'static str {
            match name {
                $($name => include_str!(concat!("shaders/", $name, ".wgsl")),)*
                _ => panic!("no shader named {name}"),
            }
        }
    };
}
shaders!(
    "around_rays",
    "around_relief",
    "atmosphere",
    "cabin",
    "deferred",
    "exposure",
    "fog",
    "frame",
    "gbuffer",
    "gi",
    "glass",
    "lamps",
    "lighting",
    "lines",
    "material",
    "post",
    "probes",
    "relief",
    "rays",
    "scene",
    "sky",
    "trace",
    "traced",
    "view",
    "weather",
    "windshield"
);

/// Concatenates shader files into a module.
pub(crate) fn module(gpu: &Gpu, files: &[&str]) -> wgpu::ShaderModule {
    let source: String = files
        .iter()
        .map(|f| match &gpu.shaders {
            Some(d) => std::fs::read_to_string(d.join(format!("{f}.wgsl")))
                .map_or_else(|_| Cow::Borrowed(builtin(f)), Cow::Owned),
            None => Cow::Borrowed(builtin(f)),
        })
        .collect::<Vec<_>>()
        .join("\n");
    // The shaders index within bounds by construction, and loops are finite.
    let checks = wgpu::ShaderRuntimeChecks {
        force_loop_bounding: false,
        ..Default::default()
    };
    let desc = wgpu::ShaderModuleDescriptor {
        label: files.last().copied(),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    };
    // SAFETY: every loop in the shaders has a constant or clamped bound.
    unsafe { gpu.device.create_shader_module_trusted(desc, checks) }
}

#[derive(Clone, Copy)]
pub(crate) enum Slot {
    Uniform,
    /// Uniform with a dynamic offset.
    UniformAt,
    Storage,
    StorageAt,
    StorageRw,
    Tex(Dim),
    Depth(Dim),
    Image(TextureFormat, Dim),
    Filtering,
    Nearest,
    Comparison,
    Rays,
}

pub(crate) fn layout(
    gpu: &Gpu,
    label: &str,
    visibility: ShaderStages,
    slots: &[Slot],
) -> wgpu::BindGroupLayout {
    let buffer = |ty, has_dynamic_offset| BindingType::Buffer {
        ty,
        has_dynamic_offset,
        min_binding_size: None,
    };
    let entries: Vec<_> = slots
        .iter()
        .enumerate()
        .map(|(i, s)| wgpu::BindGroupLayoutEntry {
            binding: i as u32,
            visibility,
            ty: match *s {
                Slot::Uniform => buffer(BufferBindingType::Uniform, false),
                Slot::UniformAt => buffer(BufferBindingType::Uniform, true),
                Slot::Storage => buffer(BufferBindingType::Storage { read_only: true }, false),
                Slot::StorageAt => buffer(BufferBindingType::Storage { read_only: true }, true),
                Slot::StorageRw => buffer(BufferBindingType::Storage { read_only: false }, false),
                Slot::Tex(view_dimension) => BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: true },
                    view_dimension,
                    multisampled: false,
                },
                Slot::Depth(view_dimension) => BindingType::Texture {
                    sample_type: TextureSampleType::Depth,
                    view_dimension,
                    multisampled: false,
                },
                Slot::Image(format, view_dimension) => BindingType::StorageTexture {
                    access: wgpu::StorageTextureAccess::WriteOnly,
                    format,
                    view_dimension,
                },
                Slot::Filtering => BindingType::Sampler(SamplerBindingType::Filtering),
                Slot::Nearest => BindingType::Sampler(SamplerBindingType::NonFiltering),
                Slot::Comparison => BindingType::Sampler(SamplerBindingType::Comparison),
                Slot::Rays => BindingType::AccelerationStructure {
                    vertex_return: false,
                },
            },
            count: None,
        })
        .collect();
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(label),
            entries: &entries,
        })
}

pub(crate) enum Res<'a> {
    Buf(&'a wgpu::Buffer),
    /// The first bytes of a buffer, moved by a dynamic offset.
    Window(&'a wgpu::Buffer, u64),
    View(&'a wgpu::TextureView),
    Samp(&'a wgpu::Sampler),
    Rays(&'a wgpu::Tlas),
}

pub(crate) fn bind(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    resources: &[Res<'_>],
) -> wgpu::BindGroup {
    let entries: Vec<_> = resources
        .iter()
        .enumerate()
        .map(|(i, r)| wgpu::BindGroupEntry {
            binding: i as u32,
            resource: match r {
                Res::Buf(b) => b.as_entire_binding(),
                Res::Window(buffer, size) => wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(*size),
                }),
                Res::View(v) => wgpu::BindingResource::TextureView(v),
                Res::Samp(s) => wgpu::BindingResource::Sampler(s),
                Res::Rays(t) => t.as_binding(),
            },
        })
        .collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

pub(crate) fn pipeline_layout(
    gpu: &Gpu,
    groups: &[Option<&wgpu::BindGroupLayout>],
) -> wgpu::PipelineLayout {
    gpu.device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: groups,
            immediate_size: 0,
        })
}

pub(crate) fn compute(
    gpu: &Gpu,
    module: &wgpu::ShaderModule,
    entry: &str,
    layout: &wgpu::PipelineLayout,
) -> wgpu::ComputePipeline {
    gpu.device
        .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(entry),
            layout: Some(layout),
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        })
}

/// Pipeline that covers the target with one triangle.
pub(crate) fn fullscreen(
    gpu: &Gpu,
    module: &wgpu::ShaderModule,
    entry: &str,
    layout: &wgpu::PipelineLayout,
    format: TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(entry),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
}

pub(crate) struct TextureSpec {
    pub size: (u32, u32, u32),
    pub mips: u32,
    pub format: TextureFormat,
    pub usage: wgpu::TextureUsages,
    pub volume: bool,
}

impl TextureSpec {
    pub fn new(w: u32, h: u32, format: TextureFormat, usage: wgpu::TextureUsages) -> Self {
        Self {
            size: (w.max(1), h.max(1), 1),
            mips: 1,
            format,
            usage: usage | wgpu::TextureUsages::TEXTURE_BINDING,
            volume: false,
        }
    }

    pub fn create(&self, gpu: &Gpu, label: &str) -> wgpu::Texture {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: self.size.0,
                height: self.size.1,
                depth_or_array_layers: self.size.2,
            },
            mip_level_count: self.mips,
            sample_count: 1,
            dimension: if self.volume {
                wgpu::TextureDimension::D3
            } else {
                wgpu::TextureDimension::D2
            },
            format: self.format,
            usage: self.usage,
            view_formats: &[],
        })
    }
}

pub(crate) fn view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&Default::default())
}

/// View of some mips and layers.
pub(crate) fn view_of(
    texture: &wgpu::Texture,
    dimension: Dim,
    mips: std::ops::Range<u32>,
    layers: std::ops::Range<u32>,
) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(dimension),
        base_mip_level: mips.start,
        mip_level_count: Some(mips.len() as u32),
        base_array_layer: layers.start,
        array_layer_count: Some(layers.len() as u32),
        ..Default::default()
    })
}

/// Clears (`Some`) or keeps a color attachment.
pub(crate) fn color(
    view: &wgpu::TextureView,
    clear: Option<f64>,
) -> Option<wgpu::RenderPassColorAttachment<'_>> {
    Some(wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: clear.map_or(wgpu::LoadOp::Load, |v| {
                wgpu::LoadOp::Clear(wgpu::Color {
                    r: v,
                    g: v,
                    b: v,
                    a: v,
                })
            }),
            store: wgpu::StoreOp::Store,
        },
    })
}

pub(crate) fn begin<'e>(
    encoder: &'e mut Recorder,
    label: &str,
    colors: &[Option<wgpu::RenderPassColorAttachment<'_>>],
    depth: Option<wgpu::RenderPassDepthStencilAttachment<'_>>,
) -> Pass<'e> {
    encoder.begin(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: colors,
        depth_stencil_attachment: depth,
        ..Default::default()
    })
}

/// Draws into the upper left `size` pixels only.
pub(crate) fn fit(pass: &mut wgpu::RenderPass<'_>, (w, h): (u32, u32)) {
    pass.set_viewport(0.0, 0.0, w as f32, h as f32, 0.0, 1.0);
}

/// Goes on with the depth of an earlier pass.
pub(crate) fn depth_again(
    view: &wgpu::TextureView,
) -> Option<wgpu::RenderPassDepthStencilAttachment<'_>> {
    Some(wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations {
            load: wgpu::LoadOp::Load,
            store: wgpu::StoreOp::Store,
        }),
        stencil_ops: None,
    })
}

/// Clears to the far plane, or attaches read-only.
pub(crate) fn depth(
    view: &wgpu::TextureView,
    clear: bool,
) -> Option<wgpu::RenderPassDepthStencilAttachment<'_>> {
    Some(wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: clear.then_some(wgpu::Operations {
            load: wgpu::LoadOp::Clear(0.0),
            store: wgpu::StoreOp::Store,
        }),
        stencil_ops: None,
    })
}
