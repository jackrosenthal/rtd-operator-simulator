//! New Flyer Xcelsior XD60: the 9300s, with two doors, and the 1800s, with
//! three.
//!
//! Measured from the side views in RTD's advertising guide, and from photos of
//! 9305, 9310, 9331, 9354, 9379, 1801, and 1802.

use std::f32::consts::TAU;

use glam::{Affine3A, Vec2, Vec3};
use rtd_core::vehicle::VehicleSpec;

use super::Detail;
use super::common::*;
use crate::animate::{Input, Path};
use crate::build::{Builder, fillet, rim};
use crate::interior::strap;
use crate::model::{Level, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::{Curve, End, Flat, Patch, Roof, Shell};
use crate::region::{Region, rounded_rect};
use crate::skin::{Chart, Sheet, SideLayout, Skin, drip_rail, underbody};

pub(super) const FLOOR: f32 = super::gillig::FLOOR;
pub(super) const HEAD: f32 = 2.41;
pub(super) const VENT: f32 = 2.10;
pub(super) const SILL: f32 = 1.29;
/// Lower edge of the windows over the engine.
const HIGH_SILL: f32 = 1.48;
/// Ends of the rigid sections at the bellows.
pub(super) const JOINT: [f32; 2] = [9.28, 10.53];
const RAIL: f32 = 2.48;
const HALF: f32 = 1.295;

pub(super) const GLASS: [Vec2; 2] = [Vec2::new(-1.32, 1.27), Vec2::new(1.32, 2.44)];
const GLAZING: Glazing = Glazing {
    glass: GLASS,
    radii: [0.16, 0.16, 0.03, 0.03],
    gasket: 0.035,
    divided: false,
    shade: 0.0,
};
const SIGN: [Vec2; 2] = [Vec2::new(-1.32, 2.44), Vec2::new(1.32, 2.80)];

pub fn shell(length: f32) -> Shell {
    Shell {
        length,
        half_width: HALF,
        top: 2.88,
        side: Curve::new(&[(0.3, 0.012), (1.2, 0.0), (2.55, 0.03), (2.75, 0.045)]),
        front: End {
            inset: Curve::new(&[
                (0.30, 0.03),
                (0.95, 0.03),
                (1.25, 0.065),
                (1.9, 0.125),
                (2.44, 0.205),
                (2.75, 0.28),
            ]),
            bow: 0.08,
            corner: 0.24,
            reach: 0.40,
            depth: None,
            brow: 0.22,
        },
        rear: End {
            inset: Curve::new(&[(0.4, 0.03), (1.4, 0.03), (2.75, 0.09)]),
            bow: 0.02,
            corner: 0.13,
            reach: 0.26,
            depth: None,
            brow: 0.08,
        },
        edge: Vec2::new(0.16, 0.18),
        crown: 0.05,
        sag: None,
    }
}

pub(super) struct Plan {
    /// Sections ahead of and behind the joint.
    pub skins: [Skin; 2],
    /// An 1800, with a door ahead of the joint.
    pub metro: bool,
    pub doors: Vec<[f32; 2]>,
}

fn plan(spec: &VehicleSpec) -> Plan {
    let l = spec.length;
    let back = l - 0.27;
    let doors: Vec<[f32; 2]> = spec
        .doors
        .iter()
        .map(|d| [d.offset - d.width * 0.5, d.offset + d.width * 0.5])
        .collect();
    let metro = doors.len() > 2;
    let axle = [0, 1, 2].map(|i: usize| spec.axles[i].offset);
    let win = |a: f32, b: f32| Window::new([a, b], [SILL, HEAD], Pane::Vent(VENT));
    let fixed = |a: f32, b: f32| Window::new([a, b], [SILL, HEAD], Pane::Fixed);
    let high = |a: f32, b: f32| Window::new([a, b], [HIGH_SILL, HEAD], Pane::Vent(VENT));
    let last = |a: f32, b: f32| Window {
        slant: v2(0.44, 0.50),
        ..high(a, b)
    };
    let operator = Window::new([0.41, 1.42], [1.36, HEAD], Pane::Sliding);
    let front_right = if metro {
        let [a, b] = doors[1];
        vec![
            fixed(1.52, 2.74),
            win(2.84, a - 0.10),
            win(b + 0.10, 7.66),
            win(7.75, 8.96),
        ]
    } else {
        vec![
            fixed(1.52, 2.72),
            win(2.79, 4.50),
            win(4.57, 5.93),
            win(6.34, 7.69),
            win(7.76, 8.96),
        ]
    };
    let mut front_left = vec![
        operator,
        win(1.58, 2.78),
        win(2.86, 4.54),
        win(4.62, 5.97),
        win(6.39, 7.73),
        win(7.80, 9.03),
    ];
    if metro {
        // A blank black panel stands behind the operator.
        front_left.remove(1);
    }
    let rear_door = doors[doors.len() - 1];
    let rear_right = vec![
        win(10.76, 12.14_f32.min(rear_door[0] - 0.10)),
        high(rear_door[1] + 0.10, 15.68),
        last(15.76, 17.44),
    ];
    let rear_left = vec![
        win(10.78, 12.15),
        win(12.23, 13.92),
        high(14.0, 15.68),
        last(15.76, 17.44),
    ];
    let arch = |c: f32| Arch {
        center: c,
        half: 0.60,
        top: 1.14,
        bottom: 0.34,
        cut: v2(0.27, 0.30),
        white: false,
    };
    let opening = |d: &[f32; 2]| Region::rect(v2(d[0], 0.30), v2(d[1], 2.43));
    let vertical = |s: f32, z0: f32, z1: f32| [v2(s, z0), v2(s, z1)];
    let across = |a: f32, b: f32, z: f32| [v2(a, z), v2(b, z)];
    let belt = 1.21;
    let radiator = Region::rect(v2(17.12, 0.56), v2(18.22, 1.33));
    let skirt = |ends: [f32; 2]| -> Vec<(f32, f32)> {
        [
            (0.3, 0.33),
            (JOINT[0] - 0.30, 0.33),
            (JOINT[0], 0.43),
            (JOINT[1], 0.43),
            (JOINT[1] + 0.30, 0.33),
            (axle[2] + 0.62, 0.33),
            (l - 1.0, 0.42),
            (l - 0.2, 0.56),
        ]
        .into_iter()
        .filter(|q| q.0 >= ends[0] - 1.0 && q.0 <= ends[1] + 1.0)
        .collect()
    };
    let sides = |front: bool, right: bool| {
        let near = |s: f32| (s < JOINT[0]) == front;
        let mut seams = if front {
            vec![
                across(if right { doors[0][1] } else { 0.41 }, JOINT[0], belt),
                vertical(2.92, 0.3, belt),
                vertical(axle[1] - 0.74, 0.3, belt),
                vertical(axle[1] + 0.74, 0.3, belt),
                vertical(5.0, 0.3, belt),
            ]
        } else {
            vec![
                across(JOINT[1], 16.95, belt),
                [v2(16.95, belt), v2(16.95, 0.3)],
                vertical(axle[2] - 0.74, 0.3, belt),
                vertical(17.75, 0.3, 2.56),
                across(17.75, back, 1.66),
            ]
        };
        if !front {
            // Molded panes over the engine.
            for k in 0..6 {
                let z = 1.72 + 0.155 * k as f32;
                for (z, h) in [(z, 0.0), (z + 0.13, 0.0), (z, 0.13)] {
                    if h == 0.0 {
                        seams.push(across(18.02, 18.22, z));
                    } else {
                        seams.extend([18.02, 18.22].map(|s| vertical(s, z, z + h)));
                    }
                }
            }
        }
        if front && !right {
            seams.push(vertical(1.46, 0.3, belt));
            seams.push(across(0.41, 1.46, 0.46));
        }
        SideLayout {
            windows: match (front, right) {
                (true, true) => front_right.clone(),
                (true, false) => front_left.clone(),
                (false, true) => rear_right.clone(),
                (false, false) => rear_left.clone(),
            },
            doors: doors
                .iter()
                .filter(|d| right && near(d[0]))
                .map(opening)
                .collect(),
            arches: axle
                .iter()
                .filter(|s| near(**s))
                .map(|&s| arch(s))
                .collect(),
            cuts: match (front, right) {
                (false, false) => vec![radiator.clone()],
                _ => vec![],
            },
            panes: vec![],
            seams,
        }
    };
    let skin = |front: bool| {
        let ends = if front {
            [0.41, JOINT[0]]
        } else {
            [JOINT[1], back]
        };
        Skin {
            shell: shell(l),
            offset: 0.0,
            skirt: skirt(ends),
            ends,
            right: sides(front, true),
            left: sides(front, false),
            front_cuts: vec![
                Region::polygon(rounded_rect(GLASS[0], SIGN[1], [0.16, 0.16, 0.12, 0.12], 6)),
                headlamp(1.0, 0.0),
                headlamp(-1.0, 0.0),
            ],
            front_seams: vec![
                [v2(-1.05, 1.17), v2(1.05, 1.17)],
                [v2(-0.72, 0.70), v2(-0.72, 1.17)],
                [v2(0.72, 0.70), v2(0.72, 1.17)],
            ],
            front_bottom: 0.60,
            rear_cuts: vec![louvers(), Region::rect(v2(-0.80, 2.53), v2(-0.12, 2.83))],
            rear_seams: vec![
                [v2(-1.4, 1.60), v2(1.4, 1.60)],
                [v2(-0.95, 0.72), v2(-0.95, 1.60)],
                [v2(0.95, 0.72), v2(0.95, 1.60)],
                [v2(-0.86, 1.60), v2(-0.86, 2.42)],
                [v2(0.86, 1.60), v2(0.86, 2.42)],
                [v2(-1.4, 2.42), v2(1.4, 2.42)],
            ],
            rear_bottom: 0.66,
            open: [!front, front],
            roof_cuts: vec![],
        }
    };
    Plan {
        skins: [skin(true), skin(false)],
        metro,
        doors,
    }
}

/// Opening of a headlamp, which sweeps up toward the corner.
fn headlamp(side: f32, grow: f32) -> Region {
    let g = grow;
    let p = [
        (0.70 - g, 0.80 - g),
        (1.05, 0.77 - g),
        (1.30 + g, 0.83 - g),
        (1.33 + g, 1.03 + g),
        (1.12, 1.085 + g),
        (0.86, 1.01 + g),
    ];
    let start = v3(0.9, 0.783 - g * 0.6, 0.0);
    let mut ring = vec![start];
    ring.extend(p[1..].iter().chain(&p[..1]).map(|q| v3(q.0, q.1, 0.0)));
    ring.push(start);
    let ring = fillet(&ring, 0.05, 3);
    Region::polygon(ring[..ring.len() - 1].iter().map(|q| q.truncate()))
        .map(|q| v2(q.x * side, q.y))
}

/// Air slots at the top of the rear.
fn louvers() -> Region {
    let mut out = Region::default();
    for k in 0..5 {
        let z = 2.49 + 0.068 * k as f32;
        for (a, c) in [(-0.06, 0.38), (0.42, 0.86)] {
            out.shapes
                .extend(Region::rounded(v2(a, z), v2(c, z + 0.040), 0.012, 2).shapes);
        }
    }
    out
}

pub fn build(spec: &VehicleSpec, detail: Detail) -> VehicleModel {
    let p = plan(spec);
    let shell = &p.skins[0].shell;
    let mut m = VehicleModel {
        id: spec.id.clone(),
        length: spec.length,
        sheet: Some(Sheet::new(spec.length, shell, shell)),
        ..Default::default()
    };
    let joint = spec.articulation.unwrap_or(9.88);
    let body = m.node("body", None, Affine3A::IDENTITY);
    let hinge = m.node("joint", None, shift(-joint, 0.0, 0.0));
    m.drive(
        hinge,
        Input::Articulation,
        Path::Turn {
            axis: Vec3::Z,
            gain: 1.0,
        },
    );
    // At rest, coordinates behind the joint equal the body's.
    let rear = m.node(REAR, Some(hinge), shift(joint, 0.0, 0.0));
    p.skins[0].declare(&mut m, body);
    p.skins[1].declare(&mut m, rear);
    let nodes = [
        m.node("shell", Some(body), Affine3A::IDENTITY),
        m.node("shell.rear", Some(rear), Affine3A::IDENTITY),
    ];
    for &level in detail.levels() {
        m.mesh(nodes[0], level, |b| {
            p.skins[0].paint(b);
            front_exterior(b, spec, &p);
        });
        m.mesh(nodes[1], level, |b| {
            p.skins[1].paint(b);
            rear_exterior(b, spec, &p);
        });
    }
    bellows(&mut m, shell, joint, detail);
    super::xcelsior_cabin::build(&mut m, spec, &p, detail);
    super::gillig_cab::build(&mut m, detail, true, &spec.id);
    m.windshield = GLAZING.size();
    lamps(&mut m, spec, &p, detail);
    wheels(&mut m, spec, detail);
    for (i, d) in spec.doors.iter().enumerate() {
        let leaf = Leaf {
            width: 0.0,
            height: 2.03,
            frame: (Mat::Paint, 0xffffff),
            border: if i == 0 { 0.07 } else { 0.095 },
            kick: 0.13,
            midrail: None,
            panel: false,
        };
        let parent = if d.offset < JOINT[0] { body } else { rear };
        door_pair(&mut m, detail, parent, 0.0, shell, i, d, leaf, FLOOR - 0.02);
    }
    let sill = v3(-spec.doors[0].offset, -1.262, FLOOR);
    ramp_at(&mut m, detail, sill, 0.82, 1.18);
    signs(&mut m, &p, detail);
    if !spec.bikes_inside {
        front_rack(&mut m, detail, v3(0.13, 0.0, 0.50), (Mat::Steel, 0xc9c8c4));
    }
    for (name, side) in [("right", -1.0f32), ("left", 1.0)] {
        let root = shell.side_patch(side < 0.0).at(v2(0.34, 2.50));
        let mount = if side > 0.0 {
            v3(-0.22, 1.66, 2.46)
        } else {
            v3(0.12, -1.50, 2.46)
        };
        outside_mirror(&mut m, detail, name, root, mount);
    }
    let front = shell.front_patch();
    for (name, y, sweep) in [("right", -0.30, [1.80, 0.38]), ("left", 0.36, [1.25, 2.62])] {
        let at = v2(y, 1.21);
        front_wiper(&mut m, detail, name, &front, GLASS, at, 0.66, 0.86, sweep);
    }
    m
}

fn front_exterior(b: &mut Builder, spec: &VehicleSpec, p: &Plan) {
    let skin = &p.skins[0];
    let shell = &skin.shell;
    skin.trim(b, [0.08, 0.05]);
    let front = shell.front_patch();
    GLAZING.build(b, &front);
    // The glass continues over the sign, without a frame between.
    let segs = b.segs(6, 1);
    let sign = rounded_rect(SIGN[0], SIGN[1], [0.02, 0.02, 0.12, 0.12], segs);
    b.set(Mat::Matte, 0x0a0a0b);
    if b.detail > 0.2 {
        gasket(b, &front, &sign, 0.03, 0.006);
        b.set(Mat::Windshield, 0xffffff);
        b.sheet(
            &front,
            &Region::polygon(sign.clone()),
            -0.004,
            rim(0.0, 0.0),
        );
        b.set(Mat::Matte, 0x0a0a0b);
    }
    let lift = if b.detail > 0.2 { -0.085 } else { 0.0 };
    b.sheet(&front, &Region::polygon(sign), lift, rim(0.0, 0.0));
    // Black strip and post between the windshield and the door.
    let right = shell.side_patch(true);
    let [d0, d1] = p.doors[0];
    b.set(Mat::Satin, BLACK);
    for r in [
        Region::rect(v2(d1 - 0.008, 0.33), v2(d1 + 0.04, 2.46)),
        Region::rect(v2(d0, 2.39), v2(d1, 2.46)),
    ] {
        b.sheet(&right, &r, 0.004, rim(0.003, 0.02));
    }
    for d in p.doors.iter().filter(|d| d[0] < JOINT[0]).skip(1) {
        door_frame(b, &right, d);
    }
    sills(b, p.doors.iter().filter(|d| d[0] < JOINT[0]));
    bumper(b, shell);
    drip_rail(b, shell, RAIL, [0.44, JOINT[0]], 0.018);
    let wells: Vec<(f32, f32)> = spec.axles[..2].iter().map(|a| (a.offset, 0.60)).collect();
    underbody(b, 1.25, [0.40, JOINT[0]], [0.24, 0.34], &wells);
    axles(b, &spec.axles[..2]);
    fairing(b, shell, [1.45, 6.75], [1.05, 0.30]);
    if p.metro {
        blank_panel(b, shell, [1.56, 2.78]);
    }
    if b.detail < 0.35 {
        return;
    }
    let left = shell.side_patch(false);
    cameras(b, &[(&right, 1.02), (&left, 1.02)]);
    flaps(b, &spec.axles[..2]);
    // New Flyer's small badge above the plate.
    b.set(Mat::Chrome, 0xd0d2d4);
    for side in [-1.0f32, 1.0] {
        b.sheet(
            &front,
            &Region::points(&[
                (0.012, 1.065),
                (0.075, 1.085),
                (0.055, 1.070),
                (0.012, 1.055),
            ])
            .map(|q| v2(q.x * side, q.y)),
            0.004,
            rim(0.001, 0.004),
        );
    }
}

fn rear_exterior(b: &mut Builder, spec: &VehicleSpec, p: &Plan) {
    let skin = &p.skins[1];
    let shell = &skin.shell;
    let l = spec.length;
    skin.trim(b, [0.08, 0.05]);
    let (right, left) = (shell.side_patch(true), shell.side_patch(false));
    for d in p.doors.iter().filter(|d| d[0] > JOINT[1]) {
        door_frame(b, &right, d);
    }
    sills(b, p.doors.iter().filter(|d| d[0] > JOINT[1]));
    drip_rail(b, shell, RAIL, [JOINT[1], l - 0.30], 0.018);
    radiator(b, &left, &skin.left.cuts[0]);
    let wells = [(spec.axles[2].offset, 0.60)];
    underbody(b, 1.25, [JOINT[1], l - 1.4], [0.26, 0.36], &wells);
    underbody(b, 1.22, [l - 1.4, l - 0.32], [0.46, 0.56], &[]);
    axles(b, &spec.axles[2..]);
    fairing(b, shell, [10.62, 12.75], [0.95, 0.22]);
    rear_end(b, shell);
    if b.detail < 0.2 {
        return;
    }
    exhaust(b, shell, l);
    if b.detail < 0.35 {
        return;
    }
    flaps(b, &spec.axles[2..]);
    // Doors for fuel, coolant, and electrics around the engine.
    for (p, s, z, w, h) in [
        (&right, 17.35, 1.02, 0.28, 0.24),
        (&right, 17.45, 0.62, 0.20, 0.18),
        (&right, 16.35, 0.52, 0.66, 0.34),
        (&right, 13.95, 0.95, 0.30, 0.22),
        (&left, 17.90, 1.42, 0.22, 0.18),
        (&left, 11.0, 0.50, 0.34, 0.20),
    ] {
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
            &Region::rect(v2(s + 0.02, z + h * 0.42), v2(s + 0.06, z + h * 0.58)),
            0.004,
            rim(0.001, 0.003),
        );
    }
    b.set(Mat::Matte, 0x1a1b1c);
    b.sheet(
        &right,
        &Region::rounded(v2(17.72, 1.50), v2(17.86, 1.62), 0.01, 2),
        0.003,
        rim(0.001, 0.003),
    );
}

