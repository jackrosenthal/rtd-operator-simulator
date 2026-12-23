//! Bicycles, motorcycles, and scooters, with riders.

use std::f32::consts::TAU;

use glam::{Affine3A, Vec2, Vec3};

use super::figure::{self, Look, limb};
use super::mesh::pod;
use super::{Kit, Lamp, SHINY, Spot};
use crate::build::Builder;
use crate::palette::Mat;
use crate::parts::v3;

/// Steps in one turn of the pedals.
pub const PHASES: usize = 12;

/// Wheel at the origin, turning about y.
pub fn wheel(b: &mut Builder, radius: f32, width: f32) {
    let h = width * 0.5;
    let sides = b.segs(40, 14);
    let thin = width < 0.045;
    let rim = radius - if thin { width } else { width * 0.75 };
    b.set(Mat::Rubber, 0x1a1a1b);
    let mut tire = vec![(rim, -h * 0.7)];
    for i in 0..=6 {
        let (s, c) = ((i as f32 / 6.0 - 0.5) * std::f32::consts::PI).sin_cos();
        tire.push((rim + (radius - rim) * (0.35 + 0.65 * c), s * h));
    }
    tire.push((rim, h * 0.7));
    b.lathe_exact(Vec3::ZERO, Vec3::Y, &tire, sides, 0.0);
    let lip = if thin { 0.018 } else { 0.03 };
    b.set(Mat::Alloy, if thin { 0x2c2d30 } else { 0x9a9da0 });
    let band = [
        (rim - lip, h * 0.5),
        (rim - lip, -h * 0.5),
        (rim, -h * 0.72),
    ];
    b.lathe_exact(Vec3::ZERO, Vec3::Y, &band, sides, 0.0);
    b.lathe_exact(
        Vec3::ZERO,
        Vec3::Y,
        &[(rim, h * 0.72), (rim - lip, h * 0.5)],
        sides,
        0.0,
    );
    if radius < 0.15 {
        for side in [Vec3::Y, Vec3::NEG_Y] {
            b.lathe_exact(
                side * h * 0.3,
                side,
                &[(rim, 0.0), (0.0, 0.006)],
                sides,
                0.0,
            );
        }
        return;
    }
    let count = match (thin, b.detail > 0.5) {
        (true, true) => 24,
        (true, false) => 12,
        _ => 10,
    };
    let t = if thin { 0.0016 } else { 0.011 };
    b.set(Mat::Alloy, if thin { 0xb8babc } else { 0x8c8f92 });
    for i in 0..count {
        let a = i as f32 / count as f32 * TAU;
        let d = v3(a.cos(), 0.0, a.sin());
        let n = v3(-a.sin(), 0.0, a.cos()) * t;
        let y = if i % 2 == 0 {
            h * 0.8 + 0.012
        } else {
            -h * 0.8 - 0.012
        };
        let (p, q) = (d * 0.025 + Vec3::Y * y, d * (rim - lip));
        for s in [1.0f32, -1.0] {
            b.quad([p - n * s, q - n * s, q + n * s, p + n * s]);
        }
    }
    b.cylinder(
        -Vec3::Y * (h + 0.02),
        Vec3::Y * (h + 0.02),
        if thin { 0.022 } else { 0.05 },
        12,
    );
}

fn knee(hip: Vec3, foot: Vec3, thigh: f32, shin: f32) -> Vec3 {
    let d = foot - hip;
    let l = d.length().min(thigh + shin - 1e-3);
    let along = (thigh * thigh - shin * shin + l * l) / (2.0 * l);
    let out = (thigh * thigh - along * along).max(0.0).sqrt();
    let dir = d.normalize();
    let fore = (Vec3::X - dir * dir.x).normalize_or(Vec3::Z);
    hip + dir * along + fore * out
}

fn leg(b: &mut Builder, hip: Vec3, ankle: Vec3, l: &Look, bare: bool) {
    let k = knee(hip, ankle, 0.43, 0.44);
    b.set(Mat::Matte, l.legs);
    limb(b, &[hip, hip.lerp(k, 0.5), k], &[0.085, 0.075, 0.058]);
    b.set(Mat::Matte, if bare { l.skin } else { l.legs });
    limb(b, &[k, k.lerp(ankle, 0.35), ankle], &[0.055, 0.055, 0.038]);
    b.set(Mat::Matte, 0x202226);
    pod(b, ankle + v3(0.05, 0.0, -0.05), v3(0.13, 0.045, 0.04), 2.8);
}

