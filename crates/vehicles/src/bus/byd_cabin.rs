//! Passenger cabin of the 16th Street FreeRide, after photos of 1651, 1670,
//! and 1686.

use glam::{Affine3A, Vec2, Vec3};
use rtd_core::vehicle::VehicleSpec;
use rtd_passengers::{Doorway, Hold, Interior, SeatKind, SecurementArea, StandingSpot};

use super::Detail;
use super::byd::{FLOOR, HEAD, Plan, SILL};
use super::common::cabin_lights;
use crate::build::{Builder, rim};
use crate::interior::*;
use crate::model::{Level, VehicleModel};
use crate::palette::{self, Mat};
use crate::parts::*;
use crate::patch::Flat;
use crate::region::Region;

const WALL: f32 = 1.225;
/// Wall behind the operator.
pub(super) const PARTITION: f32 = 3.20;
/// Low platform under the seats that face the aisle.
const BENCH: f32 = FLOOR + 0.17;
/// Boxes over the rear wheels and batteries.
const BOX: [f32; 2] = [9.62, 11.12];
const BOX_TOP: f32 = 1.10;
const AISLE: f32 = 0.38;
const BACK: f32 = 13.10;
pub(super) const TOP: f32 = 2.64;
const CEILING: Ceiling = Ceiling {
    x: [-PARTITION - 0.02, -BACK],
    wall: Vec2::new(1.205, HEAD + 0.05),
    light: Vec2::new(1.02, 2.475),
    cove: Vec2::new(0.62, 2.615),
    top: TOP,
};
const STYLE: SeatStyle = SeatStyle::Stainless;
const WHITE: u32 = 0xe2e3e0;
const GRAY: u32 = 0x85898c;
/// Benches along the walls: the first `s`, seats, side, and floor.
const BENCHES: [(f32, u32, f32, f32); 3] = [
    (3.62, 8, 1.0, BENCH),
    (6.38, 3, -1.0, BENCH),
    (11.34, 3, 1.0, BENCH),
];
/// Loops on the rails, right and left, as in the photo from the front.
const STRAPS: [&[f32]; 2] = [
    &[4.60, 5.35, 5.75, 6.65],
    &[4.40, 4.88, 5.27, 5.66, 6.24, 12.35],
];
const SECUREMENTS: [(f32, f32); 2] = [(5.62, -1.0), (8.10, 1.0)];

fn seating() -> Seating {
    let mut out = Seating::default();
    for (s, n, side, floor) in BENCHES {
        out.bench(s, n, side, floor, WALL, STYLE, SeatKind::Regular);
    }
    for side in [-1.0, 1.0] {
        out.pair(
            BOX[0] - 0.17,
            side,
            FLOOR,
            WALL,
            STYLE,
            SeatKind::Regular,
            false,
        );
    }
    out
}

pub(super) fn build(m: &mut VehicleModel, spec: &VehicleSpec, p: &Plan, detail: Detail) {
    let seating = seating();
    m.interior = layout(spec, p, &seating);
    m.images = palette::images((detail == Detail::Player).then(|| &*super::byd_cab::ART));
    m.images[palette::IMAGE_FABRIC] = palette::vinyl();
    let cabin = m.node("interior", Some(0), Affine3A::IDENTITY);
    let lights = m.node("lamp.interior", Some(0), Affine3A::IDENTITY);
    for &level in detail.levels() {
        if level == Level::Far {
            continue;
        }
        m.mesh(cabin, level, |b| {
            b.sky = 90;
            CEILING.build(b, 1);
            seating.build(b);
            room(b, spec, p, level);
        });
        m.mesh(lights, level, |b| {
            b.sky = 60;
            b.set(Mat::LampCeiling, 0xffffff);
            CEILING.lights(b);
        });
    }
    cabin_lights(m, lights, detail, [PARTITION, BACK], 2.55, 5);
}

fn at(s: f32, y: f32, z: f32) -> Vec3 {
    v3(-s, y, z)
}

fn flat(s0: f32, s1: f32, y: f32) -> Region {
    Region::rect(v2(-s1, -y), v2(-s0, y))
}

