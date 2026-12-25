//! Cars that nobody drives: one mesh each, down to a hull of a few dozen
//! triangles.

use glam::{Affine3A, Vec3};
use rtd_render::MeshData;

use super::styles::Variant;
use super::{SIZES, Shape, art, mesh, wheel};
use crate::build::Builder;
use crate::palette::Mat;

/// A hull takes over below this share of the viewport's height, and one without
/// wheels below the second.
const HULLS: [f32; 2] = [0.014, 0.005];

/// Levels of a whole car, finest first, and the size at which each starts.
pub fn levels(v: &Variant, shape: &Shape) -> (Vec<MeshData>, [f32; 4]) {
    let mut near = shape.body[1].clone();
    for w in &shape.wheels {
        let mut b = Builder::new(0.32);
        wheel::wheel(&mut b, w.at.z, v.tire(w), v.rim(w));
        let at = Affine3A::from_translation(w.at) * art::turned(w.left);
        near.append(&mesh::reduce(b.mesh, 0.006), at);
    }
    let far = hull(v, shape, &[0.015, 0.14, 0.3, 0.46, 0.66, 0.86, 0.985], true);
    let tiny = hull(v, shape, &[0.015, 0.16, 0.36, 0.8, 0.985], false);
    (
        vec![near, shape.body[2].clone(), far, tiny],
        [SIZES[1], HULLS[0], HULLS[1], SIZES[3]],
    )
}

/// Height of the roof, and half of the width below the windows, where a plane
/// across the car cuts `m`.
fn slice(m: &MeshData, x: f32) -> (f32, f32) {
    let (mut high, mut half) = (0.0f32, 0.0f32);
    for t in m.indices.as_chunks::<3>().0 {
        for k in 0..3 {
            let [a, b] = [t[k], t[(k + 1) % 3]].map(|i| m.positions[i as usize]);
            if (a.x - x) * (b.x - x) <= 0.0 && (a.x - b.x).abs() > 1e-5 {
                let p = a.lerp(b, (x - a.x) / (b.x - a.x));
                high = high.max(p.z);
                if (0.5..0.85).contains(&p.z) {
                    half = half.max(p.y.abs());
                }
            }
        }
    }
    (high, half)
}

/// A body through slices at `cuts`, as shares of the length from the front.
fn hull(v: &Variant, shape: &Shape, cuts: &[f32], wheels: bool) -> MeshData {
    const SILL: f32 = 0.26;
    const BELT: f32 = 0.98;
    const DARK: u32 = 0x14181a;
    let mut b = Builder::new(0.1);
    // Counterclockwise from outside, whatever the order of the corners.
    let face = |b: &mut Builder, p: [Vec3; 4]| {
        let n = (p[2] - p[0]).cross(p[3] - p[1]);
        let middle = (p[0] + p[1] + p[2] + p[3]) / 4.0;
        let inside = Vec3::new(-v.length / 2.0, 0.0, 0.7);
        if n.length() < 0.02 {
            return;
        }
        let out = n.dot(middle - inside) > 0.0;
        b.quad(if out { p } else { [p[3], p[2], p[1], p[0]] });
    };
    let rows: Vec<[Vec3; 6]> = cuts
        .iter()
        .map(|s| {
            let x = -s * v.length;
            let (roof, half) = slice(&shape.body[3], x);
            let belt = roof.min(BELT);
            let top = half - 0.3 * (roof - belt);
            let at = |y, z| Vec3::new(x, y, z);
            [
                at(-half, SILL),
                at(-half, belt),
                at(-top, roof),
                at(top, roof),
                at(half, belt),
                at(half, SILL),
            ]
        })
        .collect();
    for r in rows.windows(2) {
        let (front, back) = (&r[0], &r[1]);
        let cabin = |q: &[Vec3; 6]| q[2].z - q[1].z > 0.3;
        for k in if wheels { 0..5 } else { 1..4 } {
            let glass = match k {
                1 | 3 => cabin(front) || cabin(back),
                2 => (front[2].z - back[2].z).abs() > 0.25,
                _ => false,
            };
            if glass {
                b.set(Mat::Satin, DARK);
            } else {
                b.set(Mat::Gloss, 0xffffff);
            }
            face(&mut b, [front[k], front[k + 1], back[k + 1], back[k]]);
        }
    }
    b.set(Mat::Gloss, 0xffffff);
    let (front, back) = (&rows[0], &rows[rows.len() - 1]);
    for q in [front, back] {
        face(&mut b, [q[0], q[5], q[4], q[1]]);
    }
    if !wheels {
        for k in [0, 4] {
            face(&mut b, [front[k], front[k + 1], back[k + 1], back[k]]);
        }
        return b.mesh;
    }
    b.set(Mat::Satin, 0x1b1c1e);
    for w in &shape.wheels {
        let (r, y) = (w.at.z, slice(&shape.body[3], w.at.x).1 + 0.01);
        let at = |x: f32, z: f32| Vec3::new(w.at.x + x, y.copysign(w.at.y), z);
        let p = [
            at(-r, 0.02),
            at(r, 0.02),
            at(r * 0.8, r * 1.8),
            at(-r * 0.8, r * 1.8),
        ];
        face(&mut b, p);
    }
    b.mesh
}
