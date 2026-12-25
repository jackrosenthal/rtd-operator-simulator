//! Work with both hands: loading bikes and bags, folding strollers, fastening
//! straps, raising the doors of luggage bays, and driving.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{Quat, Vec3};
use rtd_passengers::{ActivityKind as A, BagKind, BikeStorage, LuggageBay, STANDOFF, at_work};
use rtd_render::Transform;

use crate::acts::{Manner, envelope};
use crate::bones::Side;
use crate::carry::{AXLE, BIKE_SIDE, Spot, bottom, reach};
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
    pub fn new(at: Vec3, turn: Quat) -> Self {
        Self {
            at,
            turn,
            scale: Vec3::ONE,
            borne: 0.0,
        }
    }

    pub fn transform(&self) -> Transform {
        Transform {
            position: self.at.as_dvec3(),
            rotation: self.turn,
            scale: self.scale,
        }
    }

    /// From the prop's axes to the person's.
    pub fn point(&self, p: Vec3) -> Vec3 {
        self.at + self.turn * (p * self.scale)
    }

    /// Ahead of the person, from open at 0 to folded at 1.  With a child in the
    /// other arm, `hand` keeps the frame away from the child's feet.
    pub fn stroller(fold: f32, child: bool, hand: Side) -> Self {
        let aside = if child { 0.28 * hand.sign() } else { 0.0 };
        Self {
            scale: folded(fold),
            ..Self::new(Vec3::new(0.16, aside, 0.0) * fold, Quat::IDENTITY)
        }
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
        A::StowBag | A::RetrieveBag | A::PickUpBag | A::SetDownBag => {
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
            let spot = match stage.target {
                Some(at) => bike_stand(p, stage, stage.local(at), s),
                None => bike(p, stage, m, s),
            };
            vec![(prop, spot)]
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
        A::PickUpBag | A::SetDownBag => {
            let bag = |p: &Prop| matches!(p, Prop::Bag { kind, .. } if *kind != BagKind::SkiPoles);
            let Some(i) = left.iter().position(bag) else {
                return Vec::new();
            };
            let prop = left.remove(i);
            let u = stage.progress(1.3);
            let u = if stage.activity == A::PickUpBag {
                u
            } else {
                1.0 - u
            };
            vec![(prop, ground(p, stage, m, prop, u, busy))]
        }
        A::FoldStroller => {
            let Some(i) = left.iter().position(|p| matches!(p, Prop::Stroller { .. })) else {
                return Vec::new();
            };
            let prop = left.remove(i);
            let s = stage.progress(6.0);
            let fold = smoothstep(0.25, 0.65, s);
            // The free hand works the frame.
            let baby = left.iter().any(|p| matches!(p, Prop::Infant(_)));
            let hung = Hung::stroller(fold, baby, m.hand);
            let main = crate::acts::index(m.hand);
            for (k, y) in [(0, 0.13), (1, -0.13)] {
                if !baby || k == main {
                    let at = hung.point(Vec3::new(0.40, y, 1.03));
                    reach(p, k, stage, at, Vec3::Y);
                }
            }
            let low = envelope(s, 0.45, 0.25);
            stoop(p, m, 0.3 * low);
            busy[main] = true;
            busy[1 - main] |= !baby;
            vec![(prop, Spot::Held(hung))]
        }
        _ => Vec::new(),
    }
}

