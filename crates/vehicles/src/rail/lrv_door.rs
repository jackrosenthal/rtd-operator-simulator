//! Wall between the cab and the passengers of the light rail cars, and the
//! door in the wall.
//!
//! Both sides follow photos of an SD-160 with the door open and shut.  The
//! lever on the cab's side is a guess.  Cabs of the SD-100 borrow the door.

use glam::{Affine3A, Vec2, Vec3};

use super::art::sign;
use super::lrv::FLOOR;
use super::lrv_cabin::{BULKHEAD, CEILING, INNER, LAMINATE};
use super::{End, plain};
use crate::build::{Builder, fillet, rim};
use crate::bus::Detail;
use crate::interior::{STAINLESS, pole};
use crate::model::{Control, ControlKind, Level, Motion, VehicleModel};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::Flat;
use crate::region::Region;

const HALF: f32 = 0.335;
const TOP: f32 = 2.862;
const GAP: f32 = 0.007;
/// The door turns about this line, on the operator's side.
const HINGE: Vec3 = Vec3::new(-BULKHEAD - 0.012, HALF + 0.003, 0.0);
/// Faces of the door toward the riders and toward the cab, from the hinge.
const OUT: f32 = 0.010;
const IN: f32 = 0.044;
/// Outer edge of the window's frame.
const FRAME: [Vec2; 2] = [Vec2::new(-0.24, 1.735), Vec2::new(0.24, 2.695)];
const RAIL: f32 = 2.245;
const TRIM: u32 = 0xb9bbba;

/// Turns the wood grain of what `f` adds from level to upright.
pub fn upright(b: &mut Builder, f: impl FnOnce(&mut Builder)) {
    let start = b.mesh.uvs.len();
    f(b);
    for uv in &mut b.mesh.uvs[start..] {
        *uv = v2(uv.y, -uv.x);
    }
}

pub fn build(m: &mut VehicleModel, end: End) {
    let hinge = Affine3A::from_translation(HINGE);
    let node = end.part(m, "cab_door", Level::Mid, hinge, |b| {
        b.sky = 70;
        plain(b);
        leaf(b);
    });
    if end.lead && end.detail == Detail::Player {
        m.controls.push(Control {
            name: "cab_door".into(),
            label: "Cab door".into(),
            node,
            center: v3(IN, -HALF, 2.1),
            half: v3(0.03, HALF - 0.02, 0.65),
            kind: ControlKind::Switch { positions: 2 },
            motion: Motion::Turn {
                axis: Vec3::Z,
                from: 0.0,
                to: -2.0,
            },
        });
    }
}

fn panes() -> Region {
    let (lo, hi) = (FRAME[0] + Vec2::splat(0.034), FRAME[1] - Vec2::splat(0.034));
    Region::rect(lo, v2(hi.x, RAIL - 0.018)).union(&Region::rect(v2(lo.x, RAIL + 0.018), hi))
}

