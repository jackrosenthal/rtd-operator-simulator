use crate::draws::{Draws, VIEW_STRIDE};
use crate::gpu::Gpu;

/// Frustum culling and level-of-detail selection in compute.
pub(crate) struct Culling {
    pipeline: wgpu::ComputePipeline,
}

impl Culling {
    pub fn new(gpu: &Gpu) -> Self {
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("cull"),
                source: wgpu::ShaderSource::Wgsl(include_str!("shaders/cull.wgsl").into()),
            });
        let pipeline = gpu
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("cull"),
                layout: None,
                module: &module,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache: None,
            });
        Self { pipeline }
    }

    pub fn run(&self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, draws: &Draws, views: u32) {
        draws.reset_commands(encoder, views);
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("cull"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        for i in 0..views {
            let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cull"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &draws.cull_views,
                            offset: i as u64 * VIEW_STRIDE,
                            size: wgpu::BufferSize::new(VIEW_STRIDE),
                        }),
                    },
                    entry(1, &draws.instances),
                    entry(2, &draws.meshes),
                    entry(3, &draws.lods),
                    entry(4, &draws.part_commands),
                    entry(5, &draws.commands),
                    // All slices together can pass the limit of a binding.
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &draws.visible,
                            offset: draws.visible_offset(i as usize).into(),
                            size: wgpu::BufferSize::new(draws.visible_size()),
                        }),
                    },
                    entry(7, &draws.part_spheres),
                ],
            });
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(draws.instance_count().div_ceil(64).max(1), 1, 1);
        }
    }
}

fn entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}
