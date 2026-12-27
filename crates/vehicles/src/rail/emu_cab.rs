//! Engineer's cab of the Silverliner V, in the right front corner.
//!
//! Desk, rack, seat, door, and footrest follow one photo of a SEPTA car's
//! cab.  The labels and functions, both screens' places, and the switches
//! are guesses, since no public photo shows an RTD cab in use.

use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::LazyLock;

use glam::{Affine3A, Quat, Vec2, Vec3};

use super::emu::{FLOOR, GLASS};
use super::emu_cabin::BULKHEAD;
use super::panels::Shell;
use super::{End, floor, plain};
use crate::build::{Builder, fillet, rim};
use crate::bus::Detail;
use crate::cab::{Artwork, Cab, Item, Kind, Panel, Place, draw, item, knob, lamp};
use crate::model::{ControlKind, Level, Motion, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::{Flat, Patch};
use crate::region::Region;

pub const PLACE: Place = Place {
    seat: Vec3::new(-1.50, -0.95, 1.80),
    eye: 0.75,
    floor: FLOOR,
    side: 1.0,
};

const WHITE: u32 = 0xd9d8d1;
const BLACK: u32 = 0x17181a;
/// Inside of the front wall.
const FRONT: f32 = -0.42;
/// Side walls of the cab.
const LEFT: f32 = -0.50;
const RIGHT: f32 = -1.50;
const CEILING: f32 = 3.50;
const DESK: f32 = 1.92;
/// Edge of the desk toward the engineer.
const EDGE: f32 = -1.09;
/// Face of the equipment rack.
const RACK: f32 = -0.86;
const RACK_LEFT: f32 = -1.265;
/// Panel on the column at the left end of the desk.
const COLUMN: Vec3 = Vec3::new(-0.834, -0.561, 2.055);
const COLUMN_FACE: Vec3 = Vec3::new(-0.92, -0.25, 0.30);

fn push(name: &'static str, label: &'static str, x: f32, y: f32, color: u32) -> Item {
    let kind = Kind::Push {
        size: v2(0.018, 0.018),
        color,
        text: "",
    };
    item(name, label, x, y, kind)
}

fn text(s: &'static str, x: f32, y: f32, height: f32) -> Item {
    item("", s, x, y, Kind::Text { height })
}

fn panels() -> Vec<Panel> {
    let rack = |z: f32| v3(RACK - 0.0015, (RIGHT + RACK_LEFT) * 0.5, z) - PLACE.seat;
    let white = 0xe9e8e0;
    vec![
        // Rack, from the top.
        Panel {
            center: rack(2.80),
            normal: Vec3::NEG_X,
            size: v2(0.215, 0.075),
            items: vec![
                lamp("low_air", "LOW AIR", -0.080, -0.010, Mat::LampRed),
                lamp("abs", "SLIP", -0.040, -0.010, Mat::LampAmber),
                lamp("doors", "DOORS", 0.000, -0.010, Mat::LampRed),
                lamp("high_beams", "BRIGHT", 0.040, -0.010, Mat::LampBlue),
                lamp("parking_brake", "PARK", 0.080, -0.010, Mat::LampAmber),
            ],
        },
        Panel {
            center: rack(2.49),
            normal: Vec3::NEG_X,
            size: v2(0.215, 0.130),
            items: vec![
                push(
                    "console.pantograph_up",
                    "PANTOGRAPH/UP",
                    -0.075,
                    0.022,
                    white,
                ),
                push("console.breaker_on", "BREAKER/CLOSE", -0.025, 0.022, white),
                push(
                    "console.passenger_lights_on",
                    "LIGHTS/ON",
                    0.025,
                    0.022,
                    white,
                ),
                push(
                    "console.pantograph_down",
                    "PANTOGRAPH/DOWN",
                    -0.075,
                    -0.040,
                    white,
                ),
                push("console.breaker_off", "BREAKER/OPEN", -0.025, -0.040, white),
                push(
                    "console.passenger_lights_off",
                    "LIGHTS/OFF",
                    0.025,
                    -0.040,
                    white,
                ),
                knob("heater", "HEAT", 0.078, -0.012, &["OFF", "1", "2"]),
            ],
        },
        // Strip just above the desk.
        Panel {
            center: v3(-0.90, -1.355, 2.055) - PLACE.seat,
            normal: v3(-0.90, 0.10, 0.42),
            size: v2(0.270, 0.105),
            items: vec![
                push("console.test_lamp", "LAMP/TEST", -0.108, 0.002, 0x2f8a46),
                push("fault_reset", "FAULT/RESET", -0.066, 0.002, 0xb3202a),
                knob(
                    "cab_lights",
                    "CAB LIGHTS",
                    -0.018,
                    0.0,
                    &["OFF", "DIM", "ON"],
                ),
                knob("defroster", "DEFROST", 0.040, 0.0, &["OFF", "LO", "HI"]),
                knob("pa_select", "PA", 0.096, 0.0, &["IN", "BOTH", "OUT"]),
            ],
        },
        // Switches at the right of the desk.
        Panel {
            center: v3(-0.965, -1.355, DESK + 0.004) - PLACE.seat,
            normal: Vec3::Z,
            size: v2(0.230, 0.130),
            items: vec![
                knob("wipers", "WIPER", -0.075, 0.0, &["OFF", "INT", "LO", "HI"]),
                knob("headlights", "HEADLIGHTS", 0.0, 0.0, &["OFF", "ON"]),
                knob("high_beams", "BEAM", 0.075, 0.0, &["DIM", "BRIGHT"]),
            ],
        },
        // Doors, on the wall below the side window.
        Panel {
            center: v3(-1.36, RIGHT + 0.045, 2.055) - PLACE.seat,
            normal: v3(0.0, 0.92, 0.40),
            size: v2(0.290, 0.105),
            items: vec![
                push("console.open_left", "OPEN/LEFT", -0.095, -0.012, 0xd8b32a),
                push("console.close", "CLOSE/ALL", 0.0, -0.012, 0xb3202a),
                push("console.open_right", "OPEN/RIGHT", 0.095, -0.012, 0xd8b32a),
                push(
                    "console.cab_access_left",
                    "CREW/LEFT",
                    -0.048,
                    -0.012,
                    white,
                ),
                push(
                    "console.cab_access_right",
                    "CREW/RIGHT",
                    0.048,
                    -0.012,
                    white,
                ),
            ],
        },
        // Column at the left end of the desk.
        Panel {
            center: COLUMN - PLACE.seat,
            normal: COLUMN_FACE,
            size: v2(0.070, 0.120),
            items: vec![
                push("console.passenger_intercom", "INTERCOM", 0.0, 0.028, white),
                knob("reset_mode", "CUT OUT", 0.0, -0.034, &["IN", "OUT"]),
            ],
        },
        // Legends around the handles.
        Panel {
            center: v3(-0.985, -0.705, DESK + 0.004) - PLACE.seat,
            normal: Vec3::Z,
            size: v2(0.290, 0.150),
            items: vec![
                text("FWD", -0.105, 0.060, 0.0060),
                text("N", -0.145 + 0.018, 0.0, 0.0060),
                text("REV", -0.105, -0.064, 0.0060),
                text("EMERGENCY", 0.080, 0.064, 0.0055),
                text("BRAKE", 0.100, 0.034, 0.0055),
                text("COAST", 0.100, -0.006, 0.0055),
                text("POWER", 0.100, -0.060, 0.0055),
            ],
        },
    ]
}

static ART: LazyLock<Artwork> = LazyLock::new(|| draw(&panels()));

pub fn artwork() -> &'static Artwork {
    &ART
}

