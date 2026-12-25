//! What people do with the things they have: which hand holds what, and where
//! the rest goes.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{Quat, Vec3};
use rtd_passengers::{ActivityKind as A, BagKind, Mobility};
use rtd_render::Transform;

use crate::acts::{FIST, Manner, PINCH, index, put};
use crate::bones::{Bone, Side, Skeleton, Solved};
use crate::chores::{Hung, chore, folded};
use crate::luggage;
use crate::noise::{bump, lerp, smoothstep};
use crate::plan::Plan;
use crate::props::{Hold, Prop};
use crate::stage::Stage;
use crate::toddler::{HUG, LAP, OnArm};

/// Where a prop is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Spot {
    /// In a hand: 0 is the left.  The number counts what the hand has
    /// already.
    Hand(usize, u8),
    /// Before the face, in both hands.
    Hands,
    Lap(u8),
    /// On the floor at `(x, y)`, in the person's axes.
    Floor(f32, f32),
    /// Leans upright at `(x, y)`, with a hand near the top.
    Stand(usize, f32, f32),
    /// Long gear on end, with a hand around the edge or the handle, or
    /// against what the hand holds.
    Upright(usize, bool),
    /// Rolls behind, pulled by a hand.
    Trail(usize),
    /// Pushed, ridden, or walked beside, at `(x, y)`.
    Roll(f32, f32),
    /// A bike on its wheels, on the right.
    Pushed,
    /// Against the chest.
    Arms,
    /// Worked with both hands.
    Held(Hung),
}

/// From the middle of a bike to each axle.
pub(crate) const AXLE: f32 = 0.52;
/// From the person who pushes a bike to the bike.
pub(crate) const BIKE_SIDE: f32 = -0.46;

/// The walk, for canes and crutches that keep time with the feet.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Step {
    /// The left heel lands at 0, and the right at 0.5.
    pub phase: f32,
    /// 0 stands to 1 walks.
    pub going: f32,
    /// Heights of the rear and the front wheel of a pushed bike, from the
    /// person's position.
    pub wheels: [f32; 2],
}

/// Where a person pushes a bike.
pub(crate) fn pushed([rear, front]: [f32; 2]) -> Hung {
    let pitch = ((front - rear) / (2.0 * AXLE)).clamp(-0.5, 0.5).asin();
    let at = Vec3::new(0.0, BIKE_SIDE, (rear + front) * 0.5);
    Hung::new(at, Quat::from_rotation_y(-pitch))
}

/// Tip of a cane or a crutch, and the hand above, in the person's axes.
/// `side` is the hand's; the tip lands with the other foot.
pub(crate) fn cane(m: &Manner, side: Side, step: Step, crutch: bool) -> (Vec3, Vec3) {
    let s = side.sign();
    let u = if crutch || s < 0.0 {
        step.phase
    } else {
        (step.phase + 0.5).fract()
    };
    // Planted for the first part, and swung ahead for the rest.
    let plant = 0.58;
    let (x, lift) = if u < plant {
        (lerp(0.30, -0.16, u / plant), 0.0)
    } else {
        let t = (u - plant) / (1.0 - plant);
        (
            lerp(-0.16, 0.30, smoothstep(0.0, 1.0, t)),
            0.07 * (t * PI).sin(),
        )
    };
    let wide = if crutch { 0.30 } else { 0.25 };
    let tip = Vec3::new(lerp(0.16, x, step.going), s * wide, lift * step.going);
    let high = if crutch { 0.885 } else { 0.90 } * m.scale;
    let lean = (tip.x - 0.08) * 0.55;
    let hand = Vec3::new(0.08 + lean, s * (wide - 0.02), 0.0);
    let flat = (hand - tip).truncate().length();
    let hand = hand.with_z(tip.z + (high * high - flat * flat).max(0.1).sqrt());
    (tip, hand)
}

/// Sweeps a white cane from side to side, one step ahead.
fn white_cane(m: &Manner, step: Step) -> (Vec3, Vec3) {
    let s = m.hand.sign();
    let sweep = (step.phase * TAU).cos();
    let g = step.going;
    let hand = Vec3::new(lerp(0.16, 0.30, g), s * lerp(0.22, 0.08, g), 1.02 * m.scale);
    let tip = Vec3::new(
        lerp(0.30, 1.02, g),
        lerp(s * 0.18, -0.38 * sweep, g),
        0.025 * g * bump(sweep, 0.0, 0.5),
    );
    (tip, hand)
}

