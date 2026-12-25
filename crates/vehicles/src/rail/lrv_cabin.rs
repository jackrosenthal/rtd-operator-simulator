//! Passenger space of the light rail cars.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Affine3A, Quat, Vec2, Vec3};
use rtd_core::vehicle::VehicleSpec;
use rtd_passengers::{
    BikeStorage, Doorway, Hold, Interior, Seat, SeatKind, SecurementArea, StandingSpot,
};

use super::art::{POSTERS, floor_symbol, sign, sign_on};
use super::lrv::{DOORS, FLOOR, JOINT};
use super::panels::Shell;
use super::{End, art, bounce, floor, plain, shade};
use crate::animate::{Input, Path};
use crate::build::{Builder, fillet, rim};
use crate::interior::{STAINLESS, YELLOW, extrude, fade, fitting, pole};
use crate::model::{Beam, Level, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::Flat;
use crate::region::{Region, rounded_rect};

/// Depth of the walls, from the paint to the lining.
const WALL: f32 = 0.085;
/// Distance of the lining from the center line.
const INNER: f32 = 1.327 - WALL;
const CEILING: f32 = 3.09;
pub const BULKHEAD: f32 = 2.03;
/// Aisle edge of the stairs and the seats.
const EDGE: f32 = 0.50;
const MAROON: u32 = 0x6d1a26;
const LAMINATE: u32 = 0xe9e8e2;
const RAIL: f32 = 2.86;
/// Half the width of a bench, and its middle's distance from the center
/// line, with the outer end at the wall.
const BENCH: f32 = 0.42;
const BENCH_AT: f32 = INNER - BENCH - 0.005;

/// Seats of an order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// 101-149 and 201-323: facing pairs, 48 seats.
    Facing,
    /// 324-352: rows, 56 seats of which 8 fold up.
    Rows,
}

impl Order {
    pub fn of(number: u32) -> Self {
        if number >= 324 {
            Self::Rows
        } else {
            Self::Facing
        }
    }
}

/// Bench for two across the car.
#[derive(Clone, Copy, Debug)]
struct Bench {
    /// `s` below the middle of the cushion.
    s: f32,
    side: f32,
    /// Faces the cab.
    forward: bool,
    folds: bool,
}

fn benches(order: Order) -> Vec<Bench> {
    // `s` of each cushion's middle, and whether the riders face the cab.
    let list: &[(f32, bool, bool)] = match order {
        Order::Facing => &[
            (3.80, false, false),
            (6.00, true, false),
            (6.74, false, false),
            (8.03, true, false),
            (10.38, false, false),
            (11.55, true, false),
        ],
        Order::Rows => &[
            (3.80, false, false),
            (5.72, true, true),
            (6.49, true, false),
            (7.26, true, false),
            (8.03, true, false),
            (10.38, false, false),
            (11.55, true, false),
        ],
    };
    list.iter()
        .flat_map(|&(s, forward, folds)| {
            [-1.0, 1.0].map(|side| Bench {
                s,
                side,
                forward,
                folds,
            })
        })
        .collect()
}

/// Middle of the clear floor for wheelchairs, in each half.
const CLEAR: f32 = 4.85;

pub fn build(
    m: &mut VehicleModel,
    end: End,
    shell: &Shell,
    spec: &VehicleSpec,
    order: Order,
    blue: bool,
) {
    let list = benches(order);
    end.part(m, "cabin", Level::Mid, Affine3A::IDENTITY, |b| {
        b.sky = 70;
        plain(b);
        surfaces(b, shell);
        for x in &list {
            bench(b, x, blue);
        }
    });
    end.part(m, "cabin.rails", Level::Near, Affine3A::IDENTITY, |b| {
        b.sky = 70;
        plain(b);
        rails(b, &list);
        fittings(b);
    });
    end.lamp(m, "lamp.interior", Mat::LampCeiling, 0xf6f6f2, |b| {
        for side in [-1.0f32, 1.0] {
            let tube = [
                v2(side * 0.80, 3.056),
                v2(side * 0.71, 3.052),
                v2(side * 0.62, 3.076),
            ];
            extrude(b, &tube, [-2.2, -12.0], v2(0.0, 1.8));
        }
    });
    if let Some(node) = m.find(&end.name("lamp.interior")) {
        for s in [3.6, 6.2, 8.8, 11.2] {
            m.beams.push(Beam {
                lamp: end.name("lamp.interior"),
                intensity: 60.0,
                range: 4.5,
                ..Beam::ceiling(node, v3(-s, 0.0, 3.0))
            });
            if s == 3.6 {
                shade(m, end);
            }
        }
        for s in [4.4, 9.6] {
            let at = v3(-s, 0.0, FLOOR + 0.4);
            m.beams.push(bounce(end.name("lamp.interior"), node, at));
        }
    }
    // Next-stop sign over the cab door.
    let at = aim(v3(-BULKHEAD - 0.045, 0.0, 2.955), Vec3::NEG_X);
    let node = end.node(m, "sign.inside", at);
    crate::bus::common::screen_mesh(
        m,
        end.detail,
        node,
        &end.name("sign.inside"),
        v2(0.60, 0.10),
        [96, 16],
        true,
    );
    step_cover(m, end);
    for index in 0..spec.doors.len() {
        let (k, right) = place(end, index);
        let Some(k) = k else { continue };
        // Red lamp above an open door.
        end.lamp_named(
            m,
            &format!("lamp.door.{index}"),
            Mat::LampRed,
            0x5a1518,
            |b| {
                let [a, c] = DOORS[k];
                let y = if right { -1.0 } else { 1.0 } * (INNER - 0.055);
                b.lathe(
                    v3(-(a + c) * 0.5, y, 2.985),
                    v3(0.0, -y.signum(), -0.4),
                    &[(0.022, 0.0), (0.02, 0.012), (0.0, 0.018)],
                    14,
                );
            },
        );
    }
}