pub fn build(m: &mut VehicleModel, end: End, shell: &Shell) {
    end.part(m, "cab.shell", Level::Near, Affine3A::IDENTITY, |b| {
        b.sky = 110;
        plain(b);
        walls(b, shell);
        partition(b);
    });
    end.part(m, "cab.desk", Level::Near, Affine3A::IDENTITY, |b| {
        b.sky = 200;
        plain(b);
        desk(b);
        rack(b);
    });
    end.part(m, "cab.seat", Level::Near, Affine3A::IDENTITY, |b| {
        b.sky = 140;
        plain(b);
        seat(b);
    });
    m.eye = PLACE.eye();
    if end.detail != Detail::Player {
        return;
    }
    let mut c = Cab {
        m,
        place: PLACE,
        detail: end.detail,
    };
    c.panels(&panels(), &ART);
    displays(&mut c);
    handles(&mut c);
    // On the side wall, behind the window.
    c.handset(v3(-0.04, -0.504, 0.50), -FRAC_PI_2);
    c.visor(
        "sun_shade",
        "Sun shade",
        v3(FRONT - 0.03, (GLASS[0].x + GLASS[1].x) * 0.5, 3.12),
        0.70,
        0.12,
        0.55,
        Vec3::NEG_X,
    );
    c.visor(
        "door_shade",
        "Door shade",
        v3(-1.62, LEFT - 0.03, 3.05),
        0.56,
        0.04,
        0.75,
        Vec3::NEG_Y,
    );
}

