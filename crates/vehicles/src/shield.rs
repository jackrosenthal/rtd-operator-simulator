//! Barriers between the operator and the riders.
//!
//! A barrier's frame has x along the closed door from the hinge to the latch,
//! y toward the operator, and z up.  The door swings toward the riders.

use glam::{Affine3A, Quat, Vec2, Vec3};

use crate::animate::{Input, Path};
use crate::build::{Builder, fillet, rim};
use crate::bus::common::{ease, keys, recess};
use crate::cab::{Cab, engrave};
use crate::model::{ControlKind, Level, Motion};
use crate::palette::Mat;
use crate::parts::*;
use crate::patch::Flat;
use crate::region::Region;

const COAT: u32 = 0x131416;
const SHEET: u32 = 0x34373b;
const EDGE: u32 = 0xb4c8c2;
/// Share of the travel in which the latch opens, before the door moves.  Falls
/// on a key of the paths below.
const LATCH: f32 = 0.25;

/// Where the latch of a barrier meets the vehicle, in the barrier's frame.
#[derive(Clone, Copy, Debug)]
pub struct Catch {
    /// Axis of the upright that holds the strike.
    pub post: Vec2,
    pub radius: f32,
}

/// Side of the door toward the riders: x forward, and y up.
fn outside(y: f32) -> Flat {
    Flat::new(v3(0.0, y, 0.0), Vec3::X, Vec3::Z)
}

/// Side toward the operator: x backward, and y up.
fn inside(y: f32) -> Flat {
    Flat::new(v3(0.0, y, 0.0), Vec3::NEG_X, Vec3::Z)
}

fn turned(points: &[(f32, f32)]) -> Region {
    Region::polygon(points.iter().map(|&(x, z)| v2(-x, z)))
}

/// Panel between `y` toward the riders and `y + thick`.
fn board(b: &mut Builder, points: &[(f32, f32)], y: f32, thick: f32, bevel: f32) {
    let region = Region::points(points);
    let out = Flat::new(v3(0.0, y + thick * 0.5, 0.0), Vec3::X, Vec3::Z);
    b.plate(&out, &region, thick * 0.5, bevel);
    b.plate(
        &inside(y + thick * 0.5),
        &turned(points),
        thick * 0.5,
        bevel,
    );
}

fn round_head(b: &mut Builder, at: Vec3, normal: Vec3, r: f32) {
    b.lathe(
        at,
        normal,
        &[
            (r, 0.0),
            (r * 0.9, r * 0.35),
            (r * 0.5, r * 0.5),
            (0.0, r * 0.5),
        ],
        12,
    );
}

fn corner(center: (f32, f32), r: f32, from: f32, to: f32) -> impl Iterator<Item = (f32, f32)> {
    (0..=8).map(move |k| {
        let a = (from + (to - from) * k as f32 / 8.0).to_radians();
        (center.0 + r * a.cos(), center.1 + r * a.sin())
    })
}

/// Front pane, which slides in the tracks.
fn sash() -> Vec<(f32, f32)> {
    let mut p = vec![(0.445, 0.930), (0.800, 0.835), (0.803, 0.93)];
    p.extend(corner((0.900, 0.945), 0.097, 175.0, 125.0));
    p.extend(corner((0.925, 1.125), 0.053, 305.0, 360.0));
    p.extend(corner((0.858, 1.610), 0.120, 0.0, 90.0));
    p.push((0.445, 1.730));
    p
}

const LOWER: [(f32, f32); 8] = [
    (0.0, 0.607),
    (0.740, 0.590),
    (0.740, 0.160),
    (0.867, 0.190),
    (0.870, 0.774),
    (0.432, 0.900),
    (0.420, 0.903),
    (0.0, 1.015),
];