fn leaf(b: &mut Builder) {
    // Layouts run to the right as seen from each side.
    let out = Flat::new(v3(OUT, -HALF, 0.0), Vec3::NEG_Y, Vec3::Z);
    let cab = Flat::new(v3(IN, -HALF, 0.0), Vec3::Y, Vec3::Z);
    let grow = Vec2::splat(0.012);
    let (lo, hi) = (v2(-HALF, FLOOR + 0.012), v2(HALF, TOP));
    let whole = Region::rect(lo, hi);
    let inner = Region::rect(lo + grow, hi - grow);
    let panes = panes();
    let frame = Region::rect(FRAME[0], FRAME[1]);
    for (f, mat, color) in [(&out, Mat::Satin, LAMINATE), (&cab, Mat::Panel, 0xffffff)] {
        b.set(mat, color);
        upright(b, |b| b.sheet(f, &inner.minus(&frame), 0.0, rim(0.0, 0.0)));
        b.set(Mat::Alloy, TRIM);
        b.sheet(f, &whole.minus(&inner), 0.001, rim(0.0, 0.018));
        b.sheet(f, &frame.minus(&panes), 0.009, rim(0.002, 0.026));
    }
    b.set(Mat::Glass, 0xffffff);
    b.sheet(&out, &panes, -0.017, rim(0.0, 0.0));
    if b.detail < 0.35 {
        return;
    }
    vent(b, &out, 0.06);
    vent(b, &cab, -0.06);
    // Barrels of the hinges.
    b.set(Mat::Steel, STAINLESS);
    for z in [FLOOR + 0.18, FLOOR + 0.98, TOP - 0.24] {
        b.cylinder(v3(0.0, 0.0, z), v3(0.0, 0.0, z + 0.10), 0.0075, 10);
        b.block(
            v3(OUT - 0.003, -0.036, z),
            v3(OUT + 0.001, -0.004, z + 0.10),
            0.001,
        );
    }
    // Lock toward the riders, and a lever in the cab.
    let y = -HALF - 0.300;
    let z = FLOOR + 1.02;
    for (x, n) in [(OUT, Vec3::NEG_X), (IN, Vec3::X)] {
        b.set(Mat::Steel, STAINLESS);
        let (a, c) = (x, x + n.x * 0.003);
        b.block(
            v3(a.min(c), y - 0.019, z - 0.085),
            v3(a.max(c), y + 0.019, z + 0.085),
            0.001,
        );
        b.set(Mat::Chrome, 0xc8c8c4);
        b.lathe(
            v3(c, y, z + 0.045),
            n,
            &[(0.013, 0.0), (0.012, 0.007), (0.0, 0.008)],
            18,
        );
    }
    b.tube(
        &fillet(
            &[
                v3(IN, y, z - 0.03),
                v3(IN + 0.042, y, z - 0.03),
                v3(IN + 0.042, y + 0.105, z - 0.03),
            ],
            0.014,
            4,
        ),
        0.0085,
        12,
    );
    b.set(Mat::Matte, 0x0d0d0e);
    let slot = v2(0.0012, 0.006);
    let key = Flat::new(v3(OUT - 0.0112, y, z + 0.045), Vec3::NEG_Y, Vec3::Z);
    b.sheet(&key, &Region::rect(-slot, slot), 0.0004, rim(0.0, 0.0));
    let n = Vec3::NEG_X;
    sign(b, "cab_door", v3(OUT, -HALF, 2.775), n, 0.9);
    // Small plate below the window.
    b.set(Mat::Satin, 0x1b1c1e);
    b.sheet(
        &out,
        &Region::rect(v2(0.155, 1.688), v2(0.225, 1.714)),
        0.001,
        rim(0.0, 0.001),
    );
    // Gasket, and the latches of the sash.
    b.set(Mat::Rubber, 0x161617);
    let seal = |r: f32| {
        let k = Vec2::splat(r);
        let (lo, hi) = (FRAME[0] + k, FRAME[1] - k);
        Region::rect(lo, v2(hi.x, RAIL - r + 0.016))
            .union(&Region::rect(v2(lo.x, RAIL + r - 0.016), hi))
    };
    for f in [&out, &cab] {
        b.sheet(f, &seal(0.034).minus(&seal(0.040)), 0.004, rim(0.0, 0.020));
    }
    for side in [-1.0f32, 1.0] {
        let at = v3(IN + 0.009, -HALF + side * 0.219, 2.50);
        b.set(Mat::Satin, 0x9c9c98);
        b.block(
            at + v3(0.0, -0.013, -0.045),
            at + v3(0.010, 0.013, 0.045),
            0.003,
        );
        for z in [-0.018, 0.018] {
            b.tube(
                &[
                    at + v3(0.006, 0.0, z),
                    at + v3(0.012, side * -0.045, z * 1.7),
                ],
                0.0045,
                8,
            );
        }
    }
    // Roller shade over the window.
    let (z, x) = (2.800, IN + 0.026);
    b.set(Mat::Matte, 0x5f6163);
    b.cylinder(v3(x, -HALF - 0.275, z), v3(x, -HALF + 0.275, z), 0.022, 18);
    b.set(Mat::Matte, 0x1b1c1e);
    b.cylinder(
        v3(x + 0.004, -HALF - 0.270, z - 0.034),
        v3(x + 0.004, -HALF + 0.270, z - 0.034),
        0.008,
        10,
    );
    for y in [-HALF - 0.287, -HALF + 0.275] {
        b.block(
            v3(IN, y, z - 0.044),
            v3(x + 0.014, y + 0.012, z + 0.022),
            0.002,
        );
    }
    if b.detail > 0.6 {
        for y in [-0.027f32, 0.027 - 2.0 * HALF] {
            for z in [FLOOR + 0.10, FLOOR + 0.62, FLOOR + 1.34, TOP - 0.10] {
                screw(b, v3(IN, y, z), Vec3::X);
            }
        }
    }
}

/// Framed louvers low in the door, `x` from the middle.
fn vent(b: &mut Builder, f: &Flat, x: f32) {
    let c = v2(x, FLOOR + 0.225);
    let h = v2(0.175, 0.075);
    let outer = Region::rect(c - h, c + h);
    let hole = Region::rect(c - h + Vec2::splat(0.014), c + h - Vec2::splat(0.014));
    b.set(Mat::Matte, 0x1a1a1a);
    b.sheet(f, &hole, 0.0005, rim(0.0, 0.0));
    b.set(Mat::Alloy, TRIM);
    b.sheet(f, &outer.minus(&hole), 0.006, rim(0.001, 0.006));
    for i in 0..7 {
        let z = c.y - h.y + 0.022 + 0.0168 * i as f32;
        let slat = Region::rect(v2(c.x - h.x + 0.012, z), v2(c.x + h.x - 0.012, z + 0.0095));
        b.sheet(f, &slat, 0.0045, rim(0.0, 0.004));
    }
}

