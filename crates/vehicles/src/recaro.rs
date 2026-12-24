//! The operator's seat, after the Recaro in photos of 6095.

use std::f32::consts::TAU;

use glam::{Affine3A, Mat3, Quat, Vec3};

use crate::build::Builder;
use crate::cab::{Cab, engrave};
use crate::model::Level;
use crate::palette::Mat;
use crate::parts::*;

const CLOTH: u32 = 0x2b2d31;
const PIPING: u32 = 0x121315;
/// Middle of the cushion, relative to the seat point.  The operator's head is
/// over the seat point, and leans back against the headrest.
const CUSHION: Vec3 = Vec3::new(0.19, 0.0, 0.055);

fn bump(t: f32, a: f32, c: f32) -> f32 {
    let t = ((t - a) / (c - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Shape of a padded part at `t`, from 0 to 1 along its length.
struct Pad {
    half: f32,
    /// Thickness toward the operator, and away.
    front: f32,
    back: f32,
    /// How far the side bolsters rise above the middle.
    bolster: f32,
    /// Center of the section across the thickness.
    at: f32,
}

/// Closed pad `length` long, along z, with the operator toward x.
fn pad(b: &mut Builder, length: f32, shape: impl Fn(f32) -> Pad) {
    let rows = b.segs(26, 8) as usize;
    let sides = b.segs(44, 14) as usize;
    let soft = |v: f32, k: f32| v.signum() * v.abs().powf(k);
    let grid: Vec<Vec<Vec3>> = (0..=rows)
        .map(|i| {
            // Rows crowd toward the rounded ends.
            let t = 0.5 - 0.5 * (i as f32 / rows as f32 * TAU * 0.5).cos();
            let s = shape(t);
            let end = ((t.min(1.0 - t)) * length / 0.045).min(1.0);
            let round = (1.0 - (1.0 - end).powi(2)).max(0.0).sqrt();
            (0..=sides)
                .map(|j| {
                    let (sin, cos) = (j as f32 / sides as f32 * TAU).sin_cos();
                    let y = soft(sin, 0.55);
                    let rise = s.bolster * bump(y.abs(), 0.50, 0.80);
                    let x = if cos > 0.0 {
                        (s.front + rise) * soft(cos, 0.45)
                    } else {
                        s.back * soft(cos, 0.5)
                    };
                    let narrow = 1.0 - 0.10 * (1.0 - round);
                    v3(s.at + x * round, y * s.half * narrow, t * length)
                })
                .collect()
        })
        .collect();
    b.grid(&grid, |i, j| v2(j as f32 * 0.03, i as f32 * 0.03));
}

fn back_pad(t: f32) -> Pad {
    Pad {
        half: 0.232 + 0.012 * bump(t, 0.0, 0.3) - 0.062 * bump(t, 0.55, 1.0),
        front: 0.036 + 0.014 * (1.0 - (t * 3.2 - 1.0).powi(2)).max(0.0),
        back: 0.052 - 0.014 * t,
        bolster: 0.048 * bump(t, 0.02, 0.25) * (1.0 - bump(t, 0.62, 0.92)),
        at: 0.0,
    }
}

fn seat_pad(t: f32) -> Pad {
    Pad {
        half: 0.232 + 0.010 * bump(t, 0.3, 0.9),
        front: 0.050 + 0.012 * bump(t, 0.6, 0.95),
        back: 0.052,
        bolster: 0.034 * bump(t, 0.0, 0.3) * (1.0 - 0.6 * bump(t, 0.8, 1.0)),
        at: 0.0,
    }
}

/// Seam across the pad's face at `t`, or along the inner edge of a bolster.
fn seams(b: &mut Builder, length: f32, shape: &dyn Fn(f32) -> Pad, cross: &[f32], ends: [f32; 2]) {
    b.set(Mat::Matte, PIPING);
    let face = |t: f32, y: f32| {
        let s = shape(t);
        // Follows the soft section between the bolsters.
        let k = (1.0 - (y / s.half).abs().powf(1.0 / 0.55).powi(2)).max(0.0);
        v3(s.at + s.front * k.powf(0.225) + 0.0006, y, t * length)
    };
    for side in [-1.0, 1.0] {
        let path: Vec<Vec3> = (0..=16)
            .map(|k| ends[0] + (ends[1] - ends[0]) * k as f32 / 16.0)
            .map(|t| face(t, side * shape(t).half * 0.50))
            .collect();
        b.tube(&path, 0.0022, 6);
    }
    for &t in cross {
        let w = shape(t).half * 0.50;
        let path: Vec<Vec3> = (0..=8)
            .map(|k| face(t, w * (k as f32 / 4.0 - 1.0)))
            .collect();
        b.tube(&path, 0.0022, 6);
    }
}

fn upholstery(b: &mut Builder) {
    // The cushion lies along x, with the operator above.
    let flat = Affine3A::from_mat3_translation(
        Mat3::from_cols(Vec3::Z, Vec3::NEG_Y, Vec3::X),
        v3(-0.225, 0.0, -0.050),
    );
    let fine = b.detail > 0.6;
    b.set(Mat::Matte, CLOTH);
    b.within(flat, |b| {
        pad(b, 0.50, seat_pad);
        if fine {
            seams(b, 0.50, &seat_pad, &[0.34, 0.72], [0.12, 0.93]);
        }
    });
    let lean =
        Affine3A::from_rotation_translation(Quat::from_rotation_y(-0.17), v3(-0.235, 0.0, -0.045));
    b.within(lean, |b| {
        b.set(Mat::Matte, CLOTH);
        pad(b, 0.66, back_pad);
        if fine {
            // Three ribs behind the shoulder blades.
            seams(
                b,
                0.66,
                &back_pad,
                &[0.28, 0.56, 0.61, 0.66, 0.71],
                [0.08, 0.86],
            );
        }
        b.set(Mat::Matte, CLOTH);
        b.within(Affine3A::from_translation(v3(0.004, 0.0, 0.668)), |b| {
            pad(b, 0.195, |t| Pad {
                half: 0.128 - 0.012 * (2.0 * t - 1.0).powi(2),
                front: 0.042,
                back: 0.046,
                bolster: 0.010,
                at: 0.0,
            });
        });
        b.set(Mat::Satin, 0x1b1c1f);
        for y in [-0.060, 0.060] {
            b.cylinder(v3(0.0, y, 0.62), v3(0.0, y, 0.70), 0.006, 10);
        }
        // Belt along the shoulder nearer to the window.
        b.set(Mat::Matte, 0x3a3b3e);
        b.block(v3(0.090, 0.150, 0.10), v3(0.092, 0.196, 0.40), 0.0);
    });
    if fine {
        b.within(
            Affine3A::from_mat3_translation(
                Mat3::from_cols(Vec3::X, Vec3::Z, Vec3::NEG_Y),
                v3(0.185, -0.2475, -0.052),
            ),
            |b| {
                b.set(Mat::Matte, CLOTH);
                engrave(b, "RECARO", 0.012, 0.0012);
            },
        );
    }
}

/// Suspension under the cushion, down to `z0`.
fn pedestal(b: &mut Builder, z0: f32) {
    b.set(Mat::Satin, 0x1b1c1e);
    b.block(
        CUSHION + v3(-0.215, -0.205, -0.155),
        CUSHION + v3(0.235, 0.205, -0.092),
        0.012,
    );
    b.block(v3(-0.09, -0.20, z0), v3(0.30, 0.20, z0 + 0.035), 0.008);
    if b.detail > 0.6 {
        // Slide lever, height knob, and recline wheel.
        b.tube(
            &[
                CUSHION + v3(0.10, -0.215, -0.120),
                CUSHION + v3(0.24, -0.225, -0.120),
                CUSHION + v3(0.28, -0.20, -0.115),
            ],
            0.006,
            8,
        );
        for side in [-1.0, 1.0] {
            b.lathe(
                CUSHION + v3(-0.205, side * 0.225, -0.040),
                Vec3::Y * side,
                &[(0.045, 0.0), (0.045, 0.014), (0.038, 0.022), (0.0, 0.024)],
                24,
            );
        }
    }
    b.set(Mat::Rubber, 0x1b1b1d);
    let (low, high) = (z0 + 0.03, -0.095);
    let folds = 6;
    let mut p = vec![(0.0, 0.0), (0.165, 0.0)];
    for k in 0..folds {
        let z = (high - low) * (k as f32 + 0.5) / folds as f32;
        p.push((if k % 2 == 0 { 0.178 } else { 0.155 }, z));
    }
    p.push((0.170, high - low));
    b.lathe(v3(0.10, 0.0, low), Vec3::Z, &p, 24);
}

impl Cab<'_> {
    /// Air-suspended operator's seat with a tall back.
    pub fn seat(&mut self) {
        let place = self.place;
        self.fixed("cab.seat", Level::Near, |b| {
            b.within(Affine3A::from_translation(place.seat), |b| {
                b.within(Affine3A::from_translation(CUSHION), upholstery);
                pedestal(b, place.floor - place.seat.z);
            });
        });
    }
}