/// Quad seen from `eye`'s side.
fn facing(b: &mut Builder, p: [Vec3; 4], eye: Vec3) {
    let n = (p[1] - p[0]).cross(p[3] - p[0]);
    if n.dot(eye - p[0]) > 0.0 {
        b.quad(p);
    } else {
        b.quad([p[3], p[2], p[1], p[0]]);
    }
}

/// White linings of the whole space ahead of the bulkhead, and the gangway
/// beside the cab.
fn walls(b: &mut Builder, shell: &Shell) {
    let h = &shell.hull;
    let segs = b.segs(5, 1);
    shell.lining(
        b,
        0.09,
        [-FRONT, BULKHEAD - 0.03],
        FLOOR,
        &[(CEILING + 0.02, Mat::Satin, WHITE)],
    );
    // Front wall around the glass and the end door's recess.
    let mask = h.mask();
    let glass = |k: f32| {
        let (a, c) = (GLASS[0], GLASS[1]);
        let (lo, hi) = if k > 0.0 {
            (a, c)
        } else {
            (v2(-c.x, a.y), v2(-a.x, c.y))
        };
        Region::rounded(lo + Vec2::splat(0.03), hi - Vec2::splat(0.03), 0.10, segs)
    };
    let wall = Region::rect(v2(-1.49, FLOOR), v2(1.49, CEILING + 0.02))
        .minus(&glass(1.0))
        .minus(&glass(-1.0))
        .minus(&Region::rect(v2(-0.5, 0.0), v2(0.5, 3.44)));
    b.set(Mat::Matte, 0x2a2b2d);
    b.lining(&mask, &wall, -0.10);
    // Reveals of both panes.
    b.set(Mat::Rubber, 0x1a1a1b);
    for k in [1.0, -1.0] {
        let g = glass(k);
        let c = &g.shapes[0][0];
        for (i, &p) in c.iter().enumerate() {
            let q = c[(i + 1) % c.len()];
            let ring = [
                mask.above(p, -0.02),
                mask.above(q, -0.02),
                mask.above(q, -0.102),
                mask.above(p, -0.102),
            ];
            let mid = (c[0] + c[c.len() / 2]) * 0.5;
            facing(b, ring, mask.above(mid, -0.06));
        }
    }
    // Box around the recess of the end door, with the door's inner side.
    b.set(Mat::Satin, WHITE);
    let (x0, x1) = (-0.36, -0.60);
    for y in [-0.50f32, 0.50] {
        let p = [
            v3(x0, y, FLOOR),
            v3(x1, y, FLOOR),
            v3(x1, y, 3.46),
            v3(x0, y, 3.46),
        ];
        facing(b, p, v3(-0.5, y * 3.0, 2.0));
    }
    let f = Flat::new(v3(x1, 0.0, 0.0), Vec3::NEG_Y, Vec3::Z);
    let pane = Region::rounded(v2(-0.24, 2.205), v2(0.24, 3.065), 0.17, segs);
    b.set(Mat::Steel, 0xb4b2ab);
    b.sheet(
        &f,
        &Region::rect(v2(-0.5, FLOOR), v2(0.5, 3.46)).minus(&pane),
        0.0,
        rim(0.0, 0.05),
    );
    b.set(Mat::Satin, WHITE);
    b.quad([
        v3(x0, -0.5, 3.46),
        v3(x0, 0.5, 3.46),
        v3(x1, 0.5, 3.46),
        v3(x1, -0.5, 3.46),
    ]);
    let x2 = -BULKHEAD + 0.03;
    floor(b, 0x7d8180, |b| {
        b.quad([
            v3(x2, -1.51, FLOOR),
            v3(FRONT, -1.51, FLOOR),
            v3(FRONT, 1.51, FLOOR),
            v3(x2, 1.51, FLOOR),
        ]);
    });
    b.set(Mat::Satin, 0xe2e1db);
    b.quad([
        v3(x2, 1.51, CEILING),
        v3(FRONT + 0.05, 1.51, CEILING),
        v3(FRONT + 0.05, -1.51, CEILING),
        v3(x2, -1.51, CEILING),
    ]);
    // Front of the bulkhead.
    let f = Flat::new(v3(x2, 0.0, 0.0), Vec3::Y, Vec3::Z);
    b.set(Mat::Satin, WHITE);
    let hole = Region::rounded(v2(-0.19, 2.30), v2(0.19, 3.02), 0.12, segs);
    b.sheet(
        &f,
        &Region::rect(v2(-1.51, FLOOR), v2(1.51, CEILING)).minus(&hole),
        0.0,
        rim(0.0, 0.0),
    );
    if b.detail < 0.35 {
        return;
    }
    // Side window's frame.
    for w in &shell.right.windows[..1] {
        w.trim(b, &h.wall(true), 0.09);
        w.trim(b, &h.wall(false), 0.09);
    }
    // Two folded seats on the left, below the front window.
    for y in [0.80, 1.26] {
        b.set(Mat::Satin, 0x1b3157);
        b.block(
            v3(-1.98, y - 0.21, FLOOR + 0.42),
            v3(-1.88, y + 0.21, FLOOR + 1.02),
            0.03,
        );
        b.block(
            v3(-1.88, y - 0.21, FLOOR + 0.44),
            v3(-1.79, y + 0.21, FLOOR + 0.88),
            0.03,
        );
    }
}

