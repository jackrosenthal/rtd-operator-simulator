//! Boulders in gardens.

use glam::{Vec2, Vec3};
use serde::Deserialize;

use super::super::Site;
use super::foot;
use crate::buildings::fronts::Finish;
use crate::kit::Rng;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Boulders {
    /// East, north, and the width of the stone.
    at: Vec<[f32; 3]>,
    finish: Finish,
}

impl Boulders {
    pub(super) fn draw(&self, s: &mut Site, here: impl Fn(Vec2) -> bool) {
        const SIDES: usize = 7;
        /// Radius and height of each ring, as shares of half the width.
        const RINGS: [(f32, f32); 3] = [(0.92, -0.3), (1.0, 0.35), (0.62, 0.85)];
        let skin = self.finish.skin(&s.lib.palette);
        for &[x, y, wide] in &self.at {
            let p = Vec2::new(x, y);
            if !here(p) {
                continue;
            }
            let c = s.local(foot(s, p));
            let mut r = Rng::at(x, y);
            let half = wide / 2.0;
            let turn = Vec2::from_angle(r.range(0.0, std::f32::consts::TAU));
            let slim = r.range(0.65, 0.95);
            let rings = RINGS.map(|(out, up)| {
                [0; SIDES].map(|_| (out * r.range(0.8, 1.08), up * r.range(0.8, 1.1)))
            });
            let at = |ring: usize, i: usize| {
                let (out, up) = rings[ring][i % SIDES];
                let angle = i as f32 / SIDES as f32 * std::f32::consts::TAU;
                let q = Vec2::from_angle(angle) * Vec2::new(1.0, slim) * out;
                c + (turn.rotate(q).extend(up * slim)) * half
            };
            let top = c + Vec3::Z * half * slim * 0.95;
            for out in [&mut s.near, &mut s.far] {
                for i in 0..SIDES {
                    for k in 1..RINGS.len() {
                        let q = [at(k - 1, i), at(k - 1, i + 1), at(k, i + 1), at(k, i)];
                        out.quad(skin, q);
                    }
                    let last = RINGS.len() - 1;
                    out.tri(skin, [at(last, i), at(last, i + 1), top]);
                }
            }
        }
    }
}
