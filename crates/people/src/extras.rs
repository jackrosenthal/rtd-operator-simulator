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
        let front = self
            .hit(from + Vec3::X, from)
            .map_or(from.x + 0.1, |h| h.pos.x);
        from.with_x(front).with_y(0.0) - at(Bone::Chest).with_y(0.0)
    }

    /// How far the clothes over the belly reach beyond [`Self::bust`].
    pub fn belly(&self, sk: &Skeleton, bust: Vec3) -> f32 {
        let from = sk.rest[Bone::Chest as usize].with_y(0.0) + bust;
        let rays = (0..16).map(|i| {
            let (row, col) = ((i / 4) as f32, (i % 4) as f32);
            from + Vec3::new(0.0, 0.08 * col - 0.12, -0.30 - 0.08 * row)
        });
        rays.filter_map(|at| self.hit(at + Vec3::X * 0.5, at - Vec3::X * 0.3))
            .map(|h| h.pos.x - from.x)
            .fold(0.0, f32::max)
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

/// Distances from the neck's axis to its surface.
pub(crate) struct Neck {
    base: Vec3,
    axis: Vec3,
    scale: f32,
    around: Vec<f32>,
}

const AROUND: usize = 36;

/// What goes around a neck.
struct Wrap {
    material: MaterialId,
    tint: [u8; 3],
    /// Share of the neck's length from its base to the middle.
    middle: f32,
    /// Half of the height.
    half: f32,
    /// Bulge, and depth of the folds.
    out: f32,
    fold: f32,
    /// Extra bulge behind, where a hood lies.
    hood: f32,
}

impl Neck {
    pub fn new(shell: &Shell, sk: &Skeleton) -> Self {
        let at = |b: Bone| sk.rest[b as usize];
        let scale = lerp(1.0, sk.height / 1.7, 0.6);
        let base = at(Bone::Neck1);
        let axis = at(Bone::Head) - base;
        let around = (0..AROUND).map(|k| {
            let a = k as f32 / AROUND as f32 * TAU;
            let c = base + axis * 0.35;
            let d = Vec3::new(a.cos(), a.sin(), 0.0);
            let hit = shell.hit(c + d, c).map_or(0.06, |h| h.pos.distance(c));
            hit.clamp(0.056 * scale, 0.085 * scale)
        });
        Self {
            base,
            axis,
            scale,
            around: around.collect(),
        }
    }

    fn wrap(&self, mesh: &mut Mesh, w: &Wrap, seed: u32) {
        let Self {
            base, axis, scale, ..
        } = *self;
        let (rows, cols) = (10u32, AROUND as u32);
        let start = mesh.vertices.len() as u32;
        for i in 0..=rows {
            let v = i as f32 / rows as f32;
            // From inside the top, out and over, and in below.
            let (s, c) = (lerp(0.12, 0.98, v) * PI).sin_cos();
            for k in 0..=cols {
                let a = k as f32 / cols as f32 * TAU;
                let r = self.around[(k % cols) as usize];
                let fold = noise(Vec3::new(a.cos() * 2.0, a.sin() * 2.0, v * 5.0), seed)
                    + 0.6 * (v * 3.0 * TAU + a.sin() * 2.5).sin();
                let behind = smoothstep(0.15, 0.95, -a.cos()) * w.hood;
                let out = r + (0.004 + (w.out + behind + w.fold * fold) * s) * scale;
                let ahead = a.cos().max(0.0);
                let z = axis.z * w.middle + w.half * c * scale
                    - 0.5 * w.half * ahead * scale * (1.0 - 0.6 * c)
                    - 0.45 * behind * (1.0 - 0.5 * c);
                let lean = axis.x * w.middle;
                let p = base + Vec3::new(lean + out * a.cos() * 1.05, out * a.sin(), z);
                let up = smoothstep(0.75, 0.25, v) * 0.55 * (1.0 - smoothstep(0.0, 0.02, behind));
                mesh.push(
                    Vertex {
                        pos: p,
                        normal: Vec3::Z,
                        uv: Vec2::new(a * 0.16, v * 0.24),
                        color: [255; 4],
                        sky: 255,
                        joints: [Bone::Neck1 as u8, Bone::Chest as u8, Bone::Neck2 as u8, 0],
                        weights: quantize([1.0 - up, 0.8 - up, up * 0.8, 0.0]),
                    }
                    .tint(w.tint),
                );
            }
        }
        for i in 0..rows {
            for k in 0..cols {
                let q = start + i * (cols + 1) + k;
                mesh.quad(w.material, [q, q + cols + 1, q + cols + 2, q + 1]);
            }
        }
        mesh.smooth(start as usize);
    }

    /// Tucks hair which hangs below the top of a scarf or a collar.
    pub fn tuck(&self, hair: &mut Mesh) {
        let mid = self.base + self.axis * SCARF.0;
        for v in &mut hair.vertices {
            let d = Vec2::new(v.pos.x - mid.x, v.pos.y - mid.y);
            let a = d.y.atan2(d.x);
            let ahead = a.cos().max(0.0);
            let top = mid.z + SCARF.1 * self.scale * (0.85 - 0.2 * ahead);
            let k = ((a / TAU).rem_euclid(1.0) * AROUND as f32) as usize % AROUND;
            let tight = self.around[k] + 0.004;
            // The chin stays above and ahead.
            let t = smoothstep(top + 0.055, top - 0.005, v.pos.z)
                * (1.0 - smoothstep(0.40, 0.80, ahead));
            if d.length() > tight && t > 0.0 {
                let r = lerp(d.length(), tight, t);
                let q = d * (r / d.length());
                v.pos.x = mid.x + q.x;
                v.pos.y = mid.y + q.y;
                // Ends below the scarf go inside the coat.
                v.pos.z = v.pos.z.max(top - 0.07);
            }
        }
    }
}

/// Middle and half height of a scarf.
const SCARF: (f32, f32) = (0.42, 0.052);

/// The stand-up collar of a coat, with a hood behind for some.
pub(crate) fn collar(mesh: &mut Mesh, neck: &Neck, material: MaterialId, hood: bool, seed: u32) {
    neck.wrap(
        mesh,
        &Wrap {
            material,
            tint: [236; 3],
            middle: SCARF.0 - 0.06,
            half: 0.046,
            out: 0.021,
            fold: 0.0012,
            hood: if hood { 0.058 } else { 0.0 },
        },
        seed,
    );
}

/// Zips a coat, and fills the front with `patch` where the clothes below
/// show.
pub(crate) fn zip(
    mesh: &mut Mesh,
    body: &Mesh,
    neck: &Neck,
    m: &Materials,
    material: MaterialId,
    patch: MaterialId,
) {
    const STEP: f32 = 0.03;
    const REACH: usize = 13;
    let Neck { base, .. } = *neck;
    let (mut coat, mut front) = (Vec::new(), Vec::new());
    for (id, t) in body.corners_by_material() {
        let close = t.iter().any(|v| v.pos.y.abs() < 0.2 && v.pos.x > base.x);
        if close {
            front.push(t);
            if id == material {
                coat.push(t);
            }
        }
    }
    let (coat, front) = (Shell(coat), Shell(front));
    let outside = |y: f32, z: f32| {
        let to = Vec3::new(base.x, y, z);
        let of = |s: &Shell| s.hit(to + Vec3::X, to).map(|h| h.pos.x);
        of(&coat).is_some_and(|x| Some(x) == of(&front))
    };
    // Where the cloth begins on both sides of the middle, row by row.
    let mut rows: Vec<(f32, [f32; 2])> = Vec::new();
    let mut open = 0;
    for k in 0..24 {
        let z = base.z + 0.02 - k as f32 * STEP;
        let edge = |side: f32| {
            (0..REACH)
                .map(|n| n as f32 * 0.012)
                .find(|y| outside(side * y, z))
        };
        let row = [edge(-1.0), edge(1.0)];
        if k >= 5 && row.contains(&None) {
            break;
        }
        if row != [Some(0.0); 2] {
            open = k + 1;
        }
        // Collars and hoods lie loose near the neck.
        let least = if k < 5 { 0.085 } else { 0.0 };
        rows.push((z, row.map(|e| e.unwrap_or(0.0).max(least))));
    }
    let Some(&(bottom, _)) = rows.last() else {
        return;
    };
    let top = rows[0].0;
    if open > 1 {
        let last = open.min(rows.len() - 1);
        let size = Vec2::new(0.5, (top - rows[last].0) / 0.26);
        front.lay(mesh, patch, [250; 3], (last, 10), 0.012, size, |v, u| {
            let (z, [l, r]) = rows[((v * last as f32).round() as usize).min(last)];
            let p = Vec3::new(base.x, lerp(-l - 0.012, r + 0.012, u), z);
            (p + Vec3::X, p)
        });
    }
    front.lay(
        mesh,
        m.plastic,
        [26; 3],
        (20, 1),
        if open > 1 { 0.018 } else { 0.004 },
        Vec2::new(0.1, 2.0),
        |v, u| {
            let p = Vec3::new(base.x, (u - 0.5) * 0.008, lerp(top - 0.03, bottom, v));
            (p + Vec3::X, p)
        },
    );
}

/// A knitted scarf around the neck, with an end on the chest.
pub(crate) fn scarf(
    mesh: &mut Mesh,
    shell: &Shell,
    neck: &Neck,
    m: &Materials,
    sk: &Skeleton,
    seed: u32,
) {
    const COLORS: [[u8; 3]; 8] = [
        [118, 40, 44],
        [44, 48, 56],
        [120, 122, 126],
        [196, 190, 176],
        [52, 74, 104],
        [70, 88, 66],
        [150, 112, 62],
        [96, 70, 100],
    ];
    let knit = m.fabric(Fabric::Knit);
    let tint = COLORS[(seed / 7) as usize % COLORS.len()];
    neck.wrap(
        mesh,
        &Wrap {
            material: knit,
            tint,
            middle: SCARF.0,
            half: SCARF.1,
            out: 0.036,
            fold: 0.0045,
            hood: 0.0,
        },
        seed,
    );
    let Neck { base, scale, .. } = *neck;
    let side = if seed.is_multiple_of(2) { 1.0 } else { -1.0 };
    let long = lerp(0.20, 0.34, (seed % 97) as f32 / 97.0) * scale;
    let top = base.z + 0.010;
    shell.lay(
        mesh,
        knit,
        tint.map(|c| (f32::from(c) * 0.93) as u8),
        (10, 4),
        0.017,
        Vec2::new(0.2, 0.7),
        |v, u| {
            let y = side * (0.028 + 0.02 * v) + (u - 0.5) * lerp(0.085, 0.105, v) * scale;
            let p = Vec3::new(sk.rest[Bone::Neck1 as usize].x, y, top - long * v);
            (p + Vec3::X, p)
        },
    );
}

/// An operator's gold name badge.
pub(crate) fn badge(mesh: &mut Mesh, shell: &Shell, m: &Materials, sk: &Skeleton) {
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