/// Aluminum wall and door between the cab and the gangway.
fn partition(b: &mut Builder) {
    let (x0, x1) = (-0.60, -BULKHEAD + 0.03);
    let segs = b.segs(6, 1);
    let glass = Region::rounded(v2(-1.90, 2.12), v2(-1.36, 3.02), 0.12, segs);
    let whole = Region::rect(v2(x1, FLOOR), v2(x0, CEILING));
    let door = Region::rounded(v2(-1.98, FLOOR + 0.01), v2(-1.27, 3.28), 0.02, 2);
    let gap = door.minus(&Region::rounded(
        v2(-1.974, FLOOR + 0.016),
        v2(-1.276, 3.274),
        0.018,
        2,
    ));
    for (sign, y) in [(-1.0f32, LEFT - 0.02), (1.0, LEFT + 0.02)] {
        // The layout's x follows the body's on both faces.
        let f = Flat::new(v3(0.0, y, 0.0), Vec3::X * -sign, Vec3::Z);
        let flip = |r: &Region| r.map(|p| if sign > 0.0 { v2(-p.x, p.y) } else { p });
        b.set(Mat::Satin, WHITE);
        b.sheet(&f, &flip(&whole.minus(&door)), 0.0, rim(0.0, 0.0));
        b.set(Mat::Alloy, 0xb8bab9);
        b.sheet(&f, &flip(&door.minus(&glass)), 0.0, rim(0.0, 0.02));
        if b.detail < 0.35 {
            continue;
        }
        b.set(Mat::Matte, 0x333332);
        b.sheet(&f, &flip(&gap), 0.0008, rim(0.0, 0.0));
        b.set(Mat::Rubber, RUBBER);
        let outer = Region::rounded(v2(-1.925, 2.095), v2(-1.335, 3.045), 0.14, segs);
        b.sheet(&f, &flip(&outer.minus(&glass)), 0.008, rim(0.003, 0.010));
    }
    b.set(Mat::Glass, 0xffffff);
    let f = Flat::new(v3(0.0, LEFT, 0.0), Vec3::X, Vec3::Z);
    b.sheet(&f, &glass, 0.0, rim(0.0, 0.0));
    if b.detail > 0.35 {
        // Ledge and panic bar on the cab's side.
        b.set(Mat::Alloy, 0xc3c5c4);
        b.block(
            v3(-1.95, LEFT - 0.075, 1.98),
            v3(-1.30, LEFT - 0.02, 2.04),
            0.02,
        );
        b.set(Mat::Steel, 0xc9c7c0);
        b.tube(
            &fillet(
                &[
                    v3(-1.93, LEFT - 0.02, 1.86),
                    v3(-1.93, LEFT - 0.07, 1.86),
                    v3(-1.32, LEFT - 0.07, 1.86),
                    v3(-1.32, LEFT - 0.02, 1.86),
                ],
                0.02,
                3,
            ),
            0.013,
            10,
        );
        // Lever and lock on the gangway's side, and the hinge.
        let y = LEFT + 0.02;
        b.set(Mat::Steel, 0xc9c7c0);
        b.block(v3(-1.955, y, 2.00), v3(-1.905, y + 0.003, 2.20), 0.001);
        b.cylinder(
            v3(-1.93, y + 0.003, 2.15),
            v3(-1.93, y + 0.011, 2.15),
            0.013,
            16,
        );
        b.tube(
            &fillet(
                &[
                    v3(-1.93, y, 2.05),
                    v3(-1.93, y + 0.045, 2.05),
                    v3(-1.82, y + 0.045, 2.05),
                ],
                0.015,
                4,
            ),
            0.009,
            12,
        );
        b.cylinder(
            v3(-1.2735, y + 0.004, FLOOR + 0.05),
            v3(-1.2735, y + 0.004, 3.24),
            0.006,
            8,
        );
    }
}

