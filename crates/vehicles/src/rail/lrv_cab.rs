//! Operator's cab of the light rail cars.
//!
//! The SD-160 follows photos of car 351's console and side desk, and of the
//! cabs of 269, 275, and 349.  No photo of an SD-100's cab turned up, so that
//! type borrows the SD-160's as a guess.  So are the unlabeled rocker, which
//! switches the headlights here, and the deadman on the floor.

use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::LazyLock;

use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};

use super::controls::CAPS;
use super::lrv::{FLOOR, GLASS};
use super::lrv_cabin::BULKHEAD;
use super::panels::Shell;
use super::{End, floor, plain};
use crate::build::{Builder, fillet, rim};
use crate::bus::Detail;
use crate::bus::common::screen_mesh;
use crate::cab::{Artwork, Cab, Kind, Panel, Place, draw, engrave, item, knob, lettering, rocker};
use crate::model::{Control, ControlKind, Level, Motion, Screen, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::{Flat, Patch};
use crate::region::Region;

pub const PLACE: Place = Place {
    seat: Vec3::new(-1.64, 0.47, 1.47),
    eye: 0.74,
    floor: FLOOR,
    side: 1.0,
};

const BLACK_TEXTURED: u32 = 0x1d1e20;
const BEIGE: u32 = 0xbdb8ab;
const WOOD_TRIM: u32 = 0x5d241d;

/// Left front corner of the console, on the operator's side.
const CORNER: Vec3 = Vec3::new(-1.19, 0.81, 1.655);
const WIDE: f32 = 0.90;
/// Slope and depth of the lower and upper faces.
const LOWER: (f32, f32) = (0.31, 0.155);
const UPPER: (f32, f32) = (0.86, 0.170);
const DESK: f32 = 1.615;

/// Frame on a console face: x to the right and y up the slope, from the
/// console's left edge.
fn face(upper: bool) -> Affine3A {
    let up = |a: f32| v3(a.cos(), 0.0, a.sin());
    let (at, y) = if upper {
        (CORNER + up(LOWER.0) * LOWER.1, up(UPPER.0))
    } else {
        (CORNER, up(LOWER.0))
    };
    let x = Vec3::NEG_Y;
    Affine3A::from_mat3_translation(Mat3::from_cols(x, y, x.cross(y)), at)
}

/// Positions of the caps on the faces, in the order of [`CAPS`].
fn caps() -> Vec<Affine3A> {
    let at = |upper: bool, x: f32, y: f32| face(upper) * shift(x, y, 0.0);
    let column = |upper: bool, x: f32| {
        [0.130f32, 0.0965, 0.063, 0.0295].map(|y| at(upper, x, if upper { y + 0.004 } else { y }))
    };
    let mut out = Vec::new();
    out.extend([0.060, 0.100, 0.140].map(|x| at(true, x, 0.142)));
    out.extend(column(true, 0.186));
    out.extend([0.130, 0.0965, 0.063].map(|y| at(false, 0.136, y)));
    out.extend([0.036, 0.080, 0.124].map(|x| at(false, x, 0.026)));
    out.extend(column(false, 0.200));
    out.extend((0..8).map(|i| at(false, 0.272 + 0.0462 * i as f32, 0.021)));
    out.extend(column(true, 0.662));
    out.extend(column(false, 0.662));
    out.extend(column(false, 0.858));
    out
}

const CAP: Vec2 = Vec2::new(0.034, 0.0227);

/// Tilted case around the screen.
fn module() -> Affine3A {
    // Middle of the case's face.
    let f = face(true) * shift(0.4335, 0.045, 0.052);
    f * Affine3A::from_rotation_x(-0.10)
}

const MODULE: Vec2 = Vec2::new(0.350, 0.190);

fn panels() -> Vec<Panel> {
    let on = |upper: bool, x: f32, y: f32| {
        let f = face(upper);
        let n: Vec3 = f.matrix3.z_axis.into();
        (f.transform_point3(v3(x, y, 0.0016)) - PLACE.seat, n)
    };
    let text = |s, x, y, height| item("", s, x, y, Kind::Text { height });
    let wide = |i: crate::cab::Item, r: f32| crate::cab::Item {
        kind: match i.kind {
            Kind::Knob { marks, .. } => Kind::Knob {
                radius: r,
                marks,
                color: 0x18191b,
            },
            k => k,
        },
        ..i
    };
    let panel = |(center, normal), size, items| Panel {
        center,
        normal,
        size,
        items,
    };
    let desk = |x: f32, y: f32| (v3(x, y, DESK + 0.0055) - PLACE.seat, Vec3::Z);
    vec![
        panel(
            on(true, 0.082, 0.070),
            v2(0.142, 0.088),
            vec![
                text("MIRRORS", 0.0, 0.036, 0.0045),
                wide(
                    knob(
                        "mirror_left",
                        "LEFT MIRROR",
                        -0.034,
                        0.002,
                        &["UPPER", "0", "LOWER"],
                    ),
                    0.0125,
                ),
                wide(
                    knob(
                        "mirror_right",
                        "RIGHT MIRROR",
                        0.036,
                        0.002,
                        &["UPPER", "0", "LOWER"],
                    ),
                    0.0125,
                ),
            ],
        ),
        panel(
            on(false, 0.064, 0.098),
            v2(0.104, 0.090),
            vec![
                rocker("headlights", "", -0.032, 0.010, &["", ""]),
                wide(
                    knob(
                        "cab_lights",
                        "CAB/DASH LIGHTS",
                        0.020,
                        0.004,
                        &["DIM", "OFF", "BRIGHT"],
                    ),
                    0.0125,
                ),
            ],
        ),
        panel(
            on(true, 0.794, 0.126),
            v2(0.190, 0.076),
            vec![
                wide(
                    knob("pa_select", "PA", -0.045, 0.004, &["IN", "BOTH", "OUT"]),
                    0.0135,
                ),
                wide(
                    knob("heater", "HEATER", 0.045, 0.004, &["OFF", "1", "2"]),
                    0.0135,
                ),
            ],
        ),
        panel(
            on(true, 0.794, 0.044),
            v2(0.190, 0.080),
            vec![
                wide(
                    knob(
                        "wipers",
                        "WIPER WASHER",
                        -0.045,
                        0.004,
                        &["OFF", "INT", "LO", "HI"],
                    ),
                    0.0145,
                ),
                wide(
                    knob("turn_signal", "TURN SIGNAL", 0.045, 0.004, &["L", "0", "R"]),
                    0.0135,
                ),
            ],
        ),
        // Side desk, read with the front of the car up.
        panel(
            desk(-1.215, 0.925),
            v2(0.170, 0.430),
            vec![
                text("F", 0.0, 0.182, 0.006),
                text("REVERSER", -0.046, 0.090, 0.0045),
                text("WASH MODE", 0.044, 0.106, 0.0045),
                text("DRIVE", 0.052, 0.040, 0.0065),
                text("0", 0.040, -0.055, 0.0065),
                text("BRAKE", 0.052, -0.145, 0.0065),
            ],
        ),
    ]
}

static ART: LazyLock<Artwork> = LazyLock::new(|| draw(&panels()));

pub fn artwork() -> &'static Artwork {
    &ART
}

/// Adds the cab.  Only the leading end gets controls.
pub fn build(m: &mut VehicleModel, end: End, shell: &Shell) {
    end.part(m, "cab.shell", Level::Near, Affine3A::IDENTITY, |b| {
        b.sky = 150;
        plain(b);
        walls(b, shell);
    });
    end.part(m, "cab.console", Level::Near, Affine3A::IDENTITY, |b| {
        b.sky = 215;
        plain(b);
        console(b);
        desk(b, shell);
    });
    end.part(m, "cab.seat", Level::Near, Affine3A::IDENTITY, |b| {
        b.sky = 150;
        plain(b);
        seat(b);
    });
    if !end.lead {
        return;
    }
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
    buttons(&mut c);
    display(&mut c);
    levers(&mut c);
    equipment(&mut c);
    small_parts(&mut c);
}

