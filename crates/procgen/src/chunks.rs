//! Small detail in blocks, so that each block fades out by distance instead of
//! the whole tile at once.

use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo::TILE_SIZE;
use rtd_render::{Lod, MeshData, Section};
use rustc_hash::FxHashMap as HashMap;

use crate::Placed;
use crate::facades::Detail;
use crate::ground::merged;
use crate::paint::GroundMaterials;

/// Blocks per side of a tile.
const BLOCKS: usize = 4;
const BLOCK: f32 = TILE_SIZE as f32 / BLOCKS as f32;
/// Levels of detail, finest first.
pub const LEVELS: usize = 3;

pub struct Chunks {
    blocks: Vec<[MeshData; LEVELS]>,
    /// The finest level to draw.
    first: usize,
}

impl Chunks {
    pub fn new(finest: Detail) -> Self {
        Self {
            blocks: vec![Default::default(); BLOCKS * BLOCKS],
            first: finest as usize,
        }
    }

    pub fn finest(&self) -> usize {
        self.first
    }

    fn block(&mut self, p: Vec2) -> &mut [MeshData; LEVELS] {
        &mut self.blocks[index(p)]
    }

    /// Draws something at `p` in every level.
    pub fn all(&mut self, p: Vec2, mut f: impl FnMut(&mut MeshData, usize)) {
        let first = self.first;
        for (i, m) in self.block(p).iter_mut().enumerate().skip(first) {
            f(m, i);
        }
    }

    /// Like `all`, leaving out the farthest level.
    pub fn near(&mut self, p: Vec2, mut f: impl FnMut(&mut MeshData, usize)) {
        let first = self.first;
        let levels = self.block(p).iter_mut().enumerate();
        for (i, m) in levels.take(LEVELS - 1).skip(first) {
            f(m, i);
        }
    }

    /// `reach` holds the meters at which each level gives way to the next, for
    /// a 60 degree view.
    pub fn finish(
        self,
        origin: DVec2,
        cast_shadows: bool,
        reach: [f32; LEVELS],
        m: &GroundMaterials,
    ) -> Vec<Placed> {
        let mut out = Vec::new();
        for levels in self.blocks {
            if levels.iter().all(|m| m.is_empty()) {
                continue;
            }
            let levels = levels.map(|l| merged(l, m)).into_iter().zip(reach);
            out.push(Placed {
                lods: lods(levels.skip(self.first)),
                origin: origin.extend(0.0),
                cast_shadows,
            });
        }
        out
    }
}

/// Levels of one block, finest first, each with the meters at which the next
/// takes over in a 60 degree view.
pub fn lods(levels: impl IntoIterator<Item = (MeshData, f32)>) -> Vec<Lod> {
    let levels: Vec<_> = levels.into_iter().collect();
    let radius = levels
        .iter()
        .filter(|(mesh, _)| !mesh.is_empty())
        .map(|(mesh, _)| mesh.bounds().radius())
        .fold(1.0, f32::max);
    let lod = |(mesh, reach)| Lod {
        mesh,
        // Distances run from the block's center.
        screen_size: radius * 1.7 / (reach + radius),
    };
    levels.into_iter().map(lod).collect()
}

