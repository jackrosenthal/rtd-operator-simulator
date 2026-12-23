//! Frame times, memory, and the size of the scene.

use std::collections::VecDeque;

use egui::{Align2, Color32, Context, Id, RichText, pos2, vec2};

use super::theme;
use crate::view::View;

const FRAMES: usize = 240;

#[derive(Clone, Copy, Default)]
struct Frame {
    total: f32,
    update: f32,
    cpu: f32,
    sim: f32,
}

#[derive(Default)]
pub struct Overlay {
    pub on: bool,
    frames: VecDeque<Frame>,
}

impl Overlay {
    /// Milliseconds: between frames, before drawing, in all, and for physics.
    pub fn record(&mut self, total: f32, update: f32, cpu: f32, sim: f32) {
        self.frames.push_back(Frame {
            total,
            update,
            cpu,
            sim,
        });
        if self.frames.len() > FRAMES {
            self.frames.pop_front();
        }
    }

    pub fn show(&self, ctx: &Context, view: &View) {
        if !self.on || self.frames.is_empty() {
            return;
        }
        let n = self.frames.len() as f32;
        let mean = |f: fn(&Frame) -> f32| self.frames.iter().map(f).sum::<f32>() / n;
        let worst = self.frames.iter().map(|f| f.total).fold(0.0, f32::max);
        let s = view.renderer.stats();
        let total = mean(|f| f.total).max(0.01);
        let mut lines = vec![
            format!(
                "{:.0} fps   {total:.1} ms, worst {worst:.1}",
                1000.0 / total
            ),
            format!(
                "CPU {:.1} ms   update {:.1}   physics {:.2}",
                mean(|f| f.cpu),
                mean(|f| f.update),
                mean(|f| f.sim)
            ),
            format!(
                "{} instances   {} draws   {:.2} M triangles",
                s.instances,
                s.draws,
                s.triangles as f64 / 1e6
            ),
            format!("GPU memory {:.0} MB", s.scene_bytes as f64 / 1e6),
        ];
        if let Some(mb) = resident() {
            lines.push(format!("Memory {mb:.0} MB"));
        }
        egui::Area::new(Id::unique("overlay"))
            .anchor(Align2::LEFT_TOP, vec2(16.0, 16.0))
            .interactable(false)
            .show(ctx, |ui| {
                theme::glass().show(ui, |ui| {
                    ui.set_width(300.0);
                    for l in lines {
                        ui.label(RichText::new(l).monospace().size(12.5));
                    }
                    let (r, _) = ui.allocate_exact_size(vec2(300.0, 48.0), egui::Sense::hover());
                    for (i, f) in self.frames.iter().enumerate() {
                        let x = r.left() + i as f32 / FRAMES as f32 * r.width();
                        let h = (f.total / 50.0).min(1.0) * r.height();
                        let color = if f.total > 34.0 {
                            theme::RED
                        } else {
                            Color32::GRAY
                        };
                        ui.painter().line_segment(
                            [pos2(x, r.bottom()), pos2(x, r.bottom() - h)],
                            (1.0, color),
                        );
                    }
                });
            });
    }
}

/// Megabytes of memory in use, where the system tells.
fn resident() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/self/statm").ok()?;
    let pages: f64 = text.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages * 4096.0 / 1e6)
}
