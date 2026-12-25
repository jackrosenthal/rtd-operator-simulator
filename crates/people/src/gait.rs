//! Footsteps.  A foot on the floor stays where the foot came down, in the
//! frame's coordinates, so feet never slide; the body moves over them.

use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec3};

use crate::bones::{Side, Skeleton};
use crate::noise::{lerp, smoothstep};

#[derive(Clone, Copy, Debug)]
struct Foot {
    /// Ball of the foot on the floor, and where the foot points.
    ball: Vec3,
    yaw: f32,
    swing: Option<Swing>,
    /// Heel off the floor, in radians about the ball.
    peel: f32,
    /// Toes off the floor, in radians about the heel.
    strike: f32,
}

#[derive(Clone, Copy, Debug)]
struct Swing {
    from: Vec3,
    from_yaw: f32,
    from_peel: f32,
    t: f32,
    /// Share of the swing which was over when the foot left the floor.
    begun: f32,
    /// Where the foot comes down, once settled, so that somebody who walks along
    /// a curb keeps to one side of the edge.
    to: Option<(Vec3, f32)>,
    /// Height of the floor there.
    floor: f32,
    /// Seconds, for steps in place; walking steps follow the gait's phase.
    lasts: Option<f32>,
}

/// Whoever stands with the middle of the feet farther than this from below the
/// body, in meters, was moved there without steps.
const BALANCE: f32 = 0.4;
/// A foot drags along when this far from where the stride has it, in meters,
/// e.g., in a sharp turn, since the hips would have to sink.
const DRAG: f32 = 0.12;

/// Placement of both feet for the solver, in the person's axes.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Footing {
    pub ankle: Vec3,
    pub turn: Quat,
    /// Toes bent up against the foot.
    pub toes: f32,
    /// How far the hips must be within the leg's reach: 1 on the floor, and
    /// fading once the foot is off.
    pub bears: f32,
    /// From the foot in the air to the floor where the foot comes down, and how
    /// far the hips must be within reach of that.
    pub drop: f32,
    pub lands: f32,
}

#[derive(Clone, Debug)]
pub(crate) struct Gait {
    feet: [Foot; 2],
    /// 0 to 1 over a stride; the left heel lands at 0.
    phase: f32,
    /// Eased speed, for posture.
    pub speed: f32,
    pub running: f32,
    started: bool,
    standing: bool,
}

pub(crate) struct Walk<'a> {
    pub position: Vec3,
    pub facing: f32,
    pub speed: f32,
    pub run: bool,
    /// Height of the floor below a point.
    pub floor: &'a dyn Fn(Vec3) -> f32,
    /// Where standing feet go, ahead of the position.
    pub ahead: f32,
    pub stance: f32,
    pub stagger: f32,
    /// Rigid boots: shorter steps, landing flat.
    pub stiff: bool,
    /// 0 brisk to 1 frail.
    pub frail: f32,
    pub toe_out: f32,
}

fn turn(v: Vec3, yaw: f32) -> Vec3 {
    Quat::from_rotation_z(yaw) * v
}

fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

impl Gait {
    pub fn new(phase: f32) -> Self {
        let foot = Foot {
            ball: Vec3::ZERO,
            yaw: 0.0,
            swing: None,
            peel: 0.0,
            strike: 0.0,
        };
        Self {
            feet: [foot; 2],
            phase,
            speed: 0.0,
            running: 0.0,
            started: false,
            standing: false,
        }
    }

    /// Phase of the stride, for the arms and the hips.
    pub fn phase(&self) -> f32 {
        self.phase
    }

    /// 0 standing to 1 walking.
    pub fn walking(&self) -> f32 {
        smoothstep(0.12, 0.7, self.speed)
    }

