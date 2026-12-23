//! Work with both hands: loading bikes and bags, folding strollers, fastening
//! straps, and driving.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Quat, Vec3};
use rtd_passengers::{ActivityKind as A, BagKind};

use crate::acts::{Manner, envelope};
use crate::carry::{Spot, bottom, reach};
use crate::noise::{lerp, smoothstep};
use crate::plan::Plan;
use crate::props::Prop;
use crate::stage::{Stage, Task, Wheel};

/// A prop's place in the hands, in the person's axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Hung {
    pub at: Vec3,
    pub turn: Quat,
    pub scale: Vec3,
    /// 1 when the hands bear the weight, so that the prop goes wherever they
    /// are.
    pub borne: f32,
}

impl Hung {
    fn new(at: Vec3, turn: Quat) -> Self {
        Self {
            at,
            turn,
            scale: Vec3::ONE,
            borne: 0.0,
        }
    }

    /// From the prop's axes to the person's.
    fn point(&self, p: Vec3) -> Vec3 {
        self.at + self.turn * (p * self.scale)
    }
}

/// Eases through `(time, x, y, z, angle)`.
fn track(t: f32, keys: &[[f32; 5]]) -> (Vec3, f32) {
    let i = keys.partition_point(|k| k[0] <= t).clamp(1, keys.len() - 1);
    let (a, b) = (keys[i - 1], keys[i]);
    let k = smoothstep(a[0], b[0], t);
    let at = |j: usize| lerp(a[j], b[j], k);
    (Vec3::new(at(1), at(2), at(3)), at(4))
}

/// Whether the activity handles something the person has.
pub(crate) fn works(stage: &Stage) -> bool {
    let has = |f: fn(&Prop) -> bool| stage.props.iter().any(f);
    match stage.activity {
        A::LoadBike | A::UnloadBike => has(|p| matches!(p, Prop::Bicycle { .. })),
        A::StowBag | A::RetrieveBag => {
            has(|p| matches!(p, Prop::Bag { kind, .. } if *kind != BagKind::SkiPoles))
        }
        A::FoldStroller => has(|p| matches!(p, Prop::Stroller { .. })),
        _ => false,
    }
}

/// Handles the props of an activity.  Those which come back are placed;
/// others in `left` stay with `carry`.
pub(crate) fn chore(
    p: &mut Plan,
    stage: &Stage,
    m: &Manner,
    left: &mut Vec<Prop>,
    busy: &mut [bool; 2],
) -> Vec<(Prop, Spot)> {
    match stage.activity {
        A::LoadBike | A::UnloadBike => {
            let Some(i) = left.iter().position(|p| matches!(p, Prop::Bicycle { .. })) else {
                return Vec::new();
            };
            let prop = left.remove(i);
            let s = stage.progress(8.0);
            let s = if stage.activity == A::LoadBike {
                s
            } else {
                1.0 - s
            };
            *busy = [true; 2];
            vec![(prop, bike(p, stage, m, s))]
        }
        A::StowBag | A::RetrieveBag => {
            let bags: Vec<Prop> = left
                .iter()
                .copied()
                .filter(|p| matches!(p, Prop::Bag { kind, .. } if *kind != BagKind::SkiPoles))
                .collect();
            if bags.is_empty() {
                return Vec::new();
            }
            left.retain(|p| !bags.contains(p));
            let n = bags.len() as f32;
            let s = stage.progress(6.0 * n) * n;
            let now = (s as usize).min(bags.len() - 1);
            let u = (s - now as f32).min(1.0);
            *busy = [true; 2];
            let stows = stage.activity == A::StowBag;
            let u = if stows { u } else { 1.0 - u };
            let mut out = vec![(bags[now], bag(p, stage, m, bags[now], u))];
            // The rest wait on the ground, on either side of their turns.
            let waiting = if stows {
                &bags[now + 1..]
            } else {
                &bags[..now]
            };
            for (k, &b) in waiting.iter().enumerate() {
                out.push((b, Spot::Floor(-0.05, 0.55 + 0.4 * k as f32)));
            }
            out
        }
        A::FoldStroller => {
            let Some(i) = left.iter().position(|p| matches!(p, Prop::Stroller { .. })) else {
                return Vec::new();
            };
            let prop = left.remove(i);
            let s = stage.progress(6.0);
            let fold = smoothstep(0.25, 0.65, s);
            let hung = Hung {
                scale: folded(fold),
                ..Hung::new(Vec3::X * lerp(0.0, 0.12, fold), Quat::IDENTITY)
            };
            // The free hand works the frame.
            let baby = left.iter().any(|p| matches!(p, Prop::Infant { .. }));
            let main = crate::acts::index(m.hand);
            for (k, y) in [(0, 0.13), (1, -0.13)] {
                if !baby || k == main {
                    let at = hung.point(Vec3::new(0.40, y, 1.03));
                    reach(p, k, stage, at, Vec3::Y);
                }
            }
            let low = envelope(s, 0.45, 0.25);
            stoop(p, m, 0.75 * low);
            busy[main] = true;
            busy[1 - main] |= !baby;
            vec![(prop, Spot::Held(hung))]
        }
        _ => Vec::new(),
    }
}

