//! One vertex and one index buffer for every mesh, so a bucket draws with a
//! single multi-draw.

use std::collections::HashMap;
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use range_alloc::RangeAllocator;
use wgpu::BufferUsages;

use crate::gpu::Gpu;
use crate::material::{Bucket, GpuMaterial};
use crate::mesh::Bounds;
use crate::uploader::{PackedMesh, Vertex};

pub(crate) const NONE: u32 = u32::MAX;
/// Most bytes that a pool grows by at once, unless a mesh needs more.
const STEP: u64 = 48 << 20;

/// Bytes to keep free beside `held` bytes of meshes or images.
pub(crate) fn reserve(held: u64) -> u64 {
    (held / 4).min(96 << 20)
}

struct Pool {
    buffer: wgpu::Buffer,
    ranges: RangeAllocator<u32>,
    stride: u64,
    label: &'static str,
    usage: BufferUsages,
    /// Bytes copied to larger buffers so far.
    copied: u64,
}

impl Pool {
    fn new(
        gpu: &Gpu,
        label: &'static str,
        stride: u64,
        capacity: u32,
        usage: BufferUsages,
    ) -> Self {
        Self {
            buffer: gpu.buffer(label, capacity as u64 * stride, usage),
            ranges: RangeAllocator::new(0..capacity),
            stride,
            label,
            usage,
            copied: 0,
        }
    }

    /// Stores `data`, growing the buffer when full.  Returns `None` when the
    /// device allows no larger buffer.
    fn store<T: Pod>(&mut self, gpu: &Gpu, data: &[T], moved: &mut bool) -> Option<Range<u32>> {
        let len = (size_of_val(data) as u64 / self.stride) as u32;
        if len == 0 {
            return Some(0..0);
        }
        let range = match self.ranges.allocate_range(len) {
            Ok(r) => r,
            Err(_) => {
                let old = self.ranges.initial_range().end;
                let most = gpu.device.limits().max_buffer_size / self.stride;
                let new = old + old.min((STEP / self.stride) as u32);
                let new = u64::from(new).min(most) as u32;
                let new = new.max(old + len);
                if u64::from(new) > most {
                    return None;
                }
                self.grow(gpu, new);
                *moved = true;
                self.ranges
                    .allocate_range(len)
                    .expect("the pool just grew by enough")
            }
        };
        gpu.queue.write_buffer(
            &self.buffer,
            range.start as u64 * self.stride,
            bytemuck::cast_slice(data),
        );
        Some(range)
    }

