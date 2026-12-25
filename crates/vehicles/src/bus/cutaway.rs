//! StarTrans cutaways on the Ford E-450: FlexRide, and Access-a-Ride, whose
//! lift stands ahead of the rear wheels.
//!
//! Measured from photos of FlexRide 416V, 417V, and 422V, and of
//! Access-a-Ride 361M and 458T.

use std::f32::consts::FRAC_PI_2;

use glam::{Affine3A, Quat, Vec2, Vec3};
use rtd_core::vehicle::VehicleSpec;

use super::Detail;
use super::common::*;
use crate::animate::Input;
use crate::build::{Builder, fillet, rim};
use crate::model::{Level, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::{Charted, Curve, End, Flat, Patch, Shell};
use crate::region::{Region, rounded_rect};
use crate::skin::{Chart, Sheet, SideLayout, Skin, underbody};

pub(super) const FLOOR: f32 = 0.76;
pub(super) const HALF: f32 = 1.22;
pub(super) const SILL: f32 = 1.61;
pub(super) const HEAD: f32 = 2.59;
/// Half width of the Ford cab, and where the body closes in behind the door.
const CAB: f32 = 0.985;
const JOIN: f32 = 2.42;
/// Underside of the cap over the cab.
pub(super) const CAP: f32 = 2.05;
const LIFT_SILL: f32 = 0.82;
const WHITE: u32 = 0xefefed;

const GLAZING: Glazing = Glazing {
    glass: [Vec2::new(-0.93, 1.455), Vec2::new(0.93, 2.03)],
    radii: [0.10, 0.10, 0.03, 0.03],
    gasket: 0.030,
    divided: false,
    shade: 0.07,
};
/// Tall window between the cab and the entry, in the front's layout.
const FILLER: [Vec2; 2] = [Vec2::new(-1.345, 0.80), Vec2::new(-1.00, 1.86)];
const REAR_GLASS: [[Vec2; 2]; 2] = [
    [Vec2::new(-0.19, 1.65), Vec2::new(0.21, 2.32)],
    [Vec2::new(-0.19, 0.94), Vec2::new(0.21, 1.61)],
];
const HEADLIGHT: [Vec2; 2] = [Vec2::new(0.70, 0.86), Vec2::new(1.00, 1.14)];
const GRILLE: [Vec2; 2] = [Vec2::new(-0.61, 0.74), Vec2::new(0.61, 1.13)];

fn house(length: f32) -> Shell {
    Shell {
        length,
        half_width: HALF,
        top: 2.90,
        side: Curve::new(&[(0.3, 0.0), (2.0, 0.0), (2.78, 0.02)]),
        front: End {
            inset: Curve::new(&[
                (0.3, 1.36),
                (2.0, 1.37),
                (2.05, 1.42),
                (2.10, 1.36),
                (2.22, 1.335),
                (2.60, 1.36),
                (2.76, 1.43),
            ]),
            bow: 0.10,
            corner: 0.28,
            reach: 1.735,
            depth: Some(0.30),
            brow: 0.30,
        },
        rear: End {
            inset: Curve::new(&[(0.4, 0.03), (2.0, 0.03), (2.76, 0.05)]),
            bow: 0.02,
            corner: 0.12,
            reach: 0.21,
            depth: None,
            brow: 0.14,
        },
        edge: Vec2::new(0.14, 0.16),
        crown: 0.045,
        sag: None,
    }
}

fn cab(length: f32) -> Shell {
    Shell {
        length,
        half_width: CAB,
        top: 2.14,
        side: Curve::new(&[
            (0.4, 0.02),
            (0.8, 0.0),
            (1.2, 0.005),
            (1.4, 0.02),
            (2.04, 0.13),
        ]),
        front: End {
            inset: Curve::new(&[
                (0.42, 0.11),
                (1.05, 0.12),
                (1.17, 0.16),
                (1.26, 0.30),
                (1.36, 0.62),
                (1.43, 0.92),
                (2.04, 1.62),
            ]),
            bow: 0.07,
            corner: 0.17,
            reach: 0.30,
            depth: Some(0.12),
            brow: 0.05,
        },
        rear: End {
            inset: Curve::new(&[(0.4, 0.0)]),
            bow: 0.0,
            corner: 0.05,
            reach: 0.05,
            depth: None,
            brow: 0.0,
        },
        edge: Vec2::new(0.10, 0.10),
        crown: 0.0,
        sag: None,
    }
}

pub(super) struct Plan {
    pub house: Skin,
    pub cab: Skin,
    pub entry: [f32; 2],
    pub lift: [f32; 2],
    /// Access-a-Ride.
    pub access: bool,
}

fn smooth(points: &[(f32, f32)], radius: f32, segs: u32) -> Region {
    let n = points.len();
    let (a, z) = (points[0], points[n - 1]);
    let start = v3((a.0 + z.0) * 0.5, (a.1 + z.1) * 0.5, 0.0);
    let mut ring = vec![start];
    ring.extend(points.iter().map(|p| v3(p.0, p.1, 0.0)));
    ring.push(start);
    let ring = fillet(&ring, radius, segs);
    Region::polygon(ring[..ring.len() - 1].iter().map(|p| p.truncate()))
}

fn cab_window(inset: f32, segs: u32) -> Region {
    let i = inset;
    smooth(
        &[
            (1.24 + i * 1.6, 1.39 + i),
            (2.08 - i, 1.39 + i),
            (2.08 - i, 1.95 - i),
            (1.74 + i * 0.6, 1.95 - i),
        ],
        0.05,
        segs,
    )
}

fn plan(spec: &VehicleSpec) -> Plan {
    let l = spec.length;
    let door = |k: usize| {
        let d = &spec.doors[k];
        [d.offset - d.width * 0.5, d.offset + d.width * 0.5]
    };
    let (entry, lift) = (door(0), door(1));
    let access = lift[0] < spec.axles[1].offset;
    let tall = |a: f32, b: f32| Window {
        radius: 0.10,
        frame: 0.035,
        ..Window::new([a, b], [SILL, HEAD], Pane::Vent(2.33))
    };
    let slim = |a: f32, b: f32| Window {
        pane: Pane::Fixed,
        ..tall(a, b)
    };
    let left = vec![
        tall(3.01, 3.99),
        tall(4.02, 5.00),
        tall(5.03, 5.98),
        slim(6.03, 7.00),
    ];
    let right = if access {
        vec![tall(4.48, 5.28), tall(5.32, 6.12), tall(6.16, 6.96)]
    } else {
        vec![tall(2.99, 3.97), tall(3.99, 4.95), slim(4.97, 5.31)]
    };
    let rear_arch = Arch {
        center: spec.axles[1].offset,
        half: 0.475,
        top: 0.91,
        bottom: 0.36,
        cut: Vec2::ZERO,
        white: true,
    };
    let across = |a: f32, b: f32, z: f32| [v2(a, z), v2(b, z)];
    let up = |s: f32, a: f32, b: f32| [v2(s, a), v2(s, b)];
    let band = 2.62;
    let belt = |right: bool| {
        let mut seams = vec![
            across(4.96 + 0.62, 7.12, 0.66),
            across(if right { 2.95 } else { 2.55 }, 4.34, 0.66),
            up(7.14, 0.5, 2.80),
        ];
        if right {
            let clear = if access { 4.46 } else { 2.95 };
            seams.push(across(
                clear,
                if access { 7.1 } else { lift[0] - 0.04 },
                band,
            ));
        } else {
            seams.push(across(2.60, 7.1, band));
            seams.push(up(2.58, 0.4, 2.80));
        }
        seams
    };
    let ends = |p: [Vec2; 2], r: f32| Region::polygon(rounded_rect(p[0], p[1], [r; 4], 5));
    let house = Skin {
        shell: house(l),
        offset: 0.0,
        skirt: vec![(1.8, 0.36), (5.5, 0.36), (7.2, 0.50)],
        ends: [1.80, l - 0.22],
        right: SideLayout {
            windows: right,
            doors: vec![
                Region::rect(v2(entry[0], 0.1), v2(entry[1], 2.50)),
                Region::rect(v2(lift[0], LIFT_SILL), v2(lift[1], 2.775)),
            ],
            arches: vec![rear_arch],
            cuts: vec![],
            panes: vec![],
            seams: belt(true),
        },
        left: SideLayout {
            windows: left,
            doors: vec![Region::rect(v2(1.0, 0.1), v2(JOIN, CAP))],
            arches: vec![rear_arch],
            cuts: vec![Region::rect(v2(2.68, 0.43), v2(3.86, 0.61))],
            panes: vec![],
            seams: belt(false),
        },
        front_cuts: vec![
            Region::rect(v2(-0.95, 0.1), v2(2.5, CAP)),
            ends(FILLER, 0.05),
        ],
        front_seams: vec![],
        front_bottom: 0.36,
        rear_cuts: REAR_GLASS.iter().map(|&g| ends(g, 0.05)).collect(),
        rear_seams: vec![
            across(-0.36, 0.38, 2.50),
            across(-0.36, 0.38, 0.66),
            up(-0.36, 0.66, 2.50),
            up(0.38, 0.66, 2.50),
        ],
        rear_bottom: 0.52,
        open: [false; 2],
        roof_cuts: vec![],
    };
    let front_arch = Arch {
        center: spec.axles[0].offset,
        half: 0.455,
        top: 0.85,
        bottom: 0.42,
        cut: Vec2::ZERO,
        white: true,
    };
    let side = |right: bool| SideLayout {
        windows: vec![],
        doors: if right {
            vec![Region::rect(v2(1.52, 0.1), v2(3.0, 2.5))]
        } else {
            vec![cab_window(0.0, 6)]
        },
        arches: vec![front_arch],
        cuts: vec![],
        panes: vec![],
        seams: if right {
            vec![up(1.42, 0.45, 1.38)]
        } else {
            vec![
                up(1.13, 0.86, 1.36),
                up(2.20, 0.50, 1.99),
                across(1.42, 2.20, 0.50),
                across(1.78, 2.20, 1.99),
            ]
        },
    };
    let lens = |k: f32| {
        let [a, c] = HEADLIGHT;
        Region::rounded(
            v2((a.x * k).min(c.x * k), a.y),
            v2((a.x * k).max(c.x * k), c.y),
            0.04,
            4,
        )
    };
    let cab = Skin {
        shell: cab(l),
        offset: 0.0,
        skirt: vec![(0.3, 0.44), (1.4, 0.44), (1.45, 0.47), (2.3, 0.47)],
        ends: [0.34, 2.26],
        right: side(true),
        left: side(false),
        front_cuts: vec![
            ends(GLAZING.glass, 0.08),
            Region::rounded(GRILLE[0], GRILLE[1], 0.05, 4),
            lens(1.0),
            lens(-1.0),
        ],
        front_seams: vec![across(-0.70, 0.70, 1.165)],
        front_bottom: 0.60,
        rear_cuts: vec![],
        rear_seams: vec![],
        rear_bottom: 0.5,
        open: [false, true],
        roof_cuts: vec![Region::rect(v2(-9.0, -2.0), v2(1.0, 2.0))],
    };
    Plan {
        house,
        cab,
        entry,
        lift,
        access,
    }
}

pub fn build(spec: &VehicleSpec, detail: Detail) -> VehicleModel {
    let p = plan(spec);
    let shell = &p.house.shell;
    let mut m = VehicleModel {
        id: spec.id.clone(),
        length: spec.length,
        sheet: Some(Sheet::new(spec.length, shell, shell)),
        ..Default::default()
    };
    let body = m.node("body", None, Affine3A::IDENTITY);
    p.house.declare(&mut m, body);
    p.cab.declare(&mut m, body);
    let exterior = m.node("shell", Some(body), Affine3A::IDENTITY);
    for &level in detail.levels() {
        m.mesh(exterior, level, |b| {
            p.house.paint(b);
            p.cab.paint(b);
            outside(b, spec, &p);
        });
    }
    super::cutaway_cabin::build(&mut m, spec, &p, detail);
    super::cutaway_cab::build(&mut m, detail);
    m.windshield = GLAZING.size();
    lamps(&mut m, &p, detail);
    wheels(&mut m, spec, detail);
    let leaf = Leaf {
        width: 0.0,
        height: 2.21,
        frame: (Mat::Satin, 0xa9acae),
        border: 0.060,
        kick: 0.085,
        midrail: None,
        panel: false,
    };
    door_pair(
        &mut m,
        detail,
        body,
        0.0,
        shell,
        0,
        &spec.doors[0],
        leaf,
        0.275,
    );
    lift_doors(&mut m, &p, detail);
    lift(&mut m, &p, detail);
    let side = p.cab.shell.side_patch(false);
    for (name, y) in [("right", -1.0f32), ("left", 1.0)] {
        let root = side.at(v2(1.06, 1.33)) * v3(1.0, y, 1.0);
        outside_mirror(&mut m, detail, name, root, v3(-0.86, y * 1.30, 1.93));
    }
    let front = p.cab.shell.front_patch();
    for (name, y) in [("right", -0.04), ("left", 0.62)] {
        front_wiper(
            &mut m,
            detail,
            name,
            &front,
            GLAZING.glass,
            v2(y, 1.445),
            0.32,
            0.52,
            [0.07, 1.80],
        );
    }
    if !p.access {
        front_rack(&mut m, detail, v3(0.04, 0.0, 0.62), (Mat::Satin, 0x1d1e20));
    }
    m
}

/// Quarter turn from the cab's side out to the body, behind the cab door.
fn shoulder(b: &mut Builder, p: &Plan) {
    let side = p.cab.shell.side_patch(false);
    let n = b.segs(10, 2) as usize;
    let rows: Vec<Vec<Vec3>> = [0.44, 0.8, 1.2, 1.4, 1.6, 1.8, CAP + 0.005]
        .iter()
        .map(|&z| {
            let y0 = side.at(v2(2.22, z)).y;
            (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32;
                    let s = 2.22 + (JOIN - 2.22) * t;
                    let out = t * t * (3.0 - 2.0 * t);
                    v3(-s, y0 + (HALF - y0) * out, z)
                })
                .collect()
        })
        .collect();
    b.set(Mat::Paint, 0xffffff);
    b.grid(&rows, |_, _| Vec2::ZERO);
}

