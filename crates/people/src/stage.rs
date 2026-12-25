use glam::{Quat, Vec3};
use rtd_passengers::{ActivityKind, Cues, Mobility, Place, Rider};
use rtd_render::Transform;

use crate::noise::{lerp, smoothstep};
use crate::props::Prop;

/// What a person does this frame, as the game knows it.  Positions are in
/// `frame`: the vehicle's body for those aboard, or a point on the ground
/// near the person.
#[derive(Clone, Debug)]
pub struct Stage {
    pub frame: Transform,
    /// Names the frame, e.g., the vehicle's number plus one, so that feet
    /// keep their places when a person steps from one frame to another.
    pub anchor: u64,
    /// Floor point below the person, or below the center of the seat.
    pub position: Vec3,
    /// Radians counterclockwise from the frame's x axis.
    pub facing: f32,
    /// Meters per second along `facing`, relative to the frame.
    pub speed: f32,
    pub activity: ActivityKind,
    pub elapsed: f32,
    pub duration: Option<f32>,
    pub cues: Cues,
    pub mobility: Mobility,
    /// The seat the person sits on, is about to sit on, or has just left.
    pub seat: Option<SeatShape>,
    /// A pole, strap, or seat back for the hand.
    pub hold: Option<Grip>,
    /// What the activity's hand touches, e.g., the validator, farebox slot,
    /// or stop cord.
    pub target: Option<Vec3>,
    /// What the eyes rest on.  Without one, `cues.gaze` picks a direction.
    pub gaze: Option<Vec3>,
    /// Acceleration of the frame in the frame's axes, in m/s^2, so that
    /// standees sway and brace.
    pub acceleration: Vec3,
    /// Share of the sky's light: 1 outdoors, and [`ABOARD`] in a vehicle.
    pub sky: f32,
    /// Moves the mouth.
    pub speaking: bool,
    /// Belongings, besides a worn backpack and the mobility aid; see
    /// [`Prop::of`].
    pub props: Vec<Prop>,
    /// Work which riders do not do.
    pub task: Option<Task>,
}

#[derive(Clone, Copy, Debug)]
pub enum Task {
    /// Squats, and fastens a wheelchair's strap at `target`, near the floor.
    Strap,
    /// A hand on the handle of a luggage bay's door, which is at a point.
    Raise(Vec3),
    /// Both hands on the wheel, from a seat.
    Drive(Wheel),
    Smoke,
}

