//! Farebox and ticket printer.

use std::f32::consts::FRAC_PI_2;

use glam::{Affine3A, Quat, Vec2, Vec3};

use crate::animate::{Input, Key, Path};
use crate::build::{Builder, rim};
use crate::bus::Detail;
use crate::bus::common::{recess, screen_mesh, slab};
use crate::cab::{Artwork, Cab, engrave};
use crate::interior::{PRINTER, sign_size};
use crate::model::{ControlKind, Level, Motion};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::Flat;
use crate::region::Region;

/// Side of the square case.
const W: f32 = 0.241;
/// Top of the cash box, where the black sill begins.
const SILL: f32 = 0.608;
const DECK: f32 = 0.668;
/// Underside of the black cap.
const CAP: f32 = 0.955;
/// Top of the black head.
const HEAD: f32 = 1.0105;
/// Depth of the coin tower, and of the bill tower beside it.
const COIN: f32 = 0.150;
const BILL: f32 = 0.235;
/// Depth of the coin tower behind the coin window.
const PANE: f32 = 0.113;
/// Where the bill tower begins.
const SPLIT: f32 = 0.135;
const STEEL: u32 = 0xacacac;
const BLACK: u32 = 0x17181a;

/// Labels drawn finely in a cab's artwork, in pixels per meter.
pub const LABELS: [(&str, f32); 7] = [
    ("cash_fares", 3600.0),
    ("farebox.maker", 2800.0),
    ("farebox.badge", 2400.0),
    ("farebox.codes", 1800.0),
    ("farebox.bill", 2000.0),
    ("farebox.coins", 1600.0),
    ("printer.maker", 1600.0),
];

/// Keys with the operator's names for them.
const KEYS: [(&str, &str); 12] = [
    ("1", "Full fare"),
    ("2", "Day Pass"),
    ("3", "Discount"),
    ("4", "Wheelchair"),
    ("5", "Bicycle"),
    ("6", "Partial or upgrade"),
    ("7", "Access-a-Ride"),
    ("8", "8"),
    ("9", "9"),
    ("*", "Star, output"),
    ("0", "Hold coin"),
    ("#", "Input"),
];

/// Solid over the convex `plan` from `z0` up to `top`, with a soft upper edge.
fn cast(b: &mut Builder, plan: &[(f32, f32)], z0: f32, top: impl Fn(Vec2) -> f32, bevel: f32) {
    let plan: Vec<Vec2> = plan.iter().map(|&p| p.into()).collect();
    let n = plan.len();
    let inner: Vec<Vec2> = (0..n)
        .map(|i| {
            let (a, p, c) = (plan[(i + n - 1) % n], plan[i], plan[(i + 1) % n]);
            let (u, v) = ((p - a).normalize(), (c - p).normalize());
            let (l, m) = (v2(-u.y, u.x), v2(-v.y, v.x));
            p + (l + m) * (bevel / (1.0 + l.dot(m)))
        })
        .collect();
    let lip = |p: Vec2| p.extend(top(p) - bevel);
    let face = |p: Vec2| p.extend(top(p));
    for i in 0..n {
        let j = (i + 1) % n;
        b.quad([
            plan[i].extend(z0),
            plan[j].extend(z0),
            lip(plan[j]),
            lip(plan[i]),
        ]);
        b.quad([lip(plan[i]), lip(plan[j]), face(inner[j]), face(inner[i])]);
    }
    let up = (face(inner[1]) - face(inner[0]))
        .cross(face(inner[n - 1]) - face(inner[0]))
        .normalize();
    let first = b.mesh.positions.len() as u32;
    for &p in &inner {
        b.vertex(face(p), up, p);
    }
    let fan: Vec<u32> = (1..n as u32 - 1)
        .flat_map(|k| [first, first + k, first + k + 1])
        .collect();
    b.faces(&fan);
}

