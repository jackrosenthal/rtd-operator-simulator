//! Carries shapes made around the unshaped body over to a person's body.

use glam::Vec3;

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

    fn rough(&self, p: Vec3) -> Vec3 {
        self.to + (p - self.from) * self.scale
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
