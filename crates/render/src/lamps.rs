//! Light of street lamps and shop fronts on the ground, in three square maps
//! seen from above and centered on the camera.  The maps wrap around, so that
//! moving on only redraws the blocks that come into range.  Only a flying camera
//! sees the widest.

use bytemuck::{Pod, Zeroable};
use glam::{DVec2, DVec3, IVec2, Vec3};
use wgpu::{TextureUsages, TextureViewDimension as Dim};

use crate::draws::ensure;
use crate::frame::HDR;
use crate::gpu::Gpu;
use crate::light::{Fixed, LightKind};
use crate::pass::{TextureSpec, begin, color, module, pipeline_layout, view_of};
use crate::scene::Scene;
use crate::timer::Recorder;

/// Texels per side.  Matches `lamps.wgsl`.
const SIZE: u32 = 512;
const BLOCK: u32 = 64;
const BLOCKS: i32 = (SIZE / BLOCK) as i32;
/// Meters per texel.  Matches `lighting.wgsl`.
const TEXEL: [f64; 3] = [1.0, 4.0, 16.0];
const LAYERS: u32 = 2 * TEXEL.len() as u32;
/// Meters to the end of the light at a street, and at any height.
const REACH: [f32; 2] = [760.0, 3400.0];
/// Meters above the sea that heights in the maps count from, so that half
/// floats hold them well.  Matches `lighting.wgsl`.
const DATUM: f64 = 1600.0;
/// Texels blended per frame, at most, unless one block takes more.
const BUDGET: u64 = 2_000_000;

/// Mirrors the inputs of `lamps.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Splat {
    place: [f32; 4],
    color: [f32; 4],
    shape: [f32; 4],
    aim: [f32; 4],
    reach: [u8; 32],
}

struct Lamp {
    at: DVec3,
    range: f32,
    splat: Splat,
}

pub(crate) struct LampMap {
    /// Two layers per map.
    pub view: wgpu::TextureView,
    layers: [wgpu::TextureView; LAYERS as usize],
    clear: wgpu::RenderPipeline,
    splat: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    /// World coordinates of what each block shows, or `None` when stale.
    blocks: [Vec<Option<IVec2>>; TEXEL.len()],
    /// Set to redraw everything in the next frame.
    pub hurry: bool,
}

/// Meters within which lamps light the ground below a camera `aloft` meters over
/// a street.
pub fn lamp_reach(aloft: f32) -> f32 {
    (REACH[0] + 40.0 * (aloft - 10.0).max(0.0)).min(REACH[1])
}

