use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use crate::images::{self, PACKED};
use crate::material::{self, Bucket, GpuMaterial, Image, Material, MaterialId, TextureId};
use crate::mesh::{Bounds, Lod, MAX_MORPHS, MeshData};
use crate::surfaces::compress_mips;

/// Most triangles that cull together.
const CLUSTER: u32 = 8192;

/// Mesh owned by the renderer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshHandle(pub(crate) u32);

/// Registers materials, images, and meshes from any thread.  Data reaches
/// the GPU during later frames, within `Settings::upload_budget`; an instance
/// appears once the mesh is resident.
#[derive(Clone)]
pub struct Uploader(Arc<Shared>);

#[derive(Default)]
struct Shared {
    materials: RwLock<Vec<((Bucket, i8), GpuMaterial)>>,
    materials_changed: AtomicBool,
    /// Slots of freed materials.
    spare_materials: Mutex<Vec<u32>>,
    next_mesh: AtomicU32,
    next_image: AtomicU32,
    compresses: AtomicBool,
    /// By a hash of the pixels, and whether to compress them, with the number
    /// of users.
    common: Mutex<HashMap<(u64, bool), (TextureId, u32)>>,
    /// Images which other threads still draw.
    drawing: Mutex<HashSet<u32>>,
    queue: Mutex<Queue>,
}

#[derive(Default)]
struct Queue {
    commands: VecDeque<Command>,
    /// Meshes freed while still queued.
    canceled: HashSet<u32>,
    /// Commands ever added, and ever taken.
    pushed: u64,
    taken: u64,
}

/// A moment in the queue of an [`Uploader`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mark(u64);

pub(crate) enum Command {
    Mesh(u32, PackedMesh),
    FreeMesh(u32),
    Image(u32, Image),
    Blocks(u32, Blocks),
    FreeImage(u32),
}

impl Command {
    pub fn bytes(&self) -> u64 {
        match self {
            Command::Mesh(_, m) => m.lods.iter().map(PackedLod::bytes).sum(),
            Command::Image(_, i) => i.rgba.len() as u64,
            Command::Blocks(_, b) => b.levels.len() as u64,
            Command::FreeMesh(_) | Command::FreeImage(_) => 0,
        }
    }
}

/// Image as blocks, largest level first.
pub(crate) struct Blocks {
    /// Width of a layer.
    pub size: u32,
    /// Height of a strip.
    pub height: u32,
    /// Pixels that hold the image, from the top left.
    pub used: [u32; 2],
    pub normal: bool,
    pub levels: Vec<u8>,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub position: [f32; 3],
    /// Octahedral, snorm16.
    pub normal: [i16; 2],
    pub tangent: [i16; 2],
    pub uv: [f32; 2],
    pub color: [u8; 4],
    /// Material in the low 16 bits, then occlusion, then the bitangent sign,
    /// and then 7 bits of indoor light.
    pub material: u32,
}

pub(crate) struct PackedMesh {
    pub lods: Vec<PackedLod>,
    pub bounds: Bounds,
    pub close: u32,
    /// Glass around the cabin of a vehicle.
    pub cabin: Option<GpuMaterial>,
}

/// Triangles in a row that draw together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PackedPart {
    pub queue: (Bucket, i8),
    pub first: u32,
    pub count: u32,
    /// Center and radius, when the part culls apart from the mesh.
    pub sphere: Option<[f32; 4]>,
}

pub(crate) struct PackedLod {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub parts: Vec<PackedPart>,
    pub screen_size: f32,
    /// Joints and weights per vertex.
    pub skin: Vec<[u32; 2]>,
    /// Morph after morph, one entry for each of the first `morphed` vertices.
    pub morphs: Vec<[u32; 3]>,
    pub morph_count: u32,
    pub morphed: u32,
}

impl PackedLod {
    fn bytes(&self) -> u64 {
        (size_of_val(&*self.vertices)
            + size_of_val(&*self.indices)
            + size_of_val(&*self.skin)
            + size_of_val(&*self.morphs)) as u64
    }
}

impl Default for Uploader {
    fn default() -> Self {
        let this = Self(Arc::default());
        for m in material::defaults() {
            this.add_material(&m);
        }
        this
    }
}

