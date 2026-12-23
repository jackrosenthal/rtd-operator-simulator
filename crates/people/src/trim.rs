//! Collars, closures, pockets, and other trims, laid on a draped garment.

use std::cell::RefCell;
use std::f32::consts::TAU;

use glam::{Vec2, Vec3};
use rtd_render::MaterialId;

use crate::bones::{Bone, Skeleton};
use crate::cage::{Cage, Coord};
use crate::cloth::{Cut, Draped};
use crate::fit::{Fit, Loft};
use crate::materials::Materials;
use crate::mesh::{Mesh, Vertex, quantize};
use crate::noise::{bump, lerp, smoothstep};

pub(crate) struct Trim<'a> {
    pub cage: &'a Cage,
    pub garment: Draped,
    pub sk: &'a Skeleton,
    pub m: &'a Materials,
    /// Layers below the next patch, as `Draped::sewn`.
    pub layers: RefCell<Vec<Layer>>,
}

pub(crate) type Layer = (MaterialId, Vec<(usize, [u32; 3])>);

/// A rectangle on the front of the trunk, or on the back.
pub(crate) fn rect(c: &Coord, front: bool, y: [f32; 2], z: [f32; 2]) -> f32 {
    let b = c.base;
    let facing = if front { b.x - 0.025 } else { -0.005 - b.x };
    let limb = if c.arm > 0.05 { -1.0 } else { 1.0 };
    (b.y - y[0])
        .min(y[1] - b.y)
        .min(b.z - z[0])
        .min(z[1] - b.z)
        .min(facing)
        .min(limb)
}

/// Point of the neckline at azimuth `a` from the front, which passes the
/// front at height `front` and the back at `back`.
fn neckline(a: f32, front: f32, back: f32) -> Vec3 {
    let z = lerp(front, back, 0.5 - 0.5 * a.cos());
    let k = smoothstep(0.60, 0.52, z);
    let (x, r, y) = (
        lerp(0.021, 0.020, k),
        lerp(0.052, 0.074, k),
        lerp(0.056, 0.070, k),
    );
    Vec3::new(x + r * a.cos(), y * a.sin(), z)
}

fn follow(p: Vec3) -> ([u8; 4], [u8; 4]) {
    let up = 0.45 * smoothstep(0.55, 0.66, p.z);
    (
        [Bone::Chest as u8, Bone::Neck1 as u8, 0, 0],
        quantize([1.0 - up, up, 0.0, 0.0]),
    )
}

/// Linear between evenly spaced stops.
fn along<const N: usize>(v: f32, stops: [f32; N]) -> f32 {
    let x = v.clamp(0.0, 1.0) * (N - 1) as f32;
    let i = (x as usize).min(N - 2);
    lerp(stops[i], stops[i + 1], x - i as f32)
}

