//! Light probes, which carry sky light and bounced light, and the relief that
//! their rays follow.

use glam::{DVec3, IVec3, Mat4};
use wgpu::{BufferUsages, ShaderStages, TextureUsages, TextureViewDimension as Dim};

use crate::camera::Camera;
use crate::draws::CullView;
use crate::frame::{DEPTH, HDR, Shared};
use crate::gpu::Gpu;
use crate::material::Bucket;
use crate::pass::{
    Res, Slot, TextureSpec, bind, compute, layout, module, pipeline_layout, view, view_of,
};
use crate::shadows::{Cascade, ortho};

/// Meters between the probes of each grid.
const SPACING: [f64; 3] = [4.0, 10.0, 24.0];
/// Probes along x, y, and z; mirrors `PROBE_SIZE` in `probes.wgsl`.
const SIZE: IVec3 = IVec3::new(32, 32, 12);
/// Rows of probes below the camera.
const BELOW: i32 = 3;
const RELIEF_TEXELS: u32 = 1024;
const RELIEF_MIPS: u32 = 8;
/// Meters from the middle to each side.
const RELIEF_RADIUS: f32 = 384.0;
/// Frames between redraws of the relief, for streets that load.
const RELIEF_AGE: u32 = 120;
const PROBE_BYTES: u64 = 64;

pub(crate) struct Gi {
    relief: wgpu::Texture,
    relief_all: wgpu::TextureView,
    pub relief_target: wgpu::TextureView,
    pub relief_depth: wgpu::TextureView,
    probes: wgpu::Buffer,
    /// Red, green, and blue; the frames alternate.
    glow: [[wgpu::TextureView; 3]; 2],
    inputs: wgpu::BindGroupLayout,
    outputs: wgpu::BindGroupLayout,
    shrink_layout: wgpu::BindGroupLayout,
    trace: wgpu::ComputePipeline,
    publish: wgpu::ComputePipeline,
    shrink: wgpu::ComputePipeline,
    drawn: Option<Drawn>,
    /// World position of the first probe of each grid in the last frame.
    before: [DVec3; 3],
}

/// Where and when the relief was drawn.
struct Drawn {
    map: Cascade,
    center: DVec3,
    index: u32,
}

/// Values of the frame's uniform.
#[derive(Clone, Copy, Default)]
pub(crate) struct Grids {
    pub origin: [[f32; 4]; 3],
    pub before: [[f32; 4]; 3],
    pub cell: [[i32; 4]; 3],
    pub relief: [f32; 4],
}

/// Textures that the rays read besides the probes.
pub(crate) struct Inputs<'a> {
    pub frame: &'a wgpu::BindGroup,
    pub dome: &'a wgpu::TextureView,
    pub cloud_shadow: &'a wgpu::TextureView,
    pub cascades: &'a wgpu::TextureView,
}

impl Gi {
    pub fn new(gpu: &Gpu, shared: &Shared) -> Self {
        let storage = TextureUsages::STORAGE_BINDING;
        let attach = TextureUsages::RENDER_ATTACHMENT;
        let n = RELIEF_TEXELS;
        let relief = TextureSpec {
            mips: RELIEF_MIPS,
            ..TextureSpec::new(n, n, HDR, storage | attach)
        }
        .create(gpu, "relief");
        let (w, h, d) = (SIZE.x as u32, SIZE.y as u32, SIZE.z as u32 * 3);
        let volume = |label| {
            view(
                &TextureSpec {
                    size: (w, h, d),
                    volume: true,
                    ..TextureSpec::new(w, h, HDR, storage)
                }
                .create(gpu, label),
            )
        };
        let c = ShaderStages::COMPUTE;
        let flat = Slot::Tex(Dim::D2);
        let deep = Slot::Tex(Dim::D3);
        let inputs = layout(
            gpu,
            "probe inputs",
            c,
            &[
                flat,
                flat,
                flat,
                Slot::Depth(Dim::D2Array),
                deep,
                deep,
                deep,
                Slot::StorageRw,
            ],
        );
        let outputs = layout(gpu, "probe outputs", c, &[Slot::Image(HDR, Dim::D3); 3]);
        let shrink_layout = layout(gpu, "relief", c, &[flat, Slot::Image(HDR, Dim::D2)]);
        let code = module(gpu, &["frame", "atmosphere", "gi", "probes"]);
        let rays = pipeline_layout(gpu, &[Some(&shared.frame_layout), Some(&inputs)]);
        let copies = pipeline_layout(
            gpu,
            &[Some(&shared.frame_layout), Some(&inputs), Some(&outputs)],
        );
        let shrinks = pipeline_layout(gpu, &[Some(&shrink_layout)]);
        let mip = |i| view_of(&relief, Dim::D2, i..i + 1, 0..1);
        Self {
            relief_all: view(&relief),
            relief_target: mip(0),
            relief,
            relief_depth: view(&TextureSpec::new(n, n, DEPTH, attach).create(gpu, "relief depth")),
            probes: gpu.buffer(
                "probes",
                (w * h * d) as u64 * PROBE_BYTES,
                BufferUsages::STORAGE,
            ),
            glow: [(); 2].map(|_| ["glow red", "glow green", "glow blue"].map(volume)),
            trace: compute(gpu, &code, "trace_main", &rays),
            publish: compute(gpu, &code, "publish_main", &copies),
            shrink: compute(gpu, &module(gpu, &["relief"]), "main", &shrinks),
            inputs,
            outputs,
            shrink_layout,
            drawn: None,
            before: [DVec3::ZERO; 3],
        }
    }