fn arow(b: &mut Builder) {
    let fine = b.detail > 0.6;
    let metal = |b: &mut Builder| {
        b.set(Mat::Matte, COAT);
    };
    // Lower panel of aluminum sheet, hollow toward the operator.
    b.set(Mat::Matte, SHEET);
    board(b, &LOWER, 0.0, 0.034, 0.003);
    metal(b);
    // Plate under the operator's elbow, set back from the riders' side.
    let knee = [
        (0.070, 0.602),
        (0.070, 0.480),
        (0.330, 0.280),
        (0.590, 0.268),
        (0.590, 0.594),
    ];
    board(b, &knee, 0.030, 0.006, 0.0);
    b.set(Mat::Satin, 0x121314);
    board(
        b,
        &[
            (0.586, 0.594),
            (0.586, 0.268),
            (0.744, 0.262),
            (0.744, 0.592),
        ],
        0.070,
        0.004,
        0.0,
    );
    b.block(v3(0.584, 0.030, 0.264), v3(0.588, 0.074, 0.594), 0.0);
    b.block(v3(0.586, 0.030, 0.262), v3(0.744, 0.074, 0.268), 0.0);
    // Frame of the fixed pane, and the box over the tracks.
    metal(b);
    b.block(v3(-0.012, -0.004, 0.600), v3(0.068, 0.036, 1.790), 0.003);
    b.block(v3(-0.012, -0.012, 1.716), v3(0.565, 0.052, 1.832), 0.004);
    b.block(v3(0.400, 0.004, 1.708), v3(0.722, 0.032, 1.762), 0.003);
    // Clamp over the bottom of the fixed pane.
    board(
        b,
        &[(0.0, 0.990), (0.432, 0.875), (0.434, 0.953), (0.0, 1.074)],
        -0.005,
        0.006,
        0.001,
    );
    // Lower track.
    let track = |z: f32| move |x: f32| z + (0.432 - x) * 0.288;
    let t = track(0.905);
    board(
        b,
        &[
            (0.405, t(0.405)),
            (0.794, t(0.794)),
            (0.794, t(0.794) + 0.034),
            (0.405, t(0.405) + 0.034),
        ],
        0.004,
        0.026,
        0.002,
    );
    if fine {
        b.set(Mat::Alloy, 0xd9dad8);
        board(
            b,
            &[
                (0.436, t(0.436) + 0.034),
                (0.790, t(0.790) + 0.034),
                (0.790, t(0.790) + 0.037),
                (0.436, t(0.436) + 0.037),
            ],
            0.006,
            0.008,
            0.0,
        );
    }
    // Glass.
    let sky = b.pane();
    let fixed = [
        (0.060, 1.040),
        (0.426, 0.938),
        (0.426, 1.725),
        (0.060, 1.725),
    ];
    b.sheet(&outside(0.004), &Region::points(&fixed), 0.0, rim(0.0, 0.0));
    let pane = sash();
    b.sheet(&outside(0.018), &Region::points(&pane), 0.0, rim(0.0, 0.0));
    b.sky = sky;
    if b.detail > 0.35 {
        // Ground edges, which carry light from the whole pane.
        let strip = [
            v2(-0.0018, -0.0025),
            v2(0.0018, -0.0025),
            v2(0.0018, 0.0025),
            v2(-0.0018, 0.0025),
        ];
        b.set(Mat::Satin, EDGE);
        let free: Vec<Vec3> = pane[1..pane.len() - 1]
            .iter()
            .filter(|p| p.0 >= 0.79)
            .map(|&(x, z)| v3(x, 0.018, z))
            .chain([v3(0.722, 0.018, 1.730)])
            .collect();
        b.pipe(&free, &strip, false);
        b.pipe(
            &[v3(0.426, 0.004, 0.955), v3(0.426, 0.004, 1.716)],
            &strip,
            false,
        );
    }
    // Bumper that meets the stop on the platform.
    b.set(Mat::Rubber, 0x141415);
    b.lathe(
        v3(0.846, 0.020, 0.132),
        Vec3::Z,
        &[
            (0.0, 0.0),
            (0.018, 0.0),
            (0.022, 0.005),
            (0.022, 0.042),
            (0.017, 0.048),
            (0.0, 0.048),
        ],
        18,
    );
    if !fine {
        return;
    }
    b.set(Mat::Steel, 0x565656);
    for (x, z) in [(0.090, 1.012), (0.240, 0.969), (0.405, 0.926)] {
        round_head(b, v3(x, -0.005, z), Vec3::NEG_Y, 0.0055);
    }
    for z in [0.72, 0.86, 1.10, 1.24, 1.38, 1.52, 1.66] {
        round_head(b, v3(0.006, -0.004, z), Vec3::NEG_Y, 0.0050);
    }
    for (x, z) in [
        (0.12, 1.774),
        (0.40, 1.774),
        (0.030, 0.640),
        (0.700, 0.622),
        (0.805, 0.740),
    ] {
        let y = if z > 1.7 { -0.012 } else { 0.0 };
        round_head(b, v3(x, y, z), Vec3::NEG_Y, 0.0050);
    }
    b.within(
        outside(0.0175).0 * Affine3A::from_translation(v3(0.700, 0.905, 0.0)),
        |b| {
            b.set(Mat::Satin, 0xffffff);
            engrave(b, "AROW", 0.010, 0.0012);
        },
    );
    operator_side(b);
}

