//! One person in motion.

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use glam::{Affine3A, Mat3, Quat, Vec2, Vec3};
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;
use rtd_passengers::ActivityKind;
use rtd_render::Transform;

use crate::acts::{Act, Look, Manner, SEAT_BACK, SEAT_RAKE, SEATED, act};
use crate::bones::{BACK, BONES, Bone, Pose, Side, Skeleton, Solved, shrug};
use crate::carry::{self, Spot, Step};
use crate::character::Character;
use crate::clips::{Frame, Group, Player, Want};
use crate::face::Face;
use crate::gait::{Footing, Gait, Walk};
use crate::ik;
use crate::noise::{lerp, smoothstep};
use crate::plan::{Arm, Eased, Plan};
use crate::props::Prop;
use crate::stage::Stage;

/// A character with a memory of motion: feet stay where they came down, and
/// the body eases from one act to the next.
pub struct Actor {
    pub character: Arc<Character>,
    manner: Manner,
    time: f32,
    eased: Option<Eased>,
    gait: Gait,
    face: Face,
    player: Player,
    /// What the recordings show now.
    recording: Frame,
    /// Head yaw and pitch toward what the person looks at.
    head: [Follow; 2],
    /// Lean of the body as the vehicle pulls: ahead and left, in radians.
    sway: [Pendulum; 2],
    /// Height of the floor below the body, in the frame.
    base: f32,
    /// The same, relative to the person's position.
    level: f32,
    /// Height of the person's position when the limbs last moved.
    stood: f32,
    anchor: u64,
    frame: Transform,
    props: Vec<Carried>,
    /// Heights of the wheels of a pushed bike, in the frame: rear and front.
    wheels: Option<[f32; 2]>,
    /// Meters rolled, for wheels.
    rolled: f32,
    posed: Solved,
    palette: [Affine3A; BONES],
    transform: Transform,
}

struct Carried {
    prop: Prop,
    spot: Spot,
    now: Transform,
    /// Height of the floor below, relative to the person's position.
    level: f32,
    /// What is left of the way from the last spot.
    shift: Vec3,
    turn: Quat,
}

#[derive(Clone, Copy, Debug, Default)]
struct Follow {
    at: f32,
    speed: f32,
}

impl Follow {
    fn chase(&mut self, goal: f32, rate: f32, dt: f32) {
        let j0 = self.at - goal;
        let j1 = self.speed + j0 * rate;
        let decay = (-rate * dt).exp();
        self.at = goal + (j0 + j1 * dt) * decay;
        self.speed = (self.speed - j1 * rate * dt) * decay;
    }
}

/// Underdamped, as people are: a hard stop swings them forward, and back.
#[derive(Clone, Copy, Debug, Default)]
struct Pendulum {
    at: f32,
    speed: f32,
}

impl Pendulum {
    fn swing(&mut self, goal: f32, dt: f32) {
        let omega = TAU * 0.75;
        let mut left = dt.min(0.25);
        while left > 0.0 {
            let h = left.min(1.0 / 60.0);
            self.speed += ((goal - self.at) * omega * omega - self.speed * 2.0 * 0.38 * omega) * h;
            self.at += self.speed * h;
            left -= h;
        }
    }
}

fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// Rotation of a hand whose fingers and thumb point along `f` and `t`.
fn hand_turn(f: Vec3, t: Vec3) -> Quat {
    let z = -f.normalize_or(Vec3::NEG_Z);
    let y = z.cross(t).normalize_or(Vec3::Y);
    Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z))
}

impl Actor {
    /// `seed` sets habits, and the timing of blinks and breaths.
    pub fn new(character: Arc<Character>, seed: u64) -> Self {
        let mut rng = Pcg32::seed_from_u64(seed ^ 0x5eed_ac70);
        let c = &character;
        let sk = &c.skeleton;
        let age = f32::from(c.age);
        let boots = c.shoes.stiff();
        let manner = Manner {
            frail: smoothstep(66.0, 92.0, age) * rng.random_range(0.6..1.0),
            hand: if rng.random_bool(0.88) {
                Side::Right
            } else {
                Side::Left
            },
            stance: c.hips + rng.random_range(-0.01..0.05) + if boots { 0.05 } else { 0.0 },
            toe_out: rng.random_range(0.03..0.20),
            girth: c.girth,
            bust: c.bust,
            belly: c.belly,
            shoulder: sk.offset(Bone::ClavicleL) + sk.offset(Bone::UpperArmL),
            arm: sk.upper_arm + sk.forearm,
            warmth: c.warmth,
            habit: rng.random(),
            thigh: sk.thigh,
            scale: sk.height / 1.7,
            recorded: c.motions.is_some(),
            pack: c.backpack.then_some(c.accent),
        };
        let pose = Pose::neutral(sk);
        let posed = sk.solve(&pose);
        Self {
            manner,
            time: rng.random_range(0.0..500.0),
            eased: None,
            gait: Gait::new(rng.random()),
            player: Player::new(c.man, Pcg32::seed_from_u64(seed ^ 0x3a7e)),
            recording: Frame::default(),
            face: Face::new(rng),
            head: Default::default(),
            sway: Default::default(),
            base: 0.0,
            level: 0.0,
            stood: 0.0,
            anchor: 0,
            frame: Transform::default(),
            props: Vec::new(),
            wheels: None,
            rolled: 0.0,
            palette: sk.palette(&posed),
            posed,
            transform: Transform::default(),
            character,
        }
    }

