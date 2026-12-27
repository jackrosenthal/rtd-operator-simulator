//! Where the player looks from.

use glam::{DQuat, DVec2, DVec3, EulerRot, Quat, Vec3};
use rtd_core::vehicle::VehicleSpec;
use rtd_core::world::LineKind;
use rtd_procgen::props::Screen;
use rtd_render::Camera;
use rtd_world::{Obstacle, ObstacleKind};

use crate::sim::foot::OnFoot;

/// Highest place for a camera under a roof, in meters above the pavement.
/// The ceiling at Boulder Junction is the lowest, 4.05 m up.
const UNDER: f64 = 3.6;
/// Meters which the outside cameras keep to a wall.
const APART: f64 = 0.5;
/// Least meters from the follow camera to the middle of the vehicle.
const NEAREST: f64 = 3.0;
/// Meters which the follow camera keeps between a crown or a pole and the line
/// to the vehicle.
const CLEAR: f64 = 0.9;
/// Seconds for which the follow camera looks ahead.
const AHEAD: f64 = 1.2;
/// Seconds between looks for a clearer view.
const RETHINK: f32 = 0.2;
/// Radians which a head turns to either side of the body.
const NECK: f32 = 2.6;
/// Seconds for which a view has to stay clear before the camera returns.
const CALM: f32 = 1.2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Mode {
    #[default]
    Seat,
    Follow,
    Free,
    Passenger,
    Curb,
    /// The operator on foot.
    #[value(skip)]
    Walk,
}

impl Mode {
    pub const ALL: [(Mode, &str); 5] = [
        (Mode::Seat, "Operator's seat"),
        (Mode::Follow, "Follow"),
        (Mode::Free, "Free"),
        (Mode::Passenger, "Passenger's seat"),
        (Mode::Curb, "Curbside"),
    ];

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|m| m.0 == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()].0
    }
}

/// A look away from the road, which returns when released.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    LeftMirror,
    RightMirror,
    Interior,
}

/// How far the follow camera leaves the player's orbit for a clear view:
/// radians around, radians up, and the share of the reach given up.
#[derive(Clone, Copy, Debug)]
struct Dodge {
    now: DVec3,
    rate: DVec3,
    goal: DVec3,
    /// Seconds since the last look for a clearer view.
    age: f32,
    /// Seconds for which a view closer to the player's orbit has been clear.
    calm: f32,
    /// Where the vehicle was.
    seen: DVec3,
}

impl Dodge {
    /// Moves toward the goal as a damped spring.
    fn step(&mut self, dt: f64) {
        const PULL: f64 = 2.6;
        let off = self.now - self.goal;
        let push = (self.rate + off * PULL) * dt;
        let fade = (-PULL * dt).exp();
        self.now = self.goal + (off + push) * fade;
        self.rate = (self.rate - push * PULL) * fade;
    }
}

/// How the camera follows the operator on foot.
#[derive(Clone, Copy, Debug, Default)]
struct Step {
    /// The operator's feet in the last frame.
    feet: DVec3,
    /// From the feet to where the camera takes them to be, which evens out
    /// curbs and short steps.
    lag: DVec3,
    /// Share of the way from the eyes to behind the shoulder, and the rate.
    back: (f64, f64),
    berth: f64,
    /// Where the last bag was, and the seconds since.
    bag: Option<(DVec3, f32)>,
}

impl Step {
    /// Seconds behind the shoulder after the last bag.
    const STAY: f32 = 1.5;
    /// Meters from the last bag at which the operator has walked away.
    const AWAY: f64 = 3.0;

    fn new(o: &OnFoot) -> Self {
        Self {
            feet: o.feet,
            berth: o.berth,
            ..Self::default()
        }
    }

