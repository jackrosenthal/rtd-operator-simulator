//! MCI D4500: the 2010s' CL, on the 1500s, and the CT, on the 3600s.
//!
//! Measured from the side views in RTD's advertising guide, and from photos of
//! 1509, 1518, 1526, 3608, 3635, and 3640.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Affine3A, Quat, Vec2, Vec3};
use rtd_core::vehicle::VehicleSpec;

use super::Detail;
use super::common::*;
use crate::animate::{Input, Path};
use crate::build::{Builder, fillet, rim};
use crate::cab::lettering;
use crate::model::{Cargo, CargoKind, Control, ControlKind, Level, Motion, VehicleModel};
use crate::palette::{Mat, Noise};
use crate::parts::*;
use crate::patch::{Curve, End, Flat, Patch, Shell};
use crate::region::{Region, rounded_rect};
use crate::skin::{Sheet, SideLayout, Skin, underbody};

pub(super) const HALF: f32 = 1.295;
pub(super) const FLOOR: f32 = 1.30;
/// Glass of the passenger windows.
pub(super) const SILL: f32 = 2.03;
pub(super) const HEAD: f32 = 2.97;
/// Black band around the windows.
const BAND: [f32; 2] = [1.90, 3.08];
const SKIRT: f32 = 0.33;
/// Luggage doors, and the floor and ceiling of the bays.
const BAY: [f32; 2] = [0.33, 1.27];
pub(super) const BAY_FLOOR: f32 = 0.37;
const BAY_TOP: f32 = 1.25;
const RAIL: f32 = 0.59;

/// Seams of the panes on each side.
pub(super) const STREET: [f32; 9] = [1.32, 2.77, 4.20, 5.67, 7.14, 8.61, 10.09, 11.55, 13.10];
pub(super) const CURB: [f32; 9] = [1.32, 2.77, 4.24, 5.68, 7.17, 8.64, 10.10, 11.57, 13.04];

const GLASS: [Vec2; 2] = [Vec2::new(-1.20, 1.68), Vec2::new(1.20, 2.93)];
const GLAZING: Glazing = Glazing {
    glass: GLASS,
    radii: [0.07, 0.07, 0.05, 0.05],
    gasket: 0.04,
    divided: true,
    shade: 0.0,
};
const SIGN: [Vec2; 2] = [Vec2::new(-0.96, 2.97), Vec2::new(0.96, 3.235)];

pub fn shell(length: f32) -> Shell {
    Shell {
        length,
        half_width: HALF,
        top: 3.42,
        side: Curve::new(&[(0.3, 0.008), (1.2, 0.0), (1.9, 0.0), (3.12, 0.022)]),
        front: End {
            inset: Curve::new(&[
                (0.40, 0.02),
                (0.86, 0.03),
                (1.10, 0.06),
                (1.62, 0.11),
                (1.80, 0.16),
                (2.90, 0.47),
                (3.12, 0.52),
            ]),
            bow: 0.09,
            corner: 0.17,
            reach: 0.29,
            depth: Some(0.18),
            brow: 0.20,
        },
        rear: End {
            inset: Curve::new(&[(0.4, 0.13), (1.3, 0.12), (2.0, 0.13), (3.12, 0.20)]),
            bow: 0.035,
            corner: 0.13,
            reach: 0.36,
            depth: None,
            brow: 0.16,
        },
        edge: Vec2::new(0.30, 0.27),
        crown: 0.06,
        sag: None,
    }
}

/// A compartment behind one or two luggage doors.
struct Bay {
    s: [f32; 2],
    y: [f32; 2],
    /// Doors on the right and the left, by index in the spec.
    doors: [Option<usize>; 2],
}

pub(super) struct Plan {
    pub skin: Skin,
    /// A 3600, with paired doors and round lamps.
    pub new: bool,
    /// Front door and lift door.
    pub doors: [[f32; 2]; 2],
    bays: Vec<Bay>,
    fenders: Vec<(Region, Region)>,
    louvers: Vec<Region>,
}

/// Front and rear of a luggage door.
fn bay_door(spec: &VehicleSpec, i: usize) -> [f32; 2] {
    let d = &spec.luggage_doors[i];
    [d.offset - d.width * 0.5, d.offset + d.width * 0.5]
}

fn plan(spec: &VehicleSpec) -> Plan {
    let l = spec.length;
    let door = |i: usize| {
        let d = &spec.doors[i];
        [d.offset - d.width * 0.5, d.offset + d.width * 0.5]
    };
    let doors = [door(0), door(1)];
    let bays = {
        let find = |right: bool| {
            let mut v: Vec<usize> = (0..spec.luggage_doors.len())
                .filter(|&i| spec.luggage_doors[i].right_side == right)
                .collect();
            v.sort_by(|&a, &b| {
                let at = |i: usize| spec.luggage_doors[i].offset;
                at(a).total_cmp(&at(b))
            });
            v
        };
        let (r, l) = (find(true), find(false));
        let wide = |a: usize, b: usize| {
            let (a, b) = (bay_door(spec, a), bay_door(spec, b));
            [a[0].min(b[0]), a[1].max(b[1])]
        };
        vec![
            Bay {
                s: wide(r[0], l[0]),
                y: [-1.24, 1.24],
                doors: [Some(r[0]), Some(l[0])],
            },
            Bay {
                s: bay_door(spec, l[1]),
                y: [0.12, 1.24],
                doors: [None, Some(l[1])],
            },
            Bay {
                s: wide(r[1], l[2]),
                y: [-1.24, 1.24],
                doors: [Some(r[1]), Some(l[2])],
            },
        ]
    };
    let panes = |seams: &[f32; 9]| -> Vec<Window> {
        seams
            .windows(2)
            .map(|w| Window {
                min: v2(w[0] + 0.008, SILL),
                max: v2(w[1] - 0.008, HEAD),
                radius: 0.02,
                pane: Pane::Fixed,
                frame: 0.0,
                slant: Vec2::ZERO,
            })
            .collect()
    };
    let arch = |c: f32| Arch {
        center: c,
        half: 0.575,
        top: 1.085,
        bottom: SKIRT,
        cut: v2(0.15, 0.17),
        white: false,
    };
    let axle: Vec<f32> = spec.axles.iter().map(|a| a.offset).collect();
    let arches: Vec<Arch> = axle.iter().map(|&c| arch(c)).collect();
    let ring = |a: f32, b: f32| {
        Region::points(&[
            (a, SKIRT - 0.01),
            (b, SKIRT - 0.01),
            (b, 1.02),
            (b - 0.13, 1.205),
            (a + 0.13, 1.205),
            (a, 1.02),
        ])
    };
    let front = ring(axle[0] - 0.70, axle[0] + 0.66);
    let rear = ring(axle[1] - 0.68, axle[2] + 0.69);
    let opening = |k: &[usize]| {
        let mut out = Region::default();
        for &i in k {
            out.shapes.extend(arches[i].region(16).shapes);
        }
        out
    };
    let fenders = vec![
        (front.clone(), opening(&[0])),
        (rear.clone(), opening(&[1, 2])),
    ];
    // The grilles behind the windows, in the black band, and in the belt.
    let louvers = [1.42, 1.59, 1.76]
        .map(|z| Region::rounded(v2(13.12, z), v2(13.32, z + 0.13), 0.02, 2))
        .to_vec();
    let end = l - 0.36;
    let band = Region::rect(v2(1.19, BAND[0]), v2(end + 0.01, BAND[1]));
    let access = Region::rect(v2(12.36, SKIRT + 0.03), v2(13.36, 1.25));
    let vertical = |s: f32, z0: f32, z1: f32| [v2(s, z0), v2(s, z1)];
    let across = |a: f32, b: f32, z: f32| [v2(a, z), v2(b, z)];
    let bay = |i: usize| {
        let [a, b] = bay_door(spec, i);
        Region::rect(v2(a, BAY[0]), v2(b, BAY[1]))
    };
    let side = |right: bool| {
        let mut odd = vec![];
        let mut cuts = vec![band.clone(), front.clone(), rear.clone(), access.clone()];
        cuts.extend(louvers.clone());
        let mut doors: Vec<Region> = (0..spec.luggage_doors.len())
            .filter(|&i| spec.luggage_doors[i].right_side == right)
            .map(bay)
            .collect();
        let mut seams = vec![
            across(axle[0] + 0.66, axle[1] - 0.68, 1.33),
            across(axle[2] + 0.69, end, 1.33),
            vertical(1.19, 1.21, BAND[0]),
            vertical(4.24, 1.33, BAND[0]),
            vertical(8.62, SKIRT, 1.33),
        ];
        if right {
            let ([a, b], lift) = (door(0), door(1));
            doors.push(front_opening(a, b));
            doors.push(Region::rect(
                v2(lift[0], FLOOR + 0.03),
                v2(lift[1], BAND[1]),
            ));
            doors.push(Region::rect(v2(4.25, BAY[0]), v2(5.67, BAY[1])));
            cuts.push(Region::rect(v2(b, 2.62), v2(1.20, 2.98)));
            seams.extend([
                vertical(5.77, SKIRT, 1.30),
                vertical(6.40, SKIRT, 1.30),
                vertical(7.15, SKIRT, 1.30),
            ]);
        } else {
            odd.push(operator_window(0.0));
            cuts.push(Region::rect(v2(5.76, SKIRT + 0.05), v2(6.99, 1.25)));
            seams.extend([
                vertical(1.19, SKIRT, 1.60),
                across(0.36, 1.19, 0.87),
                vertical(5.68, SKIRT, 1.33),
            ]);
        }
        SideLayout {
            windows: panes(if right { &CURB } else { &STREET }),
            doors,
            arches: arches.clone(),
            cuts,
            panes: odd,
            seams,
        }
    };
    let (right, left) = (side(true), side(false));
    let r = |a: Vec2, b: Vec2, q: f32| Region::rounded(a, b, q, 4);
    let new = spec.id.contains("3600");
    let mut front_cuts = vec![
        // Black surround of the windshield and sign.
        Region::rect(v2(-2.0, 1.635), v2(2.0, 2.965)),
        r(SIGN[0] - v2(0.05, 0.02), SIGN[1] + v2(0.05, 0.035), 0.05),
    ];
    front_cuts.extend([-1.0, 1.0].map(|y| headlamp_recess(y, new)));
    let mut rear_cuts = vec![
        r(v2(0.24, 1.945), v2(0.70, 2.005), 0.01),
        r(v2(-0.70, 1.945), v2(-0.24, 2.005), 0.01),
        r(v2(-0.86, 3.13), v2(0.86, 3.27), 0.04),
    ];
    for y in [-1.0f32, 1.0] {
        rear_cuts.push(rear_grille(y));
        rear_cuts.push(tail_recess(y));
    }
    Plan {
        skin: Skin {
            shell: shell(l),
            offset: 0.0,
            skirt: vec![
                (0.3, SKIRT),
                (axle[2] + 0.7, SKIRT),
                (l - 0.9, 0.40),
                (l - 0.3, 0.46),
            ],
            ends: [0.36, end],
            right,
            left,
            front_cuts,
            front_seams: vec![
                [v2(-0.86, 1.52), v2(-0.86, 1.62)],
                [v2(0.86, 1.52), v2(0.86, 1.62)],
                [v2(-0.86, 1.52), v2(-0.30, 1.52)],
                [v2(0.30, 1.52), v2(0.86, 1.52)],
                [v2(-0.30, 1.52), v2(-0.30, 1.62)],
                [v2(0.30, 1.52), v2(0.30, 1.62)],
                [v2(-1.6, 3.30), v2(1.6, 3.30)],
            ],
            front_bottom: 0.80,
            rear_cuts,
            rear_seams: vec![
                [v2(0.0, 1.95), v2(0.0, 3.05)],
                [v2(-0.93, 3.05), v2(0.93, 3.05)],
                [v2(-0.93, 2.10), v2(-0.93, 3.05)],
                [v2(0.93, 2.10), v2(0.93, 3.05)],
                [v2(-0.66, 0.76), v2(-0.66, 1.40)],
                [v2(0.66, 0.76), v2(0.66, 1.40)],
            ],
            rear_bottom: 0.70,
            open: [false; 2],
            roof_cuts: vec![],
        },
        new,
        doors,
        bays,
        fenders,
        louvers,
    }
}

