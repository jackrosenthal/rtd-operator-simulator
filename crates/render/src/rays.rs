//! Acceleration structures of the scene, and the ray-traced passes.

use std::collections::HashMap;

use glam::DVec3;
use wgpu::{
    AccelerationStructureFlags as Flags, AccelerationStructureGeometryFlags as GeometryFlags,
    AccelerationStructureUpdateMode as Mode, BufferUsages, ShaderStages,
};

use crate::draws::ensure;
use crate::frame::HDR;
use crate::geometry::{Geometry, Mesh, MeshLod, Part};
use crate::gpu::Gpu;
use crate::material::Bucket;
use crate::pass::{Res, Slot, bind, fullscreen, layout, module, pipeline_layout};
use crate::renderer::glass_pipeline;
use crate::scene::Scene;
use crate::settings::Settings;
use crate::targets::RAY_SHADOW;
use crate::uploader::Vertex;

/// Triangles built per frame, unless one mesh has more.
const BUILD_BUDGET: u32 = 600_000;
/// Meshes with more triangles than this trace their next level.
const FINE: u32 = 60_000;
/// Triangles held at once: about 2 GB, at the 160 bytes that a structure
/// takes for each on the hungriest cards.
const HELD: u32 = 12_000_000;
/// How far past its range a level stays, as a factor of the distance.
const LINGER: f32 = 1.3;
/// Meters within which rays find geometry.
const RANGE: f32 = 900.0;

struct Built {
    blas: wgpu::Blas,
    /// Identifies the level's place in the pools.
    first_index: u32,
    triangles: u32,
    /// Row of the first part in this frame's table.
    row: u32,
    /// Frame that last listed the mesh.
    seen: u32,
}

pub(crate) struct Rays {
    built: HashMap<u32, Built>,
    tlas: wgpu::Tlas,
    capacity: u32,
    /// Whether the last frame left out any mesh in range.
    pub partial: bool,
    instances: wgpu::Buffer,
    parts: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    pub reflect: wgpu::RenderPipeline,
    pub shadow: wgpu::RenderPipeline,
    pub gather: wgpu::RenderPipeline,
    pub glass: wgpu::RenderPipeline,
    updates: u32,
}

fn casts(bucket: Bucket) -> bool {
    matches!(bucket, Bucket::Opaque | Bucket::Cutout | Bucket::Shade)
}

fn casters(l: &MeshLod) -> impl Iterator<Item = &Part> {
    l.parts.iter().filter(|p| casts(p.bucket))
}

fn triangles(l: &MeshLod) -> u32 {
    casters(l).map(|p| p.index_count / 3).sum()
}

fn first_index(l: &MeshLod) -> Option<u32> {
    casters(l).next().map(|p| p.first_index)
}

/// The level that a mesh draws at `size`, or the next one that is small enough.
fn level(mesh: &Mesh, size: f32) -> usize {
    let count = |l: &MeshLod| l.parts.iter().map(|p| p.index_count / 3).sum::<u32>();
    let fits = |l: &MeshLod| l.gpu.screen_size <= size && count(l) <= FINE;
    let last = mesh.lods.len().saturating_sub(1);
    mesh.lods.iter().position(fits).unwrap_or(last)
}

fn new_tlas(gpu: &Gpu, capacity: u32) -> wgpu::Tlas {
    gpu.device.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("ray scene"),
        max_instances: capacity,
        flags: Flags::PREFER_FAST_TRACE,
        update_mode: Mode::Build,
    })
}

