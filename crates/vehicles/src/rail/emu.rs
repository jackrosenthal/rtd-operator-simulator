//! Hyundai Rotem Silverliner V commuter rail cars.
//!
//! Cars run in pairs, back to back: odd cars, and even cars with a
//! pantograph.  Each has a cab at one end.  `s` starts at the coupler face,
//! so the body begins about 0.3 m later.  Heights come from photos of 4001,
//! 4004, 4016, and 4028, and lengths from RTD's 2025 ad guide.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Affine3A, Quat, Vec2, Vec3};
use rtd_core::vehicle::VehicleSpec;

use super::headlight;
use super::hull::{Hull, Nose, Top};
use super::panels::Shell;
use super::pantograph::Pantograph;
use super::truck::{Style, Truck};
use super::{End, coupler, emu_cab, emu_cabin};
use crate::animate::{Input, Key, Path};
use crate::build::{Builder, fillet, rim};
use crate::bus::Detail;
use crate::bus::common::{Glazing, screen_mesh};
use crate::model::{Level, VehicleModel, WiperSpec};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::{Charted, Curve, Flat, Patch};
use crate::region::Region;
use crate::skin::{Chart, SideLayout};

pub const FLOOR: f32 = 1.30;
/// Bottom of the body, and the crease at the height of the floor.
const SILL: f32 = 0.92;
const CREASE: f32 = 1.295;
/// Gutter below the roof edge.
const CORNICE: f32 = 3.52;
/// Outside of the rear wall.
pub const BACK: f32 = 25.62;
const TAIL: f32 = 25.50;
const BARE: u32 = 0xc6c9cb;
const CAP_GRAY: u32 = 0xa3a9ad;
const GATE: u32 = 0x5b5a57;
const INSULATOR: u32 = 0x5e2a24;

/// Opening of each doorway, front to rear.
pub const DOORS: [[f32; 2]; 2] = [[7.365, 8.635], [17.335, 18.605]];
pub const DOOR_TOP: f32 = 3.312;

/// Glass in front of the engineer, on the right.
pub const GLASS: [Vec2; 2] = [Vec2::new(-1.325, 2.20), Vec2::new(-0.605, 3.065)];
const GLAZING: Glazing = Glazing {
    glass: GLASS,
    radii: [0.12; 4],
    gasket: 0.055,
    divided: false,
    shade: 0.0,
};
/// Recess of the end door: half its width, top, and depth.
const RECESS: (f32, f32, f32) = (0.47, 3.40, 0.24);

pub const PANTOGRAPH: Pantograph = Pantograph {
    base: Vec3::new(0.0, 0.0, 4.32),
    lower: 1.75,
    upper: 2.0,
    head: -0.35,
    reach: [4.75, 7.2],
    width: 1.95,
};
/// `s` of the pantograph's hinge.
pub const PANTOGRAPH_AT: f32 = 22.9;

pub fn hull() -> Hull {
    Hull {
        nose: Nose {
            face: Curve::new(&[(0.9, 0.30), (3.4, 0.30), (3.6, 0.33)]),
            bow: 0.05,
            half: 1.555,
            round: 0.11,
            full: 0.62,
        },
        half_width: 1.6,
        side: Curve::new(&[(0.9, 0.0)]),
        eave: 3.55,
        edge: Vec2::new(0.31, 0.36),
        crown: 0.10,
        tail: TAIL,
        turned: None,
    }
}

fn window(s: [f32; 2], z: [f32; 2]) -> Window {
    Window {
        radius: 0.11,
        frame: 0.042,
        ..Window::new(s, z, Pane::Fixed)
    }
}

/// Window ahead of the empty half of the front.
fn left_window() -> Window {
    Window {
        radius: 0.12,
        frame: 0.055,
        ..window([-GLASS[1].x, -GLASS[0].x], [GLASS[0].y, GLASS[1].y])
    }
}

pub fn shell() -> Shell {
    let mut windows = vec![Window {
        radius: 0.13,
        frame: 0.075,
        ..window([0.79, 1.34], [2.194, 3.026])
    }];
    for (a, b) in [
        (2.2, 2.89),
        (3.145, 4.54),
        (4.79, 6.19),
        (9.76, 11.16),
        (11.41, 12.81),
        (13.06, 14.46),
        (14.71, 16.11),
        (20.37, 21.76),
        (22.02, 23.42),
        (23.67, 25.07),
    ] {
        windows.push(window([a, b], [2.263, 3.009]));
    }
    let doors = DOORS
        .map(|[a, b]| Region::rounded(v2(a, FLOOR), v2(b, DOOR_TOP), 0.06, 3))
        .to_vec();
    let up = |s: f32| [v2(s, SILL), v2(s, CORNICE)];
    let mut seams = vec![up(0.585)];
    // The upper crease runs between the doors.
    for (a, b) in [(0.6, 7.30), (8.70, 17.27), (18.67, TAIL)] {
        seams.push([v2(a, 3.105), v2(b, 3.105)]);
    }
    let side = SideLayout {
        windows,
        doors,
        arches: vec![],
        cuts: vec![],
        panes: vec![],
        seams,
    };
    let segs = 6;
    let glass = Region::rounded(GLASS[0], GLASS[1], 0.12, segs);
    Shell {
        hull: hull(),
        skirt: vec![(0.35, SILL), (TAIL, SILL)],
        right: side.clone(),
        left: side,
        front_cuts: vec![
            glass,
            left_window().opening(segs),
            Region::rect(v2(-RECESS.0, SILL + 0.24), v2(RECESS.0, RECESS.1)),
        ],
        front_seams: vec![],
        front_bottom: SILL,
        roof_cuts: vec![],
    }
}

/// Whether a car carries a pantograph.
pub fn collects(number: u32) -> bool {
    number.is_multiple_of(2)
}

pub fn build(spec: &VehicleSpec, number: u32, detail: Detail) -> VehicleModel {
    let shell = shell();
    let mut m = VehicleModel {
        id: spec.id.clone(),
        length: spec.length,
        sheet: Some(shell.hull.sheet(spec.length)),
        ..Default::default()
    };
    let body = m.node("body", None, Affine3A::IDENTITY);
    shell.declare(&mut m, body);
    let end = End {
        root: body,
        lead: true,
        detail,
    };
    end.part(&mut m, "shell", Level::Far, Affine3A::IDENTITY, |b| {
        shell.paint(b);
        exterior(b, &shell);
    });
    end.part(&mut m, "roof", Level::Far, Affine3A::IDENTITY, |b| {
        roof(b, &shell.hull, collects(number));
    });
    end.part(&mut m, "front", Level::Near, Affine3A::IDENTITY, |b| {
        front(b, &shell.hull);
    });
    lamps(&mut m, end, &shell.hull);
    signs(&mut m, end, &shell.hull);
    doors(&mut m, end, &shell, spec);
    wipers(&mut m, end, &shell.hull);
    coupler::commuter(&mut m, end);
    if collects(number) {
        // The knee points toward the joint.
        let back = m.node(
            "pantograph.seat",
            Some(body),
            shift(-PANTOGRAPH_AT, 0.0, 0.0) * turn_z(PI),
        );
        PANTOGRAPH.build(&mut m, detail, back);
    }
    trucks(&mut m, spec, detail, body);
    emu_cab::build(&mut m, end, &shell);
    emu_cabin::build(&mut m, end, &shell, spec);
    m.interior = emu_cabin::interior(spec);
    let art = (detail == Detail::Player).then(emu_cab::artwork);
    m.images = emu_cabin::images(art);
    m
}

