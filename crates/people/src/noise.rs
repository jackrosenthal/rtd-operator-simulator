//! Smooth random fields and small curves.

use glam::{IVec3, Vec3};

fn hash(p: IVec3, seed: u32) -> f32 {
    let mut h = (p.x as u32).wrapping_mul(0x8da6_b343)
        ^ (p.y as u32).wrapping_mul(0xd816_3841)
        ^ (p.z as u32).wrapping_mul(0xcb1a_b31f)
        ^ seed.wrapping_mul(0x9e37_79b9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    h as f32 / u32::MAX as f32 * 2.0 - 1.0
}

/// Value noise in -1..=1 with a period of about 1 unit.
pub(crate) fn noise(p: Vec3, seed: u32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let f = f * f * (3.0 - 2.0 * f);
    let i = i.as_ivec3();
    let at = |x, y, z| hash(i + IVec3::new(x, y, z), seed);
    let row = |y, z| at(0, y, z) + (at(1, y, z) - at(0, y, z)) * f.x;
    let face = |z| row(0, z) + (row(1, z) - row(0, z)) * f.y;
    face(0) + (face(1) - face(0)) * f.z
}

pub(crate) fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 1 at `center`, falling to about 0 beyond twice `width`.
pub(crate) fn bump(x: f32, center: f32, width: f32) -> f32 {
    (-((x - center) / width).powi(2)).exp()
}

pub(crate) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