/// Which of the half's two doors an index of the spec means, if any, and
/// whether the door is on the half's right.
fn place(end: End, index: usize) -> (Option<usize>, bool) {
    let (pair, right) = (index / 2, index.is_multiple_of(2));
    if end.lead {
        ((pair < 2).then_some(pair), right)
    } else {
        ((pair >= 2).then(|| 3 - pair), !right)
    }
}

/// Floor around the stairs.
fn floor_region() -> Region {
    let mut r = Region::rect(v2(-12.17, -INNER), v2(-BULKHEAD, INNER));
    for [a, c] in DOORS {
        for side in [-1.0f32, 1.0] {
            let y = [side * EDGE, side * 1.4];
            r = r.minus(&Region::rect(
                v2(-c + 0.12, y[0].min(y[1])),
                v2(-a - 0.12, y[0].max(y[1])),
            ));
        }
    }
    r
}

fn surfaces(b: &mut Builder, shell: &Shell) {
    let f = Flat::new(v3(0.0, 0.0, FLOOR), Vec3::X, Vec3::Y);
    floor(b, 0x74716a, |b| {
        b.sheet(&f, &floor_region(), 0.0, rim(0.0, 0.0));
    });
    shell.lining(
        b,
        WALL,
        [BULKHEAD, 12.165],
        FLOOR,
        &[(2.93, Mat::Satin, LAMINATE)],
    );
    // Ceiling: poster coves over the windows, light troughs, and a flat
    // middle.
    let x = [-BULKHEAD, -12.165];
    let eye = v2(0.0, 1.8);
    for side in [-1.0f32, 1.0] {
        let p = |y: f32, z: f32| v2(side * y, z);
        b.set(Mat::Satin, 0xf0f0ec);
        extrude(b, &[p(INNER, 2.93), p(1.17, 2.935), p(0.83, 3.06)], x, eye);
        b.set(Mat::Satin, 0xc9c9c4);
        extrude(b, &[p(0.83, 3.06), p(0.80, 3.075), p(0.62, 3.09)], x, eye);
        b.set(Mat::Satin, 0xf0f0ec);
        extrude(b, &[p(0.62, CEILING), p(0.0, CEILING + 0.02)], x, eye);
    }
    bulkhead(b);
    stairs(b);
    // Closers beside the joint.
    b.set(Mat::Satin, LAMINATE);
    for side in [-1.0f32, 1.0] {
        let (y0, y1) = (side * 0.95, side * INNER);
        b.block(
            v3(-12.165, y0.min(y1), FLOOR),
            v3(-12.03, y0.max(y1), CEILING),
            0.02,
        );
    }
    if b.detail < 0.35 {
        return;
    }
    heaters(b);
    let mut k = 0;
    for side in [-1.0f32, 1.0] {
        for s in [3.75, 4.55, 5.75, 6.55, 7.35, 10.35, 11.15] {
            k += 1;
            if k % 4 == 3 {
                continue;
            }
            let q = |along: f32, up: f32| {
                let lerp = |a: f32, c: f32| a + (c - a) * up;
                v3(
                    -s + along * side,
                    side * lerp(1.155, 0.845),
                    lerp(2.937, 3.051),
                )
            };
            let w = 0.35;
            sign_on(
                b,
                POSTERS[(k * 2) % POSTERS.len()],
                [q(-w, 0.05), q(w, 0.05), q(w, 0.95), q(-w, 0.95)],
            );
        }
    }
}