    /// For [`rtd_render::Scene::set_pose`].
    pub fn palette(&self) -> &[Affine3A; BONES] {
        &self.palette
    }

    /// For [`rtd_render::Figure`].
    pub fn morphs(&self) -> [f32; 8] {
        self.face.weights
    }

    /// Where to draw the character.
    pub fn transform(&self) -> Transform {
        self.transform
    }

    /// Joints relative to [`Actor::transform`].
    pub fn joints(&self) -> &Solved {
        &self.posed
    }

    /// Things held, pushed, or set down, with places relative to
    /// [`Actor::transform`].
    pub fn props(&self) -> impl Iterator<Item = (Prop, Transform)> {
        self.props.iter().map(|c| (c.prop, c.now))
    }

    /// Whether a backpack is on the back, and not on the lap.
    pub fn wears_pack(&self) -> bool {
        !self
            .props
            .iter()
            .any(|c| matches!(c.prop, Prop::Backpack { .. }))
    }

    /// Meters rolled, and the phase of the walk and its strength, for the
    /// joints of props.
    pub(crate) fn motion(&self) -> (f32, f32, f32) {
        (self.rolled, self.gait.phase(), self.gait.walking())
    }

    /// Eye position in the world's axes, relative to the frame's origin.
    pub fn eyes(&self) -> Vec3 {
        (self.posed.joint(Bone::EyeL) + self.posed.joint(Bone::EyeR)) * 0.5
    }

    /// Moves on by `dt` seconds.  `floor` gives the height of the floor under
    /// a point, both in the frame's axes, so that feet find steps.
    pub fn update(&mut self, stage: &Stage, floor: &dyn Fn(Vec3) -> f32, dt: f32) {
        let character = self.character.clone();
        let sk = &character.skeleton;
        let m = self.manner;
        self.time += dt;
        let fresh = self.eased.is_none();
        if self.anchor != stage.anchor && !fresh {
            self.rebase(stage);
        }
        self.anchor = stage.anchor;
        self.frame = stage.frame;
        let bike = stage
            .props
            .iter()
            .any(|p| matches!(p, Prop::Bicycle { .. }));
        self.wheels = bike.then(|| self.roll(stage, floor, dt));
        let step = Step {
            phase: self.gait.phase(),
            going: self.gait.walking(),
            wheels: self
                .wheels
                .map_or([0.0; 2], |w| w.map(|z| z - stage.position.z)),
        };
        self.rolled += stage.speed * dt;
        let goal = act(stage, &m, step, self.time);

        let eased = self.eased.get_or_insert_with(|| Eased::new(goal.plan));
        eased.chase(&goal.plan, goal.rate, dt);
        let plan = eased.now;

        let walk = Walk {
            position: stage.position,
            facing: stage.facing,
            speed: stage.speed,
            run: stage.activity == ActivityKind::Run,
            floor,
            ahead: plan.ahead,
            stance: lerp(plan.stance, plan.stance * 0.9 + plan.splay * 0.35, plan.sit),
            stagger: plan.stagger,
            stiff: character.shoes.stiff(),
            frail: m.frail,
            toe_out: m.toe_out,
        };
        let rolls = stage.wheeled();
        let still = Walk {
            speed: if rolls { 0.0 } else { walk.speed },
            ..walk
        };
        if rolls {
            // The feet ride on the footrest.
            self.gait = Gait::new(self.gait.phase());
        }
        self.gait.update(sk, &still, dt);

        let ground = if rolls || plan.sit > 0.5 {
            floor(stage.position)
        } else {
            stage.position.z + self.gait.ground(&still)
        };
        if fresh || (self.base - ground).abs() > 1.2 {
            self.base = ground;
        }
        self.base += (ground - self.base) * (1.0 - (-dt * 9.0).exp());

        let pull = stage.local_direction(stage.acceleration) / 9.81;
        // Held on or seated, the body gives less.
        let give = lerp(0.85, 0.35, plan.sit)
            * if stage.hold.is_some() { 0.7 } else { 1.0 }
            * (1.0 - plan.lie);
        self.sway[0].swing(-pull.x * give, dt);
        self.sway[1].swing(-pull.y * give, dt);

        if let Some(motions) = &character.motions {
            let run = stage.activity == ActivityKind::Run && stage.speed > 1.6;
            let want = Want {
                still: goal.still,
                sit: plan.sit,
                upper: goal.upper,
                walk: match stage.speed {
                    _ if run => Group::Run,
                    v if v > 1.75 => Group::Hurry,
                    v if v < 1.0 || m.frail > 0.4 => Group::Stroll,
                    _ => Group::Walk,
                },
                going: self.gait.walking() * (1.0 - plan.sit),
                phase: self.gait.phase(),
                intent: goal.upper.is_some() || goal.busy.contains(&true),
            };
            self.recording = self.player.update(motions, &want, dt);
        }

        self.level = self.base - stage.position.z;
        self.solve(stage, sk, &goal, &plan, &still, dt);
        self.carry(stage, sk, &goal, step, floor, dt);
        self.stood = stage.position.z;
        self.palette = sk.palette(&self.posed);
        self.place(stage);
    }