/// Bags that belong on the lap when their owner sits.
fn small(p: Prop) -> bool {
    matches!(
        p,
        Prop::Handbag { .. }
            | Prop::Tote { .. }
            | Prop::Backpack { .. }
            | Prop::PetCarrier { .. }
            | Prop::Flowers
    )
}

/// Decides where everything goes, and moves the arms to hold what is held.
/// `busy` marks hands with other work.
pub(crate) fn carry(
    p: &mut Plan,
    stage: &Stage,
    m: &Manner,
    step: Step,
    held: &[Option<Prop>; 2],
    busy: &mut [bool; 2],
) -> Vec<(Prop, Spot)> {
    let mut out = Vec::new();
    if held[0] == Some(Prop::Book) || held[1] == Some(Prop::Book) {
        out.push((Prop::Book, Spot::Hands));
    } else {
        for (k, h) in held.iter().enumerate() {
            out.extend(h.map(|h| (h, Spot::Hand(k, 0))));
        }
    }
    let main = index(m.hand);
    let off = 1 - main;
    let wheeled = stage.wheeled();
    let sits = p.sit > 0.5 && !wheeled;
    let moves = step.going > 0.2 || stage.speed.abs() > 0.12;
    let mut busy_now = [0, 1].map(|k| busy[k] || held[k].is_some());

    let mut props = stage.props.clone();
    let folded_up = props
        .iter()
        .any(|p| matches!(p, Prop::Stroller { folded: true, .. }));
    if sits || folded_up || matches!(stage.activity, A::SootheChild | A::FoldStroller) {
        take_out(&mut props);
    }
    out.extend(chore(p, stage, m, &mut props, &mut busy_now));
    for (b, now) in busy.iter_mut().zip(busy_now) {
        *b |= now;
    }
    aid(p, stage, m, step, sits, &mut busy_now, &mut out);

    let mut load = [0u8; 2];
    // A child takes the whole lap.
    let child = props.iter().any(|p| matches!(p, Prop::Infant(_)));
    let mut lap = if sits && child { 2u8 } else { 0 };
    let mut floor = 0;
    let mut beside = |sits: bool, wide: f32| {
        let spots: [(f32, f32); 5] = if sits {
            [
                (0.44, -0.02),
                (0.40, 0.20),
                (0.66, 0.05),
                (0.40, -0.24),
                (0.68, -0.2),
            ]
        } else {
            let y = 0.26 + wide * 0.5;
            [(0.05, y), (0.05, -y), (-0.30, y), (-0.30, -y), (0.38, y)]
        };
        let (x, y) = spots[floor % 5];
        floor += 1;
        Spot::Floor(x, y)
    };
    // A backpack comes off to sit.
    let pack = m
        .pack
        .filter(|_| sits)
        .map(|color| Prop::Backpack { color });
    for prop in pack.into_iter().chain(props) {
        let size = prop.size();
        // The off hand first, so that the main hand can pay.
        let free = [off, main]
            .into_iter()
            .find(|&k| !busy_now[k] && load[k] == 0);
        let spot = match prop.hold() {
            Hold::Arms => {
                infant(p, m, off, sits);
                busy_now[off] = true;
                if sits { Spot::Lap(0) } else { Spot::Arms }
            }
            Hold::Heel => {
                let y = if wheeled { 0.52 } else { 0.40 };
                if sits {
                    Spot::Roll(0.62, 0.10)
                } else {
                    if !busy_now[0] && !wheeled {
                        reach(p, 0, stage, Vec3::new(0.02, 0.36, 0.82), Vec3::Y);
                        busy_now[0] = true;
                    }
                    Spot::Roll(0.32, y)
                }
            }
            Hold::Stick => {
                let (_, hand) = white_cane(m, step);
                if sits || busy_now[main] {
                    let y = if sits { 0.06 } else { m.hand.sign() * 0.26 };
                    Spot::Stand(main, if sits { 0.40 } else { 0.16 }, y)
                } else {
                    grip(p, main, stage, hand, Vec3::new(0.35, 0.0, -0.8), PINCH);
                    p.arms[main].flare = 0.1;
                    busy_now[main] = true;
                    Spot::Hand(main, 0)
                }
            }
            Hold::Roll => match prop {
                Prop::Bicycle { .. } if !sits => {
                    // On the right, away from the curb's traffic.
                    let hung = pushed(step.wheels);
                    for (k, at) in [
                        (0, Vec3::new(0.30, 0.27, 1.01)),
                        (1, Vec3::new(-0.24, 0.0, 0.98)),
                    ] {
                        if !busy_now[k] {
                            let bar = if k == 0 { Vec3::Y } else { Vec3::X };
                            reach(p, k, stage, hung.point(at), bar);
                            busy_now[k] = true;
                        }
                    }
                    p.turn -= 0.10;
                    Spot::Pushed
                }
                Prop::Stroller { folded: true, .. } if !sits => {
                    let hung = Hung::stroller(1.0, child, m.hand);
                    if !busy_now[main] {
                        let y = 0.13 * m.hand.sign();
                        reach(
                            p,
                            main,
                            stage,
                            hung.point(Vec3::new(0.40, y, 1.03)),
                            Vec3::Y,
                        );
                        busy_now[main] = true;
                    }
                    Spot::Held(hung)
                }
                Prop::Stroller { .. } if !sits => {
                    for (k, busy) in busy_now.iter_mut().enumerate() {
                        if !*busy {
                            let y = if k == 0 { 0.13 } else { -0.13 };
                            reach(p, k, stage, Vec3::new(0.40, y, 1.03), Vec3::Y);
                            *busy = true;
                        }
                    }
                    Spot::Roll(0.0, 0.0)
                }
                Prop::FoldingCart if !sits => {
                    if let Some(k) = free {
                        let y = [1.0, -1.0][k] * 0.30;
                        reach(p, k, stage, Vec3::new(-0.12, y, 0.80), Vec3::Y);
                        busy_now[k] = true;
                        Spot::Trail(k)
                    } else {
                        Spot::Roll(0.15, 0.52)
                    }
                }
                Prop::Stroller { .. } => Spot::Held(Hung {
                    at: Vec3::new(-0.35, 0.50, 0.0),
                    turn: Quat::IDENTITY,
                    scale: folded(1.0),
                    borne: 0.0,
                }),
                Prop::Bicycle { .. } => Spot::Roll(0.45, 0.62),
                _ => Spot::Roll(0.75, 0.0),
            },
            Hold::Stand => {
                let grasp = match prop {
                    Prop::Bag { kind, .. } => luggage::grasp(kind, size),
                    _ => None,
                };
                // Poles take the other hand while there is time to wait, and
                // otherwise share the hand on the skis.
                let idle = matches!(
                    stage.activity,
                    A::Stand | A::LookForVehicle | A::WaitAtBay | A::ShiverOrStamp
                );
                let shared = (grasp.is_some() && !(idle && free.is_some()))
                    .then(|| {
                        out.iter().find_map(|o| match o {
                            (Prop::Bag { .. }, Spot::Upright(k, _)) => Some(*k),
                            _ => None,
                        })
                    })
                    .flatten();
                match shared.or(free) {
                    Some(k) => {
                        let s = [1.0, -1.0][k];
                        let nth = f32::from(load[k]);
                        load[k] += 1;
                        if let Some((up, _)) = grasp {
                            if shared.is_none() {
                                let lift = if moves { 0.08 } else { 0.0 };
                                let at = if sits {
                                    Vec3::new(0.40, s * 0.16, up.min(1.02))
                                } else {
                                    Vec3::new(0.31, s * 0.30, up.min(1.20 * m.scale) + lift)
                                };
                                reach(p, k, stage, at, Vec3::Z);
                                busy_now[k] = true;
                            }
                            Spot::Upright(k, nth > 0.0)
                        } else if sits {
                            let y = s * 0.0;
                            reach(
                                p,
                                k,
                                stage,
                                Vec3::new(0.46, y + s * 0.10, size.z + 0.01),
                                Vec3::Y,
                            );
                            p.arms[k].curl = [0.2, 0.3, 0.35, 0.4, 0.45];
                            p.arms[k].grip *= 0.9;
                            Spot::Floor(0.50, y)
                        } else if moves {
                            reach(p, k, stage, trail_hand(m, s), Vec3::Y);
                            busy_now[k] = true;
                            Spot::Trail(k)
                        } else {
                            let y = s * (0.30 + size.x * 0.12);
                            let pull = 0.98f32.max(size.z + 0.28);
                            reach(p, k, stage, Vec3::new(0.14, y, pull), Vec3::Y);
                            busy_now[k] = true;
                            Spot::Stand(k, 0.14 + size.y * 0.30, y)
                        }
                    }
                    None if grasp.is_some() => {
                        let nth = out.len() as f32;
                        Spot::Stand(off, if sits { 0.44 } else { 0.16 }, 0.34 + 0.07 * nth)
                    }
                    None => beside(sits, size.x),
                }
            }
            Hold::Hand | Hold::Hang => {
                let cup = matches!(prop, Prop::Cup | Prop::Snack);
                let up = matches!(
                    prop,
                    Prop::Umbrella { open: true, .. } | Prop::Flag { .. } | Prop::Flowers
                );
                if sits && small(prop) && lap < 2
                    || wheeled && lap < 2 && !up && !cup && size.z < 0.5
                {
                    lap += 1;
                    let side = if lap == 1 { off } else { main };
                    if !busy_now[side] && !wheeled {
                        embrace(p, side, size);
                    }
                    Spot::Lap(lap - 1)
                } else if sits && !cup && !up {
                    beside(true, size.x)
                } else if let Some(k) = free.or_else(|| {
                    // Two bags in each hand, and no more.
                    (!sits && !cup && !up)
                        .then(|| [off, main].into_iter().find(|&k| load[k] == 1 && !busy[k]))
                        .flatten()
                }) {
                    let nth = load[k];
                    load[k] += 1;
                    if nth == 0 {
                        take(p, k, prop, size, m);
                    }
                    if cup || up {
                        busy_now[k] = true;
                    }
                    Spot::Hand(k, nth)
                } else if cup || up {
                    continue;
                } else {
                    beside(false, size.x)
                }
            }
        };
        out.push((prop, spot));
    }
    for k in 0..2 {
        busy[k] |= busy_now[k] || load[k] > 0;
    }
    out
}

