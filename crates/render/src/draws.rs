//! GPU copies of the scene, and the per-view lists of what to draw.

use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, IVec3, Mat3, Vec3, Vec4};
use wgpu::BufferUsages;

use crate::geometry::{Geometry, GpuLod, GpuMesh, NONE, Part};
use crate::gpu::Gpu;
use crate::material::Bucket;
use crate::renderer::Cost;
use crate::scene::{Scene, SceneId, Slot};

/// World positions split into an integer cell and an offset, so `f32` math
/// keeps sub-millimeter precision anywhere in the district.
pub(crate) const CELL: f64 = 256.0;

pub(crate) fn split(p: DVec3) -> (IVec3, Vec3) {
    let cell = (p / CELL).floor();
    (cell.as_ivec3(), (p - cell * CELL).as_vec3())
}

pub(crate) const FLAG_VISIBLE: u32 = 1;
pub(crate) const FLAG_SHADOW: u32 = 2;
/// Each instance has one of these two.
pub(crate) const FLAG_MOVES: u32 = 4;
pub(crate) const FLAG_STILL: u32 = 8;

fn flags(slot: &Slot) -> u32 {
    if !slot.alive || !slot.inst.visible {
        return 0;
    }
    let shadow = if slot.inst.cast_shadows {
        FLAG_SHADOW
    } else {
        0
    };
    let motion = if slot.moves { FLAG_MOVES } else { FLAG_STILL };
    FLAG_VISIBLE | shadow | motion
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct GpuInstance {
    /// Rows of the rotation-scale matrix; `w` holds the offset in the cell.
    rows: [[f32; 4]; 3],
    prev_rows: [[f32; 4]; 3],
    cell: [i32; 3],
    mesh: u32,
    prev_cell: [i32; 3],
    flags: u32,
    tint: [f32; 3],
    seed: f32,
    emissive: f32,
    dirt: f32,
    figure: u32,
    material: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct GpuFigure {
    pose: u32,
    morphs: [u32; 2],
    /// Linear RGB, 11-11-10 bits, for tint slots 1 to 7.
    colors: [u32; 7],
    sky: f32,
    pad: u32,
}

/// What a view draws, mirrored in `cull.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct CullView {
    pub planes: [[f32; 4]; 6],
    pub cell: [i32; 3],
    /// Bit per bucket.
    pub buckets: u32,
    pub offset: [f32; 3],
    /// Sphere radius over distance to share of the viewport height.
    pub lod_scale: f32,
    /// Position that picks the level of detail, relative to the origin.
    pub lod_origin: [f32; 3],
    /// Instances need these flags.
    pub flags: u32,
    /// Smaller instances are skipped.
    pub min_size: f32,
    pub instance_count: u32,
    pub command_offset: u32,
    /// Start of the slice of `visible`, within the batch.
    pub visible_offset: u32,
    /// Largest size per meter of radius, however close the camera is.
    pub size_cap: f32,
    /// Smaller instances are skipped, in meters.
    pub min_radius: f32,
    /// How many of the planes cut parts off a mesh; the rest only skip whole
    /// instances.
    pub part_planes: u32,
    /// Whether to skip each mesh's `close` levels.
    pub secondary: u32,
}

impl CullView {
    /// Picks levels as though everything were `1 / k` times as far, and still
    /// skips the same instances.
    pub fn coarser(mut self, k: f32) -> Self {
        self.lod_scale *= k;
        self.min_size *= k;
        self
    }

    /// Only the instances which have these flags as well.
    pub fn only(mut self, flags: u32) -> Self {
        self.flags |= flags;
        self
    }

    pub fn new(
        origin: DVec3,
        planes: &[Vec4],
        buckets: &[Bucket],
        lod_origin: DVec3,
        lod_scale: f32,
    ) -> Self {
        let (cell, offset) = split(origin);
        let mut all = [[0.0, 0.0, 0.0, 1.0]; 6];
        for (dst, src) in all.iter_mut().zip(planes) {
            *dst = src.to_array();
        }
        Self {
            planes: all,
            cell: cell.to_array(),
            buckets: buckets.iter().fold(0, |m, b| m | 1 << *b as u32),
            offset: offset.to_array(),
            lod_scale,
            lod_origin: (lod_origin - origin).as_vec3().to_array(),
            flags: FLAG_VISIBLE,
            min_size: 0.0,
            instance_count: 0,
            command_offset: 0,
            visible_offset: 0,
            size_cap: f32::MAX,
            min_radius: 0.0,
            part_planes: 6,
            secondary: 1,
        }
    }

    /// Whether a sphere, relative to the origin, is out of sight.
    fn outside(&self, center: Vec3, radius: f32, planes: u32) -> bool {
        self.planes[..planes as usize]
            .iter()
            .any(|p| Vec4::from(*p).dot(center.extend(1.0)) < -radius)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct DrawCommand {
    index_count: u32,
    instance_count: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
}

struct Tracked {
    /// Mesh handle, or `NONE` when the slot is empty.
    mesh: u32,
    figure: u32,
}

pub(crate) struct Draws {
    pub instances: wgpu::Buffer,
    pub meshes: wgpu::Buffer,
    pub lods: wgpu::Buffer,
    pub part_commands: wgpu::Buffer,
    pub part_spheres: wgpu::Buffer,
    pub figures: wgpu::Buffer,
    pub poses: wgpu::Buffer,
    pub bones: wgpu::Buffer,
    /// One draw command per part, per view.
    pub commands: wgpu::Buffer,
    /// `(instance, lod)` pairs, per view.
    pub visible: wgpu::Buffer,
    pub cull_views: wgpu::Buffer,

    /// The scene last drawn.
    pub scene: Option<SceneId>,
    tracked: Vec<Tracked>,
    /// Instances and reserved draws per mesh handle.
    counts: HashMap<u32, (u32, u32)>,
    waiting: Vec<u32>,
    free_figures: Vec<u32>,
    figure_count: u32,
    pose_slots: Vec<PoseSlot>,
    bone_data: Vec<[[f32; 4]; 3]>,
    moving_poses: Vec<u32>,

    cpu_meshes: Vec<GpuMesh>,
    cpu_lods: Vec<GpuLod>,
    cpu_part_commands: Vec<u32>,
    cpu_part_spheres: Vec<[f32; 4]>,
    template: Vec<DrawCommand>,
    template_buffer: wgpu::Buffer,
    /// Range of `template` per bucket.
    buckets: [(u32, u32); Bucket::COUNT],
    pub visible_per_view: u32,
    pub commands_per_view: u32,
    relayout: bool,
    views: u32,
    pub generation: u32,
    /// CPU culling results: commands per view.
    direct: Vec<Vec<DrawCommand>>,
    pub stats: DrawStats,
    tally: Option<(wgpu::Buffer, Receiver<bool>)>,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct DrawStats {
    pub instances: u32,
    pub draws: u32,
    pub triangles: u64,
}

impl DrawStats {
    fn add(&mut self, commands: &[DrawCommand]) {
        for c in commands {
            self.draws += (c.instance_count > 0) as u32;
            self.instances += c.instance_count;
            self.triangles += c.instance_count as u64 * c.index_count as u64 / 3;
        }
    }
}

#[derive(Default)]
struct PoseSlot {
    first: u32,
    count: u32,
    /// Which half of the slot's bones is current.
    half: u32,
    settled: bool,
}

const COMMAND_SIZE: u64 = size_of::<DrawCommand>() as u64;
pub(crate) const VIEW_STRIDE: u64 = 256;

impl Draws {
    pub fn new(gpu: &Gpu) -> Self {
        let s = BufferUsages::STORAGE;
        Self {
            instances: gpu.buffer("instances", 4096 * size_of::<GpuInstance>() as u64, s),
            meshes: gpu.buffer("mesh table", 64, s),
            lods: gpu.buffer("lod table", 64, s),
            part_commands: gpu.buffer("part commands", 64, s),
            part_spheres: gpu.buffer("part spheres", 64, s),
            figures: gpu.buffer("figures", 256 * size_of::<GpuFigure>() as u64, s),
            poses: gpu.buffer("poses", 256 * 8, s),
            bones: gpu.buffer("bones", 4096 * 48, s),
            commands: gpu.buffer("draw commands", 64, s | BufferUsages::INDIRECT),
            visible: gpu.buffer("visible", 64, s),
            cull_views: gpu.buffer("cull views", VIEW_STRIDE * 32, s | BufferUsages::UNIFORM),
            scene: None,
            tracked: Vec::new(),
            counts: HashMap::new(),
            waiting: Vec::new(),
            free_figures: Vec::new(),
            figure_count: 0,
            pose_slots: Vec::new(),
            bone_data: Vec::new(),
            moving_poses: Vec::new(),
            cpu_meshes: Vec::new(),
            cpu_lods: Vec::new(),
            cpu_part_commands: Vec::new(),
            cpu_part_spheres: Vec::new(),
            template: Vec::new(),
            template_buffer: gpu.buffer("draw template", 64, s),
            buckets: [(0, 0); Bucket::COUNT],
            visible_per_view: 0,
            commands_per_view: 0,
            relayout: true,
            views: 0,
            generation: 0,
            direct: Vec::new(),
            stats: DrawStats::default(),
            tally: None,
        }
    }

    /// Uploads what changed since the last frame.
    pub fn update(&mut self, gpu: &Gpu, scene: &mut Scene, geometry: &mut Geometry) {
        if self.scene != Some(scene.id) {
            self.scene = Some(scene.id);
            scene.touch_all();
        }
        self.update_poses(gpu, scene);

        let mut dirty = scene.flush();
        dirty.append(&mut self.waiting);
        dirty.sort_unstable();
        dirty.dedup();
        // A scene that takes another's place may hold fewer instances.
        dirty.retain(|&i| (i as usize) < scene.slots.len());
        for t in self
            .tracked
            .drain(scene.slots.len().min(self.tracked.len())..)
        {
            if let Some(c) = self.counts.get_mut(&t.mesh) {
                c.0 -= 1;
            }
            if t.figure != NONE {
                self.free_figures.push(t.figure);
            }
        }
        if self.tracked.len() < scene.slots.len() {
            self.tracked.resize_with(scene.slots.len(), || Tracked {
                mesh: NONE,
                figure: NONE,
            });
        }
        for &i in &dirty {
            self.track(i, &scene.slots[i as usize]);
        }
        let grown = self.grow_figures(gpu);
        let stride = size_of::<GpuInstance>() as u64;
        let all = ensure(
            gpu,
            &mut self.instances,
            "instances",
            self.tracked.len() as u64 * stride,
        );
        self.generation += (all || grown) as u32;
        if all {
            dirty = (0..self.tracked.len() as u32).collect();
        }

        let mut run: Vec<GpuInstance> = Vec::new();
        let mut start = 0;
        for &i in &dirty {
            let slot = &scene.slots[i as usize];
            let packed = self.pack(i, slot, geometry);
            if slot.alive && packed.flags == 0 && slot.inst.visible {
                self.waiting.push(i);
            }
            if start as usize + run.len() != i as usize {
                self.write_instances(gpu, start, &run);
                run.clear();
                start = i;
            }
            run.push(packed);
            if let (Some(f), true) = (&slot.inst.figure, slot.alive) {
                let ix = self.tracked[i as usize].figure as u64;
                let pack3 = |c: [f32; 3]| {
                    let q = |v: f32, m: f32| (v.clamp(0.0, 1.0).sqrt() * m + 0.5) as u32;
                    q(c[0], 2047.0) | q(c[1], 2047.0) << 11 | q(c[2], 1023.0) << 22
                };
                let m = f.morphs.map(|w| (w.clamp(0.0, 1.0) * 255.0) as u8);
                let figure = GpuFigure {
                    pose: f.pose.0,
                    morphs: bytemuck::cast(m),
                    colors: f.colors.map(pack3),
                    sky: f.sky,
                    pad: 0,
                };
                gpu.queue.write_buffer(
                    &self.figures,
                    ix * size_of::<GpuFigure>() as u64,
                    bytemuck::bytes_of(&figure),
                );
            }
        }
        self.write_instances(gpu, start, &run);
        scene.settle(&dirty);
        if geometry.changed || self.relayout {
            self.layout(gpu, geometry);
            geometry.changed = false;
            self.relayout = false;
        }
    }

    fn write_instances(&self, gpu: &Gpu, start: u32, run: &[GpuInstance]) {
        if !run.is_empty() {
            let offset = start as u64 * size_of::<GpuInstance>() as u64;
            gpu.queue
                .write_buffer(&self.instances, offset, bytemuck::cast_slice(run));
        }
    }

    fn track(&mut self, i: u32, slot: &Slot) {
        let t = &mut self.tracked[i as usize];
        let mesh = if slot.alive { slot.inst.mesh.0 } else { NONE };
        if t.mesh != mesh {
            if let Some(c) = self.counts.get_mut(&t.mesh) {
                c.0 -= 1;
            }
            if mesh != NONE {
                let c = self.counts.entry(mesh).or_default();
                c.0 += 1;
                if c.0 > c.1 {
                    c.1 = roomy(c.0);
                    self.relayout = true;
                }
            }
            t.mesh = mesh;
        }
        let wants = slot.alive && slot.inst.figure.is_some();
        if wants && t.figure == NONE {
            t.figure = self.free_figures.pop().unwrap_or_else(|| {
                self.figure_count += 1;
                self.figure_count - 1
            });
        } else if !wants && t.figure != NONE {
            self.free_figures.push(t.figure);
            t.figure = NONE;
        }
    }

    fn grow_figures(&mut self, gpu: &Gpu) -> bool {
        let old = self.figures.clone();
        let need = self.figure_count as u64 * size_of::<GpuFigure>() as u64;
        if !ensure(gpu, &mut self.figures, "figures", need) {
            return false;
        }
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_buffer_to_buffer(&old, 0, &self.figures, 0, old.size());
        gpu.queue.submit([encoder.finish()]);
        true
    }

    fn pack(&self, i: u32, slot: &Slot, geometry: &Geometry) -> GpuInstance {
        let mesh = geometry.meshes.get(&slot.inst.mesh.0);
        let (Some(mesh), true) = (mesh, slot.alive) else {
            return GpuInstance::default();
        };
        let rows = |m: &Mat3, o: Vec3| {
            [
                m.row(0).extend(o.x).to_array(),
                m.row(1).extend(o.y).to_array(),
                m.row(2).extend(o.z).to_array(),
            ]
        };
        let (cell, offset) = split(slot.position);
        let (prev_cell, prev_offset) = split(slot.prev_position);
        GpuInstance {
            rows: rows(&slot.matrix, offset),
            prev_rows: rows(&slot.prev_matrix, prev_offset),
            cell: cell.to_array(),
            mesh: mesh.slot,
            prev_cell: prev_cell.to_array(),
            flags: flags(slot),
            tint: slot.inst.tint,
            seed: slot.inst.seed,
            emissive: slot.inst.emissive,
            dirt: slot.inst.dirt,
            figure: self.tracked[i as usize].figure,
            material: slot.inst.material.map_or(NONE, |m| m.0),
        }
    }

    fn update_poses(&mut self, gpu: &Gpu, scene: &mut Scene) {
        let mut rebuild = false;
        if self.pose_slots.len() < scene.poses.len() {
            self.pose_slots
                .resize_with(scene.poses.len(), PoseSlot::default);
            rebuild = true;
        }
        let mut touched = std::mem::take(&mut self.moving_poses);
        for (i, p) in scene.poses.iter_mut().enumerate() {
            if !p.changed {
                continue;
            }
            p.changed = false;
            let slot = &mut self.pose_slots[i];
            let count = p.bones.len() as u32;
            let fresh = count > slot.count;
            if fresh {
                // Poses keep their size, so an outgrown range is only lost
                // when a pose id is reused for a larger skeleton.
                slot.first = self.bone_data.len() as u32;
                slot.count = count;
                self.bone_data
                    .resize(slot.first as usize + count as usize * 2, [[0.0; 4]; 3]);
            }
            slot.half ^= 1;
            slot.settled = false;
            let at = (slot.first + slot.half * slot.count) as usize;
            for (dst, b) in self.bone_data[at..].iter_mut().zip(&p.bones) {
                let (m, t) = (Mat3::from(b.matrix3), Vec3::from(b.translation));
                *dst = [
                    m.row(0).extend(t.x).to_array(),
                    m.row(1).extend(t.y).to_array(),
                    m.row(2).extend(t.z).to_array(),
                ];
            }
            if fresh {
                let first = slot.first as usize;
                let n = count as usize;
                let half = slot.half as usize;
                self.bone_data.copy_within(
                    first + half * n..first + (half + 1) * n,
                    first + (1 - half) * n,
                );
            }
            touched.push(i as u32);
        }
        touched.sort_unstable();
        touched.dedup();

        let bones = ensure(
            gpu,
            &mut self.bones,
            "bones",
            self.bone_data.len() as u64 * 48,
        );
        let poses = ensure(
            gpu,
            &mut self.poses,
            "poses",
            self.pose_slots.len() as u64 * 8,
        );
        self.generation += (bones || poses) as u32;
        if touched.is_empty() && !rebuild {
            return;
        }
        // Merge neighboring poses into one write.
        let mut span: Option<(u32, u32)> = None;
        for &i in &touched {
            let s = &self.pose_slots[i as usize];
            let (a, b) = (s.first, s.first + s.count * 2);
            span = match span {
                Some((x, y)) if a <= y + 256 && a >= x => Some((x, y.max(b))),
                Some(done) => {
                    self.write_bones(gpu, done);
                    Some((a, b))
                }
                None => Some((a, b)),
            };
        }
        if bones {
            span = Some((0, self.bone_data.len() as u32));
        }
        if let Some(s) = span {
            self.write_bones(gpu, s);
        }
        let mut table = Vec::with_capacity(self.pose_slots.len());
        for i in touched {
            let slot = &mut self.pose_slots[i as usize];
            if !slot.settled {
                slot.settled = true;
                self.moving_poses.push(i);
            }
        }
        for (i, s) in self.pose_slots.iter().enumerate() {
            let current = s.first + s.half * s.count;
            let moved = self.moving_poses.binary_search(&(i as u32)).is_ok();
            let previous = if moved {
                s.first + (1 - s.half) * s.count
            } else {
                current
            };
            table.push([current, previous]);
        }
        gpu.queue
            .write_buffer(&self.poses, 0, bytemuck::cast_slice(&table));
    }

    fn write_bones(&self, gpu: &Gpu, (a, b): (u32, u32)) {
        gpu.queue.write_buffer(
            &self.bones,
            a as u64 * 48,
            bytemuck::cast_slice(&self.bone_data[a as usize..b as usize]),
        );
    }

    /// Assigns every part a draw command and a slice of the visible list.
    fn layout(&mut self, gpu: &Gpu, geometry: &Geometry) {
        self.counts.retain(|_, c| c.0 > 0);
        for (used, held) in self.counts.values_mut() {
            if *held > 2 * roomy(*used) {
                *held = roomy(*used);
            }
        }
        let mut meshes = vec![GpuMesh::default(); geometry.slots as usize];
        let mut lods = Vec::new();
        // Parts, and the row of the level that draws each.
        let mut parts: Vec<(Part, u32)> = Vec::new();
        let mut reserves: Vec<u32> = Vec::new();
        let mut sorted: Vec<_> = geometry.meshes.iter().collect();
        sorted.sort_unstable_by_key(|(id, _)| **id);
        for (id, mesh) in sorted {
            let Some(&(_, reserve)) = self.counts.get(id) else {
                continue;
            };
            // Animation reaches past the rest pose.
            let radius = mesh.bounds.radius() * if mesh.skinned { 1.35 } else { 1.0 };
            meshes[mesh.slot as usize] = GpuMesh {
                center: mesh.bounds.center().to_array(),
                radius,
                first_lod: lods.len() as u32,
                lod_count: mesh.lods.len() as u32,
                close: mesh.close,
                pad: 0,
            };
            for l in &mesh.lods {
                let row = lods.len() as u32;
                lods.push(GpuLod {
                    first_part: parts.len() as u32,
                    ..l.gpu
                });
                reserves.push(reserve);
                parts.extend(l.parts.iter().map(|&p| (p, row)));
            }
        }

        let whole = [0.0, 0.0, 0.0, -1.0];
        let spheres: Vec<_> = parts.iter().map(|p| p.0.sphere.unwrap_or(whole)).collect();
        let mut queue: Vec<_> = (0..parts.len()).collect();
        queue.sort_by_key(|&i| parts[i].0.order);
        let mut part_commands = vec![0; parts.len()];
        self.template.clear();
        let mut first_instance = 0;
        // Parts which always draw together share a slice; see `cull.wgsl`.
        let mut shared = vec![NONE; lods.len()];
        for bucket in Bucket::ALL {
            let start = self.template.len() as u32;
            for &i in &queue {
                let (p, row) = &parts[i];
                if p.bucket == bucket {
                    let row = *row as usize;
                    let together = p.sphere.is_none();
                    let mut slice = first_instance;
                    if together && shared[row] != NONE {
                        slice = shared[row];
                    } else {
                        first_instance += reserves[row];
                    }
                    if together {
                        shared[row] = slice;
                    }
                    part_commands[i] = self.template.len() as u32 | (bucket as u32) << 28;
                    self.template.push(DrawCommand {
                        index_count: p.index_count,
                        instance_count: 0,
                        first_index: p.first_index,
                        base_vertex: p.base_vertex as i32,
                        first_instance: slice,
                    });
                }
            }
            self.buckets[bucket as usize] = (start, self.template.len() as u32 - start);
        }
        // Binding offsets must be 256-byte aligned.
        self.visible_per_view = first_instance.next_multiple_of(32);
        self.commands_per_view = (self.template.len() as u32).next_multiple_of(64);
        self.template
            .resize(self.commands_per_view as usize, DrawCommand::default());

        for (label, buffer, bytes) in [
            (
                "mesh table",
                &mut self.meshes,
                bytemuck::cast_slice(&meshes),
            ),
            (
                "lod table",
                &mut self.lods,
                bytemuck::cast_slice::<_, u8>(&lods),
            ),
            (
                "part commands",
                &mut self.part_commands,
                bytemuck::cast_slice(&part_commands),
            ),
            (
                "part spheres",
                &mut self.part_spheres,
                bytemuck::cast_slice(&spheres),
            ),
            (
                "draw template",
                &mut self.template_buffer,
                bytemuck::cast_slice(&self.template),
            ),
        ] {
            self.generation += ensure(gpu, buffer, label, bytes.len() as u64) as u32;
            gpu.queue.write_buffer(buffer, 0, bytes);
        }
        self.cpu_meshes = meshes;
        self.cpu_lods = lods;
        self.cpu_part_commands = part_commands;
        self.cpu_part_spheres = spheres;
        self.views = 0;
    }

    pub fn instance_count(&self) -> u32 {
        self.tracked.len() as u32
    }

    /// Sizes the per-view buffers, and uploads the views.
    pub fn prepare_views(&mut self, gpu: &Gpu, views: &mut [CullView]) {
        let n = views.len() as u32;
        if n > self.views {
            self.views = n;
            let commands = n as u64 * self.commands_per_view as u64 * COMMAND_SIZE;
            let visible = n as u64 * self.visible_per_view.max(32) as u64 * 8;
            let a = ensure(gpu, &mut self.commands, "draw commands", commands);
            let b = ensure(gpu, &mut self.visible, "visible", visible);
            self.generation += (a || b) as u32;
        }
        let batch = self.batch(gpu);
        let mut bytes = vec![0u8; (VIEW_STRIDE * n as u64) as usize];
        for (i, v) in views.iter_mut().enumerate() {
            v.instance_count = self.instance_count();
            v.command_offset = i as u32 * self.commands_per_view;
            v.visible_offset = i as u32 % batch * self.visible_per_view;
            let at = i * VIEW_STRIDE as usize;
            bytes[at..at + size_of::<CullView>()].copy_from_slice(bytemuck::bytes_of(v));
        }
        let grown = ensure(gpu, &mut self.cull_views, "cull views", bytes.len() as u64);
        self.generation += grown as u32;
        gpu.queue.write_buffer(&self.cull_views, 0, &bytes);
    }

    /// Clears the counts of every view's commands.
    pub fn reset_commands(&self, encoder: &mut wgpu::CommandEncoder, views: u32) {
        let size = self.commands_per_view as u64 * COMMAND_SIZE;
        if size > 0 {
            for i in 0..views as u64 {
                encoder.copy_buffer_to_buffer(
                    &self.template_buffer,
                    0,
                    &self.commands,
                    i * size,
                    size,
                );
            }
        }
    }

    /// Calls `f` with each instance in `view`, the row of the level shown, and
    /// the commands that the level issues.
    fn visit<'a>(
        &self,
        scene: &'a Scene,
        geometry: &Geometry,
        view: &CullView,
        mut f: impl FnMut(usize, &'a Slot, u32, &[usize]),
    ) {
        let origin = IVec3::from(view.cell).as_dvec3() * CELL + Vec3::from(view.offset).as_dvec3();
        let mut commands = Vec::new();
        for (i, slot) in scene.slots.iter().enumerate() {
            if flags(slot) & view.flags != view.flags {
                continue;
            }
            let Some(mesh) = geometry.meshes.get(&slot.inst.mesh.0) else {
                continue;
            };
            let m = &self.cpu_meshes[mesh.slot as usize];
            let at = (slot.position - origin).as_vec3();
            let center = at + slot.matrix * Vec3::from(m.center);
            let scale = slot
                .matrix
                .x_axis
                .length()
                .max(slot.matrix.y_axis.length())
                .max(slot.matrix.z_axis.length());
            let radius = m.radius * scale;
            if radius < view.min_radius || view.outside(center, radius, 6) {
                continue;
            }
            let distance = center.distance(Vec3::from(view.lod_origin));
            let near = radius * view.lod_scale / distance.max(radius);
            if near < view.min_size {
                continue;
            }
            let size = near.min(radius * view.size_cap);
            let close = view.secondary * m.close;
            let mut lods = m.first_lod + close..m.first_lod + m.lod_count;
            let Some(l) = lods.find(|&l| size >= self.cpu_lods[l as usize].screen_size) else {
                continue;
            };
            let lod = &self.cpu_lods[l as usize];
            commands.clear();
            for p in lod.first_part as usize..(lod.first_part + lod.part_count) as usize {
                let c = self.cpu_part_commands[p];
                let [x, y, z, r] = self.cpu_part_spheres[p];
                let part = at + slot.matrix * Vec3::new(x, y, z);
                if view.buckets >> (c >> 28) & 1 == 1
                    && (r < 0.0 || !view.outside(part, r * scale, view.part_planes))
                {
                    commands.push((c & 0x0fff_ffff) as usize);
                }
            }
            f(i, slot, l, &commands);
        }
    }

    /// What each level of each mesh costs in `view`.
    pub fn costs(
        &self,
        scene: &Scene,
        geometry: &Geometry,
        name: &'static str,
        view: &CullView,
    ) -> Vec<Cost> {
        let mut rows: HashMap<u32, Cost> = HashMap::new();
        let mut issued = HashSet::new();
        self.visit(scene, geometry, view, |_, slot, l, commands| {
            let row = rows.entry(l).or_insert_with(|| {
                let mesh = geometry.meshes[&slot.inst.mesh.0].slot;
                Cost {
                    view: name,
                    label: slot.label,
                    mesh: slot.inst.mesh,
                    level: l - self.cpu_meshes[mesh as usize].first_lod,
                    instances: 0,
                    draws: 0,
                    triangles: 0,
                }
            });
            row.instances += 1;
            for &c in commands {
                row.draws += issued.insert(c) as u32;
                row.triangles += u64::from(self.template[c].index_count / 3);
            }
        });
        rows.into_values().collect()
    }

    /// Culls on the CPU, for adapters without indirect first instances.
    pub fn cull_on_cpu(
        &mut self,
        gpu: &Gpu,
        scene: &Scene,
        geometry: &Geometry,
        views: &[CullView],
    ) {
        self.direct.clear();
        self.stats = DrawStats::default();
        for (vi, view) in views.iter().enumerate() {
            let mut commands = self.template.clone();
            let mut visible = vec![[0u32; 2]; self.visible_per_view as usize];
            self.visit(scene, geometry, view, |i, _, l, list| {
                for &c in list {
                    let c = &mut commands[c];
                    visible[(c.first_instance + c.instance_count) as usize] = [i as u32, l];
                    c.instance_count += 1;
                }
            });
            gpu.queue.write_buffer(
                &self.visible,
                vi as u64 * self.visible_per_view as u64 * 8,
                bytemuck::cast_slice(&visible),
            );
            self.stats.add(&commands);
            self.direct.push(commands);
        }
    }

    /// Copies the culled counts to `stats` a few frames later, without
    /// waiting for the GPU.
    pub fn tally(&mut self, gpu: &Gpu, encoder: &mut wgpu::CommandEncoder, views: u32) {
        let size = views as u64 * self.commands_per_view as u64 * COMMAND_SIZE;
        if self.tally.is_none() && size > 0 {
            let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("tally"),
                size,
                usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            encoder.copy_buffer_to_buffer(&self.commands, 0, &buffer, 0, size);
            let (tx, rx) = channel();
            encoder.map_buffer_on_submit(&buffer, wgpu::MapMode::Read, .., move |r| {
                tx.send(r.is_ok()).ok();
            });
            self.tally = Some((buffer, rx));
            return;
        }
        gpu.device.poll(wgpu::PollType::Poll).ok();
        let Some((buffer, rx)) = &self.tally else {
            return;
        };
        match rx.try_recv() {
            Ok(true) => {
                if let Ok(bytes) = buffer.get_mapped_range(..) {
                    let commands: &[DrawCommand] = bytemuck::cast_slice(&bytes);
                    self.stats = DrawStats::default();
                    self.stats.add(commands);
                }
            }
            Err(TryRecvError::Empty) => return,
            _ => {}
        }
        self.tally = None;
    }

    /// Issues the draws of `bucket` in `view`.  The pass has the pipeline,
    /// the geometry buffers, and the view's bind groups set.
    pub fn draw(&self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, view: usize, bucket: Bucket) {
        let (start, count) = self.buckets[bucket as usize];
        if count == 0 {
            return;
        }
        if gpu.caps.gpu_culling {
            let at = view as u64 * self.commands_per_view as u64 + start as u64;
            pass.multi_draw_indexed_indirect(&self.commands, at * COMMAND_SIZE, count);
            return;
        }
        for c in &self.direct[view][start as usize..(start + count) as usize] {
            if c.instance_count > 0 {
                pass.draw_indexed(
                    c.first_index..c.first_index + c.index_count,
                    c.base_vertex,
                    c.first_instance..c.first_instance + c.instance_count,
                );
            }
        }
    }

    /// Views whose slices of `visible` fit in one binding.
    pub fn batch(&self, gpu: &Gpu) -> u32 {
        let reach = gpu.device.limits().max_storage_buffer_binding_size;
        (reach / self.visible_size()).clamp(1, 32) as u32
    }

    pub fn visible_offset(&self, view: usize) -> u32 {
        view as u32 * self.visible_per_view * 8
    }

    pub fn visible_size(&self) -> u64 {
        self.visible_per_view.max(32) as u64 * 8
    }

    pub fn bytes(&self) -> u64 {
        [
            &self.instances,
            &self.meshes,
            &self.lods,
            &self.commands,
            &self.visible,
            &self.bones,
            &self.figures,
        ]
        .iter()
        .map(|b| b.size())
        .sum()
    }
}

/// Draws to reserve for a mesh with `count` instances, so that few more leave
/// the layout alone.
fn roomy(count: u32) -> u32 {
    match count {
        0..8 => count.next_power_of_two(),
        _ => (count + count / 4).next_multiple_of(4),
    }
}

/// Reallocates `buffer`, without the contents, when smaller than `size`.
pub(crate) fn ensure(gpu: &Gpu, buffer: &mut wgpu::Buffer, label: &str, size: u64) -> bool {
    if buffer.size() >= size {
        return false;
    }
    *buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (size * 5 / 4).next_multiple_of(256),
        usage: buffer.usage(),
        mapped_at_creation: false,
    });
    true
}
