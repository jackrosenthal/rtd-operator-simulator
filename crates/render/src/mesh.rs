use std::ops::Range;

use glam::{Affine3A, Mat3, Quat, Vec2, Vec3, Vec4};

use crate::material::MaterialId;

/// Triangle mesh built on any thread.  Triangles wind counterclockwise seen
/// from the front.  `uvs`, `colors`, `tangents`, `occlusion`, and `indoor` are
/// either empty or as long as `positions`; UVs are in meters for surfaces that tile.
#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    /// `w` is the bitangent sign.  Derived from the UVs when empty.
    pub tangents: Vec<Vec4>,
    pub uvs: Vec<Vec2>,
    /// sRGB tint in `rgb`.  `a` depends on the material: blend toward the
    /// second surface, decal opacity, or foliage flutter.
    pub colors: Vec<[u8; 4]>,
    /// How much of the sky the vertex sees: 255 outdoors, near 0 deep inside
    /// a vehicle or a building.  Scales ambient light, rain, and snow.
    pub occlusion: Vec<u8>,
    /// Light inside a vehicle, worked out ahead of time.  0 marks a vertex
    /// outdoors.  Above 0, `occlusion` already counts the roof and the
    /// windows, and `(indoor - 1) / 63` is the share of the light of
    /// [`Pattern::Indoor`](crate::Pattern::Indoor) lamps that reaches the vertex;
    /// above 1, walls and seats return light.  At most 127.
    pub indoor: Vec<u8>,
    pub indices: Vec<u32>,
    /// Decals blend in this order.
    pub sections: Vec<Section>,
    pub skin: Option<Skin>,
}

/// Deforms a mesh by the instance's [`Figure`](crate::Figure).
#[derive(Clone, Debug, Default)]
pub struct Skin {
    /// Indices into the pose, four per vertex.
    pub joints: Vec<[u8; 4]>,
    /// Sums to 255 per vertex.
    pub weights: Vec<[u8; 4]>,
    /// Up to [`MAX_MORPHS`] blend shapes, e.g., body build, smile, or blink.
    pub morphs: Vec<Morph>,
}

pub const MAX_MORPHS: usize = 8;

/// Offsets added at weight 1, before skinning.  Every morph of a mesh covers
/// the same number of vertices, from the first; the rest never move.
#[derive(Clone, Debug, Default)]
pub struct Morph {
    pub positions: Vec<Vec3>,
    /// Empty to keep the normals.
    pub normals: Vec<Vec3>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub material: MaterialId,
    /// Range of `MeshData::indices`.
    pub indices: Range<u32>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    pub const EMPTY: Self = Self {
        min: Vec3::INFINITY,
        max: Vec3::NEG_INFINITY,
    };

    pub fn from_points(points: &[Vec3]) -> Self {
        points.iter().fold(Self::EMPTY, |b, &p| Self {
            min: b.min.min(p),
            max: b.max.max(p),
        })
    }

    pub fn union(self, o: Self) -> Self {
        Self {
            min: self.min.min(o.min),
            max: self.max.max(o.max),
        }
    }

    pub fn center(self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn radius(self) -> f32 {
        ((self.max - self.min) * 0.5).length()
    }
}

/// `screen_size` of the coarse ground.  Its pavement has no gutters, and would
/// shade the fine pavement.
pub const UNDERLAY: f32 = -1.0;

/// One level of detail, used while the mesh's bounding sphere covers at least
/// `screen_size` of the viewport height.  Below the last level's
/// `screen_size`, the instance is not drawn.  Shadow maps hold a level of
/// [`UNDERLAY`] lower than the others.
#[derive(Clone, Debug)]
pub struct Lod {
    pub mesh: MeshData,
    pub screen_size: f32,
}

impl MeshData {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn bounds(&self) -> Bounds {
        Bounds::from_points(&self.positions)
    }

    /// Adds a vertex with a white tint; returns the index.
    pub fn vertex(&mut self, position: Vec3, normal: Vec3, uv: Vec2) -> u32 {
        self.fill_optional();
        self.positions.push(position);
        self.normals.push(normal);
        self.uvs.push(uv);
        self.colors.push([255; 4]);
        self.occlusion.push(255);
        self.indoor.push(0);
        self.positions.len() as u32 - 1
    }

    /// Adds triangles that use `material`, extending the last section when
    /// the material matches.
    pub fn triangles(&mut self, material: MaterialId, indices: &[u32]) {
        let start = self.indices.len() as u32;
        self.indices.extend_from_slice(indices);
        let end = self.indices.len() as u32;
        match self.sections.last_mut() {
            Some(s) if s.material == material && s.indices.end == start => s.indices.end = end,
            _ => self.sections.push(Section {
                material,
                indices: start..end,
            }),
        }
    }

