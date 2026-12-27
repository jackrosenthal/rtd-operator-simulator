//! Passenger cabin of the New Flyer XD60, after photos of 9349 and 1812.

use glam::{Affine3A, Quat, Vec2, Vec3};
use rtd_core::vehicle::VehicleSpec;
use rtd_passengers::{
    BikeStorage, Doorway, Hold, Interior, SeatKind, SecurementArea, StandingSpot,
};

use super::Detail;
use super::common::{REAR, cabin_lights, windshield_trim};
use super::xcelsior::{FLOOR, GLASS, JOINT, Plan, VENT};
use crate::build::{Builder, rim};
use crate::interior::*;
use crate::model::{Level, VehicleModel};
use crate::palette::{self, Mat};
use crate::parts::*;
use crate::patch::Flat;
use crate::region::{Region, rounded_rect};

const WALL: f32 = 1.225;
const SPLIT: f32 = 1.27;
const DECK: f32 = 0.82;
/// Top of the first step behind the rear door.
const STEP: f32 = (FLOOR + DECK) * 0.5;
/// Rear wall.
const BACK: f32 = 17.62;
const CEILING: Ceiling = Ceiling {
    x: [0.0; 2],
    wall: Vec2::new(1.205, 2.535),
    light: Vec2::new(1.02, 2.605),
    cove: Vec2::new(0.62, 2.765),
    top: 2.79,
};
/// Height of the overhead rails.
const RAIL: f32 = 2.31;
const STYLE: SeatStyle = SeatStyle::Stainless;

/// The number of bikes and the place are guesses; RTD publishes neither.
const BIKES: BikeStorage = BikeStorage::Stands {
    slots: 2,
    first: Vec3::new(-12.53, 0.90, FLOOR),
    step: Vec3::new(0.38, -0.42, 0.0),
};

struct Room {
    /// Seats ahead of the joint, and behind.
    seating: [Seating; 2],
    /// Front of the high deck.
    deck: f32,
    /// Extent of the front wheel housings, and of the middle ones.
    front: [f32; 2],
    middle: [f32; 2],
    securements: Vec<(f32, f32)>,
    bikes: BikeStorage,
}

fn room(spec: &VehicleSpec, p: &Plan) -> Room {
    let middle = [spec.axles[1].offset - 0.62, spec.axles[1].offset + 0.62];
    let door = p.doors[p.doors.len() - 1];
    let deck = door[1] + 0.12;
    let mut a = Seating::default();
    let reg = SeatKind::Regular;
    a.bench(3.05, 3, -1.0, FLOOR, WALL, STYLE, SeatKind::Flip(0));
    a.bench(3.05, 3, 1.0, FLOOR, WALL, STYLE, SeatKind::Flip(1));
    let rows: [&[f32]; 2] = if p.metro {
        [&[6.70], &[5.93, 6.70]]
    } else {
        [&[5.15, 5.93, 6.70], &[5.15, 5.93, 6.70]]
    };
    for (side, rows) in [-1.0f32, 1.0].into_iter().zip(rows) {
        for &s in rows {
            a.pair(s, side, FLOOR, WALL, STYLE, reg, false);
        }
    }
    let mut b = Seating::default();
    for side in [-1.0f32, 1.0] {
        // Inward seats over the middle wheels, and at both ends of the joint.
        a.bench(middle[0] - 0.06, 3, side, FLOOR + 0.30, WALL, STYLE, reg);
        if !p.metro {
            a.bench(8.76, 1, side, FLOOR, WALL - 0.10, STYLE, reg);
        }
        b.bench(10.62, 2, side, FLOOR, WALL - 0.10, STYLE, reg);
    }
    b.pair(12.06, -1.0, FLOOR, WALL, STYLE, reg, false);
    if !spec.bikes_inside {
        b.pair(12.06, 1.0, FLOOR, WALL, STYLE, reg, false);
    }
    if !p.metro && !spec.bikes_inside {
        b.pair(12.80, 1.0, FLOOR, WALL, STYLE, reg, false);
        b.pair(13.54, 1.0, FLOOR, WALL, STYLE, reg, false);
    }
    for side in [-1.0f32, 1.0] {
        b.pair(deck + 0.62, side, DECK, WALL, STYLE, reg, false);
        b.bench(deck + 1.05, 3, side, DECK, WALL, STYLE, reg);
        b.pair(deck + 2.88, side, DECK, WALL, STYLE, reg, false);
    }
    b.rear_row(BACK - 0.32, 5, DECK + 0.12, WALL, STYLE);
    Room {
        seating: [a, b],
        deck,
        front: [p.doors[0][1] + 0.05, 2.93],
        middle,
        securements: vec![(3.72, -1.0), (3.72, 1.0)],
        bikes: if spec.bikes_inside {
            BIKES
        } else {
            BikeStorage::FrontRack { slots: 2 }
        },
    }
}

