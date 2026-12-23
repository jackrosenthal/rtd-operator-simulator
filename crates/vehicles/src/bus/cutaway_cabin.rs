//! Passenger cabin of the cutaways.
//!
//! The seats' colors come from a view through the lift door of 416V, and the
//! layout from StarTrans's plan for 12 riders and two wheelchairs.  No photo
//! of the rest of an RTD cutaway's cabin is known.

use glam::{Affine3A, Vec2, Vec3};
use rtd_core::vehicle::VehicleSpec;
use rtd_passengers::{Doorway, Interior, SeatKind, SecurementArea};

use super::Detail;
use super::cutaway::{CAP, FLOOR, HALF, HEAD, Plan, SILL};
use crate::build::{Builder, rim};
use crate::interior::*;
use crate::model::{Beam, Level, VehicleModel};
use crate::palette::{self, Mat};
use crate::parts::*;
use crate::patch::Flat;
use crate::region::Region;

const WALL: f32 = 1.17;
const BACK: f32 = 7.22;
const TOP: f32 = 2.74;
/// Header over the windshield, which closes the cap.
const HEADER: f32 = 1.80;
/// Inner edge of the entry's stepwell.
const WELL: f32 = -0.60;
/// Rear edge of the operator's floor.
pub(super) const DRIVER: f32 = 2.42;
const GRAY: u32 = 0xc4c6c4;

fn seating(p: &Plan) -> Seating {
    let mut out = Seating::default();
    let mut row = |s: f32, side: f32| {
        out.pair(
            s,
            side,
            FLOOR,
            WALL,
            SeatStyle::Van,
            SeatKind::Regular,
            false,
        );
    };
    for s in [3.42, 4.20, 4.98] {
        row(s, 1.0);
    }
    for s in if p.access {
        [5.10, 5.88, 6.66]
    } else {
        [3.42, 4.20, 4.98]
    } {
        row(s, -1.0);
    }
    out
}

fn securements(p: &Plan) -> [Vec3; 2] {
    if p.access {
        [at(5.95, 0.72, FLOOR), at(6.75, 0.72, FLOOR)]
    } else {
        [at(6.10, 0.72, FLOOR), at(6.55, -0.05, FLOOR)]
    }
}

pub(super) fn build(m: &mut VehicleModel, spec: &VehicleSpec, p: &Plan, detail: Detail) {
    let seating = seating(p);
    m.interior = layout(spec, p, &seating);
    m.images = palette::images((detail == Detail::Player).then(|| &*super::cutaway_cab::ART));
    let cabin = m.node("interior", Some(0), Affine3A::IDENTITY);
    let lights = m.node("lamp.interior", Some(0), Affine3A::IDENTITY);
    for &level in detail.levels() {
        if level == Level::Far {
            continue;
        }
        m.mesh(cabin, level, |b| {
            b.sky = 90;
            seating.build(b);
            room(b, spec, p, level);
        });
        m.mesh(lights, level, |b| {
            b.sky = 60;
            b.set(Mat::LampCeiling, 0xffffff);
            for s in LIGHTS {
                for y in [-0.55f32, 0.55] {
                    b.block(
                        at(s + 0.10, y - 0.05, TOP - 0.012),
                        at(s - 0.10, y + 0.05, TOP),
                        0.004,
                    );
                }
            }
        });
    }
    let n = if detail == Detail::Player { 3 } else { 1 };
    for i in 0..n {
        let s = 2.6 + (BACK - 2.6) * (i as f32 + 0.5) / n as f32;
        m.beams.push(Beam::ceiling(lights, v3(-s, 0.0, TOP - 0.08)));
    }
}

const LIGHTS: [f32; 5] = [2.35, 3.40, 4.45, 5.50, 6.55];

fn at(s: f32, y: f32, z: f32) -> Vec3 {
    v3(-s, y, z)
}