fn trucks(m: &mut VehicleModel, spec: &VehicleSpec, detail: Detail, body: usize) {
    let s: Vec<f32> = spec.axles.iter().map(|a| a.offset).collect();
    for (name, [a, b], gain) in [("truck.0", [0, 1], 1.0), ("truck.1", [2, 3], -1.0)] {
        let half = (s[b] - s[a]) * 0.5;
        Truck {
            name,
            parent: body,
            x: -(s[a] + s[b]) * 0.5,
            axles: [(a, half), (b, -half)],
            radius: spec.axles[a].wheel_radius,
            spin: 1.0,
            style: Style::Commuter,
        }
        .build(m, detail, (Input::Steer, gain));
    }
}

fn exterior(b: &mut Builder, shell: &Shell) {
    let h = &shell.hull;
    shell.windows(b);
    let mask = h.mask();
    GLAZING.build(b, &mask);
    left_window().build(b, &mask);
    back(b, h);
    underframe(b);
    // Gray cap over the front, above the gutter.
    b.set(Mat::Gloss, CAP_GRAY);
    let from = CORNICE - 0.015;
    let zs: Vec<f32> = (0..=8)
        .map(|i| from + (h.rim() - from) * i as f32 / 8.0)
        .collect();
    let edge = |z: f32| h.corner(z);
    let mut p: Vec<Vec2> = zs.iter().map(|&z| v2(edge(z).y, z)).collect();
    p.extend(zs.iter().rev().map(|&z| v2(-edge(z).y, z)));
    let thick = rim(0.003, 0.012);
    b.sheet(&mask, &Region::polygon(p), 0.010, thick);
    for right in [true, false] {
        let mut p: Vec<Vec2> = zs.iter().map(|&z| v2(edge(z).x, z)).collect();
        p.extend([v2(0.76, h.rim()), v2(0.76, from)]);
        b.sheet(&h.wall(right), &Region::polygon(p), 0.010, thick);
    }
    let segs = b.segs(8, 2);
    let brow = Region::polygon(h.roof_outline(segs))
        .intersect(&Region::rect(v2(-0.76, -2.0), v2(0.0, 2.0)));
    b.sheet(&Top(h), &brow, 0.010, thick);
    if b.detail < 0.2 {
        b.set(Mat::Satin, 0x2b2d2f);
        b.sheet(
            &mask,
            &Region::rect(v2(-RECESS.0, SILL + 0.24), v2(RECESS.0, RECESS.1)),
            -0.01,
            rim(0.0, 0.0),
        );
        return;
    }
    for right in [true, false] {
        side(b, h, right);
    }
}

fn side(b: &mut Builder, h: &Hull, right: bool) {
    let p = h.wall(right);
    // Thicker plate along the floor.
    b.set(Mat::Paint, 0xffffff);
    b.sheet(
        &p,
        &Region::rect(v2(0.60, SILL + 0.004), v2(TAIL, CREASE - 0.006)),
        0.012,
        rim(0.003, 0.012),
    );
    // Gutter below the roof.
    b.sheet(
        &p,
        &Region::rect(v2(0.77, CORNICE - 0.012), v2(TAIL, CORNICE + 0.016)),
        0.020,
        rim(0.006, 0.020),
    );
    // Rounded steel frame of each doorway.
    let segs = b.segs(5, 1);
    for [a, c] in DOORS {
        let inner = Region::rounded(v2(a, FLOOR), v2(c, DOOR_TOP), 0.06, segs);
        let outer = Region::rounded(
            v2(a - 0.045, FLOOR - 0.004),
            v2(c + 0.045, DOOR_TOP + 0.05),
            0.09,
            segs,
        );
        b.set(Mat::Steel, 0xc2c0ba);
        b.sheet(&p, &outer.minus(&inner), 0.007, rim(0.002, 0.045));
    }
    if b.detail < 0.35 {
        return;
    }
    let panel = |b: &mut Builder, lo: Vec2, size: Vec2, mat: Mat, color: u32, lift: f32| {
        b.set(mat, color);
        b.sheet(
            &p,
            &Region::rounded(lo, lo + size, 0.008, 2),
            lift,
            rim(0.0015, lift),
        );
    };
    // Recessed grab handles near the ends.
    for s in [0.74, 24.36] {
        panel(b, v2(s, 1.385), v2(0.68, 0.18), Mat::Steel, 0xa9a7a1, 0.004);
        panel(
            b,
            v2(s + 0.03, 1.415),
            v2(0.62, 0.12),
            Mat::Matte,
            0x55534e,
            0.0046,
        );
        let q = |s: f32, z: f32, out: f32| p.above(v2(s, z), out);
        b.set(Mat::Steel, 0xd0cec8);
        b.tube(
            &fillet(
                &[
                    q(s + 0.07, 1.475, 0.0),
                    q(s + 0.09, 1.475, 0.035),
                    q(s + 0.59, 1.475, 0.035),
                    q(s + 0.61, 1.475, 0.0),
                ],
                0.015,
                3,
            ),
            0.0095,
            8,
        );
    }
    // Louvers of the traction equipment.
    for (s, w, z, high) in [
        (1.76, 0.36, 1.38, 0.17),
        (5.0, 0.24, 1.36, 0.30),
        (20.75, 0.24, 1.36, 0.30),
    ] {
        panel(b, v2(s, z), v2(w, high), Mat::Steel, 0xb7b5af, 0.005);
        b.set(Mat::Matte, 0x3a3935);
        let n = (high / 0.028) as i32;
        for k in 0..n {
            let y = z + 0.018 + (high - 0.03) * k as f32 / n as f32;
            b.sheet(
                &p,
                &Region::rect(v2(s + 0.02, y), v2(s + w - 0.02, y + 0.011)),
                0.0056,
                rim(0.0, 0.0),
            );
        }
    }
    for (k, [a, c]) in DOORS.into_iter().enumerate() {
        // Push buttons in a steel plate, the crew switch box, and an access
        // hatch behind each doorway; the lamps stand on the other side.
        let s = c + 0.16;
        panel(b, v2(s, 2.28), v2(0.12, 0.23), Mat::Steel, 0xbfbdb6, 0.006);
        for z in [2.345, 2.445] {
            b.within(
                aim(p.above(v2(s + 0.06, z), 0.005), p.normal(v2(s, z))),
                |b| {
                    b.set(Mat::Chrome, 0xb9b7b0);
                    b.lathe(
                        Vec3::ZERO,
                        Vec3::X,
                        &[(0.040, 0.0), (0.038, 0.007), (0.030, 0.008)],
                        20,
                    );
                    b.set(Mat::Matte, 0x33342f);
                    b.lathe(
                        Vec3::ZERO,
                        Vec3::X,
                        &[(0.030, 0.004), (0.027, 0.013), (0.0, 0.014)],
                        20,
                    );
                },
            );
        }
        panel(
            b,
            v2(s + 0.20, 2.17),
            v2(0.25, 0.27),
            Mat::Paint,
            0xffffff,
            0.004,
        );
        let s = a - if k == 0 { 0.44 } else { 0.42 };
        panel(b, v2(s, 1.56), v2(0.14, 0.26), Mat::Steel, 0x9d9b95, 0.005);
        panel(
            b,
            v2(s + 0.045, 1.66),
            v2(0.045, 0.11),
            Mat::Matte,
            0xa02420,
            0.010,
        );
        panel(
            b,
            v2(s - 0.22, 1.54),
            v2(0.16, 0.18),
            Mat::Paint,
            0xffffff,
            0.004,
        );
        // Black guard of the lamps.
        let s = c + 0.60;
        panel(b, v2(s, 2.80), v2(0.075, 0.26), Mat::Matte, 0x1b1b1a, 0.012);
    }
    // Side camera housing behind the cab.
    let at = v2(1.72, 3.30);
    b.within(aim(p.above(at, 0.0), p.normal(at)), |b| {
        b.set(Mat::Gloss, CAP_GRAY);
        b.block(v3(-0.02, -0.12, -0.045), v3(0.075, 0.12, 0.045), 0.035);
        b.set(Mat::Matte, 0x111111);
        b.block(v3(0.02, -0.123, -0.018), v3(0.05, -0.118, 0.018), 0.003);
    });
}