    /// Where a foot rests when standing still.
    fn home(sk: &Skeleton, w: &Walk, side: Side) -> (Vec3, f32) {
        let s = side.sign();
        let yaw = w.facing + s * w.toe_out;
        // The ankles stand below the hips, so the balls lie ahead.
        let ankle = Vec3::new(
            w.ahead + s * w.stagger * 0.5 - 0.02,
            s * w.stance * 0.5,
            0.0,
        );
        let ball = w.position + turn(ankle, w.facing) + turn(Vec3::X * sk.foot, yaw);
        (ball, yaw)
    }

    pub fn update(&mut self, sk: &Skeleton, w: &Walk, dt: f32) {
        let ease = 1.0 - (-dt * 7.0).exp();
        self.speed += (w.speed.abs() - self.speed) * ease;
        self.running += (f32::from(w.run && w.speed > 1.6) - self.running) * ease;
        // Whoever steps on an edge stands on the higher side.
        let land = |p: Vec3, yaw: f32| {
            let sole = [(0.0, 0.05), (0.0, -0.05), (-1.3, 0.0), (0.5, 0.0)];
            let under = sole.map(|(along, aside)| {
                let q = p + turn(Vec3::new(sk.foot * along, aside, 0.0), yaw);
                (w.floor)(q.with_z(w.position.z))
            });
            p.with_z(under.into_iter().fold(f32::MIN, f32::max))
        };

        let lost = self
            .feet
            .iter()
            .any(|f| f.ball.truncate().distance(w.position.truncate()) > 1.3 + w.speed.abs() * 0.4);
        let homes = Side::BOTH.map(|side| Self::home(sk, w, side).0);
        let drift = (self.feet[0].ball + self.feet[1].ball - homes[0] - homes[1]) * 0.5;
        // Feet trail and lead by more while a walk comes to a stop.
        let toppled =
            w.speed.abs() <= 0.12 && drift.truncate().length() > BALANCE + 0.2 * self.speed;
        if !self.started || lost || toppled {
            self.started = true;
            for (f, side) in self.feet.iter_mut().zip(Side::BOTH) {
                let (ball, yaw) = Self::home(sk, w, side);
                *f = Foot {
                    ball: land(ball, yaw),
                    yaw,
                    swing: None,
                    peel: 0.0,
                    strike: 0.0,
                };
            }
            self.speed = w.speed.abs();
            self.standing = false;
            if w.speed.abs() > 0.15 {
                self.stride_from_scratch(sk, w, &land);
            }
        }

        if w.speed.abs() > 0.12 {
            if std::mem::take(&mut self.standing) {
                // The left foot sets off, and the right one stands below the
                // body, as in the middle of a stance.
                let (_, duty) = self.rhythm(sk, w);
                self.phase = (duty * 0.5 + 0.5).fract();
            }
            self.stride(sk, w, &land, dt);
        } else {
            self.standing = true;
            let mut left = dt;
            while left > 0.0 {
                let step = left.min(0.1);
                self.settle(sk, w, &land, step);
                left -= step;
            }
        }
    }

    /// Meters per stride, and the share of the stride each foot stands.
    fn rhythm(&self, sk: &Skeleton, w: &Walk) -> (f32, f32) {
        let v = w.speed.abs().max(0.2);
        let leg = sk.thigh + sk.calf;
        if w.run && v > 1.6 {
            return (leg * 1.35 * v.powf(0.65), 0.38);
        }
        let short = 1.0 - 0.25 * w.frail - if w.stiff { 0.2 } else { 0.0 };
        // Stride grows with the square root of speed, as cadence does.
        let stride = leg * 1.38 * v.sqrt() * short;
        (stride, 0.615 + 0.05 * w.frail)
    }

