//! Siemens SD-100 and SD-160 light rail cars.
//!
//! Both halves of a car are alike, one turned half around, except for the
//! pantograph on the rear half.  Dimensions come from the drawings in the
//! SD-160 data sheet and RTD's 2025 ad guide, corrected from photos of 252,
//! 269, and 275 for the front.

use std::f32::consts::PI;

use glam::{Affine3A, Quat, Vec2, Vec3};
use rtd_core::vehicle::VehicleSpec;

use super::headlight;
use super::hull::{Hull, Nose};
use super::lrv_cabin::{self, Order};
use super::panels::Shell;
use super::pantograph::{Pantograph, roof_lamp};
use super::truck::{Style, Truck};
use super::{End, coupler, lrv_cab};
use crate::animate::{Input, Key, Path};
use crate::build::{Builder, fillet, rim};
use crate::bus::Detail;
use crate::bus::common::{Glazing, gasket, inset, screen_mesh};
use crate::model::{Level, Mirror, VehicleModel, WiperSpec};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::{Charted, Curve, Flat, Patch};
use crate::region::{Region, rounded_rect};
use crate::skin::{Chart, SideLayout};

/// Distance of the joint behind the front coupler face.
pub const JOINT: f32 = 12.4;
pub const FLOOR: f32 = 0.985;

pub const PANTOGRAPH: Pantograph = Pantograph {
    base: Vec3::new(-11.85, 0.0, 3.56),
    lower: 2.1,
    upper: 2.5,
    head: -0.39,
    reach: [3.92, 7.0],
    width: 1.98,
};

/// Differences between the two types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Sd100,
    Sd160,
}

pub fn hull() -> Hull {
    Hull {
        nose: Nose {
            face: Curve::new(&[(0.3, 0.505), (3.3, 0.775)]),
            bow: 0.09,
            half: 1.03,
            round: 0.12,
            full: 1.9,
        },
        half_width: 1.327,
        side: Curve::new(&[(0.0, 0.0)]),
        eave: 3.18,
        edge: Vec2::new(0.11, 0.13),
        crown: 0.03,
        tail: 12.165,
        turned: None,
    }
}

/// Windshield over its black frame, in the front's layout.
pub(super) const GLASS: [Vec2; 2] = [Vec2::new(-0.94, 1.785), Vec2::new(0.94, 2.905)];
const GLAZING: Glazing = Glazing {
    glass: GLASS,
    radii: [0.13; 4],
    gasket: 0.062,
    divided: false,
    shade: 0.0,
};
const SIGN: [Vec2; 2] = [Vec2::new(-0.68, 2.945), Vec2::new(0.68, 3.215)];

/// Outer edges of the door leaves, front to rear, in one half.
pub const DOORS: [[f32; 2]; 2] = [[1.864, 3.346], [8.458, 9.93]];
/// Bottom and top of the leaves.
const DOOR_Z: [f32; 2] = [0.262, 3.105];

fn shell() -> Shell {
    let pane = |a: f32, b: f32| Window {
        radius: 0.10,
        frame: 0.040,
        ..Window::new([a, b], [1.842, 2.909], Pane::Fixed)
    };
    let cab = Window {
        radius: 0.10,
        frame: 0.055,
        ..Window::new([0.867, 1.579], [1.80, 2.89], Pane::Fixed)
    };
    let windows = vec![
        cab,
        pane(3.593, 5.018),
        pane(5.18, 6.605),
        pane(6.766, 8.191),
        pane(10.196, 11.621),
    ];
    let doors = DOORS
        .map(|[a, b]| Region::rect(v2(a, 0.0), v2(b, DOOR_Z[1])))
        .to_vec();
    let louver = Region::rect(v2(10.40, 0.93), v2(11.06, 1.26));
    let across = |a: f32, b: f32, z: f32| [v2(a, z), v2(b, z)];
    let up = |s: f32, a: f32, b: f32| [v2(s, a), v2(s, b)];
    let side = SideLayout {
        windows,
        doors,
        arches: vec![],
        cuts: vec![louver],
        panes: vec![],
        seams: vec![
            across(3.40, 8.42, 0.745),
            across(9.98, 12.0, 0.745),
            up(5.92, 0.3, 0.745),
            up(11.98, 0.3, 3.145),
        ],
    };
    let r = |q: [Vec2; 2], r: f32| Region::polygon(rounded_rect(q[0], q[1], [r; 4], 6));
    Shell {
        hull: hull(),
        skirt: vec![
            (0.66, 0.94),
            (0.86, 0.91),
            (1.42, 0.43),
            (1.76, 0.43),
            (1.82, 0.262),
            (3.39, 0.262),
            (3.46, 0.43),
            (8.35, 0.43),
            (8.41, 0.262),
            (9.97, 0.262),
            (10.04, 0.43),
            (12.165, 0.43),
        ],
        right: side.clone(),
        left: side,
        front_cuts: vec![r(GLASS, 0.13), r(SIGN, 0.09)],
        front_seams: vec![],
        front_bottom: 0.91,
        roof_cuts: vec![],
    }
}

/// Which cars have the newer blue vinyl is a guess: photos show both.
fn blue(number: u32) -> bool {
    Order::of(number) == Order::Facing && number % 3 == 1
}

pub fn variant(number: u32) -> u32 {
    match Order::of(number) {
        Order::Facing => u32::from(blue(number)),
        Order::Rows => 2,
    }
}