fn screw(b: &mut Builder, at: Affine3A) {
    if b.detail < 0.9 {
        return;
    }
    b.within(at, |b| {
        b.set(Mat::Steel, 0xb9b6ae);
        b.lathe_exact(
            Vec3::ZERO,
            Vec3::Z,
            &[
                (0.0052, 0.0),
                (0.0046, 0.0016),
                (0.0022, 0.0026),
                (0.0, 0.0027),
            ],
            10,
            0.0,
        );
        b.set(Mat::Matte, 0x201f1d);
        for (x, y) in [(0.0026, 0.0006), (0.0006, 0.0026)] {
            b.quad([
                v3(-x, -y, 0.0029),
                v3(x, -y, 0.0029),
                v3(x, y, 0.0029),
                v3(-x, y, 0.0029),
            ]);
        }
    });
}

/// Linings, floor, ceiling, and the cabinet behind the empty side.
fn walls(b: &mut Builder, shell: &Shell) {
    let h = &shell.hull;
    let s = [0.80, BULKHEAD - 0.03];
    shell.lining(
        b,
        0.075,
        s,
        FLOOR,
        &[(1.60, Mat::Panel, 0xffffff), (3.10, Mat::Satin, BEIGE)],
    );
    // Front, below and above the glass.
    let mask = h.mask();
    let glass = Region::rounded(
        GLASS[0] + Vec2::splat(0.05),
        GLASS[1] - Vec2::splat(0.05),
        0.09,
        b.segs(5, 1),
    );
    let wall = Region::rect(v2(-1.03, FLOOR), v2(1.03, 3.10)).minus(&glass);
    b.set(Mat::Matte, 0x2c2c2e);
    b.lining(&mask, &wall, -0.07);
    b.bead(
        &Behind(&mask, 0.07),
        &glass.shapes[0][0].iter().rev().copied().collect::<Vec<_>>(),
        true,
        &[
            v2(-0.05, 0.0),
            v2(-0.045, 0.010),
            v2(-0.004, 0.010),
            v2(0.0, -0.06),
        ],
    );
    let outline = |z: f32, inset: f32| {
        let mut half: Vec<Vec2> = [0.0f32, 0.5, 0.95]
            .iter()
            .map(|&y| {
                let p = mask.at(v2(y, z));
                v2(p.x - inset, p.y)
            })
            .collect();
        half.push(v2(-0.86, 1.02));
        half.push(v2(-BULKHEAD, h.half_width - 0.07));
        let mirror: Vec<Vec2> = half.iter().rev().map(|p| v2(p.x, -p.y)).collect();
        Region::polygon(half.into_iter().chain(mirror))
    };
    floor(b, 0x5f5d5a, |b| {
        let f = Flat::new(v3(0.0, 0.0, FLOOR), Vec3::X, Vec3::Y);
        b.sheet(&f, &outline(1.2, 0.06), 0.0, rim(0.0, 0.0));
    });
    b.set(Mat::Satin, 0xcac6bb);
    b.lining(
        &Flat::new(v3(0.0, 0.0, 3.08), Vec3::X, Vec3::Y),
        &outline(3.08, 0.05),
        0.0,
    );
    // Back wall beside the doorway, over the door leaves' edges.
    for side in [-1.0f32, 1.0] {
        b.set(Mat::Satin, BEIGE);
        b.block(
            v3(-BULKHEAD + 0.03, (side * 1.13).min(side * 1.25), FLOOR),
            v3(-1.83, (side * 1.13).max(side * 1.25), 3.08),
            0.0,
        );
    }
    // Equipment cabinet on the curb side.
    b.set(Mat::Panel, 0xffffff);
    b.block(v3(-2.0, -1.13, FLOOR), v3(-1.60, -0.25, 1.95), 0.006);
    b.set(Mat::Satin, BLACK_TEXTURED);
    b.block(v3(-1.99, -1.12, 1.95), v3(-1.61, -0.26, 1.975), 0.006);
    // Back of the sign box.
    b.set(Mat::Matte, 0x232325);
    b.block(v3(-0.98, -0.72, 2.92), v3(-0.84, 0.72, 3.08), 0.01);
    if b.detail < 0.35 {
        return;
    }
    b.set(Mat::Satin, WOOD_TRIM);
    b.block(v3(-1.598, -1.12, 1.915), v3(-1.590, -0.25, 1.95), 0.002);
    b.block(v3(-1.598, -0.70, FLOOR), v3(-1.592, -0.685, 1.92), 0.002);
    // Round ceiling light.
    b.set(Mat::Satin, 0xefeee8);
    b.lathe(
        v3(-1.45, 0.05, 3.082),
        Vec3::NEG_Z,
        &[(0.11, 0.0), (0.108, 0.02), (0.09, 0.034), (0.0, 0.040)],
        28,
    );
}

fn section_quad(b: &mut Builder, f: Affine3A, x: [f32; 2], y: [f32; 2]) {
    b.within(f, |b| {
        b.quad([
            v3(x[0], y[0], 0.0),
            v3(x[1], y[0], 0.0),
            v3(x[1], y[1], 0.0),
            v3(x[0], y[1], 0.0),
        ]);
    });
}