/// Black frame of a rear door.
fn door_frame(b: &mut Builder, right: &dyn Patch, d: &[f32; 2]) {
    b.set(Mat::Satin, BLACK);
    let [a, c] = *d;
    for r in [
        Region::rect(v2(a - 0.035, 0.33), v2(a + 0.008, 2.46)),
        Region::rect(v2(c - 0.008, 0.33), v2(c + 0.035, 2.46)),
        Region::rect(v2(a, 2.39), v2(c, 2.46)),
    ] {
        b.sheet(right, &r, 0.004, rim(0.003, 0.02));
    }
}

fn sills<'a>(b: &mut Builder, doors: impl Iterator<Item = &'a [f32; 2]>) {
    b.set(Mat::Satin, 0xe0b020);
    for [a, c] in doors {
        b.block(
            v3(-c + 0.03, -1.292, FLOOR - 0.045),
            v3(-a - 0.03, -1.24, FLOOR + 0.001),
            0.004,
        );
    }
}

/// Wide slats, tipped outward at the bottom.
fn radiator(b: &mut Builder, p: &dyn Patch, hole: &Region) {
    let (lo, hi) = hole.bounds();
    b.set(Mat::Matte, 0x0c0c0d);
    b.sheet(p, hole, -0.05, rim(0.0, 0.0));
    b.set(Mat::Satin, 0x9ea1a0);
    let n = 9;
    let pitch = (hi.y - lo.y) / n as f32;
    for k in 0..n {
        let z = lo.y + pitch * k as f32;
        let row = |z: f32, lift: f32| [lo.x, hi.x].map(|s| p.above(v2(s, z), lift));
        let (a, c) = (row(z, 0.002), row(z + pitch * 0.92, -0.04));
        b.grid(&[a.to_vec(), c.to_vec()], |i, j| {
            v2(j as f32, i as f32 * 0.07)
        });
    }
}