/// Rounded rear corners, and the end wall with the passage's bellows.
fn back(b: &mut Builder, h: &Hull) {
    let n = b.segs(4, 1);
    let depth = BACK - TAIL;
    for right in [true, false] {
        let p = h.wall(right);
        let mut zs = vec![SILL, 2.0, h.eave];
        let k = b.segs(6, 2);
        zs.extend((1..=k).map(|i| h.eave + (h.rim() - h.eave) * i as f32 / k as f32));
        let rows: Vec<Vec<Vec3>> = zs
            .iter()
            .map(|&z| {
                let q = v2(TAIL - 0.02, z);
                let (at, out) = (p.at(q), p.normal(q));
                (0..=n)
                    .map(|i| {
                        let (sin, cos) = (FRAC_PI_2 * i as f32 / n as f32).sin_cos();
                        let at = at - out * depth * (1.0 - cos);
                        v3(-TAIL - depth * sin, at.y, at.z)
                    })
                    .collect()
            })
            .collect();
        let rows = if right {
            rows
        } else {
            rows.into_iter()
                .map(|r| r.into_iter().rev().collect())
                .collect()
        };
        b.set(Mat::Gloss, BARE);
        b.grid(&rows, |_, _| Vec2::ZERO);
    }
    b.set(Mat::Matte, 0x222324);
    let f = Flat::new(v3(-BACK + 0.004, 0.0, 0.0), Vec3::NEG_Y, Vec3::Z);
    let wall = Region::points(&[
        (-1.49, SILL),
        (1.49, SILL),
        (1.49, 3.55),
        (1.36, 3.72),
        (1.10, 3.80),
        (-1.10, 3.80),
        (-1.36, 3.72),
        (-1.49, 3.55),
    ]);
    let hole = Region::rect(v2(-0.46, FLOOR), v2(0.46, 3.32));
    b.sheet(&f, &wall.minus(&hole), 0.0, rim(0.0, 0.0));
    // The roof ends in a short lip over the wall.
    b.set(Mat::Gloss, BARE);
    b.block(v3(-BACK, -1.24, 3.78), v3(-TAIL + 0.02, 1.24, 3.93), 0.03);
    // Bellows out to the coupler line.
    let rings = if b.detail > 0.35 { 4 } else { 1 };
    let pitch = (25.95 - BACK) / rings as f32;
    b.set(Mat::Rubber, 0x1c1c1d);
    for i in 0..rings {
        let x = -BACK - pitch * i as f32;
        for (min, max) in [
            (v3(x - pitch, -0.66, FLOOR - 0.06), v3(x, -0.55, 3.50)),
            (v3(x - pitch, 0.55, FLOOR - 0.06), v3(x, 0.66, 3.50)),
            (v3(x - pitch, -0.66, 3.40), v3(x, 0.66, 3.50)),
        ] {
            b.block(min, max, if rings > 1 { 0.035 } else { 0.0 });
        }
    }
    b.set(Mat::Steel, 0x8e8c86);
    b.block(v3(-25.95, -0.50, FLOOR - 0.02), v3(-BACK, 0.50, FLOOR), 0.0);
    if b.detail < 0.35 {
        return;
    }
    // Dark windows beside the passage.
    b.mirrored(|b| {
        b.set(Mat::Rubber, RUBBER);
        b.block(v3(-BACK - 0.012, 0.74, 2.24), v3(-BACK, 1.32, 3.02), 0.01);
        b.set(Mat::Satin, 0x15181a);
        b.block(v3(-BACK - 0.014, 0.79, 2.29), v3(-BACK, 1.27, 2.97), 0.01);
    });
    // Each car brings half of the chains across the gap.
    for z in [1.80, 2.16] {
        b.mirrored(|b| {
            chain(
                b,
                v3(-TAIL - 0.04, 1.50, z),
                v3(-25.95, 1.50, z - 0.045),
                0.0,
            );
        });
    }
}

/// Chain between two points, in a gray sleeve when it sags.
fn chain(b: &mut Builder, from: Vec3, to: Vec3, sag: f32) {
    let steps = if sag > 0.0 { b.segs(14, 4) } else { 2 };
    let at = |t: f32| from.lerp(to, t) - Vec3::Z * sag * 4.0 * t * (1.0 - t);
    let path: Vec<Vec3> = (0..=steps).map(|i| at(i as f32 / steps as f32)).collect();
    if sag > 0.0 {
        b.set(Mat::Rubber, 0x6d7072);
        let n = path.len();
        b.tube(&path[1..n - 1], 0.017, 8);
        b.set(Mat::Steel, 0xb5b3ad);
        b.tube(&path[..2], 0.006, 6);
        b.tube(&path[n - 2..], 0.006, 6);
    } else {
        b.set(Mat::Steel, 0xa8a59e);
        if b.detail < 0.6 {
            b.tube(&path, 0.008, 6);
            return;
        }
        let long = from.distance(to);
        let links = (long / 0.034) as i32;
        let d = (to - from).normalize();
        let side = d.cross(Vec3::Z).normalize();
        for i in 0..links {
            let c = at((i as f32 + 0.5) / links as f32);
            let out = if i % 2 == 0 { Vec3::Z } else { side };
            let ring: Vec<Vec3> = (0..=8)
                .map(|k| {
                    let (sin, cos) = (k as f32 / 8.0 * 2.0 * PI).sin_cos();
                    c + d * 0.022 * cos + out * 0.011 * sin
                })
                .collect();
            b.tube(&ring, 0.0035, 5);
        }
    }
}

/// Boxes hung below the floor.
fn underframe(b: &mut Builder) {
    b.set(Mat::Matte, 0x1b1a19);
    b.block(v3(-25.4, -1.50, 0.80), v3(-0.75, 1.50, 1.0), 0.0);
    // Equipment: `s` range, half width, bottom, and color.
    for (k, (s0, s1, y, z, color)) in [
        (6.35, 7.25, 1.42, 0.42, 0x3c3b38),
        (7.45, 8.95, 1.40, 0.36, 0x2a2927),
        (9.15, 11.25, 1.45, 0.32, 0x45443f),
        (11.45, 13.75, 1.45, 0.30, 0x383734),
        (13.95, 15.35, 1.38, 0.40, 0x4b4a45),
        (15.55, 17.05, 1.45, 0.34, 0x343330),
        (17.25, 18.45, 1.40, 0.40, 0x403f3b),
        (18.6, 19.5, 1.30, 0.46, 0x2b2a28),
    ]
    .into_iter()
    .enumerate()
    {
        b.set(Mat::Matte, color);
        b.block(
            v3(-s1, -y, z),
            v3(-s0, y, 0.84),
            if b.detail > 0.35 { 0.02 } else { 0.0 },
        );
        if b.detail < 0.35 {
            continue;
        }
        b.mirrored(|b| {
            if k % 2 == 0 {
                // Cooling fins.
                b.set(Mat::Matte, 0x24231f);
                let n = ((s1 - s0) / 0.09) as i32;
                for i in 1..n {
                    let s = s0 + 0.09 * i as f32;
                    b.block(
                        v3(-s - 0.012, y - 0.005, z + 0.06),
                        v3(-s + 0.012, y + 0.022, 0.76),
                        0.0,
                    );
                }
            } else {
                // Covers with latches.
                b.set(Mat::Matte, 0x55534d);
                let n = ((s1 - s0) / 0.72).round().max(1.0) as i32;
                let w = (s1 - s0) / n as f32;
                for i in 0..n {
                    let s = s0 + w * i as f32;
                    b.block(
                        v3(-s - w + 0.03, y - 0.005, z + 0.05),
                        v3(-s - 0.03, y + 0.010, 0.78),
                        0.006,
                    );
                    b.block(
                        v3(-s - w * 0.5 - 0.03, y, z + 0.07),
                        v3(-s - w * 0.5 + 0.03, y + 0.024, z + 0.11),
                        0.004,
                    );
                }
            }
        });
    }
    if b.detail < 0.35 {
        return;
    }
    // Air reservoir, conduits, and crew ladders below the front doors.
    b.set(Mat::Matte, 0x5a5852);
    b.cylinder(v3(-15.4, -1.12, 0.60), v3(-13.9, -1.12, 0.60), 0.17, 18);
    b.mirrored(|b| {
        b.set(Mat::Matte, 0x2e2d2a);
        for (y, z, r) in [(1.36, 0.88, 0.028), (1.28, 0.90, 0.020)] {
            b.tube(&[v3(-6.2, y, z), v3(-19.7, y, z)], r, 8);
        }
        b.set(Mat::Steel, 0x8f8d86);
        for s in [7.70, 18.30] {
            for d in [0.0, 0.42] {
                b.block(
                    v3(-s - d - 0.02, 1.50, 0.34),
                    v3(-s - d + 0.02, 1.535, 0.95),
                    0.004,
                );
            }
            for z in [0.36, 0.62] {
                b.block(v3(-s - 0.42, 1.44, z), v3(-s, 1.55, z + 0.02), 0.004);
            }
        }
    });
}