/// Perforated steel covers over the heaters, along the floor.
fn heaters(b: &mut Builder) {
    for side in [-1.0f32, 1.0] {
        for (a, c) in [(3.45, 8.36), (10.03, 11.98)] {
            let q = |s: f32, y: f32, z: f32| v3(-s, side * y, z);
            b.set(Mat::Steel, 0x8e8c86);
            let section = [
                v2(side * INNER, FLOOR + 0.30),
                v2(side * (INNER - 0.05), FLOOR + 0.29),
                v2(side * (INNER - 0.115), FLOOR + 0.03),
                v2(side * (INNER - 0.115), FLOOR),
            ];
            extrude(b, &section, [-a, -c], v2(0.0, 1.8));
            if b.detail < 0.6 {
                continue;
            }
            // Dark dots stand for the holes.
            b.set(Mat::Matte, 0x1a1a19);
            let f = Flat::new(
                q(a, INNER - 0.0835, FLOOR + 0.16),
                v3(-1.0, 0.0, 0.0) * -side,
                v3(0.0, side * 0.065, 0.26),
            );
            let mut s = 0.06;
            while s < c - a - 0.06 {
                for row in 0..4 {
                    let z = -0.075 + 0.05 * row as f32;
                    let r = v2(0.028, 0.013);
                    let c = v2(-s * side, z);
                    b.sheet(&f, &Region::rect(c - r, c + r), 0.002, rim(0.0, 0.0));
                }
                s += 0.075;
            }
        }
    }
}

/// Wall behind the cab, with a door in the middle.  Without a working cab,
/// the glass is dark.
fn bulkhead(b: &mut Builder) {
    let f = Flat::new(v3(-BULKHEAD, 0.0, 0.0), Vec3::NEG_Y, Vec3::Z);
    let wall = Region::rect(v2(-INNER, FLOOR), v2(INNER, CEILING));
    // The door's upper half is glazed, and so is a panel beside it.
    let segs = b.segs(4, 1);
    let glass = Region::rounded(v2(-0.24, 1.92), v2(0.24, 2.78), 0.04, segs);
    b.set(Mat::Satin, LAMINATE);
    b.sheet(&f, &wall.minus(&glass), 0.0, rim(0.0, 0.03));
    let back = Flat::new(v3(-BULKHEAD + 0.03, 0.0, 0.0), Vec3::Y, Vec3::Z);
    b.set(Mat::Matte, 0x9b978c);
    b.sheet(&back, &wall.minus(&glass), 0.0, rim(0.0, 0.0));
    b.set(Mat::Glass, 0xffffff);
    b.sheet(&f, &glass, -0.015, rim(0.0, 0.0));
    if b.detail < 0.35 {
        return;
    }
    // Door edges, hinges, and handle.
    b.set(Mat::Matte, 0x3a3a38);
    let gap = Region::rect(v2(-0.335, FLOOR + 0.02), v2(0.335, 2.86))
        .minus(&Region::rect(v2(-0.329, FLOOR + 0.026), v2(0.329, 2.854)));
    b.sheet(&f, &gap, 0.0006, rim(0.0, 0.0));
    b.set(Mat::Steel, STAINLESS);
    let ring = Region::rounded(v2(-0.27, 1.89), v2(0.27, 2.81), 0.05, segs).minus(&glass);
    b.sheet(&f, &ring, 0.006, rim(0.002, 0.006));
    for z in [1.25, 2.55] {
        b.cylinder(
            v3(-BULKHEAD - 0.008, 0.335, z),
            v3(-BULKHEAD - 0.008, 0.335, z + 0.10),
            0.008,
            8,
        );
    }
    b.set(Mat::Chrome, 0xc8c8c4);
    b.lathe(
        v3(-BULKHEAD, -0.27, 1.88),
        Vec3::NEG_X,
        &[
            (0.026, 0.0),
            (0.024, 0.008),
            (0.010, 0.012),
            (0.012, 0.05),
            (0.0, 0.052),
        ],
        16,
    );
    let n = Vec3::NEG_X;
    let x = -BULKHEAD - 0.002;
    sign(b, "cab_door", v3(x, 0.0, 1.82), n, 0.9);
    sign(b, "bike_zone", v3(x, -0.86, 2.42), n, 1.0);
    sign(b, "siemens", v3(x, 0.80, 2.66), n, 1.0);
    sign(b, "intercom", v3(x, 0.52, 2.18), n, 1.0);
    sign(b, "no_smoking", v3(x, -0.52, 2.62), n, 0.9);
}