    /// Lifts each wheel of a pushed bike before a step or a gap.
    fn roll(&self, stage: &Stage, floor: &dyn Fn(Vec3) -> f32, dt: f32) -> [f32; 2] {
        let turn = Quat::from_rotation_z(stage.facing);
        let ground = |x| floor(stage.position + turn * Vec3::new(x, carry::BIKE_SIDE, 0.0));
        [0, 1].map(|k| {
            let axle = [-carry::AXLE, carry::AXLE][k];
            let to = [0.0, 0.2, 0.4].map(|ahead| ground(axle + ahead));
            let to = to.into_iter().fold(f32::MIN, f32::max);
            let was = self.wheels.map_or(to, |w| w[k]);
            to + (was - to) * (-dt * 14.0).exp()
        })
    }

    /// Moves props along, easing between the hand, the lap, and the floor.
    fn carry(
        &mut self,
        stage: &Stage,
        sk: &Skeleton,
        goal: &Act,
        step: Step,
        floor: &dyn Fn(Vec3) -> f32,
        dt: f32,
    ) {
        let before = std::mem::take(&mut self.props);
        let mut used = vec![false; before.len()];
        for &(prop, spot) in &goal.props {
            let old = before
                .iter()
                .enumerate()
                .find(|(i, c)| c.prop == prop && !used[*i]);
            let mut level = self.level;
            if let Spot::Roll(x, y) = spot
                && !stage.wheeled()
            {
                let ahead = match prop {
                    Prop::Stroller { .. } => x + 0.6,
                    _ => x,
                };
                let there = Quat::from_rotation_z(stage.facing) * Vec3::new(ahead, y, 0.0);
                level = floor(stage.position + there) - stage.position.z;
                if let Some((_, c)) = old {
                    // Over a curb in a tenth of a second.
                    let was = c.level + self.stood - stage.position.z;
                    level = was + (level - was) * (1.0 - (-dt * 18.0).exp());
                }
            }
            let mut to = carry::place(prop, spot, &self.posed, sk, &self.manner, step, level);
            let (mut shift, mut turn) = (Vec3::ZERO, Quat::IDENTITY);
            if let Some((i, c)) = old {
                used[i] = true;
                let follows = matches!((c.spot, spot), (Spot::Held(_), Spot::Held(_)));
                (shift, turn) = if c.spot == spot || follows {
                    (c.shift, c.turn)
                } else {
                    let from = (c.now.position - to.position).as_vec3();
                    (from, c.now.rotation * to.rotation.inverse())
                };
                let left = (-7.0 * dt).exp();
                shift *= left;
                turn = Quat::IDENTITY.slerp(turn, left);
            }
            if let Spot::Held(h) = spot
                && h.borne > 0.0
            {
                // Where the hands are, less where they were asked to be.
                let off = Side::BOTH.into_iter().enumerate().map(|(k, side)| {
                    let palm = self.posed.point(side.of(Bone::HandL), sk.grip(side) - PALM);
                    palm - stage.local(goal.plan.arms[k].at.into())
                });
                to.position += (off.sum::<Vec3>() * 0.5 * h.borne).as_dvec3();
            }
            let now = Transform {
                position: to.position + shift.as_dvec3(),
                rotation: turn * to.rotation,
                scale: to.scale,
            };
            self.props.push(Carried {
                prop,
                spot,
                now,
                level,
                shift,
                turn,
            });
        }
    }