pub(super) fn build(m: &mut VehicleModel, spec: &VehicleSpec, p: &Plan, detail: Detail) {
    let r = room(spec, p);
    m.interior = layout(spec, p, &r);
    m.images = palette::images((detail == Detail::Player).then(|| &*super::gillig_cab::FLYER_ART));
    let rear = m.find(REAR);
    let nodes = [
        m.node("interior", Some(0), Affine3A::IDENTITY),
        m.node("interior.rear", rear, Affine3A::IDENTITY),
    ];
    let lamps = [
        m.node("lamp.interior", Some(0), Affine3A::IDENTITY),
        m.node("lamp.interior.rear", rear, Affine3A::IDENTITY),
    ];
    let ceilings = [[0.42, JOINT[0] - 0.02], [JOINT[1] + 0.02, BACK]].map(|[a, c]| Ceiling {
        x: [-a, -c],
        ..CEILING
    });
    for &level in detail.levels() {
        if level == Level::Far {
            continue;
        }
        for k in 0..2 {
            m.mesh(nodes[k], level, |b| {
                b.sky = 90;
                ceilings[k].build(b, k * 3);
                if level == Level::Cab {
                    ceilings[k].hatch(b, -[JOINT[0] - 1.4, BACK - 3.0][k]);
                }
                r.seating[k].build(b);
                if k == 0 {
                    front_room(b, p, &r, level);
                } else {
                    rear_room(b, p, &r, level);
                }
            });
            m.mesh(lamps[k], level, |b| {
                b.sky = 60;
                b.set(Mat::LampCeiling, 0xffffff);
                ceilings[k].lights(b);
            });
        }
    }
    for (k, ends) in [[1.8, 9.2], [10.6, 17.4]].into_iter().enumerate() {
        cabin_lights(m, lamps[k], detail, ends, 2.70, 4);
    }
}

fn flat(s0: f32, s1: f32, y: f32) -> Region {
    Region::rect(v2(-s1, -y), v2(-s0, y))
}

const GRAY: u32 = 0x8f9395;

/// White arch at the joint, seen from the bellows (`toward` 1 when the arch
/// closes the rear of the front section).
fn arch(b: &mut Builder, s: f32, toward: f32) {
    let outer = Region::polygon(rounded_rect(
        v2(-1.24, FLOOR),
        v2(1.24, 2.80),
        [0.02, 0.02, 0.10, 0.10],
        3,
    ));
    let ring = [
        (0.0, FLOOR - 0.02),
        (0.74, FLOOR - 0.02),
        (0.74, FLOOR + 0.42),
        (1.08, 1.20),
        (1.08, 2.44),
        (0.62, 2.66),
        (0.0, 2.68),
    ];
    let mut loop_: Vec<Vec3> = ring.iter().map(|q| v3(q.0, q.1, 0.0)).collect();
    loop_.extend(ring.iter().rev().map(|q| v3(-q.0, q.1, 0.0)).skip(1));
    let path = crate::build::fillet(&loop_, 0.16, b.segs(5, 1));
    let hole = Region::polygon(path[..path.len() - 1].iter().map(|q| q.truncate()));
    let face = outer.minus(&hole);
    for (x, sign) in [(0.0, -toward), (0.05 * toward, toward)] {
        // One face looks into the section, and the other into the bellows.
        let f = Flat::new(v3(-s + x, 0.0, 0.0), Vec3::Y * sign, Vec3::Z);
        b.set(Mat::Satin, 0xe4e4e0);
        b.sheet(
            &f,
            &face.map(|q| v2(q.x * sign, q.y)),
            0.0,
            rim(0.004, 0.026),
        );
    }
}