fn desk(b: &mut Builder) {
    let (y0, y1) = (RIGHT, LEFT - 0.02);
    // Body under the desk, with room for the knees.
    b.set(Mat::Matte, BLACK);
    b.block(v3(-0.72, y0, FLOOR), v3(FRONT, y1, DESK - 0.03), 0.0);
    b.block(
        v3(EDGE + 0.006, y0, DESK - 0.055),
        v3(FRONT, y1, DESK),
        0.004,
    );
    b.set(Mat::Alloy, 0xc3c5c5);
    b.block(
        v3(EDGE, y0, DESK - 0.06),
        v3(EDGE + 0.012, y1, DESK + 0.006),
        0.003,
    );
    // Slope that carries the screens, up to the windshield.
    let (a, c) = (v2(-0.80, DESK), v2(-0.655, 2.20));
    b.set(Mat::Matte, 0x1c1d1f);
    let r = RACK_LEFT;
    b.quad([
        v3(a.x, y1, a.y),
        v3(a.x, r, a.y),
        v3(c.x, r, c.y),
        v3(c.x, y1, c.y),
    ]);
    b.quad([
        v3(c.x, y1, c.y),
        v3(c.x, r, c.y),
        v3(FRONT - 0.02, r, c.y),
        v3(FRONT - 0.02, y1, c.y),
    ]);
    // Sloped footrest of diamond plate.
    let foot = Flat::new(
        v3(-0.86, -0.92, FLOOR + 0.11),
        Vec3::Y,
        v3(0.90, 0.0, 0.62).normalize(),
    );
    b.set(Mat::Steel, 0x8d8b85);
    b.sheet(
        &foot,
        &Region::rounded(v2(-0.32, -0.17), v2(0.40, 0.17), 0.01, 1),
        0.0,
        rim(0.003, 0.02),
    );
    if b.detail < 0.6 {
        return;
    }
    let tread = |b: &mut Builder, f: &Flat, lo: Vec2, hi: Vec2| {
        b.set(Mat::Steel, 0xa5a39c);
        let mut out = Region::default();
        let n = ((hi - lo) / 0.034).floor();
        for i in 0..n.x as i32 {
            for k in 0..n.y as i32 {
                let c = lo + v2(i as f32 + 0.5, k as f32 + 0.5) * 0.034;
                let d = if (i + k) % 2 == 0 {
                    v2(0.0095, 0.0095)
                } else {
                    v2(0.0095, -0.0095)
                };
                let n = v2(-d.y, d.x) * 0.26;
                out.shapes
                    .extend(Region::polygon([c - d, c + n, c + d, c - n]).shapes);
            }
        }
        b.sheet(f, &out, 0.0016, rim(0.0, 0.0));
    };
    tread(b, &foot, v2(-0.31, -0.16), v2(0.39, 0.16));
    b.set(Mat::Steel, 0x807e78);
    let floor = Flat::new(v3(-1.35, -1.0, FLOOR + 0.002), Vec3::X, Vec3::Y);
    b.sheet(
        &floor,
        &Region::rect(v2(-0.60, -0.48), v2(0.40, 0.46)),
        0.0,
        rim(0.0, 0.0),
    );
    tread(b, &floor, v2(-0.60, -0.48), v2(0.40, 0.46));
}