/// Layout s of the front edge of the door and of the operator's window, which
/// follow the windshield.
fn rake(z: f32) -> f32 {
    0.42 + ((z - 1.66) * 0.31).max(0.0)
}

const DOOR_TOP: f32 = 2.60;

fn front_opening(a: f32, b: f32) -> Region {
    let shift = a - 0.42;
    Region::points(&[
        (a, 0.36),
        (b, 0.36),
        (b, DOOR_TOP),
        (rake(DOOR_TOP) + shift, DOOR_TOP),
        (a, 1.66),
    ])
}

pub(super) fn operator_window(inset: f32) -> Region {
    let d = inset;
    Region::points(&[
        (rake(1.64) + d, 1.64 + d),
        (1.17 - d, 1.64 + d),
        (1.17 - d, 2.96 - d),
        (rake(2.96) + d * 1.4, 2.96 - d),
    ])
}

fn headlamp_recess(y: f32, new: bool) -> Region {
    let f = |p: &[(f32, f32)]| {
        let p: Vec<Vec2> = p.iter().map(|&(x, z)| v2(x * y, z)).collect();
        Region::polygon(p)
    };
    if new {
        // Teardrop that narrows toward the middle.
        let mut p: Vec<(f32, f32)> = (0..=8)
            .map(|i| {
                let a = -PI * 0.5 + PI * i as f32 / 8.0;
                (1.10 + 0.085 * a.cos(), 0.975 + 0.085 * a.sin())
            })
            .collect();
        p.extend((0..=5).map(|i| {
            let a = PI * 0.5 + PI * i as f32 / 5.0;
            (0.66 + 0.05 * a.cos(), 0.955 + 0.05 * a.sin())
        }));
        f(&p)
    } else {
        f(&[(0.67, 0.88), (1.10, 0.88), (1.10, 1.02), (0.67, 1.02)])
    }
}

fn rear_grille(y: f32) -> Region {
    let (a, b) = (y * 1.02, y * 1.36);
    Region::rounded(v2(a.min(b), 2.04), v2(a.max(b), 3.05), 0.03, 3)
}

fn tail_recess(y: f32) -> Region {
    let p = [
        (1.27, 1.34),
        (1.27, 1.93),
        (1.20, 1.98),
        (1.09, 1.96),
        (1.03, 1.70),
        (0.86, 1.60),
        (0.78, 1.48),
        (0.82, 1.38),
        (0.92, 1.34),
    ];
    let path = fillet(
        &[&p[..], &p[..1]]
            .concat()
            .iter()
            .map(|q| v3(q.0 * y, q.1, 0.0))
            .collect::<Vec<_>>(),
        0.05,
        3,
    );
    Region::polygon(path[..path.len() - 1].iter().map(|q| q.truncate()))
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
    let node = m.node("shell", Some(body), Affine3A::IDENTITY);
    for &level in detail.levels() {
        m.mesh(node, level, |b| {
            p.skin.paint(b);
            exterior(b, spec, &p);
        });
    }
    super::mci_cabin::build(&mut m, spec, &p, detail);
    super::mci_cab::build(&mut m, detail);
    m.windshield = GLAZING.size();
    front_door(&mut m, &p, detail);
    lift(&mut m, &p, detail);
    luggage(&mut m, spec, &p, detail);
    lamps(&mut m, spec, &p, detail);
    wheels(&mut m, spec, detail);
    signs(&mut m, &p, detail);
    front_rack(&mut m, detail, v3(0.13, 0.0, 0.62), (Mat::Steel, 0xc9c8c4));
    for (name, side) in [("right", -1.0f32), ("left", 1.0)] {
        // On the corner post, so that the open door passes behind the arm.
        let root = shell.side_patch(side < 0.0).at(v2(0.18, 1.80));
        let mount = v3(-0.02, side * 1.50, 2.44);
        outside_mirror(&mut m, detail, name, root, mount);
    }
    let front = shell.front_patch();
    // Parked upright on both sides of the center post.
    for (name, y, sweep) in [("right", -0.62, [1.17, 2.55]), ("left", 0.62, [1.97, 0.60])] {
        let at = v2(y, 1.58);
        front_wiper(&mut m, detail, name, &front, GLASS, at, 0.78, 0.86, sweep);
    }
    m
}

fn exterior(b: &mut Builder, spec: &VehicleSpec, p: &Plan) {
    let shell = &p.skin.shell;
    let l = spec.length;
    let front = shell.front_patch();
    for right in [true, false] {
        windows(b, p, right);
        side_details(b, spec, p, right);
    }
    // Windshield and its black surround.
    let edge = front.from_side(0.36);
    let segs = b.segs(6, 1);
    let mask = Region::rect(v2(-edge, 1.635), v2(edge, 2.965));
    let glass = Region::polygon(rounded_rect(GLASS[0], GLASS[1], GLAZING.radii, segs));
    b.set(Mat::Gloss, 0x0c0d0f);
    b.sheet(&front, &mask.minus(&glass), 0.001, rim(0.0, 0.01));
    GLAZING.build(b, &front);
    let sign = rounded_rect(SIGN[0], SIGN[1], [0.04; 4], segs);
    let around = Region::rounded(
        SIGN[0] - v2(0.06, 0.03),
        SIGN[1] + v2(0.06, 0.045),
        0.06,
        segs,
    );
    b.set(Mat::Gloss, 0x0c0d0f);
    b.sheet(
        &front,
        &around.minus(&Region::polygon(sign.clone())),
        0.006,
        rim(0.004, 0.02),
    );
    if b.detail > 0.2 {
        b.set(Mat::Windshield, 0xffffff);
        b.sheet(&front, &Region::polygon(sign), 0.0, rim(0.0, 0.0));
    }
    b.set(Mat::Matte, 0x0a0a0b);
    b.sheet(
        &front,
        &Region::rect(SIGN[0], SIGN[1]),
        if b.detail > 0.2 { -0.075 } else { 0.002 },
        rim(0.0, 0.0),
    );
    nose(b, p);
    bumpers(b, shell);
    rear(b, shell);
    let wells: Vec<(f32, f32)> = spec.axles.iter().map(|a| (a.offset, 0.57)).collect();
    // Bays fill the space below the floor, except between the axles.
    underbody(
        b,
        1.24,
        [0.34, spec.axles[0].offset + 0.7],
        [0.26, 0.35],
        &wells[..1],
    );
    underbody(b, 1.24, [2.60, 9.40], [0.27, 0.35], &[]);
    underbody(b, 1.20, [9.36, l - 0.40], [0.30, 0.42], &wells[1..]);
    axles(b, &spec.axles);
    roof(b, shell, l);
}