fn trail_hand(m: &Manner, s: f32) -> Vec3 {
    Vec3::new(-0.16, s * 0.27, 0.80 * m.scale)
}

/// The chair, scooter, walker, cane, or crutches.
fn aid(
    p: &mut Plan,
    stage: &Stage,
    m: &Manner,
    step: Step,
    sits: bool,
    busy: &mut [bool; 2],
    out: &mut Vec<(Prop, Spot)>,
) {
    let seed = (m.habit * 1000.0) as u64;
    let Some(prop) = Prop::aid(stage.mobility, seed) else {
        return;
    };
    match stage.mobility {
        Mobility::Walker if sits => out.push((prop, Spot::Roll(0.36, 0.0))),
        Mobility::Cane | Mobility::Crutches => {
            let crutch = stage.mobility == Mobility::Crutches;
            let sides: &[Side] = if crutch { &Side::BOTH } else { &[m.hand] };
            for &side in sides {
                let k = index(side);
                if sits || busy[k] {
                    let y = if sits {
                        side.sign() * 0.03
                    } else {
                        side.sign() * 0.28
                    };
                    out.push((prop, Spot::Stand(k, if sits { 0.38 } else { 0.14 }, y)));
                    if sits && !crutch && !busy[k] {
                        let at = Vec3::new(0.36, y, 0.90 * m.scale);
                        reach(p, k, stage, at, Vec3::X);
                        busy[k] = true;
                    }
                    continue;
                }
                let (_, hand) = cane(m, side, step, crutch);
                let bar = if crutch {
                    Vec3::X
                } else {
                    Vec3::new(1.0, 0.0, 0.1)
                };
                reach(p, k, stage, hand, bar);
                // The hand must keep time with the tip.
                busy[k] = true;
                out.push((prop, Spot::Hand(k, 0)));
            }
            p.lean += if crutch { 0.10 } else { 0.03 };
        }
        _ => out.push((prop, Spot::Roll(0.0, 0.0))),
    }
}