/// Solid from `x0` to `x1`, with the profile `points` in y and z.
fn across(b: &mut Builder, points: &[(f32, f32)], x0: f32, x1: f32, bevel: f32) {
    b.within(
        Affine3A::from_rotation_z(std::f32::consts::FRAC_PI_2),
        |b| {
            slab(b, points, -x1, -x0, bevel);
        },
    );
}

/// Outline of the two towers, grown by `k`, from the front face to `coin` and
/// `bill`.
fn towers(k: f32, coin: f32, bill: f32) -> Region {
    Region::points(&[
        (-k, -k),
        (W + k, -k),
        (W + k, bill),
        (SPLIT - k, bill),
        (SPLIT - k, coin),
        (-k, coin),
    ])
}

/// Where riders pay, from the farebox's corner.
const PAYS: Vec3 = Vec3::new(0.120, 0.050, 1.020);

/// Width along the roll, and length.
const TICKET: Vec2 = Vec2::new(0.082, 0.0634);

/// The seam on top, between the lid and the front, where tickets come out.
const SEAM: Vec3 = Vec3::new(-0.0295, 0.0, 0.161);

/// INIT printer, from photos of buses 6234, 6623, and 3611, and in the
/// Operators Guide: the front faces x, and rounds over into the top.
fn printer(b: &mut Builder, art: &Artwork) {
    let fine = b.detail > 0.6;
    b.set(Mat::Satin, PRINTER);
    // The front, which wraps over the top as far as the seam.
    let mut side = vec![(-0.028, 0.0), (0.099, 0.0), (0.0985, 0.104)];
    let bend = if fine { 8 } else { 3 };
    side.extend((1..=bend).map(|k| {
        let (sin, cos) = (k as f32 / bend as f32 * FRAC_PI_2).sin_cos();
        (0.0425 + 0.056 * cos, 0.104 + 0.056 * sin)
    }));
    side.push((-0.028, 0.162));
    slab(b, &side, -0.066, 0.066, 0.005);
    // The lid behind the seam, with the print head at the edge.
    let lid = [
        (-0.098, 0.0),
        (-0.031, 0.0),
        (-0.031, 0.161),
        (-0.095, 0.158),
        (-0.098, 0.155),
    ];
    slab(b, &lid, -0.066, 0.066, 0.005);
    b.set(Mat::Matte, 0x0c0c0d);
    b.block(v3(-0.032, -0.063, 0.004), v3(-0.027, 0.063, 0.1605), 0.0);
    b.set(Mat::Satin, 0x2a2c2f);
    b.block(v3(-0.090, -0.060, -0.040), v3(0.060, 0.060, 0.001), 0.004);
    b.set(Mat::Steel, 0xb4b4b4);
    // Button for the lid.
    b.lathe(
        v3(0.006, -0.046, 0.158),
        Vec3::Z,
        &[
            (0.0055, 0.0),
            (0.0055, 0.013),
            (0.0045, 0.0145),
            (0.0, 0.015),
        ],
        if fine { 20 } else { 8 },
    );
    if !fine {
        return;
    }
    // Seam between the case and the front, down both sides.
    b.set(Mat::Matte, 0x3a3d40);
    for side in [-1.0f32, 1.0] {
        let face = Flat::new(v3(0.0, side * 0.066, 0.0), v3(-side, 0.0, 0.0), Vec3::Z);
        for (from, to) in [
            (v2(-0.030, 0.1385), v2(0.068, 0.1400)),
            (v2(0.0755, 0.004), v2(0.0770, 0.131)),
        ] {
            let (p, q) = (v2(-side * from.x, from.y), v2(-side * to.x, to.y));
            b.sheet(
                &face,
                &Region::rect(p.min(q), p.max(q)),
                0.0004,
                rim(0.0, 0.0),
            );
        }
    }
    // Yellow label low on the back.
    b.set(Mat::Matte, 0xd9c23a);
    let back = Flat::new(v3(-0.098, 0.0, 0.0), Vec3::NEG_Y, Vec3::Z);
    b.sheet(
        &back,
        &Region::rect(v2(0.022, 0.050), v2(0.046, 0.086)),
        0.0004,
        rim(0.0, 0.0),
    );
    art.label(
        b,
        "printer.maker",
        &Flat::new(v3(0.0992, 0.012, 0.086), Vec3::Y, v3(-0.005, 0.0, 1.0)),
        sign_size("printer.maker"),
    );
}