/// Bottom of the cap, over the windshield and the cab door.
fn soffit(b: &mut Builder, p: &Plan) {
    let shell = &p.house.shell;
    let front = shell.front_patch();
    let left = shell.side_patch(false);
    let z = CAP + 0.004;
    let n = b.segs(24, 6);
    let edge = front.from_side(1.80);
    let mut ring: Vec<Vec2> = (0..=n)
        .map(|i| -0.96 + (edge + 0.96) * i as f32 / n as f32)
        .map(|y| front.at(v2(y, z)).truncate())
        .collect();
    ring.push(left.at(v2(JOIN + 0.01, z)).truncate());
    ring.push(v2(-JOIN - 0.01, 0.80));
    ring.push(v2(-1.80, 0.80));
    ring.push(v2(-1.80, -0.96));
    let f = Flat::new(v3(0.0, 0.0, z), Vec3::X, Vec3::NEG_Y);
    let mut ring: Vec<Vec2> = ring.iter().map(|q| v2(q.x, -q.y)).collect();
    if crate::region::area(&ring) < 0.0 {
        ring.reverse();
    }
    b.set(Mat::Paint, 0xffffff);
    b.sheet(&f, &Region::polygon(ring), 0.0, rim(0.0, 0.0));
}

fn outside(b: &mut Builder, spec: &VehicleSpec, p: &Plan) {
    let l = spec.length;
    p.house.trim(b, [0.085, 0.045]);
    p.cab.trim(b, [0.030, 0.012]);
    shoulder(b, p);
    soffit(b, p);
    let front = p.cab.shell.front_patch();
    let nose = p.house.shell.front_patch();
    let rear = p.house.shell.rear_patch();
    let (right, left) = (
        p.house.shell.side_patch(true),
        p.house.shell.side_patch(false),
    );
    GLAZING.build(b, &front);
    let segs = b.segs(5, 1);
    let door = p.cab.shell.side_patch(false);
    let pane = |r: [Vec2; 2], d: f32| {
        Region::rounded(
            r[0] + Vec2::splat(d),
            r[1] - Vec2::splat(d),
            0.05 - d * 0.6,
            segs,
        )
    };
    type Outline<'a> = Box<dyn Fn(f32) -> Region + 'a>;
    let panes: [(&dyn Patch, Outline); 4] = [
        (&nose, Box::new(|d| pane(FILLER, d))),
        (&door, Box::new(|d| cab_window(d, segs))),
        (&rear, Box::new(|d| pane(REAR_GLASS[0], d))),
        (&rear, Box::new(|d| pane(REAR_GLASS[1], d))),
    ];
    for (patch, outline) in &panes {
        let (whole, glass) = (outline(0.0), outline(0.03));
        if b.detail < 0.2 {
            b.set(Mat::Satin, 0x181b1e);
            b.sheet(*patch, &whole, 0.0, rim(0.0, 0.0));
            continue;
        }
        b.set(Mat::Satin, BLACK);
        b.sheet(*patch, &whole.minus(&glass), 0.003, rim(0.004, 0.012));
        b.set(Mat::Glass, 0xffffff);
        b.sheet(*patch, &glass, -0.005, rim(0.0, 0.0));
        b.set(Mat::Matte, 0x1c1d1f);
        b.lining(*patch, &outline(-0.015).minus(&glass), -0.028);
    }
    nose_trim(b, p);
    bumpers(b, p);
    if b.detail > 0.2 {
        underbody(b, 0.92, [1.85, JOIN], [0.44, 0.60], &[]);
        underbody(
            b,
            1.14,
            [JOIN, l - 0.22],
            [0.44, 0.60],
            &[(spec.axles[1].offset, 0.50)],
        );
        underbody(
            b,
            0.86,
            [0.40, 1.85],
            [0.44, 0.56],
            &[(spec.axles[0].offset, 0.455)],
        );
        axles(b, &spec.axles);
        // Stepwell, seen from below and from the curb.
        b.set(Mat::Matte, 0x1b1c1e);
        b.block(
            v3(-p.entry[1], -HALF + 0.01, 0.245),
            v3(-p.entry[0], -0.60, 0.285),
            0.004,
        );
        b.set(Mat::Satin, 0xe6b422);
        b.block(
            v3(-p.entry[1], -HALF - 0.012, 0.250),
            v3(-p.entry[0], -HALF + 0.012, 0.278),
            0.003,
        );
    }
    grille(b, &left, &p.house.left.cuts[0], (Mat::Satin, 0x9fa2a4));
    if b.detail < 0.35 {
        return;
    }
    // Frame of the entry, and gutters above the doors.
    b.set(Mat::Satin, 0xa9acae);
    let hole = Region::rect(v2(p.entry[0], 0.24), v2(p.entry[1], 2.50));
    let ring =
        Region::rect(v2(p.entry[0] - 0.035, 0.24), v2(p.entry[1] + 0.035, 2.535)).minus(&hole);
    b.sheet(&right, &ring, 0.006, rim(0.003, 0.03));
    b.set(Mat::Gloss, WHITE);
    let q = Region::rect(
        v2(p.lift[0] - 0.03, LIFT_SILL - 0.03),
        v2(p.lift[1] + 0.03, 2.79),
    )
    .minus(&Region::rect(v2(p.lift[0], LIFT_SILL), v2(p.lift[1], 2.76)));
    b.sheet(&right, &q, 0.012, rim(0.003, 0.014));
    // Battery box ahead of the rear wheel, and the fuel filler.
    for (patch, a, c) in [
        (&right, v2(2.98, 0.35), v2(3.86, 0.60)),
        (&left, v2(5.62, 0.74), v2(5.80, 0.92)),
    ] {
        let dark = c.x > 5.0;
        if dark {
            b.set(Mat::Matte, 0x141516);
        } else {
            b.set(Mat::Paint, 0xffffff);
        }
        b.sheet(
            patch,
            &Region::rounded(a, c, 0.012, 2),
            0.006,
            rim(0.002, 0.007),
        );
        if dark {
            b.set(Mat::Satin, 0x2c2d2f);
            let m = (a + c) * 0.5;
            b.lathe(
                patch.above(m, 0.006),
                patch.normal(m),
                &[(0.055, 0.0), (0.05, 0.012), (0.0, 0.014)],
                20,
            );
        }
    }
    // White courtesy lamp over the entry, and the handle of the cab door.
    let at = v2(1.98, 2.66);
    b.set(Mat::Satin, 0xd9dad8);
    b.lathe(
        right.at(at),
        right.normal(at),
        &[(0.055, 0.0), (0.055, 0.02), (0.035, 0.05), (0.0, 0.058)],
        20,
    );
    b.set(Mat::Matte, 0x17181a);
    b.sheet(
        &door,
        &Region::rounded(v2(2.065, 1.12), v2(2.125, 1.30), 0.02, 4),
        0.004,
        rim(0.003, 0.004),
    );
    b.sheet(
        &door,
        &Region::rounded(v2(2.078, 1.135), v2(2.112, 1.26), 0.012, 3),
        0.022,
        rim(0.005, 0.018),
    );
    // Latch and hinges of the rear door.
    let q = v2(0.30, 1.30);
    b.set(Mat::Chrome, 0xdadcde);
    b.lathe(
        rear.at(q),
        rear.normal(q),
        &[(0.030, 0.0), (0.030, 0.008), (0.014, 0.012), (0.014, 0.035)],
        16,
    );
    b.sheet(
        &rear,
        &Region::rounded(q - v2(0.010, 0.10), q + v2(0.010, 0.012), 0.008, 3),
        0.045,
        rim(0.004, 0.012),
    );
    b.set(Mat::Alloy, 0xc3c5c6);
    for z in [0.86, 1.58, 2.36] {
        b.sheet(
            &rear,
            &Region::rect(v2(-0.385, z - 0.05), v2(-0.335, z + 0.05)),
            0.010,
            rim(0.003, 0.010),
        );
    }
    // Mud flaps behind the front wheels, and before the bumper.
    b.set(Mat::Rubber, RUBBER);
    for y in [-1.0f32, 1.0] {
        for (s, z0, z1, w) in [(1.44, 0.16, 0.50, 0.13), (5.52, 0.14, 0.50, 0.24)] {
            let c = y * if s < 2.0 { 0.87 } else { 0.95 };
            b.block(v3(-s - 0.006, c - w, z0), v3(-s + 0.006, c + w, z1), 0.0);
        }
    }
    // Climate unit and hatch on the roof.
    hatch(
        b,
        v3(-3.1, 0.0, p.house.shell.roof_height(v2(-3.1, 0.0)) - 0.005),
    );
    // Exhaust.
    b.set(Mat::Steel, 0x6d6a66);
    b.tube(&[v3(-6.2, 0.55, 0.40), v3(-7.2, 0.62, 0.40)], 0.035, 12);
}

