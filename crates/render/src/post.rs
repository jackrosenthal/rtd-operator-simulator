//! Fullscreen passes: occlusion, reflections, antialiasing, bloom, and
//! tone mapping.

use wgpu::{BufferUsages, ShaderStages, TextureFormat, TextureUsages, TextureViewDimension as Dim};

use crate::frame::{HDR, Shared};
use crate::gpu::Gpu;
use crate::pass::{
    Res, Slot, TextureSpec, begin, bind, color, compute, fullscreen, layout, module,
    pipeline_layout, view,
};
use crate::targets::{Screen, Surfaces};

pub(crate) struct Post {
    layout: wgpu::BindGroupLayout,
    blank: wgpu::TextureView,
    /// Texel steps, one buffer per pass.
    args: Vec<wgpu::Buffer>,
    ao: wgpu::RenderPipeline,
    ao_blur: wgpu::RenderPipeline,
    reflect: wgpu::RenderPipeline,
    reflect_blur: wgpu::RenderPipeline,
    taa: wgpu::RenderPipeline,
    bloom_down: wgpu::RenderPipeline,
    bloom_up: wgpu::RenderPipeline,
    tonemap: Option<(TextureFormat, wgpu::RenderPipeline)>,
    code: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    exposure: wgpu::ComputePipeline,
    exposure_layout: wgpu::BindGroupLayout,
}

const ARG_AO_X: usize = 0;
const ARG_AO_Y: usize = 1;
const ARG_NONE: usize = 2;
const ARG_BLOOM: usize = 3;

pub(crate) struct Groups<'a> {
    pub frame: &'a wgpu::BindGroup,
    pub view: &'a wgpu::BindGroup,
    pub offsets: [u32; 2],
}