/// Wide, low box with a slanted edge toward the aisle, beside the printer.
pub(crate) fn dark_box(b: &mut Builder, min: Vec3, max: Vec3) {
    b.set(Mat::Satin, 0x26292c);
    let slant = 0.2 * (max.z - min.z);
    let outline = [
        v2(min.x, min.z),
        v2(min.x, max.z - slant),
        v2(min.x + 1.2 * slant, max.z),
        v2(max.x, max.z),
        v2(max.x, min.z),
    ];
    // Quads keep the edges sharp.
    for w in outline.windows(2) {
        let at = |p: Vec2, y: f32| v3(p.x, y, p.y);
        b.quad([
            at(w[0], max.y),
            at(w[0], min.y),
            at(w[1], min.y),
            at(w[1], max.y),
        ]);
    }
    for (y, side) in [(min.y, 1.0f32), (max.y, -1.0)] {
        let face = Flat::new(v3(0.0, y, 0.0), Vec3::X * side, Vec3::Z);
        let shape = Region::polygon(outline.iter().map(|p| v2(side * p.x, p.y)));
        b.sheet(&face, &shape, 0.0, rim(0.0, 0.0));
    }
    if b.detail > 0.6 {
        b.set(Mat::Steel, 0x55585a);
        for y in [min.y + 0.02, max.y - 0.02] {
            for z in [min.z + 0.015, max.z - slant - 0.012] {
                let head = [(0.004, 0.0), (0.003, 0.0015), (0.0, 0.002)];
                b.lathe(v3(min.x, y, z), Vec3::NEG_X, &head, 10);
            }
        }
    }
}

fn case(b: &mut Builder, art: &Artwork) {
    let floor = Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y);
    let level = |z: f32| Flat::new(v3(0.0, 0.0, z), Vec3::X, Vec3::Y);
    let fine = b.detail > 0.6;
    b.set(Mat::Steel, STEEL);
    let square = Region::rounded(Vec2::ZERO, Vec2::splat(W), 0.004, 2);
    b.plate(&floor, &square, SILL, 0.0);
    if b.detail < 0.35 {
        b.plate(&level(SILL), &square, CAP - SILL, 0.0);
        b.set(Mat::Satin, BLACK);
        b.plate(&level(CAP), &towers(0.004, COIN, BILL), HEAD - CAP, 0.0);
        return;
    }
    // Towers, cut back behind the two windows.
    b.plate(&level(DECK), &towers(0.0, COIN, BILL), 0.022, 0.0);
    b.plate(&level(DECK + 0.022), &towers(0.0, PANE, 0.180), 0.157, 0.0);
    b.plate(&level(0.847), &towers(0.0, COIN, BILL), CAP - 0.847, 0.0);
    // Undersides over the windows.
    let below = Flat::new(v3(0.0, 0.0, 0.847), Vec3::NEG_X, Vec3::Y);
    for (x, y) in [([0.0, SPLIT], [PANE, COIN]), ([SPLIT, W], [0.180, BILL])] {
        b.sheet(
            &below,
            &Region::rect(v2(-x[1], y[0]), v2(-x[0], y[1])),
            0.0,
            rim(0.0, 0.0),
        );
    }
    windows(b);
    sill(b);
    cap(b, art);
    base(b);
    if fine {
        trim(b, art);
    }
    art.label(
        b,
        "cash_fares",
        &Flat::new(v3(0.0800, -0.0012, 0.6735), Vec3::X, Vec3::Z),
        sign_size("cash_fares") * 1.146,
    );
}