impl Uploader {
    pub fn add_material(&self, m: &Material) -> MaterialId {
        let spare = self.0.spare_materials.lock().unwrap().pop();
        let mut table = self.0.materials.write().unwrap();
        let entry = (m.queue(), m.pack());
        let id = match spare {
            Some(i) => {
                table[i as usize] = entry;
                i
            }
            None => {
                table.push(entry);
                table.len() as u32 - 1
            }
        };
        self.0.materials_changed.store(true, Ordering::Release);
        MaterialId(id)
    }

    /// Lets another material take the slot.  Remove instances and meshes with
    /// the material first.
    pub fn free_material(&self, id: MaterialId) {
        self.0.spare_materials.lock().unwrap().push(id.0);
    }

    /// Replaces a material in place.  Meshes keep the draw order chosen at
    /// upload, so do not switch between opaque, decal, and glass shading, or
    /// change `order`.
    pub fn update_material(&self, id: MaterialId, m: &Material) {
        self.0.materials.write().unwrap()[id.0 as usize] = (m.queue(), m.pack());
        self.0.materials_changed.store(true, Ordering::Release);
    }

    pub fn create_image(&self, image: Image) -> TextureId {
        let id = self.0.next_image.fetch_add(1, Ordering::Relaxed);
        self.update_image(TextureId(id), image);
        TextureId(id)
    }

    /// Like `create_image`, at a quarter of the memory for images larger than
    /// 256 pixels.  Pass colors, or a normal map when `normal`.  Takes up to
    /// 0.3 s, so call from a worker, and do not update the image often.
    pub fn create_compressed_image(&self, image: Image, normal: bool) -> TextureId {
        let need = image.width.max(image.height);
        if need <= PACKED[0] / 2 || !self.compresses() {
            return self.create_image(image);
        }
        let id = self.0.next_image.fetch_add(1, Ordering::Relaxed);
        self.push(Command::Blocks(id, Self::squeeze(image, normal)));
        TextureId(id)
    }

    fn squeeze(image: Image, normal: bool) -> Blocks {
        let need = image.width.max(image.height);
        let image = images::fit(image);
        let size = PACKED.into_iter().find(|&s| s >= need);
        let size = size.unwrap_or(PACKED[2]);
        let height = size >> images::split(size, image.height);
        Blocks {
            size,
            height,
            used: [image.width, image.height],
            normal,
            levels: compress_mips(images::pad(&image, [size, height]), [size, height], normal),
        }
    }

    /// Like `create_compressed_image` for colors, but returns at once, and
    /// draws the image on another thread.  The image is clear until then.
    pub fn draw_image(&self, draw: impl FnOnce() -> Image + Send + 'static) -> TextureId {
        let id = self.0.next_image.fetch_add(1, Ordering::Relaxed);
        let clear = Image {
            width: 1,
            height: 1,
            rgba: vec![0; 4],
        };
        self.update_image(TextureId(id), clear);
        self.0.drawing.lock().unwrap().insert(id);
        let up = self.clone();
        rayon::spawn(move || {
            let image = draw();
            let small = image.width.max(image.height) <= PACKED[0] / 2;
            let command = if small || !up.compresses() {
                Command::Image(id, image)
            } else {
                Command::Blocks(id, Self::squeeze(image, false))
            };
            // `free_image` may have come first.
            let mut drawing = up.0.drawing.lock().unwrap();
            if drawing.remove(&id) {
                up.push(command);
            }
        });
        TextureId(id)
    }

