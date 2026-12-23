//! What each part of a frame costs on the graphics card.

use std::collections::VecDeque;
use std::ops::{Deref, DerefMut};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use wgpu::{BufferUsages, Features, PipelineStatisticsTypes};

use crate::gpu::Gpu;

/// Features that timing needs.
pub(crate) const TIMER: Features =
    Features::TIMESTAMP_QUERY.union(Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);

const MAX_MARKS: u32 = 64;
const MAX_PASSES: u32 = 96;
/// Frames in flight; the timer skips a frame when all are waiting.
const FRAMES: usize = 4;

const COUNTED: PipelineStatisticsTypes = PipelineStatisticsTypes::VERTEX_SHADER_INVOCATIONS
    .union(PipelineStatisticsTypes::CLIPPER_PRIMITIVES_OUT)
    .union(PipelineStatisticsTypes::FRAGMENT_SHADER_INVOCATIONS);

/// Work of the render passes of one name.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Work {
    pub vertices: u64,
    /// Triangles in sight, without those behind the camera or to the side.
    pub triangles: u64,
    /// Runs of the fragment shader, so pixels shaded twice count twice.
    pub pixels: u64,
}

/// Queries, and buffers to read the answers.
struct Queries {
    set: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    spare: Vec<wgpu::Buffer>,
    pending: VecDeque<Pending>,
    /// Numbers for each query.
    stride: u32,
}

struct Pending {
    names: Vec<&'static str>,
    buffer: wgpu::Buffer,
    ready: Receiver<bool>,
}

impl Queries {
    fn new(gpu: &Gpu, ty: wgpu::QueryType, count: u32, stride: u32) -> Self {
        let buffer = |usage| {
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("timer"),
                size: u64::from(count * stride) * 8,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            set: gpu.device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("timer"),
                ty,
                count,
            }),
            resolved: buffer(BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC),
            spare: (0..FRAMES)
                .map(|_| buffer(BufferUsages::COPY_DST | BufferUsages::MAP_READ))
                .collect(),
            pending: VecDeque::new(),
            stride,
        }
    }

    /// Calls `f` with the names and the answers of each finished frame.
    fn collect(&mut self, mut f: impl FnMut(&[&'static str], &[u64])) {
        while let Some(p) = self.pending.front() {
            match p.ready.try_recv() {
                Ok(true) => {
                    if let Ok(bytes) = p.buffer.get_mapped_range(..) {
                        f(&p.names, bytemuck::cast_slice(&bytes));
                    }
                    p.buffer.unmap();
                }
                Err(TryRecvError::Empty) => break,
                _ => {}
            }
            self.spare
                .extend(self.pending.pop_front().map(|p| p.buffer));
        }
    }

    fn resolve(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        count: u32,
        names: Vec<&'static str>,
    ) {
        let Some(buffer) = self.spare.pop() else {
            return;
        };
        encoder.resolve_query_set(&self.set, 0..count, &self.resolved, 0);
        let bytes = u64::from(count * self.stride) * 8;
        encoder.copy_buffer_to_buffer(&self.resolved, 0, &buffer, 0, bytes);
        let (tx, ready) = channel();
        encoder.map_buffer_on_submit(&buffer, wgpu::MapMode::Read, .., move |r| {
            tx.send(r.is_ok()).ok();
        });
        self.pending.push_back(Pending {
            names,
            buffer,
            ready,
        });
    }
}

#[derive(Default)]
pub(crate) struct Timer {
    marks: Option<Queries>,
    passes: Option<Queries>,
    /// Milliseconds per tick.
    period: f64,
    pub timings: Vec<(&'static str, f32)>,
    pub work: Vec<(&'static str, Work)>,
}

impl Timer {
    pub fn new(gpu: &Gpu) -> Self {
        let on = gpu.device.features().contains(TIMER);
        Self {
            marks: on.then(|| Queries::new(gpu, wgpu::QueryType::Timestamp, MAX_MARKS, 1)),
            period: f64::from(gpu.queue.get_timestamp_period()) * 1e-6,
            ..Self::default()
        }
    }

    /// Switches the counts of [`Work`], which slow the graphics card down.
    pub fn set_counting(&mut self, gpu: &Gpu, on: bool) {
        let able = Features::PIPELINE_STATISTICS_QUERY;
        self.work.clear();
        self.passes = (on && gpu.device.features().contains(able)).then(|| {
            let ty = wgpu::QueryType::PipelineStatistics(COUNTED);
            Queries::new(gpu, ty, MAX_PASSES, COUNTED.bits().count_ones())
        });
    }

    /// Collects finished frames, and starts a new one.
    pub fn start(mut self, gpu: &Gpu) -> Recorder {
        if self.marks.is_some() || self.passes.is_some() {
            gpu.device.poll(wgpu::PollType::Poll).ok();
        }
        if let Some(q) = &mut self.marks {
            q.collect(|names, ticks| self.timings = durations(names, ticks, self.period));
        }
        if let Some(q) = &mut self.passes {
            q.collect(|names, counts| self.work = totals(names, counts));
        }
        Recorder {
            encoder: gpu.device.create_command_encoder(&Default::default()),
            timer: self,
            marks: Vec::new(),
            passes: Vec::new(),
            name: "",
        }
    }
}

/// Command encoder that measures what is recorded.
pub(crate) struct Recorder {
    encoder: wgpu::CommandEncoder,
    timer: Timer,
    marks: Vec<&'static str>,
    passes: Vec<&'static str>,
    name: &'static str,
}

impl Deref for Recorder {
    type Target = wgpu::CommandEncoder;
    fn deref(&self) -> &Self::Target {
        &self.encoder
    }
}

impl DerefMut for Recorder {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.encoder
    }
}

impl Recorder {
    /// Counts the work from here to the next mark as `name`.
    pub fn mark(&mut self, name: &'static str) {
        let at = self.marks.len() as u32;
        if self.name == name {
            return;
        }
        self.name = name;
        let ready = |q: &&Queries| !q.spare.is_empty() && at + 1 < MAX_MARKS;
        if let Some(q) = self.timer.marks.as_ref().filter(ready) {
            self.encoder.write_timestamp(&q.set, at);
            self.marks.push(name);
        }
    }

    pub fn begin(&mut self, desc: &wgpu::RenderPassDescriptor<'_>) -> Pass<'_> {
        let at = self.passes.len() as u32;
        let ready = |q: &&Queries| !q.spare.is_empty() && at < MAX_PASSES;
        let mut pass = self.encoder.begin_render_pass(desc);
        let queries = self.timer.passes.as_ref().filter(ready);
        if let Some(q) = queries {
            pass.begin_pipeline_statistics_query(&q.set, at);
            self.passes.push(self.name);
        }
        Pass {
            pass,
            counted: queries.is_some(),
        }
    }

    pub fn finish(mut self) -> (wgpu::CommandBuffer, Timer) {
        let count = self.marks.len() as u32 + 1;
        if let Some(q) = self.timer.marks.as_mut().filter(|_| count > 1) {
            self.encoder.write_timestamp(&q.set, count - 1);
            q.resolve(&mut self.encoder, count, self.marks);
        }
        let count = self.passes.len() as u32;
        if let Some(q) = self.timer.passes.as_mut().filter(|_| count > 0) {
            q.resolve(&mut self.encoder, count, self.passes);
        }
        (self.encoder.finish(), self.timer)
    }
}

pub(crate) struct Pass<'e> {
    pass: wgpu::RenderPass<'e>,
    counted: bool,
}

impl<'e> Deref for Pass<'e> {
    type Target = wgpu::RenderPass<'e>;
    fn deref(&self) -> &Self::Target {
        &self.pass
    }
}

impl DerefMut for Pass<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.pass
    }
}