fn windows(b: &mut Builder) {
    // Plate on which coins land, and the display above it.
    b.set(Mat::Matte, 0x2a2b2c);
    b.quad([
        v3(SPLIT - 0.012, PANE + 0.0005, 0.692),
        v3(0.010, PANE + 0.0005, 0.692),
        v3(0.010, PANE + 0.0005, 0.784),
        v3(SPLIT - 0.012, PANE + 0.0005, 0.784),
    ]);
    b.set(Mat::Satin, 0x0c0d0e);
    b.block(
        v3(0.0045, PANE + 0.0005, 0.784),
        v3(0.1345, COIN - 0.0005, 0.8465),
        0.002,
    );
    // The sides of the case slant back to the window.
    b.set(Mat::Steel, STEEL);
    for x in [0.0, SPLIT - 0.004] {
        across(
            b,
            &[(PANE - 0.001, 0.770), (COIN, 0.848), (PANE - 0.001, 0.848)],
            x,
            x + 0.004,
            0.0,
        );
    }
    // Track that holds the last bill upright.
    b.set(Mat::Matte, 0x232425);
    b.quad([
        v3(W - 0.010, 0.1805, 0.692),
        v3(SPLIT + 0.010, 0.1805, 0.692),
        v3(SPLIT + 0.010, 0.1805, 0.846),
        v3(W - 0.010, 0.1805, 0.846),
    ]);
    b.set(Mat::Steel, 0x8c8c8c);
    for x in [SPLIT + 0.030, W - 0.030] {
        b.block(
            v3(x - 0.004, 0.1805, 0.694),
            v3(x + 0.004, 0.198, 0.846),
            0.001,
        );
    }
    // Clear covers which wrap both corners.
    let sky = b.pane();
    let (z0, k) = (0.6905, 0.0008);
    let coin = [v3(k, PANE, z0), v3(SPLIT - k, COIN - k, 0.784)];
    let bill = [v3(SPLIT + k, 0.1815, z0), v3(W - k, BILL - k, 0.8465)];
    for ([lo, hi], outer) in [(coin, 0.0), (bill, W)] {
        b.quad([
            v3(hi.x, hi.y, lo.z),
            v3(lo.x, hi.y, lo.z),
            v3(lo.x, hi.y, hi.z),
            v3(hi.x, hi.y, hi.z),
        ]);
        let x = if outer > 0.0 { hi.x } else { lo.x };
        let (a, c) = if outer > 0.0 {
            (lo.y, hi.y)
        } else {
            (hi.y, lo.y)
        };
        b.quad([
            v3(x, a, lo.z),
            v3(x, c, lo.z),
            v3(x, c, hi.z),
            v3(x, a, hi.z),
        ]);
    }
    b.sky = sky;
}

/// Black casting between the cash box and the towers, with the slope under
/// the keypad.
fn sill(b: &mut Builder) {
    b.set(Mat::Satin, BLACK);
    let ring = Region::rounded(v2(-0.005, -0.006), v2(W + 0.005, 0.258), 0.004, 2);
    b.plate(
        &Flat::new(v3(0.0, 0.0, SILL), Vec3::X, Vec3::Y),
        &ring,
        DECK - SILL,
        0.003,
    );
    b.lining(&Flat::new(v3(0.0, 0.0, SILL), Vec3::X, Vec3::Y), &ring, 0.0);
    let slope = |p: Vec2| 0.704 - (p.y - COIN) * 0.30;
    cast(
        b,
        &[
            (-0.004, COIN),
            (SPLIT + 0.002, COIN),
            (SPLIT + 0.002, 0.257),
            (-0.004, 0.257),
        ],
        DECK - 0.004,
        slope,
        0.002,
    );
}

