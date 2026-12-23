//! License plates and lettering.

use glam::{Affine3A, Vec2, Vec3};
use rtd_render::{Image, MeshData};

use super::Kit;
use crate::build::Builder;
use crate::canvas::{Align, Art, Atlas, Face, Uv};
use crate::palette::{Mat, Noise};
use crate::parts::v2;

/// Width and height of a plate.
pub const PLATE: Vec2 = Vec2::new(0.305, 0.152);
pub const PLATES: usize = 96;

/// Invented numbers on plates in Colorado's styles, with a mesh for each.
pub fn plates() -> (Image, Vec<MeshData>) {
    const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    let mut atlas = Atlas::new(1024, 0xffc8ccc8);
    let mut rng = Noise::new(4711);
    let meshes = (0..PLATES)
        .map(|i| {
            let mut letter = || LETTERS[(rng.unit() * 24.0) as usize % 24] as char;
            // Q in third place marks a number as invented.
            let (a, b, d) = (letter(), letter(), letter());
            let n = (rng.unit() * 90.0) as u32 + 10;
            let text = format!("{a}{b}Q-{d}{n}");
            let style = i % 12;
            let uv = atlas.draw(PLATE, 380.0, |art| plate(art, style, &text));
            let mut m = Builder::new(1.0);
            m.set(Mat::Slot, 0xffffff);
            let (w, h) = (PLATE.x * 0.5, PLATE.y * 0.5);
            m.picture(
                [
                    Vec3::new(0.0, -w, -h),
                    Vec3::new(0.0, w, -h),
                    Vec3::new(0.0, w, h),
                    Vec3::new(0.0, -w, h),
                ],
                uv,
            );
            m.mesh
        })
        .collect();
    (atlas.image(), meshes)
}

fn plate(art: &mut Art, style: usize, text: &str) {
    let (w, h) = (PLATE.x, PLATE.y);
    let (ground, ink) = match style {
        8 | 9 => (0x111214, 0xf0f0ec),
        10 => (0x173f7c, 0xf0f0ec),
        11 => (0x8c1a22, 0xf0f0ec),
        _ => (0x1e5b49, 0x1e5b49),
    };
    art.fill(ground);
    if style < 8 {
        // White mountains under a green sky.
        let ridge = [
            (0.0, 0.052),
            (0.03, 0.04),
            (0.055, 0.046),
            (0.09, 0.026),
            (0.115, 0.036),
            (0.15, 0.02),
            (0.185, 0.037),
            (0.215, 0.027),
            (0.25, 0.045),
            (0.28, 0.036),
            (w, 0.05),
            (w, h),
            (0.0, h),
        ]
        .map(|(x, y)| v2(x, y));
        art.polygon(&ridge, 0xf0f2ee);
    }
    art.text(
        Face::Condensed,
        v2(w * 0.5, 0.108),
        Align::Center,
        0.062,
        ink,
        text,
    );
    art.text(
        Face::Regular,
        v2(w * 0.5, 0.141),
        Align::Center,
        0.015,
        ink,
        "COLORADO",
    );
    for x in [0.04, w - 0.04] {
        art.rounded(v2(x - 0.012, 0.008), v2(x + 0.012, 0.02), 0.002, 0xd8b23a);
    }
}

/// Lettering for the sides and ends of working vehicles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    SchoolBus,
    District,
    Ambulance,
    /// Reversed, for mirrors.
    AmbulanceFront,
    Star,
    Police,
    PoliceRear,
    Fire,
    Engine,
    Movers,
    Bakery,
    Parcel,
    Plumbing,
    Produce,
    Freight,
    Waste,
    Shuttle,
    KeepBack,
    StopArm,
}

const SIGNS: [(Sign, Vec2); 19] = [
    (Sign::SchoolBus, Vec2::new(1.7, 0.24)),
    (Sign::District, Vec2::new(3.4, 0.17)),
    (Sign::Ambulance, Vec2::new(1.9, 0.3)),
    (Sign::AmbulanceFront, Vec2::new(1.1, 0.16)),
    (Sign::Star, Vec2::new(0.5, 0.5)),
    (Sign::Police, Vec2::new(1.5, 0.32)),
    (Sign::PoliceRear, Vec2::new(0.7, 0.13)),
    (Sign::Fire, Vec2::new(2.0, 0.3)),
    (Sign::Engine, Vec2::new(0.5, 0.3)),
    (Sign::Movers, Vec2::new(3.4, 1.1)),
    (Sign::Bakery, Vec2::new(3.0, 1.1)),
    (Sign::Parcel, Vec2::new(2.4, 0.6)),
    (Sign::Plumbing, Vec2::new(1.9, 0.7)),
    (Sign::Produce, Vec2::new(3.4, 1.1)),
    (Sign::Freight, Vec2::new(5.2, 1.0)),
    (Sign::Waste, Vec2::new(1.6, 0.6)),
    (Sign::Shuttle, Vec2::new(2.6, 0.5)),
    (Sign::KeepBack, Vec2::new(1.6, 0.2)),
    (Sign::StopArm, Vec2::new(0.46, 0.46)),
];

/// Width of the lettering atlas in pixels.
const SHEET: u32 = 1024;

/// Every sign, with a transparent ground.
pub fn signs() -> (Image, Vec<Uv>) {
    let mut atlas = Atlas::new(SHEET, 0);
    let uvs = SIGNS
        .iter()
        .map(|&(s, size)| {
            atlas.draw(size, if size.x > 2.5 { 130.0 } else { 170.0 }, |a| {
                sign(a, s)
            })
        })
        .collect();
    (atlas.image(), uvs)
}

