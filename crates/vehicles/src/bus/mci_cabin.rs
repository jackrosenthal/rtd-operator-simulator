//! Passenger cabin of the MCI coaches, after photos of 3611 and 3635, and of
//! the seats in RTD's news photos.

use glam::{Affine3A, Vec2, Vec3};
use rtd_core::vehicle::VehicleSpec;
use rtd_passengers::{
    BikeStorage, Doorway, Hold, Interior, LuggageBay, SeatKind, SecurementArea, StandingSpot,
};

use super::Detail;
use super::common::cabin_lights;
use super::mci::{BAY_FLOOR, FLOOR, HALF, HEAD, Plan, SILL, operator_window};
use crate::build::{Builder, rim};
use crate::interior::*;
use crate::model::{Level, VehicleModel};
use crate::palette::{self, IMAGE_FABRIC, Mat};
use crate::parts::*;
use crate::patch::{Flat, Patch};
use crate::region::Region;

const WALL: f32 = 1.232;
const SPLIT: f32 = 1.94;
/// Front of the high floor, beside the operator and in the aisle.
const FRONT: f32 = 2.02;
const AISLE: f32 = 1.75;
/// Curb-side floor behind the stepwell.
const WELL: f32 = 1.24;
/// Operator's floor, and the landing beside the operator.
pub(super) const CAB_FLOOR: f32 = 0.90;
pub(super) const LANDING: f32 = 1.06;
/// Edges of the treads from the door to the landing, and their heights.
const TREADS: [f32; 5] = [-1.265, -1.0, -0.73, -0.44, 0.10];
const RISE: [f32; 4] = [0.40, 0.62, 0.84, LANDING];
/// Raised floor of the rear row.
const REAR_STEP: f32 = 0.15;

/// Section of a luggage rack as (y, z): the underside, and the lip.
const RACK: [Vec2; 5] = [
    Vec2::new(1.215, 2.995),
    Vec2::new(1.10, 2.965),
    Vec2::new(0.84, 2.945),
    Vec2::new(0.795, 2.955),
    Vec2::new(0.785, 3.00),
];
const BIN: [Vec2; 4] = [
    Vec2::new(0.80, 3.00),
    Vec2::new(0.835, 3.08),
    Vec2::new(0.86, 3.16),
    Vec2::new(0.865, 3.215),
];
const LIGHT: [Vec2; 3] = [
    Vec2::new(0.865, 3.215),
    Vec2::new(0.76, 3.205),
    Vec2::new(0.64, 3.262),
];

struct Room {
    rear: f32,
    /// Front of the raised floor of the rear row.
    step: f32,
    seating: Seating,
    lift: [f32; 2],
    securements: Vec<(f32, f32)>,
}

fn room(spec: &VehicleSpec, p: &Plan) -> Room {
    let rear = 13.0;
    let mut st = Seating::default();
    let style = SeatStyle::Coach;
    let lift = p.doors[1];
    let [curb, street] = if p.new {
        // The floor inside the lift door stays clear.
        let mut curb: Vec<f32> = (0..3).map(|k| 2.12 + 0.80 * k as f32).collect();
        curb.extend((0..8).map(|k| 6.22 + 0.80 * k as f32));
        [curb, (0..11).map(|k| 2.74 + 0.908 * k as f32).collect()]
    } else {
        [
            (0..13).map(|k| 2.12 + 0.808 * k as f32).collect(),
            (0..12).map(|k| 2.74 + 0.826 * k as f32).collect(),
        ]
    };
    let mid = (lift[0] + lift[1]) * 0.5;
    let mut securements = vec![(mid, -1.0)];
    if spec.wheelchair_positions > 1 {
        securements.push((mid, 1.0));
    }
    for (side, rows) in [(-1.0f32, curb), (1.0, street)] {
        for s in rows {
            // Seats in the way of a wheelchair slide forward.
            let kind = securements
                .iter()
                .position(|&(at, y)| y == side && (s - at).abs() < 0.72)
                .map_or(SeatKind::Regular, |i| SeatKind::Flip(i as u8));
            let kind = match kind {
                SeatKind::Regular if s < 2.9 => SeatKind::Priority,
                k => k,
            };
            st.pair(s, side, FLOOR, WALL, style, kind, false);
        }
    }
    st.rear_row(rear - 0.38, 5, FLOOR + REAR_STEP, WALL, style);
    Room {
        rear,
        step: 12.22,
        seating: st,
        lift,
        securements,
    }
}