/// The wall around the door.
pub fn wall(b: &mut Builder) {
    let out = Flat::new(v3(-BULKHEAD, 0.0, 0.0), Vec3::NEG_Y, Vec3::Z);
    let cab = Flat::new(v3(-BULKHEAD + 0.03, 0.0, 0.0), Vec3::Y, Vec3::Z);
    // The ceiling rises toward the middle.
    let ceiling = CEILING + 0.03;
    let whole = Region::rect(v2(-INNER, FLOOR), v2(INNER, ceiling));
    let (w, top) = (HALF + GAP, TOP + GAP);
    let opening = Region::rect(v2(-w, FLOOR - 0.01), v2(w, top));
    b.set(Mat::Satin, LAMINATE);
    b.sheet(&out, &whole.minus(&opening), 0.0, rim(0.0, 0.0));
    let wood = Region::rect(v2(-INNER, FLOOR), v2(INNER, top));
    b.set(Mat::Panel, 0xffffff);
    upright(b, |b| {
        b.sheet(&cab, &wood.minus(&opening), 0.0, rim(0.0, 0.0));
    });
    b.set(Mat::Satin, 0xbdb8ab);
    let above = Region::rect(v2(-INNER, top), v2(INNER, ceiling));
    b.sheet(&cab, &above, 0.0, rim(0.0, 0.0));
    // Trim around the opening, which also lines the jambs.
    b.set(Mat::Alloy, TRIM);
    for f in [&out, &cab] {
        let edge = Region::rect(v2(-w - 0.024, FLOOR), v2(w + 0.024, top + 0.024));
        b.sheet(f, &edge.minus(&opening), 0.003, rim(0.0, 0.018));
    }
    // Stops on the cab's side, which close the gaps around the door.
    let x = [-BULKHEAD + 0.033, -BULKHEAD + 0.041];
    let (near, far) = (HALF - 0.010, w + 0.012);
    for (lo, hi) in [
        (v2(-far, FLOOR), v2(-near, top + 0.012)),
        (v2(near, FLOOR), v2(far, top + 0.012)),
        (v2(-far, TOP - 0.010), v2(far, top + 0.012)),
    ] {
        b.block(v3(x[0], lo.x, lo.y), v3(x[1], hi.x, hi.y), 0.001);
    }
    b.block(
        v3(-BULKHEAD - 0.004, -w, FLOOR),
        v3(-BULKHEAD + 0.034, w, FLOOR + 0.006),
        0.001,
    );
    if b.detail < 0.35 {
        return;
    }
    let x = -BULKHEAD;
    b.set(Mat::Steel, STAINLESS);
    for z in [FLOOR + 0.18, FLOOR + 0.98, TOP - 0.24] {
        b.block(
            v3(x - 0.007, HINGE.y + 0.004, z),
            v3(x - 0.003, HINGE.y + 0.036, z + 0.10),
            0.001,
        );
    }
    // Grab bar over a steel plate, beside the hinges.
    let (y, z0, z1) = (0.442, FLOOR + 0.98, FLOOR + 1.74);
    b.block(
        v3(x - 0.003, y - 0.034, z0 - 0.06),
        v3(x, y + 0.034, z1 + 0.06),
        0.001,
    );
    pole(
        b,
        &[
            v3(x, y, z0),
            v3(x - 0.065, y, z0),
            v3(x - 0.065, y, z1),
            v3(x, y, z1),
        ],
        0.03,
    );
    let n = Vec3::NEG_X;
    let x = x - 0.002;
    sign(b, "bike_zone", v3(x, 0.80, 2.42), n, 1.0);
    sign(b, "siemens", v3(x, -0.80, 2.66), n, 1.0);
    sign(b, "intercom", v3(x, -0.445, 2.26), n, 1.0);
    sign(b, "no_smoking", v3(x, -0.60, 2.62), n, 0.9);
    if b.detail > 0.6 {
        for y in [0.43f32, 0.74, 1.05] {
            for z in [FLOOR + 0.12, FLOOR + 0.75, FLOOR + 1.35, TOP - 0.06] {
                screw(b, v3(-BULKHEAD + 0.03, y, z), Vec3::X);
            }
        }
    }
}
