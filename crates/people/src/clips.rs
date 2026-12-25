//! Recorded motion, retargeted from the avatars' rig to `Pose`, and mixed.

use glam::{Quat, Vec3, Vec4};
use rand::RngExt;
use rand_pcg::Pcg32;
use rayon::prelude::*;
use rtd_core::people::{Avatar, Clip};

use crate::bones::{BONES, Bone, Pose, Side, Skeleton};
use crate::noise::smoothstep;

macro_rules! groups {
    ($($name:ident: $($clip:literal)*,)*) => {
        /// Recordings which serve the same purpose.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Group { $($name),* }

        /// By group, names without the prefix for women or men.
        const GROUPS: &[&[&str]] = &[$(&[$($clip),*]),*];
    };
}

groups! {
    Calm: "idle_neutral_01" "idle_neutral_03" "idle_neutral_04" "idle_neutral_05"
        "gestic_listen_neutral_01" "idle_waiting_01",
    Aside: "idle_look_around_01" "idle_look_around_03" "idle_touch_face_01" "idle_yawn_01"
        "idle_cough_01" "idle_shake_leg_01",
    Angry: "idle_angry_01",
    Nervous: "idle_nervous_01",
    Sit: "sit_chair_idle_neutral_01" "sit_chair_idle_neutral_02" "sit_chair_idle_waiting_01"
        "sit_chair_idle_waiting_02",
    SitAside: "sit_chair_idle_look_around" "sit_chair_idle_scratch_head" "sit_chair_idle_yawn"
        "sit_chair_gestic_thoughtful",
    Talk: "gestic_talk_neutral_01" "gestic_talk_neutral_02" "gestic_talk_neutral_03"
        "gestic_talk_relaxed_01",
    TalkHappy: "gestic_talk_excited_01" "gestic_talk_relaxed_01",
    TalkAngry: "gestic_talk_angry_01",
    TalkNervous: "gestic_talk_nervous_01",
    TalkSad: "gestic_talk_sad_01",
    Listen: "gestic_listen_neutral_01" "gestic_listen_relaxed_01" "gestic_listen_accept_01",
    Phone: "cell_phone_textmessage",
    Wave: "wave_01",
    Shrug: "gestic_shrug_01",
    Laugh: "gestic_laugh_low" "gestic_laugh_loud",
    Stroll: "walk_slow_01" "walk_stroll_01",
    Walk: "walk_neutral" "walk_neutral_01" "walk_neutral_03",
    Hurry: "walk_fast_01",
    Run: "run_slow_01" "run_neutral_01",
    SitDown: "sit_down_chair_01",
    StandUp: "sit_stand_up_chair_01",
}

impl Group {
    /// A short act which people drop into the group now and then.
    fn aside(self) -> Option<Self> {
        match self {
            Group::Calm => Some(Group::Aside),
            Group::Sit => Some(Group::SitAside),
            _ => None,
        }
    }
}

/// One recording.
struct Motion {
    seconds: f32,
    frames: usize,
    /// Pelvis relative to where a still person's would be, in shares of the
    /// hips' height.
    root: Vec<Vec3>,
    /// Frame by frame, rotations relative to the parent bone.  Each has the
    /// sign which lies nearer the frame before.
    turns: Vec<Quat>,
    /// Ankles relative to where each stands on average, in the same shares.
    steps: Vec<[Vec3; 2]>,
    /// Share of the clip at which the left heel lands.
    strike: f32,
    /// Share of the way from standing to the seat, by frame.
    sat: Vec<f32>,
}

fn unpack(q: [i16; 4]) -> Quat {
    Quat::from_array(q.map(|x| f32::from(x) / 32767.0))
}

/// `q` or the same rotation with the other sign, whichever is nearer `to`.
fn near(to: Quat, q: Quat) -> Quat {
    if to.dot(q) < 0.0 { -q } else { q }
}

