//! Sky lookup tables, clouds, and the environment map.

use wgpu::{BufferUsages, ShaderStages, TextureUsages, TextureViewDimension as Dim};

use crate::frame::{HDR, Shared};
use crate::gpu::Gpu;
use crate::pass::{
    Res, Slot, TextureSpec, bind, compute, layout, module, pipeline_layout, view, view_of,
};

const ENV_SIZE: u32 = 128;
const ENV_MIPS: u32 = 6;
const DOME_MIPS: u32 = 7;
/// Frames that refresh the whole dome.
pub(crate) const PHASES: u32 = 16;

struct Image {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

/// Texels per edge of the tiling noise.
const NOISE_SIZE: u32 = 128;
/// The smallest level still holds the broadest shapes, which are 4 per tile.
const NOISE_MIPS: u32 = 5;

impl Image {
    fn new(gpu: &Gpu, label: &str, spec: TextureSpec) -> Self {
        let texture = spec.create(gpu, label);
        let view = view(&texture);
        Self { texture, view }
    }
}

pub(crate) struct Sky {
    transmittance: Image,
    scatter: Image,
    clear: Image,
    dome: Image,
    aerial: Image,
    cloud_shadow: Image,
    env: wgpu::Texture,
    pub env_cube: wgpu::TextureView,
    noise: Image,
    blank: Image,
    blank_cube: wgpu::TextureView,
    jobs: Vec<wgpu::Buffer>,
    input_layout: wgpu::BindGroupLayout,
    out_2d: wgpu::BindGroupLayout,
    out_3d: wgpu::BindGroupLayout,
    out_array: wgpu::BindGroupLayout,
    pipelines: Pipelines,
    noise_ready: bool,
    /// Sun height and haze that the tables were built for.
    built: Option<[f32; 3]>,
}

struct Pipelines {
    transmittance: wgpu::ComputePipeline,
    scatter: wgpu::ComputePipeline,
    clear: wgpu::ComputePipeline,
    aerial: wgpu::ComputePipeline,
    dome: wgpu::ComputePipeline,
    dome_mip: wgpu::ComputePipeline,
    cloud_shadow: wgpu::ComputePipeline,
    env: wgpu::ComputePipeline,
    env_filter: wgpu::ComputePipeline,
    light: wgpu::ComputePipeline,
}

impl Sky {
    pub fn new(gpu: &Gpu, shared: &Shared, dome_width: u32) -> Self {
        let storage = TextureUsages::STORAGE_BINDING;
        let flat = |w, h| TextureSpec::new(w, h, HDR, storage);
        let volume = |w, h, d, format| TextureSpec {
            size: (w, h, d),
            volume: true,
            ..TextureSpec::new(w, h, format, storage)
        };
        let env_spec = |size, mips| TextureSpec {
            size: (size, size, 6),
            mips,
            ..TextureSpec::new(size, size, HDR, storage)
        };
        let cube = |t: &wgpu::Texture| view_of(t, Dim::Cube, 0..t.mip_level_count(), 0..6);
        let env = env_spec(ENV_SIZE, ENV_MIPS).create(gpu, "environment");
        let env_cube = cube(&env);
        let blank_cube = cube(&env_spec(1, 1).create(gpu, "blank cube"));

        let c = ShaderStages::COMPUTE;
        let t2 = Slot::Tex(Dim::D2);
        let input_layout = layout(
            gpu,
            "sky inputs",
            c,
            &[
                t2,
                t2,
                t2,
                t2,
                Slot::Tex(Dim::Cube),
                Slot::StorageRw,
                Slot::Uniform,
            ],
        );
        let out_2d = layout(gpu, "sky 2d", c, &[Slot::Image(HDR, Dim::D2)]);
        let out_3d = layout(gpu, "sky 3d", c, &[Slot::Image(HDR, Dim::D3)]);
        let out_array = layout(gpu, "sky array", c, &[Slot::Image(HDR, Dim::D2Array)]);
        let code = module(gpu, &["frame", "atmosphere", "sky"]);
        let build = |entry, out: Option<&wgpu::BindGroupLayout>| {
            let l = pipeline_layout(gpu, &[Some(&shared.frame_layout), Some(&input_layout), out]);
            compute(gpu, &code, entry, &l)
        };
        let pipelines = Pipelines {
            transmittance: build("transmittance_main", Some(&out_2d)),
            scatter: build("multiscatter_main", Some(&out_2d)),
            clear: build("view_main", Some(&out_2d)),
            aerial: build("aerial_main", Some(&out_3d)),
            dome: build("dome_main", Some(&out_2d)),
            dome_mip: build("dome_mip_main", Some(&out_2d)),
            cloud_shadow: build("cloud_shadow_main", Some(&out_2d)),
            env: build("env_main", Some(&out_array)),
            env_filter: build("env_filter_main", Some(&out_array)),
            light: build("light_main", None),
        };
        let jobs = (0..ENV_MIPS)
            .map(|mip| {
                let b = gpu.buffer("sky job", 16, BufferUsages::UNIFORM);
                let data = [mip, ENV_MIPS - 1, 0, 0];
                gpu.queue.write_buffer(&b, 0, bytemuck::cast_slice(&data));
                b
            })
            .collect();
        Self {
            transmittance: Image::new(gpu, "transmittance", flat(256, 64)),
            scatter: Image::new(gpu, "multiple scattering", flat(32, 32)),
            clear: Image::new(gpu, "clear sky", flat(192, 128)),
            dome: Image::new(
                gpu,
                "sky dome",
                TextureSpec {
                    mips: DOME_MIPS,
                    ..flat(dome_width, dome_width * 5 / 16)
                },
            ),
            aerial: Image::new(gpu, "aerial perspective", volume(32, 32, 32, HDR)),
            cloud_shadow: Image::new(gpu, "cloud shadow", flat(256, 256)),
            noise: Image::new(
                gpu,
                "noise",
                TextureSpec {
                    mips: NOISE_MIPS,
                    ..volume(
                        NOISE_SIZE,
                        NOISE_SIZE,
                        NOISE_SIZE,
                        wgpu::TextureFormat::Rgba8Unorm,
                    )
                },
            ),
            blank: Image::new(gpu, "blank", flat(1, 1)),
            blank_cube,
            env,
            env_cube,
            jobs,
            input_layout,
            out_2d,
            out_3d,
            out_array,
            pipelines,
            noise_ready: false,
            built: None,
        }
    }