    fn follow(&mut self, o: &OnFoot, dt: f32) {
        // Faster than anybody walks.
        const LEAP: f64 = 4.0;
        if o.lifts {
            self.bag = Some((o.feet, 0.0));
        } else if let Some((at, since)) = &mut self.bag {
            *since = if o.bags { 0.0 } else { *since + dt };
            if *since > Self::STAY || at.distance(o.feet) > Self::AWAY {
                self.bag = None;
            }
        }
        let dt = f64::from(dt);
        let behind = self.bag.is_some();
        let moved = o.feet - self.feet;
        let walked = if behind {
            DVec3::ZERO
        } else {
            moved.with_z(0.0).clamp_length_max(LEAP * dt)
        };
        let ease = |rate: f64| (-rate * dt).exp();
        self.lag = (self.lag - (moved - walked)) * ease(if behind { 3.0 } else { 7.0 });
        self.feet = o.feet;
        self.berth = o.berth + (self.berth - o.berth) * ease(3.0);
        // A damped spring.
        const PULL: f64 = 3.0;
        let goal = f64::from(u8::from(behind));
        let off = self.back.0 - goal;
        let push = (self.back.1 + off * PULL) * dt;
        self.back = (
            goal + (off + push) * ease(PULL),
            (self.back.1 - push * PULL) * ease(PULL),
        );
    }

    /// Where the camera stands, for an operator who faces `yaw`.
    fn eye(&self, yaw: f32, subject: &Subject<'_>) -> DVec3 {
        let feet = self.feet + self.lag;
        let back = self.back.0;
        let (sin, cos) = f64::from(yaw).sin_cos();
        let behind = DVec3::new(sin - 2.4 * cos, -cos - 2.4 * sin, 0.15);
        let eye = feet + DVec3::Z * 1.68 + behind * back;
        let body = |p: DVec3| subject.orientation.inverse() * (p - subject.position);
        let (mut at, foot) = (body(eye), body(feet));
        let (half, length) = (
            f64::from(subject.spec.width) / 2.0,
            f64::from(subject.spec.length),
        );
        // Stays on the operator's side of the vehicle, however they turn.
        let keep = |foot: f64, berth: f64| foot.min(berth) + (berth - foot.min(berth)) * back;
        if foot.y.abs() >= half {
            let side = foot.y.signum();
            at.y = side * (at.y * side).max(keep(foot.y.abs(), self.berth));
        } else if foot.x > -0.5 * length {
            at.x = at.x.max(keep(foot.x, 0.5));
        } else {
            at.x = -(-at.x).max(keep(-foot.x, length + 0.5));
        }
        subject.position + subject.orientation * at
    }
}

/// Where a rider looks from, in body coordinates of the first section.
#[derive(Clone, Copy, Debug)]
pub struct Perch {
    pub eye: DVec3,
    /// The floor under the rider.
    pub turn: DQuat,
    /// Which way the seat faces, unless the rider stands.
    pub faces: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct Rig {
    pub mode: Mode,
    /// Vertical, in degrees, without zoom.
    pub field_of_view: f32,
    /// Magnification.
    zoom: f32,
    /// Head angles in the seat; positive to the left and up.
    yaw: f32,
    pitch: f32,
    /// Orbit around the vehicle.
    orbit: (f32, f32, f32),
    pub free: (DVec3, f32, f32),
    step: Step,
    curb: Option<DVec3>,
    pub look: Option<Look>,
    /// The mirror of `look` in a modeled cab, in body coordinates.
    pub mirror: Option<Vec3>,
    turn: (f32, f32),
    /// How far the operator leans to see past the pillar, in meters.
    rock: Vec3,
    /// Filtered motion of the operator's head, in meters.
    lean: Vec3,
    heading: Option<f64>,
    /// How far the follow camera has come down below a roof, from 0 to 1.
    under: f64,
    /// Share of the follow camera's reach which walls leave open.
    open: Option<f64>,
    dodge: Option<Dodge>,
    /// The operator's eye in a modeled cab.
    pub eye: Option<Vec3>,
    /// A rider's eye, and the direction the rider looks.
    pub rider: Option<(Vec3, f32)>,
    /// The player rides here instead.
    pub perch: Option<Perch>,
}

impl Default for Rig {
    fn default() -> Self {
        Self {
            mode: Mode::Seat,
            field_of_view: 58.0,
            zoom: 1.0,
            yaw: 0.0,
            pitch: -0.06,
            orbit: (0.0, 0.13, 15.0),
            free: (DVec3::ZERO, 0.0, -0.2),
            step: Step::default(),
            curb: None,
            look: None,
            mirror: None,
            turn: (0.0, 0.0),
            rock: Vec3::ZERO,
            lean: Vec3::ZERO,
            heading: None,
            under: 0.0,
            open: None,
            dodge: None,
            eye: None,
            rider: None,
            perch: None,
        }
    }
}

/// The part of the vehicle which cameras need.
#[derive(Clone, Copy)]
pub struct Subject<'a> {
    pub spec: &'a VehicleSpec,
    /// Front of the first section, at the ground.
    pub position: DVec3,
    pub orientation: DQuat,
    pub acceleration: Vec3,
    pub speed: f32,
    pub roofed: bool,
}