/// Gray platform with a metal edge, against the wall.
fn platform(b: &mut Builder, s: [f32; 2], side: f32, deep: f32, top: f32) {
    wheel_box(b, side, s, [FLOOR, top], WALL + 0.02, deep, GRAY);
    b.set(Mat::Floor, 0x7d8285);
    let (y0, y1) = (side * (WALL + 0.01), side * (WALL + 0.02 - deep));
    let r = Region::rect(v2(-s[1], y0.min(y1)), v2(-s[0], y0.max(y1)));
    let f = Flat::new(v3(0.0, 0.0, top + 0.001), Vec3::X, Vec3::Y);
    b.sheet(&f, &r, 0.0, rim(0.0, 0.0));
    if b.detail > 0.35 {
        b.set(Mat::Alloy, 0xc4c4c0);
        let y = y1 + side * 0.012;
        b.block(
            v3(-s[1], y - 0.013, top - 0.012),
            v3(-s[0], y + 0.013, top + 0.004),
            0.002,
        );
    }
}

fn room(b: &mut Builder, spec: &VehicleSpec, p: &Plan, level: Level) {
    let lining = [(Mat::Panel, 0xb4b3ae), (Mat::Satin, WHITE)];
    let top = HEAD + 0.07;
    p.skin.lining(
        b,
        0.055,
        [PARTITION, BACK],
        FLOOR - 0.02,
        SILL - 0.03,
        top,
        lining,
    );
    let dark = [(Mat::Matte, 0x3a3c3f), (Mat::Matte, 0x2c2e31)];
    p.skin
        .lining(b, 0.055, [0.50, PARTITION], FLOOR - 0.02, SILL, top, dark);
    let wells: Vec<Region> = spec
        .axles
        .iter()
        .flat_map(|a| {
            [-1.0f32, 1.0].map(|k| {
                let (y0, y1) = (k * 0.62, k * 1.3);
                Region::rect(
                    v2(-a.offset - 0.60, y0.min(y1)),
                    v2(-a.offset + 0.60, y0.max(y1)),
                )
            })
        })
        .collect();
    let mut plane = flat(0.36, BACK, 1.265);
    for w in &wells {
        plane = plane.minus(w);
    }
    floor(b, &plane, FLOOR, 0x8b8f92);
    partition(b);
    // Low wall under the rear window.
    b.set(Mat::Panel, 0xc2c0ba);
    b.quad([
        at(BACK, -1.24, FLOOR),
        at(BACK, 1.24, FLOOR),
        at(BACK, 1.24, 1.22),
        at(BACK, -1.24, 1.22),
    ]);
    b.set(Mat::Satin, WHITE);
    b.quad([
        at(BACK, -1.24, 1.22),
        at(BACK, 1.24, 1.22),
        at(BACK, 1.24, 1.72),
        at(BACK, -1.24, 1.72),
    ]);
    b.quad([
        at(BACK, -1.24, 1.72),
        at(BACK, 1.24, 1.72),
        at(BACK + 0.36, 1.24, 1.72),
        at(BACK + 0.36, -1.24, 1.72),
    ]);
    b.set(Mat::Matte, 0x1c1d1f);
    for k in [-1.0f32, 1.0] {
        let q = [
            at(BACK, k * 1.10, 1.72),
            at(BACK, k * 1.10, TOP),
            at(BACK, k * 1.26, TOP),
            at(BACK, k * 1.26, 1.72),
        ];
        b.quad(if k < 0.0 { q } else { [q[3], q[2], q[1], q[0]] });
    }
    for side in [-1.0f32, 1.0] {
        platform(b, BOX, side, WALL + 0.02 - AISLE, BOX_TOP);
    }
    for (s, n, side, z) in BENCHES {
        platform(b, [s - 0.06, s + 0.46 * n as f32 + 0.06], side, 0.60, z);
    }
    if level > Level::Near {
        return;
    }
    furnish(b, p, level == Level::Cab);
}

