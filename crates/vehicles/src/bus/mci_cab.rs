//! Operator's cab of the MCI coaches, after photos of 3611.

use std::sync::LazyLock;

use glam::{Affine3A, Vec3};

use super::Detail;
use super::common::slab;
use super::mci_cabin::{CAB_FLOOR, LANDING};
use crate::build::{Builder, fillet};
use crate::cab::*;
use crate::fare::LABELS;
use crate::interior::{sign, sign_size};
use crate::model::{Level, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::Flat;
use crate::region::Region;
use crate::shield::ClearPanel;

pub const PLACE: Place = Place {
    seat: Vec3::new(-1.35, 0.65, 1.35),
    eye: 0.75,
    floor: CAB_FLOOR,
    side: 1.0,
};

/// Rear corner of the farebox's riders' side.
const BOX: Vec3 = Vec3::new(-0.800, -0.140, CAB_FLOOR + 0.03);

pub fn panels() -> Vec<Panel> {
    let small = |name, label, x, y, scale, red, needles| {
        gauge(name, label, (x, y), 0.030, scale, red, needles)
    };
    let mut center = vec![
        gauge(
            "speed",
            "MPH",
            (-0.075, 0.010),
            0.062,
            (85.0, 10.0, 5),
            [0.0; 2],
            &["needle.speed"],
        ),
        gauge(
            "tach",
            "RPM x100",
            (0.075, 0.010),
            0.062,
            (30.0, 5.0, 5),
            [21.0, 30.0],
            &["needle.tach"],
        ),
        small(
            "air",
            "PSI",
            -0.185,
            0.046,
            (150.0, 50.0, 5),
            [0.0, 65.0],
            &["needle.air.0", "needle.air.1"],
        ),
        small(
            "oil",
            "OIL PSI",
            -0.185,
            -0.030,
            (100.0, 25.0, 5),
            [0.0, 12.0],
            &["needle.oil"],
        ),
        small(
            "water",
            "WATER °F",
            0.185,
            0.046,
            (280.0, 70.0, 7),
            [230.0, 280.0],
            &["needle.water"],
        ),
        item(
            "fuel",
            "FUEL",
            0.185,
            -0.030,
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
        rocker("chime_reset", "CHIME/RESET", -0.030, -0.092, &["", "RESET"]),
        rocker("fast_idle", "FAST/IDLE", 0.030, -0.092, &["OFF", "ON"]),
    ];
    let tells = [
        ("turn.left", "LEFT", Mat::LampGreen),
        ("high_beams", "HIGH BEAM", Mat::LampBlue),
        ("stop_request", "STOP REQ", Mat::LampAmber),
        ("doors", "DOOR", Mat::LampRed),
        ("kneel", "KNEEL", Mat::LampAmber),
        ("ramp", "LIFT", Mat::LampAmber),
        ("parking_brake", "PARK BRAKE", Mat::LampRed),
        ("low_air", "LOW AIR", Mat::LampRed),
        ("abs", "ABS", Mat::LampAmber),
        ("check_engine", "CHECK ENG", Mat::LampAmber),
        ("stop_engine", "STOP ENG", Mat::LampRed),
        ("turn.right", "RIGHT", Mat::LampGreen),
    ];
    for (k, (name, label, mat)) in tells.into_iter().enumerate() {
        center.push(lamp(name, label, (k as f32 - 5.5) * 0.0355, 0.106, mat));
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
                knob("headlights", "HEADLIGHTS", -0.075, 0.055, &["OFF", "ON"]),
                knob("wipers", "WIPERS", 0.0, 0.055, &["OFF", "INT", "LO", "HI"]),
                knob("dimmer", "PANEL LIGHTS", 0.075, 0.055, &[]),
                rocker(
                    "interior_lights",
                    "CABIN/LIGHTS",
                    -0.075,
                    -0.025,
                    &["OFF", "ON"],
                ),
                rocker(
                    "reading_lights",
                    "READING/LIGHTS",
                    0.0,
                    -0.025,
                    &["OFF", "ON"],
                ),
                rocker(
                    "bay_lights",
                    "BAGGAGE/LIGHTS",
                    0.075,
                    -0.025,
                    &["OFF", "ON"],
                ),
                key("washer", "WASHER", -0.075, -0.092, 0x26282b, ""),
                rocker("operator_light", "", 0.0, -0.095, &["OFF", "CAB LT"]),
                rocker("mirror_heat", "", 0.075, -0.095, &["OFF", "MIR HT"]),
            ],
        },
        // Defroster knob above the digital climate control.
        Panel {
            center: v3(0.79, -0.315, 0.335),
            normal: v3(-1.0, 0.18, 0.30),
            size: v2(0.20, 0.25),
            items: vec![
                item(
                    "heater",
                    "DEFROST",
                    0.0,
                    0.060,
                    Kind::Knob {
                        radius: 0.024,
                        marks: &["OFF", "LO", "HI"],
                        color: 0x18191b,
                    },
                ),
                item(
                    "",
                    "CLIMATE CONTROL",
                    0.0,
                    -0.012,
                    Kind::Text { height: 0.006 },
                ),
                item("", "72°F", -0.052, -0.045, Kind::Text { height: 0.013 }),
                key("climate.up", "TEMP +", 0.012, -0.040, 0x3a3d42, ""),
                key("climate.auto", "AUTO", 0.044, -0.040, 0x3a3d42, ""),
                key("climate.fan", "FAN", 0.076, -0.040, 0x3a3d42, ""),
                key("climate.down", "TEMP -", 0.012, -0.086, 0x3a3d42, ""),
                key("climate.vent", "VENT", 0.044, -0.086, 0x3a3d42, ""),
                key("climate.off", "OFF", 0.076, -0.086, 0x3a3d42, ""),
            ],
        },
        // Side console, read with the front of the bus up.
        Panel {
            center: v3(0.30, 0.460, 0.120),
            normal: Vec3::Z,
            size: v2(0.20, 0.62),
            items: vec![
                key("gear.r", "TRANSMISSION", -0.040, 0.270, 0x26282b, "R"),
                key("gear.n", "", 0.0, 0.270, 0x26282b, "N"),
                key("gear.d", "", 0.040, 0.270, 0x26282b, "D"),
                knob(
                    "ignition",
                    "MASTER RUN",
                    -0.045,
                    0.200,
                    &["OFF", "DAY", "NIGHT"],
                ),
                key("start", "START", 0.048, 0.200, 0x2a8a44, ""),
                item("", "FRONT DOOR", 0.0, 0.140, Kind::Text { height: 0.006 }),
                rocker("kneel", "KNEEL", -0.060, 0.010, &["RAISE", "LOWER"]),
                rocker("hazards", "HAZARD", 0.0, 0.010, &["OFF", "ON"]),
                rocker("retarder", "RETARDER", 0.060, 0.010, &["OFF", "ON"]),
                guarded(
                    "door.1",
                    "LIFT DOOR",
                    -0.060,
                    -0.060,
                    0xd8a81e,
                    &["CLOSE", "OPEN"],
                ),
                guarded("ramp", "LIFT", 0.0, -0.060, 0xd8a81e, &["STOW", "DEPLOY"]),
                guarded(
                    "interlock",
                    "INTERLOCK",
                    0.060,
                    -0.060,
                    0xb82a26,
                    &["NORMAL", "BYPASS"],
                ),
                item(
                    "",
                    "PARKING BRAKE",
                    0.0,
                    -0.140,
                    Kind::Text { height: 0.006 },
                ),
                item(
                    "",
                    "PULL TO APPLY",
                    0.0,
                    -0.151,
                    Kind::Text { height: 0.0045 },
                ),
                knob("mirrors", "MIRRORS", -0.045, -0.265, &["L", "OFF", "R"]),
                guarded(
                    "stop_override",
                    "ENG STOP",
                    0.045,
                    -0.265,
                    0xb82a26,
                    &["", "OVRD"],
                ),
            ],
        },
    ]
}