impl Rays {
    /// `groups` are the layouts of the frame, the view, the scene, and the
    /// light.
    pub fn new(gpu: &Gpu, groups: [&wgpu::BindGroupLayout; 4]) -> Self {
        let s = Slot::Storage;
        let layout = layout(
            gpu,
            "rays",
            ShaderStages::FRAGMENT,
            &[Slot::Rays, s, s, s, s],
        );
        let with = |last: &[&str]| {
            let shared = [
                "rays",
                "frame",
                "atmosphere",
                "view",
                "scene",
                "material",
                "lighting",
                "probes",
                "trace",
            ];
            module(gpu, &[&shared, last].concat())
        };
        let code = with(&["traced"]);
        let [f, v, scene, light] = groups.map(Some);
        let all = pipeline_layout(gpu, &[f, v, scene, light, Some(&layout)]);
        let make = |entry, format| fullscreen(gpu, &code, entry, &all, format, None);
        let capacity = 4096;
        Self {
            built: HashMap::new(),
            tlas: new_tlas(gpu, capacity),
            capacity,
            updates: 0,
            partial: true,
            instances: gpu.buffer("ray instances", 65536, BufferUsages::STORAGE),
            parts: gpu.buffer("ray parts", 65536, BufferUsages::STORAGE),
            reflect: make("fs_reflect", HDR),
            shadow: make("fs_shadow", RAY_SHADOW),
            gather: make("fs_gather", HDR),
            glass: glass_pipeline(gpu, &with(&["around_rays", "cabin", "glass"]), &all),
            layout,
        }
    }

    /// Whether any effect of the settings follows rays.
    pub fn wanted(gpu: &Gpu, s: &Settings) -> bool {
        gpu.caps.rays
            && (s.ray_reflections || s.ray_sun_shadows || s.ray_lamp_shadows || s.ray_bounces)
    }