/// Pull handle, sash lock, and the cover of the latch.
fn operator_side(b: &mut Builder) {
    b.set(Mat::Matte, COAT);
    // Case around the claw, open toward the strike.
    let slot = Region::rect(v2(-0.850, 0.650), v2(-0.796, 0.750));
    let cover = Region::rounded(v2(-0.862, 0.612), v2(-0.575, 0.764), 0.006, 3);
    b.plate(&inside(0.034), &cover.minus(&slot), 0.026, 0.002);
    b.set(Mat::Matte, 0x0a0a0b);
    recess(b, &inside(0.040), &slot, 0.004);
    b.set(Mat::Steel, 0x868686);
    for (x, z) in [(0.590, 0.626), (0.590, 0.750), (0.846, 0.626)] {
        round_head(b, v3(x, 0.060, z), Vec3::Y, 0.005);
    }
    // Slot in which the lever moves.
    b.set(Mat::Matte, 0x0a0a0b);
    b.sheet(
        &inside(0.0605),
        &Region::rounded(v2(-0.662, 0.664), v2(-0.606, 0.676), 0.005, 3),
        0.0,
        rim(0.0, 0.0),
    );
    // Slanted pull handle.
    b.set(Mat::Satin, 0x232427);
    let grip = [
        v3(0.500, 0.034, 0.790),
        v3(0.500, 0.078, 0.790),
        v3(0.420, 0.078, 0.665),
        v3(0.420, 0.034, 0.665),
    ];
    b.tube(&fillet(&grip, 0.018, 5), 0.009, 14);
    // Rocker that locks the sash to the track.
    b.set(Mat::Satin, 0x111213);
    b.block(v3(0.560, 0.030, 0.868), v3(0.632, 0.052, 0.912), 0.005);
    b.block(v3(0.572, 0.050, 0.888), v3(0.620, 0.064, 0.916), 0.004);
}

/// Lever that the operator lifts, about its pivot.
fn lever(b: &mut Builder) {
    b.set(Mat::Steel, 0xafafaf);
    b.cylinder(v3(0.0, -0.024, 0.0), v3(0.0, 0.008, 0.0), 0.008, 16);
    b.tube(
        &fillet(
            &[
                v3(0.0, 0.004, 0.0),
                v3(-0.030, 0.012, 0.006),
                v3(-0.060, 0.022, 0.034),
            ],
            0.012,
            4,
        ),
        0.0048,
        12,
    );
    b.set(Mat::Rubber, 0x111213);
    b.lathe(
        v3(-0.052, 0.019, 0.026),
        v3(-0.030, 0.010, 0.028),
        &[
            (0.0, 0.0),
            (0.008, 0.0),
            (0.0095, 0.006),
            (0.0095, 0.034),
            (0.006, 0.041),
            (0.0, 0.042),
        ],
        18,
    );
}

