//! Long shelter whose roof follows a curve.

use glam::{Vec2, Vec3};
use rtd_render::{Light, kelvin};
use serde::Deserialize;

use super::super::Site;
use super::foot;
use crate::buildings::fronts::Tone;
use crate::kit::{Frame, rgb, segment};
use crate::palette::Lamp;

/// Roof between two edges, over a wall of glass and a bench along the back.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Canopy {
    /// East and north, from left to right as seen from the front.
    back: Vec<[f32; 2]>,
    /// As many points as the back.
    front: Vec<[f32; 2]>,
    /// Elevations of the roof at the back and the front.
    z: [f32; 2],
    color: Tone,
}

impl Canopy {
    pub(super) fn start(&self) -> Vec2 {
        self.back[0].into()
    }

    /// Whether a place lies within `off` meters of the back or the front.
    pub(super) fn covers(&self, p: Vec2, off: f32) -> bool {
        let lines = [&self.back, &self.front];
        let mut parts = lines.into_iter().flat_map(|l| l.windows(2));
        parts.any(|w| segment(p, w[0].into(), w[1].into()).0 < off)
    }

    pub(super) fn draw(&self, s: &mut Site) {
        const THICK: f32 = 0.14;
        /// From the back edge of the roof to the wall.
        const WALL: f32 = 0.3;
        const SILL: f32 = 0.75;
        const SEAT: f32 = 0.46;
        /// Meters between the seams of the roof.
        const SEAM: f32 = 0.42;
        let palette = s.lib.palette.clone();
        let metal = palette.painted(self.color.0);
        let black = palette.painted(rgb(0x1f2022));
        let glow = palette.lamp(Lamp::Ceiling);
        let edge = |s: &Site, line: &[[f32; 2]], z: f32| -> Vec<Vec3> {
            let at = |p: &[f32; 2]| s.local(Vec2::from(*p).extend(z));
            line.iter().map(at).collect()
        };
        let back = edge(s, &self.back, self.z[0]);
        let front = edge(s, &self.front, self.z[1]);
        let feet: Vec<Vec3> = self
            .back
            .iter()
            .zip(&self.front)
            .map(|(b, f)| {
                let (b, f) = (Vec2::from(*b), Vec2::from(*f));
                foot(s, b + (f - b).normalize_or_zero() * WALL)
            })
            .collect();
        let local: Vec<Vec3> = feet.iter().map(|p| s.local(*p)).collect();
        let down = Vec3::Z * THICK;
        for (fine, out) in [(true, &mut s.near), (false, &mut s.far)] {
            for i in 1..back.len() {
                let (a, b, c, d) = (back[i - 1], back[i], front[i], front[i - 1]);
                // Seen from the front, the line runs from left to right.
                out.quad(metal, [d, c, b, a]);
                out.shaded(110, |out| {
                    out.quad(black, [a - down, b - down, c - down, d - down]);
                });
                out.quad(black, [d - down, c - down, c, d]);
                out.quad(black, [b - down, a - down, a, b]);
                let f = Frame::wall(local[i - 1], local[i]);
                let long = local[i - 1].with_z(0.0).distance(local[i].with_z(0.0));
                let high = self.z[0] - THICK - feet[i - 1].z.max(feet[i].z);
                out.bar(black, &f, 0.0, long, 0.12, SILL, -0.03, 0.03, 0);
                out.rect(palette.clear, &f, 0.0, long, SILL, high, 0.0);
                out.bar(black, &f, 0.0, long, SEAT - 0.05, SEAT, 0.08, 0.5, 0);
                if !fine {
                    continue;
                }
                let half = long / 2.0;
                out.bar(
                    black,
                    &f,
                    half - 0.025,
                    half + 0.025,
                    SILL,
                    high,
                    -0.03,
                    0.03,
                    0,
                );
                out.bar(black, &f, half - 0.03, half + 0.03, 0.0, SEAT, 0.1, 0.4, 0);
                let n = (d.distance(c) / SEAM).round().max(1.0);
                for k in 0..n as usize {
                    let t = k as f32 / n;
                    let (p, q) = (a.lerp(b, t), d.lerp(c, t));
                    let up = Vec3::Z * 0.01;
                    out.tube(metal, p + up, q + up, 0.022, 0.022, 4, false);
                }
                let c = (a + b + c + d) / 4.0 - down - Vec3::Z * 0.01;
                let below = Frame {
                    o: c,
                    r: f.r,
                    up: f.n,
                    n: Vec3::NEG_Z,
                };
                out.rect(glow, &below, -0.6, 0.6, -0.05, 0.05, 0.0);
            }
            for (i, end) in [0, back.len() - 1].into_iter().enumerate() {
                let (b, f) = (back[end], front[end]);
                let mut q = [b - down, f - down, f, b];
                if i == 1 {
                    q.reverse();
                }
                out.quad(black, q);
            }
            for (p, foot) in local.iter().zip(&feet) {
                let top = *p + Vec3::Z * (self.z[0] - THICK - foot.z);
                out.tube(black, *p, top, 0.05, 0.05, if fine { 8 } else { 4 }, false);
            }
        }
        for i in 1..self.back.len() {
            let corners = [
                self.back[i - 1],
                self.back[i],
                self.front[i - 1],
                self.front[i],
            ];
            let sum: Vec2 = corners.into_iter().map(Vec2::from).sum();
            let at = (sum / 4.0).extend(self.z[0] - THICK - 0.1).as_dvec3();
            s.light(Light::point(at, kelvin(4000.0), 90.0, 9.0));
        }
    }
}