fn console(b: &mut Builder) {
    let w = WIDE;
    b.set(Mat::Matte, BLACK_TEXTURED);
    section_quad(b, face(false), [0.0, w], [0.0, LOWER.1]);
    section_quad(b, face(true), [0.0, w], [0.0, UPPER.1]);
    let top = face(true).transform_point3(v3(0.0, UPPER.1, 0.0));
    let (y0, y1) = (CORNER.y - w, CORNER.y);
    // Front lip, front face, and the underside.
    b.tube(
        &[
            CORNER + v3(0.008, 0.0, -0.009),
            CORNER + v3(0.008, -w, -0.009),
        ],
        0.011,
        12,
    );
    b.block(
        v3(CORNER.x + 0.004, y0, CORNER.z - 0.155),
        v3(CORNER.x + 0.03, y1, CORNER.z - 0.004),
        0.003,
    );
    // Shelf from the hood to the windshield, for whatever operators leave
    // there.
    b.block(v3(top.x - 0.005, -1.0, 1.70), v3(-0.70, 1.0, 1.752), 0.004);
    b.block(v3(top.x, y0, 1.60), v3(top.x + 0.012, y1, top.z), 0.0);
    // Hood: a full-width black lip that rolls toward the operator.
    b.set(Mat::Satin, 0x212224);
    let lip = [
        v2(0.028, -0.010),
        v2(0.030, 0.012),
        v2(0.012, 0.030),
        v2(-0.016, 0.034),
        v2(-0.040, 0.026),
        v2(-0.046, 0.014),
        v2(-0.036, 0.008),
        v2(-0.008, 0.010),
        v2(0.004, -0.004),
        v2(0.012, -0.012),
    ];
    b.pipe(
        &[top + v3(0.0, 0.014, 0.0), top - v3(0.0, w + 0.014, 0.0)],
        &lip,
        b.detail > 0.6,
    );
    // End cheeks, with the same rolled edge.
    for y in [y1 + 0.007, y0 - 0.007] {
        b.set(Mat::Matte, BLACK_TEXTURED);
        let fold = face(false).transform_point3(v3(0.0, LOWER.1, 0.0));
        let p = |q: Vec3, up: f32| v2(q.x, q.z + up);
        let cheek = Region::polygon([
            v2(CORNER.x - 0.006, CORNER.z - 0.155),
            v2(top.x + 0.03, CORNER.z - 0.155),
            p(top, 0.02) + v2(0.03, 0.0),
            p(top, 0.024),
            p(fold, 0.012),
            p(CORNER, 0.012) + v2(-0.006, 0.0),
        ]);
        let f = Flat::new(v3(0.0, y + 0.007, 0.0), Vec3::NEG_X, Vec3::Z);
        let flip = Region::polygon(cheek.shapes[0][0].iter().rev().map(|q| v2(-q.x, q.y)));
        b.sheet(&f, &flip, 0.0, rim(0.0, 0.014));
        let f = Flat::new(v3(0.0, y - 0.007, 0.0), Vec3::X, Vec3::Z);
        b.sheet(&f, &cheek, 0.0, rim(0.0, 0.0));
        b.set(Mat::Satin, 0x212224);
        let lift = |q: Vec3, up: f32| v3(q.x, y, q.z + up);
        b.tube(
            &fillet(
                &[lift(CORNER, 0.008), lift(fold, 0.014), lift(top, 0.022)],
                0.05,
                4,
            ),
            0.0095,
            10,
        );
    }
    // Wood panels below, and the kick space.
    b.set(Mat::Panel, 0xffffff);
    b.block(v3(-0.90, y0, FLOOR), v3(-0.875, y1 + 0.02, 1.60), 0.0);
    b.block(
        v3(CORNER.x + 0.03, y1, FLOOR),
        v3(-0.88, y1 + 0.02, 1.61),
        0.0,
    );
    b.block(
        v3(CORNER.x + 0.03, y0 - 0.02, FLOOR),
        v3(-0.88, y0, 1.61),
        0.0,
    );
    // Case of the screen.
    b.set(Mat::Matte, 0x222325);
    b.within(module(), |b| {
        let h = MODULE * 0.5;
        b.block(
            v3(-h.x - 0.012, -h.y - 0.008, -0.075),
            v3(h.x + 0.012, h.y + 0.004, -0.001),
            0.008,
        );
        b.set(Mat::Steel, 0xcfccc4);
        // Bare plate above the screen.
        let plate = [
            v3(-h.x - 0.012, h.y + 0.004, 0.0),
            v3(h.x + 0.012, h.y + 0.004, 0.0),
            v3(h.x + 0.012, h.y + 0.052, -0.034),
            v3(-h.x - 0.012, h.y + 0.052, -0.034),
        ];
        b.quad(plate);
        b.quad([
            plate[3] - v3(0.0, 0.0, 0.003),
            plate[2] - v3(0.0, 0.0, 0.003),
            plate[1] - v3(0.0, 0.0, 0.003),
            plate[0] - v3(0.0, 0.0, 0.003),
        ]);
    });
    if b.detail < 0.6 {
        return;
    }
    for (upper, x, y) in [
        (true, 0.022, 0.158),
        (true, 0.170, 0.158),
        (true, 0.695, 0.158),
        (true, 0.885, 0.158),
        (false, 0.014, 0.052),
        (false, 0.888, 0.012),
    ] {
        screw(b, face(upper) * shift(x, y, 0.0));
    }
    let front = Affine3A::from_mat3_translation(
        Mat3::from_cols(Vec3::NEG_Y, Vec3::Z, Vec3::NEG_X),
        v3(CORNER.x + 0.004, CORNER.y, CORNER.z),
    );
    for (x, z) in [
        (0.055, -0.05),
        (0.070, -0.05),
        (0.50, -0.075),
        (0.50, -0.095),
        (0.64, -0.05),
        (0.76, -0.045),
        (0.80, -0.080),
        (0.815, -0.095),
    ] {
        screw(b, front * shift(x, z, 0.0));
    }
    // Oval latch.
    b.within(front * shift(0.845, -0.065, 0.0), |b| {
        b.set(Mat::Satin, 0x6e5f4a);
        let f = Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y);
        let ring = Region::ellipse(Vec2::ZERO, v2(0.020, 0.011), 20).minus(&Region::ellipse(
            Vec2::ZERO,
            v2(0.016, 0.008),
            20,
        ));
        b.sheet(&f, &ring, 0.002, rim(0.0005, 0.002));
    });
    // Glossy bar for the hand, below the right half.
    b.set(Mat::Matte, 0x1a1a1b);
    let bar = |x: f32, drop: f32, out: f32| front.transform_point3(v3(x, -drop, out));
    b.tube(
        &fillet(&[bar(0.50, 0.085, 0.0), bar(0.485, 0.13, 0.045)], 0.01, 2),
        0.009,
        10,
    );
    b.tube(&[bar(0.82, 0.105, 0.0), bar(0.80, 0.14, 0.045)], 0.009, 10);
    b.set(Mat::Chrome, 0x2c2c2e);
    b.tube(
        &fillet(
            &[
                bar(0.475, 0.135, 0.048),
                bar(0.64, 0.150, 0.062),
                bar(0.81, 0.142, 0.048),
            ],
            0.4,
            8,
        ),
        0.0165,
        18,
    );
}

/// Wood desk along the side window, and the narrow one on the other side.
fn desk(b: &mut Builder, shell: &Shell) {
    let wall = shell.hull.wall(false);
    let edge = |s: f32| wall.at(v2(s, DESK)).y - 0.07;
    let top = Flat::new(v3(0.0, 0.0, DESK), Vec3::X, Vec3::Y);
    b.set(Mat::Panel, 0xffffff);
    let left = Region::polygon([
        v2(-1.98, 0.80),
        v2(-0.86, 0.832),
        v2(-0.86, edge(0.86)),
        v2(-1.30, edge(1.30)),
        v2(-1.98, edge(1.98)),
    ]);
    b.sheet(&top, &left, 0.0, rim(0.004, 0.03));
    let right = Region::polygon([
        v2(-1.55, -edge(1.55)),
        v2(-0.86, -edge(0.86)),
        v2(-0.86, -0.12),
        v2(-1.16, -0.12),
        v2(-1.55, -0.62),
    ]);
    b.sheet(&top, &right, 0.02, rim(0.004, 0.03));
    // Side of the desk down to the floor.
    b.block(v3(-1.97, 0.835, FLOOR), v3(-0.90, 0.855, DESK - 0.004), 0.0);
    b.block(v3(-1.17, -0.15, FLOOR), v3(-0.90, -0.13, DESK + 0.015), 0.0);
    if b.detail < 0.35 {
        return;
    }
    b.set(Mat::Satin, WOOD_TRIM);
    b.block(
        v3(-1.97, 0.826, DESK - 0.012),
        v3(-1.20, 0.834, DESK + 0.002),
        0.002,
    );
    b.block(v3(-1.60, 0.829, FLOOR), v3(-1.585, 0.836, DESK), 0.002);
    // Black plate under the controller and the reverser.
    b.set(Mat::Matte, BLACK_TEXTURED);
    b.block(
        v3(-1.445, 0.836, DESK - 0.002),
        v3(-0.985, 1.018, DESK + 0.004),
        0.002,
    );
    let plate = shift(0.0, 0.0, DESK + 0.004);
    for (x, y) in [
        (-1.435, 0.846),
        (-1.435, 1.008),
        (-0.996, 0.846),
        (-0.996, 1.004),
    ] {
        screw(b, plate * shift(x, y, 0.0));
    }
    let bolts = [
        (-1.62, 0.858),
        (-1.90, 0.858),
        (-1.55, 1.075),
        (-1.90, 1.13),
    ];
    for (x, y) in bolts {
        screw(b, shift(x, y, DESK + 0.0005));
    }
    // Cover of the slot that the controller moves in.
    b.set(Mat::Matte, 0x0a0a0a);
    b.block(
        v3(-1.375, 0.905, DESK + 0.003),
        v3(-1.185, 0.925, DESK + 0.0075),
        0.001,
    );
    // Thin rod beside the window.
    b.set(Mat::Satin, 0x141414);
    b.cylinder(v3(-1.66, 1.105, DESK), v3(-1.66, 1.105, 2.95), 0.006, 8);
    b.block(
        v3(-1.685, 1.09, DESK),
        v3(-1.635, 1.12, DESK + 0.006),
        0.002,
    );
}