/// Claw that closes around the strike's bar, about its pivot.
fn claw(b: &mut Builder) {
    b.set(Mat::Steel, 0xc1c1c1);
    let shape = Region::circle(v2(0.012, 0.0), 0.021, 24)
        .minus(&Region::rect(v2(0.016, -0.0062), v2(0.05, 0.03)))
        .minus(&Region::circle(v2(0.016, 0.0), 0.0066, 12));
    for z in [-0.012, 0.006] {
        b.plate(
            &Flat::new(v3(0.0, 0.0, z), Vec3::X, Vec3::Y),
            &shape,
            0.006,
            0.001,
        );
    }
    b.cylinder(v3(0.0, 0.0, -0.022), v3(0.0, 0.0, 0.022), 0.005, 12);
}

/// Bar on the upright beside the farebox, which the claw holds.
fn strike(b: &mut Builder, at: Catch, bar: Vec2) {
    let z = [0.672, 0.728];
    let mid = 0.5 * (z[0] + z[1]);
    let to = (bar - at.post).normalize();
    let r = at.radius;
    b.set(Mat::Matte, COAT);
    // Clamp around the upright.
    b.lathe(
        at.post.extend(mid - 0.048),
        Vec3::Z,
        &[(r, 0.0), (r + 0.006, 0.0), (r + 0.006, 0.096), (r, 0.096)],
        24,
    );
    let frame = Affine3A::from_rotation_translation(
        Quat::from_rotation_z(to.y.atan2(to.x)),
        at.post.extend(mid),
    );
    b.within(frame, |b| {
        b.block(v3(r, -0.016, -0.044), v3(r + 0.014, 0.016, 0.044), 0.003);
    });
    b.set(Mat::Chrome, 0xb8b8b8);
    let root = at.post + to * (r + 0.012);
    let path = [
        root.extend(z[0]),
        bar.extend(z[0]),
        bar.extend(z[1]),
        root.extend(z[1]),
    ];
    b.tube(&fillet(&path, 0.008, 4), 0.0050, 14);
}

/// Clear panel on a piano hinge, with a plate that the latch holds.
#[derive(Clone, Copy, Debug)]
pub struct ClearPanel<'a> {
    /// Corners in x and z, counterclockwise from the bottom of the hinge.
    pub outline: &'a [(f32, f32)],
    /// Middle of the front edge of the bolted plate.
    pub plate: Vec2,
    /// Whether a bar runs back from the plate.
    pub bar: bool,
    /// Frame of the spring latch: x along the pin, away from the panel, and
    /// the origin at the paddle.
    pub latch: Affine3A,
    /// Where the bracket of the latch is bolted down.
    pub foot: Vec3,
}

fn polycarbonate(b: &mut Builder, panel: &ClearPanel) {
    let (outline, front) = (panel.outline, panel.plate);
    let region = Region::points(outline);
    let (lo, hi) = outline
        .iter()
        .filter(|p| p.0 < 0.001)
        .fold((f32::MAX, f32::MIN), |a, p| (a.0.min(p.1), a.1.max(p.1)));
    let sky = b.pane();
    b.sheet(&outside(0.0), &region, 0.0, rim(0.0, 0.0));
    b.sky = sky;
    if b.detail > 0.35 {
        let (h, w) = (0.0016, 0.0028);
        let strip = [v2(-h, -w), v2(h, -w), v2(h, w), v2(-h, w)];
        b.set(Mat::Satin, EDGE);
        let mut path: Vec<Vec3> = outline.iter().map(|&(x, z)| v3(x, 0.0, z)).collect();
        path.push(path[0]);
        b.pipe(&path, &strip, false);
    }
    // Hinge leaf, with the bolts that hold the panel.
    b.set(Mat::Steel, 0xacacac);
    b.block(
        v3(0.002, -0.008, lo + 0.01),
        v3(0.036, -0.004, hi - 0.01),
        0.001,
    );
    b.cylinder(v3(0.0, -0.004, lo), v3(0.0, -0.004, hi), 0.005, 10);
    let (min, max) = (front - v2(0.086, 0.043), front + v2(0.0, 0.043));
    for (y0, y1) in [(-0.007, -0.003), (0.003, 0.007)] {
        b.block(v3(min.x, y0, min.y), v3(max.x, y1, max.y), 0.0015);
    }
    if panel.bar {
        // Bent end of the plate, and the bar that is welded to the plate.
        b.block(
            v3(min.x - 0.004, -0.034, min.y),
            v3(min.x, -0.003, max.y),
            0.001,
        );
        let end = min.extend(0.0).x - 0.004;
        let path = [
            v3(end, -0.020, front.y),
            v3(0.070, -0.020, front.y),
            v3(0.030, 0.0, front.y),
        ];
        b.tube(&fillet(&path, 0.03, 5), 0.0125, 14);
    }
    if b.detail < 0.6 {
        return;
    }
    b.set(Mat::Chrome, 0xb4b4b4);
    for x in [min.x + 0.026, max.x - 0.020] {
        for z in [min.y + 0.020, max.y - 0.020] {
            round_head(b, v3(x, -0.007, z), Vec3::NEG_Y, 0.0052);
            round_head(b, v3(x, 0.007, z), Vec3::Y, 0.0052);
        }
    }
    let n = ((hi - lo) / 0.15).round() as usize;
    for k in 0..n {
        let z = lo + (hi - lo) * (k as f32 + 0.5) / n as f32;
        round_head(b, v3(0.022, -0.008, z), Vec3::NEG_Y, 0.0055);
    }
}