impl Post {
    pub fn new(gpu: &Gpu, shared: &Shared) -> Self {
        let t2 = Slot::Tex(Dim::D2);
        let l = layout(
            gpu,
            "post",
            ShaderStages::FRAGMENT,
            &[t2, t2, t2, t2, Slot::Depth(Dim::D2), Slot::Uniform],
        );
        let pl = pipeline_layout(
            gpu,
            &[
                Some(&shared.frame_layout),
                Some(&shared.view_layout),
                Some(&l),
            ],
        );
        let code = module(gpu, &["frame", "view", "post"]);
        let make = |entry, format, blend| fullscreen(gpu, &code, entry, &pl, format, blend);
        let r8 = TextureFormat::R8Unorm;
        let add = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::REPLACE,
        };
        let exposure_layout = layout(
            gpu,
            "exposure",
            ShaderStages::COMPUTE,
            &[t2, Slot::Depth(Dim::D2), Slot::StorageRw, t2],
        );
        let epl = pipeline_layout(gpu, &[Some(&shared.frame_layout), Some(&exposure_layout)]);
        Self {
            ao: make("fs_ao", r8, None),
            ao_blur: make("fs_ao_blur", r8, None),
            reflect: make("fs_reflect", HDR, None),
            reflect_blur: make("fs_reflect_blur", HDR, None),
            taa: make("fs_taa", HDR, None),
            bloom_down: make("fs_bloom_down", HDR, None),
            bloom_up: make("fs_bloom_up", HDR, Some(add)),
            tonemap: None,
            exposure: compute(gpu, &module(gpu, &["frame", "exposure"]), "main", &epl),
            exposure_layout,
            blank: view(&TextureSpec::new(1, 1, HDR, TextureUsages::empty()).create(gpu, "blank")),
            args: (0..16)
                .map(|_| gpu.buffer("post", 16, BufferUsages::UNIFORM))
                .collect(),
            layout: l,
            pipeline_layout: pl,
            code,
        }
    }

    pub fn resize(&self, gpu: &Gpu, screen: &Screen) {
        let set = |i: usize, v: [f32; 4]| {
            gpu.queue
                .write_buffer(&self.args[i], 0, bytemuck::cast_slice(&v));
        };
        let (w, h) = (screen.bloom_size.0 as f32, screen.bloom_size.1 as f32);
        set(ARG_AO_X, [1.0 / w, 0.0, 0.0, 0.0]);
        set(ARG_AO_Y, [0.0, 1.0 / h, 0.0, 0.0]);
        for i in 0..=screen.bloom.len() {
            let scale = 0.5f32.powi(i as i32 - 1);
            set(
                ARG_BLOOM + i,
                [
                    1.0 / (w * scale),
                    1.0 / (h * scale),
                    if i == 0 { 1.0 } else { 0.0 },
                    0.0,
                ],
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        groups: &Groups<'_>,
        pipeline: &wgpu::RenderPipeline,
        output: &wgpu::TextureView,
        textures: [Option<&wgpu::TextureView>; 4],
        depth: &wgpu::TextureView,
        arg: usize,
        keep: bool,
    ) {
        let t = textures.map(|t| Res::View(t.unwrap_or(&self.blank)));
        let [a, b, c, d] = t;
        let group = bind(
            gpu,
            &self.layout,
            &[a, b, c, d, Res::View(depth), Res::Buf(&self.args[arg])],
        );
        let clear = if keep { None } else { Some(0.0) };
        let mut pass = begin(encoder, "post", &[color(output, clear)], None);
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, groups.frame, &[]);
        pass.set_bind_group(1, groups.view, &groups.offsets);
        pass.set_bind_group(2, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    pub fn occlusion(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        groups: &Groups<'_>,
        s: &Surfaces,
        screen: &Screen,
    ) {
        let normal = Some(&s.normal);
        let mut run = |pipeline, out, input, arg| {
            let t = [normal, input, None, None];
            self.draw(gpu, encoder, groups, pipeline, out, t, &s.depth, arg, false);
        };
        let [a, b] = &screen.ao;
        run(&self.ao, a, None, ARG_NONE);
        run(&self.ao_blur, b, Some(a), ARG_AO_X);
        run(&self.ao_blur, a, Some(b), ARG_AO_Y);
    }

    /// `history` is the previous frame's color.
    pub fn reflections(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        groups: &Groups<'_>,
        s: &Surfaces,
        screen: &Screen,
        history: &wgpu::TextureView,
    ) {
        let [a, b] = &screen.reflections;
        let t = [
            Some(&s.normal),
            Some(&s.material),
            Some(history),
            Some(&s.motion),
        ];
        self.draw(
            gpu,
            encoder,
            groups,
            &self.reflect,
            a,
            t,
            &s.depth,
            ARG_NONE,
            false,
        );
        let t = [Some(&s.normal), Some(a), None, None];
        self.draw(
            gpu,
            encoder,
            groups,
            &self.reflect_blur,
            b,
            t,
            &s.depth,
            ARG_NONE,
            false,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn antialias(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        groups: &Groups<'_>,
        s: &Surfaces,
        history: &wgpu::TextureView,
        out: &wgpu::TextureView,
    ) {
        let t = [Some(&s.hdr), Some(history), None, Some(&s.motion)];
        self.draw(
            gpu, encoder, groups, &self.taa, out, t, &s.depth, ARG_NONE, false,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn finish(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        groups: &Groups<'_>,
        s: &Surfaces,
        screen: &Screen,
        image: &wgpu::TextureView,
        target: &crate::target::Target<'_>,
    ) {
        let levels = &screen.bloom;
        for i in 0..levels.len() {
            let source = if i == 0 { image } else { &levels[i - 1] };
            let t = [Some(source), None, None, None];
            let p = &self.bloom_down;
            self.draw(
                gpu,
                encoder,
                groups,
                p,
                &levels[i],
                t,
                &s.depth,
                ARG_BLOOM + i,
                false,
            );
        }
        for i in (1..levels.len()).rev() {
            let t = [Some(&levels[i]), None, None, None];
            let p = &self.bloom_up;
            let arg = ARG_BLOOM + i + 1;
            self.draw(
                gpu,
                encoder,
                groups,
                p,
                &levels[i - 1],
                t,
                &s.depth,
                arg,
                true,
            );
        }
        if self.tonemap.as_ref().is_none_or(|t| t.0 != target.format) {
            let l = &self.pipeline_layout;
            let p = fullscreen(gpu, &self.code, "fs_tonemap", l, target.format, None);
            self.tonemap = Some((target.format, p));
        }
        let p = &self.tonemap.as_ref().unwrap().1;
        let t = [Some(image), Some(&levels[0]), None, Some(&s.motion)];
        self.draw(
            gpu,
            encoder,
            groups,
            p,
            target.view,
            t,
            &s.depth,
            ARG_NONE,
            false,
        );
    }

    /// Measures the frame for the next frame's exposure.
    pub fn measure(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        shared: &Shared,
        frame: &wgpu::BindGroup,
        image: &wgpu::TextureView,
        surfaces: &Surfaces,
    ) {
        let group = bind(
            gpu,
            &self.exposure_layout,
            &[
                Res::View(image),
                Res::View(&surfaces.depth),
                Res::Buf(&shared.state_out),
                Res::View(&surfaces.normal),
            ],
        );
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("exposure"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.exposure);
        pass.set_bind_group(0, frame, &[]);
        pass.set_bind_group(1, &group, &[]);
        pass.dispatch_workgroups(1, 1, 1);
    }
}
