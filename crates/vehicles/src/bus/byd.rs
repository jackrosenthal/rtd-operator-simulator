//! BYD K10MR of the 16th Street FreeRide: right-hand drive, with three doors
//! which slide along the outside.
//!
//! Measured from a side photo of 1679, from photos of 1651, 1656, 1660, 1666,
//! 1680, and 1683, and from RTD's advertising guide.

use glam::{Affine3A, Quat, Vec2};
use rtd_core::vehicle::{Axle, VehicleSpec};

use super::Detail;
use super::common::*;
use crate::animate::Input;
use crate::build::{Builder, rim};
use crate::model::{Control, ControlKind, Level, Motion, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::{Curve, End, Patch, Shell};
use crate::region::{Region, rounded_rect};
use crate::skin::{Area, Chart, Sheet, SideLayout, Skin, drip_rail, underbody};

pub(super) const FLOOR: f32 = 0.36;
pub(super) const SILL: f32 = 1.27;
pub(super) const HEAD: f32 = 2.36;
const RAIL: f32 = 2.75;
const HALF: f32 = 1.295;
/// Black band around the windows.
const BAND: [f32; 2] = [SILL - 0.03, HEAD + 0.03];

const GLASS: [Vec2; 2] = [Vec2::new(-1.25, 1.28), Vec2::new(1.25, 2.49)];
const GLAZING: Glazing = Glazing {
    glass: GLASS,
    radii: [0.20, 0.20, 0.06, 0.06],
    gasket: 0.045,
    divided: true,
    shade: 0.0,
};
const SIGN: [Vec2; 2] = [Vec2::new(-1.25, 2.53), Vec2::new(1.25, 2.89)];
const REAR_GLASS: [Vec2; 2] = [Vec2::new(-1.09, 1.76), Vec2::new(1.09, 2.72)];
/// Operator's door, in `s`.
const OPERATOR: [f32; 2] = [0.34, 1.57];

pub fn shell(length: f32) -> Shell {
    Shell {
        length,
        half_width: HALF,
        top: 3.13,
        side: Curve::new(&[(0.3, 0.012), (1.2, 0.0), (2.4, 0.015), (2.8, 0.045)]),
        front: End {
            inset: Curve::new(&[
                (0.35, 0.10),
                (1.15, 0.12),
                (1.6, 0.17),
                (2.1, 0.26),
                (2.5, 0.36),
                (2.89, 0.52),
            ]),
            bow: 0.10,
            corner: 0.24,
            reach: 0.42,
            depth: Some(0.22),
            brow: 0.34,
        },
        rear: End {
            inset: Curve::new(&[(0.4, 0.05), (1.6, 0.05), (2.4, 0.10), (2.89, 0.20)]),
            bow: 0.025,
            corner: 0.15,
            reach: 0.38,
            depth: None,
            brow: 0.26,
        },
        edge: Vec2::new(0.24, 0.30),
        crown: 0.03,
        sag: Some((
            2.62,
            Curve::new(&[(1.9, 0.0), (3.7, 0.19), (9.6, 0.19), (11.7, 0.0)]),
        )),
    }
}

pub(super) struct Plan {
    pub skin: Skin,
    pub doors: Vec<[f32; 2]>,
}

/// Outline of the operator's door, or of the window inside.
fn operator_region(grow: f32, z: [f32; 2], r: f32, segs: u32) -> Region {
    Region::polygon(rounded_rect(
        v2(OPERATOR[0] - grow, z[0] - grow),
        v2(OPERATOR[1] + grow, z[1] + grow),
        [r; 4],
        segs,
    ))
}

fn plan(spec: &VehicleSpec) -> Plan {
    let l = spec.length;
    let doors: Vec<[f32; 2]> = spec
        .doors
        .iter()
        .map(|d| [d.offset - d.width * 0.5, d.offset + d.width * 0.5])
        .collect();
    let win = |a: f32, b: f32| Window {
        radius: 0.13,
        ..Window::new([a, b], [SILL, HEAD], Pane::Sliding)
    };
    let fixed = |a: f32, b: f32| Window {
        pane: Pane::Fixed,
        ..win(a, b)
    };
    let left = vec![
        Window::new([0.44, 1.62], [1.30, HEAD], Pane::Sliding),
        win(1.81, 2.94),
        win(3.145, 4.79),
        win(5.04, 6.69),
        win(6.94, 8.59),
        win(8.96, 10.72),
        fixed(11.10, 12.88),
    ];
    let [d1, d2, d3] = [doors[0], doors[1], doors[2]];
    let right = vec![
        fixed(1.75, d1[0] - 0.24),
        win(d1[1] + 0.20, 6.20),
        win(6.38, d2[0] - 0.20),
        fixed(d2[1] + 0.18, d3[0] - 0.18),
    ];
    let opening = |d: &[f32; 2]| Region::rect(v2(d[0], 0.33), v2(d[1], 2.40));
    let arch = |c: f32| Arch {
        center: c,
        half: 0.57,
        top: 1.09,
        bottom: 0.275,
        cut: Vec2::ZERO,
        white: false,
    };
    let vertical = |s: f32, z0: f32, z1: f32| [v2(s, z0), v2(s, z1)];
    let across = |a: f32, b: f32, z: f32| [v2(a, z), v2(b, z)];
    let axle = [spec.axles[0].offset, spec.axles[1].offset];
    let belt = BAND[0] - 0.01;
    let vents = Region::rect(v2(13.02, 0.58), v2(13.30, 1.10));
    let side = |windows: Vec<Window>, right: bool| {
        let mut seams = vec![
            across(axle[0] + 0.75, axle[1] - 0.68, 0.90),
            vertical(axle[0] + 0.75, 0.27, belt),
            vertical(axle[1] - 0.68, 0.27, belt),
            vertical(axle[1] + 0.70, 0.27, belt),
            vertical(12.98, 0.3, 2.72),
            across(12.98, l - 0.4, 1.42),
        ];
        if right {
            seams.push(vertical(6.30, 0.27, belt));
        } else {
            seams.push(vertical(1.70, 0.27, 1.10));
            seams.push(vertical(5.0, 0.27, belt));
            seams.push(vertical(6.82, 0.27, belt));
            seams.push(across(0.45, 1.60, belt));
        }
        let mut openings: Vec<Region> = Vec::new();
        if right {
            openings.extend(doors.iter().map(opening));
            openings.push(operator_region(0.03, [0.40, 2.34], 0.06, 3));
        }
        SideLayout {
            windows,
            doors: openings,
            arches: axle.iter().map(|&s| arch(s)).collect(),
            cuts: vec![vents.clone()],
            seams,
        }
    };
    let ends = |p: [Vec2; 2], r: [f32; 4]| Region::polygon(rounded_rect(p[0], p[1], r, 6));
    let mut front_cuts = vec![ends([GLASS[0], SIGN[1]], [0.20, 0.20, 0.12, 0.12])];
    for side in [-1.0f32, 1.0] {
        for k in 0..3 {
            front_cuts.push(Region::circle(eye(side, k), 0.050, 18));
        }
    }
    let skin = Skin {
        shell: shell(l),
        offset: 0.0,
        skirt: vec![(0.3, 0.29), (11.6, 0.275), (12.4, 0.34), (l - 0.2, 0.46)],
        ends: [0.33, l - 0.39],
        right: side(right, true),
        left: side(left, false),
        front_cuts,
        front_seams: vec![
            [v2(-0.68, 1.06), v2(0.68, 1.06)],
            [v2(-0.68, 0.60), v2(-0.68, 1.06)],
            [v2(0.68, 0.60), v2(0.68, 1.06)],
        ],
        front_bottom: 0.55,
        rear_cuts: vec![ends(REAR_GLASS, [0.10; 4])],
        rear_seams: vec![
            [v2(-0.98, 1.60), v2(0.98, 1.60)],
            [v2(-0.98, 0.72), v2(-0.98, 1.60)],
            [v2(0.98, 0.72), v2(0.98, 1.60)],
        ],
        rear_bottom: 0.66,
        open: [false; 2],
        roof_cuts: vec![],
    };
    Plan { skin, doors }
}

/// Front lamps from the inside: low beam, high beam, and turn signal.
fn eye(side: f32, k: u32) -> Vec2 {
    let k = k as f32;
    v2(side * (0.82 + 0.155 * k), 0.795 + 0.028 * k)
}

pub fn build(spec: &VehicleSpec, detail: Detail) -> VehicleModel {
    let p = plan(spec);
    let shell = &p.skin.shell;
    let mut m = VehicleModel {
        id: spec.id.clone(),
        length: spec.length,
        sheet: Some(Sheet::new(spec.length, shell, shell)),
        ..Default::default()
    };
    let body = m.node("body", None, Affine3A::IDENTITY);
    p.skin.declare(&mut m, body);
    for (chart, r) in [(Chart::Front, SIGN), (Chart::Rear, REAR_GLASS)] {
        m.areas.push(Area {
            shell: 0,
            node: body,
            chart,
            region: Region::rect(r[0] + Vec2::splat(0.05), r[1] - Vec2::splat(0.05)),
            glass: true,
        });
    }
    let exterior = m.node("shell", Some(body), Affine3A::IDENTITY);
    for &level in detail.levels() {
        m.mesh(exterior, level, |b| {
            p.skin.paint(b);
            outside(b, spec, &p);
        });
    }
    super::byd_cabin::build(&mut m, spec, &p, detail);
    super::byd_cab::build(&mut m, detail);
    m.windshield = GLAZING.size();
    lamps(&mut m, spec, &p, detail);
    wheels(&mut m, spec, detail);
    for (i, d) in spec.doors.iter().enumerate() {
        let leaf = Leaf {
            width: 0.0,
            height: 2.03,
            frame: (Mat::Satin, 0x232426),
            border: 0.062,
            kick: SILL - FLOOR + 0.02,
            midrail: None,
            panel: true,
        };
        door_pair(&mut m, detail, body, 0.0, shell, i, d, leaf, FLOOR + 0.01);
    }
    operator_door(&mut m, shell, detail);
    let sill = v3(-spec.doors[0].offset, -1.262, FLOOR);
    ramp_at(&mut m, detail, sill, 0.86, 1.25);
    signs(&mut m, &p, detail);
    for (name, side, yaw) in [("right", -1.0f32, -0.16), ("left", 1.0, 0.36)] {
        let root = shell.side_patch(side < 0.0).at(v2(0.62, 2.52));
        outside_mirror(
            &mut m,
            detail,
            name,
            root,
            v3(-0.10, side * 1.47, 2.46),
            yaw,
        );
    }
    let front = shell.front_patch();
    for (name, y, sweep) in [("right", -0.62, [1.02, 2.30]), ("left", 0.30, [1.02, 2.30])] {
        let at = v2(y, 1.19);
        front_wiper(&mut m, detail, name, &front, GLASS, at, 0.72, 0.92, sweep);
    }
    m
}

fn outside(b: &mut Builder, spec: &VehicleSpec, p: &Plan) {
    let shell = &p.skin.shell;
    let l = spec.length;
    p.skin.trim(b, [0.055, 0.028]);
    let front = shell.front_patch();
    let rear = shell.rear_patch();
    let (right, left) = (shell.side_patch(true), shell.side_patch(false));
    GLAZING.build(b, &front);
    let segs = b.segs(6, 1);
    let sign = rounded_rect(SIGN[0], SIGN[1], [0.05, 0.05, 0.12, 0.12], segs);
    let window = rounded_rect(REAR_GLASS[0], REAR_GLASS[1], [0.10; 4], segs);
    for (patch, r, back) in [
        (&front as &dyn Patch, &sign, -0.085),
        (&rear as &dyn Patch, &window, 0.0),
    ] {
        if b.detail < 0.2 {
            b.set(Mat::Satin, 0x101214);
            b.sheet(patch, &Region::polygon(r.clone()), 0.0, rim(0.0, 0.0));
            continue;
        }
        b.set(Mat::Rubber, RUBBER);
        gasket(b, patch, r, 0.045, 0.010);
        b.set(Mat::Glass, 0xffffff);
        b.sheet(patch, &Region::polygon(r.clone()), -0.006, rim(0.0, 0.0));
        if back < 0.0 {
            b.set(Mat::Matte, 0x0a0a0b);
            b.sheet(patch, &Region::polygon(r.clone()), back, rim(0.0, 0.0));
        }
    }
    if b.detail > 0.2 {
        band(b, p);
        b.set(Mat::Satin, 0x232426);
        // Frame around the operator's door.
        let hole = operator_region(0.0, [0.40, 2.34], 0.05, segs);
        let ring = operator_region(0.055, [0.40, 2.34], 0.08, segs).minus(&hole);
        b.sheet(&right, &ring, 0.004, rim(0.003, 0.025));
        for d in &p.doors {
            // Rail that carries the leaves, a cover above, and the sill.
            let mid = right.above(v2((d[0] + d[1]) * 0.5, 2.44), 0.0);
            let half = (d[1] - d[0]) * 0.5 + 0.10;
            b.set(Mat::Satin, 0x232426);
            b.block(
                mid + v3(-half, -0.075, -0.012),
                mid + v3(half, 0.02, 0.018),
                0.006,
            );
            b.set(Mat::Alloy, 0xc8c8c4);
            b.block(
                v3(-d[1] + 0.02, -1.300, FLOOR - 0.055),
                v3(-d[0] - 0.02, -1.24, FLOOR + 0.001),
                0.004,
            );
        }
    }
    let gray = (Mat::Satin, 0x2a2c2f);
    grille(
        b,
        &left,
        &p.skin.left.cuts[0],
        0.040,
        (Mat::Paint, 0xffffff),
    );
    grille(
        b,
        &right,
        &p.skin.right.cuts[0],
        0.040,
        (Mat::Paint, 0xffffff),
    );
    bumpers(b, shell);
    drip_rail(b, shell, RAIL, [0.90, l - 0.55], 0.012);
    let wells = [spec.axles[0].offset, spec.axles[1].offset].map(|s| (s, 0.57));
    underbody(b, 1.24, [0.35, 12.0], [0.20, 0.30], &wells);
    underbody(b, 1.22, [12.0, l - 0.30], [0.42, 0.52], &[]);
    // Motors in the hubs leave the floor flat between the rear wheels.
    let beams = spec.axles.iter().map(|a| Axle {
        driven: false,
        ..*a
    });
    axles(b, &beams.collect::<Vec<_>>());
    roof(b, shell);
    if b.detail < 0.35 {
        return;
    }
    // Red horn-shaped cameras above the first windows, and round ones behind.
    for (patch, s, z) in [
        (&right, 1.30, 2.55),
        (&left, 1.75, 2.55),
        (&left, 12.95, 2.30),
    ] {
        let q = v2(s, z);
        b.set(Mat::Satin, 0xb52a30);
        b.lathe(
            patch.at(q),
            patch.normal(q),
            &[
                (0.060, 0.0),
                (0.058, 0.03),
                (0.045, 0.06),
                (0.02, 0.085),
                (0.0, 0.088),
            ],
            18,
        );
    }
    b.set(Mat::Satin, 0x1f56a8);
    let q = v2(0.0, 2.84);
    b.lathe(
        rear.at(q),
        rear.normal(q),
        &[(0.06, 0.0), (0.06, 0.04), (0.04, 0.07), (0.0, 0.085)],
        18,
    );
    // Access doors, with their latches.
    for (patch, s, z, w, h) in [
        (&right, 13.03, 1.50, 0.22, 0.24),
        (&right, 9.62, 0.50, 0.14, 0.12),
        (&right, 4.98, 0.56, 0.16, 0.14),
        (&left, 0.62, 1.02, 0.18, 0.16),
        (&left, 11.35, 0.42, 1.45, 0.72),
        (&left, 3.30, 0.46, 0.26, 0.24),
    ] {
        b.set(Mat::Paint, 0xffffff);
        b.sheet(
            patch,
            &Region::rounded(v2(s, z), v2(s + w, z + h), 0.012, 2),
            0.002,
            rim(0.0015, 0.003),
        );
        b.set(gray.0, gray.1);
        b.sheet(
            patch,
            &Region::rounded(
                v2(s + 0.02, z + h * 0.40),
                v2(s + 0.05, z + h * 0.40 + 0.035),
                0.006,
                2,
            ),
            0.004,
            rim(0.001, 0.003),
        );
    }
    // Disconnect switch and engine door handle at the rear.
    b.set(Mat::Matte, 0x1a1b1c);
    for (y, z, r) in [
        (0.0, 0.80, 0.030),
        (0.62, 0.86, 0.018),
        (-0.62, 0.86, 0.018),
    ] {
        let q = v2(y, z);
        b.lathe(
            rear.at(q),
            rear.normal(q),
            &[(r, 0.0), (r, 0.006), (r * 0.7, 0.010), (0.0, 0.010)],
            14,
        );
    }
    b.set(Mat::Rubber, RUBBER);
    for a in &spec.axles {
        for y in [-1.13, 1.13] {
            b.block(
                v3(-a.offset - 0.60, y - 0.14, 0.15),
                v3(-a.offset - 0.588, y + 0.14, 0.50),
                0.0,
            );
        }
    }
}

/// Black panels between the windows.
fn band(b: &mut Builder, p: &Plan) {
    let shell = &p.skin.shell;
    let d = &p.doors;
    let left = [[1.70, 12.94]];
    let right = [
        [1.66, d[0][0] - 0.16],
        [d[0][1] + 0.12, d[1][0] - 0.12],
        [d[1][1] + 0.12, d[2][0] - 0.12],
    ];
    for (side, runs) in [(false, &left[..]), (true, &right[..])] {
        let mut r = Region::default();
        for &[a, c] in runs {
            let q = Region::rounded(v2(a, BAND[0]), v2(c, BAND[1]), 0.02, 2);
            r.shapes.extend(q.shapes);
        }
        let mut holes = Region::default();
        for w in &p.skin.layout(side).windows {
            holes.shapes.extend(w.opening(b.segs(6, 1)).shapes);
        }
        b.set(Mat::Gloss, 0x0b0c0d);
        b.sheet(
            &shell.side_patch(side),
            &r.minus(&holes),
            0.002,
            rim(0.0, 0.0),
        );
    }
}

fn bumpers(b: &mut Builder, shell: &Shell) {
    let section = [
        v2(-0.15, -0.02),
        v2(-0.15, 0.055),
        v2(-0.125, 0.085),
        v2(-0.02, 0.100),
        v2(0.0, 0.088),
        v2(0.02, 0.100),
        v2(0.10, 0.092),
        v2(0.135, 0.060),
        v2(0.14, -0.04),
    ];
    let coarse = [section[0], section[2], section[6], section[8]];
    b.set(Mat::Matte, 0x202124);
    let fine = b.detail > 0.4;
    for (front, z, end) in [(true, 0.49, 0.36), (false, 0.55, shell.length - 0.34)] {
        let p = if front {
            shell.front_patch()
        } else {
            shell.rear_patch()
        };
        let x = p.from_side(end);
        // Clockwise seen from outside on both ends.
        let path: Vec<Vec2> = (0..=2).map(|i| v2(x - x * i as f32, z)).collect();
        b.bead(&p, &path, false, if fine { &section } else { &coarse });
    }
}

/// White covers of the batteries and of the climate unit.
fn roof(b: &mut Builder, shell: &Shell) {
    let z = shell.roof_height(v2(-6.5, 0.0));
    for (s, half, h) in [([5.25, 7.75], 0.92, 0.20), ([9.15, 11.75], 0.98, 0.40)] {
        b.set(Mat::Satin, 0xeceae4);
        let base = z - 0.10;
        b.block(v3(-s[1], -half, base), v3(-s[0], half, z + h), 0.055);
        if b.detail < 0.35 {
            continue;
        }
        b.set(Mat::Satin, 0xd6d4ce);
        for k in 1..4 {
            let x = -s[0] - (s[1] - s[0]) * k as f32 / 4.0;
            b.block(
                v3(x - 0.012, -half + 0.06, z + h - 0.01),
                v3(x + 0.012, half - 0.06, z + h + 0.012),
                0.004,
            );
        }
    }
    if b.detail > 0.35 {
        hatch(b, v3(-4.55, 0.0, shell.roof_height(v2(-4.55, 0.0)) + 0.01));
        hatch(b, v3(-8.45, 0.0, shell.roof_height(v2(-8.45, 0.0)) + 0.01));
    }
}

fn operator_door(m: &mut VehicleModel, shell: &Shell, detail: Detail) {
    let hinge = v3(-OPERATOR[0] - 0.02, -1.20, 0.40);
    let node = moving(m, detail.levels(), "door.operator", 0, hinge, |b| {
        let side = shell.side_patch(true);
        let segs = b.segs(5, 1);
        let whole = operator_region(-0.004, [0.40, 2.34], 0.05, segs);
        let border = operator_region(-0.05, [0.40, 2.34], 0.04, segs);
        let glass = Region::polygon(rounded_rect(
            v2(OPERATOR[0] + 0.10, 1.22),
            v2(OPERATOR[1] - 0.09, 2.25),
            [0.05; 4],
            segs,
        ));
        let edge = rim(0.002, if b.detail < 0.2 { 0.0 } else { 0.03 });
        b.set(Mat::Satin, 0x232426);
        b.sheet(&side, &whole.minus(&border), 0.004, edge);
        b.set(Mat::Paint, 0xffffff);
        if b.detail < 0.2 {
            b.sheet(&side, &border, 0.002, rim(0.0, 0.0));
            b.set(Mat::Satin, 0x181b1e);
            b.sheet(&side, &glass, 0.004, rim(0.0, 0.0));
            return;
        }
        b.sheet(&side, &border.minus(&glass), 0.002, rim(0.002, 0.006));
        let window = Window {
            radius: 0.05,
            ..Window::new(
                [OPERATOR[0] + 0.10, OPERATOR[1] - 0.09],
                [1.22, 2.25],
                Pane::Sliding,
            )
        };
        window.build(b, &side);
        b.set(Mat::Matte, 0x1c1d1f);
        b.lining(&side, &whole.minus(&glass), -0.035);
        if b.detail < 0.35 {
            return;
        }
        let q = v2(OPERATOR[1] - 0.24, 1.10);
        b.set(Mat::Satin, 0x0c0d0e);
        b.sheet(
            &side,
            &Region::rounded(q - v2(0.075, 0.055), q + v2(0.075, 0.055), 0.03, 4),
            0.005,
            rim(0.002, 0.004),
        );
        b.set(Mat::Satin, 0x2c2e31);
        b.sheet(
            &side,
            &Region::rounded(q - v2(0.05, 0.032), q + v2(0.03, 0.032), 0.02, 3),
            0.012,
            rim(0.004, 0.008),
        );
    });
    m.drive(
        node,
        Input::Reading("operator_door".into()),
        keys(8, |t| {
            let k = ease(t, 0.0, 1.0);
            (
                v3(0.01 * k, -0.04 * k, 0.0),
                Quat::from_rotation_z(-1.35 * k),
            )
        }),
    );
    m.controls.push(Control {
        name: "operator_door".into(),
        label: "Operator's door".into(),
        node,
        center: v3(-0.96, 0.0, 0.68),
        half: v3(0.12, 0.09, 0.10),
        kind: ControlKind::Switch { positions: 2 },
        motion: Motion::None,
    });
}

fn lamps(m: &mut VehicleModel, spec: &VehicleSpec, p: &Plan, detail: Detail) {
    let shell = &p.skin.shell;
    let front = shell.front_patch();
    let rear = shell.rear_patch();
    let l = spec.length;
    let trim = m.node("trim.lamps", Some(0), Affine3A::IDENTITY);
    for &level in detail.levels() {
        if level > Level::Near {
            continue;
        }
        m.mesh(trim, level, |b| {
            for side in [-1.0f32, 1.0] {
                for k in 0..3 {
                    let q = eye(side, k);
                    let (at, n) = (front.above(q, -0.035), front.normal(q));
                    b.set(Mat::Chrome, 0xe4e6e8);
                    b.lathe(
                        at,
                        n,
                        &[(0.052, 0.035), (0.040, 0.012), (0.018, 0.0), (0.0, 0.0)],
                        20,
                    );
                    b.set(Mat::Lens, 0xffffff);
                    b.lathe(at, n, &[(0.050, 0.036), (0.030, 0.042), (0.0, 0.044)], 20);
                    tail_ring(b, &front, q, 0.0, 0.050);
                }
                for k in 0..3 {
                    tail_ring(b, &rear, tail(side, k), 0.0, 0.083);
                }
            }
        });
    }
    let bulb = |b: &mut Builder, k: u32| {
        for side in [-1.0f32, 1.0] {
            let q = eye(side, k);
            b.lathe(
                front.above(q, -0.030),
                front.normal(q),
                &[(0.030, 0.0), (0.022, 0.010), (0.0, 0.014)],
                16,
            );
        }
    };
    let low = lamp(
        m,
        detail,
        "lamp.low_beam",
        Mat::LampHeadlight,
        0xf2f4f6,
        |b| bulb(b, 0),
    );
    let high = lamp(
        m,
        detail,
        "lamp.high_beam",
        Mat::LampHeadlight,
        0xf2f4f6,
        |b| bulb(b, 1),
    );
    for side in [-1.0f32, 1.0] {
        for (node, name, down, power, k) in [
            (low, "lamp.low_beam", -0.045, 22_000.0, 0),
            (high, "lamp.high_beam", -0.005, 40_000.0, 1),
        ] {
            let at = front.above(eye(side, k), 0.04);
            m.beams
                .push(headlight(node, name, at, down, side * 0.02, power));
        }
    }
    let marks = |b: &mut Builder, right: bool, spots: &[(f32, f32)], red: bool| {
        let sp = shell.side_patch(right);
        let (mat, color) = if red {
            (Mat::LampRed, RED)
        } else {
            (Mat::LampAmber, AMBER)
        };
        for &(s, z) in spots {
            marker(b, &sp, v2(s, z), v2(0.12, 0.045), mat, color);
        }
    };
    for (name, side) in [("lamp.turn_left", 1.0f32), ("lamp.turn_right", -1.0)] {
        lamp(m, detail, name, Mat::LampAmber, AMBER, |b| {
            let q = eye(side, 2);
            b.lathe(
                front.above(q, -0.030),
                front.normal(q),
                &[(0.040, 0.0), (0.030, 0.012), (0.0, 0.018)],
                16,
            );
            tail_lens(b, &rear, tail(side, 1), 0.004, 0.083);
            marks(
                b,
                side < 0.0,
                &[(3.02, 1.10), (6.05, 1.10), (9.50, 1.10)],
                false,
            );
        });
    }
    lamp(m, detail, "lamp.brake", Mat::LampRed, RED, |b| {
        for side in [-1.0f32, 1.0] {
            tail_lens(b, &rear, tail(side, 2), 0.004, 0.083);
            b.sheet(
                &rear,
                &Region::rounded(
                    v2(side * 0.42 - 0.26, 1.665),
                    v2(side * 0.42 + 0.26, 1.695),
                    0.012,
                    2,
                ),
                0.012,
                rim(0.004, 0.012),
            );
        }
    });
    lamp(m, detail, "lamp.tail", Mat::LampRed, RED, |b| {
        for side in [-1.0f32, 1.0] {
            marks(b, side < 0.0, &[(12.45, 2.66), (l - 0.58, 0.62)], true);
            marker(
                b,
                &rear,
                v2(side * 1.02, 2.87),
                v2(0.13, 0.045),
                Mat::LampRed,
                RED,
            );
        }
        for x in [-0.30, 0.22, 0.40] {
            marker(b, &rear, v2(x, 2.93), v2(0.11, 0.045), Mat::LampRed, RED);
        }
    });
    lamp(m, detail, "lamp.reverse", Mat::LampWhite, 0xd4d6d6, |b| {
        for side in [-1.0f32, 1.0] {
            tail_lens(b, &rear, tail(side, 0), 0.004, 0.066);
        }
    });
    lamp(m, detail, "lamp.marker", Mat::LampAmber, AMBER, |b| {
        for x in [-0.98, -0.30, 0.0, 0.30, 0.98] {
            marker(
                b,
                &front,
                v2(x, 3.02),
                v2(0.12, 0.045),
                Mat::LampAmber,
                AMBER,
            );
        }
        for right in [true, false] {
            marks(b, right, &[(1.12, 2.64), (6.6, 2.66)], false);
            marks(b, right, &[(6.6, 0.60), (9.30, 0.60)], false);
        }
    });
    lamp(m, detail, "lamp.kneel", Mat::LampAmber, 0xc06818, |b| {
        let q = v2(3.20, 0.88);
        let sp = shell.side_patch(true);
        round_lamp(
            b,
            sp.at(q),
            sp.normal(q),
            0.024,
            (Mat::Rubber, RUBBER),
            (Mat::LampAmber, 0xc06818),
        );
    });
    lamp(m, detail, "lamp.yield", Mat::LampRed, 0x8a1014, |b| {
        let q = v2(1.10, 2.42);
        round_lamp(
            b,
            rear.at(q),
            rear.normal(q),
            0.050,
            (Mat::Rubber, RUBBER),
            (Mat::LampAmber, 0x9c6a1c),
        );
    });
}

/// Rear lamps from the bottom: reverse, turn, and brake.
fn tail(side: f32, slot: u32) -> Vec2 {
    v2(side * 1.125, 0.90 + 0.27 * slot as f32)
}

fn signs(m: &mut VehicleModel, p: &Plan, detail: Detail) {
    // The front and rear carry the service's name instead of a display.  A
    // small display behind the windshield shows the vehicle's block.
    let front = p.skin.shell.front_patch();
    let q = v2(-0.72, 1.50);
    let (at, n) = (front.above(q, -0.05), front.normal(q));
    screen(
        m,
        detail,
        "sign.block",
        at,
        n,
        v2(0.22, 0.11),
        [40, 12],
        true,
    );
}