impl Subject<'_> {
    fn heading(&self) -> f64 {
        let f = self.orientation * DVec3::X;
        f.y.atan2(f.x)
    }

    /// The operator's eye in body coordinates.
    pub fn eye(&self) -> Vec3 {
        let side = if self.spec.right_hand_drive {
            -1.0
        } else {
            1.0
        };
        let rail = crate::sim::is_rail(self.spec.class);
        let left = if rail { 0.0 } else { self.spec.width * 0.27 };
        Vec3::new(-1.35, side * left, self.spec.floor_height + 1.55)
    }
}

impl Rig {
    pub fn select(&mut self, mode: Mode, subject: &Subject<'_>) {
        if mode == Mode::Free {
            let c = self.camera(subject);
            let f = c.forward();
            self.free = (c.position, f.y.atan2(f.x), f.z.asin());
        }
        self.mode = mode;
        self.curb = None;
        self.open = None;
        self.dodge = None;
    }

    /// Looks from the seat by degrees to the left and up, and a magnification.
    pub fn face(&mut self, (left, up, zoom): (f32, f32, f32)) {
        self.center();
        self.yaw += left.to_radians();
        self.pitch += up.to_radians();
        self.zoom = zoom;
    }

    /// Mouse or stick movement in radians.
    pub fn turn(&mut self, left: f32, up: f32) {
        match self.mode {
            Mode::Passenger if let Some(p) = self.perch => {
                let to = self.yaw + left;
                let off = |yaw: f32| {
                    p.faces
                        .map_or(0.0, |f| (yaw - f).sin().atan2((yaw - f).cos()).abs())
                };
                if off(to) < NECK || off(to) < off(self.yaw) {
                    self.yaw = to;
                }
                self.pitch = (self.pitch + up).clamp(-1.4, 1.2);
            }
            Mode::Seat | Mode::Passenger => {
                self.yaw = (self.yaw + left).clamp(-NECK, NECK);
                self.pitch = (self.pitch + up).clamp(-1.2, 1.0);
            }
            Mode::Follow => {
                self.orbit.0 -= left;
                self.orbit.1 = (self.orbit.1 - up).clamp(-0.05, 1.4);
            }
            Mode::Free | Mode::Walk => {
                self.free.1 += left;
                self.free.2 = (self.free.2 + up).clamp(-1.5, 1.5);
            }
            Mode::Curb => {}
        }
    }

    /// Turns the head a share of the way to the left, and levels it.
    pub fn steer(&mut self, left: f32, share: f32) {
        self.yaw += left * share;
        self.pitch += (-0.06 - self.pitch) * share;
    }

    /// Radians to the left of straight ahead.
    pub fn turned(&self) -> f32 {
        self.yaw
    }

    pub fn magnification(&self) -> f32 {
        self.zoom.max(1.0)
    }

    pub fn zoom(&mut self, notches: f32) {
        match self.mode {
            Mode::Follow => self.orbit.2 = (self.orbit.2 * 0.9f32.powf(notches)).clamp(5.0, 120.0),
            _ => self.zoom = (self.zoom * 1.1f32.powf(notches)).clamp(0.7, 5.0),
        }
    }