fn trunk(b: &mut Builder, hip: Vec3, neck: Vec3, l: &Look, wide: f32) {
    b.set(Mat::Matte, l.top);
    let c = (hip + neck) * 0.5;
    let up = neck - hip;
    let turn = glam::Quat::from_rotation_arc(Vec3::Z, up.normalize());
    let xf = Affine3A::from_rotation_translation(turn, c);
    let h = up.length() * 0.5;
    b.within(xf, |b| {
        pod(
            b,
            v3(0.0, 0.0, -0.02),
            v3(0.115, 0.15 * wide, h + 0.06),
            2.7,
        );
        pod(b, v3(0.0, 0.0, h * 0.62), v3(0.1, 0.2 * wide, 0.12), 2.6);
    });
}

fn arm(b: &mut Builder, shoulder: Vec3, elbow: Vec3, hand: Vec3, l: &Look, gloves: bool) {
    b.set(Mat::Matte, l.top);
    limb(
        b,
        &[shoulder, elbow, elbow.lerp(hand, 0.85)],
        &[0.055, 0.046, 0.036],
    );
    b.set(Mat::Matte, if gloves { 0x17181a } else { l.skin });
    pod(b, hand, v3(0.05, 0.035, 0.035), 2.2);
}

fn spots(kit: &mut Kit, r: f32, axles: [f32; 2]) {
    for (i, s) in axles.into_iter().enumerate() {
        kit.wheels.push(Spot {
            at: v3(-s, 0.0, r),
            steers: i == 0,
            left: true,
        });
    }
}

/// Small lamp facing forward or back.
fn lamp(kit: &mut Kit, which: Lamp, at: Vec3, r: f32, front: bool) {
    let axis = if front { Vec3::X } else { Vec3::NEG_X };
    let r = r * kit.pick([1.0, 1.1, 1.6, 2.4]);
    let (mat, color) = if front {
        (Mat::LampHeadlight, 0xd8dee2)
    } else {
        (Mat::LampRed, 0x8c0b10)
    };
    kit.b.set(SHINY, color);
    kit.b
        .lathe(at, axis, &[(r, 0.0), (r * 0.8, 0.01), (0.0, 0.014)], 14);
    kit.lamp(which, |b| {
        b.set(mat, 0xffffff);
        b.lathe_exact(at + axis * 0.017, axis, &[(r, 0.0), (0.0, 0.002)], 10, 0.0);
    });
}

#[derive(Clone, Copy)]
pub enum Bike {
    /// Drop bars and a low back.
    Road,
    /// Flat bars, fenders, and panniers.
    Commuter,
    /// Wide tires and a backpack.
    Mountain,
}

