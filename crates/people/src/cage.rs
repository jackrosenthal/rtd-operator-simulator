//! The surface that garments grow from: MakeHuman's clothing cage,
//! subdivided once at load, with coordinates that say where on the body each
//! vertex lies.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use rustc_hash::FxHashMap;

use crate::bones::{BONES, Bone, Side};
use crate::data::{Data, Part};

/// Where a vertex lies on the body, whatever the body's shape.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Coord {
    /// 0 at the shoulder, 1 at the elbow, 2 at the wrist; -1 off the arms.
    pub arm: f32,
    /// 0 at the hip, 1 at the knee, 2 at the ankle; -1 off the legs.
    pub leg: f32,
    /// 0 at the hip joints, 1 at the base of the neck.
    pub torso: f32,
    /// Radians around the limb or the torso, 0 in front, growing toward the
    /// left.
    pub around: f32,
    /// +1 on the left limbs, -1 on the right, 0 on the torso.
    pub side: f32,
    /// Position on the unshaped body, for noise and trims.
    pub base: Vec3,
}

pub(crate) struct Cage {
    source: Vec<u16>,
    /// Compressed rows of the subdivision stencil.
    rows: Vec<u32>,
    entries: Vec<(u16, f32)>,
    pub weights: Vec<[(u8, f32); 4]>,
    pub coords: Vec<Coord>,
    /// Vertex and texture coordinates; one texture repeat per unit.
    pub corners: Vec<(u32, Vec2)>,
    pub triangles: Vec<[u32; 3]>,
    neighbor_rows: Vec<u32>,
    neighbors: Vec<u32>,
}

type Stencil = Vec<(u16, f32)>;

fn add(row: &mut Stencil, other: &Stencil, k: f32) {
    for &(i, w) in other {
        match row.iter_mut().find(|e| e.0 == i) {
            Some(e) => e.1 += w * k,
            None => row.push((i, w * k)),
        }
    }
}

/// One Catmull-Clark step over stencils.
fn subdivide(verts: &[Stencil], quads: &[[u32; 4]]) -> (Vec<Stencil>, Vec<[u32; 4]>) {
    let mut out = vec![Stencil::new(); verts.len()];
    let mut edges = FxHashMap::<(u32, u32), Vec<u32>>::default();
    for (f, q) in quads.iter().enumerate() {
        for k in 0..4 {
            let (a, b) = (q[k], q[(k + 1) % 4]);
            edges
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push(f as u32);
        }
    }
    let faces: Vec<Stencil> = quads
        .iter()
        .map(|q| {
            let mut s = Stencil::new();
            for &v in q {
                add(&mut s, &verts[v as usize], 0.25);
            }
            s
        })
        .collect();
    let mut valence = vec![0u32; verts.len()];
    let mut rim = vec![Vec::new(); verts.len()];
    let mut around = vec![Vec::new(); verts.len()];
    for (f, q) in quads.iter().enumerate() {
        for &v in q {
            around[v as usize].push(f);
        }
    }
    let first_face = verts.len() as u32;
    out.extend(faces.iter().cloned());
    let mut edge_ids = FxHashMap::default();
    let mut keys: Vec<_> = edges.keys().copied().collect();
    keys.sort_unstable();
    for (a, b) in keys {
        let fs = &edges[&(a, b)];
        let mut s = Stencil::new();
        let k = if fs.len() == 2 { 0.25 } else { 0.5 };
        add(&mut s, &verts[a as usize], k);
        add(&mut s, &verts[b as usize], k);
        if fs.len() == 2 {
            for &f in fs {
                add(&mut s, &faces[f as usize], 0.25);
            }
        } else {
            rim[a as usize].push(b);
            rim[b as usize].push(a);
        }
        edge_ids.insert((a, b), out.len() as u32);
        out.push(s);
        valence[a as usize] += 1;
        valence[b as usize] += 1;
    }
    for v in 0..verts.len() {
        let mut s = Stencil::new();
        if rim[v].len() == 2 {
            add(&mut s, &verts[v], 0.75);
            for &r in &rim[v] {
                add(&mut s, &verts[r as usize], 0.125);
            }
        } else {
            // v (n-3)/n + 2 (edge midpoints)/n + (face points)/n, where the
            // midpoints expand to v and the faces' corners.
            let n = valence[v] as f32;
            add(&mut s, &verts[v], (n - 3.0) / n);
            for &f in &around[v] {
                add(&mut s, &faces[f], 1.0 / (n * n));
                let q = quads[f];
                let k = q.iter().position(|&x| x as usize == v).unwrap();
                for side in [q[(k + 1) % 4], q[(k + 3) % 4]] {
                    add(&mut s, &verts[side as usize], 0.5 / (n * n));
                }
            }
            add(&mut s, &verts[v], 1.0 / n);
        }
        out[v] = s;
    }
    let mut fine = Vec::with_capacity(quads.len() * 4);
    for (f, q) in quads.iter().enumerate() {
        let e: [u32; 4] = std::array::from_fn(|k| {
            let (a, b) = (q[k], q[(k + 1) % 4]);
            edge_ids[&(a.min(b), a.max(b))]
        });
        for k in 0..4 {
            fine.push([q[k], e[k], first_face + f as u32, e[(k + 3) % 4]]);
        }
    }
    (out, fine)
}

