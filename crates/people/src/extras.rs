//! Things worn over the clothes of photographed people, laid on by casting
//! rays at the body.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use rtd_render::MaterialId;

use crate::bones::{Bone, Side, Skeleton};
use crate::materials::{Fabric, Materials, slot};
use crate::mesh::{Mesh, Vertex, quantize};
use crate::noise::{lerp, noise, smoothstep};

/// The outside of a clothed body, arms held out.
pub(crate) struct Shell(Vec<[Vertex; 3]>);

impl Shell {
    pub fn new(body: &Mesh) -> Self {
        Self(body.corners_all())
    }

    /// First point which a ray meets.
    fn hit(&self, from: Vec3, to: Vec3) -> Option<Vertex> {
        let d = to - from;
        let mut best = (1.0, None);
        for t in &self.0 {
            let (a, e1, e2) = (t[0].pos, t[1].pos - t[0].pos, t[2].pos - t[0].pos);
            let p = d.cross(e2);
            let det = e1.dot(p);
            if det.abs() < 1e-10 {
                continue;
            }
            let s = from - a;
            let u = s.dot(p) / det;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = s.cross(e1);
            let v = d.dot(q) / det;
            let k = e2.dot(q) / det;
            if v >= 0.0 && u + v <= 1.0 && k > 0.0 && k < best.0 {
                best = (k, Some((t, u, v)));
            }
        }
        let (t, u, v) = best.1?;
        let w = [1.0 - u - v, u, v];
        let top = (0..3).max_by(|&i, &j| w[i].total_cmp(&w[j])).unwrap();
        let normal: Vec3 = t.iter().zip(w).map(|(p, w)| p.normal * w).sum();
        Some(Vertex {
            pos: from + d * best.0,
            normal: normal.normalize_or(Vec3::X),
            ..t[top]
        })
    }

    /// From the chest's joint to the front of the body, below a shoulder.
    pub fn bust(&self, sk: &Skeleton) -> Vec3 {
        let at = |b: Bone| sk.rest[b as usize];
        let from = Vec3::new(at(Bone::Chest).x, 0.07, at(Bone::UpperArmL).z - 0.03);
        let front = self.hit(from + Vec3::X, from).map_or(from.x + 0.1, |h| h.pos.x);
        from.with_x(front).with_y(0.0) - at(Bone::Chest).with_y(0.0)
    }

    /// Lays a grid of points on the body.  `ray` gives a start and an end by
    /// row and column, from 0 to 1.
    #[allow(clippy::too_many_arguments)]
    fn lay(
        &self,
        mesh: &mut Mesh,
        material: MaterialId,
        tint: [u8; 3],
        (rows, cols): (usize, usize),
        lift: f32,
        scale: Vec2,
        ray: impl Fn(f32, f32) -> (Vec3, Vec3),
    ) {
        let start = mesh.vertices.len();
        let mut last: Option<Vertex> = None;
        for i in 0..=rows {
            for k in 0..=cols {
                let (u, v) = (k as f32 / cols as f32, i as f32 / rows as f32);
                let (from, to) = ray(v, u);
                let Some(hit) = self.hit(from, to).or(last) else {
                    return;
                };
                last = Some(hit);
                let edge = if k == 0 || k == cols { 0.55 } else { 1.0 };
                mesh.push(
                    Vertex {
                        pos: hit.pos + (from - to).normalize() * lift * edge,
                        uv: Vec2::new(u, v) * scale,
                        color: [255; 4],
                        sky: 255,
                        ..hit
                    }
                    .tint(tint),
                );
            }
        }
        let n = cols as u32 + 1;
        for i in 0..rows as u32 {
            for k in 0..cols as u32 {
                let q = start as u32 + i * n + k;
                mesh.quad(material, [q, q + n, q + n + 1, q + 1]);
            }
        }
        mesh.smooth(start);
    }
}

/// A backpack, with straps over the shoulders.
pub(crate) fn backpack(shell: &Shell, m: &Materials, sk: &Skeleton, seed: u32) -> Mesh {
    let mut mesh = Mesh::default();
    let nylon = m.cloth(slot::ACCENT, Fabric::Nylon);
    let at = |b: Bone| sk.rest[b as usize];
    let scale = lerp(1.0, sk.height / 1.7, 0.7);
    let shoulder = at(Bone::UpperArmL).z;
    let half = Vec3::new(0.072, 0.145, 0.215) * scale;
    let mid = shoulder - 0.05 * scale - half.z * 0.80;
    let mut deep = at(Bone::Chest).x;
    for k in 0..12 {
        let y = ((k % 3) as f32 - 1.0) * 0.07 * scale;
        let z = mid + ((k / 3) as f32 - 1.0) * 0.08 * scale;
        let from = Vec3::new(-1.0, y, z);
        if let Some(h) = shell.hit(from, from + Vec3::X * 2.0) {
            deep = deep.min(h.pos.x);
        }
    }
    let center = Vec3::new(deep - half.x * 0.86, 0.0, mid);
    for side in Side::BOTH {
        let y = side.sign() * 0.098 * scale;
        let hub = Vec3::new(at(Bone::Neck1).x, y, shoulder - 0.085 * scale);
        let low = 0.24 * scale;
        shell.lay(
            &mut mesh,
            nylon,
            [205; 3],
            (18, 2),
            0.009,
            Vec2::new(0.2, 1.4),
            |v, u| {
                let across = Vec3::Y * (u - 0.5) * 0.052 * scale;
                // Up the chest, over the shoulder, and down to the pack.
                let d = if v < 0.4 {
                    let start = hub + across - Vec3::Z * low * (1.0 - v / 0.4);
                    let start = start + Vec3::Y * side.sign() * 0.03 * (1.0 - v / 0.4);
                    return (start + Vec3::X, start);
                } else {
                    let a = (v - 0.4) / 0.6 * PI * 0.92;
                    Vec3::new(a.cos(), 0.0, a.sin())
                };
                (hub + across + d, hub + across)
            },
        );
    }
    crate::props::pack(&mut mesh, nylon, m, center, half, seed, Some(Bone::Chest));
    mesh
}