/// Three steps down to each door, between white partitions.
fn stairs(b: &mut Builder) {
    let treads = [(1.26, 0.335), (1.02, 0.552), (0.76, 0.768)];
    for [a, c] in DOORS {
        let (s0, s1) = (a + 0.12, c - 0.12);
        for side in [-1.0f32, 1.0] {
            let q = |s: f32, y: f32, z: f32| v3(-s, side * y, z);
            let quad = |b: &mut Builder, p: [Vec3; 4], toward: Vec3| {
                let n = (p[1] - p[0]).cross(p[3] - p[0]);
                if n.dot(toward) > 0.0 {
                    b.quad(p);
                } else {
                    b.quad([p[3], p[2], p[1], p[0]]);
                }
            };
            for (i, &(y, z)) in treads.iter().enumerate() {
                let (inner, above) = treads.get(i + 1).map_or((EDGE, FLOOR), |&(y, z)| (y, z));
                let tread = [q(s0, y, z), q(s1, y, z), q(s1, inner, z), q(s0, inner, z)];
                floor(b, 0x66635c, |b| quad(b, tread, Vec3::Z));
                b.set(Mat::Matte, 0x3b3c3c);
                quad(
                    b,
                    [
                        q(s0, inner, z),
                        q(s1, inner, z),
                        q(s1, inner, above),
                        q(s0, inner, above),
                    ],
                    v3(0.0, side, 0.0),
                );
                // Yellow nosing.
                b.set(Mat::Rubber, YELLOW);
                let (y0, y1) = (side * (inner - 0.045), side * (inner + 0.006));
                b.block(
                    v3(-s1, y0.min(y1), above - 0.03),
                    v3(-s0, y0.max(y1), above + 0.003),
                    0.003,
                );
            }
            // Side walls of the well.
            b.set(Mat::Satin, 0xc9c8c2);
            for (s, toward) in [(s0, Vec3::NEG_X), (s1, Vec3::X)] {
                quad(
                    b,
                    [
                        q(s, EDGE, 0.33),
                        q(s, 1.29, 0.33),
                        q(s, 1.29, FLOOR),
                        q(s, EDGE, FLOOR),
                    ],
                    toward,
                );
            }
            // Partitions with maroon caps, except where the bulkhead stands.
            let ends: &[f32] = if a < 3.0 {
                &[c - 0.03]
            } else {
                &[a + 0.03, c - 0.03]
            };
            for &s in ends {
                partition(b, s, side);
            }
            if b.detail > 0.35 {
                // Handrail on the well's wall, and the door operator above.
                for s in [s0 + 0.035, s1 - 0.035] {
                    pole(
                        b,
                        &[
                            q(s, 1.17, 1.05),
                            q(s, 1.13, 1.05),
                            q(s, 1.13, 2.25),
                            q(s, 1.17, 2.25),
                        ],
                        0.03,
                    );
                }
                sign(
                    b,
                    "emergency_door",
                    q(s1 + 0.06, INNER - 0.008, 2.25),
                    v3(0.0, -side, 0.0),
                    1.0,
                );
            }
            b.set(Mat::Satin, 0xdedcd4);
            let (y0, y1) = (side * (INNER - 0.05), side * INNER);
            b.block(
                v3(-c, y0.min(y1), 2.90),
                v3(-a.max(BULKHEAD), y0.max(y1), 3.04),
                0.01,
            );
        }
    }
}

fn partition(b: &mut Builder, s: f32, side: f32) {
    let (y0, y1) = (side * EDGE, side * INNER);
    let (lo, hi) = (y0.min(y1), y0.max(y1));
    b.set(Mat::Satin, LAMINATE);
    b.block(v3(-s - 0.018, lo, FLOOR), v3(-s + 0.018, hi, 1.86), 0.004);
    b.set(Mat::Satin, MAROON);
    b.block(v3(-s - 0.03, lo, 1.86), v3(-s + 0.03, hi, 1.90), 0.008);
    let (e0, e1) = (side * (EDGE - 0.012), side * (EDGE + 0.028));
    b.block(
        v3(-s - 0.03, e0.min(e1), FLOOR),
        v3(-s + 0.03, e0.max(e1), 1.90),
        0.008,
    );
}

