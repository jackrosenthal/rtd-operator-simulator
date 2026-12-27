//! Furnishings: seats, poles, walls, ceilings, floors, and signs.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::LazyLock;

use glam::{Affine3A, Quat, Vec2, Vec3};
use rtd_passengers::{Interior, Seat, SeatKind};
use rtd_render::Image;

use crate::build::{Builder, fillet, rim};
use crate::canvas::{Align, Art, Atlas, Face, Uv};
use crate::palette::{Mat, Noise, texture_scale};
use crate::parts::{shift, turn_z, v2, v3};
use crate::patch::{Flat, Patch};
use crate::region::{Region, rounded_rect};
use crate::skin::SideLayout;

pub const STAINLESS: u32 = 0xe4e4e4;
const FITTING: u32 = 0x7d8184;
pub const YELLOW: u32 = 0xe9b61c;

/// Upholstered panel: a frame's x-y plane, bulging along z.
struct Pad {
    frame: Flat,
    half: Vec2,
    bulge: f32,
    /// Height of a cylindrical curl toward +y, e.g., the waterfall front of
    /// a cushion.
    curl: f32,
}

impl Pad {
    fn height(&self, p: Vec2) -> f32 {
        let q = (p / self.half).clamp(Vec2::NEG_ONE, Vec2::ONE);
        let dome = (1.0 - q.x.powi(4)) * (1.0 - q.y.powi(4));
        self.bulge * dome - self.curl * (q.y - 0.55).max(0.0).powi(2) * 5.0
    }
}

impl Patch for Pad {
    fn at(&self, p: Vec2) -> Vec3 {
        self.frame.0.transform_point3(p.extend(self.height(p)))
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        let e = 2e-3;
        let dx = self.at(p + Vec2::X * e) - self.at(p - Vec2::X * e);
        let dy = self.at(p + Vec2::Y * e) - self.at(p - Vec2::Y * e);
        dx.cross(dy).normalize()
    }

