//! Conifers of a distant hillside, as one solid mesh.

use glam::{Vec2, Vec3, Vec4};
use rtd_render::MeshData;

use super::{Species, Trees};
use crate::kit::{Builder, Rng, mix, rgb};

/// A tree which stands too far away for a model.
#[derive(Clone, Copy, Debug)]
pub struct Spire {
    /// Relative to the mesh.
    pub foot: Vec3,
    pub height: f32,
    pub species: Species,
    /// Width, compared with a common tree.
    pub wide: f32,
    /// Whorls of branches, more for a tree close by.
    pub tiers: u8,
    /// Only casts the shadow of a tree with leaves.
    pub core: bool,
}

impl Trees {
    /// Three or four triangles for each tree and tier.  Solid faces hide what
    /// lies behind, which cards with holes cannot.
    pub fn mass(&self, trees: &[Spire]) -> MeshData {
        let mut b = Builder::new();
        for t in trees {
            let mut r = Rng::at(t.foot.x * 7.0 + t.foot.z, t.foot.y * 7.0);
            let habit = t.species.habit();
            let skin = if t.core { self.core } else { self.solid };
            // Conifers have the same colors in every shape.
            let [light, dark] = t.species.foliage(0, self.day).colors;
            let color = mix(light, dark, r.unit());
            let k = r.range(0.8, 1.05);
            let shade = |c: [u8; 4], k: f32| {
                let v = |v: u8| (f32::from(v) * k) as u8;
                [v(c[0]), v(c[1]), v(c[2]), 255]
            };
            // Pines round off, and firs come to a point.
            let round = t.species == Species::Ponderosa || t.species == Species::AustrianPine;
            // No two trees of a forest look alike.
            let height = t.height * if t.core { 1.0 } else { r.range(0.8, 1.15) };
            let sides = match t.tiers {
                _ if t.core => 7,
                1 => 3,
                _ => 4,
            };
            // As wide as the surveyed crowns, since a triangle covers less than
            // half of the circle around it.
            let spread = match round {
                _ if t.core => habit.spread,
                true => 0.30 * r.range(0.8, 1.25),
                false => 0.25 * r.range(0.8, 1.2),
            };
            let full = if sides == 3 { 1.2 } else { 1.0 };
            let wide = t.wide * height * spread * full;
            // One cone reaches into the slope, so that no gap shows below the rim
            // from the road.
            let bottom = match t.tiers {
                _ if t.core => habit.fork.max(0.18) + 0.06,
                1 => -0.12,
                _ if round => 0.16,
                _ => 0.02,
            };
            let peak = if round { 0.94 } else { 1.0 };
            let lean = Vec2::new(r.range(-0.06, 0.06), r.range(-0.06, 0.06)) * height;
            let low = shade(mix(color, rgb(0x20261c), 0.3), 0.68 * k);
            // Needles shade each other, which a solid face lacks.
            let high = shade(mix(color, rgb(0x3a3a28), 0.15), 0.82 * k);
            for tier in 0..t.tiers {
                let at = |up: f32| t.foot + (lean * up).extend(height * up);
                let from = f32::from(tier) / f32::from(t.tiers);
                // Each tier reaches into the one above.
                let to = ((f32::from(tier) + 1.7) / f32::from(t.tiers)).min(1.0);
                let base = at(bottom + (peak - bottom) * from);
                let tip = at(bottom + (peak - bottom) * to);
                let swell = if round {
                    [0.8, 1.0, 0.85, 0.6][usize::from(tier) * 4 / usize::from(t.tiers)]
                } else {
                    1.0 - from
                };
                let spin = r.range(0.0, std::f32::consts::TAU);
                let rim: Vec<(Vec3, Vec3)> = (0..sides)
                    .map(|i| {
                        let turn = (i as f32 + r.range(-0.25, 0.25)) / sides as f32;
                        let out = Vec2::from_angle(spin + turn * std::f32::consts::TAU);
                        let sag = if t.tiers > 1 {
                            r.range(-0.05, 0.02)
                        } else {
                            0.0
                        };
                        let far = out * wide * swell * r.range(0.72, 1.18);
                        let at = base + far.extend(sag * height);
                        (at, out.extend(0.4).normalize())
                    })
                    .collect();
                // Snow stays off a core, which leaves hide.
                let [under, over] = if t.core { [70; 2] } else { [215, 255] };
                b.sky = under;
                let v: Vec<u32> = rim
                    .iter()
                    .map(|&(p, n)| b.vertex(p, n, Vec4::X, Vec2::ZERO, low))
                    .collect();
                if tier == 0 && (t.tiers > 1 || t.core) {
                    for i in 1..sides - 1 {
                        b.indices(skin, &[v[0], v[i + 1], v[i]]);
                    }
                }
                b.sky = over;
                for i in 0..sides {
                    let j = (i + 1) % sides;
                    let n = (rim[i].1 + rim[j].1 + Vec3::Z * 0.6).normalize_or(Vec3::Z);
                    let top = b.vertex(tip, n, Vec4::X, Vec2::ZERO, high);
                    b.indices(skin, &[v[i], v[j], top]);
                }
            }
        }
        b.finish()
    }
}
