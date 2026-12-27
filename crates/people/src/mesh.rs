//! Skinned mesh under construction, and simplification for distance.

use glam::{Vec2, Vec3};
use meshopt::{SimplifyOptions, VertexDataAdapter, simplify_with_attributes_and_locks};
use rtd_render::{MaterialId, MeshData, Morph, Section, Skin};

use crate::bones::Bone;
use crate::materials::Distant;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Vertex {
    pub pos: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
    pub color: [u8; 4],
    pub sky: u8,
    pub joints: [u8; 4],
    pub weights: [u8; 4],
}

impl Vertex {
    pub fn on(bone: Bone, pos: Vec3, normal: Vec3, uv: Vec2) -> Self {
        Self {
            pos,
            normal,
            uv,
            color: [255; 4],
            sky: 255,
            joints: [bone as u8, 0, 0, 0],
            weights: [255, 0, 0, 0],
        }
    }

    pub fn tint(self, color: [u8; 3]) -> Self {
        let [r, g, b] = color;
        Self {
            color: [r, g, b, 255],
            ..self
        }
    }
}

/// Bytes summing to 255 from any four weights.
pub(crate) fn quantize(w: [f32; 4]) -> [u8; 4] {
    let sum: f32 = w.iter().sum::<f32>().max(1e-6);
    let mut q = w.map(|x| (x / sum * 255.0).round() as i32);
    let top = (0..4).max_by_key(|&i| q[i]).unwrap();
    q[top] += 255 - q.iter().sum::<i32>();
    q.map(|x| x.clamp(0, 255) as u8)
}

#[derive(Clone, Default)]
pub(crate) struct Mesh {
    pub vertices: Vec<Vertex>,
    groups: Vec<(MaterialId, Vec<u32>)>,
    /// Vertices which stay put up close, where a print's edge lies on cloth.
    pub locked: rustc_hash::FxHashSet<u32>,
    /// Per morph, an offset and a normal offset for the first vertices; the
    /// rest do not move.
    pub morphs: Vec<Vec<(Vec3, Vec3)>>,
}

impl Mesh {
    pub fn push(&mut self, v: Vertex) -> u32 {
        self.vertices.push(v);
        self.vertices.len() as u32 - 1
    }

    pub fn triangles(&mut self, material: MaterialId, indices: impl IntoIterator<Item = u32>) {
        let group = match self.groups.iter().position(|g| g.0 == material) {
            Some(i) => i,
            None => {
                self.groups.push((material, Vec::new()));
                self.groups.len() - 1
            }
        };
        self.groups[group].1.extend(indices);
    }

    /// Triangles of `material` so far.
    pub fn count_of(&self, material: MaterialId) -> usize {
        let group = self.groups.iter().find(|g| g.0 == material);
        group.map_or(0, |g| g.1.len() / 3)
    }

    pub fn corners(&self, material: MaterialId, triangle: usize) -> Vec<u32> {
        let group = self.groups.iter().find(|g| g.0 == material);
        group.map_or(Vec::new(), |g| g.1[triangle * 3..triangle * 3 + 3].to_vec())
    }

    /// Removes and returns the triangles which `pick` accepts by material and
    /// corners.  Their vertices stay.
    pub fn take(&mut self, pick: impl Fn(MaterialId, [&Vertex; 3]) -> bool) -> Vec<[u32; 3]> {
        let mut out = Vec::new();
        let vertices = &self.vertices;
        for (material, idx) in &mut self.groups {
            let (taken, kept): (Vec<[u32; 3]>, Vec<_>) = idx
                .as_chunks::<3>()
                .0
                .iter()
                .partition(|t| pick(*material, t.map(|i| &vertices[i as usize])));
            out.extend(taken);
            *idx = kept.into_flattened();
        }
        out
    }

    /// Every triangle.
    pub fn corners_by_material(&self) -> impl Iterator<Item = (MaterialId, [Vertex; 3])> {
        self.groups.iter().flat_map(|(material, indices)| {
            let t = indices.as_chunks::<3>().0.iter();
            t.map(|t| (*material, t.map(|i| self.vertices[i as usize])))
        })
    }

    pub fn corners_all(&self) -> Vec<[Vertex; 3]> {
        let all = self.groups.iter().flat_map(|g| g.1.as_chunks::<3>().0);
        all.map(|t| t.map(|i| self.vertices[i as usize])).collect()
    }