/// High-backed cloth seat on a pedestal.
fn seat(b: &mut Builder) {
    let cloth = 0x25262b;
    b.within(Affine3A::from_translation(PLACE.seat), |b| {
        b.set(Mat::Matte, cloth);
        b.block(v3(-0.25, -0.25, -0.12), v3(0.24, 0.25, 0.0), 0.05);
        b.block(v3(-0.22, 0.185, -0.09), v3(0.235, 0.262, 0.022), 0.034);
        b.block(v3(-0.22, -0.262, -0.09), v3(0.235, -0.185, 0.022), 0.034);
        let lean = Affine3A::from_rotation_translation(
            Quat::from_rotation_y(-0.14),
            v3(-0.24, 0.0, -0.04),
        );
        b.within(lean, |b| {
            b.block(v3(-0.09, -0.21, 0.0), v3(0.02, 0.21, 0.70), 0.05);
            b.block(v3(-0.10, -0.255, 0.04), v3(0.045, -0.165, 0.56), 0.036);
            b.block(v3(-0.10, 0.165, 0.04), v3(0.045, 0.255, 0.56), 0.036);
        });
        b.set(Mat::Satin, 0x1b1c1e);
        b.block(v3(-0.22, -0.325, 0.18), v3(0.10, -0.268, 0.23), 0.022);
        b.set(Mat::Matte, 0x1a1a1b);
        let z = FLOOR - PLACE.seat.z;
        b.lathe(
            v3(0.0, 0.0, z),
            Vec3::Z,
            &[
                (0.0, 0.0),
                (0.19, 0.0),
                (0.18, 0.03),
                (0.07, 0.05),
                (0.065, 0.24),
                (0.13, 0.27),
                (0.15, -z - 0.12),
            ],
            22,
        );
    });
}

fn buttons(c: &mut Cab) {
    let mut nodes = Vec::new();
    for (i, (at, (name, label))) in caps().into_iter().zip(CAPS).enumerate() {
        // Bezels, with clear guards over the first three.
        let h = CAP * 0.5;
        let mut trim = Builder::new(1.0);
        trim.sky = 215;
        trim.within(at, |b| {
            b.set(Mat::Matte, 0x101112);
            b.block(
                v3(-h.x - 0.0052, -h.y - 0.0052, -0.002),
                v3(h.x + 0.0052, h.y + 0.0052, 0.0036),
                0.0012,
            );
            if i < 3 {
                b.set(Mat::Clear, 0xffffff);
                let (x, y, z) = (h.x + 0.002, h.y + 0.003, 0.017);
                b.quad([v3(-x, -y, z), v3(x, -y, z), v3(x, y, z), v3(-x, y, z)]);
                b.quad([
                    v3(-x, -y, 0.003),
                    v3(x, -y, 0.003),
                    v3(x, -y, z),
                    v3(-x, -y, z),
                ]);
                b.set(Mat::Matte, 0x101112);
                b.cylinder(v3(-x, y, z), v3(x, y, z), 0.0018, 8);
            }
        });
        let node = c.m.node("cab.bezels", Some(0), Affine3A::IDENTITY);
        c.m.extend(node, Level::Cab, trim.mesh);
        // The cell shows on the cap's top, and its edge color on the sides.
        let cell = v2((i % 8) as f32 / 8.0, (i / 8) as f32 / 5.0);
        let size = v2(1.0 / 8.0, 1.0 / 5.0);
        let node = c.part(&format!("control.console.{name}"), Some(0), at, |b| {
            b.set(Mat::Slot, 0xffffff);
            let (t, s) = (0.0078, 0.0010);
            let e = h - Vec2::splat(s);
            b.picture(
                [
                    v3(-e.x, -e.y, t),
                    v3(e.x, -e.y, t),
                    v3(e.x, e.y, t),
                    v3(-e.x, e.y, t),
                ],
                [cell, cell + size],
            );
            let q = |x: f32, y: f32, z: f32| {
                if z > 0.004 {
                    v3(x * e.x, y * e.y, t)
                } else {
                    v3(x * h.x, y * h.y, 0.002)
                }
            };
            // A strip near the edge of the cell colors the sides.
            let uv = [cell + size * 0.08, cell + size * v2(0.92, 0.12)];
            for [x0, y0, x1, y1] in [
                [-1.0f32, -1.0f32, 1.0f32, -1.0f32],
                [1.0, -1.0, 1.0, 1.0],
                [1.0, 1.0, -1.0, 1.0],
                [-1.0, 1.0, -1.0, -1.0],
            ] {
                b.picture(
                    [
                        q(x0, y0, 0.0),
                        q(x1, y1, 0.0),
                        q(x1, y1, 1.0),
                        q(x0, y0, 1.0),
                    ],
                    uv,
                );
            }
        });
        nodes.push(node);
        c.control(
            &format!("console.{name}"),
            label,
            node,
            v3(0.0, 0.0, 0.006),
            v3(h.x + 0.004, h.y + 0.004, 0.010),
            ControlKind::Button,
            Motion::Slide(v3(0.0, 0.0, -0.0028)),
        );
    }
    c.m.screens.push(Screen {
        name: "console.buttons".into(),
        node: nodes[0],
        pixels: [768, 320],
        size: CAP,
        led: false,
        also: nodes[1..].to_vec(),
    });
}