/// Scale of a stroller, from open at 0 to folded at 1.
pub(crate) fn folded(k: f32) -> Vec3 {
    Vec3::new(lerp(1.0, 0.72, k), 1.0, lerp(1.0, 0.42, k))
}

/// Bends at the hips and the knees; 1 brings the hands to the shins.
fn stoop(p: &mut Plan, m: &Manner, k: f32) {
    p.lean += 0.80 * k;
    p.hunch += 0.22 * k;
    p.crouch += 0.24 * k * (1.0 - 0.6 * m.frail) * m.scale;
    p.nod += 0.10 + 0.12 * k;
    p.stagger += 0.16 * k;
    p.stance += 0.08 * k;
}

/// Pulls the rack down, lifts the bike on, and swings the support arm over
/// the front wheel.
fn bike(p: &mut Plan, stage: &Stage, m: &Manner, s: f32) -> Spot {
    const TRAY: f32 = 0.60;
    let (at, yaw) = track(
        s,
        &[
            [0.0, 0.0, -0.46, 0.0, 0.0],
            [0.24, 0.0, -0.46, 0.0, 0.0],
            [0.40, 0.42, -0.10, 0.0, FRAC_PI_2],
            [0.46, 0.46, 0.0, 0.03, FRAC_PI_2],
            [0.60, 0.50, 0.0, TRAY + 0.12, FRAC_PI_2],
            [0.68, 0.72, 0.0, TRAY, FRAC_PI_2],
            [1.0, 0.72, 0.0, TRAY, FRAC_PI_2],
        ],
    );
    let hung = Hung {
        borne: envelope((s - 0.44) / 0.24, 0.12, 0.2),
        ..Hung::new(at, Quat::from_rotation_z(yaw))
    };
    let (stem, saddle) = (Vec3::new(0.30, 0.0, 0.80), Vec3::new(-0.24, 0.0, 0.90));
    let across = Quat::from_rotation_z(yaw) * Vec3::X;
    if s < 0.24 {
        // One hand keeps the bike upright, and the other lowers the rack.
        let down = smoothstep(0.08, 0.18, s);
        let rack = Vec3::new(lerp(0.42, 0.72, down), 0.12, lerp(1.10, 0.68, down));
        let e = envelope(s / 0.24, 0.3, 0.25);
        let idle = Vec3::new(0.30, 0.10, 0.95);
        reach(p, 0, stage, idle.lerp(rack, e), Vec3::Y);
        reach(p, 1, stage, hung.point(saddle), across);
        stoop(p, m, 0.45 * down * e);
    } else if s < 0.70 {
        reach(p, 0, stage, hung.point(stem), across);
        reach(p, 1, stage, hung.point(saddle), across);
        // Knees first, and then up with the bike.
        let low = envelope((s - 0.36) / 0.20, 0.45, 0.5);
        stoop(p, m, 0.40 * low + 0.12);
        p.lean += 0.12 * smoothstep(0.58, 0.68, s);
        p.shrug += 0.06 * smoothstep(0.46, 0.56, s);
    } else {
        let up = smoothstep(0.76, 0.88, s);
        let arm = Vec3::new(0.62, lerp(0.16, 0.52, up), lerp(0.78, 1.30, up));
        let e = envelope((s - 0.70) / 0.30, 0.22, 0.25);
        let idle = Vec3::new(0.25, 0.26, 0.95);
        reach(p, 0, stage, idle.lerp(arm, e), Vec3::Y);
        let steady = hung.point(Vec3::new(-0.05, 0.0, 0.62));
        reach(
            p,
            1,
            stage,
            Vec3::new(0.25, -0.26, 0.95).lerp(steady, e),
            across,
        );
        stoop(p, m, 0.30 * e * (1.0 - 0.6 * up));
    }
    Spot::Held(hung)
}

