//! Repeatable variation by place, so that tiles agree at their borders.

use glam::{DVec2, Vec2};

pub fn hash(x: i64, y: i64, salt: u64) -> u64 {
    let mut h = (x as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        .wrapping_add(salt.wrapping_mul(0x1656_67B1_9E37_79F9));
    h = (h ^ h >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h = (h ^ h >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ h >> 31
}

/// 0..1.
pub fn unit(x: i64, y: i64, salt: u64) -> f32 {
    (hash(x, y, salt) >> 40) as f32 / (1u64 << 24) as f32
}

/// Smooth noise in 0..1 with features about `size` meters across.
pub fn value(p: DVec2, size: f64, salt: u64) -> f32 {
    let q = p / size;
    let i = q.floor();
    let f = (q - i).as_vec2();
    let f = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let (x, y) = (i.x as i64, i.y as i64);
    let at = |a: i64, b: i64| unit(x + a, y + b, salt);
    let low = at(0, 0) + (at(1, 0) - at(0, 0)) * f.x;
    let high = at(0, 1) + (at(1, 1) - at(0, 1)) * f.x;
    low + (high - low) * f.y
}

/// Sequence of random numbers from a seed.
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// 0..1.
    pub fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(1);
        unit(self.0 as i64, 0, 77)
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.roll()
    }

    /// Index into `n` choices.
    pub fn pick(&mut self, n: usize) -> usize {
        ((self.roll() * n as f32) as usize).min(n - 1)
    }
}