/// Everything on the cab end besides glass, lamps, and signs.
fn front(b: &mut Builder, h: &Hull) {
    let mask = h.mask();
    let face = |y: f32, z: f32| mask.at(v2(y, z));
    let fine = b.detail > 0.35;
    // Walls of the doorway's recess, and the door.
    let x0 = face(0.0, 2.0).x + 0.002;
    let x1 = x0 - RECESS.2;
    let (z0, z1) = (SILL + 0.24, RECESS.1);
    b.set(Mat::Steel, 0xa9a69f);
    for side in [-1.0f32, 1.0] {
        let y = side * RECESS.0;
        let x0 = face(y, 2.0).x;
        let q = [v3(x0, y, z0), v3(x1, y, z0), v3(x1, y, z1), v3(x0, y, z1)];
        if side > 0.0 {
            b.quad([q[1], q[0], q[3], q[2]]);
        } else {
            b.quad(q);
        }
    }
    let r = RECESS.0;
    b.quad([v3(x0, -r, z1), v3(x0, r, z1), v3(x1, r, z1), v3(x1, -r, z1)]);
    let door = Flat::new(v3(x1, 0.0, 0.0), Vec3::Y, Vec3::Z);
    let pane = Window {
        radius: 0.19,
        frame: 0.05,
        ..window([-0.275, 0.275], [2.17, 3.10])
    };
    // Bare steel, with the livery's logo behind the chains.
    let skin = Charted {
        patch: door,
        chart: Chart::Front,
        origin: Vec2::ZERO,
        along: 1.0,
    };
    b.set(Mat::Paint, 0xffffff);
    b.sheet(
        &skin,
        &Region::rect(v2(-r, z0), v2(r, z1)).minus(&pane.opening(b.segs(6, 1))),
        0.0,
        rim(0.0, 0.0),
    );
    pane.build(b, &door);
    if fine {
        // Edge of the leaf, latches, and hinges.
        let leaf =
            |d: f32| Region::rounded(v2(-0.40 + d, 1.29 + d), v2(0.40 - d, 3.31 - d), 0.05, 4);
        b.set(Mat::Matte, 0x4d4b46);
        b.sheet(&door, &leaf(0.0).minus(&leaf(0.007)), 0.002, rim(0.0, 0.0));
        b.set(Mat::Chrome, 0xc4c2bb);
        for z in [1.52, 3.12] {
            b.within(aim(v3(x1, -0.34, z), Vec3::X), |b| {
                b.lathe(
                    Vec3::ZERO,
                    Vec3::X,
                    &[
                        (0.036, 0.0),
                        (0.034, 0.010),
                        (0.012, 0.014),
                        (0.012, 0.045),
                        (0.0, 0.046),
                    ],
                    18,
                );
                b.block(v3(0.035, -0.010, -0.10), v3(0.052, 0.012, 0.012), 0.005);
            });
        }
        for z in [1.55, 2.25, 3.05] {
            b.cylinder(
                v3(x1 + 0.01, 0.405, z),
                v3(x1 + 0.01, 0.405, z + 0.12),
                0.011,
                8,
            );
        }
    }
    // Grab bars and chains on the posts beside the recess.
    for side in [-1.0f32, 1.0] {
        let y = side * 0.525;
        let x = face(y, 2.5).x;
        b.set(Mat::Steel, 0xc6c4bd);
        b.tube(
            &fillet(
                &[
                    v3(x, y, 2.98),
                    v3(x + 0.06, y, 2.98),
                    v3(x + 0.06, y, 2.18),
                    v3(x, y, 2.18),
                ],
                0.025,
                3,
            ),
            0.0095,
            8,
        );
        if fine {
            for z in [2.98, 2.18] {
                b.lathe(
                    v3(x, y, z),
                    Vec3::X,
                    &[(0.026, 0.0), (0.024, 0.008), (0.0, 0.010)],
                    12,
                );
            }
        }
    }
    let x = face(0.5, 2.0).x + 0.015;
    for z in [2.20, 1.93, 1.66] {
        chain(b, v3(x, -0.49, z), v3(x, 0.49, z), 0.17);
    }
    gates(b, h);
    // Drip rails beside the doorway.
    b.set(Mat::Steel, 0xb8b6af);
    for side in [-1.0f32, 1.0] {
        let (a, c) = (side * 0.56, side * 1.48);
        b.sheet(
            &mask,
            &Region::rect(v2(a.min(c), 3.445), v2(a.max(c), 3.475)),
            0.022,
            rim(0.004, 0.022),
        );
    }
    // Hoods over the lamps in the middle of the cap.
    b.set(Mat::Gloss, CAP_GRAY);
    b.block(v3(-0.80, -0.315, 3.555), v3(-0.262, 0.315, 3.885), 0.05);
    // Step, and its white bar with bolts.
    b.set(Mat::Steel, 0x8a8881);
    b.block(v3(-0.42, -0.50, 1.105), v3(-0.075, 0.50, 1.125), 0.004);
    b.set(Mat::Gloss, 0xdcdcd8);
    b.block(v3(-0.115, -0.64, 0.985), v3(-0.065, 0.64, 1.115), 0.006);
    b.set(Mat::Matte, 0x23221f);
    b.block(v3(-0.60, -0.62, 0.955), v3(-0.12, 0.62, 1.08), 0.0);
    if fine {
        b.set(Mat::Steel, 0x9c9a93);
        for i in 0..14 {
            for z in [1.025, 1.08] {
                let y = -0.60 + 1.2 * i as f32 / 13.0;
                b.lathe(
                    v3(-0.065, y, z),
                    Vec3::X,
                    &[(0.008, 0.0), (0.007, 0.004), (0.0, 0.005)],
                    8,
                );
            }
        }
        // Raised pattern of the step.
        b.set(Mat::Steel, 0xa3a199);
        for i in 0..9 {
            for k in 0..4 {
                let (y, x) = (-0.45 + 0.11 * i as f32, -0.38 + 0.085 * k as f32);
                let turn = if (i + k) % 2 == 0 { 0.7 } else { -0.7 };
                b.within(shift(x, y, 1.125) * turn_z(turn), |b| {
                    b.block(v3(-0.017, -0.004, 0.0), v3(0.017, 0.004, 0.002), 0.0);
                });
            }
        }
    }
    below(b, h);
}