/// Black band with flush, frameless panes.
fn windows(b: &mut Builder, p: &Plan, right: bool) {
    let shell = &p.skin.shell;
    let side = shell.side_patch(right);
    let l = p.skin.layout(right);
    let end = p.skin.ends[1];
    let mut holes = Region::default();
    for w in &l.windows {
        holes.shapes.extend(w.opening(1).shapes);
    }
    let vent = Region::rect(v2(13.15, 2.06), v2(13.44, 3.03));
    let band = Region::rect(v2(1.19, BAND[0]), v2(end + 0.01, BAND[1]));
    let lift = p.doors[1];
    let door = Region::rect(v2(lift[0], 1.0), v2(lift[1], BAND[1] + 0.01));
    let band = band.minus(&vent);
    let band = if right { band.minus(&door) } else { band };
    b.set(Mat::Gloss, 0x0b0c0d);
    if b.detail < 0.2 {
        b.sheet(&side, &band, 0.002, rim(0.0, 0.0));
        return;
    }
    b.sheet(&side, &band.minus(&holes), 0.002, rim(0.002, 0.02));
    grille(b, &side, &vent, (Mat::Satin, 0x3c3e41));
    b.set(Mat::Glass, 0x606060);
    for w in &l.windows {
        let g = w.glass(1);
        let g = if right { g.minus(&door) } else { g };
        b.sheet(&side, &g, 0.001, rim(0.0, 0.0));
    }
    if !right {
        // The operator's window: a fixed pane above two sliding ones.
        b.set(Mat::Gloss, 0x0c0d0f);
        let outer = operator_window(-0.01);
        let inner = operator_window(0.045);
        let bars = Region::rect(v2(0.3, 2.40), v2(1.3, 2.445));
        let post = Region::rect(v2(0.83, 1.6), v2(0.86, 2.42));
        let open = inner.minus(&bars).minus(&post);
        b.sheet(&side, &outer.minus(&open), 0.004, rim(0.003, 0.025));
        b.set(Mat::Glass, 0xffffff);
        b.sheet(&side, &inner, -0.008, rim(0.0, 0.0));
    }
}

fn side_details(b: &mut Builder, spec: &VehicleSpec, p: &Plan, right: bool) {
    let shell = &p.skin.shell;
    let side = shell.side_patch(right);
    let l = spec.length;
    if b.detail < 0.2 {
        b.set(Mat::Matte, 0x101112);
        for (outer, _) in &p.fenders {
            b.sheet(&side, outer, 0.0, rim(0.0, 0.0));
        }
        return;
    }
    for a in &p.skin.right.arches {
        a.well(b, HALF, if right { -1.0 } else { 1.0 }, 0.62);
    }
    for (outer, inner) in &p.fenders {
        b.set(Mat::Matte, 0x1b1c1e);
        b.sheet(&side, &outer.minus(inner), 0.026, rim(0.012, 0.05));
    }
    for r in &p.louvers {
        grille(b, &side, r, (Mat::Satin, 0x1c1d1f));
    }
    // Service doors behind the tag axle.
    b.set(Mat::Paint, 0xffffff);
    let gap = Vec2::splat(0.005);
    b.sheet(
        &side,
        &Region::rounded(
            v2(12.36, SKIRT + 0.10) + gap,
            v2(13.36, 1.25) - gap,
            0.012,
            2,
        ),
        0.001,
        rim(0.002, 0.012),
    );
    latch(b, &side, v2(12.62, 0.92));
    // Rub rail along the skirt, in pieces between the doors and the fenders.
    b.set(Mat::Satin, 0x111213);
    let mut pieces = vec![[0.36 + 0.83, 1.23], [8.62, 9.33], [11.86, l - 0.42]];
    if right {
        pieces.extend([[2.59, 2.76], [5.68, 7.18]]);
    } else {
        pieces.extend([[2.59, 2.72], [5.58, 5.75], [7.0, 7.07]]);
    }
    for [a, c] in pieces {
        rail(b, &side, a, c);
    }
    // Condenser and battery panels.
    let mesh = (Mat::Satin, 0x2a2c2e);
    if right {
        for (a, c) in [(5.79, 6.38), (6.42, 7.13)] {
            for z in [1.02, 1.09] {
                for k in 0..((c - a - 0.12) / 0.045) as i32 {
                    let s = a + 0.08 + 0.045 * k as f32;
                    b.set(Mat::Matte, 0x0c0c0d);
                    b.sheet(
                        &side,
                        &Region::rounded(v2(s, z), v2(s + 0.022, z + 0.045), 0.006, 1),
                        0.0015,
                        rim(0.0, 0.0),
                    );
                }
            }
        }
        latch(b, &side, v2(6.16, 0.80));
        // Track of the lift door along the roof edge, and under the glass.
        b.set(Mat::Steel, 0xd8d8d4);
        for (z, a, c) in [(3.13, 4.44, 6.90), (1.945, 5.70, 6.90)] {
            b.sheet(
                &side,
                &Region::rect(v2(a, z), v2(c, z + 0.05)),
                0.022,
                rim(0.006, 0.026),
            );
        }
        // Speaker panel over the front door.
        b.set(Mat::Gloss, 0x0c0d0f);
        let panel = Region::points(&[(0.71, 2.60), (1.20, 2.60), (1.20, 2.985), (0.80, 2.985)]);
        b.sheet(&side, &panel, 0.003, rim(0.003, 0.02));
        b.set(Mat::Matte, 0x222325);
        b.sheet(
            &side,
            &Region::rounded(v2(0.90, 2.70), v2(1.08, 2.88), 0.03, 3),
            0.008,
            rim(0.004, 0.008),
        );
    } else {
        let r = Region::rect(v2(5.76, SKIRT + 0.05), v2(6.99, 1.25));
        grille(b, &side, &r, mesh);
        b.set(Mat::Satin, 0x1b1c1e);
        for z in [0.72, 0.98] {
            b.sheet(
                &side,
                &Region::rect(v2(5.76, z), v2(6.99, z + 0.03)),
                0.006,
                rim(0.002, 0.01),
            );
        }
        // Black apron from the bumper to the wheel.
        b.set(Mat::Matte, 0x1c1d1f);
        b.sheet(
            &side,
            &Region::rect(v2(0.352, SKIRT + 0.01), v2(1.21, 0.855)),
            0.012,
            rim(0.006, 0.02),
        );
    }
    if b.detail < 0.35 {
        return;
    }
    // Cameras under the roof edge, and mud flaps.
    let spots: &[f32] = if right { &[1.05, 12.55] } else { &[1.0, 12.55] };
    for &s in spots {
        let q = v2(s, 3.20);
        b.set(Mat::Satin, 0xdcdcd8);
        b.lathe(
            side.at(q),
            side.normal(q),
            &[
                (0.062, 0.0),
                (0.062, 0.03),
                (0.05, 0.065),
                (0.022, 0.10),
                (0.0, 0.104),
            ],
            18,
        );
    }
    b.set(Mat::Rubber, RUBBER);
    let y = if right { -1.10 } else { 1.10 };
    for s in [spec.axles[0].offset + 0.60, spec.axles[2].offset + 0.62] {
        b.block(v3(-s - 0.012, y - 0.16, 0.14), v3(-s, y + 0.16, 0.62), 0.0);
    }
}

/// Piece of the black molding low on the side.
fn rail(b: &mut Builder, side: &dyn Patch, a: f32, c: f32) {
    if b.detail < 0.35 {
        return;
    }
    b.set(Mat::Satin, 0x111213);
    b.sheet(
        side,
        &Region::rect(v2(a, RAIL - 0.022), v2(c, RAIL + 0.022)),
        0.016,
        rim(0.008, 0.018),
    );
}

