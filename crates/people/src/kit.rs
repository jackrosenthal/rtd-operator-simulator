//! Shapes for things people carry and ride.  x is ahead, y left, and z up.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI, TAU};

use glam::{Quat, Vec2, Vec3};
use rtd_render::MaterialId;

use crate::bones::Bone;
use crate::fit::{Fit, Loft};
use crate::materials::{Fabric, Materials};
use crate::mesh::{Mesh, Vertex};

pub(crate) const Y: Vec3 = Vec3::Y;

pub(crate) struct Kit<'a> {
    pub mesh: &'a mut Mesh,
    pub m: &'a Materials,
    pub bone: Bone,
}

pub(crate) fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Rounds the corners of a path with short arcs.
pub(crate) fn bent(points: &[Vec3], radius: f32) -> Vec<Vec3> {
    let mut out = vec![points[0]];
    for w in points.windows(3) {
        let (a, b, c) = (w[0], w[1], w[2]);
        let r = radius.min(a.distance(b) * 0.45).min(b.distance(c) * 0.45);
        let (p, q) = (b + (a - b).normalize() * r, b + (c - b).normalize() * r);
        for k in 0..=4 {
            let t = k as f32 / 4.0;
            out.push(p.lerp(b, t).lerp(b.lerp(q, t), t));
        }
    }
    out.push(points[points.len() - 1]);
    out
}