    fn landing(&self, sk: &Skeleton, w: &Walk, side: Side, wait: f32, stand: f32) -> (Vec3, f32) {
        let s = side.sign();
        let yaw = w.facing + s * w.toe_out * 0.8;
        let ahead = w.speed * (wait + stand * 0.5);
        let wide = lerp(0.045, 0.075, w.frail) + if w.stiff { 0.03 } else { 0.0 };
        let wide = wide * (1.0 - 0.6 * self.running);
        let ankle = Vec3::new(ahead - 0.01, s * wide, 0.0);
        let ball = w.position + turn(ankle, w.facing) + turn(Vec3::X * sk.foot, yaw);
        (ball, yaw)
    }

    fn stride_from_scratch(&mut self, sk: &Skeleton, w: &Walk, land: &dyn Fn(Vec3, f32) -> Vec3) {
        let (stride, duty) = self.rhythm(sk, w);
        let period = stride / w.speed.abs();
        for (k, side) in Side::BOTH.into_iter().enumerate() {
            let p = (self.phase + 0.5 * k as f32).fract();
            // Seconds since the middle of this foot's last stance.
            let since = (p.min(duty) - duty * 0.5) * period;
            let (ball, yaw) =
                self.landing(sk, w, side, -since - duty * period * 0.5, duty * period);
            self.feet[k].ball = land(ball, yaw);
            self.feet[k].yaw = yaw;
        }
    }

    fn stride(&mut self, sk: &Skeleton, w: &Walk, land: &dyn Fn(Vec3, f32) -> Vec3, dt: f32) {
        let (stride, duty) = self.rhythm(sk, w);
        let period = stride / w.speed.abs();
        self.phase = (self.phase + dt / period).fract();
        for (k, side) in Side::BOTH.into_iter().enumerate() {
            let p = (self.phase + 0.5 * k as f32).fract();
            let run = self.running;
            if p < duty {
                let s = p / duty;
                // The foot came down since the last update.
                let (ball, yaw) = self.landing(sk, w, side, -p * period, duty * period);
                let f = &mut self.feet[k];
                if let Some(swing) = f.swing.take() {
                    (f.ball, f.yaw) = swing.to.unwrap_or_else(|| (land(ball, yaw), yaw));
                }
                let off = (ball - f.ball).truncate();
                if off.length() > DRAG {
                    let to = f.ball + (off - off.clamp_length_max(DRAG)).extend(0.0);
                    f.ball = land(to, f.yaw);
                }
                let flat = if w.stiff { 0.35 } else { 1.0 - 0.5 * w.frail };
                f.strike = 0.34 * flat * (1.0 - run) * (1.0 - s / 0.16).max(0.0);
                let off = smoothstep(lerp(0.60, 0.45, run), 1.0, s);
                let push = if w.stiff {
                    0.3
                } else {
                    0.85 - 0.35 * w.frail + 0.3 * run
                };
                f.peel = off * push * smoothstep(0.2, 1.2, w.speed.abs()).max(0.25);
                continue;
            }
            let t = (p - duty) / (1.0 - duty);
            let wait = (1.0 - p) * period;
            let (ball, yaw) = self.landing(sk, w, side, wait, duty * period);
            let f = &mut self.feet[k];
            let from = f.swing.get_or_insert(Swing {
                from: f.ball,
                from_yaw: f.yaw,
                from_peel: f.peel,
                t: 0.0,
                begun: t.min(0.9),
                to: None,
                floor: f.ball.z,
                lasts: None,
            });
            let t = ((t - from.begun) / (1.0 - from.begun)).clamp(0.0, 1.0);
            from.t = t;
            let (to, yaw) = from.to.unwrap_or_else(|| (land(ball, yaw), yaw));
            if t > 0.6 {
                from.to = Some((to, yaw));
            }
            from.floor = to.z;
            let from = *from;
            let m = smoothstep(0.0, 1.0, t) * 0.75 + t * 0.25;
            f.ball = from.from.lerp(to, m);
            // Clear whatever lies between, e.g., the edge of a step.
            let climb = (to.z - from.from.z).max(0.0);
            let lift = 0.035 + 0.05 * run + climb * 0.55 + if w.stiff { 0.03 } else { 0.0 };
            // Up before the edge, and down after.
            let rise = match to.z > from.from.z {
                true => smoothstep(0.0, 0.5, t),
                false => smoothstep(0.3, 0.95, t),
            };
            f.ball.z = lerp(from.from.z, to.z, rise) + lift * (t * PI).sin().max(0.0);
            f.yaw = from.from_yaw + wrap(yaw - from.from_yaw) * m;
            f.peel = lerp(
                from.from_peel * (1.0 + 0.5 * run),
                0.0,
                smoothstep(0.0, 0.55, t),
            ) + 0.5 * run * (t * PI).sin();
            f.strike = if w.stiff { 0.1 } else { 0.34 } * (1.0 - run) * smoothstep(0.6, 1.0, t);
        }
    }