fn front_room(b: &mut Builder, p: &Plan, r: &Room, level: Level) {
    p.skins[0].lining(
        b,
        0.055,
        [0.41, JOINT[0]],
        FLOOR - 0.02,
        SPLIT,
        2.55,
        [(Mat::Panel, 0xa3a3a0), (Mat::Satin, 0xd9dad8)],
    );
    let black = [(Mat::Satin, 0x1f2022); 2];
    p.skins[0].lining(b, 0.060, [0.41, 1.60], FLOOR, SPLIT, 2.55, black);
    windshield_trim(b, &p.skins[0].shell, GLASS, -0.325);
    floor(b, &flat(0.30, JOINT[0], 1.265), FLOOR, GRAY);
    arch(b, JOINT[0], -1.0);
    let cab = level == Level::Cab;
    if level > Level::Near {
        return;
    }
    let [w0, w1] = r.front;
    for side in [-1.0f32, 1.0] {
        let s = if side < 0.0 { [w0, w1] } else { [1.88, w1] };
        let (at, normal) = front_housing(b, side, s, [FLOOR, 1.10], WALL);
        if cab && side < 0.0 {
            sign(b, "housing", at, normal, sign_size("housing"));
        }
        // Pedestals under the seats over the middle wheels.
        wheel_box(
            b,
            side,
            r.middle,
            [FLOOR, FLOOR + 0.30],
            WALL,
            0.72,
            0x6f7376,
        );
        let y = side * (WALL - 0.49);
        let a = if side < 0.0 { w0 + 0.12 } else { 2.52 };
        pole(
            b,
            &[
                v3(-a, y, 1.08),
                v3(-a, y, 1.24),
                v3(-w1 + 0.10, y, 1.24),
                v3(-w1 + 0.10, y, 0.92),
            ],
            0.06,
        );
    }
    for &(s, side) in &r.securements {
        let (y0, y1) = (side * 0.52, side * 1.22);
        floor(
            b,
            &Region::rect(v2(-s - 0.68, y0.min(y1)), v2(-s + 0.62, y0.max(y1))),
            FLOOR + 0.0015,
            0x7f8486,
        );
        b.within(shift(-4.56, side * 0.79, FLOOR), |b| {
            wheelchair_barrier(b, side);
            barrier_grip(b, side);
        });
        arched_pole(b, v3(-4.56, side * 0.45, FLOOR + 1.08));
        let wall = p.skins[0].layout(side < 0.0);
        rail_arm(b, wall, 4.16, side * 0.46, RAIL, side * WALL);
        if cab {
            let wall = side * (WALL - 0.010);
            sign(
                b,
                "extra_space",
                v3(-5.0, wall, 1.22),
                Vec3::NEG_Y * side,
                v2(0.44, 0.082),
            );
            sign(
                b,
                "wheelchair",
                v3(-3.12, wall, 1.22),
                Vec3::NEG_Y * side,
                v2(0.08, 0.08),
            );
        }
    }
    let ends = [2.75, JOINT[0] - 0.12];
    poles(b, &r.seating[0], ends, &[3.50]);
    // On the edges of the pedestals over the middle wheels.
    let [m0, m1] = r.middle;
    for side in [-1.0f32, 1.0] {
        for s in [m0 + 0.10, m1 - 0.10] {
            arched_pole(b, v3(-s, side * 0.53, FLOOR + 0.35));
        }
    }
    // Panels at the joint, with steel frames, beside the inward seats.
    for side in [-1.0f32, 1.0] {
        end_panel(b, JOINT[0] - 0.06, side);
        pole(
            b,
            &[
                v3(-w1 - 0.02, side * 0.565, FLOOR),
                v3(-w1 - 0.02, side * 0.565, 2.75),
            ],
            0.0,
        );
    }
    if p.metro {
        door_panels(b, p.doors[1], FLOOR, cab);
    }
    if cab {
        cords(b, p, 0);
    }
}

