//! Flowers, grasses, and roses made of loose leaves.

use std::f32::consts::PI;

use glam::{Vec2, Vec3};
use rtd_render::{Material, Shading};

use super::super::Stage;
use crate::kit::{self, Rng, Skin};

#[derive(Clone, Copy, PartialEq)]
pub enum Form {
    /// Leaves cover a dome, and hang at the tips.
    Mound,
    /// Blades fan out from the root.
    Tuft,
}

#[derive(Clone, Copy)]
pub struct Plant {
    pub form: Form,
    pub leaf: u32,
    pub leaves: u32,
    pub reach: f32,
    pub height: f32,
    /// Half the width of a leaf.
    pub half: f32,
    pub bloom: u32,
    pub blooms: u32,
    /// Radius of a blossom.
    pub size: f32,
}

pub const PETUNIA: Plant = Plant {
    form: Form::Mound,
    leaf: 0x4a6236,
    leaves: 10,
    reach: 0.26,
    height: 0.2,
    half: 0.05,
    bloom: 0x4c3486,
    blooms: 5,
    size: 0.045,
};
pub const DUSTY_MILLER: Plant = Plant {
    form: Form::Mound,
    leaf: 0xb4c0ba,
    leaves: 26,
    reach: 0.38,
    height: 0.48,
    half: 0.055,
    bloom: 0,
    blooms: 0,
    size: 0.0,
};
pub const ZINNIA: Plant = Plant {
    form: Form::Mound,
    leaf: 0x4b6a34,
    leaves: 14,
    reach: 0.3,
    height: 0.6,
    half: 0.08,
    bloom: 0xa81f50,
    blooms: 4,
    size: 0.055,
};
pub const GERANIUM: Plant = Plant {
    bloom: 0xe3a3bc,
    size: 0.06,
    ..PETUNIA
};
pub const MILLET: Plant = Plant {
    form: Form::Tuft,
    leaf: 0x46343a,
    leaves: 12,
    reach: 0.4,
    height: 1.0,
    half: 0.016,
    bloom: 0,
    blooms: 0,
    size: 0.0,
};
pub const FOUNTAIN_GRASS: Plant = Plant {
    leaf: 0xa39a5c,
    leaves: 18,
    reach: 0.45,
    height: 0.95,
    half: 0.022,
    ..MILLET
};
pub const ROSE: Plant = Plant {
    form: Form::Mound,
    leaf: 0x46602f,
    leaves: 16,
    reach: 0.48,
    height: 0.85,
    half: 0.12,
    bloom: 0xc8354a,
    blooms: 4,
    size: 0.05,
};

impl Plant {
    pub fn draw(&self, s: &mut Stage, r: &mut Rng, foot: Vec3) {
        // Leaves seen from behind keep the light of the front.
        let sheet = s.m.custom("cheesman-leaf", |_| Material {
            shading: Shading::Foliage {
                translucency: 0.3,
                wind: 0.0,
            },
            double_sided: true,
            weathered: false,
            ..Material::plain([1.0; 3], 0.6)
        });
        let leaf = Skin::new(sheet, kit::rgb(self.leaf));
        let turn = r.range(0.0, 2.0 * PI);
        let scale = Vec3::new(self.reach, self.reach, self.height);
        // Point on the dome at height `k` of 1.
        let dome = |i: u32, k: f32| {
            // The golden angle spreads leaves without rows.
            let out = Vec2::from_angle(turn + i as f32 * 2.4);
            (out * (1.0 - k * k).sqrt()).extend(k)
        };
        for i in 0..self.leaves {
            let k = 1.0 - (i as f32 + 0.5) / self.leaves as f32;
            let out = dome(i, k);
            let flat = out.truncate().normalize_or(Vec2::X);
            let side = (flat.perp() * self.half * r.range(0.8, 1.2)).extend(0.0);
            let reach = r.range(0.9, 1.15);
            let (root, mid, tip, shade) = match self.form {
                Form::Mound => (
                    out * 0.4,
                    out * 0.85 * reach + Vec3::Z * 0.12,
                    out * 1.05 * reach - Vec3::Z * 0.14 * (1.0 - k),
                    0.6 + 0.4 * k,
                ),
                Form::Tuft => {
                    let lean = (flat * (1.0 - k)).extend(0.0);
                    let top = reach * (0.6 + 0.4 * k);
                    let mid = lean * 0.4 + Vec3::Z * top * 0.65;
                    (Vec3::ZERO, mid, lean + Vec3::Z * top, 0.9)
                }
            };
            let [root, mid, tip] =
                [root, mid, tip].map(|p| foot + p.max(Vec3::new(-9.0, -9.0, 0.05)) * scale);
            let color = leaf.shaded(shade * r.range(0.85, 1.1)).color;
            // Leaves take light like the mass that they belong to.
            let n = (out + Vec3::Z * 0.6).normalize();
            let v = [root, mid - side, tip, mid + side]
                .map(|p| s.b.vertex(p, n, Vec3::X.extend(1.0), Vec2::ZERO, color));
            s.b.indices(sheet, &[v[0], v[1], v[2], v[0], v[2], v[3]]);
        }
        let bloom = Skin::new(sheet, kit::rgb(self.bloom));
        for i in 0..self.blooms {
            let k = r.range(0.45, 1.0);
            let c = foot + (dome(i * 3 + 1, k) * scale) + Vec3::Z * self.size;
            let color = bloom.shaded(r.range(0.8, 1.1)).color;
            let mut petal = |x: f32, y: f32, z: f32| {
                let p = Vec3::new(x, y, z) * self.size;
                let n = (p + Vec3::Z * 0.02).normalize();
                s.b.vertex(c + p, n, Vec3::X.extend(1.0), Vec2::ZERO, color)
            };
            let top = petal(0.0, 0.0, 0.5);
            let rim =
                [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)].map(|(x, y)| petal(x, y, 0.0));
            for k in 0..4 {
                s.b.indices(sheet, &[top, rim[k], rim[(k + 1) % 4]]);
            }
        }
    }
}
