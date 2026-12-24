//! Operator's cab of the Gillig Low Floor.

use std::f32::consts::TAU;
use std::sync::LazyLock;

use glam::{Affine3A, Mat3, Quat, Vec3};

use super::Detail;
use super::common::slab;
use super::gillig::FLOOR;
use crate::build::{Builder, fillet};
use crate::cab::*;
use crate::interior::{floor, sign, sign_size};
use crate::model::{Level, Tag, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::region::Region;

pub const PLACE: Place = Place {
    seat: Vec3::new(-1.18, 0.62, 1.05),
    eye: 0.75,
    floor: 0.55,
    side: 1.0,
};

const SMALL: f32 = 0.025;

/// Panels in the order that they are drawn.  Coordinates follow the table in
/// `docs/research/vehicles.md`.
pub fn panels() -> Vec<Panel> {
    let mut center = vec![
        gauge(
            "speed",
            "MPH",
            (0.100, 0.018),
            0.056,
            (85.0, 10.0, 5),
            [0.0; 2],
            &["needle.speed"],
        ),
        gauge(
            "air",
            "PSI",
            (-0.100, 0.018),
            0.056,
            (150.0, 30.0, 6),
            [0.0, 65.0],
            &["needle.air.0", "needle.air.1"],
        ),
        gauge(
            "volts",
            "VOLTS",
            (0.0, 0.044),
            0.027,
            (32.0, 8.0, 4),
            [0.0, 22.0],
            &["needle.volts"],
        ),
        item(
            "fuel",
            "FUEL",
            0.0,
            -0.024,
            Kind::Gauge {
                radius: 0.027,
                max: 1.0,
                step: 0.25,
                ticks: 2,
                red: [0.0, 0.12],
                needles: &["needle.fuel"],
                ends: Some(["E", "F"]),
            },
        ),
        gauge(
            "oil",
            "OIL PSI",
            (-0.192, 0.018),
            SMALL,
            (100.0, 25.0, 5),
            [0.0, 12.0],
            &["needle.oil"],
        ),
        gauge(
            "water",
            "WATER °F",
            (0.192, 0.018),
            SMALL,
            (280.0, 70.0, 7),
            [230.0, 280.0],
            &["needle.water"],
        ),
        rocker(
            "interior_lights",
            "INTERIOR/LIGHTS",
            -0.150,
            -0.083,
            &["OFF", "ON"],
        ),
        rocker("hazards", "HAZARD", -0.090, -0.083, &["OFF", "ON"]),
        rocker("chime_reset", "CHIME/RESET", 0.090, -0.083, &["", "RESET"]),
        rocker("fast_idle", "FAST/IDLE", 0.150, -0.083, &["OFF", "ON"]),
    ];
    let tells = [
        ("turn.left", "LEFT", Mat::LampGreen),
        ("high_beams", "HIGH BEAM", Mat::LampBlue),
        ("stop_request", "STOP REQ", Mat::LampAmber),
        ("doors", "DOOR", Mat::LampRed),
        ("kneel", "KNEEL", Mat::LampAmber),
        ("ramp", "RAMP", Mat::LampAmber),
        ("parking_brake", "PARK BRAKE", Mat::LampRed),
        ("low_air", "LOW AIR", Mat::LampRed),
        ("abs", "ABS", Mat::LampAmber),
        ("check_engine", "CHECK ENG", Mat::LampAmber),
        ("stop_engine", "STOP ENG", Mat::LampRed),
        ("turn.right", "RIGHT", Mat::LampGreen),
    ];
    for (k, (name, label, mat)) in tells.into_iter().enumerate() {
        center.push(lamp(name, label, (k as f32 - 5.5) * 0.0355, 0.104, mat));
    }
    vec![
        Panel {
            center: v3(0.77, 0.0, 0.265),
            normal: v3(-1.0, 0.0, 0.50),
            size: v2(0.45, 0.25),
            items: center,
        },
        Panel {
            center: v3(0.71, 0.365, 0.265),
            normal: v3(-1.0, -0.50, 0.50),
            size: v2(0.25, 0.25),
            items: vec![
                knob(
                    "climate",
                    "CLIMATE",
                    -0.075,
                    0.050,
                    &["OFF", "VENT", "AUTO"],
                ),
                knob("fan", "FAN", 0.0, 0.050, &["OFF", "1", "2", "3"]),
                knob("heater", "DEFROST", 0.075, 0.050, &["OFF", "LO", "HI"]),
                knob(
                    "wipers",
                    "WIPERS",
                    -0.075,
                    -0.030,
                    &["OFF", "INT", "LO", "HI"],
                ),
                knob("headlights", "HEADLIGHTS", 0.0, -0.030, &["OFF", "ON"]),
                knob("dimmer", "PANEL LIGHTS", 0.075, -0.030, &[]),
                key("washer", "WASHER", -0.075, -0.092, 0x26282b, ""),
                rocker("operator_light", "", 0.0, -0.095, &["OFF", "CAB LT"]),
                rocker("mirror_heat", "", 0.075, -0.095, &["OFF", "MIR HT"]),
            ],
        },
        Panel {
            center: v3(0.71, -0.335, 0.265),
            normal: v3(-1.0, 0.50, 0.50),
            size: v2(0.20, 0.25),
            items: vec![
                item(
                    "kneel",
                    "KNEEL",
                    -0.050,
                    0.050,
                    Kind::Rocker {
                        positions: 2,
                        guard: None,
                        marks: &["RAISE", "KNEEL"],
                    },
                ),
                item(
                    "ramp",
                    "RAMP",
                    0.045,
                    0.050,
                    Kind::Rocker {
                        positions: 2,
                        guard: Some(0xd8a81e),
                        marks: &["STOW", "DEPLOY"],
                    },
                ),
                item(
                    "stop_override",
                    "ENG STOP/OVERRIDE",
                    -0.050,
                    -0.050,
                    Kind::Rocker {
                        positions: 2,
                        guard: Some(0xb82a26),
                        marks: &["", "ON"],
                    },
                ),
                item(
                    "interlock",
                    "INTERLOCK",
                    0.045,
                    -0.050,
                    Kind::Rocker {
                        positions: 2,
                        guard: Some(0xb82a26),
                        marks: &["NORMAL", "BYPASS"],
                    },
                ),
            ],
        },
        // Side console, read with the front of the bus up.
        Panel {
            center: v3(0.30, 0.480, 0.150),
            normal: Vec3::Z,
            size: v2(0.20, 0.58),
            items: vec![
                key("gear.r", "TRANSMISSION", -0.040, 0.245, 0x26282b, "R"),
                key("gear.n", "", 0.0, 0.245, 0x26282b, "N"),
                key("gear.d", "", 0.040, 0.245, 0x26282b, "D"),
                knob(
                    "ignition",
                    "MASTER RUN",
                    -0.045,
                    0.165,
                    &["OFF", "DAY", "NIGHT"],
                ),
                key("start", "START", 0.048, 0.165, 0x2a8a44, ""),
                item("", "REAR", 0.0, 0.0420, Kind::Text { height: 0.005 }),
                item(
                    "",
                    "FRONT + REAR",
                    0.0,
                    0.1000,
                    Kind::Text { height: 0.005 },
                ),
                item("", "DOORS", -0.072, 0.0700, Kind::Text { height: 0.005 }),
                knob("mirrors", "MIRRORS", -0.045, -0.235, &["L", "OFF", "R"]),
                rocker("retarder", "RETARDER", 0.045, -0.235, &["OFF", "ON"]),
                item(
                    "",
                    "PARKING BRAKE",
                    0.0,
                    -0.135,
                    Kind::Text { height: 0.006 },
                ),
                item(
                    "",
                    "PULL TO APPLY",
                    0.0,
                    -0.146,
                    Kind::Text { height: 0.0045 },
                ),
            ],
        },
    ]
}

/// The New Flyer's dash, after a 2014 operator's guide: an air dial for each
/// circuit, and the shift pad at the right.
fn flyer_panels() -> Vec<Panel> {
    let mut list = panels();
    let air = |name, label, x, needle| {
        gauge(
            name,
            label,
            (x, 0.018),
            0.046,
            (150.0, 30.0, 6),
            [0.0, 65.0],
            needle,
        )
    };
    let center = &mut list[0].items;
    center.retain(|i| i.name != "air");
    for i in center.iter_mut() {
        let at = match i.name {
            "speed" => (0.162, 0.018),
            "volts" => (-0.086, 0.046),
            "fuel" => (-0.030, 0.046),
            "oil" => (-0.086, -0.012),
            "water" => (-0.030, -0.012),
            _ => continue,
        };
        i.at = at.into();
    }
    center.push(air("air.front", "FRONT", -0.168, &["needle.air.0"]));
    center.push(air("air.rear", "REAR", 0.052, &["needle.air.1"]));
    let mut pad: Vec<Item> = list[3]
        .items
        .extract_if(.., |i| i.name.starts_with("gear"))
        .collect();
    for i in &mut pad {
        i.at += v2(0.0, -0.095 - 0.245);
    }
    let right = &mut list[2].items;
    for i in right.iter_mut() {
        i.at.y += 0.022;
        if i.name == "kneel" {
            i.kind = Kind::Rocker {
                positions: 2,
                guard: Some(0xb82a26),
                marks: &["RECOVER", "LOWER"],
            };
        }
    }
    right.append(&mut pad);
    list
}

pub static ART: LazyLock<Artwork> = LazyLock::new(|| draw(&panels()));
pub static FLYER_ART: LazyLock<Artwork> = LazyLock::new(|| draw(&flyer_panels()));

pub fn build(m: &mut VehicleModel, detail: Detail, flyer: bool) {
    m.eye = PLACE.eye();
    let mut c = Cab {
        m,
        place: PLACE,
        detail,
    };
    // Where the pillar meets the top of the windshield.
    let head = if flyer { -0.36 } else { -0.295 };
    c.fixed("cab.shell", Level::Near, |b| shell(b, head));
    let (list, art) = if flyer {
        (flyer_panels(), &FLYER_ART)
    } else {
        (panels(), &ART)
    };
    for (k, p) in list[..3].iter().enumerate() {
        c.housing(&format!("cab.housing.{k}"), p, 0.10);
    }
    if detail == Detail::Player {
        c.panels(&list, art);
    }
    c.case(
        "cab.console",
        Level::Near,
        v3(-0.02, 0.37, -0.50),
        v3(0.62, 0.60, 0.149),
        0.012,
        0x2b2d30,
    );
    c.case(
        "cab.console.rear",
        Level::Near,
        v3(-0.12, 0.37, -0.50),
        v3(0.0, 0.60, 0.10),
        0.02,
        0x2b2d30,
    );
    c.door_lever("doors", "Door controller", v3(0.33, 0.47, 0.155), 4);
    c.parking_brake(v3(0.11, 0.48, 0.150), Vec3::Z);
    c.steering(v3(0.42, 0.0, 0.25), 0.235, 0.42, (Mat::Steel, 0x8d8f90));
    c.pedals(
        v3(0.56, -0.05, 0.0),
        v3(0.56, -0.20, 0.0),
        &[
            ("turn.left", "Left turn signal", 0.52, 0.30),
            ("turn.right", "Right turn signal", 0.52, 0.19),
            ("high_beams", "High beams", 0.66, 0.345),
            ("pa", "Public address", 0.66, 0.12),
        ],
    );
    c.seat();
    c.terminal(v3(0.62, -0.47, 0.50), v3(0.86, -0.47, 0.30));
    c.handset(v3(if flyer { 0.842 } else { 0.862 }, 0.503, 0.43), 0.0);
    c.farebox(v3(-0.95, -0.24, FLOOR), 2.4);
    c.validator(v3(-0.76, -0.62, 1.44), v3(-0.62, -0.78, 0.08), RAIL.z);
    c.fixed("cab.rail", Level::Near, rail);
    let eye = PLACE.eye();
    for (name, at, size) in [
        ("cabin", v3(-0.66, 0.16, 2.27), v2(0.30, 0.17)),
        ("rear_door", v3(-0.62, -0.42, 2.25), v2(0.20, 0.20)),
    ] {
        let target = v3(-7.0, -0.2, 1.5);
        let look = (eye - at).normalize() + (target - at).normalize();
        c.mirror(name, at, look.normalize(), size, 0.8);
    }
    c.visor(
        "visor",
        "Sun visor",
        v3(-0.40, 0.60, 2.39),
        0.95,
        0.10,
        0.42,
        Vec3::NEG_X,
    );
    c.fan(v3(0.71, -0.96, 0.42));
    c.barrier(v3(-0.87, -0.12, 0.0), 0.49, 0.90, [0.13, 1.27]);
    let at = v3(-0.545, 0.72, 2.57);
    c.fixed("cab.odk", Level::Cab, |b| {
        b.within(aim(at, (eye - at).normalize()), |b| {
            b.set(Mat::Satin, 0x1a1b1d);
            b.block(v3(-0.05, -0.095, -0.055), v3(-0.0012, 0.095, 0.055), 0.008);
            b.set(Mat::Satin, 0x3b3e42);
            for k in 0..4 {
                let z = 0.032 - 0.021 * k as f32;
                for y in [-0.072, 0.072] {
                    b.block(
                        v3(-0.004, y - 0.010, z - 0.007),
                        v3(0.002, y + 0.010, z + 0.007),
                        0.002,
                    );
                }
            }
        });
    });
    c.screen(
        "sign.controller",
        at,
        (eye - at).normalize(),
        v2(0.0954, 0.0541),
        [480, 272],
        false,
    );
    for (at, height, white) in [
        (v3(BULKHEAD - 0.055, -0.72, 2.61), 0.085, false),
        (v3(-0.56, 0.14, 2.49), 0.075, true),
    ] {
        c.m.tags.push(Tag {
            node: 0,
            at,
            normal: Vec3::NEG_X,
            height,
            white,
        });
    }
    c.screen(
        "sign.interior",
        v3(BULKHEAD - 0.0615, -0.12, 2.60),
        Vec3::NEG_X,
        v2(0.78, 0.052),
        [120, 8],
        true,
    );
}

/// Center of the bulkhead over the aisle.
const BULKHEAD: f32 = -1.86;

/// Point on the riders' rail that carries the validator.
const RAIL: Vec3 = Vec3::new(-0.73, -0.58, 1.10);

/// Rail around the farebox, with a trash bag.
fn rail(b: &mut Builder) {
    b.set(Mat::Steel, 0xc9c7c1);
    let path = [
        v3(-1.22, -0.03, PLACE.floor),
        v3(-1.22, -0.03, 1.23),
        v3(-1.14, -0.44, 1.18),
        RAIL,
        v3(-0.56, -0.58, 1.08),
    ];
    b.tube(&fillet(&path, 0.09, 6), 0.019, 14);
    b.set(Mat::Satin, 0xe6e7e6);
    let sides = 18;
    let rows = [
        (0.012, 0.0),
        (0.030, -0.05),
        (0.075, -0.12),
        (0.088, -0.24),
        (0.070, -0.33),
        (0.0, -0.35),
    ];
    let grid: Vec<Vec<Vec3>> = rows
        .iter()
        .map(|&(r, z)| {
            (0..=sides)
                .map(|k| {
                    let a = k as f32 / sides as f32 * TAU;
                    let fold = 1.0 + 0.10 * (a * 5.0).sin() + 0.05 * (a * 3.0 + z * 20.0).cos();
                    v3(
                        -0.86 + a.cos() * r * fold,
                        -0.545 + a.sin() * r * fold * 0.8,
                        1.12 + z,
                    )
                })
                .collect()
        })
        .collect();
    b.grid(&grid, |i, j| v2(j as f32 * 0.03, i as f32 * 0.07));
}

fn shell(b: &mut Builder, head: f32) {
    b.within(Affine3A::from_translation(v3(DASH, 0.0, 0.0)), dash);
    room(b, head);
}

/// How far the dash moves with the seat.
const DASH: f32 = 0.52;

fn dash(b: &mut Builder) {
    b.set(Mat::Matte, 0x1e1f21);
    let z0 = PLACE.floor;
    slab(
        b,
        &[
            (-0.68, z0),
            (-0.68, 1.42),
            (-0.80, 1.455),
            (-0.885, 1.455),
            (-0.90, 1.44),
            (-0.84, 1.22),
            (-0.70, 1.02),
            (-0.60, z0),
        ],
        0.06,
        1.02,
        0.012,
    );
    // Beside the operator, clear of the curved corner of the body.
    b.block(v3(-0.90, 1.00, z0), v3(-0.67, 1.21, 1.33), 0.03);
    slab(
        b,
        &[
            (-0.69, FLOOR),
            (-0.69, 1.310),
            (-0.93, 1.33),
            (-0.99, 1.28),
            (-0.99, FLOOR),
        ],
        -0.62,
        0.06,
        0.015,
    );
    // Defroster slots.
    b.set(Mat::Matte, 0x08090a);
    for k in 0..6 {
        let y = -0.45 + 0.28 * k as f32;
        let (x, z) = if y > 0.06 {
            (-0.72, 1.4317)
        } else {
            (-0.77, 1.3167)
        };
        b.block(
            v3(x - 0.012, y - 0.10, z - 0.02),
            v3(x + 0.012, y + 0.10, z + 0.001),
            0.0,
        );
    }
}

fn room(b: &mut Builder, head: f32) {
    let z0 = PLACE.floor;
    // Raised floor, with a yellow edge.
    let edge = [(-0.17, 0.10), (-1.24, 0.10), (-2.06, 0.55)];
    let mut plan = vec![v2(-0.17, 1.22), v2(-2.06, 1.22)];
    plan.extend(edge.iter().rev().map(|&(x, y)| v2(x, y)));
    floor(b, &Region::polygon(plan), z0, 0x4a4e51);
    for w in edge.windows(2) {
        let (p, q) = (v3(w[0].0, w[0].1, 0.0), v3(w[1].0, w[1].1, 0.0));
        let up = |p: Vec3, z: f32| p.with_z(z);
        b.set(Mat::Satin, 0x232427);
        b.quad([up(q, FLOOR), up(p, FLOOR), up(p, z0), up(q, z0)]);
        b.set(Mat::Matte, 0xe0b020);
        let out = (q - p).cross(Vec3::Z).normalize();
        let lip = Affine3A::from_mat3_translation(
            Mat3::from_cols((p - q).normalize(), -out, Vec3::Z),
            q.with_z(z0),
        );
        b.within(lip, |b| {
            b.block(
                v3(0.0, -0.004, -0.030),
                v3(p.distance(q), 0.028, 0.003),
                0.002,
            );
        });
        if b.detail > 0.6 && w[1].0 < -2.0 {
            let at = p.lerp(q, 0.55).with_z((FLOOR + z0) * 0.5 - 0.015);
            sign(b, "step", at, out, v2(0.52, 0.078));
        }
    }
    b.set(Mat::Matte, 0xe0b020);
    b.block(
        v3(-1.995, -0.74, FLOOR),
        v3(-1.945, 0.30, FLOOR + 0.003),
        0.0,
    );
    // Front wall behind the dash.
    b.set(Mat::Matte, 0x141517);
    b.block(v3(-0.20, -0.66, FLOOR), v3(-0.165, 1.20, 1.30), 0.0);
    // Partition behind the operator, and the column at its corner.
    b.set(Mat::Matte, 0x1c1d1f);
    b.block(v3(-2.44, 0.66, 0.84), v3(-2.12, 1.215, 2.52), 0.01);
    b.set(Mat::Satin, 0x2a2b2e);
    b.lathe(
        v3(-2.14, 0.64, z0),
        Vec3::Z,
        &[(0.075, 0.0), (0.075, 2.74 - z0)],
        20,
    );
    if b.detail > 0.6 {
        let mut z = 2.42;
        for name in ["warning", "attention", "notice", "dont_touch"] {
            let mut s = sign_size(name);
            if name == "notice" {
                s *= 0.8;
            }
            z -= s.y * 0.5;
            sign(b, name, v3(-2.442, 0.855, z), Vec3::NEG_X, s);
            z -= s.y * 0.5 + 0.02;
        }
        let y = Vec3::NEG_Y;
        sign(
            b,
            "video",
            v3(-2.32, 0.658, 2.22),
            y,
            sign_size("video") * 0.85,
        );
        sign(
            b,
            "back_door",
            v3(-2.32, 0.658, 2.07),
            y,
            sign_size("back_door") * 0.9,
        );
        sign(
            b,
            "schedules",
            v3(-2.14, 0.562, 1.78),
            y,
            sign_size("schedules"),
        );
        sign(
            b,
            "extinguisher",
            v3(-2.14, 0.562, 1.36),
            y,
            sign_size("extinguisher"),
        );
    }
    // Pillar between the operator's window and the windshield.
    b.set(Mat::Satin, 0x1c1d1f);
    // Leans back with the front of the body.
    let foot = (-0.215, 1.24);
    let side = [(-0.42, 1.24), foot, (head, 2.44), (-0.42, 2.44)];
    slab(b, &side, 1.16, 1.19, 0.004);
    let back = [(-0.237, 1.24), foot, (head, 2.44), (head - 0.022, 2.44)];
    slab(b, &back, 1.09, 1.19, 0.004);
    // Panel above the operator's window, with papers and small lamps.
    b.set(Mat::Matte, 0x1b1c1e);
    b.block(v3(-2.10, 1.09, 2.42), v3(-0.50, 1.21, 2.74), 0.015);
    if b.detail > 0.6 {
        for (k, name) in ["attention", "notice", "attention"].iter().enumerate() {
            let at = v3(-1.02 - 0.30 * k as f32, 1.088, 2.64);
            sign(b, name, at, Vec3::NEG_Y, sign_size(name) * 0.55);
        }
        for k in 0..4 {
            let tilt = Affine3A::from_rotation_translation(
                Quat::from_rotation_y(0.35 - 0.25 * k as f32),
                v3(-1.05 - 0.13 * k as f32, 1.12, 2.46),
            );
            b.within(tilt, |b| {
                b.set(Mat::Satin, 0x141517);
                b.block(v3(-0.045, -0.055, -0.045), v3(0.045, 0.02, 0.03), 0.008);
                b.set(Mat::Chrome, 0xc4c6c8);
                b.block(v3(-0.034, -0.057, -0.034), v3(0.034, -0.052, 0.018), 0.002);
            });
        }
    }
    // Bulkhead with the interior sign, over the front of the aisle.
    b.set(Mat::Satin, 0xe6e6e1);
    b.block(
        v3(BULKHEAD - 0.055, -1.0, 2.50),
        v3(BULKHEAD + 0.055, 0.98, 2.765),
        0.012,
    );
    b.set(Mat::Matte, 0x060606);
    b.block(
        v3(BULKHEAD - 0.060, -0.12 - 0.42, 2.56),
        v3(BULKHEAD - 0.050, -0.12 + 0.42, 2.64),
        0.002,
    );
    b.set(Mat::Satin, 0xb8252b);
    b.block(
        v3(BULKHEAD - 0.057, -0.54, 2.512),
        v3(BULKHEAD - 0.050, 0.30, 2.545),
        0.0,
    );
    // Black header above the windshield, with a camera dome.
    b.set(Mat::Matte, 0x202124);
    b.block(v3(-0.56, -1.21, 2.42), v3(-0.38, 1.21, 2.74), 0.015);
    if b.detail > 0.35 {
        b.set(Mat::Glass, 0xffffff);
        b.lathe(
            v3(-0.561, 0.14, 2.62),
            Vec3::NEG_X,
            &[(0.045, 0.0), (0.040, 0.018), (0.024, 0.034), (0.0, 0.040)],
            16,
        );
    }
}
