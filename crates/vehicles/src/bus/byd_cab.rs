//! Operator's cab of the 16th Street FreeRide, on the right side.
//!
//! No photo of RTD's cab is known.  The dash follows a BYD demonstrator in New
//! York, and a right-hand drive BYD in Perth.

use std::sync::LazyLock;

use glam::Vec3;

use super::Detail;
use super::byd::FLOOR;
use super::byd_cabin::{PARTITION, TOP};
use super::common::slab;
use crate::build::{Builder, rim};
use crate::cab::*;
use crate::interior::{sign, sign_size, wheel_box};
use crate::model::{Level, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::region::Region;

pub const PLACE: Place = Place {
    seat: Vec3::new(-1.62, -0.60, 1.08),
    eye: 0.76,
    floor: 0.58,
    side: -1.0,
};

fn guarded(
    name: &'static str,
    label: &'static str,
    at: (f32, f32),
    color: u32,
    marks: &'static [&'static str],
) -> Item {
    item(
        name,
        label,
        at.0,
        at.1,
        Kind::Rocker {
            positions: 2,
            guard: Some(color),
            marks,
        },
    )
}

/// Panels from the center: the cluster's surround, the block at the window,
/// the block at the aisle, and the side console.
pub fn panels() -> Vec<Panel> {
    let mut center = vec![
        item(
            "",
            "MAX. BUS HEIGHT  11 FT - 4 IN",
            0.0,
            -0.098,
            Kind::Text { height: 0.009 },
        ),
        key("trip", "TRIP", -0.185, -0.100, 0x26282b, ""),
        key("menu", "MENU", 0.185, -0.100, 0x26282b, ""),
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
        ("turn.right", "RIGHT", Mat::LampGreen),
    ];
    for (k, (name, label, mat)) in tells.into_iter().enumerate() {
        center.push(lamp(name, label, (k as f32 - 4.5) * 0.0410, 0.106, mat));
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
                rocker("headlights", "LIGHTS", -0.080, 0.060, &["OFF", "ON"]),
                rocker(
                    "interior_lights",
                    "CABIN/LIGHTS",
                    -0.030,
                    0.060,
                    &["OFF", "ON"],
                ),
                rocker("operator_light", "CAB/LIGHT", 0.020, 0.060, &["OFF", "ON"]),
                key("start", "POWER", 0.080, 0.055, 0x2458b8, ""),
                rocker("mirror_heat", "MIRROR/HEAT", -0.080, -0.025, &["OFF", "ON"]),
                rocker("fast_idle", "HILL/HOLD", -0.030, -0.025, &["OFF", "ON"]),
                rocker("retarder", "REGEN/BRAKE", 0.020, -0.025, &["LO", "HI"]),
                knob("dimmer", "PANEL LIGHTS", 0.078, -0.030, &[]),
                knob("mirrors", "MIRRORS", -0.060, -0.092, &["L", "OFF", "R"]),
                knob(
                    "ignition",
                    "MASTER",
                    0.040,
                    -0.092,
                    &["OFF", "DAY", "NIGHT"],
                ),
            ],
        },
        Panel {
            center: v3(0.71, -0.365, 0.265),
            normal: v3(-1.0, 0.50, 0.50),
            size: v2(0.26, 0.25),
            items: vec![
                rocker("kneel", "KNEEL", -0.092, 0.060, &["RAISE", "LOWER"]),
                guarded(
                    "ramp",
                    "RAMP",
                    (-0.038, 0.060),
                    0xd8a81e,
                    &["STOW", "DEPLOY"],
                ),
                item(
                    "hazards",
                    "HAZARD",
                    0.018,
                    0.060,
                    Kind::Rocker {
                        positions: 2,
                        guard: Some(0xc42a26),
                        marks: &["OFF", "ON"],
                    },
                ),
                rocker("chime_reset", "CHIME/RESET", 0.080, 0.060, &["", "RESET"]),
                rocker("door_bell", "DOOR/BELL", -0.092, -0.025, &["OFF", "RING"]),
                knob("fan", "FAN", -0.030, -0.030, &["OFF", "1", "2", "3"]),
                knob("heater", "DEFROST", 0.032, -0.030, &["OFF", "LO", "HI"]),
                knob(
                    "climate",
                    "CLIMATE",
                    0.094,
                    -0.030,
                    &["OFF", "VENT", "AUTO"],
                ),
                guarded(
                    "interlock",
                    "INTERLOCK",
                    (-0.060, -0.098),
                    0xb82a26,
                    &["NORMAL", "BYPASS"],
                ),
                guarded(
                    "stop_override",
                    "POWER CUT",
                    (0.060, -0.098),
                    0xb82a26,
                    &["", "ON"],
                ),
            ],
        },
        // Side console, read with the front of the bus up.
        Panel {
            center: v3(0.30, 0.470, 0.120),
            normal: Vec3::Z,
            size: v2(0.20, 0.60),
            items: vec![
                key("gear.r", "SHIFT", -0.040, 0.255, 0x26282b, "R"),
                key("gear.n", "", 0.0, 0.255, 0x26282b, "N"),
                key("gear.d", "", 0.040, 0.255, 0x26282b, "D"),
                item("", "DOORS", 0.0, 0.200, Kind::Text { height: 0.007 }),
                item(
                    "",
                    "1 + REAR    1    CLOSED    REAR",
                    0.0,
                    0.188,
                    Kind::Text { height: 0.0042 },
                ),
                item(
                    "",
                    "PARKING BRAKE",
                    0.0,
                    -0.100,
                    Kind::Text { height: 0.006 },
                ),
                item(
                    "",
                    "PULL TO APPLY",
                    0.0,
                    -0.111,
                    Kind::Text { height: 0.0045 },
                ),
            ],
        },
    ]
}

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
        c.housing(&format!("cab.housing.{k}"), p, 0.09);
    }
    if detail == Detail::Player {
        c.panels(&list, &ART);
    }
    let center = &list[0];
    let n = center.normal.normalize();
    let up = n.cross(Vec3::NEG_Y).normalize();
    let up = if up.z < 0.0 { -up } else { up };
    let at = PLACE.at(center.center.x, 0.0, center.center.z) + up * 0.008 + n * 0.003;
    c.screen("cluster", at, n, v2(0.432, 0.162), [800, 300], false);
    c.case(
        "cab.console",
        Level::Near,
        v3(-0.03, 0.365, -0.50),
        v3(0.62, 0.58, 0.119),
        0.012,
        0x3a3c40,
    );
    c.door_lever("doors", "Door controller", v3(0.38, 0.47, 0.125), 4);
    c.parking_brake(v3(0.14, 0.47, 0.120), Vec3::Z);
    c.steering(v3(0.42, 0.0, 0.25), 0.225, 0.50, (Mat::Satin, 0x141517));
    c.stalk(v3(0.50, 0.03, 0.17), v3(0.45, 0.21, 0.22));
    c.pedals(
        v3(0.56, -0.05, 0.0),
        v3(0.56, -0.20, 0.0),
        &[("pa", "Public address", 0.60, 0.24)],
    );
    c.seat();
    c.terminal(v3(0.62, -0.56, 0.54), v3(0.86, -0.50, 0.32), 0xa9acad);
    c.handset(v3(0.62, 0.545, 0.36), 0.5);
    let eye = PLACE.eye();
    let at = v3(-0.86, -0.12, 2.28);
    let look = (eye - at).normalize() + (v3(-8.0, 0.0, 1.4) - at).normalize();
    c.mirror("cabin", at, look.normalize(), v2(0.34, 0.17), 0.8);
    c.visor(
        "visor",
        "Sun visor",
        v3(-0.74, -0.62, 2.40),
        0.92,
        0.10,
        0.40,
        Vec3::NEG_X,
    );
    c.fan(v3(1.02, 0.36, 0.58), None, 0.080);
    // Camera screen over the block at the aisle.
    let at = PLACE.at(0.80, -0.36, 0.475);
    let look = (eye - at).normalize();
    c.fixed("cab.camera", Level::Near, |b| {
        b.within(aim(at, look), |b| {
            b.set(Mat::Matte, 0x1b1c1e);
            b.block(v3(-0.035, -0.115, -0.070), v3(-0.001, 0.115, 0.070), 0.010);
        });
    });
    c.screen(
        "camera",
        at + look * 0.0005,
        look,
        v2(0.200, 0.120),
        [640, 384],
        false,
    );
    let at = v3(-0.80, -0.98, 2.44);
    let look = (eye - at).normalize();
    c.fixed("cab.odk", Level::Cab, |b| {
        b.within(aim(at, look), |b| {
            b.set(Mat::Satin, 0x1a1b1d);
            b.block(v3(-0.05, -0.095, -0.055), v3(-0.0012, 0.095, 0.055), 0.008);
        });
    });
    c.screen(
        "sign.controller",
        at + look * 0.0005,
        look,
        v2(0.0954, 0.0541),
        [480, 272],
        false,
    );
    c.screen(
        "sign.interior",
        v3(-PARTITION - 0.0725, -0.06, 2.415),
        Vec3::NEG_X,
        v2(0.78, 0.052),
        [120, 8],
        true,
    );
}