pub fn build(spec: &VehicleSpec, number: u32, detail: Detail) -> VehicleModel {
    let kind = if spec.id == "siemens-sd100" {
        Type::Sd100
    } else {
        Type::Sd160
    };
    let order = Order::of(number);
    let blue = blue(number);
    let shell = shell();
    let mut turned = shell.clone();
    turned.hull.turned = Some(spec.length);
    let mut m = VehicleModel {
        id: spec.id.clone(),
        length: spec.length,
        sheet: Some(shell.hull.sheet(spec.length)),
        ..Default::default()
    };
    let body = m.node("body", None, Affine3A::IDENTITY);
    let rear = m.node("rear", Some(body), shift(-JOINT, 0.0, 0.0));
    m.drive(
        rear,
        Input::Articulation,
        Path::Turn {
            axis: Vec3::Z,
            gain: 1.0,
        },
    );
    let half = m.node("half.b", Some(rear), shift(-JOINT, 0.0, 0.0) * turn_z(PI));
    let ends = [
        End {
            root: body,
            lead: true,
            detail,
        },
        End {
            root: half,
            lead: false,
            // Only the leading cab works.
            detail: Detail::Traffic,
        },
    ];
    for (end, shell) in ends.into_iter().zip([&shell, &turned]) {
        shell.declare(&mut m, end.root);
        // The far half still needs the closest level's shell.
        let whole = End { detail, ..end };
        whole.part(&mut m, "paint", Level::Far, Affine3A::IDENTITY, |b| {
            shell.paint(b)
        });
        whole.part(&mut m, "trim", Level::Far, Affine3A::IDENTITY, |b| {
            exterior(b, shell, kind)
        });
        front(&mut m, whole, shell, kind);
        doors(&mut m, whole, shell, spec, kind);
        coupler::light(&mut m, whole, v3(-1.75, 0.0, 0.605));
        mirrors(&mut m, end, shell, kind);
        wipers(&mut m, whole);
        lrv_cab::build(&mut m, whole, shell);
        lrv_cabin::build(&mut m, whole, shell, spec, order, blue);
    }
    lrv_cabin::passage(&mut m, End { detail, ..ends[0] });
    m.interior = lrv_cabin::interior(spec, order);
    let art = (detail == Detail::Player).then(lrv_cab::artwork);
    m.images = lrv_cabin::images(blue, order == Order::Facing, art);
    PANTOGRAPH.build(&mut m, detail, half);
    trucks(&mut m, spec, detail, [body, half]);
    joint(&mut m, detail, body);
    m
}

fn trucks(m: &mut VehicleModel, spec: &VehicleSpec, detail: Detail, roots: [usize; 2]) {
    let s: Vec<f32> = spec.axles.iter().map(|a| a.offset).collect();
    let radius = spec.axles[0].wheel_radius;
    let truck = |name, parent, x: f32, [a, b]: [usize; 2], powered| Truck {
        name,
        parent,
        x,
        axles: [(a, (s[1] - s[0]) * 0.5), (b, (s[0] - s[1]) * 0.5)],
        radius,
        spin: 1.0,
        style: Style::LightRail { powered },
    };
    let center = (s[0] + s[1]) * 0.5;
    truck("truck.0", roots[0], -center, [0, 1], true).build(m, detail, (Input::Steer, 1.0));
    truck("truck.1", roots[0], -JOINT, [2, 3], false).build(m, detail, (Input::Articulation, 0.5));
    // Halfway around the same curve, the rear section meets the track at the
    // angle by which the joint turns, shared between both trucks.
    Truck {
        spin: -1.0,
        ..truck("truck.2", roots[1], -center, [5, 4], true)
    }
    .build(m, detail, (Input::Articulation, 0.5));
}

fn exterior(b: &mut Builder, shell: &Shell, kind: Type) {
    let h = &shell.hull;
    shell.windows(b);
    let mask = h.mask();
    GLAZING.build(b, &mask);
    if b.detail > 0.35 {
        frame_screws(b, &mask);
    }
    // Sign box.
    let segs = b.segs(6, 1);
    let sign = rounded_rect(SIGN[0], SIGN[1], [0.09; 4], segs);
    if b.detail > 0.2 {
        b.set(Mat::Satin, BLACK);
        gasket(b, &mask, &sign, 0.036, 0.010);
        b.set(Mat::Windshield, 0xffffff);
        b.sheet(
            &mask,
            &Region::polygon(sign.iter().map(|q| inset(*q, SIGN, 0.03))),
            -0.004,
            rim(0.0, 0.0),
        );
    }
    b.set(Mat::Matte, 0x101011);
    b.sheet(
        &mask,
        &Region::polygon(sign.clone()),
        if b.detail > 0.2 { -0.07 } else { 0.002 },
        rim(0.0, 0.0),
    );
    nose(b, h);
    sides(b, shell, kind);
    roof(b, h);
    underframe(b);
    // Bulkhead at the joint, around the passage.
    let f = Flat::new(v3(-h.tail, 0.0, 0.0), Vec3::Y, Vec3::Z);
    b.set(Mat::Matte, 0x1c1d1e);
    let wall = Region::rect(v2(-1.32, 0.45), v2(1.32, 3.28));
    let hole = Region::rect(v2(-0.80, FLOOR), v2(0.80, 3.0));
    b.within(Affine3A::IDENTITY, |b| {
        b.lining(&f, &wall.minus(&hole), 0.0);
    });
}

/// Screws around the windshield's black frame.
fn frame_screws(b: &mut Builder, p: &dyn Patch) {
    if b.detail < 0.6 {
        return;
    }
    b.set(Mat::Satin, 0x3a3b3d);
    let edge = rounded_rect(GLASS[0], GLASS[1], [0.13; 4], 6);
    let n = edge.len();
    let mut left = 0.0;
    for i in 0..n {
        let (a, c) = (edge[i], edge[(i + 1) % n]);
        let len = a.distance(c);
        while left < len {
            let q = inset(a.lerp(c, left / len), GLASS, 0.024);
            b.lathe_exact(
                p.above(q, 0.011),
                p.normal(q),
                &[(0.0055, 0.0), (0.004, 0.002), (0.0, 0.002)],
                8,
                0.0,
            );
            left += 0.16;
        }
        left -= len;
    }
}

