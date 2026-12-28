//! Draws egui's output over the renderer's frame.

use egui::FullOutput;
use rtd_render::{Gpu, Ui as Pass};

/// Draws egui's output.
#[derive(Default)]
pub struct Painter {
    renderer: Option<(wgpu::TextureFormat, egui_wgpu::Renderer)>,
    pending_free: Vec<egui::TextureId>,
}

impl Painter {
    fn renderer(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> &mut egui_wgpu::Renderer {
        if self.renderer.as_ref().is_none_or(|r| r.0 != format) {
            let r = egui_wgpu::Renderer::new(device, format, Default::default());
            self.renderer = Some((format, r));
            self.pending_free.clear();
        }
        &mut self.renderer.as_mut().expect("made above").1
    }

    /// Lets the interface draw a texture.
    pub fn adopt(
        &mut self,
        gpu: &Gpu,
        format: wgpu::TextureFormat,
        view: &wgpu::TextureView,
        filter: wgpu::FilterMode,
    ) -> egui::TextureId {
        self.renderer(&gpu.device, format)
            .register_native_texture(&gpu.device, view, filter)
    }

    pub fn release(&mut self, id: egui::TextureId) {
        if let Some((_, r)) = &mut self.renderer {
            r.free_texture(&id);
        }
    }

    pub fn paint(
        &mut self,
        ctx: &egui::Context,
        ui: &mut Pass<'_>,
        mut output: FullOutput,
        clear: bool,
    ) {
        self.finish();
        let renderer = self.renderer(ui.device, ui.target.format);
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
        // Textures retired in this frame may still be drawn by `ui.encoder`;
        // free them in `finish` once the caller submits the command buffer.
        for id in &output.textures_delta.free {
            self.pending_free.push(*id);
        }
        output.textures_delta.clear();
    }

    /// Frees textures retired by the last [`Self::paint`], after its command
    /// buffer has been submitted.
    pub fn finish(&mut self) {
        if let Some((_, renderer)) = &mut self.renderer {
            for id in self.pending_free.drain(..) {
                renderer.free_texture(&id);
            }
        } else {
            self.pending_free.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rtd_render::Capture;

    #[test]
    fn a_texture_dropped_on_the_frame_it_draws_survives_until_submit() {
        let Ok(gpu) = Gpu::headless(&Default::default()) else {
            return;
        };
        let capture = Capture::with_format(&gpu, wgpu::TextureFormat::Rgba8UnormSrgb, 64, 64);
        let ctx = egui::Context::default();
        let mut painter = Painter::default();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let image = egui::ColorImage::filled([4, 4], egui::Color32::WHITE);
            let handle = ui
                .ctx()
                .load_texture("ephemeral", image, egui::TextureOptions::LINEAR);
            ui.image((handle.id(), egui::vec2(16.0, 16.0)));
            drop(handle);
        });
        assert!(
            !output.textures_delta.free.is_empty(),
            "dropping the handle during the frame should schedule it to be freed"
        );
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        painter.paint(
            &ctx,
            &mut Pass {
                device: &gpu.device,
                queue: &gpu.queue,
                encoder: &mut encoder,
                target: capture.target(),
            },
            output,
            true,
        );
        gpu.queue.submit([encoder.finish()]);
        painter.finish();
        assert!(painter.pending_free.is_empty());
    }
}
