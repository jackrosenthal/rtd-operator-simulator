//! A child of about two, who rides in a stroller, on an arm, or on a lap.

use std::sync::Arc;

use glam::{Quat, Vec3};
use rtd_passengers::{Body, Hair, Headwear, Outfit};

use crate::acts::Manner;
use crate::appearance::{Appearance, Clothes, Kind, Shoes};
use crate::bones::{Bone, Pose, Side, Skeleton};
use crate::character::Cutter;
use crate::library::Loaded;
use crate::materials::Materials;
use crate::mesh::Mesh;

/// Below this age, people have a toddler's proportions.
pub(crate) const TODDLER: u8 = 4;

/// Triangles by level of detail.
const LEVELS: [usize; 4] = [3_000, 1_200, 400, 120];

/// Who the child is, and how the child is dressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Child {
    /// Any number; the same number is the same child.
    pub look: u8,
    /// Monk Skin Tone.
    pub tone: u8,
    /// Dressed for winter.
    pub warm: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seat {
    Stroller,
    /// Legs over an arm or a lap.
    Bent,
}

/// The seated child, who looks along x, with the seat at the origin.
pub(crate) struct Seated {
    pub levels: [Mesh; 4],
    pub colors: [[f32; 3]; 7],
    pub parts: Vec<Arc<Loaded>>,
}

impl Child {
    fn appearance(self) -> Appearance {
        let warmth = if self.warm { 0.95 } else { 0.35 };
        let mut a = Appearance::seeded(u64::from(self.look), Kind::Child, warmth);
        a.age = 2;
        a.body = Body {
            height: 0.86,
            // Rounder than the older children whom the library has.
            mass: 15.5,
            ..a.body
        };
        a.clothes = Clothes::Everyday;
        a.shoes = Shoes::Sneakers;
        a.backpack = false;
        let l = &mut a.look;
        l.warmth = warmth;
        l.skin_tone = self.tone;
        l.outfit = Outfit::SchoolClothes;
        l.headwear = if self.warm {
            Headwear::Beanie
        } else {
            Headwear::None
        };
        if matches!(l.hair, Hair::Locs | Hair::Braids) {
            l.hair = Hair::Coily;
        }
        (l.glasses, l.headphones, l.face_mask) = (false, false, false);
        a
    }

    pub(crate) fn sit(self, cutter: &Cutter, m: &Materials, seat: Seat) -> Seated {
        let cut = cutter.cut(m, &self.appearance());
        let sk = &cut.skeleton;
        let palette = sk.palette(&sk.solve(&pose(sk, seat)));
        let mut k = 0;
        let levels = cut.levels.map(|mut level| {
            for v in &mut level.vertices {
                let (mut pos, mut normal) = (Vec3::ZERO, Vec3::ZERO);
                for (j, w) in v.joints.into_iter().zip(v.weights) {
                    let (m, w) = (&palette[usize::from(j)], f32::from(w) / 255.0);
                    pos += m.transform_point3(v.pos) * w;
                    normal += m.transform_vector3(v.normal) * w;
                }
                (v.pos, v.normal) = (pos, normal.normalize_or(Vec3::Z));
            }
            level.on_joint(0);
            level.morphs.clear();
            k += 1;
            level.simplified(LEVELS[k - 1])
        });
        Seated {
            levels,
            colors: cut.colors,
            parts: cut.parts,
        }
    }
}

fn pose(sk: &Skeleton, seat: Seat) -> Pose {
    let y = Quat::from_rotation_y;
    let mut pose = Pose::neutral(sk);
    let (lean, thigh, knee, splay) = match seat {
        Seat::Stroller => (y(-0.35), 1.45, 0.85, 0.22),
        Seat::Bent => (Quat::IDENTITY, 1.35, 1.25, 0.30),
    };
    pose.root = lean * (Vec3::Z * sk.seat);
    pose.turn(Bone::Pelvis, lean);
    for side in Side::BOTH {
        let s = side.sign();
        let mut turn = |b: Bone, q: Quat| pose.turn(side.of(b), q);
        turn(Bone::ThighL, Quat::from_rotation_z(s * splay) * y(-thigh));
        turn(Bone::CalfL, y(knee));
        turn(Bone::FootL, y(0.2));
        // Hands in the lap.
        let upper = y(-0.45) * Quat::from_rotation_x(s * 0.30) * Quat::from_rotation_z(-s * 0.55);
        turn(Bone::UpperArmL, upper);
        turn(Bone::ForearmL, y(-0.95));
    }
    pose.turn(Bone::Spine2, y(0.10));
    pose.turn(Bone::Neck1, y(-0.08));
    pose.turn(Bone::Head, Quat::from_rotation_z(0.12));
    pose.spread_twist();
    pose
}

/// The child on an arm, in the axes of the adult's chest.
#[derive(Clone, Copy)]
pub(crate) struct OnArm {
    pub seat: Vec3,
    pub turn: Quat,
    side: f32,
}

impl OnArm {
    /// The seat lies on the forearm at `side`, and the child leans with one
    /// shoulder on the chest.
    pub fn new(m: &Manner, side: Side) -> Self {
        let side = side.sign();
        Self {
            seat: m.bust + Vec3::new(0.055 + m.belly.min(0.14), side * 0.105, -0.27),
            turn: Quat::from_rotation_z(-side * 1.15),
            side,
        }
    }

    /// Fist, fingers, and palm of the arm below, and of the other arm around
    /// the child's back.
    pub fn hands(&self) -> [[Vec3; 3]; 2] {
        let to = |x: f32, y: f32, z: f32| self.turn * Vec3::new(x, self.side * y, z);
        [
            [
                self.seat + to(0.12, 0.02, -0.005),
                to(1.0, 0.25, 0.25),
                to(0.0, 0.0, 1.0),
            ],
            [
                self.seat + to(-0.02, 0.135, 0.16),
                to(-0.9, -0.25, 0.2),
                to(0.0, -1.0, 0.0),
            ],
        ]
    }
}

/// Share of the way from the hips to the knees, and height, of a child on a
/// lap.
pub(crate) const LAP: (f32, f32) = (0.42, 0.045);

/// Reach, fingers, and palm, as for `acts::put`, of the hands which hold a child
/// on a lap by the hips.
pub(crate) const HUG: [[f32; 3]; 3] = [[0.78, 0.02, -0.50], [1.0, 0.35, -0.25], [0.0, 1.0, 0.0]];