    pub fn lock(&mut self, material: MaterialId, triangle: usize) {
        let corners = self.corners(material, triangle);
        self.locked.extend(corners);
    }

    /// Hides a triangle without moving the others.
    pub fn erase(&mut self, material: MaterialId, triangle: usize) {
        if let Some(g) = self.groups.iter_mut().find(|g| g.0 == material) {
            let first = g.1[triangle * 3];
            g.1[triangle * 3 + 1] = first;
            g.1[triangle * 3 + 2] = first;
        }
    }

    /// Drops what `erase` hid.
    pub fn compact(&mut self) {
        for (_, idx) in &mut self.groups {
            let kept = idx.as_chunks::<3>().0.iter().filter(|t| t[1] != t[2]);
            *idx = kept.flatten().copied().collect();
        }
    }

    pub fn quad(&mut self, material: MaterialId, q: [u32; 4]) {
        self.triangles(material, [q[0], q[1], q[2], q[0], q[2], q[3]]);
    }

    /// Fewer materials, for a distance.
    pub fn merged(&self, rule: impl Fn(MaterialId) -> Distant) -> Mesh {
        let mut out = Mesh::default();
        for (material, idx) in &self.groups {
            let (material, color) = match rule(*material) {
                Distant::Gone => continue,
                Distant::Same => (*material, None),
                Distant::Baked(m, c) => (m, Some(c.map(|c| c.clamp(0.0, 1.0).powf(1.0 / 2.2)))),
            };
            let mut map = rustc_hash::FxHashMap::<u32, u32>::default();
            for i in idx {
                let i = *map.entry(*i).or_insert_with(|| {
                    let mut v = self.vertices[*i as usize];
                    if let Some(c) = color {
                        for (v, c) in v.color.iter_mut().zip(c) {
                            *v = (f32::from(*v) * c).round() as u8;
                        }
                    }
                    out.push(v)
                });
                out.triangles(material, [i]);
            }
        }
        out
    }