/// Bench in the frame of its riders: the origin is on the floor below the
/// middle of the cushion, and x points ahead.
fn bench(b: &mut Builder, x: &Bench, blue: bool) {
    const HALF: f32 = BENCH;
    let y = x.side * BENCH_AT;
    let xf = shift(-x.s, y, FLOOR) * turn_z(if x.forward { 0.0 } else { PI });
    // Side of the aisle in the riders' frame.
    let aisle = if x.forward { -x.side } else { x.side };
    let tint = 0xffffff;
    if b.detail < 0.35 {
        b.within(xf, |b| {
            b.set(Mat::Fabric, tint);
            b.block(v3(-0.22, -HALF, 0.36), v3(0.24, HALF, 0.47), 0.0);
            b.block(v3(-0.33, -HALF, 0.40), v3(-0.22, HALF, 0.97), 0.0);
        });
        return;
    }
    // Benches outnumber everything else, so spend less on each.
    let detail = b.detail;
    b.detail = if detail < 0.6 { 0.3 } else { detail };
    let cloth = |b: &mut Builder, start: usize| {
        fade(b, start, (x.s * 40.0 + x.side) as usize);
        for uv in &mut b.mesh.uvs[start..] {
            *uv = if blue {
                *uv
            } else {
                v2(uv.x * 0.42 / (2.0 * HALF) + 0.5, uv.y * 0.6)
            };
        }
    };
    b.within(xf, |b| {
        let segs = b.segs(5, 2);
        let mat = Mat::Fabric;
        // Cushion.
        let d = v2(HALF - 0.012, 0.235);
        let pan = Region::polygon(rounded_rect(-d, d, [0.03, 0.03, 0.09, 0.09], segs));
        let fold = x.folds && x.side < 0.0;
        let seat = if fold {
            Affine3A::from_rotation_translation(Quat::from_rotation_y(-1.38), v3(-0.175, 0.0, 0.66))
        } else {
            shift(0.01, 0.0, 0.385)
        };
        b.within(seat, |b| {
            let f = Flat::new(Vec3::ZERO, Vec3::NEG_Y, Vec3::X);
            b.set(mat, tint);
            let start = b.mesh.uvs.len();
            b.sheet(&f, &pan, 0.085, rim(0.028, 0.085));
            cloth(b, start);
            if x.folds {
                b.set(Mat::Steel, 0xd8d6d0);
            } else {
                b.set(Mat::Matte, 0x2b2b2d);
            }
            let under = Flat::new(Vec3::ZERO, Vec3::Y, Vec3::X);
            let flip = Region::polygon(pan.shapes[0][0].iter().map(|p| v2(-p.x, p.y)).rev());
            b.sheet(&under, &flip, 0.006, rim(0.004, 0.01));
        });
        // Back, in a maroon frame.
        let lean = Affine3A::from_rotation_translation(
            Quat::from_rotation_y(-0.13),
            v3(-0.235, 0.0, 0.40),
        );
        b.within(lean, |b| {
            let f = Flat::new(Vec3::ZERO, Vec3::Y, Vec3::Z);
            let pad = Region::rounded(v2(-HALF + 0.015, 0.02), v2(HALF - 0.015, 0.545), 0.03, segs);
            b.set(mat, tint);
            let start = b.mesh.uvs.len();
            b.sheet(&f, &pad, 0.055, rim(0.022, 0.06));
            cloth(b, start);
            b.set(Mat::Satin, 0xc9c8c4);
            b.block(v3(-0.03, -HALF, -0.02), v3(-0.004, HALF, 0.55), 0.004);
            b.set(Mat::Satin, MAROON);
            b.block(
                v3(-0.045, -HALF - 0.004, 0.545),
                v3(0.045, HALF + 0.004, 0.575),
                0.008,
            );
            let e = aisle * HALF;
            b.block(
                v3(-0.045, (e - aisle * 0.01).min(e + aisle * 0.02), -0.02),
                v3(0.045, (e - aisle * 0.01).max(e + aisle * 0.02), 0.575),
                0.008,
            );
        });
        // Steel leg with a foot, and an arm to the wall.
        b.set(Mat::Steel, 0xa9a7a0);
        let y = aisle * 0.24;
        b.block(v3(-0.06, y - 0.025, 0.0), v3(0.0, y + 0.025, 0.38), 0.008);
        b.block(v3(-0.13, y - 0.035, 0.0), v3(0.10, y + 0.035, 0.022), 0.008);
        b.block(v3(-0.10, -HALF, 0.345), v3(-0.04, HALF, 0.383), 0.005);
    });
    b.detail = detail;
}