fn room(b: &mut Builder, spec: &VehicleSpec, p: &Plan, level: Level) {
    let lining = [(Mat::Panel, 0xa9abaa), (Mat::Satin, GRAY)];
    p.house.lining(
        b,
        0.05,
        [HEADER, BACK],
        0.28,
        SILL - 0.05,
        HEAD + 0.06,
        lining,
    );
    let dark = [(Mat::Satin, 0x6c6f72), (Mat::Satin, 0x85888a)];
    p.cab.lining(b, 0.03, [0.95, 2.24], 0.60, 1.36, 2.02, dark);
    // Pillars around the windshield.
    let ring = Region::rect(v2(-1.30, 1.38), v2(1.30, CAP))
        .minus(&Region::rect(v2(-0.91, 1.44), v2(0.91, 2.015)));
    b.set(Mat::Satin, 0x6c6f72);
    b.lining(&p.cab.shell.front_patch(), &ring, -0.014);
    // Ceiling, with rounded edges above the windows.
    b.set(Mat::Matte, 0xb9bbb9);
    let half = [
        v2(-WALL + 0.012, HEAD + 0.05),
        v2(-WALL + 0.02, TOP - 0.05),
        v2(-WALL + 0.06, TOP - 0.012),
        v2(-WALL + 0.13, TOP),
    ];
    let mut section: Vec<Vec2> = half.to_vec();
    section.extend(half.iter().rev().map(|q| v2(-q.x, q.y)));
    extrude(b, &section, [-BACK, -HEADER], v2(0.0, 1.8));
    header(b);
    // Behind the operator's door, where the body steps out.
    b.set(Mat::Satin, 0x85888a);
    b.quad([
        at(DRIVER, 1.18, 0.60),
        at(2.22, 0.80, 0.60),
        at(2.22, 0.80, CAP),
        at(DRIVER, 1.18, CAP),
    ]);
    b.set(Mat::Matte, 0xb9bbb9);
    b.quad([
        at(HEADER, 0.80, CAP - 0.004),
        at(DRIVER, 0.80, CAP - 0.004),
        at(DRIVER, 1.18, CAP - 0.004),
        at(HEADER, 1.18, CAP - 0.004),
    ]);
    rear(b);
    let well = Region::rect(v2(-p.entry[1] - 0.02, -1.3), v2(-p.entry[0] + 0.02, WELL));
    let driver = Region::rect(v2(-DRIVER, 0.0), v2(0.0, 1.3));
    let plane = Region::rect(v2(-BACK, -1.20), v2(-1.62, 1.20))
        .minus(&well)
        .minus(&driver);
    floor(b, &plane, FLOOR, 0x6d7275);
    steps(b, p);
    // Covers over the rear wheels.
    let c = spec.axles[1].offset;
    for side in [-1.0f32, 1.0] {
        wheel_box(
            b,
            side,
            [c - 0.53, c + 0.53],
            [FLOOR, FLOOR + 0.20],
            WALL + 0.02,
            0.62,
            0x55585b,
        );
    }
    if level <= Level::Near {
        furnish(b, p, level == Level::Cab);
    }
}

fn header(b: &mut Builder) {
    b.set(Mat::Satin, 0xb4b6b4);
    b.quad([
        at(HEADER, 1.16, CAP - 0.02),
        at(HEADER, -1.16, CAP - 0.02),
        at(HEADER, -1.16, TOP),
        at(HEADER, 1.16, TOP),
    ]);
    b.quad([
        at(1.50, 1.0, CAP - 0.02),
        at(1.50, -1.0, CAP - 0.02),
        at(HEADER, -1.0, CAP - 0.02),
        at(HEADER, 1.0, CAP - 0.02),
    ]);
    if b.detail < 0.35 {
        return;
    }
    // Door of the storage space in the cap.
    let f = Flat::new(at(HEADER, 0.0, 0.0), Vec3::NEG_Y, Vec3::Z);
    b.set(Mat::Satin, 0xa2a5a4);
    b.sheet(
        &f,
        &Region::rounded(v2(-0.62, 2.17), v2(0.62, 2.62), 0.03, 3),
        0.012,
        rim(0.004, 0.012),
    );
    b.set(Mat::Matte, 0x1a1b1d);
    for x in [-0.42f32, 0.42] {
        b.sheet(
            &f,
            &Region::circle(v2(x, 2.22), 0.020, 16),
            0.020,
            rim(0.003, 0.010),
        );
    }
    let size = sign_size("federal_law") * 0.8;
    sign(
        b,
        "federal_law",
        at(HEADER + 0.003, 0.0, 2.10),
        Vec3::NEG_X,
        v2(0.40, 0.40 * size.y / size.x),
    );
}