/// Mixes without restoring unit length.
fn mix(a: Quat, b: Quat, t: f32) -> Quat {
    Quat::from_vec4(Vec4::from(a).lerp(b.into(), t))
}

fn mean(list: impl ExactSizeIterator<Item = Vec3>) -> Vec3 {
    let n = list.len() as f32;
    list.sum::<Vec3>() / n
}

/// Radians by which the trunk of somebody who walks leans forward, at least.
const LEAN: f32 = 0.045;

/// Leans the trunk forward when the recorded walk leans back, as the women's
/// do.  The head and the arms keep their directions.
fn lean(sk: &Skeleton, worlds: &mut [[Quat; BONES]]) {
    let trunk = [Bone::Spine1, Bone::Spine2, Bone::Chest, Bone::Neck1];
    let up = |w: &[Quat; BONES]| {
        let parts = trunk.map(|b| w[Bone::PARENT[b as usize] as usize] * sk.offset(b));
        parts.into_iter().sum::<Vec3>()
    };
    let up: Vec3 = worlds.iter().map(up).sum();
    let short = (LEAN - up.x.atan2(up.z)).max(0.0);
    for w in worlds {
        for (b, share) in [
            (Bone::Spine1, 0.7),
            (Bone::Spine2, 1.4),
            (Bone::Chest, 1.4),
            (Bone::ClavicleL, 1.4),
            (Bone::ClavicleR, 1.4),
        ] {
            w[b as usize] = Quat::from_rotation_y(short * share) * w[b as usize];
        }
    }
}