/// Lifts a bag from the ground, and slides the bag into a bay.
fn bag(p: &mut Plan, stage: &Stage, m: &Manner, prop: Prop, u: f32) -> Spot {
    let size = prop.size();
    let long = matches!(
        prop,
        Prop::Bag {
            kind: BagKind::Skis | BagKind::SkiBag | BagKind::Snowboard | BagKind::BoardBag,
            ..
        }
    );
    let base = bottom(prop);
    // Height of the bay's floor above the ground, and the way in.
    let bay = stage
        .target
        .map_or(Vec3::new(1.05, 0.0, 0.52), |t| stage.local(t));
    let lying = if long { 1.0 } else { 0.0 };
    let (at, lay) = track(
        u,
        &[
            [0.0, 0.40, 0.0, 0.0, 0.0],
            [0.22, 0.40, 0.0, 0.0, 0.0],
            [0.52, 0.46, 0.0, bay.z + 0.08, lying],
            [0.78, bay.x, bay.y, bay.z, lying],
            [1.0, bay.x, bay.y, bay.z, lying],
        ],
    );
    // Skis go in flat, across the reach of both arms.
    let flat = Quat::from_rotation_x(FRAC_PI_2);
    let turn = if long {
        Quat::from_rotation_z(-FRAC_PI_2).slerp(flat, lay)
    } else {
        Quat::IDENTITY
    };
    let thick = if long { size.y.min(size.z) * 0.5 } else { 0.0 };
    let center = Vec3::Z * size.x * 0.5;
    let at = at + Vec3::Z * lerp(base, thick, lay) - turn * center * lay;
    let hung = Hung {
        borne: envelope((u - 0.22) / 0.58, 0.08, 0.12),
        ..Hung::new(at, turn)
    };
    let hands = if long {
        let edge = size.y * 0.42;
        [
            hung.point(Vec3::new(-edge, 0.0, size.x * lerp(0.64, 0.28, lay))),
            hung.point(Vec3::new(
                lerp(edge, -edge, lay),
                0.0,
                size.x * lerp(0.56, 0.72, lay),
            )),
        ]
    } else {
        // One on the handle, and one below as the bag rises.
        let top = size.z.max(size.x.min(0.4)) - base;
        let under = smoothstep(0.24, 0.40, u);
        let push = smoothstep(0.50, 0.60, u);
        let back = |y: f32, z: f32| Vec3::new(-size.y * 0.5 - 0.03, y, z);
        let middle = top * 0.5 - base * 0.5;
        [
            Vec3::new(-0.02, 0.06, top + 0.03).lerp(back(0.12, middle + 0.05), push),
            back(-0.10, lerp(top * 0.9, middle, under)),
        ]
        .map(|p| hung.point(p))
    };
    let away = smoothstep(0.80, 0.95, u);
    for (k, h) in hands.into_iter().enumerate() {
        let side = [0.26, -0.26][k];
        let h = h.lerp(Vec3::new(0.12, side, 0.90), away);
        // Arms push, rather than follow the bag in.
        let h = h.with_x(h.x.min(0.80));
        let bar = if long { turn * Vec3::Z } else { Vec3::Y };
        reach(p, k, stage, h, bar);
        if away > 0.5 {
            p.arms[k].grip = 0.0;
        }
    }
    let down = envelope((u + 0.12) / 0.56, 0.35, 0.55);
    let push = envelope((u - 0.52) / 0.40, 0.5, 0.35);
    let short = if long { 0.25 } else { 1.0 };
    stoop(p, m, 0.80 * down * short + 0.38 * push);
    p.shift[0] += 0.10 * push;
    Spot::Held(hung)
}