fn rear_room(b: &mut Builder, p: &Plan, r: &Room, level: Level) {
    p.skins[1].lining(
        b,
        0.055,
        [JOINT[1], BACK],
        FLOOR - 0.02,
        SPLIT,
        2.55,
        [(Mat::Panel, 0xa3a3a0), (Mat::Satin, 0xd9dad8)],
    );
    arch(b, JOINT[1], 1.0);
    let aisle = 0.40;
    floor(b, &flat(JOINT[1], r.deck, 1.265), FLOOR, GRAY);
    floor(b, &flat(r.deck, r.deck + 0.32, aisle), STEP, GRAY);
    let deck = flat(r.deck, BACK, 1.25).minus(&flat(r.deck - 0.01, r.deck + 0.32, aisle));
    floor(b, &deck, DECK, GRAY);
    // The yellow box around the step.
    let (s0, s1) = (r.deck, r.deck + 0.32);
    let q = |s: f32, y: f32, z: f32| v3(-s, y, z);
    b.set(Mat::Floor, 0x6f7477);
    for (y0, y1) in [(-1.24, -aisle), (aisle, 1.24)] {
        b.quad([
            q(s0, y0, FLOOR),
            q(s0, y1, FLOOR),
            q(s0, y1, DECK),
            q(s0, y0, DECK),
        ]);
    }
    b.set(Mat::Rubber, YELLOW);
    b.quad([
        q(s0, -aisle, FLOOR),
        q(s0, -aisle, DECK),
        q(s1, -aisle, DECK),
        q(s1, -aisle, FLOOR),
    ]);
    b.quad([
        q(s1, aisle, FLOOR),
        q(s1, aisle, DECK),
        q(s0, aisle, DECK),
        q(s0, aisle, FLOOR),
    ]);
    for (s, z0, z1) in [(s0, FLOOR, STEP), (s1, STEP, DECK)] {
        step(b, s, [-aisle, aisle], [z0, z1], false);
        b.set(Mat::Rubber, YELLOW);
        b.quad([
            q(s - 0.002, -aisle, z0),
            q(s - 0.002, aisle, z0),
            q(s - 0.002, aisle, z1),
            q(s - 0.002, -aisle, z1),
        ]);
        if b.detail > 0.35 {
            sign(
                b,
                "step",
                q(s - 0.004, 0.0, (z0 + z1) * 0.5),
                Vec3::X,
                v2(0.5, 0.075),
            );
        }
    }
    // Riser of the rear row, and the rear wall.
    let s = BACK - 0.62;
    b.set(Mat::Floor, 0x6f7477);
    b.quad([
        q(s, -1.24, DECK),
        q(s, 1.24, DECK),
        q(s, 1.24, DECK + 0.12),
        q(s, -1.24, DECK + 0.12),
    ]);
    floor(b, &flat(s, BACK, 1.25), DECK + 0.12, GRAY);
    b.set(Mat::Satin, 0xdcdcd8);
    b.quad([
        q(BACK, -1.26, DECK),
        q(BACK, 1.26, DECK),
        q(BACK, 1.26, 2.82),
        q(BACK, -1.26, 2.82),
    ]);
    louvers(b, v3(-BACK + 0.004, 0.0, 2.12), v2(1.50, 0.50));
    let cab = level == Level::Cab;
    if level > Level::Near {
        return;
    }
    for (at, turn) in (0..r.bikes.slots()).filter_map(|k| r.bikes.stand(k)) {
        bike_stand(b, at, turn);
    }
    if cab && matches!(r.bikes, BikeStorage::Stands { .. }) {
        let at = v3(-13.1, WALL - 0.02, 1.16);
        sign(b, "bike_zone", at, Vec3::NEG_Y, sign_size("bike_zone"));
    }
    let ends = [JOINT[1] + 0.12, BACK - 1.1];
    poles(b, &r.seating[1], ends, &[11.40, r.deck + 1.80]);
    if cab {
        for s in [0.32, 0.46] {
            strap(b, v3(-JOINT[1] - s, 0.46, RAIL - 0.018), 0.28);
        }
    }
    let door = p.doors[p.doors.len() - 1];
    door_panels(b, door, FLOOR, cab);
    stub_wall(
        b,
        v3(-r.deck + 0.025, 0.46, DECK),
        v3(-r.deck + 0.037, 1.20, 1.62),
        0xc9cac8,
    );
    for side in [-1.0f32, 1.0] {
        end_panel(b, JOINT[1] + 0.06, side);
        let s = r.deck - 0.03;
        pole(
            b,
            &[v3(-s, side * 0.45, FLOOR), v3(-s, side * 0.45, 2.75)],
            0.0,
        );
        if cab {
            let name = if side > 0.0 { "pole_en" } else { "pole_es" };
            sign(
                b,
                name,
                v3(-s + 0.019, side * 0.45, 1.86),
                Vec3::X,
                v2(0.036, 0.56),
            );
        }
    }
    if cab {
        for (name, y) in [("safety", -0.42), ("security", 0.0), ("video", 0.44)] {
            sign(
                b,
                name,
                v3(-BACK + 0.004, y, 2.54),
                Vec3::X,
                sign_size(name),
            );
        }
        cords(b, p, 1);
    }
}