/// Grille, headlights, and badge.
fn nose_trim(b: &mut Builder, p: &Plan) {
    let front = p.cab.shell.front_patch();
    let segs = b.segs(5, 1);
    let grow = |r: [Vec2; 2], d: f32| {
        Region::rounded(r[0] - Vec2::splat(d), r[1] + Vec2::splat(d), 0.05 + d, segs)
    };
    if b.detail < 0.2 {
        b.set(Mat::Satin, 0x3a3c3f);
        b.sheet(&front, &grow(GRILLE, 0.0), 0.0, rim(0.0, 0.0));
        b.set(Mat::Satin, 0xb9bcc0);
        for k in [-1.0f32, 1.0] {
            let c = (HEADLIGHT[0] + HEADLIGHT[1]) * 0.5 * v2(k, 1.0);
            let h = (HEADLIGHT[1] - HEADLIGHT[0]) * 0.5;
            b.sheet(&front, &Region::rect(c - h, c + h), 0.0, rim(0.0, 0.0));
        }
        return;
    }
    b.set(Mat::Matte, 0x0b0b0c);
    recess(b, &front, &grow(GRILLE, 0.0), 0.07);
    b.set(Mat::Chrome, 0xdfe1e4);
    b.sheet(
        &front,
        &grow(GRILLE, 0.012).minus(&grow(GRILLE, -0.040)),
        0.012,
        rim(0.008, 0.05),
    );
    // Three bright bars, joined at both ends by uprights.
    let bar = |x0: f32, x1: f32, z0: f32, z1: f32| Region::rect(v2(x0, z0), v2(x1, z1));
    for z in [0.838, 0.935, 1.032] {
        b.sheet(
            &front,
            &bar(-0.565, 0.565, z - 0.021, z + 0.021),
            0.004,
            rim(0.008, 0.030),
        );
    }
    for x in [-0.43f32, 0.43] {
        b.sheet(
            &front,
            &bar(x - 0.022, x + 0.022, 0.78, 1.09),
            0.006,
            rim(0.006, 0.030),
        );
    }
    b.set(Mat::Matte, 0x1a1b1c);
    if b.detail > 0.6 {
        for k in 0..14 {
            let z = 0.79 + 0.022 * k as f32;
            b.sheet(
                &front,
                &bar(-0.57, 0.57, z - 0.003, z + 0.003),
                -0.030,
                rim(0.0, 0.0),
            );
        }
    }
    // Plain oval badge.
    let at = v2(0.0, 0.985);
    for (r, lift, mat, color) in [
        (v2(0.125, 0.052), 0.022, Mat::Chrome, 0xe4e6e8),
        (v2(0.115, 0.044), 0.025, Mat::Gloss, 0x173a78),
    ] {
        b.set(mat, color);
        b.sheet(
            &front,
            &Region::ellipse(at, r, b.segs(28, 10)),
            lift,
            rim(0.002, 0.018),
        );
    }
    for k in [-1.0f32, 1.0] {
        let [a, c] = HEADLIGHT;
        let rect = |x0: f32, z0: f32, x1: f32, z1: f32, r: f32| {
            let (p, q) = (x0 * k, x1 * k);
            Region::rounded(v2(p.min(q), z0), v2(p.max(q), z1), r, segs)
        };
        b.set(Mat::Chrome, 0xe9ebee);
        recess(b, &front, &rect(a.x, a.y, c.x, c.y, 0.04), 0.055);
        // Reflector bowl.
        let q = v2(k * 0.80, 1.045);
        b.lathe(
            front.above(q, -0.050),
            front.normal(v2(k * 0.70, 1.0)),
            &[(0.068, 0.035), (0.055, 0.014), (0.028, 0.0), (0.0, 0.0)],
            22,
        );
        b.set(Mat::Lens, 0xffffff);
        b.sheet(
            &front,
            &rect(a.x + 0.004, a.y + 0.004, c.x - 0.004, c.y - 0.004, 0.036),
            0.002,
            rim(0.004, 0.008),
        );
    }
    // Cowl below the windshield.
    b.set(Mat::Matte, 0x141516);
    b.sheet(
        &front,
        &Region::rect(v2(-0.86, 1.405), v2(0.86, 1.440)),
        0.003,
        rim(0.002, 0.006),
    );
}

