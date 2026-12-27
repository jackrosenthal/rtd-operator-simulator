//! ENC E-Z Rider II, 35-foot, of the HOP.
//!
//! Measured from a photo of 25, which shows the front and the street side.
//! The curb side and the rear are assumed.

use glam::{Affine3A, Vec2, Vec3};
use rtd_core::vehicle::VehicleSpec;

use super::Detail;
use super::common::*;
use super::gillig::{FLOOR, Plan, bumpers, destination};
use super::lamps::Lamps;
use crate::build::{Builder, rim};
use crate::model::VehicleModel;
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::{Curve, End, Patch, Shell};
use crate::region::{Region, rounded_rect};
use crate::skin::{Sheet, SideLayout, Skin, drip_rail, underbody};

const SILL: f32 = 1.50;
const HEAD: f32 = 2.50;
const VENT: f32 = 2.24;
const GLASS: [Vec2; 2] = [Vec2::new(-1.22, 1.13), Vec2::new(1.22, 2.34)];
const GLAZING: Glazing = Glazing {
    glass: GLASS,
    radii: [0.12; 4],
    gasket: 0.045,
    divided: true,
    shade: 0.0,
};
const SIGN: [Vec2; 2] = [Vec2::new(-0.88, 2.44), Vec2::new(0.88, 2.76)];

fn shell(length: f32) -> Shell {
    Shell {
        length,
        half_width: 1.295,
        top: 2.94,
        side: Curve::new(&[(0.3, 0.010), (1.2, 0.0), (2.55, 0.030), (2.75, 0.045)]),
        front: End {
            inset: Curve::new(&[(0.3, 0.08), (1.1, 0.09), (2.3, 0.15), (2.75, 0.19)]),
            bow: 0.045,
            corner: 0.20,
            reach: 0.37,
            depth: None,
            brow: 0.12,
        },
        rear: End {
            inset: Curve::new(&[(0.4, 0.08), (1.2, 0.09), (2.75, 0.13)]),
            bow: 0.02,
            corner: 0.16,
            reach: 0.32,
            depth: None,
            brow: 0.10,
        },
        edge: Vec2::new(0.17, 0.22),
        crown: 0.04,
        sag: None,
    }
}

fn plan(spec: &VehicleSpec) -> Plan {
    let l = spec.length;
    let door = |i: usize| {
        let d = &spec.doors[i];
        [d.offset - d.width * 0.5, d.offset + d.width * 0.5]
    };
    let ([d0, d1], [r0, r1]) = (door(0), door(1));
    let win = |a: f32, b: f32| Window::new([a, b], [SILL, HEAD], Pane::Vent(VENT));
    let right = vec![
        win(d1 + 0.09, 2.74),
        win(2.81, 3.75),
        win(3.82, 4.76),
        win(4.83, r0 - 0.09),
        win(r1 + 0.09, 7.73),
        win(7.80, 8.72),
        win(8.79, 9.72),
    ];
    let mut left = vec![Window {
        slant: Vec2::new(0.55, 0.16),
        ..Window::new([0.42, 1.55], [1.30, HEAD - 0.04], Pane::Sliding)
    }];
    left.extend(
        [
            (2.13, 2.70),
            (2.77, 3.74),
            (3.81, 4.79),
            (4.86, 5.79),
            (5.86, 6.77),
            (6.84, 7.71),
            (7.78, 8.70),
            (8.77, 9.72),
        ]
        .map(|(a, b)| win(a, b)),
    );
    let axle = [spec.axles[0].offset, spec.axles[1].offset];
    let arches: Vec<Arch> = axle
        .iter()
        .map(|&center| Arch {
            center,
            half: 0.60,
            top: 1.10,
            bottom: 0.32,
            cut: Vec2::ZERO,
            white: false,
        })
        .collect();
    let vertical = |s: f32| [v2(s, 0.32), v2(s, 1.26)];
    let seams = vec![
        [v2(0.38, 1.26), v2(l - 0.36, 1.26)],
        vertical(axle[0] + 0.78),
        vertical((axle[0] + axle[1]) * 0.5),
        vertical(axle[1] - 0.78),
        vertical(axle[1] + 0.78),
    ];
    let opening = |a: f32, b: f32| Region::rect(v2(a, 0.30), v2(b, 2.47));
    let ends = |p: [Vec2; 2], r: f32| Region::polygon(rounded_rect(p[0], p[1], [r; 4], 6));
    Plan {
        skin: Skin {
            shell: shell(l),
            offset: 0.0,
            skirt: vec![(0.3, 0.32), (axle[1] + 0.6, 0.32), (l - 0.3, 0.42)],
            ends: [0.37, l - 0.35],
            right: SideLayout {
                windows: right,
                doors: vec![opening(d0, d1), opening(r0, r1)],
                arches: arches.clone(),
                seams: seams[1..].to_vec(),
                ..SideLayout::default()
            },
            left: SideLayout {
                windows: left,
                arches,
                cuts: vec![
                    Region::rounded(v2(9.62, 0.50), v2(10.40, 1.16), 0.03, 2),
                    Region::rect(v2(10.30, 2.33), v2(10.46, 2.45)),
                ],
                seams,
                ..SideLayout::default()
            },
            front_cuts: vec![ends(GLASS, 0.12), ends(SIGN, 0.10)],
            front_seams: vec![],
            front_bottom: 0.60,
            rear_cuts: vec![louver()],
            rear_seams: vec![
                [v2(-0.98, 1.62), v2(0.98, 1.62)],
                [v2(-0.98, 0.70), v2(-0.98, 1.62)],
                [v2(0.98, 0.70), v2(0.98, 1.62)],
            ],
            rear_bottom: 0.60,
            open: [false; 2],
            roof_cuts: vec![],
        },
        glass: GLASS,
        short: false,
        electric: false,
    }
}

