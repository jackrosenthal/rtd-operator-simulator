//! Exterior parts shared between vehicle types.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Affine3A, Quat, Vec2, Vec3};

use crate::build::{Builder, fillet, rim};
use crate::palette::Mat;
use crate::patch::{Charted, Flat, Patch};
use crate::region::{Region, arc};
use crate::skin::Chart;

pub const BLACK: u32 = 0x1a1b1d;
pub const RUBBER: u32 = 0x161617;
pub const AMBER: u32 = 0xe08a1a;
pub const RED: u32 = 0xa01820;

pub fn v2(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

pub fn v3(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

pub fn shift(x: f32, y: f32, z: f32) -> Affine3A {
    Affine3A::from_translation(v3(x, y, z))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pane {
    Fixed,
    /// Hinged vent above this height.
    Vent(f32),
    /// Two halves that slide, as beside the operator.
    Sliding,
}

/// Framed window in a layout rectangle.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub min: Vec2,
    pub max: Vec2,
    pub radius: f32,
    pub pane: Pane,
    /// Width of the black frame; 0 for frameless glass.
    pub frame: f32,
    /// Size of a corner cut off at the bottom rear, or zero.
    pub slant: Vec2,
}

impl Window {
    pub fn new(x: [f32; 2], z: [f32; 2], pane: Pane) -> Self {
        Self {
            min: v2(x[0], z[0]),
            max: v2(x[1], z[1]),
            radius: 0.09,
            pane,
            frame: 0.045,
            slant: Vec2::ZERO,
        }
    }

    pub fn opening(&self, segments: u32) -> Region {
        self.outline(0.0, segments)
    }

    pub fn glass(&self, segments: u32) -> Region {
        self.outline(self.frame, segments)
    }

    /// Outline `inset` inside the opening.
    fn outline(&self, inset: f32, segments: u32) -> Region {
        let (lo, hi) = (self.min + Vec2::splat(inset), self.max - Vec2::splat(inset));
        let radius = (self.radius - inset).max(0.01);
        if self.slant == Vec2::ZERO {
            return Region::rounded(lo, hi, radius, segments);
        }
        // Moving the slanted edge inward changes the size of the cut.
        let k = 1.0 + inset * (self.slant.recip().length() - self.slant.recip().element_sum());
        let cut = self.slant * k;
        let ring = [
            v2((lo.x + hi.x) * 0.5, hi.y),
            v2(lo.x, hi.y),
            lo,
            v2(hi.x - cut.x, lo.y),
            v2(hi.x, lo.y + cut.y),
            hi,
            v2((lo.x + hi.x) * 0.5, hi.y),
        ];
        let ring = fillet(&ring.map(|p| p.extend(0.0)), radius, segments);
        Region::polygon(ring[..ring.len() - 1].iter().map(|p| p.truncate()))
    }

    /// Frame, gasket, and vent bar, with the glass set back.
    pub fn build(&self, b: &mut Builder, patch: &dyn Patch) {
        if b.detail < 0.2 {
            // Lies on the paint, which has no opening.
            b.set(Mat::Satin, 0x181b1e);
            let r = Region::rect(self.min, self.max);
            b.sheet(patch, &r, 0.004, rim(0.0, 0.0));
            return;
        }
        let segs = b.segs(6, 1);
        let glass = self.glass(segs);
        if b.detail > 0.35 {
            b.set(Mat::Satin, BLACK);
            let f = self.frame;
            let path = &self.opening(segs).shapes[0][0];
            // Around the opening: gasket lip over the paint, flat frame, and
            // a step down to the glass.
            let hole: Vec<Vec2> = path.iter().rev().copied().collect();
            let full = [
                v2(-0.010, 0.0),
                v2(-0.008, 0.007),
                v2(0.004, 0.009),
                v2(0.008, 0.005),
                v2(f - 0.008, 0.005),
                v2(f - 0.004, 0.003),
                v2(f, -0.010),
            ];
            if b.detail > 0.6 {
                b.bead(patch, &hole, true, &full);
            } else {
                b.bead(patch, &hole, true, &[full[0], full[2], full[4], full[6]]);
            }
            match self.pane {
                Pane::Vent(z) => {
                    let (x0, x1) = (self.min.x + f - 0.002, self.max.x - f + 0.002);
                    b.sheet(
                        patch,
                        &Region::rect(v2(x0, z - 0.022), v2(x1, z + 0.022)),
                        0.003,
                        rim(0.003, 0.014),
                    );
                }
                Pane::Sliding => {
                    let x = (self.min.x + self.max.x) * 0.5;
                    b.sheet(
                        patch,
                        &Region::rect(
                            v2(x - 0.02, self.min.y + f - 0.002),
                            v2(x + 0.02, self.max.y - f + 0.002),
                        ),
                        0.001,
                        rim(0.003, 0.014),
                    );
                }
                Pane::Fixed => {}
            }
        } else if self.frame > 0.0 {
            b.set(Mat::Satin, BLACK);
            b.sheet(patch, &self.opening(1).minus(&glass), 0.0, rim(0.0, 0.0));
        }
        // Riders sit behind darker glass than the operator.
        let riders = self.min.x > 1.8;
        b.set(Mat::Glass, if riders { 0xb4b4b4 } else { 0xffffff });
        b.sheet(patch, &glass, -0.006, rim(0.0, 0.0));
    }

    /// Inner frame, seen from the seats, `depth` inside the outer skin.
    pub fn trim(&self, b: &mut Builder, patch: &dyn Patch, depth: f32) {
        let segs = b.segs(6, 1);
        let f = self.frame;
        b.set(Mat::Matte, 0x202123);
        let path = &self.glass(segs).shapes[0][0];
        // Seen from inside, so the profile runs from the glass toward the
        // wall, on the inner side.
        let out: Vec<Vec2> = path.to_vec();
        b.bead(
            &Behind(patch, depth),
            &out.iter().rev().copied().collect::<Vec<_>>(),
            true,
            &[
                v2(-f - 0.012, 0.0),
                v2(-f - 0.010, 0.012),
                v2(-0.012, 0.014),
                v2(0.0, 0.004),
                v2(0.002, -depth + 0.006),
            ],
        );
        if let Pane::Vent(z) = self.pane {
            let (x0, x1) = (self.min.x + f, self.max.x - f);
            b.lining(
                patch,
                &Region::rect(v2(x0, z - 0.024), v2(x1, z + 0.024)),
                -0.02,
            );
        }
        let operator = self.pane == Pane::Sliding && self.max.x < 1.8;
        if operator {
            self.stiles(b, patch, depth);
            if b.detail > 0.6 {
                self.fittings(b, patch, depth);
            }
        }
    }

    /// Where the halves of the operator's window meet, inside, between the
    /// lower and the upper frame.
    fn stiles(&self, b: &mut Builder, patch: &dyn Patch, depth: f32) {
        let inner = Behind(patch, depth);
        let middle = (self.min.x + self.max.x) * 0.5;
        let z = [self.min.y + self.frame, self.max.y - self.frame];
        let strip = |x: [f32; 2]| Region::rect(v2(middle + x[0], z[0]), v2(middle + x[1], z[1]));
        b.set(Mat::Matte, 0x131416);
        if b.detail < 0.6 {
            b.sheet(&inner, &strip([-0.020, 0.020]), 0.004, rim(0.003, 0.045));
            return;
        }
        b.sheet(&inner, &strip([-0.020, -0.0045]), 0.004, rim(0.003, 0.045));
        b.sheet(&inner, &strip([0.0045, 0.020]), -0.002, rim(0.003, 0.040));
        b.set(Mat::Rubber, 0x0c0d0e);
        b.sheet(&inner, &strip([-0.026, 0.026]), -0.018, rim(0.002, 0.020));
    }

    /// Rubber seal, tracks, and screws of the operator's window, inside.
    fn fittings(&self, b: &mut Builder, patch: &dyn Patch, depth: f32) {
        let inner = Behind(patch, depth);
        let path: Vec<Vec2> = self.glass(b.segs(6, 1)).shapes[0][0]
            .iter()
            .rev()
            .copied()
            .collect();
        b.set(Mat::Rubber, 0x0c0d0e);
        b.bead(
            &inner,
            &path,
            true,
            &[
                v2(-0.0150, 0.0120),
                v2(-0.0135, 0.0165),
                v2(-0.0100, 0.0190),
                v2(-0.0050, 0.0190),
                v2(0.0, 0.0165),
                v2(0.0040, 0.0110),
                v2(0.0060, 0.006 - depth),
            ],
        );
        let (lo, hi) = (
            self.min + Vec2::splat(self.frame),
            self.max - Vec2::splat(self.frame),
        );
        b.set(Mat::Steel, 0x9b9da0);
        for z in [lo.y + 0.004, hi.y - 0.010] {
            let track = Region::rect(v2(lo.x + 0.05, z), v2(hi.x - 0.05, z + 0.006));
            b.sheet(&Behind(patch, depth * 0.5), &track, 0.0, rim(0.001, 0.012));
        }
        b.set(Mat::Steel, SCREW);
        let out = 0.035;
        let level = [0.10, 0.37, 0.63, 0.90]
            .into_iter()
            .flat_map(|t| [lo.y - out, hi.y + out].map(|z| v2(lo.x + (hi.x - lo.x) * t, z)));
        let upright = [0.2, 0.5, 0.8]
            .into_iter()
            .flat_map(|t| [lo.x - out, hi.x + out].map(|x| v2(x, lo.y + (hi.y - lo.y) * t)));
        for p in level.chain(upright) {
            let n = inner.normal(p);
            screw(b, inner.at(p) + n * 0.0125, n);
        }
    }
}

/// Blackened steel.
pub const SCREW: u32 = 0x3a3b3d;

/// Head of a socket screw, 11 mm across.
pub fn screw(b: &mut Builder, at: Vec3, normal: Vec3) {
    let head = [
        (0.0055, 0.0),
        (0.0048, 0.0019),
        (0.0024, 0.0024),
        (0.0019, 0.0006),
        (0.0, 0.0006),
    ];
    b.lathe(at, normal, &head, 10);
}

/// The inner face of a wall `.1` thick: same layout, seen from behind.
pub struct Behind<'a>(pub &'a dyn Patch, pub f32);

impl Patch for Behind<'_> {
    fn at(&self, p: Vec2) -> Vec3 {
        self.0.above(p, -self.1)
    }

    fn normal(&self, p: Vec2) -> Vec3 {
        -self.0.normal(p)
    }

    fn knots(&self, min: Vec2, max: Vec2) -> [Vec<f32>; 2] {
        self.0.knots(min, max)
    }

    fn right_handed(&self) -> bool {
        !self.0.right_handed()
    }
}