/// Ribbed bumper, and the black sheet and plow below.
fn nose(b: &mut Builder, h: &Hull) {
    let mask = h.mask();
    b.set(Mat::Gloss, 0xecece8);
    let n = b.segs(10, 2) as i32;
    let path: Vec<Vec3> = (0..=n)
        .map(|i| mask.at(v2(1.06 - 2.12 * i as f32 / n as f32, 0.975)))
        .collect();
    let section: Vec<Vec2> = if b.detail > 0.35 {
        let mut s = vec![v2(-0.03, -0.075), v2(0.030, -0.075)];
        for k in 0..4 {
            let z = -0.075 + 0.0375 * k as f32;
            s.extend([
                v2(0.048, z + 0.006),
                v2(0.048, z + 0.026),
                v2(0.036, z + 0.032),
            ]);
        }
        s.extend([v2(0.02, 0.080), v2(-0.03, 0.080)]);
        s
    } else {
        vec![
            v2(-0.03, -0.075),
            v2(0.045, -0.075),
            v2(0.045, 0.075),
            v2(-0.03, 0.075),
        ]
    };
    b.pipe(&path, &section, false);
    // Rubber sheet that curves back from the bumper to the plow.
    b.set(Mat::Matte, 0x161616);
    let rows: Vec<Vec<Vec3>> = [
        (0.72, 0.92, 1.02),
        (0.90, 0.80, 1.10),
        (1.12, 0.62, 1.16),
        (1.24, 0.42, 1.18),
        (1.27, 0.27, 1.18),
    ]
    .iter()
    .map(|&(s, z, y)| {
        (0..=4)
            .map(|k| v3(-s, y * (1.0 - 0.5 * k as f32), z))
            .collect()
    })
    .collect();
    b.grid(&rows, |_, _| Vec2::ZERO);
    let low = v2(0.0, 0.06);
    let bar = [
        v2(-0.025, -low.y),
        v2(0.025, -low.y),
        low + v2(0.025, 0.0),
        low - v2(0.025, 0.0),
    ];
    b.set(Mat::Matte, 0x5a3a20);
    b.pipe(
        &[
            v3(-1.62, 1.19, 0.215),
            v3(-1.24, 1.10, 0.215),
            v3(-1.18, 0.0, 0.205),
            v3(-1.24, -1.10, 0.215),
            v3(-1.62, -1.19, 0.215),
        ],
        &bar,
        false,
    );
    b.set(Mat::Matte, 0x1c1b1a);
    b.block(v3(-1.36, -1.12, 0.26), v3(-1.26, 1.12, 0.33), 0.01);
    if b.detail > 0.35 {
        // Horn on the curb side, below the bumper.
        b.set(Mat::Matte, 0x5b5852);
        b.lathe(
            v3(-1.02, -0.72, 0.80),
            v3(1.0, 0.0, 0.0),
            &[
                (0.0, 0.0),
                (0.025, 0.0),
                (0.03, 0.10),
                (0.05, 0.17),
                (0.085, 0.215),
                (0.08, 0.21),
                (0.03, 0.12),
                (0.0, 0.10),
            ],
            18,
        );
    }
}

fn sides(b: &mut Builder, shell: &Shell, kind: Type) {
    let h = &shell.hull;
    for right in [true, false] {
        let p = h.wall(right);
        let layout = shell.layout(right);
        // Louver over the heater intake.
        if b.detail > 0.35 {
            let r = &layout.cuts[0];
            b.set(Mat::Matte, 0x2a2722);
            b.sheet(&p, r, -0.02, rim(0.0, 0.0));
            b.set(Mat::Satin, 0xd9d2bd);
            let (lo, hi) = r.bounds();
            let e = Vec2::splat(0.022);
            b.sheet(
                &p,
                &Region::rect(lo - e, hi + e).minus(&Region::rect(lo + e * 0.3, hi - e * 0.3)),
                0.006,
                rim(0.002, 0.02),
            );
            let n = 13;
            for i in 0..n {
                let s = lo.x + (hi.x - lo.x) * (i as f32 + 0.5) / n as f32;
                b.sheet(
                    &p,
                    &Region::rect(v2(s - 0.014, lo.y), v2(s + 0.014, hi.y)),
                    0.001,
                    rim(0.0, 0.015),
                );
            }
        } else {
            b.set(Mat::Satin, 0xc9c2ae);
            b.sheet(&p, &layout.cuts[0], 0.0, rim(0.0, 0.0));
        }
        if b.detail < 0.2 {
            continue;
        }
        // Gutter below the roof edge, and a rail above each door.
        b.set(Mat::Paint, 0xffffff);
        b.sheet(
            &p,
            &Region::rect(v2(1.0, 3.150), v2(h.tail, 3.166)),
            0.008,
            rim(0.003, 0.008),
        );
        b.set(Mat::Satin, 0x2b2c2e);
        for [a, c] in DOORS {
            let (a, c) = if kind == Type::Sd160 {
                (a - 0.02, c + 0.02)
            } else {
                (a, c)
            };
            b.sheet(
                &p,
                &Region::rect(v2(a, DOOR_Z[1] + 0.003), v2(c, DOOR_Z[1] + 0.022)),
                0.012,
                rim(0.002, 0.02),
            );
        }
        if b.detail < 0.35 {
            continue;
        }
        // Screened vent and drain by the roof.
        for (s, w) in [(4.10, 0.12), (5.05, 0.10), (10.55, 0.10)] {
            b.set(Mat::Matte, 0x222325);
            b.sheet(
                &p,
                &Region::rect(v2(s, 3.03), v2(s + w, 3.10)),
                0.006,
                rim(0.002, 0.008),
            );
        }
        // Square access hatches.
        for (s, z) in [(3.86, 1.27), (5.32, 1.24), (1.28, 1.24)] {
            hatch_door(b, &p, v2(s, z), v2(0.15, 0.17));
        }
        // Latches and hinges of the lower skirt.
        b.set(Mat::Matte, 0x9a9a96);
        for s in [3.6, 4.7, 5.8, 6.05, 7.2, 8.2, 10.2, 11.7] {
            b.sheet(
                &p,
                &Region::circle(v2(s, 0.715), 0.011, 10),
                0.002,
                rim(0.001, 0.002),
            );
        }
        b.set(Mat::Satin, 0x35363a);
        for s in [5.95, 8.0] {
            b.sheet(
                &p,
                &Region::rect(v2(s, 0.50), v2(s + 0.05, 0.56)),
                0.002,
                rim(0.001, 0.002),
            );
        }
        if kind == Type::Sd160 {
            // Loudspeaker above the second door's window.
            b.set(Mat::Matte, 0x222325);
            for k in 0..3 {
                let s = 3.62 + 0.045 * k as f32;
                b.sheet(
                    &p,
                    &Region::rect(v2(s, 3.0), v2(s + 0.028, 3.09)),
                    0.004,
                    rim(0.001, 0.004),
                );
            }
        }
    }
}