impl Drop for Pass<'_> {
    fn drop(&mut self) {
        if self.counted {
            self.pass.end_pipeline_statistics_query();
        }
    }
}

/// The entry for `name`, added at the end when missing.
fn entry<'a, T: Default>(out: &'a mut Vec<(&'static str, T)>, name: &'static str) -> &'a mut T {
    let at = out.iter().position(|o| o.0 == name).unwrap_or_else(|| {
        out.push((name, T::default()));
        out.len() - 1
    });
    &mut out[at].1
}

/// Adds up parts of the same name, in order of first appearance.
fn durations(names: &[&'static str], ticks: &[u64], period: f64) -> Vec<(&'static str, f32)> {
    let mut out = Vec::new();
    for (name, t) in names.iter().zip(ticks.windows(2)) {
        *entry(&mut out, name) += (t[1].saturating_sub(t[0]) as f64 * period) as f32;
    }
    out
}

fn totals(names: &[&'static str], counts: &[u64]) -> Vec<(&'static str, Work)> {
    let mut out: Vec<(&'static str, Work)> = Vec::new();
    for (name, c) in names.iter().zip(counts.as_chunks::<3>().0) {
        let w = entry(&mut out, name);
        w.vertices += c[0];
        w.triangles += c[1];
        w.pixels += c[2];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_names_add_up() {
        let got = durations(&["shadows", "sky", "shadows"], &[10, 30, 35, 40, 99], 0.5);
        assert_eq!(got, [("shadows", 12.5), ("sky", 2.5)]);
    }
}
