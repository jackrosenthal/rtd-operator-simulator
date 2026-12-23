//! Carries shapes made around the unshaped body over to a person's body.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};
use rtd_render::MaterialId;

use crate::mesh::{Mesh, Vertex};

/// The skull, as an ellipsoid.
pub(crate) const CENTER: Vec3 = Vec3::new(0.056, 0.0, 0.768);
pub(crate) const RADII: Vec3 = Vec3::new(0.095, 0.076, 0.081);

/// Outward direction from the skull.
pub(crate) fn outward(p: Vec3) -> Vec3 {
    ((p - CENTER) / (RADII * RADII)).normalize_or(Vec3::Z)
}

pub(crate) struct Fit {
    from: Vec3,
    to: Vec3,
    scale: Vec3,
    /// Points of the unshaped body, and what the rough fit misses by.
    near: Vec<(Vec3, Vec3)>,
}

impl Fit {
    /// `pairs` are points of the unshaped body, and of the person.
    pub fn new(pairs: Vec<(Vec3, Vec3)>) -> Self {
        let n = pairs.len() as f32;
        let from = pairs.iter().map(|p| p.0).sum::<Vec3>() / n;
        let to = pairs.iter().map(|p| p.1).sum::<Vec3>() / n;
        let a: Vec3 = pairs.iter().map(|p| (p.0 - from).abs()).sum();
        let b: Vec3 = pairs.iter().map(|p| (p.1 - to).abs()).sum();
        let mut fit = Self {
            from,
            to,
            scale: b / a.max(Vec3::splat(1e-6)),
            near: Vec::new(),
        };
        fit.near = pairs.iter().map(|&(p, q)| (p, q - fit.rough(p))).collect();
        fit
    }

    /// Leaves points where they are.
    pub fn same() -> Self {
        Self {
            from: Vec3::ZERO,
            to: Vec3::ZERO,
            scale: Vec3::ONE,
            near: Vec::new(),
        }
    }

    pub fn rough(&self, p: Vec3) -> Vec3 {
        self.to + (p - self.from) * self.scale
    }

    /// The opposite of `rough`.
    pub fn back(&self, p: Vec3) -> Vec3 {
        self.from + (p - self.to) / self.scale
    }

    pub fn apply(&self, p: Vec3) -> Vec3 {
        let mut sum = Vec3::ZERO;
        let mut total = 1e-6;
        let mut nearest = f32::INFINITY;
        for &(b, miss) in &self.near {
            let d = b.distance_squared(p);
            nearest = nearest.min(d);
            let w = 1.0 / (d + 1e-5).powi(2);
            sum += miss * w;
            total += w;
        }
        let fade = 1.0 - ((nearest.sqrt() - 0.02) / 0.07).clamp(0.0, 1.0);
        self.rough(p) + sum / total * fade
    }
}

/// Joints and weights of a point.
type Follow = fn(Vec3) -> ([u8; 4], [u8; 4]);

/// Adds shapes made around the unshaped body, fitted to a person.
pub(crate) struct Loft<'a> {
    pub mesh: &'a mut Mesh,
    pub fit: Fit,
    pub follow: Follow,
}

impl Loft<'_> {
    /// A surface of `rows` from top to bottom around the vertical axis, or
    /// part of one, facing out.
    pub fn loft(
        &mut self,
        material: MaterialId,
        tint: [u8; 3],
        (rows, cols): (u32, u32),
        point: impl Fn(f32, f32) -> Vec3,
    ) {
        let start = self.mesh.vertices.len();
        for i in 0..=rows {
            for k in 0..=cols {
                let (u, v) = (k as f32 / cols as f32, i as f32 / rows as f32);
                let p = point(u, v);
                let (joints, weights) = (self.follow)(p);
                self.mesh.push(
                    Vertex {
                        pos: self.fit.apply(p),
                        normal: Vec3::Z,
                        uv: Vec2::new(u * 1.3, v * rows as f32 * 0.03),
                        color: [255; 4],
                        sky: 255,
                        joints,
                        weights,
                    }
                    .tint(tint),
                );
            }
        }
        for i in 0..rows {
            for k in 0..cols {
                let q = start as u32 + i * (cols + 1) + k;
                self.mesh
                    .quad(material, [q, q + cols + 1, q + cols + 2, q + 1]);
            }
        }
        self.mesh.smooth(start);
    }

    /// A rod through `line`.
    pub fn rod(
        &mut self,
        material: MaterialId,
        tint: [u8; 3],
        line: &[Vec3],
        radius: f32,
        close: bool,
    ) {
        const SIDES: u32 = 6;
        let start = self.mesh.vertices.len();
        let n = line.len();
        let rows = if close { n + 1 } else { n };
        for i in 0..rows {
            let p = line[i % n];
            let (before, after) = if close {
                (line[(i + n - 1) % n], line[(i + 1) % n])
            } else {
                (line[i.saturating_sub(1)], line[(i + 1).min(n - 1)])
            };
            let along = (after - before).normalize_or(Vec3::X);
            let a = along.cross(Vec3::Z).normalize_or(Vec3::Y);
            let b = a.cross(along);
            let (joints, weights) = (self.follow)(p);
            let center = self.fit.apply(p);
            for k in 0..=SIDES {
                let (s, c) = (k as f32 / SIDES as f32 * TAU).sin_cos();
                let normal = a * c + b * s;
                self.mesh.push(
                    Vertex {
                        pos: center + normal * radius,
                        normal,
                        uv: Vec2::new(k as f32 / SIDES as f32 * 0.05, i as f32 * 0.02),
                        color: [255; 4],
                        sky: 255,
                        joints,
                        weights,
                    }
                    .tint(tint),
                );
            }
        }
        for i in 0..rows as u32 - 1 {
            for k in 0..SIDES {
                let q = start as u32 + i * (SIDES + 1) + k;
                self.mesh
                    .quad(material, [q + SIDES + 1, q, q + 1, q + SIDES + 2]);
            }
        }
    }
}