fn hatch_door(b: &mut Builder, p: &dyn Patch, at: Vec2, size: Vec2) {
    b.set(Mat::Matte, 0x9a9a96);
    let gap = Vec2::splat(0.004);
    b.sheet(
        p,
        &Region::rounded(at - gap, at + size + gap, 0.016, 2),
        0.0008,
        rim(0.0, 0.0),
    );
    b.set(Mat::Paint, 0xffffff);
    b.sheet(
        p,
        &Region::rounded(at, at + size, 0.012, 2),
        0.0025,
        rim(0.001, 0.002),
    );
    b.set(Mat::Matte, 0x8a8a86);
    b.sheet(
        p,
        &Region::circle(at + v2(size.x * 0.5, size.y * 0.16), 0.009, 10),
        0.004,
        rim(0.001, 0.002),
    );
}

fn roof(b: &mut Builder, h: &Hull) {
    let z = h.top();
    // Air conditioner: a white hood with chamfered sides, and black louvers
    // toward the middle of the car.
    let section = |k: f32| {
        [
            v2(-0.91, 0.0),
            v2(-0.87, 0.16 * k),
            v2(-0.50, 0.46 * k),
            v2(0.50, 0.46 * k),
            v2(0.87, 0.16 * k),
            v2(0.91, 0.0),
        ]
    };
    let ring =
        |s: f32, k: f32| -> Vec<Vec3> { section(k).iter().map(|p| v3(-s, p.x, z + p.y)).collect() };
    b.set(Mat::Gloss, 0xecece8);
    let rows = |b: &mut Builder, list: &[(f32, f32)]| {
        // Flat facets, with an edge between neighbors.
        for w in list.windows(2) {
            let (a, c) = (ring(w[0].0, w[0].1), ring(w[1].0, w[1].1));
            for i in 0..5 {
                b.quad([c[i], a[i], a[i + 1], c[i + 1]].map(|p| p));
            }
        }
    };
    rows(b, &[(1.92, 0.04), (2.08, 0.62), (2.42, 1.0), (4.62, 1.0)]);
    b.set(Mat::Matte, 0x202122);
    rows(b, &[(4.62, 0.985), (6.03, 0.985)]);
    let back = Flat::new(v3(-6.03, 0.0, z), Vec3::NEG_Y, Vec3::Z);
    b.sheet(&back, &Region::polygon(section(0.985)), 0.0, rim(0.0, 0.0));
    if b.detail > 0.35 {
        b.set(Mat::Satin, 0x3a3b3c);
        for i in 0..18 {
            let s = 4.70 + 0.073 * i as f32;
            b.mirrored(|b| {
                b.block(
                    v3(-s - 0.030, 0.52, z + 0.445),
                    v3(-s, 0.05, z + 0.462),
                    0.0,
                );
            });
        }
        // Lifting eyes and bolts along the hood.
        b.set(Mat::Matte, 0x55565a);
        for s in [2.5, 3.1, 3.7, 4.3] {
            b.mirrored(|b| {
                b.block(
                    v3(-s - 0.03, 0.88, z + 0.04),
                    v3(-s + 0.03, 0.915, z + 0.10),
                    0.004,
                );
            });
        }
    }
    // Brake resistors in a slatted box on feet.
    b.set(Mat::Alloy, 0xa7a9a8);
    b.block(v3(-8.30, -0.86, z + 0.10), v3(-6.43, 0.86, z + 0.46), 0.01);
    if b.detail > 0.35 {
        b.set(Mat::Matte, 0x4a4c4d);
        for k in 0..7 {
            let s = z + 0.15 + 0.042 * k as f32;
            b.mirrored(|b| {
                b.block(v3(-8.24, 0.855, s), v3(-6.49, 0.866, s + 0.018), 0.0);
            });
        }
        b.set(Mat::Matte, 0x3a3a3a);
        for s in [6.6, 7.36, 8.12] {
            for y in [-0.7, 0.7] {
                b.cylinder(v3(-s, y, z - 0.01), v3(-s, y, z + 0.11), 0.035, 10);
            }
        }
        // Conduit from the pantograph past the resistors.
        b.set(Mat::Satin, 0xc5c6c4);
        b.block(v3(-11.2, 0.92, z + 0.02), v3(-6.2, 1.0, z + 0.06), 0.006);
        b.set(Mat::Satin, 0xd8d6cc);
        b.block(v3(-9.6, -0.45, z + 0.03), v3(-8.95, 0.10, z + 0.24), 0.02);
    }
}

fn underframe(b: &mut Builder) {
    b.set(Mat::Matte, 0x151413);
    // Floor pan above the trucks, and boxes between them.
    let mut from = 1.62;
    for [a, c] in DOORS.into_iter().chain([[12.1; 2]]) {
        b.block(v3(-a - 0.1, -1.29, 0.78), v3(-from, 1.29, 0.93), 0.0);
        from = c - 0.1;
    }
    b.block(v3(-8.38, -1.27, 0.44), v3(-6.25, 1.27, 0.80), 0.0);
    for [a, c] in DOORS {
        // The step wells leave only the aisle.
        b.block(v3(-c, -0.48, 0.78), v3(-a, 0.48, 0.93), 0.0);
        b.block(v3(-c, -1.29, 0.27), v3(-a, 1.29, 0.32), 0.0);
    }
}

