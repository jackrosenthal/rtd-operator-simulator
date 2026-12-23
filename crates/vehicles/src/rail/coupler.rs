//! Automatic couplers.

use std::f32::consts::PI;

use glam::{Affine3A, Vec3};

use super::{End, plain};
use crate::animate::{Input, Path};
use crate::build::{Builder, fillet, rim};
use crate::model::{Level, VehicleModel};
use crate::palette::Mat;
use crate::parts::{RUBBER, shift, v2, v3};
use crate::patch::Flat;
use crate::region::Region;

/// Coupler whose head meets the next car's at `s` = 0.  `pivot` is the anchor
/// below the floor.
pub fn light(m: &mut VehicleModel, end: End, pivot: Vec3) {
    let node = end.part(
        m,
        "coupler",
        Level::Mid,
        Affine3A::from_translation(pivot),
        |b| {
            plain(b);
            light_mesh(b, -pivot.x);
        },
    );
    swing(m, end, node);
}

pub(super) fn swing(m: &mut VehicleModel, end: End, node: usize) {
    m.drive(
        node,
        Input::Reading(end.name("coupler")),
        Path::Turn {
            axis: Vec3::Z,
            gain: 1.0,
        },
    );
}

const CAST: u32 = 0x8d8c88;

/// Cast head with a cone and a cup, seen face on.  The face is at `x`.
fn head(b: &mut Builder, x: f32, half: f32, high: f32) {
    b.set(Mat::Satin, 0x6f6e6b);
    b.block(v3(x - 0.17, -half, -high), v3(x - 0.012, half, high), 0.03);
    let face = Flat::new(v3(x - 0.012, 0.0, 0.0), Vec3::Y, Vec3::Z);
    let segs = b.segs(6, 1);
    let hole = |y: f32| {
        Region::rounded(
            v2(y - half * 0.42, -high * 0.68),
            v2(y + half * 0.42, high * 0.72),
            half * 0.16,
            segs,
        )
    };
    b.set(Mat::Satin, 0x5a5552);
    let plate = Region::rounded(v2(-half, -high), v2(half, high), 0.02, segs);
    b.sheet(
        &face,
        &plate.minus(&hole(-half * 0.48)).minus(&hole(half * 0.48)),
        0.012,
        rim(0.003, 0.014),
    );
    if b.detail < 0.35 {
        return;
    }
    // The cone stands proud on the right, and enters the other head's cup.
    b.set(Mat::Satin, 0x9a9995);
    let c = v3(x - 0.012, -half * 0.48, 0.0);
    b.lathe(
        c,
        Vec3::X,
        &[
            (half * 0.40, 0.0),
            (half * 0.36, 0.03),
            (half * 0.22, 0.055),
            (0.0, 0.06),
        ],
        20,
    );
    b.set(Mat::Matte, 0x0c0c0c);
    b.sheet(&face, &hole(half * 0.48), 0.002, rim(0.0, 0.0));
    b.set(Mat::Satin, 0x77746f);
    b.block(
        v3(x - 0.05, half * 0.40, -high * 0.3),
        v3(x - 0.004, half * 0.56, high * 0.3),
        0.01,
    );
}