pub(super) fn build(m: &mut VehicleModel, spec: &VehicleSpec, p: &Plan, detail: Detail) {
    let r = room(spec, p);
    m.interior = layout(spec, &r);
    m.images = palette::images((detail == Detail::Player).then(|| &*super::mci_cab::ART));
    m.images[IMAGE_FABRIC] = palette::coach_fabric();
    let node = m.node("interior", Some(0), Affine3A::IDENTITY);
    let lamp = m.node("lamp.interior", Some(0), Affine3A::IDENTITY);
    let entry = m.node("lamp.entry", Some(0), Affine3A::IDENTITY);
    for &level in detail.levels() {
        if level == Level::Far {
            continue;
        }
        m.mesh(node, level, |b| {
            b.sky = 90;
            shell(b, p, &r);
            stairs(b);
            racks(b, &r);
            r.seating.build(b);
            furnish(b, p, &r, level);
        });
        m.mesh(lamp, level, |b| {
            b.sky = 60;
            b.set(Mat::LampCeiling, 0xffffff);
            both(b, &LIGHT, [-0.85, -r.rear]);
        });
        if level <= Level::Near {
            m.mesh(entry, level, |b| {
                b.set(Mat::LampWhite, 0xf2f2ee);
                for (y, z) in [(-0.86, 0.96), (-1.13, 0.74)] {
                    b.block(
                        v3(-WELL, y - 0.045, z - 0.03),
                        v3(-WELL + 0.012, y + 0.045, z + 0.03),
                        0.004,
                    );
                }
            });
        }
    }
    cabin_lights(m, lamp, detail, [2.3, r.rear - 0.7], 3.22, 6);
}

/// Rectangle on a plane of constant x, seen from the front (`toward` 1) or the
/// rear.
fn across(b: &mut Builder, x: f32, y: [f32; 2], z: [f32; 2], toward: f32) {
    let y = if toward > 0.0 { y } else { [y[1], y[0]] };
    b.quad([
        v3(x, y[0], z[0]),
        v3(x, y[1], z[0]),
        v3(x, y[1], z[1]),
        v3(x, y[0], z[1]),
    ]);
}

/// Rectangle on a plane of constant y, seen from the right (`toward` -1) or
/// the left.
fn along(b: &mut Builder, y: f32, x: [f32; 2], z: [f32; 2], toward: f32) {
    let x = if toward < 0.0 { x } else { [x[1], x[0]] };
    b.quad([
        v3(x[0], y, z[0]),
        v3(x[1], y, z[0]),
        v3(x[1], y, z[1]),
        v3(x[0], y, z[1]),
    ]);
}

/// Extrudes a section on both sides of the bus.
fn both(b: &mut Builder, section: &[Vec2], x: [f32; 2]) {
    for side in [1.0f32, -1.0] {
        one(b, section, x, side);
    }
}

fn one(b: &mut Builder, section: &[Vec2], x: [f32; 2], side: f32) {
    let q: Vec<Vec2> = section.iter().map(|p| v2(p.x * side, p.y)).collect();
    extrude(b, &q, x, v2(0.0, 2.4));
}