    pub fn noise(&self) -> &wgpu::TextureView {
        &self.noise.view
    }
    pub fn dome(&self) -> &wgpu::TextureView {
        &self.dome.view
    }
    pub fn aerial(&self) -> &wgpu::TextureView {
        &self.aerial.view
    }
    pub fn cloud_shadow(&self) -> &wgpu::TextureView {
        &self.cloud_shadow.view
    }

    /// Fills the tiling noise once.
    pub fn prepare(
        &mut self,
        gpu: &Gpu,
        shared: &Shared,
        encoder: &mut wgpu::CommandEncoder,
        covers: [&wgpu::TextureView; 2],
    ) {
        if std::mem::replace(&mut self.noise_ready, true) {
            return;
        }
        let out = layout(
            gpu,
            "noise",
            ShaderStages::COMPUTE,
            &[Slot::Image(wgpu::TextureFormat::Rgba8Unorm, Dim::D3)],
        );
        let code = module(gpu, &["frame", "atmosphere", "sky"]);
        let l = pipeline_layout(
            gpu,
            &[
                Some(&shared.frame_layout),
                Some(&self.input_layout),
                Some(&out),
            ],
        );
        let fill = compute(gpu, &code, "noise_main", &l);
        let shrink = compute(gpu, &code, "noise_shrink_main", &l);
        let dummy = TextureSpec {
            volume: true,
            ..TextureSpec::new(
                1,
                1,
                wgpu::TextureFormat::Rgba8Unorm,
                TextureUsages::empty(),
            )
        }
        .create(gpu, "blank volume");
        let inputs = self.inputs(gpu, shared, [false; 4], None, 0);
        let level = |i| view_of(&self.noise.texture, Dim::D3, i..i + 1, 0..1);
        for i in 0..NOISE_MIPS {
            let (pipeline, larger) = match i {
                0 => (&fill, view(&dummy)),
                _ => (&shrink, level(i - 1)),
            };
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &shared.frame_group(gpu, &larger, covers), &[]);
            pass.set_bind_group(1, &inputs, &[]);
            pass.set_bind_group(2, &bind(gpu, &out, &[Res::View(&level(i))]), &[]);
            let groups = (NOISE_SIZE >> i).div_ceil(4);
            pass.dispatch_workgroups(groups, groups, groups);
        }
    }

    /// Binds the tables marked ready, and blanks for the rest.
    fn inputs(
        &self,
        gpu: &Gpu,
        shared: &Shared,
        ready: [bool; 4],
        env: Option<&wgpu::TextureView>,
        job: usize,
    ) -> wgpu::BindGroup {
        let pick = |i: usize, image: &Image| {
            if ready[i] {
                image.view.clone()
            } else {
                self.blank.view.clone()
            }
        };
        let views = [
            pick(0, &self.transmittance),
            pick(1, &self.scatter),
            pick(2, &self.clear),
            pick(3, &self.dome),
        ];
        self.inputs_with(gpu, shared, &views, env.unwrap_or(&self.blank_cube), job)
    }