fn cap(b: &mut Builder, art: &Artwork) {
    b.set(Mat::Satin, BLACK);
    let under = Flat::new(v3(0.0, 0.0, CAP), Vec3::X, Vec3::Y);
    let outline = towers(0.005, COIN + 0.008, BILL + 0.006);
    b.plate(&under, &outline, 0.022, 0.0015);
    b.lining(&under, &outline, 0.0);
    // Panel in front of the coin hopper.
    let front = [
        (-0.0049, -0.0049),
        (0.1505, -0.0049),
        (0.1505, 0.0492),
        (-0.0049, 0.0492),
    ];
    let ramp = |p: Vec2| HEAD - 0.002 + (p.y + 0.0049) * 0.037;
    cast(b, &front, CAP + 0.018, ramp, 0.0018);
    // Hopper.
    let rear = Region::points(&[
        (-0.0049, 0.0500),
        (0.1505, 0.0500),
        (0.1505, 0.0740),
        (0.1390, 0.0870),
        (0.1390, COIN + 0.0079),
        (-0.0049, COIN + 0.0079),
    ]);
    let mouth = Region::rounded(v2(0.012, 0.056), v2(0.122, 0.130), 0.005, 3);
    b.plate(
        &Flat::new(v3(0.0, 0.0, CAP + 0.018), Vec3::X, Vec3::Y),
        &rear.minus(&mouth),
        HEAD - CAP - 0.018,
        0.0015,
    );
    b.set(Mat::Steel, 0xcdcdcd);
    let z = HEAD - 0.003;
    let (lo, hi) = (0.976, Vec2::new(0.066, 0.118));
    let top = [
        v3(0.0125, 0.0565, z),
        v3(0.1215, 0.0565, z),
        v3(0.1215, 0.1295, z),
        v3(0.0125, 0.1295, z),
    ];
    let low = [
        v3(hi.x, 0.108, lo),
        v3(hi.y, 0.108, lo),
        v3(hi.y, 0.126, lo),
        v3(hi.x, 0.126, lo),
    ];
    for i in 0..4 {
        let j = (i + 1) % 4;
        b.quad([top[i], top[j], low[j], low[i]]);
    }
    b.set(Mat::Matte, 0x050505);
    b.quad(low);
    // Lid over the bill slot, barely above the head.
    b.set(Mat::Satin, BLACK);
    let k = BILL + 0.0059;
    across(
        b,
        &[
            (0.084, HEAD + 0.001),
            (0.084, HEAD + 0.0095),
            (0.0855, HEAD + 0.011),
            (0.150, HEAD + 0.011),
            (k, 0.988),
            (k, CAP + 0.018),
            (0.137, CAP + 0.018),
            (0.137, HEAD + 0.001),
        ],
        0.131,
        W + 0.0049,
        0.0015,
    );
    // Cheek beside the tray.
    across(
        b,
        &[
            (0.006, CAP + 0.018),
            (0.027, HEAD - 0.004),
            (0.100, HEAD + 0.002),
            (0.100, CAP + 0.018),
        ],
        0.223,
        W + 0.0049,
        0.003,
    );
    b.set(Mat::Satin, 0xd4622a);
    b.cylinder(v3(0.140, 0.112, 0.985), v3(0.223, 0.112, 0.985), 0.0120, 20);
    art.label(
        b,
        "farebox.bill",
        &Flat::new(v3(0.1470, 0.018, CAP + 0.0225), Vec3::X, Vec3::Y),
        sign_size("farebox.bill"),
    );
    art.label(
        b,
        "farebox.coins",
        &Flat::new(v3(0.012, 0.1335, HEAD + 0.0004), Vec3::X, Vec3::Y),
        sign_size("farebox.coins"),
    );
}

