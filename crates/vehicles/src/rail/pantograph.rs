//! Single-arm pantographs.  The head rises straight up over a range of
//! heights, set by the reading `pantograph`: the height of the contact strips
//! above the rail, in meters.

use glam::{Affine3A, Quat, Vec2, Vec3};

use crate::animate::{Input, Key, Path};
use crate::build::{Builder, fillet};
use crate::bus::Detail;
use crate::model::VehicleModel;
use crate::palette::Mat;
use crate::parts::{BLACK, shift, v3};

#[derive(Clone, Copy, Debug)]
pub struct Pantograph {
    /// Hinge of the lower arm.  The knee points toward +x.
    pub base: Vec3,
    pub lower: f32,
    pub upper: f32,
    /// `x` of the head, relative to the base.
    pub head: f32,
    /// Heights of the contact strips, folded and fully raised.
    pub reach: [f32; 2],
    /// Width over the horns.
    pub width: f32,
}

/// Contact strips above the head's hinge.
const STRIP: f32 = 0.11;

impl Pantograph {
    /// Elevation of the lower arm, and of the upper arm from the knee back to
    /// the head, for a strip height.
    pub fn angles(&self, strip: f32) -> [f32; 2] {
        let to = Vec2::new(self.head, strip - STRIP - self.base.z);
        let d = to.length().clamp(
            (self.upper - self.lower).abs() + 1e-3,
            self.lower + self.upper - 1e-3,
        );
        let cos = (self.lower.powi(2) + d * d - self.upper.powi(2)) / (2.0 * self.lower * d);
        let a = to.to_angle() - cos.clamp(-1.0, 1.0).acos();
        let knee = Vec2::from_angle(a) * self.lower;
        [a, (to - knee).to_angle()]
    }

    pub fn build(&self, m: &mut VehicleModel, detail: Detail, parent: usize) {
        let base = m.node(
            "pantograph",
            Some(parent),
            Affine3A::from_translation(self.base),
        );
        let rest = self.angles(self.reach[0]);
        let turn = |a: f32| Quat::from_rotation_y(-a);
        let lower = m.node(
            "pantograph.lower",
            Some(base),
            Affine3A::from_quat(turn(rest[0])),
        );
        let upper = m.node(
            "pantograph.upper",
            Some(lower),
            Affine3A::from_rotation_translation(turn(rest[1] - rest[0]), v3(self.lower, 0.0, 0.0)),
        );
        let head = m.node(
            "pantograph.head",
            Some(upper),
            Affine3A::from_rotation_translation(turn(-rest[1]), v3(self.upper, 0.0, 0.0)),
        );
        const STEPS: usize = 12;
        for (node, f) in [
            (lower, (|a, r| a[0] - r[0]) as fn([f32; 2], [f32; 2]) -> f32),
            (upper, |a, r| (a[1] - a[0]) - (r[1] - r[0])),
            (head, |a, r| r[1] - a[1]),
        ] {
            let keys = (0..=STEPS)
                .map(|i| {
                    let at =
                        self.reach[0] + (self.reach[1] - self.reach[0]) * i as f32 / STEPS as f32;
                    Key {
                        at,
                        shift: Vec3::ZERO,
                        turn: turn(f(self.angles(at), rest)),
                    }
                })
                .collect();
            m.drive(node, Input::Reading("pantograph".into()), Path::Keys(keys));
        }
        for &level in detail.levels() {
            m.mesh(base, level, |b| self.frame(b));
            m.mesh(lower, level, |b| {
                b.set(Mat::Satin, 0x4c4f52);
                b.tube(&[Vec3::ZERO, v3(self.lower, 0.0, 0.0)], 0.045, 14);
                if b.detail > 0.35 {
                    b.set(Mat::Satin, BLACK);
                    b.cylinder(v3(0.0, -0.17, 0.0), v3(0.0, 0.17, 0.0), 0.05, 14);
                    b.cylinder(
                        v3(self.lower, -0.11, 0.0),
                        v3(self.lower, 0.11, 0.0),
                        0.045,
                        14,
                    );
                    // Thrust rod below the arm.
                    b.tube(
                        &[v3(0.12, 0.0, -0.13), v3(self.lower - 0.03, 0.0, -0.08)],
                        0.016,
                        8,
                    );
                }
            });
            m.mesh(upper, level, |b| {
                b.set(Mat::Satin, BLACK);
                let w = self.width * 0.27;
                for y in [-1.0f32, 1.0] {
                    b.tube(
                        &[v3(0.0, y * 0.07, 0.0), v3(self.upper, y * w, 0.0)],
                        0.021,
                        10,
                    );
                }
                if b.detail > 0.2 {
                    b.tube(&[v3(self.upper, -w, 0.0), v3(self.upper, w, 0.0)], 0.018, 8);
                    let k = 0.62;
                    b.tube(
                        &[
                            v3(self.upper * k, -w * k, 0.0),
                            v3(self.upper * k, w * k, 0.0),
                        ],
                        0.012,
                        8,
                    );
                }
                if b.detail > 0.35 {
                    b.tube(
                        &[v3(-0.14, 0.0, -0.05), v3(self.upper * 0.96, 0.0, -0.05)],
                        0.009,
                        6,
                    );
                }
            });
            m.mesh(head, level, |b| self.bow(b));
        }
    }