    fn knots(&self, _: Vec2, _: Vec2) -> [Vec<f32>; 2] {
        let k = |h: f32| [-0.85, -0.6, 0.0, 0.6, 0.85].map(|t| t * h).to_vec();
        [k(self.half.x), k(self.half.y)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatStyle {
    /// Upholstered insert in a gray molded shell, on the 6000s and 6300s.
    Molded,
    /// Plain blue cloth in the same shell, on the HOP's diesel buses.
    Blue,
    /// Insert in a stainless shell and tube frame.
    Stainless,
    /// Reclining high-back coach seat.
    Coach,
    /// Flat vinyl pad on a van's bench.
    Van,
    /// Hard plastic shell with a navy pad.
    Plastic,
}

impl SeatStyle {
    fn cloth(self) -> (Mat, u32) {
        match self {
            Self::Blue => (Mat::Satin, 0x2b3f86),
            Self::Plastic => (Mat::Satin, 0x232f58),
            Self::Van => (Mat::Satin, 0x2c4f4c),
            _ => (Mat::Fabric, 0xffffff),
        }
    }
}

/// One seat to place.  `Interior` gets the matching [`Seat`].
#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub seat: Seat,
    pub style: SeatStyle,
    /// Tube loop above the seat back.
    pub loop_grip: bool,
    /// Folded up, as when a wheelchair rides.
    pub width: f32,
}

/// Collects seats for the geometry and for `Interior` alike.
#[derive(Default)]
pub struct Seating {
    pub places: Vec<Place>,
}

impl Seating {
    #[allow(clippy::too_many_arguments)]
    /// Two seats side by side facing forward (or to the rear when `back`), the
    /// first beside the window.
    pub fn pair(
        &mut self,
        s: f32,
        side: f32,
        floor: f32,
        wall: f32,
        style: SeatStyle,
        kind: SeatKind,
        back: bool,
    ) {
        let w = if style == SeatStyle::Coach {
            0.475
        } else {
            0.445
        };
        let at = self.places.len() as u16;
        for k in 0..2u16 {
            self.places.push(Place {
                seat: Seat {
                    pos: v3(-s, side * (wall - w * (k as f32 + 0.5) - 0.02), floor),
                    facing: if back { PI } else { 0.0 },
                    kind,
                    window: k == 0,
                    beside: Some(at + 1 - k),
                },
                style,
                loop_grip: true,
                width: w,
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// `n` seats along a side wall, facing the aisle, from `s` to the rear.
    pub fn bench(
        &mut self,
        s: f32,
        n: u32,
        side: f32,
        floor: f32,
        wall: f32,
        style: SeatStyle,
        kind: SeatKind,
    ) {
        for k in 0..n {
            self.places.push(Place {
                seat: Seat {
                    pos: v3(-(s + 0.46 * (k as f32 + 0.5)), side * (wall - 0.31), floor),
                    facing: -side * FRAC_PI_2,
                    kind,
                    window: false,
                    beside: None,
                },
                style,
                loop_grip: false,
                width: 0.445,
            });
        }
    }

    /// Floor points below the aisle seats of the transverse pairs, each with the
    /// number of the row on that side.
    pub fn rows(&self) -> impl Iterator<Item = (usize, Vec3)> + '_ {
        let mut count = [0; 2];
        let aisle = |p: &&Place| p.loop_grip && !p.seat.window;
        self.places.iter().filter(aisle).map(move |p| {
            let at = p.seat.pos;
            let n = &mut count[usize::from(at.y > 0.0)];
            *n += 1;
            (*n - 1, at)
        })
    }

    /// Row across the rear, facing forward.
    pub fn rear_row(&mut self, s: f32, n: u32, floor: f32, wall: f32, style: SeatStyle) {
        let w = wall * 2.0 / n as f32;
        for k in 0..n {
            self.places.push(Place {
                seat: Seat {
                    pos: v3(-s, wall - w * (k as f32 + 0.5), floor),
                    facing: 0.0,
                    kind: SeatKind::Regular,
                    window: k == 0 || k == n - 1,
                    beside: None,
                },
                style,
                loop_grip: false,
                width: w.min(0.475),
            });
        }
    }

    pub fn fill(&self, out: &mut Interior) {
        out.seats = self.places.iter().map(|p| p.seat).collect();
    }

    pub fn build(&self, b: &mut Builder) {
        for (i, p) in self.places.iter().enumerate() {
            let xf = Affine3A::from_translation(p.seat.pos) * turn_z(p.seat.facing);
            if b.detail < 0.35 {
                b.within(xf, |b| seat_block(b, p));
                continue;
            }
            // Seats outnumber everything else, so spend less on each.
            let detail = b.detail;
            b.detail = if detail < 0.6 { 0.3 } else { detail };
            b.within(xf, |b| match p.style {
                SeatStyle::Coach => coach_seat(b, i, p),
                SeatStyle::Van => van_seat(b, p.width),
                _ => hopper_seat(b, i, p),
            });
            b.detail = detail;
        }
    }
}

/// Moves the last vertices' UVs, so that neighbors do not repeat a pattern.
fn vary(b: &mut Builder, start: usize, seed: usize) {
    let k = texture_scale(Mat::Fabric);
    let d = v2(seed as f32 * 0.377, seed as f32 * 0.213) * k;
    for uv in &mut b.mesh.uvs[start..] {
        *uv += d;
    }
    fade(b, start, seed);
}

/// Wears the cloth of the last vertices, by a different amount for each seat.
pub fn fade(b: &mut Builder, start: usize, seed: usize) {
    let mut rng = Noise::new(seed as u32 * 7 + 3);
    let shade = 1.0 - 0.38 * rng.unit().powi(2);
    // Old cloth browns as it darkens.
    let tint = [1.0, 0.97, 0.90].map(|c| (255.0 * shade * (c + (1.0 - c) * shade)) as u8);
    for c in &mut b.mesh.colors[start..] {
        *c = [tint[0], tint[1], tint[2], 255];
    }
}

/// Stand-in for a seat seen through a window.
fn seat_block(b: &mut Builder, p: &Place) {
    let h = p.width * 0.48;
    let top = if p.style == SeatStyle::Coach {
        1.12
    } else {
        0.92
    };
    let (mat, color) = p.style.cloth();
    b.set(mat, color);
    b.block(v3(-0.20, -h, 0.36), v3(0.22, h, 0.45), 0.0);
    b.block(v3(-0.27, -h, 0.42), v3(-0.19, h, top), 0.0);
}

fn hopper_seat(b: &mut Builder, seed: usize, p: &Place) {
    let w = p.width;
    let h = w * 0.5;
    let (shell_mat, shell) = match p.style {
        SeatStyle::Stainless => (Mat::Steel, 0xd2d0ca),
        SeatStyle::Plastic => (Mat::Satin, 0x2a3866),
        _ => (Mat::Satin, 0x85898c),
    };
    let (cloth, color) = p.style.cloth();
    let segs = b.segs(5, 2);
    // Cushion: local x is the seat's left, and local y the front.
    let tilt = Quat::from_rotation_y(-0.07);
    let seat = Affine3A::from_rotation_translation(tilt, v3(0.0, 0.0, 0.435));
    b.within(seat, |b| {
        let frame = Flat::new(Vec3::ZERO, Vec3::NEG_Y, Vec3::X);
        let d = v2(h, 0.215);
        let pan = Region::polygon(rounded_rect(-d, d, [0.05, 0.05, 0.13, 0.13], segs));
        let top = Pad {
            frame,
            half: d,
            bulge: 0.012,
            curl: 0.03,
        };
        b.set(shell_mat, shell);
        b.sheet(&top, &pan, 0.0, rim(0.004, 0.03));
        let under = Flat::new(v3(0.0, 0.0, -0.022), Vec3::Y, Vec3::X);
        b.sheet(&under, &mirror_x(&pan), 0.0, rim(0.0, 0.0));
        let e = d - Vec2::splat(0.018);
        let pad = Region::polygon(rounded_rect(-e, e, [0.04, 0.04, 0.115, 0.115], segs));
        b.set(cloth, color);
        let start = b.mesh.uvs.len();
        b.sheet(&top, &pad, 0.016, rim(0.008, 0.016));
        if cloth == Mat::Fabric {
            vary(b, start, seed);
        }
    });
    // Back: narrower at the shoulders.
    let lean =
        Affine3A::from_rotation_translation(Quat::from_rotation_y(-0.20), v3(-0.20, 0.0, 0.43));
    b.within(lean, |b| {
        let frame = Flat::new(Vec3::ZERO, Vec3::Y, Vec3::Z);
        let shape = |k: f32| {
            let (a, t) = (h - k, 0.52 - k);
            let pts = [
                v3(-a, 0.02 + k, 0.0),
                v3(-a, 0.27, 0.0),
                v3(-a * 0.74, t, 0.0),
                v3(a * 0.74, t, 0.0),
                v3(a, 0.27, 0.0),
                v3(a, 0.02 + k, 0.0),
            ];
            // Rounds all corners by closing the loop at the bottom's middle.
            let mut ring = vec![v3(0.0, 0.02 + k, 0.0)];
            ring.extend(pts);
            ring.push(v3(0.0, 0.02 + k, 0.0));
            let mut c: Vec<Vec2> = fillet(&ring, 0.07, segs)
                .into_iter()
                .map(|p| p.truncate())
                .collect();
            c.pop();
            Region::polygon(c.into_iter().rev())
        };
        let front = Pad {
            frame,
            half: v2(h, 0.27),
            bulge: 0.0,
            curl: 0.0,
        };
        let up = shift(0.0, 0.0, 0.26);
        b.within(up, |b| {
            let drop =
                |r: Region| Region::polygon(r.shapes[0][0].iter().map(|p| *p - v2(0.0, 0.26)));
            b.set(shell_mat, shell);
            let outer = drop(shape(0.0));
            b.sheet(&front, &outer, 0.006, rim(0.004, 0.02));
            let back = Pad {
                frame: Flat::new(v3(-0.014, 0.0, 0.0), Vec3::NEG_Y, Vec3::Z),
                half: v2(h, 0.27),
                bulge: -0.010,
                curl: 0.0,
            };
            b.sheet(&back, &mirror_x(&outer), 0.0, rim(0.0, 0.0));
            let pad = Pad {
                bulge: 0.014,
                ..front
            };
            b.set(cloth, color);
            let start = b.mesh.uvs.len();
            b.sheet(&pad, &drop(shape(0.018)), 0.018, rim(0.008, 0.016));
            if cloth == Mat::Fabric {
                vary(b, start, seed + 31);
            }
        });
        if p.loop_grip {
            b.set(Mat::Steel, STAINLESS);
            let y = h - 0.012;
            let path = fillet(
                &[
                    v3(-0.018, -y, 0.02),
                    v3(-0.022, -y, 0.34),
                    v3(-0.030, -y * 0.80, 0.625),
                    v3(-0.030, y * 0.80, 0.625),
                    v3(-0.022, y, 0.34),
                    v3(-0.018, y, 0.02),
                ],
                0.075,
                5,
            );
            b.tube(&path, 0.0125, 10);
            b.rail(&[v3(-0.03, -y * 0.75, 0.625), v3(-0.03, y * 0.75, 0.625)]);
        }
    });
    // Arm below the shell.
    b.set(Mat::Steel, 0xb9b7b0);
    b.block(
        v3(-0.20, -h * 0.55, 0.365),
        v3(0.15, -h * 0.40, 0.412),
        0.004,
    );
    b.block(v3(-0.20, h * 0.40, 0.365), v3(0.15, h * 0.55, 0.412), 0.004);
}

fn mirror_x(r: &Region) -> Region {
    Region::polygon(r.shapes[0][0].iter().map(|p| v2(-p.x, p.y)))
}

/// High-back seat, covered in fabric on both sides, with a swing-up armrest
/// and a handle at the aisle.
fn coach_seat(b: &mut Builder, seed: usize, p: &Place) {
    let h = p.width * 0.5;
    let segs = b.segs(4, 1);
    let fine = b.detail > 0.35;
    let d = v2(h - 0.004, 0.235);
    let start = b.mesh.uvs.len();
    b.set(Mat::Fabric, 0xffffff);
    b.sheet(
        &Pad {
            frame: Flat::new(v3(0.01, 0.0, 0.40), Vec3::NEG_Y, Vec3::X),
            half: d,
            bulge: 0.03,
            curl: 0.06,
        },
        &Region::rounded(-d, d, 0.05, segs),
        0.05,
        rim(0.025, 0.13),
    );
    vary(b, start, seed);
    let lean =
        Affine3A::from_rotation_translation(Quat::from_rotation_y(-0.20), v3(-0.22, 0.0, 0.40));
    let height = 0.74;
    b.within(lean, |b| {
        let half = v2(h - 0.004, height * 0.5);
        // The sides narrow above the cushion, and widen at the shoulders.
        let waist = |t: f32| half.x * (1.0 - 0.07 * (1.0 - (t * 2.2).abs().min(1.0)).powi(2));
        let mut right: Vec<Vec2> = (0..=4)
            .map(|i| i as f32 / 4.0 * 1.4 - 0.8)
            .map(|t| v2(waist(t), t * half.y))
            .collect();
        right.extend([
            v2(half.x * 0.97, half.y * 0.82),
            v2(half.x * 0.86, half.y * 0.965),
            v2(half.x * 0.55, half.y),
        ]);
        let mut ring = vec![v2(half.x * 0.96, -half.y)];
        ring.extend(&right);
        ring.extend(right.iter().rev().map(|q| v2(-q.x, q.y)));
        ring.push(v2(-half.x * 0.96, -half.y));
        let shape = Region::polygon(ring);
        let front = Pad {
            frame: Flat::new(v3(0.0, 0.0, half.y), Vec3::Y, Vec3::Z),
            half,
            bulge: 0.030,
            curl: 0.0,
        };
        let start = b.mesh.uvs.len();
        b.set(Mat::Fabric, 0xffffff);
        b.sheet(&front, &shape, 0.050, rim(0.022, 0.06));
        let back = Pad {
            frame: Flat::new(v3(-0.055, 0.0, half.y), Vec3::NEG_Y, Vec3::Z),
            half,
            bulge: 0.012,
            curl: 0.0,
        };
        b.sheet(&back, &shape, 0.0, rim(0.022, 0.06));
        vary(b, start, seed + 17);
        if p.loop_grip && !p.seat.window {
            // The aisle lies on the side away from the wall.
            let side = -p.seat.pos.y.signum();
            b.set(Mat::Satin, 0x8b8782);
            let z = height - 0.03;
            b.rail(&[
                v3(-0.03, side * h * 0.75, z + 0.087),
                v3(-0.03, side * h * 0.15, z + 0.094),
            ]);
            b.tube(
                &fillet(
                    &[
                        v3(-0.02, side * h * 0.92, z - 0.03),
                        v3(-0.03, side * h * 0.86, z + 0.085),
                        v3(-0.03, side * h * 0.05, z + 0.095),
                        v3(-0.02, side * h * 0.0, z),
                    ],
                    0.055,
                    segs + 1,
                ),
                0.0135,
                8,
            );
        }
    });
    if !fine {
        return;
    }
    if p.loop_grip && !p.seat.window {
        let side = -p.seat.pos.y.signum();
        let y = side * (h + 0.012);
        b.set(Mat::Satin, 0x47494d);
        // Stowed armrest, upright beside the back, on a round pivot.
        b.cylinder(
            v3(-0.13, y - 0.02, 0.60),
            v3(-0.13, y + 0.02, 0.60),
            0.038,
            14,
        );
        b.pipe(
            &[
                v3(-0.13, y, 0.60),
                v3(-0.17, y, 0.72),
                v3(-0.215, y, 0.86),
                v3(-0.235, y, 0.98),
            ],
            &[
                v2(-0.019, -0.026),
                v2(0.019, -0.026),
                v2(0.019, 0.026),
                v2(-0.019, 0.026),
            ],
            false,
        );
        b.set(Mat::Satin, 0xa9abac);
        b.block(
            v3(-0.262, y - 0.022, 0.955),
            v3(-0.205, y + 0.022, 1.055),
            0.014,
        );
        b.set(Mat::Satin, 0x47494d);
        b.block(
            v3(-0.18, y - 0.014, 0.31),
            v3(-0.08, y + 0.014, 0.60),
            0.012,
        );
    }
    b.set(Mat::Satin, 0x2c2d30);
    b.block(v3(-0.22, -h * 0.94, 0.28), v3(0.18, h * 0.94, 0.34), 0.01);
    if p.loop_grip && !p.seat.window {
        // One pedestal carries the pair, on a track in the floor.
        b.block(v3(-0.10, -0.03, 0.02), v3(0.04, 0.03, 0.30), 0.012);
        b.block(v3(-0.24, -0.035, 0.0), v3(0.18, 0.035, 0.025), 0.008);
    }
}

fn van_seat(b: &mut Builder, w: f32) {
    let h = w * 0.5;
    let segs = b.segs(4, 1);
    let (front, back) = (0x34383b, 0x2c4f4c);
    for (lean, z, half) in [
        (-FRAC_PI_2, 0.40, v2(h - 0.004, 0.21)),
        (-0.18, 0.46, v2(h - 0.004, 0.33)),
    ] {
        let xf =
            Affine3A::from_rotation_translation(Quat::from_rotation_y(lean), v3(-0.21, 0.0, z));
        b.within(xf, |b| {
            let pad = |k: f32, bulge: f32| Pad {
                frame: Flat::new(v3(0.0, 0.0, half.y), Vec3::Y, Vec3::Z),
                half: half * k,
                bulge,
                curl: 0.0,
            };
            let shape = |d: f32| {
                let e = half - Vec2::splat(d);
                Region::rounded(-e, e, 0.07 - d * 0.5, segs)
            };
            // Side bolsters around a softer middle.
            b.set(Mat::Satin, back);
            b.sheet(&pad(1.0, 0.012), &shape(0.0), 0.05, rim(0.018, 0.10));
            b.set(Mat::Satin, front);
            b.sheet(&pad(1.0, 0.022), &shape(0.045), 0.058, rim(0.010, 0.012));
            if b.detail > 0.6 {
                b.set(Mat::Matte, 0x1f2224);
                for y in [-0.35, 0.10] {
                    let y = y * half.y;
                    b.sheet(
                        &pad(1.0, 0.022),
                        &Region::rect(v2(-h + 0.06, y - 0.002), v2(h - 0.06, y + 0.002)),
                        0.0695,
                        rim(0.0, 0.0),
                    );
                }
            }
            b.set(Mat::Satin, back);
            b.sheet(
                &Flat::new(v3(-0.05, 0.0, half.y), Vec3::NEG_Y, Vec3::Z),
                &shape(0.0),
                0.0,
                rim(0.0, 0.0),
            );
        });
    }
    if b.detail > 0.35 {
        b.set(Mat::Matte, 0x2a2b2d);
        b.block(v3(-0.16, -0.025, 0.0), v3(0.12, 0.025, 0.33), 0.008);
    }
}

/// Foot and post that carry a pair of transverse seats at the aisle.
pub fn seat_foot(b: &mut Builder, at: Vec3, height: f32) {
    b.within(Affine3A::from_translation(at), |b| {
        b.set(Mat::Steel, 0xa8a69f);
        b.tube(&[v3(0.0, 0.0, 0.03), v3(-0.03, 0.0, height)], 0.024, 10);
        b.set(Mat::Alloy, 0xb0aea8);
        b.block(v3(-0.13, -0.035, 0.0), v3(0.13, 0.035, 0.034), 0.014);
    });
}

/// Vertical or bent grab pole.
pub fn pole(b: &mut Builder, points: &[Vec3], bend: f32) {
    b.set(Mat::Steel, STAINLESS);
    grab(b, points, bend);
}

pub fn yellow_pole(b: &mut Builder, points: &[Vec3], bend: f32) {
    b.set(Mat::Satin, YELLOW);
    grab(b, points, bend);
}

fn grab(b: &mut Builder, points: &[Vec3], bend: f32) {
    let path = if points.len() > 2 {
        fillet(points, bend, 5)
    } else {
        points.to_vec()
    };
    b.tube(&path, 0.0175, 12);
    b.rail(points);
}

/// Pole clamped to the grip of a seat or a barrier at the first point.
pub fn grip_pole(b: &mut Builder, points: &[Vec3], bend: f32) {
    let foot = points[0];
    fitting(b, foot - Vec3::Z * 0.05, foot + Vec3::Z * 0.10, 0.028);
    pole(b, points, bend);
}

/// Gray sleeve that joins a pole to a rail, a loop, or the ceiling.
pub fn fitting(b: &mut Builder, a: Vec3, c: Vec3, radius: f32) {
    if b.detail < 0.35 {
        return;
    }
    b.set(Mat::Satin, FITTING);
    let h = a.distance(c);
    b.lathe(
        a,
        c - a,
        &[
            (0.0, 0.0),
            (radius * 0.86, 0.0),
            (radius, 0.006),
            (radius, h - 0.012),
            (radius * 0.8, h),
            (0.0, h),
        ],
        12,
    );
}

/// Gray loop which hangs `length` below a rail or a ceiling at `at`.
pub fn strap(b: &mut Builder, at: Vec3, length: f32) {
    b.rail(&[at + v3(0.0, -0.04, -length), at + v3(0.0, 0.04, -length)]);
    if b.detail < 0.35 {
        return;
    }
    b.within(Affine3A::from_translation(at), |b| {
        b.set(Mat::Steel, STAINLESS);
        b.block(v3(-0.012, -0.022, -0.045), v3(0.012, 0.022, 0.020), 0.005);
        let path = fillet(
            &[
                v3(0.0, 0.0, -0.035),
                v3(0.0, -0.058, -0.78 * length),
                v3(0.0, -0.042, -length),
                v3(0.0, 0.042, -length),
                v3(0.0, 0.058, -0.78 * length),
                v3(0.0, 0.0, -0.035),
            ],
            0.045,
            4,
        );
        b.set(Mat::Matte, 0x8f918f);
        b.tube(&path, 0.007, 8);
    });
}

/// Yellow stop-request cord, sagging between brackets.
pub fn cord(b: &mut Builder, points: &[Vec3]) {
    if b.detail < 0.35 {
        return;
    }
    for w in points.windows(2) {
        let path: Vec<Vec3> = (0..=6)
            .map(|i| {
                let t = i as f32 / 6.0;
                w[0].lerp(w[1], t) - Vec3::Z * (0.028 * 4.0 * t * (1.0 - t))
            })
            .collect();
        b.set(Mat::Satin, 0xf2c81e);
        b.tube(&path, 0.0035, 6);
    }
    b.set(Mat::Satin, 0x26272a);
    for &p in points {
        b.block(p - Vec3::splat(0.011), p + Vec3::splat(0.011), 0.003);
    }
}

/// Raised panel hung between two poles.
pub fn stub_wall(b: &mut Builder, min: Vec3, max: Vec3, color: u32) {
    b.set(Mat::Satin, color);
    b.block(min, max, 0.004);
    b.set(Mat::Steel, STAINLESS);
    let along_x = max.x - min.x > max.y - min.y;
    let c = (min + max) * 0.5;
    let ends = if along_x {
        [v3(min.x, c.y, 0.0), v3(max.x, c.y, 0.0)]
    } else {
        [v3(c.x, min.y, 0.0), v3(c.x, max.y, 0.0)]
    };
    for z in [min.z, max.z] {
        b.tube(&[ends[0].with_z(z), ends[1].with_z(z)], 0.0145, 10);
    }
}

/// Wheelchair barrier: padded gray panel with belts, in the y-z plane, facing
/// +x.  The origin is the floor below the center.
pub fn wheelchair_barrier(b: &mut Builder, side: f32) {
    let f = Flat::new(v3(0.012, 0.0, 0.0), Vec3::Y, Vec3::Z);
    let shape = Region::polygon(rounded_rect(
        v2(-0.42, 0.36),
        v2(0.42, 1.0),
        if side > 0.0 {
            [0.14, 0.03, 0.03, 0.06]
        } else {
            [0.03, 0.14, 0.06, 0.03]
        },
        b.segs(6, 2),
    ));
    b.set(Mat::Satin, 0x7b7f82);
    b.sheet(&f, &shape, 0.0, rim(0.012, 0.03));
    let back = Flat::new(v3(-0.02, 0.0, 0.0), Vec3::NEG_Y, Vec3::Z);
    b.sheet(&back, &mirror_x(&shape), 0.0, rim(0.006, 0.02));
    if b.detail < 0.35 {
        return;
    }
    let inner = side * -0.26;
    b.set(Mat::Steel, 0xb4b2ab);
    for y in [-0.24, 0.24] {
        b.block(v3(-0.035, y - 0.03, 0.03), v3(0.005, y + 0.03, 0.40), 0.006);
        b.set(Mat::Alloy, 0xa9a7a0);
        b.block(v3(-0.14, y - 0.035, 0.0), v3(0.10, y + 0.035, 0.034), 0.014);
        b.set(Mat::Steel, 0xb4b2ab);
    }
    // Recessed handle, belts over the hooks, and the lap belt.
    b.set(Mat::Chrome, 0xd8d8d8);
    b.sheet(
        &f,
        &Region::rounded(v2(inner - 0.075, 0.78), v2(inner + 0.075, 0.91), 0.012, 3),
        0.004,
        rim(0.002, 0.004),
    );
    b.set(Mat::Matte, 0x1a1a1c);
    b.sheet(
        &f,
        &Region::rect(v2(inner - 0.055, 0.80), v2(inner + 0.02, 0.89)),
        0.0055,
        rim(0.0, 0.0),
    );
    for k in [0.0, 0.07] {
        let y = side * 0.03 + k;
        b.set(Mat::Matte, 0x1a1a1c);
        b.tube(
            &fillet(
                &[
                    v3(-0.02, y, 0.99),
                    v3(0.0, y, 1.025),
                    v3(0.03, y, 1.0),
                    v3(0.03, y, 0.94),
                ],
                0.015,
                3,
            ),
            0.007,
            8,
        );
        b.set(Mat::Matte, 0xb3252a);
        ribbon(
            b,
            v3(0.03, y, 0.95),
            v3(0.035, y + if k > 0.0 { 0.10 } else { -0.12 }, 0.38),
            0.045,
        );
    }
    b.set(Mat::Matte, 0x18181a);
    ribbon(
        b,
        v3(0.02, inner, 0.66),
        v3(0.04, inner + 0.06 * side, 0.33),
        0.045,
    );
    b.set(Mat::Steel, 0xc4c2bc);
    b.block(
        v3(0.0, inner - 0.05, 0.27),
        v3(0.10, inner + 0.05, 0.36),
        0.01,
    );
}

/// Grip on top of a [`wheelchair_barrier`], toward the aisle.
pub fn barrier_grip(b: &mut Builder, side: f32) {
    let at = |y: f32, z: f32| v3(-0.004, side * y, z);
    let path = [
        at(-0.38, 0.97),
        at(-0.36, 1.15),
        at(-0.04, 1.15),
        at(-0.02, 0.97),
    ];
    pole(b, &path, 0.08);
}

/// Belt webbing between two points, facing +x.
fn ribbon(b: &mut Builder, a: Vec3, c: Vec3, width: f32) {
    let d = (c - a).normalize();
    let side = Vec3::X.cross(d).normalize() * width * 0.5;
    let n = 0.0012 * Vec3::X;
    b.quad([a - side + n, c - side + n, c + side + n, a + side + n]);
    b.quad([a + side - n, c + side - n, c - side - n, a - side - n]);
}

/// Black molded cover over a front wheel, from `s0` to `s1`, against the wall
/// at `wall`, `deep` toward the aisle.
pub fn wheel_box(
    b: &mut Builder,
    side: f32,
    s: [f32; 2],
    z: [f32; 2],
    wall: f32,
    deep: f32,
    color: u32,
) {
    let (y0, y1) = (side * wall, side * (wall - deep));
    b.set(Mat::Satin, color);
    // Open toward the wheel, which reaches into the cover.
    let r = 0.05_f32.min((z[1] - z[0]) * 0.4);
    let segs = b.segs(4, 1);
    let mut section = vec![v2(y1, z[0])];
    section.extend((0..=segs).map(|i| {
        let a = FRAC_PI_2 * i as f32 / segs as f32;
        v2(y1 + side * r * (1.0 - a.cos()), z[1] - r * (1.0 - a.sin()))
    }));
    section.push(v2(y0, z[1]));
    extrude(b, &section, [-s[1], -s[0]], v2(0.0, z[1] + 1.0));
    section.push(v2(y0, z[0]));
    let end = Region::polygon(section);
    for (x, flip) in [(-s[0], 1.0), (-s[1], -1.0)] {
        let f = Flat::new(v3(x, 0.0, 0.0), Vec3::Y * flip, Vec3::Z);
        b.sheet(&f, &end.map(|q| v2(q.x * flip, q.y)), 0.0, rim(0.0, 0.0));
    }
    b.set(Mat::Steel, 0xb9b7b0);
    let y = y1 - side * 0.002;
    b.block(
        v3(-s[1] + 0.03, y.min(y - side * 0.004), z[0]),
        v3(-s[0] - 0.03, y.max(y - side * 0.004), z[0] + 0.13),
        0.0,
    );
}

/// Housing over a front wheel: vinyl over steel, with the top set back from
/// the aisle, and a slope to the rear.  Returns the slope's center and
/// normal.
pub fn front_housing(
    b: &mut Builder,
    side: f32,
    s: [f32; 2],
    z: [f32; 2],
    wall: f32,
) -> (Vec3, Vec3) {
    let knee = z[1] - 0.25;
    let (y0, y1) = (side * (wall - 0.64), side * wall);
    let low = |z: f32| {
        [
            v3(-s[0], y0, z),
            v3(-s[1], y0, z),
            v3(-s[1], y1, z),
            v3(-s[0], y1, z),
        ]
    };
    let top = [
        v3(-s[0] - 0.05, y0 + side * 0.11, z[1]),
        v3(-s[1] + 0.27, y0 + side * 0.11, z[1]),
        v3(-s[1] + 0.27, y1, z[1]),
        v3(-s[0] - 0.05, y1, z[1]),
    ];
    let split = z[0] + 0.33;
    b.set(Mat::Steel, 0x9c9a94);
    ring(b, side, &low(z[0]), &low(split));
    b.set(Mat::Satin, 0x232427);
    ring(b, side, &low(split), &low(knee));
    ring(b, side, &low(knee), &top);
    b.quad(if side > 0.0 {
        [top[1], top[0], top[3], top[2]]
    } else {
        top
    });
    let (l, u) = (low(knee), top);
    let n = (u[1] - l[1]).cross(l[2] - l[1]).normalize() * -side;
    ((l[1] + l[2] + u[1] + u[2]) * 0.25, n)
}

fn ring(b: &mut Builder, side: f32, lower: &[Vec3; 4], upper: &[Vec3; 4]) {
    // Aisle, rear, and front.
    for (i, k) in [(0, 1), (1, 2), (3, 0)] {
        let q = [lower[i], lower[k], upper[k], upper[i]];
        b.quad(if side > 0.0 {
            [q[1], q[0], q[3], q[2]]
        } else {
            q
        });
    }
}

/// Floor covering.  `z` is the top.
pub fn floor(b: &mut Builder, region: &Region, z: f32, color: u32) {
    b.set(Mat::Floor, color);
    let f = Flat::new(v3(0.0, 0.0, z), Vec3::X, Vec3::Y);
    b.sheet(&f, region, 0.0, rim(0.0, 0.0));
    if b.detail > 0.9 {
        b.set(Mat::Scuffs, 0xffffff);
        b.sheet(&f, region, 0.002, rim(0.0, 0.0));
    }
}

/// Riser and nosing at `s`, between `y` limits, rising toward the rear.
pub fn step(b: &mut Builder, s: f32, y: [f32; 2], z: [f32; 2], label: bool) {
    b.set(Mat::Floor, 0x8f9496);
    let q = |y: f32, z: f32| v3(-s, y, z);
    b.quad([q(y[0], z[0]), q(y[1], z[0]), q(y[1], z[1]), q(y[0], z[1])]);
    if b.detail > 0.9 {
        b.set(Mat::Scuffs, 0xffffff);
        let q = |y: f32, z: f32| q(y, z) + Vec3::X * 0.002;
        b.quad([q(y[0], z[0]), q(y[1], z[0]), q(y[1], z[1]), q(y[0], z[1])]);
    }
    // Feet scuff the paint.
    b.set(Mat::Rubber, YELLOW);
    b.block(
        v3(-s - 0.045, y[0], z[1] - 0.035),
        v3(-s + 0.006, y[1], z[1] + 0.003),
        0.003,
    );
    if label && b.detail > 0.35 {
        let c = (y[0] + y[1]) * 0.5;
        sign(
            b,
            "step",
            v3(-s + 0.002, c, (z[0] + z[1]) * 0.5 - 0.012),
            Vec3::X,
            v2((y[1] - y[0]).min(0.55) * 0.92, 0.075),
        );
    }
}

/// Black louvered return-air grille, facing +x.
pub fn louvers(b: &mut Builder, center: Vec3, size: Vec2) {
    let h = size * 0.5;
    b.within(Affine3A::from_translation(center), |b| {
        b.set(Mat::Matte, 0x0d0d0e);
        let f = Flat::new(Vec3::ZERO, Vec3::Y, Vec3::Z);
        let outer = Region::rounded(-h, h, 0.02, 2);
        b.sheet(&f, &outer, 0.0, rim(0.0, 0.0));
        b.set(Mat::Satin, 0x1f2022);
        let hole = Region::rect(-h + Vec2::splat(0.03), h - Vec2::splat(0.03));
        b.sheet(&f, &outer.minus(&hole), 0.022, rim(0.003, 0.022));
        if b.detail > 0.35 {
            let n = ((size.y - 0.08) / 0.028) as i32;
            for i in 0..n {
                let z = -h.y + 0.045 + 0.028 * i as f32;
                for (y0, y1) in [
                    (-h.x + 0.03, -h.x * 0.34),
                    (-h.x * 0.32, h.x * 0.32),
                    (h.x * 0.34, h.x - 0.03),
                ] {
                    b.quad([
                        v3(0.018, y0, z),
                        v3(0.018, y1, z),
                        v3(0.004, y1, z + 0.02),
                        v3(0.004, y0, z + 0.02),
                    ]);
                }
            }
        }
    });
}

/// Red handle that releases an emergency window, on the wall side `side`.
pub fn window_release(b: &mut Builder, at: Vec3, side: f32) {
    if b.detail < 0.6 {
        return;
    }
    b.set(Mat::Satin, 0xc4242a);
    let y = |d: f32| at.y - side * d;
    b.block(
        v3(at.x - 0.014, y(0.0).min(y(0.02)), at.z - 0.09),
        v3(at.x + 0.014, y(0.0).max(y(0.02)), at.z + 0.09),
        0.006,
    );
    b.block(
        v3(at.x - 0.02, y(0.0).min(y(0.034)), at.z + 0.05),
        v3(at.x + 0.02, y(0.0).max(y(0.034)), at.z + 0.09),
        0.008,
    );
}

/// Sign from the shared atlas, centered on `at` and facing `normal`.
pub fn sign(b: &mut Builder, name: &str, at: Vec3, normal: Vec3, size: Vec2) {
    let Some(&(uv, _)) = SIGNS.1.get(name) else {
        panic!("no sign named {name}");
    };
    let up = if normal.z.abs() > 0.9 {
        Vec3::X
    } else {
        Vec3::Z
    };
    // Seen from the front, right is `up x normal`.
    let right = up.cross(normal).normalize() * size.x * 0.5;
    let up = normal.cross(right).normalize() * size.y * 0.5;
    b.set(Mat::Sign, 0xffffff);
    let o = at + normal * 0.0015;
    b.picture(
        [
            o - right - up,
            o + right - up,
            o + right + up,
            o - right + up,
        ],
        uv,
    );
}

/// Sign on a flat patch, with the lower-left corner at the patch's origin.
pub fn flat_sign(b: &mut Builder, name: &str, on: &Flat, size: Vec2) {
    b.set(Mat::Sign, 0xffffff);
    picture(b, on, size, SIGNS.1[name].0);
}

/// Picture on a flat patch, in the present material.
pub fn picture(b: &mut Builder, on: &Flat, size: Vec2, uv: Uv) {
    b.within(on.0, |b| {
        b.picture(
            [
                Vec3::ZERO,
                v3(size.x, 0.0, 0.0),
                v3(size.x, size.y, 0.0),
                v3(0.0, size.y, 0.0),
            ],
            uv,
        );
    });
}

/// Sign bent onto a surface given by `at`, over 0..1 in both directions from
/// the lower-left corner.
pub fn bent_sign(b: &mut Builder, name: &str, rows: u32, at: impl Fn(f32, f32) -> Vec3) {
    let [a, c] = SIGNS.1[name].0;
    b.set(Mat::Sign, 0xffffff);
    let n = rows as usize;
    let grid: Vec<Vec<Vec3>> = (0..=n)
        .map(|i| {
            let v = i as f32 / n as f32;
            vec![at(0.0, v), at(1.0, v)]
        })
        .collect();
    b.grid(&grid, |i, j| {
        v2(
            a.x + (c.x - a.x) * j as f32,
            c.y + (a.y - c.y) * i as f32 / n as f32,
        )
    });
}

/// Size in meters of a sign in the atlas.
pub fn sign_size(name: &str) -> Vec2 {
    SIGNS.1[name].1
}

pub const ADS: [&str; 6] = [
    "ad.museum",
    "ad.library",
    "ad.credit",
    "ad.orchard",
    "ad.coat",
    "ad.jobs",
];

/// Sweeps the cross-section `(y, z)` between two values of x.  The visible
/// side is toward `eye`, a point `(y, z)` inside the vehicle.
pub fn extrude(b: &mut Builder, section: &[Vec2], x: [f32; 2], eye: Vec2) {
    let n = section.len();
    let across = |i: usize| {
        let d = section[(i + 1).min(n - 1)] - section[i.saturating_sub(1)];
        v2(-d.y, d.x).normalize()
    };
    let flip = across(n / 2).dot(eye - section[n / 2]) < 0.0;
    let steps = (((x[1] - x[0]).abs() / 1.5).ceil() * b.detail).max(1.0) as u32;
    let base = b.mesh.positions.len() as u32;
    let mut run = 0.0;
    for i in 0..n {
        if i > 0 {
            run += section[i].distance(section[i - 1]);
        }
        let m = if flip { -across(i) } else { across(i) };
        for k in 0..=steps {
            let at = x[0] + (x[1] - x[0]) * k as f32 / steps as f32;
            b.vertex(
                v3(at, section[i].x, section[i].y),
                v3(0.0, m.x, m.y),
                v2(at, run),
            );
        }
    }
    let w = steps + 1;
    let mut idx = Vec::new();
    // The section's direction crossed with +x points along `across`.
    let same = (x[1] > x[0]) != flip;
    for i in 0..n as u32 - 1 {
        for k in 0..steps {
            let a = base + i * w + k;
            let (c, d) = (a + 1, a + w);
            if same {
                idx.extend([a, d + 1, d, a, c, d + 1]);
            } else {
                idx.extend([a, d, d + 1, a, d + 1, c]);
            }
        }
    }
    b.faces(&idx);
}

/// Ceiling of a transit bus: light strips above the windows, coves that hold
/// advertisements, and a flat center.
#[derive(Clone, Copy, Debug)]
pub struct Ceiling {
    /// Body x of the front and rear ends.
    pub x: [f32; 2],
    /// Top of the side walls.
    pub wall: Vec2,
    /// Inner edge of the light strip.
    pub light: Vec2,
    /// Inner edge of the cove.
    pub cove: Vec2,
    pub top: f32,
}

impl Ceiling {
    const PANEL: u32 = 0xeeeeea;

    fn cove_at(&self, t: f32) -> Vec2 {
        let (a, c) = (self.light, self.cove);
        let bend = v2(a.x - (a.x - c.x) * 0.35, c.y - 0.01);
        let u = 1.0 - t;
        a * u * u + bend * 2.0 * t * u + c * t * t
    }

    /// Height of the center at `y`.
    fn under(&self, y: f32) -> f32 {
        self.top + (self.cove.y - self.top) * (y.abs() / self.cove.x).min(1.0)
    }

    pub fn build(&self, b: &mut Builder, ads: usize) {
        let eye = v2(0.0, 1.4);
        for side in [1.0f32, -1.0] {
            let f = |p: Vec2| v2(p.x * side, p.y);
            let e = v2(eye.x, eye.y);
            b.set(Mat::Satin, Self::PANEL);
            let lip = self.wall.lerp(self.light, 0.22);
            extrude(b, &[f(self.wall), f(lip)], self.x, e);
            let cove: Vec<Vec2> = (0..=5).map(|i| f(self.cove_at(i as f32 / 5.0))).collect();
            extrude(b, &cove, self.x, e);
            extrude(b, &[f(self.cove), v2(0.0, self.top)], self.x, e);
            if b.detail < 0.6 {
                continue;
            }
            // Rails which hold the lower and upper edges of the advertisements.
            b.set(Mat::Satin, 0xb9bbb9);
            for t in [0.03, 0.97] {
                let p = self.cove_at(t);
                let d = (self.cove_at(t + 0.03) - self.cove_at(t - 0.03)).normalize();
                let drop = v2(-0.3, -0.95) * 0.007;
                let rail = [
                    p - d * 0.011,
                    p - d * 0.007 + drop,
                    p + d * 0.007 + drop,
                    p + d * 0.011,
                ];
                extrude(b, &rail.map(f), self.x, e);
            }
            // Seams of the panels, and advertisements in every other panel.
            let count = ((self.x[0] - self.x[1]).abs() / 1.18) as usize;
            for i in 0..count {
                let x0 = self.x[0] - 0.1 - 1.18 * i as f32;
                if x0 - 1.05 < self.x[1] {
                    break;
                }
                if i > 0 && i % 2 == 0 {
                    b.set(Mat::Satin, 0x8b8c89);
                    let seam = [self.cove, v2(0.0, self.top)].map(|p| f(p - Vec2::Y * 0.003));
                    extrude(b, &seam, [x0 + 0.069, x0 + 0.061], e);
                }
                if (i + usize::from(side > 0.0)) % 3 == 2 {
                    continue;
                }
                let name = ADS[(i * 2 + ads + usize::from(side > 0.0) * 3) % ADS.len()];
                bent_sign(b, name, 5, |u, v| {
                    let p = self.cove_at(0.08 + 0.84 * v);
                    let inward = v2(-0.35, -0.94) * 0.003;
                    let along = if side > 0.0 { u } else { 1.0 - u };
                    v3(
                        x0 - 1.05 * (1.0 - along),
                        (p.x + inward.x) * side,
                        p.y + inward.y,
                    )
                });
                b.set(Mat::Satin, 0xcfd0cc);
                for x in [x0 + 0.012, x0 - 1.062] {
                    let strip: Vec<Vec2> = (0..=5)
                        .map(|i| f(self.cove_at(i as f32 / 5.0) + v2(-0.3, -0.95) * 0.004))
                        .collect();
                    extrude(b, &strip, [x + 0.007, x - 0.007], e);
                }
            }
        }
    }

    /// Air grille around `(x, y)`, and the dust which the air leaves beside it.
    pub fn vent(&self, b: &mut Builder, x: f32, y: f32, half: Vec2) {
        let mid = v2(x, y);
        let base = b.mesh.positions.len() as u32;
        for (reach, color) in [(0.0, 0xbdbab1), (0.03, 0xd9d7d0), (0.10, Self::PANEL)] {
            b.set(Mat::Satin, color);
            for corner in [v2(1.0, 1.0), v2(1.0, -1.0), v2(-1.0, -1.0), v2(-1.0, 1.0)] {
                let p = mid + corner * (half + Vec2::splat(reach));
                b.vertex(p.extend(self.under(p.y) - 0.002), Vec3::NEG_Z, p);
            }
        }
        for ring in 0..2 {
            for k in 0..4 {
                let (a, c) = (base + ring * 4 + k, base + ring * 4 + (k + 1) % 4);
                b.faces(&[a, c + 4, c, a, a + 4, c + 4]);
            }
        }
        let z = self.under(y);
        let mut part = |color: u32, at: Vec2, half: Vec2, drop: f32| {
            b.set(Mat::Matte, color);
            let (lo, hi) = (mid + at - half, mid + at + half);
            b.block(lo.extend(z - drop), hi.extend(z + 0.012), 0.0);
        };
        part(0xa9abaa, Vec2::ZERO, half, 0.006);
        part(0x565858, Vec2::ZERO, half - Vec2::splat(0.012), 0.008);
        part(0x8f9191, Vec2::ZERO, v2(half.x - 0.012, 0.003), 0.010);
        let ribs = (half.x / 0.05) as i32;
        for i in 1..ribs {
            let at = half.x * (2.0 * i as f32 / ribs as f32 - 1.0);
            part(0x8f9191, v2(at, 0.0), v2(0.003, half.y - 0.012), 0.010);
        }
    }

    /// Roof hatch around `x`, as seen from below.
    pub fn hatch(&self, b: &mut Builder, x: f32) {
        let z = self.under(0.33);
        for (mat, color, half, drop) in [
            (Mat::Satin, 0xdcdcd6, v2(0.37, 0.33), 0.012),
            (Mat::Matte, 0x4a4c4c, v2(0.305, 0.27), 0.014),
            (Mat::Satin, 0xf4f3ec, v2(0.295, 0.26), 0.019),
        ] {
            b.set(mat, color);
            let mid = v2(x, 0.0);
            let (lo, hi) = (mid - half, mid + half);
            b.block(lo.extend(z - drop), hi.extend(self.top + 0.01), 0.012);
        }
        // Release bar.
        b.set(Mat::Satin, 0xb8312a);
        b.block(
            v3(x + 0.20, -0.13, z - 0.040),
            v3(x + 0.225, 0.13, z - 0.016),
            0.006,
        );
    }

    /// Diffusers of the light strips.
    pub fn lights(&self, b: &mut Builder) {
        for side in [1.0f32, -1.0] {
            let f = |p: Vec2| v2(p.x * side, p.y);
            let lip = self.wall.lerp(self.light, 0.22);
            let mid = lip.lerp(self.light, 0.5) + v2(-0.008, -0.016);
            extrude(b, &[f(lip), f(mid), f(self.light)], self.x, v2(0.0, 1.4));
        }
    }
}

/// Overhead rail along the aisle, which turns up into the ceiling at both ends.
pub fn overhead_rail(b: &mut Builder, x: [f32; 2], y: f32, z: f32, ceiling: f32) {
    let end = y * 1.25;
    pole(
        b,
        &[
            v3(x[0], end, ceiling),
            v3(x[0] - 0.06, y, z),
            v3(x[1] + 0.06, y, z),
            v3(x[1], end, ceiling),
        ],
        0.12,
    );
}

/// Tubes which hang an overhead rail from the ceiling between its ends.
pub fn rail_hangers(b: &mut Builder, x: [f32; 2], y: f32, z: f32, ceiling: f32) {
    let n = ((x[0] - x[1]) / 1.6).round().max(1.0) as i32;
    for i in 1..n {
        let at = x[0] + (x[1] - x[0]) * i as f32 / n as f32;
        b.set(Mat::Steel, STAINLESS);
        b.tube(&[v3(at, y, z), v3(at, y * 1.12, ceiling)], 0.011, 8);
        fitting(b, v3(at - 0.035, y, z), v3(at + 0.035, y, z), 0.026);
    }
}

/// Arm from an overhead rail to the wall, at the post behind a window which is
/// nearest to `s`.
pub fn rail_arm(b: &mut Builder, side: &SideLayout, s: f32, y: f32, z: f32, wall: f32) {
    let posts = side.windows.iter().map(|w| w.max.x + 0.04);
    let Some(post) = posts.min_by(|a, c| (a - s).abs().total_cmp(&(c - s).abs())) else {
        return;
    };
    let at = v3(-post, y, z);
    pole(b, &[at, at.with_y(wall)], 0.0);
    fitting(b, at - Vec3::X * 0.035, at + Vec3::X * 0.035, 0.026);
}

type Signs = (Image, HashMap<&'static str, (Uv, Vec2)>);

static SIGNS: LazyLock<Signs> = LazyLock::new(draw_signs);

pub fn sign_image() -> Image {
    SIGNS.0.clone()
}

/// Draws a sign which cabs carry at a finer scale too.
pub fn draw_label(name: &str, a: &mut Art) {
    match name {
        "cash_fares" => cash_fares(a),
        "farebox.maker" => maker_plate(a),
        "farebox.badge" => badge(a),
        "farebox.codes" => key_codes(a),
        "farebox.bill" => bill(a),
        "farebox.coins" => coins(a),
        "printer.maker" => {
            a.fill(PRINTER);
            a.label(v2(0.015, 0.006), 0.026, 0.010, 0x85878a, "init");
        }
        "vehicle_number" => vehicle_number(a),
        _ if name.starts_with("timetable.") => timetable(name, a),
        _ => panic!("no label named {name}"),
    }
}

const LOGO: &str = include_str!("../../../assets/liveries/rtd/current-badge.svg");

const FARE_TERMS: [&str; 13] = [
    "*Discount fares include the Airport Fare Zone and apply to",
    "seniors 65+, individuals with disabilities, Medicare recipients,",
    "and customers enrolled in LiVE.  Youth 19 and under and",
    "active duty members of the U.S. Military ride at no cost on all",
    "RTD services.  Proof of eligibility required.",
    "",
    "*Las tarifas con descuento incluyen la Zona Tarifaria del",
    "Aeropuerto y aplican para personas mayores de 65 años,",
    "personas con discapacidades, beneficiarios de Medicare y",
    "clientes inscritos en LiVE.  Los jóvenes de 19 años y menos",
    "y los miembros en servicio activo de las Fuerzas Armadas",
    "de EE.UU. viajan sin costo en todos los servicios de RTD.",
    "Se requiere prueba de elegibilidad.",
];

/// Plastic of the ticket printer's case.
pub const PRINTER: u32 = 0xa6aaad;

fn cash_fares(a: &mut Art) {
    let blue = 0x34509c;
    let ink = 0x2a2b30;
    a.fill(0xf5f5f3);
    a.svg(LOGO, v2(0.0105, 0.0105), 0.0190);
    for dx in [0.0, 0.0003] {
        a.text(
            Face::Print,
            v2(0.0365 + dx, 0.0215),
            Align::Left,
            0.0088,
            0x17181a,
            "CASH FARES",
        );
    }
    a.label(
        v2(0.080, 0.0285),
        0.080,
        0.0052,
        ink,
        "(TARIFAS EN EFECTIVO)",
    );
    for (x, name, spanish) in [
        (0.084, "STANDARD", "(ESTÁNDAR)"),
        (0.117, "DISCOUNT*", "(DESCUENTO*)"),
    ] {
        a.label(v2(x, 0.0415), 0.030, 0.0036, blue, name);
        a.label(v2(x, 0.0468), 0.030, 0.0028, blue, spanish);
    }
    a.label(v2(0.117, 0.0510), 0.028, 0.0024, blue, "Includes Airport");
    for (k, (name, spanish, full, less)) in [
        ("3-Hour Pass", "(Pase de 3 horas)", "$2.75", "$1.35"),
        ("Day Pass", "(Pase diurno)", "$5.50", "$2.70"),
        ("Airport Day Pass", "(Pase diurno aeropuerto)", "$10", "—"),
    ]
    .iter()
    .enumerate()
    {
        let y = 0.0600 + 0.0128 * k as f32;
        let mut put = |x: f32, y: f32, h: f32, align, text: &str| {
            a.text(Face::Condensed, v2(x, y), align, h, ink, text);
        };
        put(0.010, y, 0.0040, Align::Left, name);
        put(0.010, y + 0.0048, 0.0028, Align::Left, spanish);
        put(0.084, y + 0.0010, 0.0042, Align::Center, full);
        put(0.117, y + 0.0010, 0.0042, Align::Center, less);
    }
    a.rect(v2(0.0, 0.0985), v2(0.137, 0.1125), blue);
    a.label(
        v2(0.0685, 0.1028),
        0.118,
        0.0040,
        0xffffff,
        "Exact fare required.  Operators do not carry cash.",
    );
    a.label(
        v2(0.0685, 0.1086),
        0.118,
        0.0032,
        0xffffff,
        "(Tarifa exacta requerida.  Los operadores no llevan efectivo.)",
    );
    for (k, line) in FARE_TERMS.iter().enumerate() {
        let y = 0.1205 + 0.0055 * k as f32;
        a.text(
            Face::Print,
            v2(0.010, y),
            Align::Left,
            0.0026,
            0x5a5d6b,
            line,
        );
    }
    a.label(
        v2(0.0685, 0.1970),
        0.070,
        0.0022,
        0x5a5d6b,
        "303.299.6000 (TTY 711)    rtd-denver.com/fares",
    );
    a.rect(v2(0.010, 0.2020), v2(0.127, 0.2024), blue);
    a.circle(v2(0.010, 0.2022), 0.0011, 0xd8323c);
}

fn maker_plate(a: &mut Art) {
    let ink = 0x26272c;
    a.fill(0xe6e7e8);
    a.outline(
        &[
            v2(0.001, 0.001),
            v2(0.079, 0.001),
            v2(0.079, 0.048),
            v2(0.001, 0.048),
        ],
        0.0006,
        ink,
    );
    a.label(v2(0.017, 0.0105), 0.024, 0.0095, ink, "GFI");
    a.label(v2(0.053, 0.0095), 0.044, 0.0078, ink, "GENFARE");
    a.rect(v2(0.032, 0.0155), v2(0.075, 0.0163), 0x8c8e94);
    a.rect(v2(0.001, 0.0205), v2(0.079, 0.0210), ink);
    a.label(v2(0.040, 0.0265), 0.062, 0.0070, ink, "CENTSaBILL");
    a.rect(v2(0.001, 0.0325), v2(0.079, 0.0330), ink);
    a.label(v2(0.013, 0.0385), 0.018, 0.0030, ink, "SERIAL NO.");
    for k in 0..26 {
        let x = 0.030 + 0.0016 * k as f32;
        let w = [0.0005, 0.0010, 0.0007][(k * 7 % 5) % 3];
        a.rect(v2(x, 0.0355), v2(x + w, 0.0450), ink);
    }
}

fn badge(a: &mut Art) {
    a.fill(0x2a2c2f);
    a.label(v2(0.0085, 0.006), 0.015, 0.0065, 0xd4d6d4, "SP");
    a.label(v2(0.0175, 0.006), 0.010, 0.0065, 0x8fbf3c, "X");
}

fn key_codes(a: &mut Art) {
    a.fill(0xe9e9e6);
    a.label(v2(0.040, 0.007), 0.070, 0.0050, 0x1d1e21, "FAREBOX KEYS");
    for (k, line) in [
        "1  FULL FARE",
        "2  DAY PASS",
        "3  DISCOUNT",
        "4  WHEELCHAIR",
        "5  BICYCLE",
        "6  PARTIAL",
        "7  ACCESS-A-RIDE",
    ]
    .iter()
    .enumerate()
    {
        let y = 0.0195 + 0.0098 * k as f32;
        a.text(
            Face::Condensed,
            v2(0.006, y),
            Align::Left,
            0.0052,
            0x1d1e21,
            line,
        );
    }
}

fn bill(a: &mut Art) {
    a.fill(0x111214);
    // A bill on edge, with the seal and the portrait's oval.
    let (paper, ink) = (0xb9d68c, 0x2c3a24);
    a.rect(v2(0.016, 0.004), v2(0.058, 0.076), paper);
    a.outline(
        &[
            v2(0.0185, 0.0065),
            v2(0.0555, 0.0065),
            v2(0.0555, 0.0735),
            v2(0.0185, 0.0735),
        ],
        0.0010,
        ink,
    );
    a.circle(v2(0.037, 0.034), 0.0120, ink);
    a.circle(v2(0.037, 0.034), 0.0105, 0x9dbd74);
    a.circle(v2(0.037, 0.0325), 0.0045, ink);
    a.rect(v2(0.030, 0.0375), v2(0.044, 0.0415), ink);
    a.circle(v2(0.037, 0.058), 0.0060, 0x5f8a45);
    a.circle(v2(0.037, 0.058), 0.0035, paper);
    for (x, y) in [
        (0.0235, 0.012),
        (0.0505, 0.012),
        (0.0235, 0.068),
        (0.0505, 0.068),
    ] {
        a.label(v2(x, y), 0.007, 0.0075, ink, "1");
    }
    for k in 0..3 {
        let y = 0.0125 + 0.0030 * k as f32;
        a.rect(v2(0.029, y), v2(0.045, y + 0.0010), ink);
    }
    let green = 0x86e03c;
    for (x, y) in [(0.008, 0.030), (0.068, 0.018)] {
        a.polygon(
            &[
                v2(x, y),
                v2(x + 0.007, y + 0.010),
                v2(x + 0.0025, y + 0.010),
                v2(x + 0.0025, y + 0.030),
                v2(x - 0.0025, y + 0.030),
                v2(x - 0.0025, y + 0.010),
                v2(x - 0.007, y + 0.010),
            ],
            green,
        );
    }
}

fn coins(a: &mut Art) {
    a.fill(0x131416);
    for (x, y, r) in [
        (0.012, 0.0125, 0.0050),
        (0.021, 0.0085, 0.0062),
        (0.032, 0.0115, 0.0068),
        (0.045, 0.0080, 0.0058),
        (0.053, 0.0120, 0.0050),
    ] {
        a.circle(v2(x, y), r, 0x1a1b1d);
        a.circle(v2(x, y), r * 0.93, 0xb4b5b6);
        a.circle(v2(x, y), r * 0.78, 0x8b8d90);
        a.circle(v2(x - r * 0.08, y - r * 0.1), r * 0.42, 0xc9caca);
    }
    for x in [0.069, 0.093] {
        a.polygon(
            &[
                v2(x, 0.0175),
                v2(x - 0.0080, 0.0095),
                v2(x - 0.0030, 0.0095),
                v2(x - 0.0030, 0.0020),
                v2(x + 0.0030, 0.0020),
                v2(x + 0.0030, 0.0095),
                v2(x + 0.0080, 0.0095),
            ],
            0xe86aa8,
        );
    }
}

fn vehicle_number(a: &mut Art) {
    a.fill(0xf0f0ec);
    a.label(v2(0.035, 0.0135), 0.060, 0.0125, 0x1b1c1e, "VEHICLE");
    a.label(v2(0.035, 0.0345), 0.060, 0.0125, 0x1b1c1e, "NUMBER");
}

fn timetable(name: &str, a: &mut Art) {
    let (route, road) = match name {
        "timetable.15" => ("15", "East Colfax"),
        "timetable.37" => ("37", "Smith Road"),
        _ => ("12", "Downing"),
    };
    let white = 0xf4f4f2;
    a.fill(0x2f4296);
    let mut put = |face, x: f32, y: f32, height, color, text: &str| {
        a.text(face, v2(x, y), Align::Left, height, color, text);
    };
    put(Face::Condensed, 0.030, 0.011, 0.0042, 0xc9d0ea, "RTD Bus");
    put(Face::Regular, 0.007, 0.042, 0.022, white, route);
    put(Face::Condensed, 0.007, 0.062, 0.0062, white, road);
    a.rect(v2(0.0, 0.088), v2(0.066, 0.094), 0xe8e8e6);
}

fn draw_signs() -> Signs {
    let mut atlas = Atlas::new(1024, 0xffb0b0b0).packed();
    let mut map = HashMap::new();
    let mut add = |name: &'static str, w: f32, h: f32, scale: f32, f: &dyn Fn(&mut Art)| {
        let uv = atlas.draw(v2(w, h), scale, |a| f(a));
        map.insert(name, (uv, v2(w, h)));
    };
    let two = |a: &mut Art, bg: u32, top: (&str, u32), low: (&str, u32)| {
        a.fill(bg);
        let s = a.size;
        a.label_in(
            Face::Narrow,
            v2(s.x * 0.5, s.y * 0.30),
            s.x * 0.92,
            s.y * 0.30,
            top.1,
            top.0,
        );
        a.label_in(
            Face::Narrow,
            v2(s.x * 0.5, s.y * 0.72),
            s.x * 0.92,
            s.y * 0.26,
            low.1,
            low.0,
        );
    };
    add("step", 0.5, 0.075, 520.0, &|a| {
        two(
            a,
            0xb0242a,
            ("WATCH  YOUR  STEP", 0xf4d23c),
            ("PISE  CON  CUIDADO", 0xf4d23c),
        )
    });
    add("step.cab", 0.47, 0.080, 700.0, &|a| {
        two(
            a,
            0xb5172c,
            ("WATCH YOUR STEP", 0xf4f2ee),
            ("PISÉ CON CUIDADO", 0xf4f2ee),
        )
    });
    add("caution", 0.110, 0.080, 600.0, &|a| {
        a.fill(0xf0701c);
        a.label_in(
            Face::Narrow,
            v2(0.055, 0.026),
            0.090,
            0.020,
            0x17181a,
            "CAUTION",
        );
        a.rect(v2(0.006, 0.041), v2(0.104, 0.0425), 0x17181a);
        a.label_in(
            Face::Narrow,
            v2(0.055, 0.060),
            0.090,
            0.020,
            0x17181a,
            "CUIDADO",
        );
    });
    add("plate", 0.150, 0.135, 500.0, &|a| {
        a.fill(0xc9cacb);
        a.label(
            v2(0.075, 0.014),
            0.12,
            0.010,
            0x2a2c30,
            "MANUFACTURED BY GILLIG LLC",
        );
        for k in 0..10 {
            let y = 0.028 + 0.0100 * k as f32;
            let w = 0.120 - 0.016 * (k % 3) as f32;
            a.rect(v2(0.014, y), v2(0.014 + w, y + 0.003), 0x70747a);
        }
    });
    add("extra_space", 0.62, 0.115, 420.0, &|a| {
        a.fill(0xa81f2b);
        a.label(v2(0.31, 0.038), 0.58, 0.036, 0xffffff, "EXTRA SPACE AREA");
        a.label(v2(0.31, 0.083), 0.50, 0.032, 0xf3cf3a, "Espacio adicional");
    });
    // After RTD's sticker, in its proportions.
    add("bike_zone", 0.28, 0.216, 900.0, &|a| {
        let (blue, white) = (0x2a3b84, 0xffffff);
        let p = |x: f32, y: f32| v2(x, y) * (0.28 / 990.0);
        let line = |a: &mut Art, x: f32, y: f32, height: f32, color: u32, text: &str| {
            let height = height * (0.28 / 990.0);
            a.text(Face::Print, p(x, y), Align::Left, height, color, text);
        };
        // `x` and `y` are the hub of the front wheel, at the left.
        let bike = |a: &mut Art, x: f32, y: f32, color: u32| {
            for (dx, dy) in [(0.0, 0.0), (76.0, 26.0)] {
                let rim: Vec<Vec2> = (0..20)
                    .map(|i| Vec2::from_angle(i as f32 * TAU / 20.0) * 23.0)
                    .map(|r| p(x + dx + r.x, y + dy + r.y))
                    .collect();
                a.outline(&rim, 0.0013, color);
            }
            let frame = [
                (0.0, 0.0),
                (32.0, -26.0),
                (66.0, -10.0),
                (76.0, 26.0),
                (42.0, 22.0),
                (32.0, -26.0),
            ];
            a.line(&frame.map(|(dx, dy)| p(x + dx, y + dy)), 0.0014, color);
            let bar = [(32.0, -26.0), (26.0, -36.0), (40.0, -34.0)];
            a.line(&bar.map(|(dx, dy)| p(x + dx, y + dy)), 0.0014, color);
        };
        a.fill(white);
        a.rect(p(22.0, 22.0), p(968.0, 683.0), blue);
        for x in [68.0, 147.0] {
            a.circle(p(x, 150.0), 26.0 * 0.28 / 990.0, white);
            a.circle(p(x, 150.0), 21.0 * 0.28 / 990.0, blue);
        }
        a.circle(p(130.0, 82.0), 12.0 * 0.28 / 990.0, white);
        let rider = [
            (147.0, 112.0),
            (118.0, 100.0),
            (92.0, 118.0),
            (110.0, 160.0),
        ];
        a.line(&rider.map(|(x, y)| p(x, y)), 0.0022, white);
        a.label_in(
            Face::Print,
            p(570.0, 122.0),
            0.208,
            0.0150,
            white,
            "BIKE PARKING ZONE",
        );
        a.rect(p(53.0, 234.0), p(711.0, 655.0), white);
        a.label(
            p(382.0, 275.0),
            0.140,
            0.0078,
            blue,
            "BIKE RACK INSTRUCTIONS",
        );
        for (y, title) in [
            (311.0, "LOADING YOUR BICYCLE"),
            (485.0, "UNLOADING YOUR BICYCLE"),
        ] {
            a.rect(p(76.0, y), p(688.0, y + 23.0), blue);
            line(a, 84.0, y + 17.0, 12.0, white, title);
            bike(a, 158.0, y + 84.0, blue);
            bike(a, 430.0, y + 84.0, blue);
        }
        for (x, y, rows) in [
            (258.0, 386.0, ["1. Set front", "tire on rack", ""]),
            (
                522.0,
                372.0,
                ["2. Push forward", "until secured", "in wheel loop"],
            ),
            (258.0, 560.0, ["1. Push wheel", "loop away", "from tire"]),
            (530.0, 560.0, ["2. Roll front tire out", "of the rack", ""]),
        ] {
            for (k, row) in rows.iter().enumerate() {
                line(a, x, y + 18.0 * k as f32, 11.0, blue, row);
            }
        }
        line(a, 736.0, 262.0, 24.0, white, "SAFETY");
        line(a, 736.0, 297.0, 24.0, white, "REMINDERS");
        for (n, y, rows) in [
            (
                "1",
                343.0,
                &["Wait for the bus to", "fully stop before", "using the rack"][..],
            ),
            (
                "2",
                426.0,
                &[
                    "Notify the operator",
                    "if you need more",
                    "time to properly",
                    "secure your bike",
                ],
            ),
            (
                "3",
                523.0,
                &[
                    "Customers are",
                    "responsible for",
                    "loading and",
                    "unloading",
                    "their bikes",
                ],
            ),
        ] {
            a.circle(p(754.0, y), 17.0 * 0.28 / 990.0, white);
            a.label(p(754.0, y), 0.008, 0.0062, blue, n);
            for (k, row) in rows.iter().enumerate() {
                line(a, 787.0, y - 3.0 + 18.5 * k as f32, 11.5, white, row);
            }
        }
        line(a, 23.0, 731.0, 15.0, blue, "rtd-denver.com/bike-n-ride");
        line(a, 782.0, 732.0, 16.0, blue, "Bike-n-Ride");
        a.rect(p(931.0, 706.0), p(968.0, 743.0), 0xce0e2d);
    });
    let upright = |a: &mut Art, text: &str| {
        a.fill(0xc0262c);
        let n = text.len() as f32;
        let p = a.size.y / (n + 0.6);
        for (i, c) in text.chars().enumerate() {
            let y = p * (i as f32 + 1.1);
            a.text(
                Face::Sign,
                v2(a.size.x * 0.5, y),
                Align::Center,
                p * 0.66,
                0xffffff,
                &c.to_string(),
            );
        }
    };
    add("pole_en", 0.045, 0.60, 520.0, &|a| {
        upright(a, "WATCH YOUR STEP")
    });
    add("pole_es", 0.045, 0.60, 520.0, &|a| {
        upright(a, "PISE CON CUIDADO")
    });
    add("door_caution", 0.05, 0.42, 480.0, &|a| {
        a.fill(0xf0c81e);
        let text = "CAUTION/CUIDADO";
        let p = a.size.y / 15.6;
        for (i, c) in text.chars().enumerate() {
            a.text(
                Face::Sign,
                v2(0.025, p * (i as f32 + 1.1)),
                Align::Center,
                p * 0.62,
                0x141414,
                &c.to_string(),
            );
        }
    });
    add("no_lean", 0.10, 0.22, 520.0, &|a| {
        a.fill(0xf4f4f0);
        for y in [0.055, 0.155] {
            a.circle(v2(0.05, y), 0.040, 0xc8242a);
            a.circle(v2(0.05, y), 0.032, 0xf4f4f0);
            a.rect(v2(0.043, y - 0.022), v2(0.057, y + 0.024), 0x202020);
            a.line(
                &[v2(0.024, y - 0.026), v2(0.076, y + 0.026)],
                0.007,
                0xc8242a,
            );
        }
    });
    add("priority", 0.42, 0.15, 480.0, &|a| {
        a.fill(0x1f5fae);
        a.label(v2(0.21, 0.040), 0.38, 0.026, 0xffffff, "PRIORITY SEATING");
        a.label(
            v2(0.21, 0.078),
            0.38,
            0.015,
            0xffffff,
            "Please offer these seats to seniors",
        );
        a.label(
            v2(0.21, 0.100),
            0.38,
            0.015,
            0xffffff,
            "and riders with disabilities",
        );
        a.label(
            v2(0.21, 0.126),
            0.38,
            0.013,
            0xdce8f8,
            "Asientos prioritarios",
        );
    });
    add("wheelchair", 0.10, 0.10, 620.0, &|a| {
        a.fill(0x1f5fae);
        let w = 0xffffff;
        a.circle(v2(0.044, 0.018), 0.008, w);
        a.line(
            &[
                v2(0.046, 0.028),
                v2(0.048, 0.056),
                v2(0.068, 0.056),
                v2(0.078, 0.080),
                v2(0.086, 0.077),
            ],
            0.007,
            w,
        );
        a.line(&[v2(0.047, 0.040), v2(0.064, 0.041)], 0.006, w);
        let arc: Vec<Vec2> = (0..=18)
            .map(|i| v2(0.047, 0.066) + Vec2::from_angle(-1.9 - i as f32 * 0.23) * 0.021)
            .collect();
        a.line(&arc, 0.006, w);
    });
    add("instructions", 0.20, 0.18, 620.0, &|a| {
        a.fill(0xf4f4f1);
        a.outline(
            &[
                v2(0.004, 0.004),
                v2(0.196, 0.004),
                v2(0.196, 0.176),
                v2(0.004, 0.176),
            ],
            0.004,
            0xb8262c,
        );
        a.label(
            v2(0.10, 0.018),
            0.17,
            0.010,
            0x1b1b1b,
            "WHEELCHAIR SECUREMENT",
        );
        for i in 0..6 {
            let (x, y) = (
                0.016 + 0.060 * (i % 3) as f32,
                0.034 + 0.050 * (i / 3) as f32,
            );
            a.rect(v2(x, y), v2(x + 0.05, y + 0.042), 0xd9dcdf);
            a.circle(v2(x + 0.022, y + 0.028), 0.010, 0x3a4048);
            a.circle(v2(x + 0.022, y + 0.028), 0.007, 0xd9dcdf);
            a.line(
                &[
                    v2(x + 0.016, y + 0.008),
                    v2(x + 0.018, y + 0.022),
                    v2(x + 0.034, y + 0.022),
                    v2(x + 0.040, y + 0.036),
                ],
                0.003,
                0x3a4048,
            );
        }
        for i in 0..5 {
            let y = 0.140 + 0.007 * i as f32;
            a.rect(
                v2(0.016, y),
                v2(0.18 - 0.02 * (i % 3) as f32, y + 0.003),
                0x8b8f94,
            );
        }
    });
    add("press_signal", 0.115, 0.05, 620.0, &|a| {
        a.fill(0xedbb1f);
        a.label(v2(0.058, 0.013), 0.10, 0.008, 0x151515, "PRESS TO SIGNAL");
        a.label(
            v2(0.058, 0.038),
            0.10,
            0.008,
            0x151515,
            "OPRIMA PARA SEÑALAR",
        );
        a.circle(v2(0.058, 0.026), 0.007, 0x1f5fae);
    });
    add("video", 0.24, 0.10, 480.0, &|a| {
        a.fill(0xf0b61e);
        a.label(
            v2(0.12, 0.030),
            0.22,
            0.016,
            0x151515,
            "THIS BUS IS EQUIPPED",
        );
        a.label(
            v2(0.12, 0.055),
            0.22,
            0.016,
            0x151515,
            "WITH VIDEO AND AUDIO",
        );
        a.label(v2(0.12, 0.080), 0.22, 0.016, 0x151515, "RECORDING DEVICES");
    });
    add("safety", 0.20, 0.10, 480.0, &|a| {
        a.fill(0x9ccc3c);
        a.label(v2(0.10, 0.030), 0.18, 0.015, 0x14300c, "FOR YOUR SAFETY");
        a.label(v2(0.10, 0.055), 0.18, 0.015, 0x14300c, "USE HANDRAILS");
        a.label(v2(0.10, 0.080), 0.18, 0.015, 0x14300c, "AT ALL TIMES");
    });
    add("security", 0.24, 0.10, 480.0, &|a| {
        a.fill(0xf4f4f1);
        a.rect(Vec2::ZERO, v2(0.24, 0.030), 0xb4242a);
        a.label(
            v2(0.12, 0.015),
            0.22,
            0.014,
            0xffffff,
            "SEE SOMETHING?  SAY SOMETHING.",
        );
        for i in 0..4 {
            let y = 0.042 + 0.013 * i as f32;
            a.rect(
                v2(0.02, y),
                v2(0.21 - 0.03 * (i % 2) as f32, y + 0.005),
                0x84888c,
            );
        }
    });
    let page = |a: &mut Art, y: f32, rows: usize| {
        let (w, h) = (a.size.x, a.size.y);
        let gap = (h - y - 0.012) / rows as f32;
        for i in 0..rows {
            let x = w * (0.93 - 0.11 * (i * 7 % 4) as f32);
            let y = y + gap * i as f32;
            a.rect(v2(w * 0.07, y), v2(x, y + gap * 0.36), 0x74787d);
        }
    };
    add("warning", 0.28, 0.30, 420.0, &|a| {
        a.fill(0xf4f4f1);
        a.label(v2(0.14, 0.022), 0.24, 0.022, 0x4a4c50, "WARNING");
        page(a, 0.042, 7);
        a.rect(v2(0.02, 0.148), v2(0.26, 0.166), 0xf4f4f1);
        a.label(v2(0.14, 0.166), 0.24, 0.022, 0x4a4c50, "AVISO");
        a.rect(v2(0.02, 0.182), v2(0.26, 0.298), 0xf4f4f1);
        page(a, 0.186, 7);
    });
    add("attention", 0.28, 0.15, 420.0, &|a| {
        a.fill(0xf4f4f1);
        a.label(
            v2(0.14, 0.022),
            0.25,
            0.020,
            0x26272a,
            "Attention Passengers",
        );
        page(a, 0.044, 7);
    });
    add("dont_touch", 0.28, 0.20, 420.0, &|a| {
        a.fill(0xf6f6f3);
        for (y, line) in [(0.028, "Don't touch"), (0.062, "the driver.")] {
            a.text(
                Face::Regular,
                v2(0.016, y + 0.010),
                Align::Left,
                0.032,
                0xb4242a,
                line,
            );
        }
        a.circle(v2(0.236, 0.050), 0.030, 0xc2a13c);
        a.circle(v2(0.236, 0.050), 0.020, 0xf6f6f3);
        a.circle(v2(0.236, 0.050), 0.013, 0x3f5d92);
        page(a, 0.098, 6);
        a.rect(v2(0.0, 0.192), v2(0.28, 0.20), 0xb4242a);
    });
    add("back_door", 0.17, 0.13, 420.0, &|a| {
        a.fill(0x24407c);
        for (k, line) in ["PLEASE EXIT", "THROUGH", "BACK DOOR"].iter().enumerate() {
            a.label(
                v2(0.085, 0.024 + 0.030 * k as f32),
                0.15,
                0.020,
                0xffffff,
                line,
            );
        }
        a.rect(v2(0.0, 0.100), v2(0.17, 0.13), 0xf4f4f1);
    });
    add("housing", 0.36, 0.13, 420.0, &|a| {
        a.fill(0xe9c81f);
        a.label(
            v2(0.18, 0.022),
            0.33,
            0.018,
            0x17181a,
            "DO NOT SIT OR PLACE ITEMS HERE",
        );
        a.label(
            v2(0.18, 0.048),
            0.33,
            0.018,
            0x17181a,
            "KEEP THE OPERATOR'S VIEW CLEAR",
        );
        a.label(
            v2(0.18, 0.082),
            0.33,
            0.016,
            0x17181a,
            "NO SE SIENTE NI COLOQUE OBJETOS",
        );
        a.label(v2(0.18, 0.106), 0.33, 0.016, 0x17181a, "AQUÍ");
    });
    add("extinguisher", 0.10, 0.09, 420.0, &|a| {
        a.fill(0xbf2229);
        for (k, line) in ["FIRE", "EXTINGUISHER", "EXTINGUIDOR", "AQUÍ"]
            .iter()
            .enumerate()
        {
            a.label(
                v2(0.05, 0.015 + 0.020 * k as f32),
                0.09,
                0.014,
                0xffffff,
                line,
            );
        }
    });
    for name in ["timetable.15", "timetable.37", "timetable.12"] {
        add(name, 0.066, 0.094, 400.0, &|a| timetable(name, a));
    }
    add("vehicle_number", 0.070, 0.048, 400.0, &vehicle_number);
    add("notice", 0.216, 0.28, 420.0, &|a| {
        a.fill(0xf6f6f3);
        a.rect(v2(0.0, 0.0), v2(0.216, 0.045), 0x1c3f7c);
        a.label(v2(0.108, 0.022), 0.19, 0.017, 0xffffff, "RIDER NOTICE");
        for i in 0..14 {
            let y = 0.062 + 0.0145 * i as f32;
            if i % 5 == 4 {
                continue;
            }
            a.rect(
                v2(0.018, y),
                v2(0.195 - 0.021 * (i % 3) as f32, y + 0.005),
                0x7f848a,
            );
        }
    });
    add("fares", 0.216, 0.28, 420.0, &|a| {
        a.fill(0xf6f6f3);
        a.rect(v2(0.0, 0.0), v2(0.216, 0.045), 0xb4242a);
        a.label(v2(0.108, 0.022), 0.19, 0.017, 0xffffff, "FARES / TARIFAS");
        for (i, (k, v)) in [
            ("3-Hour Pass", "$2.75"),
            ("Day Pass", "$5.50"),
            ("Discount", "$1.35"),
            ("Monthly", "$88"),
            ("Airport Day", "$10"),
        ]
        .iter()
        .enumerate()
        {
            let y = 0.080 + 0.040 * i as f32;
            a.text(
                Face::Condensed,
                v2(0.015, y),
                Align::Left,
                0.014,
                0x1c1c1e,
                k,
            );
            a.text(
                Face::Condensed,
                v2(0.200, y),
                Align::Right,
                0.016,
                0xb4242a,
                v,
            );
            a.rect(v2(0.015, y + 0.010), v2(0.200, y + 0.0115), 0xc9ccd0);
        }
    });
    add("exit", 0.20, 0.05, 480.0, &|a| {
        a.fill(0xc4242a);
        a.label(v2(0.10, 0.025), 0.18, 0.024, 0xffffff, "EMERGENCY EXIT");
    });
    add("touch_here", 0.09, 0.30, 480.0, &|a| {
        a.fill(0xf0c81e);
        a.label(v2(0.045, 0.04), 0.08, 0.018, 0x141414, "TOUCH");
        a.label(v2(0.045, 0.07), 0.08, 0.018, 0x141414, "HERE");
        a.label(v2(0.045, 0.10), 0.08, 0.018, 0x141414, "TO OPEN");
        a.polygon(
            &[
                v2(0.045, 0.27),
                v2(0.015, 0.20),
                v2(0.034, 0.20),
                v2(0.034, 0.14),
                v2(0.056, 0.14),
                v2(0.056, 0.20),
                v2(0.075, 0.20),
            ],
            0x141414,
        );
    });
    add("cash_fares", 0.137, 0.212, 400.0, &cash_fares);
    add("farebox.maker", 0.080, 0.049, 400.0, &maker_plate);
    add("farebox.badge", 0.025, 0.012, 400.0, &badge);
    add("farebox.codes", 0.080, 0.086, 400.0, &key_codes);
    add("farebox.bill", 0.078, 0.080, 400.0, &bill);
    add("farebox.coins", 0.108, 0.0195, 400.0, &coins);
    add("printer.maker", 0.030, 0.012, 400.0, &|a| {
        draw_label("printer.maker", a);
    });
    add("kneeling_bus", 0.60, 0.13, 420.0, &|a| {
        a.fill(0xf0b61e);
        a.label(v2(0.30, 0.066), 0.52, 0.080, 0x151515, "Kneeling Bus");
    });
    add("welcome", 0.40, 0.13, 420.0, &|a| {
        a.fill(0xe8872a);
        a.rect(v2(0.006, 0.006), v2(0.394, 0.064), 0x17181a);
        a.label_in(
            Face::Narrow,
            v2(0.20, 0.036),
            0.36,
            0.040,
            0xf0b61e,
            "WATCH YOUR STEP",
        );
        a.label_in(
            Face::Narrow,
            v2(0.20, 0.098),
            0.36,
            0.044,
            0x17181a,
            "WELCOME ABOARD",
        );
    });
    add("refrain", 0.22, 0.32, 420.0, &|a| {
        a.fill(0x17181a);
        let y = 0xf0b61e;
        a.label(v2(0.11, 0.030), 0.18, 0.030, y, "FOR YOUR");
        a.label(v2(0.11, 0.064), 0.18, 0.030, y, "SAFETY");
        a.rect(v2(0.008, 0.088), v2(0.212, 0.312), y);
        for (k, line) in [
            "PLEASE",
            "REFRAIN",
            "FROM",
            "SPEAKING",
            "TO THE",
            "OPERATOR",
            "WHILE BUS",
            "IS MOVING",
        ]
        .iter()
        .enumerate()
        {
            a.label(
                v2(0.11, 0.104 + 0.0275 * k as f32),
                0.19,
                0.0235,
                0x17181a,
                line,
            );
        }
    });
    add("federal_law", 0.66, 0.12, 420.0, &|a| {
        a.fill(0xf4f4f1);
        for (k, line) in [
            "LA LEY FEDERAL PROHÍBE LA OPERACIÓN DE",
            "ESTE AUTOBÚS MIENTRAS HAYA ALGUIEN",
            "SITUADO DELANTE DE LA LÍNEA BLANCA.",
        ]
        .iter()
        .enumerate()
        {
            a.label(
                v2(0.33, 0.024 + 0.036 * k as f32),
                0.62,
                0.026,
                0x17181a,
                line,
            );
        }
    });
    // Invented advertisers.
    let ad = |a: &mut Art, bg: u32, fg: u32, accent: u32, head: &str, body: &str, foot: &str| {
        a.fill(bg);
        let s = a.size;
        a.polygon(
            &[
                v2(s.x * 0.70, 0.0),
                v2(s.x, 0.0),
                v2(s.x, s.y),
                v2(s.x * 0.58, s.y),
            ],
            accent,
        );
        a.circle(v2(s.x * 0.82, s.y * 0.5), s.y * 0.30, bg);
        a.circle(v2(s.x * 0.82, s.y * 0.5), s.y * 0.22, fg);
        a.text(
            Face::Regular,
            v2(0.04, s.y * 0.40),
            Align::Left,
            s.y * 0.20,
            fg,
            head,
        );
        a.text(
            Face::Condensed,
            v2(0.04, s.y * 0.66),
            Align::Left,
            s.y * 0.13,
            fg,
            body,
        );
        a.text(
            Face::Condensed,
            v2(0.04, s.y * 0.88),
            Align::Left,
            s.y * 0.09,
            fg,
            foot,
        );
    };
    let k = 330.0;
    add("ad.museum", 1.05, 0.28, k, &|a| {
        ad(
            a,
            0x17324d,
            0xf7efe0,
            0xe0763a,
            "Night at the Museum of Clouds",
            "Free after five, the first Friday of each month",
            "museumofclouds.example",
        )
    });
    add("ad.library", 1.05, 0.28, k, &|a| {
        ad(
            a,
            0xf2ead8,
            0x26433a,
            0x4f9a83,
            "Your library card rides too.",
            "Audiobooks for every stop",
            "Ask at any branch",
        )
    });
    add("ad.credit", 1.05, 0.28, k, &|a| {
        ad(
            a,
            0x0f6f63,
            0xffffff,
            0xf2c14b,
            "Switchback Credit Union",
            "Checking that climbs with you",
            "Federally imaginary, locally owned",
        )
    });
    add("ad.orchard", 1.05, 0.28, k, &|a| {
        ad(
            a,
            0xfaf3e6,
            0x7c1f2b,
            0xd9483b,
            "Palisade in a jar",
            "Hollow Creek peach preserves",
            "At a grocer near this bus",
        )
    });
    add("ad.coat", 1.05, 0.28, k, &|a| {
        ad(
            a,
            0x2b2540,
            0xf2e9ff,
            0x7b5cc4,
            "Got a spare coat?",
            "Drop off at any transit station in December",
            "Front Range Coat Drive",
        )
    });
    add("ad.jobs", 1.05, 0.28, k, &|a| {
        ad(
            a,
            0xb4242a,
            0xffffff,
            0xf4f0e8,
            "Drive with us.",
            "Paid training.  Real mountains.",
            "Ask your operator",
        )
    });
    (atlas.image(), map)
}