/// Rubber ribs on the frame of the operator's window, and the screws in the wall
/// around that frame.
fn window_seals(b: &mut Builder, wall: &dyn Patch) {
    b.set(Mat::Rubber, 0x0c0d0e);
    for inset in [-0.020, -0.002, 0.018] {
        let path: Vec<Vec2> = operator_window(inset).shapes[0][0]
            .iter()
            .rev()
            .copied()
            .collect();
        let rib = [
            v2(-0.0055, 0.0055),
            v2(-0.0040, 0.0105),
            v2(0.0, 0.0125),
            v2(0.0040, 0.0105),
            v2(0.0055, 0.0055),
        ];
        b.bead(wall, &path, true, &rib);
    }
    // Strip over the joint of two wall panels.
    let joint = |z: [f32; 2]| Region::rect(v2(1.312, z[0]), v2(1.330, z[1]));
    b.set(Mat::Satin, 0xb9bbba);
    b.sheet(wall, &joint([SPLIT + 0.012, 3.0]), 0.003, rim(0.001, 0.003));
    b.set(Mat::Satin, 0x7b7e82);
    b.sheet(
        wall,
        &joint([FLOOR, SPLIT - 0.012]),
        0.003,
        rim(0.001, 0.003),
    );
    b.set(Mat::Steel, 0xa9abac);
    for k in 0..7 {
        let at = v2(1.321, 1.40 + 0.24 * k as f32);
        screw(b, wall.at(at) + wall.normal(at) * 0.003, wall.normal(at));
    }
    let around = &operator_window(-0.055).shapes[0][0];
    for (i, &p) in around.iter().enumerate() {
        let q = around[(i + 1) % around.len()];
        for t in [0.12, 0.37, 0.63, 0.88] {
            let at = p.lerp(q, t);
            // The front edge reaches into the corner post.
            if at.x > 0.60 {
                screw(b, wall.at(at), wall.normal(at));
            }
        }
    }
}

fn shell(b: &mut Builder, p: &Plan, r: &Room) {
    p.skin.lining(
        b,
        0.055,
        [0.37, r.rear],
        FLOOR - 0.02,
        SPLIT,
        3.02,
        [(Mat::Satin, 0x8b8e92), (Mat::Satin, 0xd6d7d4)],
    );
    if b.detail > 0.35 {
        let (outer, inner) = (operator_window(-0.03), operator_window(0.03));
        let left = p.skin.shell.side_patch(false);
        b.set(Mat::Matte, 0x202123);
        b.sheet(
            &Behind(&left, 0.055),
            &outer.minus(&inner),
            0.006,
            rim(0.003, 0.055),
        );
        if b.detail > 0.6 {
            window_seals(b, &Behind(&left, 0.055));
        }
    }
    let gray = 0x8c9093;
    let f = Region::points(&[
        (-r.rear, -1.25),
        (-WELL, -1.25),
        (-WELL, TREADS[3]),
        (-AISLE, TREADS[3]),
        (-AISLE, TREADS[4]),
        (-FRONT, TREADS[4]),
        (-FRONT, 1.25),
        (-r.rear, 1.25),
    ]);
    floor(b, &f, FLOOR, gray);
    let rear = Region::rect(v2(-r.rear, -1.25), v2(-r.step, 1.25));
    floor(b, &rear, FLOOR + REAR_STEP, gray);
    step(b, r.step, [-1.25, 1.25], [FLOOR, FLOOR + REAR_STEP], false);
    b.set(Mat::Satin, 0xb7b1d2);
    across(b, -r.rear, [-1.26, 1.26], [FLOOR, 3.36], 1.0);
    // Sides of the operator's place and of the stepwell, below the windows.
    b.set(Mat::Satin, 0x55585c);
    along(b, 1.236, [-FRONT, -0.34], [CAB_FLOOR, FLOOR], -1.0);
    // Ceiling, and the coves over the front.
    b.set(Mat::Satin, 0xe2e2de);
    both(
        b,
        &[v2(0.64, 3.262), v2(0.40, 3.300), v2(0.0, 3.315)],
        [-0.80, -r.rear],
    );
    let cove = [v2(1.215, 2.99), v2(1.10, 3.139), v2(0.865, 3.215)];
    one(b, &cove, [-0.62, -FRONT], 1.0);
    one(b, &cove, [-0.62, -1.34], -1.0);
}

