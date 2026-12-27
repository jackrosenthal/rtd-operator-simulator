//! Proterra 35-foot battery-electric bus of the HOP: a composite body with
//! raised sides around the batteries on the roof.
//!
//! Measured from photos of 30 and 31.

use glam::{Affine3A, Vec2};
use rtd_core::vehicle::VehicleSpec;

use super::Detail;
use super::common::*;
use super::gillig::{FLOOR, Plan, VENT, bumpers, destination};
use super::lamps::Lamps;
use crate::build::{Builder, rim};
use crate::model::VehicleModel;
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::{Curve, End, Patch, Shell};
use crate::region::{Region, rounded_rect};
use crate::skin::{Area, Chart, Sheet, SideLayout, Skin, underbody};

const SILL: f32 = 1.42;
const HEAD: f32 = 2.50;
const BAND: [f32; 2] = [SILL - 0.02, HEAD + 0.02];

/// One curved pane covers the front, with the sign at the top.
const GLASS: [Vec2; 2] = [Vec2::new(-1.24, 1.06), Vec2::new(1.24, 2.37)];
const GLAZING: Glazing = Glazing {
    glass: GLASS,
    radii: [0.24, 0.24, 0.02, 0.02],
    gasket: 0.05,
    divided: false,
    shade: 0.0,
};
const SIGN: [Vec2; 2] = [Vec2::new(-1.24, 2.37), Vec2::new(1.24, 2.72)];
/// Dark pane at the top of the rear.
const SLOT: [Vec2; 2] = [Vec2::new(-1.06, 2.78), Vec2::new(1.06, 2.96)];
const TROUGH: Trough = Trough {
    s: [0.75, 10.45],
    half: 0.86,
    floor: 2.86,
    open: false,
};

fn shell(length: f32) -> Shell {
    Shell {
        length,
        half_width: 1.295,
        top: 3.22,
        side: Curve::new(&[(0.3, 0.012), (1.2, 0.0), (2.4, 0.025), (2.92, 0.12)]),
        front: End {
            inset: Curve::new(&[(0.35, 0.06), (1.2, 0.08), (2.0, 0.14), (2.92, 0.25)]),
            bow: 0.06,
            corner: 0.25,
            reach: 0.42,
            depth: None,
            brow: 0.22,
        },
        rear: End {
            inset: Curve::new(&[(0.4, 0.04), (1.4, 0.05), (2.2, 0.14), (2.92, 0.28)]),
            bow: 0.05,
            corner: 0.30,
            reach: 0.43,
            depth: Some(0.34),
            brow: 0.22,
        },
        edge: Vec2::new(0.30, 0.28),
        crown: 0.02,
        sag: Some((2.62, Curve::new(&[(0.4, 0.24), (1.2, 0.13), (2.4, 0.0)]))),
    }
}