    /// Waits for the images of `draw_image`.
    pub(crate) fn finish_drawing(&self) {
        let began = Instant::now();
        while !self.0.drawing.lock().unwrap().is_empty() && began.elapsed().as_secs() < 5 {
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Like `create_image`, or `create_compressed_image` for colors, but equal
    /// images share one texture.  Do not update the texture, and give the
    /// texture back with `release_image` instead of `free_image`.
    pub fn share_image(&self, image: &Image, compress: bool) -> TextureId {
        let mut hasher = DefaultHasher::new();
        (image.width, image.height, &image.rgba).hash(&mut hasher);
        let mut common = self.0.common.lock().unwrap();
        let entry = common.entry((hasher.finish(), compress));
        let (id, users) = entry.or_insert_with(|| {
            let id = match compress {
                true => self.create_compressed_image(image.clone(), false),
                false => self.create_image(image.clone()),
            };
            (id, 0)
        });
        *users += 1;
        *id
    }

    /// Gives back a texture of `share_image`, once per call there.  The last
    /// user frees the texture.
    pub fn release_image(&self, id: TextureId) {
        let mut common = self.0.common.lock().unwrap();
        let Some((_, users)) = common.values_mut().find(|e| e.0 == id) else {
            return;
        };
        *users -= 1;
        if *users == 0 {
            common.retain(|_, e| e.0 != id);
            self.free_image(id);
        }
    }

    /// Whether the graphics card reads compressed images.
    pub fn compresses(&self) -> bool {
        self.0.compresses.load(Ordering::Relaxed)
    }

    pub(crate) fn set_compresses(&self, on: bool) {
        self.0.compresses.store(on, Ordering::Relaxed);
    }

    /// Replaces an image, which may have another size.
    pub fn update_image(&self, id: TextureId, image: Image) {
        assert_eq!(image.rgba.len(), (image.width * image.height * 4) as usize);
        self.push(Command::Image(id.0, image));
    }

    pub fn free_image(&self, id: TextureId) {
        self.0.drawing.lock().unwrap().remove(&id.0);
        self.push(Command::FreeImage(id.0));
    }

    pub fn upload_mesh(&self, mesh: &MeshData) -> MeshHandle {
        self.upload(
            vec![self.pack(mesh, 0.0)],
            mesh.bounds(),
            0,
            self.cabin(mesh),
        )
    }

    /// `lods` run from finest to coarsest, with falling `screen_size`.
    pub fn upload_lods(&self, lods: &[Lod]) -> MeshHandle {
        self.upload_close_lods(lods, 0)
    }

    /// Like `upload_lods`, for a mesh that surrounds the camera.  Mirrors and
    /// shadows skip the first `close` levels.
    pub fn upload_close_lods(&self, lods: &[Lod], close: u32) -> MeshHandle {
        let bounds = lods
            .iter()
            .fold(Bounds::EMPTY, |b, l| b.union(l.mesh.bounds()));
        let packed = lods
            .iter()
            .map(|l| self.pack(&l.mesh, l.screen_size))
            .collect();
        let cabin = lods.iter().find_map(|l| self.cabin(&l.mesh));
        self.upload(packed, bounds, close, cabin)
    }

    /// The first material with a [`Room`](crate::Room).
    fn cabin(&self, mesh: &MeshData) -> Option<GpuMaterial> {
        let table = self.0.materials.read().unwrap();
        mesh.sections
            .iter()
            .map(|s| table[s.material.0 as usize].1)
            .find(|m| m.flags & material::ROOM != 0)
    }

    fn upload(
        &self,
        lods: Vec<PackedLod>,
        bounds: Bounds,
        close: u32,
        cabin: Option<GpuMaterial>,
    ) -> MeshHandle {
        let id = self.0.next_mesh.fetch_add(1, Ordering::Relaxed);
        let mesh = PackedMesh {
            lods,
            bounds,
            close,
            cabin,
        };
        self.push(Command::Mesh(id, mesh));
        MeshHandle(id)
    }

    /// Remove instances of the mesh first.
    pub fn free_mesh(&self, mesh: MeshHandle) {
        self.push(Command::FreeMesh(mesh.0));
    }

    /// Bytes waiting to upload.
    pub fn pending(&self) -> u64 {
        let q = self.0.queue.lock().unwrap();
        q.commands.iter().map(Command::bytes).sum()
    }

    /// The moment after everything registered so far.
    pub fn mark(&self) -> Mark {
        Mark(self.0.queue.lock().unwrap().pushed)
    }

    /// Whether everything registered before `mark` is on the graphics card.
    pub fn reached(&self, mark: Mark) -> bool {
        self.0.queue.lock().unwrap().taken >= mark.0
    }

    fn push(&self, c: Command) {
        let mut q = self.0.queue.lock().unwrap();
        if let Command::FreeMesh(id) = c {
            q.canceled.insert(id);
        }
        q.pushed += 1;
        q.commands.push_back(c);
    }

    /// Takes commands until `budget` bytes, and at least one.
    pub(crate) fn take(&self, budget: u64) -> Vec<Command> {
        let mut q = self.0.queue.lock().unwrap();
        let (mut out, mut used) = (Vec::new(), 0);
        while let Some(next) = q.commands.front() {
            let canceled = matches!(next, Command::Mesh(id, _) if q.canceled.contains(id));
            let bytes = if canceled { 0 } else { next.bytes() };
            if used > 0 && used + bytes > budget {
                break;
            }
            used += bytes;
            let c = q.commands.pop_front().unwrap();
            q.taken += 1;
            if let Command::FreeMesh(id) = c {
                q.canceled.remove(&id);
            }
            if !canceled {
                out.push(c);
            }
        }
        out
    }

    /// The material table, when changed since the last call.
    pub(crate) fn changed_materials(&self) -> Option<Vec<GpuMaterial>> {
        if !self.0.materials_changed.swap(false, Ordering::AcqRel) {
            return None;
        }
        let table = self.0.materials.read().unwrap();
        Some(table.iter().map(|m| m.1).collect())
    }

    fn pack(&self, mesh: &MeshData, screen_size: f32) -> PackedLod {
        let n = mesh.positions.len();
        assert_eq!(mesh.normals.len(), n, "one normal per vertex");
        let derived;
        let tangents = if mesh.tangents.len() == n {
            &mesh.tangents
        } else {
            derived = mesh.computed_tangents();
            &derived
        };
        let vertex = |i: usize, material: MaterialId| {
            let t = tangents[i];
            let occlusion = mesh.occlusion.get(i).copied().unwrap_or(255) as u32;
            let indoor = mesh.indoor.get(i).copied().unwrap_or(0).min(127) as u32;
            Vertex {
                position: mesh.positions[i].to_array(),
                normal: oct(mesh.normals[i]),
                tangent: oct(t.truncate()),
                uv: mesh.uvs.get(i).copied().unwrap_or(Vec2::ZERO).to_array(),
                color: mesh.colors.get(i).copied().unwrap_or([255; 4]),
                material: material.0 | occlusion << 16 | ((t.w < 0.0) as u32) << 24 | indoor << 25,
            }
        };

        let table = self.0.materials.read().unwrap();
        let mut order: Vec<_> = mesh
            .sections
            .iter()
            .map(|s| (table[s.material.0 as usize].0, s))
            .collect();
        order.sort_by_key(|(queue, _)| *queue);
        drop(table);

        // A vertex carries one material, so sections that share vertices
        // split them.
        let mut remap = vec![u32::MAX; n];
        let mut owner = vec![u32::MAX; n];
        let mut source: Vec<u32> = Vec::with_capacity(n);
        let mut vertices = Vec::with_capacity(n);
        let mut indices = Vec::with_capacity(mesh.indices.len());
        let mut parts: Vec<PackedPart> = Vec::new();
        for (queue, s) in order {
            let first = indices.len() as u32;
            for &i in &mesh.indices[s.indices.start as usize..s.indices.end as usize] {
                let i = i as usize;
                if owner[i] != s.material.0 {
                    owner[i] = s.material.0;
                    remap[i] = vertices.len() as u32;
                    vertices.push(vertex(i, s.material));
                    source.push(i as u32);
                }
                indices.push(remap[i]);
            }
            let count = indices.len() as u32 - first;
            match parts.last_mut() {
                // Large runs of blended triangles stay apart, since each is
                // split below and must still follow the run before.
                Some(p)
                    if p.queue == queue
                        && (queue.0 != Bucket::Decal || p.count.max(count) < 3 * CLUSTER / 2) =>
                {
                    p.count += count
                }
                _ if count > 0 => parts.push(PackedPart {
                    queue,
                    first,
                    count,
                    sphere: None,
                }),
                _ => {}
            }
        }

        if mesh.skin.is_none() {
            parts = parts
                .into_iter()
                .flat_map(|p| cluster(p, &vertices, &mut indices))
                .collect();
        }

        let (mut skin, mut morphs, mut morph_count) = (Vec::new(), Vec::new(), 0);
        let mut morphed = 0;
        if let Some(s) = &mesh.skin {
            assert!(s.joints.len() == n && s.weights.len() == n);
            assert!(s.morphs.len() <= MAX_MORPHS);
            let covered = s.morphs.first().map_or(0, |m| m.positions.len());
            let moves = |i: u32| (i as usize) < covered;
            if covered > 0 && covered < n {
                let mut order: Vec<u32> = (0..source.len() as u32).collect();
                order.sort_by_key(|&i| !moves(source[i as usize]));
                let mut place = vec![0; order.len()];
                for (to, &from) in order.iter().enumerate() {
                    place[from as usize] = to as u32;
                }
                vertices = order.iter().map(|&i| vertices[i as usize]).collect();
                source = order.iter().map(|&i| source[i as usize]).collect();
                for i in &mut indices {
                    *i = place[*i as usize];
                }
            }
            morphed = source.partition_point(|&i| moves(i));
            skin = source
                .iter()
                .map(|&i| {
                    [
                        u32::from_le_bytes(s.joints[i as usize]),
                        u32::from_le_bytes(s.weights[i as usize]),
                    ]
                })
                .collect();
            morph_count = s.morphs.len() as u32;
            for m in &s.morphs {
                morphs.extend(source[..morphed].iter().map(|&i| {
                    let p = m.positions[i as usize];
                    let d = m.normals.get(i as usize).copied().unwrap_or(Vec3::ZERO);
                    [half2(p.x, p.y), half2(p.z, d.x), half2(d.y, d.z)]
                }));
            }
        }
        PackedLod {
            vertices,
            indices,
            parts,
            screen_size,
            skin,
            morphs,
            morph_count,
            morphed: morphed as u32,
        }
    }
}

/// Splits a large part into neighborhoods that cull one by one.  Glass blends
/// in the order given, so stays together.
fn cluster(part: PackedPart, vertices: &[Vertex], indices: &mut [u32]) -> Vec<PackedPart> {
    if part.queue.0 == Bucket::Glass || part.count <= 3 * CLUSTER {
        return vec![part];
    }
    let range = part.first as usize..(part.first + part.count) as usize;
    let at = |i: u32| Vec3::from(vertices[i as usize].position);
    let list = indices[range].as_chunks_mut::<3>().0;
    let mut triangles: Vec<(Vec3, usize, [u32; 3])> = list
        .iter()
        .enumerate()
        .map(|(i, &t)| (at(t[0]) + at(t[1]) + at(t[2]), i, t))
        .collect();
    let mut out = Vec::new();
    let mut waiting = vec![(0, triangles.len())];
    while let Some((start, end)) = waiting.pop() {
        let list = &mut triangles[start..end];
        if list.len() > CLUSTER as usize {
            let centers = Bounds::from_points(&list.iter().map(|t| t.0).collect::<Vec<_>>());
            let axis = (centers.max - centers.min).max_position();
            let middle = list.len() / 2;
            list.select_nth_unstable_by(middle, |a, b| a.0[axis].total_cmp(&b.0[axis]));
            waiting.push((start + middle, end));
            waiting.push((start, start + middle));
            continue;
        }
        list.sort_unstable_by_key(|t| t.1);
        let points: Vec<Vec3> = list.iter().flat_map(|t| t.2.map(at)).collect();
        let bounds = Bounds::from_points(&points);
        let reach = points
            .iter()
            .map(|p| p.distance_squared(bounds.center()))
            .fold(0.0, f32::max)
            .sqrt();
        out.push(PackedPart {
            first: part.first + start as u32 * 3,
            count: (end - start) as u32 * 3,
            sphere: Some(bounds.center().extend(reach).to_array()),
            ..part
        });
    }
    for (dst, t) in list.iter_mut().zip(&triangles) {
        *dst = t.2;
    }
    out
}

fn half2(a: f32, b: f32) -> u32 {
    half::f16::from_f32(a).to_bits() as u32 | (half::f16::from_f32(b).to_bits() as u32) << 16
}

fn oct(v: Vec3) -> [i16; 2] {
    let v = v.normalize_or(Vec3::Z);
    let mut p = Vec2::new(v.x, v.y) / (v.x.abs() + v.y.abs() + v.z.abs());
    if v.z < 0.0 {
        let s = Vec2::new(1f32.copysign(p.x), 1f32.copysign(p.y));
        p = (Vec2::ONE - Vec2::new(p.y.abs(), p.x.abs())) * s;
    }
    [p.x, p.y].map(|c| (c * 32767.0).round() as i16)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::Surface;

    #[test]
    fn shared_vertices_split_between_materials() {
        let up = Uploader::default();
        let mut m = MeshData::new();
        let v: Vec<u32> = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::ONE]
            .map(|p| m.vertex(p, Vec3::Z, Vec2::ZERO))
            .to_vec();
        m.triangles(Surface::RoadPaint.into(), &[v[0], v[1], v[2]]);
        m.triangles(Surface::Asphalt.into(), &[v[1], v[3], v[2]]);
        let p = up.pack(&m, 0.0);
        assert_eq!(p.vertices.len(), 6);
        let parts: Vec<_> = p
            .parts
            .iter()
            .map(|p| (p.queue, p.first, p.count))
            .collect();
        assert_eq!(
            parts,
            [((Bucket::Opaque, 0), 0, 3), ((Bucket::Decal, 0), 3, 3)]
        );
        assert_eq!(p.vertices[0].material & 0xffff, Surface::Asphalt as u32);
    }

    #[test]
    fn the_last_user_frees_a_shared_image() {
        let up = Uploader::default();
        let image = Image {
            width: 1,
            height: 1,
            rgba: vec![9; 4],
        };
        let (a, b) = (up.share_image(&image, false), up.share_image(&image, false));
        assert_eq!(a, b);
        let freed = || {
            let all = up.take(u64::MAX);
            all.iter().any(|c| matches!(c, Command::FreeImage(_)))
        };
        up.release_image(a);
        assert!(!freed());
        up.release_image(a);
        assert!(freed());
        assert_ne!(up.share_image(&image, false), a);
    }

    #[test]
    fn marks_wait_for_everything_before() {
        let up = Uploader::default();
        let mut m = MeshData::new();
        m.cuboid(Surface::Asphalt.into(), Vec3::ZERO, Vec3::ONE);
        let first = up.upload_mesh(&m);
        up.upload_mesh(&m);
        // Freed before the upload, so the queue skips the mesh.
        up.free_mesh(first);
        let mark = up.mark();
        up.take(1);
        assert!(!up.reached(mark));
        up.take(1);
        assert!(up.reached(mark));
    }

    #[test]
    fn clusters_keep_every_triangle_inside_their_spheres() {
        let mut m = MeshData::new();
        for i in 0..CLUSTER {
            let at = Vec3::new((i % 90) as f32, (i / 90) as f32, 0.0);
            m.cuboid(Surface::Asphalt.into(), at, at + Vec3::splat(0.5));
        }
        let p = Uploader::default().pack(&m, 0.0);
        let mut next = 0;
        for part in &p.parts {
            assert_eq!(part.first, next);
            next += part.count;
            let [x, y, z, r] = part.sphere.unwrap();
            for &i in &p.indices[part.first as usize..next as usize] {
                let v = Vec3::from(p.vertices[i as usize].position);
                assert!(v.distance(Vec3::new(x, y, z)) < r + 1e-3);
            }
        }
        assert_eq!(next as usize, m.indices.len());
        let sorted = |indices: &[u32]| {
            let mut t: Vec<_> = indices.chunks(3).map(<[u32]>::to_vec).collect();
            t.sort();
            t
        };
        assert_eq!(sorted(&p.indices), sorted(&m.indices));
    }

    #[test]
    fn morphed_vertices_move_to_the_front() {
        let up = Uploader::default();
        let mut m = MeshData::new();
        for i in 0..6 {
            m.vertex(Vec3::X * i as f32, Vec3::Z, Vec2::ZERO);
        }
        // Sections store the vertices in another order than the mesh.
        m.triangles(Surface::RoadPaint.into(), &[0, 1, 2]);
        m.triangles(Surface::Asphalt.into(), &[5, 1, 4]);
        m.skin = Some(crate::Skin {
            joints: vec![[0; 4]; 6],
            weights: vec![[255, 0, 0, 0]; 6],
            morphs: vec![crate::Morph {
                positions: vec![Vec3::ZERO, Vec3::Y, Vec3::ZERO],
                normals: Vec::new(),
            }],
        });
        let p = up.pack(&m, 0.0);
        let x = |i: usize| p.vertices[i].position[0];
        assert_eq!((p.morphed, p.morphs.len()), (4, 4));
        assert!((0..6).all(|i| (x(i) < 3.0) == (i < 4)));
        for (i, shift) in p.morphs.iter().enumerate() {
            assert_eq!(shift[0] != 0, x(i) == 1.0);
        }
        let corners: Vec<f32> = p.indices.iter().map(|&i| x(i as usize)).collect();
        assert_eq!(corners, [5.0, 1.0, 4.0, 0.0, 1.0, 2.0]);
    }

    #[test]
    fn freeing_a_queued_mesh_cancels_the_upload() {
        let up = Uploader::default();
        let mut m = MeshData::new();
        m.cuboid(Surface::Asphalt.into(), Vec3::ZERO, Vec3::ONE);
        let (a, _b) = (up.upload_mesh(&m), up.upload_mesh(&m));
        up.free_mesh(a);
        let meshes = |c: Vec<Command>| c.iter().filter(|c| matches!(c, Command::Mesh(..))).count();
        assert_eq!(meshes(up.take(1)), 1);
        assert_eq!(up.pending(), 0);
    }
}
