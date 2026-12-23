//! Simple people: drivers behind glass, and riders of cycles.

use glam::{Affine3A, Vec3};

use super::SHINY;
use super::mesh::pod;
use crate::build::Builder;
use crate::palette::Mat;
use crate::parts::v3;

/// Colors of one person.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub skin: u32,
    pub hair: u32,
    pub top: u32,
    pub legs: u32,
    pub long: bool,
    pub cap: Option<u32>,
}

pub const LOOKS: [Look; 6] = [
    look(0xc99a7b, 0x3a281c, 0x35506e, false, None),
    look(0xe0b493, 0x8a6236, 0x7c2f35, true, None),
    look(0x7a5239, 0x15110f, 0x9a9c9e, false, Some(0x20242c)),
    look(0xb27f5c, 0x1c1512, 0x2f3b33, true, None),
    look(0xd9a988, 0x77736d, 0x20242a, false, None),
    look(0x5e3d2b, 0x100d0c, 0xb8863c, true, None),
];

const fn look(skin: u32, hair: u32, top: u32, long: bool, cap: Option<u32>) -> Look {
    Look {
        skin,
        hair,
        top,
        legs: 0x2a2f3a,
        long,
        cap,
    }
}

/// Tapered tube with round ends.
pub fn limb(b: &mut Builder, points: &[Vec3], radii: &[f32]) {
    let sides = b.segs(10, 5) as usize;
    let mut rows = Vec::new();
    let n = points.len();
    for i in 0..n {
        let d = (points[(i + 1).min(n - 1)] - points[i.saturating_sub(1)]).normalize();
        let u = d.cross(Vec3::Y).normalize_or(Vec3::X);
        let v = d.cross(u);
        let mut ring = |at: Vec3, r: f32| {
            rows.push(
                (0..=sides)
                    .map(|j| {
                        let a = (j % sides) as f32 / sides as f32 * std::f32::consts::TAU;
                        at + (u * a.cos() + v * a.sin()) * r
                    })
                    .collect::<Vec<_>>(),
            );
        };
        if i == 0 {
            ring(points[0] - d * radii[0] * 0.8, radii[0] * 0.3);
        }
        ring(points[i], radii[i]);
        if i == n - 1 {
            ring(points[i] + d * radii[i] * 0.8, radii[i] * 0.3);
        }
    }
    b.grid(&rows, |_, _| glam::Vec2::ZERO);
}

/// Head looking along +x, centered on `at`.
pub fn head(b: &mut Builder, at: Vec3, l: &Look) {
    b.set(Mat::Matte, l.skin);
    pod(b, at, v3(0.095, 0.073, 0.115), 2.2);
    pod(b, at + v3(0.095, 0.0, -0.015), v3(0.016, 0.014, 0.022), 2.0);
    limb(
        b,
        &[at - v3(0.03, 0.0, 0.18), at - v3(0.015, 0.0, 0.07)],
        &[0.06, 0.055],
    );
    match l.cap {
        Some(c) => {
            b.set(Mat::Matte, c);
            pod(b, at + v3(-0.01, 0.0, 0.055), v3(0.105, 0.083, 0.075), 2.2);
            pod(b, at + v3(0.12, 0.0, 0.035), v3(0.06, 0.065, 0.008), 2.2);
        }
        None => {
            b.set(Mat::Matte, l.hair);
            pod(b, at + v3(-0.022, 0.0, 0.04), v3(0.095, 0.084, 0.09), 2.2);
            if l.long {
                pod(b, at + v3(-0.075, 0.0, -0.06), v3(0.045, 0.082, 0.13), 2.4);
            }
        }
    }
}

/// Bicycle helmet, or a full one with a visor.
pub fn helmet(b: &mut Builder, at: Vec3, color: u32, full: bool) {
    b.set(SHINY, color);
    if full {
        pod(b, at + v3(0.0, 0.0, 0.01), v3(0.145, 0.12, 0.15), 2.3);
        b.set(SHINY, 0x0a0c10);
        pod(b, at + v3(0.05, 0.0, 0.02), v3(0.104, 0.1, 0.055), 2.6);
    } else {
        pod(b, at + v3(-0.01, 0.0, 0.075), v3(0.14, 0.098, 0.075), 2.2);
        b.set(Mat::Matte, 0x101114);
        for y in [-0.045f32, 0.0, 0.045] {
            pod(b, at + v3(-0.01, y, 0.1), v3(0.115, 0.009, 0.053), 2.2);
        }
    }
}

/// Seated person with the hip at the origin.  `reach` is the distance to the
/// steering wheel's hub; a passenger's hands rest in the lap.
pub fn seated(b: &mut Builder, l: &Look, reach: Option<f32>) {
    b.sky = 130;
    b.set(Mat::Matte, l.top);
    b.within(Affine3A::from_rotation_y(-0.2), |b| {
        pod(b, v3(0.0, 0.0, 0.25), v3(0.12, 0.175, 0.29), 2.8);
        pod(b, v3(-0.01, 0.0, 0.42), v3(0.095, 0.215, 0.105), 2.6);
    });
    let shoulder = v3(-0.08, 0.2, 0.44);
    b.mirrored(|b| {
        b.set(Mat::Matte, l.top);
        let (elbow, hand) = match reach {
            Some(r) => (v3(0.13, 0.27, 0.27), v3(r - 0.02, 0.165, 0.38)),
            None => (v3(0.02, 0.25, 0.2), v3(0.2, 0.08, 0.14)),
        };
        limb(
            b,
            &[shoulder, elbow, elbow.lerp(hand, 0.8)],
            &[0.06, 0.048, 0.038],
        );
        b.set(Mat::Matte, l.skin);
        pod(b, hand, v3(0.05, 0.035, 0.045), 2.2);
        b.set(Mat::Matte, l.legs);
        limb(
            b,
            &[
                v3(0.0, 0.1, 0.03),
                v3(0.45, 0.12, 0.12),
                v3(0.72, 0.12, -0.18),
            ],
            &[0.09, 0.07, 0.055],
        );
    });
    head(b, v3(-0.1, 0.0, 0.69), l);
    b.sky = 255;
}