fn plan(spec: &VehicleSpec) -> Plan {
    let l = spec.length;
    let door = |i: usize| {
        let d = &spec.doors[i];
        [d.offset - d.width * 0.5, d.offset + d.width * 0.5]
    };
    let ([d0, d1], [r0, r1]) = (door(0), door(1));
    let win = |a: f32, b: f32| Window {
        radius: 0.03,
        frame: 0.02,
        ..Window::new([a, b], [SILL, HEAD], Pane::Fixed)
    };
    let right = vec![
        Window {
            pane: Pane::Vent(VENT),
            ..win(d1 + 0.09, 3.30)
        },
        win(3.32, 4.82),
        win(4.84, r0 - 0.08),
        win(r1 + 0.09, 8.98),
        win(9.00, 10.27),
    ];
    let left = vec![
        Window::new([0.55, 1.70], [1.24, HEAD], Pane::Sliding),
        win(1.74, 3.15),
        win(3.17, 4.44),
        win(4.46, 5.86),
        win(5.88, 7.31),
        win(7.33, 8.90),
        win(8.92, 10.27),
    ];
    let axle = [spec.axles[0].offset, spec.axles[1].offset];
    let side = |windows: Vec<Window>, doors: Vec<Region>| SideLayout {
        windows,
        doors,
        arches: axle
            .iter()
            .map(|&center| Arch {
                center,
                half: 0.62,
                top: 1.14,
                bottom: 0.32,
                cut: Vec2::ZERO,
                white: false,
            })
            .collect(),
        cuts: vec![],
        panes: vec![],
        seams: vec![
            [v2(9.30, 0.34), v2(9.30, 1.12)],
            [v2(10.15, 0.34), v2(10.15, 1.12)],
            [v2(9.30, 1.12), v2(10.15, 1.12)],
        ],
    };
    let opening = |a: f32, b: f32| Region::rect(v2(a, 0.30), v2(b, 2.46));
    let ends = |p: [Vec2; 2], r: [f32; 4]| Region::polygon(rounded_rect(p[0], p[1], r, 6));
    let shell = shell(l);
    Plan {
        skin: Skin {
            offset: 0.0,
            skirt: vec![(0.3, 0.31), (9.2, 0.31), (l - 0.3, 0.42)],
            ends: [0.42, l - 0.43],
            right: side(right, vec![opening(d0, d1), opening(r0, r1)]),
            left: side(left, vec![]),
            front_cuts: vec![ends([GLASS[0], SIGN[1]], [0.24, 0.24, 0.16, 0.16])],
            front_seams: vec![],
            front_bottom: 0.60,
            rear_cuts: vec![ends(SLOT, [0.03; 4])],
            rear_seams: vec![
                [v2(-1.0, 1.46), v2(1.0, 1.46)],
                [v2(-1.0, 0.72), v2(-1.0, 1.46)],
                [v2(1.0, 0.72), v2(1.0, 1.46)],
            ],
            rear_bottom: 0.60,
            open: [false; 2],
            roof_cuts: vec![TROUGH.opening()],
            shell,
        },
        glass: GLASS,
        short: false,
        electric: true,
    }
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
    for (chart, r) in [(Chart::Front, SIGN), (Chart::Rear, SLOT)] {
        m.areas.push(Area {
            shell: 0,
            node: body,
            chart,
            region: Region::rect(r[0] + Vec2::splat(0.03), r[1] - Vec2::splat(0.03)),
            glass: true,
        });
    }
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
    let red = [v2(10.45, 1.36), v2(10.45, 2.74)];
    Lamps {
        eyes: [
            (v2(0.93, 0.80), 0.045),
            (v2(0.77, 0.80), 0.045),
            (v2(1.12, 0.80), 0.055),
        ],
        tails: [
            v2(1.12, 0.83),
            v2(1.12, 1.32),
            v2(1.12, 1.32),
            v2(1.12, 1.07),
        ],
        tail_radius: 0.066,
        turn_sides: &[v2(3.05, 1.30), v2(7.80, 1.30)],
        amber_sides: &[v2(1.95, 2.62), v2(5.60, 0.50)],
        red_sides: &red,
        amber_front: &[-0.98, -0.12, 0.0, 0.12, 0.98].map(|y| v2(y, 2.86)),
        red_rear: &[-0.98, -0.14, 0.0, 0.14, 0.98].map(|y| v2(y, 3.04)),
        brakes: &[v2(0.0, 1.36)],
        kneel: v2(1.82, 1.16),
        yields: v2(0.62, 1.36),
    }
    .build(&mut m, detail, shell);
    wheels(&mut m, spec, detail);
    for (i, d) in spec.doors.iter().enumerate() {
        let leaf = Leaf {
            width: 0.0,
            height: 2.05,
            frame: (Mat::Satin, 0x17181a),
            border: 0.075,
            kick: 0.10,
            midrail: None,
            panel: false,
        };
        door_pair(&mut m, detail, body, 0.0, shell, i, d, leaf, FLOOR - 0.02);
    }
    let sill = v3(-spec.doors[0].offset, -1.262, FLOOR);
    ramp_at(&mut m, detail, sill, 0.82, 1.18);
    destination(&mut m, &p, detail, 2.55, v2(1.86, 0.20));
    front_rack(&mut m, detail, v3(0.13, 0.0, 0.50), (Mat::Steel, 0xc9c8c4));
    for (name, side) in [("right", -1.0f32), ("left", 1.0)] {
        let root = shell.side_patch(side < 0.0).at(v2(0.46, 2.52));
        let mount = if side > 0.0 {
            v3(-0.22, 1.66, 2.44)
        } else {
            v3(0.12, -1.50, 2.44)
        };
        outside_mirror(&mut m, detail, name, root, mount);
    }
    let front = shell.front_patch();
    for (name, y, sweep) in [("right", -0.50, [1.45, 0.20]), ("left", 0.42, [1.45, 0.20])] {
        let at = v2(y, 1.00);
        front_wiper(&mut m, detail, name, &front, GLASS, at, 0.70, 0.84, sweep);
    }
    m
}