fn cameras(b: &mut Builder, spots: &[(&dyn Patch, f32)]) {
    for &(p, s) in spots {
        let q = v2(s, 2.68);
        b.set(Mat::Satin, 0xd8d8d4);
        b.lathe(
            p.at(q),
            p.normal(q),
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
}

fn flaps(b: &mut Builder, axles: &[rtd_core::vehicle::Axle]) {
    b.set(Mat::Rubber, RUBBER);
    for a in axles {
        for y in [-1.14, 1.14] {
            b.block(
                v3(-a.offset - 0.63, y - 0.14, 0.16),
                v3(-a.offset - 0.618, y + 0.14, 0.55),
                0.0,
            );
        }
    }
}

/// Gloss black panel in place of a window.
fn blank_panel(b: &mut Builder, shell: &Shell, s: [f32; 2]) {
    b.set(Mat::Gloss, 0x0b0c0d);
    b.sheet(
        &shell.side_patch(false),
        &Region::rounded(v2(s[0], SILL), v2(s[1], HEAD), 0.05, 4),
        0.003,
        rim(0.002, 0.006),
    );
}

/// Painted cover over roof equipment: the roof, raised by a smooth profile.
struct Cover<'a> {
    shell: &'a Shell,
    s: [f32; 2],
    half: f32,
    height: f32,
}

impl Cover<'_> {
    fn rise(&self, p: Vec2) -> f32 {
        let soft = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let s = -p.x;
        // Rises gently from the front, and drops steeply at the back.
        let along = soft((s - self.s[0]) / 1.1) * soft((self.s[1] - s) / 0.28);
        let edge = (1.0 - (p.y.abs() / self.half).powi(8)).max(0.0).powf(0.35);
        self.height * along * edge
    }
}