    /// Moves the free camera; `wish` is forward, left, and up.
    pub fn fly(&mut self, wish: Vec3, fast: bool, dt: f32) {
        let (sin, cos) = self.free.1.sin_cos();
        let forward = Vec3::new(cos, sin, self.free.2.sin());
        let left = Vec3::new(-sin, cos, 0.0);
        let speed = if fast { 60.0 } else { 12.0 };
        let step = (forward * wish.x + left * wish.y + Vec3::Z * wish.z) * speed * dt;
        self.free.0 += step.as_dvec3();
    }

    /// Follows the operator on foot, or returns to the seat.  Steps back while
    /// the operator moves bags.
    pub fn follow_foot(&mut self, operator: Option<OnFoot>, subject: &Subject<'_>, dt: f32) {
        match operator {
            Some(o) => {
                if self.mode != Mode::Walk {
                    self.mode = Mode::Walk;
                    let heading = subject.heading() as f32 + o.look;
                    (self.free.1, self.free.2) = (heading, -0.1);
                    self.step = Step::new(&o);
                }
                self.step.follow(&o, dt);
                self.free.0 = self.step.eye(self.free.1, subject);
            }
            None if self.mode == Mode::Walk => {
                self.mode = Mode::Seat;
                self.center();
            }
            None => {}
        }
    }

    /// Looks ahead, without zoom.
    pub fn center(&mut self) {
        let faces = self.perch.and_then(|p| p.faces).unwrap_or(0.0);
        (self.yaw, self.pitch, self.zoom) = (faces, -0.06, 1.0);
    }

    /// `open` returns the share of a line which walls leave open, from the
    /// first point.  `screens` returns what has a foot within a radius.
    pub fn update(
        &mut self,
        subject: &Subject<'_>,
        open: impl Fn(DVec3, DVec3) -> f64,
        screens: impl Fn(DVec2, f64) -> Vec<Screen>,
        dt: f32,
    ) {
        let ease = |rate: f32| 1.0 - (-rate * dt).exp();
        let under = if subject.roofed { 1.0 } else { 0.0 };
        self.under += (under - self.under) * f64::from(ease(3.0));
        // Mirrors stay in place wherever the head points.
        let to = |yaw: f32, pitch: f32| (yaw - self.yaw, pitch - self.pitch);
        let bus = !crate::sim::is_rail(subject.spec.class);
        let rock = match (self.look, self.mirror) {
            (Some(Look::LeftMirror), Some(_)) if bus => Vec3::new(-0.15, 0.13, 0.0),
            _ => Vec3::ZERO,
        };
        self.rock += (rock - self.rock) * ease(8.0);
        let glass = self.mirror.filter(|_| self.look.is_some());
        let aim = match (glass, self.look) {
            (Some(at), _) => {
                let d = at - self.eye.unwrap_or_else(|| subject.eye()) - rock;
                to(d.y.atan2(d.x), d.z.atan2(d.truncate().length()))
            }
            (_, Some(Look::LeftMirror)) => to(0.95, -0.18),
            (_, Some(Look::RightMirror)) => to(-0.85, -0.18),
            (_, Some(Look::Interior)) => to(-0.45, 0.22),
            _ => (0.0, 0.0),
        };
        self.turn.0 += (aim.0 - self.turn.0) * ease(11.0);
        self.turn.1 += (aim.1 - self.turn.1) * ease(11.0);
        // The body leans against the acceleration.
        let lean = Vec3::new(-0.018, -0.022, 0.0) * subject.acceleration.with_z(0.0);
        self.lean += (lean.clamp_length_max(0.12) - self.lean) * ease(5.0);
        let now = subject.heading();
        let before = *self.heading.get_or_insert(now);
        let turned = crate::sim::course::angle_between(now, before);
        self.heading = Some(before + turned * f64::from(ease(2.2)));
        if self.mode == Mode::Curb {
            let forward = DVec2::from_angle(now);
            let far = self
                .curb
                .is_none_or(|c| (c - subject.position).truncate().length() > 70.0);
            if far {
                let ahead = f64::from(subject.speed).clamp(2.0, 14.0) * 3.0;
                let spot = forward * ahead - forward.perp() * 5.5;
                let spot = subject.position + spot.extend(1.7);
                let beside = f64::from(subject.spec.width) / 2.0 + 0.6;
                let door = subject.position - (forward.perp() * beside).extend(-1.7);
                self.curb = Some(door.lerp(spot, open(door, spot)));
            }
        }
        if self.mode == Mode::Follow {
            self.dodge(subject, &open, screens, dt);
            let (middle, out) = self.behind(subject, self.dodged());
            let goal = open(middle, middle + out);
            let before = self.open.unwrap_or(goal);
            let rate = if goal < before { 12.0 } else { 1.5 };
            self.open = Some(before + (goal - before) * f64::from(ease(rate)));
        }
    }

