//! Passenger cabin of the Gillig Low Floor, after photos of 3006, 6084, 6362,
//! and 6599.

use glam::{Affine3A, Vec3};
use rtd_core::vehicle::VehicleSpec;
use rtd_passengers::{
    BikeStorage, Doorway, Hold, Interior, SeatKind, SecurementArea, StandingSpot,
};

use super::Detail;
use super::gillig::{FLOOR, Plan, VENT};
use crate::build::Builder;
use crate::interior::*;
use crate::model::{Beam, Level, VehicleModel};
use crate::palette::{self, Mat};
use crate::parts::*;
use crate::region::Region;

/// Inner face of the walls, and the height at which the panels change color.
const WALL: f32 = 1.225;
const SPLIT: f32 = 1.44;
const DECK: f32 = 0.80;
const CEILING: Ceiling = Ceiling {
    x: [0.0; 2],
    wall: glam::Vec2::new(1.205, 2.515),
    light: glam::Vec2::new(1.02, 2.585),
    cove: glam::Vec2::new(0.62, 2.735),
    top: 2.755,
};

struct Room {
    /// Where the deck begins, and the rear wall.
    deck: f32,
    rear: f32,
    /// Extent of the front wheel housings.
    wheels: [f32; 2],
    door: [[f32; 2]; 2],
    style: SeatStyle,
    seating: Seating,
    /// `(s, side)` of the wheelchair barriers.
    barriers: Vec<(f32, f32)>,
    securements: Vec<(f32, f32)>,
}

fn room(spec: &VehicleSpec, p: &Plan) -> Room {
    let door = [0, 1].map(|i| {
        let d = &spec.doors[i];
        [d.offset - d.width * 0.5, d.offset + d.width * 0.5]
    });
    let deck = door[1][1] + 0.10;
    let rear = spec.length - 0.86;
    let style = if spec.id.contains("6300") || spec.id.contains("3000") {
        SeatStyle::Molded
    } else {
        SeatStyle::Stainless
    };
    let mut st = Seating::default();
    let mut barriers = Vec::new();
    let securements;
    let reg = SeatKind::Regular;
    if p.short {
        // Street side: two benches of three fold for both wheelchairs.
        st.bench(1.90, 3, 1.0, FLOOR, WALL, style, SeatKind::Flip(0));
        st.bench(3.34, 3, 1.0, FLOOR, WALL, style, SeatKind::Flip(1));
        securements = vec![(2.55, 1.0), (3.98, 1.0)];
        st.bench(1.70, 1, -1.0, FLOOR + 0.12, WALL, style, SeatKind::Priority);
        st.bench(2.30, 3, -1.0, FLOOR, WALL, style, SeatKind::Priority);
        for side in [-1.0, 1.0] {
            for k in 0..2 {
                st.pair(
                    deck + 0.62 + 0.74 * k as f32,
                    side,
                    DECK,
                    WALL,
                    style,
                    reg,
                    false,
                );
            }
        }
        st.bench(deck + 1.75, 1, 1.0, DECK, WALL, style, reg);
        st.bench(deck + 1.75, 2, -1.0, DECK, WALL, style, reg);
        st.rear_row(rear - 0.32, 5, DECK + 0.15, WALL, style);
    } else {
        st.bench(3.05, 3, -1.0, FLOOR, WALL, style, SeatKind::Flip(0));
        st.bench(3.05, 3, 1.0, FLOOR, WALL, style, SeatKind::Flip(1));
        barriers = vec![(4.56, -1.0), (4.56, 1.0)];
        securements = vec![(3.72, -1.0), (3.72, 1.0)];
        for k in 0..2 {
            st.pair(5.10 + 0.76 * k as f32, -1.0, FLOOR, WALL, style, reg, false);
        }
        for k in 0..4 {
            st.pair(5.10 + 0.76 * k as f32, 1.0, FLOOR, WALL, style, reg, false);
        }
        for side in [-1.0, 1.0] {
            for k in 0..2 {
                st.pair(
                    deck + 0.55 + 0.75 * k as f32,
                    side,
                    DECK,
                    WALL,
                    style,
                    reg,
                    false,
                );
            }
            st.bench(deck + 1.76, 3, side, DECK, WALL, style, reg);
        }
        st.rear_row(rear - 0.32, 5, DECK + 0.15, WALL, style);
    }
    Room {
        deck,
        rear,
        wheels: [door[0][1] + 0.05, if p.short { 1.86 } else { 2.93 }],
        door,
        style,
        seating: st,
        barriers,
        securements,
    }
}