    /// Builds what is new near the camera, and the top level of the frame.
    /// `detail` is the size on screen of a mesh as far away as its radius.
    pub fn update(
        &mut self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        scene: &Scene,
        geometry: &Geometry,
        eye: DVec3,
        detail: f32,
    ) {
        self.updates = self.updates.wrapping_add(1);
        let index = self.updates;
        let mut near = Vec::new();
        for (i, slot) in scene.slots.iter().enumerate() {
            // Posed bodies would need a structure each per frame.
            if !slot.alive || !slot.inst.visible || slot.inst.figure.is_some() {
                continue;
            }
            let Some(mesh) = geometry.meshes.get(&slot.inst.mesh.0) else {
                continue;
            };
            let to = (slot.position - eye).as_vec3();
            let b = &mesh.bounds;
            let radius = b.radius() * slot.matrix.x_axis.length();
            let middle = to + slot.matrix * b.center();
            let distance = (middle.length() - radius).max(0.0);
            if distance > RANGE || radius < distance * 0.008 {
                continue;
            }
            let size = detail * radius / middle.length().max(radius);
            near.push((distance, size, i, slot, mesh));
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Software drivers bind less than the whole of a pool.
        let reach = gpu.device.limits().max_storage_buffer_binding_size;
        let mut parts: Vec<[u32; 2]> = Vec::new();
        let mut rows: Vec<[u32; 2]> = Vec::new();
        let mut placed = Vec::new();
        let mut fresh = Vec::new();
        let mut built = 0;
        self.partial = false;
        let mut held = 0;
        for (_, size, i, slot, mesh) in near {
            let id = slot.inst.mesh.0;
            let kept = self.built.get(&id).and_then(|b| {
                let at = |l| first_index(l) == Some(b.first_index);
                Some((b.seen == index, mesh.lods.iter().position(at)?))
            });
            let mut chosen = level(mesh, size);
            if let Some((listed, k)) = kept {
                let near_enough = level(mesh, size * LINGER)..=level(mesh, size / LINGER);
                let more = triangles(&mesh.lods[chosen]);
                let full = built > 0 && built + more > BUILD_BUDGET;
                // The nearest copy of a mesh picks for all.
                if listed || near_enough.contains(&k) || full {
                    chosen = k;
                }
            }
            let Some(l) = mesh.lods.get(chosen) else {
                continue;
            };
            let Some(first) = first_index(l) else {
                continue;
            };
            let list = casters(l);
            let count = triangles(l);
            if !matches!(kept, Some((true, _))) {
                if held + count > HELD {
                    self.partial = true;
                    continue;
                }
                held += count;
            }
            let end = casters(l).map(|p| p.first_index + p.index_count).max();
            let last = l.parts[0].base_vertex + l.vertex_count();
            if end.map(u64::from) > Some(reach / 4)
                || u64::from(last) > reach / size_of::<Vertex>() as u64
            {
                self.partial = true;
                continue;
            }
            if self.built.get(&id).is_none_or(|b| b.first_index != first) {
                if built > 0 && built + count > BUILD_BUDGET {
                    self.partial = true;
                    continue;
                }
                built += count;
                let sizes = sizes(l);
                let blas = gpu.device.create_blas(
                    &wgpu::CreateBlasDescriptor {
                        label: Some("ray mesh"),
                        flags: Flags::PREFER_FAST_TRACE,
                        update_mode: Mode::Build,
                    },
                    wgpu::BlasGeometrySizeDescriptors::Triangles {
                        descriptors: sizes.clone(),
                    },
                );
                fresh.push((id, chosen, sizes));
                self.built.insert(
                    id,
                    Built {
                        blas,
                        first_index: first,
                        triangles: count,
                        row: 0,
                        seen: index.wrapping_sub(1),
                    },
                );
            }
            let b = self.built.get_mut(&id).expect("built above");
            if b.seen != index {
                b.seen = index;
                b.row = parts.len() as u32;
                parts.extend(list.map(|p| [p.first_index, p.base_vertex]));
            }
            let o = (slot.position - eye).as_vec3();
            let row = |k: usize| slot.matrix.row(k).extend(o[k]).to_array();
            let transform = bytemuck::cast([row(0), row(1), row(2)]);
            rows.push([i as u32, b.row]);
            placed.push(wgpu::TlasInstance::new(&b.blas, transform, 0, 0xff));
        }
        let whole = self.built.values().map(|b| b.triangles).sum::<u32>();
        let idle = if whole > HELD { 1 } else { 900 };
        self.built
            .retain(|id, b| index.wrapping_sub(b.seen) < idle && geometry.meshes.contains_key(id));

        let count = placed.len() as u32;
        if count > self.capacity {
            self.capacity = count.next_power_of_two();
            self.tlas = new_tlas(gpu, self.capacity);
        }
        let mut placed = placed.into_iter();
        for slot in self.tlas.get_mut_slice(0..self.capacity as usize).unwrap() {
            *slot = placed.next();
        }
        for (buffer, bytes) in [
            (&mut self.instances, bytemuck::cast_slice::<_, u8>(&rows)),
            (&mut self.parts, bytemuck::cast_slice(&parts)),
        ] {
            ensure(gpu, buffer, bytes.len() as u64);
            gpu.queue.write_buffer(buffer, 0, bytes);
        }
        let entries: Vec<_> = fresh
            .iter()
            .map(|(id, chosen, sizes)| {
                let l = &geometry.meshes[id].lods[*chosen];
                let triangles = casters(l)
                    .zip(sizes)
                    .map(|(p, size)| wgpu::BlasTriangleGeometry {
                        size,
                        vertex_buffer: geometry.vertices(),
                        first_vertex: p.base_vertex,
                        vertex_stride: size_of::<Vertex>() as u64,
                        index_buffer: Some(geometry.indices()),
                        first_index: Some(p.first_index),
                        transform_buffer: None,
                        transform_buffer_offset: None,
                    });
                wgpu::BlasBuildEntry {
                    blas: &self.built[id].blas,
                    geometry: wgpu::BlasGeometries::TriangleGeometries(triangles.collect()),
                }
            })
            .collect();
        encoder.build_acceleration_structures(entries.iter(), [&self.tlas]);
    }

    pub fn group(&self, gpu: &Gpu, geometry: &Geometry) -> wgpu::BindGroup {
        let reach = gpu.device.limits().max_storage_buffer_binding_size;
        let pool = |b| Res::Window(b, reach.min(b.size()));
        bind(
            gpu,
            &self.layout,
            &[
                Res::Rays(&self.tlas),
                pool(geometry.vertices()),
                pool(geometry.indices()),
                Res::Buf(&self.instances),
                Res::Buf(&self.parts),
            ],
        )
    }
}

fn sizes(l: &MeshLod) -> Vec<wgpu::BlasTriangleGeometrySizeDescriptor> {
    casters(l)
        .map(|p| wgpu::BlasTriangleGeometrySizeDescriptor {
            vertex_format: wgpu::VertexFormat::Float32x3,
            vertex_count: l.vertex_count(),
            index_format: Some(wgpu::IndexFormat::Uint32),
            index_count: Some(p.index_count),
            flags: if p.bucket == Bucket::Opaque {
                GeometryFlags::OPAQUE
            } else {
                GeometryFlags::empty()
            },
        })
        .collect()
}
