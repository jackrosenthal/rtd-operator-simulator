//! Operator's cab of the Gillig Low Floor.

use std::sync::LazyLock;

use glam::{Vec2, Vec3};

use super::Detail;
use super::gillig::FLOOR;
use crate::build::{Builder, rim};
use crate::cab::*;
use crate::interior::{sign, sign_size};
use crate::model::{Level, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::Flat;
use crate::region::Region;

pub const PLACE: Place = Place {
    seat: Vec3::new(-1.70, 0.62, 1.05),
    eye: 0.75,
    floor: 0.55,
    side: 1.0,
};

const SMALL: f32 = 0.025;

fn gauge(
    name: &'static str,
    label: &'static str,
    at: (f32, f32),
    radius: f32,
    scale: (f32, f32, u32),
    red: [f32; 2],
    needles: &'static [&'static str],
) -> Item {
    item(
        name,
        label,
        at.0,
        at.1,
        Kind::Gauge {
            radius,
            max: scale.0,
            step: scale.1,
            ticks: scale.2,
            red,
            needles,
            ends: None,
        },
    )
}

fn key(
    name: &'static str,
    label: &'static str,
    x: f32,
    y: f32,
    color: u32,
    text: &'static str,
) -> Item {
    item(
        name,
        label,
        x,
        y,
        Kind::Push {
            size: Vec2::new(0.024, 0.024),
            color,
            text,
        },
    )
}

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

/// The rail and other bus cabs share these images.
pub static ART: LazyLock<Artwork> = LazyLock::new(|| draw(&panels()));

pub fn build(m: &mut VehicleModel, detail: Detail) {
    m.eye = PLACE.eye();
    let mut c = Cab {
        m,
        place: PLACE,
        detail,
    };
    c.fixed("cab.shell", Level::Near, shell);
    let list = panels();
    for (k, p) in list[..3].iter().enumerate() {
        c.housing(&format!("cab.housing.{k}"), p, 0.10);
    }
    if detail == Detail::Player {
        c.panels(&list, &ART);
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
    c.door_lever(v3(0.33, 0.47, 0.155), 4);
    c.parking_brake(v3(0.11, 0.48, 0.150), Vec3::Z);
    c.steering(v3(0.42, 0.0, 0.27), 0.235, 0.52);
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
    c.handset(v3(0.60, -0.60, 0.16));
    c.farebox(v3(-1.02, -0.27, FLOOR), 2.4);
    c.validator(v3(-0.62, -0.50, 1.46), v3(-0.62, -0.78, 0.08), FLOOR);
    let eye = PLACE.eye();
    for (name, at, size) in [
        ("cabin", v3(-0.66, 0.16, 2.27), v2(0.30, 0.17)),
        ("rear_door", v3(-0.62, -0.72, 2.27), v2(0.20, 0.20)),
    ] {
        let target = v3(-7.0, -0.2, 1.5);
        let look = (eye - at).normalize() + (target - at).normalize();
        c.mirror(name, at, look.normalize(), size, 0.8);
    }
    c.visor(
        "visor",
        "Sun visor",
        v3(-0.47, 0.60, 2.39),
        0.95,
        0.10,
        0.42,
        Vec3::NEG_X,
    );
    c.fan(v3(1.10, 0.36, 0.62));
    c.barrier(v3(-0.02, -0.46, 0.0), 0.78, [0.10, 0.92]);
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

fn shell(b: &mut Builder) {
    let extrude = |b: &mut Builder, pts: &[(f32, f32)], y0: f32, y1: f32, r: f32| {
        let f = Flat::new(v3(0.0, y1, 0.0), Vec3::X, Vec3::Z);
        b.plate(&f, &Region::points(pts), y1 - y0, r);
        // The street side shows through the operator's window.
        let f = Flat::new(v3(0.0, y1, 0.0), Vec3::NEG_X, Vec3::Z);
        let back: Vec<(f32, f32)> = pts.iter().map(|&(x, z)| (-x, z)).collect();
        b.sheet(&f, &Region::points(&back), 0.0, rim(0.0, 0.0));
    };
    b.set(Mat::Matte, 0x1e1f21);
    let z0 = PLACE.floor;
    extrude(
        b,
        &[
            (-0.35, z0),
            (-0.35, 1.325),
            (-0.80, 1.455),
            (-0.885, 1.455),
            (-0.90, 1.44),
            (-0.84, 1.22),
            (-0.70, 1.02),
            (-0.60, z0),
        ],
        0.06,
        1.215,
        0.012,
    );
    extrude(
        b,
        &[
            (-0.33, FLOOR),
            (-0.33, 1.305),
            (-0.66, 1.33),
            (-0.72, 1.28),
            (-0.72, FLOOR),
        ],
        -0.62,
        0.06,
        0.015,
    );
    // Defroster slots.
    b.set(Mat::Matte, 0x08090a);
    for k in 0..6 {
        let y = -0.45 + 0.28 * k as f32;
        let x = -0.42;
        let z = if y > 0.06 { 1.3465 } else { 1.3125 };
        b.block(
            v3(x - 0.012, y - 0.10, z - 0.02),
            v3(x + 0.012, y + 0.10, z + 0.001),
            0.0,
        );
    }
    // Raised floor, with a yellow edge.
    b.set(Mat::Floor, 0x6a6e70);
    b.block(v3(-2.02, 0.12, FLOOR - 0.01), v3(-0.40, 1.22, z0), 0.0);
    b.set(Mat::Matte, 0xe0b020);
    b.block(
        v3(-2.02, 0.112, z0 - 0.035),
        v3(-0.72, 0.135, z0 + 0.002),
        0.002,
    );
    b.block(
        v3(-1.995, -0.74, FLOOR),
        v3(-1.945, 0.11, FLOOR + 0.003),
        0.0,
    );
    // Equipment cabinet behind the operator, with paper notices.
    b.set(Mat::Matte, 0x1c1d1f);
    b.block(v3(-2.44, 0.58, 1.09), v3(-2.14, 1.215, 2.73), 0.01);
    if b.detail > 0.6 {
        for (k, name) in ["notice", "fares", "instructions", "security"]
            .iter()
            .enumerate()
        {
            let at = v3(
                -2.443,
                0.76 + 0.29 * (k % 2) as f32,
                2.18 - 0.40 * (k / 2) as f32,
            );
            let s = sign_size(name);
            let fit = (0.25 / s.x).min(0.36 / s.y);
            sign(b, name, at, Vec3::NEG_X, s * fit);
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
            v3(-0.561, -0.25, 2.62),
            Vec3::NEG_X,
            &[(0.045, 0.0), (0.040, 0.018), (0.024, 0.034), (0.0, 0.040)],
            16,
        );
    }
}