/// Entry steps from the door to the landing, and up to the aisle.
fn stairs(b: &mut Builder) {
    let x = [-WELL, -0.44];
    let steel = 0xb4b1aa;
    let tread = |b: &mut Builder, x: [f32; 2], y: [f32; 2], z: f32| {
        b.set(Mat::Floor, 0x35373a);
        b.block(v3(x[0], y[0], z - 0.03), v3(x[1], y[1], z), 0.003);
        b.set(Mat::Rubber, YELLOW);
        b.block(
            v3(x[0], y[0] - 0.006, z - 0.032),
            v3(x[1], y[0] + 0.045, z + 0.002),
            0.003,
        );
    };
    for k in 0..4 {
        let y = [TREADS[k], TREADS[k + 1]];
        let x = if k == 3 { [-AISLE, x[1]] } else { x };
        tread(b, x, y, RISE[k]);
        if k > 0 {
            b.set(Mat::Steel, steel);
            along(b, y[0], x, [RISE[k - 1], RISE[k]], -1.0);
        }
    }
    // Walls of the stepwell.
    b.set(Mat::Steel, steel);
    across(b, -WELL, [-1.25, TREADS[3]], [0.36, FLOOR], 1.0);
    b.set(Mat::Satin, 0x2c2e31);
    across(b, -0.435, [-1.25, TREADS[4]], [0.36, 1.50], -1.0);
    // Last step, into the aisle.
    b.set(Mat::Floor, 0x6f7477);
    across(b, -AISLE, [TREADS[3], TREADS[4]], [LANDING, FLOOR], 1.0);
    along(b, TREADS[3], [-AISLE, -WELL], [LANDING, FLOOR], 1.0);
    along(b, TREADS[4], [-AISLE, -0.44], [CAB_FLOOR, LANDING], 1.0);
    along(b, TREADS[4], [-FRONT, -AISLE], [CAB_FLOOR, FLOOR], 1.0);
    across(b, -FRONT, [TREADS[4], 1.24], [CAB_FLOOR, FLOOR], 1.0);
    b.set(Mat::Matte, 0xf2f2ee);
    b.block(
        v3(-AISLE - 0.055, TREADS[3], FLOOR - 0.03),
        v3(-AISLE + 0.006, TREADS[4], FLOOR + 0.003),
        0.003,
    );
    if b.detail < 0.35 {
        return;
    }
    let mid = (x[0] + x[1]) * 0.5;
    let on = |k: usize| {
        v3(
            mid,
            TREADS[k] - 0.002,
            (RISE[k - 1] + RISE[k]) * 0.5 - 0.012,
        )
    };
    sign(b, "kneeling_bus", on(1), Vec3::NEG_Y, v2(0.60, 0.13));
    sign(b, "welcome", on(3), Vec3::NEG_Y, v2(0.40, 0.13));
    // Heater grille in the middle riser.
    b.set(Mat::Matte, 0x0c0d0e);
    let at = on(2) + v3(0.0, -0.001, 0.0);
    b.block(at - v3(0.36, 0.004, 0.066), at + v3(0.36, 0.0, 0.066), 0.0);
    b.set(Mat::Steel, 0x77756f);
    for k in 0..24 {
        for turn in [-1.0f32, 1.0] {
            let c = at + v3(-0.345 + 0.03 * k as f32, -0.006, 0.0);
            let d = v3(0.030 * turn, 0.0, 0.060);
            b.tube(&[c - d, c + d], 0.0022, 4);
        }
    }
}

