//! Trucks, with wheels that turn.

use std::f32::consts::PI;

use glam::{Affine3A, Vec3};

use super::plain;
use crate::animate::{Input, Path};
use crate::build::{Builder, fillet};
use crate::bus::Detail;
use crate::model::{Level, VehicleModel};
use crate::palette::Mat;
use crate::parts::{BLACK, RUBBER, shift, v3};

/// Half the distance between the wheels' treads.
const TREAD: f32 = 0.752;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Low frame between the axle boxes, with magnetic track brakes.
    LightRail { powered: bool },
    /// Outside frame with air springs and disc brakes.
    Commuter,
}

/// Position of a truck in its parent's space.
#[derive(Clone, Copy, Debug)]
pub struct Truck<'a> {
    pub name: &'a str,
    pub parent: usize,
    /// `x` of the pivot.
    pub x: f32,
    /// Index of each axle, and its distance ahead of the pivot.
    pub axles: [(usize, f32); 2],
    pub radius: f32,
    /// -1 where the parent faces the rear of the car.
    pub spin: f32,
    pub style: Style,
}

impl Truck<'_> {
    /// Adds the truck's node, which turns with `steer`.
    pub fn build(&self, m: &mut VehicleModel, detail: Detail, steer: (Input, f32)) -> usize {
        let node = m.node(self.name, Some(self.parent), shift(self.x, 0.0, 0.0));
        m.drive(
            node,
            steer.0,
            Path::Turn {
                axis: Vec3::Z,
                gain: steer.1,
            },
        );
        for &level in detail.levels() {
            m.mesh(node, level, |b| {
                plain(b);
                match self.style {
                    Style::LightRail { powered } => self.light(b, powered),
                    Style::Commuter => self.commuter(b),
                }
            });
        }
        for (i, x) in self.axles {
            let axle = m.node(&format!("axle.{i}"), Some(node), shift(x, 0.0, self.radius));
            m.drive(
                axle,
                Input::Wheel(i),
                Path::Turn {
                    axis: Vec3::Y,
                    gain: self.spin,
                },
            );
            for &level in detail.levels() {
                if level != Level::Far {
                    m.mesh(axle, level, |b| {
                        plain(b);
                        wheelset(b, self.radius, self.style);
                    });
                }
            }
        }
        node
    }

    fn light(&self, b: &mut Builder, powered: bool) {
        let r = self.radius;
        let base = self.axles[0].1.abs();
        b.set(Mat::Matte, 0x2a2725);
        if b.detail < 0.2 {
            for y in [-0.75, 0.75] {
                b.block(
                    v3(-base - r, y - 0.07, 0.02),
                    v3(base + r, y + 0.07, r * 1.5),
                    0.0,
                );
            }
            return;
        }
        b.mirrored(|b| {
            b.set(Mat::Matte, 0x35302c);
            // Side frame outside the wheels, dropped between the axles.
            let y = 0.955;
            let path = [
                v3(base + 0.34, y, r + 0.14),
                v3(base - 0.24, y, r + 0.16),
                v3(base - 0.42, y, r - 0.02),
                v3(-base + 0.42, y, r - 0.02),
                v3(-base + 0.24, y, r + 0.16),
                v3(-base - 0.34, y, r + 0.14),
            ];
            let bar = [(-0.05, -0.07), (0.05, -0.07), (0.05, 0.07), (-0.05, 0.07)];
            let bar = bar.map(|(x, y)| glam::Vec2::new(x, y));
            b.pipe(&fillet(&path, 0.08, 3), &bar, false);
            for x in [-base, base] {
                // Axle box with chevron rubber springs.
                b.set(Mat::Matte, 0x3f3a35);
                b.block(
                    v3(x - 0.13, y - 0.085, r - 0.12),
                    v3(x + 0.13, y + 0.075, r + 0.10),
                    0.02,
                );
                b.cylinder(v3(x, y + 0.07, r), v3(x, y + 0.115, r), 0.085, 18);
                b.set(Mat::Rubber, RUBBER);
                for d in [-0.17, 0.17] {
                    b.block(
                        v3(x + d - 0.03, y - 0.07, r - 0.09),
                        v3(x + d + 0.03, y + 0.06, r + 0.13),
                        0.01,
                    );
                }
            }
            // Magnetic track brake over the rail.
            b.set(Mat::Matte, 0x4a3a30);
            b.block(v3(-0.46, 0.715, 0.022), v3(0.46, 0.795, 0.115), 0.012);
            b.set(Mat::Matte, 0x2a2725);
            for x in [-0.40, 0.40] {
                b.block(v3(x - 0.03, 0.69, 0.10), v3(x + 0.03, 0.82, 0.30), 0.01);
            }
            // Sand hose, and a cable loop.
            b.set(Mat::Rubber, RUBBER);
            if b.detail > 0.35 {
                b.tube(
                    &fillet(
                        &[
                            v3(base + 0.42, 0.80, 0.46),
                            v3(base + 0.44, 0.77, 0.25),
                            v3(base + 0.30, 0.75, 0.07),
                        ],
                        0.1,
                        4,
                    ),
                    0.018,
                    8,
                );
                b.tube(
                    &fillet(
                        &[
                            v3(0.2, 0.93, 0.50),
                            v3(0.05, 0.99, 0.24),
                            v3(-0.3, 0.98, 0.26),
                            v3(-0.4, 0.93, 0.48),
                        ],
                        0.12,
                        4,
                    ),
                    0.014,
                    8,
                );
            }
        });
        b.set(Mat::Matte, 0x2a2725);
        b.block(v3(-0.20, -0.95, 0.30), v3(0.20, 0.95, 0.52), 0.03);
        if powered && b.detail > 0.35 {
            for (k, x) in [(1.0f32, base), (-1.0, -base)] {
                // Motor along the truck, and the gear case on the axle.
                b.set(Mat::Matte, 0x3a3734);
                b.cylinder(
                    v3(x - k * 0.62, k * 0.30, r + 0.02),
                    v3(x - k * 0.16, k * 0.30, r + 0.02),
                    0.21,
                    20,
                );
                b.block(
                    v3(x - 0.19, k * 0.30 - 0.14, r - 0.21),
                    v3(x + 0.19, k * 0.30 + 0.14, r + 0.20),
                    0.05,
                );
            }
        }
        if b.detail > 0.35 {
            b.set(Mat::Matte, BLACK);
            b.lathe(
                v3(0.0, 0.0, 0.52),
                Vec3::Z,
                &[(0.52, 0.0), (0.52, 0.05), (0.40, 0.06), (0.0, 0.06)],
                28,
            );
        }
    }

    fn commuter(&self, b: &mut Builder) {
        let r = self.radius;
        let base = self.axles[0].1.abs();
        if b.detail < 0.2 {
            b.set(Mat::Matte, 0x2f2c29);
            for y in [-0.95, 0.95] {
                b.block(
                    v3(-base - r, y - 0.08, 0.12),
                    v3(base + r, y + 0.08, 0.75),
                    0.0,
                );
            }
            return;
        }
        b.mirrored(|b| {
            let y = 1.03;
            b.set(Mat::Matte, 0x3a3632);
            let path = [
                v3(base + 0.42, y, r + 0.20),
                v3(base - 0.28, y, r + 0.22),
                v3(base - 0.62, y, r - 0.02),
                v3(-base + 0.62, y, r - 0.02),
                v3(-base + 0.28, y, r + 0.22),
                v3(-base - 0.42, y, r + 0.20),
            ];
            let bar = [(-0.07, -0.09), (0.07, -0.09), (0.07, 0.09), (-0.07, 0.09)];
            let bar = bar.map(|(x, y)| glam::Vec2::new(x, y));
            b.pipe(&fillet(&path, 0.14, 4), &bar, false);
            for x in [-base, base] {
                b.set(Mat::Matte, 0x4a4540);
                b.block(
                    v3(x - 0.17, y - 0.10, r - 0.15),
                    v3(x + 0.17, y + 0.10, r + 0.11),
                    0.03,
                );
                b.cylinder(v3(x, y + 0.09, r), v3(x, y + 0.16, r), 0.105, 20);
                // Primary coil springs.
                b.set(Mat::Matte, 0x23211f);
                for d in [-0.24, 0.24] {
                    let coil: Vec<Vec3> = (0..=b.segs(40, 12))
                        .map(|i| {
                            let t = i as f32 / b.segs(40, 12) as f32;
                            let a = t * 4.5 * 2.0 * PI;
                            v3(
                                x + d + 0.055 * a.cos(),
                                y + 0.055 * a.sin(),
                                r - 0.08 + 0.21 * t,
                            )
                        })
                        .collect();
                    if b.detail > 0.6 {
                        b.tube(&coil, 0.012, 6);
                    } else {
                        b.cylinder(v3(x + d, y, r - 0.08), v3(x + d, y, r + 0.13), 0.062, 10);
                    }
                }
            }
            // Air spring and lateral damper.
            b.set(Mat::Rubber, RUBBER);
            b.lathe(
                v3(0.0, y - 0.02, r + 0.07),
                Vec3::Z,
                &[
                    (0.22, 0.0),
                    (0.27, 0.05),
                    (0.29, 0.12),
                    (0.27, 0.19),
                    (0.20, 0.24),
                    (0.0, 0.24),
                ],
                24,
            );
            b.set(Mat::Matte, 0x55504a);
            b.cylinder(
                v3(0.34, y + 0.11, r + 0.02),
                v3(0.80, y + 0.11, r + 0.30),
                0.032,
                10,
            );
            b.set(Mat::Rubber, RUBBER);
            if b.detail > 0.35 {
                b.tube(
                    &fillet(
                        &[
                            v3(-0.30, y, r + 0.28),
                            v3(-0.45, y + 0.10, r - 0.10),
                            v3(-0.75, y + 0.08, r + 0.02),
                        ],
                        0.1,
                        4,
                    ),
                    0.016,
                    8,
                );
            }
        });
        b.set(Mat::Matte, 0x2a2725);
        b.block(v3(-0.26, -1.0, r - 0.08), v3(0.26, 1.0, r + 0.12), 0.03);
        if b.detail > 0.35 {
            for (k, x) in [(1.0f32, base), (-1.0, -base)] {
                b.set(Mat::Matte, 0x36332f);
                b.cylinder(
                    v3(x - k * 0.42, -0.28, r + 0.02),
                    v3(x - k * 0.42, 0.34, r + 0.02),
                    0.23,
                    20,
                );
                b.block(
                    v3(x - 0.22, 0.34, r - 0.24),
                    v3(x + 0.22, 0.52, r + 0.22),
                    0.05,
                );
            }
        }
    }
}