    fn dodged(&self) -> DVec3 {
        self.dodge.map_or(DVec3::ZERO, |d| d.now)
    }

    /// Moves the follow camera out of crowns and from behind poles.
    fn dodge(
        &mut self,
        subject: &Subject<'_>,
        open: impl Fn(DVec3, DVec3) -> f64,
        screens: impl Fn(DVec2, f64) -> Vec<Screen>,
        dt: f32,
    ) {
        let at = subject.position;
        // Moves with the player, e.g., to another trip.
        let old = self.dodge.filter(|d| d.seen.distance(at) < 30.0);
        let Some(mut d) = old else {
            let (goal, _) = self.clearest(subject, DVec3::ZERO, open, screens);
            self.open = None;
            self.dodge = Some(Dodge {
                now: goal,
                rate: DVec3::ZERO,
                goal,
                age: 0.0,
                calm: 0.0,
                seen: at,
            });
            return;
        };
        d.seen = at;
        d.age += dt;
        if d.age >= RETHINK {
            let (goal, blocked) = self.clearest(subject, d.goal, open, screens);
            d.calm = if goal == d.goal { 0.0 } else { d.calm + d.age };
            if blocked || d.calm >= CALM {
                (d.goal, d.calm) = (goal, 0.0);
            }
            d.age = 0.0;
        }
        d.step(f64::from(dt));
        self.dodge = Some(d);
    }

    /// The best way to leave the player's orbit, and whether something spoils
    /// the view from `goal`.
    fn clearest(
        &self,
        subject: &Subject<'_>,
        goal: DVec3,
        open: impl Fn(DVec3, DVec3) -> f64,
        screens: impl Fn(DVec2, f64) -> Vec<Screen>,
    ) -> (DVec3, bool) {
        /// Meters of hidden view which are as bad as each part of a `Dodge`.
        const COST: DVec3 = DVec3::new(2.0, 2.5, 2.0);
        const AROUND: [f64; 7] = [0.0, 0.2, -0.2, 0.45, -0.45, 0.8, -0.8];
        const UP: [f64; 4] = [0.0, -0.08, 0.2, 0.45];
        const IN: [f64; 4] = [0.0, 0.25, 0.5, 0.65];
        let (middle, straight) = self.behind(subject, DVec3::ZERO);
        let ahead = DVec2::from_angle(subject.heading()) * f64::from(subject.speed) * AHEAD;
        let reach = straight.length();
        let near = screens(
            middle.truncate() + ahead / 2.0,
            reach + ahead.length() / 2.0 + 8.0,
        );
        let free = reach * open(middle, middle + straight);
        // From afar, trees belong to the view.
        let scale = (18.0 / reach).min(1.0);
        let hidden = |d: DVec3| {
            let (middle, out) = self.behind(subject, d);
            let out = out * open(middle, middle + out);
            let sum = |step: DVec2| -> f64 {
                let middle = middle + step.extend(0.0);
                near.iter().map(|s| spoiled(s, middle, out)).sum()
            };
            let lost = (free.min(reach * (1.0 - d.z)) - out.length()).max(0.0);
            0.25 * lost + scale * (sum(DVec2::ZERO) + 0.7 * sum(ahead))
        };
        let stay = hidden(goal);
        let blocked = stay > 0.2;
        let mut best = (goal, stay + COST.dot(goal.abs()) - 0.1);
        for x in AROUND {
            for y in UP {
                for z in IN {
                    let d = DVec3::new(x, y, z);
                    let cost = COST.dot(d.abs());
                    if d == goal || cost >= best.1 {
                        continue;
                    }
                    let cost = cost + hidden(d);
                    if cost < best.1 {
                        best = (d, cost);
                    }
                }
            }
        }
        (best.0, blocked)
    }

