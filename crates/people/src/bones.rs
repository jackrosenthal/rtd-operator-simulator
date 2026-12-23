//! The skeleton, and how a pose becomes the matrices that bend the skin.
//!
//! Poses are written against a neutral stance: upright, arms hanging with the
//! thumbs forward, fingers and legs straight.  Rotations are relative to the
//! parent, about the body's axes in that stance (x forward, y left, z up).
//! E.g., `Quat::from_rotation_y(0.5)` on `CalfL` bends the left knee.

use std::f32::consts::FRAC_PI_6;

use glam::{Affine3A, Mat3, Mat3A, Quat, Vec3, Vec3A};

macro_rules! bones {
    ($($name:ident <- $parent:ident,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        #[repr(u8)]
        pub enum Bone { $($name),* }

        pub const BONES: usize = Bone::ALL.len();

        impl Bone {
            pub const ALL: &[Bone] = &[$(Bone::$name),*];
            /// The pelvis names itself.
            pub const PARENT: [Bone; BONES] = [$(Bone::$parent),*];
        }
    };
}

// The order of `BONES` in assets/people/build.py.
bones! {
    Pelvis <- Pelvis,
    Spine1 <- Pelvis,
    Spine2 <- Spine1,
    Chest <- Spine2,
    Neck1 <- Chest,
    Neck2 <- Neck1,
    Head <- Neck2,
    Jaw <- Head,
    EyeL <- Head,
    EyeR <- Head,

    ClavicleL <- Chest,
    UpperArmTwistL <- ClavicleL,
    UpperArmL <- ClavicleL,
    ForearmL <- UpperArmL,
    ForearmTwistL <- ForearmL,
    HandL <- ForearmL,
    Thumb1L <- HandL, Thumb2L <- Thumb1L, Thumb3L <- Thumb2L,
    Index1L <- HandL, Index2L <- Index1L, Index3L <- Index2L,
    Middle1L <- HandL, Middle2L <- Middle1L, Middle3L <- Middle2L,
    Ring1L <- HandL, Ring2L <- Ring1L, Ring3L <- Ring2L,
    Pinky1L <- HandL, Pinky2L <- Pinky1L, Pinky3L <- Pinky2L,
    ThighL <- Pelvis,
    CalfL <- ThighL,
    FootL <- CalfL,
    ToesL <- FootL,

    ClavicleR <- Chest,
    UpperArmTwistR <- ClavicleR,
    UpperArmR <- ClavicleR,
    ForearmR <- UpperArmR,
    ForearmTwistR <- ForearmR,
    HandR <- ForearmR,
    Thumb1R <- HandR, Thumb2R <- Thumb1R, Thumb3R <- Thumb2R,
    Index1R <- HandR, Index2R <- Index1R, Index3R <- Index2R,
    Middle1R <- HandR, Middle2R <- Middle1R, Middle3R <- Middle2R,
    Ring1R <- HandR, Ring2R <- Ring1R, Ring3R <- Ring2R,
    Pinky1R <- HandR, Pinky2R <- Pinky1R, Pinky3R <- Pinky2R,
    ThighR <- Pelvis,
    CalfR <- ThighR,
    FootR <- CalfR,
    ToesR <- FootR,
}

/// Bones per side, and the first of the left side.
const SIDE: usize = 25;
const FIRST: usize = Bone::ClavicleL as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const BOTH: [Side; 2] = [Side::Left, Side::Right];

    /// +1 on the left, where y is positive.
    pub fn sign(self) -> f32 {
        match self {
            Side::Left => 1.0,
            Side::Right => -1.0,
        }
    }

    pub fn other(self) -> Self {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }

    /// The bone on this side, given the one on the left.
    pub fn of(self, left: Bone) -> Bone {
        debug_assert!((FIRST..FIRST + SIDE).contains(&(left as usize)));
        match self {
            Side::Left => left,
            Side::Right => Bone::ALL[left as usize + SIDE],
        }
    }

    pub(crate) fn finger(self, finger: usize, joint: usize) -> usize {
        self.of(Bone::Thumb1L) as usize + finger * 3 + joint
    }
}

