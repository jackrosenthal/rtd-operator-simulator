//! Where the player looks from.

use glam::{DQuat, DVec2, DVec3, EulerRot, Quat, Vec3};
use rtd_core::vehicle::VehicleSpec;
use rtd_core::world::LineKind;
use rtd_render::Camera;
use rtd_world::{Obstacle, ObstacleKind};

/// Highest place for a camera under a roof, in meters above the pavement.
/// The ceiling at Boulder Junction is the lowest, 4.05 m up.
const UNDER: f64 = 3.6;
/// Meters which the outside cameras keep to a wall.
const APART: f64 = 0.5;
/// Least meters from the follow camera to the middle of the vehicle.
const NEAREST: f64 = 3.0;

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
    /// Share of the way from the eyes of the operator on foot to behind the
    /// shoulder.
    back: f32,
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
    /// The operator's eye in a modeled cab.
    pub eye: Option<Vec3>,
    /// A rider's eye, and the direction the rider looks.
    pub rider: Option<(Vec3, f32)>,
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
            back: 0.0,
            curb: None,
            look: None,
            mirror: None,
            turn: (0.0, 0.0),
            rock: Vec3::ZERO,
            lean: Vec3::ZERO,
            heading: None,
            under: 0.0,
            open: None,
            eye: None,
            rider: None,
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
            Mode::Seat | Mode::Passenger => {
                self.yaw = (self.yaw + left).clamp(-2.6, 2.6);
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
    /// `lifts` is set.  `outside` keeps a point out of the vehicle.
    pub fn follow_foot(
        &mut self,
        feet: Option<DVec3>,
        lifts: bool,
        outside: impl Fn(DVec3) -> DVec3,
        subject: &Subject<'_>,
        dt: f32,
    ) {
        match feet {
            Some(p) => {
                if self.mode != Mode::Walk {
                    self.mode = Mode::Walk;
                    let heading = subject.heading() + std::f64::consts::PI;
                    (self.free.1, self.free.2) = (heading as f32, -0.1);
                }
                let goal = if lifts { 1.0 } else { 0.0 };
                self.back += (goal - self.back) * (1.0 - (-4.0 * dt).exp());
                let eyes = p + DVec3::Z * 1.68;
                let (sin, cos) = f64::from(self.free.1).sin_cos();
                let behind = DVec3::new(sin - 2.4 * cos, -cos - 2.4 * sin, 0.15);
                self.free.0 = outside(eyes + behind * f64::from(self.back));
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
        (self.yaw, self.pitch, self.zoom) = (0.0, -0.06, 1.0);
    }

    /// `open` returns the share of a line which walls leave open, from the
    /// first point.
    pub fn update(&mut self, subject: &Subject<'_>, open: impl Fn(DVec3, DVec3) -> f64, dt: f32) {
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
            let (middle, out) = self.behind(subject);
            let goal = open(middle, middle + out);
            let before = self.open.unwrap_or(goal);
            let rate = if goal < before { 12.0 } else { 1.5 };
            self.open = Some(before + (goal - before) * f64::from(ease(rate)));
        }
    }

    /// The point which the follow camera looks at, and the way from there to
    /// the camera where no wall stands.
    fn behind(&self, subject: &Subject<'_>) -> (DVec3, DVec3) {
        let heading = self.heading.unwrap_or_else(|| subject.heading());
        // Cars would hide the first one from straight behind.
        let (aside, up) = if crate::sim::is_rail(subject.spec.class) {
            (0.55, 0.1)
        } else {
            (0.0, 0.0)
        };
        let around = heading + std::f64::consts::PI + f64::from(self.orbit.0) + aside;
        let length = f64::from(subject.spec.length.min(18.0));
        let middle =
            subject.position - subject.orientation * DVec3::X * length * 0.45 + DVec3::Z * 1.9;
        let reach = f64::from(self.orbit.2) + length * 0.3;
        let lift = f64::from(self.orbit.1) + up;
        let low = ((subject.position.z + UNDER - middle.z) / reach).clamp(0.0, 1.0);
        let lift = lift + (lift.min(low.asin()) - lift) * self.under;
        let out = DVec2::from_angle(around).extend(0.0) * lift.cos() + DVec3::Z * lift.sin();
        (middle, out * reach)
    }

    pub fn camera(&self, subject: &Subject<'_>) -> Camera {
        let mut c = match self.mode {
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
                let (middle, out) = self.behind(subject);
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
    use super::*;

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