    /// The point which the follow camera looks at, and the way from there to
    /// the camera where no wall stands.
    fn behind(&self, subject: &Subject<'_>, dodge: DVec3) -> (DVec3, DVec3) {
        let heading = self.heading.unwrap_or_else(|| subject.heading());
        // Cars would hide the first one from straight behind.
        let (aside, up) = if crate::sim::is_rail(subject.spec.class) {
            (0.55, 0.1)
        } else {
            (0.0, 0.0)
        };
        let around = heading + std::f64::consts::PI + f64::from(self.orbit.0) + aside + dodge.x;
        let length = f64::from(subject.spec.length.min(18.0));
        let middle =
            subject.position - subject.orientation * DVec3::X * length * 0.45 + DVec3::Z * 1.9;
        let reach = (f64::from(self.orbit.2) + length * 0.3) * (1.0 - dodge.z);
        let lift = f64::from(self.orbit.1) + up;
        let lift = (lift + dodge.y).clamp(lift.min(0.04), lift.max(1.4));
        let low = ((subject.position.z + UNDER - middle.z) / reach).clamp(0.0, 1.0);
        let lift = lift + (lift.min(low.asin()) - lift) * self.under;
        let out = DVec2::from_angle(around).extend(0.0) * lift.cos() + DVec3::Z * lift.sin();
        (middle, out * reach)
    }

    pub fn camera(&self, subject: &Subject<'_>) -> Camera {
        let mut c = match self.mode {
            Mode::Passenger if let Some(p) = self.perch => {
                let head = Quat::from_euler(EulerRot::ZYX, self.yaw, -self.pitch, 0.0);
                let turn = subject.orientation * p.turn * head.as_dquat();
                Camera {
                    position: subject.position + subject.orientation * p.eye,
                    rotation: turn.normalize().as_quat(),
                    near: 0.05,
                    ..Camera::default()
                }
            }
            Mode::Seat | Mode::Passenger => {
                let (eye, facing) = if self.mode == Mode::Seat {
                    (
                        self.eye.unwrap_or_else(|| subject.eye()) + self.lean + self.rock,
                        0.0,
                    )
                } else {
                    let (eye, facing) = self.rider.unwrap_or_else(|| {
                        let x = -subject.spec.length.min(12.0) * 0.45;
                        (Vec3::new(x, 0.0, subject.spec.floor_height + 1.6), 0.0)
                    });
                    (eye + self.lean, facing)
                };
                let head = Quat::from_euler(
                    EulerRot::ZYX,
                    self.yaw + self.turn.0 + facing,
                    -(self.pitch + self.turn.1),
                    0.0,
                );
                Camera {
                    position: subject.position + subject.orientation * eye.as_dvec3(),
                    rotation: (subject.orientation * head.as_dquat()).as_quat(),
                    near: 0.05,
                    ..Camera::default()
                }
            }
            Mode::Follow => {
                let (middle, out) = self.behind(subject, self.dodged());
                let near = (NEAREST / out.length()).min(1.0);
                let mut at = middle + out * self.open.unwrap_or(1.0).max(near);
                let p = subject.orientation.inverse() * (at - subject.position);
                let (length, half) = (subject.spec.length, subject.spec.width / 2.0);
                if (-f64::from(length) - 0.3..0.3).contains(&p.x)
                    && p.y.abs() < f64::from(half) + 0.3
                {
                    // Over the roof, rather than inside.
                    let roof = subject.position.z + f64::from(subject.spec.height);
                    at.z = at.z.max(roof + 0.4);
                }
                Camera::look_at(at, middle)
            }
            Mode::Free | Mode::Walk => {
                let (p, yaw, pitch) = self.free;
                Camera {
                    position: p,
                    rotation: Quat::from_euler(EulerRot::ZYX, yaw, -pitch, 0.0),
                    near: 0.05,
                    ..Camera::default()
                }
            }
            Mode::Curb => {
                let from = self
                    .curb
                    .unwrap_or(subject.position + DVec3::new(0.0, -6.0, 1.7));
                let length = f64::from(subject.spec.length);
                let middle =
                    subject.position - subject.orientation * DVec3::X * length * 0.3 + DVec3::Z;
                Camera::look_at(from, middle)
            }
        };
        let half = (self.field_of_view.to_radians() / 2.0).tan() / self.zoom;
        c.fov_y = 2.0 * half.atan();
        c
    }
}