/// Racks above the windows: closed bins between open lengths with rods.
fn racks(b: &mut Builder, r: &Room) {
    for side in [1.0f32, -1.0] {
        let front = if side > 0.0 { FRONT + 0.04 } else { 1.34 };
        let x = [-front, -r.rear];
        b.set(Mat::Satin, 0xc9cbca);
        one(b, &RACK, x, side);
        b.set(Mat::Satin, 0xe6e6e2);
        if b.detail < 0.35 {
            one(b, &BIN, x, side);
        } else {
            // Shelf and the wall behind, seen between the rods.
            b.set(Mat::Satin, 0xb9bbba);
            one(
                b,
                &[
                    v2(0.80, 3.0),
                    v2(1.19, 3.02),
                    v2(1.20, 3.10),
                    v2(0.90, 3.235),
                ],
                x,
                side,
            );
            let n = ((r.rear - front) / 1.46).round() as usize;
            let w = (r.rear - front) / n as f32;
            for k in 0..n {
                let x0 = -front - w * k as f32;
                bin(b, [x0 - 0.008, x0 - w + 0.008], side, k % 3 != 1);
            }
        }
        // Closed end over the front.
        b.set(Mat::Satin, 0xd9dad7);
        let mut end: Vec<Vec2> = RACK.to_vec();
        end.extend(BIN);
        end.push(v2(1.215, 3.215));
        let end = Region::polygon(end).map(|q| v2(q.x * side, q.y));
        let f = Flat::new(v3(-front + 0.012, 0.0, 0.0), Vec3::Y, Vec3::Z);
        b.sheet(&f, &end, 0.0, rim(0.004, 0.02));
        // Reading lamps, vents, and speakers under the rack.
        if b.detail < 0.35 {
            continue;
        }
        let places = r.seating.places.iter();
        for p in places.filter(|p| p.loop_grip && p.seat.window) {
            if p.seat.pos.y * side < 0.0 {
                continue;
            }
            let at = v3(p.seat.pos.x + 0.22, side * 0.97, 2.952);
            b.set(Mat::Satin, 0xe9e9e5);
            b.block(
                at - v3(0.17, 0.085, 0.012),
                at + v3(0.17, 0.085, 0.01),
                0.008,
            );
            b.set(Mat::Matte, 0x232427);
            for (dx, dy, q) in [
                (0.09, 0.03, 0.022),
                (0.09, -0.03, 0.022),
                (-0.09, 0.0, 0.05),
            ] {
                b.lathe(
                    at + v3(dx, dy, -0.012),
                    Vec3::NEG_Z,
                    &[(q, 0.0), (q * 0.8, 0.006), (0.0, 0.007)],
                    12,
                );
            }
        }
    }
}

/// One length of the rack.
fn bin(b: &mut Builder, x: [f32; 2], side: f32, closed: bool) {
    if closed {
        b.set(Mat::Satin, 0xe8e8e4);
        one(b, &BIN, x, side);
        for (at, toward) in [(x[0], 1.0f32), (x[1], -1.0)] {
            let mut end = BIN.to_vec();
            end.extend([v2(1.18, 3.20), v2(1.18, 3.02)]);
            let end = Region::polygon(end).map(|q| v2(q.x * side * toward, q.y));
            let f = Flat::new(v3(at, 0.0, 0.0), Vec3::Y * toward, Vec3::Z);
            b.sheet(&f, &end, 0.0, rim(0.0, 0.0));
        }
        b.set(Mat::Satin, 0x9fa2a4);
        let mid = (x[0] + x[1]) * 0.5;
        b.lathe(
            v3(mid, side * 0.826, 3.055),
            v3(0.0, -side, 0.25),
            &[(0.022, 0.0), (0.020, 0.006), (0.0, 0.007)],
            14,
        );
        return;
    }
    b.set(Mat::Satin, 0xcdcfce);
    for z in [3.07, 3.139] {
        let y = side * (0.82 + (z - 3.05) * 0.4);
        b.tube(&[v3(x[0], y, z), v3(x[1], y, z)], 0.0055, 8);
    }
    b.set(Mat::Satin, 0xbfc1c0);
    let n = 3;
    for k in 0..=n {
        let at = x[0] + (x[1] - x[0]) * k as f32 / n as f32;
        b.block(
            v3(at - 0.012, (side * 0.80).min(side * 0.86), 2.995),
            v3(at + 0.012, (side * 0.80).max(side * 0.86), 3.215),
            0.006,
        );
    }
}

