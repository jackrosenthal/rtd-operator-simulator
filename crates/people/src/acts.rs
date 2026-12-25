//! What each activity asks of the body.

use std::f32::consts::{PI, TAU};

use glam::{Quat, Vec3};
use rtd_passengers::{
    ActivityKind as A, Expression, FareMedia, GRABS, Gaze, Gesture, Mobility, Posture, TAKES,
};

use crate::bones::Side;
use crate::carry::{Spot, Step, carry};
use crate::chores::{slip, task, works};
use crate::clips::Group;
use crate::noise::{bump, lerp, noise, smoothstep};
use crate::plan::{Arm, Plan};
use crate::props::Prop;
use crate::stage::{Grip, Stage, Task};

/// How a person moves, whatever they do.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Manner {
    /// 0 spry to 1 frail.
    pub frail: f32,
    /// The hand that taps, points, and holds the phone.
    pub hand: Side,
    pub stance: f32,
    pub toe_out: f32,
    /// Trouser legs, bellies, and coats keep arms off the body, in radians.
    pub girth: f32,
    /// From the chest's joint to the front of the shoulders, over the
    /// clothes.
    pub bust: Vec3,
    /// How far the clothes over the belly reach beyond `bust`.
    pub belly: f32,
    /// The left one, from the chest's joint.
    pub shoulder: Vec3,
    /// From the shoulder to the wrist, in meters.
    pub arm: f32,
    pub warmth: f32,
    /// 0 to 1, fixed for the person, for choosing among habits.
    pub habit: f32,
    /// Hip to knee, in meters.
    pub thigh: f32,
    /// Standing height, relative to 1.7 m.
    pub scale: f32,
    /// Recordings move the body where the plan leaves room.
    pub recorded: bool,
    /// Color of the backpack, for those who have one.
    pub pack: Option<[u8; 3]>,
}

/// Hips relative to the center of the seat, in meters.
pub(crate) const SEATED: f32 = -0.08;
/// The seat back's face at the height of the cushion, a little compressed.
pub(crate) const SEAT_BACK: f32 = -0.18;
/// How far the seat back leans to the rear per meter up.
pub(crate) const SEAT_RAKE: f32 = 0.20;