pub fn bicycle(kit: &mut Kit, kind: Bike, l: &Look) {
    let r = 0.34;
    spots(kit, r, [0.35, 1.43]);
    let (front, back) = (v3(-0.35, 0.0, r), v3(-1.43, 0.0, r));
    let crank = v3(-0.99, 0.0, 0.29);
    let seat = v3(-1.17, 0.0, 0.93);
    let head = v3(-0.53, 0.0, 0.86);
    let low = v3(-0.505, 0.0, 0.72);
    let b = &mut kit.b;
    b.set(Mat::Gloss, 0xffffff);
    let t = if matches!(kind, Bike::Mountain) {
        0.021
    } else {
        0.016
    };
    b.tube(&[head - v3(0.0, 0.0, 0.06), seat.lerp(crank, 0.22)], t, 8);
    b.tube(&[low, crank], t * 1.25, 8);
    b.tube(&[head, low], t * 1.2, 8);
    b.tube(&[seat - v3(0.0, 0.0, 0.05), crank], t, 8);
    b.mirrored(|b| {
        let y = Vec3::Y * 0.055;
        b.tube(&[seat.lerp(crank, 0.24), back + y], 0.008, 6);
        b.tube(&[crank + y * 0.5, back + y], 0.009, 6);
        b.tube(
            &[
                low + y * 0.4,
                low + y * 0.9 - v3(-0.02, 0.0, 0.06),
                front + y,
            ],
            0.011,
            6,
        );
    });
    b.set(Mat::Matte, 0x141517);
    pod(b, seat + v3(-0.01, 0.0, 0.03), v3(0.13, 0.065, 0.028), 2.6);
    let (bar, elbow, neck) = match kind {
        Bike::Road => (
            v3(-0.42, 0.2, 0.99),
            v3(-0.62, 0.23, 1.13),
            v3(-0.72, 0.0, 1.42),
        ),
        Bike::Commuter => (
            v3(-0.55, 0.27, 1.03),
            v3(-0.74, 0.3, 1.14),
            v3(-0.92, 0.0, 1.49),
        ),
        Bike::Mountain => (
            v3(-0.5, 0.33, 1.0),
            v3(-0.66, 0.36, 1.14),
            v3(-0.82, 0.0, 1.46),
        ),
    };
    b.tube(&[head, v3(-0.5, 0.0, bar.z)], 0.014, 6);
    b.mirrored(|b| match kind {
        Bike::Road => b.tube(
            &[
                v3(-0.5, 0.0, bar.z),
                v3(-0.5, 0.18, bar.z),
                v3(-0.4, 0.21, bar.z + 0.01),
                v3(-0.37, 0.21, bar.z - 0.09),
                v3(-0.47, 0.21, bar.z - 0.13),
            ],
            0.013,
            6,
        ),
        _ => b.tube(
            &[v3(-0.5, 0.0, bar.z), bar + v3(-0.03, 0.06, 0.0)],
            0.013,
            6,
        ),
    });
    if matches!(kind, Bike::Commuter) {
        b.set(Mat::Satin, 0x1b1c1e);
        for (c, from, to) in [(front, 0.3f32, 2.6f32), (back, 0.2, 3.0)] {
            let arc: Vec<Vec3> = (0..=8)
                .map(|i| {
                    let a = from + (to - from) * i as f32 / 8.0;
                    c + v3(a.cos(), 0.0, a.sin()) * (r + 0.025)
                })
                .collect();
            let section = [
                Vec2::new(-0.025, -0.002),
                Vec2::new(0.025, -0.002),
                Vec2::new(0.025, 0.002),
                Vec2::new(-0.025, 0.002),
            ];
            b.pipe(&arc, &section, false);
        }
        b.set(Mat::Matte, 0x8a2b1f);
        b.mirrored(|b| b.block(v3(-1.62, 0.07, 0.42), v3(-1.3, 0.2, 0.76), 0.03));
    }
    let hip = seat + v3(0.0, 0.0, 0.1);
    trunk(b, hip, neck, l, 1.0);
    b.mirrored(|b| {
        arm(
            b,
            neck + v3(-0.02, 0.17, -0.04),
            elbow,
            bar + v3(0.0, 0.0, 0.02),
            l,
            true,
        )
    });
    let skull = neck + v3(0.09, 0.0, 0.17);
    figure::head(b, skull, l);
    figure::helmet(b, skull, l.top ^ 0x002030, false);
    if matches!(kind, Bike::Mountain) {
        b.set(Mat::Matte, 0x3c4a2f);
        let c = hip.lerp(neck, 0.62) + v3(-0.17, 0.0, 0.07);
        b.within(
            Affine3A::from_translation(c) * Affine3A::from_rotation_y(0.7),
            |b| pod(b, Vec3::ZERO, v3(0.1, 0.15, 0.23), 3.2),
        );
    }
    let bare = !matches!(kind, Bike::Commuter);
    kit.phases = (0..PHASES)
        .map(|i| {
            let mut b = Builder::new(kit.b.detail);
            let a = i as f32 / PHASES as f32 * TAU;
            for side in [1.0f32, -1.0] {
                let (s, c) = (a + if side > 0.0 { 0.0 } else { TAU * 0.5 }).sin_cos();
                let pedal = crank + v3(s * 0.17, side * 0.11, c * 0.17);
                b.set(Mat::Alloy, 0x6d7073);
                b.tube(
                    &[crank + Vec3::Y * side * 0.06, pedal - Vec3::Y * side * 0.04],
                    0.011,
                    5,
                );
                leg(
                    &mut b,
                    hip + v3(0.0, side * 0.09, -0.03),
                    pedal + v3(-0.05, 0.0, 0.1),
                    l,
                    bare,
                );
            }
            b.set(Mat::Alloy, 0x55585b);
            b.lathe(
                crank - Vec3::Y * 0.05,
                Vec3::NEG_Y,
                &[(0.09, 0.0), (0.0, 0.003)],
                18,
            );
            b.lathe(
                crank - Vec3::Y * 0.053,
                Vec3::Y,
                &[(0.09, 0.0), (0.0, 0.003)],
                18,
            );
            b.mesh
        })
        .collect();
    lamp(kit, Lamp::Head, v3(-0.42, 0.0, 0.93), 0.022, true);
    lamp(kit, Lamp::Tail, seat + v3(-0.1, 0.0, -0.1), 0.02, false);
}

