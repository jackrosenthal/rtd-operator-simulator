//! A camera which the player turns around a vehicle, in the vehicle's
//! coordinates: x forward from the front, y to the left, and z up.

use glam::{DQuat, DVec3};

use super::shots::heading;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Angle {
    #[default]
    Whole,
    Front,
    Side,
    Rear,
    Door,
    Seat,
}

impl Angle {
    pub const ALL: [(Angle, &str); 6] = [
        (Angle::Whole, "Overview"),
        (Angle::Front, "Front"),
        (Angle::Side, "Side"),
        (Angle::Rear, "Rear"),
        (Angle::Door, "Door"),
        (Angle::Seat, "Operator's seat"),
    ];

    /// The angle `step` places farther in the list.
    pub fn next(self, step: i32) -> Self {
        let i = Self::ALL.iter().position(|a| a.0 == self).unwrap_or(0);
        Self::ALL[(i as i32 + step).rem_euclid(Self::ALL.len() as i32) as usize].0
    }
}

/// The size of what stands there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// Of a bus, or of one car.
    pub length: f64,
    pub cars: usize,
    pub width: f64,
    pub height: f64,
    /// Meters from the front back to the middle of the first door.
    pub door: f64,
}

/// The picture, and the part which no menu covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub aspect: f64,
    /// Left, bottom, right, and top, from -1 to 1.
    pub free: [f64; 4],
}

/// Half of the vertical field of view, as a tangent: 36 degrees in all.
pub const LENS: f64 = 0.325;
/// Meters which the camera keeps to the body.
const APART: f64 = 0.9;
const STEEPEST: f64 = 1.15;
const LOWEST: f64 = -0.06;

/// Yaw to the left of the front, pitch, the logarithm of the distance, and the
/// middle of the picture.
type Aim = [f64; 6];

pub struct Orbit {
    pub angle: Angle,
    /// What the player added to the angle.
    turned: [f64; 2],
    zoom: f64,
    now: Option<Aim>,
    rate: Aim,
    /// Whether the player turns the camera at the moment.
    held: bool,
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            angle: Angle::default(),
            turned: [0.0; 2],
            zoom: 1.0,
            now: None,
            rate: [0.0; 6],
            held: false,
        }
    }
}

struct Goal {
    yaw: f64,
    pitch: f64,
    lo: DVec3,
    hi: DVec3,
}

impl Goal {
    fn of(angle: Angle, b: &Body) -> Self {
        let half = b.width / 2.0;
        let part = |from: f64, to: f64| {
            (
                DVec3::new(-to, -half, 0.0),
                DVec3::new(-from, half, b.height),
            )
        };
        let total = b.length * b.cars as f64;
        let (yaw, pitch, (lo, hi)) = match angle {
            Angle::Whole | Angle::Seat => (-36f64, 7f64, part(0.0, b.length)),
            Angle::Front => (-9.0, 3.0, part(0.0, 2.0)),
            Angle::Side => (-90.0, 2.0, part(0.0, b.length)),
            Angle::Rear => (-158.0, 5.0, part(total - 4.0, total)),
            Angle::Door => (
                -62.0,
                4.0,
                (
                    DVec3::new(-b.door - 1.3, -half - 0.6, 0.0),
                    DVec3::new(-b.door + 1.3, -half + 0.3, 2.7),
                ),
            ),
        };
        Self {
            yaw: yaw.to_radians(),
            pitch: pitch.to_radians(),
            lo,
            hi,
        }
    }
}

fn direction(yaw: f64, pitch: f64) -> DVec3 {
    let (s, c) = yaw.sin_cos();
    DVec3::new(c * pitch.cos(), s * pitch.cos(), pitch.sin())
}

/// Eye and rotation which show the target in the middle of the free part.
fn place(aim: &Aim, frame: &Frame) -> (DVec3, DQuat) {
    let [yaw, pitch, reach, x, y, z] = *aim;
    let eye = DVec3::new(x, y, z) + direction(yaw, pitch) * reach.exp();
    let [l, b, r, t] = frame.free;
    let aside = ((l + r) / 2.0 * LENS * frame.aspect).atan();
    let above = ((b + t) / 2.0 * LENS).atan();
    let back = yaw + std::f64::consts::PI;
    (eye, heading(back + aside, -pitch - above))
}

/// Whether the free part of the picture holds the whole box.
fn holds(aim: &Aim, frame: &Frame, lo: DVec3, hi: DVec3) -> bool {
    let (eye, turn) = place(aim, frame);
    let [l, b, r, t] = frame.free;
    let (middle, half) = (
        ((l + r) / 2.0, (b + t) / 2.0),
        ((r - l) / 2.0, (t - b) / 2.0),
    );
    (0..8).all(|i| {
        let pick = |bit: i32, a: f64, b: f64| if i & bit == 0 { a } else { b };
        let corner = DVec3::new(
            pick(1, lo.x, hi.x),
            pick(2, lo.y, hi.y),
            pick(4, lo.z, hi.z),
        );
        let v = turn.inverse() * (corner - eye);
        let x = -v.y / (v.x * LENS * frame.aspect);
        let y = v.z / (v.x * LENS);
        v.x > 0.3 && (x - middle.0).abs() < half.0 * 0.94 && (y - middle.1).abs() < half.1 * 0.94
    })
}