/// Black wall between the operator and the riders, with a glazed door.
fn partition(b: &mut Builder) {
    const DOOR: [Vec2; 2] = [Vec2::new(-0.42, 0.62), Vec2::new(0.30, 2.06)];
    let segs = b.segs(4, 1);
    let glass = Region::rounded(DOOR[0], DOOR[1], 0.05, segs);
    let side = Region::rounded(v2(0.52, 1.10), v2(1.08, 2.02), 0.05, segs);
    let wall = Region::rect(v2(-1.25, FLOOR), v2(1.25, TOP + 0.02))
        .minus(&glass)
        .minus(&side);
    for (n, x) in [(-1.0f32, -0.020), (1.0, 0.020)] {
        let f = Flat::new(v3(-PARTITION + x, 0.0, 0.0), Vec3::Y * n, Vec3::Z);
        b.set(Mat::Satin, 0x17181a);
        b.sheet(&f, &wall.map(|q| v2(q.x * n, q.y)), 0.0, rim(0.003, 0.02));
    }
    if b.detail < 0.2 {
        return;
    }
    b.set(Mat::Glass, 0xffffff);
    let f = Flat::new(v3(-PARTITION, 0.0, 0.0), Vec3::Y, Vec3::Z);
    b.sheet(&f, &glass, 0.0, rim(0.0, 0.0));
    b.sheet(&f, &side, 0.0, rim(0.0, 0.0));
    if b.detail < 0.35 {
        return;
    }
    // Door edges, handle, and hinges.
    let s = PARTITION + 0.021;
    b.set(Mat::Matte, 0x050506);
    for y in [-0.49, 0.37] {
        b.block(
            at(s + 0.001, y - 0.004, FLOOR),
            at(s - 0.002, y + 0.004, 2.15),
            0.0,
        );
    }
    b.block(at(s + 0.001, -0.49, 2.146), at(s - 0.002, 0.37, 2.154), 0.0);
    b.set(Mat::Steel, 0xd0cec8);
    b.lathe(
        at(s, -0.455, 1.30),
        Vec3::NEG_X,
        &[
            (0.024, 0.0),
            (0.024, 0.008),
            (0.012, 0.012),
            (0.012, 0.04),
            (0.0, 0.041),
        ],
        16,
    );
    b.block(
        at(s + 0.045, -0.465, 1.290),
        at(s + 0.033, -0.36, 1.310),
        0.004,
    );
    // Housing of the stop sign.
    b.set(Mat::Matte, 0x060606);
    b.block(at(s + 0.05, -0.47, 2.36), at(s, 0.35, 2.47), 0.006);
    sign(
        b,
        "video",
        at(s + 0.002, 0.82, 2.25),
        Vec3::NEG_X,
        sign_size("video"),
    );
    sign(
        b,
        "notice",
        at(s + 0.002, -0.80, 1.65),
        Vec3::NEG_X,
        sign_size("notice"),
    );
    sign(
        b,
        "security",
        at(s + 0.002, 0.82, 2.14),
        Vec3::NEG_X,
        sign_size("security"),
    );
}

/// White panel across the bus with steel tubes on its edges, from the wall.
fn screen(b: &mut Builder, s: f32, side: f32, deep: f32, z: [f32; 2]) {
    let (y0, y1) = (side * (WALL - 0.02), side * (WALL - deep));
    stub_wall(
        b,
        v3(-s - 0.008, y0.min(y1), z[0]),
        v3(-s + 0.008, y0.max(y1), z[1]),
        WHITE,
    );
    pole(b, &[at(s, y1, FLOOR), at(s, y1, TOP)], 0.0);
}