fn rails(b: &mut Builder, list: &[Bench]) {
    // Rails along both sides of the aisle, with loops.
    for side in [-1.0f32, 1.0] {
        let y = side * 0.52;
        for (a, c) in [(2.35, 6.9), (7.0, 11.95)] {
            pole(
                b,
                &[
                    v3(-a, y, CEILING),
                    v3(-a, y, RAIL),
                    v3(-c, y, RAIL),
                    v3(-c, y, CEILING),
                ],
                0.06,
            );
            let n = ((c - a) / 0.62) as i32;
            for i in 1..n {
                let s = a + (c - a) * i as f32 / n as f32;
                loop_strap(b, v3(-s, y, RAIL));
                if i % 3 == 0 {
                    b.set(Mat::Steel, STAINLESS);
                    b.tube(&[v3(-s - 0.1, y, RAIL), v3(-s - 0.1, y, CEILING)], 0.011, 8);
                }
            }
        }
    }
    for x in list {
        // Pole from the back's aisle corner to the rail, and a bar along the
        // back to the wall.
        let k = if x.forward { -1.0f32 } else { 1.0 };
        let at = -x.s + k * 0.30;
        let y = x.side * 0.46;
        let top = FLOOR + 0.96;
        pole(b, &[v3(at, y, top), v3(at, x.side * 0.52, RAIL)], 0.0);
        fitting(b, v3(at, y, top - 0.01), v3(at, y, top + 0.13), 0.028);
        fitting(b, v3(at - 0.04, y, RAIL), v3(at + 0.04, y, RAIL), 0.027);
        for z in [top + 0.06, 2.50] {
            let long = z > 2.4 && (x.s - 6.0).abs() > 0.5;
            if long || z < 2.4 {
                pole(b, &[v3(at, y, z), v3(at, x.side * INNER, z)], 0.0);
                fitting(
                    b,
                    v3(at, x.side * (INNER - 0.03), z),
                    v3(at, x.side * INNER, z),
                    0.032,
                );
                fitting(
                    b,
                    v3(at, y - x.side * 0.02, z),
                    v3(at, y + x.side * 0.05, z),
                    0.026,
                );
            }
        }
        if x.forward && x.s < 9.0 {
            stop_box(b, v3(at, y - x.side * 0.03, 2.10), x.side);
        }
    }
    for [a, c] in DOORS {
        for side in [-1.0f32, 1.0] {
            let y = side * 0.515;
            let ends: &[f32] = if a < 3.0 {
                &[c - 0.03]
            } else {
                &[a + 0.03, c - 0.03]
            };
            for &s in ends {
                pole(b, &[v3(-s, y, 1.90), v3(-s, y, RAIL)], 0.0);
                fitting(b, v3(-s, y, 1.895), v3(-s, y, 2.03), 0.028);
            }
        }
    }
    // Rail along the wall of the wheelchair space.
    for side in [-1.0f32, 1.0] {
        let y = side * (INNER - 0.07);
        let wall = side * INNER;
        pole(
            b,
            &[
                v3(-4.30, wall, 1.76),
                v3(-4.30, y, 1.76),
                v3(-5.35, y, 1.76),
                v3(-5.35, wall, 1.76),
            ],
            0.04,
        );
    }
}

/// Gray loop that slides on a rail.
fn loop_strap(b: &mut Builder, at: Vec3) {
    b.rail(&[at + v3(-0.03, 0.0, -0.215), at + v3(0.03, 0.0, -0.215)]);
    if b.detail < 0.6 {
        return;
    }
    b.set(Mat::Matte, 0x9a9b9b);
    b.within(Affine3A::from_translation(at), |b| {
        b.block(v3(-0.014, -0.022, -0.05), v3(0.014, 0.022, 0.022), 0.006);
        let path = fillet(
            &[
                v3(0.0, 0.0, -0.04),
                v3(-0.06, 0.0, -0.13),
                v3(-0.045, 0.0, -0.215),
                v3(0.045, 0.0, -0.215),
                v3(0.06, 0.0, -0.13),
                v3(0.0, 0.0, -0.04),
            ],
            0.035,
            3,
        );
        b.tube(&path, 0.007, 6);
    });
}

/// Gray box with a yellow button that requests a stop.
fn stop_box(b: &mut Builder, at: Vec3, side: f32) {
    if b.detail < 0.35 {
        return;
    }
    b.within(Affine3A::from_translation(at), |b| {
        b.set(Mat::Satin, 0x8b8d8d);
        b.block(v3(-0.045, -0.035, -0.075), v3(0.045, 0.035, 0.075), 0.006);
        b.set(Mat::Satin, 0xe8c21e);
        b.lathe(
            v3(0.0, -side * 0.035, -0.02),
            v3(0.0, -side, 0.0),
            &[(0.018, 0.0), (0.017, 0.010), (0.0, 0.013)],
            16,
        );
    });
}

fn fittings(b: &mut Builder) {
    if b.detail < 0.35 {
        return;
    }
    for side in [-1.0f32, 1.0] {
        let n = v3(0.0, -side, 0.0);
        let y = side * (INNER - 0.002);
        sign(b, "access", v3(-CLEAR, y, 1.63), n, 1.0);
        sign(b, "securement", v3(-5.62, y, 1.60), n, 1.0);
        // On the glass, seen from inside.
        sign(b, "bike_zone_b", v3(-4.32, side * 1.292, 2.10), n, 1.0);
        sign(b, "priority", v3(-3.52, y, 2.36), n, 0.8);
        let turn = if side > 0.0 { FRAC_PI_2 } else { -FRAC_PI_2 };
        floor_symbol(b, v3(-CLEAR, side * 0.80, FLOOR), turn, 0.55);
        // Hopper latches at the top of the windows.
        b.set(Mat::Satin, 0x26272a);
        for s in [3.9, 5.5, 7.1, 10.5] {
            b.block(
                v3(-s - 0.05, (y - side * 0.03).min(y), 2.83),
                v3(-s + 0.05, (y - side * 0.03).max(y), 2.86),
                0.006,
            );
        }
    }
    // Luminaire joints and smoke detector on the ceiling.
    b.set(Mat::Satin, 0xdddcd6);
    for s in [4.4, 8.9] {
        b.lathe(
            v3(-s, 0.0, CEILING + 0.018),
            Vec3::NEG_Z,
            &[(0.06, 0.0), (0.055, 0.02), (0.03, 0.035), (0.0, 0.036)],
            18,
        );
    }
}