impl Trim<'_> {
    /// A layer over the garment wherever `region` is positive.
    pub fn patch(
        &self,
        mesh: &mut Mesh,
        material: MaterialId,
        tint: [u8; 3],
        lift: f32,
        region: impl Fn(&Coord) -> f32,
    ) {
        let g = &self.garment;
        // The cloth below goes, or simplification would poke it through.
        let mut layers = self.layers.borrow_mut();
        // Prints and bands would show the cloth poking through.
        let flat = [self.m.band, self.m.paper].contains(&material);
        let depth = |v: u32| region(&self.cage.coords[v as usize]);
        for (below, sewn) in layers.iter() {
            for (at, v) in sewn {
                let d = v.map(depth);
                if d.iter().all(|&d| d > 0.003) {
                    mesh.erase(*below, *at);
                } else if flat && d.iter().any(|&d| d > -0.006) {
                    mesh.lock(*below, *at);
                }
            }
        }
        let edge: Vec<bool> = (0..self.cage.coords.len() as u32)
            .map(|v| depth(v) < 0.010)
            .collect();
        let first = mesh.vertices.len();
        let mut raised = Draped {
            sewn: Vec::new(),
            material,
            pos: g
                .pos
                .iter()
                .zip(&g.normal)
                .map(|(p, n)| *p + *n * lift)
                .collect(),
            normal: g.normal.clone(),
        };
        let cut = Cut {
            hem: 0.0,
            tint: Box::new(move |_| tint),
            ..Cut::new(material, region)
        };
        cut.sew(self.cage, &mut raised, self.sk, mesh);
        layers.push((material, raised.sewn));
        if !flat {
            return;
        }
        let sewn = &layers.last().unwrap().1;
        // Corners which the cut made are in no whole triangle.
        let mut inner = rustc_hash::FxHashSet::default();
        for (at, v) in sewn {
            if v.iter().any(|&v| edge[v as usize]) {
                mesh.lock(material, *at);
            } else {
                inner.extend(mesh.corners(material, *at));
            }
        }
        let made = first as u32..mesh.vertices.len() as u32;
        let rest: Vec<u32> = made.filter(|i| !inner.contains(i)).collect();
        mesh.locked.extend(rest);
    }

    fn loft<'a>(&self, mesh: &'a mut Mesh) -> Loft<'a> {
        let near = |c: &Coord| c.base.z > 0.46 && c.base.y.abs() < 0.13 && c.arm < 0.2;
        let pairs = self
            .cage
            .coords
            .iter()
            .zip(&self.garment.pos)
            .filter(|(c, _)| near(c))
            .step_by(3)
            .map(|(c, p)| (c.base, *p))
            .collect();
        Loft {
            mesh,
            fit: Fit::new(pairs),
            follow,
        }
    }

    /// A turned-down shirt collar.  `open` is the half gap in front, in
    /// radians.
    pub fn shirt_collar(
        &self,
        mesh: &mut Mesh,
        material: MaterialId,
        tint: [u8; 3],
        (front, back): (f32, f32),
        open: f32,
        point: f32,
    ) {
        self.loft(mesh).loft(material, tint, (7, 36), |u, v| {
            let a = lerp(open, TAU - open, u);
            let base = neckline(a, front, back);
            let ahead = 0.5 + 0.5 * a.cos();
            let corner = bump(a.min(TAU - a), open, 0.42);
            let tall = lerp(0.032, 0.017, ahead);
            let out = along(
                v,
                [-0.002, -0.001, 0.001, 0.005, 0.008, 0.011, 0.012, 0.010],
            );
            let up = along(v, [-0.008, 0.45, 0.97, 1.0, 0.6, 0.2, 0.0, 0.0]) * tall;
            // The leaf reaches past the seam, and to a point in front.
            let fall =
                along(v, [0.0, 0.0, 0.0, 0.0, 0.2, 0.55, 1.0, 1.0]) * (0.012 + point * corner);
            let dir = Vec3::new(a.cos(), a.sin(), 0.0);
            let spread = 0.010 * corner * fall / 0.03;
            base + dir * (out + 0.004 * ahead + 0.25 * fall * ahead)
                + Vec3::Z * (up - fall)
                + Vec3::Y * a.sin().signum() * spread
        });
    }

    /// A collar that stands around the neck.
    pub fn stand_collar(
        &self,
        mesh: &mut Mesh,
        material: MaterialId,
        tint: [u8; 3],
        (front, back): (f32, f32),
        open: f32,
        (tall, thick): (f32, f32),
    ) {
        self.loft(mesh).loft(material, tint, (6, 36), |u, v| {
            let a = lerp(open, TAU - open, u);
            let base = neckline(a, front, back);
            let ends = smoothstep(0.0, 0.10, u.min(1.0 - u));
            let thick = thick * lerp(0.35, 1.0, ends);
            let out = along(v, [0.0, 0.0, 0.12, 0.5, 0.9, 1.0, 1.0]) * thick;
            let up = along(v, [-0.1, 0.55, 0.96, 1.05, 0.95, 0.5, -0.1]) * tall;
            // Open collars fall away from the neck.
            let fall = 0.35 * open.min(0.6) * (0.5 + 0.5 * a.cos()) * up.max(0.0);
            base + Vec3::new(a.cos(), a.sin(), 0.0) * (out + 0.003 + fall) + Vec3::Z * up
        });
    }

    /// A hood that lies on the back.
    pub fn hood(
        &self,
        mesh: &mut Mesh,
        material: MaterialId,
        tint: [u8; 3],
        (front, back): (f32, f32),
        size: f32,
    ) {
        self.loft(mesh).loft(material, tint, (10, 32), |u, v| {
            let a = lerp(0.30, TAU - 0.30, u);
            let behind = smoothstep(0.5, -0.9, a.cos());
            let base = neckline(a, front, back);
            let wide = lerp(0.016, 0.062, behind) * size;
            let high = lerp(0.014, 0.034, behind) * size;
            let t = lerp(-0.35, 1.25, v) * std::f32::consts::PI;
            let dir = Vec3::new(a.cos(), a.sin(), 0.0);
            // The opening folds in over itself.
            let lip = 1.0 - 0.25 * bump(v, 0.32, 0.10) * behind;
            base + dir * (wide * (0.5 - 0.55 * t.cos()) + 0.002)
                + Vec3::Z * (high * t.sin() * lip - 0.030 * behind * size * (v * 1.1 - 0.15))
        });
    }

    /// A small disc, such as a button, at `(y, z)` on the front.
    pub fn stud(
        &self,
        mesh: &mut Mesh,
        material: MaterialId,
        tint: [u8; 3],
        at: Vec2,
        radius: f32,
        lift: f32,
    ) {
        let Some((pos, normal, v)) = self.spot(at) else {
            return;
        };
        let w = self.cage.weights[v];
        let (a, b) = normal.any_orthonormal_pair();
        let vertex = |p: Vec3, n: Vec3| {
            Vertex {
                pos: p,
                normal: n,
                uv: Vec2::ZERO,
                color: [255; 4],
                sky: 255,
                joints: w.map(|w| w.0),
                weights: quantize(w.map(|w| w.1)),
            }
            .tint(tint)
        };
        const SIDES: u32 = 8;
        let first = mesh.vertices.len() as u32;
        for ring in 0..2 {
            for k in 0..SIDES {
                let (s, c) = (k as f32 / SIDES as f32 * TAU).sin_cos();
                let d = a * c + b * s;
                let r = [1.0, 0.85][ring] * radius;
                let up = [0.0, 1.0][ring] * lift;
                mesh.push(vertex(pos + d * r + normal * up, (d + normal).normalize()));
            }
        }
        let top = mesh.push(vertex(pos + normal * lift, normal));
        for k in 0..SIDES {
            let n = (k + 1) % SIDES;
            mesh.quad(
                material,
                [first + k, first + n, first + SIDES + n, first + SIDES + k],
            );
            mesh.triangles(material, [first + SIDES + k, first + SIDES + n, top]);
        }
    }

    /// The point of the front at `(y, z)` of the unshaped body.
    fn spot(&self, at: Vec2) -> Option<(Vec3, Vec3, usize)> {
        let (cage, g) = (self.cage, &self.garment);
        cage.triangles.iter().find_map(|t| {
            let v = t.map(|k| cage.corners[k as usize].0 as usize);
            let c = v.map(|v| &cage.coords[v]);
            if c.iter().any(|c| c.base.x < 0.02 || c.arm > 0.1) {
                return None;
            }
            let [a, b, c] = c.map(|c| Vec2::new(c.base.y, c.base.z));
            let area = (b - a).perp_dot(c - a);
            if area.abs() < 1e-9 {
                return None;
            }
            let k = [
                (b - at).perp_dot(c - at) / area,
                (c - at).perp_dot(a - at) / area,
                (a - at).perp_dot(b - at) / area,
            ];
            if k.iter().any(|&k| k < 0.0) {
                return None;
            }
            let mix = |f: &[Vec3]| (0..3).map(|i| f[v[i]] * k[i]).sum::<Vec3>();
            Some((mix(&g.pos), mix(&g.normal).normalize_or(Vec3::X), v[0]))
        })
    }

    /// Two cords from a hood.
    pub fn cords(&self, mesh: &mut Mesh, tint: [u8; 3], top: f32, length: f32) {
        for s in [1.0, -1.0f32] {
            let points: Vec<_> = (0..6)
                .filter_map(|k| {
                    let t = k as f32 / 5.0;
                    self.spot(Vec2::new(s * (0.034 - 0.006 * t), top - length * t))
                })
                .map(|(p, n, _)| p + n * 0.004)
                .collect();
            if points.len() < 2 {
                continue;
            }
            Loft {
                mesh,
                fit: Fit::same(),
                follow: |_| ([Bone::Chest as u8, 0, 0, 0], [255, 0, 0, 0]),
            }
            .rod(self.m.paper, tint, &points, 0.0026, false);
        }
    }

    /// A numeral drawn with seven strokes, `size` tall, centered at `(y, z)`,
    /// on the back or the front.
    pub fn digit(c: &Coord, digit: u32, front: bool, at: Vec2, size: f32) -> f32 {
        // Top, middle, bottom, and the uprights: upper left, upper right,
        // lower left, lower right.
        const STROKES: [u8; 10] = [
            0b1011111, 0b0001010, 0b1110110, 0b1111010, 0b0101011, 0b1111001, 0b1111101, 0b1001010,
            0b1111111, 0b1111011,
        ];
        let on = |bit: u32| STROKES[digit as usize % 10] >> bit & 1 == 1;
        // Seen from outside, right is +y in front, and -y behind.
        let x = (c.base.y - at.x) * if front { 1.0 } else { -1.0 } / size;
        let y = (c.base.z - at.y) / size;
        let bar = |x0: f32, x1: f32, y0: f32, y1: f32| {
            (x - x0).min(x1 - x).min(y - y0).min(y1 - y) * size
        };
        let (w, t) = (0.29, 0.13);
        let strokes = [
            (6, bar(-w, w, 0.5 - t, 0.5)),
            (5, bar(-w, w, -t / 2.0, t / 2.0)),
            (4, bar(-w, w, -0.5, t - 0.5)),
            (0, bar(-w, t - w, 0.0, 0.5)),
            (1, bar(w - t, w, 0.0, 0.5)),
            (2, bar(-w, t - w, -0.5, 0.0)),
            (3, bar(w - t, w, -0.5, 0.0)),
        ];
        let ink = strokes
            .into_iter()
            .filter(|s| on(s.0))
            .map(|s| s.1)
            .fold(-1.0, f32::max);
        ink.min(rect(c, front, [-0.2, 0.2], [0.0, 0.6]))
    }
}