    fn frame(&self, b: &mut Builder) {
        b.set(Mat::Satin, 0x2a2b2d);
        if b.detail < 0.2 {
            b.block(v3(-0.5, -0.45, -0.16), v3(0.5, 0.45, -0.06), 0.0);
            return;
        }
        for y in [-0.42, 0.42] {
            b.block(
                v3(-0.62, y - 0.035, -0.14),
                v3(0.55, y + 0.035, -0.07),
                0.01,
            );
        }
        for x in [-0.58, 0.0, 0.50] {
            b.block(
                v3(x - 0.035, -0.42, -0.14),
                v3(x + 0.035, 0.42, -0.07),
                0.01,
            );
        }
        b.block(v3(-0.10, -0.24, -0.10), v3(0.10, -0.15, 0.06), 0.02);
        b.block(v3(-0.10, 0.15, -0.10), v3(0.10, 0.24, 0.06), 0.02);
        // Spring barrel and lowering motor.
        b.cylinder(v3(-0.55, 0.26, -0.01), v3(-0.02, 0.26, -0.01), 0.055, 14);
        b.block(v3(-0.55, -0.32, -0.08), v3(-0.15, -0.12, 0.06), 0.02);
        // Ribbed insulators.
        b.set(Mat::Satin, 0x6b3f34);
        let foot = -0.14;
        for x in [-0.50, 0.42] {
            for y in [-0.42, 0.42] {
                let n = if b.detail > 0.6 { 4 } else { 1 };
                let h = 0.13;
                let mut p = vec![(0.0, 0.0)];
                for i in 0..n {
                    let z = h * i as f32 / n as f32;
                    let d = h / n as f32;
                    p.extend([(0.030, z), (0.055, z + d * 0.35), (0.030, z + d * 0.8)]);
                }
                p.push((0.030, h));
                b.lathe(v3(x, y, foot - h), Vec3::Z, &p, 14);
            }
        }
    }

    fn bow(&self, b: &mut Builder) {
        let h = self.width * 0.5;
        b.set(Mat::Satin, BLACK);
        let horn = |x: f32, r: f32, b: &mut Builder| {
            b.tube(
                &fillet(
                    &[
                        v3(x, -h, STRIP - 0.17),
                        v3(x, -h * 0.74, STRIP - 0.02),
                        v3(x, h * 0.74, STRIP - 0.02),
                        v3(x, h, STRIP - 0.17),
                    ],
                    0.2,
                    5,
                ),
                r,
                8,
            );
        };
        for x in [-0.15, 0.15] {
            horn(x, 0.014, b);
        }
        if b.detail > 0.2 {
            for y in [-0.27, 0.27] {
                let y = y * self.width;
                b.tube(
                    &[v3(-0.15, y, 0.09), v3(0.0, y, 0.0), v3(0.15, y, 0.09)],
                    0.011,
                    8,
                );
            }
        }
        // Carbon strips.
        b.set(Mat::Matte, 0x3a3b3d);
        for x in [-0.15, 0.15] {
            b.block(
                v3(x - 0.022, -h * 0.66, STRIP - 0.02),
                v3(x + 0.022, h * 0.66, STRIP),
                0.005,
            );
        }
    }
}

/// Round headlight on a post.  The origin is the foot, and x is forward.
pub fn roof_lamp(b: &mut Builder) {
    b.set(Mat::Matte, 0x3a3b3c);
    b.cylinder(v3(0.0, 0.0, 0.0), v3(0.0, 0.0, 0.10), 0.018, 10);
    b.block(v3(-0.03, -0.03, 0.0), v3(0.03, 0.03, 0.012), 0.003);
    b.set(Mat::Chrome, 0xb8b8b4);
    b.within(shift(0.0, 0.0, 0.215), |b| {
        b.lathe(
            v3(-0.10, 0.0, 0.0),
            Vec3::X,
            &[
                (0.0, 0.0),
                (0.045, 0.004),
                (0.09, 0.04),
                (0.112, 0.09),
                (0.122, 0.105),
                (0.122, 0.135),
                (0.112, 0.140),
                (0.106, 0.120),
            ],
            26,
        );
        b.lathe(
            v3(0.02, 0.0, 0.0),
            Vec3::X,
            &[(0.106, 0.012), (0.07, -0.02), (0.03, -0.05), (0.0, -0.055)],
            22,
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animate::{Animator, Signals};
    use rtd_core::vehicle::{Controls, VehicleState};

    #[test]
    fn strips_meet_the_wire() {
        for p in [super::super::lrv::PANTOGRAPH, super::super::emu::PANTOGRAPH] {
            let mut m = VehicleModel::default();
            let root = m.node("body", None, Affine3A::IDENTITY);
            p.build(&mut m, Detail::Traffic, root);
            let head = m.find("pantograph.head").expect("head");
            for k in 0..=10 {
                let wire = p.reach[0] + (p.reach[1] - p.reach[0]) * k as f32 / 10.0;
                let signals = Signals {
                    readings: [("pantograph".to_string(), wire)].into(),
                    ..Default::default()
                };
                let world = Animator::new(&m)
                    .update(
                        &m,
                        &VehicleState::default(),
                        &Controls::default(),
                        &signals,
                        0.0,
                    )
                    .world(&m);
                let strip = world[head].transform_point3(Vec3::Z * STRIP);
                assert!((strip.z - wire).abs() < 0.02, "{} at {wire}", strip.z);
                let level = world[head].transform_vector3(Vec3::Z);
                assert!(level.z > 0.999, "tilts at {wire}");
            }
        }
    }
}