impl Motion {
    fn new(clip: &Clip, avatar: &Avatar) -> Self {
        let points: Vec<Vec3> = avatar.joints.iter().map(|&p| p.into()).collect();
        let sk = Skeleton::new(&points, 0.0);
        let frames = clip.frames as usize;
        let mut turns = Vec::with_capacity(clip.turns.len());
        let mut root = Vec::with_capacity(frames);
        let mut ankles = Vec::with_capacity(frames);
        let away = Vec3::from(clip.root[frames - 1]) - Vec3::from(clip.root[0]);
        let walks = away.truncate().length() > 0.7;
        let all = clip.turns.as_chunks::<BONES>().0.iter();
        let mut worlds: Vec<_> = all
            .map(|all| sk.relative_turns(|b| unpack(all[b])))
            .collect();
        if walks {
            lean(&sk, &mut worlds);
        }
        for (world, &at) in worlds.iter().zip(&clip.root) {
            let mut pose = Pose::neutral(&sk);
            pose.turns[0] = world[0];
            for i in 1..BONES {
                pose.turns[i] = world[Bone::PARENT[i] as usize].inverse() * world[i];
            }
            for q in pose.turns {
                let last = turns.len().checked_sub(BONES).map(|k| turns[k]);
                turns.push(near(last.unwrap_or(q), q));
            }
            pose.root = Vec3::from(at) * points[0].z;
            let solved = sk.solve(&pose);
            root.push(pose.root / sk.hip_height);
            ankles.push(Side::BOTH.map(|s| solved.joint(s.of(Bone::FootL)) / sk.hip_height));
        }

        let (first, last) = (root[0], root[frames - 1]);
        let travel = (last - first) * Vec3::new(1.0, 1.0, 0.0);
        let mut strike = 0.0;
        let feet = [0, 1].map(|k| mean(ankles.iter().map(|a| a[k])));
        if walks {
            let ahead = |i: &usize| ankles[*i][0].x - root[*i].x;
            let lead = (0..frames).max_by(|a, b| ahead(a).total_cmp(&ahead(b)));
            // The foot draws back a little before the heel lands.
            strike = (lead.unwrap_or(0) as f32 / frames as f32 + 0.03).fract();
            let step = travel / (frames - 1) as f32;
            for (i, r) in root.iter_mut().enumerate() {
                *r -= step * i as f32;
            }
        }
        let (low, high) = root
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), r| (l.min(r.z), h.max(r.z)));
        let changes = !walks && high - low > 0.25;
        let sits = high < 0.8;
        let down = last.z < first.z;
        let mut so_far = f32::from(!down);
        let sat = root.iter().map(|r| {
            let s = ((high - r.z) / (high - low).max(0.01) * 1.02 - 0.01).clamp(0.0, 1.0);
            so_far = if down { so_far.max(s) } else { so_far.min(s) };
            so_far
        });
        let sat = if changes { sat.collect() } else { Vec::new() };
        let middle = match walks || sits {
            true => mean(root.iter().copied()),
            false => (feet[0] + feet[1]) * 0.5,
        };
        let middle = middle.with_z(if sits { middle.z } else { 1.0 });
        for r in &mut root {
            *r = if changes { Vec3::ZERO } else { *r - middle };
        }
        let step = |a: &[Vec3; 2]| match walks || changes {
            true => [Vec3::ZERO; 2],
            false => [a[0] - feet[0], a[1] - feet[1]],
        };
        Self {
            seconds: clip.frames as f32 / clip.rate,
            frames,
            steps: ankles.iter().map(step).collect(),
            root,
            turns,
            strike,
            sat,
        }
    }

    /// The pose `at` from 0 to 1 along the clip.  Turns come out nearly of
    /// unit length.
    fn sample(&self, at: f32, wraps: bool, out: &mut Frame) {
        let f = at * self.frames as f32;
        let i = (f as usize).min(self.frames - 1);
        let j = match i + 1 < self.frames {
            true => i + 1,
            false if wraps => 0,
            false => i,
        };
        let t = (f - i as f32).clamp(0.0, 1.0);
        out.root = self.root[i].lerp(self.root[j], t);
        out.steps = [0, 1].map(|k| self.steps[i][k].lerp(self.steps[j][k], t));
        let (a, b) = (&self.turns[i * BONES..], &self.turns[j * BONES..]);
        for ((q, a), b) in out.turns.iter_mut().zip(a).zip(b) {
            // Signs may differ where a loop closes.
            *q = mix(*a, if j < i { near(*a, *b) } else { *b }, t);
        }
    }

    /// Where along the clip the hips have come `sit` of the way to the seat.
    fn when_sat(&self, sit: f32) -> f32 {
        let down = self.sat[0] < 0.5;
        let past = |s: f32| if down { s >= sit } else { s <= sit };
        let i = self.sat.iter().position(|&s| past(s));
        let i = i.unwrap_or(self.frames - 1);
        let mut at = i as f32;
        if i > 0 {
            let (a, b) = (self.sat[i - 1], self.sat[i]);
            at += (sit - a) / (b - a) - 1.0;
        }
        at / self.frames as f32
    }
}

/// All recordings.
pub(crate) struct Motions {
    all: Vec<Motion>,
    /// Women's, then men's.
    groups: [Vec<Vec<usize>>; 2],
}

impl Motions {
    pub fn new(clips: &[Clip], avatars: &[Avatar]) -> Self {
        let all = clips
            .par_iter()
            .map(|c| Motion::new(c, &avatars[c.avatar as usize]))
            .collect();
        let groups = ["f_", "m_"].map(|who| {
            let find = |n: &&str| {
                clips.iter().position(|c| {
                    let rest = c.name.strip_prefix(who);
                    rest.is_some_and(|rest| rest.trim_end_matches(".max") == *n)
                })
            };
            let list = GROUPS.iter();
            list.map(|names| names.iter().filter_map(find).collect())
                .collect()
        });
        Self { all, groups }
    }

    fn group(&self, man: bool, g: Group) -> &[usize] {
        &self.groups[usize::from(man)][g as usize]
    }
}