    fn grow(&mut self, gpu: &Gpu, capacity: u32) {
        let buffer = gpu.buffer(self.label, u64::from(capacity) * self.stride, self.usage);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&self.buffer, 0, &buffer, 0, self.buffer.size());
        gpu.queue.submit([encoder.finish()]);
        self.copied += self.buffer.size();
        self.buffer = buffer;
        self.ranges.grow_to(capacity);
    }

    /// See [`crate::Renderer::reserve`].  Returns whether the buffer moved.
    fn reserve(&mut self, gpu: &Gpu) -> bool {
        let capacity = self.ranges.initial_range().end;
        let free = self.ranges.total_available();
        let room = reserve(u64::from(capacity - free) * self.stride) / self.stride;
        let most = gpu.device.limits().max_buffer_size / self.stride;
        let new = (u64::from(capacity - free) + room).min(most) as u32;
        if new <= capacity {
            return false;
        }
        self.grow(gpu, new);
        true
    }

    fn free(&mut self, range: Range<u32>) {
        if !range.is_empty() {
            self.ranges.free_range(range);
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct GpuMesh {
    pub center: [f32; 3],
    pub radius: f32,
    pub first_lod: u32,
    pub lod_count: u32,
    /// How many of the first levels only the main view shows.
    pub close: u32,
    pub pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub(crate) struct GpuLod {
    pub base_vertex: u32,
    /// How many vertices the morphs cover, from the first.
    pub morphed: u32,
    /// Offsets into the skin and morph pools, or `NONE`.
    pub skin: u32,
    pub morph: u32,
    pub morph_count: u32,
    pub first_part: u32,
    pub part_count: u32,
    pub screen_size: f32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Part {
    pub bucket: Bucket,
    pub order: i8,
    pub first_index: u32,
    pub index_count: u32,
    pub base_vertex: u32,
    pub sphere: Option<[f32; 4]>,
}

pub(crate) struct Mesh {
    pub bounds: Bounds,
    pub skinned: bool,
    pub close: u32,
    pub cabin: Option<GpuMaterial>,
    pub lods: Vec<MeshLod>,
    /// Row in the GPU mesh table.
    pub slot: u32,
}

pub(crate) struct MeshLod {
    pub gpu: GpuLod,
    pub parts: Vec<Part>,
    indices: Range<u32>,
    vertices: Range<u32>,
    skin: Range<u32>,
    morph: Range<u32>,
}

pub(crate) struct Geometry {
    vertices: Pool,
    indices: Pool,
    skin: Pool,
    morphs: Pool,
    pub meshes: HashMap<u32, Mesh>,
    free_slots: Vec<u32>,
    pub slots: u32,
    /// Changed since the draw layout was last built.
    pub changed: bool,
    pub generation: u32,
}

impl MeshLod {
    pub fn vertex_count(&self) -> u32 {
        self.vertices.len() as u32
    }
}

impl Geometry {
    pub fn new(gpu: &Gpu) -> Self {
        let stride = size_of::<Vertex>() as u64;
        let traced = if gpu.caps.rays {
            BufferUsages::BLAS_INPUT | BufferUsages::STORAGE
        } else {
            BufferUsages::empty()
        };
        Self {
            vertices: Pool::new(
                gpu,
                "vertices",
                stride,
                1 << 20,
                BufferUsages::VERTEX | traced,
            ),
            indices: Pool::new(gpu, "indices", 4, 3 << 20, BufferUsages::INDEX | traced),
            skin: Pool::new(gpu, "skin", 8, 1 << 16, BufferUsages::STORAGE),
            morphs: Pool::new(gpu, "morphs", 12, 1 << 16, BufferUsages::STORAGE),
            meshes: HashMap::new(),
            free_slots: Vec::new(),
            slots: 0,
            changed: true,
            generation: 0,
        }
    }

    pub fn vertices(&self) -> &wgpu::Buffer {
        &self.vertices.buffer
    }
    pub fn indices(&self) -> &wgpu::Buffer {
        &self.indices.buffer
    }
    pub fn skin(&self) -> &wgpu::Buffer {
        &self.skin.buffer
    }
    pub fn morphs(&self) -> &wgpu::Buffer {
        &self.morphs.buffer
    }

    /// Leaves the mesh out when no room is left.
    pub fn insert(&mut self, gpu: &Gpu, id: u32, mesh: PackedMesh) {
        let mut moved = false;
        let mut full = false;
        let skinned = mesh.lods.iter().any(|l| !l.skin.is_empty());
        let lods: Vec<_> = mesh
            .lods
            .into_iter()
            .map(|l| {
                let mut room = |r: Option<Range<u32>>| {
                    full |= r.is_none();
                    r.unwrap_or(0..0)
                };
                let vertices = room(self.vertices.store(gpu, &l.vertices, &mut moved));
                let indices = room(self.indices.store(gpu, &l.indices, &mut moved));
                let skin = room(self.skin.store(gpu, &l.skin, &mut moved));
                let morph = room(self.morphs.store(gpu, &l.morphs, &mut moved));
                let offset = |r: &Range<u32>| if r.is_empty() { NONE } else { r.start };
                MeshLod {
                    gpu: GpuLod {
                        base_vertex: vertices.start,
                        morphed: l.morphed,
                        skin: offset(&skin),
                        morph: offset(&morph),
                        morph_count: l.morph_count,
                        first_part: 0,
                        part_count: l.parts.len() as u32,
                        screen_size: l.screen_size,
                    },
                    parts: l
                        .parts
                        .iter()
                        .map(|p| Part {
                            bucket: p.queue.0,
                            order: p.queue.1,
                            first_index: indices.start + p.first,
                            index_count: p.count,
                            base_vertex: vertices.start,
                            sphere: p.sphere,
                        })
                        .collect(),
                    indices,
                    vertices,
                    skin,
                    morph,
                }
            })
            .collect();
        self.generation += moved as u32;
        if full {
            tracing::warn!("a mesh is left out, since the graphics card holds no larger buffer");
            self.free(lods);
            return;
        }
        let slot = self.free_slots.pop().unwrap_or_else(|| {
            self.slots += 1;
            self.slots - 1
        });
        self.meshes.insert(
            id,
            Mesh {
                bounds: mesh.bounds,
                skinned,
                close: mesh.close,
                cabin: mesh.cabin,
                lods,
                slot,
            },
        );
        self.changed = true;
    }

    pub fn remove(&mut self, id: u32) {
        let Some(mesh) = self.meshes.remove(&id) else {
            return;
        };
        self.free_slots.push(mesh.slot);
        self.free(mesh.lods);
        self.changed = true;
    }

    fn free(&mut self, lods: Vec<MeshLod>) {
        for l in lods {
            self.vertices.free(l.vertices);
            self.indices.free(l.indices);
            self.skin.free(l.skin);
            self.morphs.free(l.morph);
        }
    }

    pub fn reserve(&mut self, gpu: &Gpu) {
        let pools = [
            &mut self.vertices,
            &mut self.indices,
            &mut self.skin,
            &mut self.morphs,
        ];
        let moved = pools.into_iter().fold(false, |any, p| p.reserve(gpu) | any);
        self.generation += moved as u32;
    }

    pub fn copied(&self) -> u64 {
        self.pools().map(|p| p.copied).sum()
    }

    pub fn bytes(&self) -> u64 {
        self.pools().map(|p| p.buffer.size()).sum()
    }

    /// Bytes of vertices, indices, joints, and morphs of a mesh.
    pub fn size(&self, mesh: &Mesh) -> u64 {
        let ranges = |l: &MeshLod| {
            let of = |p: &Pool, r: &Range<u32>| p.stride * r.len() as u64;
            of(&self.vertices, &l.vertices)
                + of(&self.indices, &l.indices)
                + of(&self.skin, &l.skin)
                + of(&self.morphs, &l.morph)
        };
        mesh.lods.iter().map(ranges).sum()
    }

    /// Bytes that hold no mesh.
    pub fn spare(&self) -> impl Iterator<Item = (String, u64)> {
        self.pools().map(|p| {
            let free = u64::from(p.ranges.total_available()) * p.stride;
            (p.label.to_string(), free)
        })
    }

    fn pools(&self) -> impl Iterator<Item = &Pool> {
        [&self.vertices, &self.indices, &self.skin, &self.morphs].into_iter()
    }
}