pub(super) fn build(m: &mut VehicleModel, spec: &VehicleSpec, p: &Plan, detail: Detail) {
    let r = room(spec, p);
    m.interior = layout(spec, &r);
    m.images = palette::images((detail == Detail::Player).then(|| &*super::gillig_cab::ART));
    let node = m.node("interior", Some(0), Affine3A::IDENTITY);
    let lamp = m.node("lamp.interior", Some(0), Affine3A::IDENTITY);
    let ceiling = Ceiling {
        x: [-0.42, -r.rear],
        ..CEILING
    };
    for &level in detail.levels() {
        if level == Level::Far {
            continue;
        }
        m.mesh(node, level, |b| {
            b.sky = 90;
            shell(b, p, &r, &ceiling);
            r.seating.build(b);
            furnish(b, p, &r, level);
        });
        m.mesh(lamp, level, |b| {
            b.sky = 60;
            b.set(Mat::LampCeiling, 0xffffff);
            ceiling.lights(b);
        });
    }
    let n = if detail == Detail::Player { 6 } else { 2 };
    for i in 0..n {
        let s = 1.9 + (r.rear - 2.6) * (i as f32 + 0.5) / n as f32;
        m.beams.push(Beam::ceiling(lamp, v3(-s, 0.0, 2.68)));
    }
}

/// Walls, floor, ceiling, and ends.
fn shell(b: &mut Builder, p: &Plan, r: &Room, ceiling: &Ceiling) {
    let panel = if r.style == SeatStyle::Molded {
        0x9d9a94
    } else {
        0xa9a9a6
    };
    p.skin.lining(
        b,
        0.055,
        [0.37, r.rear],
        FLOOR - 0.02,
        SPLIT,
        2.53,
        [(Mat::Panel, panel), (Mat::Satin, 0xeeeeea)],
    );
    ceiling.build(b, 0);
    let flat = |s0: f32, s1: f32, y: f32| Region::rect(v2(-s1, -y), v2(-s0, y));
    let gray = 0x9a9e9f;
    floor(b, &flat(0.30, r.deck, 1.265), FLOOR, gray);
    let aisle = 0.44;
    floor(
        b,
        &flat(r.deck, r.deck + 0.30, aisle),
        FLOOR + (DECK - FLOOR) * 0.5,
        gray,
    );
    let deck = flat(r.deck, r.rear, 1.25).minus(&flat(r.deck - 0.01, r.deck + 0.30, aisle));
    floor(b, &deck, DECK, gray);
    step(
        b,
        r.deck,
        [-aisle, aisle],
        [FLOOR, (FLOOR + DECK) * 0.5],
        true,
    );
    step(
        b,
        r.deck + 0.30,
        [-aisle, aisle],
        [(FLOOR + DECK) * 0.5, DECK],
        true,
    );
    // Faces of the deck beside the steps.
    b.set(Mat::Floor, 0x7d8284);
    let q = |s: f32, y: f32, z: f32| v3(-s, y, z);
    for (y0, y1) in [(-1.24, -aisle), (aisle, 1.24)] {
        b.quad([
            q(r.deck, y0, FLOOR),
            q(r.deck, y1, FLOOR),
            q(r.deck, y1, DECK),
            q(r.deck, y0, DECK),
        ]);
    }
    let (s0, s1) = (r.deck, r.deck + 0.30);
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
    // Riser of the rear row.
    let s = r.rear - 0.62;
    b.quad([
        q(s, -1.24, DECK),
        q(s, 1.24, DECK),
        q(s, 1.24, DECK + 0.15),
        q(s, -1.24, DECK + 0.15),
    ]);
    floor(b, &flat(s, r.rear, 1.25), DECK + 0.15, gray);
    // Rear wall.
    b.set(Mat::Satin, 0xeeeeea);
    let s = r.rear;
    b.quad([
        q(s, -1.26, DECK),
        q(s, 1.26, DECK),
        q(s, 1.26, 2.80),
        q(s, -1.26, 2.80),
    ]);
    louvers(b, v3(-r.rear + 0.004, 0.0, 2.10), v2(1.34, 0.62));
    if b.detail > 0.6 {
        for (name, y) in [("safety", -0.42), ("security", 0.0), ("video", 0.44)] {
            sign(
                b,
                name,
                v3(-r.rear + 0.004, y, 2.52),
                Vec3::X,
                sign_size(name),
            );
        }
    }
    // Front cap over the destination sign.
    b.set(Mat::Satin, 0xd9d9d5);
    extrude_cap(b);
}