/// Hinged gates that close the gap to another cab, folded against the front.
fn gates(b: &mut Builder, h: &Hull) {
    let mask = h.mask();
    let x = |y: f32| mask.at(v2(y, 1.8)).x;
    for side in [-1.0f32, 1.0] {
        let bar = |b: &mut Builder, z: f32| {
            b.set(Mat::Steel, GATE);
            let (a, c) = (
                v3(x(0.62) + 0.015, side * 0.62, z),
                v3(x(1.5) + 0.075, side * 1.56, z),
            );
            let section = [
                v2(-0.028, -0.055),
                v2(0.028, -0.055),
                v2(0.028, 0.055),
                v2(-0.028, 0.055),
            ];
            b.pipe(&[a, c], &section, false);
            if b.detail > 0.6 {
                b.set(Mat::Steel, 0x8d8a83);
                for t in [0.05, 0.2, 0.62, 0.8, 0.95] {
                    let q = a.lerp(c, t) + v3(0.027, 0.0, 0.0);
                    for d in [-0.03, 0.03] {
                        b.lathe(
                            q + v3(0.0, 0.0, d),
                            Vec3::X,
                            &[(0.007, 0.0), (0.006, 0.004), (0.0, 0.005)],
                            6,
                        );
                    }
                }
            }
        };
        bar(b, 2.02);
        bar(b, 1.42);
        b.set(Mat::Steel, 0x6b6964);
        let y = side * 1.60;
        b.block(
            v3(x(1.5) + 0.045, y - 0.055, 1.19),
            v3(x(1.5) + 0.105, y + 0.055, 2.14),
            0.006,
        );
        // Hinges on the corner post.
        b.set(Mat::Matte, 0x2a2926);
        for z in [1.42, 2.02] {
            let y = side * 1.56;
            b.block(
                v3(x(1.5) - 0.10, y - 0.035, z - 0.045),
                v3(x(1.5) + 0.06, y + 0.035, z + 0.045),
                0.01,
            );
        }
    }
}

/// Stirrups, skirt, and plow below the front.
fn below(b: &mut Builder, h: &Hull) {
    let mask = h.mask();
    for side in [-1.0f32, 1.0] {
        let q = |y: f32, z: f32| {
            let p = mask.at(v2(side * y, SILL + 0.08));
            v3(p.x + 0.02, p.y, z)
        };
        b.set(Mat::Steel, 0xb9b6ae);
        let path = [q(0.78, 1.0), q(0.78, 0.74), q(1.24, 0.74), q(1.24, 1.0)];
        b.tube(&fillet(&path, 0.04, 3), 0.011, 8);
        // Side step below the cab.
        let y = side * 1.56;
        let path = [
            v3(-0.72, y, 0.93),
            v3(-0.72, y, 0.50),
            v3(-1.10, y, 0.50),
            v3(-1.10, y, 0.93),
        ];
        b.tube(&fillet(&path, 0.03, 3), 0.012, 8);
        b.set(Mat::Matte, 0x100f0f);
        b.block(
            v3(-0.62, (side * 0.72).min(side * 1.42), 0.44),
            v3(-0.44, (side * 0.72).max(side * 1.42), 0.93),
            0.0,
        );
    }
    b.set(Mat::Matte, 0x161514);
    // Plow: a curved blade, lowest in the middle.
    let rows: Vec<Vec<Vec3>> = [(0.62, 0.46), (0.52, 0.32), (0.40, 0.17), (0.36, 0.14)]
        .iter()
        .map(|&(s, z)| {
            (0..=8)
                .map(|i| {
                    let t = 1.0 - i as f32 / 4.0;
                    v3(-s - 0.14 * t * t, 1.32 * t, z + 0.03 * t * t)
                })
                .collect()
        })
        .collect();
    b.grid(&rows, |_, _| Vec2::ZERO);
    let back: Vec<Vec<Vec3>> = rows.iter().rev().cloned().collect();
    b.grid(&back, |_, _| Vec2::ZERO);
    b.block(v3(-0.80, -1.30, 0.40), v3(-0.62, 1.30, 0.50), 0.01);
}

fn lamps(m: &mut VehicleModel, end: End, h: &Hull) {
    // Center, radius of the bezel, and distance of the face from the skin.
    let mask = h.mask();
    let twin = |side: f32| v3(-0.262, side * 0.135, 3.72);
    let ditch = |side: f32| {
        let q = v2(side * 1.05, 1.63);
        (mask.above(q, 0.004), mask.normal(q))
    };
    let red = |side: f32| {
        let q = v2(side * 1.33, 3.66);
        (mask.above(q, 0.012), mask.normal(q))
    };
    let bezel = |b: &mut Builder, at: Vec3, n: Vec3, r: f32, inner: u32| {
        b.set(Mat::Steel, 0xc9c7c1);
        b.lathe(
            at,
            n,
            &[
                (r + 0.032, -0.02),
                (r + 0.032, 0.008),
                (r + 0.026, 0.014),
                (r + 0.004, 0.014),
                (r, 0.004),
            ],
            30,
        );
        b.set(Mat::Chrome, inner);
        b.lathe(
            at,
            n,
            &[
                (r, 0.006),
                (r * 0.75, -0.022),
                (r * 0.4, -0.045),
                (0.0, -0.05),
            ],
            26,
        );
    };
    end.part(m, "front.lamps", Level::Mid, Affine3A::IDENTITY, |b| {
        for side in [-1.0f32, 1.0] {
            bezel(b, twin(side), Vec3::X, 0.082, 0xe2e4e6);
            let (at, n) = ditch(side);
            bezel(b, at, n, 0.080, 0xdadcde);
            let (at, n) = red(side);
            bezel(b, at, n, 0.066, 0x4a1512);
        }
        b.set(Mat::Lens, 0xffffff);
        for side in [-1.0f32, 1.0] {
            let (at, n) = ditch(side);
            for (at, n) in [(twin(side), Vec3::X), (at, n)] {
                b.lathe(at, n, &[(0.080, 0.007), (0.05, 0.013), (0.0, 0.016)], 22);
            }
        }
    });
    let bulb = |b: &mut Builder, at: Vec3, n: Vec3, r: f32| {
        b.lathe(
            at - n * 0.03,
            n,
            &[(r, 0.0), (r * 0.7, 0.014), (0.0, 0.02)],
            16,
        );
    };
    let low = end.lamp(m, "lamp.low_beam", Mat::LampHeadlight, 0xf4f2ea, |b| {
        bulb(b, twin(1.0), Vec3::X, 0.045);
    });
    let high = end.lamp(m, "lamp.high_beam", Mat::LampHeadlight, 0xf4f2ea, |b| {
        bulb(b, twin(-1.0), Vec3::X, 0.045);
    });
    let node = end.lamp(m, "lamp.ditch", Mat::LampHeadlight, 0xf4f2ea, |b| {
        for side in [-1.0f32, 1.0] {
            let (at, n) = ditch(side);
            bulb(b, at, n, 0.045);
        }
    });
    end.lamp(m, "lamp.end", Mat::LampRed, RED, |b| {
        for side in [-1.0f32, 1.0] {
            let (at, n) = red(side);
            b.lathe(at, n, &[(0.066, 0.006), (0.05, 0.016), (0.0, 0.022)], 24);
        }
    });
    m.beams.extend([
        headlight(low, "lamp.low_beam", twin(1.0), -0.035, 0.0, 45_000.0),
        headlight(high, "lamp.high_beam", twin(-1.0), -0.018, 0.0, 120_000.0),
    ]);
    for side in [-1.0f32, 1.0] {
        let at = ditch(side).0 + Vec3::X * 0.05;
        m.beams.push(headlight(
            node,
            "lamp.ditch",
            at,
            -0.03,
            side * 0.12,
            30_000.0,
        ));
    }
    // Amber, green, and blue lamps beside each doorway.
    for (index, right) in [true, false, true, false].into_iter().enumerate() {
        let p = h.wall(right);
        let s = DOORS[index / 2][1] + 0.6375;
        for (name, z, mat, color) in [
            (
                format!("lamp.door.{index}"),
                3.005,
                Mat::LampAmber,
                0x8a5a14,
            ),
            (
                format!("lamp.closed.{index}"),
                2.93,
                Mat::LampGreen,
                0x1d5a34,
            ),
            (
                format!("lamp.access.{index}"),
                2.855,
                Mat::LampBlue,
                0x1c3a78,
            ),
        ] {
            end.lamp_named(m, &name, mat, color, |b| {
                b.sheet(
                    &p,
                    &Region::rounded(v2(s - 0.024, z - 0.026), v2(s + 0.024, z + 0.026), 0.01, 2),
                    0.018,
                    rim(0.004, 0.008),
                );
            });
        }
    }
}