fn lamps(m: &mut VehicleModel, end: End, h: &Hull, kind: Type) {
    let mask = h.mask();
    let oval = |b: &mut Builder, y: f32, z: f32| {
        let c = v2(y, z);
        let half = v2(0.088, 0.031);
        let segs = b.segs(6, 1);
        b.sheet(
            &mask,
            &Region::rounded(c - half, c + half, 0.030, segs),
            0.017,
            rim(0.006, 0.014),
        );
    };
    let upper = |b: &mut Builder, y: f32| {
        let c = v2(y, 3.10);
        let half = v2(0.026, 0.054);
        b.sheet(
            &mask,
            &Region::rounded(c - half, c + half, 0.01, 2),
            0.035,
            rim(0.008, 0.03),
        );
    };
    // Bezels.
    end.part(m, "trim.lamps", Level::Near, Affine3A::IDENTITY, |b| {
        let segs = b.segs(5, 1);
        for side in [-1.0f32, 1.0] {
            let c = v2(side * 0.785, 1.185);
            let half = v2(0.135, 0.098);
            let plate = |b: &mut Builder, half: Vec2, r: f32, lift: f32, bevel: f32| {
                b.sheet(
                    &mask,
                    &Region::rounded(c - half, c + half, r, segs),
                    lift,
                    rim(bevel, lift + 0.004),
                );
            };
            match kind {
                Type::Sd160 => {
                    b.set(Mat::Steel, 0xd4d2cc);
                    plate(b, half, 0.035, 0.016, 0.008);
                    b.set(Mat::Matte, 0x1a1a1b);
                    plate(b, half - Vec2::splat(0.018), 0.025, 0.0165, 0.0);
                }
                Type::Sd100 => {
                    // One gray frame holds all three lamps.
                    b.set(Mat::Steel, 0xb5b1a8);
                    let k = v2(side * 0.70, 1.185);
                    let half = v2(0.235, 0.098);
                    b.sheet(
                        &mask,
                        &Region::rounded(k - half, k + half, 0.02, segs),
                        0.012,
                        rim(0.004, 0.014),
                    );
                }
            }
            b.set(Mat::Alloy, 0xb9bbbb);
            let inner = v2(0.108, 0.072);
            b.sheet(
                &mask,
                &Region::rounded(c - inner, c + inner, 0.02, segs),
                0.0172,
                rim(0.0, 0.0),
            );
            for z in [1.225, 1.137] {
                b.set(
                    Mat::Satin,
                    if kind == Type::Sd160 {
                        0x9a9a98
                    } else {
                        0x2a2a2a
                    },
                );
                let q = v2(side * 0.565, z);
                let half = v2(0.100, 0.041);
                b.sheet(
                    &mask,
                    &Region::rounded(q - half, q + half, 0.040, segs),
                    0.013,
                    rim(0.003, 0.014),
                );
            }
            b.set(Mat::Lens, 0xffffff);
            b.sheet(
                &mask,
                &Region::rounded(c - inner, c + inner, 0.02, segs),
                0.026,
                rim(0.004, 0.008),
            );
            b.set(Mat::Satin, 0x35352f);
            let k = v2(side * 0.80, 3.10);
            let half = v2(0.075, 0.068);
            b.sheet(
                &mask,
                &Region::rounded(k - half, k + half, 0.008, 2),
                0.006,
                rim(0.002, 0.01),
            );
        }
        // Camera box beside the left lamps.
        b.within(
            aim(mask.above(v2(0.79, 3.19), 0.05), mask.normal(v2(0.79, 3.1))),
            |b| {
                b.set(Mat::Satin, 0x4b463c);
                b.block(v3(-0.06, -0.06, -0.03), v3(0.05, 0.06, 0.035), 0.012);
            },
        );
    });
    // One rectangular lamp on each side has both beams.
    let spot = |b: &mut Builder, half: Vec2, lift: f32| {
        for side in [-1.0f32, 1.0] {
            let q = v2(side * 0.785, 1.185);
            let segs = b.segs(5, 1);
            b.sheet(
                &mask,
                &Region::rounded(q - half, q + half, 0.03, segs),
                lift,
                rim(0.0, 0.0),
            );
        }
    };
    let low = end.lamp(m, "lamp.low_beam", Mat::LampHeadlight, 0xb4b6b6, |b| {
        spot(b, v2(0.088, 0.054), 0.0185)
    });
    let high = end.lamp(m, "lamp.high_beam", Mat::LampHeadlight, 0xc6c8c6, |b| {
        spot(b, v2(0.045, 0.034), 0.0195);
        // Behind the glass of the round lamp on the roof.
        b.within(shift(-0.93, 0.0, h.top() + 0.215), |b| {
            b.lathe(
                Vec3::ZERO,
                Vec3::X,
                &[(0.05, 0.0), (0.03, 0.02), (0.0, 0.024)],
                14,
            );
        });
    });
    if end.lead {
        for side in [-1.0f32, 1.0] {
            m.beams.push(headlight(
                low,
                "lamp.low_beam",
                v3(-0.60, side * 0.785, 1.185),
                -0.04,
                side * 0.02,
                22_000.0,
            ));
        }
        m.beams.push(headlight(
            high,
            "lamp.high_beam",
            v3(-0.80, 0.0, h.top() + 0.215),
            -0.035,
            0.0,
            70_000.0,
        ));
    }
    for (name, side) in [("lamp.turn_left", 1.0f32), ("lamp.turn_right", -1.0)] {
        end.lamp(m, name, Mat::LampAmber, AMBER, |b| {
            oval(b, side * 0.565, 1.225);
            upper(b, side * 0.766);
            // Upright lamp between the first door and the first window.
            let p = h.wall(side < 0.0);
            marker(
                b,
                &p,
                v2(3.47, 2.20),
                v2(0.045, 0.16),
                Mat::LampAmber,
                AMBER,
            );
        });
    }
    end.lamp(m, "lamp.end", Mat::LampRed, RED, |b| {
        for side in [-1.0f32, 1.0] {
            oval(b, side * 0.565, 1.137);
        }
    });
    end.lamp(m, "lamp.end.upper", Mat::LampRed, RED, |b| {
        for side in [-1.0f32, 1.0] {
            upper(b, side * 0.834);
        }
    });
}