/// Opening over a wheel: straight legs, and a round or chamfered top.
#[derive(Clone, Copy, Debug)]
pub struct Arch {
    pub center: f32,
    pub half: f32,
    pub top: f32,
    pub bottom: f32,
    /// Horizontal and vertical size of the corner cuts; 0 for a round arch.
    pub cut: Vec2,
    /// White lip, as on fiberglass fenders, instead of black rubber.
    pub white: bool,
}

impl Arch {
    /// Open path from the front foot, over the top, to the rear foot, in
    /// layout coordinates.
    pub fn path(&self, segments: u32) -> Vec<Vec2> {
        let (c, h) = (self.center, self.half);
        if self.cut.x > 0.0 {
            let k = 0.06;
            let (cx, cy) = (self.cut.x, self.cut.y);
            let pts = [
                v3(c - h, self.bottom, 0.0),
                v3(c - h, self.top - cy, 0.0),
                v3(c - h + cx, self.top, 0.0),
                v3(c + h - cx, self.top, 0.0),
                v3(c + h, self.top - cy, 0.0),
                v3(c + h, self.bottom, 0.0),
            ];
            fillet(&pts, k * 2.0, (segments / 4).max(1))
                .into_iter()
                .map(|p| p.truncate())
                .collect()
        } else {
            let z = self.top - h;
            let mut out = vec![v2(c - h, self.bottom)];
            out.extend(arc(v2(c, z.max(self.bottom)), h, PI, 0.0, segments));
            out.push(v2(c + h, self.bottom));
            out
        }
    }