/// A knitted scarf around the neck, with an end on the chest.
pub(crate) fn scarf(mesh: &mut Mesh, shell: &Shell, m: &Materials, sk: &Skeleton, seed: u32) {
    let knit = m.cloth(slot::ACCENT, Fabric::Knit);
    let at = |b: Bone| sk.rest[b as usize];
    let scale = lerp(1.0, sk.height / 1.7, 0.6);
    let base = at(Bone::Neck1);
    let axis = at(Bone::Head) - base;
    let (rows, cols) = (10u32, 36u32);
    let around: Vec<f32> = (0..cols)
        .map(|k| {
            let a = k as f32 / cols as f32 * TAU;
            let c = base + axis * 0.35;
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            let hit = shell.hit(c + d, c).map_or(0.06, |h| h.pos.distance(c));
            hit.clamp(0.056 * scale, 0.085 * scale)
        })
        .collect();
    let start = mesh.vertices.len() as u32;
    for i in 0..=rows {
        let v = i as f32 / rows as f32;
        // From inside the top, out and over, and in below.
        let (s, c) = (lerp(0.12, 0.98, v) * PI).sin_cos();
        for k in 0..=cols {
            let a = k as f32 / cols as f32 * TAU;
            let r = around[(k % cols) as usize];
            let fold = noise(Vec3::new(a.cos() * 2.0, a.sin() * 2.0, v * 5.0), seed)
                + 0.6 * (v * 3.0 * TAU + a.sin() * 2.5).sin();
            let out = r + (0.004 + 0.036 * s + 0.0045 * fold * s) * scale;
            let ahead = a.cos().max(0.0);
            let z = axis.z * 0.42 + 0.052 * c * scale - 0.026 * ahead * scale * (1.0 - 0.6 * c);
            let p = base + Vec3::new(axis.x * 0.42 + out * a.cos() * 1.05, out * a.sin(), z);
            let up = smoothstep(0.75, 0.25, v) * 0.55;
            mesh.push(Vertex {
                pos: p,
                normal: Vec3::Z,
                uv: Vec2::new(a * 0.16, v * 0.24),
                color: [255; 4],
                sky: 255,
                joints: [Bone::Neck1 as u8, Bone::Chest as u8, Bone::Neck2 as u8, 0],
                weights: quantize([1.0 - up, 0.8 - up, up * 0.8, 0.0]),
            });
        }
    }
    for i in 0..rows {
        for k in 0..cols {
            let q = start + i * (cols + 1) + k;
            mesh.quad(knit, [q, q + cols + 1, q + cols + 2, q + 1]);
        }
    }
    mesh.smooth(start as usize);
    let side = if seed.is_multiple_of(2) { 1.0 } else { -1.0 };
    let long = lerp(0.20, 0.34, (seed % 97) as f32 / 97.0) * scale;
    let top = base.z + 0.010;
    shell.lay(
        mesh,
        knit,
        [238; 3],
        (10, 4),
        0.017,
        Vec2::new(0.2, 0.7),
        |v, u| {
            let y = side * (0.028 + 0.02 * v) + (u - 0.5) * lerp(0.085, 0.105, v) * scale;
            let p = Vec3::new(base.x, y, top - long * v);
            (p + Vec3::X, p)
        },
    );
}

/// An operator's patches at the shoulders, and name plate.
pub(crate) fn insignia(mesh: &mut Mesh, shell: &Shell, m: &Materials, sk: &Skeleton) {
    for side in Side::BOTH {
        let at = |b: Bone| sk.rest[side.of(b) as usize];
        let (a, b) = (at(Bone::UpperArmL), at(Bone::ForearmL));
        let along = (b - a).normalize();
        let out = (Vec3::Y * side.sign() + Vec3::Z * 0.9)
            .reject_from(along)
            .normalize();
        let across = along.cross(out);
        let center = a + along * a.distance(b) * 0.34;
        for (color, lift, half, shift) in [
            ([238, 238, 236], 0.0025, [0.034, 0.030], 0.0),
            ([0, 70, 140], 0.0050, [0.029, 0.013], -0.011),
            ([200, 32, 42], 0.0050, [0.029, 0.009], 0.014),
        ] {
            shell.lay(mesh, m.paper, color, (3, 4), lift, Vec2::ONE, |v, u| {
                let p = center
                    + along * (shift + (v - 0.5) * 2.0 * half[1])
                    + across * (0.5 - u) * 2.0 * half[0];
                (p + out * 0.3, p)
            });
        }
    }
    let chest = sk.rest[Bone::Chest as usize];
    let plate = Vec3::new(chest.x, -0.085, sk.rest[Bone::UpperArmL as usize].z - 0.125);
    shell.lay(
        mesh,
        m.metal,
        [205, 176, 104],
        (1, 4),
        0.004,
        Vec2::ONE,
        |v, u| {
            let p = plate + Vec3::new(0.0, (u - 0.5) * 0.058, (0.5 - v) * 0.014);
            (p + Vec3::X, p)
        },
    );
}