impl Patch for Cover<'_> {
    fn at(&self, p: Vec2) -> Vec3 {
        Roof(self.shell).at(p) + Vec3::Z * (self.rise(p) - 0.004)
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        let e = 4e-3;
        let dx = self.at(p + Vec2::X * e) - self.at(p - Vec2::X * e);
        let dy = self.at(p + Vec2::Y * e) - self.at(p - Vec2::Y * e);
        dx.cross(dy).normalize()
    }

    fn knots(&self, _: Vec2, _: Vec2) -> [Vec<f32>; 2] {
        let [a, c] = self.s;
        let mut x: Vec<f32> = (1..=6).map(|i| -a - 1.1 * i as f32 / 6.0).collect();
        x.extend((0..=5).map(|i| -c + 0.28 * i as f32 / 5.0));
        let y = [0.40, 0.78, 0.90, 0.95, 0.98, 0.995]
            .iter()
            .flat_map(|k| [k * self.half, -k * self.half])
            .collect();
        [x, y]
    }

    fn chart(&self, p: Vec2) -> Option<(Chart, Vec2)> {
        Some((Chart::Roof, v2(-p.x, p.y)))
    }
}

/// `size` is the half width and the height.
fn fairing(b: &mut Builder, shell: &Shell, s: [f32; 2], size: [f32; 2]) {
    let cover = Cover {
        shell,
        s,
        half: size[0],
        height: size[1],
    };
    b.set(Mat::Paint, 0xffffff);
    if b.detail < 0.2 {
        let z = shell.top + size[1];
        b.block(v3(-s[1], -size[0], 2.8), v3(-s[0] - 0.6, size[0], z), 0.0);
        return;
    }
    let area = Region::rect(v2(-s[1], -size[0]), v2(-s[0], size[0]));
    b.sheet(&cover, &area, 0.0, rim(0.0, 0.0));
    if b.detail < 0.35 {
        return;
    }
    // Condenser grille, and the seams of the cover.
    let (a, c) = (s[0] + (s[1] - s[0]) * 0.42, s[1] - 0.45);
    let half = size[0] * 0.55;
    let grate = Region::rounded(v2(-c, -half), v2(-a, half), 0.05, 3);
    grille(b, &Lifted(&cover, 0.05), &grate, (Mat::Satin, 0x8d8f90));
    b.set(Mat::Matte, 0x55585a);
    for x in [-a + 0.12, -c - 0.12] {
        let line = Region::rect(v2(x - 0.004, -size[0] * 0.9), v2(x + 0.004, size[0] * 0.9));
        b.sheet(&cover, &line, 0.0015, rim(0.0, 0.0));
    }
}