/// A pose from recordings, for the actor to build on.
#[derive(Clone, Debug)]
pub(crate) struct Frame {
    /// In shares of the hips' height.
    pub root: Vec3,
    pub steps: [Vec3; 2],
    pub turns: [Quat; BONES],
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            root: Vec3::ZERO,
            steps: [Vec3::ZERO; 2],
            turns: [Quat::IDENTITY; BONES],
        }
    }
}

impl Frame {
    fn blend(&mut self, to: &Self, t: f32) {
        self.root = self.root.lerp(to.root, t);
        for (a, b) in self.steps.iter_mut().zip(to.steps) {
            *a = a.lerp(b, t);
        }
        for (a, b) in self.turns.iter_mut().zip(&to.turns) {
            *a = mix(*a, near(*a, *b), t);
        }
    }

    /// Takes the chest, the head, and the arms from `to`.
    fn blend_upper(&mut self, to: &Self, t: f32) {
        for (i, (a, b)) in self.turns.iter_mut().zip(&to.turns).enumerate() {
            let share = match Bone::ALL[i] {
                Bone::Pelvis => 0.0,
                Bone::Spine1 => 0.3,
                Bone::Spine2 => 0.6,
                b if (Bone::ThighL as usize..=Bone::ToesL as usize).contains(&(b as usize)) => 0.0,
                b if b as usize >= Bone::ThighR as usize => 0.0,
                _ => 1.0,
            };
            if share > 0.0 {
                *a = mix(*a, near(*a, *b), t * share);
            }
        }
    }
}

/// What the body does, for choosing recordings.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Want {
    pub still: Group,
    /// Share of the way to the seat, for sitting down and standing up.
    pub sit: f32,
    pub upper: Option<Group>,
    pub walk: Group,
    /// 0 stands to 1 walks.
    pub going: f32,
    /// Phase of the stride.
    pub phase: f32,
    /// Leaves out yawns, and other acts which would interrupt.
    pub intent: bool,
}

#[derive(Clone, Copy, Debug)]
struct Track {
    clip: usize,
    seconds: f32,
    weight: f32,
}

/// Crossfades from one recording to the next.
#[derive(Clone, Debug, Default)]
struct Stack {
    group: Option<Group>,
    /// The last is the newest.
    tracks: Vec<Track>,
}

impl Stack {
    const DEEP: usize = 3;

    fn push(&mut self, clip: usize, seconds: f32) {
        if self.tracks.len() == Self::DEEP {
            self.tracks.remove(0);
        }
        let weight = if self.tracks.is_empty() { 1.0 } else { 0.0 };
        self.tracks.push(Track {
            clip,
            seconds,
            weight,
        });
    }

    fn update(&mut self, all: &[Motion], dt: f32, fade: f32) {
        for t in &mut self.tracks {
            t.seconds += dt;
            t.weight = (t.weight + dt / fade).min(1.0);
        }
        // Tracks below a complete one do not show.
        if let Some(top) = self.tracks.iter().rposition(|t| t.weight >= 1.0) {
            self.tracks.drain(..top);
        }
        debug_assert!(self.tracks.iter().all(|t| t.clip < all.len()));
    }

    /// Whether the newest recording nears the end.
    fn ends(&self, all: &[Motion], fade: f32) -> bool {
        self.tracks
            .last()
            .is_none_or(|t| t.seconds > all[t.clip].seconds - fade)
    }

    fn sample(&self, motions: &Motions, out: &mut Frame, at: impl Fn(&Motion, &Track) -> f32) {
        let mut next = Frame::default();
        for (i, t) in self.tracks.iter().enumerate() {
            let m = &motions.all[t.clip];
            if i == 0 {
                m.sample(at(m, t), true, out);
            } else {
                m.sample(at(m, t), true, &mut next);
                out.blend(&next, smoothstep(0.0, 1.0, t.weight));
            }
        }
    }
}