/// Steel-framed gray panel beside the seats at the joint.
fn end_panel(b: &mut Builder, s: f32, side: f32) {
    let y = |d: f32| side * (WALL - 0.10 - d);
    let (a, c) = (y(0.60), y(0.04));
    b.set(Mat::Satin, 0x8d9194);
    b.block(
        v3(-s - 0.006, a.min(c), FLOOR + 0.30),
        v3(-s + 0.006, a.max(c), FLOOR + 0.80),
        0.003,
    );
    pole(
        b,
        &[
            v3(-s, y(0.02), FLOOR + 0.02),
            v3(-s, y(0.02), FLOOR + 0.82),
            v3(-s, y(0.62), FLOOR + 0.82),
            v3(-s, y(0.62), FLOOR + 0.28),
            v3(-s, y(0.02), FLOOR + 0.28),
        ],
        0.07,
    );
}

/// Post with a cradle for the front wheel of a bike at `at`, and a loop with a
/// ball handle, which closes over the wheel.
fn bike_stand(b: &mut Builder, at: Vec3, turn: Quat) {
    const HUB: Vec3 = Vec3::new(0.53, 0.0, 0.34);
    let hub = at + turn * HUB;
    let foot = hub.with_z(FLOOR);
    // Around the hub, from straight ahead of the wheel and upward.
    let around = |degrees: f32, radius: f32, side: f32| {
        let (z, x) = degrees.to_radians().sin_cos();
        HUB + v3(x * radius, side, z * radius)
    };
    b.set(Mat::Satin, 0x1d1e20);
    b.block(
        foot - v3(0.09, 0.07, 0.0),
        foot + v3(0.09, 0.07, 0.012),
        0.004,
    );
    b.tube(&[foot, hub - Vec3::Z * 0.40], 0.024, 12);
    b.within(Affine3A::from_rotation_translation(turn, at), |b| {
        for side in [-0.045f32, 0.045] {
            let arc: Vec<Vec3> = (0..=8)
                .map(|k| around(-140.0 + 15.0 * k as f32, 0.375, side))
                .collect();
            b.tube(&arc, 0.009, 8);
            let arm: Vec<Vec3> = (0..=6)
                .map(|k| around(-20.0 + 15.0 * k as f32, 0.385, side))
                .collect();
            b.tube(&arm, 0.007, 8);
        }
        for degrees in [-140.0f32, -95.0, -50.0, -20.0, 70.0] {
            let ends = [-0.045, 0.045].map(|side| around(degrees, 0.38, side));
            b.tube(&ends, 0.008, 8);
        }
        let ball = around(70.0, 0.40, 0.0);
        b.tube(&[ball, ball + v3(0.03, 0.0, 0.07)], 0.007, 8);
        b.lathe(
            ball + v3(0.03, 0.0, 0.06),
            Vec3::Z,
            &[
                (0.0, 0.0),
                (0.016, 0.005),
                (0.022, 0.022),
                (0.016, 0.039),
                (0.0, 0.044),
            ],
            14,
        );
    });
}

/// Panels and poles in front of and behind a rear door.
fn door_panels(b: &mut Builder, [d0, d1]: [f32; 2], z: f32, cab: bool) {
    for (s, at) in [(d0 - 0.03, 0.02), (d1 + 0.06, -0.02)] {
        stub_wall(
            b,
            v3(-s - 0.006, -1.20, z + 0.26),
            v3(-s + 0.006, -0.52, z + 1.05),
            0xc9cac8,
        );
        pole(b, &[v3(-s + at, -0.50, z), v3(-s + at, -0.50, 2.75)], 0.0);
        pole(b, &[v3(-s, -1.20, 1.72), v3(-s, -0.50, 1.72)], 0.0);
    }
    if cab {
        sign(
            b,
            "door_caution",
            v3(-d1 - 0.03, -1.18, 1.75),
            Vec3::Y,
            v2(0.05, 0.42),
        );
        sign(
            b,
            "no_lean",
            v3(-d0 + 0.09, -1.18, 1.75),
            Vec3::Y,
            v2(0.10, 0.22),
        );
        sign(
            b,
            "touch_here",
            v3(-d1 - 0.045, -1.17, 1.45),
            Vec3::Y,
            v2(0.06, 0.20),
        );
    }
}

/// Where the pole at `s` crosses the rail, and where the pole meets the ceiling.
fn arc(s: f32, side: f32) -> [Vec3; 2] {
    [v3(-s, side * 0.46, RAIL), v3(-s, side * 0.62, 2.77)]
}