/// Plate that covers the front stairs for boarding from a high block.  The
/// input runs from 0, folded against the bulkhead, to 1.
fn step_cover(m: &mut VehicleModel, end: End) {
    for (name, side) in [("right", -1.0f32), ("left", 1.0)] {
        let node = end.node(
            m,
            &format!("step_cover.{name}"),
            shift(-BULKHEAD - 0.055, side * 0.87, FLOOR + 0.012),
        );
        if end.lead && side < 0.0 {
            m.drive(
                node,
                Input::Ramp,
                Path::Turn {
                    axis: Vec3::Y,
                    gain: -FRAC_PI_2,
                },
            );
        }
        for &level in end.detail.levels() {
            if level > Level::Near {
                continue;
            }
            m.mesh(node, level, |b| {
                b.sky = 70;
                let (w, h) = (0.355, 1.16);
                b.set(Mat::Satin, 0xdcdad2);
                // The upper corner beside the aisle is cut off.
                let cut = |k: f32| {
                    Region::points(&[
                        (-w, 0.0),
                        (w, 0.0),
                        (w, if k > 0.0 { h } else { h - 0.28 }),
                        (0.12 * -k, h),
                        (-w, if k > 0.0 { h - 0.28 } else { h }),
                    ])
                };
                let front = Flat::new(Vec3::ZERO, Vec3::NEG_Y, Vec3::Z);
                let back = Flat::new(v3(0.012, 0.0, 0.0), Vec3::Y, Vec3::Z);
                b.sheet(&front, &cut(side), 0.012, rim(0.002, 0.02));
                b.sheet(&back, &cut(-side), 0.0, rim(0.0, 0.0));
                if b.detail > 0.6 {
                    // Ribs below the plate show while folded.
                    for i in 0..9 {
                        let y = -w + 0.04 + 0.079 * i as f32;
                        b.block(
                            v3(-0.034, y - 0.004, 0.03),
                            v3(-0.012, y + 0.004, h - 0.30),
                            0.0,
                        );
                    }
                    for z in [0.25, 0.55, 0.85] {
                        b.block(
                            v3(-0.032, -w + 0.02, z),
                            v3(-0.012, w - 0.02, z + 0.008),
                            0.0,
                        );
                    }
                    b.set(Mat::Steel, STAINLESS);
                    b.tube(
                        &fillet(
                            &[
                                v3(-0.012, side * 0.20, 0.18),
                                v3(-0.07, side * 0.20, 0.20),
                                v3(-0.07, side * -0.12, 0.88),
                                v3(-0.012, side * -0.12, 0.90),
                            ],
                            0.03,
                            4,
                        ),
                        0.012,
                        10,
                    );
                    b.set(Mat::Rubber, YELLOW);
                    b.block(v3(-0.016, w - 0.05, 0.05), v3(-0.0125, w, h - 0.34), 0.0);
                    // Hinge along the floor.
                    b.set(Mat::Steel, 0xb0aea8);
                    b.cylinder(v3(0.0, -w, 0.0), v3(0.0, w, 0.0), 0.012, 10);
                }
            });
        }
    }
}

/// Turntable, and the walls and ceiling of the passage through the joint.
pub fn passage(m: &mut VehicleModel, end: End) {
    let node = m.node("joint.inside", Some(end.root), shift(-JOINT, 0.0, 0.0));
    m.drive(
        node,
        Input::Articulation,
        Path::Turn {
            axis: Vec3::Z,
            gain: 0.5,
        },
    );
    for &level in end.detail.levels() {
        if level > Level::Mid {
            continue;
        }
        m.mesh(node, level, |b| {
            b.sky = 90;
            let f = Flat::new(v3(0.0, 0.0, FLOOR), Vec3::X, Vec3::Y);
            let segs = b.segs(40, 12);
            let disc = Region::circle(Vec2::ZERO, 1.06, segs);
            let mid = Region::rect(v2(-1.1, -0.93), v2(1.1, 0.93));
            floor(b, 0x827f78, |b| {
                b.sheet(&f, &disc.intersect(&mid), 0.003, rim(0.0, 0.0));
            });
            if b.detail > 0.35 {
                b.set(Mat::Steel, 0xb5b3ac);
                let ring = disc.minus(&Region::circle(Vec2::ZERO, 1.045, segs));
                b.sheet(&f, &ring.intersect(&mid), 0.0045, rim(0.0, 0.0));
            }
            // Gray folds beside and above the passage.
            let n = 7;
            for i in 0..n {
                let x = -0.26 + 0.52 * i as f32 / (n - 1) as f32;
                b.set(Mat::Matte, 0x77787a);
                for side in [-1.0f32, 1.0] {
                    let y = side * 0.965;
                    b.block(
                        v3(x - 0.034, y.min(y + side * 0.03), FLOOR),
                        v3(x + 0.034, y.max(y + side * 0.03), 3.05),
                        0.012,
                    );
                }
                b.block(v3(x - 0.034, -0.97, 3.02), v3(x + 0.034, 0.97, 3.05), 0.012);
            }
            b.set(Mat::Matte, 0x2c2d2e);
            for side in [-1.0f32, 1.0] {
                let y = side * 1.0;
                b.block(
                    v3(-0.30, y.min(y + side * 0.02), FLOOR),
                    v3(0.30, y.max(y + side * 0.02), 3.08),
                    0.0,
                );
            }
            b.block(v3(-0.30, -1.0, 3.055), v3(0.30, 1.0, 3.08), 0.0);
        });
    }
}