    /// Quad from counterclockwise corners, with UVs in meters along the first
    /// (u) and last (v) edges.
    pub fn quad(&mut self, material: MaterialId, p: [Vec3; 4]) {
        let (w, h) = (p[0].distance(p[1]), p[0].distance(p[3]));
        self.quad_uv(
            material,
            p,
            [
                Vec2::ZERO,
                Vec2::new(w, 0.0),
                Vec2::new(w, h),
                Vec2::new(0.0, h),
            ],
        );
    }

    pub fn quad_uv(&mut self, material: MaterialId, p: [Vec3; 4], uv: [Vec2; 4]) {
        let n = (p[1] - p[0]).cross(p[3] - p[0]).normalize_or_zero();
        let i: [u32; 4] = std::array::from_fn(|k| self.vertex(p[k], n, uv[k]));
        self.triangles(material, &[i[0], i[1], i[2], i[0], i[2], i[3]]);
    }

    /// Axis-aligned box with per-face UVs in meters; side faces run `v` up.
    pub fn cuboid(&mut self, material: MaterialId, min: Vec3, max: Vec3) {
        let c = |x: u8, y: u8, z: u8| {
            Vec3::new(
                if x == 0 { min.x } else { max.x },
                if y == 0 { min.y } else { max.y },
                if z == 0 { min.z } else { max.z },
            )
        };
        self.quad(material, [c(0, 0, 1), c(1, 0, 1), c(1, 1, 1), c(0, 1, 1)]);
        self.quad(material, [c(0, 1, 0), c(1, 1, 0), c(1, 0, 0), c(0, 0, 0)]);
        self.quad(material, [c(0, 0, 0), c(1, 0, 0), c(1, 0, 1), c(0, 0, 1)]);
        self.quad(material, [c(1, 1, 0), c(0, 1, 0), c(0, 1, 1), c(1, 1, 1)]);
        self.quad(material, [c(1, 0, 0), c(1, 1, 0), c(1, 1, 1), c(1, 0, 1)]);
        self.quad(material, [c(0, 1, 0), c(0, 0, 0), c(0, 0, 1), c(0, 1, 1)]);
    }