fn grip(p: &mut Plan, k: usize, stage: &Stage, at: Vec3, fingers: Vec3, curl: [f32; 5]) {
    let turn = Quat::from_rotation_z(stage.facing);
    let a = &mut p.arms[k];
    a.rest = 0.0;
    a.hold = 0.0;
    a.grip = 1.0;
    a.at = (stage.position + turn * at).to_array();
    // Across the fingers.
    a.bar = (turn * fingers.cross(Vec3::Y).normalize()).to_array();
    a.curl = curl;
}

/// Closes a hand around a bar at a point in the person's axes.
pub(crate) fn reach(p: &mut Plan, k: usize, stage: &Stage, at: Vec3, bar: Vec3) {
    let turn = Quat::from_rotation_z(stage.facing);
    let a = &mut p.arms[k];
    a.rest = 0.0;
    a.hold = 0.0;
    a.grip = 1.0;
    a.at = (stage.position + turn * at).to_array();
    a.bar = (turn * bar).to_array();
    a.curl = FIST;
}

/// Lets a bag hang, or lifts a cup, an umbrella, or a flag.
fn take(p: &mut Plan, k: usize, prop: Prop, size: Vec3, m: &Manner) {
    let side = Side::BOTH[k];
    let a = &mut p.arms[k];
    a.rest = 0.0;
    a.curl = FIST;
    let level = |a: &mut crate::plan::Arm, at: [f32; 3]| {
        put(a, side, at, [0.60, 0.80, 0.0], [-0.80, 0.60, 0.0]);
    };
    match prop {
        Prop::Cup | Prop::Snack => {
            level(a, [0.52, 0.16, -0.46]);
            a.curl = [0.45, 0.52, 0.52, 0.52, 0.52];
        }
        Prop::Umbrella { open: true, .. } => level(a, [0.42, 0.10, -0.22]),
        Prop::Flag { .. } | Prop::Flowers => level(a, [0.46, 0.12, -0.40]),
        _ => {
            a.hold = 0.0;
            a.grip = 0.0;
            a.free = 0.0;
            a.raise = 0.02;
            a.out = 0.10 + m.girth + size.y * 0.32;
            a.elbow = 0.10;
            a.pronate = 0.10;
        }
    }
}