    /// Stands, stepping when the body has turned or drifted off the feet.
    fn settle(&mut self, sk: &Skeleton, w: &Walk, land: &dyn Fn(Vec3, f32) -> Vec3, dt: f32) {
        for k in 0..2 {
            let side = Side::BOTH[k];
            let (ball, yaw) = Self::home(sk, w, side);
            let to = land(ball, yaw);
            let other = self.feet[1 - k].swing.is_some();
            let f = &mut self.feet[k];
            f.strike *= (-dt * 12.0).exp();
            if f.swing.is_none() {
                let off = f.ball.distance(to);
                let twist = wrap(f.yaw - yaw).abs();
                f.peel *= (-dt * 10.0).exp();
                if !other && (off > 0.09 || twist > 0.5) {
                    f.swing = Some(Swing {
                        from: f.ball,
                        from_yaw: f.yaw,
                        from_peel: f.peel,
                        t: 0.0,
                        begun: 0.0,
                        to: None,
                        floor: to.z,
                        lasts: Some(0.34 + 0.2 * w.frail),
                    });
                }
                continue;
            }
            let Some(s) = &mut f.swing else { continue };
            let lasts = s.lasts.unwrap_or(0.3);
            s.t += dt / lasts;
            s.to = None;
            s.floor = to.z;
            let s = *s;
            if s.t >= 1.0 {
                f.swing = None;
                f.ball = to;
                f.yaw = yaw;
                f.peel = 0.0;
                continue;
            }
            let m = smoothstep(0.0, 1.0, s.t);
            f.ball = s.from.lerp(to, m) + Vec3::Z * 0.05 * (s.t * PI).sin();
            f.yaw = s.from_yaw + wrap(yaw - s.from_yaw) * m;
            f.peel = s.from_peel * (1.0 - m) + 0.25 * (s.t * PI).sin();
        }
    }

    /// Foot `k` relative to the person.  `lift` raises the heel.
    pub fn footing(&self, sk: &Skeleton, w: &Walk, k: usize, lift: f32) -> Footing {
        let f = &self.feet[k];
        let peel = f.peel + (lift / sk.foot).min(1.0).asin();
        let yaw = Quat::from_rotation_z(f.yaw - w.facing);
        let ball = turn(f.ball - w.position, -w.facing);
        let pitch = Quat::from_rotation_y(peel - f.strike);
        // Pivot at the ball when peeling, and at the heel when striking.
        let height = Vec3::Z * sk.ankle;
        let ankle = if peel > f.strike {
            pitch * (Vec3::NEG_X * sk.foot + height)
        } else {
            let heel = Vec3::NEG_X * (sk.foot * 1.42);
            heel + pitch * (Vec3::X * sk.foot * 0.42 + height)
        };
        Footing {
            ankle: ball + yaw * ankle,
            turn: yaw * pitch,
            toes: peel * 0.85,
            bears: f.swing.map_or(1.0, |s| 1.0 - smoothstep(0.0, 0.4, s.t)),
            drop: f.swing.map_or(0.0, |s| s.floor - f.ball.z),
            lands: f.swing.map_or(0.0, |s| smoothstep(0.0, 1.0, s.t)),
        }
    }