/// Recessed paddle latch.
fn latch(b: &mut Builder, side: &dyn Patch, at: Vec2) {
    if b.detail < 0.35 {
        return;
    }
    b.set(Mat::Matte, 0x0e0e0f);
    let h = v2(0.075, 0.042);
    b.sheet(
        side,
        &Region::rounded(at - h, at + h, 0.014, 2),
        0.003,
        rim(0.002, 0.004),
    );
    b.set(Mat::Steel, 0xd0d0cc);
    let h = v2(0.055, 0.022);
    b.sheet(
        side,
        &Region::rounded(at - h, at + h, 0.01, 2),
        0.007,
        rim(0.003, 0.005),
    );
}

fn nose(b: &mut Builder, p: &Plan) {
    let front = p.skin.shell.front_patch();
    if b.detail < 0.2 {
        return;
    }
    // Recesses that hold the headlamps, in body color.
    for y in [-1.0, 1.0] {
        let r = headlamp_recess(y, p.new);
        b.set(Mat::Paint, 0xffffff);
        recess(b, &front, &r, 0.035);
    }
    if b.detail < 0.35 {
        return;
    }
    // Badge.
    let (text, w) = lettering("MCI", 0.062);
    let at = v2(-w * 0.5, 1.50);
    b.set(Mat::Chrome, 0xffffff);
    b.sheet(&front, &text.map(|q| at + q), 0.004, rim(0.0015, 0.004));
    // Hooks and screws of the cowl panel.
    b.set(Mat::Matte, 0x101112);
    for y in [-0.42, 0.42] {
        b.sheet(
            &front,
            &Region::circle(v2(y, 1.575), 0.012, 8),
            0.004,
            rim(0.002, 0.004),
        );
    }
}

fn bumpers(b: &mut Builder, shell: &Shell) {
    let front = shell.front_patch();
    let x = front.from_side(0.355);
    b.set(Mat::Matte, 0x202123);
    let section = [
        v2(-0.25, 0.0),
        v2(-0.245, 0.05),
        v2(-0.22, 0.078),
        v2(-0.10, 0.092),
        v2(-0.055, 0.094),
        v2(-0.05, 0.082),
        v2(-0.01, 0.082),
        v2(-0.005, 0.094),
        v2(0.16, 0.088),
        v2(0.225, 0.070),
        v2(0.25, 0.02),
        v2(0.25, -0.10),
    ];
    let coarse = [section[0], section[2], section[8], section[10], section[11]];
    let path: Vec<Vec2> = (0..=2).map(|i| v2(x - x * i as f32, 0.605)).collect();
    b.bead(
        &front,
        &path,
        false,
        if b.detail > 0.4 { &section } else { &coarse },
    );
    // Rear: a deep black bar with a step, on the full width.
    let rear = shell.rear_patch();
    let x = rear.from_side(shell.length - 0.36);
    let section = [
        v2(-0.165, 0.0),
        v2(-0.16, 0.10),
        v2(-0.14, 0.118),
        v2(0.0, 0.122),
        v2(0.012, 0.105),
        v2(0.03, 0.105),
        v2(0.045, 0.122),
        v2(0.13, 0.116),
        v2(0.16, 0.09),
        v2(0.165, -0.08),
    ];
    let coarse = [section[0], section[2], section[7], section[9]];
    let path: Vec<Vec2> = (0..=2).map(|i| v2(-x + x * i as f32, 0.585)).collect();
    b.bead(
        &rear,
        &path,
        false,
        if b.detail > 0.4 { &section } else { &coarse },
    );
    if b.detail > 0.35 {
        b.set(Mat::Matte, 0x0e0e0f);
        b.block(
            v3(-shell.length + 0.1, -0.9, 0.36),
            v3(-shell.length + 0.5, 0.9, 0.46),
            0.01,
        );
        b.set(Mat::Steel, 0x8f8a82);
        b.tube(
            &[
                v3(-shell.length + 0.5, 0.62, 0.36),
                v3(-shell.length + 0.06, 0.62, 0.34),
            ],
            0.055,
            16,
        );
    }
}

fn rear(b: &mut Builder, shell: &Shell) {
    let p = shell.rear_patch();
    if b.detail < 0.2 {
        return;
    }
    let mesh = (Mat::Satin, 0x34363a);
    for y in [-1.0f32, 1.0] {
        grille(b, &p, &rear_grille(y), mesh);
        b.set(Mat::Paint, 0xffffff);
        recess(b, &p, &tail_recess(y), 0.03);
        // Recessed panels in the engine door: RTD's logo, and the route sign.
        let (a, c) = (y * 0.06, y * 0.80);
        let outer = Region::rounded(v2(a.min(c), 2.58), v2(a.max(c), 2.99), 0.05, 4);
        let inner = Region::rounded(
            v2(a.min(c) + 0.035, 2.615),
            v2(a.max(c) - 0.035, 2.955),
            0.03,
            4,
        );
        b.sheet(&p, &outer.minus(&inner), 0.014, rim(0.010, 0.014));
        // Vents over the engine, like eyelids.
        let (a, c) = (y * 0.24, y * 0.70);
        b.set(Mat::Matte, 0x0a0a0a);
        b.sheet(
            &p,
            &Region::rect(v2(a.min(c), 1.945), v2(a.max(c), 2.005)),
            -0.04,
            rim(0.0, 0.0),
        );
        b.set(Mat::Paint, 0xffffff);
        let lid = Region::points(&[
            (y * 0.22, 2.0),
            (y * 0.76, 2.0),
            (y * 0.70, 2.035),
            (y * 0.24, 2.035),
        ]);
        b.sheet(&p, &lid, 0.02, rim(0.008, 0.03));
    }
    // Light bar housing.
    b.set(Mat::Matte, 0x121314);
    b.sheet(
        &p,
        &Region::rounded(v2(-0.86, 3.13), v2(0.86, 3.27), 0.04, 4),
        -0.01,
        rim(0.0, 0.0),
    );
    // Housing of the route sign.
    b.set(Mat::Matte, 0x141516);
    b.sheet(
        &p,
        &Region::rounded(v2(-0.70, 2.64), v2(-0.12, 2.93), 0.025, 3),
        0.012,
        rim(0.006, 0.014),
    );
    if b.detail < 0.35 {
        return;
    }
    // Handle and lock of the engine door.
    b.set(Mat::Matte, 0x101112);
    b.sheet(
        &p,
        &Region::rounded(v2(-0.05, 1.22), v2(0.05, 1.30), 0.012, 2),
        0.006,
        rim(0.003, 0.006),
    );
}

fn roof(b: &mut Builder, shell: &Shell, l: f32) {
    if b.detail < 0.2 {
        return;
    }
    let top = |x: f32, y: f32| v3(x, y, shell.roof_height(v2(x, y)));
    if b.detail > 0.35 {
        hatch(b, top(-2.25, 0.0));
        hatch(b, top(-9.65, 0.0));
        b.set(Mat::Satin, 0xe4e4e0);
        for (x, y, r, h) in [
            (-1.35, 0.35, 0.045, 0.06),
            (-1.6, -0.2, 0.035, 0.05),
            (-1.9, 0.45, 0.05, 0.03),
        ] {
            b.lathe(
                top(x, y),
                Vec3::Z,
                &[(r, -0.02), (r, h * 0.4), (r * 0.6, h), (0.0, h * 1.05)],
                16,
            );
        }
    }
    // Engine air intakes at the rear corners.
    for right in [true, false] {
        let side = shell.side_patch(right);
        grille(
            b,
            &side,
            &Region::rounded(v2(l - 0.72, 3.17), v2(l - 0.44, 3.36), 0.02, 2),
            (Mat::Satin, 0x26282a),
        );
    }
}

fn front_door(m: &mut VehicleModel, p: &Plan, detail: Detail) {
    let shell = &p.skin.shell;
    let [a, c] = p.doors[0];
    let mid = (a + c) * 0.5;
    let whole = front_opening(a, c);
    let ranges: &[(&str, f32, f32)] = if p.new {
        &[("a", a, mid), ("b", mid, c)]
    } else {
        &[("a", a, c)]
    };
    for &(name, s0, s1) in ranges {
        let hinge = if name == "a" { s0 } else { s1 };
        let cut = Region::rect(v2(s0 + 0.004, 0.37), v2(s1 - 0.004, DOOR_TOP - 0.006));
        let leaf = whole.intersect(&cut);
        let new = p.new;
        let node = moving(
            m,
            detail.levels(),
            &format!("door.0.{name}"),
            0,
            v3(-hinge, -HALF + 0.01, 0.37),
            |b| entry_leaf(b, shell, &leaf, new),
        );
        let ahead = if name == "a" { 1.0 } else { -1.0 };
        let travel = ahead * (s1 - s0);
        m.drive(
            node,
            Input::Door(0),
            keys(10, |t| {
                if new {
                    // Arms carry the leaves out and apart, parallel to the side.
                    let out = ease(t, 0.0, 0.45);
                    let apart = ease(t, 0.15, 1.0);
                    (v3(travel * apart, -0.15 * out, 0.0), Quat::IDENTITY)
                } else {
                    let k = ease(t, 0.0, 1.0);
                    (v3(0.0, -0.05 * k, 0.0), Quat::from_rotation_z(1.55 * k))
                }
            }),
        );
    }
}