    pub fn region(&self, segments: u32) -> Region {
        let mut p = self.path(segments);
        let (a, b) = (p[0].x, p[p.len() - 1].x);
        p.push(v2(b, self.bottom - 0.5));
        p.push(v2(a, self.bottom - 0.5));
        Region::polygon(p)
    }

    /// Fender lip, `width` wide and `proud` of the panel.
    pub fn lip(&self, b: &mut Builder, patch: &dyn Patch, width: f32, proud: f32) {
        let segs = b.segs(20, 6);
        // The panel lies outside the arch: on the left walking front to rear.
        let path = self.path(segs);
        if self.white {
            b.set(Mat::Gloss, 0xf0f0ee);
        } else {
            b.set(Mat::Matte, BLACK);
        }
        let w = width;
        let p = [
            v2(-w, 0.0),
            v2(-w + 0.006, proud * 0.5),
            v2(-w * 0.45, proud),
            v2(-0.012, proud),
            v2(0.0, proud * 0.6),
            v2(0.004, -0.05),
        ];
        if b.detail > 0.35 {
            b.bead(patch, &path, false, &p);
        } else {
            b.bead(patch, &path, false, &[p[0], p[2], p[5]]);
        }
    }

    /// Dark housing behind the opening, `depth` deep.  `side` is -1 on the
    /// right.
    pub fn well(&self, b: &mut Builder, half_width: f32, side: f32, depth: f32) {
        b.set(Mat::Matte, 0x0c0c0d);
        let segs = b.segs(12, 4);
        let path = self.path(segs);
        let (y0, y1) = (side * (half_width - 0.01), side * (half_width - depth));
        for w in path.windows(2) {
            let p = [
                v3(-w[0].x, y0, w[0].y),
                v3(-w[1].x, y0, w[1].y),
                v3(-w[1].x, y1, w[1].y),
                v3(-w[0].x, y1, w[0].y),
            ];
            // Seen from below.
            let n = (p[1] - p[0]).cross(p[3] - p[0]);
            let c = v3(-self.center, 0.0, self.bottom);
            if n.dot(c - p[0].with_y(0.0)) > 0.0 {
                b.quad(p);
            } else {
                b.quad([p[3], p[2], p[1], p[0]]);
            }
        }
        let frame = Flat::new(v3(0.0, y1, 0.0), v3(-side, 0.0, 0.0), Vec3::Z);
        let r = Region::polygon(
            self.region(segs).shapes[0][0]
                .iter()
                .map(|p| v2(p.x * side, p.y.max(self.bottom - 0.05))),
        );
        b.sheet(&frame, &r, 0.0, rim(0.0, 0.0));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rims {
    /// Polished aluminum with ten hand holes.
    Aluminum,
    /// White painted steel with eight holes, as on vans.
    Steel,
}

/// Wheel centered on the origin, facing +y.  `dual` sets the dish deep and
/// adds an inner tire.
pub fn wheel(b: &mut Builder, radius: f32, dual: bool, rims: Rims) {
    let van = rims == Rims::Steel;
    let (tw, rr) = if van { (0.235, 0.213) } else { (0.285, 0.292) };
    if b.detail < 0.2 {
        let y = tw * 0.5 + if dual { 0.30 } else { 0.0 };
        b.set(Mat::Rubber, RUBBER);
        let tire = [(radius, 0.0), (radius, y + tw * 0.5), (rr, y + tw * 0.5)];
        b.lathe(v3(0.0, -y, 0.0), Vec3::Y, &tire, 10);
        b.set(Mat::Satin, 0xa8a8a4);
        let hub = [(rr, 0.0), (0.0, 0.01)];
        b.lathe(v3(0.0, tw * 0.5, 0.0), Vec3::Y, &hub, 10);
        return;
    }
    let sides = b.segs(48, 10);
    let h = tw * 0.5;
    let r = radius;
    let tire = |b: &mut Builder, y: f32| {
        b.set(Mat::Rubber, 0x222223);
        let o = v3(0.0, y, 0.0);
        if b.detail > 0.6 {
            let mut p = vec![
                (rr - 0.004, -h + 0.035),
                (rr + 0.012, -h + 0.016),
                (rr + 0.05, -h + 0.002),
                ((rr + r) * 0.5, -h),
                (r - 0.05, -h + 0.006),
                (r - 0.016, -h + 0.016),
                (r - 0.004, -h + 0.028),
            ];
            // Tread with circumferential grooves.
            let ribs = 5;
            let w = (tw - 0.056) / ribs as f32;
            for i in 0..ribs {
                let y0 = -h + 0.028 + w * i as f32;
                let g = 0.0045;
                if i > 0 {
                    p.push((r - 0.012, y0 - g + 0.001));
                    p.push((r - 0.012, y0 + g - 0.001));
                }
                p.push((r, y0 + g));
                p.push((r, y0 + w - g));
            }
            p.extend([
                (r - 0.004, h - 0.028),
                (r - 0.016, h - 0.016),
                (r - 0.05, h - 0.006),
                ((rr + r) * 0.5, h),
                (rr + 0.05, h - 0.002),
                (rr + 0.012, h - 0.016),
                (rr - 0.004, h - 0.035),
            ]);
            b.lathe_exact(o, Vec3::Y, &p, sides, 0.0);
        } else {
            b.lathe_exact(
                o,
                Vec3::Y,
                &[
                    (rr, -h + 0.02),
                    (r - 0.03, -h),
                    (r, -h + 0.03),
                    (r, h - 0.03),
                    (r - 0.03, h),
                    (rr, h - 0.02),
                ],
                sides,
                0.0,
            );
        }
    };
    tire(b, 0.0);
    if dual {
        tire(b, -tw - 0.045);
    }
    if b.detail < 0.2 {
        b.set(Mat::Alloy, 0x909090);
        b.lathe_exact(
            Vec3::ZERO,
            Vec3::Y,
            &[(rr, h - 0.03), (0.0, h - 0.05)],
            sides,
            0.0,
        );
        return;
    }
    let (mat, color) = match rims {
        Rims::Aluminum => (Mat::Alloy, 0xf0f0f0),
        Rims::Steel => (Mat::Satin, 0xe4e4e0),
    };
    b.set(mat, color);
    // The disc sits near the outer face on the front, and deep inside a dual.
    let disc = if dual { -h + 0.05 } else { h - 0.055 };
    let hub = if van { 0.075 } else { 0.115 };
    b.lathe_exact(
        Vec3::ZERO,
        Vec3::Y,
        &[
            (rr - 0.030, -h),
            (rr - 0.008, disc - 0.02),
            (rr - 0.012, h - 0.05),
            (rr + 0.006, h - 0.026),
            (rr + 0.016, h - 0.008),
            (rr + 0.010, h - 0.002),
            (rr - 0.004, h - 0.012),
            (rr - 0.020, h - 0.045),
            (rr - 0.028, disc + 0.012),
        ],
        sides,
        0.0,
    );
    // Disc with hand holes.
    let frame = Flat::new(v3(0.0, disc, 0.0), Vec3::NEG_X, Vec3::Z);
    let holes = if van { 8 } else { 10 };
    let ring = (rr - 0.026 + hub + 0.03) * 0.5 + if van { 0.01 } else { 0.03 };
    let seg = b.segs(40, 10);
    let mut plate = Region::circle(Vec2::ZERO, rr - 0.024, seg);
    if b.detail > 0.35 {
        for i in 0..holes {
            let a = (i as f32 + 0.5) / holes as f32 * TAU;
            let hole = Region::circle(
                Vec2::from_angle(a) * ring,
                if van { 0.019 } else { 0.027 },
                b.segs(14, 6),
            );
            plate = plate.minus(&hole);
        }
    }
    b.sheet(&frame, &plate, 0.012, rim(0.004, 0.022));
    b.set(Mat::Matte, 0x0b0b0b);
    b.sheet(
        &frame,
        &Region::circle(Vec2::ZERO, rr - 0.024, b.segs(24, 8)),
        -0.03,
        rim(0.0, 0.0),
    );
    // Hub, cap, and lug nuts.
    let out = if dual { 0.13 } else { 0.05 };
    let o = v3(0.0, disc + 0.012, 0.0);
    b.set(Mat::Matte, 0x2a2b2c);
    b.lathe(
        o,
        Vec3::Y,
        &[
            (hub * 0.92, 0.0),
            (hub * 0.86, 0.012),
            (hub * 0.62, 0.02),
            (hub * 0.58, out),
            (hub * 0.5, out + 0.012),
            (0.0, out + 0.014),
        ],
        28,
    );
    if b.detail > 0.35 {
        let lugs = if van { 8 } else { 10 };
        for i in 0..lugs {
            let d = Vec2::from_angle(i as f32 / lugs as f32 * TAU) * (hub + 0.022);
            let at = o + v3(d.x, 0.0, d.y);
            b.set(Mat::Chrome, 0xc8c4bc);
            b.lathe_exact(
                at,
                Vec3::Y,
                &[(0.0165, 0.0), (0.0165, 0.018), (0.012, 0.022), (0.0, 0.022)],
                6,
                0.3 * i as f32,
            );
        }
    }
}

/// Oval clearance lamp on a surface, with the lens in a separate builder pass.
pub fn marker(b: &mut Builder, patch: &dyn Patch, at: Vec2, size: Vec2, mat: Mat, color: u32) {
    let segs = b.segs(4, 1);
    if b.detail > 0.6 {
        b.set(Mat::Matte, BLACK);
        let s = size * 0.5 + Vec2::splat(0.006);
        b.sheet(
            patch,
            &Region::rounded(at - s, at + s, s.min_element() * 0.6, segs),
            0.004,
            rim(0.002, 0.006),
        );
    }
    b.set(mat, color);
    let s = size * 0.5 - Vec2::splat(0.006);
    b.sheet(
        patch,
        &Region::rounded(at - s, at + s, s.min_element() * 0.6, segs),
        0.012,
        rim(0.006, 0.012),
    );
}

/// Round lamp: chrome or black bezel, colored reflector, and clear lens.
pub fn round_lamp(
    b: &mut Builder,
    origin: Vec3,
    normal: Vec3,
    radius: f32,
    bezel: (Mat, u32),
    face: (Mat, u32),
) {
    b.set(bezel.0, bezel.1);
    let r = radius;
    b.lathe(
        origin,
        normal,
        &[
            (r + 0.014, 0.0),
            (r + 0.012, 0.012),
            (r + 0.004, 0.018),
            (r, 0.012),
            (r - 0.002, 0.0),
        ],
        28,
    );
    b.set(face.0, face.1);
    b.lathe(
        origin,
        normal,
        &[(r, 0.006), (r * 0.9, 0.013), (r * 0.5, 0.017), (0.0, 0.018)],
        28,
    );
}

/// Wire mesh in front of a dark cavity.
pub fn grille(b: &mut Builder, patch: &dyn Patch, region: &Region, bar: (Mat, u32)) {
    b.set(bar.0, bar.1);
    b.sheet(patch, region, 0.0, rim(0.0, 0.004));
    b.set(Mat::Holes, 0xffffff);
    b.sheet(patch, region, 0.0016, rim(0.0, 0.0));
}

/// One pantograph wiper: pivot at the origin, the blade up along +z when the
/// angle is 0, and the glass behind, toward -x.  `reach` is the distance from
/// the pivot to the blade's middle.
pub fn wiper(b: &mut Builder, reach: f32, blade: f32) {
    b.set(Mat::Matte, 0x141415);
    b.cylinder(v3(-0.03, 0.0, 0.0), v3(0.035, 0.0, 0.0), 0.022, 14);
    let tip = v3(0.045, 0.0, reach);
    b.tube(
        &fillet(
            &[v3(0.025, 0.0, 0.0), v3(0.06, 0.004, reach * 0.35), tip],
            0.3,
            4,
        ),
        0.0075,
        8,
    );
    b.tube(
        &[v3(0.025, 0.03, 0.02), v3(0.052, 0.022, reach * 0.9)],
        0.005,
        6,
    );
    let h = blade * 0.5;
    b.block(
        v3(0.022, -0.006, reach - h),
        v3(0.036, 0.006, reach + h),
        0.003,
    );
    b.block(
        v3(0.03, -0.004, reach - h * 0.55),
        v3(0.046, 0.004, reach + h * 0.55),
        0.003,
    );
    b.set(Mat::Rubber, 0x101010);
    b.block(
        v3(0.006, -0.0018, reach - h),
        v3(0.022, 0.0018, reach + h),
        0.0,
    );
}

/// Folding rack for two bikes.  The origin is the mount on the bumper, x
/// points away from the bus, and the rack is deployed; fold about y.
pub fn bike_rack(b: &mut Builder, frame: (Mat, u32)) {
    let r = 0.0125;
    b.set(frame.0, frame.1);
    for x in [0.29, 0.64] {
        for z in [-0.02, 0.05] {
            // Trays: pairs of rails with a rounded nose.
            b.tube(
                &fillet(
                    &[
                        v3(x - 0.05, -0.72, z),
                        v3(x + 0.05, -0.72, z),
                        v3(x + 0.05, 0.72, z),
                        v3(x - 0.05, 0.72, z),
                        v3(x - 0.05, -0.70, z),
                    ],
                    0.05,
                    5,
                ),
                r * 0.8,
                8,
            );
        }
        for i in 0..7 {
            let y = -0.66 + 0.22 * i as f32;
            b.tube(
                &[
                    v3(x - 0.05, y, 0.05),
                    v3(x - 0.02, y, -0.02),
                    v3(x + 0.02, y, -0.02),
                    v3(x + 0.05, y, 0.05),
                ],
                0.006,
                6,
            );
        }
        // Spring arm that holds the front wheel.
        b.tube(
            &fillet(
                &[
                    v3(x, 0.42, 0.03),
                    v3(x + 0.02, 0.50, 0.42),
                    v3(x + 0.06, 0.62, 0.50),
                ],
                0.08,
                5,
            ),
            0.011,
            8,
        );
    }
    for y in [-0.24, 0.24] {
        b.block(
            v3(0.02, y - 0.02, -0.055),
            v3(0.68, y + 0.02, -0.025),
            0.005,
        );
    }
    b.set(Mat::Matte, BLACK);
    b.block(v3(-0.04, -0.3, -0.12), v3(0.1, 0.3, -0.05), 0.012);
    b.set(Mat::Satin, 0xf0c020);
    b.block(v3(0.1, -0.07, -0.105), v3(0.104, 0.07, -0.065), 0.0);
    // Flag that the operator sees over the dash while the rack is folded.
    b.set(Mat::Satin, 0xea6426);
    b.tube(
        &[
            v3(0.44, 0.20, 0.02),
            v3(0.70, 0.245, -0.03),
            v3(0.97, 0.33, -0.08),
        ],
        0.006,
        8,
    );
    b.set(Mat::Matte, BLACK);
    b.tube(
        &fillet(
            &[
                v3(0.68, -0.06, 0.0),
                v3(0.74, -0.05, 0.06),
                v3(0.74, 0.05, 0.06),
                v3(0.68, 0.06, 0.0),
            ],
            0.03,
            4,
        ),
        0.01,
        8,
    );
}

/// Transit mirror head: tall housing with flat glass above a convex glass.
/// The glass faces -x, and the mount is at the top.  Returns the centers and
/// sizes of both glasses.
pub fn mirror_head(b: &mut Builder) -> [(Vec3, Vec2); 2] {
    b.set(Mat::Satin, 0x1c1d1f);
    let glasses = [
        (v3(-0.004, 0.0, -0.23), v2(0.222, 0.312)),
        (v3(-0.004, 0.0, -0.51), v2(0.192, 0.152)),
    ];
    if b.detail < 0.35 {
        b.block(v3(0.0, -0.12, -0.40), v3(0.11, 0.12, -0.06), 0.0);
        b.block(v3(0.0, -0.11, -0.60), v3(0.09, 0.11, -0.42), 0.0);
        return glasses;
    }
    let shell = |b: &mut Builder, z0: f32, z1: f32, w: f32, depth: f32| {
        // Rounded back, flat front.
        let n = b.segs(8, 3) as usize;
        let rows: Vec<Vec<Vec3>> = (0..=n)
            .map(|i| {
                let a = i as f32 / n as f32 * FRAC_PI_2;
                let (s, c) = (a.sin(), a.cos().max(0.0));
                let (hw, hz) = (
                    w * 0.5 * (0.35 + 0.65 * c.powf(0.6)),
                    (z1 - z0) * 0.5 * (0.45 + 0.55 * c.powf(0.6)),
                );
                let mid = (z0 + z1) * 0.5;
                let mut ring: Vec<Vec3> = crate::region::rounded_rect(
                    v2(-hw, mid - hz),
                    v2(hw, mid + hz),
                    [hw.min(hz) * 0.45; 4],
                    4,
                )
                .into_iter()
                .map(|p| v3(depth * s, p.x, p.y))
                .collect();
                ring.push(ring[0]);
                ring
            })
            .collect();
        b.grid(&rows, |_, _| Vec2::ZERO);
        let last = rows.last().expect("rows");
        let c = last.iter().sum::<Vec3>() / last.len() as f32;
        for w in last.windows(2) {
            let i = [c, w[0], w[1]].map(|p| b.vertex(p, Vec3::X, Vec2::ZERO));
            b.faces(&i);
        }
        // Lip around the glass.
        let f = Flat::new(Vec3::ZERO, Vec3::NEG_Y, Vec3::Z);
        let outer = Region::rounded(v2(-w * 0.5, z0), v2(w * 0.5, z1), w * 0.2, 4);
        let inner = Region::rounded(
            v2(-w * 0.5 + 0.014, z0 + 0.014),
            v2(w * 0.5 - 0.014, z1 - 0.014),
            w * 0.17,
            4,
        );
        b.sheet(&f, &outer.minus(&inner), 0.0, rim(0.0, 0.012));
    };
    shell(b, -0.40, -0.06, 0.25, 0.12);
    shell(b, -0.60, -0.42, 0.22, 0.10);
    b.cylinder(v3(0.05, 0.0, -0.08), v3(0.05, 0.0, 0.04), 0.022, 14);
    glasses
}

/// Rounded glass for a [`mirror_head`], with UVs over 0..1.
pub fn mirror_glass(b: &mut Builder, size: Vec2) {
    let f = Flat::new(Vec3::ZERO, Vec3::NEG_Y, Vec3::Z);
    b.set(Mat::Slot, 0xffffff);
    let r = Region::rounded(size * -0.5, size * 0.5, size.min_element() * 0.17, 5);
    let start = b.mesh.positions.len();
    b.sheet(&f, &r, 0.0, rim(0.0, 0.0));
    for uv in &mut b.mesh.uvs[start..] {
        *uv = v2(uv.x, uv.y) / size + 0.5;
    }
}

/// Glazed door leaf in the frame's x and z, facing -y: `width` from x = 0,
/// and from z = 0 up to `height`.
#[derive(Clone, Copy, Debug)]
pub struct Leaf {
    pub width: f32,
    pub height: f32,
    pub frame: (Mat, u32),
    /// Width of the metal around the glass.
    pub border: f32,
    /// Height of the solid part below the glass.
    pub kick: f32,
    pub midrail: Option<f32>,
    /// Paints the solid part below the glass, inside the frame.
    pub panel: bool,
}

impl Leaf {
    /// `flip` mirrors the leaf, so that x runs toward the front of the bus.
    /// `at` is the body side, and the layout position of the leaf's origin.
    pub fn build(&self, b: &mut Builder, flip: f32, at: (Chart, Vec2)) {
        let f = Charted {
            patch: Flat::new(Vec3::ZERO, v3(1.0, 0.0, 0.0), Vec3::Z),
            chart: at.0,
            origin: at.1,
            along: if at.0 == Chart::Right { -1.0 } else { 1.0 },
        };
        let (w, h, bd) = (self.width, self.height, self.border);
        let xs = |a: f32, c: f32| {
            if flip < 0.0 { (-c, -a) } else { (a, c) }
        };
        let rect = |a: f32, z0: f32, c: f32, z1: f32, r: f32, s: u32| {
            let (x0, x1) = xs(a, c);
            Region::rounded(v2(x0, z0), v2(x1, z1), r, s)
        };
        let seg = b.segs(4, 1);
        let outer = rect(0.012, 0.012, w - 0.012, h - 0.01, 0.012, 1);
        let glass = rect(bd, self.kick, w - bd, h - bd * 0.9, 0.03, seg);
        let low = rect(bd, bd * 0.9, w - bd, self.kick - 0.012, 0.012, 1);
        if b.detail < 0.2 {
            b.set(self.frame.0, self.frame.1);
            b.sheet(&f, &rect(0.0, 0.0, w, h, 0.0, 1), 0.0, rim(0.0, 0.0));
            if self.panel {
                b.set(Mat::Paint, 0xffffff);
                b.sheet(&f, &low, 0.004, rim(0.0, 0.0));
            }
            b.set(Mat::Satin, 0x181b1e);
            b.sheet(
                &f,
                &rect(bd, self.kick, w - bd, h - bd, 0.0, 1),
                0.004,
                rim(0.0, 0.0),
            );
            return;
        }
        b.set(self.frame.0, self.frame.1);
        let t = 0.017;
        b.sheet(&f, &outer.minus(&glass), t, rim(0.003, t));
        if self.panel {
            b.set(Mat::Paint, 0xffffff);
            b.sheet(&f, &low, t + 0.002, rim(0.001, 0.003));
            b.set(self.frame.0, self.frame.1);
        }
        // The livery covers only the outer face.
        if self.frame.0 == Mat::Paint {
            b.set(Mat::Satin, 0x242629);
        }
        b.within(Affine3A::from_rotation_z(PI), |b| {
            let mirror = |r: &Region| Region::polygon(r.shapes[0][0].iter().map(|p| v2(-p.x, p.y)));
            b.sheet(&f, &mirror(&outer).minus(&mirror(&glass)), t, rim(0.003, t));
        });
        if b.detail > 0.35 {
            // Gasket on both faces.
            b.set(Mat::Rubber, RUBBER);
            let hole: Vec<Vec2> = glass.shapes[0][0].iter().rev().copied().collect();
            for back in [false, true] {
                let path: Vec<Vec2> = if back {
                    glass.shapes[0][0].iter().map(|p| v2(-p.x, p.y)).collect()
                } else {
                    hole.clone()
                };
                b.within(
                    Affine3A::from_rotation_z(if back { PI } else { 0.0 }),
                    |b| {
                        b.bead(
                            &f,
                            &path,
                            true,
                            &[
                                v2(-0.010, t),
                                v2(-0.007, t + 0.004),
                                v2(0.006, t + 0.002),
                                v2(0.012, 0.003),
                            ],
                        );
                    },
                );
            }
            if let Some(z) = self.midrail {
                b.set(self.frame.0, 0x26272a);
                let (x0, x1) = xs(bd, w - bd);
                b.block(v3(x0, -0.012, z - 0.014), v3(x1, 0.012, z + 0.014), 0.004);
            }
        }
        b.set(Mat::Glass, 0xffffff);
        b.sheet(&f, &glass, 0.0, rim(0.0, 0.0));
        // Rubber on the edges.
        b.set(Mat::Rubber, RUBBER);
        for (a, c) in [(0.0, 0.014), (w - 0.014, w)] {
            let (x0, x1) = xs(a, c);
            b.block(v3(x0, -0.02, 0.0), v3(x1, 0.02, h), 0.006);
        }
    }
}

/// Roof hatch with a raised lid.
pub fn hatch(b: &mut Builder, at: Vec3) {
    b.set(Mat::Satin, 0xe6e6e0);
    b.block(
        at + v3(-0.40, -0.34, -0.02),
        at + v3(0.40, 0.34, 0.035),
        0.02,
    );
    b.block(
        at + v3(-0.31, -0.26, 0.03),
        at + v3(0.31, 0.26, 0.075),
        0.03,
    );
    b.set(Mat::Matte, 0xb8b8b2);
    b.block(
        at + v3(0.08, -0.05, 0.07),
        at + v3(0.16, 0.05, 0.085),
        0.008,
    );
}

/// Turns local axes so that +x points along `normal` with z up.
pub fn aim(origin: Vec3, normal: Vec3) -> Affine3A {
    Affine3A::from_rotation_translation(rtd_render::facing(normal, Vec3::Z), origin)
}

pub fn turn_z(a: f32) -> Affine3A {
    Affine3A::from_quat(Quat::from_rotation_z(a))
}
