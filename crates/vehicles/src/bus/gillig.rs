//! Gillig Low Floor: 40-foot, 29-foot, and the 35-foot battery-electric bus.

use std::f32::consts::PI;

use glam::{Affine3A, Quat, Vec2, Vec3};
use rtd_core::vehicle::{Powertrain, VehicleSpec};

use super::Detail;
use super::common::*;
use crate::build::{Builder, fillet, rim};
use crate::model::{Level, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::{Curve, End, Flat, Patch, Shell};
use crate::region::{Region, rounded_rect};
use crate::skin::{Sheet, SideLayout, Skin, drip_rail, underbody};

pub fn shell(length: f32) -> Shell {
    Shell {
        length,
        half_width: 1.295,
        top: 2.84,
        side: Curve::new(&[(0.3, 0.012), (1.2, 0.0), (2.55, 0.035), (2.75, 0.045)]),
        front: End {
            inset: Curve::new(&[(0.3, 0.085), (1.3, 0.10), (2.4, 0.165), (2.74, 0.185)]),
            bow: 0.045,
            corner: 0.23,
            reach: 0.37,
            depth: None,
            brow: 0.10,
        },
        rear: End {
            inset: Curve::new(&[(0.4, 0.10), (1.2, 0.11), (2.74, 0.17)]),
            bow: 0.02,
            corner: 0.16,
            reach: 0.33,
            depth: None,
            brow: 0.08,
        },
        edge: Vec2::new(0.10, 0.12),
        crown: 0.05,
        sag: None,
    }
}

/// The electric bus carries its batteries between raised sides, which slope
/// down to the front.
fn electric_shell(length: f32) -> Shell {
    Shell {
        top: 3.40,
        side: Curve::new(&[
            (0.3, 0.012),
            (1.2, 0.0),
            (2.55, 0.035),
            (2.75, 0.045),
            (2.80, 0.075),
            (3.15, 0.115),
        ]),
        edge: Vec2::new(0.22, 0.20),
        crown: 0.02,
        sag: Some((2.80, Curve::new(&[(0.55, 0.54), (1.0, 0.30), (1.7, 0.0)]))),
        ..shell(length)
    }
}

fn trough(length: f32) -> Trough {
    Trough {
        s: [1.45, length],
        half: 0.80,
        floor: 2.83,
        open: true,
    }
}

/// Heights shared by the exterior, interior, and cab.
pub const FLOOR: f32 = 0.38;
pub(super) const SILL: f32 = 1.46;
pub(super) const HEAD: f32 = 2.49;
pub(super) const VENT: f32 = 2.17;
const BELT: f32 = 1.20;
const RAIL: f32 = 2.545;

/// Whether the bus came with the 6500 or 3000 series.
fn newer(spec: &VehicleSpec) -> bool {
    spec.id.contains("6500") || spec.id.contains("3000")
}

/// Windshield in the front face's layout.
pub(super) const GLASS: [Vec2; 2] = [Vec2::new(-1.30, 1.30), Vec2::new(1.30, 2.41)];
const GLAZING: Glazing = Glazing {
    glass: GLASS,
    radii: [0.17, 0.17, 0.10, 0.10],
    gasket: 0.045,
    divided: true,
    shade: 0.20,
};
const SIGN: [Vec2; 2] = [Vec2::new(-0.95, 2.475), Vec2::new(0.95, 2.785)];

/// What the cabin follows, in every low-floor bus with this cab.
pub(super) struct Plan {
    pub skin: Skin,
    pub glass: [Vec2; 2],
    pub short: bool,
    pub electric: bool,
}

fn plan(spec: &VehicleSpec) -> Plan {
    let l = spec.length;
    let short = l < 10.0;
    let electric = matches!(spec.powertrain, Powertrain::BatteryElectric { .. });
    let front_axle = spec.axles[0].offset;
    let rear_axle = spec.axles[1].offset;
    let door = |i: usize| {
        let d = &spec.doors[i];
        [d.offset - d.width * 0.5, d.offset + d.width * 0.5]
    };
    let [d0, d1] = door(0);
    let [r0, r1] = door(1);
    let win = |a: f32, b: f32| Window::new([a, b], [SILL, HEAD], Pane::Vent(VENT));
    // Windows measured from side photos of 6320 and 6221, and of 3001 and
    // 3007 for the short bus, and from a photo of HOP 34 for the electric
    // one, whose street side is assumed.
    let tail = l - 1.04;
    let (right, left) = if short {
        (
            vec![
                win(d1 + 0.12, 3.10),
                win(3.19, r0 - 0.09),
                win(r1 + 0.08, 7.12),
                win(7.21, tail),
            ],
            vec![
                win(2.51, 3.08),
                win(3.18, 4.37),
                win(4.46, 5.66),
                win(5.75, 6.95),
                win(7.04, 8.30),
            ],
        )
    } else if electric {
        (
            vec![
                win(d1 + 0.09, 2.88),
                win(2.94, 3.97),
                win(4.03, r0 - 0.06),
                win(r1 + 0.06, 7.25),
                win(7.31, 8.51),
                win(8.57, 9.88),
            ],
            vec![
                win(2.58, 3.80),
                win(3.86, 5.05),
                win(5.11, 6.30),
                win(6.36, 7.55),
                win(7.61, 8.72),
                win(8.78, 9.88),
            ],
        )
    } else {
        (
            vec![
                win(d1 + 0.09, 3.08),
                win(3.18, 4.38),
                win(4.47, 5.67),
                win(5.76, r0 - 0.09),
                win(r1 + 0.08, 8.86),
                win(8.95, 10.1),
                win(10.18, tail),
            ],
            vec![
                win(2.58, 4.04),
                win(4.13, 5.28),
                win(5.37, 6.49),
                win(6.58, 7.50),
                win(7.59, 8.75),
                win(8.84, 9.99),
                win(10.08, tail),
            ],
        )
    };
    let mut left = left;
    left.insert(
        0,
        Window::new([0.41, 1.56], [1.30, HEAD - 0.02], Pane::Sliding),
    );
    let arch = |c: f32, half: f32| Arch {
        center: c,
        half,
        top: 1.10,
        bottom: 0.34,
        cut: if short {
            Vec2::ZERO
        } else {
            Vec2::new(0.23, 0.26)
        },
        white: false,
    };
    let arches = vec![arch(front_axle, 0.585), arch(rear_axle, 0.585)];
    let opening = |a: f32, b: f32| Region::rect(v2(a, 0.30), v2(b, 2.47));
    let vertical = |s: f32, z0: f32, z1: f32| [v2(s, z0), v2(s, z1)];
    let across = |a: f32, b: f32, z: f32| [v2(a, z), v2(b, z)];
    let back = l - 0.36;
    let vent = Region::rect(v2(l - 0.86, 1.95), v2(l - 0.5, 2.27));
    let radiator = Region::rect(v2(l - 1.02, 1.36), v2(l - 0.5, 2.36));
    let lower = if short {
        Region::rect(v2(l - 1.85, 0.48), v2(l - 0.42, 1.12))
    } else {
        Region::rect(v2(l - 1.55, 0.50), v2(l - 0.42, 1.12))
    };
    let curb = Region::points(&[
        (l - 1.15, 0.50),
        (l - 0.70, 0.50),
        (l - 0.70, 0.86),
        (l - 0.36 - 0.05, 0.86),
        (l - 0.36 - 0.05, 1.12),
        (l - 1.15, 1.12),
    ]);
    let axle_seams = [rear_axle - 0.75, rear_axle + 0.75];
    let right = SideLayout {
        windows: right,
        doors: vec![opening(d0, d1), opening(r0, r1)],
        arches: arches.clone(),
        cuts: if electric { vec![] } else { vec![vent, curb] },
        panes: vec![],
        seams: vec![
            across(d1, r0, BELT),
            across(r1, back, BELT),
            vertical(d1 + 1.42, 0.3, BELT),
            vertical((d1 + 1.42 + r0) * 0.5, 0.3, BELT),
            vertical(axle_seams[0], 0.3, BELT),
            vertical(axle_seams[1], 0.3, BELT),
            vertical(l - 1.22, 0.3, 2.53),
        ],
    };
    let left = SideLayout {
        windows: left,
        doors: vec![],
        arches,
        cuts: if electric {
            vec![]
        } else {
            vec![radiator, lower]
        },
        panes: vec![],
        seams: vec![
            across(0.37, back, BELT),
            vertical(1.32, 0.3, BELT),
            vertical(front_axle + 0.75, 0.3, BELT),
            vertical((front_axle + rear_axle) * 0.5, 0.3, BELT),
            vertical(axle_seams[0], 0.3, BELT),
            vertical(axle_seams[1], 0.3, BELT),
            vertical(l - 1.08, 0.3, 2.53),
        ],
    };
    let r = |a: Vec2, b: Vec2, radii: [f32; 4]| Region::polygon(rounded_rect(a, b, radii, 6));
    Plan {
        skin: Skin {
            shell: if electric {
                electric_shell(l)
            } else {
                shell(l)
            },
            offset: 0.0,
            skirt: vec![
                (0.3, 0.33),
                (rear_axle + 0.6, 0.33),
                (l - 0.9, 0.38),
                (l - 0.3, 0.44),
            ],
            ends: [0.37, back],
            right,
            left,
            front_cuts: vec![
                r(GLASS[0], GLASS[1], [0.17, 0.17, 0.10, 0.10]),
                r(SIGN[0], SIGN[1], [0.07; 4]),
            ],
            front_seams: vec![[v2(-1.6, 1.215), v2(1.6, 1.215)]],
            front_bottom: 0.60,
            rear_cuts: if electric {
                vec![trough(l).notch()]
            } else {
                rear_openings(spec)
            },
            rear_seams: vec![
                [v2(-1.6, 1.42), v2(1.6, 1.42)],
                [v2(-1.08, 1.42), v2(-1.08, 2.68)],
                [v2(1.08, 1.42), v2(1.08, 2.68)],
                [v2(-1.08, 2.68), v2(1.08, 2.68)],
                [v2(-1.0, 0.70), v2(-1.0, 1.42)],
                [v2(1.0, 0.70), v2(1.0, 1.42)],
            ],
            rear_bottom: 0.60,
            open: [false; 2],
            roof_cuts: if electric {
                vec![trough(l).opening()]
            } else {
                vec![]
            },
        },
        glass: GLASS,
        short,
        electric,
    }
}

/// Whether the bus came with one wide grille on the rear, and without a sign.
fn plain_rear(spec: &VehicleSpec) -> bool {
    spec.id == "gillig-lf29-hop"
}

fn rear_openings(spec: &VehicleSpec) -> Vec<Region> {
    if plain_rear(spec) {
        return vec![Region::rect(v2(-0.81, 2.04), v2(0.85, 2.55))];
    }
    vec![
        Region::rect(v2(0.03, 2.055), v2(0.82, 2.54)),
        Region::rect(v2(-0.78, 2.055), v2(-0.03, 2.54)),
        Region::rect(v2(0.295, 1.74), v2(0.915, 1.955)),
        Region::rect(v2(0.065, 1.335), v2(0.915, 1.465)),
        Region::rect(v2(-0.305, 1.335), v2(-0.005, 1.465)),
    ]
}

pub fn build(spec: &VehicleSpec, detail: Detail) -> VehicleModel {
    let p = plan(spec);
    let mut m = VehicleModel {
        id: spec.id.clone(),
        length: spec.length,
        sheet: Some(Sheet::new(spec.length, &p.skin.shell, &p.skin.shell)),
        ..Default::default()
    };
    let body = m.node("body", None, Affine3A::IDENTITY);
    p.skin.declare(&mut m, body);
    let shell_node = m.node("shell", Some(body), Affine3A::IDENTITY);
    for &level in detail.levels() {
        m.mesh(shell_node, level, |b| {
            p.skin.paint(b);
            exterior(b, spec, &p);
        });
    }
    super::gillig_cabin::build(&mut m, spec, &p, detail);
    super::gillig_cab::build(&mut m, detail, false, &spec.id);
    m.windshield = GLASS[1] - GLASS[0];
    lamps(&mut m, spec, &p, detail);
    wheels(&mut m, spec, detail);
    let shell = &p.skin.shell;
    let newer = newer(spec);
    for (i, d) in spec.doors.iter().enumerate() {
        let leaf = Leaf {
            width: 0.0,
            height: 2.05,
            frame: (Mat::Paint, 0xffffff),
            border: if i == 0 { 0.085 } else { 0.135 },
            // Newer buses have windows only in the upper half of the rear door.
            kick: if i == 0 || !newer { 0.14 } else { 1.02 },
            midrail: None,
            panel: false,
        };
        door_pair(&mut m, detail, body, 0.0, shell, i, d, leaf, FLOOR - 0.02);
    }
    let sill = v3(-spec.doors[0].offset, -1.262, FLOOR);
    ramp_at(&mut m, detail, sill, 0.82, 1.18);
    signs(&mut m, spec, &p, detail);
    front_rack(&mut m, detail, v3(0.13, 0.0, 0.50), (Mat::Steel, 0xc9c8c4));
    for (name, side) in [("right", -1.0f32), ("left", 1.0)] {
        // The arm leaves the front corner above the windshield.
        let root = shell.side_patch(side < 0.0).at(v2(0.30, 2.44));
        let mount = if side > 0.0 {
            v3(-0.22, 1.66, 2.44)
        } else {
            v3(0.12, -1.50, 2.44)
        };
        outside_mirror(&mut m, detail, name, root, mount);
    }
    let front = shell.front_patch();
    for (name, y, sweep) in [("right", -0.42, [1.80, 0.42]), ("left", 0.62, [1.25, 2.62])] {
        let at = v2(y, 1.235);
        front_wiper(&mut m, detail, name, &front, GLASS, at, 0.62, 0.80, sweep);
    }
    m
}

fn exterior(b: &mut Builder, spec: &VehicleSpec, p: &Plan) {
    let shell = &p.skin.shell;
    let l = spec.length;
    p.skin.trim(b, [0.075, 0.045]);
    let front = shell.front_patch();
    GLAZING.build(b, &front);
    // Sign box.
    b.set(Mat::Satin, BLACK);
    let segs = b.segs(6, 1);
    let sign = rounded_rect(SIGN[0], SIGN[1], [0.07; 4], segs);
    if b.detail > 0.2 {
        gasket(b, &front, &sign, 0.034, 0.006);
        b.set(Mat::Windshield, 0xffffff);
        b.sheet(
            &front,
            &Region::polygon(sign.iter().map(|q| inset(*q, SIGN, 0.03))),
            -0.004,
            rim(0.0, 0.0),
        );
    }
    b.set(Mat::Matte, 0x0a0a0b);
    b.sheet(
        &front,
        &Region::rect(SIGN[0], SIGN[1]),
        if b.detail > 0.2 { -0.075 } else { 0.0 },
        rim(0.0, 0.0),
    );
    bumpers(b, shell);
    if p.electric {
        pods(b, shell, (Mat::Paint, 0xffffff));
    } else {
        rear(b, spec, shell);
    }
    // Post between the windshield and the front door, and the door's header.
    let right = shell.side_patch(true);
    b.set(Mat::Satin, BLACK);
    let d = &spec.doors[0];
    let (d0, d1) = (d.offset - d.width * 0.5, d.offset + d.width * 0.5);
    let post = [
        Region::rect(v2(0.335, 0.27), v2(d0 + 0.008, 2.535)),
        Region::rect(v2(d1 - 0.008, 0.33), v2(d1 + 0.045, 2.50)),
        Region::rect(v2(d0, 2.42), v2(d1, 2.50)),
    ];
    for r in &post {
        b.sheet(&right, r, 0.004, rim(0.003, 0.02));
    }
    let d = &spec.doors[1];
    let (r0, r1) = (d.offset - d.width * 0.5, d.offset + d.width * 0.5);
    for r in [
        Region::rect(v2(r0 - 0.035, 0.33), v2(r0 + 0.008, 2.50)),
        Region::rect(v2(r1 - 0.008, 0.33), v2(r1 + 0.035, 2.50)),
        Region::rect(v2(r0, 2.42), v2(r1, 2.50)),
    ] {
        b.sheet(&right, &r, 0.004, rim(0.003, 0.02));
    }
    // Yellow sill edges.
    b.set(Mat::Satin, 0xe0b020);
    for (a, c) in [(d0, d1), (r0, r1)] {
        b.block(
            v3(-c + 0.03, -1.292, FLOOR - 0.045),
            v3(-a - 0.03, -1.24, FLOOR + 0.001),
            0.004,
        );
    }
    drip_rail(b, shell, RAIL, [0.36, l - 0.37], 0.02);
    // Side grilles.
    let mesh = (Mat::Paint, 0xffffff);
    let left = shell.side_patch(false);
    for r in &p.skin.left.cuts {
        grille(b, &left, r, mesh);
    }
    for (r, bar) in p.skin.right.cuts.iter().zip([(Mat::Satin, 0x3a3b3d), mesh]) {
        grille(b, &right, r, bar);
    }
    if p.electric && b.detail > 0.2 {
        let z = [SILL - 0.03, HEAD + 0.02];
        window_band(
            b,
            &p.skin,
            true,
            z,
            &[[d1 + 0.05, r0 - 0.04], [r1 + 0.04, 9.92]],
        );
        window_band(b, &p.skin, false, z, &[[2.54, 9.92]]);
    }
    if b.detail > 0.35 {
        // Fuel, coolant, and service doors with latches.  No photo shows where
        // the short bus has the one which its rear door leaves no room for.
        for (p, s, z, w, h) in [
            (&right, l - 1.92, 0.72, 0.30, 0.20),
            (&right, l - 0.72, 0.62, 0.24, 0.14),
            (&left, 1.02, 1.02, 0.18, 0.14),
        ]
        .into_iter()
        .chain((l > 10.0).then_some((
            &right,
            spec.axles[1].offset - 1.25,
            0.72,
            0.32,
            0.20,
        ))) {
            b.set(Mat::Paint, 0xffffff);
            b.sheet(
                p,
                &Region::rounded(v2(s, z), v2(s + w, z + h), 0.012, 2),
                0.002,
                rim(0.0015, 0.003),
            );
            b.set(Mat::Matte, 0x101010);
            b.sheet(
                p,
                &Region::rect(v2(s + 0.02, z + h * 0.42), v2(s + 0.07, z + h * 0.58)),
                0.004,
                rim(0.001, 0.003),
            );
        }
        // Speaker, and exterior door valve, beside the front door.
        b.set(Mat::Matte, 0x2a2a2b);
        round(b, &right, v2(2.98, 1.02), 0.032);
        round(b, &right, v2(3.42, 0.47), 0.05);
        // Camera domes under the roof edge.
        for (p, s) in [(&right, 0.90), (&left, 1.20)] {
            let c = p.above(v2(s, 2.665), 0.0);
            let n = p.normal(v2(s, 2.665));
            b.set(Mat::Satin, 0xd8d8d4);
            b.lathe(
                c,
                n,
                &[
                    (0.055, 0.0),
                    (0.055, 0.025),
                    (0.045, 0.05),
                    (0.02, 0.085),
                    (0.0, 0.088),
                ],
                18,
            );
        }
        // Mud flaps.
        b.set(Mat::Rubber, RUBBER);
        for a in &spec.axles {
            for y in [-1.14, 1.14] {
                b.block(
                    v3(-a.offset - 0.60, y - 0.14, 0.16),
                    v3(-a.offset - 0.588, y + 0.14, 0.55),
                    0.0,
                );
            }
        }
    }
    let wells: Vec<(f32, f32)> = spec.axles.iter().map(|a| (a.offset, 0.585)).collect();
    underbody(b, 1.25, [0.34, l - 0.36], [0.24, 0.34], &wells);
    axles(b, &spec.axles);
    if p.electric {
        trough(l).build(b, shell);
        batteries(b, l);
    } else {
        roof(b, shell, spec, p.short);
    }
}

fn round(b: &mut Builder, p: &dyn Patch, at: Vec2, r: f32) {
    let segs = b.segs(18, 6);
    b.sheet(p, &Region::circle(at, r, segs), 0.003, rim(0.002, 0.003));
}

pub(super) fn bumpers(b: &mut Builder, shell: &Shell) {
    let front = shell.front_patch();
    let x = front.from_side(0.37);
    // Front: a deep rounded rubber section that wraps the corners.
    b.set(Mat::Matte, 0x1d1e20);
    let path: Vec<Vec2> = (0..=2).map(|i| v2(x - x * i as f32, 0.46)).collect();
    // The path runs from the left to the right with "away" pointing down.
    let section = [
        (-0.165, 0.01),
        (-0.160, 0.055),
        (-0.145, 0.078),
        (-0.10, 0.088),
        (0.0, 0.090),
        (0.07, 0.082),
        (0.13, 0.060),
        (0.165, 0.025),
        (0.17, -0.06),
    ];
    let pts: Vec<Vec2> = section.iter().map(|&(a, d)| v2(a, d)).collect();
    let run: Vec<Vec2> = path.iter().rev().copied().collect();
    let coarse: Vec<Vec2> = pts.iter().step_by(2).copied().collect();
    let pts = if b.detail > 0.4 { pts } else { coarse };
    let run = if front.right_handed() {
        path.iter().rev().copied().collect::<Vec<_>>()
    } else {
        run
    };
    let run: Vec<Vec2> = run.into_iter().rev().collect();
    b.bead(
        &front,
        &run.iter().rev().copied().collect::<Vec<_>>(),
        false,
        &pts,
    );
    // Rear: three straight steel-backed modules.
    let l = shell.length;
    b.set(Mat::Matte, 0x1e1f21);
    for (y0, y1) in [(-1.27, -0.86), (-0.85, 0.85), (0.86, 1.27)] {
        b.block(v3(-l, y0, 0.44), v3(-l + 0.22, y1, 0.66), 0.022);
        b.block(
            v3(-l + 0.012, y0 + 0.01, 0.60),
            v3(-l + 0.2, y1 - 0.01, 0.685),
            0.02,
        );
    }
    if b.detail > 0.35 {
        for y in [-0.72, 0.72] {
            b.block(
                v3(-l - 0.008, y - 0.035, 0.45),
                v3(-l + 0.05, y + 0.035, 0.67),
                0.012,
            );
        }
        // Tow eyes and license plate bracket sit below and above.
        b.set(Mat::Matte, 0x111112);
        b.block(v3(-l + 0.1, -0.5, 0.36), v3(-l + 0.4, 0.5, 0.45), 0.01);
    }
}

/// Pods that hold the tail lamps.
fn pods(b: &mut Builder, shell: &Shell, (mat, color): (Mat, u32)) {
    let p = shell.rear_patch();
    b.set(mat, color);
    for y in [-1.0, 1.0] {
        let r = Region::rounded(
            v2(y * 1.17 - 0.12, 0.66),
            v2(y * 1.17 + 0.12, 1.40),
            0.05,
            b.segs(5, 1),
        );
        b.sheet(&p, &r, 0.03, rim(0.02, 0.05));
    }
}

/// Packs in the trough of the electric bus.
fn batteries(b: &mut Builder, l: f32) {
    if b.detail < 0.2 {
        return;
    }
    for (s0, s1, half, top) in [
        (1.9, 4.3, 0.66, 3.22),
        (4.5, 6.9, 0.72, 3.16),
        (7.1, l - 0.5, 0.72, 3.16),
    ] {
        b.set(Mat::Satin, 0xe2e1db);
        b.block(v3(-s1, -half, 2.82), v3(-s0, half, top), 0.03);
        if b.detail < 0.35 {
            continue;
        }
        b.set(Mat::Satin, 0xc9c8c2);
        for k in 1..4 {
            let x = -s0 - (s1 - s0) * k as f32 / 4.0;
            b.block(
                v3(x - 0.012, -half + 0.05, top - 0.01),
                v3(x + 0.012, half - 0.05, top + 0.010),
                0.004,
            );
        }
    }
}

fn rear(b: &mut Builder, spec: &VehicleSpec, shell: &Shell) {
    let p = shell.rear_patch();
    let plain = plain_rear(spec);
    let mesh = if plain {
        (Mat::Satin, 0xc6c4ba)
    } else {
        (Mat::Paint, 0xffffff)
    };
    for r in rear_openings(spec) {
        grille(b, &p, &r, mesh);
    }
    if plain {
        pods(b, shell, (Mat::Satin, 0x3b3d40));
        if b.detail > 0.35 {
            b.set(Mat::Satin, 0xc6c4ba);
            for z in [2.13, 2.24, 2.35, 2.46] {
                let slat = Region::rect(v2(-0.80, z - 0.022), v2(0.84, z + 0.022));
                b.sheet(&p, &slat, 0.012, rim(0.004, 0.012));
            }
        }
        return;
    }
    pods(b, shell, (Mat::Paint, 0xffffff));
    if b.detail < 0.35 {
        return;
    }
    // Advertising frame.
    b.set(Mat::Satin, BLACK);
    let outer = Region::rounded(v2(-0.93, 0.68), v2(0.93, 1.19), 0.03, 3);
    let inner = Region::rect(v2(-0.885, 0.72), v2(0.885, 1.15));
    b.sheet(&p, &outer.minus(&inner), 0.014, rim(0.003, 0.014));
    b.set(Mat::Paint, 0xffffff);
    b.sheet(&p, &inner, 0.004, rim(0.0, 0.0));
    // Route sign housing.
    b.set(Mat::Satin, BLACK);
    let sign = Region::rounded(v2(-0.935, 1.69), v2(-0.315, 2.03), 0.05, 4);
    b.sheet(&p, &sign, 0.05, rim(0.012, 0.06));
    // Handle bar across the engine door, and latches.
    b.set(Mat::Matte, 0x3a3b3c);
    for (x0, x1) in [(-0.62, -0.18), (0.18, 0.62)] {
        b.sheet(
            &p,
            &Region::rounded(v2(x0, 2.035), v2(x1, 2.055), 0.01, 3),
            0.014,
            rim(0.004, 0.014),
        );
    }
}

fn roof(b: &mut Builder, shell: &Shell, spec: &VehicleSpec, short: bool) {
    if b.detail < 0.2 {
        return;
    }
    let l = spec.length;
    let top = |x: f32, y: f32| v3(x, y, shell.roof_height(v2(x, y)));
    if b.detail > 0.35 {
        hatch(b, top(if short { -2.6 } else { -3.0 }, 0.0));
        hatch(b, top(-l + 3.6, 0.0));
        // Antennas behind the sign.
        b.set(Mat::Satin, 0xe4e4e0);
        for (x, y, r, h) in [
            (-0.95, 0.55, 0.045, 0.06),
            (-1.15, 0.05, 0.035, 0.05),
            (-1.3, -0.5, 0.05, 0.03),
        ] {
            b.lathe(
                top(x, y),
                Vec3::Z,
                &[(r, -0.02), (r, h * 0.4), (r * 0.6, h), (0.0, h * 1.05)],
                16,
            );
        }
    }
    // Air conditioner intake over the engine.
    b.set(Mat::Satin, 0xe4e4e0);
    let c = top(-l + 0.71, -0.16);
    b.block(
        c + v3(-0.30, -0.83, -0.06),
        c + v3(0.30, 0.83, 0.012),
        0.012,
    );
    let f = Flat::new(c + v3(0.0, 0.0, 0.014), Vec3::X, Vec3::Y);
    grille(
        b,
        &f,
        &Region::rect(v2(-0.25, -0.77), v2(0.25, 0.77)),
        (Mat::Satin, 0xa9aaa6),
    );
    if plain_rear(spec) {
        short_exhaust(b, top(-l + 0.38, 0.36));
    } else {
        exhaust(b, top(-l + 0.38, 0.93));
    }
}

/// Short dark pipe which leans toward the street side, where it opens.
fn short_exhaust(b: &mut Builder, base: Vec3) {
    let end = base + v3(0.0, 0.17, 0.085);
    let path = [base - v3(0.0, 0.0, 0.05), base + v3(0.0, 0.09, 0.075), end];
    b.set(Mat::Satin, 0x35332f);
    b.tube(&fillet(&path, 0.08, 6), 0.06, 18);
    b.set(Mat::Matte, 0x050505);
    b.lathe(
        end + v3(0.0, 0.002, 0.0),
        Vec3::Y,
        &[(0.055, 0.0), (0.0, 0.0)],
        18,
    );
}

/// Low elbow at the street side's rear corner, with a flared outlet which
/// opens to the rear.
fn exhaust(b: &mut Builder, base: Vec3) {
    b.within(
        Affine3A::from_rotation_translation(Quat::from_rotation_z(PI - 0.42), base),
        |b| {
            b.set(Mat::Matte, 0x141414);
            b.lathe(
                Vec3::ZERO,
                Vec3::Z,
                &[(0.115, -0.02), (0.115, 0.012), (0.06, 0.016)],
                12,
            );
            let height = 0.175;
            let throat = 0.25;
            b.set(Mat::Satin, 0xaaa195);
            let path = [
                v3(0.0, 0.0, -0.05),
                v3(0.0, 0.0, height),
                v3(throat, 0.0, height),
            ];
            b.tube(&fillet(&path, 0.13, 8), 0.062, 18);
            b.cylinder(
                v3(throat - 0.04, 0.0, height),
                v3(throat - 0.015, 0.0, height),
                0.07,
                18,
            );
            // Corners of the flare, around the throat and around the mouth, which
            // turns back toward the rear.
            let corners = |inset: f32| {
                [
                    (throat, 0.0, 0.066, 0.066),
                    (throat + 0.25, -0.22, 0.27, 0.075),
                ]
                .map(|(x, turn, y, z)| {
                    let (y, z) = (y - inset, z - inset);
                    [(-y, -z), (y, -z), (y, z), (-y, z)]
                        .map(|(y, z)| v3(x + turn * y, y, height + z))
                })
            };
            b.set(Mat::Satin, 0xb4aea4);
            let [near, far] = corners(0.0);
            let [back, mouth] = corners(0.004);
            for i in 0..4 {
                let k = (i + 1) % 4;
                b.quad([near[k], far[k], far[i], near[i]]);
                b.quad([far[k], mouth[k], mouth[i], far[i]]);
            }
            b.set(Mat::Matte, 0x35302b);
            for i in 0..4 {
                let k = (i + 1) % 4;
                b.quad([back[i], mouth[i], mouth[k], back[k]]);
            }
            b.quad(back);
            b.set(Mat::Satin, 0x8c857c);
            for t in [-0.5f32, 0.0, 0.5] {
                let along = v3(0.16, 0.13 * t, 0.0);
                let end = v3(throat + 0.242 - 0.058 * t, 0.26 * t, height);
                let (up, side) = (v3(0.0, 0.0, 0.069), v3(0.0, 0.0015, 0.0));
                let [a, d] = [end - along, end];
                b.quad([a - up + side, a + up + side, d + up + side, d - up + side]);
                b.quad([a - up - side, d - up - side, d + up - side, a + up - side]);
            }
        },
    );
}

fn lamps(m: &mut VehicleModel, spec: &VehicleSpec, p: &Plan, detail: Detail) {
    let shell = &p.skin.shell;
    let front = shell.front_patch();
    let rear = shell.rear_patch();
    let l = spec.length;
    // Chrome bezels and dark cavities belong to the trim.
    let trim = m.node("trim.lamps", Some(0), Affine3A::IDENTITY);
    for &level in detail.levels() {
        if level > Level::Near {
            continue;
        }
        m.mesh(trim, level, |b| {
            let segs = b.segs(4, 1);
            for side in [-1.0f32, 1.0] {
                b.set(Mat::Chrome, 0xffffff);
                let (a, c) = (side * 0.76, side * 1.10);
                let (x0, x1) = (a.min(c), a.max(c));
                let outer = Region::rounded(v2(x0, 0.715), v2(x1, 0.895), 0.03, segs);
                b.sheet(&front, &outer, 0.008, rim(0.006, 0.014));
                if b.detail > 0.35 {
                    for k in 0..2 {
                        let x = x0 + 0.018 + 0.155 * k as f32;
                        let r = Region::rounded(v2(x, 0.735), v2(x + 0.148, 0.875), 0.02, segs);
                        b.set(Mat::Matte, 0x3a3b3d);
                        b.sheet(&front, &r, 0.0145, rim(0.0, 0.0));
                        b.set(Mat::Chrome, 0xd8dade);
                        let c = front.above(v2(x + 0.074, 0.805), 0.015);
                        b.lathe(
                            c,
                            front.normal(v2(x + 0.074, 0.805)),
                            &[(0.066, 0.0), (0.05, 0.004), (0.02, 0.002)],
                            20,
                        );
                        b.set(Mat::Lens, 0xffffff);
                        b.sheet(&front, &r, 0.024, rim(0.004, 0.01));
                    }
                }
                // Amber turn lamp housing at the corner.
                b.set(Mat::Chrome, 0xe8e8e8);
                let (a, c) = (side * 1.115, side * 1.40);
                let (x0, x1) = (a.min(c), a.max(c));
                b.sheet(
                    &front,
                    &Region::rounded(v2(x0, 0.735), v2(x1, 0.885), 0.03, segs),
                    0.004,
                    rim(0.004, 0.01),
                );
            }
            // Bezels of the tail lamps.
            for side in [-1.0f32, 1.0] {
                for k in 0..4 {
                    tail_ring(b, &rear, tail(side, k), 0.03, 0.069);
                }
            }
        });
    }
    let headlamps = |b: &mut Builder, k: f32| {
        for side in [-1.0f32, 1.0] {
            let x = side * (0.852 + 0.155 * k);
            let q = v2(x, 0.805);
            let segs = b.segs(16, 6);
            b.sheet(
                &front,
                &Region::circle(q, 0.03, segs),
                0.0185,
                rim(0.0, 0.0),
            );
        }
    };
    let low = lamp(
        m,
        detail,
        "lamp.low_beam",
        Mat::LampHeadlight,
        0xf2f2ee,
        |b| headlamps(b, 1.0),
    );
    let high = lamp(
        m,
        detail,
        "lamp.high_beam",
        Mat::LampHeadlight,
        0xf2f2ee,
        |b| headlamps(b, 0.0),
    );
    for side in [-1.0f32, 1.0] {
        for (node, name, down, power) in [
            (low, "lamp.low_beam", -0.045, 20_000.0),
            (high, "lamp.high_beam", -0.005, 38_000.0),
        ] {
            m.beams.push(headlight(
                node,
                name,
                v3(0.02, side * 0.95, 0.805),
                down,
                side * 0.02,
                power,
            ));
        }
    }
    for (name, side) in [("lamp.turn_left", 1.0f32), ("lamp.turn_right", -1.0)] {
        lamp(m, detail, name, Mat::LampAmber, AMBER, |b| {
            let segs = b.segs(4, 1);
            let (a, c) = (side * 1.128, side * 1.39);
            b.sheet(
                &front,
                &Region::rounded(v2(a.min(c), 0.748), v2(a.max(c), 0.872), 0.022, segs),
                0.018,
                rim(0.008, 0.014),
            );
            let sp = shell.side_patch(side < 0.0);
            let s2 = spec.axles[1].offset;
            // The short bus has the rear door close to the wheels.
            let ahead = if side < 0.0 && spec.length < 10.0 {
                0.42
            } else {
                0.72
            };
            for s in [1.68, s2 - ahead, s2 + 0.72] {
                marker(b, &sp, v2(s, 1.12), v2(0.12, 0.05), Mat::LampAmber, AMBER);
            }
            tail_lens(b, &rear, tail(side, 3), 0.034, 0.069);
        });
    }
    lamp(m, detail, "lamp.brake", Mat::LampRed, RED, |b| {
        for side in [-1.0f32, 1.0] {
            tail_lens(b, &rear, tail(side, 2), 0.034, 0.069);
        }
        // The electric bus has no lamps in the middle.
        let middle: &[f32] = if p.electric { &[] } else { &[-0.065, 0.115] };
        for &x in middle {
            let q = v2(x, 1.86);
            round_lamp(
                b,
                rear.at(q),
                rear.normal(q),
                0.058,
                (Mat::Rubber, RUBBER),
                (Mat::LampRed, RED),
            );
        }
    });
    lamp(m, detail, "lamp.tail", Mat::LampRed, RED, |b| {
        for side in [-1.0f32, 1.0] {
            tail_lens(b, &rear, tail(side, 1), 0.034, 0.069);
        }
        for x in [-1.12, -0.24, 0.0, 0.24, 1.12] {
            marker(b, &rear, v2(x, 2.765), v2(0.13, 0.045), Mat::LampRed, RED);
        }
        for right in [true, false] {
            marker(
                b,
                &shell.side_patch(right),
                // Behind the fleet number, or below the number on the newer
                // buses, which sits higher.
                if newer(spec) {
                    v2(l - 0.60, 2.635)
                } else {
                    v2(l - 0.32, 2.665)
                },
                v2(0.12, 0.045),
                Mat::LampRed,
                RED,
            );
        }
    });
    lamp(m, detail, "lamp.reverse", Mat::LampWhite, 0xd4d6d6, |b| {
        for side in [-1.0f32, 1.0] {
            tail_lens(b, &rear, tail(side, 0), 0.034, 0.069);
        }
    });
    lamp(m, detail, "lamp.marker", Mat::LampAmber, AMBER, |b| {
        for x in [-0.98, -0.2, 0.0, 0.2, 0.98] {
            marker(
                b,
                &front,
                v2(x, 2.835),
                v2(0.13, 0.045),
                Mat::LampAmber,
                AMBER,
            );
        }
        for right in [true, false] {
            let sp = shell.side_patch(right);
            marker(
                b,
                &sp,
                v2(0.66 - if right { 0.0 } else { 0.16 }, 2.665),
                v2(0.12, 0.045),
                Mat::LampAmber,
                AMBER,
            );
            marker(
                b,
                &sp,
                v2(spec.length * 0.5 - 0.1, 0.44),
                v2(0.12, 0.05),
                Mat::LampAmber,
                AMBER,
            );
        }
    });
    lamp(m, detail, "lamp.kneel", Mat::LampAmber, 0xc06818, |b| {
        let q = v2(1.80, 1.16);
        let sp = shell.side_patch(true);
        round_lamp(
            b,
            sp.at(q),
            sp.normal(q),
            0.028,
            (Mat::Rubber, RUBBER),
            (Mat::LampAmber, 0xc06818),
        );
    });
    if plain_rear(spec) {
        return;
    }
    if p.electric {
        // Dark unless lit.
        lamp(m, detail, "lamp.yield", Mat::LampRed, 0x20262a, |b| {
            let sign = Region::points(&[(0.866, 2.07), (0.997, 2.29), (0.735, 2.29)]);
            b.sheet(&rear, &sign, 0.004, rim(0.0, 0.004));
        });
        return;
    }
    lamp(m, detail, "lamp.yield", Mat::LampRed, 0x8a1014, |b| {
        let q = v2(0.93, 2.10);
        round_lamp(
            b,
            rear.at(q),
            rear.normal(q),
            0.085,
            (Mat::Rubber, RUBBER),
            (Mat::LampRed, 0x8a1014),
        );
    });
}

/// Tail lamps from the bottom: reverse, tail, brake, and turn.
fn tail(side: f32, slot: u32) -> Vec2 {
    v2(side * 1.17, 0.765 + 0.175 * slot as f32)
}

/// Signs on the front, and in the first window on the curb side.
pub(super) fn destination(m: &mut VehicleModel, p: &Plan, detail: Detail, z: f32, size: Vec2) {
    let shell = &p.skin.shell;
    let front = shell.front_patch();
    let q = v2(0.0, z);
    let (c, n) = (front.above(q, -0.06), front.normal(q));
    screen(m, detail, "sign.front", c, n, size, [160, 16], true);
    let side = shell.side_patch(true);
    let w = &p.skin.right.windows[0];
    let q = v2((w.min.x + w.max.x) * 0.5, (VENT + HEAD) * 0.5 - 0.01);
    screen(
        m,
        detail,
        "sign.side",
        side.above(q, -0.05),
        side.normal(q),
        v2((w.max.x - w.min.x - 0.08).min(1.02), 0.17),
        [96, 8],
        true,
    );
}

fn signs(m: &mut VehicleModel, spec: &VehicleSpec, p: &Plan, detail: Detail) {
    let shell = &p.skin.shell;
    let front = shell.front_patch();
    let z = (SIGN[0].y + SIGN[1].y) * 0.5;
    destination(m, p, detail, z, v2(1.72, 0.19));
    if !p.electric && !plain_rear(spec) {
        let rear = shell.rear_patch();
        let q = v2(-0.625, 1.86);
        screen(
            m,
            detail,
            "sign.rear",
            rear.above(q, 0.063),
            rear.normal(q),
            v2(0.44, 0.19),
            [48, 16],
            true,
        );
    }
    if m.id.ends_with("hop") {
        return;
    }
    let q = v2(-1.0, 1.52);
    screen(
        m,
        detail,
        "sign.block",
        front.above(q, -0.05),
        front.normal(q),
        v2(0.20, 0.10),
        [40, 12],
        true,
    );
}
