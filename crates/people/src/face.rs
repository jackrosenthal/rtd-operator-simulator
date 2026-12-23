//! Blinking, gazing, breathing, and feeling.

use glam::{Quat, Vec3};
use rand::RngExt;
use rand_pcg::Pcg32;
use rtd_passengers::Expression;

use crate::head::Morph;
use crate::noise::{noise, smoothstep};

pub(crate) const MORPHS: usize = 8;

/// Weights of the head's morphs, and the opening of the jaw in radians.
fn expression(e: Expression) -> ([f32; MORPHS], f32) {
    use Morph::*;
    let mut w = [0.0; MORPHS];
    let mut jaw = 0.0;
    let list: &[(Morph, f32)] = match e {
        Expression::Neutral => &[(Blink, 0.12), (Worry, 0.06), (Smile, 0.10)],
        Expression::Smile => &[(Smile, 0.62), (BrowsUp, 0.12), (Blink, 0.08)],
        Expression::Laugh => {
            jaw = 0.13;
            &[(Smile, 1.0), (Blink, 0.35), (BrowsUp, 0.2)]
        }
        Expression::Frown => &[(Anger, 0.45), (Sad, 0.30)],
        Expression::Annoyed => &[(Anger, 0.55), (Purse, 0.45), (Blink, 0.12)],
        Expression::Angry => &[(Anger, 1.0), (Sad, 0.35), (Wide, 0.3)],
        Expression::Worried => &[(Worry, 0.75), (Purse, 0.25), (Sad, 0.2)],
        Expression::Frightened => {
            jaw = 0.09;
            &[(BrowsUp, 0.9), (Worry, 0.8), (Wide, 0.9)]
        }
        Expression::Pained => {
            jaw = 0.03;
            &[(Anger, 0.6), (Worry, 0.6), (Blink, 0.45), (Smile, 0.25)]
        }
        Expression::Sad => &[(Sad, 0.7), (Worry, 0.55), (Blink, 0.15)],
        Expression::Weary => &[(Sad, 0.25), (Blink, 0.30)],
        Expression::Confused => &[(Worry, 0.45), (Anger, 0.25), (Purse, 0.2)],
        Expression::Embarrassed => &[(Smile, 0.3), (Worry, 0.4), (Purse, 0.3)],
    };
    for &(m, v) in list {
        w[m as usize] = v;
    }
    (w, jaw)
}

#[derive(Clone, Debug)]
pub(crate) struct Face {
    rng: Pcg32,
    pub weights: [f32; MORPHS],
    pub jaw: f32,
    /// Seconds since the last blink began, and until the next.
    blink: f32,
    next: f32,
    /// Eyes jump between fixations, and rest on each.
    fixation: Vec3,
    left: f32,
    shut: f32,
    /// Yaw and pitch of the eyes in the head.
    pub eyes: [f32; 2],
    /// 0 to 1 over a breath.
    breath: f32,
    effort: f32,
}

impl Face {
    pub fn new(mut rng: Pcg32) -> Self {
        Self {
            weights: [0.0; MORPHS],
            jaw: 0.0,
            blink: 9.0,
            next: rng.random_range(0.2..4.0),
            fixation: Vec3::ZERO,
            left: 0.0,
            shut: 0.0,
            eyes: [0.0; 2],
            breath: rng.random(),
            effort: 0.0,
            rng,
        }
    }

    /// Chest expansion, from -1 to 1, and depth.
    pub fn breathing(&self) -> f32 {
        let b = self.breath;
        let v = if b < 0.4 {
            smoothstep(0.0, 0.4, b)
        } else {
            1.0 - smoothstep(0.4, 0.95, b)
        };
        (v * 2.0 - 1.0) * (1.0 + 1.6 * self.effort)
    }

    /// `aim` is the direction of interest in the head's axes.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        feeling: Expression,
        aim: Vec3,
        shut: f32,
        speaking: bool,
        running: f32,
        time: f32,
        dt: f32,
    ) {
        self.effort += (running - self.effort)
            * (1.0 - (-dt * if running > self.effort { 0.3 } else { 0.06 }).exp());
        self.breath = (self.breath + dt * (0.24 + 0.4 * self.effort)).fract();

        self.left -= dt;
        if self.left <= 0.0 {
            self.left = self.rng.random_range(0.25..2.2);
            let mut jitter = || self.rng.random_range(-1.0..1.0f32);
            self.fixation = Vec3::new(0.0, 0.055 * jitter(), 0.035 * jitter());
        }
        let d = (aim.normalize_or(Vec3::X) + self.fixation).normalize_or(Vec3::X);
        let yaw = d.y.atan2(d.x.max(0.05)).clamp(-0.55, 0.55);
        let pitch = (-d.z).asin().clamp(-0.35, 0.45);
        let jump = (yaw - self.eyes[0]).abs() + (pitch - self.eyes[1]).abs();
        // Saccades take about 40 ms, and large ones come with a blink.
        let quick = 1.0 - (-dt * 45.0).exp();
        self.eyes[0] += (yaw - self.eyes[0]) * quick;
        self.eyes[1] += (pitch - self.eyes[1]) * quick;
        if jump > 0.5 && self.blink > 0.8 {
            self.next = 0.0;
        }

        self.blink += dt;
        self.next -= dt;
        if self.next <= 0.0 {
            self.blink = 0.0;
            self.next = self.rng.random_range(1.6..6.5);
        }
        let b = self.blink;
        let lid = smoothstep(0.0, 0.07, b) * (1.0 - smoothstep(0.10, 0.24, b));
        self.shut += (shut - self.shut) * (1.0 - (-dt * 4.0).exp());

        let (goal, jaw) = expression(feeling);
        let ease = 1.0 - (-dt * 5.0).exp();
        for (w, g) in self.weights.iter_mut().zip(goal).skip(1) {
            *w += (g - *w) * ease;
        }
        let mut open = jaw;
        if speaking {
            let n = |f: f32, k: f32| noise(Vec3::new(time * f, k, 3.0), 5);
            let voice = smoothstep(-0.25, 0.2, n(1.1, 0.0));
            let loud = match feeling {
                Expression::Angry | Expression::Laugh => 1.5,
                Expression::Sad | Expression::Weary | Expression::Embarrassed => 0.7,
                _ => 1.0,
            };
            open += voice * loud * (0.065 + 0.17 * n(6.5, 1.0)).max(0.0);
            self.weights[Morph::Purse as usize] = (n(4.0, 2.0) * 0.7).max(0.0) * voice;
        }
        self.jaw += (open - self.jaw) * (1.0 - (-dt * 22.0).exp());
        // Lids follow the eyes down.
        let rest = goal[0] + self.eyes[1].max(0.0) * 0.75;
        self.weights[0] = (rest + (1.0 - rest) * lid.max(self.shut)).min(1.0);
    }

    /// Opens the mouth of a photographed head, which has no jaw bone but a
    /// morph in the place of `Wide`.
    pub fn open_by_morph(&mut self) {
        self.weights[Morph::Wide as usize] = (self.jaw * 3.2).min(1.0);
    }

    pub fn eye_turn(&self) -> Quat {
        Quat::from_rotation_z(self.eyes[0]) * Quat::from_rotation_y(self.eyes[1])
    }
}