pub(crate) fn task(p: &mut Plan, stage: &Stage, m: &Manner, time: f32, busy: &mut [bool; 2]) {
    match stage.task {
        None => {}
        Some(Task::Strap) => {
            // Squats by the hook, and works the strap tight.
            let at = stage
                .target
                .map_or(Vec3::new(0.52, 0.0, 0.12), |t| stage.local(t));
            let pull = (time * 2.3).sin();
            p.crouch += 0.44 * m.scale;
            p.lean += 0.55;
            p.hunch += 0.30;
            p.nod += 0.25;
            p.stagger += 0.22;
            p.stance += 0.12;
            p.splay = 0.3;
            p.heels = [0.0, 0.09];
            p.arms.iter_mut().for_each(|a| a.flare = 0.4);
            reach(p, 0, stage, at + Vec3::new(0.0, 0.05, 0.0), Vec3::Y);
            let free = Vec3::new(-0.10 - 0.04 * pull, -0.10, 0.13 + 0.03 * pull);
            reach(p, 1, stage, at + free, Vec3::Y);
            *busy = [true; 2];
        }
        Some(Task::Drive(w)) => {
            drive(p, stage, &w);
            *busy = [true; 2];
        }
    }
}

fn drive(p: &mut Plan, stage: &Stage, w: &Wheel) {
    let normal = w.normal.normalize_or(Vec3::Z);
    // Left and up along the rim, seen from the seat.
    let left = Vec3::Z.cross(-normal);
    let left = stage.local_direction(left).normalize_or(Vec3::Y) * -1.0;
    let left = if left.y < 0.0 { -left } else { left };
    let n = stage.local_direction(normal);
    let up = n.cross(left).normalize();
    let up = if up.z < 0.0 { -up } else { up };
    let center = stage.local(w.center);
    for (k, s) in [1.0, -1.0f32].into_iter().enumerate() {
        // Each hand rides the rim for a while, lets go, and takes hold anew;
        // the hands take turns.
        let span = 1.3;
        let slip = (w.turn / span + 0.5 * k as f32 + 0.5).rem_euclid(1.0) - 0.5;
        let slip = slip * span * smoothstep(0.35, 0.9, w.turn.abs());
        let resting = w.turn * (1.0 - smoothstep(0.35, 0.9, w.turn.abs()));
        let a = s * 1.02 + slip + resting;
        let at = center + (left * a.sin() + up * a.cos()) * w.radius;
        let along = left * a.cos() - up * a.sin();
        reach(p, k, stage, at, along);
        p.arms[k].flare = 0.35;
    }
    p.lean += 0.10;
    p.stagger = -0.10;
    p.splay = 0.30;
    p.nod += 0.02;
}

/// Feet shoot ahead on ice, the arms fly up, and the body catches itself.
pub(crate) fn slip(p: &mut Plan, stage: &Stage, m: &Manner, busy: &mut [bool; 2]) {
    let s = stage.progress(1.2);
    let e = envelope(s, 0.18, 0.55);
    let foot = usize::from(m.habit > 0.5);
    p.kick[foot] = e;
    p.kick[1 - foot] = 0.25 * e;
    p.lean += -0.34 * e + 0.30 * envelope((s - 0.35) / 0.65, 0.4, 0.5);
    p.hunch += 0.12 * e;
    p.crouch += 0.13 * e;
    p.side += 0.10 * e * [1.0, -1.0][foot];
    p.nod += 0.20 * e;
    for (k, a) in p.arms.iter_mut().enumerate() {
        let wheel = (s * PI * 3.0 + k as f32 * 1.7).sin();
        a.free = 1.0 - e;
        a.raise = (0.55 + 0.75 * wheel) * e;
        a.out = 0.15 + 1.05 * e;
        a.elbow = 0.25 + 0.45 * e;
        a.curl = [0.1, 0.1, 0.12, 0.15, 0.2];
        a.spread = 0.9;
    }
    *busy = [true; 2];
}