fn signs(m: &mut VehicleModel, end: End, h: &Hull) {
    let mask = h.mask();
    let frame = |b: &mut Builder, p: &dyn Patch, lo: Vec2, hi: Vec2, r: f32| {
        let segs = b.segs(6, 1);
        b.set(Mat::Satin, 0x151617);
        b.sheet(
            p,
            &Region::rounded(lo, hi, r, segs),
            0.014,
            rim(0.005, 0.014),
        );
        b.set(Mat::Matte, 0x0b0b0c);
        let e = Vec2::splat(0.03);
        b.sheet(
            p,
            &Region::rounded(lo + e, hi - e, (r - 0.03).max(0.005), segs),
            0.0145,
            rim(0.0, 0.0),
        );
    };
    let (lo, hi) = (v2(-1.36, 3.135), v2(-0.66, 3.425));
    end.part(m, "sign.frames", Level::Mid, Affine3A::IDENTITY, |b| {
        frame(b, &mask, lo, hi, 0.01);
        for right in [true, false] {
            let p = h.wall(right);
            for s in [4.95, 20.53] {
                frame(b, &p, v2(s, 3.225), v2(s + 1.08, 3.455), 0.11);
            }
        }
    });
    let mid = (lo + hi) * 0.5;
    let node = end.node(
        m,
        "sign.front",
        aim(mask.above(mid, 0.0165), mask.normal(mid)),
    );
    screen_mesh(
        m,
        end.detail,
        node,
        "sign.front",
        v2(0.62, 0.207),
        [96, 32],
        true,
    );
    for (right, name) in [(true, "right"), (false, "left")] {
        let p = h.wall(right);
        for (k, s) in [4.95f32, 20.53].into_iter().enumerate() {
            let q = v2(s + 0.54, 3.34);
            let name = format!("sign.side.{name}.{k}");
            let node = end.node(m, &name, aim(p.above(q, 0.0165), p.normal(q)));
            screen_mesh(m, end.detail, node, &name, v2(0.92, 0.084), [176, 16], true);
        }
    }
}

fn doors(m: &mut VehicleModel, end: End, shell: &Shell, spec: &VehicleSpec) {
    let h = &shell.hull;
    let height = DOOR_TOP - FLOOR + 0.03;
    for (index, door) in spec.doors.iter().enumerate() {
        let right = door.right_side;
        let [s0, s1] = DOORS[index / 2];
        let mid = (s0 + s1) * 0.5;
        let width = (s1 - s0) * 0.5;
        let y = h.half_width - 0.052;
        let chart = if right { Chart::Right } else { Chart::Left };
        for (name, flip) in [("a", -1.0f32), ("b", 1.0)] {
            let hinge = mid + flip * width;
            // Local x runs from the jamb to the middle, times `along`.
            let along = if right { flip } else { -flip };
            let turn = if right { 0.0 } else { PI };
            let node = m.node(
                &format!("door.{index}.{name}"),
                Some(end.root),
                shift(-hinge, if right { -y } else { y }, FLOOR) * turn_z(turn),
            );
            let key = |at: f32, x: f32| Key {
                at,
                shift: v3(-x * along, 0.0, 0.0),
                turn: Quat::IDENTITY,
            };
            m.drive(
                node,
                Input::Door(index),
                Path::Keys(vec![key(0.0, 0.0), key(1.0, width - 0.03)]),
            );
            let at = h.livery(chart, v2(hinge, FLOOR));
            for &level in end.detail.levels() {
                m.mesh(node, level, |b| leaf(b, width, height, along, at));
            }
        }
    }
}

/// Bare steel leaf, in x from the jamb toward `along`, facing -y.
fn leaf(b: &mut Builder, width: f32, height: f32, along: f32, at: (Chart, Vec2)) {
    let front = Charted {
        patch: Flat::new(Vec3::ZERO, Vec3::X, Vec3::Z),
        chart: at.0,
        origin: at.1,
        along: if at.0 == Chart::Right { -1.0 } else { 1.0 },
    };
    let back = Flat::new(v3(0.0, 0.034, 0.0), Vec3::NEG_X, Vec3::Z);
    let rect = |x: [f32; 2], z: [f32; 2], r: f32, segs: u32, k: f32| {
        let (a, c) = (x[0] * along * k, x[1] * along * k);
        Region::rounded(v2(a.min(c), z[0]), v2(a.max(c), z[1]), r, segs)
    };
    let segs = b.segs(6, 1);
    let glass = |k: f32| rect([0.125, 0.515], [0.93, 1.73], 0.10, segs, k);
    let outer = |k: f32| rect([-0.04, width - 0.006], [0.0, height], 0.0, 1, k);
    b.set(Mat::Paint, 0xffffff);
    if b.detail < 0.2 {
        b.sheet(&front, &outer(1.0), 0.0, rim(0.0, 0.0));
        b.set(Mat::Satin, 0x181b1e);
        b.sheet(&front, &glass(1.0), 0.003, rim(0.0, 0.0));
        return;
    }
    b.sheet(
        &front,
        &outer(1.0).minus(&glass(1.0)),
        0.0,
        rim(0.002, 0.01),
    );
    b.set(Mat::Steel, 0xb4b1aa);
    b.sheet(
        &back,
        &outer(-1.0).minus(&glass(-1.0)),
        0.0,
        rim(0.002, 0.01),
    );
    b.set(Mat::Rubber, RUBBER);
    if b.detail > 0.35 {
        for (p, k) in [(&front as &dyn Patch, 1.0), (&back, -1.0)] {
            let hole: Vec<Vec2> = glass(k).shapes[0][0].iter().rev().copied().collect();
            b.bead(
                p,
                &hole,
                true,
                &[
                    v2(-0.014, 0.0),
                    v2(-0.010, 0.006),
                    v2(0.022, 0.005),
                    v2(0.028, -0.016),
                ],
            );
        }
    }
    let (a, c) = ((width - 0.010) * along, width * along);
    b.block(
        v3(a.min(c), -0.004, 0.0),
        v3(a.max(c), 0.038, height),
        0.003,
    );
    b.set(Mat::Glass, 0xffffff);
    b.sheet(&front, &glass(1.0), -0.014, rim(0.0, 0.0));
}