fn furnish(b: &mut Builder, p: &Plan, r: &Room, level: Level) {
    let cab = level == Level::Cab;
    if level > Level::Near {
        return;
    }
    // Panels behind the stepwell and the operator.
    stub_wall(
        b,
        v3(-WELL - 0.05, -1.215, FLOOR),
        v3(-WELL - 0.02, -0.46, 1.86),
        0x232528,
    );
    stub_wall(
        b,
        v3(-FRONT - 0.03, 0.16, FLOOR),
        v3(-FRONT, 1.215, 2.12),
        0x232528,
    );
    b.set(Mat::Clear, 0xffffff);
    b.block(
        v3(-FRONT - 0.018, 0.18, 2.12),
        v3(-FRONT - 0.012, 1.20, 2.88),
        0.0,
    );
    let post = v3(-FRONT - 0.015, 0.14, 0.0);
    pole(b, &[post.with_z(FLOOR), post.with_z(3.26)], 0.0);
    // Bar across the folding panel, and rails up the steps.
    let x = -WELL + 0.03;
    pole(
        b,
        &[
            v3(x - 0.03, -1.14, 1.36),
            v3(x + 0.03, -1.14, 1.40),
            v3(x + 0.03, -0.54, 1.76),
            v3(x - 0.03, -0.54, 1.80),
        ],
        0.04,
    );
    pole(
        b,
        &[
            v3(-1.425, 0.085, LANDING),
            v3(-1.425, 0.085, 2.60),
            v3(-1.70, 0.105, 2.60),
            v3(-1.70, 0.105, LANDING),
        ],
        0.07,
    );
    // Rollers at the door posts.
    b.set(Mat::Satin, 0x8f9294);
    for s in [0.445, WELL - 0.03] {
        b.cylinder(v3(-s, -1.215, 0.40), v3(-s, -1.215, 2.56), 0.022, 10);
    }
    // Tracks in the floor, on which the seats slide.
    b.set(Mat::Alloy, 0xb9bbb9);
    for y in [-0.275f32, 0.275] {
        let s0 = if y < 0.0 { AISLE + 0.1 } else { FRONT + 0.05 };
        b.block(
            v3(-r.step + 0.01, y - 0.018, FLOOR),
            v3(-s0, y + 0.018, FLOOR + 0.004),
            0.0,
        );
    }
    // Heaters along the walls.
    b.set(Mat::Satin, 0x6d7074);
    for side in [-1.0f32, 1.0] {
        let mut runs = vec![[FRONT + 0.05, r.step - 0.02]];
        if side < 0.0 {
            runs = vec![
                [WELL + 0.08, r.lift[0] - 0.03],
                [r.lift[1] + 0.03, r.step - 0.02],
            ];
        }
        for [s0, s1] in runs {
            let (a, c) = (side * 1.165, side * 1.235);
            b.block(
                v3(-s1, a.min(c), FLOOR),
                v3(-s0, a.max(c), FLOOR + 0.17),
                0.008,
            );
        }
    }
    if !cab {
        return;
    }
    // Studs which hold the wheelchair straps.
    for &(s, side) in &r.securements {
        b.set(Mat::Alloy, 0x8f918f);
        for (dx, dy) in [(-0.6, 0.45), (-0.6, 0.95), (0.55, 0.45), (0.55, 0.95)] {
            b.block(
                v3(-s + dx - 0.10, side * dy - 0.02, FLOOR),
                v3(-s + dx + 0.10, side * dy + 0.02, FLOOR + 0.005),
                0.002,
            );
        }
    }
    let up = 3.139;
    sign(
        b,
        "video",
        v3(-r.rear + 0.004, 0.0, up),
        Vec3::X,
        sign_size("video"),
    );
    sign(
        b,
        "safety",
        v3(-r.rear + 0.004, 0.32, up),
        Vec3::X,
        sign_size("safety"),
    );
    sign(
        b,
        "notice",
        v3(-FRONT - 0.033, 0.55, 1.88),
        Vec3::NEG_X,
        sign_size("notice"),
    );
    // The yellow cord hangs in shallow curves from post to post.
    for right in [true, false] {
        let side = if right { -1.0f32 } else { 1.0 };
        let y = side * (WALL - 0.03);
        let windows = &p.skin.layout(right).windows;
        for (i, w) in windows.iter().enumerate() {
            if w.min.x < if right { 1.0 } else { FRONT - 0.8 } {
                continue;
            }
            if right && w.max.x > r.lift[0] + 0.1 && w.min.x < r.lift[1] - 0.1 {
                continue;
            }
            let (a, c) = (w.min.x.max(1.4), w.max.x);
            let run: Vec<Vec3> = (0..=8)
                .map(|k| {
                    let t = k as f32 / 8.0;
                    let sag = 0.07 * 4.0 * t * (1.0 - t);
                    v3(-a - (c - a) * t, y, HEAD - 0.12 - sag)
                })
                .collect();
            b.set(Mat::Satin, 0xd9b520);
            b.tube(&run, 0.0032, 6);
            b.set(Mat::Satin, 0xd9dad7);
            b.block(
                v3(-c - 0.02, y.min(y + side * 0.02), HEAD - 0.15),
                v3(-c + 0.02, y.max(y + side * 0.02), HEAD - 0.09),
                0.006,
            );
            if i % 2 == 1 {
                let at = v3(-w.min.x - 0.10, side * (WALL - 0.01), SILL + 0.02);
                window_release(b, at, side);
                sign(
                    b,
                    "exit",
                    v3(-w.min.x - 0.28, side * (WALL - 0.012), SPLIT - 0.035),
                    Vec3::NEG_Y * side,
                    v2(0.20, 0.05),
                );
            }
        }
    }
}