#[derive(Clone, Copy, Debug)]
pub struct Wheel {
    pub center: Vec3,
    /// Along the column, toward the driver.
    pub normal: Vec3,
    pub radius: f32,
    /// Radians the wheel has turned, counterclockwise as the driver sees.
    pub turn: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct SeatShape {
    /// Top of the cushion above the floor.
    pub height: f32,
    /// Floor for the feet above the person's floor, e.g., a footrest.
    pub footrest: f32,
    /// Side of the nearer window: 1 to the left, and -1 to the right.
    pub window: f32,
}

impl Default for SeatShape {
    fn default() -> Self {
        Self {
            height: 0.44,
            footrest: 0.0,
            window: 1.0,
        }
    }
}

/// [`Stage::sky`] in a vehicle.
pub const ABOARD: f32 = 0.17;

/// [`Stage::sky`] at a place in a bus, brighter between the door and the
/// windshield, where people pay.
pub fn sky_aboard(at: Vec3, farebox: Option<Vec3>) -> f32 {
    let away = farebox.map_or(f32::MAX, |f| f.truncate().distance(at.truncate()));
    lerp(0.34, ABOARD, smoothstep(0.6, 2.6, away))
}

/// Something to hold on to.
#[derive(Clone, Copy, Debug)]
pub struct Grip {
    pub at: Vec3,
    /// Direction of the bar: up for a stanchion, and level for a rail, a
    /// strap's handle, or a seat back.
    pub bar: Vec3,
}

impl Grip {
    /// What a person who stands at `at` can hold with an arm bent at ease:
    /// one of `rails`, from `Interior::rails`.  `taste`, from 0 to 1, spreads
    /// the hands of several people along one pole.
    pub fn near(
        rails: &[[Vec3; 2]],
        at: Vec3,
        facing: f32,
        height: f32,
        taste: f32,
    ) -> Option<Self> {
        const STEP: f32 = 0.06;
        let scale = height / 1.72;
        let turn = Quat::from_rotation_z(-facing);
        let mut best = (0.0, None);
        for &[a, b] in rails {
            let along = b - a;
            // Rails far from the whole body are most of them.
            let t = (at.truncate() - a.truncate()).dot(along.truncate())
                / along.truncate().length_squared().max(1e-6);
            let flat = a.truncate() + along.truncate() * t.clamp(0.0, 1.0);
            if flat.distance_squared(at.truncate()) > 0.72 {
                continue;
            }
            let n = (along.length() / STEP).ceil().max(1.0) as usize;
            // Hands stay clear of the fittings at the ends.
            let ends = if n > 6 { 1..n } else { 0..n + 1 };
            for i in ends {
                let p = a + along * (i as f32 / n as f32);
                let q = turn * (p - at) / scale;
                if !(0.88..2.0).contains(&q.z) {
                    continue;
                }
                let side = if q.y < 0.0 { -1.0 } else { 1.0 };
                let arm = q - Vec3::new(0.0, 0.18 * side, 1.41);
                let reach = arm.length();
                let close = q.truncate().length();
                if !(0.24..0.62).contains(&reach) || close < 0.2 || q.x < -0.12 {
                    continue;
                }
                let steep = along.z.abs() > 0.7 * along.length();
                let level = if steep { 1.12 + 0.36 * taste } else { 1.35 };
                let score = 1.0
                    - (reach - 0.42).abs()
                    - (q.z - level).abs() * if steep { 0.8 } else { 0.25 }
                    + 0.3 * q.x.min(0.3);
                if score > best.0 {
                    best = (score, Some(Self { at: p, bar: along }));
                }
            }
        }
        best.1
    }
}

impl SeatShape {
    /// The seat of a wheelchair or a scooter.
    pub(crate) const CHAIR: Self = Self {
        height: 0.485,
        footrest: 0.115,
        window: 1.0,
    };
}

impl Stage {
    /// Standing still, facing along the frame's x axis.
    pub fn standing(frame: Transform) -> Self {
        Self {
            frame,
            anchor: 0,
            position: Vec3::ZERO,
            facing: 0.0,
            speed: 0.0,
            activity: ActivityKind::Stand,
            elapsed: 0.0,
            duration: None,
            cues: Cues::default(),
            mobility: Mobility::Unaided,
            seat: None,
            hold: None,
            target: None,
            gaze: None,
            acceleration: Vec3::ZERO,
            sky: 1.0,
            speaking: false,
            props: Vec::new(),
            task: None,
        }
    }

    /// The stage for a rider.  `frame` is the body of the rider's car when
    /// aboard, and otherwise a fixed point near the rider, e.g., the stop.
    /// Fill in `hold`, `target`, `gaze`, `acceleration`, and the seat's shape
    /// from the vehicle's model.
    pub fn of(rider: &Rider, frame: Transform) -> Self {
        let sky = match rider.place {
            Place::Ground { .. } => 1.0,
            Place::Aboard { .. } => ABOARD,
        };
        let (position, anchor) = match rider.place {
            Place::Ground { pos, .. } => {
                let p = frame.rotation.inverse() * (pos - frame.position).as_vec3();
                (p, 0)
            }
            Place::Aboard { vehicle, car, pos } => {
                (pos, (u64::from(vehicle.0) << 8 | u64::from(car)) + 1)
            }
        };
        Self {
            anchor,
            position,
            facing: rider.facing,
            speed: rider.speed,
            activity: rider.activity.kind,
            elapsed: rider.activity.elapsed,
            duration: rider.activity.duration,
            cues: rider.cues,
            sky,
            mobility: rider.person.mobility,
            seat: rider.seat.map(|_| SeatShape::default()),
            props: Prop::of(rider),
            ..Self::standing(frame)
        }
    }

    pub(crate) fn seat(&self) -> SeatShape {
        if self.wheeled() {
            SeatShape::CHAIR
        } else {
            self.seat.unwrap_or_default()
        }
    }

    pub(crate) fn progress(&self, typical: f32) -> f32 {
        (self.elapsed / self.duration.unwrap_or(typical).max(0.05)).clamp(0.0, 1.0)
    }

    /// From the frame to the person: x ahead, y left.
    pub(crate) fn local(&self, p: Vec3) -> Vec3 {
        Quat::from_rotation_z(-self.facing) * (p - self.position)
    }

    pub(crate) fn local_direction(&self, d: Vec3) -> Vec3 {
        Quat::from_rotation_z(-self.facing) * d
    }

    pub fn wheeled(&self) -> bool {
        matches!(
            self.mobility,
            Mobility::ManualWheelchair | Mobility::PowerWheelchair | Mobility::Scooter
        )
    }
}
