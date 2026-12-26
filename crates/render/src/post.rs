//! Fullscreen passes: occlusion, reflections, antialiasing, bloom, and
//! tone mapping.

use wgpu::{BufferUsages, ShaderStages, TextureFormat, TextureUsages, TextureViewDimension as Dim};

use crate::frame::{HDR, Shared};
use crate::gpu::Gpu;
use crate::pass::{
    Res, Slot, TextureSpec, begin, bind, color, compute, fit, fullscreen, layout, module,
    pipeline_layout, view,
};
use crate::targets::{RAY_SHADOW, RayTargets, Screen, Surfaces};
use crate::timer::Recorder;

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
    shadow_blur: wgpu::RenderPipeline,
    accumulate: wgpu::RenderPipeline,
    settle: wgpu::RenderPipeline,
    spread: wgpu::RenderPipeline,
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
/// Pixels between the taps of wide blurs: 1, 2, 4, and 8.
const ARG_STEP: usize = 13;

pub(crate) struct Groups<'a> {
    pub frame: &'a wgpu::BindGroup,
    pub view: &'a wgpu::BindGroup,
    pub offsets: [u32; 2],
    /// Pixels in use of the pictures at the internal resolution.
    pub drawn: (u32, u32),
}

impl Groups<'_> {
    fn full(&self) -> Option<(u32, u32)> {
        Some(self.drawn)
    }

    fn half(&self) -> Option<(u32, u32)> {
        let (w, h) = self.drawn;
        Some((w.div_ceil(2), h.div_ceil(2)))
    }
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
        let add = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let exposure_layout = layout(
            gpu,
            "exposure",
            ShaderStages::COMPUTE,
            &[t2, Slot::Depth(Dim::D2), Slot::StorageRw, t2],
        );
        let epl = pipeline_layout(gpu, &[Some(&shared.frame_layout), Some(&exposure_layout)]);
        Self {
            ao: make("fs_ao", HDR, None),
            ao_blur: make("fs_ao_blur", HDR, None),
            reflect: make("fs_reflect", HDR, None),
            reflect_blur: make("fs_reflect_blur", HDR, None),
            taa: make("fs_taa", HDR, None),
            shadow_blur: make("fs_ray_shadow_blur", RAY_SHADOW, None),
            accumulate: make("fs_accumulate", HDR, None),
            settle: make("fs_settle", HDR, None),
            spread: make("fs_spread", HDR, None),
            bloom_down: make("fs_bloom_down", HDR, None),
            bloom_up: make("fs_bloom_up", HDR, Some(add)),
            tonemap: None,
            exposure: compute(gpu, &module(gpu, &["frame", "exposure"]), "main", &epl),
            exposure_layout,
            blank: view(&TextureSpec::new(1, 1, HDR, TextureUsages::empty()).create(gpu, "blank")),
            args: (0..=ARG_STEP + 3)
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
        set(ARG_AO_X, [1.0, 0.0, 0.0, 0.0]);
        set(ARG_AO_Y, [0.0, 1.0, 0.0, 0.0]);
        for i in 0..4 {
            set(ARG_STEP + i, [(1 << i) as f32, 0.0, 0.0, 0.0]);
        }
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

    /// Fills `area` of `output`, or all of that.
    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        gpu: &Gpu,
        encoder: &mut Recorder,
        groups: &Groups<'_>,
        pipeline: &wgpu::RenderPipeline,
        output: &wgpu::TextureView,
        textures: [Option<&wgpu::TextureView>; 4],
        depth: &wgpu::TextureView,
        arg: usize,
        keep: bool,
        area: Option<(u32, u32)>,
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
        if let Some(area) = area {
            fit(&mut pass, area);
        }
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, groups.frame, &[]);
        pass.set_bind_group(1, groups.view, &groups.offsets);
        pass.set_bind_group(2, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    pub fn occlusion(
        &self,
        gpu: &Gpu,
        encoder: &mut Recorder,
        groups: &Groups<'_>,
        s: &Surfaces,
        screen: &Screen,
    ) {
        let normal = Some(&s.normal);
        let mut run = |pipeline, out, input, arg| {
            let t = [normal, input, None, None];
            self.draw(
                gpu,
                encoder,
                groups,
                pipeline,
                out,
                t,
                &s.depth,
                arg,
                false,
                groups.half(),
            );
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
        encoder: &mut Recorder,
        groups: &Groups<'_>,
        s: &Surfaces,
        screen: &Screen,
        history: &wgpu::TextureView,
    ) {
        let [a, _] = &screen.reflections;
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
            groups.half(),
        );
        self.blur_reflections(gpu, encoder, groups, s, screen, &screen.reflections[0]);
    }

    pub fn blur_reflections(
        &self,
        gpu: &Gpu,
        encoder: &mut Recorder,
        groups: &Groups<'_>,
        s: &Surfaces,
        screen: &Screen,
        from: &wgpu::TextureView,
    ) {
        let b = &screen.reflections[1];
        let t = [Some(&s.normal), Some(from), None, None];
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
            groups.half(),
        );
    }

    /// Averages the traced reflections over frames and neighbors.
    #[allow(clippy::too_many_arguments)]
    pub fn smooth_reflections(
        &self,
        gpu: &Gpu,
        encoder: &mut Recorder,
        groups: &Groups<'_>,
        s: &Surfaces,
        screen: &Screen,
        rays: &RayTargets,
        index: u32,
    ) {
        let (now, old) = (index as usize % 2, (index as usize + 1) % 2);
        let t = [
            Some(&s.normal),
            Some(&screen.reflections[0]),
            Some(&rays.mirrored[old]),
            Some(&s.motion),
        ];
        let (out, p) = (&rays.mirrored[now], &self.settle);
        self.draw(
            gpu,
            encoder,
            groups,
            p,
            out,
            t,
            &s.depth,
            ARG_NONE,
            false,
            groups.half(),
        );
        self.blur_reflections(gpu, encoder, groups, s, screen, out);
    }

    /// Smooths the shares of light in the traced shadows.
    pub fn smooth_shadows(
        &self,
        gpu: &Gpu,
        encoder: &mut Recorder,
        groups: &Groups<'_>,
        s: &Surfaces,
        rays: &RayTargets,
    ) {
        let [a, b] = &rays.shadow;
        for (i, (from, to)) in [(b, a), (a, b), (b, a), (a, b)]
            .into_iter()
            .enumerate()
            .rev()
        {
            let t = [Some(&s.normal), Some(from), None, None];
            let p = &self.shadow_blur;
            let arg = ARG_STEP + i;
            self.draw(
                gpu,
                encoder,
                groups,
                p,
                to,
                t,
                &s.depth,
                arg,
                false,
                groups.full(),
            );
        }
    }

    /// Averages the traced bounces over frames and neighbors, into the first
    /// of `gather`.
    #[allow(clippy::too_many_arguments)]
    pub fn smooth_bounces(
        &self,
        gpu: &Gpu,
        encoder: &mut Recorder,
        groups: &Groups<'_>,
        s: &Surfaces,
        rays: &RayTargets,
        index: u32,
    ) {
        let (now, old) = (index as usize % 2, (index as usize + 1) % 2);
        let normal = Some(&s.normal);
        let t = [
            normal,
            Some(&rays.gather[0]),
            Some(&rays.kept[old]),
            Some(&s.motion),
        ];
        let (out, p) = (&rays.kept[now], &self.accumulate);
        self.draw(
            gpu,
            encoder,
            groups,
            p,
            out,
            t,
            &s.depth,
            ARG_NONE,
            false,
            groups.half(),
        );
        let [a, b] = &rays.gather;
        let steps = [(&rays.kept[now], a), (a, b), (b, a)];
        for (i, (from, to)) in steps.into_iter().enumerate() {
            let t = [normal, Some(from), None, None];
            let arg = ARG_STEP + i;
            self.draw(
                gpu,
                encoder,
                groups,
                &self.spread,
                to,
                t,
                &s.depth,
                arg,
                false,
                groups.half(),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn antialias(
        &self,
        gpu: &Gpu,
        encoder: &mut Recorder,
        groups: &Groups<'_>,
        s: &Surfaces,
        history: &wgpu::TextureView,
        out: &wgpu::TextureView,
    ) {
        let t = [Some(&s.hdr), Some(history), None, Some(&s.motion)];
        self.draw(
            gpu, encoder, groups, &self.taa, out, t, &s.depth, ARG_NONE, false, None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn finish(
        &mut self,
        gpu: &Gpu,
        encoder: &mut Recorder,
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
                None,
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
                None,
            );
        }
        if self.tonemap.as_ref().is_none_or(|t| t.0 != target.format) {
            let l = &self.pipeline_layout;
            let p = fullscreen(gpu, &self.code, "fs_tonemap", l, target.format, None);
            self.tonemap = Some((target.format, p));
        }
        let p = &self.tonemap.as_ref().unwrap().1;
        let t = [
            Some(image),
            Some(&levels[0]),
            levels.get(4).or(levels.last()),
            Some(&s.motion),
        ];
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
            None,
        );
    }

    /// Measures the frame for the next frame's exposure.
    pub fn measure(
        &self,
        gpu: &Gpu,
        encoder: &mut Recorder,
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