/// Pole from a grip at `foot` past the rail to the ceiling, in one curve.
fn arched_pole(b: &mut Builder, foot: Vec3) {
    let [rail, top] = arc(-foot.x, foot.y.signum());
    grip_pole(b, &[foot, rail, top], 0.50);
    fitting(b, rail - Vec3::X * 0.03, rail + Vec3::X * 0.03, 0.024);
}

/// Seat feet and poles, and the overhead rails, with hangers at `hangers`.
fn poles(b: &mut Builder, seating: &Seating, [s0, s1]: [f32; 2], hangers: &[f32]) {
    for (_, at) in seating.rows() {
        seat_foot(b, at + v3(-0.08, 0.0, 0.0), 0.38);
        arched_pole(b, at + v3(-0.36, at.y.signum() * -0.10, 1.05));
    }
    for side in [-1.0f32, 1.0] {
        let ([a, up], [c, down]) = (arc(s0 + 0.06, side), arc(s1 - 0.06, side));
        let ends = [up.with_x(-s0), down.with_x(-s1)];
        pole(b, &[ends[0], a, c, ends[1]], 0.12);
        for &s in hangers {
            let [rail, top] = arc(s, side);
            pole(b, &[rail, top], 0.0);
            fitting(b, rail - Vec3::X * 0.03, rail + Vec3::X * 0.03, 0.024);
        }
    }
}

fn cords(b: &mut Builder, p: &Plan, section: usize) {
    for right in [true, false] {
        let side = if right { -1.0f32 } else { 1.0 };
        let y = side * (WALL - 0.045);
        for (i, w) in p.skins[section].layout(right).windows.iter().enumerate() {
            if w.max.x < 1.5 {
                continue;
            }
            let z = VENT - 0.03;
            cord(b, &[v3(-w.min.x + 0.03, y, z), v3(-w.max.x - 0.03, y, z)]);
            if i % 2 == 1 || w.max.x - w.min.x > 1.5 {
                window_release(b, v3(-w.min.x - 0.05, side * (WALL - 0.01), 1.80), side);
            }
        }
    }
}

fn layout(spec: &VehicleSpec, p: &Plan, r: &Room) -> Interior {
    let mut out = Interior {
        joint: spec.articulation,
        aisle: vec![
            v3(-spec.doors[0].offset, 0.0, FLOOR),
            v3(-r.deck, 0.0, FLOOR),
            v3(-r.deck - 0.16, 0.0, STEP),
            v3(-r.deck - 0.34, 0.0, DECK),
            v3(-BACK + 0.7, 0.0, DECK),
        ],
        doors: spec
            .doors
            .iter()
            .enumerate()
            .map(|(i, d)| Doorway {
                sill: v3(-d.offset, -1.27, FLOOR),
                ramp: d.mobility_aid.is_some(),
                level: false,
                plate: None,
                entrance: i == 0,
            })
            .collect(),
        farebox: Some(v3(-0.80, -0.50, FLOOR)),
        bikes: r.bikes,
        ..Interior::default()
    };
    r.seating[0].fill(&mut out);
    let mut rear = Interior::default();
    r.seating[1].fill(&mut rear);
    let first = out.seats.len() as u16;
    out.seats.extend(rear.seats.into_iter().map(|mut s| {
        s.beside = s.beside.map(|i| i + first);
        s
    }));
    out.securements = r
        .securements
        .iter()
        .map(|&(s, side)| SecurementArea {
            pos: v3(-s, side * 0.86, FLOOR),
            rear_facing: false,
        })
        .collect();
    let mut stand = |from: f32, to: f32, z: f32| {
        let mut s = from;
        let mut k = 0;
        while s < to {
            let hold = if k % 2 == 0 {
                Hold::Pole
            } else {
                Hold::SeatBack
            };
            out.standing.push(StandingSpot {
                pos: v3(-s, if k % 2 == 0 { 0.2 } else { -0.2 }, z),
                hold,
            });
            s += 0.25;
            k += 1;
        }
    };
    // The joint, and the aisle between the benches on the deck, are out of reach
    // of the poles.
    stand(r.front[1], JOINT[0] - 0.2, FLOOR);
    stand(11.8, r.deck - 0.2, FLOOR);
    stand(r.deck + 0.55, r.deck + 1.6, DECK);
    stand(r.deck + 2.6, BACK - 0.9, DECK);
    out.standing.truncate(spec.standees as usize);
    out.stowage = p.doors[1..]
        .iter()
        .map(|d| v3(-(d[0] + d[1]) * 0.5, -0.85, FLOOR))
        .collect();
    out
}