/// Lights-out black screen face with keys on both sides.
fn display(c: &mut Cab) {
    let at = module();
    let h = MODULE * 0.5;
    c.part("cab.display", Some(0), at, |b| {
        let f = Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y);
        b.set(Mat::Matte, 0x3a3d41);
        b.sheet(
            &f,
            &Region::rounded(
                v2(-h.x + 0.006, -h.y + 0.006),
                v2(h.x - 0.006, h.y - 0.006),
                0.008,
                3,
            ),
            0.0012,
            rim(0.0008, 0.003),
        );
        b.set(Mat::Matte, 0x0b0b0c);
        b.sheet(
            &f,
            &Region::rect(v2(-0.1085, -0.0735), v2(0.0905, 0.0755)),
            0.0016,
            rim(0.0, 0.0),
        );
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            screw(b, shift(x * (h.x + 0.001), y * (h.y - 0.012), 0.0));
        }
        // Light sensor.
        b.set(Mat::Matte, 0x0b0b0c);
        for (x, y, r) in [
            (0.146, 0.066, 0.0014),
            (0.152, 0.064, 0.0014),
            (0.148, 0.058, 0.0026),
        ] {
            b.sheet(&f, &Region::circle(v2(x, y), r, 10), 0.0016, rim(0.0, 0.0));
        }
        // Somebody's notes in marker on the bare plate.
        let up = Affine3A::from_rotation_translation(
            Quat::from_rotation_x(-0.616),
            v3(0.0, h.y + 0.004, 0.0004),
        );
        b.within(up, |b| {
            b.set(Mat::Matte, 0x3c3c3c);
            let f = Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y);
            for (text, x, size) in [("ATS", -0.155, 0.010), ("OK", -0.07, 0.030)] {
                let (r, _) = lettering(text, size);
                b.within(shift(x, 0.018, 0.0), |b| {
                    b.sheet(&f, &r, 0.0, rim(0.0, 0.0));
                });
            }
        });
    });
    // The node's x axis is the normal, and z points up.
    let turn = Mat3::from_cols(Vec3::Z, Vec3::X, Vec3::Y);
    let local = at * Affine3A::from_mat3_translation(turn, v3(-0.009, 0.001, 0.0021));
    let node = c.m.node("console.display", Some(0), local);
    screen_mesh(
        c.m,
        c.detail,
        node,
        "console.display",
        v2(0.194, 0.1455),
        [640, 480],
        false,
    );
    let key = |c: &mut Cab, name: &str, label: &str, x: f32, y: f32| {
        let node = c.part(
            &format!("control.display.{name}"),
            Some(0),
            at * shift(x, y, 0.0012),
            |b| {
                b.set(Mat::Satin, 0xc9ccca);
                b.block(
                    v3(-0.0072, -0.0072, 0.0),
                    v3(0.0072, 0.0072, 0.0016),
                    0.0006,
                );
                b.set(Mat::Satin, 0x5a5f61);
                b.block(
                    v3(-0.0062, -0.0062, 0.001),
                    v3(0.0062, 0.0062, 0.0021),
                    0.0005,
                );
                b.set(Mat::Matte, 0xf0f0ea);
                let f = Flat::new(v3(0.0, 0.0, 0.0023), Vec3::X, Vec3::Y);
                match label {
                    "UP" => b.sheet(
                        &f,
                        &Region::points(&[(-0.0035, -0.003), (0.0035, -0.003), (0.0, 0.0035)]),
                        0.0,
                        rim(0.0, 0.0),
                    ),
                    "DOWN" => b.sheet(
                        &f,
                        &Region::points(&[(0.0, -0.0035), (0.0035, 0.003), (-0.0035, 0.003)]),
                        0.0,
                        rim(0.0, 0.0),
                    ),
                    _ => {
                        b.set(Mat::Matte, 0x101010);
                        engrave(b, label, 0.0052, 0.0023);
                    }
                }
            },
        );
        c.control(
            &format!("display.{name}"),
            &format!("Display key {label}"),
            node,
            Vec3::ZERO,
            v3(0.0088, 0.0088, 0.006),
            ControlKind::Button,
            Motion::Slide(v3(0.0, 0.0, -0.0010)),
        );
    };
    for i in 0..5 {
        let y = 0.058 - 0.0285 * i as f32;
        let (a, z) = (i + 1, (i + 6) % 10);
        key(c, &a.to_string(), &a.to_string(), -0.131, y);
        key(c, &z.to_string(), &z.to_string(), 0.1125, y);
        if i > 0 {
            let (name, label) = [("c", "C"), ("up", "UP"), ("down", "DOWN"), ("ok", "OK")][i - 1];
            key(c, name, label, 0.1385, y - 0.004);
        }
    }
}

fn levers(c: &mut Cab) {
    // Master controller: a black ball on a lever that rocks in the slot.
    let pivot = v3(-1.28, 0.915, DESK - 0.045);
    let node = c.part(
        "control.master",
        Some(0),
        Affine3A::from_translation(pivot),
        |b| {
            b.set(Mat::Steel, 0xb4b1a9);
            b.cylinder(v3(0.0, 0.0, 0.03), v3(0.0, 0.0, 0.145), 0.0065, 12);
            b.set(Mat::Satin, 0x141415);
            b.lathe(
                v3(0.0, 0.0, 0.125),
                Vec3::Z,
                &[
                    (0.008, 0.0),
                    (0.013, 0.008),
                    (0.022, 0.020),
                    (0.0265, 0.036),
                    (0.0245, 0.052),
                    (0.016, 0.062),
                    (0.0, 0.066),
                ],
                26,
            );
        },
    );
    c.control(
        "master",
        "Master controller",
        node,
        v3(0.0, 0.0, 0.14),
        v3(0.035, 0.035, 0.06),
        ControlKind::Analog,
        Motion::Turn {
            axis: Vec3::Y,
            from: -0.52,
            to: 0.52,
        },
    );
    // Reverser: a bar handle on a round base.
    let at = shift(-1.075, 0.968, DESK + 0.005);
    let node = c.part("control.reverser", Some(0), at, |b| {
        b.set(Mat::Satin, 0x161617);
        b.lathe(
            Vec3::ZERO,
            Vec3::Z,
            &[(0.021, 0.0), (0.020, 0.014), (0.016, 0.018), (0.0, 0.018)],
            24,
        );
        b.block(v3(-0.034, -0.0075, 0.012), v3(0.034, 0.0075, 0.042), 0.003);
        b.set(Mat::Matte, 0xf0f0ea);
        b.block(v3(0.012, -0.001, 0.0415), v3(0.033, 0.001, 0.0424), 0.0);
    });
    c.control(
        "reverser",
        "Reverser",
        node,
        v3(0.0, 0.0, 0.022),
        v3(0.036, 0.024, 0.024),
        ControlKind::Switch { positions: 3 },
        Motion::Turn {
            axis: Vec3::Z,
            from: 0.9,
            to: -0.9,
        },
    );
    let at = shift(-1.068, 0.880, DESK + 0.005);
    let node = c.part("control.wash_mode", Some(0), at, |b| {
        b.set(Mat::Satin, 0x161617);
        b.lathe(
            Vec3::ZERO,
            Vec3::Z,
            &[(0.019, 0.0), (0.018, 0.020), (0.0, 0.020)],
            22,
        );
        b.set(Mat::Chrome, 0xc9c7c0);
        b.lathe(
            v3(0.0, 0.0, 0.019),
            Vec3::Z,
            &[(0.0165, 0.0), (0.0155, 0.004), (0.0, 0.0045)],
            22,
        );
        b.set(Mat::Matte, 0x0a0a0a);
        b.block(v3(-0.006, -0.0011, 0.0232), v3(0.006, 0.0011, 0.0238), 0.0);
    });
    c.control(
        "wash_mode",
        "Wash mode",
        node,
        v3(0.0, 0.0, 0.012),
        v3(0.022, 0.022, 0.016),
        ControlKind::Switch { positions: 2 },
        Motion::Turn {
            axis: Vec3::Z,
            from: 0.0,
            to: -FRAC_PI_2,
        },
    );
    // Red mushroom on a black collar.
    let at = face(false) * shift(0.760, 0.092, 0.0);
    c.part("cab.stop.collar", Some(0), at, |b| {
        b.set(Mat::Satin, 0x151516);
        b.lathe(
            Vec3::ZERO,
            Vec3::Z,
            &[
                (0.021, 0.0),
                (0.021, 0.010),
                (0.016, 0.013),
                (0.016, 0.022),
                (0.0, 0.022),
            ],
            26,
        );
    });
    let node = c.part("control.emergency_stop", Some(0), at, |b| {
        b.set(Mat::Satin, 0xc8201c);
        b.lathe(
            v3(0.0, 0.0, 0.019),
            Vec3::Z,
            &[
                (0.014, 0.0),
                (0.0245, 0.003),
                (0.0262, 0.008),
                (0.0240, 0.014),
                (0.015, 0.018),
                (0.0, 0.0195),
            ],
            32,
        );
        b.set(Mat::Matte, 0x7a100e);
        for k in 0..2 {
            let turn = Affine3A::from_rotation_z(PI * k as f32);
            b.within(turn * shift(0.0, 0.0, 0.0368), |b| {
                let pts: Vec<Vec3> = (0..=8)
                    .map(|i| {
                        let a = 0.3 + i as f32 / 8.0 * 2.2;
                        v3(0.0135 * a.cos(), 0.0135 * a.sin(), 0.0008)
                    })
                    .collect();
                b.tube(&pts, 0.0007, 4);
            });
        }
    });
    c.control(
        "emergency_stop",
        "Emergency stop",
        node,
        v3(0.0, 0.0, 0.026),
        v3(0.028, 0.028, 0.016),
        ControlKind::Switch { positions: 2 },
        Motion::Slide(v3(0.0, 0.0, -0.007)),
    );
    // Red pedal on a black base.
    let at = shift(-1.10, 0.36, FLOOR + 0.03) * Affine3A::from_rotation_y(-0.42);
    c.part("cab.pedal", Some(0), Affine3A::IDENTITY, |b| {
        b.set(Mat::Matte, 0x18181a);
        b.block(v3(-1.24, 0.24, FLOOR), v3(-0.96, 0.48, FLOOR + 0.035), 0.01);
    });
    let node = c.part("control.deadman", Some(0), at, |b| {
        b.set(Mat::Matte, 0x8c1a18);
        b.block(v3(-0.10, -0.09, 0.0), v3(0.12, 0.09, 0.022), 0.008);
        b.set(Mat::Matte, 0xe9e8e2);
        b.block(v3(0.03, -0.025, 0.0215), v3(0.07, 0.025, 0.0226), 0.0);
    });
    c.control(
        "deadman",
        "Deadman pedal",
        node,
        v3(0.0, 0.0, 0.01),
        v3(0.12, 0.10, 0.03),
        ControlKind::Switch { positions: 2 },
        Motion::Turn {
            axis: Vec3::Y,
            from: 0.0,
            to: 0.14,
        },
    );
}