/// Black equipment rack between the windshield and the side wall.
fn rack(b: &mut Builder) {
    let (y0, y1) = (RIGHT, RACK_LEFT);
    b.set(Mat::Matte, BLACK);
    b.block(v3(RACK, y0, DESK), v3(FRONT, y1, CEILING), 0.003);
    if b.detail < 0.35 {
        return;
    }
    // Units, one over another.
    let mid = (y0 + y1) * 0.5;
    b.set(Mat::Satin, 0x222326);
    for (z0, z1) in [
        (2.135, 2.400),
        (2.412, 2.570),
        (2.582, 2.745),
        (2.755, 2.850),
    ] {
        b.block(
            v3(RACK - 0.0014, y0 + 0.004, z0),
            v3(RACK + 0.02, y1 - 0.004, z1),
            0.0006,
        );
        if b.detail > 0.6 {
            b.set(Mat::Steel, 0x9b9992);
            for y in [y0 + 0.011, y1 - 0.011] {
                for z in [z0 + 0.012, z1 - 0.012] {
                    b.lathe_exact(
                        v3(RACK - 0.0014, y, z),
                        Vec3::NEG_X,
                        &[(0.0045, 0.0), (0.0035, 0.0016), (0.0, 0.0018)],
                        8,
                        0.0,
                    );
                }
            }
            b.set(Mat::Satin, 0x222326);
        }
    }
    // Two overhead units tilt toward the engineer.
    for (z, d) in [(2.93, 0.10), (3.17, 0.15)] {
        let xf = shift(RACK, mid, z) * Affine3A::from_rotation_y(-0.30);
        b.within(xf, |b| {
            b.set(Mat::Satin, 0x1f2023);
            b.block(v3(-d, -0.112, -0.01), v3(0.12, 0.112, 0.20), 0.006);
            b.set(Mat::Gloss, 0x0a0b0d);
            b.block(
                v3(-d - 0.002, -0.09, 0.10),
                v3(-d + 0.01, 0.03, 0.17),
                0.001,
            );
            b.set(Mat::Matte, 0x55585b);
            for i in 0..3 {
                for k in 0..4 {
                    let (y, z) = (0.050 + 0.018 * i as f32, 0.095 + 0.020 * k as f32);
                    b.block(
                        v3(-d - 0.004, y - 0.006, z),
                        v3(-d, y + 0.006, z + 0.013),
                        0.001,
                    );
                }
            }
        });
    }
    // Round connectors.
    for z in [2.330, 2.215] {
        b.set(Mat::Steel, 0x8f8d86);
        b.lathe(
            v3(RACK - 0.0014, mid, z),
            Vec3::NEG_X,
            &[
                (0.044, 0.0),
                (0.043, 0.006),
                (0.034, 0.007),
                (0.033, 0.026),
                (0.029, 0.027),
                (0.028, 0.012),
                (0.0, 0.012),
            ],
            26,
        );
        if b.detail > 0.6 {
            b.set(Mat::Alloy, 0xcfc9b0);
            for i in 0..12 {
                let a = i as f32 / 12.0 * PI * 2.0;
                let (y, z) = (mid + 0.019 * a.cos(), z + 0.019 * a.sin());
                b.cylinder(v3(RACK - 0.012, y, z), v3(RACK - 0.020, y, z), 0.0022, 6);
            }
        }
    }
    // Yellow plate behind the rotary switch at the left.
    b.set(Mat::Matte, BLACK);
    b.block(v3(-0.80, -0.60, DESK), v3(-0.60, LEFT - 0.02, 2.13), 0.004);
}

/// Black vinyl bucket seat on a pedestal.
fn seat(b: &mut Builder) {
    b.within(Affine3A::from_translation(PLACE.seat), |b| {
        b.set(Mat::Satin, 0x1a1b1d);
        b.block(v3(-0.24, -0.225, -0.13), v3(0.25, 0.225, -0.01), 0.05);
        for y in [-0.205f32, 0.205] {
            b.block(v3(-0.22, y - 0.04, -0.10), v3(0.23, y + 0.04, 0.02), 0.035);
        }
        let lean = Affine3A::from_rotation_translation(
            Quat::from_rotation_y(-0.22),
            v3(-0.23, 0.0, -0.05),
        );
        b.within(lean, |b| {
            b.block(v3(-0.11, -0.20, 0.0), v3(0.0, 0.20, 0.62), 0.05);
            for y in [-0.205f32, 0.205] {
                b.block(v3(-0.11, y - 0.045, 0.04), v3(0.035, y + 0.045, 0.52), 0.04);
            }
            b.set(Mat::Matte, 0x101112);
            b.block(v3(-0.13, -0.19, 0.06), v3(-0.10, 0.19, 0.56), 0.02);
        });
        // Recline knob, slides, and pedestal.
        b.set(Mat::Matte, 0x202123);
        b.lathe(
            v3(-0.20, 0.245, -0.03),
            Vec3::Y,
            &[(0.045, 0.0), (0.045, 0.028), (0.038, 0.034), (0.0, 0.034)],
            18,
        );
        b.set(Mat::Steel, 0x6d6b66);
        b.block(v3(-0.20, -0.18, -0.17), v3(0.20, 0.18, -0.13), 0.004);
        b.set(Mat::Matte, 0xb3202a);
        b.block(v3(0.18, 0.19, -0.165), v3(0.26, 0.215, -0.14), 0.006);
        b.set(Mat::Matte, 0x232426);
        let z = PLACE.floor - PLACE.seat.z;
        b.lathe(
            v3(0.0, 0.0, z),
            Vec3::Z,
            &[(0.21, 0.0), (0.20, 0.02), (0.075, 0.05), (0.07, -z - 0.17)],
            20,
        );
    });
}

