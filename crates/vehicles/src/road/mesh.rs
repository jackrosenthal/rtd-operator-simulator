//! Finishing: materials for cut skins, rounded pods, and fewer triangles for
//! each level of detail.

use std::collections::HashMap;

use glam::{Vec2, Vec3};
use meshopt::{SimplifyOptions, VertexDataAdapter, simplify_with_attributes_and_locks};
use rtd_render::{Bounds, MaterialId, MeshData};

use super::solid::{Skin, Tag};
use crate::build::{Builder, rgb};
use crate::palette::Mat;

/// Look of the faces under one tag.
#[derive(Clone, Copy, Debug)]
pub struct Finish {
    pub mat: Mat,
    pub color: u32,
    /// Meters that the faces stand off the surface; negative for recesses.
    pub lift: f32,
}

impl Finish {
    pub const fn new(mat: Mat, color: u32) -> Self {
        Self {
            mat,
            color,
            lift: 0.0,
        }
    }

    pub const fn lift(self, lift: f32) -> Self {
        Self { lift, ..self }
    }
}

fn place(p: Vec3) -> Vec3 {
    Vec3::new(-p.x, p.y, p.z)
}

/// Adds the faces under `tags` on both sides of the body.  A recess gets
/// walls of `wall`'s color.
pub fn cover(b: &mut Builder, skin: &Skin, tags: &[Tag], f: Finish, wall: Option<u32>) {
    cover_with(b, skin, tags, f, wall, |_, _| f.color);
}

pub fn cover_with(
    b: &mut Builder,
    skin: &Skin,
    tags: &[Tag],
    f: Finish,
    wall: Option<u32>,
    color: impl Fn(Vec3, Vec3) -> u32,
) {
    let faces: Vec<[u32; 3]> = skin
        .faces
        .iter()
        .filter(|(_, t)| tags.contains(t))
        .map(|(t, _)| *t)
        .collect();
    if faces.is_empty() {
        return;
    }
    let mut rims: HashMap<(u32, u32), i32> = HashMap::new();
    if wall.is_some() {
        for t in &faces {
            for i in 0..3 {
                let (p, q) = (t[i], t[(i + 1) % 3]);
                *rims.entry((p.min(q), p.max(q))).or_default() += if p < q { 1 } else { -2 };
            }
        }
    }
    let at = |i: u32| skin.points[i as usize];
    let up = |i: u32| skin.normals[i as usize];
    b.mirrored(|b| {
        b.set(f.mat, f.color);
        let mut ids: HashMap<u32, u32> = HashMap::new();
        let mut out = Vec::with_capacity(faces.len() * 3);
        for t in &faces {
            for &i in t {
                let id = *ids.entry(i).or_insert_with(|| {
                    let (p, n) = (at(i), up(i));
                    b.color = rgb(color(p, n));
                    b.vertex(place(p + n * f.lift), place(n), Vec2::new(p.x + p.y, p.z))
                });
                out.push(id);
            }
        }
        b.faces(&out);
        if let Some(wall) = wall {
            b.set(Mat::Matte, wall);
            for t in &faces {
                for i in 0..3 {
                    let (p, q) = (t[i], t[(i + 1) % 3]);
                    let edge = rims[&(p.min(q), p.max(q))];
                    let center = at(p).y == 0.0 && at(q).y == 0.0;
                    if (edge == 1 || edge == -2) && !center {
                        let (a, c) = (at(p), at(q));
                        let (d, e) = (c + up(q) * f.lift, a + up(p) * f.lift);
                        b.quad([a, c, d, e].map(place));
                    }
                }
            }
        }
    });
}

/// Inside of the shell: the faces that `keep` picks, moved in by `depth` and
/// turned around.
pub fn line(
    b: &mut Builder,
    skin: &Skin,
    depth: f32,
    color: impl Fn(Vec3) -> u32,
    keep: impl Fn(Vec3, Tag) -> bool,
) {
    b.mirrored(|b| {
        let mut ids: HashMap<u32, u32> = HashMap::new();
        let mut out = Vec::new();
        for (t, tag) in &skin.faces {
            let c = t.iter().map(|&i| skin.points[i as usize]).sum::<Vec3>() / 3.0;
            if !keep(c, *tag) {
                continue;
            }
            for &i in &[t[0], t[2], t[1]] {
                let id = *ids.entry(i).or_insert_with(|| {
                    let (p, n) = (skin.points[i as usize], skin.normals[i as usize]);
                    b.color = rgb(color(n));
                    let mut q = p - n * depth;
                    if p.y == 0.0 {
                        q.y = 0.0;
                    }
                    b.vertex(place(q), -place(n), Vec2::ZERO)
                });
                out.push(id);
            }
        }
        b.faces(&out);
    });
}