/// Leaf of the front door: glass above a steel strip, and a small dark pane
/// near the bottom.
fn entry_leaf(b: &mut Builder, shell: &Shell, leaf: &Region, new: bool) {
    let side = shell.side_patch(true);
    let (lo, hi) = leaf.bounds();
    let border = if new { 0.045 } else { 0.07 };
    let shrink = |z0: f32, z1: f32| {
        let r = Region::rounded(
            v2(lo.x + border, z0),
            v2(hi.x - border, z1),
            0.035,
            b.segs(4, 1),
        );
        // Parallel to the raked edge.
        let slope = Region::points(&[
            (rake(0.0) + border, 0.0),
            (3.0, 0.0),
            (3.0, 3.0),
            (rake(3.0) + border * 1.25, 3.0),
            (rake(1.66) + border * 1.1, 1.66),
        ]);
        r.intersect(&slope)
    };
    let upper = shrink(1.66, DOOR_TOP - 0.06);
    let lower = if new {
        vec![shrink(0.86, 1.30), shrink(0.45, 0.70)]
    } else {
        vec![shrink(0.92, 1.25)]
    };
    let mut glass = upper.clone();
    for r in &lower {
        glass.shapes.extend(r.shapes.clone());
    }
    // Bare metal around the upper window.
    const FRAME: u32 = 0x2b282c;
    let frame = Region::rect(v2(0.0, if new { 1.50 } else { 1.60 }), v2(3.0, 3.0));
    b.set(Mat::Paint, 0xffffff);
    if b.detail < 0.2 {
        b.sheet(&side, leaf, 0.002, rim(0.0, 0.0));
        b.set(Mat::Satin, FRAME);
        b.sheet(&side, &leaf.intersect(&frame), 0.003, rim(0.0, 0.0));
        b.set(Mat::Satin, 0x181b1e);
        b.sheet(&side, &glass, 0.005, rim(0.0, 0.0));
        return;
    }
    let solid = leaf.minus(&glass);
    let painted = solid.minus(&frame);
    // Shallow, so that no paint shows inside.
    let edge = rim(0.003, 0.014);
    if new {
        b.sheet(&side, &painted, 0.002, edge);
    } else {
        // The 1500s' bumper color runs across the door.
        let low = Region::rect(v2(0.0, 0.0), v2(3.0, 0.855));
        b.sheet(&side, &painted.minus(&low), 0.002, edge);
        b.set(Mat::Matte, 0x1c1d1f);
        b.sheet(&side, &solid.intersect(&low), 0.004, edge);
    }
    b.set(Mat::Satin, FRAME);
    b.sheet(&side, &solid.intersect(&frame), 0.002, edge);
    b.set(Mat::Satin, 0x3a3c40);
    b.sheet(&side, &solid, -0.012, rim(0.0, 0.021));
    b.lining(&side, &solid, -0.033);
    b.set(Mat::Glass, 0xffffff);
    b.sheet(&side, &glass, -0.012, rim(0.0, 0.0));
    if b.detail < 0.35 {
        return;
    }
    b.set(Mat::Rubber, RUBBER);
    for c in glass.contours() {
        gasket(b, &side, c, 0.016, 0.006);
    }
    if new {
        b.set(Mat::Steel, 0xe4e4e0);
        b.sheet(
            &side,
            &Region::rect(v2(lo.x + 0.01, 1.42), v2(hi.x - 0.01, 1.50)),
            0.006,
            rim(0.002, 0.004),
        );
    } else {
        latch(b, &side, v2(0.98, 1.42));
    }
    // Grab bar inside.
    b.set(Mat::Steel, 0xe0e0dc);
    let y = -HALF + 0.045;
    let (x0, x1) = (-lo.x - 0.07, -hi.x + 0.07);
    b.tube(
        &fillet(
            &[
                v3(x0, y, 1.05),
                v3(x0, y + 0.07, 1.07),
                v3(x1, y + 0.07, 1.60),
                v3(x1, y, 1.62),
            ],
            0.03,
            4,
        ),
        0.014,
        10,
    );
    // Black rubber along the closing edge.
    b.set(Mat::Rubber, RUBBER);
    b.block(
        v3(-hi.x - 0.003, -HALF - 0.001, 0.37),
        v3(-hi.x + 0.007, -HALF + 0.034, DOOR_TOP - 0.02),
        0.0,
    );
}

/// Sliding lift door, the door of the lift's bay, and the lift.
fn lift(m: &mut VehicleModel, p: &Plan, detail: Detail) {
    let shell = &p.skin.shell;
    let [a, c] = p.doors[1];
    let door = Region::rect(v2(a + 0.004, FLOOR + 0.034), v2(c - 0.004, BAND[1] - 0.003));
    let pane = Region::rounded(v2(a + 0.05, SILL), v2(c - 0.05, HEAD), 0.03, 3);
    let node = moving(
        m,
        detail.levels(),
        "door.1.a",
        0,
        v3(-c, -HALF, FLOOR),
        |b| {
            let side = shell.side_patch(true);
            let belt = Region::rect(v2(0.0, 0.0), v2(20.0, BAND[0]));
            let edge = rim(0.002, if b.detail < 0.2 { 0.0 } else { 0.03 });
            b.set(Mat::Paint, 0xffffff);
            b.sheet(&side, &door.intersect(&belt), 0.001, edge);
            b.set(Mat::Gloss, 0x0b0c0d);
            b.sheet(&side, &door.minus(&belt).minus(&pane), 0.003, edge);
            if b.detail < 0.2 {
                b.sheet(&side, &pane, 0.003, rim(0.0, 0.0));
                return;
            }
            b.set(Mat::Glass, 0xffffff);
            b.sheet(&side, &pane, 0.001, rim(0.0, 0.0));
            b.set(Mat::Satin, 0xd8d8d4);
            b.lining(&side, &door.minus(&pane), -0.035);
            latch(b, &side, v2(c - 0.18, 1.62));
        },
    );
    let travel = c - a + 0.03;
    m.drive(
        node,
        Input::Door(1),
        keys(10, |t| {
            let out = ease(t, 0.0, 0.22);
            let back = ease(t, 0.18, 1.0);
            (v3(-travel * back, -0.075 * out, 0.0), Quat::IDENTITY)
        }),
    );
    // Lower door, which opens before the platform leaves the bay.  Photos show
    // that the open door hangs neither in front of the side nor below the bay,
    // so this one goes up under the floor.
    let (d0, d1) = (4.25, 5.67);
    let mut near = detail.levels().to_vec();
    near.retain(|&l| l <= Level::Near);
    let node = moving(
        m,
        detail.levels(),
        "lift.door",
        0,
        v3(-d0, -HALF, BAY[1]),
        |b| {
            let side = shell.side_patch(true);
            bay_panel(b, &side, d0, d1);
            for s in [d0 + 0.28, d1 - 0.28] {
                latch(b, &side, v2(s, 0.98));
            }
        },
    );
    let tall = BAY[1] - BAY[0];
    m.drive(
        node,
        Input::Ramp,
        keys(24, |t| {
            let a = FRAC_PI_2 * ease(t, 0.0, 0.25);
            (
                v3(0.0, tall * a.sin(), -0.05 * a.sin()),
                Quat::from_rotation_x(-a),
            )
        }),
    );
    let k = v3(-(d0 + d1) * 0.5, 0.0, 0.0);
    let pivot = v3(k.x, -1.12, 0.86);
    let length = 1.02;
    let lift = Input::Lift {
        stow: pivot.z - length * 1.18_f32.cos(),
        from: 0.62,
    };
    // Angle of the arms from straight down, by the platform's height.
    let swing = |z: f32| ((pivot.z - z) / length).clamp(-1.0, 1.0).acos();
    let carriage = moving(m, &near, "lift", 0, pivot, |b| {
        b.set(Mat::Satin, 0x2b2d31);
        for x in [-0.63, 0.55] {
            b.block(
                pivot + v3(x, -0.06, -0.40),
                pivot + v3(x + 0.08, 0.06, 0.12),
                0.01,
            );
        }
        b.set(Mat::Satin, 0x3a3d42);
        b.block(
            pivot + v3(-0.60, 0.0, -0.38),
            pivot + v3(0.60, 0.07, -0.30),
            0.01,
        );
    });
    m.drive(
        carriage,
        Input::Ramp,
        keys(12, |t| {
            let inside = 1.0 - ease(t, 0.22, 0.62);
            (v3(0.0, 1.50 * inside, 0.0), Quat::IDENTITY)
        }),
    );
    let down = |a: f32| v3(0.0, -a.sin(), -a.cos()) * length;
    let arms = moving(m, &near, "lift.arms", carriage, pivot, |b| {
        b.set(Mat::Satin, 0x303338);
        for x in [-0.625, 0.565] {
            b.block(
                pivot + v3(x, -0.045, -length - 0.02),
                pivot + v3(x + 0.06, 0.045, 0.04),
                0.012,
            );
        }
        b.set(Mat::Steel, 0xc8c8c4);
        for x in [-0.64, 0.55] {
            let q = pivot + v3(x, 0.0, -length * 0.55);
            b.cylinder(q, q + v3(0.09, 0.0, 0.0), 0.022, 12);
        }
    });
    m.drive(
        arms,
        lift.clone(),
        heights(|z| (Vec3::ZERO, Quat::from_rotation_x(-swing(z)))),
    );
    let floor = pivot + v3(0.0, 0.0, -length);
    let deck = moving(m, &near, "lift.platform", carriage, floor, |b| {
        platform(b, floor)
    });
    m.drive(
        deck,
        lift,
        heights(|z| (down(swing(z)) - v3(0.0, 0.0, -length), Quat::IDENTITY)),
    );
    // The outer barrier lies on the ground, and the inner one on the floor.
    let (w, d) = PLATFORM;
    let low = floor + v3(0.0, -d, 0.0);
    let outer = moving(m, &near, "lift.outer", deck, low, |b| {
        b.set(Mat::Satin, 0xf2c51c);
        b.block(low + v3(-w, -0.02, -0.03), low + v3(w, 0.0, 0.16), 0.006);
    });
    plate(m, outer, "lift.outer", 1.85);
    let low = floor + v3(0.0, d, 0.0);
    let inner = moving(m, &near, "lift.inner", deck, low, |b| {
        b.set(Mat::Satin, 0xf2c51c);
        b.block(
            low + v3(-w + 0.05, 0.0, -0.01),
            low + v3(w - 0.05, 0.02, 0.24),
            0.006,
        );
    });
    plate(m, inner, "lift.inner", -1.52);
}