    /// Follows the frame without moving a limb, between updates.
    pub fn place(&mut self, stage: &Stage) -> Transform {
        let f = &stage.frame;
        // The limbs fit the height at the last update, e.g., before a curb.
        let at = match stage.anchor == self.anchor {
            true => stage.position.with_z(self.stood),
            false => stage.position,
        };
        self.transform = Transform {
            position: f.position + (f.rotation * (f.scale * at)).as_dvec3(),
            rotation: f.rotation * Quat::from_rotation_z(stage.facing),
            scale: f.scale,
        };
        self.transform
    }

    fn rebase(&mut self, stage: &Stage) {
        let back = stage.frame.rotation.inverse();
        let turn = back * self.frame.rotation;
        let shift = back * (self.frame.position - stage.frame.position).as_vec3();
        self.gait.rebase(turn, shift);
        // A vehicle's floor is seldom level.
        let was = turn.inverse() * (stage.position - shift);
        let height = |z| (turn * was.with_z(z) + shift).z;
        self.wheels = self.wheels.map(|w| w.map(height));
        self.base = height(self.base);
        if let Some(e) = &mut self.eased {
            for a in &mut e.now.arms {
                a.at = (turn * Vec3::from(a.at) + shift).to_array();
                a.bar = (turn * Vec3::from(a.bar)).to_array();
            }
        }
    }