    /// Tapered tube from `a` to `b`, with flat caps.
    pub fn cylinder(
        &mut self,
        material: MaterialId,
        a: Vec3,
        b: Vec3,
        radius_a: f32,
        radius_b: f32,
        sides: u32,
    ) {
        let axis = (b - a).normalize_or(Vec3::Z);
        let (u, v) = axis.any_orthonormal_pair();
        let len = a.distance(b);
        let slope = (radius_a - radius_b) / len.max(1e-6);
        let ring = self.positions.len() as u32;
        for i in 0..=sides {
            let t = i as f32 / sides as f32;
            let (s, c) = (t * std::f32::consts::TAU).sin_cos();
            let d = u * c + v * s;
            let n = (d + axis * slope).normalize();
            let arc = t * std::f32::consts::TAU * radius_a.max(radius_b);
            self.vertex(a + d * radius_a, n, Vec2::new(arc, 0.0));
            self.vertex(b + d * radius_b, n, Vec2::new(arc, len));
        }
        let mut idx = Vec::with_capacity(sides as usize * 6);
        for i in 0..sides {
            let q = ring + i * 2;
            idx.extend([q, q + 2, q + 3, q, q + 3, q + 1]);
        }
        for (center, r, n, flip) in [(a, radius_a, -axis, true), (b, radius_b, axis, false)] {
            if r <= 0.0 {
                continue;
            }
            let base = self.vertex(center, n, Vec2::ZERO);
            for i in 0..=sides {
                let (s, c) = (i as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
                self.vertex(center + (u * c + v * s) * r, n, Vec2::new(c, s) * r);
            }
            for i in 1..=sides {
                if flip {
                    idx.extend([base, base + i + 1, base + i]);
                } else {
                    idx.extend([base, base + i, base + i + 1]);
                }
            }
        }
        self.triangles(material, &idx);
    }

    pub fn sphere(&mut self, material: MaterialId, center: Vec3, radius: f32, segments: u32) {
        let rings = segments / 2;
        let base = self.positions.len() as u32;
        for r in 0..=rings {
            let (sp, cp) = (r as f32 / rings as f32 * std::f32::consts::PI).sin_cos();
            for s in 0..=segments {
                let a = s as f32 / segments as f32 * std::f32::consts::TAU;
                let n = Vec3::new(a.cos() * sp, a.sin() * sp, -cp);
                let uv = Vec2::new(a, r as f32 / rings as f32 * std::f32::consts::PI) * radius;
                self.vertex(center + n * radius, n, uv);
            }
        }
        let mut idx = Vec::new();
        for r in 0..rings {
            for s in 0..segments {
                let q = base + r * (segments + 1) + s;
                let up = q + segments + 1;
                idx.extend([q, q + 1, up + 1, q, up + 1, up]);
            }
        }
        self.triangles(material, &idx);
    }

    /// Tints every vertex from `start` on.
    pub fn paint(&mut self, start: usize, color: [u8; 4]) {
        self.fill_optional();
        self.colors[start..].fill(color);
    }

    /// Appends `other`, transformed.  Skins are not merged.
    pub fn append(&mut self, other: &MeshData, transform: Affine3A) {
        self.fill_optional();
        let normal = Mat3::from(transform.matrix3).inverse().transpose();
        let flip = transform.matrix3.determinant() < 0.0;
        let base = self.positions.len() as u32;
        let count = other.positions.len();
        self.positions.extend(
            other
                .positions
                .iter()
                .map(|&p| transform.transform_point3(p)),
        );
        self.normals.extend(
            other
                .normals
                .iter()
                .map(|&n| (normal * n).normalize_or_zero()),
        );
        extend_or(&mut self.uvs, &other.uvs, count, Vec2::ZERO);
        extend_or(&mut self.colors, &other.colors, count, [255; 4]);
        extend_or(&mut self.occlusion, &other.occlusion, count, 255);
        extend_or(&mut self.indoor, &other.indoor, count, 0);
        for s in &other.sections {
            let mut idx: Vec<u32> = other.indices[s.indices.start as usize..s.indices.end as usize]
                .iter()
                .map(|i| i + base)
                .collect();
            if flip {
                idx.as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .for_each(|t| t.swap(1, 2));
            }
            self.triangles(s.material, &idx);
        }
    }

    /// Replaces the normals with area-weighted smooth normals.
    pub fn smooth_normals(&mut self) {
        self.normals = vec![Vec3::ZERO; self.positions.len()];
        for t in self.indices.as_chunks::<3>().0 {
            let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
            let n = (self.positions[b] - self.positions[a])
                .cross(self.positions[c] - self.positions[a]);
            for i in [a, b, c] {
                self.normals[i] += n;
            }
        }
        for n in &mut self.normals {
            *n = n.normalize_or(Vec3::Z);
        }
    }

    fn fill_optional(&mut self) {
        let n = self.positions.len();
        self.uvs.resize(n, Vec2::ZERO);
        self.colors.resize(n, [255; 4]);
        self.occlusion.resize(n, 255);
        self.indoor.resize(n, 0);
        // Appending invalidates partial tangents; upload derives them again.
        self.tangents.clear();
    }

    pub(crate) fn computed_tangents(&self) -> Vec<Vec4> {
        let n = self.positions.len();
        let (mut tan, mut bit) = (vec![Vec3::ZERO; n], vec![Vec3::ZERO; n]);
        if self.uvs.len() == n {
            for t in self.indices.as_chunks::<3>().0 {
                let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
                let (e1, e2) = (
                    self.positions[b] - self.positions[a],
                    self.positions[c] - self.positions[a],
                );
                let (d1, d2) = (self.uvs[b] - self.uvs[a], self.uvs[c] - self.uvs[a]);
                let det = d1.x * d2.y - d2.x * d1.y;
                if det.abs() < 1e-12 {
                    continue;
                }
                let (tt, bb) = ((e1 * d2.y - e2 * d1.y) / det, (e2 * d1.x - e1 * d2.x) / det);
                for i in [a, b, c] {
                    tan[i] += tt;
                    bit[i] += bb;
                }
            }
        }
        (0..n)
            .map(|i| {
                let nrm = self.normals[i];
                let t = (tan[i] - nrm * nrm.dot(tan[i]))
                    .try_normalize()
                    .unwrap_or_else(|| nrm.normalize_or(Vec3::Z).any_orthonormal_vector());
                let w = if nrm.cross(t).dot(bit[i]) < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                t.extend(w)
            })
            .collect()
    }
}

fn extend_or<T: Clone>(dst: &mut Vec<T>, src: &[T], count: usize, default: T) {
    if src.is_empty() {
        dst.resize(dst.len() + count, default);
    } else {
        dst.extend_from_slice(src);
    }
}

/// Rotation that takes body axes (x forward, z up) to face `forward`.
pub fn facing(forward: Vec3, up: Vec3) -> Quat {
    let x = forward.normalize_or(Vec3::X);
    let y = up
        .cross(x)
        .try_normalize()
        .unwrap_or_else(|| x.any_orthonormal_vector());
    Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y)))
}