fn furnish(b: &mut Builder, p: &Plan, cab: bool) {
    // Panels at the ends of the benches, at the doors, and ahead of the boxes.
    for (s, side, deep, z) in [
        (3.50, 1.0, 0.64, [0.60, 1.28]),
        (7.42, 1.0, 0.64, [0.60, 1.28]),
        (4.90, -1.0, 0.70, [0.42, 1.22]),
        (7.84, -1.0, 0.64, [0.60, 1.28]),
        (9.02, 1.0, 0.86, [0.42, 1.30]),
        (9.36, -1.0, 0.86, [0.42, 1.30]),
        (11.20, 1.0, 0.80, [BOX_TOP, 1.50]),
        (11.38, -1.0, 0.72, [0.42, 1.30]),
    ] {
        screen(b, s, side, deep, z);
    }
    for (s, side) in SECUREMENTS {
        b.within(shift(-s - 0.68, side * 0.76, FLOOR), |b| {
            wheelchair_barrier(b, side)
        });
        // Rail and button box on the wall, and the mark on the floor.
        pole(
            b,
            &[
                at(s - 0.62, side * WALL, 1.12),
                at(s - 0.62, side * (WALL - 0.07), 1.12),
                at(s + 0.50, side * (WALL - 0.07), 1.12),
                at(s + 0.50, side * WALL, 1.12),
            ],
            0.05,
        );
        b.set(Mat::Rubber, YELLOW);
        let f = Flat::new(v3(0.0, 0.0, FLOOR + 0.0015), Vec3::X, Vec3::Y);
        let c = v2(-s + 0.15, side * 0.66);
        let mark = Region::rounded(c - Vec2::splat(0.15), c + Vec2::splat(0.15), 0.02, 3);
        b.sheet(&f, &mark, 0.0, rim(0.0, 0.0));
        if cab {
            sign(
                b,
                "wheelchair",
                at(s, side * (WALL - 0.008), 0.98),
                Vec3::NEG_Y * side,
                v2(0.085, 0.085),
            );
            b.set(Mat::Satin, YELLOW);
            let y = side * (WALL - 0.004);
            b.block(
                at(s + 0.18, y - 0.012, 0.93),
                at(s + 0.08, y + 0.012, 1.03),
                0.006,
            );
            b.set(Mat::Satin, 0xc02a26);
            b.lathe(
                at(s + 0.13, y - side * 0.012, 0.98),
                Vec3::NEG_Y * side,
                &[(0.018, 0.0), (0.018, 0.010), (0.012, 0.014), (0.0, 0.015)],
                14,
            );
        }
    }
    // Rails on the boxes behind the seats.
    for side in [-1.0f32, 1.0] {
        let y = side * (AISLE + 0.10);
        pole(
            b,
            &[
                at(BOX[0] + 0.32, side * (WALL - 0.02), 1.40),
                at(BOX[0] + 0.32, y, 1.40),
                at(BOX[1] - 0.08, y, 1.40),
                at(BOX[1] - 0.08, side * (WALL - 0.02), 1.40),
            ],
            0.09,
        );
        for s in [BOX[0] + 0.32, BOX[1] - 0.08] {
            pole(b, &[at(s, y, BOX_TOP), at(s, y, TOP)], 0.0);
        }
        overhead_rail(b, [-PARTITION - 0.25, -BACK + 0.35], side * 0.48, 2.12, TOP);
    }
    for s in [4.75, 5.95, 7.05] {
        let y = 0.60;
        pole(
            b,
            &[
                at(s, y, BENCH),
                at(s, y, 1.55),
                at(s, 0.48, 1.85),
                at(s, 0.48, TOP),
            ],
            0.10,
        );
    }
    pole(b, &[at(6.34, -0.48, FLOOR), at(6.34, -0.48, TOP)], 0.0);
    for (s, y) in [(4.75, 0.48), (5.95, 0.48), (7.05, 0.48), (6.34, -0.48)] {
        fitting(b, at(s - 0.035, y, 2.12), at(s + 0.035, y, 2.12), 0.026);
    }
    // Heater under the rear wall, and grilles along the ceiling.
    b.set(Mat::Alloy, 0xb9b8b2);
    b.block(
        at(BACK, -0.32, FLOOR + 0.02),
        at(BACK - 0.16, 0.32, FLOOR + 0.24),
        0.01,
    );
    louvers(b, at(BACK - 0.162, 0.0, FLOOR + 0.13), v2(0.58, 0.15));
    if !cab {
        return;
    }
    for (side, straps) in [-1.0f32, 1.0].into_iter().zip(STRAPS) {
        for &s in straps {
            strap(b, at(s, side * 0.48, 2.10), 0.28);
        }
    }
    b.set(Mat::Matte, 0x9a9c9c);
    for i in 0..6 {
        let s = 4.2 + 1.45 * i as f32;
        for y in [-0.42, 0.42] {
            b.block(
                at(s + 0.40, y - 0.05, TOP - 0.012),
                at(s - 0.40, y + 0.05, TOP + 0.01),
                0.004,
            );
        }
    }
    let y = -WALL + 0.045;
    let right = &p.skin.right.windows;
    for (side, windows) in [(-1.0f32, &right[1..]), (1.0, &p.skin.left.windows[2..])] {
        for (i, w) in windows.iter().enumerate() {
            let z = HEAD - 0.10;
            cord(
                b,
                &[
                    at(w.min.x + 0.02, -y * side, z),
                    at(w.max.x - 0.02, -y * side, z),
                ],
            );
            if i % 2 == 0 && w.pane == Pane::Sliding {
                window_release(b, at(w.min.x - 0.05, side * (WALL - 0.01), 1.75), side);
            }
        }
    }
    for d in &p.doors {
        for (name, s, size) in [
            ("no_lean", d[0] - 0.07, v2(0.09, 0.20)),
            ("door_caution", d[1] + 0.07, v2(0.045, 0.38)),
        ] {
            sign(b, name, at(s, -WALL + 0.008, 1.75), Vec3::Y, size);
        }
        // Yellow edge at the sill.
        b.set(Mat::Rubber, YELLOW);
        b.block(
            at(d[1] - 0.04, -1.24, FLOOR),
            at(d[0] + 0.04, -1.17, FLOOR + 0.003),
            0.0,
        );
        b.set(Mat::Matte, 0x202224);
        b.block(
            at(d[1] + 0.04, -1.235, 2.36),
            at(d[0] - 0.04, -1.08, 2.50),
            0.01,
        );
    }
    for (name, y) in [("safety", -0.70), ("exit", 0.72)] {
        sign(b, name, at(BACK - 0.003, y, 1.50), Vec3::X, sign_size(name));
    }
}