/// Seats and places to stand of the whole car, straight.
pub fn interior(spec: &VehicleSpec, order: Order) -> Interior {
    let half = spec.width * 0.5;
    let mut out = Interior {
        joint: spec.articulation,
        aisle: vec![v3(-2.3, 0.0, FLOOR), v3(-22.5, 0.0, FLOOR)],
        doors: spec
            .doors
            .iter()
            .enumerate()
            .map(|(i, d)| Doorway {
                sill: v3(-d.offset, if d.right_side { -half } else { half }, 0.335),
                // The step cover and a high block serve the leading door.
                ramp: i < 2 || i + 2 >= spec.doors.len(),
                level: false,
                entrance: true,
            })
            .collect(),
        farebox: None,
        bikes: BikeStorage::Inside {
            slots: 4,
            pos: v3(-2.6, 0.0, FLOOR),
        },
        ..Default::default()
    };
    // Turns a point of the leading half into the other.
    let turn = |lead: bool, p: Vec3| {
        if lead {
            p
        } else {
            v3(-2.0 * JOINT - p.x, -p.y, p.z)
        }
    };
    for lead in [true, false] {
        let first = out.securements.len() as u8;
        for side in [-1.0f32, 1.0] {
            out.securements.push(SecurementArea {
                pos: turn(lead, v3(-CLEAR, side * 0.82, FLOOR)),
                rear_facing: false,
            });
        }
        for b in benches(order) {
            let at = out.seats.len() as u16;
            for k in 0..2u16 {
                let y = b.side * (BENCH_AT + BENCH * if k == 0 { 0.5 } else { -0.5 });
                let faces = b.forward == lead;
                let kind = if b.folds {
                    SeatKind::Flip(first + u8::from(b.side > 0.0))
                } else if b.s < 4.0 {
                    SeatKind::Priority
                } else {
                    SeatKind::Regular
                };
                out.seats.push(Seat {
                    pos: turn(lead, v3(-b.s, y, FLOOR)),
                    facing: if faces { 0.0 } else { PI },
                    kind,
                    window: k == 0,
                    beside: Some(at + 1 - k),
                });
            }
        }
        for (s, y, hold) in [
            (2.45, 0.0, Hold::Pole),
            (2.95, 0.22, Hold::Strap),
            (3.60, -0.18, Hold::Pole),
            (4.35, 0.20, Hold::Strap),
            (5.00, -0.20, Hold::Strap),
            (5.65, 0.18, Hold::SeatBack),
            (6.40, -0.18, Hold::SeatBack),
            (7.15, 0.18, Hold::Strap),
            (7.85, -0.18, Hold::SeatBack),
            (8.75, 0.22, Hold::Pole),
            (9.35, -0.22, Hold::Strap),
            (9.95, 0.20, Hold::Pole),
            (10.75, -0.18, Hold::Strap),
            (11.35, 0.18, Hold::SeatBack),
            (12.05, -0.20, Hold::Strap),
        ] {
            out.standing.push(StandingSpot {
                pos: turn(lead, v3(-s, y, FLOOR)),
                hold,
            });
        }
        for side in [-1.0f32, 1.0] {
            out.stowage.push(turn(lead, v3(-4.35, side * 0.95, FLOOR)));
        }
    }
    out
}

/// Images for the palette's slots; see `palette::images`.
pub fn images(
    blue: bool,
    ribbed: bool,
    cab: Option<&crate::cab::Artwork>,
) -> Vec<rtd_render::Image> {
    let [dash, glow] = cab.map_or_else(crate::cab::blank, |a| a.images.clone());
    vec![
        if blue { art::flecked() } else { art::striped() },
        if ribbed {
            art::ribbed_floor()
        } else {
            crate::palette::floor()
        },
        art::wood(),
        dash,
        glow,
        art::sign_image(),
        crate::palette::bare(),
    ]
}