fn bumpers(b: &mut Builder, p: &Plan) {
    let front = p.cab.shell.front_patch();
    let x = front.from_side(0.40);
    let path = |x: f32, z: f32| -> Vec<Vec2> {
        let n = 8;
        (0..=n)
            .map(|i| v2(x - 2.0 * x * i as f32 / n as f32, z))
            .collect()
    };
    let chrome = [
        v2(-0.125, -0.02),
        v2(-0.120, 0.070),
        v2(-0.095, 0.098),
        v2(-0.02, 0.106),
        v2(0.05, 0.104),
        v2(0.10, 0.092),
        v2(0.120, 0.060),
        v2(0.125, -0.02),
    ];
    let coarse = [chrome[0], chrome[2], chrome[5], chrome[7]];
    let full = b.detail > 0.4;
    let pick = |s: &[Vec2]| if full { chrome.to_vec() } else { s.to_vec() };
    if b.detail < 0.2 {
        b.set(Mat::Satin, 0xc6c8ca);
    } else {
        b.set(Mat::Chrome, 0xe2e4e7);
    }
    b.bead(&front, &path(x, 0.580), false, &pick(&coarse));
    b.set(Mat::Matte, 0x1d1e20);
    let dam = [
        v2(-0.075, -0.05),
        v2(-0.070, 0.070),
        v2(0.0, 0.082),
        v2(0.070, 0.060),
        v2(0.075, -0.05),
    ];
    b.bead(&front, &path(x, 0.395), false, &dam);
    // Plate and bracket.
    if b.detail > 0.35 {
        let at = v2(if p.access { 0.0 } else { 0.432 }, 0.604);
        let q = front.above(at, 0.112);
        b.set(Mat::Matte, 0x17181a);
        b.block(
            q - v3(0.02, 0.16, 0.082),
            q + v3(-0.001, 0.16, 0.082),
            0.003,
        );
        b.set(Mat::Paint, 0xffffff);
        let plate = Charted {
            patch: Flat::new(q, Vec3::Y, Vec3::Z),
            chart: Chart::Front,
            origin: at,
            along: 1.0,
        };
        let h = v2(0.152, 0.076);
        b.sheet(
            &plate,
            &Region::rounded(-h, h, 0.008, 2),
            0.0,
            rim(0.0, 0.0),
        );
    }
    let rear = p.house.shell.rear_patch();
    let x = rear.from_side(p.house.shell.length - 0.34);
    b.set(Mat::Matte, 0x2a2b2d);
    let block = [
        v2(-0.11, -0.05),
        v2(-0.11, 0.10),
        v2(-0.09, 0.125),
        v2(0.09, 0.125),
        v2(0.11, 0.10),
        v2(0.11, -0.05),
    ];
    b.bead(&rear, &path(x, 0.43), false, &block);
}