/// Half the width and half the depth of the lift's platform.
const PLATFORM: (f32, f32) = (0.53, 0.62);

/// Lift platform, with the middle of the deck at `at`.
fn platform(b: &mut Builder, at: Vec3) {
    let (w, d) = PLATFORM;
    b.set(Mat::Floor, 0x8d9092);
    b.block(at + v3(-w, -d, -0.05), at + v3(w, d, 0.0), 0.008);
    b.set(Mat::Matte, 0xf0c21a);
    for y in [-d + 0.02, d - 0.10] {
        b.block(
            at + v3(-w + 0.02, y, 0.0),
            at + v3(w - 0.02, y + 0.08, 0.003),
            0.0,
        );
    }
    for k in 0..3 {
        let x = -0.30 + 0.30 * k as f32;
        b.block(
            at + v3(x - 0.02, -0.42, 0.0),
            at + v3(x + 0.02, 0.42, 0.002),
            0.0,
        );
    }
    // Side curbs.
    b.set(Mat::Satin, 0x4a4d52);
    for x in [-w - 0.02, w - 0.01] {
        b.block(at + v3(x, -d, -0.06), at + v3(x + 0.03, d, 0.05), 0.004);
    }
    if b.detail < 0.35 {
        return;
    }
    // Handrails shaped like a V, joined at the top, with a belt between them.
    b.set(Mat::Satin, 0xf2c51c);
    for x in [-w + 0.01, w - 0.01] {
        b.tube(
            &fillet(
                &[
                    at + v3(x, 0.05, 0.02),
                    at + v3(x, 0.24, 0.80),
                    at + v3(x, -0.24, 0.80),
                    at + v3(x, -0.05, 0.02),
                ],
                0.09,
                6,
            ),
            0.018,
            12,
        );
    }
    b.set(Mat::Matte, 0x17181a);
    b.block(
        at + v3(-w - 0.01, -0.12, 0.60),
        at + v3(-w + 0.04, -0.02, 0.72),
        0.01,
    );
    b.block(
        at + v3(-w + 0.02, -0.26, 0.64),
        at + v3(w - 0.02, -0.254, 0.69),
        0.0,
    );
}

/// Length of the arms that carry a luggage door, and how far they swing.
const ARM: f32 = 0.50;
const SWING: f32 = 2.62;

/// A door on parallel arms stays upright while the arms swing it out and up.
fn arm_path(out: f32, open: impl Fn(f32) -> f32) -> Path {
    keys(14, |t| {
        let a = SWING * open(t);
        (
            v3(0.0, out * ARM * a.sin(), ARM * (1.0 - a.cos())),
            Quat::IDENTITY,
        )
    })
}

/// Outer skin and inner liner of a luggage door from `a` to `c`.
fn bay_panel(b: &mut Builder, side: &dyn Patch, a: f32, c: f32) {
    let g = 0.005;
    let r = Region::rounded(v2(a + g, BAY[0] + 0.002), v2(c - g, BAY[1] - g), 0.01, 2);
    b.set(Mat::Paint, 0xffffff);
    if b.detail < 0.2 {
        b.sheet(side, &r, 0.001, rim(0.0, 0.0));
        return;
    }
    let mid = (a + c) * 0.5;
    let slot = Region::rounded(v2(mid - 0.045, 0.80), v2(mid + 0.045, 1.13), 0.012, 2);
    b.sheet(side, &r.minus(&slot), 0.001, rim(0.003, 0.034));
    // Handle standing in a tall pocket.
    b.set(Mat::Paint, 0xffffff);
    recess(b, side, &slot, 0.028);
    b.set(Mat::Matte, 0x141516);
    b.sheet(
        side,
        &Region::rounded(v2(mid - 0.026, 0.82), v2(mid + 0.026, 0.93), 0.01, 2),
        -0.004,
        rim(0.004, 0.022),
    );
    b.set(Mat::Satin, 0xbfc2c4);
    b.lining(side, &r, -0.033);
    rail(b, side, a + g, c - g);
    if b.detail > 0.35 {
        // Rubber along the bottom, and stiffeners inside.
        b.set(Mat::Rubber, RUBBER);
        b.sheet(
            side,
            &Region::rect(v2(a + g, BAY[0] - 0.02), v2(c - g, BAY[0] + 0.012)),
            -0.006,
            rim(0.003, 0.02),
        );
        b.set(Mat::Satin, 0xa9adb0);
        for s in [a + 0.10, mid, c - 0.10] {
            b.lining(
                side,
                &Region::rect(v2(s - 0.03, BAY[0] + 0.06), v2(s + 0.03, BAY[1] - 0.06)),
                -0.046,
            );
        }
    }
}

fn luggage(m: &mut VehicleModel, spec: &VehicleSpec, p: &Plan, detail: Detail) {
    let shell = &p.skin.shell;
    let mut near = detail.levels().to_vec();
    near.retain(|&l| l <= Level::Near);
    let boxes = m.node("bays", Some(0), Affine3A::IDENTITY);
    for &level in &near {
        m.mesh(boxes, level, |b| {
            b.sky = 70;
            for (k, bay) in p.bays.iter().enumerate() {
                compartment(b, bay, k as u32);
            }
            lift_bay(b);
        });
    }
    for bay in &p.bays {
        for (door, side) in [(bay.doors[0], -1.0f32), (bay.doors[1], 1.0)] {
            let Some(i) = door else { continue };
            let [a, c] = bay_door(spec, i);
            let right = side < 0.0;
            let patch = shell.side_patch(right);
            let node = moving(
                m,
                detail.levels(),
                &format!("bay.{i}"),
                0,
                v3(-a, side * HALF, BAY[1]),
                |b| bay_panel(b, &patch, a, c),
            );
            m.drive(node, Input::LuggageDoor(i), arm_path(side, |t| t));
            m.controls.push(Control {
                name: format!("bay.{i}"),
                label: "Luggage door".into(),
                node,
                center: v3(-(c - a) * 0.5, side * 0.02, 0.965 - BAY[1]),
                half: v3(0.10, 0.06, 0.18),
                kind: ControlKind::Switch { positions: 2 },
                motion: Motion::None,
            });
            arms(m, &near, i, [a, c], side);
            lamp(
                m,
                detail,
                &format!("lamp.bay.{i}"),
                Mat::LampWhite,
                0xe8eaea,
                |b| {
                    let s = (a + c) * 0.5;
                    b.block(
                        v3(-s - 0.11, side * 0.98 - 0.02, BAY_TOP - 0.018),
                        v3(-s + 0.11, side * 0.98 + 0.02, BAY_TOP - 0.002),
                        0.004,
                    );
                },
            );
            // Two large cases abreast, with room to stack another layer.
            for k in 0..2 {
                let s = a + 0.36 + 0.68 * k as f32;
                for (row, z) in [BAY_FLOOR, BAY_FLOOR + 0.42].into_iter().enumerate() {
                    m.cargo.push(Cargo {
                        door: i,
                        position: v3(-s, side * 0.84, z),
                        size: v3(0.62, 0.72, if row == 0 { 0.42 } else { 0.40 }),
                        kind: CargoKind::Suitcase,
                    });
                }
            }
            // Long items lie across the middle, or against the partition.
            if bay.doors.iter().all(Option::is_some) {
                let s = if right { a + 0.30 } else { c - 0.30 };
                for k in 0..4 {
                    m.cargo.push(Cargo {
                        door: i,
                        position: v3(-s, side * 0.10, BAY_FLOOR + 0.12 * k as f32),
                        size: v3(0.32, 0.72, 0.12),
                        kind: CargoKind::Board,
                    });
                }
            } else {
                for k in 0..4 {
                    m.cargo.push(Cargo {
                        door: i,
                        position: v3(-(a + c) * 0.5, 0.30, BAY_FLOOR + 0.12 * k as f32),
                        size: v3(c - a - 0.08, 0.30, 0.12),
                        kind: CargoKind::Skis,
                    });
                }
            }
        }
    }
}