fn sign(art: &mut Art, s: Sign) {
    let size = art.size;
    let mid = size * 0.5;
    let mut line = |y: f32, h: f32, color: u32, text: &str| {
        art.label(
            v2(mid.x, size.y * y),
            size.x * 0.97,
            size.y * h,
            color,
            text,
        );
    };
    match s {
        Sign::SchoolBus => line(0.5, 0.8, 0x101010, "SCHOOL BUS"),
        Sign::District => line(0.5, 0.8, 0x101010, "FOOTHILLS UNIFIED SCHOOL DISTRICT"),
        Sign::Ambulance => line(0.5, 0.8, 0xc22a1a, "AMBULANCE"),
        Sign::AmbulanceFront => line(0.5, 0.8, 0xc22a1a, "AMBULANCE"),
        Sign::Star => {
            for k in 0..3 {
                let d = Vec2::from_angle(
                    k as f32 * std::f32::consts::PI / 3.0 + std::f32::consts::FRAC_PI_6,
                );
                let (a, n) = (d * 0.23, d.perp() * 0.062);
                art.polygon(
                    &[mid - a - n, mid + a - n, mid + a + n, mid - a + n],
                    0x1d4f9c,
                );
            }
            art.line(&[mid - v2(0.0, 0.17), mid + v2(0.0, 0.17)], 0.018, 0xf4f4f4);
        }
        Sign::Police => line(0.5, 0.85, 0x14295c, "POLICE"),
        Sign::PoliceRear => line(0.5, 0.85, 0x14295c, "POLICE"),
        Sign::Fire => line(0.5, 0.8, 0xe9c04a, "FIRE RESCUE"),
        Sign::Engine => line(0.5, 0.85, 0xe9c04a, "47"),
        Sign::Movers => {
            art.polygon(
                &[
                    v2(0.15, 0.75),
                    v2(0.6, 0.18),
                    v2(0.8, 0.42),
                    v2(0.95, 0.28),
                    v2(1.3, 0.75),
                ],
                0x1f5a8c,
            );
            art.label(v2(2.25, 0.38), 1.8, 0.34, 0x1f5a8c, "TWO PEAKS");
            art.label(v2(2.25, 0.8), 1.8, 0.2, 0x3a3f44, "MOVING & STORAGE");
        }
        Sign::Bakery => {
            line(0.35, 0.42, 0x7a3b1d, "Larkspur Bakery");
            line(0.75, 0.16, 0xb8762e, "BREAD EVERY MORNING");
        }
        Sign::Parcel => line(0.5, 0.6, 0xe8b23c, "PARCEL COURIER"),
        Sign::Plumbing => {
            line(0.34, 0.42, 0x1d4e9a, "COTTONWOOD");
            line(0.75, 0.22, 0xc03324, "PLUMBING & HEATING");
        }
        Sign::Produce => {
            line(0.35, 0.44, 0x2f6b34, "HIGH PLAINS");
            line(0.76, 0.2, 0xc8791e, "FRUIT & PRODUCE");
        }
        Sign::Freight => line(0.5, 0.62, 0x22406e, "PRAIRIE LINE FREIGHT"),
        Sign::Waste => {
            line(0.32, 0.4, 0xf2f4f2, "FRONT RANGE");
            line(0.74, 0.24, 0xf2f4f2, "RECYCLING & REFUSE");
        }
        Sign::Shuttle => line(0.5, 0.7, 0xf4f4f0, "CAMPUS SHUTTLE"),
        Sign::KeepBack => line(0.5, 0.7, 0xe9c04a, "KEEP BACK 300 FEET"),
        Sign::StopArm => {
            let ring = |r: f32| -> Vec<Vec2> {
                (0..8)
                    .map(|k| {
                        mid + Vec2::from_angle((k as f32 + 0.5) * std::f32::consts::FRAC_PI_4) * r
                    })
                    .collect()
            };
            art.polygon(&ring(0.225), 0xf4f4f4);
            art.polygon(&ring(0.208), 0xb5161b);
            art.label(mid, 0.33, 0.14, 0xf4f4f4, "STOP");
        }
    }
}

impl Kit<'_> {
    /// Lettering centered on `at`, facing `normal`, and `width` wide.
    pub fn sign(&mut self, s: Sign, at: Vec3, normal: Vec3, width: f32) {
        if self.level > 2 {
            return;
        }
        let i = SIGNS
            .iter()
            .position(|x| x.0 == s)
            .expect("every sign is listed");
        let size = SIGNS[i].1 * (width / SIGNS[i].1.x) * 0.5;
        let n = normal.normalize();
        let right = if n.z.abs() > 0.9 {
            Vec3::NEG_Y
        } else {
            Vec3::Z.cross(n).normalize()
        };
        let up = n.cross(right);
        let o = at + n * [0.006, 0.01, 0.02, 0.03][self.level];
        self.b.set(Mat::Sign, 0xffffff);
        let mut uv = self.signs[i];
        if s == Sign::AmbulanceFront {
            (uv[0].x, uv[1].x) = (uv[1].x, uv[0].x);
        }
        let p = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(a, b)| o + right * (a * size.x) + up * (b * size.y));
        self.b.picture(p, uv);
    }

    /// Lettering on both sides at `s` behind the front, `y` out, and `z` up.
    pub fn both(&mut self, sign: Sign, s: f32, y: f32, z: f32, width: f32) {
        self.sign(sign, Vec3::new(-s, y, z), Vec3::Y, width);
        self.sign(sign, Vec3::new(-s, -y, z), Vec3::NEG_Y, width);
    }
}

pub fn turned(left: bool) -> Affine3A {
    Affine3A::from_rotation_z(if left { 0.0 } else { std::f32::consts::PI })
}