/// Flat display in a frame whose x runs right and y up.
fn plate_screen(c: &mut Cab, name: &str, at: Affine3A, size: Vec2, pixels: [u32; 2]) {
    let turn = Mat3::from_cols(Vec3::Z, Vec3::X, Vec3::Y);
    let node = c.m.node(
        name,
        Some(0),
        at * Affine3A::from_mat3_translation(turn, Vec3::ZERO),
    );
    screen_mesh(c.m, c.detail, node, name, size, pixels, false);
}

/// Invisible control over part of a [`plate_screen`].
#[allow(clippy::too_many_arguments)]
fn touch(
    c: &mut Cab,
    screen: &str,
    name: &str,
    label: &str,
    size: Vec2,
    pixels: Vec2,
    lo: Vec2,
    hi: Vec2,
) {
    let node = c.m.find(screen).expect("screen");
    let mid = (lo + hi) * 0.5 / pixels;
    let half = (hi - lo) * 0.5 / pixels * size;
    c.m.controls.push(Control {
        name: name.into(),
        label: label.into(),
        node,
        center: v3(0.0, (mid.x - 0.5) * size.x, (0.5 - mid.y) * size.y),
        half: v3(0.008, half.x, half.y),
        kind: ControlKind::Button,
        motion: Motion::None,
    });
}