pub fn scooter(kit: &mut Kit, l: &Look) {
    let r = 0.11;
    spots(kit, r, [0.13, 1.08]);
    let b = &mut kit.b;
    b.set(Mat::Gloss, 0xffffff);
    b.block(v3(-0.98, -0.085, 0.11), v3(-0.3, 0.085, 0.165), 0.02);
    b.tube(&[v3(-0.13, 0.0, 0.2), v3(-0.27, 0.0, 1.06)], 0.022, 10);
    b.pipe(
        &[
            v3(-0.34, 0.0, 0.14),
            v3(-0.2, 0.0, 0.27),
            v3(-0.14, 0.0, 0.26),
        ],
        &[
            Vec2::new(-0.035, -0.02),
            Vec2::new(0.035, -0.02),
            Vec2::new(0.035, 0.02),
            Vec2::new(-0.035, 0.02),
        ],
        false,
    );
    b.set(Mat::Matte, 0x141517);
    b.tube(&[v3(-0.27, -0.24, 1.06), v3(-0.27, 0.24, 1.06)], 0.015, 8);
    b.block(v3(-0.95, -0.075, 0.165), v3(-0.36, 0.075, 0.169), 0.0);
    b.mirrored(|b| {
        b.block(v3(-0.2, 0.05, 0.08), v3(-0.08, 0.065, 0.24), 0.005);
        b.block(v3(-1.12, 0.045, 0.08), v3(-0.98, 0.06, 0.17), 0.005);
    });
    let hip = v3(-0.72, 0.0, 0.92);
    let neck = v3(-0.62, 0.0, 1.42);
    trunk(b, hip, neck, l, 1.0);
    leg(
        b,
        hip + v3(0.0, 0.08, -0.02),
        v3(-0.5, 0.01, 0.24),
        l,
        false,
    );
    leg(
        b,
        hip + v3(0.0, -0.08, -0.02),
        v3(-0.82, -0.02, 0.24),
        l,
        false,
    );
    b.mirrored(|b| {
        arm(
            b,
            neck + v3(-0.01, 0.18, -0.05),
            v3(-0.55, 0.26, 1.13),
            v3(-0.28, 0.2, 1.08),
            l,
            false,
        );
    });
    figure::head(b, neck + v3(0.03, 0.0, 0.2), l);
    lamp(kit, Lamp::Head, v3(-0.235, 0.0, 0.98), 0.02, true);
    lamp(kit, Lamp::Tail, v3(-1.13, 0.0, 0.18), 0.018, false);
}