fn layout(spec: &VehicleSpec, r: &Room) -> Interior {
    let front = &spec.doors[0];
    let mut out = Interior {
        joint: spec.articulation,
        aisle: vec![
            v3(-front.offset, -0.17, LANDING),
            v3(-AISLE + 0.12, -0.17, LANDING),
            v3(-AISLE - 0.15, -0.05, FLOOR),
            v3(-r.step + 0.1, 0.0, FLOOR),
            v3(-r.step - 0.12, 0.0, FLOOR + REAR_STEP),
        ],
        doors: spec
            .doors
            .iter()
            .enumerate()
            .map(|(i, d)| Doorway {
                sill: v3(-d.offset, -1.26, if i == 0 { RISE[0] } else { FLOOR }),
                ramp: d.mobility_aid.is_some(),
                level: false,
                plate: None,
                entrance: i == 0,
            })
            .collect(),
        // Within reach of the farebox and the printer.
        farebox: Some(v3(-0.90, -0.36, LANDING)),
        bikes: BikeStorage::FrontRack { slots: 2 },
        bays: spec
            .luggage_doors
            .iter()
            .enumerate()
            .filter(|(_, d)| d.right_side)
            .map(|(door, d)| LuggageBay {
                door,
                sill: v3(-d.offset, -HALF, BAY_FLOOR),
            })
            .collect(),
        ..Interior::default()
    };
    r.seating.fill(&mut out);
    out.securements = r
        .securements
        .iter()
        .map(|&(s, side)| SecurementArea {
            pos: v3(-s, side * 0.74, FLOOR),
            rear_facing: false,
        })
        .collect();
    out.standing = (0..spec.standees)
        .map(|k| StandingSpot {
            pos: v3(-2.15 - 0.50 * k as f32, 0.0, FLOOR),
            hold: Hold::SeatBack,
        })
        .take_while(|q| -q.pos.x < r.step - 0.1)
        .collect();
    out.stowage = vec![v3(-(r.lift[0] + r.lift[1]) * 0.5, -0.95, FLOOR)];
    out
}