/// Surface a little above another.
struct Lifted<'a>(&'a dyn Patch, f32);

impl Patch for Lifted<'_> {
    fn at(&self, p: Vec2) -> Vec3 {
        self.0.above(p, self.1)
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        self.0.normal(p)
    }
}

fn bumper(b: &mut Builder, shell: &Shell) {
    let front = shell.front_patch();
    let x = front.from_side(0.40);
    b.set(Mat::Matte, 0x232427);
    let section = [
        v2(-0.17, 0.0),
        v2(-0.165, 0.055),
        v2(-0.14, 0.085),
        v2(-0.03, 0.105),
        v2(0.06, 0.100),
        v2(0.13, 0.072),
        v2(0.165, 0.030),
        v2(0.17, -0.06),
    ];
    let coarse = [section[0], section[2], section[4], section[6], section[7]];
    let path: Vec<Vec2> = (0..=2).map(|i| v2(x - x * i as f32, 0.50)).collect();
    b.bead(
        &front,
        &path,
        false,
        if b.detail > 0.4 { &section } else { &coarse },
    );
}

fn rear_end(b: &mut Builder, shell: &Shell) {
    let p = shell.rear_patch();
    let l = shell.length;
    b.set(Mat::Matte, 0x1e1f21);
    for (y0, y1) in [(-1.27, -0.72), (-0.71, 0.71), (0.72, 1.27)] {
        b.block(v3(-l - 0.05, y0, 0.56), v3(-l + 0.22, y1, 0.78), 0.03);
    }
    if b.detail < 0.2 {
        return;
    }
    b.set(Mat::Matte, 0x08090a);
    b.sheet(
        &p,
        &Region::rect(v2(-0.07, 2.47), v2(0.87, 2.82)),
        -0.03,
        rim(0.0, 0.0),
    );
    b.set(Mat::Satin, 0x131415);
    b.sheet(
        &p,
        &Region::rounded(v2(-0.81, 2.52), v2(-0.11, 2.84), 0.05, 3),
        -0.004,
        rim(0.004, 0.02),
    );
    if b.detail < 0.35 {
        return;
    }
    // Handle of the engine door, hinges, and the plate's lamp.
    b.set(Mat::Matte, 0x1a1b1c);
    for y in [-0.80, 0.80] {
        b.sheet(
            &p,
            &Region::rounded(v2(y - 0.05, 1.52), v2(y + 0.05, 1.56), 0.01, 2),
            0.008,
            rim(0.003, 0.008),
        );
    }
    b.sheet(
        &p,
        &Region::rounded(v2(-0.06, 1.24), v2(0.06, 1.27), 0.01, 2),
        0.02,
        rim(0.004, 0.02),
    );
    // Camera over the advertisement.
    b.set(Mat::Satin, 0xd8d8d4);
    let q = v2(-0.02, 2.44);
    b.lathe(
        p.at(q),
        p.normal(q),
        &[(0.05, 0.0), (0.05, 0.03), (0.035, 0.06), (0.0, 0.075)],
        16,
    );
}