pub fn motorcycle(kit: &mut Kit, sport: bool, l: &Look) {
    let r = 0.31;
    spots(kit, r, [0.33, 1.82]);
    let (front, back) = (v3(-0.33, 0.0, r), v3(-1.82, 0.0, r));
    let b = &mut kit.b;
    b.set(Mat::Satin, 0x2a2b2e);
    b.mirrored(|b| {
        b.set(Mat::Chrome, 0xc8c8c8);
        b.tube(&[front + v3(0.0, 0.1, 0.0), v3(-0.62, 0.1, 0.82)], 0.022, 8);
        b.set(Mat::Matte, 0x1a1b1d);
        b.tube(&[back + v3(0.0, 0.1, 0.0), v3(-1.3, 0.1, 0.42)], 0.025, 6);
        b.tube(
            &[back + v3(0.05, 0.12, 0.05), v3(-1.62, 0.12, 0.62)],
            0.028,
            8,
        );
    });
    // Engine, exhaust, and tank.
    b.set(Mat::Alloy, 0x86898c);
    pod(b, v3(-1.02, 0.0, 0.36), v3(0.24, 0.15, 0.15), 3.5);
    b.within(
        Affine3A::from_translation(v3(-0.92, 0.0, 0.52)) * Affine3A::from_rotation_y(0.3),
        |b| {
            for i in 0..5 {
                let z = i as f32 * 0.035 - 0.07;
                b.block(v3(-0.08, -0.11, z), v3(0.08, 0.11, z + 0.02), 0.0);
            }
        },
    );
    b.set(Mat::Chrome, 0xd8d8d8);
    b.tube(
        &[
            v3(-0.82, -0.14, 0.5),
            v3(-0.78, -0.17, 0.32),
            v3(-1.1, -0.19, 0.24),
            v3(-1.95, -0.2, 0.28),
        ],
        0.035,
        10,
    );
    b.set(Mat::Gloss, 0xffffff);
    pod(b, v3(-0.96, 0.0, 0.75), v3(0.27, 0.14, 0.12), 2.6);
    let fender = |b: &mut Builder, c: Vec3, from: f32, to: f32, w: f32| {
        let arc: Vec<Vec3> = (0..=8)
            .map(|i| {
                let a = from + (to - from) * i as f32 / 8.0;
                c + v3(a.cos(), 0.0, a.sin()) * (r + 0.035)
            })
            .collect();
        let section = [
            Vec2::new(-w, -0.01),
            Vec2::new(w, -0.01),
            Vec2::new(w * 0.7, 0.02),
            Vec2::new(-w * 0.7, 0.02),
        ];
        b.pipe(&arc, &section, true);
    };
    fender(b, front, 0.6, 2.5, 0.07);
    fender(b, back, 0.9, 3.0, 0.09);
    let (hip, neck, hand, foot) = if sport {
        b.within(
            Affine3A::from_translation(v3(-0.55, 0.0, 0.78)) * Affine3A::from_rotation_y(0.45),
            |b| pod(b, Vec3::ZERO, v3(0.3, 0.155, 0.13), 2.3),
        );
        b.mirrored(|b| {
            b.within(
                Affine3A::from_translation(v3(-0.92, 0.13, 0.5)) * Affine3A::from_rotation_y(0.35),
                |b| pod(b, Vec3::ZERO, v3(0.36, 0.035, 0.17), 3.0),
            );
        });
        pod(b, v3(-1.75, 0.0, 0.86), v3(0.25, 0.1, 0.06), 2.6);
        b.set(SHINY, 0x20262a);
        b.within(
            Affine3A::from_translation(v3(-0.55, 0.0, 0.95)) * Affine3A::from_rotation_y(0.7),
            |b| pod(b, Vec3::ZERO, v3(0.17, 0.12, 0.05), 2.3),
        );
        (
            v3(-1.42, 0.0, 0.84),
            v3(-1.0, 0.0, 1.13),
            v3(-0.66, 0.27, 0.9),
            v3(-1.36, 0.17, 0.4),
        )
    } else {
        (
            v3(-1.4, 0.0, 0.76),
            v3(-1.24, 0.0, 1.16),
            v3(-0.82, 0.36, 1.0),
            v3(-0.85, 0.24, 0.34),
        )
    };
    b.set(Mat::Matte, 0x161719);
    pod(b, hip + v3(-0.06, 0.0, -0.1), v3(0.33, 0.13, 0.06), 2.8);
    if !sport {
        b.set(Mat::Chrome, 0xd0d0d0);
        b.mirrored(|b| {
            b.tube(
                &[
                    v3(-0.62, 0.0, 0.86),
                    v3(-0.66, 0.2, 0.99),
                    hand + v3(-0.02, 0.05, 0.0),
                ],
                0.013,
                6,
            );
        });
        pod(b, v3(-0.5, 0.0, 0.78), v3(0.09, 0.095, 0.095), 2.2);
    }
    b.set(Mat::Matte, 0x17181a);
    b.mirrored(|b| {
        let m = hand + v3(0.04, 0.03, 0.17);
        b.tube(&[hand, m], 0.006, 5);
        pod(b, m, v3(0.012, 0.05, 0.032), 2.6);
    });
    trunk(b, hip, neck, l, 1.08);
    b.mirrored(|b| {
        let shoulder = neck + v3(-0.03, 0.18, -0.05);
        let elbow = shoulder.lerp(hand, 0.5) + v3(-0.03, 0.05, -0.06);
        arm(b, shoulder, elbow, hand, l, true);
        leg(b, hip + v3(0.02, 0.1, -0.02), foot, l, false);
    });
    let skull = neck + v3(if sport { 0.1 } else { 0.04 }, 0.0, 0.16);
    figure::helmet(b, skull, if sport { 0xe4e4e2 } else { 0x15161a }, true);
    let nose = if sport {
        v3(-0.295, 0.0, 0.70)
    } else {
        v3(-0.405, 0.0, 0.79)
    };
    lamp(kit, Lamp::Head, nose, 0.075, true);
    lamp(kit, Lamp::Tail, v3(-2.02, 0.0, 0.72), 0.045, false);
    let turn = |b: &mut Builder| {
        for (x, z) in [(-0.5, 0.72), (-1.98, 0.66)] {
            b.mirrored(|b| pod(b, v3(x, 0.19, z), v3(0.03, 0.028, 0.028), 2.0));
        }
    };
    kit.b.set(SHINY, 0xb4560c);
    turn(&mut kit.b);
    super::truck::flank(kit, |b| {
        b.set(Mat::LampAmber, 0xffffff);
        turn(b);
    });
    kit.plate(v3(-2.12, 0.0, 0.52), false);
    kit.beam = Some(v3(-0.4, 0.0, 0.79));
    kit.glow = Some(v3(-2.3, 0.0, 0.72));
}