/// Points along the body which are not joints, after the bones in body.bin.
pub(crate) const EXTRA_POINTS: usize = 13;
const CROWN: usize = BONES;
const TOE_TIPS: usize = BONES + 1;
const FINGER_TIPS: usize = BONES + 3;

/// One person's joints, in meters, with the origin on the floor between the
/// feet.
#[derive(Clone, Debug)]
pub struct Skeleton {
    /// Joints as modeled, arms held out.
    pub(crate) rest: [Vec3; BONES],
    /// Rotates each bone from the modeled shape to the neutral stance.
    align: [Quat; BONES],
    /// Joint relative to the parent joint in the neutral stance.
    offset: [Vec3; BONES],
    /// Pelvis joint above the floor when standing upright.
    pub hip_height: f32,
    pub thigh: f32,
    pub calf: f32,
    /// Ankle joint above the sole, shoes included.
    pub ankle: f32,
    /// From the ankle to the ball of the foot, and on to the toes.
    pub foot: f32,
    pub toe: f32,
    pub upper_arm: f32,
    pub forearm: f32,
    /// From the wrist to the middle of a closed fist.
    pub palm: f32,
    pub height: f32,
    /// From the pelvis joint to the underside of the thighs when sitting.
    pub seat: f32,
    /// Flesh and clothes behind the joints in [`BACK`].
    pub(crate) back: [f32; 3],
}

/// Joints which meet the back of a seat.
pub(crate) const BACK: [Bone; 3] = [Bone::Pelvis, Bone::Spine2, Bone::Chest];

/// Rotation which takes `dir` to -z, and `front` as near to +x as possible.
fn hang(dir: Vec3, front: Vec3) -> Quat {
    let z = -dir.normalize();
    let y = z.cross(front).normalize();
    let x = y.cross(z);
    Quat::from_mat3(&Mat3::from_cols(x, y, z).transpose())
}

impl Skeleton {
    /// `points` holds the joints, then the crown, toe tips, and finger tips.
    /// `sole` is the thickness of the shoes' soles.
    pub(crate) fn new(points: &[Vec3], sole: f32) -> Self {
        let rest: [Vec3; BONES] = points[..BONES].try_into().unwrap();
        let at = |b: Bone| rest[b as usize];
        let mut align = [Quat::IDENTITY; BONES];
        let tips: [[Vec3; 5]; 2] =
            [0, 1].map(|s| std::array::from_fn(|f| points[FINGER_TIPS + s * 5 + f]));

        for (s, side) in Side::BOTH.into_iter().enumerate() {
            let mut set = |b: Bone, q: Quat| align[side.of(b) as usize] = q;
            let get = |b: Bone| at(side.of(b));
            let (shoulder, elbow, wrist) =
                (get(Bone::UpperArmL), get(Bone::ForearmL), get(Bone::HandL));
            let (u, f) = (elbow - shoulder, wrist - elbow);
            // The elbow is modeled slightly bent, which gives the hinge.
            let hinge = u.cross(f).normalize();
            let upper = hang(u, hinge.cross(u));
            let fore = hang(f, hinge.cross(f));
            let across = get(Bone::Index1L) - get(Bone::Pinky1L);
            let hand = hang(get(Bone::Middle1L) - wrist, across);
            set(Bone::ClavicleL, Quat::from_rotation_x(-side.sign() * 0.16));
            set(Bone::UpperArmL, upper);
            set(Bone::UpperArmTwistL, upper);
            set(Bone::ForearmL, fore);
            set(Bone::ForearmTwistL, fore.slerp(hand, 0.55));
            set(Bone::HandL, hand);
            for k in 0..3 {
                align[side.finger(0, k)] = hand;
            }
            for (finger, tip) in tips[s].iter().enumerate().skip(1) {
                for k in 0..3 {
                    let i = side.finger(finger, k);
                    let end = if k < 2 { rest[i + 1] } else { *tip };
                    align[i] = hang(end - rest[i], across);
                }
            }
            let mut set = |b: Bone, q: Quat| align[side.of(b) as usize] = q;
            let toe = points[TOE_TIPS + s];
            let mut ahead = toe - get(Bone::FootL);
            ahead.z = 0.0;
            let yaw = Quat::from_rotation_arc(ahead.normalize(), Vec3::X);
            set(
                Bone::ThighL,
                hang(get(Bone::CalfL) - get(Bone::ThighL), ahead),
            );
            set(
                Bone::CalfL,
                hang(get(Bone::FootL) - get(Bone::CalfL), ahead),
            );
            set(Bone::FootL, yaw);
            set(Bone::ToesL, yaw);
        }

        let offset = std::array::from_fn(|i| {
            let p = Bone::PARENT[i] as usize;
            align[p] * (rest[i] - rest[p])
        });
        let len = |a: Bone, b: Bone| at(a).distance(at(b));
        let foot = at(Bone::FootL);
        let ball = at(Bone::ToesL);
        let (thigh, calf) = (
            len(Bone::ThighL, Bone::CalfL),
            len(Bone::CalfL, Bone::FootL),
        );
        let ankle = foot.z + sole;
        let drop = at(Bone::Pelvis).z - at(Bone::ThighL).z;
        Self {
            hip_height: ankle + thigh + calf + drop,
            thigh,
            calf,
            ankle,
            foot: (ball - foot).truncate().length(),
            toe: (points[TOE_TIPS] - ball).truncate().length(),
            upper_arm: len(Bone::UpperArmL, Bone::ForearmL),
            forearm: len(Bone::ForearmL, Bone::HandL),
            palm: len(Bone::HandL, Bone::Middle1L) * 1.05,
            height: points[CROWN].z + sole,
            seat: drop + thigh * 0.17,
            back: [0.13, 0.11, 0.11],
            rest,
            align,
            offset,
        }
    }