/// Opening in the engine's door.
fn louver() -> Region {
    Region::rounded(v2(-0.80, 1.22), v2(0.80, 1.52), 0.02, 2)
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
    let outside = m.node("shell", Some(body), Affine3A::IDENTITY);
    for &level in detail.levels() {
        m.mesh(outside, level, |b| {
            p.skin.paint(b);
            exterior(b, spec, &p);
        });
    }
    super::gillig_cabin::build(&mut m, spec, &p, detail);
    super::gillig_cab::build(&mut m, detail, false, &spec.id);
    m.windshield = GLAZING.size();
    Lamps {
        eyes: [
            (v2(1.06, 1.03), 0.050),
            (v2(1.06, 0.89), 0.050),
            (v2(1.06, 0.75), 0.050),
        ],
        tails: [
            v2(1.13, 0.80),
            v2(1.13, 0.98),
            v2(1.13, 1.16),
            v2(1.13, 1.34),
        ],
        tail_radius: 0.069,
        turn_sides: &[v2(1.60, 0.74), v2(5.10, 0.74)],
        amber_sides: &[v2(0.62, 2.68), v2(5.40, 2.70)],
        red_sides: &[v2(10.40, 2.54), v2(10.40, 0.56)],
        amber_front: &[-0.98, -0.2, 0.0, 0.2, 0.98].map(|y| v2(y, 2.845)),
        red_rear: &[-0.98, -0.2, 0.0, 0.2, 0.98].map(|y| v2(y, 2.80)),
        brakes: &[v2(0.0, 2.60)],
        kneel: v2(1.90, 1.18),
        yields: v2(0.90, 2.10),
    }
    .build(&mut m, detail, shell);
    wheels(&mut m, spec, detail);
    for (i, d) in spec.doors.iter().enumerate() {
        let leaf = Leaf {
            width: 0.0,
            height: 2.05,
            frame: (Mat::Satin, 0xe2e2dd),
            border: 0.075,
            kick: 0.14,
            midrail: None,
            panel: false,
        };
        door_pair(&mut m, detail, body, 0.0, shell, i, d, leaf, FLOOR - 0.02);
    }
    let sill = v3(-spec.doors[0].offset, -1.262, FLOOR);
    ramp_at(&mut m, detail, sill, 0.80, 1.18);
    destination(&mut m, &p, detail, 2.60, v2(1.56, 0.20));
    front_rack(&mut m, detail, v3(0.13, 0.0, 0.50), (Mat::Steel, 0xc9c8c4));
    for (name, side) in [("right", -1.0f32), ("left", 1.0)] {
        let root = shell.side_patch(side < 0.0).at(v2(0.30, 2.44));
        let mount = if side > 0.0 {
            v3(-0.22, 1.66, 2.30)
        } else {
            v3(0.12, -1.50, 2.44)
        };
        outside_mirror(&mut m, detail, name, root, mount);
    }
    let front = shell.front_patch();
    for (name, y, sweep) in [
        ("right", -0.10, [0.05, 1.15]),
        ("left", 0.12, [-0.05, 1.15]),
    ] {
        let at = v2(y, 1.08);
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
    let segs = b.segs(6, 1);
    let sign = rounded_rect(SIGN[0], SIGN[1], [0.10; 4], segs);
    b.set(Mat::Matte, 0x0a0a0b);
    let depth = if b.detail > 0.2 { -0.075 } else { 0.0 };
    b.sheet(&front, &Region::polygon(sign.clone()), depth, rim(0.0, 0.0));
    if b.detail > 0.2 {
        b.set(Mat::Satin, BLACK);
        gasket(b, &front, &sign, 0.034, 0.008);
        b.set(Mat::Glass, 0xffffff);
        b.sheet(
            &front,
            &Region::polygon(sign.iter().map(|q| inset(*q, SIGN, 0.03))),
            -0.004,
            rim(0.0, 0.0),
        );
        // Black panels which hold the headlamps.
        b.set(Mat::Satin, BLACK);
        for y in [-1.08, 1.08] {
            let r = Region::rounded(v2(y - 0.13, 0.66), v2(y + 0.13, 1.11), 0.025, segs);
            b.sheet(&front, &r, 0.003, rim(0.002, 0.006));
        }
    }
    bumpers(b, shell);
    let right = shell.side_patch(true);
    for d in &spec.doors {
        let (a, c) = (d.offset - d.width * 0.5, d.offset + d.width * 0.5);
        b.set(Mat::Satin, BLACK);
        for r in [
            Region::rect(v2(a - 0.035, 0.33), v2(a + 0.008, 2.50)),
            Region::rect(v2(c - 0.008, 0.33), v2(c + 0.035, 2.50)),
            Region::rect(v2(a, 2.42), v2(c, 2.50)),
        ] {
            b.sheet(&right, &r, 0.004, rim(0.003, 0.02));
        }
        b.set(Mat::Satin, 0xe0b020);
        b.block(
            v3(-c + 0.03, -1.292, FLOOR - 0.045),
            v3(-a - 0.03, -1.24, FLOOR + 0.001),
            0.004,
        );
    }
    drip_rail(b, shell, 2.60, [0.38, l - 0.37], 0.015);
    let left = shell.side_patch(false);
    for (r, bar) in p
        .skin
        .left
        .cuts
        .iter()
        .zip([(Mat::Satin, 0x9a958a), (Mat::Satin, 0xd9d9d5)])
    {
        grille(b, &left, r, bar);
    }
    grille(b, &shell.rear_patch(), &louver(), (Mat::Satin, 0x3a3b3d));
    let wells: Vec<(f32, f32)> = spec.axles.iter().map(|a| (a.offset, 0.60)).collect();
    underbody(b, 1.25, [0.34, l - 0.36], [0.24, 0.34], &wells);
    axles(b, &spec.axles);
    roof(b, shell);
    if b.detail < 0.35 {
        return;
    }
    b.set(Mat::Rubber, RUBBER);
    for a in &spec.axles {
        for y in [-1.14, 1.14] {
            b.block(
                v3(-a.offset - 0.62, y - 0.14, 0.16),
                v3(-a.offset - 0.608, y + 0.14, 0.55),
                0.0,
            );
        }
    }
}

/// White climate units: one over the operator, and two behind.
fn roof(b: &mut Builder, shell: &Shell) {
    if b.detail < 0.2 {
        return;
    }
    let z = shell.roof_height(v2(-5.0, 0.0));
    for (s0, s1, half, h) in [
        (0.75, 2.05, 0.78, 0.20),
        (3.30, 5.55, 0.85, 0.17),
        (5.75, 8.40, 0.85, 0.17),
    ] {
        b.set(Mat::Satin, 0xeeeeea);
        b.block(v3(-s1, -half, z - 0.10), v3(-s0, half, z + h), 0.06);
    }
    if b.detail < 0.35 {
        return;
    }
    // Dark intakes along the edges of the front unit.
    b.set(Mat::Matte, 0x35383b);
    for y in [-0.50, 0.0, 0.50] {
        b.block(
            v3(-0.76, y - 0.19, z + 0.06),
            v3(-0.744, y + 0.19, z + 0.13),
            0.004,
        );
    }
    b.set(Mat::Satin, 0xe4e4e0);
    for y in [-0.95, 0.95] {
        b.lathe(
            v3(-0.72, y, shell.roof_height(v2(-0.72, y)) - 0.01),
            Vec3::Z,
            &[(0.06, 0.0), (0.05, 0.05), (0.0, 0.09)],
            14,
        );
    }
}