fn equipment(c: &mut Cab) {
    // Announcement panel in a black box beside the console's left end.
    let n = v3(-0.80, -0.24, 0.55).normalize();
    let right = Vec3::Z.cross(n).normalize();
    let at =
        |p: Vec3| Affine3A::from_mat3_translation(Mat3::from_cols(right, n.cross(right), n), p);
    let f = at(v3(-0.960, 0.925, 1.700));
    c.part("cab.announcer", Some(0), f, |b| {
        b.set(Mat::Matte, 0x1b1c1e);
        b.block(v3(-0.085, -0.066, -0.10), v3(0.085, 0.066, -0.002), 0.004);
        b.set(Mat::Matte, 0x101113);
        b.block(v3(-0.078, -0.050, -0.003), v3(0.078, 0.050, 0.0), 0.001);
        for (x, y) in [(-0.08, -0.06), (0.08, -0.06), (0.08, 0.06), (-0.08, 0.06)] {
            screw(b, shift(x, y, -0.002));
        }
        b.set(Mat::Matte, 0xa9aba8);
        b.within(shift(0.0, 0.040, 0.0), |b| {
            b.set(Mat::Matte, 0x101113);
            engrave(b, "AUTOMATIC ANNOUNCEMENT CONTROL PANEL", 0.0032, 0.0004);
        });
    });
    let size = v2(0.150, 0.060);
    plate_screen(
        c,
        "announcement",
        f * shift(0.0, -0.002, 0.0008),
        size,
        [320, 128],
    );
    for (i, (name, label)) in [
        ("announce.prev", "Previous stop"),
        ("announce.next", "Next stop"),
        ("announce.play", "Play the announcement"),
        ("announce.mute", "Mute the announcements"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 320.0 * i as f32 / 4.0;
        touch(
            c,
            "announcement",
            name,
            label,
            size,
            v2(320.0, 128.0),
            v2(x, 84.0),
            v2(x + 80.0, 128.0),
        );
    }
    // Hanning & Kahl route and train panel: a wedge on a flanged base.
    let base = v3(-1.62, 0.965, DESK);
    let turn = Affine3A::from_translation(base) * turn_z(0.05);
    let n = v3(0.0, -0.72, 0.69).normalize();
    let wedge = |x: f32, y: f32, z: f32| {
        turn * Affine3A::from_mat3_translation(
            Mat3::from_cols(Vec3::X, n.cross(Vec3::X), n),
            v3(x, y, z),
        )
    };
    let f = wedge(0.0, -0.004, 0.044);
    c.part("cab.train_code", Some(0), Affine3A::IDENTITY, |b| {
        b.within(turn, |b| {
            b.set(Mat::Matte, 0x17181a);
            b.block(v3(-0.150, -0.075, 0.0), v3(0.150, 0.080, 0.003), 0.001);
            b.pipe(
                &[v3(-0.125, 0.0, 0.0), v3(0.125, 0.0, 0.0)],
                &[v2(-0.050, 0.002), v2(0.045, 0.002), v2(0.040, 0.088)],
                false,
            );
            for (x, y) in [
                (-0.142, -0.066),
                (0.142, -0.066),
                (0.142, 0.070),
                (-0.142, 0.070),
            ] {
                screw(b, shift(x, y, 0.003));
            }
        });
        b.within(f, |b| {
            b.set(Mat::Matte, 0x232427);
            b.block(v3(-0.132, -0.054, -0.003), v3(0.132, 0.054, 0.0014), 0.001);
            for (x, y) in [
                (-0.122, -0.045),
                (0.122, -0.045),
                (0.122, 0.045),
                (-0.122, 0.045),
            ] {
                screw(b, shift(x, y, 0.0014));
            }
        });
    });
    let (size, px) = (v2(0.236, 0.0927), v2(560.0, 220.0));
    plate_screen(
        c,
        "train_code",
        f * shift(0.0, 0.0, 0.0018),
        size,
        [560, 220],
    );
    for i in 0..4 {
        let x = 44.0 + 30.0 * i as f32 + if i > 1 { 8.0 } else { 0.0 };
        for (part, z0, z1) in [("up", 84.0, 118.0), ("down", 142.0, 176.0)] {
            touch(
                c,
                "train_code",
                &format!("train_code.{i}.{part}"),
                if i < 2 { "Route digit" } else { "Train digit" },
                size,
                px,
                v2(x, z0),
                v2(x + 28.0, z1),
            );
        }
    }
    for (i, (name, label)) in [
        ("train_code.n", "N"),
        ("train_code.c", "C"),
        ("train_code.r", "R"),
        ("train_code.star", "*"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 196.0 + 80.0 * i as f32;
        touch(
            c,
            "train_code",
            name,
            label,
            size,
            px,
            v2(x, 88.0),
            v2(x + 74.0, 162.0),
        );
    }
    warning_unit(c);
    microphone(c);
    radio(c);
}

/// Track-worker warning unit on the stainless corner column.
fn warning_unit(c: &mut Cab) {
    let n = v3(-0.85, -0.50, 0.10).normalize();
    let right = Vec3::Z.cross(n).normalize();
    let f = Affine3A::from_mat3_translation(
        Mat3::from_cols(right, n.cross(right), n),
        v3(-0.960, 0.862, 2.045),
    );
    c.part("cab.warning", Some(0), Affine3A::IDENTITY, |b| {
        b.set(Mat::Steel, 0xc9c7c0);
        b.cylinder(v3(-0.865, 0.918, 1.75), v3(-0.875, 0.918, 3.07), 0.048, 24);
        b.within(f, |b| {
            let flat = Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y);
            b.set(Mat::Satin, 0x2f55b8);
            b.block(v3(-0.066, -0.112, -0.045), v3(0.066, 0.112, -0.012), 0.004);
            b.set(Mat::Satin, 0xe8d413);
            b.block(v3(-0.062, -0.108, -0.013), v3(0.062, 0.108, 0.0), 0.006);
            b.set(Mat::Matte, 0x141414);
            b.sheet(
                &flat,
                &Region::points(&[
                    (-0.058, -0.104),
                    (0.058, -0.104),
                    (0.058, -0.085),
                    (0.0, -0.022),
                    (-0.058, -0.085),
                ]),
                0.0008,
                rim(0.0, 0.0),
            );
            for y in [0.028, 0.070] {
                b.block(
                    v3(-0.042, y - 0.012, 0.0),
                    v3(0.042, y + 0.012, 0.0012),
                    0.0004,
                );
            }
            // Sounder.
            b.lathe(
                v3(-0.022, -0.038, 0.0),
                Vec3::Z,
                &[(0.021, 0.0), (0.020, 0.012), (0.012, 0.015), (0.0, 0.013)],
                24,
            );
            b.set(Mat::Satin, 0xf2f2ec);
            b.block(v3(-0.050, -0.002, 0.0), v3(-0.020, 0.008, 0.0010), 0.0);
            b.set(Mat::Matte, 0xd98a35);
            let ring = Region::points(&[(-0.009, -0.082), (0.009, -0.082), (0.0, -0.066)]).minus(
                &Region::points(&[(-0.0045, -0.0795), (0.0045, -0.0795), (0.0, -0.0715)]),
            );
            b.sheet(&flat, &ring, 0.0014, rim(0.0, 0.0));
            b.within(shift(0.0, -0.093, 0.0), |b| {
                b.set(Mat::Matte, 0x101010);
                engrave(b, "PROTRAN", 0.0055, 0.0014);
            });
        });
        // Two straps hold the unit off the column.
        b.within(f, |b| {
            b.set(Mat::Steel, 0xb4b2ab);
            for y in [-0.07, 0.07] {
                b.block(
                    v3(-0.02, y - 0.012, -0.075),
                    v3(0.02, y + 0.012, -0.045),
                    0.002,
                );
            }
        });
        // Conduit down the column, clamped, whose cables loop to the
        // connectors on the unit's side.
        let conduit = |z: f32| v3(-0.932, 0.930, z);
        b.set(Mat::Matte, 0x17181a);
        let ribs: Vec<(f32, f32)> = (0..40)
            .flat_map(|i| {
                let z = 0.02 * i as f32;
                [(0.0112, z), (0.0135, z + 0.005), (0.0135, z + 0.013)]
            })
            .collect();
        b.lathe(conduit(2.265), Vec3::Z, &ribs, 12);
        b.set(Mat::Steel, 0xb4b2ab);
        for z in [2.29, 2.56, 2.86] {
            b.cylinder(conduit(z), conduit(z + 0.012), 0.0152, 14);
            b.block(v3(-0.924, 0.919, z), v3(-0.900, 0.933, z + 0.012), 0.001);
        }
        b.within(f, |b| {
            for (k, y) in [0.074, 0.046, 0.018].into_iter().enumerate() {
                let k = k as f32;
                let z = -0.027;
                b.set(Mat::Rubber, 0x131415);
                let path = [
                    v3(-0.047 + 0.005 * k, 0.222, -0.033),
                    v3(-0.030, 0.175 - 0.008 * k, -0.026),
                    v3(0.050, 0.150 - 0.008 * k, -0.022),
                    v3(0.102 - 0.007 * k, 0.110, -0.024),
                    v3(0.104 - 0.005 * k, y, z),
                    v3(0.078, y, z),
                ];
                b.tube(&fillet(&path, 0.018, 4), 0.0032, 8);
                b.set(Mat::Alloy, 0xb7964a);
                b.cylinder(v3(0.065, y, z), v3(0.081, y, z), 0.0058, 10);
            }
        });
    });
    for (k, y) in [("test", -0.022), ("acknowledge", -0.056)] {
        let node = c.part(
            &format!("control.warning.{k}"),
            Some(0),
            f * shift(0.026, y, 0.0),
            |b| {
                b.set(Mat::Satin, 0x2b4fc4);
                b.lathe(
                    Vec3::ZERO,
                    Vec3::Z,
                    &[(0.0095, 0.0), (0.009, 0.007), (0.006, 0.0095), (0.0, 0.010)],
                    18,
                );
            },
        );
        c.control(
            &format!("warning.{k}"),
            if k == "test" {
                "Test the track-worker warning"
            } else {
                "Acknowledge the track-worker warning"
            },
            node,
            v3(0.0, 0.0, 0.005),
            v3(0.012, 0.012, 0.009),
            ControlKind::Button,
            Motion::Slide(v3(0.0, 0.0, -0.003)),
        );
    }
    c.part("lamp.warning", Some(0), f, |b| {
        b.set(Mat::LampRed, 0x2a1416);
        b.block(v3(-0.036, 0.062, 0.0012), v3(0.036, 0.078, 0.0016), 0.0);
    });
}

/// Gooseneck beside the hood's left end, which bends toward the operator
/// below the warning unit.
fn microphone(c: &mut Cab) {
    let foot = v3(-0.862, 0.782, 1.752);
    let tip = foot + v3(-0.20, 0.075, 0.148);
    let aim = v3(-0.88, 0.467, -0.12).normalize();
    let node = c.part("control.microphone", Some(0), Affine3A::IDENTITY, |b| {
        let path = fillet(
            &[
                foot,
                foot + v3(0.0, 0.0, 0.138),
                foot + v3(-0.10, 0.022, 0.148),
                tip,
            ],
            0.06,
            8,
        );
        b.set(Mat::Satin, 0x55585b);
        b.tube(&path, 0.0045, 10);
        // Coils of the flexible neck.
        for w in path.windows(2) {
            let n = (w[0].distance(w[1]) / 0.006).ceil() as i32;
            for i in 0..n {
                let q = w[0].lerp(w[1], i as f32 / n as f32);
                let d = (w[1] - w[0]).normalize() * 0.0020;
                b.cylinder(q - d, q + d, 0.0053, 10);
            }
        }
        b.set(Mat::Satin, 0x141516);
        b.lathe(
            tip - aim * 0.012,
            aim,
            &[
                (0.0060, 0.0),
                (0.0070, 0.004),
                (0.0072, 0.018),
                (0.0098, 0.026),
                (0.0102, 0.046),
                (0.0094, 0.047),
                (0.0094, 0.049),
                (0.0102, 0.050),
                (0.0102, 0.074),
                (0.0092, 0.077),
            ],
            20,
        );
        b.set(Mat::Steel, 0x8f9193);
        b.lathe(
            tip + aim * 0.065,
            aim,
            &[(0.0092, 0.0), (0.0084, 0.0025), (0.0, 0.0040)],
            20,
        );
        b.set(Mat::Satin, 0x141516);
        b.lathe(
            foot,
            Vec3::Z,
            &[
                (0.018, 0.0),
                (0.017, 0.006),
                (0.0078, 0.010),
                (0.0070, 0.024),
            ],
            18,
        );
    });
    c.control(
        "microphone",
        "Public address microphone",
        node,
        tip + aim * 0.032,
        v3(0.036, 0.024, 0.018),
        ControlKind::Button,
        Motion::None,
    );
}

/// Radio control head right of the console, with a handset.
fn radio(c: &mut Cab) {
    let n = v3(-0.85, 0.25, 0.46).normalize();
    let right = Vec3::Z.cross(n).normalize();
    let f = Affine3A::from_mat3_translation(
        Mat3::from_cols(right, n.cross(right), n),
        v3(-1.055, -0.265, 1.715),
    );
    c.part("cab.radio", Some(0), f, |b| {
        b.set(Mat::Matte, 0x1c1d1f);
        b.block(v3(-0.095, -0.036, -0.09), v3(0.095, 0.036, 0.0), 0.006);
        b.set(Mat::Matte, 0x0d1512);
        b.block(v3(-0.045, -0.004, 0.0), v3(0.045, 0.024, 0.001), 0.0);
        b.set(Mat::Satin, 0x3a3c3f);
        for i in 0..5 {
            let x = -0.04 + 0.020 * i as f32;
            b.block(
                v3(x - 0.007, -0.024, 0.0),
                v3(x + 0.007, -0.014, 0.004),
                0.001,
            );
        }
        b.set(Mat::Satin, 0x141415);
        for x in [-0.072, 0.072] {
            b.lathe(
                v3(x, 0.0, 0.0),
                Vec3::Z,
                &[(0.012, 0.0), (0.011, 0.016), (0.0, 0.016)],
                18,
            );
        }
        b.set(Mat::LampGreen, 0x1c4a2a);
        b.block(v3(-0.040, 0.004, 0.001), v3(0.010, 0.014, 0.0013), 0.0);
    });
    c.handset(v3(0.62, -0.92, 0.41), -0.5);
    // Post from the desk to the handset's cradle.
    let cradle = c.m.find("cab.cradle").expect("cradle");
    let at = c.m.nodes[cradle].local;
    c.part("cab.cradle.post", Some(0), at, |b| {
        b.set(Mat::Satin, 0x1c1d1f);
        b.block(v3(-0.062, -0.018, -0.245), v3(-0.056, 0.018, 0.10), 0.001);
        b.block(v3(-0.085, -0.028, -0.245), v3(-0.030, 0.028, -0.240), 0.001);
    });
}

/// Shades, the sash across the side window, and what sits on the shelf.
fn small_parts(c: &mut Cab) {
    c.visor(
        "shade",
        "Windshield shade",
        v3(0.70, -0.05, 0.655),
        1.55,
        0.16,
        0.55,
        v3(-1.0, 0.0, 0.12),
    );
    // The visor takes body coordinates; move the node there.
    for name in ["cab.shade.roll", "control.shade"] {
        if let Some(i) = c.m.find(name) {
            let n = &mut c.m.nodes[i];
            if name.starts_with("control") {
                n.local = aim(v3(-0.925, 0.0, 2.885), v3(-1.0, 0.0, 0.10));
            } else {
                n.local = Affine3A::IDENTITY;
            }
        }
    }
    if let Some(i) = c.m.find("cab.shade.roll") {
        let from = aim(v3(0.70, -0.05, 0.655), v3(-1.0, 0.0, 0.12));
        let to = aim(v3(-0.925, 0.0, 2.885), v3(-1.0, 0.0, 0.10));
        c.m.nodes[i].local = to * from.inverse();
    }
    // Upper half of the side window slides down.
    let node = c.part(
        "control.side_window",
        Some(0),
        shift(-1.223, 1.095, 2.33) * turn_z(0.0),
        |b| {
            b.set(Mat::Satin, 0x18191a);
            b.within(turn_z(-0.232), |b| {
                b.block(v3(-0.33, -0.012, -0.02), v3(0.33, 0.010, 0.012), 0.003);
                b.block(v3(-0.012, -0.010, 0.0), v3(0.012, 0.008, 0.48), 0.003);
                b.block(v3(-0.05, -0.024, -0.012), v3(0.05, -0.010, 0.004), 0.003);
            });
        },
    );
    c.control(
        "side_window",
        "Side window",
        node,
        v3(0.0, 0.0, 0.0),
        v3(0.30, 0.09, 0.03),
        ControlKind::Analog,
        Motion::Slide(v3(0.0, 0.0, -0.30)),
    );
    c.part("cab.shelf", Some(0), Affine3A::IDENTITY, |b| {
        // White junction box in the window's lower rear corner.
        b.set(Mat::Satin, 0xdcdcd8);
        b.within(shift(-1.50, 1.115, 1.90) * turn_z(-0.232), |b| {
            b.block(v3(-0.055, -0.05, -0.055), v3(0.055, 0.0, 0.055), 0.006);
        });
        // Two cans of glass cleaner, a box with wing nuts, and tissues.
        for (x, y) in [(-0.79, 0.62), (-0.80, 0.28)] {
            b.set(Mat::Satin, 0x2c4f9a);
            b.cylinder(v3(x, y, 1.752), v3(x, y, 1.90), 0.032, 22);
            b.set(Mat::Alloy, 0xc9c9c6);
            b.lathe(
                v3(x, y, 1.898),
                Vec3::Z,
                &[
                    (0.032, 0.0),
                    (0.030, 0.012),
                    (0.018, 0.024),
                    (0.016, 0.028),
                    (0.0, 0.028),
                ],
                22,
            );
            b.set(Mat::Satin, 0xe8e8e4);
            b.cylinder(v3(x, y, 1.924), v3(x, y, 1.944), 0.011, 14);
            b.set(Mat::Satin, 0xe6e8ee);
            b.within(
                shift(x - 0.0322, y, 1.815) * Affine3A::from_rotation_y(-FRAC_PI_2),
                |b| {
                    b.within(Affine3A::from_rotation_z(-FRAC_PI_2), |b| {
                        for (text, z) in [("Glass", 0.012), ("Cleaner", -0.004)] {
                            let (r, w) = lettering(text, 0.0095);
                            b.within(shift(-w * 0.5, z, 0.0), |b| {
                                b.sheet(
                                    &Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y),
                                    &r,
                                    0.0,
                                    rim(0.0, 0.0),
                                );
                            });
                        }
                    });
                },
            );
        }
        b.set(Mat::Matte, 0x1c1d1f);
        b.block(v3(-0.86, 0.37, 1.752), v3(-0.73, 0.55, 1.80), 0.004);
        b.set(Mat::Steel, 0xc4c1b9);
        for y in [0.42, 0.50] {
            b.cylinder(v3(-0.80, y, 1.80), v3(-0.80, y, 1.815), 0.007, 10);
            b.block(
                v3(-0.803, y - 0.014, 1.808),
                v3(-0.797, y + 0.014, 1.822),
                0.002,
            );
        }
        b.set(Mat::Matte, 0xc9b892);
        b.block(v3(-0.87, -0.06, 1.752), v3(-0.74, 0.18, 1.83), 0.003);
        b.set(Mat::Matte, 0x33291e);
        b.sheet(
            &Flat::new(v3(-0.805, 0.06, 1.830), Vec3::X, Vec3::Y),
            &Region::ellipse(Vec2::ZERO, v2(0.034, 0.068), 24),
            0.0008,
            rim(0.0, 0.0),
        );
        // Label below the stop button.
        b.within(face(false) * shift(0.752, 0.028, 0.0), |b| {
            b.set(Mat::Satin, 0xeed321);
            b.block(v3(-0.026, -0.0115, 0.0), v3(0.026, 0.0115, 0.0006), 0.0);
            for (text, y) in [("PA Script", 0.0045), ("V 3.4", -0.0055)] {
                b.within(shift(0.0, y, 0.0), |b| {
                    b.set(Mat::Satin, 0xeed321);
                    engrave(b, text, 0.0060, 0.0009);
                });
            }
        });
    });
}