/// Leaf of the lift's doors, hinged at the edge given by `at`.
fn lift_doors(m: &mut VehicleModel, p: &Plan, detail: Detail) {
    let shell = &p.house.shell;
    let [a, c] = p.lift;
    let mid = (a + c) * 0.5;
    let g = 0.004;
    for (name, s0, s1, hinge, turn) in [
        ("door.1.a", a, mid, a, 2.95),
        ("door.1.b", mid, c, c, -1.70),
    ] {
        let node = moving(
            m,
            detail.levels(),
            name,
            0,
            v3(-hinge, -HALF - 0.015, LIFT_SILL),
            |b| {
                let side = shell.side_patch(true);
                let leaf = Region::rect(v2(s0 + g, LIFT_SILL + g), v2(s1 - g, 2.755));
                let c = (s0 + s1) * 0.5;
                let window = Window {
                    radius: 0.09,
                    frame: 0.030,
                    ..Window::new([c - 0.21, c + 0.21], [1.68, 2.64], Pane::Fixed)
                };
                b.set(Mat::Paint, 0xffffff);
                if b.detail < 0.2 {
                    b.sheet(&side, &leaf, 0.010, rim(0.0, 0.0));
                    window.build(b, &side);
                    return;
                }
                let segs = b.segs(5, 1);
                b.sheet(
                    &side,
                    &leaf.minus(&window.opening(segs)),
                    0.012,
                    rim(0.003, 0.045),
                );
                window.build(b, &Raised(&side, 0.012));
                window.trim(b, &side, 0.030);
                b.set(Mat::Satin, 0xe4e5e2);
                b.lining(&side, &leaf.minus(&window.glass(segs)), -0.030);
                if b.detail < 0.35 {
                    return;
                }
                b.set(Mat::Steel, 0xc9cbcc);
                for z in [1.0, 1.75, 2.55] {
                    let k = v2(hinge, z);
                    b.cylinder(
                        side.above(k - v2(0.0, 0.05), 0.016),
                        side.above(k + v2(0.0, 0.05), 0.016),
                        0.010,
                        10,
                    );
                }
                if name.ends_with('a') {
                    // Latch at the middle.
                    let q = v2(s1 - 0.07, 1.50);
                    b.set(Mat::Matte, 0x1a1b1d);
                    b.sheet(
                        &side,
                        &Region::rounded(q - v2(0.030, 0.055), q + v2(0.030, 0.055), 0.01, 2),
                        0.015,
                        rim(0.002, 0.004),
                    );
                    b.set(Mat::Chrome, 0xd8dadc);
                    b.sheet(
                        &side,
                        &Region::rounded(q - v2(0.012, 0.045), q + v2(0.012, 0.045), 0.008, 2),
                        0.026,
                        rim(0.004, 0.010),
                    );
                }
            },
        );
        m.drive(
            node,
            Input::Door(1),
            keys(10, |t| {
                (Vec3::ZERO, Quat::from_rotation_z(turn * ease(t, 0.0, 1.0)))
            }),
        );
    }
}