    fn inputs_with(
        &self,
        gpu: &Gpu,
        shared: &Shared,
        views: &[wgpu::TextureView; 4],
        env: &wgpu::TextureView,
        job: usize,
    ) -> wgpu::BindGroup {
        bind(
            gpu,
            &self.input_layout,
            &[
                Res::View(&views[0]),
                Res::View(&views[1]),
                Res::View(&views[2]),
                Res::View(&views[3]),
                Res::View(env),
                Res::Buf(&shared.state_out),
                Res::Buf(&self.jobs[job]),
            ],
        )
    }

    /// Updates the sky for the frame.  `full` refreshes everything at once.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        gpu: &Gpu,
        shared: &Shared,
        encoder: &mut wgpu::CommandEncoder,
        frame: &wgpu::BindGroup,
        key: [f32; 3],
        full: bool,
        index: u32,
    ) {
        let stale = self.built.is_none_or(|b| {
            (b[0] - key[0]).abs() > 5e-4
                || (b[1] - key[1]).abs() > 0.02 * b[1]
                || (b[2] - key[2]).abs() > 0.02
        });
        let d2 = |v: &wgpu::TextureView| bind(gpu, &self.out_2d, &[Res::View(v)]);
        let all = [true; 4];
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("sky"),
            timestamp_writes: None,
        });
        pass.set_bind_group(0, frame, &[]);
        let mut run =
            |pipeline, inputs: &wgpu::BindGroup, out: Option<&wgpu::BindGroup>, n: [u32; 3]| {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(1, inputs, &[]);
                if let Some(out) = out {
                    pass.set_bind_group(2, out, &[]);
                }
                pass.dispatch_workgroups(n[0], n[1], n[2]);
            };
        let p = &self.pipelines;
        if stale || full {
            self.built = Some(key);
            let none = self.inputs(gpu, shared, [false; 4], None, 0);
            run(
                &p.transmittance,
                &none,
                Some(&d2(&self.transmittance.view)),
                [32, 8, 1],
            );
            let one = self.inputs(gpu, shared, [true, false, false, false], None, 0);
            run(&p.scatter, &one, Some(&d2(&self.scatter.view)), [4, 4, 1]);
            let two = self.inputs(gpu, shared, [true, true, false, false], None, 0);
            run(&p.clear, &two, Some(&d2(&self.clear.view)), [24, 16, 1]);
            let out = bind(gpu, &self.out_3d, &[Res::View(&self.aerial.view)]);
            run(&p.aerial, &two, Some(&out), [8, 8, 8]);
        }

        let three = self.inputs(gpu, shared, [true, true, true, false], None, 0);
        let (w, h) = (self.dome.texture.width(), self.dome.texture.height());
        let mip = |i: u32| view_of(&self.dome.texture, Dim::D2, i..i + 1, 0..1);
        let step = if full { 1 } else { PHASES.isqrt() };
        run(
            &p.dome,
            &three,
            Some(&d2(&mip(0))),
            [w.div_ceil(8 * step), h.div_ceil(8 * step), 1],
        );
        run(
            &p.cloud_shadow,
            &three,
            Some(&d2(&self.cloud_shadow.view)),
            [32, 32, 1],
        );

        // Spread the rest over the frames between dome refreshes.
        if !full && !index.is_multiple_of(4) {
            return;
        }
        for i in 1..DOME_MIPS {
            let blank = || self.blank.view.clone();
            let views = [blank(), blank(), blank(), mip(i - 1)];
            let inputs = self.inputs_with(gpu, shared, &views, &self.blank_cube, 0);
            let size = |s: u32| (s >> i).max(1).div_ceil(8);
            run(
                &p.dome_mip,
                &inputs,
                Some(&d2(&mip(i))),
                [size(w), size(h), 1],
            );
        }
        let face = |i: u32| {
            let v = view_of(&self.env, Dim::D2Array, i..i + 1, 0..6);
            bind(gpu, &self.out_array, &[Res::View(&v)])
        };
        let n = ENV_SIZE / 8;
        run(
            &p.env,
            &self.inputs(gpu, shared, all, None, 0),
            Some(&face(0)),
            [n, n, 6],
        );
        for i in 1..ENV_MIPS {
            let source = view_of(&self.env, Dim::Cube, i - 1..i, 0..6);
            let inputs = self.inputs(gpu, shared, all, Some(&source), i as usize);
            let n = (ENV_SIZE >> i).div_ceil(8);
            run(&p.env_filter, &inputs, Some(&face(i)), [n, n, 6]);
        }
        let env = self.inputs(gpu, shared, all, Some(&self.env_cube), 0);
        run(&p.light, &env, None, [1, 1, 1]);
    }

    pub fn bytes(&self) -> u64 {
        let d = &self.dome.texture;
        d.width() as u64 * d.height() as u64 * 8 * 4 / 3 + 128 * 128 * 128 * 4 + (128 * 128 * 6 * 8)
    }
}