    /// The morphs of `self` stay, and those of `other` are lost.
    pub fn append(&mut self, other: &Mesh) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        for (m, idx) in &other.groups {
            self.triangles(*m, idx.iter().map(|i| i + base));
        }
    }

    /// Multiplies the tints by a color.
    pub fn dye(&mut self, color: [u8; 3]) {
        for v in &mut self.vertices {
            for (c, by) in v.color.iter_mut().zip(color) {
                *c = (u16::from(*c) * u16::from(by) / 255) as u8;
            }
        }
    }

    /// Moves every vertex to a joint of its own.
    pub fn on_joint(&mut self, joint: u8) {
        for v in &mut self.vertices {
            (v.joints, v.weights) = ([joint, 0, 0, 0], [255, 0, 0, 0]);
        }
    }

    pub fn triangle_count(&self) -> usize {
        self.groups.iter().map(|g| g.1.len() / 3).sum()
    }

    /// Smooth normals for the vertices from `start` on, welding those which
    /// share a position.
    pub fn smooth(&mut self, start: usize) {
        let key = |p: Vec3| (p * 20_000.0).round().as_ivec3();
        let mut sum = rustc_hash::FxHashMap::<glam::IVec3, Vec3>::default();
        for (_, idx) in &self.groups {
            for t in idx.as_chunks::<3>().0 {
                if (t[0] as usize) < start {
                    continue;
                }
                let [a, b, c] = t.map(|i| self.vertices[i as usize].pos);
                let n = (b - a).cross(c - a);
                for p in [a, b, c] {
                    *sum.entry(key(p)).or_default() += n;
                }
            }
        }
        for v in &mut self.vertices[start..] {
            if let Some(n) = sum.get(&key(v.pos)) {
                v.normal = n.normalize_or(v.normal);
            }
        }
    }

    /// `morph` keeps the blend shapes.
    pub fn finish(&self, morph: bool) -> MeshData {
        self.build(self.groups.iter().map(|g| (g.0, g.1.clone())), morph)
    }

    /// The same vertices with at most about `target` triangles.
    pub fn simplified(&self, target: usize) -> Mesh {
        let total = self.triangle_count();
        if total <= target {
            return self.clone();
        }
        let positions: Vec<Vec3> = self.vertices.iter().map(|v| v.pos).collect();
        let adapter = VertexDataAdapter::new(bytemuck::cast_slice(&positions), 12, 0)
            .expect("positions are tightly packed");
        // Normals and tints, so that folds and prints survive.
        let attributes: Vec<[f32; 6]> = self
            .vertices
            .iter()
            .map(|v| {
                let c = v.color.map(|c| c as f32 / 255.0);
                [v.normal.x, v.normal.y, v.normal.z, c[0], c[1], c[2]]
            })
            .collect();
        let mut locked = vec![false; self.vertices.len()];
        if target > 10_000 {
            for &i in &self.locked {
                locked[i as usize] = true;
            }
        }
        let stuck = |idx: &[u32]| {
            let all = |t: &&[u32; 3]| t.iter().all(|&i| locked[i as usize]);
            idx.as_chunks::<3>().0.iter().filter(all).count()
        };
        let fixed: usize = self.groups.iter().map(|g| stuck(&g.1)).sum();
        let ratio = target.saturating_sub(fixed) as f32 / (total - fixed).max(1) as f32;
        let ratio = ratio.max(if fixed > 0 { 0.04 } else { 0.0 });
        let groups = self.groups.iter().map(|(material, idx)| {
            let kept = stuck(idx);
            let goal = (((idx.len() - kept * 3) as f32 * ratio) as usize / 3 * 3 + kept * 3)
                .max(36)
                .min(idx.len());
            // Pruning toward a goal out of reach would drop whole garments.
            let reduced = simplify_with_attributes_and_locks(
                idx,
                &adapter,
                bytemuck::cast_slice(&attributes),
                &[0.3, 0.3, 0.3, 0.2, 0.2, 0.2],
                24,
                &locked,
                goal,
                if kept > 0 { 0.05 } else { 1.0 },
                SimplifyOptions::empty(),
                None,
            );
            (*material, reduced)
        });
        Mesh {
            vertices: self.vertices.clone(),
            groups: groups.collect(),
            locked: self.locked.clone(),
            morphs: self.morphs.clone(),
        }
    }

    fn build(&self, groups: impl Iterator<Item = (MaterialId, Vec<u32>)>, morph: bool) -> MeshData {
        let mut map = vec![u32::MAX; self.vertices.len()];
        let mut from = Vec::new();
        let mut out = MeshData::default();
        for (material, idx) in groups {
            let start = out.indices.len() as u32;
            for i in idx {
                let slot = &mut map[i as usize];
                if *slot == u32::MAX {
                    *slot = from.len() as u32;
                    from.push(i as usize);
                }
                out.indices.push(*slot);
            }
            let end = out.indices.len() as u32;
            if end > start {
                out.sections.push(Section {
                    material,
                    indices: start..end,
                });
            }
        }
        let moves = |i: usize| {
            let far = |s: &(Vec3, Vec3)| s.0.length_squared() > 1e-10;
            morph && self.morphs.iter().any(|m| m.get(i).is_some_and(far))
        };
        let mut place = vec![0; from.len()];
        let (moving, still): (Vec<usize>, Vec<usize>) = from.iter().partition(|&&i| moves(i));
        let count = moving.len();
        if count > 0 {
            from = [moving, still].concat();
            for (k, &i) in from.iter().enumerate() {
                place[map[i] as usize] = k as u32;
            }
            for i in &mut out.indices {
                *i = place[*i as usize];
            }
        }
        let mut skin = Skin::default();
        for &i in &from {
            let v = &self.vertices[i];
            out.positions.push(v.pos);
            out.normals.push(v.normal);
            out.uvs.push(v.uv);
            out.colors.push(v.color);
            out.occlusion.push(v.sky);
            skin.joints.push(v.joints);
            skin.weights.push(v.weights);
        }
        if count > 0 {
            skin.morphs = self
                .morphs
                .iter()
                .map(|m| {
                    let get = |&i: &usize| m.get(i).copied().unwrap_or_default();
                    Morph {
                        positions: from[..count].iter().map(|i| get(i).0).collect(),
                        normals: from[..count].iter().map(|i| get(i).1).collect(),
                    }
                })
                .collect();
        }
        out.skin = Some(skin);
        out
    }
}