/// Exhaust stack at the left rear corner, turned to the rear.
fn exhaust(b: &mut Builder, shell: &Shell, l: f32) {
    let base = v3(-l + 0.34, 0.92, shell.roof_height(v2(-l + 0.34, 0.92)));
    let end = base + v3(-0.20, 0.0, 0.24);
    b.set(Mat::Steel, 0x6e6a64);
    b.tube(
        &fillet(
            &[base - v3(0.0, 0.0, 0.06), base + v3(0.0, 0.0, 0.20), end],
            0.12,
            6,
        ),
        0.075,
        18,
    );
    b.set(Mat::Matte, 0x050505);
    b.lathe(
        end + v3(-0.002, 0.0, 0.0),
        v3(-1.0, 0.0, 0.2),
        &[(0.066, 0.0), (0.0, 0.0)],
        16,
    );
}

/// Folds between the sections.  Each turns with a share of the joint's angle.
fn bellows(m: &mut VehicleModel, shell: &Shell, joint: f32, detail: Detail) {
    let [s0, s1] = JOINT;
    let folds = if detail == Detail::Player { 18 } else { 10 };
    let pitch = (s1 - s0) / folds as f32;
    // The outline follows the body, less the width of the folds.
    let outline = |grow: f32, segs: u32| -> Vec<Vec2> {
        let r = rounded_rect(
            v2(-HALF + 0.035 - grow, 0.40 - grow * 0.4),
            v2(HALF - 0.035 + grow, shell.top - 0.005 + grow),
            [0.06, 0.06, 0.17, 0.17],
            segs,
        );
        r.into_iter().collect()
    };
    for i in 0..folds {
        let share = (i as f32 + 0.5) / folds as f32;
        let node = m.node(&format!("bellows.{i}"), None, shift(-joint, 0.0, 0.0));
        m.drive(
            node,
            Input::Articulation,
            Path::Turn {
                axis: Vec3::Z,
                gain: share,
            },
        );
        let c = joint - (s0 + pitch * (i as f32 + 0.5));
        for &level in detail.levels() {
            if level > Level::Near {
                continue;
            }
            m.mesh(node, level, |b| {
                let segs = b.segs(5, 2);
                // Edges reach past the neighbors, so that a bend opens folds
                // instead of gaps.
                let w = pitch * 0.5 + 0.030;
                let deep = 0.11;
                let rows = |profile: &[(f32, f32)]| -> Vec<Vec<Vec3>> {
                    profile
                        .iter()
                        .map(|&(x, d)| {
                            let ring = outline(-d, segs);
                            let at = |q: &Vec2| v3(c + x, q.x, q.y);
                            ring.iter().chain(&ring[..1]).map(at).collect()
                        })
                        .collect()
                };
                b.set(Mat::Matte, 0x4b4d50);
                b.sky = 200;
                let outside = [
                    (w, deep),
                    (0.008, 0.004),
                    (0.0, 0.0),
                    (-0.008, 0.004),
                    (-w, deep),
                ];
                fold(b, &rows(&outside), false);
                b.set(Mat::Matte, 0x6b6e72);
                b.sky = 90;
                let inside = [
                    (w, deep + 0.02),
                    (0.008, 0.196),
                    (0.0, 0.20),
                    (-0.008, 0.196),
                    (-w, deep + 0.02),
                ];
                fold(b, &rows(&inside), true);
            });
        }
    }
    // Plain boxes stand in from afar.
    for (name, a, c, parent) in [
        ("bellows.front", s0, joint, "body"),
        ("bellows.back", joint, s1, REAR),
    ] {
        let parent = m.find(parent);
        let node = m.node(name, parent, Affine3A::IDENTITY);
        for level in [Level::Mid, Level::Far] {
            m.mesh(node, level, |b| {
                b.set(Mat::Matte, 0x3c3e41);
                b.block(
                    v3(-c - 0.03, -HALF + 0.07, 0.42),
                    v3(-a + 0.03, HALF - 0.07, shell.top - 0.03),
                    0.0,
                );
            });
        }
    }
    let table = m.node("turntable", None, shift(-joint, 0.0, 0.0));
    m.drive(
        table,
        Input::Articulation,
        Path::Turn {
            axis: Vec3::Z,
            gain: 0.5,
        },
    );
    for &level in detail.levels() {
        if level > Level::Near {
            continue;
        }
        m.mesh(table, level, |b| {
            b.set(Mat::Floor, 0x4a4c4e);
            let segs = b.segs(56, 20);
            let f = Flat::new(v3(0.0, 0.0, FLOOR + 0.004), Vec3::X, Vec3::Y);
            let disk = Region::circle(Vec2::ZERO, 1.10, segs);
            b.sheet(&f, &disk, 0.0, rim(0.002, 0.01));
            b.set(Mat::Steel, 0x8f8e88);
            let ring = Region::circle(Vec2::ZERO, 1.085, segs);
            b.sheet(
                &f,
                &ring.minus(&Region::circle(Vec2::ZERO, 1.06, segs)),
                0.0012,
                rim(0.0, 0.0),
            );
            if b.detail > 0.35 {
                b.set(Mat::Matte, 0x1c1d1e);
                for k in 0..16 {
                    let q = Vec2::from_angle(TAU * k as f32 / 16.0) * 1.0;
                    b.sheet(&f, &Region::circle(q, 0.010, 8), 0.0012, rim(0.0, 0.0));
                }
                b.sheet(
                    &f,
                    &Region::rect(v2(-1.05, -0.003), v2(1.05, 0.003)),
                    0.0012,
                    rim(0.0, 0.0),
                );
            }
            if level == Level::Cab {
                // Two loops hang from the middle of the bellows.
                b.sky = 90;
                for y in [-0.36, 0.36] {
                    strap(b, v3(0.0, y, shell.top - 0.20), 0.40);
                }
            }
        });
    }
}