/// Box with every face bulged; `power` of 2 gives an ellipsoid, and larger
/// powers give squarer forms.
pub fn pod(b: &mut Builder, center: Vec3, half: Vec3, power: f32) {
    let (rows, cols) = (b.segs(14, 4) as usize, b.segs(20, 6) as usize);
    let bend = |a: f32| {
        let (s, c) = a.sin_cos();
        let f = |v: f32| v.abs().powf(2.0 / power).copysign(v);
        (f(s), f(c))
    };
    let grid: Vec<Vec<Vec3>> = (0..=rows)
        .map(|i| {
            let (sz, cz) = bend((i as f32 / rows as f32 - 0.5) * std::f32::consts::PI);
            (0..=cols)
                .map(|j| {
                    let j = j % cols;
                    let (sy, cx) = bend(j as f32 / cols as f32 * std::f32::consts::TAU);
                    center + half * Vec3::new(cx * cz, sy * cz, sz)
                })
                .collect()
        })
        .collect();
    let base = b.mesh.positions.len();
    b.grid(&grid, |_, _| Vec2::ZERO);
    // The grid cannot tell the direction at the poles.
    if base == 0 || b.mesh.positions.len() > base {
        let n = b.mesh.positions.len();
        let (first, last) = (base..base + cols + 1, n - cols - 1..n);
        let sum = |b: &Builder, r: std::ops::Range<usize>| -> Vec3 {
            b.mesh.positions[r.clone()].iter().sum::<Vec3>() / r.len() as f32
        };
        let up = (sum(b, last.clone()) - sum(b, first.clone())).normalize_or(Vec3::Z);
        b.mesh.normals[first].fill(-up);
        b.mesh.normals[last].fill(up);
    }
}

/// Drops triangles while surfaces stay within `tolerance` meters.  Works on
/// all materials together, so that their shared borders stay closed.
pub fn reduce(m: MeshData, tolerance: f32) -> MeshData {
    if m.indices.is_empty() {
        return m;
    }
    let mut of = vec![0u32; m.positions.len()];
    for s in &m.sections {
        for &i in &m.indices[s.indices.start as usize..s.indices.end as usize] {
            of[i as usize] = s.material.0;
        }
    }
    let bounds = Bounds::from_points(&m.positions);
    let size = (bounds.max - bounds.min).max_element();
    let attributes: Vec<[f32; 7]> = (0..m.positions.len())
        .map(|i| {
            let (n, c) = (m.normals[i], m.colors[i].map(|c| f32::from(c) / 255.0));
            [n.x, n.y, n.z, c[0], c[1], c[2], of[i] as f32]
        })
        .collect();
    let (n, c) = (tolerance / 0.3 / size, tolerance / 0.12 / size);
    let weights = [n, n, n, c, c, c, 1.0];
    let adapter = VertexDataAdapter::new(bytemuck::cast_slice(&m.positions), 12, 0)
        .expect("positions are tightly packed");
    let free = vec![false; m.positions.len()];
    let kept = simplify_with_attributes_and_locks(
        &m.indices,
        &adapter,
        bytemuck::cast_slice(&attributes),
        &weights,
        28,
        &free,
        0,
        tolerance,
        SimplifyOptions::Prune | SimplifyOptions::ErrorAbsolute,
        None,
    );
    let mut parts: Vec<(u32, Vec<u32>)> = Vec::new();
    for t in kept.as_chunks::<3>().0 {
        let id = of[t[0] as usize];
        match parts.iter_mut().find(|p| p.0 == id) {
            Some(p) => p.1.extend(t),
            None => parts.push((id, t.to_vec())),
        }
    }
    let mut out = MeshData::new();
    let mut at = HashMap::new();
    for (id, part) in parts {
        let part: Vec<u32> = part
            .iter()
            .map(|&i| {
                *at.entry(i).or_insert_with(|| {
                    let i = i as usize;
                    let j = out.vertex(m.positions[i], m.normals[i], m.uvs[i]);
                    out.colors[j as usize] = m.colors[i];
                    out.occlusion[j as usize] = m.occlusion[i];
                    j
                })
            })
            .collect();
        out.triangles(MaterialId(id), &part);
    }
    out
}