/// Two wheels with flanges on an axle along y, centered on the origin.
fn wheelset(b: &mut Builder, r: f32, style: Style) {
    b.set(Mat::Matte, 0x3a3531);
    b.cylinder(v3(0.0, -0.95, 0.0), v3(0.0, 0.95, 0.0), 0.075, 12);
    let web = match style {
        Style::LightRail { .. } => 0.17,
        Style::Commuter => 0.14,
    };
    let sides = b.segs(44, 14);
    for side in [-1.0f32, 1.0] {
        // From the back of the flange out to the face.
        let xf = if side > 0.0 {
            Affine3A::IDENTITY
        } else {
            Affine3A::from_rotation_z(PI)
        };
        b.within(xf, |b| {
            let o = v3(0.0, TREAD, 0.0);
            b.set(Mat::Alloy, 0xb9b4ac);
            let tread = [
                (r - 0.055, -0.069),
                (r + 0.018, -0.066),
                (r + 0.027, -0.054),
                (r + 0.018, -0.040),
                (r + 0.002, -0.030),
                (r, 0.0),
                (r - 0.003, 0.060),
                (r - 0.008, 0.066),
            ];
            b.lathe_exact(o, Vec3::Y, &tread, sides, 0.0);
            b.set(Mat::Matte, 0x4b443d);
            let face = [
                (r - 0.008, 0.066),
                (r - 0.055, 0.066),
                (r - 0.062, 0.030),
                (r - 0.11, 0.022),
                (web, 0.020),
                (web - 0.03, 0.055),
                (0.09, 0.062),
                (0.085, 0.085),
                (0.0, 0.085),
            ];
            b.lathe_exact(o, Vec3::Y, &face, sides, 0.0);
            if b.detail > 0.35 {
                // Bolts of the resilient tire clamp show that the wheel turns.
                b.set(Mat::Matte, 0x6a625a);
                let n = 8;
                for i in 0..n {
                    let a = i as f32 / n as f32 * 2.0 * PI;
                    let q = v3(a.cos(), 0.0, a.sin()) * (web + 0.035);
                    b.lathe_exact(
                        o + q + v3(0.0, 0.018, 0.0),
                        Vec3::Y,
                        &[(0.014, 0.0), (0.014, 0.014), (0.0, 0.014)],
                        6,
                        0.0,
                    );
                }
                b.lathe_exact(
                    o,
                    Vec3::NEG_Y,
                    &[(r - 0.055, 0.069), (0.09, 0.05), (0.0, 0.05)],
                    sides,
                    0.0,
                );
            }
        });
    }
    if b.detail > 0.35 && matches!(style, Style::Commuter) {
        b.set(Mat::Steel, 0xb0aaa2);
        for y in [-0.42, 0.06] {
            b.cylinder(v3(0.0, y, 0.0), v3(0.0, y + 0.09, 0.0), 0.27, 28);
        }
    }
}
