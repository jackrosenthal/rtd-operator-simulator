//! Operator's place of the cutaways.
//!
//! No photo of RTD's cab is known.  The dash follows the shape of Ford's
//! E-series, with a transit builder's switch panel over the engine cover.

use std::sync::LazyLock;

use glam::{Affine3A, Quat, Vec3};

use super::Detail;
use super::common::slab;
use super::cutaway::{CAP, FLOOR};
use super::cutaway_cabin::DRIVER;
use crate::build::{Builder, fillet};
use crate::cab::*;
use crate::model::{Level, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;

pub const PLACE: Place = Place {
    seat: Vec3::new(-1.90, 0.46, 0.98),
    eye: 0.74,
    floor: 0.60,
    side: 1.0,
};

pub fn panels() -> Vec<Panel> {
    let small = |name, label, x, y, scale, red, needles| {
        gauge(name, label, (x, y), 0.028, scale, red, needles)
    };
    let mut cluster = vec![
        gauge(
            "tach",
            "RPM x100",
            (-0.075, 0.0),
            0.055,
            (60.0, 10.0, 5),
            [50.0, 60.0],
            &["needle.tach"],
        ),
        gauge(
            "speed",
            "MPH",
            (0.060, 0.0),
            0.062,
            (100.0, 20.0, 4),
            [0.0; 2],
            &["needle.speed"],
        ),
        small(
            "oil",
            "OIL",
            -0.172,
            0.034,
            (100.0, 25.0, 5),
            [0.0, 12.0],
            &["needle.oil"],
        ),
        small(
            "water",
            "TEMP °F",
            -0.172,
            -0.036,
            (280.0, 70.0, 7),
            [230.0, 280.0],
            &["needle.water"],
        ),
        item(
            "fuel",
            "FUEL",
            0.168,
            0.0,
            Kind::Gauge {
                radius: 0.030,
                max: 1.0,
                step: 0.25,
                ticks: 2,
                red: [0.0, 0.12],
                needles: &["needle.fuel"],
                ends: Some(["E", "F"]),
            },
        ),
    ];
    let tells = [
        ("turn.left", "LEFT", Mat::LampGreen),
        ("high_beams", "HIGH BEAM", Mat::LampBlue),
        ("doors", "DOOR", Mat::LampRed),
        ("ramp", "LIFT", Mat::LampAmber),
        ("parking_brake", "BRAKE", Mat::LampRed),
        ("abs", "ABS", Mat::LampAmber),
        ("check_engine", "CHECK ENG", Mat::LampAmber),
        ("turn.right", "RIGHT", Mat::LampGreen),
    ];
    for (k, (name, label, mat)) in tells.into_iter().enumerate() {
        cluster.push(lamp(name, label, (k as f32 - 3.5) * 0.0480, 0.086, mat));
    }
    let guarded = |name, label, x, y, color, marks| {
        item(
            name,
            label,
            x,
            y,
            Kind::Rocker {
                positions: 2,
                guard: Some(color),
                marks,
            },
        )
    };
    vec![
        Panel {
            center: v3(0.485, 0.0, 0.335),
            normal: v3(-1.0, 0.0, 0.42),
            size: v2(0.43, 0.205),
            items: cluster,
        },
        // Radio and climate controls in the middle of the dash.
        Panel {
            center: v3(0.545, -0.40, 0.270),
            normal: v3(-1.0, 0.25, 0.25),
            size: v2(0.25, 0.27),
            items: vec![
                item("", "88.5 FM", 0.0, 0.088, Kind::Text { height: 0.016 }),
                key("radio.power", "PWR", -0.085, 0.045, 0x26282b, ""),
                key("radio.seek", "SEEK", -0.030, 0.045, 0x26282b, ""),
                key("radio.pa", "PA", 0.030, 0.045, 0x26282b, ""),
                key("radio.volume", "VOL", 0.085, 0.045, 0x26282b, ""),
                knob("heater", "TEMP", -0.075, -0.030, &["COOL", "", "WARM"]),
                knob("fan", "FAN", 0.0, -0.030, &["OFF", "1", "2", "3"]),
                knob(
                    "climate",
                    "MODE",
                    0.075,
                    -0.030,
                    &["VENT", "FLOOR", "DEFROST"],
                ),
                rocker("mirror_heat", "MIRROR/HEAT", -0.060, -0.098, &["OFF", "ON"]),
                rocker("fast_idle", "FAST/IDLE", 0.0, -0.098, &["OFF", "ON"]),
                rocker("hazards", "HAZARD", 0.060, -0.098, &["OFF", "ON"]),
            ],
        },
        // Lamps and ignition, left of the wheel.
        Panel {
            center: v3(0.530, 0.30, 0.285),
            normal: v3(-1.0, -0.30, 0.30),
            size: v2(0.12, 0.21),
            items: vec![
                knob("headlights", "LIGHTS", -0.028, 0.058, &["OFF", "ON"]),
                knob("dimmer", "DIM", 0.032, 0.058, &[]),
                knob("wipers", "WIPERS", 0.0, -0.005, &["OFF", "INT", "LO", "HI"]),
                key("washer", "WASH", -0.028, -0.062, 0x26282b, ""),
                key("start", "START", 0.030, -0.062, 0x2a8a44, ""),
            ],
        },
        // The body builder's switches, on the engine cover.
        Panel {
            center: v3(0.34, -0.40, 0.215),
            normal: v3(-0.35, 0.10, 1.0),
            size: v2(0.23, 0.30),
            items: vec![
                key("gear.r", "GEAR", -0.040, 0.112, 0x26282b, "R"),
                key("gear.n", "", 0.0, 0.112, 0x26282b, "N"),
                key("gear.d", "", 0.040, 0.112, 0x26282b, "D"),
                rocker("door.0", "ENTRY/DOOR", -0.075, 0.035, &["CLOSE", "OPEN"]),
                rocker(
                    "interior_lights",
                    "CABIN/LIGHTS",
                    -0.025,
                    0.035,
                    &["OFF", "ON"],
                ),
                rocker("step_lights", "STEP/LIGHTS", 0.025, 0.035, &["OFF", "ON"]),
                rocker("operator_light", "CAB/LIGHT", 0.075, 0.035, &["OFF", "ON"]),
                guarded(
                    "door.1",
                    "LIFT DOOR",
                    -0.060,
                    -0.045,
                    0xd8a81e,
                    &["CLOSE", "OPEN"],
                ),
                guarded("ramp", "LIFT", 0.0, -0.045, 0xd8a81e, &["STOW", "DEPLOY"]),
                guarded(
                    "interlock",
                    "INTERLOCK",
                    0.060,
                    -0.045,
                    0xb82a26,
                    &["NORMAL", "BYPASS"],
                ),
                item(
                    "",
                    "LIFT OPERATES IN PARK WITH BRAKE SET",
                    0.0,
                    -0.112,
                    Kind::Text { height: 0.0048 },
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
    for (k, p) in list.iter().enumerate() {
        c.housing(&format!("cab.housing.{k}"), p, 0.06);
    }
    if detail == Detail::Player {
        c.panels(&list, &ART);
    }
    c.steering(v3(0.36, 0.0, 0.225), 0.195, 0.62, (Mat::Satin, 0x141517));
    c.stalk(v3(0.45, 0.03, 0.17), v3(0.40, 0.19, 0.22));
    c.parking_brake(v3(0.50, 0.30, 0.05), v3(-1.0, 0.0, 0.3));
    c.pedals(v3(0.62, -0.04, 0.0), v3(0.62, -0.19, 0.0), &[]);
    c.seat();
    c.terminal(v3(0.46, -0.30, 0.46), v3(0.62, -0.34, 0.37), 0xa9acad);
    c.handset(v3(0.50, -0.56, 0.18), 0.5);
    let eye = PLACE.eye();
    let at = v3(-1.52, -0.02, 1.93);
    let look = (eye - at).normalize() + (v3(-8.0, 0.0, 1.5) - at).normalize();
    c.mirror("cabin", at, look.normalize(), v2(0.28, 0.13), 0.8);
    c.visor(
        "visor",
        "Sun visor",
        v3(-1.66, 0.46, CAP - 0.045),
        0.50,
        0.03,
        0.16,
        v3(-1.0, 0.0, -0.25),
    );
}

fn shell(b: &mut Builder) {
    let z0 = PLACE.floor;
    // Dash, from the cowl to the knees.
    b.set(Mat::Matte, 0x7a7d7e);
    slab(
        b,
        &[
            (-0.92, z0),
            (-0.92, 1.415),
            (-1.12, 1.425),
            (-1.285, 1.415),
            (-1.315, 1.395),
            (-1.285, 1.20),
            (-1.20, 1.06),
            (-1.08, 1.00),
            (-1.04, z0),
        ],
        -0.90,
        0.90,
        0.018,
    );
    // Hood over the gauges.
    b.set(Mat::Matte, 0x2d2f31);
    slab(
        b,
        &[
            (-1.16, 1.385),
            (-1.16, 1.435),
            (-1.25, 1.450),
            (-1.33, 1.440),
            (-1.368, 1.418),
            (-1.360, 1.406),
        ],
        0.21,
        0.71,
        0.012,
    );
    // Engine cover between the seats.
    b.set(Mat::Matte, 0x5d6062);
    slab(
        b,
        &[
            (-1.02, z0),
            (-1.02, 1.12),
            (-1.42, 1.12),
            (-1.72, 1.05),
            (-1.86, 0.94),
            (-1.92, z0),
        ],
        -0.20,
        0.20,
        0.04,
    );
    // Carpet, and the wall up to the cabin's floor.
    b.set(Mat::Floor, 0x44474a);
    b.block(v3(-DRIVER, -0.02, z0 - 0.03), v3(-0.95, 0.93, z0), 0.0);
    b.block(v3(-1.80, -0.93, z0 - 0.03), v3(-0.95, 0.0, z0), 0.0);
    b.block(v3(-DRIVER, 0.80, z0 - 0.03), v3(-2.24, 1.17, z0), 0.0);
    b.set(Mat::Panel, 0xa9abaa);
    b.block(v3(-DRIVER - 0.02, -0.01, z0), v3(-DRIVER, 1.18, FLOOR), 0.0);
    b.block(v3(-DRIVER, -0.02, z0), v3(-1.80, 0.0, FLOOR), 0.0);
    // Platform beside the engine cover, in front of the filler window.
    b.set(Mat::Matte, 0x5d6062);
    b.block(v3(-1.80, -1.10, z0), v3(-1.45, -0.20, FLOOR - 0.002), 0.01);
    if b.detail < 0.35 {
        return;
    }
    // Vents.
    b.set(Mat::Matte, 0x0b0c0d);
    for y in [-0.70, -0.12, 0.80] {
        b.block(
            v3(-1.318, y - 0.055, 1.30),
            v3(-1.29, y + 0.055, 1.37),
            0.006,
        );
        b.set(Mat::Satin, 0x2b2d30);
        for k in 0..4 {
            let z = 1.312 + 0.015 * k as f32;
            b.block(
                v3(-1.323, y - 0.050, z),
                v3(-1.312, y + 0.050, z + 0.004),
                0.0,
            );
        }
        b.set(Mat::Matte, 0x0b0c0d);
    }
    // Glove box, and the defroster along the glass.
    b.block(v3(-1.02, -0.80, 1.425), v3(-0.99, 0.80, 1.4275), 0.0);
    b.set(Mat::Matte, 0x74777a);
    b.within(
        Affine3A::from_rotation_translation(Quat::from_rotation_y(-0.15), v3(-1.300, -0.66, 1.20)),
        |b| b.block(v3(-0.012, -0.19, -0.06), v3(0.02, 0.19, 0.06), 0.012),
    );
    // Column shifter.
    let root = PLACE.at(0.47, -0.03, 0.16);
    b.set(Mat::Satin, 0x1b1c1e);
    b.tube(
        &fillet(
            &[
                root,
                root + v3(-0.03, -0.10, 0.03),
                root + v3(-0.09, -0.20, 0.07),
            ],
            0.03,
            4,
        ),
        0.008,
        10,
    );
    b.lathe(
        root + v3(-0.08, -0.185, 0.063),
        v3(-0.45, -0.75, 0.30).normalize(),
        &[
            (0.0, 0.0),
            (0.012, 0.0),
            (0.014, 0.03),
            (0.010, 0.045),
            (0.0, 0.048),
        ],
        14,
    );
    // Clipboard on the dash.
    b.set(Mat::Satin, 0x7a5836);
    b.block(v3(-1.12, -0.12, 1.41), v3(-1.02, 0.02, 1.436), 0.004);
}