/// Scale of a stroller, from open at 0 to folded at 1.
pub(crate) fn folded(k: f32) -> Vec3 {
    // The frame closes like scissors and keeps its height.
    Vec3::new(lerp(1.0, 0.36, k), lerp(1.0, 0.6, k), 1.0)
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

/// Raises the front wheel, pushes the bike into a stand inside a bus at `goal`,
/// and closes the loop over the wheel.  The rear wheel stays on the floor.
fn bike_stand(p: &mut Plan, stage: &Stage, goal: Vec3, s: f32) -> Spot {
    let raised = smoothstep(0.30, 0.45, s);
    let hop = envelope((s - 0.25) / 0.25, 0.4, 0.3);
    let pitch = (goal.z / AXLE).clamp(0.0, 1.0).asin() * raised + 0.06 * hop;
    // The person walks along, and only the last bit is the bike's.
    let last = smoothstep(0.9, 1.0, BikeStorage::moved(s));
    let mut at = (Vec3::Y * BIKE_SIDE).lerp(goal, last);
    at.z = AXLE * pitch.sin();
    let hung = Hung::new(at, Quat::from_rotation_y(-pitch));

    let (grip, saddle) = (Vec3::new(0.30, 0.27, 1.01), Vec3::new(-0.24, 0.0, 0.98));
    let ball = Vec3::new(0.70, 0.0, 0.80);
    reach(p, 0, stage, hung.point(grip), Vec3::Y);
    let shuts = envelope((s - 0.60) / 0.36, 0.35, 0.35);
    let right = saddle.lerp(ball, shuts) + Vec3::Z * 0.12 * (PI * shuts).sin();
    reach(p, 1, stage, hung.point(right), Vec3::X);
    p.turn -= 0.10;
    p.lean += 0.10 * hop + 0.14 * shuts;
    Spot::Held(hung)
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

fn long(prop: Prop) -> bool {
    matches!(
        prop,
        Prop::Bag {
            kind: BagKind::Skis | BagKind::SkiBag | BagKind::Snowboard | BagKind::BoardBag,
            ..
        }
    )
}

/// A bag on the ground, before somebody who faces along x: a case stands,
/// and skis lie across.
pub(crate) fn lying(prop: Prop) -> Hung {
    let size = prop.size();
    if long(prop) {
        let at = Vec3::new(0.0, size.x * 0.5, 0.5 * size.y.min(size.z));
        Hung::new(at, Quat::from_rotation_x(FRAC_PI_2))
    } else {
        Hung::new(Vec3::Z * bottom(prop), Quat::IDENTITY)
    }
}

/// A bag in a bay, from the middle of the opening's lower edge with x inward.
/// Long bags lie to the right, side by side, and cases to the left.
pub(crate) fn stowed(prop: Prop, nth: usize, mixed: bool) -> Hung {
    let size = prop.size();
    let sill = Vec3::ZERO;
    let k = nth as f32;
    let (mut hung, _) = if long(prop) {
        slide(size, sill, 1.0)
    } else {
        lift(prop, sill, 1.0)
    };
    hung.at += if long(prop) {
        let (row, layer) = ((nth % 4) as f32, (nth / 4) as f32);
        // `slide` works beside the shoulder.
        Vec3::new(0.0, 0.24 - 0.17 * row, 0.13 * layer)
    } else if mixed {
        Vec3::new(size.y * k, 0.34, 0.0)
    } else {
        let deep = (nth / 2) as f32 * size.y;
        Vec3::new(deep, [0.34, -0.34][nth % 2], 0.0)
    };
    hung
}

/// Bends to a bag on the ground, at 0, and straightens with the bag in hand,
/// at 1.
fn ground(
    p: &mut Plan,
    stage: &Stage,
    m: &Manner,
    prop: Prop,
    u: f32,
    busy: &mut [bool; 2],
) -> Spot {
    let size = prop.size();
    let off = 1 - crate::acts::index(m.hand);
    let k = if busy[off] { 1 - off } else { off };
    let s = [1.0, -1.0][k];
    let mut low = lying(prop);
    low.at.x += STANDOFF;
    let soft = low.at.z > 0.2;
    let (high, handle) = if long(prop) {
        let turn = Quat::from_rotation_z(-FRAC_PI_2);
        (Hung::new(Vec3::new(0.30, s * 0.30, 0.08), turn), 0.0)
    } else if soft {
        let at = Vec3::new(0.05, s * 0.30, 0.76 * m.scale);
        (
            Hung::new(at.max(Vec3::new(0.05, -1.0, low.at.z)), low.turn),
            0.0,
        )
    } else {
        let at = Vec3::new(0.14 + size.y * 0.30, s * (0.30 + size.x * 0.12), 0.0);
        (Hung::new(at, low.turn), 0.98f32.max(size.z + 0.28))
    };
    let lift = smoothstep(0.35, 1.0, u);
    let hung = Hung {
        borne: envelope((u - 0.30) / 0.70, 0.2, 0.2),
        ..Hung::new(low.at.lerp(high.at, lift), low.turn.slerp(high.turn, lift))
    };
    // How far down the hands have to go.
    let grasp = low.at.z + handle;
    let deep = ((0.95 - grasp) / 0.62).clamp(0.0, 1.35);
    let bend = envelope(u * 0.62, 0.45, 0.5) * (1.0 - smoothstep(0.55, 1.0, u));
    stoop(p, m, deep * bend.max(0.0));
    p.crouch += 0.20 * (deep - 1.0).max(0.0) * bend;
    let holds = smoothstep(0.0, 0.30, u);
    let idle = |k: usize| Vec3::new(0.14, [0.26, -0.26][k], 0.80 * m.scale);
    if long(prop) {
        // One hand on either side of the bindings.
        let middle = size.x * 0.5;
        for (k, busy) in busy.iter_mut().enumerate() {
            let along = middle + [-0.22, 0.22][k] + lift * 0.10;
            let at = hung.point(Vec3::Z * along);
            reach(p, k, stage, idle(k).lerp(at, holds), hung.turn * Vec3::Z);
            *busy = true;
        }
    } else {
        let at = hung.point(Vec3::Z * handle);
        reach(p, k, stage, idle(k).lerp(at, holds), Vec3::Y);
        busy[k] = true;
    }
    Spot::Held(hung)
}

/// Lifts a bag from the ground, and slides the bag into a bay.  Squats first
/// and then bows, and comes out the other way around, so that the head
/// passes below the raised door and stays outside the bay.
fn bag(p: &mut Plan, stage: &Stage, m: &Manner, prop: Prop, u: f32) -> Spot {
    let size = prop.size();
    let long = long(prop);
    // The lower edge of the bay's opening.
    let sill = stage
        .target
        .map_or(Vec3::new(at_work(1.7 * m.scale), 0.0, 0.22), |t| {
            stage.local(t)
        });
    let (hung, hands) = if long {
        slide(size, sill, u)
    } else {
        lift(prop, sill, u)
    };
    let squat = envelope(u, 0.18, 0.13);
    // The back stays up until a case is over the sill.
    let bow = if long {
        envelope((u - 0.18) / 0.67, 0.22, 0.20)
    } else {
        envelope((u - 0.44) / 0.41, 0.36, 0.33)
    };
    let away = 1.0 - envelope((u - 0.06) / 0.86, 0.14, 0.14);
    for (k, h) in hands.into_iter().enumerate() {
        let side = [0.24, -0.24][k];
        let idle = Vec3::new(0.16, side, 0.92 * m.scale - 0.30 * squat);
        // Arms push, rather than follow the bag in.
        let h = h.with_x(h.x.min(sill.x + 0.12));
        let bar = if long { hung.turn * Vec3::Z } else { Vec3::Y };
        reach(p, k, stage, h.lerp(idle, away), bar);
        if away > 0.5 {
            p.arms[k].grip = 0.0;
        }
    }
    // Tall people squat lower below the same door.
    let door = sill.z + LuggageBay::HEADROOM - 0.17;
    let deep = (0.83 * 1.7 * m.scale - door).clamp(0.28, 0.68);
    p.crouch += deep * squat;
    p.lean += 0.18 * squat + 0.95 * bow;
    p.hunch += 0.20 * bow;
    p.nod += 0.10 * squat + 0.10 * bow;
    p.stagger += 0.16 * squat;
    p.stance += 0.12 * squat;
    p.heels[1] += 0.05 * squat;
    Spot::Held(hung)
}

/// A case, which lies down on one side, or a soft bag: up over the sill, and
/// in.
fn lift(prop: Prop, sill: Vec3, u: f32) -> (Hung, [Vec3; 2]) {
    let (size, base) = (prop.size(), bottom(prop));
    let soft = matches!(
        prop,
        Prop::Bag {
            kind: BagKind::Duffel | BagKind::BootBag,
            ..
        }
    );
    let deep = sill.x + 0.10 + size.y * 0.5;
    let near = sill.x - 0.06 - size.y * 0.5;
    let up = sill.z + 0.06;
    let (at, lay) = track(
        u,
        &[
            [0.0, near, 0.0, 0.0, 0.0],
            [0.30, near, 0.0, 0.0, 0.0],
            [0.46, near, 0.0, up, 1.0],
            [0.62, deep, sill.y, up, 1.0],
            [0.76, deep + 0.20, sill.y, up, 1.0],
            [1.0, deep + 0.20, sill.y, up, 1.0],
        ],
    );
    let (high, low, turn) = if soft {
        // The long side of a soft bag runs ahead.
        (size.z, base, Quat::from_rotation_z(FRAC_PI_2))
    } else {
        (
            lerp(size.z, size.x, lay),
            size.x * 0.5 * lay,
            Quat::from_rotation_x(FRAC_PI_2 * lay),
        )
    };
    let aside = if soft { 0.0 } else { size.z * 0.5 * lay };
    let hung = Hung {
        borne: envelope((u - 0.28) / 0.34, 0.12, 0.2),
        ..Hung::new(at + Vec3::new(0.0, aside, low), turn)
    };
    // One hand leaves the handle as the bag rises, and then both push.
    let rise = smoothstep(0.30, 0.42, u);
    let back = |y: f32, z: f32| Vec3::new(-size.y * 0.5 - 0.03, y, z);
    let hands = [
        Vec3::new(-0.02, 0.06, high + 0.03).lerp(back(0.15, high * 0.45), rise),
        back(-0.15, high * lerp(0.60, 0.45, rise)),
    ];
    (hung, hands.map(|p| at + p))
}

/// Skis or a board, which go in end first beside the shoulder.
fn slide(size: Vec3, sill: Vec3, u: f32) -> (Hung, [Vec3; 2]) {
    let (length, side) = (size.x, -0.30);
    let up = sill.z + 0.06 + 0.5 * size.y.min(size.z);
    let (at, tilt) = track(
        u,
        &[
            [0.0, 0.24, side, 0.0, 0.0],
            [0.20, 0.24, side, 0.0, 0.0],
            [0.36, sill.x - 0.30, side, up * 0.6, 0.75],
            [0.48, sill.x + 0.10, side, up, 1.30],
            [0.76, sill.x + 0.08 + length, side, up, FRAC_PI_2],
            [1.0, sill.x + 0.08 + length, side, up, FRAC_PI_2],
        ],
    );
    // The lower end leads, and the upper end sinks behind the person.
    let turn = Quat::from_rotation_y(-tilt) * Quat::from_rotation_z(-FRAC_PI_2);
    let hung = Hung {
        borne: envelope((u - 0.18) / 0.20, 0.3, 0.3),
        ..Hung::new(at, turn)
    };
    let (sin, cos) = tilt.sin_cos();
    let along = |x: f32, z: f32| {
        let s = ((x - at.x) * -sin + (z - at.z) * cos).clamp(0.03, length - 0.03);
        hung.point(Vec3::new(0.0, 0.0, s))
    };
    let low = lerp(0.85, 0.55, smoothstep(0.1, 0.4, u));
    let hands = [along(0.52, low), along(0.24, low + 0.25 * cos)];
    (hung, hands)
}

pub(crate) fn task(p: &mut Plan, stage: &Stage, m: &Manner, time: f32, busy: &mut [bool; 2]) {
    match stage.task {
        // `acts` gives the hand a cigarette.
        None | Some(Task::Smoke) => {}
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
        Some(Task::Raise(at)) => {
            // A hand on the door's handle, from below the waist to overhead.
            let at = stage.local(at);
            let k = crate::acts::index(m.hand);
            reach(p, k, stage, at, Vec3::Z);
            p.lean += 0.22 * smoothstep(1.35, 0.85, at.z);
            p.nod -= 0.25 * smoothstep(1.4, 1.9, at.z);
            p.stagger += 0.14;
            busy[k] = true;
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