    fn solve(&mut self, stage: &Stage, sk: &Skeleton, goal: &Act, p: &Plan, walk: &Walk, dt: f32) {
        let m = self.manner;
        let mut pose = Pose::neutral(sk);
        // Recordings carry the walk of the hips, the back, and the arms.
        let steps = self.gait.walking() * (1.0 - p.sit);
        let go = if m.recorded { 0.0 } else { steps };
        let run = self.gait.running * go;
        let rec = self.recording.clone();
        let (sin, cos) = (self.gait.phase() * TAU).sin_cos();
        let pace = (self.gait.speed / 1.35).clamp(0.0, 1.5);
        let stiff = if walk.stiff { 0.6 } else { 1.0 };

        // Hips.
        let rock = go * (0.022 + 0.03 * f32::from(u8::from(walk.stiff)) + 0.012 * m.frail);
        let sway = Vec2::new(self.sway[0].at, self.sway[1].at);
        let stand = Vec3::new(
            p.ahead + p.shift[0] - 0.10 * p.lean * (1.0 - steps) + 0.02 * pace * go,
            p.shift[1] + rock * sin,
            0.0,
        ) + rec.root * sk.hip_height;
        let tall = sk.hip_height - p.crouch - 0.012 * go - 0.055 * run;
        let seat = stage.seat();
        let sat = Vec3::new(SEATED, 0.0, seat.height + sk.seat) + rec.root * sk.hip_height;
        let base = self.base - stage.position.z;
        let mut root = (stand + Vec3::Z * tall).lerp(sat, p.sit);
        root.z += base;
        root.x += sway.x * 0.60 * tall * (1.0 - p.sit);
        root.y += sway.y * 0.60 * tall * (1.0 - p.sit);

        let hips = Quat::from_rotation_z(p.twist - 0.085 * cos * go * pace * stiff)
            * Quat::from_rotation_y(p.lean * lerp(0.35, 1.0, p.sit) + 0.03 * go)
            * Quat::from_rotation_x(-p.side + 0.045 * sin * go * stiff);
        let hips = hips * rec.turns[0];
        pose.turn(Bone::Pelvis, hips);

        // Feet, and the hips no higher than the legs reach.
        let mut feet = [0, 1].map(|k| self.gait.footing(sk, walk, k, p.heels[k]));
        if p.sit > 0.0 {
            self.seat_feet(stage, sk, p, &mut feet, seat.footrest, base, root);
        }
        for (f, step) in feet.iter_mut().zip(rec.steps) {
            f.ankle += step * sk.hip_height * (1.0 - p.sit);
        }
        for (f, kick) in feet.iter_mut().zip(p.kick) {
            f.ankle += Vec3::new(0.36, 0.0, 0.10) * kick * self.manner.scale;
            f.turn *= Quat::from_rotation_y(-0.45 * kick);
            if kick >= 0.1 {
                (f.bears, f.lands) = (0.0, 0.0);
            }
        }
        let leg = (sk.thigh + sk.calf) * 0.996;
        for (k, side) in Side::BOTH.into_iter().enumerate() {
            let hip = hips * sk.offset(side.of(Bone::ThighL));
            let flat = (root + hip - feet[k].ankle).truncate().length();
            let reach = (leg * leg - flat * flat).max(0.04).sqrt();
            let top = feet[k].ankle.z + reach - hip.z;
            for (top, share) in [(top, feet[k].bears), (top + feet[k].drop, feet[k].lands)] {
                if p.sit < 0.9 && root.z > top {
                    root.z = lerp(root.z, top, share);
                }
            }
        }
        pose.root = root;

        // Trunk.  The chest turns against the hips, and the lean which is
        // not in the hips goes into the back.
        let breath = self.face.breathing();
        let counter = 0.17 * cos * go * pace * stiff;
        let bow = p.hunch + p.lean * lerp(0.65, 0.0, p.sit) + sway.x * 0.60;
        let bend = p.bend + p.side * 0.8 - sway.y * 0.50 - 0.035 * sin * go * stiff;
        let turn = p.turn + counter;
        for (b, share) in [
            (Bone::Spine1, 0.30),
            (Bone::Spine2, 0.35),
            (Bone::Chest, 0.35),
        ] {
            pose.turn(
                b,
                Quat::from_rotation_z(turn * share)
                    * Quat::from_rotation_y(bow * share)
                    * Quat::from_rotation_x(-bend * share)
                    * rec.turns[b as usize],
            );
        }
        pose.add(Bone::Chest, Quat::from_rotation_y(-0.010 * breath));
        self.posed = sk.solve(&pose);
        if p.sit > 0.0 && !stage.wheeled() {
            let sunk = BACK.iter().zip(sk.back).map(|(&b, depth)| {
                let at = self.posed.point(b, Vec3::NEG_X * depth);
                SEAT_BACK - SEAT_RAKE * (at.z - base - seat.height) - at.x
            });
            let sunk = sunk.fold(0.0, f32::max).min(0.16);
            pose.root.x += sunk * p.sit;
            for j in &mut self.posed.joints {
                j.x += sunk * p.sit;
            }
        }

        self.aim_head(stage, goal, p, &mut pose, (bow, turn), dt);
        self.legs(sk, p, &mut pose, &feet);
        let run = self.gait.running * steps;
        self.arms(stage, sk, goal, p, &mut pose, (steps, run, pace, breath));
        pose.spread_twist();
        self.posed = sk.solve(&pose);

        if p.lie > 0.001 {
            self.lie(p.lie, base);
        }
    }

    /// Feet below the knees; short legs dangle.
    #[allow(clippy::too_many_arguments)]
    fn seat_feet(
        &self,
        stage: &Stage,
        sk: &Skeleton,
        p: &Plan,
        feet: &mut [Footing; 2],
        rest: f32,
        base: f32,
        root: Vec3,
    ) {
        let hang = root.z - 0.035 - sk.calf * 0.985 - sk.ankle;
        let dangle = smoothstep(0.0, 0.06, hang - base - rest);
        for (k, side) in Side::BOTH.into_iter().enumerate() {
            let f = &mut feet[k];
            let s = side.sign();
            if stage.wheeled() {
                // On the footrests, whatever the floor does.
                f.ankle = Vec3::new(SEATED + sk.thigh + 0.10, s * 0.10, base + rest + sk.ankle);
                f.turn = Quat::from_rotation_z(s * 0.08) * Quat::from_rotation_y(-0.12);
                f.toes = 0.0;
            } else {
                f.ankle.z += rest * p.sit;
            }
            if hang > base + rest {
                let y = lerp(f.ankle.y, s * (0.10 + 0.3 * p.splay), dangle);
                let at = Vec3::new(SEATED + sk.thigh * 0.98, y, hang + sk.ankle);
                f.ankle = f.ankle.lerp(at, p.sit * dangle.max(0.5));
                f.turn *= Quat::from_rotation_y(0.38 * dangle * p.sit);
            }
        }
    }