    /// Measures the back of the modeled shape.
    pub(crate) fn measure(&mut self, points: impl Iterator<Item = Vec3>) {
        let joints = BACK.map(|b| self.rest[b as usize]);
        self.back = [0.0; 3];
        for p in points.filter(|p| p.y.abs() < 0.14) {
            for (d, j) in self.back.iter_mut().zip(joints) {
                if (p.z - j.z).abs() < 0.06 {
                    *d = d.max(j.x - p.x);
                }
            }
        }
    }

    /// Joint relative to the parent joint, in the neutral stance.
    pub fn offset(&self, bone: Bone) -> Vec3 {
        self.offset[bone as usize]
    }

    /// Rotations from the neutral stance, given those from the modeled shape.
    pub(crate) fn relative_turns(&self, turn: impl Fn(usize) -> Quat) -> [Quat; BONES] {
        std::array::from_fn(|i| turn(i) * self.align[i].inverse())
    }

    pub fn solve(&self, pose: &Pose) -> Solved {
        let mut s = Solved {
            joints: [Vec3::ZERO; BONES],
            turns: [Quat::IDENTITY; BONES],
        };
        s.joints[0] = pose.root;
        s.turns[0] = pose.turns[0];
        for i in 1..BONES {
            self.solve_one(pose, &mut s, i);
        }
        s
    }

    fn solve_one(&self, pose: &Pose, s: &mut Solved, i: usize) {
        let p = Bone::PARENT[i] as usize;
        s.joints[i] = s.joints[p] + s.turns[p] * self.offset[i];
        s.turns[i] = s.turns[p] * pose.turns[i];
    }

    /// Solves `from` and the bones after it on the same limb again.
    pub(crate) fn resolve(&self, pose: &Pose, s: &mut Solved, from: Bone, to: Bone) {
        for i in from as usize..=to as usize {
            self.solve_one(pose, s, i);
        }
    }

    /// Matrices for `Scene::set_pose`.
    pub fn palette(&self, s: &Solved) -> [Affine3A; BONES] {
        std::array::from_fn(|i| {
            let turn = s.turns[i] * self.align[i];
            let m = Mat3A::from_quat(turn);
            let t = Vec3A::from(s.joints[i]) - m * Vec3A::from(self.rest[i]);
            Affine3A {
                matrix3: m,
                translation: t,
            }
        })
    }