/// Cast foot, bolted through a square plate.
fn base(b: &mut Builder) {
    b.set(Mat::Satin, BLACK);
    b.block(
        v3(-0.006, -0.006, -0.026),
        v3(W + 0.006, W + 0.006, 0.006),
        0.005,
    );
    let k = 0.038;
    b.block(v3(-k, -0.034, -0.031), v3(W + k, W + k, -0.021), 0.002);
    b.set(Mat::Steel, 0x9d9d9d);
    for x in [-0.022, W + 0.022] {
        for y in [-0.020, W + 0.022] {
            b.lathe_exact(
                v3(x, y, -0.021),
                Vec3::Z,
                &[(0.0085, 0.0), (0.0085, 0.006), (0.0, 0.0065)],
                6,
                0.3,
            );
        }
    }
}

/// Locks, seams, the hinge, and labels.
fn trim(b: &mut Builder, art: &Artwork) {
    let face = Flat::new(Vec3::ZERO, Vec3::X, Vec3::Z);
    let seam = |b: &mut Builder, min: Vec2, max: Vec2| {
        b.set(Mat::Matte, 0x1c1b1a);
        b.sheet(&face, &Region::rect(min, max), 0.0004, rim(0.0, 0.0));
    };
    seam(b, v2(0.0, 0.9045), v2(W, 0.9055));
    seam(b, v2(0.004, 0.545), v2(W - 0.004, 0.5458));
    // The front sheet wraps around the rear corner.
    let rear = Flat::new(Vec3::ZERO, Vec3::NEG_Y, Vec3::Z);
    for (min, max) in [
        (v2(-0.0295, DECK), v2(-0.0281, 0.9045)),
        (v2(-0.0262, 0.9045), v2(-0.0248, CAP)),
        (v2(-0.0295, 0.9038), v2(0.0, 0.9052)),
    ] {
        b.sheet(&rear, &Region::rect(min, max), 0.0004, rim(0.0, 0.0));
    }
    // Key lock with a D-shaped hole.
    b.set(Mat::Chrome, 0xb7b7b7);
    b.lathe(
        v3(0.097, 0.0, 0.932),
        Vec3::NEG_Y,
        &[
            (0.0125, 0.0),
            (0.0125, 0.004),
            (0.0100, 0.0085),
            (0.0078, 0.0088),
            (0.0074, 0.0070),
            (0.0, 0.0070),
        ],
        28,
    );
    b.set(Mat::Matte, 0x0a0a0a);
    b.sheet(
        &face,
        &Region::rounded(v2(0.0935, 0.9292), v2(0.1005, 0.9345), 0.002, 3),
        0.0074,
        rim(0.0, 0.0),
    );
    // Badge of the maker's parent company.
    b.set(Mat::Satin, 0x1b1c1e);
    let frame = Region::rounded(v2(0.031, 0.806), v2(0.077, 0.864), 0.002, 2);
    let hole = Region::rounded(v2(0.0360, 0.8130), v2(0.0720, 0.8570), 0.001, 1);
    b.plate(&face, &frame.minus(&hole), 0.0040, 0.0010);
    b.set(Mat::Satin, 0x2a2c2f);
    b.sheet(&face, &hole, 0.0008, rim(0.0, 0.0));
    art.label(
        b,
        "farebox.badge",
        &Flat::new(v3(0.0425, -0.0011, 0.829), Vec3::X, Vec3::Z),
        sign_size("farebox.badge"),
    );
    // Piano hinge.
    b.set(Mat::Steel, 0xa4a4a4);
    let knuckles = 11;
    let step = 0.196 / knuckles as f32;
    for k in 0..knuckles {
        let x = 0.022 + step * k as f32;
        b.cylinder(
            v3(x, -0.0035, DECK + 0.002),
            v3(x + step - 0.0012, -0.0035, DECK + 0.002),
            0.0034,
            10,
        );
    }
    // Lock and latch of the cash box.
    b.lathe(
        v3(0.193, 0.0, 0.588),
        Vec3::NEG_Y,
        &[(0.0105, 0.0), (0.0100, 0.0025), (0.0, 0.0032)],
        20,
    );
    let slot = Region::rounded(v2(0.106, 0.294), v2(0.134, 0.311), 0.002, 2);
    b.set(Mat::Matte, 0x121212);
    b.sheet(&face, &slot, 0.0004, rim(0.0, 0.0));
    b.set(Mat::Satin, 0xcfcdc6);
    b.sheet(
        &face,
        &Region::rounded(v2(0.108, 0.2945), v2(0.132, 0.3045), 0.0015, 2),
        0.0009,
        rim(0.0, 0.0),
    );
    art.label(
        b,
        "farebox.maker",
        &Flat::new(v3(0.080, -0.0006, 0.533), Vec3::X, Vec3::Z),
        sign_size("farebox.maker"),
    );
    // Door of the cash box, in the side toward the back of the bus.
    let side = Flat::new(v3(0.0, W, 0.0), Vec3::NEG_Y, Vec3::Z);
    let door = Region::rounded(v2(0.016, 0.030), v2(0.225, 0.560), 0.004, 2);
    let line = Region::rounded(v2(0.0168, 0.0308), v2(0.2242, 0.5592), 0.004, 2);
    b.set(Mat::Matte, 0x1c1b1a);
    b.sheet(&side, &door.minus(&line), 0.0004, rim(0.0, 0.0));
    b.set(Mat::Steel, 0x545454);
    recess(
        b,
        &Flat::new(v3(-0.0006, W, 0.0), Vec3::NEG_Y, Vec3::Z),
        &Region::rounded(v2(0.100, 0.400), v2(0.140, 0.424), 0.004, 2),
        0.0004,
    );
    // Knob which opens the coin window's cover.
    b.set(Mat::Satin, 0x111213);
    b.lathe(
        v3(0.066, COIN, 0.882),
        Vec3::Y,
        &[
            (0.0085, 0.0),
            (0.0085, 0.010),
            (0.0070, 0.0125),
            (0.0, 0.013),
        ],
        18,
    );
    let back = Flat::new(v3(W, BILL, 0.0), Vec3::NEG_X, Vec3::Z);
    art.label(
        b,
        "farebox.codes",
        &Flat(back.0 * Affine3A::from_translation(v3(0.012, 0.856, 0.0006))),
        sign_size("farebox.codes"),
    );
}

