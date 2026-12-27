//! Exterior lamps of buses with round lamps.

use glam::{Affine3A, Vec2};

use super::Detail;
use super::common::*;
use crate::build::Builder;
use crate::model::{Level, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::{Patch, Shell};

/// Positions on the shell.  Those on the front and rear are for the left side,
/// and the right side mirrors them.
pub struct Lamps<'a> {
    /// Low beam, high beam, and turn signal, and the radius of each.
    pub eyes: [(Vec2, f32); 3],
    /// Reverse, tail, brake, and turn lamps.  The tail lamp may share the
    /// place of the brake lamp.
    pub tails: [Vec2; 4],
    pub tail_radius: f32,
    pub turn_sides: &'a [Vec2],
    pub amber_sides: &'a [Vec2],
    pub red_sides: &'a [Vec2],
    pub amber_front: &'a [Vec2],
    pub red_rear: &'a [Vec2],
    /// Brake lamps in the middle of the rear.
    pub brakes: &'a [Vec2],
    /// On the curb side.
    pub kneel: Vec2,
    pub yields: Vec2,
}

impl Lamps<'_> {
    pub fn build(&self, m: &mut VehicleModel, detail: Detail, shell: &Shell) {
        let (front, rear) = (shell.front_patch(), shell.rear_patch());
        let sides = [-1.0f32, 1.0];
        let at = |p: Vec2, side: f32| v2(p.x * side, p.y);
        let trim = m.node("trim.lamps", Some(0), Affine3A::IDENTITY);
        for &level in detail.levels() {
            if level > Level::Near {
                continue;
            }
            m.mesh(trim, level, |b| {
                for side in sides {
                    for (q, r) in self.eyes {
                        let q = at(q, side);
                        let (c, n) = (front.above(q, 0.004), front.normal(q));
                        b.set(Mat::Chrome, 0xe4e6e8);
                        let dish = [(r, 0.008), (r * 0.78, 0.003), (r * 0.4, 0.0), (0.0, 0.0)];
                        b.lathe(c, n, &dish, 20);
                        b.set(Mat::Lens, 0xffffff);
                        let lens = [(r * 0.98, 0.010), (r * 0.6, 0.016), (0.0, 0.018)];
                        b.lathe(c, n, &lens, 20);
                        tail_ring(b, &front, q, 0.0, r);
                    }
                    for q in self.tails {
                        tail_ring(b, &rear, at(q, side), 0.0, self.tail_radius);
                    }
                }
            });
        }
        let bulb = |b: &mut Builder, k: usize, side: f32| {
            let (q, r) = self.eyes[k];
            let q = at(q, side);
            let face = [(r * 0.62, 0.0), (r * 0.45, 0.008), (0.0, 0.010)];
            b.lathe(front.above(q, 0.006), front.normal(q), &face, 16);
        };
        for (k, name, down, power) in [
            (0, "lamp.low_beam", -0.045, 21_000.0),
            (1, "lamp.high_beam", -0.005, 39_000.0),
        ] {
            let node = lamp(m, detail, name, Mat::LampHeadlight, 0xf2f4f6, |b| {
                bulb(b, k, -1.0);
                bulb(b, k, 1.0);
            });
            for side in sides {
                let from = front.above(at(self.eyes[k].0, side), 0.04);
                m.beams
                    .push(headlight(node, name, from, down, side * 0.02, power));
            }
        }
        let marks = |b: &mut Builder, p: &dyn Patch, spots: &[Vec2], red: bool| {
            let (mat, color) = if red {
                (Mat::LampRed, RED)
            } else {
                (Mat::LampAmber, AMBER)
            };
            for &q in spots {
                marker(b, p, q, v2(0.12, 0.045), mat, color);
            }
        };
        let r = self.tail_radius;
        let both = |b: &mut Builder, k: usize| {
            for side in sides {
                tail_lens(b, &rear, at(self.tails[k], side), 0.004, r);
            }
        };
        for (name, side) in [("lamp.turn_left", 1.0f32), ("lamp.turn_right", -1.0)] {
            lamp(m, detail, name, Mat::LampAmber, AMBER, |b| {
                bulb(b, 2, side);
                tail_lens(b, &rear, at(self.tails[3], side), 0.004, r);
                marks(b, &shell.side_patch(side < 0.0), self.turn_sides, false);
            });
        }
        lamp(m, detail, "lamp.brake", Mat::LampRed, RED, |b| {
            both(b, 2);
            for &q in self.brakes {
                marker(b, &rear, q, v2(0.24, 0.04), Mat::LampRed, RED);
            }
        });
        lamp(m, detail, "lamp.tail", Mat::LampRed, RED, |b| {
            if self.tails[1] == self.tails[2] {
                for side in sides {
                    tail_lens(b, &rear, at(self.tails[1], side), 0.017, r * 0.5);
                }
            } else {
                both(b, 1);
            }
            marks(b, &rear, self.red_rear, true);
            for right in [true, false] {
                marks(b, &shell.side_patch(right), self.red_sides, true);
            }
        });
        lamp(m, detail, "lamp.reverse", Mat::LampWhite, 0xd4d6d6, |b| {
            both(b, 0);
        });
        lamp(m, detail, "lamp.marker", Mat::LampAmber, AMBER, |b| {
            marks(b, &front, self.amber_front, false);
            for right in [true, false] {
                marks(b, &shell.side_patch(right), self.amber_sides, false);
            }
        });
        let side = shell.side_patch(true);
        for (name, p, q, r, mat, color) in [
            (
                "lamp.kneel",
                &side as &dyn Patch,
                self.kneel,
                0.026,
                Mat::LampAmber,
                0xc06818,
            ),
            (
                "lamp.yield",
                &rear as &dyn Patch,
                self.yields,
                0.050,
                Mat::LampRed,
                0x8a1014,
            ),
        ] {
            lamp(m, detail, name, mat, color, |b| {
                round_lamp(
                    b,
                    p.at(q),
                    p.normal(q),
                    r,
                    (Mat::Rubber, RUBBER),
                    (mat, color),
                );
            });
        }
    }
}