/// A surface moved outward.
struct Raised<'a>(&'a dyn Patch, f32);

impl Patch for Raised<'_> {
    fn at(&self, p: Vec2) -> Vec3 {
        self.0.above(p, self.1)
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        self.0.normal(p)
    }

    fn knots(&self, min: Vec2, max: Vec2) -> [Vec<f32>; 2] {
        self.0.knots(min, max)
    }

    fn right_handed(&self) -> bool {
        self.0.right_handed()
    }
}

const YELLOW: u32 = 0xf2c51c;
const POST: u32 = 0x26282b;

/// Lift that stands folded in the doorway, swings out level with the floor,
/// and then sinks to the ground.
fn lift(m: &mut VehicleModel, p: &Plan, detail: Detail) {
    let mut near = detail.levels().to_vec();
    near.retain(|&l| l <= Level::Near);
    let c = -(p.lift[0] + p.lift[1]) * 0.5;
    let half = 0.56;
    // Towers bolted to the floor.
    let towers = v3(c, -1.0, FLOOR);
    let node = m.node("lift.towers", Some(0), Affine3A::from_translation(towers));
    for &level in &near {
        m.mesh(node, level, |b| {
            b.set(Mat::Satin, POST);
            for k in [-1.0f32, 1.0] {
                let x = k * (half + 0.12);
                b.block(v3(x - 0.035, -0.05, 0.0), v3(x + 0.035, 0.05, 0.95), 0.01);
                b.block(v3(x - 0.055, -0.09, 0.0), v3(x + 0.055, 0.20, 0.025), 0.004);
                b.set(Mat::Steel, 0xb4b6b8);
                b.cylinder(v3(x, 0.09, 0.05), v3(x, 0.03, 0.62), 0.020, 12);
                b.set(Mat::Satin, POST);
            }
            // Pump, with the emergency handle.
            b.block(
                v3(half + 0.02, 0.06, 0.30),
                v3(half + 0.20, 0.24, 0.62),
                0.02,
            );
        });
    }
    let out = |t: f32| v3(0.0, -0.36 * ease(t, 0.40, 0.72), 0.0);
    let foot = v3(c, -1.06, FLOOR + 0.01);
    let lift = Input::Lift {
        stow: foot.z,
        from: 0.70,
    };
    let sink = |z: f32| v3(0.0, 0.0, z - foot.z);
    let frame = moving(m, &near, "lift", 0, foot, |b| {
        for k in [-1.0f32, 1.0] {
            let x = k * half;
            b.set(Mat::Satin, POST);
            b.block(
                foot + v3(x - 0.030, -0.045, -0.02),
                foot + v3(x + 0.030, 0.045, 1.30),
                0.008,
            );
            b.block(
                foot + v3(x - 0.040, -0.075, 0.84),
                foot + v3(x + 0.040, 0.02, 0.98),
                0.012,
            );
        }
        b.block(
            foot + v3(-half, -0.01, -0.03),
            foot + v3(half, 0.03, 0.01),
            0.004,
        );
    });
    m.drive(frame, Input::Ramp, keys(16, |t| (out(t), Quat::IDENTITY)));
    m.drive(frame, lift.clone(), heights(|z| (sink(z), Quat::IDENTITY)));
    // Arms between the towers and the posts.
    let pivot = v3(c, -1.0, FLOOR + 0.80);
    let grip = v3(c, -1.06, FLOOR + 1.25);
    let reach = grip.distance(pivot);
    let lean = |d: Vec3| -d.y.atan2(d.z);
    let arms = moving(m, &near, "lift.arms", 0, pivot, |b| {
        b.set(Mat::Satin, POST);
        for k in [-1.0f32, 1.0] {
            let x = k * (half + 0.06);
            b.block(
                pivot + v3(x - 0.012, -0.025, -0.03),
                pivot + v3(x + 0.012, 0.025, reach + 0.03),
                0.006,
            );
        }
    });
    m.drive(
        arms,
        Input::Ramp,
        keys(16, |t| {
            (
                Vec3::ZERO,
                Quat::from_rotation_x(lean(grip + out(t) - pivot)),
            )
        }),
    );
    let across = grip + out(1.0) - pivot;
    m.drive(
        arms,
        lift,
        heights(|z| {
            let turn = lean(across + sink(z)) - lean(across);
            (Vec3::ZERO, Quat::from_rotation_x(turn))
        }),
    );
    // The deck, folded up against the posts.
    let hinge = foot + v3(0.0, -0.05, 0.0);
    let unfold = |t: f32| Quat::from_rotation_x(-FRAC_PI_2 * (1.0 - ease(t, 0.02, 0.38)));
    let deck = moving(m, &near, "lift.platform", frame, hinge, |b| {
        platform(b, hinge, half - 0.045)
    });
    m.drive(deck, Input::Ramp, keys(12, |t| (Vec3::ZERO, unfold(t))));
    // Outer roll stop, which lies on the ground.
    let low = hinge + v3(0.0, -DECK, 0.0);
    let w = half - 0.045;
    let outer = moving(m, &near, "lift.outer", deck, low, |b| {
        b.set(Mat::Satin, YELLOW);
        b.block(low + v3(-w, -0.014, -0.01), low + v3(w, 0.0, 0.17), 0.004);
    });
    plate(m, outer, "lift.outer", 1.85);
    let shoulder = foot + v3(0.0, -0.06, 0.90);
    let rails = moving(m, &near, "lift.rails", frame, shoulder, |b| {
        for k in [-1.0f32, 1.0] {
            let x = k * (half - 0.01);
            b.set(Mat::Satin, YELLOW);
            b.tube(
                &fillet(
                    &[
                        shoulder + v3(x, 0.0, 0.0),
                        shoulder + v3(x, -0.72, 0.03),
                        shoulder + v3(x, -0.72, 0.15),
                    ],
                    0.05,
                    5,
                ),
                0.018,
                12,
            );
            b.set(Mat::Matte, 0x17181a);
            b.block(
                shoulder + v3(x - 0.026, -0.76, 0.0),
                shoulder + v3(x + 0.026, -0.66, 0.06),
                0.008,
            );
        }
        b.set(Mat::Matte, 0x1a1b1d);
        b.block(
            shoulder + v3(-half, -0.715, 0.055),
            shoulder + v3(half, -0.710, 0.105),
            0.0,
        );
    });
    m.drive(rails, Input::Ramp, keys(12, |t| (Vec3::ZERO, unfold(t))));
    // Bridge to the floor, which stands up while the deck moves.
    let low = foot + v3(0.0, 0.03, 0.02);
    let bridge = moving(m, &near, "lift.bridge", frame, low, |b| {
        let w = half - 0.05;
        b.set(Mat::Satin, YELLOW);
        b.block(low + v3(-w, -0.008, 0.0), low + v3(w, 0.008, 0.38), 0.004);
        b.set(Mat::Matte, 0x2a2b2d);
        for (x0, x1) in [(-w + 0.10, -0.03), (0.03, w - 0.10)] {
            for (z0, z1) in [(0.03, 0.21), (0.25, 0.345)] {
                b.block(low + v3(x0, -0.011, z0), low + v3(x1, 0.011, z1), 0.0);
            }
        }
    });
    m.drive(
        bridge,
        Input::Ramp,
        keys(16, |t| {
            let flat = ease(t, 0.25, 0.38) - ease(t, 0.42, 0.52);
            (Vec3::ZERO, Quat::from_rotation_x(-1.50 * flat))
        }),
    );
    plate(m, bridge, "lift.inner", -1.50);
}