/// Whether nobody can look past or through `o`.
pub fn hides(o: &Obstacle) -> bool {
    match o.kind {
        ObstacleKind::Building | ObstacleKind::Barrier | ObstacleKind::Slope => true,
        ObstacleKind::Line(k) => !matches!(k, LineKind::Fence | LineKind::GuardRail),
        ObstacleKind::Tree | ObstacleKind::Pole | ObstacleKind::Furniture => false,
    }
}

/// Meters of the way `out` from `middle` to a camera which `s` spoils.  What is
/// close to the camera counts more.
fn spoiled(s: &Screen, middle: DVec3, out: DVec3) -> f64 {
    const STEPS: u32 = 24;
    /// Meters around `middle` which the vehicle fills.
    const FILLED: f64 = 3.0;
    let length = out.length();
    let span = length - FILLED;
    if span <= 0.0 {
        return 0.0;
    }
    let foot = s.foot.truncate().as_dvec2() - middle.truncate();
    let way = out.truncate();
    let along = (foot.dot(way) / way.length_squared()).clamp(0.0, 1.0);
    if foot.distance(way * along) > f64::from(s.widest()) + CLEAR {
        return 0.0;
    }
    let sum: f64 = (0..=STEPS)
        .map(|i| {
            let k = f64::from(i) / f64::from(STEPS);
            let p = out * (1.0 - k * span / length);
            let reach = s.reach((middle.z + p.z) as f32);
            if reach <= 0.0 {
                return 0.0;
            }
            let gap = foot.distance(p.truncate()) - f64::from(reach);
            (1.0 - gap / CLEAR).clamp(0.0, 1.0) * (1.0 - 0.5 * k)
        })
        .sum();
    sum * span / f64::from(STEPS)
}

/// The share of the line between two points which `o` leaves open, from `from`.
pub fn open(o: &Obstacle, from: DVec3, to: DVec3) -> f64 {
    let way = to - from;
    let flat = way.truncate().length();
    // A line which starts close to a wall may lead away from that wall.
    let apart = o.distance(from.truncate()).min(APART) - 0.01;
    let mut s = 0.0;
    while s < flat {
        let p = from + way * (s / flat);
        let d = o.distance(p.truncate()) - apart;
        if d <= 0.0 && (o.z.0 - APART..o.z.1 + APART).contains(&p.z) {
            return s / flat;
        }
        s += d.max(0.1);
    }
    1.0
}

#[cfg(test)]
mod tests {
    use rtd_procgen::trees::Species;

    use super::*;