/// Arms and gas struts at both ends of a luggage door.
fn arms(m: &mut VehicleModel, near: &[Level], door: usize, s: [f32; 2], side: f32) {
    let z = BAY[1] - 0.10;
    for (end, at) in [("front", s[0] + 0.035), ("rear", s[1] - 0.035)] {
        let pivot = v3(-at, side * (HALF - 0.085), z);
        let node = moving(m, near, &format!("bay.{door}.arm.{end}"), 0, pivot, |b| {
            b.set(Mat::Satin, 0xb4b6b4);
            b.block(
                pivot + v3(-0.006, -0.018, -ARM - 0.02),
                pivot + v3(0.006, 0.018, 0.02),
                0.003,
            );
            b.set(Mat::Steel, 0xd6d6d2);
            for z in [0.0, -ARM] {
                b.cylinder(
                    pivot + v3(-0.014, 0.0, z),
                    pivot + v3(0.014, 0.0, z),
                    0.015,
                    10,
                );
            }
        });
        m.drive(
            node,
            Input::LuggageDoor(door),
            Path::Turn {
                axis: Vec3::X,
                gain: side * SWING,
            },
        );
        // The strut pushes on the arm from a bracket low on the jamb.
        let inward = if end == "front" { -0.028 } else { 0.028 };
        let foot = pivot + v3(inward, -side * 0.16, -0.36);
        let grip = |t: f32| {
            let a = SWING * t;
            pivot + v3(inward, side * a.sin() * 0.22, -a.cos() * 0.22)
        };
        let rest = grip(0.0) - foot;
        let aim =
            move |t: f32| Quat::from_rotation_arc(rest.normalize(), (grip(t) - foot).normalize());
        let tube = moving(m, near, &format!("bay.{door}.strut.{end}"), 0, foot, |b| {
            b.set(Mat::Satin, 0x121314);
            b.cylinder(
                foot,
                foot + rest.normalize() * rest.length() * 0.9,
                0.011,
                10,
            );
        });
        m.drive(
            tube,
            Input::LuggageDoor(door),
            keys(14, |t| (Vec3::ZERO, aim(t))),
        );
        let rod = moving(m, near, &format!("bay.{door}.rod.{end}"), tube, foot, |b| {
            b.set(Mat::Chrome, 0xffffff);
            b.cylinder(foot + rest * 0.1, foot + rest, 0.005, 8);
        });
        m.drive(
            rod,
            Input::LuggageDoor(door),
            keys(14, |t| {
                let longer = grip(t).distance(foot) - rest.length();
                (rest.normalize() * longer, Quat::IDENTITY)
            }),
        );
    }
}

/// Lined luggage compartment: scuffed gray floor, white walls, and a frame
/// around each doorway.
/// Walls around the stowed lift, open at the curb side.
fn lift_bay(b: &mut Builder) {
    let (x0, x1, y0, y1) = (-5.67, -4.25, -1.24, 0.10);
    let (z0, z1) = (BAY[0] + 0.02, BAY_TOP);
    b.set(Mat::Matte, 0x5a5d5f);
    let c = |x: f32, y: f32, z: f32| v3(x, y, z);
    b.quad([c(x0, y0, z0), c(x1, y0, z0), c(x1, y1, z0), c(x0, y1, z0)]);
    b.set(Mat::Satin, 0xb9bbb8);
    b.quad([c(x0, y1, z1), c(x1, y1, z1), c(x1, y0, z1), c(x0, y0, z1)]);
    b.quad([c(x1, y0, z0), c(x1, y0, z1), c(x1, y1, z1), c(x1, y1, z0)]);
    b.quad([c(x0, y0, z0), c(x0, y1, z0), c(x0, y1, z1), c(x0, y0, z1)]);
    b.quad([c(x0, y1, z0), c(x1, y1, z0), c(x1, y1, z1), c(x0, y1, z1)]);
}

fn compartment(b: &mut Builder, bay: &Bay, seed: u32) {
    let [s0, s1] = bay.s;
    let [y0, y1] = bay.y;
    let (z0, z1) = (BAY_FLOOR, BAY_TOP);
    let (x0, x1) = (-s1, -s0);
    b.set(Mat::Floor, 0x74787a);
    let f = Flat::new(v3(0.0, 0.0, z0), Vec3::X, Vec3::Y);
    b.sheet(
        &f,
        &Region::rect(v2(x0, y0), v2(x1, y1)),
        0.0,
        rim(0.0, 0.0),
    );
    b.set(Mat::Satin, 0xdfe0dc);
    b.quad([
        v3(x0, y1, z1),
        v3(x1, y1, z1),
        v3(x1, y0, z1),
        v3(x0, y0, z1),
    ]);
    // Partitions front and rear.
    b.quad([
        v3(x1, y0, z0),
        v3(x1, y0, z1),
        v3(x1, y1, z1),
        v3(x1, y1, z0),
    ]);
    b.quad([
        v3(x0, y0, z0),
        v3(x0, y1, z0),
        v3(x0, y1, z1),
        v3(x0, y0, z1),
    ]);
    if bay.doors[0].is_none() {
        b.quad([
            v3(x0, y0, z0),
            v3(x0, y0, z1),
            v3(x1, y0, z1),
            v3(x1, y0, z0),
        ]);
    }
    if b.detail < 0.6 {
        return;
    }
    // Ribs on the partitions, and bump strips along the floor.
    b.set(Mat::Satin, 0xc6c8c5);
    let mut y = y0 + 0.30;
    while y < y1 - 0.2 {
        b.block(v3(x1 - 0.012, y - 0.02, z0), v3(x1, y + 0.02, z1), 0.0);
        b.block(v3(x0, y - 0.02, z0), v3(x0 + 0.012, y + 0.02, z1), 0.0);
        y += 0.42;
    }
    // Scuffs and scrapes where cases slide in.
    let mut rng = Noise::new(41 + seed);
    let mut marks = [Region::default(), Region::default()];
    for i in 0..70 {
        let near_door = 0.25 + 0.75 * rng.unit().sqrt();
        let side = if rng.unit() > 0.5 && bay.doors[0].is_some() {
            y0
        } else {
            y1
        };
        let c = v2(
            x0 + 0.1 + (x1 - x0 - 0.2) * rng.unit(),
            side * near_door * 0.96,
        );
        let d = Vec2::from_angle(1.57 + (rng.unit() - 0.5) * 0.9) * (0.05 + 0.20 * rng.unit());
        let n = d.perp().normalize() * (0.0012 + 0.0035 * rng.unit());
        let r = Region::polygon([c - d - n * 0.3, c + d - n * 0.3, c + d + n * 0.3, c - d + n]);
        let r = r.intersect(&Region::rect(v2(x0, y0 + 0.01), v2(x1, y1 - 0.01)));
        marks[i % 2].shapes.extend(r.shapes);
    }
    for (r, color) in marks.iter().zip([0x3c3f41, 0xa7abac]) {
        b.set(Mat::Matte, color);
        b.sheet(&f, r, 0.0008, rim(0.0, 0.0));
    }
    // Aluminum sill, and rubber seal, at each doorway.
    for (door, side) in [(bay.doors[0], -1.0f32), (bay.doors[1], 1.0)] {
        if door.is_none() {
            continue;
        }
        let y = side * 1.235;
        let (a, c) = (y.min(y + side * 0.022), y.max(y + side * 0.022));
        b.set(Mat::Alloy, 0xe0e0dc);
        b.block(
            v3(x0, a.min(y - side * 0.06), z0 - 0.02),
            v3(x1, c.max(y - side * 0.06), z0 + 0.004),
            0.002,
        );
        b.set(Mat::Rubber, RUBBER);
        for (p, q) in [
            (v3(x0, a, z0), v3(x0 + 0.02, c, z1)),
            (v3(x1 - 0.02, a, z0), v3(x1, c, z1)),
            (v3(x0, a, z1 - 0.02), v3(x1, c, z1)),
        ] {
            b.block(p, q, 0.004);
        }
    }
}

