//! Passenger space of the Silverliner V.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Affine3A, Quat, Vec2, Vec3};
use rtd_core::vehicle::VehicleSpec;
use rtd_passengers::{
    BikeStorage, Doorway, Hold, Interior, Seat, SeatKind, SecurementArea, StandingSpot,
};

use super::art::{POSTERS, sign, sign_on};
use super::emu::{DOORS, FLOOR};
use super::panels::Shell;
use super::{End, bounce, floor, plain, shade};
use crate::build::{Builder, fillet, rim};
use crate::bus::common::screen_mesh;
use crate::cab::Artwork;
use crate::interior::{STAINLESS, extrude, fitting, pole};
use crate::model::{Beam, Level, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::Flat;
use crate::region::Region;

const WALL: f32 = 0.09;
/// Distance of the lining from the center line.
const INNER: f32 = 1.6 - WALL;
/// Wall behind the cab, and the one beside the joint.
pub const BULKHEAD: f32 = 2.05;
const END: f32 = 25.44;
const CEILING: f32 = 3.62;
/// Top of the walls, where the coves start.
const COVE: f32 = 3.20;
const WHITE: u32 = 0xeeede7;
const NAVY: u32 = 0x1b3157;
const PALE: u32 = 0xb4b6b3;
const BACK: u32 = 0x54575b;
const PIPING: u32 = 0xb3202c;
/// Width of one seat.
const SEAT: f32 = 0.455;
/// Lower end of a photoluminescent mark.
const GLOW: u32 = 0xdfe08a;

#[derive(Clone, Copy, Debug)]
struct Bench {
    /// `s` below the middle of the cushion.
    s: f32,
    side: f32,
    count: u16,
    turn: Turn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Forward,
    Backward,
    /// Faces the aisle, from the wall.
    Across,
}

impl Bench {
    /// Distance of seat `k` from the center line; seat 0 is at the window.
    fn y(&self, k: u16) -> f32 {
        self.side * (INNER - 0.035 - SEAT * (f32::from(k) + 0.5))
    }

    /// Middle of the bench on the floor, and radians it is turned.
    fn frame(&self) -> (Vec3, f32) {
        if self.turn == Turn::Across {
            let y = self.side * (INNER - 0.34);
            return (v3(-self.s, y, FLOOR), -self.side * FRAC_PI_2);
        }
        let y = (self.y(0) + self.y(self.count - 1)) * 0.5;
        let turn = if self.turn == Turn::Forward { 0.0 } else { PI };
        (v3(-self.s, y, FLOOR), turn)
    }
}

/// Threes stand on the left of the end sections, and pairs elsewhere.
fn benches() -> Vec<Bench> {
    let mut out = Vec::new();
    let mut row = |s: f32, left: u16, turn: Turn| {
        for (side, count) in [(-1.0, 2), (1.0, left)] {
            out.push(Bench {
                s,
                side,
                count,
                turn,
            });
        }
    };
    for s in [2.75, 3.55, 4.35, 5.15] {
        row(s, 3, Turn::Forward);
    }
    for i in 0..4 {
        row(9.55 + 0.84 * i as f32, 2, Turn::Forward);
    }
    for i in 0..4 {
        row(12.92 + 0.84 * i as f32, 2, Turn::Backward);
    }
    for i in 0..6 {
        row(21.08 + 0.78 * i as f32, 3, Turn::Forward);
    }
    for (s, side) in [(6.42, 1.0), (6.42, -1.0), (19.58, 1.0)] {
        out.push(Bench {
            s,
            side,
            count: 3,
            turn: Turn::Across,
        });
    }
    out
}

/// Benches that fold up to clear a wheelchair space.
const SPACES: [(f32, f32); 2] = [(6.42, 1.0), (19.58, 1.0)];

/// Middle of the bicycle hooks, on the right.
const BIKES: f32 = 19.55;
/// Middle and side of each luggage rack.
const RACKS: [(f32, f32); 2] = [(16.72, -1.0), (16.72, 1.0)];

pub fn build(m: &mut VehicleModel, end: End, shell: &Shell, _spec: &VehicleSpec) {
    let list = benches();
    end.part(m, "cabin", Level::Mid, Affine3A::IDENTITY, |b| {
        b.sky = 70;
        plain(b);
        surfaces(b, shell);
        for x in &list {
            bench(b, x);
        }
    });
    end.part(m, "cabin.rails", Level::Near, Affine3A::IDENTITY, |b| {
        b.sky = 70;
        plain(b);
        overhead(b);
        screens(b);
        for (s, side) in RACKS {
            luggage(b, s, side);
        }
        bicycles(b);
        labels(b);
    });
    end.lamp(m, "lamp.interior", Mat::LampCeiling, 0xf6f6f2, |b| {
        let mut s = 2.5;
        while s + 1.3 < 24.7 {
            for side in [-1.0f32, 1.0] {
                let tube = [
                    v2(side * 0.66, 3.600),
                    v2(side * 0.56, 3.590),
                    v2(side * 0.46, 3.606),
                ];
                extrude(b, &tube, [-s, -s - 1.3], v2(0.0, 2.0));
            }
            s += 1.42;
        }
    });
    if let Some(node) = m.find(&end.name("lamp.interior")) {
        for i in 0..7 {
            m.beams.push(Beam {
                lamp: end.name("lamp.interior"),
                intensity: 85.0,
                range: 5.5,
                ..Beam::ceiling(node, v3(-3.4 - 3.4 * i as f32, 0.0, 3.5))
            });
            if i == 0 {
                shade(m, end);
            }
        }
        for s in [4.5, 10.5, 16.5, 22.5] {
            let at = v3(-s, 0.0, FLOOR + 0.5);
            m.beams.push(bounce(end.name("lamp.interior"), node, at));
        }
    }
    // Text signs over both end doors.
    for (name, s, n) in [
        ("sign.inside", END - 0.42, Vec3::X),
        ("sign.inside.1", BULKHEAD + 0.30, Vec3::NEG_X),
    ] {
        let node = end.node(m, name, aim(v3(-s, 0.0, 3.43), n) * shift(0.0, 0.0, 0.008));
        screen_mesh(
            m,
            end.detail,
            node,
            "sign.inside",
            v2(1.02, 0.115),
            [96, 16],
            true,
        );
    }
}

fn surfaces(b: &mut Builder, shell: &Shell) {
    let f = Flat::new(v3(0.0, 0.0, FLOOR), Vec3::X, Vec3::Y);
    let mut area = Region::rect(v2(-END, -INNER), v2(-BULKHEAD, INNER));
    for [a, c] in DOORS {
        area = area.union(&Region::rect(v2(-c, -1.58), v2(-a, 1.58)));
    }
    floor(b, 0x9b9f99, |b| {
        b.sheet(&f, &area, 0.0, rim(0.0, 0.0));
    });
    shell.lining(
        b,
        WALL,
        [BULKHEAD, END],
        FLOOR,
        &[(COVE + 0.02, Mat::Satin, WHITE)],
    );
    let x = [-BULKHEAD, -END];
    let eye = v2(0.0, 2.0);
    for side in [-1.0f32, 1.0] {
        let p = |y: f32, z: f32| v2(side * y, z);
        b.set(Mat::Satin, 0xf2f1ec);
        let n = b.segs(8, 3);
        // Quarter of an ellipse from the wall to the lights.
        let cove: Vec<Vec2> = (0..=n)
            .map(|i| {
                let t = FRAC_PI_2 * i as f32 / n as f32;
                p(0.72 + (INNER - 0.72) * t.cos(), COVE + 0.42 * t.sin())
            })
            .collect();
        extrude(b, &cove, x, eye);
        b.set(Mat::Satin, 0xd3d3ce);
        extrude(
            b,
            &[
                p(0.72, 3.62),
                p(0.68, 3.605),
                p(0.44, 3.612),
                p(0.40, CEILING),
            ],
            x,
            eye,
        );
        // Dark slots of the air ducts.
        b.set(Mat::Matte, 0x2a2b2d);
        extrude(b, &[p(0.40, CEILING), p(0.27, CEILING)], x, eye);
        if b.detail > 0.35 {
            b.set(Mat::Satin, 0x74777a);
            for y in [0.29, 0.325, 0.36] {
                let fin = [
                    p(y, CEILING - 0.001),
                    p(y + 0.006, CEILING - 0.018),
                    p(y + 0.012, CEILING - 0.001),
                ];
                extrude(b, &fin, x, eye);
            }
        }
    }
    b.set(Mat::Satin, 0xa8abab);
    extrude(
        b,
        &[v2(-0.27, CEILING - 0.012), v2(0.27, CEILING - 0.012)],
        x,
        eye,
    );
    end_wall(b, BULKHEAD, 1.0);
    end_wall(b, END, -1.0);
    for [a, c] in DOORS {
        for side in [-1.0f32, 1.0] {
            // Operator behind a slanted white cover.
            b.set(Mat::Satin, 0xdcdbd5);
            let q = |y: f32, z: f32| v2(side * y, z);
            let x = [-a + 0.16, -c - 0.16];
            extrude(
                b,
                &[
                    q(INNER, 3.315),
                    q(1.40, 3.315),
                    q(1.14, 3.50),
                    q(1.10, 3.585),
                ],
                x,
                v2(0.0, 2.5),
            );
            if b.detail > 0.35 {
                for s in [a - 0.16, c + 0.16] {
                    let cap = Flat::new(v3(-s, 0.0, 0.0), Vec3::Y, Vec3::Z);
                    let cap = if s < a {
                        cap
                    } else {
                        Flat::new(v3(-s, 0.0, 0.0), Vec3::NEG_Y, Vec3::Z)
                    };
                    let k = if s < a { side } else { -side };
                    let face = Region::points(&[
                        (k * INNER, 3.315),
                        (k * 1.40, 3.315),
                        (k * 1.14, 3.50),
                        (k * 1.10, 3.585),
                        (k * INNER, 3.585),
                    ]);
                    b.sheet(&cap, &face, 0.0, rim(0.0, 0.0));
                }
            }
            // Threshold and dark lining of the opening.
            b.set(Mat::Steel, 0xb5b3ac);
            let (y0, y1) = (side * 1.43, side * 1.585);
            b.block(
                v3(-c, y0.min(y1), FLOOR - 0.01),
                v3(-a, y0.max(y1), FLOOR + 0.004),
                0.0,
            );
        }
    }
    if b.detail > 0.35 {
        heaters(b);
        marks(b);
    }
}

/// White wall across the car at `s`, with a door in the middle and a dark
/// window on each side.  `out` is 1 when the riders are behind the wall.
fn end_wall(b: &mut Builder, s: f32, out: f32) {
    let f = Flat::new(v3(-s, 0.0, 0.0), Vec3::NEG_Y * out, Vec3::Z);
    let segs = b.segs(5, 1);
    let wall = Region::rect(v2(-INNER, FLOOR), v2(INNER, CEILING));
    let glass = Region::rounded(v2(-0.19, 2.30), v2(0.19, 3.02), 0.12, segs);
    let mut holes = glass.clone();
    let side = [-1.0f32, 1.0].map(|k| {
        Region::rounded(
            v2(k * 0.98 - 0.23, 2.28),
            v2(k * 0.98 + 0.23, 2.98),
            0.08,
            segs,
        )
    });
    // The cab's wall has no windows.
    let windows = out < 0.0;
    if windows {
        holes = holes.union(&side[0]).union(&side[1]);
    }
    b.set(Mat::Satin, WHITE);
    b.sheet(&f, &wall.minus(&holes), 0.0, rim(0.0, 0.03));
    let door = Region::rounded(v2(-0.43, FLOOR + 0.01), v2(0.43, 3.22), 0.06, segs);
    b.set(Mat::Satin, 0x8f9294);
    b.sheet(&f, &door.minus(&glass), 0.004, rim(0.0, 0.004));
    b.set(Mat::Glass, 0xffffff);
    b.sheet(&f, &glass, -0.012, rim(0.0, 0.0));
    if windows {
        b.set(Mat::Gloss, 0x0b0d12);
        b.sheet(&f, &side[0].union(&side[1]), -0.015, rim(0.0, 0.0));
    }
    // Header with the text sign.
    let depth = if out > 0.0 { 0.30 } else { 0.42 };
    let (x0, x1) = (-s, -s - out * depth);
    b.set(Mat::Satin, WHITE);
    b.block(
        v3(x0.min(x1), -1.06, 3.32),
        v3(x0.max(x1), 1.06, 3.60),
        0.02,
    );
    b.set(Mat::Gloss, 0x08080a);
    let face = Flat::new(v3(x1, 0.0, 0.0), Vec3::NEG_Y * out, Vec3::Z);
    b.sheet(
        &face,
        &Region::rounded(v2(-0.56, 3.36), v2(0.56, 3.50), 0.01, 2),
        0.004,
        rim(0.001, 0.004),
    );
    if b.detail < 0.35 {
        return;
    }
    b.set(Mat::Steel, STAINLESS);
    let frame = Region::rounded(v2(-0.485, FLOOR), v2(0.485, 3.28), 0.09, segs);
    b.sheet(&f, &frame.minus(&door), 0.014, rim(0.003, 0.014));
    b.set(Mat::Rubber, RUBBER);
    let gasket = Region::rounded(v2(-0.215, 2.275), v2(0.215, 3.045), 0.14, segs);
    b.sheet(&f, &gasket.minus(&glass), 0.012, rim(0.003, 0.010));
    if windows {
        for k in [-1.0f32, 1.0] {
            let i = usize::from(k > 0.0);
            let outer = Region::rounded(
                v2(k * 0.98 - 0.255, 2.255),
                v2(k * 0.98 + 0.255, 3.005),
                0.10,
                segs,
            );
            b.sheet(&f, &outer.minus(&side[i]), 0.008, rim(0.002, 0.008));
        }
    } else {
        // Equipment lockers beside the cab door.
        b.set(Mat::Matte, 0x6a6b69);
        for (lo, hi) in [
            (v2(0.56, 1.42), v2(1.44, 2.28)),
            (v2(0.56, 2.32), v2(1.44, 3.24)),
            (v2(-1.44, 1.42), v2(-0.56, 2.28)),
            (v2(-1.44, 2.32), v2(-0.56, 3.24)),
        ] {
            let gap = Region::rounded(lo, hi, 0.02, 2).minus(&Region::rounded(
                lo + Vec2::splat(0.006),
                hi - Vec2::splat(0.006),
                0.016,
                2,
            ));
            b.sheet(&f, &gap, 0.0008, rim(0.0, 0.0));
        }
        b.set(Mat::Steel, STAINLESS);
        for (y, z) in [(0.62, 1.85), (0.62, 2.75), (-0.62, 1.85), (-0.62, 2.75)] {
            b.lathe(
                v3(-s, -out * y, z),
                Vec3::NEG_X * out,
                &[(0.016, 0.0), (0.015, 0.004), (0.0, 0.005)],
                12,
            );
        }
    }
    // Handle.
    b.set(Mat::Chrome, 0xc8c8c4);
    let x = |out_by: f32| -s - out * out_by;
    b.tube(
        &fillet(
            &[
                v3(x(0.0), 0.34, 2.02),
                v3(x(0.05), 0.34, 2.02),
                v3(x(0.05), 0.34, 2.34),
                v3(x(0.0), 0.34, 2.34),
            ],
            0.02,
            3,
        ),
        0.009,
        8,
    );
}

/// Perforated steel covers along the floor.
fn heaters(b: &mut Builder) {
    for side in [-1.0f32, 1.0] {
        for (a, c) in [(BULKHEAD + 0.1, 7.15), (8.85, 17.12), (18.82, END - 0.06)] {
            b.set(Mat::Steel, 0x96948d);
            let section = [
                v2(side * INNER, FLOOR + 0.26),
                v2(side * (INNER - 0.05), FLOOR + 0.25),
                v2(side * (INNER - 0.12), FLOOR + 0.05),
                v2(side * (INNER - 0.12), FLOOR),
            ];
            extrude(b, &section, [-a, -c], v2(0.0, 2.0));
            if b.detail < 0.6 {
                continue;
            }
            b.set(Mat::Matte, 0x1a1a19);
            let f = Flat::new(
                v3(-a, side * (INNER - 0.085), FLOOR + 0.15),
                Vec3::X * side,
                v3(0.0, side * 0.07, 0.20).normalize(),
            );
            let mut s = 0.08;
            let mut slots = Region::default();
            while s < c - a - 0.06 {
                for row in 0..3 {
                    let at = v2(-s * side, -0.05 + 0.05 * row as f32);
                    let r = v2(0.03, 0.009);
                    slots.shapes.extend(Region::rect(at - r, at + r).shapes);
                }
                s += 0.09;
            }
            b.sheet(&f, &slots, 0.002, rim(0.0, 0.0));
        }
    }
}

/// Glowing dashes which lead to the doors.
fn marks(b: &mut Builder) {
    let f = Flat::new(v3(0.0, 0.0, FLOOR), Vec3::X, Vec3::Y);
    b.set(Mat::Matte, GLOW);
    let mut dashes = Region::default();
    let mut dash = |s: f32, y: f32, along: bool| {
        let h = if along {
            v2(0.05, 0.011)
        } else {
            v2(0.011, 0.05)
        };
        let c = v2(-s, y);
        dashes
            .shapes
            .extend(Region::rounded(c - h, c + h, 0.01, 2).shapes);
    };
    for [a, c] in DOORS {
        for s in [
            a - 0.55,
            a - 0.2,
            a + 0.1,
            c - 0.1,
            c + 0.2,
            c + 0.55,
            c + 0.95,
        ] {
            for y in [-0.36, 0.36] {
                dash(s, y, true);
            }
        }
        for s in [a + 0.1, c - 0.1] {
            for y in [0.62f32, 0.92, 1.22] {
                dash(s, y, false);
                dash(s, -y, false);
            }
        }
    }
    b.sheet(&f, &dashes, 0.0012, rim(0.0, 0.0));
}

/// Headrest over the straight part of a back; `y` is the seat's middle.
fn headrest(y: f32) -> Region {
    let (w, t) = (SEAT * 0.5 - 0.006, SEAT * 0.5 - 0.066);
    let p = [
        (y - w, 0.475),
        (y + w, 0.475),
        (y + w - 0.012, 0.525),
        (y + t + 0.012, 0.66),
        (y + t - 0.004, 0.705),
        (y + t - 0.045, 0.728),
        (y - t + 0.045, 0.728),
        (y - t + 0.004, 0.705),
        (y - t - 0.012, 0.66),
        (y - w + 0.012, 0.525),
    ];
    Region::points(&p)
}

/// Pale panel over the joint between two seats, clipped to the back.
fn panel(y: f32, half: f32) -> Region {
    let n = 7;
    let arc = |k: f32| {
        (0..=n).map(move |i| {
            let t = i as f32 / n as f32;
            // Widest near the bottom, and closing below the headrests.
            let w = 0.078 * (1.0 - t * t).sqrt().max(0.0);
            (y + k * w, 0.03 + 0.43 * t)
        })
    };
    let mut p: Vec<(f32, f32)> = arc(1.0).collect();
    let back: Vec<(f32, f32)> = arc(-1.0).collect();
    p.extend(back.into_iter().rev().skip(1));
    Region::points(&p).intersect(&Region::rect(v2(-half + 0.006, 0.0), v2(half - 0.006, 0.6)))
}

/// Bench in its riders' frame: the origin is on the floor below the middle
/// of the cushion, and x points ahead.
fn bench(b: &mut Builder, x: &Bench) {
    let (at, turn) = x.frame();
    let half = SEAT * f32::from(x.count) * 0.5;
    let middles: Vec<f32> = (0..x.count)
        .map(|k| -half + SEAT * (f32::from(k) + 0.5))
        .collect();
    let xf = Affine3A::from_translation(at) * turn_z(turn);
    let across = x.turn == Turn::Across;
    if b.detail < 0.35 {
        b.within(xf, |b| {
            b.set(Mat::Satin, NAVY);
            b.block(v3(-0.20, -half, 0.33), v3(0.25, half, 0.46), 0.0);
            let top = if across { 0.95 } else { 1.17 };
            b.block(v3(-0.33, -half, 0.40), v3(-0.22, half, top), 0.0);
        });
        return;
    }
    let detail = b.detail;
    let near = detail < 0.6;
    if near {
        b.detail = 0.3;
    }
    // Side of the aisle in the riders' frame.
    let aisle = if x.turn == Turn::Forward {
        -x.side
    } else {
        x.side
    };
    b.within(xf, |b| {
        let segs = b.segs(4, 1);
        let f = Flat::new(v3(0.02, 0.0, 0.345), Vec3::NEG_Y, Vec3::X);
        b.set(Mat::Satin, NAVY);
        let d = v2(half - 0.006, 0.235);
        b.sheet(
            &f,
            &Region::rounded(-d, d, 0.035, segs),
            0.115,
            rim(0.028, 0.115),
        );
        b.set(Mat::Matte, 0x3a3b3c);
        b.quad([
            v3(-0.2, half - 0.02, 0.345),
            v3(0.24, half - 0.02, 0.345),
            v3(0.24, 0.02 - half, 0.345),
            v3(-0.2, 0.02 - half, 0.345),
        ]);
        if !near {
            // Stitched seams.
            b.set(Mat::Matte, 0x0f1c33);
            for w in middles.windows(2) {
                let y = (w[0] + w[1]) * 0.5;
                b.block(
                    v3(-0.18, y - 0.0015, 0.455),
                    v3(0.225, y + 0.0015, 0.4608),
                    0.0,
                );
            }
        }
        let lean = Affine3A::from_rotation_translation(
            Quat::from_rotation_y(-0.17),
            v3(-0.225, 0.0, 0.43),
        );
        b.within(lean, |b| {
            let f = Flat::new(Vec3::ZERO, Vec3::Y, Vec3::Z);
            let rear = Flat::new(v3(-0.055, 0.0, 0.0), Vec3::NEG_Y, Vec3::Z);
            let plate = Region::rect(v2(-half, -0.05), v2(half, 0.475));
            if across {
                // Low backs without headrests.
                b.set(Mat::Satin, NAVY);
                let pad =
                    Region::rounded(v2(-half + 0.004, 0.0), v2(half - 0.004, 0.47), 0.03, segs);
                b.sheet(&f, &pad, 0.05, rim(0.02, 0.05));
                b.set(Mat::Steel, 0xa9a7a0);
                b.sheet(&rear, &plate, 0.03, rim(0.004, 0.05));
                return;
            }
            let mut whole = plate;
            let mut heads = Region::default();
            for &y in &middles {
                let h = headrest(y);
                heads.shapes.extend(h.shapes.clone());
                whole = whole.union(&h);
            }
            let mut panels = Region::default();
            for i in 0..=x.count {
                let p = panel(-half + SEAT * f32::from(i), half);
                panels.shapes.extend(p.shapes);
            }
            b.set(Mat::Satin, NAVY);
            let pad = Region::rect(v2(-half + 0.006, 0.0), v2(half - 0.006, 0.466));
            b.sheet(&f, &pad.minus(&panels), 0.030, rim(0.006, 0.03));
            b.set(Mat::Satin, PALE);
            b.sheet(&f, &panels, 0.031, rim(0.006, 0.03));
            b.set(Mat::Satin, NAVY);
            b.sheet(&f, &heads, 0.045, rim(0.020, 0.045));
            b.set(Mat::Matte, PIPING);
            b.block(
                v3(0.026, -half + 0.01, 0.4665),
                v3(0.036, half - 0.01, 0.4735),
                0.0,
            );
            // Gray shell.
            b.set(Mat::Satin, BACK);
            let mirror = whole.map(|p| v2(-p.x, p.y));
            b.sheet(&rear, &mirror, 0.0, rim(0.012, 0.055));
        });
        if across {
            for y in [-half + 0.1, half - 0.1] {
                b.set(Mat::Steel, 0xa9a7a0);
                b.block(v3(-0.24, y - 0.03, 0.0), v3(-0.14, y + 0.03, 0.36), 0.004);
            }
            return;
        }
        // Box over the heater, and a leg near the aisle.
        b.set(Mat::Steel, 0xa09d95);
        let leg = aisle * (half - 0.09);
        b.block(v3(-0.16, leg - 0.02, 0.0), v3(0.08, leg + 0.02, 0.35), 0.0);
        let (y0, y1) = (-aisle * (half - 0.14), -aisle * (half - 0.50));
        b.block(v3(-0.12, y0.min(y1), 0.0), v3(0.02, y0.max(y1), 0.35), 0.0);
        if near {
            return;
        }
        // Grab bar between the headrests, and a loop at the aisle.
        b.set(Mat::Satin, 0x1b1c1e);
        let top = |y: f32, z: f32, back: f32| v3(-0.225 - 0.17 * (z - 0.43) - back, y, z);
        for w in middles.windows(2) {
            b.tube(
                &[top(w[0] + 0.12, 1.03, 0.03), top(w[1] - 0.12, 1.03, 0.03)],
                0.012,
                8,
            );
        }
        let edge = aisle * half;
        b.rail(&[
            top(edge + aisle * 0.045, 1.05, 0.03),
            top(edge + aisle * 0.045, 0.91, 0.03),
        ]);
        b.tube(
            &fillet(
                &[
                    top(edge - aisle * 0.05, 1.06, 0.03),
                    top(edge + aisle * 0.045, 1.06, 0.03),
                    top(edge + aisle * 0.045, 0.90, 0.03),
                    top(edge - aisle * 0.01, 0.90, 0.03),
                ],
                0.02,
                3,
            ),
            0.011,
            8,
        );
        // Armrest.
        let y = edge + aisle * 0.018;
        b.set(Mat::Steel, STAINLESS);
        b.tube(
            &fillet(
                &[
                    v3(0.16, y, 0.30),
                    v3(0.17, y, 0.60),
                    v3(0.05, y, 0.68),
                    v3(-0.24, y, 0.68),
                ],
                0.06,
                4,
            ),
            0.010,
            8,
        );
        b.set(Mat::Satin, 0x1b1c1e);
        b.tube(
            &[v3(0.11, y, 0.655), v3(0.03, y, 0.692), v3(-0.19, y, 0.692)],
            0.017,
            8,
        );
    });
    b.detail = detail;
}

/// Stretches of the luggage shelves over the windows.
const SHELVES: [[f32; 2]; 3] = [[2.2, 6.95], [9.05, 16.95], [19.0, 24.9]];

fn overhead(b: &mut Builder) {
    let eye = v2(0.0, 2.0);
    for side in [-1.0f32, 1.0] {
        let q = |y: f32, z: f32| v2(side * y, z);
        for [a, c] in SHELVES {
            let x = [-a, -c];
            // Red edge under a white molding.
            b.set(Mat::Satin, 0xf0efea);
            let mold = [
                q(1.10, 3.235),
                q(1.055, 3.24),
                q(1.035, 3.215),
                q(1.035, 3.185),
            ];
            extrude(b, &mold, x, eye);
            b.set(Mat::Satin, 0xb3202c);
            extrude(
                b,
                &[q(1.035, 3.185), q(1.045, 3.150), q(1.075, 3.138)],
                x,
                eye,
            );
            b.set(Mat::Alloy, 0xb9bab8);
            let bars = if b.detail > 0.6 { 9 } else { 5 };
            for i in 0..bars {
                let t = i as f32 / (bars - 1) as f32;
                let (y, z) = (side * (1.10 + 0.36 * t), 3.155 + 0.02 * t);
                b.block(
                    v3(-c, y - 0.009, z - 0.006),
                    v3(-a, y + 0.009, z + 0.006),
                    0.0,
                );
            }
            b.set(Mat::Satin, 0xf0efea);
            let n = ((c - a) / 1.55).round() as i32;
            for i in 0..=n {
                let s = a + (c - a) * i as f32 / n as f32;
                let (y0, y1) = (side * 1.04, side * INNER);
                let end = i == 0 || i == n;
                let w = if end { 0.02 } else { 0.012 };
                b.block(
                    v3(-s - w, y0.min(y1), if end { 3.125 } else { 3.13 }),
                    v3(-s + w, y0.max(y1), if end { 3.245 } else { 3.15 }),
                    0.004,
                );
            }
        }
    }
    for [a, c] in DOORS {
        for side in [-1.0f32, 1.0] {
            // The bicycle space replaces one windscreen.
            for (s, k) in [(a - 0.11, -1.0f32), (c + 0.11, 1.0)] {
                windscreen(b, s, side, k);
            }
            pole(
                b,
                &[
                    v3(-a + 0.35, side * 0.34, CEILING),
                    v3(-a + 0.35, side * 0.34, 3.36),
                    v3(-c - 0.35, side * 0.34, 3.36),
                    v3(-c - 0.35, side * 0.34, CEILING),
                ],
                0.06,
            );
        }
    }
}

/// Two bent tubes beside a doorway around a pane; `k` points away from the
/// door.
fn windscreen(b: &mut Builder, s: f32, side: f32, k: f32) {
    let q = |s: f32, y: f32, z: f32| v3(-s, side * y, z);
    let path = |s: f32, y: f32| {
        [
            q(s, y + 0.02, FLOOR),
            q(s, y - 0.03, 1.95),
            q(s, y + 0.02, 2.65),
            q(s, y + 0.22, 3.12),
            q(s, INNER, 3.31),
        ]
    };
    b.set(Mat::Steel, STAINLESS);
    b.tube(&fillet(&path(s, 0.74), 0.45, 6), 0.019, 12);
    b.rail(&path(s, 0.74)[..2]);
    fitting(b, q(s, 0.76, FLOOR), q(s, 0.76, FLOOR + 0.03), 0.032);
    b.set(Mat::Alloy, 0xc3c5c5);
    b.tube(&fillet(&path(s + k * 0.09, 0.80), 0.40, 6), 0.012, 8);
    b.set(Mat::Steel, STAINLESS);
    for z in [1.62, 2.35] {
        let y = 0.735 + if z < 2.0 { 0.0 } else { 0.012 };
        let (s0, s1) = (s, s + k * 0.10);
        let (y0, y1) = (side * (y - 0.012), side * (y + 0.065));
        b.block(
            v3(-s0.max(s1), y0.min(y1), z - 0.035),
            v3(-s0.min(s1), y0.max(y1), z + 0.035),
            0.006,
        );
    }
    // Pane from the bent tube to the wall, with a steel kick plate.
    let f = Flat::new(q(s + k * 0.09, 0.0, 0.0), Vec3::Y, Vec3::Z);
    let pane = Region::points(&[
        (side * 0.83, 1.86),
        (side * (INNER - 0.01), 1.86),
        (side * (INNER - 0.01), 3.16),
        (side * 1.02, 3.05),
        (side * 0.85, 2.65),
        (side * 0.80, 2.2),
    ]);
    b.set(Mat::Clear, 0xffffff);
    b.sheet(&f, &pane, 0.003, rim(0.0, 0.006));
    b.set(Mat::Steel, 0xa9a7a0);
    let (y0, y1) = (side * 0.83, side * (INNER - 0.01));
    let x = -(s + k * 0.09);
    b.block(
        v3(x - 0.012, y0.min(y1), FLOOR + 0.12),
        v3(x + 0.012, y0.max(y1), 1.85),
        0.004,
    );
    pole(b, &[q(s, 0.735, 1.92), q(s, INNER, 1.92)], 0.0);
}

/// Video screens in white cases beside the doors.
fn screens(b: &mut Builder) {
    for (i, (s, side, out)) in [
        (9.02f32, 1.0f32, 1.0f32),
        (16.98, -1.0, -1.0),
        (6.98, -1.0, -1.0),
        (19.05, 1.0, 1.0),
    ]
    .into_iter()
    .enumerate()
    {
        let y = side * 1.12;
        let (x0, x1) = (-s, -s - out * 0.09);
        b.set(Mat::Satin, 0xe3e2dc);
        b.block(
            v3(x0.min(x1), y - 0.27, 2.84),
            v3(x0.max(x1), y + 0.27, 3.13),
            0.012,
        );
        let x = x1 - out * 0.002;
        let q = |a: f32, z: f32| v3(x, y - out * a, z);
        b.set(Mat::Gloss, 0x07080a);
        b.quad([
            q(-0.235, 2.862),
            q(0.235, 2.862),
            q(0.235, 3.108),
            q(-0.235, 3.108),
        ]);
        let x = x1 - out * 0.004;
        let q = |a: f32, z: f32| v3(x, y - out * a, z);
        sign_on(
            b,
            POSTERS[(i * 2) % POSTERS.len()],
            [q(-0.22, 2.90), q(0.22, 2.90), q(0.22, 3.07), q(-0.22, 3.07)],
        );
    }
}

/// Rack of three tube shelves beside a door.
fn luggage(b: &mut Builder, s: f32, side: f32) {
    const HALF: f32 = 0.27;
    let q = |s: f32, y: f32, z: f32| v3(-s, side * y, z);
    b.set(Mat::Steel, STAINLESS);
    for z in [FLOOR + 0.30, FLOOR + 0.92, FLOOR + 1.45] {
        let bars = if b.detail > 0.6 { 7 } else { 4 };
        for i in 0..bars {
            let y = 0.78 + (INNER - 0.06 - 0.78) * i as f32 / (bars - 1) as f32;
            b.tube(&[q(s - HALF, y, z), q(s + HALF, y, z)], 0.011, 8);
        }
        b.tube(
            &[q(s - HALF, 0.76, z + 0.07), q(s + HALF, 0.76, z + 0.07)],
            0.014,
            8,
        );
        for x in [s - HALF, s + HALF] {
            b.tube(&[q(x, 0.76, z), q(x, INNER, z)], 0.014, 8);
        }
    }
    for x in [s - HALF, s + HALF] {
        pole(
            b,
            &[
                q(x, 0.76, FLOOR),
                q(x, 0.76, 2.72),
                q(x, 0.95, 3.0),
                q(x, INNER, 3.02),
            ],
            0.15,
        );
    }
}

/// Two hooks on the wall that hold bicycles upright, with elastic straps.
fn bicycles(b: &mut Builder) {
    for s in [BIKES - 0.33, BIKES + 0.33] {
        let q = |s: f32, y: f32, z: f32| v3(-s, -y, z);
        b.set(Mat::Steel, 0xb5b3ac);
        b.block(
            q(s + 0.035, INNER, FLOOR + 0.30),
            q(s - 0.035, INNER - 0.03, 3.02),
            0.003,
        );
        b.set(Mat::Satin, 0x1b1c1e);
        b.tube(
            &fillet(
                &[
                    q(s, INNER - 0.03, 2.95),
                    q(s, INNER - 0.19, 2.95),
                    q(s, INNER - 0.23, 3.05),
                ],
                0.05,
                4,
            ),
            0.011,
            8,
        );
        if b.detail < 0.6 {
            continue;
        }
        for z in [2.10, 1.86] {
            for k in [-1.0f32, 1.0] {
                b.tube(
                    &[
                        q(s - 0.13, INNER - 0.05, z - 0.11 * k),
                        q(s, INNER - 0.075, z),
                        q(s + 0.13, INNER - 0.05, z + 0.11 * k),
                    ],
                    0.007,
                    6,
                );
            }
        }
        for z in [1.99, 2.21, 1.75, 1.97] {
            for e in [-0.13f32, 0.13] {
                b.cylinder(q(s + e, INNER, z), q(s + e, INNER - 0.055, z), 0.008, 6);
            }
        }
    }
}

fn labels(b: &mut Builder) {
    if b.detail < 0.35 {
        return;
    }
    for s in [7.0, 11.0, 14.5, 19.2] {
        for out in [-1.0f32, 1.0] {
            sign(
                b,
                "exit_arrows",
                v3(-s - out * 0.012, 0.0, 3.565),
                v3(-out, 0.0, 0.0),
                1.0,
            );
        }
        b.set(Mat::Satin, 0xf1eed8);
        b.block(
            v3(-s - 0.012, -0.21, 3.535),
            v3(-s + 0.012, 0.21, 3.61),
            0.0,
        );
    }
    for side in [-1.0f32, 1.0] {
        let n = v3(0.0, -side, 0.0);
        for s in [3.84, 12.11, 14.0, 22.72] {
            // On the glass, with the red release above.
            sign(
                b,
                "exit_window",
                v3(-s + side * 0.15, side * 1.565, 2.90),
                n,
                1.0,
            );
            crate::interior::window_release(b, v3(-s + 0.5, side * (INNER - 0.004), 3.03), side);
        }
        sign(
            b,
            "emergency_door",
            v3(-8.95, side * (INNER - 0.002), 2.45),
            n,
            1.0,
        );
        sign(
            b,
            "emergency_door",
            v3(-17.02, side * (INNER - 0.002), 2.45),
            n,
            1.0,
        );
    }
    for (s, side) in SPACES {
        let n = v3(0.0, -side, 0.0);
        let y = side * (INNER - 0.002);
        sign(b, "securement", v3(-s - 0.35, y, 2.42), n, 1.0);
        sign(b, "intercom", v3(-s + 0.55, y, 2.42), n, 1.1);
        pole(
            b,
            &[
                v3(-s - 0.6, side * INNER, 2.33),
                v3(-s - 0.6, side * (INNER - 0.07), 2.33),
                v3(-s + 0.42, side * (INNER - 0.07), 2.33),
                v3(-s + 0.42, side * INNER, 2.33),
            ],
            0.03,
        );
    }
    sign(
        b,
        "bike_zone",
        v3(-BIKES, -INNER + 0.002, 2.55),
        Vec3::Y,
        1.0,
    );
    sign(
        b,
        "cab_door",
        v3(-BULKHEAD - 0.006, 0.0, 2.16),
        Vec3::NEG_X,
        0.9,
    );
    sign(b, "no_smoking", v3(-END + 0.424, -0.72, 3.45), Vec3::X, 0.9);
    sign(
        b,
        "no_smoking",
        v3(-BULKHEAD - 0.304, -0.72, 3.45),
        Vec3::NEG_X,
        0.9,
    );
    sign(b, "intercom", v3(-END + 0.002, -0.62, 2.42), Vec3::X, 1.0);
}

pub fn interior(spec: &VehicleSpec) -> Interior {
    let half = spec.width * 0.5;
    let mut out = Interior {
        joint: spec.articulation,
        aisle: vec![v3(-2.3, -0.2, FLOOR), v3(-END + 0.2, -0.2, FLOOR)],
        doors: spec
            .doors
            .iter()
            .map(|d| Doorway {
                sill: v3(-d.offset, if d.right_side { -half } else { half }, FLOOR),
                ramp: false,
                level: true,
                plate: None,
                entrance: true,
            })
            .collect(),
        farebox: None,
        bikes: BikeStorage::Inside {
            slots: 2,
            pos: v3(-BIKES, -0.95, FLOOR),
        },
        securements: SPACES
            .iter()
            .map(|&(s, side)| SecurementArea {
                pos: v3(-s, side * 1.05, FLOOR),
                rear_facing: false,
            })
            .collect(),
        stowage: RACKS
            .iter()
            .map(|&(s, side)| v3(-s, side * 1.1, FLOOR))
            .collect(),
        ..Default::default()
    };
    for b in benches() {
        let first = out.seats.len() as u16;
        let folds = SPACES.iter().position(|&p| p == (b.s, b.side));
        for k in 0..b.count {
            let across = b.turn == Turn::Across;
            let (at, facing) = b.frame();
            let pos = if across {
                at + Vec3::X * SEAT * (1.0 - f32::from(k))
            } else {
                v3(-b.s, b.y(k), FLOOR)
            };
            out.seats.push(Seat {
                pos,
                facing,
                kind: match folds {
                    Some(n) => SeatKind::Flip(n as u8),
                    None if across => SeatKind::Priority,
                    None => SeatKind::Regular,
                },
                window: k == 0 && !across,
                beside: Some(first + if k == 0 { 1 } else { k - 1 }),
            });
        }
    }
    for (s, y, hold) in [
        (2.5, -0.2, Hold::SeatBack),
        (3.2, -0.2, Hold::SeatBack),
        (4.0, -0.2, Hold::SeatBack),
        (4.8, -0.2, Hold::SeatBack),
        (6.0, 0.0, Hold::Pole),
        (7.1, 0.35, Hold::Pole),
        (7.1, -0.35, Hold::Pole),
        (7.7, 0.0, Hold::Pole),
        (8.3, 0.0, Hold::Pole),
        (8.9, 0.35, Hold::Pole),
        (8.9, -0.35, Hold::Pole),
        (10.0, 0.0, Hold::SeatBack),
        (10.9, 0.0, Hold::SeatBack),
        (11.8, 0.0, Hold::SeatBack),
        (13.3, 0.0, Hold::SeatBack),
        (14.2, 0.0, Hold::SeatBack),
        (15.1, 0.0, Hold::SeatBack),
        (16.1, 0.0, Hold::SeatBack),
        (17.0, 0.35, Hold::Pole),
        (17.0, -0.35, Hold::Pole),
        (17.7, 0.0, Hold::Pole),
        (18.3, 0.0, Hold::Pole),
        (18.9, 0.35, Hold::Pole),
        (18.9, -0.35, Hold::Pole),
        (19.6, 0.0, Hold::Nothing),
        (20.4, 0.0, Hold::SeatBack),
        (21.5, -0.2, Hold::SeatBack),
        (22.3, -0.2, Hold::SeatBack),
        (23.1, -0.2, Hold::SeatBack),
        (23.9, -0.2, Hold::SeatBack),
    ] {
        out.standing.push(StandingSpot {
            pos: v3(-s, y, FLOOR),
            hold,
        });
    }
    out
}

pub fn images(cab: Option<&Artwork>) -> Vec<rtd_render::Image> {
    super::lrv_cabin::images(false, false, cab)
}