    /// Where the fist closes, relative to the wrist in the neutral stance.
    pub fn grip(&self, side: Side) -> Vec3 {
        Vec3::new(0.01, -side.sign() * 0.032, -self.palm)
    }
}

/// Joint rotations; see the module documentation.
#[derive(Clone, Debug)]
pub struct Pose {
    /// Pelvis joint, relative to the point on the floor where the person
    /// stands or sits.
    pub root: Vec3,
    pub turns: [Quat; BONES],
}

impl Pose {
    pub fn neutral(sk: &Skeleton) -> Self {
        Self {
            root: Vec3::Z * sk.hip_height,
            turns: [Quat::IDENTITY; BONES],
        }
    }

    pub fn turn(&mut self, bone: Bone, q: Quat) {
        self.turns[bone as usize] = q;
    }

    /// Adds a rotation in front of the bone's present one.
    pub fn add(&mut self, bone: Bone, q: Quat) {
        self.turns[bone as usize] = q * self.turns[bone as usize];
    }

    /// Spreads axial twist along the arms, so that sleeves and wrists do not
    /// pinch.  Call last.
    pub fn spread_twist(&mut self) {
        for side in Side::BOTH {
            let upper = self.turns[side.of(Bone::UpperArmL) as usize];
            let (swing, twist) = swing_twist(upper);
            self.turns[side.of(Bone::UpperArmTwistL) as usize] =
                swing * Quat::IDENTITY.slerp(twist, 0.45);
            let (_, twist) = swing_twist(self.turns[side.of(Bone::HandL) as usize]);
            self.turns[side.of(Bone::ForearmTwistL) as usize] = Quat::IDENTITY.slerp(twist, 0.55);
        }
    }

    pub fn blend(&mut self, to: &Pose, t: f32) {
        self.root = self.root.lerp(to.root, t);
        for (a, b) in self.turns.iter_mut().zip(&to.turns) {
            *a = nlerp(*a, *b, t);
        }
    }
}

/// Joints and rotations relative to the person's place on the floor.
#[derive(Clone, Debug)]
pub struct Solved {
    pub joints: [Vec3; BONES],
    pub turns: [Quat; BONES],
}

impl Solved {
    pub fn joint(&self, b: Bone) -> Vec3 {
        self.joints[b as usize]
    }

    pub fn turn(&self, b: Bone) -> Quat {
        self.turns[b as usize]
    }

    /// Point fixed to a bone, given in the neutral stance's axes.
    pub fn point(&self, b: Bone, p: Vec3) -> Vec3 {
        self.joint(b) + self.turn(b) * p
    }
}

pub(crate) fn nlerp(a: Quat, b: Quat, t: f32) -> Quat {
    let b = if a.dot(b) < 0.0 { -b } else { b };
    Quat::from_vec4(glam::Vec4::from(a).lerp(b.into(), t)).normalize()
}

/// Splits into a rotation without twist about z, and the twist applied first.
pub(crate) fn swing_twist(q: Quat) -> (Quat, Quat) {
    let twist = Quat::from_xyzw(0.0, 0.0, q.z, q.w);
    if twist.length_squared() < 1e-8 {
        return (q, Quat::IDENTITY);
    }
    let twist = twist.normalize();
    (q * twist.inverse(), twist)
}

/// Raises the collarbone with the arm, as shoulders do, and returns the
/// clavicle's rotation.  `arm` is the upper arm's direction in the chest's
/// axes.
pub(crate) fn shrug(side: Side, arm: Vec3) -> Quat {
    let up = (arm.z + 0.6).max(0.0);
    let lift = (up * 0.36).min(FRAC_PI_6 * 1.1);
    let ahead = (arm.x * 0.22).clamp(-0.2, 0.2);
    Quat::from_rotation_z(-side.sign() * ahead) * Quat::from_rotation_x(side.sign() * lift)
}
