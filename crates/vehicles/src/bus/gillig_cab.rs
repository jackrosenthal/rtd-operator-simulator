//! Operator's cab of the Gillig Low Floor.

use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::LazyLock;

use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};

use super::Detail;
use super::common::{ease, slab};
use super::gillig::FLOOR;
use crate::build::{Builder, fillet, rim};
use crate::cab::*;
use crate::fare::{LABELS, dark_box};
use crate::interior::{floor, sign, sign_size};
use crate::model::{Level, Tag, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::Flat;
use crate::region::Region;
use crate::shield::{Catch, ClearPanel};

pub const PLACE: Place = Place {
    seat: Vec3::new(-1.06, 0.765, 1.20),
    eye: 0.75,
    floor: 0.79,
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
            center: v3(0.76, 0.0, 0.160),
            normal: v3(-0.62, 0.0, 0.78),
            size: v2(0.45, 0.25),
            items: center,
        },
        Panel {
            center: v3(0.71, 0.315, 0.160),
            normal: v3(-0.62, -0.25, 0.78),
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
            center: v3(0.72, -0.320, 0.160),
            normal: v3(-0.62, 0.25, 0.78),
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
            center: v3(0.30, 0.338, 0.150),
            normal: Vec3::Z,
            size: v2(0.19, 0.58),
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

fn labels() -> Vec<(&'static str, f32)> {
    let mut all = LABELS.to_vec();
    all.extend(
        [
            "timetable.15",
            "timetable.37",
            "timetable.12",
            "vehicle_number",
        ]
        .map(|n| (n, 1100.0)),
    );
    all
}

pub static ART: LazyLock<Artwork> = LazyLock::new(|| draw_with(&panels(), &labels()));
pub static FLYER_ART: LazyLock<Artwork> = LazyLock::new(|| draw_with(&flyer_panels(), &labels()));

pub fn build(m: &mut VehicleModel, detail: Detail, flyer: bool, id: &str) {
    m.eye = PLACE.eye();
    let mut c = Cab {
        m,
        place: PLACE,
        detail,
    };
    // Where the pillar meets the top of the windshield.
    let head = if flyer || id.starts_with("proterra") {
        -0.36
    } else {
        -0.295
    };
    let (list, art) = if flyer {
        (flyer_panels(), &FLYER_ART)
    } else {
        (panels(), &ART)
    };
    c.fixed("cab.shell", Level::Near, |b| shell(b, head, flyer, art));
    for (k, p) in list[..3].iter().enumerate() {
        c.housing(&format!("cab.housing.{k}"), p, 0.10);
    }
    if detail == Detail::Player {
        c.panels(&list, art);
    }
    c.case(
        "cab.console",
        Level::Near,
        v3(-0.01, 0.241, -0.41),
        v3(0.62, 0.435, 0.149),
        0.012,
        0x2b2d30,
    );
    c.case(
        "cab.console.rear",
        Level::Near,
        v3(-0.12, 0.285, -0.41),
        v3(0.0, 0.435, 0.10),
        0.02,
        0x2b2d30,
    );
    c.door_lever("doors", "Door controller", v3(0.33, 0.328, 0.155), 4);
    c.parking_brake(v3(0.11, 0.338, 0.150), Vec3::Z);
    c.steering(v3(0.505, 0.0, 0.275), 0.240, 0.30, (Mat::Steel, 0x8f8f8f));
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
    c.terminal(v3(0.68, -0.385, 0.40), v3(0.84, -0.385, 0.20), 0xa9acad);
    c.handset(v3(if flyer { 0.705 } else { 0.733 }, 0.358, 0.42), 0.0);
    c.farebox(BOX, 0.0, art);
    let beside = v3(-0.305, VALIDATOR.y - 0.167, LEDGE.y + 0.010);
    c.printer(beside, Vec3::NEG_X, art);
    c.validator(VALIDATOR, v3(-1.0, -0.06, 0.06), LEDGE.y);
    c.fixed("cab.rail", Level::Near, rail);
    c.fixed("cab.ledge", Level::Near, |b| {
        ledge(b);
        let y = VALIDATOR.y - 0.245;
        dark_box(b, v3(-0.350, y - 0.420, 1.222), v3(-0.225, y, 1.390));
        bag(b);
        if id.contains("6500") {
            // Cover over the back of the farebox, seen on 6525.
            b.set(Mat::Satin, 0x8b8e8e);
            let at = BOX + v3(-0.010, 0.115, 0.0);
            b.block(at + v3(-0.004, -0.12, 0.0), at + v3(0.0, 0.15, 0.60), 0.001);
            if b.detail > 0.6 {
                let at = at + v3(-0.0042, 0.03, 0.455);
                sign(b, "refrain", at, Vec3::NEG_X, v2(0.17, 0.25));
            }
        }
    });
    let eye = PLACE.eye();
    for (name, at, size) in [
        ("cabin", v3(-0.47, 0.17, 2.27), v2(0.34, 0.20)),
        ("rear_door", v3(-0.47, -0.26, 2.26), v2(0.20, 0.20)),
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
    let fan = BOX + v3(0.285, -0.154, 0.805) - PLACE.seat;
    c.fan(fan, Some(v3(-0.25, -0.12, 1.0)), 0.118);
    // Photos show the older clear panel on 6525, and the sliding glass on the
    // 6000s and the 6600s.
    let old = id.contains("6500");
    let door = door_frame(if old { 11.9 } else { 16.0 });
    let post = door.inverse().transform_point3(POST.with_z(BOX.z));
    if old {
        let outline = [
            (0.0, 0.640),
            (0.770, 0.620),
            (0.810, 0.660),
            (0.810, 0.960),
            (0.240, 1.880),
            (0.0, 1.880),
        ];
        let plate = v2(0.808, 0.800);
        // The pin crosses the plate, and the bracket clamps the rail's upright.
        let turn = Affine3A::from_rotation_z(FRAC_PI_2);
        let panel = ClearPanel {
            outline: &outline,
            plate,
            bar: false,
            latch: Affine3A::from_translation(v3(plate.x - 0.014, 0.070, plate.y)) * turn,
            foot: post.with_z(0.740),
        };
        c.clear_shield(door, panel);
    } else {
        let catch = Catch {
            post: post.truncate(),
            radius: POST.z,
        };
        c.sliding_shield(door, 2.735 - BOX.z, catch);
    }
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
    c.m.tags.push(Tag {
        node: 0,
        at: rack().transform_point3(v3(0.0, NUMBER, 0.0036)),
        normal: rack().transform_vector3(Vec3::Z),
        height: 0.026,
        white: true,
    });
    c.screen(
        "sign.interior",
        v3(BULKHEAD - 0.0615, -0.12, 2.60),
        Vec3::NEG_X,
        v2(0.78, 0.052),
        [120, 8],
        true,
    );
}

/// Rear corner of the farebox's riders' side, on the platform in front of
/// the operator's floor.  Positions near the farebox were measured from this
/// corner, in photos of 6095.
const BOX: Vec3 = Vec3::new(-0.66, 0.08, 0.535);

/// Top of the platform that carries the farebox, one step above the aisle.
const STEP: f32 = 0.505;

/// Edge of the operator's floor along the aisle.
const RISER: f32 = 0.455;

/// Upright that the barrier's latch meets.
const POST: Vec3 = Vec3::new(-0.729, 0.249, 0.016);

/// Frame of the closed barrier: hinged behind the operator, and turned toward
/// the aisle at the front by `turn` degrees.
fn door_frame(turn: f32) -> Affine3A {
    Affine3A::from_rotation_translation(
        Quat::from_rotation_z(-turn.to_radians()),
        BOX + v3(-0.885, 0.311, 0.0),
    )
}

/// Column behind the barrier's hinge, with its radius.
const COLUMN: Vec3 = Vec3::new(-1.69, 0.52, 0.085);

/// Top of the low wall below the column.
const LOW: f32 = 1.262;

/// Frame of the timetables on the column, which face the door: x to the
/// right, y up, and z out of the face.
fn rack() -> Affine3A {
    let out = v3(0.42, -0.908, 0.0).normalize();
    let at = COLUMN.with_z(0.0) + out * (COLUMN.z + 0.002);
    Flat::new(at, Vec3::Z.cross(out), Vec3::Z).0
}

/// Height of the plate with the bus's number, between the timetables.
const NUMBER: f32 = 1.838;

fn timetables(b: &mut Builder, art: &Artwork) {
    let face = Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y);
    b.set(Mat::Satin, 0x74777d);
    b.block(v3(-0.052, 1.36, -0.020), v3(0.052, 2.06, 0.0), 0.004);
    for (z, name, lift, lean) in [
        (1.952, "timetable.15", -0.026, 0.14),
        (1.706, "timetable.37", -0.004, 0.0),
        (1.469, "timetable.12", -0.006, 0.0),
    ] {
        b.set(Mat::Matte, 0x0a0a0b);
        let hole = Region::rounded(v2(-0.043, z - 0.052), v2(0.043, z + 0.052), 0.010, 4);
        b.sheet(&face, &hole, 0.0006, rim(0.0, 0.0));
        let size = sign_size(name);
        let at = v3(-size.x * 0.5, z - size.y * 0.5 + lift, 0.0025);
        let up = v3(0.0, f32::cos(lean), f32::sin(lean));
        art.label(b, name, &Flat::new(at, Vec3::X, up), size);
    }
    b.set(Mat::Matte, 0x1b1c1e);
    b.block(
        v3(-0.050, NUMBER - 0.036, 0.0),
        v3(0.050, NUMBER + 0.036, 0.003),
        0.001,
    );
    // Box for cards, with a lid.
    b.set(Mat::Satin, 0xc9cbcc);
    b.block(v3(-0.038, 1.562, 0.0), v3(0.038, 1.642, 0.022), 0.002);
    b.block(v3(-0.042, 1.640, 0.0), v3(0.042, 1.655, 0.027), 0.002);
    let size = sign_size("vehicle_number");
    let at = v3(-size.x * 0.5, 1.578, 0.0224);
    art.label(b, "vehicle_number", &Flat::new(at, Vec3::X, Vec3::Y), size);
}

/// Center of the bulkhead over the aisle.
const BULKHEAD: f32 = -1.86;

/// Top of the ledge below the windshield, and the depth of the edge toward the
/// riders.
const LEDGE: Vec2 = Vec2::new(-0.360, 1.196);

/// Center of the validator's face, over the ledge.
const VALIDATOR: Vec3 = Vec3::new(-0.325, -0.360, 1.480);

/// Rail around the farebox, from the platform to the grab rail on the ledge.
fn rail(b: &mut Builder) {
    b.set(Mat::Steel, 0xc6c6c6);
    let r = POST.z;
    let hand = LEDGE + v2(-0.090, 0.0);
    let drop = VALIDATOR.y + 0.075;
    let path = [
        v3(POST.x, POST.y, STEP),
        v3(-0.731, 0.232, 1.450),
        v3(-0.701, -0.053, 1.429),
        v3(hand.x, drop, 1.432),
        v3(hand.x, drop, hand.y),
    ];
    b.tube(&fillet(&path, 0.050, 8), r, 20);
    let hoop = [
        v3(-0.738, 0.343, STEP),
        v3(-0.738, 0.343, 1.085),
        v3(POST.x, POST.y, 1.085),
    ];
    b.tube(&fillet(&hoop, 0.045, 6), 0.0125, 14);
    let foot = [(0.034, 0.0), (0.033, 0.006), (0.020, 0.009), (0.018, 0.026)];
    b.lathe(path[0], Vec3::Z, &foot, 20);
    b.lathe(hoop[0], Vec3::Z, &foot, 20);
    // Grab rail in front of the validator and the printer, on two plates.
    let ends = [VALIDATOR.y + 0.205, VALIDATOR.y - 0.265];
    let low = LEDGE.y - 0.062;
    let grab = [
        v3(LEDGE.x, ends[0], low),
        v3(hand.x, ends[0], low),
        v3(hand.x, ends[0] - 0.050, hand.y),
        v3(hand.x, ends[1] + 0.050, hand.y),
        v3(hand.x, ends[1], low),
        v3(LEDGE.x, ends[1], low),
    ];
    b.tube(&fillet(&grab, 0.040, 6), 0.0155, 18);
    for y in ends {
        b.set(Mat::Steel, 0xb0b0ae);
        b.block(
            v3(LEDGE.x - 0.004, y - 0.060, low - 0.028),
            v3(LEDGE.x, y + 0.060, low + 0.028),
            0.001,
        );
        b.set(Mat::Chrome, 0x9a9a9a);
        for side in [-0.036, 0.036] {
            let head = [(0.008, 0.0), (0.007, 0.004), (0.0, 0.005)];
            b.lathe(v3(LEDGE.x - 0.004, y + side, low), Vec3::NEG_X, &head, 12);
        }
    }
    // Clamp that joins the two.
    b.set(Mat::Satin, 0x7d8184);
    b.block(
        v3(hand.x - 0.022, drop - 0.021, hand.y - 0.022),
        v3(hand.x + 0.022, drop + 0.021, hand.y + 0.085),
        0.008,
    );
}

/// Trash bag that hangs by both handles from hooks below the grab rail.
fn bag(b: &mut Builder) {
    b.set(Mat::Satin, 0xe6e7e6);
    let sides = if b.detail > 0.6 { 56 } else { 20 };
    let rows = if b.detail > 0.6 { 18 } else { 6 };
    let x = LEDGE.x - 0.045;
    let mut sack = |y: f32, half: [f32; 2], deep: f32, top: f32, tall: f32| {
        let grid: Vec<Vec<Vec3>> = (0..=rows)
            .map(|i| {
                let t = i as f32 / rows as f32;
                let wide = half[0] + (half[1] - half[0]) * ease(t, 0.0, 0.6);
                let full = deep * (0.35 + 0.65 * ease(t, 0.0, 0.5) - 0.8 * ease(t, 0.8, 1.0));
                (0..=sides)
                    .map(|k| {
                        let a = k as f32 / sides as f32 * TAU;
                        let fold =
                            0.10 * (a * 7.0 + t * 2.0).sin() + 0.05 * (a * 3.0 - t * 8.0).sin();
                        v3(
                            x + a.cos() * full * (1.0 + 2.0 * fold),
                            y - a.sin() * wide * (1.0 + 0.3 * fold),
                            top - tall * t,
                        )
                    })
                    .collect()
            })
            .collect();
        b.grid(&grid, |i, j| v2(j as f32 * 0.01, i as f32 * 0.016));
    };
    let y = VALIDATOR.y - 0.025;
    for side in [-0.105, 0.105] {
        sack(y + side, [0.022, 0.050], 0.016, 1.125, 0.150);
    }
    sack(y, [0.150, 0.165], 0.038, 0.995, 0.360);
    b.set(Mat::Satin, 0x141517);
    for side in [-0.105, 0.105] {
        b.block(
            v3(LEDGE.x - 0.050, y + side - 0.004, 1.085),
            v3(LEDGE.x, y + side + 0.004, 1.115),
            0.001,
        );
    }
}

/// Equipment on the ledge between the farebox and the front door.
fn ledge(b: &mut Builder) {
    // Base of the fan, bolted through a foot.
    b.set(Mat::Satin, 0x141517);
    let hub = v3(-0.350, -0.066, 0.0);
    b.cylinder(hub.with_z(1.194), hub.with_z(1.275), 0.044, 24);
    slab(
        b,
        &[
            (hub.x + 0.02, 1.194),
            (hub.x + 0.125, 1.194),
            (hub.x + 0.125, 1.203),
            (hub.x + 0.080, 1.212),
            (hub.x + 0.060, 1.250),
            (hub.x + 0.02, 1.255),
        ],
        hub.y - 0.024,
        hub.y + 0.024,
        0.004,
    );
    b.set(Mat::Steel, 0x8f8f8f);
    for y in [-0.012, 0.012] {
        b.lathe(
            hub + v3(0.105, y, 1.206),
            Vec3::Z,
            &[(0.007, 0.0), (0.007, 0.005), (0.0, 0.006)],
            6,
        );
    }
    // Tray with two slots for papers.
    b.set(Mat::Satin, 0x17181a);
    let (lo, hi) = (v3(-0.245, 0.190, 1.335), v3(-0.152, 0.352, 1.412));
    let t = 0.003;
    b.block(lo, v3(hi.x, hi.y, lo.z + t), 0.0);
    for x in [lo.x, 0.5 * (lo.x + hi.x), hi.x - t] {
        b.block(v3(x, lo.y, lo.z), v3(x + t, hi.y, hi.z), 0.001);
    }
    for y in [lo.y, hi.y - t] {
        b.block(v3(lo.x, y, lo.z), v3(hi.x, y + t, hi.z), 0.001);
    }
    b.block(v3(-0.225, 0.25, 1.19), v3(-0.205, 0.31, 1.337), 0.002);
    if b.detail > 0.6 {
        b.set(Mat::Matte, 0xc9d6c4);
        b.block(v3(-0.237, 0.225, 1.340), v3(-0.212, 0.330, 1.432), 0.002);
    }
}

fn shell(b: &mut Builder, head: f32, flyer: bool, art: &Artwork) {
    b.within(Affine3A::from_translation(v3(DASH, 0.0, 0.0)), dash);
    room(b, art);
    pillar(b, head, flyer);
    if b.detail > 0.6 {
        // Lip and screws of the console's side.
        b.set(Mat::Satin, 0x1c1d1f);
        b.block(v3(-1.068, 1.000, 1.292), v3(-0.442, 1.010, 1.302), 0.003);
        b.set(Mat::Steel, SCREW);
        for x in [-1.03, -0.85, -0.66, -0.48] {
            for z in [0.86, 1.265] {
                screw(b, v3(x, 1.006, z), Vec3::NEG_Y);
            }
        }
    }
}

/// Where the ledge ends, inside the curved corner of the body.
const LEDGE_END: f32 = -1.040;

/// How far the dash moves with the seat.
const DASH: f32 = 0.52;

fn dash(b: &mut Builder) {
    b.set(Mat::Matte, 0x1e1f21);
    let z0 = PLACE.floor;
    slab(
        b,
        &[
            (-0.68, z0),
            (-0.68, 1.410),
            (-0.690, 1.420),
            (-0.725, 1.420),
            (-0.925, 1.243),
            (-0.935, 1.215),
            (-0.90, 1.16),
            (-0.74, 1.02),
            (-0.70, z0),
        ],
        0.36,
        1.02,
        0.012,
    );
    // Beside the operator, clear of the curved corner of the body.
    b.block(v3(-0.90, 1.00, z0), v3(-0.67, 1.21, 1.33), 0.03);
    slab(
        b,
        &[
            (-0.69, FLOOR),
            (-0.69, 1.196),
            (-0.868, 1.196),
            (-0.880, 1.184),
            (-0.880, FLOOR),
        ],
        LEDGE_END,
        0.37,
        0.015,
    );
    if b.detail > 0.6 {
        b.set(Mat::Steel, SCREW);
        for y in [-0.95, -0.65, -0.35, -0.05, 0.25] {
            screw(b, v3(-0.852, y, 1.196), Vec3::Z);
        }
    }
    // Defroster slots.
    b.set(Mat::Matte, 0x08090a);
    for k in 0..6 {
        let y = -0.45 + 0.28 * k as f32;
        let (x, z) = if y > 0.36 {
            (-0.705, 1.4200)
        } else {
            (-0.715, 1.1960)
        };
        b.block(
            v3(x - 0.012, y - 0.10, z - 0.02),
            v3(x + 0.012, y + 0.10, z + 0.001),
            0.0,
        );
    }
}

/// Slanted housing below the overhead panel, tipped toward the operator and
/// the aisle.  The third holds the reading lamp, and the second switches.
fn overhead_lamp(b: &mut Builder, k: usize) {
    let along = v3(0.90, 0.0, -0.436).normalize();
    let out = -(Quat::from_axis_angle(along, -0.72) * along.cross(Vec3::Y));
    let frame = Affine3A::from_mat3_translation(
        Mat3::from_cols(along, out.cross(along), out),
        v3(-1.030 + 0.180 * k as f32, 1.010, 2.338),
    );
    b.within(frame, |b| {
        b.set(Mat::Satin, 0x141517);
        b.block(v3(-0.080, -0.060, -0.110), v3(0.080, 0.060, 0.0), 0.004);
        let flat = Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y);
        let outer = Region::rounded(v2(-0.076, -0.056), v2(0.076, 0.056), 0.004, 2);
        let inner = Region::rounded(v2(-0.054, -0.037), v2(0.054, 0.037), 0.004, 2);
        b.set(Mat::Satin, 0x34373a);
        b.plate(&flat, &outer.minus(&inner), 0.006, 0.0025);
        b.set(Mat::Satin, if k == 2 { 0x6a6d70 } else { 0x0e0f10 });
        b.sheet(&flat, &inner, 0.0008, rim(0.0, 0.0));
        match k {
            1 => {
                b.set(Mat::Satin, 0xc9cbc8);
                for i in 0..4 {
                    let x = -0.036 + 0.018 * i as f32;
                    b.block(v3(x, -0.004, 0.0), v3(x + 0.013, 0.026, 0.004), 0.0015);
                }
            }
            2 => {
                b.set(Mat::Alloy, 0xb9bbbe);
                b.lathe(
                    v3(-0.006, 0.006, 0.0),
                    Vec3::Z,
                    &[(0.026, 0.0), (0.026, 0.014), (0.021, 0.020), (0.018, 0.017)],
                    20,
                );
                b.set(Mat::Satin, 0xf2f1e8);
                b.lathe(
                    v3(-0.006, 0.006, 0.016),
                    Vec3::Z,
                    &[(0.019, 0.0), (0.012, 0.004), (0.0, 0.006)],
                    16,
                );
            }
            _ => {
                b.set(Mat::Satin, 0x26282b);
                for i in 0..6 {
                    let y = -0.031 + 0.011 * i as f32;
                    b.block(v3(-0.050, y, 0.0), v3(0.050, y + 0.005, 0.004), 0.001);
                }
            }
        }
    });
}

/// Pillar between the operator's window and the windshield, which leans back
/// with the front of the body to `head`.
fn pillar(b: &mut Builder, head: f32, flyer: bool) {
    const FOOT: f32 = -0.215;
    const THICK: f32 = 0.022;
    /// Where the two parts of the Gillig's cover meet.
    const SEAM: f32 = 2.027;
    let back = if flyer { -0.42 } else { -0.385 };
    let z = [1.24, 2.44];
    let share = |up: f32| (up - z[0]) / (z[1] - z[0]);
    let front = |up: f32| FOOT + (head - FOOT) * share(up);
    // Strip along the front edge, between two distances from that edge.
    let edge = |far: f32, near: f32| {
        [
            (FOOT - far, z[0]),
            (FOOT - near, z[0]),
            (head - near, z[1]),
            (head - far, z[1]),
        ]
    };
    let fine = b.detail > 0.6;
    b.set(Mat::Satin, 0x1c1d1f);
    slab(b, &edge(THICK, 0.0), 1.09, 1.19, 0.004);
    let cover = [(back, z[0]), (FOOT, z[0]), (head, z[1]), (back, z[1])];
    slab(b, &cover, 1.16, 1.19, 0.004);
    if !fine {
        return;
    }
    if flyer {
        // Molded ribs, which draw together toward the top.
        b.set(Mat::Matte, 0x17181a);
        let span = [FOOT - THICK - back, head - THICK - back];
        for k in 0..5 {
            let x = |i: usize, side: f32| back + span[i] * (k as f32 + 0.5 + side) / 5.0;
            let rib = [
                (x(0, -0.32), z[0]),
                (x(0, 0.32), z[0]),
                (x(1, 0.32), z[1]),
                (x(1, -0.32), z[1]),
            ];
            slab(b, &rib, 1.150, 1.162, 0.002);
        }
    } else {
        // The upper part of the cover laps over the lower one.
        let rear = back + 0.004;
        let upper = [
            (rear, SEAM),
            (front(SEAM) - THICK, SEAM),
            (head - THICK, z[1]),
            (rear, z[1]),
        ];
        slab(b, &upper, 1.157, 1.162, 0.0015);
    }
    b.set(Mat::Matte, 0x0c0d0e);
    b.block(
        v3(back - 0.0075, 1.152, z[0] + 0.01),
        v3(back + 0.0015, 1.166, z[1] - 0.03),
        0.003,
    );
    slab(b, &edge(0.012, 0.002), 1.084, 1.096, 0.002);
    b.set(Mat::Steel, SCREW);
    if !flyer {
        let face = |up: f32| if up > SEAM { 1.157 } else { 1.16 };
        for up in [1.34, 1.66, 1.94, 2.11, 2.33] {
            screw(b, v3(back + 0.02, face(up), up), Vec3::NEG_Y);
        }
        for up in [1.34, 1.94, 2.11, 2.33] {
            screw(b, v3(front(up) - THICK - 0.018, face(up), up), Vec3::NEG_Y);
        }
    }
    let rear = v3(z[0] - z[1], 0.0, head - FOOT).normalize();
    for up in [1.36, 2.00, 2.28] {
        screw(b, v3(front(up) - THICK, 1.125, up), rear);
    }
}

fn room(b: &mut Builder, art: &Artwork) {
    let z0 = PLACE.floor;
    // Operator's floor, and one step down, the platform under the farebox.
    let high = [
        v2(-0.17, 1.22),
        v2(-2.10, 1.22),
        v2(-2.10, RISER),
        v2(-0.17, RISER),
    ];
    floor(b, &Region::polygon(high), z0, 0x4a4e51);
    let edge = [(-0.17, 0.04), (-0.63, 0.04), (-0.99, RISER)];
    let mut plan = vec![v2(-0.17, RISER)];
    plan.extend(edge.iter().rev().map(|&(x, y)| v2(x, y)));
    floor(b, &Region::polygon(plan), STEP, 0x4a4e51);
    let mut riser = |p: Vec2, q: Vec2, z: [f32; 2]| {
        b.set(Mat::Satin, 0x232427);
        b.quad([
            q.extend(z[0]),
            p.extend(z[0]),
            p.extend(z[1]),
            q.extend(z[1]),
        ]);
        if z[1] > STEP {
            return;
        }
        b.set(Mat::Matte, 0xe0b020);
        let along = (p - q).normalize();
        let lip = Affine3A::from_mat3_translation(
            Mat3::from_cols(along.extend(0.0), Vec3::Z.cross(along.extend(0.0)), Vec3::Z),
            q.extend(z[1]),
        );
        b.within(lip, |b| {
            b.block(
                v3(0.0, -0.030, -0.028),
                v3(p.distance(q), 0.004, 0.003),
                0.002,
            );
        });
    };
    for w in edge.windows(2) {
        riser(w[0].into(), w[1].into(), [FLOOR, STEP]);
    }
    riser(v2(-0.17, RISER), v2(-0.99, RISER), [STEP, z0]);
    riser(v2(-0.99, RISER), v2(-1.50, RISER), [FLOOR, z0]);
    // Low wall behind the barrier's hinge, with a steel kick plate.
    b.set(Mat::Satin, 0x1f2022);
    b.block(
        v3(-2.44, RISER - 0.012, FLOOR),
        v3(-1.49, RISER + 0.012, LOW),
        0.004,
    );
    b.block(
        v3(-2.44, RISER, 1.0),
        v3(COLUMN.x + COLUMN.z + 0.01, COLUMN.y + COLUMN.z, LOW),
        0.004,
    );
    b.set(Mat::Steel, 0x8c8c8c);
    b.block(
        v3(-2.44, RISER - 0.0145, FLOOR),
        v3(-1.41, RISER - 0.010, 0.715),
        0.001,
    );
    if b.detail > 0.6 {
        for (x, z) in [
            (-2.30, 0.70),
            (-2.05, 0.70),
            (-1.80, 0.70),
            (-1.60, 0.70),
            (-1.425, 0.70),
            (-1.425, 0.40),
        ] {
            b.lathe(
                v3(x, RISER - 0.0145, z),
                Vec3::NEG_Y,
                &[(0.006, 0.0), (0.005, 0.002), (0.0, 0.003)],
                10,
            );
        }
        let at = v3(-1.155, RISER, 0.607);
        sign(b, "step.cab", at, Vec3::NEG_Y, v2(0.47, 0.080));
        sign(
            b,
            "caution",
            v3(-1.335, RISER, 0.755),
            Vec3::NEG_Y,
            sign_size("caution"),
        );
    }
    b.set(Mat::Matte, 0xb5b08c);
    b.block(
        v3(-1.730, -0.74, FLOOR),
        v3(-1.680, RISER - 0.014, FLOOR + 0.003),
        0.0,
    );
    // Front wall behind the dash.
    b.set(Mat::Matte, 0x141517);
    b.block(v3(-0.20, LEDGE_END, FLOOR), v3(-0.165, 1.20, 1.30), 0.0);
    // Partition behind the operator, and the column at its corner.
    b.set(Mat::Matte, 0x1c1d1f);
    b.block(v3(-2.44, 0.50, 0.84), v3(-1.76, 1.215, 2.52), 0.01);
    b.set(Mat::Satin, 0x74777d);
    b.lathe(
        COLUMN.with_z(LOW - 0.01),
        Vec3::Z,
        &[(COLUMN.z, 0.0), (COLUMN.z, 2.74 - LOW)],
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
            v3(-1.98, 0.498, 2.22),
            y,
            sign_size("video") * 0.85,
        );
        sign(
            b,
            "back_door",
            v3(-1.98, 0.498, 2.07),
            y,
            sign_size("back_door") * 0.9,
        );
        b.within(rack(), |b| timetables(b, art));
        sign(
            b,
            "extinguisher",
            v3(-1.660, RISER - 0.013, 1.176),
            y,
            sign_size("extinguisher"),
        );
    }
    // Panel above the operator's window, with papers and small lamps.
    b.set(Mat::Matte, 0x151618);
    b.block(v3(-2.10, 1.085, 2.33), v3(-0.42, 1.21, 2.74), 0.010);
    if b.detail > 0.35 {
        for k in 0..4 {
            overhead_lamp(b, k);
        }
    }
    if b.detail > 0.6 {
        let y = 1.0845;
        b.set(Mat::Satin, 0x26282b);
        b.block(v3(-0.945, 1.080, 2.425), v3(-0.715, 1.086, 2.625), 0.002);
        b.set(Mat::Matte, 0xe4e4df);
        for (x, z, turn) in [(-0.835, 2.53, 0.06), (-0.822, 2.518, -0.05)] {
            b.within(
                Affine3A::from_rotation_translation(Quat::from_rotation_y(turn), v3(x, 1.079, z)),
                |b| b.block(v3(-0.055, -0.0006, -0.070), v3(0.055, 0.0004, 0.070), 0.0),
            );
        }
        for (x, z, name, w) in [
            (-0.50, 2.655, "plate", 0.150),
            (-0.50, 2.500, "plate", 0.150),
            (-1.03, 2.555, "plate", 0.085),
        ] {
            let s = sign_size(name) * (w / sign_size(name).x);
            sign(b, name, v3(x, y, z), Vec3::NEG_Y, s);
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