    #[test]
    fn the_follow_camera_keeps_clear_of_trees() {
        let specs = rtd_core::assets::vehicle_specs().unwrap();
        let spec = specs.iter().find(|s| s.id.starts_with("mci")).unwrap();
        // Crowns over the lane, as on a narrow street.
        let trees: Vec<Screen> = (0..6)
            .map(|i| {
                let side = if i % 2 == 0 { 3.5 } else { -3.5 };
                let foot = Vec3::new(30.0 + 22.0 * i as f32, side, 0.0);
                Screen::crown(foot, 11.0, 11.0, Species::Honeylocust)
            })
            .collect();
        let screens = |p: DVec2, radius: f64| -> Vec<Screen> {
            let near = |s: &&Screen| s.foot.truncate().as_dvec2().distance(p) < radius;
            trees.iter().filter(near).copied().collect()
        };
        let mut rig = Rig {
            mode: Mode::Follow,
            ..Rig::default()
        };
        let (speed, dt) = (9.0, 1.0 / 60.0);
        let inside = |p: DVec3| {
            trees.iter().any(|s| {
                let d = s.foot.truncate().as_dvec2().distance(p.truncate());
                d < f64::from(s.reach(p.z as f32))
            })
        };
        let mut before: Option<DVec3> = None;
        let mut plain = 0;
        for i in 0..(180.0 / speed / dt) as usize {
            let subject = Subject {
                spec,
                position: DVec3::X * speed * dt * i as f64,
                orientation: DQuat::IDENTITY,
                acceleration: Vec3::ZERO,
                speed: speed as f32,
                roofed: false,
            };
            rig.update(&subject, |_, _| 1.0, screens, dt as f32);
            let eye = rig.camera(&subject).position;
            assert!(!inside(eye), "{eye}");
            let (middle, out) = rig.behind(&subject, DVec3::ZERO);
            plain += usize::from(inside(middle + out));
            let at = eye - subject.position;
            if let Some(b) = before {
                assert!(at.distance(b) / dt < 6.0, "{b} to {at}");
            }
            before = Some(at);
        }
        assert!(plain > 60, "{plain}");
    }

    #[test]
    fn the_camera_stays_calm_beside_the_bays() {
        let specs = rtd_core::assets::vehicle_specs().unwrap();
        let spec = specs.iter().find(|s| s.id.starts_with("mci")).unwrap();
        let subject = Subject {
            spec,
            position: DVec3::ZERO,
            orientation: DQuat::IDENTITY,
            acceleration: Vec3::ZERO,
            speed: 0.0,
            roofed: false,
        };
        for fps in [30, 45, 60] {
            let dt = 1.0 / f64::from(fps);
            let mut rig = Rig::default();
            let mut before: Option<DVec3> = None;
            for i in 0..40 * fps {
                // Goes 3 m to a bag on the curb and back, five times, with a
                // pause after each.
                let t = f64::from(i) * dt;
                let share = 1.0 - ((t % 8.0 / 3.0) - 1.0).abs().min(1.0);
                let feet = DVec3::new(-6.0 - 1.0 * share, -2.1 - 2.8 * share, 0.0);
                let on_foot = OnFoot {
                    feet: feet.with_z(if share > 0.4 { 0.15 } else { 0.0 }),
                    lifts: t % 8.0 < 6.0,
                    bags: t < 38.0,
                    berth: 2.2,
                    look: std::f32::consts::PI,
                };
                rig.follow_foot(Some(on_foot), &subject, dt as f32);
                let eye = rig.camera(&subject).position;
                assert!(eye.y < -1.6, "{eye}");
                if let Some(b) = before {
                    let speed = eye.distance(b) / dt;
                    assert!(speed < 3.5, "{speed} m/s after {t} s at {fps}");
                    assert!((eye.z - b.z).abs() / dt < 1.0, "after {t} s at {fps}");
                }
                if (4.0..38.0).contains(&t) {
                    assert!(rig.step.back.0 > 0.98, "comes forward after {t} s");
                }
                before = Some(eye);
            }
        }
    }

    #[test]
    fn walls_stop_the_view() {
        let wall = |x: f64, top: f64| Obstacle {
            a: DVec2::new(x, -5.0),
            b: DVec2::new(x, 5.0),
            radius: 0.1,
            z: (0.0, top),
            kind: ObstacleKind::Building,
        };
        let (from, to) = (DVec3::Z * 1.7, DVec3::new(10.0, 0.0, 1.7));
        let share = open(&wall(6.0, 3.0), from, to);
        assert!((share - 0.54).abs() < 0.02, "{share}");
        assert_eq!(open(&wall(6.0, 1.0), from, to), 1.0);
        assert_eq!(open(&wall(-0.3, 3.0), from, to), 1.0);
        assert!(open(&wall(0.4, 3.0), from, to) < 0.03);
    }
}