fn shell(b: &mut Builder) {
    let z0 = PLACE.floor;
    b.set(Mat::Matte, 0x4a4c50);
    // Dash ahead of the operator, and a lower shelf toward the street.
    slab(
        b,
        &[
            (-0.46, z0),
            (-0.46, 1.30),
            (-0.72, 1.485),
            (-0.805, 1.485),
            (-0.82, 1.47),
            (-0.76, 1.25),
            (-0.64, 1.05),
            (-0.56, z0),
        ],
        -1.205,
        -0.02,
        0.012,
    );
    slab(
        b,
        &[
            (-0.46, FLOOR),
            (-0.46, 1.24),
            (-0.78, 1.20),
            (-0.84, 1.12),
            (-0.80, FLOOR),
        ],
        -0.02,
        1.205,
        0.015,
    );
    // Cowl over the cluster.
    b.set(Mat::Matte, 0x2b2c2f);
    b.block(v3(-0.92, -0.85, 1.475), v3(-0.60, -0.35, 1.497), 0.010);
    b.set(Mat::Floor, 0x6a6e70);
    b.block(v3(-1.70, -1.235, FLOOR - 0.01), v3(-0.45, -0.10, z0), 0.0);
    b.block(v3(-2.30, -0.60, FLOOR - 0.01), v3(-1.70, -0.10, z0), 0.0);
    b.set(Mat::Matte, 0xe0b020);
    b.block(
        v3(-2.30, -0.125, z0 - 0.035),
        v3(-0.85, -0.092, z0 + 0.002),
        0.002,
    );
    // Covers over the front wheels, and the equipment cabinet.
    wheel_box(b, 1.0, [1.68, 2.92], [FLOOR, 1.12], 1.24, 0.66, 0x2a2b2e);
    wheel_box(b, -1.0, [1.70, 2.92], [FLOOR, 1.05], 1.24, 0.66, 0x2a2b2e);
    b.set(Mat::Matte, 0x1c1d1f);
    b.block(v3(-3.145, 0.62, 1.12), v3(-2.62, 1.215, 2.42), 0.01);
    b.set(Mat::Satin, 0x3a3c3f);
    // Ceiling and header above the windshield.
    let (x0, x1) = (-PARTITION, -0.98);
    b.quad([
        v3(x0, 1.21, TOP),
        v3(x1, 1.21, TOP),
        v3(x1, -1.21, TOP),
        v3(x0, -1.21, TOP),
    ]);
    b.set(Mat::Matte, 0x202124);
    b.block(v3(-0.98, -1.18, 2.50), v3(-0.62, 1.18, TOP + 0.02), 0.015);
    if b.detail < 0.35 {
        return;
    }
    b.set(Mat::Matte, 0x08090a);
    for k in 0..6 {
        let y = -1.0 + 0.40 * k as f32;
        let z = if y < -0.02 { 1.345 } else { 1.232 };
        b.block(
            v3(-0.535, y - 0.14, z - 0.03),
            v3(-0.510, y + 0.14, z + 0.002),
            0.0,
        );
    }
    let at = v3(-2.615, 0.92, 1.95);
    sign(b, "instructions", at, Vec3::X, sign_size("instructions"));
    // Handle at the partition's door.
    b.set(Mat::Steel, 0xd0cec8);
    let f = crate::patch::Flat::new(v3(-PARTITION + 0.022, 0.0, 0.0), Vec3::Y, Vec3::Z);
    b.sheet(
        &f,
        &Region::rounded(v2(-0.475, 1.24), v2(-0.435, 1.36), 0.008, 2),
        0.0,
        rim(0.002, 0.006),
    );
}