    /// Mean floor height below the feet, for stairs.
    pub fn ground(&self, w: &Walk) -> f32 {
        let z = |f: &Foot| f.ball.z - w.position.z;
        (z(&self.feet[0]) + z(&self.feet[1])) * 0.5
    }

    /// Moves the feet to the axes of another frame.
    pub fn rebase(&mut self, turn: Quat, shift: Vec3) {
        let yaw = 2.0 * turn.z.atan2(turn.w);
        for f in &mut self.feet {
            let ball = f.ball;
            f.ball = turn * ball + shift;
            f.yaw += yaw;
            if let Some(s) = &mut f.swing {
                s.from = turn * s.from + shift;
                s.from_yaw += yaw;
                s.to = s.to.map(|(to, at)| (turn * to + shift, at + yaw));
                s.floor = (turn * ball.with_z(s.floor) + shift).z;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Kind;
    use crate::bones::Bone;

    /// Feet on the floor must not move while the body walks over them.
    #[test]
    fn planted_feet_stay_put() {
        let sk = crate::tests::skeleton(3, Kind::Pedestrian);
        let mut g = Gait::new(0.3);
        let mut before = [None; 2];
        for i in 0..240 {
            let w = Walk {
                position: Vec3::X * (i as f32 / 60.0 * 1.3),
                facing: 0.0,
                speed: 1.3,
                run: false,
                floor: &|_| 0.0,
                ahead: 0.0,
                stance: 0.2,
                stagger: 0.0,
                stiff: false,
                frail: 0.0,
                toe_out: 0.1,
            };
            g.update(&sk, &w, 1.0 / 60.0);
            for (k, before) in before.iter_mut().enumerate() {
                let f = g.feet[k];
                let on = f.swing.is_none().then_some(f.ball);
                if let (Some(a), Some(b)) = (*before, on) {
                    assert!(f32::abs(Vec3::distance(a, b)) < 1e-5, "frame {i}");
                }
                *before = on;
            }
            let reach = g.footing(&sk, &w, 0, 0.0).ankle.truncate().length();
            assert!(reach < sk.thigh + sk.calf, "stride too long: {reach}");
        }
    }

    /// Leaning farther than this from the feet to the hips looks like a fall,
    /// in radians.
    const NATURAL: f32 = 0.42;

    #[test]
    fn whoever_is_moved_without_steps_stays_upright() {
        let sk = crate::tests::skeleton(3, Kind::Pedestrian);
        let walk = |x: f32, floor| Walk {
            position: Vec3::X * x,
            facing: 0.3,
            speed: 0.0,
            run: false,
            floor,
            ahead: 0.0,
            stance: 0.2,
            stagger: 0.0,
            stiff: false,
            frail: 1.0,
            toe_out: 0.1,
        };
        let floor = |_: Vec3| 0.0;
        let hips = sk.rest[Bone::ThighL as usize].z;
        for shift in [0.05, 0.3, 0.6, 0.9, 1.2, 1.5] {
            for dt in [1e-4, 0.016, 0.3, 1.0] {
                let mut gait = Gait::new(0.0);
                gait.update(&sk, &walk(0.0, &floor), 0.016);
                let w = walk(shift, &floor);
                let lean = |g: &Gait| {
                    let feet = [0, 1].map(|k| g.footing(&sk, &w, k, 0.0).ankle);
                    ((feet[0] + feet[1]) * 0.5).truncate().length().atan2(hips)
                };
                gait.update(&sk, &w, dt);
                assert!(
                    lean(&gait) < NATURAL,
                    "{shift} m in {dt} s: {}",
                    lean(&gait)
                );
                for _ in 0..3 {
                    gait.update(&sk, &w, 1.0);
                }
                assert!(lean(&gait) < 0.1, "{shift} m, then rest: {}", lean(&gait));
            }
        }
    }
}