fn light_mesh(b: &mut Builder, reach: f32) {
    // Shank, draft gear, and the pin at the anchor.
    b.set(Mat::Satin, CAST);
    b.cylinder(v3(0.30, 0.0, 0.0), v3(reach - 0.36, 0.0, 0.0), 0.075, 18);
    b.set(Mat::Matte, 0x222222);
    b.cylinder(v3(-0.05, 0.0, 0.0), v3(0.42, 0.0, 0.0), 0.105, 18);
    b.cylinder(v3(0.0, 0.0, -0.13), v3(0.0, 0.0, 0.13), 0.09, 16);
    b.set(Mat::Satin, 0xa8a7a2);
    b.block(
        v3(reach - 0.42, -0.10, -0.09),
        v3(reach - 0.16, 0.10, 0.09),
        0.02,
    );
    head(b, reach, 0.195, 0.115);
    if b.detail < 0.2 {
        return;
    }
    // Electric head: a gray cover that hinges up when cars couple.
    b.set(Mat::Satin, 0xb4b8bb);
    let top = [
        v2(-0.02, 0.135),
        v2(-0.03, 0.24),
        v2(-0.09, 0.285),
        v2(-0.24, 0.285),
        v2(-0.27, 0.25),
        v2(-0.27, 0.135),
    ];
    b.within(shift(reach, 0.0, 0.0), |b| {
        // The section lies in x and z; `pipe` sweeps along y.
        let section: Vec<_> = top.iter().map(|p| v2(p.x, p.y)).collect();
        b.pipe(&[v3(0.0, 0.20, 0.0), v3(0.0, -0.20, 0.0)], &section, false);
        warning(b, v3(-0.0235, 0.0, 0.19), Vec3::X);
    });
    if b.detail < 0.35 {
        return;
    }
    b.set(Mat::Satin, 0x8f908d);
    for y in [-0.225, 0.225] {
        b.block(
            v3(reach - 0.20, y - 0.012, -0.09),
            v3(reach - 0.12, y + 0.012, 0.22),
            0.006,
        );
        b.cylinder(
            v3(reach - 0.16, y - 0.02, -0.07),
            v3(reach - 0.16, y + 0.02, -0.07),
            0.035,
            14,
        );
    }
    // Centering eye below the head.
    b.cylinder(
        v3(reach - 0.09, -0.04, -0.145),
        v3(reach - 0.02, -0.04, -0.145),
        0.036,
        16,
    );
    // Hoses that loop back below the shank.
    b.set(Mat::Rubber, RUBBER);
    for (y, sag, r) in [
        (0.17f32, 0.30, 0.030),
        (-0.17, 0.26, 0.026),
        (0.10, 0.36, 0.022),
    ] {
        b.tube(
            &fillet(
                &[
                    v3(reach - 0.24, y, 0.10),
                    v3(reach - 0.36, y * 1.5, 0.06),
                    v3(reach - 0.42, y * 1.5, -sag * 0.8),
                    v3(reach - 0.70, y * 1.4, -sag),
                    v3(0.45, y * 1.6, -0.06),
                    v3(0.25, y * 1.8, 0.08),
                ],
                0.16,
                6,
            ),
            r,
            10,
        );
    }
    // Sign that keeps people from stepping between the cars.
    b.set(Mat::Satin, 0xc9c8c2);
    b.block(
        v3(reach - 0.34, 0.135, 0.10),
        v3(reach - 0.325, 0.165, 0.42),
        0.003,
    );
    b.set(Mat::Satin, 0xf2f2ec);
    b.block(
        v3(reach - 0.324, 0.02, 0.38),
        v3(reach - 0.32, 0.28, 0.48),
        0.002,
    );
    b.set(Mat::Matte, 0xb3202a);
    let f = Flat::new(v3(reach - 0.3175, 0.15, 0.43), Vec3::Y, Vec3::Z);
    for y in [-0.095, 0.095] {
        let ring =
            Region::circle(v2(y, 0.0), 0.034, 20).minus(&Region::circle(v2(y, 0.0), 0.027, 20));
        b.sheet(&f, &ring, 0.0008, rim(0.0, 0.0));
    }
    let base = shift(reach - 0.3165, 0.15, 0.43)
        * Affine3A::from_rotation_z(PI * 0.5)
        * Affine3A::from_rotation_x(PI * 0.5);
    for (text, z) in [("DO NOT", 0.013), ("CROSS", -0.017)] {
        b.set(Mat::Matte, 0x1d1d1d);
        let (r, w) = crate::cab::lettering(text, 0.019);
        b.within(base * shift(-w * 0.5, z - 0.0095, 0.0), |b| {
            b.sheet(
                &Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y),
                &r,
                0.0,
                rim(0.0, 0.0),
            );
        });
    }
}