/// How far the paddle draws the pin.
const PULL: f32 = 0.032;

/// Zinc-plated paddle with the pin that holds the panel.
fn paddle(b: &mut Builder) {
    b.set(Mat::Satin, 0xb4b7b6);
    let shape = [
        (-0.031, -0.010),
        (-0.019, -0.031),
        (0.009, -0.034),
        (0.025, -0.019),
        (0.029, 0.010),
        (0.010, 0.029),
        (0.009, 0.053),
        (0.015, 0.080),
        (-0.014, 0.082),
        (-0.011, 0.053),
        (-0.014, 0.029),
        (-0.029, 0.010),
    ];
    let half = 0.0013;
    let face = Region::points(&shape);
    b.plate(
        &Flat::new(Vec3::ZERO, Vec3::Y, Vec3::Z),
        &face,
        half,
        0.0006,
    );
    b.plate(
        &Flat::new(Vec3::ZERO, Vec3::NEG_Y, Vec3::Z),
        &turned(&shape),
        half,
        0.0006,
    );
    b.set(Mat::Chrome, 0xbebebe);
    b.cylinder(v3(-0.088, 0.0, 0.0), v3(0.070, 0.0, 0.0), 0.0048, 14);
    b.lathe(
        v3(-0.088, 0.0, 0.0),
        Vec3::NEG_X,
        &[(0.0048, 0.0), (0.0036, 0.004), (0.0, 0.005)],
        14,
    );
    b.lathe(
        v3(-0.0013, 0.0, 0.0),
        Vec3::NEG_X,
        &[(0.0105, 0.0), (0.0105, 0.006), (0.0, 0.006)],
        6,
    );
}

/// Bracket and spring behind the paddle, down to a foot at `foot`.
fn bracket(b: &mut Builder, foot: Vec3) {
    let x = 0.044;
    b.set(Mat::Satin, 0xa6a9a8);
    b.block(v3(x, -0.022, -0.030), v3(x + 0.003, 0.022, 0.020), 0.001);
    // Ears that guide the pin beside the panel.
    b.block(
        v3(-0.052, -0.024, -0.033),
        v3(x + 0.003, 0.024, -0.030),
        0.001,
    );
    b.block(v3(-0.052, -0.012, -0.031), v3(-0.049, 0.012, 0.010), 0.001);
    b.set(Mat::Chrome, 0xbebebe);
    let coil: Vec<Vec3> = (0..=64)
        .map(|k| {
            let (s, c) = (k as f32 * 0.7).sin_cos();
            let at = PULL + (x - PULL) * k as f32 / 64.0;
            v3(at, c * 0.0078, s * 0.0078)
        })
        .collect();
    b.tube(&coil, 0.0011, 5);
    b.set(Mat::Matte, COAT);
    let strip = [
        v2(-0.016, -0.002),
        v2(0.016, -0.002),
        v2(0.016, 0.002),
        v2(-0.016, 0.002),
    ];
    let start = v3(foot.x.clamp(-0.040, x - 0.010), 0.0, -0.035);
    b.pipe(&[start, foot.with_z(-0.035), foot], &strip, true);
}