impl Cab<'_> {
    /// Ticket printer.  `at` is the middle of the base, and `front` the
    /// direction of the rounded front.
    ///
    /// The node `printer.ticket` moves with the reading of the same name: 0
    /// in the case, and 1 out of the slot.
    pub fn printer(&mut self, at: Vec3, front: Vec3, art: &Artwork) {
        let xf = aim(at, front);
        self.fixed("cab.printer", Level::Near, |b| {
            b.within(xf, |b| printer(b, art));
        });
        let slot = xf.transform_point3(SEAM);
        self.m
            .node("printer.slot", Some(0), Affine3A::from_translation(slot));
        // The paper stands up from the slot, with the print toward the front.
        let out = xf.transform_vector3(v3(0.26, 0.0, 0.966));
        let normal = xf.transform_vector3(v3(0.966, 0.0, -0.26));
        let rest = aim(slot + out * TICKET.y * 0.5, normal);
        let inside = rest.inverse() * Affine3A::from_translation(-out * (TICKET.y + 0.004)) * rest;
        let keys = [(0.0, inside), (1.0, Affine3A::IDENTITY)].map(|(at, to)| {
            let (_, turn, shift) = to.to_scale_rotation_translation();
            Key { at, shift, turn }
        });
        let node = self.m.node("printer.ticket", Some(0), rest);
        self.m.drive(
            node,
            Input::Reading("printer.ticket".into()),
            Path::Keys(keys.into()),
        );
        if self.detail == Detail::Player {
            screen_mesh(
                self.m,
                self.detail,
                node,
                "printer.ticket",
                TICKET,
                [396, 306],
                false,
            );
            let back = Affine3A::from_translation(v3(-0.0004, 0.0, 0.0));
            self.part("printer.paper", Some(node), back, |b| {
                b.set(Mat::Matte, 0xe4e4de);
                let h = TICKET * 0.5;
                b.block(v3(-0.0002, -h.x, -h.y), v3(0.0, h.x, h.y), 0.0);
            });
        }
    }

    /// Farebox with the coin and bill windows, the display, and the keypad
    /// toward the operator.  `at` is the rear corner of the riders' side at
    /// the bottom of the steel case, and `turn` is the angle between that
    /// side and the length of the bus.
    pub fn farebox(&mut self, at: Vec3, turn: f32, art: &Artwork) {
        let xf = Affine3A::from_rotation_translation(Quat::from_rotation_z(turn), at);
        self.fixed("cab.farebox", Level::Near, |b| {
            b.within(xf, |b| case(b, art));
        });
        // Where riders pay.
        let slot = Affine3A::from_translation(PAYS);
        self.m.node("farebox.slot", Some(0), xf * slot);
        self.screen(
            "farebox",
            xf.transform_point3(v3(0.0675, COIN + 0.0004, 0.817)),
            xf.transform_vector3(Vec3::Y),
            v2(0.108, 0.018),
            [480, 80],
            true,
        );
        // Middle of the keypad, with x to the operator's right.
        let up = v3(0.0, -1.0, 0.30).normalize();
        let pad = xf
            * Flat::new(
                v3(0.066, 0.2045, 0.704 - (0.2045 - COIN) * 0.30),
                Vec3::NEG_X,
                up,
            )
            .0;
        self.fixed("cab.farebox.keypad", Level::Cab, |b| {
            b.within(pad, |b| {
                b.set(Mat::Satin, 0x2b2d30);
                b.plate(
                    &Flat::new(Vec3::ZERO, Vec3::X, Vec3::Y),
                    &Region::rounded(v2(-0.044, -0.0435), v2(0.044, 0.0435), 0.003, 3),
                    0.0012,
                    0.0004,
                );
                for (k, text) in ["A", "B", "C"].iter().enumerate() {
                    b.within(key_at(3, k), |b| key(b, text, 0xc9cac6));
                }
            });
        });
        for (k, (text, label)) in KEYS.iter().enumerate() {
            let name = format!("farebox.{text}");
            let node = self.part(
                &format!("control.{name}"),
                Some(0),
                pad * key_at(k % 3, k / 3),
                |b| key(b, text, 0xc9cac6),
            );
            self.press(&name, label, node, v3(0.0098, 0.0098, 0.006));
        }
        let node = self.part("control.farebox.dump", Some(0), pad * key_at(3, 3), |b| {
            b.set(Mat::Satin, 0x2fa35c);
            b.block(
                v3(-0.0090, -0.0090, -0.001),
                v3(0.0090, 0.0090, 0.0060),
                0.0018,
            );
        });
        self.press("farebox.dump", "Dump", node, v3(0.0105, 0.0105, 0.007));
    }

    fn press(&mut self, name: &str, label: &str, node: usize, half: Vec3) {
        self.control(
            name,
            label,
            node,
            Vec3::ZERO,
            half,
            ControlKind::Button,
            Motion::Slide(v3(0.0, 0.0, -0.002)),
        );
    }
}

fn key_at(col: usize, row: usize) -> Affine3A {
    let at = |k: usize| 0.0205 * (k as f32 - 1.5);
    Affine3A::from_translation(v3(at(col), -at(row), 0.0012))
}

fn key(b: &mut Builder, text: &str, color: u32) {
    b.set(Mat::Satin, color);
    b.block(
        v3(-0.0083, -0.0083, -0.001),
        v3(0.0083, 0.0083, 0.0045),
        0.0016,
    );
    engrave(b, text, 0.0078, 0.0047);
}
