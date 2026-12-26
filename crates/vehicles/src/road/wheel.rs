//! Road wheels.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};

use super::SHINY;
use crate::build::{Builder, rim};
use crate::palette::Mat;
use crate::parts::{self, Rims, v3};
use crate::patch::Flat;
use crate::region::Region;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rim {
    /// Alloy with this many spokes.
    Alloy(u8),
    /// Alloy with dark pockets and bright faces, in pairs of spokes.
    Twin(u8),
    /// Black alloy for rough roads.
    Black(u8),
    /// Plastic cover over a steel wheel.
    Cover,
    /// Bare steel, as on work vans and police cars.
    Steel,
    /// Heavy truck, one tire or two.
    Truck { dual: bool },
}

/// Wheel at the origin with the outer face toward +y.
pub fn wheel(b: &mut Builder, radius: f32, width: f32, kind: Rim) {
    if let Rim::Truck { dual } = kind {
        // Tread grooves cost more than they show from a traffic lane away.
        b.detail = b.detail.min(0.5);
        parts::wheel(b, radius, dual, Rims::Aluminum);
        return;
    }
    let near = b.detail > 0.5;
    let sides = b.segs(44, 14);
    let rr = radius
        * if matches!(kind, Rim::Steel | Rim::Cover) {
            0.62
        } else {
            0.68
        };
    let h = width * 0.5;
    b.set(Mat::Rubber, 0x1d1d1e);
    let tire: &[(f32, f32)] = &[
        (rr, -h + 0.02),
        (radius - 0.035, -h),
        (radius - 0.01, -h + 0.016),
        (radius, -h + 0.035),
        (radius, h - 0.035),
        (radius - 0.01, h - 0.016),
        (radius - 0.035, h),
        (rr + 0.012, h - 0.004),
        (rr, h - 0.016),
    ];
    b.lathe_exact(Vec3::ZERO, Vec3::Y, tire, sides, 0.0);
    let (face, pocket) = match kind {
        Rim::Black(_) => ((SHINY, 0x1a1b1d), 0x070708),
        Rim::Steel => ((Mat::Satin, 0x23252a), 0x08080a),
        Rim::Cover => ((Mat::Satin, 0x95989b), 0x08090a),
        _ => ((Mat::Satin, 0x9fa3a7), 0x08090a),
    };
    let disc = h - 0.022;
    b.set(Mat::Matte, pocket);
    b.lathe_exact(
        Vec3::ZERO,
        Vec3::Y,
        &[(rr - 0.012, disc - 0.05), (0.0, disc - 0.05)],
        sides,
        0.0,
    );
    // A cover sits deeper than the steel lip, in the shade.
    b.set(face.0, if kind == Rim::Cover { 0x3c3e40 } else { face.1 });
    b.lathe_exact(
        Vec3::ZERO,
        Vec3::Y,
        &[
            (rr + 0.004, h - 0.012),
            (rr - 0.004, h - 0.006),
            (rr - 0.014, h - 0.014),
            (rr - 0.02, disc - 0.05),
        ],
        sides,
        0.0,
    );
    let frame = Flat::new(v3(0.0, disc, 0.0), Vec3::NEG_X, Vec3::Z);
    let (n, share, pairs) = match kind {
        Rim::Alloy(n) | Rim::Black(n) => (n, 0.24, false),
        Rim::Twin(n) => (n, 0.36, true),
        Rim::Cover => (8, 0.62, false),
        _ => (12, 0.6, false),
    };
    let hub = rr * 0.27;
    let edge = rr - 0.012;
    let mut plate = Region::circle(Vec2::ZERO, edge, sides);
    let step = TAU / f32::from(n);
    for i in 0..n {
        let a = (f32::from(i) + 0.5) * step;
        let open = step * (1.0 - share) * 0.5;
        let at = |r: f32, a: f32| Vec2::from_angle(a) * r;
        let hole = match kind {
            Rim::Steel => Region::circle(at(rr * 0.72, a), rr * 0.085, 8),
            Rim::Cover => Region::polygon([
                at(rr * 0.62, a - open),
                at(rr * 0.88, a - open),
                at(rr * 0.9, a),
                at(rr * 0.88, a + open),
                at(rr * 0.62, a + open),
            ]),
            _ => Region::polygon([
                at(hub * 1.25, a - open * 0.7),
                at(edge - 0.022, a - open * 1.1),
                at(edge - 0.014, a),
                at(edge - 0.022, a + open * 1.1),
                at(hub * 1.25, a + open * 0.7),
            ]),
        };
        plate = plate.minus(&hole);
        if pairs {
            let a = a + step * 0.5;
            let w = step * 0.055;
            plate = plate.minus(&Region::polygon([
                at(hub * 1.9, a - w),
                at(edge - 0.03, a - w * 1.3),
                at(edge - 0.03, a + w * 1.3),
                at(hub * 1.9, a + w),
            ]));
        }
    }
    b.set(face.0, face.1);
    let depth = if near {
        rim(0.004, 0.025)
    } else {
        rim(0.0, 0.0)
    };
    b.sheet(&frame, &plate, 0.0, depth);
    b.set(face.0, if kind == Rim::Steel { 0x3a3c40 } else { face.1 });
    let o = v3(0.0, disc, 0.0);
    b.lathe(
        o,
        Vec3::Y,
        &[(hub * 0.8, -0.002), (hub * 0.68, 0.012), (0.0, 0.015)],
        16,
    );
    if near && kind != Rim::Cover {
        b.set(Mat::Chrome, 0x9a9a9a);
        for i in 0..5 {
            let d = Vec2::from_angle(i as f32 / 5.0 * TAU + 0.3) * hub * 1.05;
            b.lathe_exact(
                o + v3(d.x, 0.0, d.y),
                Vec3::Y,
                &[(0.01, 0.0), (0.009, 0.008), (0.0, 0.009)],
                6,
                0.0,
            );
        }
    }
}

/// Flat stand-in, part of a distant body.
pub fn dark(b: &mut Builder, at: Vec3, radius: f32, width: f32, left: bool, sides: u32) {
    let y = if left { Vec3::Y } else { Vec3::NEG_Y };
    let h = width * 0.5;
    b.set(Mat::Rubber, 0x1a1a1b);
    b.lathe_exact(
        at - y * h,
        y,
        &[(radius, 0.0), (radius, width), (radius * 0.66, width)],
        sides,
        0.0,
    );
    b.set(Mat::Satin, 0x8a8d90);
    b.lathe_exact(
        at + y * h,
        y,
        &[(radius * 0.66, 0.0), (0.0, 0.004)],
        sides,
        0.0,
    );
}