impl Kit<'_> {
    pub fn fabric(&self, f: Fabric) -> MaterialId {
        self.m.fabric(f)
    }

    pub fn vertex(&self, pos: Vec3, normal: Vec3, uv: Vec2, tint: [u8; 3]) -> Vertex {
        Vertex::on(self.bone, pos, normal, uv).tint(tint)
    }

    pub fn tube(&mut self, material: MaterialId, tint: [u8; 3], line: &[Vec3], radius: f32) {
        self.rod(material, tint, line, radius, false);
        let last = line.len() - 1;
        for (p, d) in [
            (line[0], line[0] - line[1]),
            (line[last], line[last] - line[last - 1]),
        ] {
            self.disc(material, tint, p, d.normalize_or(Vec3::Z), radius, 6);
        }
    }

    pub fn ring(&mut self, material: MaterialId, tint: [u8; 3], line: &[Vec3], radius: f32) {
        self.rod(material, tint, line, radius, true);
    }

    fn rod(
        &mut self,
        material: MaterialId,
        tint: [u8; 3],
        line: &[Vec3],
        radius: f32,
        close: bool,
    ) {
        let start = self.mesh.vertices.len();
        Loft {
            mesh: self.mesh,
            fit: Fit::same(),
            follow: |_| ([0; 4], [255, 0, 0, 0]),
        }
        .rod(material, tint, line, radius, close);
        for v in &mut self.mesh.vertices[start..] {
            v.joints[0] = self.bone as u8;
        }
    }

    pub fn disc(
        &mut self,
        material: MaterialId,
        tint: [u8; 3],
        center: Vec3,
        normal: Vec3,
        radius: f32,
        sides: u32,
    ) {
        let (a, b) = normal.any_orthonormal_pair();
        let first = self.mesh.vertices.len() as u32;
        for k in 0..sides {
            let (s, c) = (k as f32 / sides as f32 * TAU).sin_cos();
            let q = Vec2::new(c, s) * radius;
            let p = self.vertex(center + a * q.x + b * q.y, normal, q * 2.0, tint);
            self.mesh.push(p);
        }
        for k in 1..sides - 1 {
            self.mesh
                .triangles(material, [first, first + k, first + k + 1]);
        }
    }

    /// A box with rounded edges, turned by `turn` about its center.
    pub fn block(
        &mut self,
        material: MaterialId,
        tint: [u8; 3],
        center: Vec3,
        half: Vec3,
        round: f32,
        turn: Quat,
    ) {
        const ARC: usize = 2;
        let r = round.min(half.min_element() * 0.98);
        let core = half - r;
        let first = self.mesh.vertices.len() as u32;
        // Every quadrant, and both halves, repeat the angle where they meet.
        let around: Vec<(f32, Vec2)> = (0..4)
            .flat_map(|q| {
                let mid = (q as f32 + 0.5) * FRAC_PI_2;
                let sign = Vec2::new(mid.cos().signum(), mid.sin().signum());
                (0..=ARC).map(move |k| ((q as f32 + k as f32 / ARC as f32) * FRAC_PI_2, sign))
            })
            .collect();
        let up: Vec<(f32, f32)> = [-1.0f32, 1.0]
            .into_iter()
            .flat_map(|s| {
                (0..=ARC).map(move |k| {
                    let t = k as f32 / ARC as f32;
                    ((if s < 0.0 { t - 1.0 } else { t }) * FRAC_PI_2, s)
                })
            })
            .collect();
        let sides = around.len() as u32;
        for &(e, sz) in &up {
            let (se, ce) = e.sin_cos();
            for &(a, s) in &around {
                let n = v(ce * a.cos(), ce * a.sin(), se);
                let p = v(core.x * s.x, core.y * s.y, core.z * sz) + n * r;
                let uv = if n.x.abs() > n.y.abs().max(n.z.abs()) {
                    Vec2::new(p.y, p.z)
                } else if n.y.abs() > n.z.abs() {
                    Vec2::new(p.x, p.z)
                } else {
                    Vec2::new(p.x, p.y)
                };
                let p = self.vertex(center + turn * p, turn * n, uv * 2.2, tint);
                self.mesh.push(p);
            }
        }
        for i in 0..up.len() as u32 - 1 {
            for k in 0..sides {
                let n = (k + 1) % sides;
                let (a, b) = (first + i * sides, first + (i + 1) * sides);
                self.mesh.quad(material, [a + k, a + n, b + n, b + k]);
            }
        }
        let step = ARC as u32 + 1;
        let top = first + (up.len() as u32 - 1) * sides;
        self.mesh
            .quad(material, [top, top + step, top + 2 * step, top + 3 * step]);
        self.mesh.quad(
            material,
            [first + 3 * step, first + 2 * step, first + step, first],
        );
    }

    /// Piped seams around the two large faces of a `block`, which look along
    /// x if `ahead`, and otherwise along y.
    pub fn piping(
        &mut self,
        material: MaterialId,
        tint: [u8; 3],
        center: Vec3,
        half: Vec3,
        round: f32,
        ahead: bool,
    ) {
        let r = round.min(half.min_element() * 0.98);
        let core = half - r;
        let out = r * FRAC_1_SQRT_2;
        for s in [1.0, -1.0f32] {
            let line: Vec<Vec3> = (0..16)
                .map(|i| {
                    let (up, side) = ((i as f32 + 0.5) / 16.0 * TAU).sin_cos();
                    let wide = if ahead { core.y } else { core.x };
                    let u = side * out + wide * side.signum();
                    let z = up * out + core.z * up.signum();
                    center
                        + if ahead {
                            v(s * (core.x + out), u, z)
                        } else {
                            v(u, s * (core.y + out), z)
                        }
                })
                .collect();
            self.ring(material, tint, &line, 0.0024);
        }
    }

    /// Ellipses of half sizes `(side, height)` swept along a path, closed at
    /// both ends.
    pub fn sweep(
        &mut self,
        material: MaterialId,
        tint: [u8; 3],
        path: &[(Vec3, [f32; 2])],
        sides: u32,
    ) {
        let start = self.mesh.vertices.len();
        let n = path.len();
        let mut rows = Vec::new();
        // Rounded ends.
        let end = |i: usize, j: usize| {
            let (p, h) = path[i];
            let d = (p - path[j].0).normalize_or(Vec3::X);
            [0.92f32, 0.60, 0.02].map(|k| {
                let out = (1.0 - k * k).sqrt() * h[0].min(h[1]);
                (p + d * out, h.map(|x| x * k), d)
            })
        };
        let along = |i: usize| {
            (path[(i + 1).min(n - 1)].0 - path[i.saturating_sub(1)].0).normalize_or(Vec3::X)
        };
        rows.extend(end(0, 1).into_iter().rev().map(|(p, h, d)| (p, h, -d)));
        rows.extend((0..n).map(|i| (path[i].0, path[i].1, along(i))));
        rows.extend(end(n - 1, n - 2));
        let mut length = 0.0;
        for (i, &(p, h, d)) in rows.iter().enumerate() {
            if i > 0 {
                length += p.distance(rows[i - 1].0);
            }
            let side = if d.z.abs() > 0.98 {
                Y
            } else {
                Vec3::Z.cross(d).normalize()
            };
            let up = d.cross(side);
            for k in 0..=sides {
                let u = k as f32 / sides as f32;
                let (s, c) = (u * TAU).sin_cos();
                let q = p + side * (h[0] * c) + up * (h[1] * s);
                let uv = Vec2::new(u * (h[0] + h[1]) * PI * 2.2, length * 2.2);
                let q = self.vertex(q, side * c + up * s, uv, tint);
                self.mesh.push(q);
            }
        }
        for i in 0..rows.len() as u32 - 1 {
            for k in 0..sides {
                let a = start as u32 + i * (sides + 1) + k;
                let b = a + sides + 1;
                self.mesh.quad(material, [a, a + 1, b + 1, b]);
            }
        }
        self.mesh.smooth(start);
    }

    /// A solid turned about `axis` through `center`, from radii and offsets
    /// along the axis.
    pub fn turned(
        &mut self,
        material: MaterialId,
        tint: [u8; 3],
        center: Vec3,
        axis: Vec3,
        profile: &[(f32, f32)],
        sides: u32,
    ) {
        let (a, b) = axis.any_orthonormal_pair();
        for w in profile.windows(2) {
            let first = self.mesh.vertices.len() as u32;
            let slope = Vec2::new(w[1].1 - w[0].1, w[0].0 - w[1].0).normalize_or(Vec2::X);
            for (j, &(r, z)) in w.iter().enumerate() {
                for k in 0..=sides {
                    let u = k as f32 / sides as f32;
                    let (s, c) = (u * TAU).sin_cos();
                    let d = a * c + b * s;
                    let n = d * slope.x + axis * slope.y;
                    let uv = Vec2::new(u, j as f32) * 0.4;
                    let p = self.vertex(center + d * r + axis * z, n, uv, tint);
                    self.mesh.push(p);
                }
            }
            for k in 0..sides {
                let (p, q) = (first + k, first + sides + 1 + k);
                self.mesh.quad(material, [p, p + 1, q + 1, q]);
            }
        }
    }

    /// Tire, rim, hub, and spokes, with the axle along y.
    pub fn wheel(&mut self, center: Vec3, radius: f32, tire: f32, spokes: u32, rim: [u8; 3]) {
        let circle = |r: f32, y: f32, n: u32| -> Vec<Vec3> {
            (0..n)
                .map(|k| {
                    let (s, c) = (k as f32 / n as f32 * TAU).sin_cos();
                    center + v(r * c, y, r * s)
                })
                .collect()
        };
        let n = if radius > 0.15 { 28 } else { 14 };
        self.ring(
            self.m.rubber,
            [34, 34, 36],
            &circle(radius - tire, 0.0, n),
            tire,
        );
        if spokes == 0 {
            let w = tire * 0.8;
            let r = radius - tire * 1.2;
            self.turned(
                self.m.plastic,
                rim,
                center,
                Y,
                &[
                    (0.0, -w * 0.7),
                    (r * 0.4, -w),
                    (r, -w * 0.6),
                    (r, w * 0.6),
                    (r * 0.4, w),
                    (0.0, w * 0.7),
                ],
                14,
            );
            return;
        }
        let r = radius - tire * 2.0;
        self.ring(self.m.metal, rim, &circle(r, 0.0, n), tire * 0.45);
        self.turned(
            self.m.metal,
            rim,
            center,
            Y,
            &[(0.0, -0.03), (0.018, -0.03), (0.018, 0.03), (0.0, 0.03)],
            8,
        );
        for k in 0..spokes {
            let a = k as f32 / spokes as f32 * TAU;
            let y = if k % 2 == 0 { 0.022 } else { -0.022 };
            let hub = center + v(0.016 * (a + 1.2).cos(), y, 0.016 * (a + 1.2).sin());
            let line = [hub, center + v(r * a.cos(), 0.0, r * a.sin())];
            self.rod(self.m.metal, rim, &line, 0.0013, false);
        }
    }

    /// A handle of webbing between two points, arching up by `rise`.
    pub fn strap(&mut self, tint: [u8; 3], a: Vec3, b: Vec3, rise: f32, radius: f32) {
        let line: Vec<Vec3> = (0..=8)
            .map(|k| {
                let t = k as f32 / 8.0;
                a.lerp(b, t) + Vec3::Z * rise * (1.0 - (2.0 * t - 1.0).powi(4))
            })
            .collect();
        self.tube(self.fabric(Fabric::Nylon), tint, &line, radius);
    }
}