fn displays(c: &mut Cab) {
    // Screens lean on the slope ahead of the desk.
    let n = v3(-0.89, 0.0, 0.46).normalize();
    for (name, y, size, pixels) in [
        ("cab_signal", -0.690, v2(0.138, 0.1725), [320, 400]),
        ("train_display", -0.895, v2(0.200, 0.150), [640, 480]),
        ("control_display", -1.135, v2(0.200, 0.150), [640, 480]),
    ] {
        let center = v3(-0.775, y, 2.075);
        let xf = aim(center, n);
        c.part(&format!("cab.{name}"), Some(0), xf, |b| {
            let h = size * 0.5 + v2(0.014, 0.014);
            b.set(Mat::Satin, 0x1b1c1e);
            b.block(v3(-0.06, -h.x, -h.y), v3(-0.0015, h.x, h.y), 0.006);
            b.set(Mat::Matte, 0x0b0b0c);
            let h = size * 0.5 + v2(0.003, 0.003);
            b.block(v3(-0.003, -h.x, -h.y), v3(-0.0008, h.x, h.y), 0.0);
        });
        c.screen(name, center, n, size, pixels, false);
    }
}

fn handles(c: &mut Cab) {
    // Master: a red ball on a silver shaft.
    let node = c.part(
        "control.master",
        Some(0),
        shift(-0.985, -0.665, DESK - 0.03),
        |b| {
            b.set(Mat::Chrome, 0xc9c8c3);
            b.cylinder(v3(0.0, 0.0, 0.02), v3(0.0, 0.0, 0.13), 0.0075, 14);
            b.set(Mat::Satin, 0xb8201c);
            b.lathe(
                v3(0.0, 0.0, 0.118),
                Vec3::Z,
                &[
                    (0.010, 0.0),
                    (0.020, 0.008),
                    (0.0255, 0.022),
                    (0.0245, 0.034),
                    (0.016, 0.045),
                    (0.0, 0.049),
                ],
                26,
            );
        },
    );
    c.control(
        "master",
        "Power and brake",
        node,
        v3(0.0, 0.0, 0.135),
        v3(0.035, 0.035, 0.06),
        ControlKind::Analog,
        Motion::Turn {
            axis: Vec3::Y,
            from: 0.50,
            to: -0.50,
        },
    );
    c.part("cab.slots", Some(0), Affine3A::IDENTITY, |b| {
        b.set(Mat::Matte, 0x08080a);
        b.block(
            v3(-1.055, -0.672, DESK + 0.003),
            v3(-0.915, -0.658, DESK + 0.0052),
            0.0,
        );
        b.set(Mat::Satin, 0x101113);
        b.lathe(
            v3(-0.985, -0.800, DESK + 0.002),
            Vec3::Z,
            &[(0.030, 0.0), (0.029, 0.010), (0.0, 0.012)],
            24,
        );
    });
    // Reverser: a removable cream handle.
    let node = c.part(
        "control.reverser",
        Some(0),
        shift(-0.985, -0.800, DESK + 0.012),
        |b| {
            b.set(Mat::Satin, 0xd9cfae);
            b.lathe(
                Vec3::ZERO,
                Vec3::Z,
                &[(0.015, 0.0), (0.014, 0.014), (0.0, 0.016)],
                20,
            );
            b.tube(
                &fillet(
                    &[Vec3::Z * 0.008, v3(0.03, 0.0, 0.012), v3(0.075, 0.0, 0.030)],
                    0.02,
                    3,
                ),
                0.0085,
                10,
            );
        },
    );
    c.control(
        "reverser",
        "Reverser",
        node,
        v3(0.035, 0.0, 0.018),
        v3(0.048, 0.022, 0.022),
        ControlKind::Switch { positions: 3 },
        Motion::Turn {
            axis: Vec3::Z,
            from: 1.9,
            to: 0.7,
        },
    );
    // Buttons on the desk between the knees and the screens.
    let round = |c: &mut Cab, name: &str, label: &str, at: Vec3, r: f32, color: u32, kind| {
        c.part("cab.collar", Some(0), Affine3A::from_translation(at), |b| {
            b.set(Mat::Satin, 0x101113);
            b.lathe(
                Vec3::ZERO,
                Vec3::Z,
                &[(r + 0.006, 0.0), (r + 0.005, 0.006), (r, 0.007)],
                24,
            );
        });
        let node = c.part(
            &format!("control.{name}"),
            Some(0),
            Affine3A::from_translation(at),
            |b| {
                b.set(Mat::Satin, color);
                b.lathe(
                    Vec3::ZERO,
                    Vec3::Z,
                    &[(r, 0.0), (r, 0.014), (r * 0.85, 0.018), (0.0, 0.020)],
                    26,
                );
            },
        );
        c.control(
            name,
            label,
            node,
            v3(0.0, 0.0, 0.010),
            v3(r + 0.004, r + 0.004, 0.016),
            kind,
            Motion::Slide(v3(0.0, 0.0, -0.006)),
        );
    };
    let button = ControlKind::Button;
    let z = DESK + 0.001;
    round(
        c,
        "alerter",
        "Alerter",
        v3(-0.96, -0.925, z),
        0.021,
        0xd9b71f,
        button,
    );
    round(
        c,
        "horn",
        "Horn",
        v3(-0.94, -1.035, z),
        0.017,
        0x23252a,
        button,
    );
    round(
        c,
        "bell",
        "Bell",
        v3(-0.94, -1.095, z),
        0.017,
        0xdedcd4,
        button,
    );
    // Mushroom, in reach of the right hand.
    let at = v3(-1.045, -1.185, z);
    c.part("cab.collar", Some(0), Affine3A::from_translation(at), |b| {
        b.set(Mat::Matte, 0xd9b71f);
        b.lathe(
            Vec3::ZERO,
            Vec3::Z,
            &[(0.034, 0.0), (0.033, 0.003), (0.016, 0.004), (0.015, 0.022)],
            28,
        );
    });
    let node = c.part(
        "control.emergency_stop",
        Some(0),
        Affine3A::from_translation(at),
        |b| {
            b.set(Mat::Satin, 0xc8201c);
            b.lathe(
                v3(0.0, 0.0, 0.020),
                Vec3::Z,
                &[
                    (0.013, 0.0),
                    (0.025, 0.003),
                    (0.027, 0.009),
                    (0.022, 0.016),
                    (0.0, 0.020),
                ],
                30,
            );
        },
    );
    c.control(
        "emergency_stop",
        "Emergency brake",
        node,
        v3(0.0, 0.0, 0.026),
        v3(0.029, 0.029, 0.018),
        ControlKind::Switch { positions: 2 },
        Motion::Slide(v3(0.0, 0.0, -0.008)),
    );
    let at = shift(-0.98, -0.94, FLOOR + 0.09) * Affine3A::from_rotation_y(-0.55);
    let node = c.part("control.deadman", Some(0), at, |b| {
        b.set(Mat::Matte, 0x2a2b2d);
        b.block(v3(-0.11, -0.10, 0.0), v3(0.11, 0.10, 0.020), 0.006);
        b.set(Mat::Matte, 0x111112);
        for i in 0..7 {
            let x = -0.09 + 0.03 * i as f32;
            b.block(v3(x - 0.004, -0.09, 0.019), v3(x + 0.004, 0.09, 0.023), 0.0);
        }
    });
    c.control(
        "deadman",
        "Deadman pedal",
        node,
        Vec3::ZERO,
        v3(0.12, 0.11, 0.035),
        ControlKind::Switch { positions: 2 },
        Motion::Turn {
            axis: Vec3::Y,
            from: 0.0,
            to: 0.10,
        },
    );
    // Case of the column's panel, and a gooseneck microphone on the column.
    c.part("cab.microphone", Some(0), Affine3A::IDENTITY, |b| {
        b.set(Mat::Matte, 0x151617);
        b.within(aim(COLUMN, COLUMN_FACE.normalize()), |b| {
            b.block(v3(-0.050, -0.037, -0.063), v3(-0.0008, 0.037, 0.063), 0.002);
        });
        let foot = v3(-0.70, -0.56, 2.13);
        let tip = v3(-0.94, -0.69, 2.36);
        let path = [foot, v3(-0.70, -0.56, 2.32), v3(-0.80, -0.61, 2.40), tip];
        b.tube(&fillet(&path, 0.08, 6), 0.0045, 8);
        b.lathe(
            foot,
            Vec3::Z,
            &[
                (0.018, 0.0),
                (0.017, 0.006),
                (0.0065, 0.010),
                (0.0060, 0.024),
            ],
            18,
        );
        b.lathe(
            tip,
            v3(-0.8, -0.45, -0.28).normalize(),
            &[
                (0.006, 0.0),
                (0.012, 0.006),
                (0.014, 0.022),
                (0.009, 0.034),
                (0.0, 0.037),
            ],
            16,
        );
    });
}