fn rear(b: &mut Builder) {
    let glass = |z0: f32, z1: f32| Region::rounded(v2(-0.16, z0), v2(0.18, z1), 0.04, 3);
    let (up, low) = (glass(1.68, 2.29), glass(0.97, 1.58));
    let f = Flat::new(at(BACK, 0.0, 0.0), Vec3::Y, Vec3::Z);
    let wall = Region::rect(v2(-1.2, FLOOR), v2(1.2, TOP + 0.02))
        .minus(&up)
        .minus(&low);
    b.set(Mat::Satin, GRAY);
    b.sheet(&f, &wall, 0.0, rim(0.004, 0.06));
    if b.detail < 0.35 {
        return;
    }
    // Emergency door in the wall.
    b.set(Mat::Satin, 0xb2b4b2);
    let leaf = Region::rounded(v2(-0.34, 0.80), v2(0.36, 2.46), 0.02, 2)
        .minus(&up)
        .minus(&low);
    b.sheet(&f, &leaf, 0.014, rim(0.004, 0.012));
    b.set(Mat::Satin, 0xc22a26);
    b.block(
        at(BACK - 0.075, 0.23, 1.60),
        at(BACK - 0.05, 0.27, 1.66),
        0.006,
    );
    b.block(
        at(BACK - 0.075, 0.23, 1.62),
        at(BACK - 0.055, 0.33, 1.645),
        0.005,
    );
    sign(
        b,
        "exit",
        at(BACK - 0.016, 0.01, 2.38),
        Vec3::X,
        sign_size("exit") * 0.8,
    );
}

/// Two steps up from the door, with yellow edges.
fn steps(b: &mut Builder, p: &Plan) {
    let [a, c] = p.entry;
    let (x0, x1) = (-c - 0.02, -a + 0.02);
    b.set(Mat::Floor, 0x6d7275);
    b.block(v3(x0, -HALF + 0.03, 0.285), v3(x1, -0.60, 0.30), 0.0);
    b.block(v3(x0, -0.90, 0.29), v3(x1, WELL + 0.01, 0.53), 0.0);
    b.block(v3(x0, WELL - 0.005, 0.50), v3(x1, WELL + 0.03, FLOOR), 0.0);
    b.set(Mat::Matte, YELLOW);
    for (y, z) in [(-HALF + 0.03, 0.30), (-0.90, 0.53), (WELL - 0.005, FLOOR)] {
        b.block(
            v3(x0 + 0.01, y - 0.004, z - 0.035),
            v3(x1 - 0.01, y + 0.045, z + 0.003),
            0.002,
        );
    }
    // Walls of the stepwell.
    b.set(Mat::Panel, 0xa9abaa);
    b.quad([
        v3(x1, -1.20, 0.28),
        v3(x1, -1.20, FLOOR + 0.02),
        v3(x1, WELL, FLOOR + 0.02),
        v3(x1, WELL, 0.28),
    ]);
    b.quad([
        v3(x0, WELL, 0.28),
        v3(x0, WELL, FLOOR + 0.02),
        v3(x0, -1.20, FLOOR + 0.02),
        v3(x0, -1.20, 0.28),
    ]);
}