fn layout(spec: &VehicleSpec, p: &Plan, seating: &Seating) -> Interior {
    let mut out = Interior {
        joint: spec.articulation,
        aisle: vec![at(PARTITION + 0.4, 0.0, FLOOR), at(BACK - 0.4, 0.0, FLOOR)],
        doors: spec
            .doors
            .iter()
            .map(|d| Doorway {
                sill: at(d.offset, -1.27, FLOOR),
                ramp: d.mobility_aid.is_some(),
                level: false,
                plate: None,
                // Riders board and leave through every door.
                entrance: true,
            })
            .collect(),
        ..Interior::default()
    };
    seating.fill(&mut out);
    out.securements = SECUREMENTS
        .iter()
        .map(|&(s, side)| SecurementArea {
            pos: at(s, side * 0.78, FLOOR),
            rear_facing: false,
        })
        .collect();
    for row in [0.17f32, -0.17] {
        let mut s = PARTITION + 0.75;
        while s < BACK - 1.10 {
            let straps = STRAPS[usize::from(row > 0.0)];
            let hold = if straps.iter().any(|x| (x - s).abs() < 0.2) {
                Hold::Strap
            } else {
                Hold::Pole
            };
            out.standing.push(StandingSpot {
                pos: at(s, row, FLOOR),
                hold,
            });
            s += 0.33;
        }
    }
    for d in &p.doors[1..] {
        for i in 0..3 {
            out.standing.push(StandingSpot {
                pos: at(d[0] + 0.25 + 0.45 * i as f32, -0.62, FLOOR),
                hold: Hold::Pole,
            });
        }
    }
    out.standing.truncate(spec.standees as usize);
    out.stowage = vec![at(p.doors[2][0] + 0.3, 0.2, FLOOR)];
    out
}