fn wipers(m: &mut VehicleModel, end: End, h: &Hull) {
    let mask = h.mask();
    // Both hang from above their windows; the engineer's comes first.
    for (name, y, sweep) in [
        ("right", -0.92f32, [4.27, 5.15]),
        ("left", 0.92, [5.15, 4.27]),
    ] {
        let at = v2(y, GLASS[1].y + 0.055);
        let n = mask.normal(v2(y, 2.6));
        let (reach, blade) = (0.46, 0.50);
        let node = end.part(
            m,
            &format!("wiper.{name}"),
            Level::Near,
            aim(mask.at(at) + n * 0.012, n),
            |b| wiper(b, reach, blade),
        );
        let x = if y < 0.0 {
            GLASS[1].x - y
        } else {
            -GLASS[0].x - y
        };
        m.wipers.push(WiperSpec {
            node,
            pivot: v2(x, at.y - GLASS[0].y),
            blade: [reach - blade * 0.5, reach + blade * 0.5],
            sweep,
        });
    }
    m.windshield = GLASS[1] - GLASS[0];
}

/// Stack of glazed sheds, with its foot at the origin of `at`.
fn insulator(b: &mut Builder, at: Vec3, axis: Vec3, high: f32, r: f32) {
    b.set(Mat::Gloss, INSULATOR);
    let n = if b.detail > 0.6 {
        (high / 0.055) as i32
    } else {
        1
    };
    let mut p = vec![(0.0, 0.0), (r * 0.55, 0.0)];
    for i in 0..n {
        let d = high / n as f32;
        let z = d * i as f32;
        p.extend([
            (r * 0.55, z + d * 0.15),
            (r, z + d * 0.45),
            (r * 0.55, z + d * 0.85),
        ]);
    }
    p.extend([(r * 0.55, high), (0.0, high)]);
    b.lathe(at, axis, &p, b.segs(16, 6));
}

fn roof(b: &mut Builder, h: &Hull, collects: bool) {
    let top = |s: f32, y: f32| h.roof_height(v2(-s, y));
    // Fairing over the brake grids and the air conditioner.
    const FAIRING: [f32; 2] = [6.25, 19.53];
    let lift = 4.47 - 3.92;
    let ring = |s: f32, k: f32, w: f32| -> Vec<Vec3> {
        let base = top(9.0, 1.0) - 0.05;
        [
            v2(-1.10, 0.0),
            v2(-1.08, 0.10),
            v2(-0.86 * w, 0.05 + lift * k),
            v2(0.86 * w, 0.05 + lift * k),
            v2(1.08, 0.10),
            v2(1.10, 0.0),
        ]
        .iter()
        .map(|p| v3(-s, p.x, base + p.y))
        .collect()
    };
    let strip = |b: &mut Builder, list: &[(f32, f32, f32)]| {
        for w in list.windows(2) {
            let (a, c) = (ring(w[0].0, w[0].1, w[0].2), ring(w[1].0, w[1].1, w[1].2));
            for i in 0..5 {
                b.quad([c[i], a[i], a[i + 1], c[i + 1]]);
            }
        }
    };
    let [s0, s1] = FAIRING;
    let nose = |from: f32, to: f32| -> Vec<(f32, f32, f32)> {
        [
            (0.0, 0.06, 1.12),
            (0.12, 0.42, 1.08),
            (0.38, 0.76, 1.04),
            (0.72, 0.95, 1.01),
            (1.0, 1.0, 1.0),
        ]
        .map(|(t, k, w)| (from + (to - from) * t, k, w))
        .to_vec()
    };
    b.set(Mat::Gloss, 0xc3c7c9);
    strip(b, &nose(s0, s0 + 0.72));
    let mut end = nose(s1, s1 - 0.72);
    end.reverse();
    strip(b, &end);
    b.set(Mat::Gloss, 0x9fa3a6);
    strip(b, &[(s0 + 0.72, 1.0, 1.0), (s1 - 0.72, 1.0, 1.0)]);
    if b.detail < 0.2 {
        return;
    }
    let deck = ring(9.0, 1.0, 1.0)[2].z + 0.003;
    // Fan decks and hatches on the flat top.
    b.set(Mat::Matte, 0x2b2d2c);
    let list = [
        (7.25, 8.30, 0.62),
        (8.75, 9.25, 0.36),
        (9.75, 11.15, 0.70),
        (11.30, 12.70, 0.70),
        (12.85, 14.25, 0.70),
        (14.40, 15.80, 0.70),
        (16.45, 16.95, 0.36),
        (17.45, 18.50, 0.62),
    ];
    for (i, &(a, c, y)) in list.iter().enumerate() {
        b.set(Mat::Matte, 0x2b2d2c);
        b.block(v3(-c, -y, deck - 0.01), v3(-a, y, deck + 0.022), 0.004);
        if b.detail < 0.35 {
            continue;
        }
        if (2..6).contains(&i) {
            // Slats of the brake grids.
            b.set(Mat::Matte, 0x6a6c6a);
            let n = 16;
            for k in 0..n {
                let y = -0.62 + 1.24 * k as f32 / (n - 1) as f32;
                b.block(
                    v3(-c + 0.05, y - 0.012, deck + 0.02),
                    v3(-a - 0.05, y + 0.012, deck + 0.034),
                    0.0,
                );
            }
        } else if y > 0.5 {
            b.set(Mat::Matte, 0x474946);
            for r in [0.40f32, 0.31, 0.22, 0.13] {
                b.lathe(
                    v3(-(a + c) * 0.5, 0.0, deck + 0.022),
                    Vec3::Z,
                    &[(r, 0.0), (r, 0.018), (r - 0.022, 0.018), (r - 0.022, 0.0)],
                    26,
                );
            }
        }
    }
    if b.detail > 0.35 {
        fairing_sides(b, &ring(9.0, 1.0, 1.0), FAIRING);
    }
    // Ribs along the roof.
    b.set(Mat::Gloss, 0xaeb2b4);
    let spans: &[(f32, f32)] = &[(0.95, 6.35), (19.45, BACK - 0.05)];
    let n = if b.detail > 0.35 { 13 } else { 6 };
    for &(a, c) in spans {
        for i in -n..=n {
            let y = 1.18 * i as f32 / n as f32;
            let z = top(a + 0.3, y);
            b.block(
                v3(-c, y - 0.016, z - 0.02),
                v3(-a, y + 0.016, z + 0.014),
                0.0,
            );
        }
    }
    if b.detail > 0.35 {
        for s in [2.75, 3.95] {
            let z = top(s, 0.0);
            b.set(Mat::Gloss, 0xb4b7b8);
            b.block(
                v3(-s - 0.26, -0.33, z),
                v3(-s + 0.26, 0.33, z + 0.035),
                0.008,
            );
            b.set(Mat::Matte, 0x55585a);
            b.block(
                v3(-s - 0.10, -0.015, z + 0.03),
                v3(-s + 0.10, 0.015, z + 0.10),
                0.01,
            );
        }
        horns(b, v3(-1.35, 0.80, top(1.35, 0.80)));
        // Radio antennas.
        b.set(Mat::Satin, 0x1b1c1d);
        let z = top(1.2, -0.12);
        b.block(v3(-1.55, -0.27, z), v3(-1.02, 0.03, z + 0.055), 0.02);
        b.block(
            v3(-1.47, -0.20, z + 0.04),
            v3(-1.10, -0.04, z + 0.105),
            0.03,
        );
        let z = top(0.95, -1.05);
        b.block(v3(-1.05, -1.09, z - 0.02), v3(-0.88, -1.02, z + 0.21), 0.03);
    }
    high_voltage(b, h, collects);
}