/// An arm over a bag on the lap.
fn embrace(p: &mut Plan, k: usize, size: Vec3) {
    let a = &mut p.arms[k];
    a.rest = 0.0;
    put(
        a,
        Side::BOTH[k],
        [0.62, 0.34, -0.62 + size.z * 0.35],
        [0.25, 0.95, -0.1],
        [-0.8, 0.2, -0.5],
    );
    a.curl = [0.25, 0.3, 0.32, 0.35, 0.38];
    a.flare = 0.3;
}

/// Moves a child from the stroller into the arms, which hold the child before
/// anything else.
fn take_out(props: &mut Vec<Prop>) {
    for i in 0..props.len() {
        if let Prop::Stroller { child, .. } = &mut props[i]
            && let Some(child) = child.take()
        {
            props.insert(0, Prop::Infant(child));
            return;
        }
    }
}

/// A child on arm `k`, or on the lap.
fn infant(p: &mut Plan, m: &Manner, k: usize, sits: bool) {
    // Around bellies and thick coats, in lengths of the arm.
    let out = ((m.bust.x + 0.6 * m.girth - 0.17) / (0.56 * m.scale)).max(0.0);
    let held = OnArm::new(m, Side::BOTH[k]).hands();
    for (n, j) in [k, 1 - k].into_iter().enumerate() {
        let a = &mut p.arms[j];
        if j != k && (a.hold > 0.5 || a.grip > 0.5) {
            continue;
        }
        a.rest = 0.0;
        let side = Side::BOTH[j];
        if sits {
            let [[x, y, z], fingers, palm] = HUG;
            put(a, side, [x + out, y, z], fingers, palm);
            a.flare = 0.35;
        } else {
            let inward = Vec3::new(1.0, -side.sign(), 1.0);
            let shoulder = m.shoulder * Vec3::new(1.0, side.sign(), 1.0);
            let [fist, fingers, palm] = held[n];
            let reach = (fist - shoulder) / m.arm;
            let [reach, fingers, palm] = [reach, fingers, palm].map(|v| (v * inward).to_array());
            put(a, side, reach, fingers, palm);
            a.flare = [0.05, 0.25][n];
        }
        a.curl = [0.25, 0.3, 0.32, 0.35, 0.38];
    }
    if !sits {
        p.lean -= 0.05;
    }
}