/// Meters from `from`, inside of the box, to the box's face in a direction.
fn leaves(from: DVec3, way: DVec3, lo: DVec3, hi: DVec3) -> f64 {
    let axis = |p: f64, d: f64, lo: f64, hi: f64| {
        if d.abs() < 1e-9 {
            f64::INFINITY
        } else {
            ((if d > 0.0 { hi } else { lo }) - p) / d
        }
    };
    axis(from.x, way.x, lo.x, hi.x)
        .min(axis(from.y, way.y, lo.y, hi.y))
        .min(axis(from.z, way.z, lo.z, hi.z))
        .max(0.0)
}

impl Orbit {
    pub fn view(&mut self, angle: Angle) {
        // The shortest way around, however far the player turned.
        let full = std::f64::consts::TAU;
        if let Some(now) = &mut self.now {
            now[0] = (now[0] + full / 2.0).rem_euclid(full) - full / 2.0;
        }
        self.angle = angle;
        self.turned = [0.0; 2];
        self.zoom = 1.0;
    }

    /// Follows a pointer which drags the picture to the right and down, in
    /// radians.
    pub fn turn(&mut self, right: f64, down: f64) {
        self.turned[0] += if self.angle == Angle::Seat {
            right
        } else {
            -right
        };
        self.turned[1] += down;
        self.held = true;
    }

    /// Scales the distance.
    pub fn zoom(&mut self, by: f64) {
        self.zoom = (self.zoom * by).clamp(0.15, 1.7);
    }

    /// Moves toward the goal.  `clear` tells how much of the way between two
    /// points is open, from 0 to 1.
    pub fn step(
        &mut self,
        body: &Body,
        frame: &Frame,
        clear: impl Fn(DVec3, DVec3) -> f64,
        dt: f64,
    ) {
        if self.angle == Angle::Seat {
            self.held = false;
            self.turned[0] = self.turned[0].clamp(-2.6, 2.6);
            self.turned[1] = self.turned[1].clamp(-1.0, 0.8);
            return;
        }
        let g = Goal::of(self.angle, body);
        let pitch = (g.pitch + self.turned[1]).clamp(LOWEST, STEEPEST);
        self.turned[1] = pitch - g.pitch;
        let yaw = g.yaw + self.turned[0];
        let target = (g.lo + g.hi) / 2.0;
        let way = direction(yaw, pitch);
        let half = DVec3::new(0.0, body.width / 2.0, 0.0) + APART;
        let nearest = leaves(
            target,
            way,
            DVec3::new(-body.length * body.cars as f64, 0.0, 0.0) - half,
            DVec3::new(0.0, 0.0, body.height) + half,
        );
        let aim = |reach: f64| [yaw, pitch, reach.ln(), target.x, target.y, target.z];
        let mut reach = nearest.max(1.0);
        while reach < 120.0 && !holds(&aim(reach), frame, g.lo, g.hi) {
            reach *= 1.04;
        }
        reach = (reach * self.zoom).max(nearest);
        let face = target + way * nearest;
        let open = clear(face, target + way * (reach + 0.5));
        reach = (nearest + (reach + 0.5 - nearest) * open - 0.5).clamp(nearest, reach);
        let goal = aim(reach);
        let Some(now) = &mut self.now else {
            self.now = Some(goal);
            return;
        };
        let pull = if std::mem::take(&mut self.held) {
            16.0
        } else {
            4.5
        };
        let fade = (-pull * dt).exp();
        for ((x, v), goal) in now.iter_mut().zip(&mut self.rate).zip(goal) {
            let off = *x - goal;
            let push = (*v + off * pull) * dt;
            *x = goal + (off + push) * fade;
            *v = (*v - push * pull) * fade;
        }
    }

    /// Eye and rotation.  In the seat, from the operator's `eye`.
    pub fn camera(&self, frame: &Frame, eye: Option<DVec3>) -> Option<(DVec3, DQuat, f64)> {
        if let Some(eye) = eye {
            let look = heading(self.turned[0], self.turned[1]);
            return Some((eye, look, 0.6 * self.zoom.clamp(0.3, 1.0)));
        }
        let (eye, turn) = place(self.now.as_ref()?, frame);
        Some((eye, turn, LENS))
    }

    /// Whether the picture still changes.
    pub fn moving(&self) -> bool {
        self.held || self.rate.iter().any(|v| v.abs() > 2e-3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUS: Body = Body {
        length: 12.4,
        cars: 1,
        width: 2.59,
        height: 3.0,
        door: 0.95,
    };

    #[test]
    fn the_free_part_of_every_window_shows_the_whole_bus() {
        for aspect in [0.8, 4.0 / 3.0, 16.0 / 9.0, 32.0 / 9.0] {
            let frame = Frame {
                aspect,
                free: [-0.95, -0.5, 0.4, 0.8],
            };
            for angle in [Angle::Whole, Angle::Side] {
                let mut o = Orbit::default();
                o.view(angle);
                o.step(&BUS, &frame, |_, _| 1.0, 0.1);
                let g = Goal::of(angle, &BUS);
                assert!(holds(&o.now.unwrap(), &frame, g.lo, g.hi), "{aspect}");
            }
        }
    }

    #[test]
    fn the_camera_stays_out_of_the_bus() {
        let frame = Frame {
            aspect: 1.8,
            free: [-1.0, -1.0, 1.0, 1.0],
        };
        let mut o = Orbit::default();
        o.zoom(0.0);
        for _ in 0..200 {
            o.turn(0.07, 0.0);
            o.step(&BUS, &frame, |_, _| 0.0, 1.0);
            let (eye, ..) = o.camera(&frame, None).unwrap();
            let inside = (-BUS.length..0.0).contains(&eye.x)
                && eye.y.abs() < BUS.width / 2.0
                && eye.z < BUS.height;
            assert!(!inside, "{eye}");
        }
    }
}