    /// Places the grids around the camera, and returns the view that redraws
    /// the relief when due.
    pub fn plan(
        &mut self,
        camera: &Camera,
        index: u32,
        fresh: bool,
        lod: f32,
    ) -> (Grids, Option<(CullView, Mat4)>) {
        let eye = camera.position;
        let mut grids = Grids::default();
        for (i, step) in SPACING.into_iter().enumerate() {
            let first = (eye / step).floor().as_ivec3() - IVec3::new(SIZE.x / 2, SIZE.y / 2, BELOW);
            let origin = first.as_dvec3() * step;
            let before = if fresh { origin } else { self.before[i] };
            self.before[i] = origin;
            let near = |p: DVec3| (p - eye).as_vec3().extend(step as f32).to_array();
            grids.origin[i] = near(origin);
            grids.before[i] = near(before);
            grids.cell[i] = first.extend(0).to_array();
        }
        let due = self.drawn.as_ref().is_none_or(|d| {
            fresh || d.map.eye.distance(eye) > 20.0 || index.wrapping_sub(d.index) > RELIEF_AGE
        });
        let mut draw = None;
        if due {
            let center = eye.with_z(eye.z.floor());
            let map = ortho(
                eye,
                center,
                glam::Vec3::Z,
                RELIEF_RADIUS,
                (400.0, 300.0),
                RELIEF_TEXELS,
            );
            let mut cull = CullView::new(eye, &map.planes, &[Bucket::Opaque], eye, lod);
            cull.size_cap = 1.0 / RELIEF_RADIUS;
            // Leaves out vehicles, which move on before the next redraw.
            cull.min_radius = 14.0;
            draw = Some((cull, map.render));
            // The texture's middle, after the snap to whole texels.
            let middle = map.render.inverse().project_point3(glam::Vec3::ZERO);
            self.drawn = Some(Drawn {
                center: eye + middle.as_dvec3(),
                map,
                index,
            });
        }
        let d = self.drawn.as_ref().expect("drawn above");
        let c = (d.center - eye).as_vec3();
        grids.relief = [c.x, c.y, 0.5 / RELIEF_RADIUS, (d.map.eye.z - eye.z) as f32];
        (grids, draw)
    }

    /// Red, green, and blue of the frame's probes.
    pub fn glow(&self, index: u32) -> &[wgpu::TextureView; 3] {
        &self.glow[index as usize % 2]
    }

    pub fn relief(&self) -> &wgpu::TextureView {
        &self.relief_all
    }

    /// Call before drawing the relief.
    pub fn ready(&self, encoder: &mut wgpu::CommandEncoder) {
        // Without this, `wgpu` misses the barriers of the smaller sizes, since
        // the frame first uses each size alone.
        let whole = wgpu::wgt::TextureTransition {
            texture: &self.relief,
            selector: None,
            state: wgpu::wgt::TextureUses::RESOURCE,
        };
        encoder.transition_resources(std::iter::empty(), std::iter::once(whole));
    }

    /// Fills the smaller sizes of a relief just drawn.
    pub fn shrink(&self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("relief"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.shrink);
        let mip = |i| view_of(&self.relief, Dim::D2, i..i + 1, 0..1);
        for i in 1..RELIEF_MIPS {
            let (above, below) = (mip(i - 1), mip(i));
            let group = bind(
                gpu,
                &self.shrink_layout,
                &[Res::View(&above), Res::View(&below)],
            );
            pass.set_bind_group(0, &group, &[]);
            let n = (RELIEF_TEXELS >> i).div_ceil(8);
            pass.dispatch_workgroups(n, n, 1);
        }
    }

    pub fn update(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        inputs: &Inputs<'_>,
        index: u32,
    ) {
        let old = self.glow(index + 1);
        let group = bind(
            gpu,
            &self.inputs,
            &[
                Res::View(&self.relief_all),
                Res::View(inputs.dome),
                Res::View(inputs.cloud_shadow),
                Res::View(inputs.cascades),
                Res::View(&old[0]),
                Res::View(&old[1]),
                Res::View(&old[2]),
                Res::Buf(&self.probes),
            ],
        );
        let new = self.glow(index).each_ref().map(Res::View);
        let out = bind(gpu, &self.outputs, &new);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("probes"),
            timestamp_writes: None,
        });
        pass.set_bind_group(0, inputs.frame, &[]);
        pass.set_bind_group(1, &group, &[]);
        pass.set_pipeline(&self.trace);
        let count = (SIZE.x * SIZE.y * SIZE.z) as u32 * 3;
        pass.dispatch_workgroups(count / 64, 1, 1);
        pass.set_pipeline(&self.publish);
        pass.set_bind_group(2, &out, &[]);
        let groups = SIZE.as_uvec3() / 4;
        pass.dispatch_workgroups(groups.x, groups.y, groups.z * 3);
    }
}