/// Cuts a tile's mesh into blocks.  Two meshes of the same ground come apart
/// along the same lines, so that either can stand beside the other.
pub fn split(mut mesh: MeshData) -> Vec<MeshData> {
    let mut blocks: Vec<Vec<(usize, [u32; 3])>> = vec![Vec::new(); BLOCKS * BLOCKS];
    let old = std::mem::take(&mut mesh.indices);
    for (n, s) in mesh.sections.iter_mut().enumerate() {
        let range = s.indices.start as usize..s.indices.end as usize;
        let start = mesh.indices.len() as u32;
        for t in old[range].as_chunks::<3>().0 {
            match within(&mesh.positions, t) {
                Some(b) => blocks[b].push((n, *t)),
                None => mesh.indices.extend_from_slice(t),
            }
        }
        s.indices = start..mesh.indices.len() as u32;
    }
    for axis in 0..2 {
        for i in 1..BLOCKS {
            cut(&mut mesh, axis, i as f32 * BLOCK);
        }
    }
    for (n, s) in mesh.sections.iter().enumerate() {
        let range = s.indices.start as usize..s.indices.end as usize;
        for t in mesh.indices[range].as_chunks::<3>().0 {
            let middle = t.iter().map(|&v| mesh.positions[v as usize]).sum::<Vec3>() / 3.0;
            blocks[index(middle.truncate())].push((n, *t));
        }
    }
    let mut moved = Moved::new(&mesh);
    let gather = |mut triangles: Vec<(usize, [u32; 3])>| {
        // Decals blend in the order of the sections.
        triangles.sort_by_key(|t| t.0);
        let mut out = MeshData::new();
        moved.clear();
        for (n, t) in triangles {
            let corners = t.map(|v| moved.to(&mesh, v, &mut out));
            out.triangles(mesh.sections[n].material, &corners);
        }
        out
    };
    blocks.into_iter().map(gather).collect()
}

/// The block which holds a whole triangle.
fn within(positions: &[Vec3], t: &[u32; 3]) -> Option<usize> {
    /// Meters by which [`cut`] lets a triangle cross a line.
    const SLACK: f32 = 1e-3;
    let [a, b, c] = t.map(|v| positions[v as usize].truncate());
    let low = index(a.min(b).min(c) + SLACK);
    (low == index(a.max(b).max(c) - SLACK)).then_some(low)
}

/// Where vertices of one mesh went in another.
pub(crate) struct Moved {
    places: Vec<u32>,
    used: Vec<u32>,
}

impl Moved {
    pub fn new(from: &MeshData) -> Self {
        Self {
            places: vec![u32::MAX; from.positions.len()],
            used: Vec::new(),
        }
    }

    /// Prepares for another mesh to copy to.
    pub fn clear(&mut self) {
        for v in self.used.drain(..) {
            self.places[v as usize] = u32::MAX;
        }
    }

    /// The new index of vertex `v`, which is copied once.
    pub fn to(&mut self, from: &MeshData, v: u32, to: &mut MeshData) -> u32 {
        let place = &mut self.places[v as usize];
        if *place == u32::MAX {
            *place = copy(from, v as usize, to);
            self.used.push(v);
        }
        *place
    }
}

fn index(p: Vec2) -> usize {
    let c = (p / BLOCK).clamp(Vec2::ZERO, Vec2::splat(BLOCKS as f32 - 1.0));
    c.y as usize * BLOCKS + c.x as usize
}

/// Appends vertex `i`, and returns the new index.
fn copy(from: &MeshData, i: usize, to: &mut MeshData) -> u32 {
    fn push<T: Copy>(from: &[T], i: usize, to: &mut Vec<T>) {
        to.extend(from.get(i));
    }
    push(&from.positions, i, &mut to.positions);
    push(&from.normals, i, &mut to.normals);
    push(&from.tangents, i, &mut to.tangents);
    push(&from.uvs, i, &mut to.uvs);
    push(&from.colors, i, &mut to.colors);
    push(&from.occlusion, i, &mut to.occlusion);
    push(&from.indoor, i, &mut to.indoor);
    to.positions.len() as u32 - 1
}