/// Louvers near both ends of the fairing, and a perforated strip between.
fn fairing_sides(b: &mut Builder, ring: &[Vec3], [s0, s1]: [f32; 2]) {
    for side in [-1.0f32, 1.0] {
        let (lo, hi) = if side < 0.0 {
            (ring[1], ring[2])
        } else {
            (ring[4], ring[3])
        };
        let up = (hi - lo).normalize();
        let along = if side < 0.0 { Vec3::X } else { Vec3::NEG_X };
        let f = Flat::new(v3(0.0, lo.y, lo.z), along, up);
        let x = |s: f32| if side < 0.0 { -s } else { s };
        let high = lo.distance(hi);
        let slot = |b: &mut Builder, s: f32, w: f32, z: f32, t: f32| {
            let (p, q) = (x(s), x(s + w));
            b.sheet(
                &f,
                &Region::rect(v2(p.min(q), z), v2(p.max(q), z + t)),
                0.003,
                rim(0.0, 0.0),
            );
        };
        b.set(Mat::Matte, 0x111212);
        for (from, step) in [(s0 + 0.85, 1.0f32), (s1 - 0.85, -1.0)] {
            for k in 0..5 {
                let short = k > 2;
                let s =
                    from + step * (0.44 * k as f32 + 0.40) - if step > 0.0 { 0.40 } else { 0.0 };
                for i in 0..7 {
                    if short && i < 4 {
                        continue;
                    }
                    let z = 0.09 + (high - 0.15) * i as f32 / 7.0;
                    slot(b, s, 0.36, z, 0.030);
                }
            }
        }
        // Joints of the covers, feet, and the perforated strip.
        b.set(Mat::Matte, 0x4d5052);
        for s in [9.6, 12.05, 14.0, 16.2] {
            slot(b, s, 0.012, 0.0, high);
        }
        b.set(Mat::Matte, 0x3f4244);
        let mut s = 9.75;
        while s < 16.05 {
            slot(b, s, 0.20, 0.035, 0.045);
            s += 0.23;
        }
        b.set(Mat::Matte, 0x7e8284);
        for i in 0..11 {
            let s = s0 + 0.9 + (s1 - s0 - 1.8) * i as f32 / 10.0;
            let y = side * 1.12;
            b.block(
                v3(-s - 0.13, y.min(y - side * 0.08), lo.z - 0.13),
                v3(-s + 0.13, y.max(y - side * 0.08), lo.z - 0.04),
                0.006,
            );
        }
    }
}

/// Five horns on a bracket: three point ahead, and two behind.
fn horns(b: &mut Builder, at: Vec3) {
    b.within(Affine3A::from_translation(at), |b| {
        b.set(Mat::Steel, 0x8d8a83);
        b.block(v3(-0.14, -0.05, 0.0), v3(0.06, 0.05, 0.012), 0.003);
        for y in [-0.035, 0.035] {
            b.block(v3(-0.07, y - 0.006, 0.0), v3(0.0, y + 0.006, 0.20), 0.0);
        }
        b.block(v3(-0.12, -0.19, 0.19), v3(0.02, 0.19, 0.225), 0.008);
        for (y, z, ahead, long, r) in [
            (-0.17f32, 0.27, 1.0f32, 0.30, 0.078),
            (0.0, 0.335, 1.0, 0.36, 0.095),
            (0.17, 0.275, 1.0, 0.26, 0.085),
            (-0.09, 0.28, -1.0, 0.24, 0.066),
            (0.09, 0.28, -1.0, 0.20, 0.060),
        ] {
            b.set(Mat::Steel, 0xa5a199);
            let foot = v3(-0.05 - ahead * 0.05, y, z);
            b.lathe(
                foot,
                Vec3::X * ahead,
                &[
                    (0.0, -0.04),
                    (0.036, -0.035),
                    (0.038, 0.0),
                    (0.018, 0.02),
                    (0.022, long * 0.5),
                    (0.036, long * 0.78),
                    (r * 0.75, long * 0.95),
                    (r, long),
                ],
                20,
            );
            // Woven screens close the bells.
            b.set(Mat::Matte, 0x5d5a54);
            b.lathe(foot, Vec3::X * ahead, &[(r, long), (0.0, long + 0.012)], 20);
        }
    });
}

/// Insulators, bus bars, and the switchgear by the joint.
fn high_voltage(b: &mut Builder, h: &Hull, collects: bool) {
    let z = h.roof_height(v2(-23.0, 0.0));
    let bus = z + 0.40;
    let post = |b: &mut Builder, s: f32, y: f32| {
        insulator(b, v3(-s, y, z - 0.02), Vec3::Z, 0.36, 0.075);
        b.set(Mat::Steel, 0x8d8a82);
        b.block(
            v3(-s - 0.05, y - 0.03, z + 0.34),
            v3(-s + 0.05, y + 0.03, bus),
            0.004,
        );
    };
    let wire = |b: &mut Builder, p: &[Vec3], r: f32| {
        b.set(Mat::Matte, 0x3f3b37);
        b.tube(&fillet(p, 0.12, 4), r, 8);
    };
    // Bar to the end of the car, and half of the coiled jumper.
    post(b, 25.25, 0.0);
    wire(
        b,
        &[v3(-25.25, 0.0, bus), v3(-25.58, 0.0, bus + 0.02)],
        0.014,
    );
    if b.detail > 0.35 {
        let n = b.segs(28, 12);
        let coil: Vec<Vec3> = (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let (sin, cos) = (t * 2.0 * PI * 1.5).sin_cos();
                v3(-25.58 - 0.37 * t, 0.055 * cos, bus + 0.02 + 0.055 * sin)
            })
            .collect();
        b.set(Mat::Steel, 0x57534d);
        b.tube(&coil, 0.007, 6);
    }
    if collects {
        for (s, y) in [
            (24.5, 0.55),
            (24.0, -0.62),
            (21.6, 0.58),
            (21.2, -0.35),
            (20.5, 0.30),
        ] {
            post(b, s, y);
        }
        wire(
            b,
            &[
                v3(-25.25, 0.0, bus),
                v3(-24.5, 0.55, bus),
                v3(-21.6, 0.58, bus),
                v3(-20.5, 0.30, bus),
            ],
            0.014,
        );
        wire(
            b,
            &[v3(-24.0, -0.62, bus), v3(-22.9, -0.45, bus - 0.08)],
            0.012,
        );
        // Vacuum breaker, lying on its frame.
        insulator(
            b,
            v3(-20.95, -0.62, z + 0.16),
            v3(1.0, 0.0, 0.0),
            0.62,
            0.10,
        );
        b.set(Mat::Gloss, 0x9a9d9f);
        b.block(v3(-21.35, -0.80, z), v3(-20.95, -0.44, z + 0.30), 0.02);
        b.set(Mat::Matte, 0x2f302f);
        b.block(v3(-22.0, -0.95, z), v3(-21.6, -0.70, z + 0.20), 0.02);
    } else {
        for (s, y) in [(23.6, 0.0), (21.9, 0.0), (20.6, 0.25)] {
            post(b, s, y);
        }
        wire(
            b,
            &[
                v3(-25.25, 0.0, bus),
                v3(-21.9, 0.0, bus),
                v3(-20.6, 0.25, bus),
                v3(-19.5, 0.25, z + 0.25),
            ],
            0.014,
        );
        b.set(Mat::Matte, 0x303130);
        b.cylinder(
            v3(-22.9, -0.62, z + 0.16),
            v3(-22.2, -0.62, z + 0.16),
            0.15,
            18,
        );
        b.set(Mat::Gloss, 0x9a9d9f);
        b.block(v3(-24.7, -0.85, z), v3(-24.0, -0.40, z + 0.22), 0.02);
    }
}