/// Surface between rings.  Rows run from the front to the rear, and each ring
/// counterclockwise seen from the front.
fn fold(b: &mut Builder, rows: &[Vec<Vec3>], inside: bool) {
    let n = rows[0].len();
    for w in rows.windows(2) {
        // Separate strips keep the creases sharp.
        let strip: Vec<Vec<Vec3>> = if inside {
            vec![w[0].clone(), w[1].clone()]
        } else {
            vec![w[1].clone(), w[0].clone()]
        };
        b.grid(&strip, |i, j| v2(j as f32 / n as f32 * 8.0, i as f32 * 0.1));
    }
}

fn lamps(m: &mut VehicleModel, spec: &VehicleSpec, p: &Plan, detail: Detail) {
    let shell = &p.skins[0].shell;
    let front = shell.front_patch();
    let rear = shell.rear_patch();
    let l = spec.length;
    let trim = m.node("trim.lamps", Some(0), Affine3A::IDENTITY);
    let behind = m.find(REAR);
    let back = m.node("trim.lamps.rear", behind, Affine3A::IDENTITY);
    for &level in detail.levels() {
        if level > Level::Near {
            continue;
        }
        m.mesh(trim, level, |b| {
            for side in [-1.0f32, 1.0] {
                let r = headlamp(side, 0.0);
                b.set(Mat::Chrome, 0xb9bcc0);
                b.sheet(&front, &r, -0.045, rim(0.0, 0.0));
                b.set(Mat::Matte, 0x3a3d41);
                let brow = Region::rect(v2(-2.0, 1.0), v2(2.0, 1.2));
                b.sheet(&front, &r.intersect(&brow), -0.040, rim(0.0, 0.0));
                // Reflector cups for the low beam's rows of diodes.
                b.set(Mat::Chrome, 0xffffff);
                for k in 0..5 {
                    let q = v2(side * (0.86 + 0.085 * k as f32), 0.935 + 0.012 * k as f32);
                    b.lathe(
                        front.above(q, -0.040),
                        front.normal(q),
                        &[(0.036, 0.018), (0.024, 0.004), (0.0, 0.0)],
                        12,
                    );
                }
                b.set(Mat::Lens, 0xffffff);
                b.sheet(&front, &r, 0.003, rim(0.004, 0.03));
                b.set(Mat::Rubber, RUBBER);
                if b.detail > 0.35 {
                    for c in r.contours() {
                        gasket(b, &front, c, 0.0, 0.005);
                    }
                }
            }
        });
        m.mesh(back, level, |b| {
            for side in [-1.0f32, 1.0] {
                for k in 0..4 {
                    tail_ring(b, &rear, tail(side, k), 0.0, 0.069);
                }
            }
        });
    }
    let rows = |b: &mut Builder, z: f32, x0: f32, n: u32| {
        for side in [-1.0f32, 1.0] {
            for k in 0..n {
                let q = v2(side * (x0 + 0.085 * k as f32), z + 0.012 * k as f32);
                let segs = b.segs(12, 5);
                b.sheet(
                    &front,
                    &Region::circle(q, 0.017, segs),
                    -0.034,
                    rim(0.0, 0.0),
                );
            }
        }
    };
    let low = lamp(
        m,
        detail,
        "lamp.low_beam",
        Mat::LampHeadlight,
        0xf2f4f6,
        |b| {
            rows(b, 0.935, 0.86, 3);
            // Light guide along the bottom.
            for side in [-1.0f32, 1.0] {
                let bar =
                    Region::points(&[(0.80, 0.822), (1.24, 0.832), (1.24, 0.848), (0.80, 0.838)]);
                b.sheet(
                    &front,
                    &bar.map(|q| v2(q.x * side, q.y)),
                    -0.036,
                    rim(0.0, 0.0),
                );
            }
        },
    );
    let high = lamp(
        m,
        detail,
        "lamp.high_beam",
        Mat::LampHeadlight,
        0xf2f4f6,
        |b| {
            rows(b, 0.971, 1.115, 2);
        },
    );
    for side in [-1.0f32, 1.0] {
        for (node, name, down, power) in [
            (low, "lamp.low_beam", -0.045, 24_000.0),
            (high, "lamp.high_beam", -0.005, 42_000.0),
        ] {
            m.beams.push(headlight(
                node,
                name,
                v3(0.04, side * 0.95, 0.93),
                down,
                side * 0.02,
                power,
            ));
        }
    }
    let sides = |b: &mut Builder, right: bool, spots: &[f32], z: f32| {
        let sp = shell.side_patch(right);
        for &s in spots {
            marker(b, &sp, v2(s, z), v2(0.12, 0.05), Mat::LampAmber, AMBER);
        }
    };
    for (name, side) in [("lamp.turn_left", 1.0f32), ("lamp.turn_right", -1.0)] {
        lamp(m, detail, name, Mat::LampAmber, AMBER, |b| {
            let q = v2(side * 1.255, 0.95);
            let segs = b.segs(16, 6);
            b.sheet(
                &front,
                &Region::circle(q, 0.040, segs),
                -0.028,
                rim(0.0, 0.0),
            );
            marker(
                b,
                &front,
                v2(side * 1.16, 0.715),
                v2(0.15, 0.05),
                Mat::LampAmber,
                AMBER,
            );
            let sp = shell.side_patch(side < 0.0);
            marker(
                b,
                &sp,
                v2(0.36, 0.76),
                v2(0.05, 0.14),
                Mat::LampAmber,
                AMBER,
            );
            sides(b, side < 0.0, &[1.50, 7.12], 1.21);
        });
        lamp(
            m,
            detail,
            &format!("{name}.rear"),
            Mat::LampAmber,
            AMBER,
            |b| {
                sides(b, side < 0.0, &[14.82], 1.21);
                tail_lens(b, &rear, tail(side, 3), 0.004, 0.069);
            },
        );
    }
    lamp(m, detail, "lamp.brake.rear", Mat::LampRed, RED, |b| {
        for side in [-1.0f32, 1.0] {
            tail_lens(b, &rear, tail(side, 2), 0.004, 0.069);
        }
        b.sheet(
            &rear,
            &Region::rounded(v2(-0.24, 1.655), v2(0.24, 1.685), 0.012, 2),
            0.012,
            rim(0.004, 0.012),
        );
    });
    lamp(m, detail, "lamp.tail.rear", Mat::LampRed, RED, |b| {
        for side in [-1.0f32, 1.0] {
            tail_lens(b, &rear, tail(side, 1), 0.004, 0.069);
            marker(
                b,
                &rear,
                v2(side * 1.10, 2.72),
                v2(0.13, 0.045),
                Mat::LampRed,
                RED,
            );
            marker(
                b,
                &shell.side_patch(side < 0.0),
                v2(l - 0.62, 2.70),
                v2(0.13, 0.045),
                Mat::LampRed,
                RED,
            );
        }
        for x in [-0.02, 0.18, 0.38] {
            marker(b, &rear, v2(x, 2.86), v2(0.13, 0.045), Mat::LampRed, RED);
        }
    });
    lamp(
        m,
        detail,
        "lamp.reverse.rear",
        Mat::LampWhite,
        0xd4d6d6,
        |b| {
            for side in [-1.0f32, 1.0] {
                tail_lens(b, &rear, tail(side, 0), 0.004, 0.069);
            }
        },
    );
    lamp(m, detail, "lamp.marker", Mat::LampAmber, AMBER, |b| {
        for x in [-1.02, -0.17, 0.0, 0.17, 1.02] {
            marker(
                b,
                &front,
                v2(x, 2.86),
                v2(0.13, 0.045),
                Mat::LampAmber,
                AMBER,
            );
        }
        for right in [true, false] {
            sides(b, right, &[0.80], 2.70);
            sides(b, right, &[5.80, 9.0], 0.44);
        }
    });
    lamp(m, detail, "lamp.marker.rear", Mat::LampAmber, AMBER, |b| {
        for right in [true, false] {
            sides(b, right, &[11.15], 2.70);
            sides(b, right, &[10.74], 0.47);
        }
    });
    lamp(m, detail, "lamp.kneel", Mat::LampAmber, 0xc06818, |b| {
        let q = v2(1.55, 1.09);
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
    lamp(m, detail, "lamp.yield.rear", Mat::LampRed, 0x8a1014, |b| {
        let q = v2(1.06, 1.80);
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
    v2(side * 1.13, 0.86 + 0.195 * slot as f32)
}

fn signs(m: &mut VehicleModel, p: &Plan, detail: Detail) {
    let shell = &p.skins[0].shell;
    let front = shell.front_patch();
    let q = v2(0.0, 2.615);
    let (at, n) = (front.above(q, -0.07), front.normal(q));
    screen(
        m,
        detail,
        "sign.front",
        at,
        n,
        v2(1.84, 0.21),
        [160, 16],
        true,
    );
    let side = shell.side_patch(true);
    let w = &p.skins[0].right.windows[0];
    let q = v2((w.min.x + w.max.x) * 0.5, HEAD - 0.17);
    let (at, n) = (side.above(q, -0.05), side.normal(q));
    screen(m, detail, "sign.side", at, n, v2(1.02, 0.17), [96, 8], true);
    let q = v2(-1.02, 1.42);
    let (at, n) = (front.above(q, -0.05), front.normal(q));
    screen(
        m,
        detail,
        "sign.block",
        at,
        n,
        v2(0.20, 0.10),
        [40, 12],
        true,
    );
    let rear = shell.rear_patch();
    let q = v2(-0.46, 2.68);
    let behind = m.find(REAR);
    let node = m.node("sign.rear", behind, aim(rear.above(q, 0.0), rear.normal(q)));
    screen_mesh(m, detail, node, "sign.rear", v2(0.56, 0.24), [48, 16], true);
}