/// Cover over the destination sign, above the windshield, facing the rear.
fn extrude_cap(b: &mut Builder) {
    let pts = [
        v2(-0.24, 2.40),
        v2(-0.42, 2.43),
        v2(-0.50, 2.50),
        v2(-0.52, 2.80),
    ];
    for w in pts.windows(2) {
        let (a, c) = (w[0], w[1]);
        b.quad([
            v3(a.x, 1.24, a.y),
            v3(c.x, 1.24, c.y),
            v3(c.x, -1.24, c.y),
            v3(a.x, -1.24, a.y),
        ]);
    }
}

fn furnish(b: &mut Builder, p: &Plan, r: &Room, level: Level) {
    let cab = level == Level::Cab;
    let near = level <= Level::Near;
    // Wheel housings.
    let [w0, w1] = r.wheels;
    if p.short {
        wheel_box(b, 1.0, [1.62, 1.88], [FLOOR, 1.05], WALL, 0.62, 0x5b6064);
        wheel_box(
            b,
            -1.0,
            [w0, 2.28],
            [FLOOR, FLOOR + 0.12],
            WALL,
            0.62,
            0x6b7073,
        );
    } else {
        wheel_box(b, 1.0, [1.88, w1], [FLOOR, 1.10], WALL, 0.64, 0x2a2b2e);
        wheel_box(b, -1.0, [w0, w1], [FLOOR, 1.10], WALL, 0.64, 0x2a2b2e);
        if near {
            for side in [-1.0f32, 1.0] {
                let y = side * (WALL - 0.60);
                let a = if side < 0.0 { w0 + 0.12 } else { 2.0 };
                pole(
                    b,
                    &[
                        v3(-a, y, 1.08),
                        v3(-a, y, 1.22),
                        v3(-w1 + 0.12, y, 1.22),
                        v3(-w1 + 0.12, y, 1.08),
                    ],
                    0.06,
                );
            }
        }
    }
    // Wheelchair floor areas, barriers, and signs.
    for &(s, side) in &r.securements {
        let (y0, y1) = (side * 0.52, side * 1.22);
        floor(
            b,
            &Region::rect(v2(-s - 0.68, y0.min(y1)), v2(-s + 0.62, y0.max(y1))),
            FLOOR + 0.0015,
            0x2f5596,
        );
        if cab {
            sign(
                b,
                "priority",
                v3(-s, side * (WALL - 0.012), 1.36),
                Vec3::NEG_Y * side,
                v2(0.42, 0.15) * 0.8,
            );
        }
    }
    for &(s, side) in &r.barriers {
        b.within(shift(-s, side * 0.79, FLOOR), |b| {
            wheelchair_barrier(b, side)
        });
        if cab {
            sign(
                b,
                "extra_space",
                v3(-s - 0.55, side * (WALL - 0.010), 1.37),
                Vec3::NEG_Y * side,
                v2(0.62, 0.115),
            );
        }
    }
    if near {
        for (i, pl) in r.seating.places.iter().enumerate() {
            // One foot carries each transverse pair, at the aisle.
            if pl.loop_grip && !pl.seat.window {
                let at = pl.seat.pos;
                seat_foot(b, at + v3(-0.08, 0.0, 0.0), 0.38);
                if i % 4 == 1 {
                    let y = at.y + at.y.signum() * -0.10;
                    let foot = v3(at.x - 0.36, y, at.z + 1.05);
                    let top = v3(at.x - 0.36, at.y.signum() * 0.46, 2.28);
                    fitting(
                        b,
                        foot - v3(0.0, 0.0, 0.05),
                        foot + v3(0.0, 0.0, 0.10),
                        0.028,
                    );
                    pole(b, &[foot, foot + v3(0.0, 0.0, 0.62), top], 0.10);
                }
            }
        }
    }
    if !near {
        return;
    }
    let rail_end = r.deck + if p.short { 1.6 } else { 2.9 };
    let first = if p.short { 1.9 } else { 2.75 };
    for side in [-1.0f32, 1.0] {
        overhead_rail(b, [-first, -r.deck + 0.12], side * 0.46, 2.28, 2.74);
        overhead_rail(b, [-r.deck - 0.35, -rail_end], side * 0.46, 2.34, 2.74);
        if cab {
            let n = ((r.deck - first - 0.6) / 0.62) as i32;
            for i in 0..n {
                strap(b, v3(-first - 0.4 - 0.62 * i as f32, side * 0.46, 2.262));
            }
        }
        // Poles at the steps and at the end of the front housings.
        let s = r.deck - 0.03;
        pole(
            b,
            &[v3(-s, side * 0.49, FLOOR), v3(-s, side * 0.49, 2.72)],
            0.0,
        );
        if cab {
            let name = if side > 0.0 { "pole_en" } else { "pole_es" };
            sign(
                b,
                name,
                v3(-s + 0.019, side * 0.49, 1.86),
                Vec3::X,
                v2(0.036, 0.56),
            );
        }
        if !p.short {
            let y = side * (WALL - 0.66);
            pole(b, &[v3(-w1 - 0.02, y, FLOOR), v3(-w1 - 0.02, y, 2.72)], 0.0);
        }
    }
    // Panels in front of and behind the rear door.
    let [d0, d1] = r.door[1];
    let panel = 0xe8e8e4;
    stub_wall(
        b,
        v3(-d0 + 0.02, -1.20, 0.62),
        v3(-d0 + 0.032, -0.52, 1.34),
        panel,
    );
    pole(
        b,
        &[v3(-d0 + 0.026, -0.50, FLOOR), v3(-d0 + 0.026, -0.50, 2.72)],
        0.0,
    );
    stub_wall(
        b,
        v3(-d1 - 0.075, -1.20, DECK),
        v3(-d1 - 0.063, -0.50, 1.62),
        panel,
    );
    stub_wall(
        b,
        v3(-r.deck + 0.025, 0.50, DECK),
        v3(-r.deck + 0.037, 1.20, 1.62),
        panel,
    );
    if cab {
        // Header over the rear door, with the caution decals.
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
        cords_and_releases(b, p, r);
    }
}