fn exterior(b: &mut Builder, spec: &VehicleSpec, p: &Plan) {
    let shell = &p.skin.shell;
    let l = spec.length;
    p.skin.trim(b, [0.055, 0.030]);
    let front = shell.front_patch();
    let rear = shell.rear_patch();
    GLAZING.build(b, &front);
    let segs = b.segs(6, 1);
    let sign = rounded_rect(SIGN[0], SIGN[1], [0.02, 0.02, 0.16, 0.16], segs);
    let slot = rounded_rect(SLOT[0], SLOT[1], [0.03; 4], segs);
    for (patch, r, back) in [
        (&front as &dyn Patch, &sign, -0.085),
        (&rear as &dyn Patch, &slot, 0.0),
    ] {
        if b.detail < 0.2 {
            b.set(Mat::Satin, 0x101214);
            b.sheet(patch, &Region::polygon(r.clone()), 0.0, rim(0.0, 0.0));
            continue;
        }
        b.set(Mat::Rubber, RUBBER);
        gasket(b, patch, r, 0.03, 0.006);
        b.set(Mat::Glass, 0xffffff);
        b.sheet(patch, &Region::polygon(r.clone()), -0.006, rim(0.0, 0.0));
        b.set(Mat::Matte, 0x0a0a0b);
        b.sheet(
            patch,
            &Region::polygon(r.clone()),
            back - 0.012,
            rim(0.0, 0.0),
        );
    }
    bumpers(b, shell);
    // Dark strip which holds the headlamps.
    b.set(Mat::Satin, BLACK);
    let strip = Region::rounded(v2(-1.24, 0.705), v2(1.24, 0.895), 0.05, segs);
    b.sheet(&front, &strip, 0.003, rim(0.002, 0.006));
    let right = shell.side_patch(true);
    let doors: Vec<[f32; 2]> = spec
        .doors
        .iter()
        .map(|d| [d.offset - d.width * 0.5, d.offset + d.width * 0.5])
        .collect();
    let [[d0, d1], [r0, r1]] = [doors[0], doors[1]];
    if b.detail > 0.2 {
        let runs = [[d1 + 0.07, r0 - 0.06], [r1 + 0.07, 10.29]];
        window_band(b, &p.skin, true, BAND, &runs);
        window_band(b, &p.skin, false, BAND, &[[1.715, 10.29]]);
    }
    for [a, c] in [[d0, d1], [r0, r1]] {
        b.set(Mat::Satin, 0x17181a);
        for r in [
            Region::rect(v2(a - 0.035, 0.33), v2(a + 0.008, 2.49)),
            Region::rect(v2(c - 0.008, 0.33), v2(c + 0.035, 2.49)),
            Region::rect(v2(a, 2.41), v2(c, 2.49)),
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
    let wells: Vec<(f32, f32)> = spec.axles.iter().map(|a| (a.offset, 0.62)).collect();
    underbody(b, 1.25, [0.42, l - 0.42], [0.22, 0.32], &wells);
    axles(b, &spec.axles);
    TROUGH.build(b, shell);
    roof(b);
    if b.detail < 0.35 {
        return;
    }
    b.set(Mat::Rubber, RUBBER);
    for a in &spec.axles {
        for y in [-1.13, 1.13] {
            b.block(
                v3(-a.offset - 0.64, y - 0.14, 0.16),
                v3(-a.offset - 0.628, y + 0.14, 0.55),
                0.0,
            );
        }
    }
    // Horn-shaped cameras over the front door and on the rear.
    b.set(Mat::Satin, 0x1b1c1e);
    for (patch, q) in [
        (&right as &dyn Patch, v2(2.05, 2.86)),
        (&rear as &dyn Patch, v2(0.0, 2.62)),
    ] {
        b.lathe(
            patch.at(q),
            patch.normal(q),
            &[(0.05, 0.0), (0.05, 0.05), (0.035, 0.09), (0.0, 0.092)],
            14,
        );
    }
}

/// From the front: radio box, climate unit with four fans, pumps and cooling
/// hoses, and two rows of batteries.
fn roof(b: &mut Builder) {
    if b.detail < 0.2 {
        return;
    }
    let z = TROUGH.floor;
    let white = 0xe9e8e3;
    b.set(Mat::Satin, 0xdfe3e4);
    b.block(v3(-2.42, -0.62, z - 0.02), v3(-2.02, 0.62, z + 0.10), 0.01);
    b.set(Mat::Satin, white);
    b.block(v3(-5.10, -0.82, z - 0.02), v3(-2.95, 0.82, z + 0.24), 0.07);
    b.block(v3(-4.95, -0.30, z + 0.20), v3(-3.15, 0.36, z + 0.36), 0.05);
    for y in [-0.42, 0.42] {
        b.set(Mat::Satin, 0xc9c8c2);
        b.block(
            v3(-10.30, y - 0.38, z - 0.02),
            v3(-6.75, y + 0.38, z + 0.24),
            0.012,
        );
        b.set(Mat::Matte, 0x3f4245);
        b.block(
            v3(-10.20, y - 0.10, z + 0.23),
            v3(-6.85, y + 0.10, z + 0.246),
            0.0,
        );
    }
    if b.detail < 0.35 {
        return;
    }
    b.set(Mat::Matte, 0x17181a);
    for k in 0..4 {
        let at = v3(-3.40 - 0.44 * k as f32, 0.03, z + 0.355);
        b.cylinder(at, at + v3(0.0, 0.0, 0.012), 0.17, 20);
    }
    b.block(
        v3(-4.90, -0.42, z + 0.235),
        v3(-3.20, -0.31, z + 0.30),
        0.01,
    );
    for (min, max, color) in [
        (v3(-5.75, 0.20, z), v3(-5.45, 0.50, z + 0.26), 0xc4c6c6),
        (v3(-5.95, -0.30, z), v3(-5.50, 0.12, z + 0.15), 0x2f5a94),
        (v3(-5.85, -0.52, z), v3(-5.60, -0.34, z + 0.30), 0xb9bbba),
        (v3(-6.60, -0.10, z), v3(-6.10, 0.70, z + 0.05), 0x2a2c2e),
    ] {
        b.set(Mat::Satin, color);
        b.block(min, max, 0.012);
    }
    b.set(Mat::Rubber, RUBBER);
    for k in 0..3 {
        let x = -5.75 - 0.27 * k as f32;
        b.cylinder(v3(x, -0.80, z + 0.13), v3(x, -0.58, z + 0.13), 0.13, 16);
    }
    // Antennas.
    b.set(Mat::Satin, 0xe4e4e0);
    for (x, y, h) in [(-2.2, 0.30, 0.07), (-2.25, -0.45, 0.05)] {
        b.lathe(
            v3(x, y, z + 0.10),
            glam::Vec3::Z,
            &[(0.045, 0.0), (0.045, h * 0.4), (0.025, h), (0.0, h)],
            14,
        );
    }
}