/// Length of the lift's deck.
const DECK: f32 = 1.18;

/// Deck of black mesh in a yellow frame, reaching out from `at`.
fn platform(b: &mut Builder, at: Vec3, w: f32) {
    let d = DECK;
    b.set(Mat::Floor, 0x3a3c3f);
    b.block(at + v3(-w, -d, -0.025), at + v3(w, 0.0, 0.0), 0.0);
    b.set(Mat::Satin, POST);
    for x in [-w - 0.012, w + 0.012] {
        b.block(
            at + v3(x - 0.014, -d, -0.055),
            at + v3(x + 0.014, 0.0, 0.055),
            0.005,
        );
    }
    b.set(Mat::Rubber, YELLOW);
    for x in [-w + 0.03, w - 0.03] {
        b.block(
            at + v3(x - 0.02, -d, 0.0),
            at + v3(x + 0.02, 0.0, 0.003),
            0.0,
        );
    }
    if b.detail > 0.6 {
        // Raised mesh.
        b.set(Mat::Alloy, 0x55585b);
        for k in 0..22 {
            let y = -d + 0.03 + 0.053 * k as f32;
            b.block(
                at + v3(-w + 0.06, y, 0.0),
                at + v3(w - 0.06, y + 0.012, 0.003),
                0.0,
            );
        }
        for k in 0..16 {
            let x = -w + 0.08 + (2.0 * w - 0.16) * k as f32 / 15.0;
            b.block(
                at + v3(x - 0.005, -d + 0.02, 0.0),
                at + v3(x + 0.005, -0.02, 0.0025),
                0.0,
            );
        }
    }
}