fn front(m: &mut VehicleModel, end: End, shell: &Shell, kind: Type) {
    let h = &shell.hull;
    let mask = h.mask();
    lamps(m, end, h, kind);
    end.part(
        m,
        "roof.lamp",
        Level::Mid,
        shift(-0.93, 0.0, h.top() - 0.005),
        roof_lamp,
    );
    // Destination sign, and the train number in the corner of the windshield.
    let show = |m: &mut VehicleModel, name: &str, at: Affine3A, size: Vec2, dots: [u32; 2]| {
        let node = end.node(m, name, at);
        screen_mesh(m, end.detail, node, &end.name(name), size, dots, true);
    };
    let q = v2(0.0, (SIGN[0].y + SIGN[1].y) * 0.5 - 0.005);
    show(
        m,
        "sign.front",
        aim(mask.above(q, -0.055), mask.normal(v2(0.0, 3.05))),
        v2(1.24, 0.177),
        [112, 16],
    );
    let q = v2(-0.55, GLASS[0].y + 0.145);
    show(
        m,
        "sign.train",
        aim(mask.above(q, -0.05), mask.normal(q)),
        v2(0.25, 0.115),
        [40, 12],
    );
    // One side sign in each half, in the window beside the joint.
    let wall = h.wall(true);
    let q = v2(10.91, 2.735);
    show(
        m,
        "sign.side",
        aim(wall.above(q, -0.045), wall.normal(q)),
        v2(1.10, 0.183),
        [96, 16],
    );
}

fn doors(m: &mut VehicleModel, end: End, shell: &Shell, spec: &VehicleSpec, kind: Type) {
    let h = &shell.hull;
    let height = DOOR_Z[1] - DOOR_Z[0];
    for (k, [s0, s1]) in DOORS.into_iter().enumerate() {
        for right in [true, false] {
            // The rear half's doors run the other way, on the other side.
            let (index, side) = if end.lead {
                (k * 2, right)
            } else {
                ((3 - k) * 2, !right)
            };
            let index = index + usize::from(!side);
            debug_assert_eq!(spec.doors[index].right_side, side);
            let mid = (s0 + s1) * 0.5;
            let y = h.wall(right).at(v2(mid.max(1.95), 1.5)).y;
            let turn = if right { 0.0 } else { PI };
            for (name, flip) in [("a", -1.0f32), ("b", 1.0)] {
                let hinge = mid + flip * (s1 - s0) * 0.5;
                let along = if right { flip } else { -flip };
                let width = (s1 - s0) * 0.5 - 0.004;
                let node = m.node(
                    &format!("door.{index}.{name}"),
                    Some(end.root),
                    shift(-hinge, y - y.signum() * 0.022, DOOR_Z[0]) * turn_z(turn),
                );
                let chart = if right { Chart::Right } else { Chart::Left };
                let at = h.livery(chart, v2(hinge, DOOR_Z[0]));
                if kind == Type::Sd100 {
                    fold_leaf(m, end, node, index, width, height, along, at);
                    continue;
                }
                let key = |at: f32, x: f32, out: f32| Key {
                    at,
                    shift: v3(x * along, -out, 0.0),
                    turn: Quat::IDENTITY,
                };
                m.drive(
                    node,
                    Input::Door(index),
                    Path::Keys(vec![
                        key(0.0, 0.0, 0.0),
                        key(0.2, -0.01, 0.075),
                        key(1.0, -width * 0.9, 0.075),
                    ]),
                );
                for &level in end.detail.levels() {
                    m.mesh(node, level, |b| plug_leaf(b, width, height, along, at));
                }
            }
        }
    }
}

/// Door leaf of an SD-100: a panel on the jamb, and another hinged to the
/// first, which fold out together.
#[allow(clippy::too_many_arguments)]
fn fold_leaf(
    m: &mut VehicleModel,
    end: End,
    jamb: usize,
    door: usize,
    width: f32,
    height: f32,
    along: f32,
    at: (Chart, Vec2),
) {
    const OPEN: f32 = 1.48;
    let half = width * 0.5;
    let turn = |gain: f32| Path::Turn {
        axis: Vec3::Z,
        gain: gain * along,
    };
    m.drive(jamb, Input::Door(door), turn(-OPEN));
    let name = format!("{}.fold", m.nodes[jamb].name);
    let fold = m.node(&name, Some(jamb), shift(half * along, 0.0, 0.0));
    m.drive(fold, Input::Door(door), turn(2.0 * OPEN));
    // Layout position of the second panel, which runs with the hull's s.
    let on = if at.0 == Chart::Right { -1.0 } else { 1.0 };
    let next = (at.0, at.1 + v2(on * along * half, 0.0));
    for &level in end.detail.levels() {
        m.mesh(jamb, level, |b| {
            fold_panel(b, half, height, along, at, true)
        });
        m.mesh(fold, level, |b| {
            fold_panel(b, half, height, along, next, false)
        });
    }
}

/// Paint in place of `mat`, except up close, so that a door leaf takes one
/// draw besides the glass.
fn paint(b: &Builder, mat: Mat) -> Mat {
    if b.detail > 0.6 { mat } else { Mat::Paint }
}