impl LampMap {
    pub fn new(gpu: &Gpu) -> Self {
        let mut spec = TextureSpec::new(SIZE, SIZE, HDR, TextureUsages::RENDER_ATTACHMENT);
        spec.size.2 = LAYERS;
        let texture = spec.create(gpu, "lamp map");
        let shader = module(gpu, &["frame", "lamps"]);
        let layout = pipeline_layout(gpu, &[]);
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Uint32x4, 5 => Uint32x4
        ];
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Splat>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attributes,
        })];
        let sum = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = |vertex, buffers, fragment, blend| {
            let target = Some(wgpu::ColorTargetState {
                format: HDR,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            });
            gpu.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("lamp map"),
                    layout: Some(&layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(vertex),
                        compilation_options: Default::default(),
                        buffers,
                    },
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleStrip,
                        ..Default::default()
                    },
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fragment),
                        compilation_options: Default::default(),
                        targets: &[target.clone(), target],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
        };
        let add = wgpu::BlendState {
            color: sum,
            alpha: sum,
        };
        Self {
            view: view_of(&texture, Dim::D2Array, 0..1, 0..LAYERS),
            layers: std::array::from_fn(|i| {
                view_of(&texture, Dim::D2, 0..1, i as u32..i as u32 + 1)
            }),
            clear: pipeline("vs_clear", &[], "fs_clear", None),
            splat: pipeline("vs", &buffers, "fs", Some(add)),
            buffer: gpu.buffer("lamp splats", 65536, wgpu::BufferUsages::VERTEX),
            blocks: std::array::from_fn(|_| vec![None; (BLOCKS * BLOCKS) as usize]),
            hurry: true,
        }
    }

    pub fn forget(&mut self) {
        for b in &mut self.blocks {
            b.fill(None);
        }
        self.hurry = true;
    }

    /// Redraws blocks near `eye` that are out of date, the nearest first.
    pub fn update(&mut self, gpu: &Gpu, encoder: &mut Recorder, scene: &mut Scene, eye: DVec2) {
        for (at, range) in scene.relit.drain(..) {
            for (blocks, texel) in self.blocks.iter_mut().zip(TEXEL) {
                let size = texel * f64::from(BLOCK);
                for b in blocks.iter_mut() {
                    if b.is_some_and(|w| touches(at, range, w, size)) {
                        *b = None;
                    }
                }
            }
        }
        let maps = 2 + (lamp_reach(scene.aloft) > REACH[0]) as usize;
        let mut stale = Vec::new();
        for (map, (blocks, texel)) in self.blocks.iter().zip(TEXEL).enumerate().take(maps) {
            let size = texel * f64::from(BLOCK);
            let first = (eye / size).round().as_ivec2() - BLOCKS / 2;
            for i in 0..BLOCKS * BLOCKS {
                let w = first + IVec2::new(i % BLOCKS, i / BLOCKS);
                if blocks[slot(w)] != Some(w) {
                    let away = eye.distance((w.as_dvec2() + 0.5) * size);
                    stale.push((away, map, w));
                }
            }
        }
        if stale.is_empty() {
            return;
        }
        stale.sort_by(|a, b| a.0.total_cmp(&b.0));
        let lamps: Vec<Lamp> = scene.lights.iter().flatten().filter_map(lamp).collect();
        let mut splats: Vec<Splat> = Vec::new();
        let mut jobs = Vec::new();
        let mut spent = 0;
        for (_, map, w) in stale {
            if spent > BUDGET && !self.hurry {
                break;
            }
            let texel = TEXEL[map];
            let size = texel * f64::from(BLOCK);
            let corner = w.as_dvec2() * size;
            let at = w.rem_euclid(IVec2::splat(BLOCKS)).as_uvec2() * BLOCK;
            let from = splats.len() as u32;
            for l in &lamps {
                if !touches(l.at.truncate(), l.range, w, size) {
                    continue;
                }
                let c = (l.at.truncate() - corner) / texel + at.as_dvec2();
                let mut s = l.splat;
                s.place = [c.x as f32, c.y as f32, l.range, texel as f32];
                splats.push(s);
                // The shader takes a sample every 4 meters in the widest map.
                let step = texel.min(4.0);
                let across = (2.0 * l.range / step as f32).min((size / step) as f32);
                spent += (across * across) as u64;
            }
            jobs.push((map, at, from..splats.len() as u32));
            self.blocks[map][slot(w)] = Some(w);
        }
        self.hurry = false;
        encoder.mark("lamp map");
        let bytes: &[u8] = bytemuck::cast_slice(&splats);
        ensure(gpu, &mut self.buffer, "lamp splats", bytes.len() as u64);
        gpu.queue.write_buffer(&self.buffer, 0, bytes);
        for map in 0..TEXEL.len() {
            if jobs.iter().all(|j| j.0 != map) {
                continue;
            }
            let [a, b] = [0, 1].map(|i| color(&self.layers[map * 2 + i], None));
            let mut pass = begin(encoder, "lamp map", &[a, b], None);
            pass.set_vertex_buffer(0, self.buffer.slice(..));
            for (_, at, range) in jobs.iter().filter(|j| j.0 == map) {
                pass.set_scissor_rect(at.x, at.y, BLOCK, BLOCK);
                pass.set_pipeline(&self.clear);
                pass.draw(0..4, 0..1);
                if !range.is_empty() {
                    pass.set_pipeline(&self.splat);
                    pass.draw(0..4, range.clone());
                }
            }
        }
    }
}

/// Where a block of the world lies in the map, which wraps around.
fn slot(w: IVec2) -> usize {
    let p = w.rem_euclid(IVec2::splat(BLOCKS));
    (p.y * BLOCKS + p.x) as usize
}

fn touches(at: DVec2, range: f32, block: IVec2, size: f64) -> bool {
    let lo = block.as_dvec2() * size;
    // A texel more, for the filter.
    at.distance(at.clamp(lo, lo + size)) < f64::from(range) + size / f64::from(BLOCK)
}

fn lamp(l: &crate::light::Light) -> Option<Lamp> {
    let Fixed { mount, road, reach } = l.fixed?;
    if !l.enabled {
        return None;
    }
    let (aim, outer, inner) = match l.kind {
        LightKind::Point => (Vec3::NEG_Z, -2.0, -1.5),
        LightKind::Spot {
            direction,
            inner,
            outer,
        } => (
            direction.normalize_or(Vec3::NEG_Z),
            outer.cos(),
            inner.min(outer - 0.01).cos(),
        ),
    };
    let aim = road.map_or(aim, |a| Vec3::new(a.cos(), a.sin(), 0.0));
    let c = l.color.map(|c| c * l.intensity);
    Some(Lamp {
        at: l.position,
        range: l.range,
        splat: Splat {
            place: [0.0; 4],
            color: [c[0], c[1], c[2], mount],
            shape: [
                (l.position.z - DATUM) as f32,
                outer,
                inner,
                road.is_some() as u8 as f32,
            ],
            aim: aim.extend(0.0).to_array(),
            reach,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_around_the_camera_have_slots_of_their_own() {
        let first = IVec2::new(-5, 3);
        let mut slots: Vec<usize> = (0..BLOCKS * BLOCKS)
            .map(|i| slot(first + IVec2::new(i % BLOCKS, i / BLOCKS)))
            .collect();
        slots.sort_unstable();
        slots.dedup();
        assert_eq!(slots.len(), (BLOCKS * BLOCKS) as usize);
    }
}