fn lamps(m: &mut VehicleModel, spec: &VehicleSpec, p: &Plan, detail: Detail) {
    let shell = &p.skin.shell;
    let front = shell.front_patch();
    let rear = shell.rear_patch();
    let l = spec.length;
    let new = p.new;
    let trim = m.node("trim.lamps", Some(0), Affine3A::IDENTITY);
    // Centers of the lamps in each headlamp recess: turn, low, and high.
    let spot = |side: f32, k: usize| v2(side * [1.11, 0.955, 0.80][k], [0.975, 0.965, 0.955][k]);
    for &level in detail.levels() {
        if level > Level::Near {
            continue;
        }
        m.mesh(trim, level, |b| {
            for side in [-1.0f32, 1.0] {
                if new {
                    for (k, r) in [(0, 0.060), (1, 0.056), (2, 0.046)] {
                        let q = spot(side, k);
                        b.set(Mat::Chrome, 0xf0f0f0);
                        b.lathe(
                            front.above(q, -0.034),
                            front.normal(q),
                            &[
                                (r + 0.012, 0.0),
                                (r + 0.010, 0.018),
                                (r, 0.022),
                                (r - 0.003, 0.0),
                            ],
                            24,
                        );
                    }
                } else {
                    b.set(Mat::Chrome, 0xffffff);
                    for k in 0..2 {
                        let x = side * (0.785 + 0.20 * k as f32);
                        let r = Region::rounded(v2(x - 0.09, 0.892), v2(x + 0.09, 1.008), 0.015, 2);
                        b.set(Mat::Chrome, 0xd8dade);
                        b.sheet(&front, &r, -0.020, rim(0.0, 0.0));
                        b.set(Mat::Lens, 0xffffff);
                        b.sheet(&front, &r, 0.0, rim(0.004, 0.02));
                    }
                }
                for q in [tail(side, 0), tail(side, 1), tail(side, 2)] {
                    tail_ring(b, &rear, q, -0.028, 0.078);
                }
                b.set(Mat::Matte, 0x17181a);
                b.sheet(
                    &rear,
                    &Region::rounded(
                        v2(side * 0.95 - 0.18, 0.81),
                        v2(side * 0.95 + 0.18, 0.99),
                        0.02,
                        2,
                    ),
                    0.006,
                    rim(0.004, 0.008),
                );
            }
        });
    }
    let headlamps = |b: &mut Builder, k: usize| {
        for side in [-1.0f32, 1.0] {
            let segs = b.segs(18, 6);
            let (q, lift) = if new {
                (spot(side, k), -0.022)
            } else {
                (v2(side * (0.785 + 0.20 * (2 - k) as f32), 0.95), -0.014)
            };
            let r = if new { [0.0, 0.052, 0.042][k] } else { 0.034 };
            b.sheet(&front, &Region::circle(q, r, segs), lift, rim(0.0, 0.0));
        }
    };
    let low = lamp(
        m,
        detail,
        "lamp.low_beam",
        Mat::LampHeadlight,
        0xf2f2ee,
        |b| {
            headlamps(b, 1);
        },
    );
    let high = lamp(
        m,
        detail,
        "lamp.high_beam",
        Mat::LampHeadlight,
        0xf2f2ee,
        |b| {
            headlamps(b, 2);
        },
    );
    for side in [-1.0f32, 1.0] {
        for (node, name, down, power) in [
            (low, "lamp.low_beam", -0.05, 21_000.0),
            (high, "lamp.high_beam", -0.005, 40_000.0),
        ] {
            m.beams.push(headlight(
                node,
                name,
                v3(0.02, side * 0.92, 0.96),
                down,
                side * 0.02,
                power,
            ));
        }
    }
    for (name, side) in [("lamp.turn_left", 1.0f32), ("lamp.turn_right", -1.0)] {
        lamp(m, detail, name, Mat::LampAmber, AMBER, |b| {
            if new {
                let segs = b.segs(18, 6);
                let q = spot(side, 0);
                b.sheet(
                    &front,
                    &Region::circle(q, 0.056, segs),
                    -0.018,
                    rim(0.0, 0.0),
                );
            } else {
                let (a, c) = (side * 1.13, side * 1.33);
                b.sheet(
                    &front,
                    &Region::rounded(v2(a.min(c), 0.885), v2(a.max(c), 1.01), 0.02, 2),
                    0.012,
                    rim(0.006, 0.014),
                );
            }
            let sp = shell.side_patch(side < 0.0);
            for s in [2.68, 7.32] {
                marker(b, &sp, v2(s, 1.29), v2(0.11, 0.05), Mat::LampAmber, AMBER);
            }
            // Between the rear wheels, on the fender.
            let q = v2((spec.axles[1].offset + spec.axles[2].offset) * 0.5, 1.13);
            b.set(Mat::LampAmber, AMBER);
            b.lathe(
                sp.above(q, 0.026),
                sp.normal(q),
                &[(0.05, 0.0), (0.046, 0.012), (0.0, 0.018)],
                16,
            );
            tail_lens(b, &rear, tail(side, 1), -0.022, 0.078);
        });
    }
    lamp(m, detail, "lamp.brake", Mat::LampRed, RED, |b| {
        for side in [-1.0f32, 1.0] {
            tail_lens(b, &rear, tail(side, 0), -0.022, 0.078);
        }
        // Center of the light bar.
        b.sheet(
            &rear,
            &Region::rounded(v2(-0.50, 3.15), v2(0.50, 3.25), 0.03, 3),
            0.004,
            rim(0.006, 0.014),
        );
    });
    lamp(m, detail, "lamp.tail", Mat::LampRed, RED, |b| {
        for side in [-1.0f32, 1.0] {
            tail_lens(b, &rear, tail(side, 2), -0.022, 0.078);
            let q = v2(side * 0.87, 0.90);
            b.sheet(
                &rear,
                &Region::rounded(q - Vec2::splat(0.07), q + Vec2::splat(0.07), 0.012, 2),
                0.014,
                rim(0.005, 0.01),
            );
            marker(
                b,
                &rear,
                v2(side * 1.0, 3.22),
                v2(0.13, 0.05),
                Mat::LampRed,
                RED,
            );
            marker(
                b,
                &shell.side_patch(side < 0.0),
                v2(l - 0.55, 3.115),
                v2(0.12, 0.045),
                Mat::LampRed,
                RED,
            );
        }
        for y in [-0.10, 0.0, 0.10] {
            marker(b, &rear, v2(y, 3.33), v2(0.07, 0.035), Mat::LampRed, RED);
        }
    });
    lamp(m, detail, "lamp.reverse", Mat::LampWhite, 0xd4d6d6, |b| {
        for side in [-1.0f32, 1.0] {
            let q = v2(side * 1.04, 0.90);
            b.sheet(
                &rear,
                &Region::rounded(q - v2(0.055, 0.07), q + v2(0.055, 0.07), 0.012, 2),
                0.014,
                rim(0.005, 0.01),
            );
        }
    });
    lamp(m, detail, "lamp.marker", Mat::LampAmber, AMBER, |b| {
        for y in [-0.98, -0.22, 0.0, 0.22, 0.98] {
            let size = if new { v2(0.13, 0.05) } else { v2(0.12, 0.05) };
            marker(b, &front, v2(y, 3.38), size, Mat::LampAmber, AMBER);
        }
        for right in [true, false] {
            let sp = shell.side_patch(right);
            for s in [0.98, 7.9] {
                marker(b, &sp, v2(s, 3.115), v2(0.12, 0.045), Mat::LampAmber, AMBER);
            }
        }
    });
    lamp(m, detail, "lamp.kneel", Mat::LampAmber, 0xc06818, |b| {
        let q = v2(1.32, 1.30);
        let sp = shell.side_patch(true);
        round_lamp(
            b,
            sp.at(q),
            sp.normal(q),
            0.026,
            (Mat::Rubber, RUBBER),
            (Mat::LampAmber, 0xc06818),
        );
    });
    lamp(m, detail, "lamp.yield", Mat::LampRed, 0x8a1014, |b| {
        let q = v2(0.855, 2.30);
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

/// Round tail lamps: brake on top, turn below, and tail beside.
fn tail(side: f32, slot: u32) -> Vec2 {
    match slot {
        0 => v2(side * 1.17, 1.825),
        1 => v2(side * 1.17, 1.45),
        _ => v2(side * 0.955, 1.475),
    }
}

fn signs(m: &mut VehicleModel, p: &Plan, detail: Detail) {
    let shell = &p.skin.shell;
    let front = shell.front_patch();
    let q = v2(0.0, (SIGN[0].y + SIGN[1].y) * 0.5);
    let (at, n) = (front.above(q, -0.06), front.normal(q));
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
    let q = v2(2.02, 2.80);
    let (at, n) = (side.above(q, -0.05), side.normal(q));
    screen(m, detail, "sign.side", at, n, v2(1.20, 0.17), [96, 8], true);
    let rear = shell.rear_patch();
    let q = v2(-0.41, 2.785);
    let (at, n) = (rear.above(q, 0.0135), rear.normal(q));
    screen(
        m,
        detail,
        "sign.rear",
        at,
        n,
        v2(0.50, 0.21),
        [48, 16],
        true,
    );
    let q = v2(-0.98, 1.82);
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
}