/// Panel of a folding leaf, in x from its hinge toward `along`, facing -y.
/// The fold is at the far edge of the `first` panel, and at the near edge of
/// the other.
fn fold_panel(
    b: &mut Builder,
    width: f32,
    height: f32,
    along: f32,
    at: (Chart, Vec2),
    first: bool,
) {
    const STRIP: f32 = 0.036;
    let f = Charted {
        patch: Flat::new(Vec3::ZERO, Vec3::X, Vec3::Z),
        chart: at.0,
        origin: at.1,
        along: if at.0 == Chart::Right { -1.0 } else { 1.0 },
    };
    let back = Flat::new(Vec3::ZERO, Vec3::NEG_X, Vec3::Z);
    // Distances from the fold.
    let x = |d: f32| (if first { width - d } else { d }) * along;
    let segs = b.segs(6, 1);
    let shape = |d: [f32; 2], z: [f32; 2], r: f32, k: f32| {
        let (p, q) = (x(d[0]) * k, x(d[1]) * k);
        let (lo, hi) = (v2(p.min(q), z[0]), v2(p.max(q), z[1]));
        // Only the corners away from the fold are round.
        let round = if q < p {
            [r, 0.0, 0.0, r]
        } else {
            [0.0, r, r, 0.0]
        };
        Region::polygon(rounded_rect(lo, hi, round, segs))
    };
    let glass = |k: f32| shape([0.01, 0.215], [1.06, height - 0.10], 0.085, k);
    let outer = |k: f32| shape([0.01, width - 0.004], [0.004, height - 0.004], 0.0, k);
    if b.detail < 0.35 {
        b.set(Mat::Paint, 0xffffff);
        b.sheet(&f, &outer(1.0), 0.020, rim(0.0, 0.0));
        b.set(paint(b, Mat::Satin), 0x181b1e);
        b.sheet(&f, &glass(1.0), 0.024, rim(0.0, 0.0));
        return;
    }
    b.set(Mat::Paint, 0xffffff);
    b.sheet(&f, &outer(1.0).minus(&glass(1.0)), 0.020, rim(0.0, 0.020));
    b.set(paint(b, Mat::Satin), 0xe9e9e4);
    b.sheet(
        &back,
        &outer(-1.0).minus(&glass(-1.0)),
        0.016,
        rim(0.0, 0.016),
    );
    b.set(paint(b, Mat::Rubber), RUBBER);
    if b.detail > 0.35 {
        for (p, k, lift) in [(&f as &dyn Patch, 1.0, 0.020), (&back, -1.0, 0.016)] {
            b.sheet(
                p,
                &glass(k).minus(&shape([0.0, 0.198], [1.077, height - 0.117], 0.07, k)),
                lift + 0.003,
                rim(0.002, 0.012),
            );
        }
    }
    let span = |b: &mut Builder, d: [f32; 2], y: [f32; 2]| {
        let (p, q) = (x(d[0]), x(d[1]));
        b.block(v3(p.min(q), y[0], 0.0), v3(p.max(q), y[1], height), 0.006);
    };
    // Rubber over the hinge, and along the edge where the leaves meet.
    span(b, [0.0, STRIP], [-0.034, 0.014]);
    if !first {
        span(b, [width - 0.016, width + 0.003], [-0.024, 0.018]);
    }
    b.set(Mat::Glass, 0xffffff);
    b.sheet(&f, &glass(1.0), 0.004, rim(0.0, 0.0));
}

/// Door leaf of an SD-160, in x from the hinge toward `along`, facing -y.
/// `at` is the livery layout position of the hinge.
fn plug_leaf(b: &mut Builder, width: f32, height: f32, along: f32, at: (Chart, Vec2)) {
    let f = Charted {
        patch: Flat::new(Vec3::ZERO, Vec3::X, Vec3::Z),
        chart: at.0,
        origin: at.1,
        // Leaves face outward, with x to the right as seen from outside.
        along: if at.0 == Chart::Right { -1.0 } else { 1.0 },
    };
    let back = Flat::new(Vec3::ZERO, Vec3::NEG_X, Vec3::Z);
    let rect = |x: [f32; 2], z: [f32; 2], r: f32, segs: u32, k: f32| {
        let (a, c) = (x[0] * along * k, x[1] * along * k);
        Region::rounded(v2(a.min(c), z[0]), v2(a.max(c), z[1]), r, segs)
    };
    let segs = b.segs(6, 1);
    // From 0.15 to 0.60 m of the leaf's width.
    let glass = |k: f32| rect([0.153, 0.599], [1.26, height - 0.112], 0.11, segs, k);
    let outer = |k: f32| rect([0.002, width - 0.014], [0.0, height], 0.004, 1, k);
    if b.detail < 0.35 {
        b.set(Mat::Paint, 0xffffff);
        b.sheet(&f, &outer(1.0), 0.022, rim(0.0, 0.0));
        b.set(paint(b, Mat::Satin), 0x181b1e);
        b.sheet(&f, &glass(1.0), 0.026, rim(0.0, 0.0));
        return;
    }
    let bevel = if b.detail > 0.6 { 0.003 } else { 0.0 };
    b.set(Mat::Paint, 0xffffff);
    b.sheet(&f, &outer(1.0).minus(&glass(1.0)), 0.022, rim(bevel, 0.022));
    b.set(paint(b, Mat::Satin), 0xe9e9e4);
    b.sheet(
        &back,
        &outer(-1.0).minus(&glass(-1.0)),
        0.018,
        rim(bevel, 0.018),
    );
    b.set(paint(b, Mat::Rubber), RUBBER);
    if b.detail > 0.35 {
        for (p, k, lift) in [(&f as &dyn Patch, 1.0, 0.022), (&back, -1.0, 0.018)] {
            let hole: Vec<Vec2> = glass(k).shapes[0][0].iter().rev().copied().collect();
            b.bead(
                p,
                &hole,
                true,
                &[
                    v2(-0.014, lift),
                    v2(-0.010, lift + 0.005),
                    v2(0.020, lift + 0.004),
                    v2(0.026, 0.004),
                ],
            );
        }
        // Push button on each leaf.
        let x = (width - 0.10) * along;
        b.set(Mat::Satin, 0x2c2d2f);
        b.lathe(
            v3(x, -0.021, 1.14),
            Vec3::NEG_Y,
            &[(0.036, 0.0), (0.034, 0.008), (0.026, 0.012), (0.0, 0.010)],
            20,
        );
    }
    // Seal where the leaves meet, and along the bottom.
    b.set(Mat::Rubber, RUBBER);
    let (a, c) = ((width - 0.016) * along, (width + 0.003) * along);
    b.block(v3(a.min(c), -0.026, 0.0), v3(a.max(c), 0.02, height), 0.005);
    b.set(Mat::Glass, 0xffffff);
    b.sheet(&f, &glass(1.0), 0.006, rim(0.0, 0.0));
}