/// Rear lamps from the bottom: reverse, brake, and turn.
fn tail(side: f32, slot: u32) -> Vec2 {
    v2(side * 1.03, 0.94 + 0.245 * slot as f32)
}

fn lamps(m: &mut VehicleModel, p: &Plan, detail: Detail) {
    let front = p.cab.shell.front_patch();
    let cap = p.house.shell.front_patch();
    let rear = p.house.shell.rear_patch();
    let trim = m.node("trim.lamps", Some(0), Affine3A::IDENTITY);
    for &level in detail.levels() {
        if level > Level::Near {
            continue;
        }
        m.mesh(trim, level, |b| {
            for side in [-1.0f32, 1.0] {
                for k in 0..3 {
                    tail_ring(b, &rear, tail(side, k), 0.0, 0.058);
                }
            }
        });
    }
    let bulb = |b: &mut Builder, z: f32, r: f32| {
        for k in [-1.0f32, 1.0] {
            b.lathe(
                front.above(v2(k * 0.80, z), -0.046),
                front.normal(v2(k * 0.70, 1.0)),
                &[(r, 0.0), (r * 0.7, 0.016), (0.0, 0.022)],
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
        |b| bulb(b, 1.045, 0.030),
    );
    let high = lamp(
        m,
        detail,
        "lamp.high_beam",
        Mat::LampHeadlight,
        0xf2f4f6,
        |b| bulb(b, 0.965, 0.024),
    );
    for side in [-1.0f32, 1.0] {
        for (node, name, z, down, power) in [
            (low, "lamp.low_beam", 1.045, -0.045, 20_000.0),
            (high, "lamp.high_beam", 0.965, -0.005, 36_000.0),
        ] {
            let at = front.above(v2(side * 0.80, z), 0.04);
            m.beams
                .push(headlight(node, name, at, down, side * 0.02, power));
        }
    }
    let marks = |b: &mut Builder, right: bool, spots: &[(f32, f32)], red: bool| {
        let sp = p.house.shell.side_patch(right);
        let (mat, color) = if red {
            (Mat::LampRed, RED)
        } else {
            (Mat::LampAmber, AMBER)
        };
        for &(s, z) in spots {
            marker(b, &sp, v2(s, z), v2(0.10, 0.045), mat, color);
        }
    };
    for (name, side) in [("lamp.turn_left", 1.0f32), ("lamp.turn_right", -1.0)] {
        lamp(m, detail, name, Mat::LampAmber, AMBER, |b| {
            // Amber strip under the headlight, behind the same lens.
            let (a, c) = (side * 0.72, side * 0.985);
            b.sheet(
                &front,
                &Region::rounded(v2(a.min(c), 0.875), v2(a.max(c), 0.925), 0.015, 2),
                -0.012,
                rim(0.003, 0.02),
            );
            tail_lens(b, &rear, tail(side, 2), 0.004, 0.058);
        });
    }
    lamp(m, detail, "lamp.brake", Mat::LampRed, RED, |b| {
        for side in [-1.0f32, 1.0] {
            tail_lens(b, &rear, tail(side, 1), 0.004, 0.058);
        }
        b.sheet(
            &rear,
            &Region::rounded(v2(-0.17, 2.655), v2(0.19, 2.685), 0.012, 2),
            0.012,
            rim(0.004, 0.012),
        );
    });
    lamp(m, detail, "lamp.tail", Mat::LampRed, RED, |b| {
        for side in [-1.0f32, 1.0] {
            marks(b, side < 0.0, &[(7.03, 0.74)], true);
            round_marker(b, &rear, v2(side * 1.0, 2.66), Mat::LampRed, RED);
        }
        for x in [-0.20, 0.01, 0.22] {
            round_marker(b, &rear, v2(x, 2.745), Mat::LampRed, RED);
        }
    });
    lamp(m, detail, "lamp.reverse", Mat::LampWhite, 0xd4d6d6, |b| {
        for side in [-1.0f32, 1.0] {
            tail_lens(b, &rear, tail(side, 0), 0.004, 0.058);
        }
    });
    lamp(m, detail, "lamp.marker", Mat::LampAmber, AMBER, |b| {
        for x in [-0.90, -0.17, 0.0, 0.17, 0.90] {
            round_marker(b, &cap, v2(x, 2.70), Mat::LampAmber, AMBER);
        }
        marks(b, true, &[(4.38, 0.74)], false);
        marks(b, false, &[(4.38, 0.74)], false);
    });
    // Lamp that lights the lift.
    let right = p.house.shell.side_patch(true);
    let c = (p.lift[0] + p.lift[1]) * 0.5;
    lamp(m, detail, "lamp.ramp", Mat::LampWhite, 0xd4d6d6, |b| {
        marker(
            b,
            &right,
            v2(c, 0.715),
            v2(0.20, 0.065),
            Mat::LampWhite,
            0xd4d6d6,
        );
    });
}

fn round_marker(b: &mut Builder, patch: &dyn Patch, at: Vec2, mat: Mat, color: u32) {
    b.set(mat, color);
    b.lathe(
        patch.at(at),
        patch.normal(at),
        &[(0.030, 0.0), (0.029, 0.010), (0.018, 0.017), (0.0, 0.019)],
        14,
    );
}