/// Where each prop is drawn, relative to the person.
pub(crate) fn place(
    prop: Prop,
    spot: Spot,
    s: &Solved,
    sk: &Skeleton,
    m: &Manner,
    step: Step,
    floor: f32,
) -> Transform {
    let palm = |k: usize| {
        let side = Side::BOTH[k];
        s.point(side.of(Bone::HandL), sk.grip(side))
    };
    let size = prop.size();
    let ground = |x: f32, y: f32| Vec3::new(x, y, floor);
    let mut scale = 1.0;
    let (at, turn) = match spot {
        Spot::Hand(k, nth) => {
            let side = Side::BOTH[k];
            let sign = side.sign();
            match prop.hold() {
                Hold::Stick => {
                    let tip = match prop {
                        Prop::WhiteCane => white_cane(m, step).0,
                        _ => cane(m, side, step, prop == Prop::Crutch).0,
                    } + Vec3::Z * floor;
                    scale = if prop == Prop::WhiteCane {
                        1.0
                    } else {
                        m.scale
                    };
                    let away = palm(k) - tip;
                    (
                        palm(k),
                        Quat::from_rotation_arc(Vec3::Z, away.normalize_or(Vec3::Z)),
                    )
                }
                Hold::Hand => {
                    let q = s.turn(side.of(Bone::HandL));
                    let flip = if sign < 0.0 { PI } else { 0.0 };
                    // On the inside of the curled fingers.
                    let at = s.point(
                        side.of(Bone::HandL),
                        sk.grip(side) + Vec3::Y * -sign * 0.006,
                    );
                    (at, q * Quat::from_rotation_z(flip))
                }
                _ => {
                    let furled = matches!(prop, Prop::Umbrella { open: false, .. });
                    let up = matches!(prop, Prop::Cup | Prop::Snack);
                    let chest = s.turn(Bone::Chest);
                    let ahead = chest * Vec3::X;
                    let yaw = Quat::from_rotation_z(ahead.y.atan2(ahead.x));
                    let q = if furled {
                        yaw * Quat::from_rotation_x(PI) * Quat::from_rotation_y(0.12)
                    } else {
                        yaw
                    };
                    let shift =
                        yaw * Vec3::new(0.0, sign * 0.055 * f32::from(nth), -0.01 * f32::from(nth));
                    let hand = s.turn(side.of(Bone::HandL));
                    let out = if up {
                        hand * (Vec3::Y * -sign * 0.012)
                    } else {
                        Vec3::ZERO
                    };
                    (
                        palm(k) + shift + out,
                        q * Quat::from_rotation_z(0.25 * f32::from(nth)),
                    )
                }
            }
        }
        Spot::Hands => {
            let center = (palm(0) + palm(1)) * 0.5;
            let eyes = (s.joint(Bone::EyeL) + s.joint(Bone::EyeR)) * 0.5;
            let y = -(eyes - center).normalize_or(Vec3::NEG_X);
            let x = y.cross(Vec3::Z).normalize_or(Vec3::X);
            let z = x.cross(y);
            let q = Quat::from_mat3(&glam::Mat3::from_cols(x, y, z));
            (center + z * 0.035 + y * 0.01, q)
        }
        Spot::Lap(_) if matches!(prop, Prop::Infant(_)) => {
            let (along, up) = LAP;
            let hips = s.joint(Bone::ThighL).lerp(s.joint(Bone::ThighR), 0.5);
            let knees = s.joint(Bone::CalfL).lerp(s.joint(Bone::CalfR), 0.5);
            let lap = hips.lerp(knees, along) + Vec3::Z * (sk.seat * 0.55 + up);
            (lap + Vec3::X * 0.3 * m.girth, Quat::IDENTITY)
        }
        Spot::Lap(nth) => {
            let hips = s.joint(Bone::ThighL).lerp(s.joint(Bone::ThighR), 0.5);
            let knees = s.joint(Bone::CalfL).lerp(s.joint(Bone::CalfR), 0.5);
            let deep = size.y.min(size.x) * 0.5;
            let top =
                hips.lerp(knees, 0.42 + 0.30 * f32::from(nth)) + Vec3::Z * (sk.seat * 0.55 + 0.045);
            // Props hang below their handles, so raise the bottom to the lap.
            // Straps toward the owner.
            let yaw = if matches!(prop, Prop::Backpack { .. }) {
                PI
            } else {
                PI / 2.0
            };
            (
                top + Vec3::new(deep * 0.4, 0.0, bottom(prop)),
                Quat::from_rotation_z(yaw),
            )
        }
        Spot::Floor(x, y) => {
            let lying = matches!(prop, Prop::GuitarCase);
            let q = if lying {
                Quat::from_rotation_z(0.1)
            } else {
                Quat::from_rotation_z(0.25 * (x * 37.0 + y * 11.0).sin())
            };
            (ground(x, y) + Vec3::Z * bottom(prop), q)
        }
        Spot::Stand(_, x, y) => {
            let foot = ground(x, y);
            match prop {
                Prop::Bag {
                    kind: BagKind::CarryOn | BagKind::Checked,
                    ..
                } => (foot, Quat::IDENTITY),
                Prop::Bag { .. } => (foot, Quat::from_rotation_y(-0.05)),
                _ => {
                    scale = if prop == Prop::WhiteCane {
                        1.0
                    } else {
                        m.scale
                    };
                    let long = stick(prop) * scale;
                    let q = Quat::from_rotation_y(-0.05);
                    (foot + q * Vec3::Z * long, q)
                }
            }
        }
        Spot::Upright(k, beside) => {
            let hand = palm(k);
            let side = Side::BOTH[k].sign();
            let (kind, (up, out)) = match prop {
                Prop::Bag { kind, .. } => (kind, luggage::grasp(kind, size).unwrap_or((1.0, 0.0))),
                _ => (BagKind::Skis, (1.0, 0.0)),
            };
            // Handles are at +x, and bindings face ahead.
            let handle = matches!(kind, BagKind::SkiBag | BagKind::BoardBag);
            let edge = if handle { 1.0 } else { -side };
            // Toward the middle of the body, and out of the way of a stride.
            let yaw = side * edge * FRAC_PI_2 - side * lerp(0.70, 1.0, step.going);
            let q = Quat::from_rotation_y(-0.05) * Quat::from_rotation_z(yaw);
            let mut at = hand - q * Vec3::new(edge * out, 0.0, up);
            if beside {
                at += Vec3::new(0.055, -side * 0.02, 0.0);
            }
            (at.with_z(at.z.max(floor)), q)
        }
        Spot::Trail(k) => {
            let hand = palm(k);
            let handle = match prop {
                Prop::FoldingCart => Vec3::new(-0.37, 0.0, 0.985),
                _ => Vec3::new(-size.y * 0.30, 0.0, 0.98f32.max(size.z + 0.28)),
            };
            // Tip until the wheels touch the floor.
            let up = ((hand.z - floor) / handle.z).clamp(0.2, 1.0);
            let q = Quat::from_rotation_y(up.acos());
            (hand - q * handle, q)
        }
        Spot::Roll(x, y) => {
            if prop == Prop::Walker {
                scale = m.scale.clamp(0.9, 1.1);
            }
            (ground(x, y), Quat::IDENTITY)
        }
        Spot::Pushed => return pushed(step.wheels).transform(),
        Spot::Held(h) => {
            return Transform {
                position: (h.at + Vec3::Z * floor).as_dvec3(),
                rotation: h.turn,
                scale: h.scale,
            };
        }
        Spot::Arms => {
            let h = OnArm::new(m, m.hand.other());
            (s.point(Bone::Chest, h.seat), s.turn(Bone::Chest) * h.turn)
        }
    };
    Transform {
        position: at.as_dvec3(),
        rotation: turn,
        scale: Vec3::splat(scale),
    }
}

/// From the grip to the tip.
fn stick(p: Prop) -> f32 {
    match p {
        Prop::WhiteCane => 1.235,
        Prop::Crutch => 0.885,
        _ => 0.90,
    }
}

/// From the origin down to the lowest point, for props which hang.
pub(crate) fn bottom(p: Prop) -> f32 {
    let h = p.size().z;
    match p {
        Prop::Handbag { .. } => 0.36,
        Prop::Tote { .. } => 0.65,
        Prop::Groceries => 0.45,
        Prop::ToolBag => 0.34,
        Prop::Backpack { .. } => 0.495,
        Prop::Bedroll => 0.32,
        Prop::Sack { .. } => 0.69,
        Prop::PetCarrier { .. } => 0.345,
        Prop::GuitarCase => 0.40,
        Prop::Skateboard => 0.19,
        Prop::Flowers => 0.12,
        Prop::Umbrella { .. } => 0.02,
        Prop::Bag {
            kind: BagKind::Duffel,
            ..
        } => h + 0.10,
        Prop::Bag {
            kind: BagKind::BootBag,
            ..
        } => h + 0.08,
        _ => 0.0,
    }
}
