//! GPU time of each part of a frame.

use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use wgpu::{BufferUsages, Features};

use crate::gpu::Gpu;

/// Features that timing needs.
pub(crate) const TIMER: Features =
    Features::TIMESTAMP_QUERY.union(Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);

const MAX_MARKS: u32 = 64;
const SIZE: u64 = MAX_MARKS as u64 * 8;
/// Frames in flight; the timer skips a frame when all are waiting.
const FRAMES: usize = 4;

struct Queries {
    set: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    /// Milliseconds per tick.
    period: f64,
}

struct Pending {
    names: Vec<&'static str>,
    buffer: wgpu::Buffer,
    ready: Receiver<bool>,
}

#[derive(Default)]
pub(crate) struct Timer {
    queries: Option<Queries>,
    /// Parts of the frame being recorded.
    names: Vec<&'static str>,
    recording: bool,
    pending: VecDeque<Pending>,
    spare: Vec<wgpu::Buffer>,
    latest: Vec<(&'static str, f32)>,
}

impl Timer {
    pub fn new(gpu: &Gpu) -> Self {
        if !gpu.device.features().contains(TIMER) {
            return Self::default();
        }
        let buffer = |usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("timer"),
                size: SIZE,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            queries: Some(Queries {
                set: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("timer"),
                    ty: wgpu::QueryType::Timestamp,
                    count: MAX_MARKS,
                }),
                resolved: buffer(BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC),
                period: f64::from(gpu.queue.get_timestamp_period()) * 1e-6,
            }),
            spare: (0..FRAMES)
                .map(|_| buffer(BufferUsages::COPY_DST | BufferUsages::MAP_READ))
                .collect(),
            ..Self::default()
        }
    }

    /// Milliseconds by name, for the latest frame that the GPU finished.
    pub fn latest(&self) -> &[(&'static str, f32)] {
        &self.latest
    }

    /// Collects finished frames, and starts a new one.
    pub fn start(&mut self, gpu: &Gpu) {
        let Some(queries) = &self.queries else {
            return;
        };
        gpu.device.poll(wgpu::PollType::Poll).ok();
        while let Some(p) = self.pending.front() {
            match p.ready.try_recv() {
                Ok(true) => {
                    if let Ok(bytes) = p.buffer.get_mapped_range(..) {
                        let ticks: &[u64] = bytemuck::cast_slice(&bytes);
                        self.latest = sums(&p.names, ticks, queries.period);
                    }
                    p.buffer.unmap();
                }
                Err(TryRecvError::Empty) => break,
                _ => {}
            }
            self.spare
                .extend(self.pending.pop_front().map(|p| p.buffer));
        }
        self.names.clear();
        self.recording = !self.spare.is_empty();
    }

    /// Counts the work from here to the next mark as `name`.
    pub fn mark(&mut self, encoder: &mut wgpu::CommandEncoder, name: &'static str) {
        let at = self.names.len() as u32;
        // The last query ends the frame.
        if !self.recording || at + 1 == MAX_MARKS || self.names.last() == Some(&name) {
            return;
        }
        if let Some(q) = &self.queries {
            encoder.write_timestamp(&q.set, at);
            self.names.push(name);
        }
    }

    /// Ends the frame's last part.
    pub fn finish(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let Some(q) = self.queries.as_ref().filter(|_| !self.names.is_empty()) else {
            return;
        };
        let Some(buffer) = self.spare.pop() else {
            return;
        };
        let count = self.names.len() as u32 + 1;
        encoder.write_timestamp(&q.set, count - 1);
        encoder.resolve_query_set(&q.set, 0..count, &q.resolved, 0);
        encoder.copy_buffer_to_buffer(&q.resolved, 0, &buffer, 0, u64::from(count) * 8);
        let (tx, ready) = channel();
        encoder.map_buffer_on_submit(&buffer, wgpu::MapMode::Read, .., move |r| {
            tx.send(r.is_ok()).ok();
        });
        self.pending.push_back(Pending {
            names: std::mem::take(&mut self.names),
            buffer,
            ready,
        });
    }
}

/// Adds up parts of the same name, in order of first appearance.
fn sums(names: &[&'static str], ticks: &[u64], period: f64) -> Vec<(&'static str, f32)> {
    let mut out: Vec<(&'static str, f32)> = Vec::new();
    for (&name, t) in names.iter().zip(ticks.windows(2)) {
        let ms = (t[1].saturating_sub(t[0]) as f64 * period) as f32;
        match out.iter_mut().find(|o| o.0 == name) {
            Some(o) => o.1 += ms,
            None => out.push((name, ms)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_names_add_up() {
        let got = sums(&["shadows", "sky", "shadows"], &[10, 30, 35, 40, 99], 0.5);
        assert_eq!(got, [("shadows", 12.5), ("sky", 2.5)]);
    }
}