pub static ART: LazyLock<Artwork> = LazyLock::new(|| draw_with(&panels(), &LABELS));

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
        c.housing(&format!("cab.housing.{k}"), p, 0.08);
    }
    if detail == Detail::Player {
        c.panels(&list, &ART);
    }
    c.case(
        "cab.console",
        Level::Near,
        v3(-0.03, 0.355, -0.45),
        v3(0.63, 0.575, 0.119),
        0.012,
        0x2b2d30,
    );
    c.door_lever("door.0", "Front door", v3(0.33, 0.46, 0.125), 2);
    c.parking_brake(v3(0.10, 0.46, 0.120), Vec3::Z);
    c.steering(v3(0.42, 0.0, 0.25), 0.235, 0.48, (Mat::Satin, 0x141517));
    c.stalk(v3(0.50, 0.03, 0.17), v3(0.45, 0.21, 0.22));
    c.pedals(
        v3(0.56, -0.05, 0.0),
        v3(0.56, -0.20, 0.0),
        &[("pa", "Public address", 0.60, 0.24)],
    );
    c.seat();
    c.terminal(v3(0.79, -0.37, 0.53), v3(0.86, -0.40, 0.38), 0x1c1d1f);
    c.handset(v3(0.62, 0.545, 0.36), 0.5);
    c.farebox(BOX, 0.0, &ART);
    c.validator(v3(-0.43, -0.395, 1.850), v3(-1.0, -0.10, 0.06), 1.66);
    let eye = PLACE.eye();
    let at = v3(-0.70, -0.12, 2.74);
    let look = (eye - at).normalize() + (v3(-8.0, 0.0, 2.2) - at).normalize();
    c.mirror("cabin", at, look.normalize(), v2(0.30, 0.17), 0.8);
    c.visor(
        "visor",
        "Sun visor",
        v3(-0.60, 0.62, 2.90),
        0.95,
        0.10,
        0.48,
        v3(-1.0, 0.0, -0.25),
    );
    c.fan(v3(0.98, 0.42, 0.62), None, 0.080);
    let door = Affine3A::from_translation(v3(-1.40, 0.080, BOX.z));
    let plate = v2(0.540, 0.713);
    let panel = ClearPanel {
        outline: &[
            (0.0, 0.600),
            (0.465, 0.600),
            (0.512, 0.609),
            (0.533, 0.630),
            (0.542, 0.670),
            (0.542, 1.440),
            (0.527, 1.505),
            (0.485, 1.545),
            (0.420, 1.560),
            (0.0, 1.640),
        ],
        plate,
        bar: true,
        latch: Affine3A::from_translation(v3(plate.x + 0.072, -0.012, 0.775)),
        foot: v3(0.670, 0.062, 0.7055),
    };
    c.clear_shield(door, panel);
    let (at, n) = header(0.70, 0.52);
    let at = at + n * 0.05;
    let look = (n + (eye - at).normalize()).normalize();
    c.fixed("cab.odk", Level::Cab, |b| {
        b.within(aim(at, look), |b| {
            b.set(Mat::Satin, 0xb9bbb9);
            b.block(v3(-0.09, -0.24, -0.10), v3(-0.012, 0.17, 0.10), 0.02);
            b.set(Mat::Satin, 0x1a1b1d);
            b.block(v3(-0.05, -0.095, -0.055), v3(-0.0012, 0.095, 0.055), 0.008);
            b.set(Mat::Satin, 0x7f9fc4);
            for k in 0..4 {
                for j in 0..3 {
                    let q = v3(0.0, 0.060 + 0.012 * j as f32, 0.030 - 0.018 * k as f32);
                    b.block(
                        q - v3(0.003, 0.0045, 0.006),
                        q + v3(0.002, 0.0045, 0.006),
                        0.001,
                    );
                }
            }
            // Silent alarm and recorder panel beside the controller.
            b.set(Mat::Matte, 0x141416);
            b.block(v3(-0.02, -0.205, -0.045), v3(-0.008, -0.125, 0.045), 0.002);
            b.set(Mat::Satin, 0x8f2420);
            b.block(v3(-0.010, -0.195, 0.015), v3(-0.006, -0.135, 0.035), 0.001);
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
    let (at, n) = header(0.0, 0.55);
    c.screen(
        "sign.interior",
        at + n * 0.0455,
        n,
        v2(0.78, 0.052),
        [120, 8],
        true,
    );
}

/// Panel above the windshield, which faces the cabin: a point at `y`, and
/// `up` from 0 to 1.
fn header(y: f32, up: f32) -> (Vec3, Vec3) {
    let (a, c) = (v3(-0.66, y, 2.95), v3(-0.82, y, 3.30));
    (a.lerp(c, up), (c - a).cross(Vec3::Y).normalize())
}

fn shell(b: &mut Builder) {
    b.set(Mat::Matte, 0x1e1f21);
    let z0 = CAB_FLOOR;
    // Dash in front of the operator.
    slab(
        b,
        &[
            (-0.30, z0),
            (-0.30, 1.625),
            (-0.45, 1.755),
            (-0.535, 1.755),
            (-0.55, 1.74),
            (-0.49, 1.52),
            (-0.37, 1.32),
            (-0.33, z0),
        ],
        0.10,
        1.225,
        0.012,
    );
    // Shelf over the stepwell.
    slab(
        b,
        &[
            (-0.28, 1.36),
            (-0.28, 1.662),
            (-0.49, 1.665),
            (-0.60, 1.55),
            (-0.60, 1.46),
            (-0.44, 1.36),
        ],
        -1.225,
        0.10,
        0.015,
    );
    // Casting beyond the keypad, which carries the latch.
    b.block(v3(-0.745, 0.122, 1.42), v3(-0.485, 0.235, 1.635), 0.012);
    // Cover over the back of the farebox, with a notice.
    b.set(Mat::Satin, 0x55585a);
    b.block(v3(-0.818, -0.150, LANDING), v3(-0.808, 0.125, 1.533), 0.003);
    // Upright that stops the barrier, with a red top.
    let x = -0.842;
    let mut upright = |points: &[(f32, f32)], color: u32| {
        b.set(Mat::Satin, color);
        let shape = |k: f32| Region::polygon(points.iter().map(|&(v, z)| v2(k * v, z)));
        let at = |n: Vec3| Flat::new(BOX.with_x(x), n, Vec3::Z);
        b.plate(&at(Vec3::Y), &shape(1.0), 0.003, 0.0006);
        b.plate(&at(Vec3::NEG_Y), &shape(-1.0), 0.003, 0.0006);
    };
    upright(
        &[
            (0.110, 0.131),
            (0.300, 0.131),
            (0.290, 0.400),
            (0.245, 0.610),
            (0.240, 0.648),
            (0.222, 0.648),
            (0.205, 0.600),
            (0.158, 0.450),
        ],
        0x1b1c1e,
    );
    upright(
        &[
            (0.222, 0.648),
            (0.240, 0.648),
            (0.240, 0.750),
            (0.222, 0.750),
        ],
        0xa8282a,
    );
    b.set(Mat::Floor, 0x5f6366);
    b.block(v3(-2.02, 0.10, z0 - 0.03), v3(-0.30, 1.235, z0), 0.0);
    // Header above the windshield.
    let q = |y: f32, up: f32| header(y, up).0;
    b.set(Mat::Satin, 0xb4b6b4);
    b.quad([q(1.19, 0.0), q(1.19, 1.0), q(-1.19, 1.0), q(-1.19, 0.0)]);
    b.quad([
        v3(-0.50, 1.19, 2.93),
        q(1.19, 0.0),
        q(-1.19, 0.0),
        v3(-0.50, -1.19, 2.93),
    ]);
    // Black box of the interior sign.
    let (at, n) = header(0.0, 0.55);
    b.set(Mat::Matte, 0x101113);
    b.within(aim(at, n), |b| {
        b.block(v3(-0.01, -0.44, -0.055), v3(0.045, 0.44, 0.055), 0.006);
    });
    if b.detail < 0.35 {
        return;
    }
    let (at, n) = header(0.0, 0.20);
    sign(b, "federal_law", at + n * 0.002, n, v2(0.62, 0.11));
    let (at, n) = header(-0.72, 0.5);
    sign(b, "video", at + n * 0.002, n, sign_size("video"));
    // Notice under the farebox.
    sign(
        b,
        "refrain",
        v3(-0.818, 0.040, 1.393),
        Vec3::NEG_X,
        v2(0.17, 0.25),
    );
    // Defroster slots.
    b.set(Mat::Matte, 0x08090a);
    for k in 0..6 {
        let y = -1.0 + 0.38 * k as f32;
        let z = if y > 0.10 { 1.66 } else { 1.664 };
        b.block(
            v3(-0.352, y - 0.13, z - 0.03),
            v3(-0.330, y + 0.13, z + 0.001),
            0.0,
        );
    }
    // Gray boxes on the dash, and the bent rail along the edge.
    b.set(Mat::Satin, 0x4c4f53);
    b.block(v3(-0.45, -0.725, 1.66), v3(-0.33, -0.555, 1.785), 0.012);
    b.set(Mat::Matte, 0x111214);
    b.block(v3(-0.44, -1.17, 1.66), v3(-0.33, -0.765, 1.770), 0.006);
    b.set(Mat::Steel, 0xcccccc);
    let arm = [
        v3(-0.450, -0.267, 1.665),
        v3(-0.446, -0.272, 1.965),
        v3(-0.592, -0.246, 1.930),
        v3(-0.505, -0.470, 1.710),
        v3(-0.490, -0.505, 1.735),
    ];
    b.tube(&fillet(&arm, 0.045, 6), 0.0190, 16);
    let bar = [
        v3(-0.545, -0.395, 1.570),
        v3(-0.530, -0.430, 1.640),
        v3(-0.530, -1.150, 1.640),
        v3(-0.545, -1.185, 1.570),
    ];
    b.tube(&fillet(&bar, 0.040, 6), 0.0165, 14);
    b.cylinder(
        v3(-0.490, -0.505, 1.640),
        v3(-0.490, -0.505, 1.775),
        0.0190,
        16,
    );
    b.block(v3(-0.548, -0.530, 1.622), v3(-0.470, -0.480, 1.658), 0.008);
    let foot = [(0.024, 0.0), (0.024, 0.060), (0.0195, 0.062)];
    b.lathe(arm[0], Vec3::Z, &foot, 18);
    b.block(v3(-0.500, -0.317, 1.664), v3(-0.400, -0.217, 1.669), 0.002);
    b.set(Mat::Chrome, 0xb4b4b4);
    for (x, y) in [(-0.485, -0.300), (-0.485, -0.234), (-0.415, -0.267)] {
        b.lathe(
            v3(x, y, 1.669),
            Vec3::Z,
            &[(0.008, 0.0), (0.006, 0.004), (0.0, 0.005)],
            12,
        );
    }
}
