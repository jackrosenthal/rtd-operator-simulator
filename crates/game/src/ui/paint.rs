//! Draws egui's output over the renderer's frame.

use egui::FullOutput;
use rtd_render::Ui as Pass;

/// Draws egui's output.
#[derive(Default)]
pub struct Painter {
    renderer: Option<(wgpu::TextureFormat, egui_wgpu::Renderer)>,
}

impl Painter {
    pub fn paint(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Pass<'_>,
        mut output: FullOutput,
        clear: bool,
    ) {
        let format = ui.target.format;
        if self.renderer.as_ref().is_none_or(|r| r.0 != format) {
            let r = egui_wgpu::Renderer::new(ui.device, format, Default::default());
            self.renderer = Some((format, r));
        }
        let Some((_, renderer)) = &mut self.renderer else {
            return;
        };
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                renderer.update_texture(ui.device, ui.queue, *id, delta);
            }
        }
        let jobs = ctx.tessellate(std::mem::take(&mut output.shapes), output.pixels_per_point);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [ui.target.width, ui.target.height],
            pixels_per_point: output.pixels_per_point,
        };
        let extra = renderer.update_buffers(ui.device, ui.queue, ui.encoder, &jobs, &screen);
        ui.queue.submit(extra);
        let load = if clear {
            wgpu::LoadOp::Clear(wgpu::Color::BLACK)
        } else {
            wgpu::LoadOp::Load
        };
        let mut pass = ui
            .encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ui"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: ui.target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            .forget_lifetime();
        renderer.render(&mut pass, &jobs, &screen);
        drop(pass);
        for id in &output.textures_delta.free {
            renderer.free_texture(id);
        }
        output.textures_delta.clear();
    }
}