fn cords_and_releases(b: &mut Builder, p: &Plan, r: &Room) {
    for right in [true, false] {
        let side = if right { -1.0f32 } else { 1.0 };
        let l = p.skin.layout(right);
        let y = side * (WALL - 0.045);
        let mut run: Vec<Vec3> = Vec::new();
        for (i, w) in l.windows.iter().enumerate() {
            if w.max.x < 1.6 {
                continue;
            }
            // The rear door breaks the cord.
            let gap = right
                && w.min.x > r.door[1][1]
                && run.last().is_some_and(|q| -q.x < r.door[1][0] + 0.05);
            if gap {
                cord(b, &run);
                run.clear();
            }
            let z = VENT - 0.03;
            run.push(v3(-w.min.x + 0.03, y, z));
            run.push(v3(-w.max.x - 0.03, y, z));
            if i % 2 == 1 || w.max.x - w.min.x > 1.0 {
                window_release(b, v3(-w.min.x - 0.05, side * (WALL - 0.01), 1.80), side);
            }
        }
        if run.len() > 1 {
            cord(b, &run);
        }
    }
}

fn layout(spec: &VehicleSpec, r: &Room) -> Interior {
    let mut out = Interior {
        aisle: vec![
            v3(-spec.doors[0].offset, 0.0, FLOOR),
            v3(-r.deck, 0.0, FLOOR),
            v3(-r.deck - 0.15, 0.0, (FLOOR + DECK) * 0.5),
            v3(-r.deck - 0.32, 0.0, DECK),
            v3(-r.rear + 0.7, 0.0, DECK),
        ],
        doors: spec
            .doors
            .iter()
            .enumerate()
            .map(|(i, d)| Doorway {
                sill: v3(-d.offset, -1.27, FLOOR),
                ramp: d.mobility_aid.is_some(),
                level: false,
                entrance: i == 0,
            })
            .collect(),
        farebox: Some(v3(-1.05, -0.30, FLOOR)),
        bikes: BikeStorage::FrontRack { slots: 2 },
        ..Interior::default()
    };
    r.seating.fill(&mut out);
    out.securements = r
        .securements
        .iter()
        .map(|&(s, side)| SecurementArea {
            pos: v3(-s, side * 0.86, FLOOR),
            rear_facing: false,
        })
        .collect();
    let mut s = r.wheels[1];
    let mut k = 0;
    while s < r.deck - 0.25 {
        let beside_door = s > r.door[1][0] - 0.1;
        out.standing.push(StandingSpot {
            pos: v3(-s, if k % 2 == 0 { 0.2 } else { -0.2 }, FLOOR),
            hold: if beside_door || k % 4 == 0 {
                Hold::Pole
            } else if k % 2 == 0 {
                Hold::SeatBack
            } else {
                Hold::Strap
            },
        });
        s += 0.32;
        k += 1;
    }
    let mut s = r.deck + 0.55;
    while s < r.rear - 0.9 {
        out.standing.push(StandingSpot {
            pos: v3(-s, 0.0, DECK),
            hold: Hold::Pole,
        });
        s += 0.42;
    }
    let door = r.door[1];
    out.stowage = vec![
        v3(-(door[0] + door[1]) * 0.5, -0.85, FLOOR),
        v3(-r.wheels[1] - 0.3, 0.75, FLOOR),
    ];
    out
}