/// Divides the triangles which cross `line`.
fn cut(mesh: &mut MeshData, axis: usize, line: f32) {
    // Shared, so that neighbors stay joined.
    let mut added: HashMap<(u32, u32), u32> = HashMap::default();
    let old = std::mem::take(&mut mesh.indices);
    let sections = std::mem::take(&mut mesh.sections);
    for s in sections {
        let start = mesh.indices.len() as u32;
        for t in old[s.indices.start as usize..s.indices.end as usize]
            .as_chunks::<3>()
            .0
        {
            let side = |v: u32| {
                let d = mesh.positions[v as usize][axis] - line;
                if d.abs() < 1e-3 { 0.0 } else { d.signum() }
            };
            let sides = [side(t[0]), side(t[1]), side(t[2])];
            if !(sides.contains(&1.0) && sides.contains(&-1.0)) {
                mesh.indices.extend_from_slice(t);
                continue;
            }
            for half in [-1.0, 1.0] {
                let mut shape = Vec::with_capacity(4);
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    let (sa, sb) = (sides[k], sides[(k + 1) % 3]);
                    if sa != -half {
                        shape.push(a);
                    }
                    if sa * sb < 0.0 {
                        let key = (a.min(b), a.max(b));
                        let v = added
                            .entry(key)
                            .or_insert_with(|| between(mesh, key.0, key.1, axis, line));
                        shape.push(*v);
                    }
                }
                for k in 2..shape.len() {
                    mesh.indices
                        .extend_from_slice(&[shape[0], shape[k - 1], shape[k]]);
                }
            }
        }
        mesh.sections.push(Section {
            material: s.material,
            indices: start..mesh.indices.len() as u32,
        });
    }
}

/// Adds the vertex where the edge from `a` to `b` meets `line`.
fn between(mesh: &mut MeshData, a: u32, b: u32, axis: usize, line: f32) -> u32 {
    let (a, b) = (a as usize, b as usize);
    let (from, to) = (mesh.positions[a], mesh.positions[b]);
    let f = (line - from[axis]) / (to[axis] - from[axis]);
    let byte = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * f).round() as u8;
    let mut p = from.lerp(to, f);
    p[axis] = line;
    mesh.positions.push(p);
    let n = mesh.normals[a].lerp(mesh.normals[b], f);
    mesh.normals.push(n.normalize_or(mesh.normals[a]));
    if !mesh.tangents.is_empty() {
        let (s, t) = (mesh.tangents[a], mesh.tangents[b]);
        let mean = s.truncate().lerp(t.truncate(), f);
        mesh.tangents
            .push(mean.normalize_or(s.truncate()).extend(s.w));
    }
    if !mesh.uvs.is_empty() {
        mesh.uvs.push(mesh.uvs[a].lerp(mesh.uvs[b], f));
    }
    if !mesh.colors.is_empty() {
        let (s, t) = (mesh.colors[a], mesh.colors[b]);
        mesh.colors.push(std::array::from_fn(|k| byte(s[k], t[k])));
    }
    if !mesh.occlusion.is_empty() {
        mesh.occlusion
            .push(byte(mesh.occlusion[a], mesh.occlusion[b]));
    }
    if !mesh.indoor.is_empty() {
        mesh.indoor.push(byte(mesh.indoor[a], mesh.indoor[b]));
    }
    mesh.positions.len() as u32 - 1
}

#[cfg(test)]
mod tests {
    use rtd_render::MaterialId;

    use super::*;

    #[test]
    fn blocks_cover_what_they_were_cut_from() {
        let mut mesh = MeshData::new();
        let corners = [(10.0, 20.0), (500.0, 60.0), (420.0, 505.0), (30.0, 300.0)];
        mesh.quad(
            MaterialId(0),
            corners.map(|(x, y)| Vec3::new(x, y, 0.1 * x)),
        );
        let area = |m: &MeshData| -> f32 {
            m.indices
                .as_chunks::<3>()
                .0
                .iter()
                .map(|t| {
                    let [a, b, c] = std::array::from_fn(|k| m.positions[t[k] as usize]);
                    (b - a).cross(c - a).z / 2.0
                })
                .sum()
        };
        let whole = area(&mesh);
        let blocks = split(mesh);
        for (i, b) in blocks.iter().enumerate() {
            let low = Vec2::new((i % BLOCKS) as f32, (i / BLOCKS) as f32) * BLOCK;
            for p in &b.positions {
                let at = p.truncate() - low;
                assert!(at.min_element() > -0.01 && at.max_element() < BLOCK + 0.01);
                assert!((p.z - 0.1 * p.x).abs() < 0.01);
            }
        }
        let sum: f32 = blocks.iter().map(area).sum();
        assert!((sum - whole).abs() < whole * 1e-4);
    }
}