/// Mirror heads of the SD-160 are black and rounded, with a large glass above
/// a small one; those of the SD-100 are white boxes.
fn mirrors(m: &mut VehicleModel, end: End, shell: &Shell, kind: Type) {
    let h = &shell.hull;
    for (name, side) in [("right", -1.0f32), ("left", 1.0)] {
        let wall = h.wall(side < 0.0);
        let root = wall.at(v2(1.02, 3.10));
        let hung = v3(-0.78, side * 1.40, 2.80);
        end.part(
            m,
            &format!("mirror.{name}.arm"),
            Level::Mid,
            Affine3A::IDENTITY,
            |b| {
                let color = if kind == Type::Sd160 {
                    0x17181a
                } else {
                    0xe8e8e4
                };
                b.set(Mat::Satin, color);
                b.cylinder(
                    root - v3(0.0, 0.0, 0.07),
                    root + v3(0.0, 0.0, 0.05),
                    0.032,
                    14,
                );
                b.tube(
                    &fillet(
                        &[
                            root - v3(0.0, side * 0.02, 0.0),
                            root + v3(0.05, side * 0.10, 0.02),
                            hung + v3(0.02, 0.0, 0.18),
                            hung - v3(0.0, 0.0, 0.08),
                        ],
                        0.09,
                        5,
                    ),
                    0.013,
                    10,
                );
            },
        );
        // Turns the glass toward the operator's seat.
        let yaw = if side > 0.0 { 0.10 } else { -0.42 };
        let head = end.part(
            m,
            &format!("mirror.{name}"),
            Level::Mid,
            shift(hung.x, hung.y, hung.z - 0.22) * turn_z(yaw),
            |b| {
                match kind {
                    Type::Sd160 => b.set(Mat::Satin, 0x17181a),
                    Type::Sd100 => b.set(Mat::Gloss, 0xe8e8e4),
                };
                let (w, z, d) = match kind {
                    Type::Sd160 => (0.098, 0.145, 0.085),
                    Type::Sd100 => (0.085, 0.130, 0.060),
                };
                b.block(
                    v3(0.0, -w, -z),
                    v3(d, w, z),
                    if kind == Type::Sd160 { 0.045 } else { 0.02 },
                );
                b.set(Mat::Matte, 0x101010);
                if b.detail < 1.0 {
                    b.block(
                        v3(-0.003, -w * 0.86, -z * 0.9),
                        v3(0.0, w * 0.86, z * 0.9),
                        0.0,
                    );
                }
            },
        );
        if end.detail != Detail::Player {
            continue;
        }
        for (part, z, size, curvature) in [
            ("flat", 0.040, v2(0.170, 0.170), 0.0),
            ("convex", -0.094, v2(0.170, 0.076), 1.0),
        ] {
            let node = m.node(
                &format!("mirror.{name}.{part}"),
                Some(head),
                Affine3A::from_rotation_translation(Quat::from_rotation_z(PI), v3(-0.004, 0.0, z)),
            );
            m.mesh(node, Level::Cab, |b| {
                b.within(Affine3A::from_rotation_z(PI), |b| mirror_glass(b, size));
            });
            m.mirrors.push(Mirror {
                name: format!("{name}.{part}"),
                node,
                size,
                curvature,
            });
        }
    }
}

fn wipers(m: &mut VehicleModel, end: End) {
    let mask = hull();
    let mask = mask.mask();
    // One blade parks upright on the curb side, and one lies along the
    // bottom of the glass.
    for (name, y, sweep) in [("right", -0.70, [1.52, 2.75]), ("left", 0.66, [0.42, 1.60])] {
        let at = v2(y, GLASS[0].y - 0.055);
        let n = mask.normal(v2(y * 0.8, 2.3));
        let turn = if end.lead {
            Affine3A::IDENTITY
        } else {
            Affine3A::from_rotation_x(std::f32::consts::FRAC_PI_2 - sweep[0])
        };
        let (reach, blade) = (0.60, 0.74);
        let node = end.part(
            m,
            &format!("wiper.{name}"),
            Level::Near,
            aim(mask.at(at) + n * 0.012, n) * turn,
            |b| wiper(b, reach, blade),
        );
        if end.lead {
            m.wipers.push(WiperSpec {
                node,
                pivot: v2(GLASS[1].x - at.x, at.y - GLASS[0].y),
                blade: [reach - blade * 0.5, reach + blade * 0.5],
                sweep,
            });
        }
    }
    if end.lead {
        m.windshield = GLASS[1] - GLASS[0];
    }
}

/// Bellows between the halves, under a white cover at the sides.
fn joint(m: &mut VehicleModel, detail: Detail, body: usize) {
    const RINGS: usize = 7;
    let (a, z) = (JOINT - 0.235, [0.44, 3.285]);
    for i in 0..RINGS {
        let t = (i as f32 + 0.5) / RINGS as f32;
        let node = m.node(&format!("bellows.{i}"), Some(body), shift(-JOINT, 0.0, 0.0));
        m.drive(
            node,
            Input::Articulation,
            Path::Turn {
                axis: Vec3::Z,
                gain: t,
            },
        );
        for &level in detail.levels() {
            if level == Level::Far && i != RINGS / 2 {
                continue;
            }
            m.mesh(node, level, |b| {
                let s = if b.detail < 0.2 {
                    0.0
                } else {
                    a + 0.47 * t - JOINT
                };
                let deep = if b.detail < 0.2 { 0.24 } else { 0.034 };
                let half = 1.255;
                b.set(Mat::Rubber, 0x232426);
                // Outer fold, inner fold, and the two faces between.
                let ring = |h: f32, z0: f32, z1: f32, x: f32| -> Vec<Vec3> {
                    [(-h, z0), (-h, z1), (h, z1), (h, z0), (-h, z0)]
                        .iter()
                        .map(|&(y, z)| v3(-x, y, z))
                        .collect()
                };
                let outer = ring(half, z[0], z[1] - 0.03, s);
                for (k, x) in [(1.0f32, s - deep), (-1.0, s + deep)] {
                    let inner = ring(half - 0.05, z[0] + 0.03, z[1] - 0.08, x);
                    for i in 0..4 {
                        let q = [outer[i], outer[i + 1], inner[i + 1], inner[i]];
                        if k > 0.0 {
                            b.quad([q[3], q[2], q[1], q[0]]);
                        } else {
                            b.quad(q);
                        }
                    }
                }
            });
        }
    }
    // Stainless-edged cover on each side.
    let cover = m.node("joint.cover", Some(body), shift(-JOINT, 0.0, 0.0));
    m.drive(
        cover,
        Input::Articulation,
        Path::Turn {
            axis: Vec3::Z,
            gain: 0.5,
        },
    );
    for &level in detail.levels() {
        m.mesh(cover, level, |b| {
            b.mirrored(|b| {
                b.set(Mat::Gloss, 0xf1f1ee);
                b.block(v3(-0.175, 1.268, 0.44), v3(0.175, 1.295, 3.20), 0.008);
            });
        });
    }
}