/// One person's recordings as they play.
#[derive(Clone, Debug)]
pub(crate) struct Player {
    rng: Pcg32,
    man: bool,
    still: Stack,
    walk: Stack,
    upper: Stack,
    /// Strength of the upper stack.
    strength: f32,
}

/// Seconds to fade between recordings.
const FADE: f32 = 0.6;

impl Player {
    pub fn new(man: bool, rng: Pcg32) -> Self {
        Self {
            rng,
            man,
            still: Stack::default(),
            walk: Stack::default(),
            upper: Stack::default(),
            strength: 0.0,
        }
    }

    pub fn update(&mut self, m: &Motions, want: &Want, dt: f32) -> Frame {
        let fresh = self.still.group.is_none();
        self.follow(m, want, fresh);
        self.still.update(&m.all, dt, FADE);
        self.walk.update(&m.all, dt, FADE);
        self.upper.update(&m.all, dt, FADE);
        let goal = f32::from(want.upper.is_some());
        let step = if fresh { 1.0 } else { dt / 0.45 };
        self.strength += (goal - self.strength).clamp(-step, step);

        let along = |m: &Motion, t: &Track| (t.seconds / m.seconds).fract();
        let mut out = Frame::default();
        let going = want.going;
        if going < 0.999 {
            self.still
                .sample(m, &mut out, |m, t| match m.sat.is_empty() {
                    true => along(m, t),
                    false => m.when_sat(want.sit),
                });
        }
        if going > 0.001 {
            let mut stride = Frame::default();
            let at = |m: &Motion, _: &Track| (want.phase + m.strike).fract();
            self.walk.sample(m, &mut stride, at);
            out.blend(&stride, going);
        }
        if self.strength > 0.0 && !self.upper.tracks.is_empty() {
            let mut top = Frame::default();
            self.upper.sample(m, &mut top, along);
            out.blend_upper(&top, smoothstep(0.0, 1.0, self.strength));
        }
        for q in &mut out.turns {
            *q = q.normalize();
        }
        out
    }

    /// Changes recordings when the person does something else, or when one
    /// ends.
    fn follow(&mut self, m: &Motions, want: &Want, fresh: bool) {
        let man = self.man;
        let mut pick = |g: Group, now: Option<usize>| {
            let list = m.group(man, g);
            let k = self.rng.random_range(0..list.len().max(1));
            // Not the same twice.
            let k = match list.get(k) {
                Some(&c) if Some(c) == now => k + 1,
                _ => k,
            };
            list.get(k % list.len().max(1)).copied()
        };

        let turns = self.still.group != Some(want.still);
        if turns || self.still.ends(&m.all, FADE) {
            let now = self.still.tracks.last().map(|t| t.clip);
            let was_aside = now.is_none_or(|c| {
                let aside = want.still.aside();
                aside.is_some_and(|a| m.group(man, a).contains(&c))
            });
            let aside = want.still.aside().filter(|_| !turns && !want.intent);
            let clip = match aside {
                Some(a) if !was_aside => pick(a, now),
                _ => pick(want.still, now),
            };
            self.still.group = Some(want.still);
            if let Some(clip) = clip {
                // People do not begin together.
                let seconds = if fresh {
                    m.all[clip].seconds * 0.6
                } else {
                    0.0
                };
                self.still.push(clip, seconds);
            }
        }
        if self.walk.group != Some(want.walk) {
            self.walk.group = Some(want.walk);
            if let Some(clip) = pick(want.walk, None) {
                self.walk.push(clip, 0.0);
            }
        }
        if let Some(g) = want.upper
            && (self.upper.group != Some(g) || self.upper.ends(&m.all, FADE))
        {
            let now = self.upper.tracks.last().map(|t| t.clip);
            if self.strength == 0.0 {
                self.upper.tracks.clear();
            }
            self.upper.group = Some(g);
            if let Some(clip) = pick(g, now) {
                self.upper.push(clip, 0.0);
            }
        }
    }
}