fn furnish(b: &mut Builder, p: &Plan, cab: bool) {
    // Panels behind the operator and behind the stepwell.
    let wall = 0xb2b4b2;
    let s = p.entry[1] + 0.05;
    stub_wall(
        b,
        v3(-s - 0.010, -WALL + 0.02, 0.80),
        v3(-s + 0.010, -0.52, 1.56),
        wall,
    );
    pole(b, &[at(s, -0.52, FLOOR), at(s, -0.52, TOP)], 0.0);
    let s = DRIVER + 0.06;
    stub_wall(
        b,
        v3(-s - 0.010, 0.16, 0.80),
        v3(-s + 0.010, WALL - 0.02, 1.56),
        wall,
    );
    pole(b, &[at(s, 0.16, FLOOR), at(s, 0.16, TOP)], 0.0);
    b.set(Mat::Clear, 0xffffff);
    b.quad([
        at(s, 0.18, 1.58),
        at(s, 0.18, 2.44),
        at(s, WALL - 0.02, 2.44),
        at(s, WALL - 0.02, 1.58),
    ]);
    // Rails beside the steps.
    for s in [p.entry[0] - 0.01, p.entry[1] + 0.01] {
        let k = if s < 2.3 { 0.06 } else { -0.06 };
        pole(
            b,
            &[
                at(s, -1.10, 1.02),
                at(s + k, -1.10, 1.02),
                at(s + k, -0.62, 1.62),
                at(s, -0.62, 1.62),
            ],
            0.04,
        );
    }
    // Rails along the ceiling.
    for y in [-0.36, 0.36] {
        overhead_rail(b, [-DRIVER - 0.45, -BACK + 0.30], y, 2.56, TOP);
    }
    if !cab {
        return;
    }
    // Tracks in the floor that hold the wheelchair belts.
    b.set(Mat::Alloy, 0xb4b6b7);
    let from = if p.access { 5.45 } else { 5.50 };
    for y in [0.36, 0.98] {
        b.block(
            at(BACK - 0.1, y - 0.022, FLOOR),
            at(from, y + 0.022, FLOOR + 0.004),
            0.001,
        );
    }
    // Belts in their pouches on the wall.
    b.set(Mat::Matte, 0x2a2c2f);
    for s in [5.95, 6.65] {
        b.block(
            at(s + 0.12, WALL - 0.07, 1.00),
            at(s - 0.12, WALL, 1.42),
            0.02,
        );
        b.set(Mat::Matte, YELLOW);
        b.block(
            at(s + 0.06, WALL - 0.075, 1.30),
            at(s - 0.06, WALL - 0.068, 1.34),
            0.0,
        );
        b.set(Mat::Matte, 0x2a2c2f);
    }
    sign(
        b,
        "wheelchair",
        at(6.30, WALL - 0.004, 1.48),
        Vec3::NEG_Y,
        v2(0.10, 0.10),
    );
    for (k, w) in p.house.left.windows.iter().enumerate() {
        if k % 2 == 0 {
            window_release(b, at(w.min.x + 0.10, WALL - 0.02, SILL - 0.02), 1.0);
        }
    }
    let [a, c] = p.lift;
    sign(
        b,
        "notice",
        at(
            if p.access { c + 0.1 } else { a - 0.09 },
            -WALL + 0.004,
            1.30,
        ),
        Vec3::Y,
        sign_size("notice") * 0.7,
    );
    // Fire extinguisher and first-aid box by the entry.
    b.set(Mat::Satin, 0xc21f1f);
    let q = at(p.entry[1] + 0.13, -0.98, FLOOR);
    b.lathe(
        q,
        Vec3::Z,
        &[
            (0.0, 0.0),
            (0.055, 0.0),
            (0.055, 0.30),
            (0.03, 0.35),
            (0.018, 0.36),
        ],
        18,
    );
    b.set(Mat::Matte, 0x141516);
    b.block(
        q + v3(-0.03, -0.012, 0.35),
        q + v3(0.05, 0.012, 0.40),
        0.004,
    );
    b.set(Mat::Satin, 0xe6e7e4);
    b.block(
        at(DRIVER + 0.18, 0.62, 1.20),
        at(DRIVER + 0.072, 0.92, 1.42),
        0.008,
    );
}

fn layout(spec: &VehicleSpec, p: &Plan, seating: &Seating) -> Interior {
    let mut out = Interior {
        aisle: vec![at(2.75, 0.0, FLOOR), at(BACK - 0.45, 0.0, FLOOR)],
        doors: spec
            .doors
            .iter()
            .map(|d| Doorway {
                sill: at(
                    d.offset,
                    -HALF,
                    if d.mobility_aid.is_some() {
                        FLOOR
                    } else {
                        0.30
                    },
                ),
                ramp: d.mobility_aid.is_some(),
                level: false,
                entrance: d.mobility_aid.is_none(),
            })
            .collect(),
        ..Interior::default()
    };
    seating.fill(&mut out);
    out.securements = securements(p)
        .into_iter()
        .map(|pos| SecurementArea {
            pos,
            rear_facing: false,
        })
        .collect();
    out.stowage = vec![at(6.95, 0.0, FLOOR)];
    out
}