/// Pose of a door that waits for the latch, and then swings by `angle`.
fn swing(angle: f32) -> Path {
    keys(48, move |t| {
        let turn = Quat::from_rotation_z(angle * ease(t, LATCH, 1.0));
        (Vec3::ZERO, turn)
    })
}

/// Pose of a latch part, which springs back once the door is away.
fn release(axis: Vec3, angle: f32, back: bool) -> Path {
    keys(48, move |t| {
        let open = ease(t, 0.02, LATCH * 0.85);
        let shut = if back {
            ease(t, LATCH * 1.4, LATCH * 2.2)
        } else {
            0.0
        };
        (
            Vec3::ZERO,
            Quat::from_axis_angle(axis, angle * (open - shut)),
        )
    })
}

impl Cab<'_> {
    /// AROWGuard door: glass over a steel panel, on a tube from the ceiling.
    /// `frame` is the frame of the closed door, and `ceiling` the height of
    /// the ceiling in that frame.
    pub fn sliding_shield(&mut self, frame: Affine3A, ceiling: f32, catch: Catch) {
        let door = self.barrier(
            frame,
            -1.30,
            v3(0.45, 0.01, 1.15),
            v3(0.45, 0.04, 0.50),
            arow,
        );
        let bar = v2(0.822, 0.047);
        let at = Affine3A::from_translation(v3(0.634, 0.066, 0.670));
        let node = self.part("barrier.lever", Some(door), at, lever);
        self.latch(node, release(Vec3::Y, 0.62, true));
        let at = Affine3A::from_translation(v3(bar.x - 0.016, bar.y, 0.700));
        let node = self.part("barrier.claw", Some(door), at, claw);
        self.latch(node, release(Vec3::Z, -1.45, false));
        self.fixed("cab.barrier.post", Level::Near, |b| {
            b.within(frame, |b| {
                b.set(Mat::Matte, COAT);
                b.cylinder(v3(-0.030, 0.0, 0.648), v3(-0.030, 0.0, ceiling), 0.0205, 18);
                if b.detail > 0.35 {
                    // Collars that carry the door.
                    for z in [0.74, 1.30, 1.80] {
                        b.cylinder(v3(-0.030, 0.0, z), v3(-0.030, 0.0, z + 0.07), 0.026, 18);
                        b.block(
                            v3(-0.030, -0.010, z + 0.008),
                            v3(0.004, 0.022, z + 0.062),
                            0.003,
                        );
                    }
                }
                let plate = Flat::new(v3(0.0, 0.0, ceiling), Vec3::NEG_X, Vec3::Y);
                let shape = Region::points(&[
                    (0.245, -0.008),
                    (0.245, 0.150),
                    (0.150, 0.190),
                    (0.030, 0.150),
                    (-0.030, 0.060),
                    (0.010, -0.050),
                    (0.150, -0.066),
                ]);
                b.plate(&plate, &shape, 0.010, 0.002);
                if b.detail > 0.6 {
                    b.set(Mat::Steel, 0x616161);
                    for (x, y) in [
                        (-0.215, 0.015),
                        (-0.215, 0.130),
                        (-0.090, -0.036),
                        (-0.050, 0.120),
                    ] {
                        round_head(b, v3(x, y, ceiling - 0.010), Vec3::NEG_Z, 0.007);
                    }
                }
            });
        });
        self.fixed("cab.barrier.strike", Level::Cab, |b| {
            b.within(frame, |b| strike(b, catch, bar));
        });
    }

    /// Clear panel, bolted to a piano hinge.  `panel` is in the frame of the
    /// closed panel.
    pub fn clear_shield(&mut self, frame: Affine3A, panel: ClearPanel) {
        let (lo, hi) = Region::points(panel.outline).bounds();
        let (center, half) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
        self.barrier(
            frame,
            -1.45,
            v3(center.x, 0.0, center.y),
            v3(half.x, 0.02, half.y),
            |b| polycarbonate(b, &panel),
        );
        let at = frame * panel.latch;
        let node = self.part("barrier.lever", Some(0), at, paddle);
        self.latch(
            node,
            keys(48, |t| {
                let open = ease(t, 0.02, LATCH * 0.85) - ease(t, LATCH * 1.4, LATCH * 2.2);
                (
                    v3(PULL * open, 0.0, 0.0),
                    Quat::from_rotation_y(0.10 * open),
                )
            }),
        );
        let foot = panel.latch.inverse().transform_point3(panel.foot);
        self.fixed("cab.barrier.bracket", Level::Cab, |b| {
            b.within(at, |b| bracket(b, foot));
        });
    }

    fn latch(&mut self, node: usize, path: Path) {
        self.m.drive(node, Input::Control("barrier".into()), path);
    }

    /// Door node with its control.
    fn barrier(
        &mut self,
        frame: Affine3A,
        angle: f32,
        center: Vec3,
        half: Vec3,
        f: impl Fn(&mut Builder),
    ) -> usize {
        let node = self.m.node("control.barrier", Some(0), frame);
        for &level in self.detail.levels() {
            if level <= Level::Near {
                self.m.mesh(node, level, |b| {
                    b.sky = 120;
                    f(b);
                });
            }
        }
        self.latch(node, swing(angle));
        self.control(
            "barrier",
            "Operator barrier",
            node,
            center,
            half,
            ControlKind::Switch { positions: 2 },
            Motion::None,
        );
        node
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animate::{Animator, Signals};
    use crate::bus::{Detail, build};
    use crate::model::VehicleModel;
    use rtd_core::vehicle::{Controls, VehicleState};

    fn bus(id: &str) -> VehicleModel {
        let spec = rtd_core::assets::load(&format!("vehicles/{id}.toml")).unwrap();
        build(&spec, Detail::Player)
    }

    /// Places of all nodes with the barrier at `open`.
    fn pose(m: &VehicleModel, open: f32) -> Vec<Affine3A> {
        let mut signals = Signals::default();
        signals.switches.insert("barrier".into(), open);
        Animator::new(m)
            .update(
                m,
                &VehicleState::default(),
                &Controls::default(),
                &signals,
                0.0,
            )
            .world(m)
    }

    #[test]
    fn the_latch_lets_go_before_the_door_moves() {
        for id in ["gillig-lf40-6000", "gillig-lf40-6500", "mci-d4500ct-3600"] {
            let m = bus(id);
            let [door, lever] = ["control.barrier", "barrier.lever"].map(|n| m.find(n).unwrap());
            let (shut, freed) = (pose(&m, 0.0), pose(&m, LATCH));
            assert!(shut[door].abs_diff_eq(freed[door], 1e-4), "{id}");
            assert!(!shut[lever].abs_diff_eq(freed[lever], 1e-3), "{id}");
            assert!(!shut[door].abs_diff_eq(pose(&m, 1.0)[door], 0.1), "{id}");
        }
    }

    #[test]
    fn the_door_swings_clear_of_everything() {
        for (id, solid) in [
            ("gillig-lf40-6000", vec![LOWER.to_vec(), sash()]),
            ("newflyer-xd60-9300", vec![LOWER.to_vec(), sash()]),
        ] {
            let m = bus(id);
            let door = m.find("control.barrier").unwrap();
            let solid: Vec<Region> = solid.iter().map(|p| Region::points(p)).collect();
            for step in 0..=20 {
                let world = pose(&m, step as f32 / 20.0);
                for name in [
                    "cab.farebox",
                    "cab.rail",
                    "cab.seat",
                    "cab.ledge",
                    "steering",
                ] {
                    let node = m.find(name).unwrap();
                    let to = world[door].inverse() * world[node];
                    for (_, mesh) in &m.nodes[node].meshes {
                        for p in &mesh.positions {
                            let p = to.transform_point3(*p);
                            let inside = (0.002..0.032).contains(&p.y)
                                && solid.iter().any(|r| r.contains(v2(p.x, p.z)));
                            assert!(!inside, "{id}: {name} at {p} in step {step}");
                        }
                    }
                }
            }
        }
    }
}