/// Yellow triangle with a lightning bolt.
fn warning(b: &mut Builder, at: Vec3, normal: Vec3) {
    if b.detail < 0.35 {
        return;
    }
    let f = Flat::new(at, Vec3::Z.cross(normal), Vec3::Z);
    b.set(Mat::Matte, 0x151515);
    b.sheet(
        &f,
        &Region::points(&[(-0.045, -0.035), (0.045, -0.035), (0.0, 0.043)]),
        0.0008,
        rim(0.0, 0.0),
    );
    b.set(Mat::Satin, 0xf0c419);
    b.sheet(
        &f,
        &Region::points(&[(-0.037, -0.031), (0.037, -0.031), (0.0, 0.034)]),
        0.0014,
        rim(0.0, 0.0),
    );
    b.set(Mat::Matte, 0x151515);
    b.sheet(
        &f,
        &Region::points(&[
            (0.004, 0.018),
            (-0.009, -0.006),
            (-0.001, -0.005),
            (-0.004, -0.025),
            (0.010, 0.001),
            (0.002, 0.0),
        ]),
        0.002,
        rim(0.0, 0.0),
    );
}

/// Tight-lock coupler of a commuter car's cab end, and the bar between the
/// cars of a pair.
pub fn commuter(m: &mut VehicleModel, end: End) {
    const PIVOT: Vec3 = Vec3::new(-1.55, 0.0, 0.80);
    let node = end.part(
        m,
        "coupler",
        Level::Mid,
        Affine3A::from_translation(PIVOT),
        |b| {
            plain(b);
            let reach = -PIVOT.x;
            b.set(Mat::Matte, 0x3a3835);
            b.cylinder(v3(0.0, 0.0, 0.0), v3(reach - 0.30, 0.0, 0.0), 0.085, 18);
            b.block(v3(0.45, -0.22, -0.14), v3(0.75, 0.22, 0.14), 0.03);
            head(b, reach, 0.21, 0.165);
            if b.detail < 0.35 {
                return;
            }
            // Contacts for the train lines, in a box below the head.
            b.set(Mat::Steel, 0x8f8e89);
            b.block(
                v3(reach - 0.30, -0.225, -0.375),
                v3(reach - 0.02, 0.225, -0.20),
                0.015,
            );
            b.set(Mat::Steel, 0x6f6e6a);
            b.block(
                v3(reach - 0.022, -0.20, -0.355),
                v3(reach - 0.010, 0.20, -0.22),
                0.006,
            );
            for y in [-0.16, 0.16] {
                b.cylinder(
                    v3(reach - 0.26, y, -0.21),
                    v3(reach - 0.26, y, -0.06),
                    0.022,
                    10,
                );
            }
            b.set(Mat::Rubber, RUBBER);
            for (y, sag, r) in [
                (0.30f32, 0.42, 0.028),
                (-0.30, 0.38, 0.028),
                (-0.38, 0.30, 0.018),
            ] {
                b.tube(
                    &fillet(
                        &[
                            v3(reach - 0.22, y * 0.6, -0.05),
                            v3(reach - 0.38, y, -0.12),
                            v3(reach - 0.60, y, -sag),
                            v3(reach - 0.95, y * 1.2, -0.10),
                        ],
                        0.14,
                        6,
                    ),
                    r,
                    10,
                );
            }
            // Slack chain that holds the uncoupling lever.
            b.set(Mat::Steel, 0x9a978f);
            b.tube(
                &fillet(
                    &[
                        v3(reach - 0.30, 0.24, 0.10),
                        v3(reach - 0.42, 0.50, 0.02),
                        v3(reach - 0.48, 0.74, 0.12),
                    ],
                    0.1,
                    4,
                ),
                0.007,
                6,
            );
        },
    );
    swing(m, end, node);
    end.part(m, "drawbar", Level::Near, Affine3A::IDENTITY, |b| {
        b.set(Mat::Matte, 0x35332f);
        b.cylinder(v3(-24.6, 0.0, 0.80), v3(-25.95, 0.0, 0.80), 0.08, 16);
        b.block(v3(-25.2, -0.30, 0.62), v3(-24.9, 0.30, 0.98), 0.03);
        b.set(Mat::Rubber, RUBBER);
        b.mirrored(|b| {
            for (y, z, sag) in [
                (0.45f32, 0.92, 0.22),
                (0.62, 0.90, 0.30),
                (0.80, 0.94, 0.18),
            ] {
                b.tube(
                    &fillet(
                        &[
                            v3(-25.45, y, z),
                            v3(-25.62, y, z),
                            v3(-25.78, y, z - sag),
                            v3(-25.95, y, z - sag),
                        ],
                        0.08,
                        4,
                    ),
                    0.026,
                    8,
                );
            }
        });
    });
}