    fn legs(&mut self, sk: &Skeleton, p: &Plan, pose: &mut Pose, feet: &[Footing; 2]) {
        for (f, side) in feet.iter().zip(Side::BOTH) {
            let s = side.sign();
            let thigh = side.of(Bone::ThighL);
            let hip = self.posed.joint(thigh);
            let toward = f.turn * Vec3::X;
            let yaw = Quat::from_rotation_z(s * p.splay * p.sit);
            let bend = yaw * Vec3::new(toward.x, toward.y, 0.0) + Vec3::Z * 0.4 * p.sit;
            let r = ik::reach(hip, f.ankle, sk.thigh, sk.calf, bend, 1.0);
            let pelvis = self.posed.turn(Bone::Pelvis);
            pose.turn(thigh, pelvis.inverse() * r.upper);
            pose.turn(side.of(Bone::CalfL), r.upper.inverse() * r.lower);
            pose.turn(side.of(Bone::FootL), r.lower.inverse() * f.turn);
            pose.turn(side.of(Bone::ToesL), Quat::from_rotation_y(-f.toes));
            // Arms rest on the thighs, so solve those first.
            self.posed.joints[side.of(Bone::CalfL) as usize] = r.middle;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn aim_head(
        &mut self,
        stage: &Stage,
        goal: &Act,
        p: &Plan,
        pose: &mut Pose,
        (bow, turn): (f32, f32),
        dt: f32,
    ) {
        let chest = self.posed.turn(Bone::Chest);
        let neck = self.posed.joint(Bone::Neck1) + Vec3::new(0.09, 0.0, 0.16);
        let to = match goal.gaze {
            Look::Direction(d) => d,
            Look::Point(at) => stage.local(at) - neck,
        }
        .normalize_or(Vec3::X);
        let yaw = wrap(to.y.atan2(to.x));
        let pitch = (-to.z).clamp(-1.0, 1.0).asin();
        // Heads do most of the turning, and eyes finish.
        let busy = goal.shut;
        let head_yaw = (yaw * 0.78).clamp(-1.15, 1.15) * (1.0 - busy) + p.look;
        let head_pitch = lerp(pitch * 0.55, 0.0, busy.max(smoothstep(0.1, 0.4, p.nod)));
        let rate = 6.5 - 2.5 * self.manner.frail;
        self.head[0].chase(head_yaw, rate, dt);
        self.head[1].chase(head_pitch, rate, dt);
        // Level the head against the back's bow, as walkers do.
        let level = (bow + p.lean * 0.4) * 0.72 * (1.0 - busy);
        let nod = self.head[1].at + p.nod - level;
        let look = self.head[0].at - turn * (1.0 - busy);
        let tilt = p.tilt + self.sway[1].at * 0.4;
        // Eyes which rest on something hold the head.
        let follow = if stage.gaze.is_some() { 0.4 } else { 0.8 };
        for (b, share) in [(Bone::Neck1, 0.32), (Bone::Neck2, 0.28), (Bone::Head, 0.40)] {
            pose.turn(
                b,
                Quat::from_rotation_z(look * share)
                    * Quat::from_rotation_y(nod * share)
                    * Quat::from_rotation_x(-tilt * share)
                    * Quat::IDENTITY.slerp(self.recording.turns[b as usize], follow),
            );
        }
        let head = chest
            * Quat::from_rotation_z(look)
            * Quat::from_rotation_y(nod)
            * Quat::from_rotation_x(-tilt);
        self.face.update(
            stage.cues.expression,
            head.inverse() * to,
            goal.shut,
            goal.speaking,
            self.gait.running,
            self.time,
            dt,
        );
        if self.manner.recorded {
            self.face.open_by_morph();
        }
        pose.turn(Bone::Jaw, Quat::from_rotation_y(self.face.jaw));
        let eyes = self.face.eye_turn();
        pose.turn(Bone::EyeL, eyes);
        pose.turn(Bone::EyeR, eyes);
    }

    fn arms(
        &mut self,
        stage: &Stage,
        sk: &Skeleton,
        goal: &Act,
        p: &Plan,
        pose: &mut Pose,
        (go, run, pace, breath): (f32, f32, f32, f32),
    ) {
        let cos = (self.gait.phase() * TAU).cos();
        let chest = self.posed.turn(Bone::Chest);
        for (k, side) in Side::BOTH.into_iter().enumerate() {
            let s = side.sign();
            let mut a = p.arms[k];
            // Arms swing against the legs.
            let free = if goal.busy[k] { 0.25 } else { 1.0 };
            let beat = -s * cos;
            let reach = lerp(0.30 * pace * (1.0 - 0.45 * self.manner.frail), 0.62, run);
            let swing = go * free * (reach * beat + 0.05);
            let elbow = lerp(0.10 + 0.14 * (beat + 0.4).max(0.0), 1.25, run) * go * free;
            let raise = a.raise + swing;
            let upper = Quat::from_rotation_y(-raise)
                * Quat::from_rotation_x(s * a.out)
                * Quat::from_rotation_z(-s * a.spin);
            let fore = Quat::from_rotation_y(-(a.elbow + elbow));
            let hand = Quat::from_rotation_z(-s * a.pronate) * Quat::from_rotation_x(-s * a.wrist);

            let clavicle = side.of(Bone::ClavicleL);
            let arm = side.of(Bone::UpperArmL);
            let (elbow_b, wrist_b) = (side.of(Bone::ForearmL), side.of(Bone::HandL));
            // Where the arm hangs without a target.
            let mut lift = shrug(side, upper * Vec3::NEG_Z);
            let rec = |b: Bone| self.recording.turns[b as usize];
            let free_arm = if self.manner.recorded { a.free } else { 0.0 };
            let wide = Quat::from_rotation_x(s * self.manner.girth * 0.7);
            let up = Quat::from_rotation_x(s * (p.shrug + 0.008 * breath));
            for (b, planned, recorded) in [
                (clavicle, up * lift, up * rec(clavicle)),
                (arm, chest_free(lift, up) * upper, wide * rec(arm)),
                (elbow_b, fore, rec(elbow_b)),
                (wrist_b, hand, rec(wrist_b)),
            ] {
                pose.turn(b, planned.slerp(recorded, free_arm));
            }
            sk.resolve(pose, &mut self.posed, clavicle, wrist_b);

            if self.manner.recorded && p.sit > 0.3 && a.hold < 0.5 && a.grip < 0.5 {
                // Recorded hands which fall beside the lap rest on the thigh.
                let (hip, knee) = (
                    self.posed.joint(side.of(Bone::ThighL)),
                    self.posed.joint(side.of(Bone::CalfL)),
                );
                let fist = self.posed.point(wrist_b, sk.grip(side));
                let top = hip.lerp(knee, 0.6);
                let below = top.z + sk.seat * 0.55 + 0.035 - fist.z;
                let outside = s * (fist.y - top.y);
                let falls = smoothstep(-0.04, 0.05, below) * smoothstep(-0.10, -0.02, outside);
                a.rest = a.rest.max(falls * p.sit);
            }
            let a = &a;
            let weight = 1.0 - (1.0 - a.hold) * (1.0 - a.rest) * (1.0 - a.grip);
            if weight > 0.004 {
                let hanging = (
                    self.posed.point(wrist_b, sk.grip(side)),
                    self.posed.turn(wrist_b),
                );
                let shoulder = self.posed.joint(arm);
                let (at, turn) = self.target(stage, sk, a, p, side, chest, shoulder, hanging);
                let wrist = at - turn * sk.grip(side);
                // Raise the collarbone for the reach, and then solve.
                lift = shrug(
                    side,
                    chest.inverse() * (wrist - shoulder).normalize_or(Vec3::NEG_Z),
                );
                let from = pose.turns[clavicle as usize];
                pose.turn(clavicle, from.slerp(up * lift, weight.min(1.0)));
                sk.resolve(pose, &mut self.posed, clavicle, arm);
                let shoulder = self.posed.joint(arm);
                let down = Vec3::new(-0.55, s * 0.18, -1.0);
                let flared = Vec3::new(-0.30, s, -0.35);
                let bend = chest * down.lerp(flared, a.flare);
                let r = ik::reach(shoulder, wrist, sk.upper_arm, sk.forearm, bend, -1.0);
                let clav = self.posed.turn(clavicle);
                let w = smoothstep(0.0, 0.25, weight);
                let (u, f, h) = (
                    clav.inverse() * r.upper,
                    r.upper.inverse() * r.lower,
                    r.lower.inverse() * turn,
                );
                for (b, q) in [(arm, u), (elbow_b, f), (wrist_b, h)] {
                    let now = pose.turns[b as usize];
                    pose.turn(b, now.slerp(q, w));
                }
            }
            self.fingers(a, side, pose, go * free, free_arm * (1.0 - weight));
        }
    }

    /// Where the fist goes, and how the hand turns, among the plan's targets.
    #[allow(clippy::too_many_arguments)]
    fn target(
        &self,
        stage: &Stage,
        sk: &Skeleton,
        a: &Arm,
        p: &Plan,
        side: Side,
        chest: Quat,
        shoulder: Vec3,
        (mut at, mut turn): (Vec3, Quat),
    ) -> (Vec3, Quat) {
        let s = side.sign();
        if a.rest > 0.0 {
            let hip = self.posed.joint(side.of(Bone::ThighL));
            let knee = self.posed.joint(side.of(Bone::CalfL));
            let along = (knee - hip).normalize_or(Vec3::X);
            let up = Vec3::Z;
            let top = hip.lerp(knee, 0.66) + up * (sk.seat * 0.55 + 0.050);
            let spot = top + Vec3::Y * -s * lerp(0.0, 0.055 + 0.25 * p.splay, a.lap);
            let q = hand_turn(
                along + Vec3::new(0.0, -s * lerp(0.35, 0.9, a.lap), 0.10),
                Vec3::new(0.35, -s, lerp(0.05, 0.5, a.lap)),
            );
            at = at.lerp(spot, a.rest);
            turn = turn.slerp(q, a.rest);
        }
        if a.hold > 0.0 {
            let length = sk.upper_arm + sk.forearm;
            let spot = shoulder + chest * (Vec3::from(a.reach) * length);
            let q = chest * hand_turn(a.fingers.into(), a.thumb.into());
            at = at.lerp(spot, a.hold);
            turn = turn.slerp(q, a.hold);
        }
        if a.grip > 0.0 {
            let spot = stage.local(a.at.into());
            let bar = stage.local_direction(a.bar.into());
            if bar.length_squared() < 0.25 {
                // A touch: what the fingers hold reaches past the fist.
                let spot = spot - turn * Vec3::NEG_Z * 0.09;
                at = at.lerp(spot, a.grip);
            } else {
                let bar = bar.normalize();
                let away = (spot - shoulder).normalize_or(Vec3::X);
                let ahead = away - bar * away.dot(bar);
                let ahead = ahead.normalize_or(bar.any_orthonormal_vector());
                // Thumb up, or inward along a level bar.
                let inward = Vec3::new(0.25, -s, 0.6);
                let thumb = if bar.dot(inward) < 0.0 { -bar } else { bar };
                let q = hand_turn(ahead, thumb);
                at = at.lerp(spot + q * PALM, a.grip);
                turn = turn.slerp(q, a.grip);
            }
        }
        (at, turn)
    }

    fn fingers(&self, a: &Arm, side: Side, pose: &mut Pose, swing: f32, recorded: f32) {
        let s = side.sign();
        for finger in 0..5 {
            let c = (a.curl[finger] + 0.06 * swing).clamp(0.0, 1.0);
            // Knuckle, middle, and tip.
            let bends = if finger == 0 {
                [0.25, 0.55, 0.75]
            } else {
                [1.35, 1.65, 1.05]
            };
            let fan = a.spread * [0.0, 0.10, 0.02, -0.06, -0.15][finger];
            for (joint, bend) in bends.into_iter().enumerate() {
                let i = side.finger(finger, joint);
                let curled = if finger == 0 {
                    // The thumb folds across the palm.
                    let across = Quat::from_rotation_z(-s * c * bend * 0.75);
                    across * Quat::from_rotation_x(-s * c * bend * 0.65)
                } else {
                    let q = Quat::from_rotation_x(-s * c * bend);
                    if joint == 0 {
                        Quat::from_rotation_y(-fan) * q
                    } else {
                        q
                    }
                };
                pose.turns[i] = curled.slerp(self.recording.turns[i], recorded);
            }
        }
    }

    /// Lowers the solved body onto the floor, on its side.
    fn lie(&mut self, amount: f32, base: f32) {
        let s = self.manner.hand.sign();
        let q = Quat::from_rotation_x(-s * amount * 1.36);
        let pivot = Vec3::new(0.0, 0.0, base);
        let hips = self.posed.joint(Bone::Pelvis);
        let lift = 0.15 * smoothstep(0.3, 1.0, amount);
        let slide = Vec3::Y * -s * hips.z * 0.45 * amount + Vec3::Z * lift;
        for j in &mut self.posed.joints {
            *j = pivot + q * (*j - pivot) + slide;
        }
        for t in &mut self.posed.turns {
            *t = q * *t;
        }
    }
}

/// From a bar against the palm, inside the bent fingers, to where the empty
/// fist closes.
const PALM: Vec3 = Vec3::new(0.0, 0.0, -0.022);

/// The upper arm's plan is relative to the chest, so take the collarbone's
/// turn back out.
fn chest_free(lift: Quat, up: Quat) -> Quat {
    (up * lift).inverse()
}