#[derive(Clone, Debug)]
pub(crate) struct Act {
    pub plan: Plan,
    /// Stiffness of the move toward the plan, in 1/s.
    pub rate: f32,
    /// Recordings to play below the plan.
    pub still: Group,
    pub upper: Option<Group>,
    pub held: [Option<Prop>; 2],
    /// Eyes shut, from 0 to 1.
    pub shut: f32,
    /// Direction for the eyes in the person's axes, or a point.
    pub gaze: Look,
    pub speaking: bool,
    /// Arms keep out of the walk's swing.
    pub busy: [bool; 2],
    /// Where everything the person has goes.
    pub props: Vec<(Prop, Spot)>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Look {
    Direction(Vec3),
    Point(Vec3),
}

fn arm(m: &Manner) -> Arm {
    Arm {
        free: 1.0,
        raise: 0.03,
        out: 0.09 + m.girth,
        spin: 0.25,
        elbow: 0.24 + 0.2 * m.frail,
        pronate: 0.30,
        wrist: 0.06,
        hold: 0.0,
        reach: [0.3, 0.0, -0.6],
        fingers: [0.0, 0.0, -1.0],
        thumb: [1.0, 0.0, 0.0],
        rest: 0.0,
        lap: 0.0,
        grip: 0.0,
        at: [0.0; 3],
        bar: [0.0, 0.0, 1.0],
        flare: 0.25,
        curl: [0.25, 0.30, 0.38, 0.45, 0.50],
        spread: 0.2,
    }
}

pub(crate) const FIST: [f32; 5] = [1.0, 0.95, 0.95, 0.95, 0.95];
const FLAT: [f32; 5] = [0.1, 0.05, 0.05, 0.07, 0.1];
pub(crate) const PINCH: [f32; 5] = [0.42, 0.52, 0.62, 0.75, 0.85];
const PHONE: [f32; 5] = [0.35, 0.42, 0.48, 0.52, 0.60];

/// Puts the hand at `reach`, with y pointing inward, across the body.
/// `palm` is where the palm faces.
pub(crate) fn put(a: &mut Arm, side: Side, reach: [f32; 3], fingers: [f32; 3], palm: [f32; 3]) {
    let inward = -side.sign();
    let f = Vec3::from(fingers).normalize();
    let n = Vec3::from(palm);
    let n = (n - f * n.dot(f)).normalize();
    let flip = |v: Vec3| [v.x, v.y * inward, v.z];
    a.hold = 1.0;
    a.reach = flip(Vec3::from(reach));
    a.fingers = flip(f);
    a.thumb = flip(f.cross(n));
}

pub(crate) fn index(side: Side) -> usize {
    match side {
        Side::Left => 0,
        Side::Right => 1,
    }
}

fn grab(a: &mut Arm, g: &Grip) {
    a.hold = 0.0;
    a.rest = 0.0;
    a.grip = 1.0;
    a.at = g.at.to_array();
    a.bar = g.bar.normalize_or(Vec3::Z).to_array();
    a.curl = FIST;
}

/// Rises over the first `a` of the time, and falls over the last `b`.
pub(crate) fn envelope(p: f32, a: f32, b: f32) -> f32 {
    smoothstep(0.0, a, p) * (1.0 - smoothstep(1.0 - b, 1.0, p))
}

fn hash(x: f32) -> f32 {
    ((x * 12.9898).sin() * 43_758.547).fract().abs()
}

pub(crate) fn act(stage: &Stage, m: &Manner, step: Step, time: f32) -> Act {
    let main = index(m.hand);
    let off = 1 - main;
    let (main_side, off_side) = (m.hand, m.hand.other());
    let mut act = Act {
        plan: Plan {
            sit: 0.0,
            ahead: 0.0,
            crouch: 0.008 + 0.03 * m.frail,
            lean: 0.02 + 0.10 * m.frail,
            side: 0.0,
            twist: 0.0,
            hunch: 0.04 + 0.35 * m.frail,
            bend: 0.0,
            turn: 0.0,
            nod: -0.02 - 0.22 * m.frail,
            look: 0.0,
            tilt: 0.0,
            shrug: 0.0,
            shift: [0.0; 2],
            stance: m.stance,
            stagger: 0.03,
            splay: 0.12,
            heels: [0.0; 2],
            kick: [0.0; 2],
            lie: 0.0,
            arms: [arm(m); 2],
        },
        rate: 7.0 - 2.5 * m.frail,
        still: Group::Calm,
        upper: None,
        held: [None; 2],
        shut: 0.0,
        gaze: Look::Direction(Vec3::X),
        speaking: stage.speaking,
        busy: [false; 2],
        props: Vec::new(),
    };
    let p = &mut act.plan;
    let kind = stage.activity;
    let t = stage.elapsed;

    // Shifting weight, which nobody waiting avoids.
    let slow = noise(Vec3::new(time * 0.11, m.habit * 90.0, 0.0), 0);
    let slower = noise(Vec3::new(time * 0.05, m.habit * 90.0, 7.0), 0);
    let moving = matches!(kind, A::Walk | A::Run | A::StepUp | A::StepOff | A::Pace)
        || stage.speed.abs() > 0.12;
    if !moving {
        // Recordings shift their weight already.
        let much = if m.recorded { 0.25 } else { 1.0 };
        let lazy = (slow * 1.6).clamp(-1.0, 1.0) * much;
        let slower = slower * much;
        p.shift[1] = 0.035 * lazy;
        p.side = -0.035 * lazy;
        p.bend = 0.05 * lazy;
        p.twist = 0.10 * slower;
        p.turn = -0.05 * slower;
        p.stagger = 0.05 * (m.habit - 0.5) + 0.03 * slower;
    }

    // Seated, unless the activity is done on foot.
    let on_foot = moving
        || matches!(
            kind,
            A::Stand
                | A::StandFree
                | A::HoldOn
                | A::GiveUpSeat
                | A::WaitAtDoor
                | A::Fall
                | A::OnFloor
                | A::GetUp
                | A::Stumble
        );
    // `SitOnBench` needs a seat from the stage, and otherwise stands.
    let seated = matches!(kind, A::Sit | A::SitDown | A::StandUp);
    let sits = stage.wheeled() || seated || (stage.seat.is_some() && !on_foot);
    if sits {
        p.sit = if stage.wheeled() {
            1.0
        } else {
            match kind {
                A::SitDown => smoothstep(0.08, 0.95, stage.progress(1.6)),
                A::StandUp => 1.0 - smoothstep(0.15, 0.95, stage.progress(1.5)),
                _ => 1.0,
            }
        };
        if matches!(kind, A::SitDown | A::StandUp) {
            act.rate = 16.0;
            if m.recorded {
                act.still = match kind {
                    A::SitDown => Group::SitDown,
                    _ => Group::StandUp,
                };
            } else {
                p.lean += 0.62 * (p.sit * PI).sin();
            }
        } else {
            if m.recorded {
                act.still = Group::Sit;
                p.lean = -0.07;
                p.hunch = 0.05 + 0.3 * m.frail;
            } else {
                p.lean = -0.16;
                p.hunch = 0.20 + 0.3 * m.frail;
            }
            p.nod = 0.02;
        }
        p.splay = lerp(0.06, 0.26, m.habit);
        // Ankles below the knees, or a little behind them.
        p.ahead = p.sit.max(0.6) * (m.thigh * lerp(0.92, 1.12, (m.habit * 3.0).fract()) + SEATED);
        p.stagger = 0.10 * (m.habit * 7.0).sin();
        for a in &mut p.arms {
            if !m.recorded {
                a.rest = smoothstep(0.7, 1.0, p.sit);
            }
            a.lap = lerp(0.1, 0.9, (m.habit * 5.0).fract());
            a.curl = [0.25, 0.30, 0.34, 0.38, 0.42];
        }
    }

    match stage.cues.posture {
        Posture::Relaxed => {}
        Posture::Upright => {
            p.hunch -= 0.08;
            p.lean *= 0.5;
        }
        Posture::Tense => {
            p.shrug += 0.09;
            p.hunch += 0.03;
            for a in &mut p.arms {
                a.curl = [0.5, 0.65, 0.7, 0.75, 0.8];
                a.elbow += 0.15;
            }
        }
        Posture::Slumped => {
            p.hunch += 0.24;
            p.nod += 0.14;
            p.shrug -= 0.04;
        }
        Posture::Huddled => {
            p.hunch += 0.16;
            p.shrug += 0.17;
            p.nod += 0.08;
            p.stance *= 0.75;
        }
        Posture::Leaning => {}
    }

    // Habits of idle hands.
    let idle = matches!(
        kind,
        A::Stand
            | A::LookForVehicle
            | A::WaitForRamp
            | A::StandFree
            | A::WaitAtDoor
            | A::LeanOnShelter
            | A::SitOnBench
            | A::GiveUpSeat
    ) && !moving
        && p.sit < 0.5;
    if idle {
        // A new habit every 20 seconds or so.
        let pick = hash((time / 19.0 + m.habit * 13.0).floor() + m.habit * 31.0);
        let cold = 0.25 + 0.35 * m.warmth;
        if m.recorded && pick > 0.45 * m.warmth {
            // Recordings have habits.
        } else if pick < cold {
            for (k, side) in Side::BOTH.into_iter().enumerate() {
                pocket(&mut p.arms[k], side, m);
            }
        } else if pick < cold + 0.14 {
            pocket(&mut p.arms[off], off_side, m);
        } else if pick < cold + 0.24 {
            cross(p, main_side, m);
        } else if pick < cold + 0.36 {
            clasp(p, main_side, m);
        }
    }

    let phone_hand = |p: &mut Plan, sway: f32| {
        let a = &mut p.arms[main];
        if m.recorded {
            return;
        }
        let near = lerp(-0.30, -0.14, m.habit);
        put(
            a,
            main_side,
            [0.62 + sway, 0.30, near],
            [0.38, 0.55, 0.74],
            [-0.85, 0.05, 0.5],
        );
        a.rest = 0.0;
        a.flare = 0.15;
        a.curl = PHONE;
        // The thumb scrolls.
        let flick = (noise(Vec3::new(time * 1.7, 0.0, m.habit * 40.0), 0) * 3.0).max(0.0);
        a.curl[0] = 0.32 + 0.25 * flick.min(1.0) * (0.5 + 0.5 * (time * 9.0).sin());
        p.nod += 0.36;
        p.hunch += 0.10;
    };

    match kind {
        A::Stand
        | A::StandFree
        | A::Sit
        | A::SitDown
        | A::StandUp
        | A::SitOnBench
        | A::Walk
        | A::Roll
        | A::WaitForRamp
        | A::TravelRamp { .. }
        | A::RideUnsecured
        | A::RideSecured { .. }
        | A::PositionChair
        | A::Pace
        | A::StepUp
        | A::StepOff
        | A::WaitAtBay => {}
        A::Securement { .. } => {
            for a in &mut p.arms {
                a.lap = 0.2;
            }
        }
        A::LookForVehicle => {
            p.lean += 0.06;
            p.stagger += 0.08;
            p.shift[0] += 0.03;
        }
        A::LeanOnShelter => {
            // The stage does not tell where the walls are, so the weight stays
            // on the feet.
            p.hunch += 0.05;
            p.stagger += 0.06;
        }
        A::SignalVehicle => {
            let e = smoothstep(0.0, 0.5, t);
            let wave = 0.12 * (time * 5.5).sin() * bump(t, 1.4, 1.0);
            let a = &mut p.arms[main];
            a.free = 0.0;
            a.raise = 1.42 * e;
            a.out = 0.30 + wave;
            a.elbow = 0.18 + 0.12 * (1.0 - e);
            a.pronate = 1.35;
            a.wrist = -0.12;
            a.curl = FLAT;
            p.shift[0] += 0.02;
            act.busy[main] = true;
        }
        A::WaveOff => {
            let e = envelope(stage.progress(2.0), 0.25, 0.3);
            let a = &mut p.arms[main];
            put(
                a,
                main_side,
                [0.62, 0.05, -0.18],
                [0.35, 0.15, 0.95],
                [1.0, 0.0, -0.3],
            );
            a.hold = e;
            a.reach[1] += 0.16 * (t * 8.5).sin() * e;
            a.curl = FLAT;
            p.look += 0.28 * (t * 7.0).sin() * e;
            p.shift[0] = -0.05 * e;
        }
        A::ShiverOrStamp => {
            cross(p, main_side, m);
            p.shrug += 0.22;
            p.hunch += 0.14;
            p.nod += 0.10;
            p.stance *= 0.7;
            let beat = (time * 2.2 + m.habit * 3.0).sin();
            let on = smoothstep(-0.1, 0.3, slow);
            p.heels = [beat.max(0.0) * 0.05 * on, (-beat).max(0.0) * 0.05 * on];
            p.side += 0.02 * beat * on;
            p.turn += 0.012 * (time * 47.0).sin();
        }
        A::FanSelf => {
            let a = &mut p.arms[main];
            let w = (time * 11.0).sin();
            put(
                a,
                main_side,
                [0.52, 0.30, 0.12],
                [0.25, 0.35 + 0.35 * w, 0.9],
                [-1.0, 0.2, 0.0],
            );
            a.curl = FLAT;
        }
        A::Run => {
            p.lean += 0.10;
            act.rate = 9.0;
        }
        A::LoadBike
        | A::UnloadBike
        | A::FoldStroller
        | A::StowItem
        | A::StowBag
        | A::RetrieveBag
        | A::PickUpBag
        | A::SetDownBag => {
            act.rate = 12.0;
            if works(stage) {
                act.busy = [true; 2];
                return finish(act, stage, m, step, time);
            }
            // Down, up, and across, at the pace of the activity.
            let s = stage.progress(6.0);
            let low = envelope(s, 0.3, 0.35);
            let low = low * (0.75 + 0.25 * (s * TAU * 2.0).sin());
            p.lean += 0.75 * low;
            p.hunch += 0.25 * low;
            p.crouch += 0.14 * low * (1.0 - m.frail);
            p.stagger += 0.20;
            p.nod += 0.25;
            for (k, side) in Side::BOTH.into_iter().enumerate() {
                let a = &mut p.arms[k];
                a.rest = 0.0;
                put(
                    a,
                    side,
                    [0.80, 0.02, -0.55],
                    [0.75, 0.05, -0.65],
                    [0.0, 1.0, -0.2],
                );
                a.curl = FIST;
            }
            act.busy = [true; 2];
        }
        A::Tap { .. } | A::PayCash | A::ShowPass => {
            let (length, media) = match kind {
                A::Tap { media } => (1.6, Some(media)),
                A::PayCash => (6.0, None),
                _ => (2.2, None),
            };
            let s = stage.progress(length);
            let reach = match kind {
                // Bill after bill, each smoothed against the slot.
                A::PayCash => {
                    let bills = (stage.duration.unwrap_or(6.0) / 2.2).round().max(1.0);
                    let u = (s * bills).fract();
                    envelope(u, 0.35, 0.3)
                }
                A::ShowPass => 0.0,
                _ => envelope(s, 0.38, 0.28),
            };
            let a = &mut p.arms[main];
            a.rest = 0.0;
            put(
                a,
                main_side,
                [0.52, 0.22, -0.42],
                [0.8, 0.35, 0.35],
                [-0.1, 0.5, -0.85],
            );
            a.curl = PINCH;
            if kind == A::ShowPass {
                let e = envelope(s, 0.25, 0.3);
                put(
                    a,
                    main_side,
                    [0.60 + 0.12 * e, 0.12, -0.35 + 0.30 * e],
                    [0.35, 0.2, 0.9],
                    [1.0, 0.1, -0.2],
                );
            }
            a.grip = 0.0;
            if reach > 0.0 {
                let sy = main_side.sign();
                let at = stage.target.unwrap_or_else(|| {
                    stage.position
                        + Quat::from_rotation_z(stage.facing) * Vec3::new(0.46, sy * 0.24, 1.06)
                });
                let ready = Vec3::from(a.reach);
                a.at = at.to_array();
                a.reach = ready.to_array();
                a.grip = reach;
                // The palm faces the reader, as the card lies in the fingers.
                a.bar = [0.0; 3];
            }
            p.lean += 0.10 * reach;
            p.turn += -main_side.sign() * -0.12 * reach;
            p.nod += 0.16;
            act.held[main] = Some(match media {
                Some(FareMedia::MyRideApp | FareMedia::PhoneWallet) => Prop::Phone,
                None if kind == A::PayCash => Prop::Cash,
                _ => Prop::Card,
            });
            act.busy[main] = true;
            act.rate = 9.0;
        }
        A::AwaitTicket => {
            // Waits with a hand half raised toward the operator.
            let a = &mut p.arms[main];
            a.rest = 0.0;
            let sway = 0.02 * (time * 0.8 + m.habit * 6.0).sin();
            put(
                a,
                main_side,
                [0.42, 0.16, -0.50 + sway],
                [0.75, 0.35, 0.15],
                [-0.1, 0.3, 0.95],
            );
            a.curl = FLAT;
            p.turn -= main_side.sign() * 0.04;
            act.busy[main] = true;
        }
        A::TakeTicket => {
            // Out to the printer, and back with the ticket.
            let s = stage.progress(TAKES);
            let out = envelope(s, 0.20, 0.45);
            let at = stage.target.map(|t| stage.local(t));
            let low = at.map_or(0.0, |at| smoothstep(1.0, 0.75, at.z));
            let a = &mut p.arms[main];
            a.rest = 0.0;
            put(
                a,
                main_side,
                [0.44, 0.14, -0.45],
                [0.8, 0.30, 0.25 - 0.60 * low],
                [-0.1, 0.4, 0.9],
            );
            a.curl = PINCH;
            if let (Some(t), Some(at)) = (stage.target, at) {
                a.at = t.to_array();
                a.bar = [0.0; 3];
                a.grip = out;
                // Leans over a rail to a printer farther away, or lower.
                let far = at.truncate().length() + 0.8 * (1.05 - at.z).max(0.0);
                p.lean += (0.10 + 0.45 * smoothstep(0.5, 0.85, far) + 0.18 * low) * out;
                let shoulder = -0.3 * low * main_side.sign();
                p.turn += (0.5 * at.y.atan2(at.x).clamp(-1.0, 1.0) + shoulder) * out;
            }
            p.nod += 0.20;
            if s > GRABS / TAKES {
                act.held[main] = Some(Prop::Ticket);
            }
            act.busy[main] = true;
            act.rate = 14.0;
        }
        A::SearchForFare => {
            let dig = (time * 3.1).sin() * 0.05;
            let a = &mut p.arms[main];
            a.rest = 0.0;
            put(
                a,
                main_side,
                [0.30 + dig, 0.10, -0.86 + dig],
                [0.25, 0.25, -0.9],
                [-0.2, 1.0, 0.0],
            );
            a.flare = 0.5;
            let a = &mut p.arms[off];
            a.rest = 0.0;
            put(
                a,
                off_side,
                [0.42, 0.25, -0.72],
                [0.6, 0.6, -0.1],
                [-0.2, 0.2, 1.0],
            );
            a.curl = FIST;
            p.nod += 0.42;
            p.hunch += 0.10;
            p.turn += main_side.sign() * 0.10;
        }
        A::TalkToOperator | A::Converse { .. } => {
            talk(p, main, main_side, time, m, 0.6);
            if kind == A::TalkToOperator {
                p.lean += 0.05;
            }
        }
        A::Argue => {
            talk(p, main, main_side, time * 1.5, m, 1.25);
            p.lean += 0.10;
            p.shrug += 0.05;
            act.speaking = true;
            act.rate = 11.0;
        }
        A::HoldOn => {
            p.stance *= 1.25;
            p.stagger += 0.06;
            p.crouch += 0.012;
        }
        A::PullCord => {
            let e = envelope(stage.progress(1.8), 0.45, 0.35);
            let side = stage
                .target
                .map(|at| stage.local(at).y)
                .map_or(
                    main_side,
                    |y| if y > 0.0 { Side::Left } else { Side::Right },
                );
            let at = stage.target.unwrap_or_else(|| {
                stage.position
                    + Quat::from_rotation_z(stage.facing)
                        * Vec3::new(0.22, side.sign() * 0.36, 1.45)
            });
            let pull = smoothstep(0.45, 0.55, stage.progress(1.8)) * 0.035;
            let a = &mut p.arms[index(side)];
            let grip = Grip {
                at: at - Vec3::Z * pull,
                bar: Quat::from_rotation_z(stage.facing) * Vec3::X,
            };
            grab(a, &grip);
            a.grip = e;
            a.rest = 1.0 - e;
            a.curl = [0.5, 0.75, 0.85, 0.9, 0.9];
            p.bend += side.sign() * -0.06 * e;
            p.nod -= 0.12 * e;
            act.busy[index(side)] = true;
        }
        A::WaitAtDoor => p.stagger += 0.08,
        A::GiveUpSeat => {
            let a = &mut p.arms[main];
            put(
                a,
                main_side,
                [0.55, -0.35, -0.55],
                [0.75, -0.5, -0.2],
                [0.1, 0.1, 1.0],
            );
            a.hold = envelope(stage.progress(2.0), 0.3, 0.4);
            a.curl = FLAT;
        }
        A::Brace => {
            act.rate = 15.0;
            p.crouch += 0.07;
            p.stance *= 1.5;
            p.shrug += 0.10;
            p.stagger += 0.14;
            for a in &mut p.arms {
                a.free = 0.3;
                a.out += 0.25;
                a.elbow += 0.35;
            }
        }
        A::Stumble if stage.anchor == 0 => {
            act.rate = 14.0;
            slip(p, stage, m, &mut act.busy);
        }
        A::Stumble => {
            act.rate = 15.0;
            let e = envelope(stage.progress(1.2), 0.15, 0.6);
            p.lean += 0.38 * e;
            p.crouch += 0.09 * e;
            p.side += 0.12 * e * (m.habit - 0.5).signum();
            for (k, a) in p.arms.iter_mut().enumerate() {
                a.free = 1.0 - e;
                a.raise = (0.9 - 0.7 * (k == off) as u8 as f32) * e;
                a.out = 0.2 + 0.8 * e;
                a.elbow = 0.5;
                a.curl = FLAT;
                a.spread = 0.8;
            }
            act.busy = [true; 2];
        }
        A::Fall | A::OnFloor | A::GetUp => {
            p.lie = match kind {
                A::Fall => smoothstep(0.1, 0.9, stage.progress(0.9)),
                A::GetUp => 1.0 - smoothstep(0.1, 0.85, stage.progress(4.0)),
                _ => 1.0,
            };
            act.rate = if kind == A::Fall { 16.0 } else { 7.0 };
            let low = (p.lie * PI).sin().max(p.lie * 0.45);
            p.crouch += 0.42 * low * m.scale;
            p.hunch += 0.30 * low;
            p.lean += 0.35 * low;
            for (k, side) in Side::BOTH.into_iter().enumerate() {
                let a = &mut p.arms[k];
                put(
                    a,
                    side,
                    [0.62, 0.05, -0.45],
                    [0.7, 0.3, -0.5],
                    [0.2, 0.2, -1.0],
                );
                a.curl = FLAT;
            }
        }
        A::UsePhone => {
            phone_hand(p, 0.0);
            act.upper = Some(Group::Phone);
            act.held[main] = Some(Prop::Phone);
        }
        A::Read => {
            for (k, side) in Side::BOTH.into_iter().enumerate() {
                let a = &mut p.arms[k];
                a.rest = 0.0;
                put(
                    a,
                    side,
                    [0.66, 0.16, -0.34],
                    [0.55, 0.45, 0.35],
                    [-0.6, 0.45, 0.65],
                );
                a.curl = PHONE;
                a.flare = 0.12;
            }
            act.held[off] = Some(Prop::Book);
            p.nod += 0.42;
            p.hunch += 0.08;
        }
        A::Doze => {
            // The head sinks, and jerks up now and then.
            let cycle = (time * 0.045 + m.habit).fract();
            let sink = smoothstep(0.0, 0.7, cycle) * (1.0 - smoothstep(0.93, 0.95, cycle));
            p.nod += 0.12 + 0.42 * sink;
            p.tilt += (m.habit - 0.5).signum() * (0.10 + 0.20 * sink);
            p.hunch += 0.14 + 0.12 * sink;
            p.shrug -= 0.05;
            act.shut = 1.0;
            act.rate = if cycle > 0.92 { 10.0 } else { 3.0 };
        }
        A::LookOutWindow => p.lean -= 0.02,
        A::SootheChild => {
            for (k, side) in Side::BOTH.into_iter().enumerate() {
                let a = &mut p.arms[k];
                a.rest = 0.0;
                put(
                    a,
                    side,
                    [0.45, 0.40, -0.45 - 0.12 * k as f32],
                    [0.35, 0.9, 0.1],
                    [-0.9, 0.3, 0.3],
                );
            }
            p.turn += 0.07 * (time * 1.9).sin();
            p.side += 0.02 * (time * 1.9).sin();
            p.nod += 0.28;
        }
        A::Eat => {
            let bite = envelope((time * 0.16 + m.habit).fract(), 0.2, 0.5);
            let a = &mut p.arms[main];
            a.rest = 0.0;
            put(
                a,
                main_side,
                [0.42 - 0.05 * bite, 0.28 + 0.06 * bite, -0.40 + 0.58 * bite],
                [0.1, 0.8, 0.45],
                [-0.9, 0.1, 0.4],
            );
            a.curl = PINCH;
            act.held[main] = Some(Prop::Snack);
            p.nod += 0.10 + 0.06 * bite;
        }
        A::Rock => {
            p.lean += 0.12 + 0.14 * (time * 2.6).sin();
            p.hunch += 0.18;
            cross(p, main_side, m);
        }
        A::Weep => {
            for (k, side) in Side::BOTH.into_iter().enumerate() {
                let a = &mut p.arms[k];
                a.rest = 0.0;
                put(
                    a,
                    side,
                    [0.36, 0.22, 0.26],
                    [0.05, 0.25, 0.97],
                    [-1.0, 0.1, 0.05],
                );
                a.curl = [0.2, 0.2, 0.2, 0.22, 0.25];
            }
            p.hunch += 0.30;
            p.nod += 0.40;
            p.shrug += 0.06 + 0.03 * (time * 9.0).sin() * slow.max(0.0);
        }
        A::MedicalEmergency => {
            let a = &mut p.arms[main];
            a.rest = 0.0;
            put(
                a,
                main_side,
                [0.26, 0.42, -0.35],
                [0.1, 0.95, 0.15],
                [-1.0, 0.1, 0.0],
            );
            p.hunch += 0.34;
            p.nod += 0.30;
            p.tilt += 0.16;
            p.side += 0.10;
        }
    }

    gesture(p, stage, main, main_side, time, m);
    finish(act, stage, m, step, time)
}

/// Settles what the hands hold, and where the eyes look.
fn finish(mut act: Act, stage: &Stage, m: &Manner, step: Step, time: f32) -> Act {
    let off = 1 - index(m.hand);
    let p = &mut act.plan;
    if let Some(Task::Smoke) = stage.task {
        let puff = envelope(((time * 0.07 + m.habit).fract() * 4.0).min(1.0), 0.3, 0.3);
        let a = &mut p.arms[1 - off];
        a.rest = 0.0;
        put(
            a,
            m.hand,
            [0.42 - 0.05 * puff, 0.16 + 0.18 * puff, -0.62 + 0.80 * puff],
            [0.1, 0.8, 0.45],
            [-0.9, 0.1, 0.4],
        );
        a.curl = PINCH;
        act.held[1 - off] = Some(Prop::Cigarette);
        p.nod += 0.05 * puff;
    }
    task(p, stage, m, time, &mut act.busy);
    act.props = carry(p, stage, m, step, &act.held, &mut act.busy);

    // A hand on the pole: the nearer hand which has no other work.
    if let Some(g) = &stage.hold
        && !stage.wheeled()
        && p.lie < 0.1
    {
        let y = stage.local(g.at).y;
        let near = if y > 0.05 {
            0
        } else if y < -0.05 {
            1
        } else {
            off
        };
        let taken = act.busy[near] || act.held[near].is_some();
        let k = if taken { 1 - near } else { near };
        // Short people lean and rise on their toes for a high rail, or leave
        // the rail to others.
        let shoulder = Vec3::new(0.0, [0.18, -0.18][k], 1.41) * m.scale;
        let gap = stage.local(g.at) - shoulder;
        let short = (gap.length() - 0.58 * m.scale).max(0.0);
        if !act.busy[k] && act.held[k].is_none() && (short < 0.16 || p.sit > 0.5) {
            if p.sit < 0.5 && short > 0.0 {
                let pull = gap.normalize_or_zero() * (short + 0.02);
                p.shift[0] += pull.x;
                p.shift[1] += pull.y;
                p.crouch = 0.0;
                p.heels = [pull.z.clamp(0.0, 0.07); 2];
                p.shrug += 3.0 * short;
            }
            grab(&mut p.arms[k], g);
            act.busy[k] = true;
            // Recorded gestures look odd beside a hand that holds on.
            let other = &mut p.arms[1 - k];
            if p.sit < 0.5 && !act.busy[1 - k] {
                other.free = 0.15;
            }
        }
    }
    for k in 0..2 {
        act.busy[k] |= p.arms[k].hold > 0.3 || p.arms[k].grip > 0.3;
    }

    aids(p, stage, m, &mut act.busy);
    if m.recorded {
        recordings(&mut act, stage);
    }
    act.gaze = look(stage, time, m);
    if stage.cues.gaze == Gaze::Closed {
        act.shut = 1.0;
    }
    if matches!(stage.cues.expression, Expression::Weary) {
        act.shut = act.shut.max(0.25);
    }
    act
}

/// Picks recordings by feeling and talk.
fn recordings(act: &mut Act, stage: &Stage) {
    use Expression as E;
    let feeling = stage.cues.expression;
    act.still = match (act.still, feeling) {
        (Group::Calm, E::Angry | E::Annoyed) => Group::Angry,
        (Group::Calm, E::Worried | E::Frightened) => Group::Nervous,
        (g, _) => g,
    };
    let talks = matches!(
        stage.activity,
        A::TalkToOperator | A::Converse { .. } | A::Argue
    );
    let upper = match stage.cues.gesture {
        Gesture::Wave => Some(Group::Wave),
        Gesture::Shrug => Some(Group::Shrug),
        _ if act.speaking => Some(match feeling {
            E::Angry | E::Annoyed | E::Frown => Group::TalkAngry,
            E::Laugh | E::Smile => Group::TalkHappy,
            E::Worried | E::Frightened | E::Embarrassed | E::Confused => Group::TalkNervous,
            E::Sad | E::Weary | E::Pained => Group::TalkSad,
            E::Neutral => Group::Talk,
        }),
        _ if feeling == E::Laugh => Some(Group::Laugh),
        _ if talks && act.plan.sit < 0.5 => Some(Group::Listen),
        _ => None,
    };
    act.upper = act.upper.or(upper);
}

fn pocket(a: &mut Arm, side: Side, m: &Manner) {
    put(
        a,
        side,
        [0.20, 0.02 - m.girth, -0.90],
        [0.45, 0.35, -0.8],
        [-0.4, 0.9, 0.1],
    );
    a.curl = [0.4, 0.5, 0.5, 0.5, 0.5];
    a.flare = 0.12;
}

fn cross(p: &mut Plan, over: Side, m: &Manner) {
    let out = 0.05 + 0.35 * m.girth;
    for (k, side) in Side::BOTH.into_iter().enumerate() {
        let a = &mut p.arms[k];
        a.rest = 0.0;
        let (x, z) = if side == over {
            (0.46, -0.44)
        } else {
            (0.40, -0.56)
        };
        put(
            a,
            side,
            [x + out, 0.52, z],
            [0.0, 0.95, 0.28],
            [-1.0, 0.1, 0.1],
        );
        a.curl = [0.3, 0.35, 0.35, 0.4, 0.4];
        a.flare = 0.30;
    }
}

fn clasp(p: &mut Plan, over: Side, m: &Manner) {
    for (k, side) in Side::BOTH.into_iter().enumerate() {
        let a = &mut p.arms[k];
        a.rest = 0.0;
        let x = if side == over { 0.46 } else { 0.40 } + 0.4 * m.girth;
        put(
            a,
            side,
            [x, 0.34, -0.84],
            [0.2, 0.75, -0.6],
            [-1.0, 0.2, 0.0],
        );
        a.curl = [0.35, 0.5, 0.55, 0.55, 0.55];
    }
}

/// Hands that talk along, `strength` from 0.
fn talk(p: &mut Plan, main: usize, side: Side, time: f32, m: &Manner, strength: f32) {
    if m.recorded {
        return;
    }
    let n = |f: f32, k: f32| noise(Vec3::new(time * f, k, m.habit * 50.0), 0);
    let on = smoothstep(-0.05, 0.25, n(0.35, 1.0)) * strength.min(1.0);
    let a = &mut p.arms[main];
    let beat = n(1.6, 2.0) * strength;
    put(
        a,
        side,
        [
            0.62 + 0.2 * beat,
            0.10 + 0.35 * n(1.1, 3.0),
            -0.45 + 0.35 * n(1.4, 4.0) * strength,
        ],
        [0.75, 0.35 + 0.5 * n(0.9, 5.0), 0.35],
        [-0.1, 0.55, 0.75],
    );
    a.hold = on;
    a.curl = [0.2, 0.25, 0.32, 0.38, 0.42];
    p.nod += 0.10 * n(1.3, 6.0);
    p.tilt += 0.10 * n(0.5, 7.0);
    p.look += 0.12 * n(0.7, 8.0);
}

fn gesture(p: &mut Plan, stage: &Stage, main: usize, side: Side, time: f32, m: &Manner) {
    let free = |a: &Arm| a.hold < 0.5 && a.grip < 0.5;
    match stage.cues.gesture {
        Gesture::None => {}
        Gesture::Nod => p.nod += 0.12 * (time * 7.0).sin().max(-0.3),
        Gesture::ShakeHead => p.look += 0.22 * (time * 6.0).sin(),
        Gesture::TapFoot => {
            p.heels[1 - main] = 0.0;
            p.heels[main] = 0.035 * (time * 9.0).sin().max(0.0);
        }
        Gesture::CrossArms => cross(p, side, m),
        Gesture::Shrug | Gesture::Wave if m.recorded => {}
        Gesture::Shrug => {
            p.shrug += 0.30;
            for (k, side) in Side::BOTH.into_iter().enumerate() {
                put(
                    &mut p.arms[k],
                    side,
                    [0.50, -0.30, -0.55],
                    [0.6, -0.6, 0.1],
                    [0.1, 0.0, 1.0],
                );
                p.arms[k].curl = FLAT;
            }
        }
        Gesture::RubHands => {
            let rub = 0.05 * (time * 12.0).sin();
            for (k, side) in Side::BOTH.into_iter().enumerate() {
                let slide = if k == 0 { rub } else { -rub };
                put(
                    &mut p.arms[k],
                    side,
                    [0.55 + slide, 0.36, -0.42 + slide],
                    [0.7, 0.3, 0.6],
                    [0.0, 1.0, 0.0],
                );
                p.arms[k].curl = [0.2, 0.15, 0.15, 0.15, 0.2];
            }
        }
        Gesture::CoverEars => {
            for (k, side) in Side::BOTH.into_iter().enumerate() {
                put(
                    &mut p.arms[k],
                    side,
                    [0.10, 0.12, 0.42],
                    [-0.2, 0.2, 1.0],
                    [0.0, 1.0, 0.0],
                );
                p.arms[k].curl = FLAT;
                p.arms[k].flare = 0.7;
            }
            p.hunch += 0.10;
        }
        Gesture::Sign => {
            let n = |k: f32| noise(Vec3::new(time * 2.6, k, m.habit * 20.0), 0);
            for (k, side) in Side::BOTH.into_iter().enumerate() {
                let j = k as f32 * 10.0;
                put(
                    &mut p.arms[k],
                    side,
                    [
                        0.58 + 0.25 * n(j),
                        0.22 + 0.5 * n(j + 1.0),
                        -0.30 + 0.5 * n(j + 2.0),
                    ],
                    [0.4 + n(j + 3.0), 0.4, 0.6 + n(j + 4.0)],
                    [n(j + 5.0) * 1.5, 0.8, 0.4],
                );
                let c = 0.5 + 0.9 * n(j + 6.0);
                p.arms[k].curl = [0.3, c * 0.4, c * 0.7, c, c].map(|c| c.clamp(0.0, 1.0));
                p.arms[k].spread = 0.7;
            }
        }
        g if free(&p.arms[main]) => {
            let a = &mut p.arms[main];
            match g {
                Gesture::Wave => {
                    let w = 0.35 * (time * 8.0).sin();
                    put(
                        a,
                        side,
                        [0.40, -0.20 + 0.3 * w, 0.30],
                        [0.1, w, 1.0],
                        [1.0, 0.0, 0.0],
                    );
                    a.curl = FLAT;
                    a.spread = 0.6;
                }
                Gesture::CheckTime => {
                    put(
                        a,
                        side,
                        [0.52, 0.36, -0.28],
                        [0.25, 0.95, 0.0],
                        [-0.4, 0.0, -1.0],
                    );
                    a.curl = [0.4, 0.5, 0.55, 0.6, 0.6];
                    p.nod += 0.28;
                }
                Gesture::Point => {
                    let to = stage.gaze.or(stage.target).map(|g| stage.local(g));
                    let d = to.map_or(Vec3::X, |d| (d - Vec3::Z * 1.3).normalize_or(Vec3::X));
                    let d = [d.x.max(0.25), -side.sign() * d.y, d.z];
                    put(a, side, d.map(|c| c * 0.95), d, [0.0, 0.4, -1.0]);
                    a.curl = [0.6, 0.0, 0.8, 0.9, 0.9];
                }
                Gesture::HandOnHeart => {
                    put(
                        a,
                        side,
                        [0.26, 0.44, -0.26],
                        [0.05, 0.95, 0.2],
                        [-1.0, 0.0, 0.0],
                    );
                    a.curl = FLAT;
                }
                _ => {
                    put(
                        a,
                        side,
                        [0.34, 0.34, -0.55],
                        [0.2, 0.9, -0.1],
                        [-1.0, 0.2, 0.0],
                    );
                    a.curl = FIST;
                }
            }
            a.rest = 0.0;
        }
        _ => {}
    }
}

/// Hands on wheels, armrests, walkers, canes, and crutches.
fn aids(p: &mut Plan, stage: &Stage, m: &Manner, busy: &mut [bool; 2]) {
    let place = |x: f32, y: f32, z: f32| {
        (stage.position + Quat::from_rotation_z(stage.facing) * Vec3::new(x, y, z)).to_array()
    };
    let ahead = Quat::from_rotation_z(stage.facing) * Vec3::X;
    match stage.mobility {
        Mobility::Unaided => {}
        Mobility::ManualWheelchair => {
            if stage.speed.abs() < 0.05 {
                return;
            }
            // Push from the top of the wheel, let go, and swing back.
            let c = (stage.elapsed * 0.95).fract();
            let push = smoothstep(0.0, 0.5, c) - smoothstep(0.55, 1.0, c);
            let angle = lerp(-0.45, 0.85, push);
            let off = if c > 0.52 { 0.05 } else { 0.0 };
            for (k, s) in [1.0, -1.0].into_iter().enumerate() {
                if busy[k] {
                    continue;
                }
                let r = 0.27 + off;
                let a = &mut p.arms[k];
                a.rest = 0.0;
                a.grip = 1.0;
                a.at = place(-0.02 + r * angle.sin(), s * 0.32, 0.305 + r * angle.cos());
                a.bar = [ahead.x * angle.cos(), ahead.y * angle.cos(), -angle.sin()];
                a.curl = [0.4, 0.7, 0.7, 0.7, 0.7];
                a.flare = 0.4;
            }
            p.lean += 0.10 + 0.16 * push;
            p.nod -= 0.08;
        }
        Mobility::PowerWheelchair => {
            // The right hand lies over the joystick, and the left on the
            // armrest.
            let left = Quat::from_rotation_z(stage.facing) * Vec3::Y;
            for (k, x, y, z) in [(0, 0.19, 0.275, 0.755), (1, 0.29, -0.275, 0.80)] {
                if busy[k] {
                    continue;
                }
                let a = &mut p.arms[k];
                a.rest = 0.0;
                a.hold = 0.0;
                a.grip = 1.0;
                a.at = place(x, y, z);
                a.bar = left.to_array();
                a.curl = [0.3, 0.35, 0.4, 0.4, 0.45];
            }
        }
        Mobility::Scooter => {
            for (k, s) in [1.0, -1.0].into_iter().enumerate() {
                if busy[k] || stage.speed.abs() < 0.05 {
                    continue;
                }
                let a = &mut p.arms[k];
                a.rest = 0.0;
                a.grip = 1.0;
                a.at = place(0.42, s * 0.22, 0.86);
                a.bar = (Quat::from_rotation_z(stage.facing) * Vec3::Y).to_array();
                a.curl = FIST;
            }
        }
        Mobility::Walker if p.sit < 0.3 => {
            for (k, s) in [1.0, -1.0].into_iter().enumerate() {
                if busy[k] {
                    continue;
                }
                let a = &mut p.arms[k];
                a.grip = 1.0;
                a.hold = 0.0;
                a.at = place(0.26, s * 0.25, 0.87 * m.scale);
                a.bar = ahead.to_array();
                a.curl = FIST;
                busy[k] = true;
            }
            p.lean += 0.10;
            p.nod -= 0.05;
        }
        // Canes and crutches swing with the feet; see `actor`.
        _ => {}
    }
}

fn look(stage: &Stage, time: f32, m: &Manner) -> Look {
    if let Some(p) = stage.gaze {
        return Look::Point(p);
    }
    let wander = |f: f32, k: f32| noise(Vec3::new(time * f, k, m.habit * 77.0), 0);
    let around = |y: f32, z: f32| Look::Direction(Vec3::new(1.0, y, z));
    match stage.cues.gaze {
        Gaze::Ahead | Gaze::Rider(_) | Gaze::Closed => {
            around(0.35 * wander(0.21, 1.0), -0.06 + 0.10 * wander(0.17, 2.0))
        }
        Gaze::Down => around(0.2 * wander(0.2, 1.0), -0.75),
        Gaze::Phone => around(0.02, -0.62),
        Gaze::Window => {
            let side = stage.seat.map_or(1.0, |s| s.window);
            around(side * (1.2 + 0.7 * wander(0.12, 1.0)), 0.0)
        }
        Gaze::ApproachingVehicle => around(1.3, 0.02),
        Gaze::Operator => around(0.9, 0.0),
        Gaze::Door => around(-0.8, -0.1),
        Gaze::Around => around(1.9 * wander(0.23, 1.0), 0.25 * wander(0.2, 2.0)),
    }
}