/// Fraction along `a`-`b`-`c`, and the point's offset from the nearer bone.
pub(crate) fn along(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (f32, Vec3) {
    let on = |a: Vec3, b: Vec3| (p - a).dot(b - a) / (b - a).length_squared();
    let (upper, lower) = (on(a, b), on(b, c));
    if upper < 1.0 && lower < 0.5 && (upper < 0.8 || lower <= 0.0) {
        (upper, p - a.lerp(b, upper))
    } else {
        (1.0 + lower.max(0.0), p - b.lerp(c, lower.max(0.0)))
    }
}

/// Sums of weights on the left arm, right arm, left leg, and right leg.
pub(crate) fn limbs(w: &[f32; BONES]) -> [f32; 4] {
    let sum = |a: Bone, b: Bone| w[a as usize..=b as usize].iter().sum::<f32>();
    [
        sum(Bone::UpperArmTwistL, Bone::Pinky3L),
        sum(Bone::UpperArmTwistR, Bone::Pinky3R),
        sum(Bone::ThighL, Bone::ToesL),
        sum(Bone::ThighR, Bone::ToesR),
    ]
}

/// Coordinates of a point of the unshaped body.
pub(crate) fn coord(joints: &[Vec3], p: Vec3, w: &[f32; BONES]) -> Coord {
    let at = |b: Bone| joints[b as usize];
    let hips = at(Bone::ThighL).z;
    let mut c = Coord {
        arm: -1.0,
        leg: -1.0,
        torso: (p.z - hips) / (at(Bone::Neck1).z - hips),
        around: p.y.atan2(p.x - 0.03),
        side: 0.0,
        base: p,
    };
    let sums = limbs(w);
    for (k, side) in Side::BOTH.into_iter().enumerate() {
        let get = |b: Bone| at(side.of(b));
        if sums[k] > 0.02 {
            let (t, r) = along(
                p,
                get(Bone::UpperArmL),
                get(Bone::ForearmL),
                get(Bone::HandL),
            );
            c.arm = t.max(-0.9);
            if sums[k] > 0.5 {
                // Up and out along the arm.
                c.around = r.x.atan2(r.z * 0.7 + r.y * side.sign() * 0.7);
                c.side = side.sign();
            }
        }
        if sums[k + 2] > 0.02 {
            let (t, r) = along(p, get(Bone::ThighL), get(Bone::CalfL), get(Bone::FootL));
            c.leg = t.max(-0.9);
            if sums[k + 2] > 0.5 && p.z < hips {
                c.around = (r.y * side.sign()).atan2(r.x);
                c.side = side.sign();
            }
        }
    }
    c
}

impl Cage {
    pub fn new(data: &Data, part: &Part, levels: u32) -> Self {
        // Weld the corners, which only differ in MakeHuman's UVs.
        let mut ids = FxHashMap::default();
        let mut source = Vec::new();
        let mut quads: Vec<[u32; 4]> = part
            .quads
            .iter()
            .map(|q| {
                q.map(|c| {
                    let v = part.vertex[c as usize];
                    *ids.entry(v).or_insert_with(|| {
                        source.push(v);
                        source.len() as u32 - 1
                    })
                })
            })
            .collect();
        let mut verts: Vec<Stencil> = (0..source.len()).map(|i| vec![(i as u16, 1.0)]).collect();
        for _ in 0..levels {
            (verts, quads) = subdivide(&verts, &quads);
        }

        let mut rows = vec![0];
        let mut entries = Vec::new();
        for s in &verts {
            entries.extend_from_slice(s);
            rows.push(entries.len() as u32);
        }
        let joints = &data.points[data.vertices..];
        let mut weights = Vec::with_capacity(verts.len());
        let mut coords = Vec::with_capacity(verts.len());
        for s in &verts {
            let mut p = Vec3::ZERO;
            let mut w = [0.0f32; BONES];
            for &(i, k) in s {
                let v = source[i as usize] as usize;
                p += data.points[v] * k;
                for j in 0..4 {
                    w[data.joints[v][j] as usize] += data.weights[v][j] as f32 / 255.0 * k;
                }
            }
            weights.push(strongest(&w));
            coords.push(coord(joints, p, &w));
        }

        let mut triangles = Vec::with_capacity(quads.len() * 2);
        let mut corners = Vec::new();
        let mut ids = FxHashMap::default();
        for q in &quads {
            let c = q.map(|v| coords[v as usize]);
            let limb = c.iter().filter(|c| c.side != 0.0).count() >= 2;
            let leg = c.iter().filter(|c| c.leg > c.arm).count() >= 2;
            // Unwrap around the back of each limb.
            let turn =
                c.iter().any(|c| c.around > PI / 2.0) && c.iter().any(|c| c.around < -PI / 2.0);
            let kind = limb as u8 + (limb && leg) as u8;
            let k: [u32; 4] = std::array::from_fn(|i| {
                let mut a = c[i].around / TAU;
                if turn && a < 0.0 {
                    a += 1.0;
                }
                let uv = match kind {
                    0 => Vec2::new(a * 2.0, c[i].torso * 1.1),
                    1 => Vec2::new(a, -c[i].arm * 0.7),
                    _ => Vec2::new(a, -c[i].leg * 0.85),
                };
                let key = (q[i], kind, turn && c[i].around < 0.0);
                *ids.entry(key).or_insert_with(|| {
                    corners.push((q[i], uv));
                    corners.len() as u32 - 1
                })
            });
            triangles.push([k[0], k[1], k[2]]);
            triangles.push([k[0], k[2], k[3]]);
        }

        let mut near = vec![Vec::new(); verts.len()];
        for q in &quads {
            for k in 0..4 {
                let (a, b) = (q[k], q[(k + 1) % 4]);
                near[a as usize].push(b);
                near[b as usize].push(a);
            }
        }
        let mut neighbor_rows = vec![0];
        let mut neighbors = Vec::new();
        for n in &mut near {
            n.sort_unstable();
            n.dedup();
            neighbors.extend_from_slice(n);
            neighbor_rows.push(neighbors.len() as u32);
        }
        Self {
            source,
            rows,
            entries,
            weights,
            coords,
            corners,
            triangles,
            neighbor_rows,
            neighbors,
        }
    }

    /// The subdivided surface on a shaped body.
    pub fn drape(&self, points: &[Vec3]) -> Vec<Vec3> {
        self.rows
            .windows(2)
            .map(|r| {
                self.entries[r[0] as usize..r[1] as usize]
                    .iter()
                    .map(|&(i, k)| points[self.source[i as usize] as usize] * k)
                    .sum()
            })
            .collect()
    }

    pub fn neighbors(&self, v: usize) -> &[u32] {
        &self.neighbors[self.neighbor_rows[v] as usize..self.neighbor_rows[v + 1] as usize]
    }

    /// Smooths without shrinking the limbs.
    pub fn relax(&self, p: &mut Vec<Vec3>, rounds: u32) {
        for step in 0..rounds * 2 {
            let k = if step % 2 == 0 { 0.6 } else { -0.61 };
            *p = (0..p.len())
                .map(|v| {
                    let n = self.neighbors(v);
                    let mean = n.iter().map(|&i| p[i as usize]).sum::<Vec3>() / n.len() as f32;
                    p[v] + (mean - p[v]) * k
                })
                .collect();
        }
    }

    pub fn normals(&self, p: &[Vec3]) -> Vec<Vec3> {
        let mut n = vec![Vec3::ZERO; p.len()];
        for t in &self.triangles {
            let [a, b, c] = t.map(|k| self.corners[k as usize].0 as usize);
            let d = (p[b] - p[a]).cross(p[c] - p[a]);
            n[a] += d;
            n[b] += d;
            n[c] += d;
        }
        n.into_iter().map(|n| n.normalize_or(Vec3::Z)).collect()
    }
}

pub(crate) fn strongest(w: &[f32; BONES]) -> [(u8, f32); 4] {
    let mut top = [(0u8, 0.0f32); 4];
    for (b, &x) in w.iter().enumerate() {
        if x > top[3].1 {
            top[3] = (b as u8, x);
            top.sort_by(|a, b| b.1.total_cmp(&a.1));
        }
    }
    let sum: f32 = top.iter().map(|t| t.1).sum();
    top.map(|(b, x)| (b, x / sum.max(1e-6)))
}
