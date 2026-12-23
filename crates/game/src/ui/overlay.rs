//! Frame times, memory, and the size of the scene.

use std::collections::VecDeque;

use egui::{Align2, Color32, Context, Id, pos2, vec2};

use super::theme;
use crate::view::View;

const FRAMES: usize = 240;
/// Seconds of driving between two summaries in the log.
const REPORT: f32 = 30.0;

#[derive(Clone, Copy, Default)]
pub struct Frame {
    pub total: f32,
    pub update: f32,
    pub cpu: f32,
    pub sim: f32,
}

#[derive(Default)]
pub struct Overlay {
    pub on: bool,
    frames: VecDeque<Frame>,
    /// Milliseconds between frames since the last summary in the log.
    since: Vec<f32>,
}

impl Overlay {
    pub fn last(&self) -> Frame {
        self.frames.back().copied().unwrap_or_default()
    }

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

    /// Writes a summary of the frame times to the log now and then.
    pub fn report(&mut self, total: f32, view: &View) {
        self.since.push(total);
        let sum: f32 = self.since.iter().sum();
        if sum < REPORT * 1e3 {
            return;
        }
        let mut times = std::mem::take(&mut self.since);
        times.sort_by(f32::total_cmp);
        let at = |share: f32| times[(share * (times.len() - 1) as f32) as usize];
        let s = view.renderer.stats();
        tracing::info!(
            "{:.0} fps, median {:.1} ms, 99% within {:.1} ms, worst {:.1} ms, {} draws, \
             {:.2} M triangles, {:.0} MB on the graphics card, {:.0} MB in memory",
            times.len() as f32 / sum * 1e3,
            at(0.5),
            at(0.99),
            at(1.0),
            s.draws,
            s.triangles as f64 / 1e6,
            s.scene_bytes as f64 / 1e6,
            resident().unwrap_or(0.0),
        );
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
        let card: f32 = view.renderer.timings().iter().map(|t| t.1).sum();
        if card > 0.0 {
            lines.push(format!("GPU {card:.1} ms"));
        }
        if let Some(mb) = resident() {
            lines.push(format!("Memory {mb:.0} MB"));
        }
        egui::Area::new(Id::unique("overlay"))
            .anchor(Align2::LEFT_CENTER, vec2(16.0, 0.0))
            .interactable(false)
            .show(ctx, |ui| {
                theme::glass().show(ui, |ui| {
                    ui.set_width(300.0);
                    for l in lines {
                        ui.label(theme::muted(&l).size(12.5).color(theme::TEXT));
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

/// Megabytes of memory in use.
pub fn resident() -> Option<f64> {
    let pid = sysinfo::get_current_pid().ok()?;
    let mut system = sysinfo::System::new().ok()?;
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[pid]),
        false,
        sysinfo::ProcessRefreshKind::nothing().with_memory(),
    );
    Some(system.process(pid)?.memory() as f64 / 1e6)
}
