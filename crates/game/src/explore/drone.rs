//! How the drone flies.

use glam::{DVec2, DVec3};
use rtd_render::Camera;

use crate::show::shots::heading;

/// Meters per second beside the ground, and what comes on top at `KNEE` meters
/// of height.  From there on, the speed grows more slowly.
const SLOWEST: f64 = 6.0;
const FASTER: f64 = 39.0;
const KNEE: f64 = 60.0;
/// The most, however high and for however long.
const TOP: f64 = 350.0;
/// Multiplies the speed on demand, at once, and after `BUILD` seconds.
const FAST: f64 = 5.5;
const FASTEST: f64 = 9.0;
const BUILD: f64 = 6.0;
const SLOW: f64 = 0.15;
/// Share of the speed at which the drone climbs and sinks.
const CLIMB: f64 = 0.6;
/// How quickly the speed follows the sticks, per second.
const EASE: f64 = 3.2;
/// Radians per second at full deflection.
const TURN: f64 = 1.1;
/// How quickly the turn follows the sticks and the mouse, per second.
const PAN: f64 = 6.0;
const AIM: f64 = 16.0;
/// Radians which the camera tilts down and up.
const TILT: (f64, f64) = (-1.5, 0.7);
/// Speed at which the drone may approach a limit, per meter of the gap.
pub const YIELD: f64 = 1.6;
/// Strongest lens.
pub const LENS: f64 = 4.0;

/// What the player asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wish {
    /// Forward, left, and up, from -1 to 1.
    pub go: DVec3,
    /// Left and up, from -1 to 1.
    pub turn: DVec2,
    /// Radians left and up.
    pub aim: DVec2,
    /// From 0 to 1.
    pub fast: f64,
    pub slow: f64,
    /// Steps of the lens, positive to come closer.
    pub zoom: f64,
}

/// Something which the drone keeps away from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    /// Unit vector from there to the drone.
    pub away: DVec3,
    /// Meters left; negative on the wrong side.
    pub gap: f64,
    /// Speed at which the drone may come closer, per meter of the gap.
    pub rate: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Drone {
    pub position: DVec3,
    /// Radians to the left of east, and above the horizon.
    pub yaw: f64,
    pub pitch: f64,
    velocity: DVec3,
    /// What the velocity follows, which starts and stops the drone gently.
    push: DVec3,
    /// What the wish to be fast adds to a factor of 1, and seconds since then.
    rush: f64,
    held: f64,
    spin: DVec2,
    /// What is left to turn for the mouse.
    aim: DVec2,
    /// The logarithm of the magnification, now and wanted.
    lens: (f64, f64),
}

impl Drone {
    pub fn new(position: DVec3, yaw: f64, pitch: f64) -> Self {
        Self {
            position,
            yaw,
            pitch,
            ..Self::default()
        }
    }

    pub fn velocity(&self) -> DVec3 {
        self.velocity
    }

    /// Magnification which the lens turns to.
    pub fn zoom(&self) -> f64 {
        self.lens.1.exp()
    }

    pub fn set_zoom(&mut self, zoom: f64) {
        self.lens.1 = zoom.clamp(1.0, LENS).ln();
    }

    /// Stops at once.
    pub fn halt(&mut self) {
        (self.velocity, self.push) = (DVec3::ZERO, DVec3::ZERO);
        (self.rush, self.held) = (0.0, 0.0);
        (self.spin, self.aim) = (DVec2::ZERO, DVec2::ZERO);
    }

    /// `height` is in meters above the ground.
    pub fn step(&mut self, wish: &Wish, height: f64, limits: &[Limit], dt: f64) {
        let ease = |rate: f64| 1.0 - (-rate * dt).exp();
        // A close view needs a finer aim.
        let zoom = self.lens.0.exp();
        self.spin += (wish.turn * TURN / zoom - self.spin) * ease(PAN);
        self.aim += wish.aim / zoom;
        let aimed = self.aim * ease(AIM);
        self.aim -= aimed;
        let turned = self.spin * dt + aimed;
        self.yaw += turned.x;
        self.pitch = (self.pitch + turned.y).clamp(TILT.0, TILT.1);
        self.lens.1 = (self.lens.1 + wish.zoom * 0.1).clamp(0.0, LENS.ln());
        self.lens.0 += (self.lens.1 - self.lens.0) * ease(8.0);

        let moving = wish.fast > 0.0 && wish.go != DVec3::ZERO;
        self.held = if moving { self.held + dt } else { 0.0 };
        let most = FAST + (FASTEST - FAST) * (self.held / BUILD).min(1.0);
        let rush = wish.fast * (most - 1.0);
        let rate = if rush > self.rush { 2.0 } else { 4.0 };
        self.rush += (rush - self.rush) * ease(rate);
        let pace = (1.0 + self.rush) * (1.0 - wish.slow * (1.0 - SLOW));
        let speed = (cruise(height) * pace).min(TOP);
        let ahead = DVec2::from_angle(self.yaw);
        let level = (ahead * wish.go.x + ahead.perp() * wish.go.y).clamp_length_max(1.0);
        let goal = level.extend(wish.go.z * CLIMB) * speed;
        self.push += (goal - self.push) * ease(EASE);
        self.velocity += (self.push - self.velocity) * ease(EASE);
        for l in limits {
            let toward = -self.velocity.dot(l.away);
            let most = l.gap * l.rate;
            if toward > most {
                self.velocity += l.away * (toward - most);
            }
        }
        self.position += self.velocity * dt;
    }

    /// `field_of_view` is vertical, in degrees, without zoom.
    pub fn camera(&self, field_of_view: f32) -> Camera {
        let half = (f64::from(field_of_view).to_radians() / 2.0).tan() / self.lens.0.exp();
        Camera {
            position: self.position,
            rotation: heading(self.yaw, self.pitch).as_quat(),
            fov_y: (2.0 * half.atan()) as f32,
            near: 0.3,
            ..Camera::default()
        }
    }
}

/// Meters per second at `height`, when the player asks for no other speed.
fn cruise(height: f64) -> f64 {
    let x = height.max(0.0) / KNEE;
    SLOWEST + FASTER * if x < 1.0 { x } else { x.sqrt() }
}

#[cfg(test)]
mod tests {
    use super::super::limits;
    use super::*;

    const DT: f64 = 1.0 / 60.0;

    fn forward() -> Wish {
        Wish {
            go: DVec3::X,
            ..Wish::default()
        }
    }

    #[test]
    fn starts_and_stops_without_a_jerk() {
        let mut d = Drone::default();
        let (mut last, mut rate) = (0.0, 0.0f64);
        for i in 0..600 {
            let wish = if i < 300 { forward() } else { Wish::default() };
            d.step(&wish, 100.0, &[], DT);
            let gain = (d.velocity().length() - last) / DT;
            let jerk = (gain - rate).abs() / DT;
            assert!(jerk < cruise(100.0) * 11.0, "jerk at step {i}");
            (last, rate) = (d.velocity().length(), gain);
        }
        assert!(last < 0.1);
    }

    #[test]
    fn slows_down_before_a_wall_and_slides_along() {
        let mut d = Drone::default();
        let fast = Wish {
            go: DVec3::new(1.0, 0.5, 0.0),
            fast: 1.0,
            ..Wish::default()
        };
        for _ in 0..1800 {
            let gap = 2000.0 - d.position.x;
            let wall = Limit {
                away: DVec3::NEG_X,
                gap,
                rate: YIELD,
            };
            // Walls farther away do not count.
            let near = gap < limits::walls(d.velocity());
            let walls = if near { &[wall][..] } else { &[] };
            d.step(&fast, 200.0, walls, DT);
            assert!(d.position.x < 2000.0);
        }
        assert!(d.position.x > 1999.0 && d.position.y > 2000.0);
    }

    #[test]
    fn rises_with_the_ground() {
        let mut d = Drone::new(DVec3::Z * 1.6, 0.0, 0.0);
        for _ in 0..1200 {
            // A steep street.
            let ground = d.position.x * 0.12;
            let floor = Limit {
                away: DVec3::Z,
                gap: d.position.z - ground - 1.6,
                rate: YIELD,
            };
            d.step(&forward(), 1.6, &[floor], DT);
            assert!(d.position.z > ground + 0.9);
        }
        assert!(d.position.x > 100.0);
    }

    #[test]
    fn climbs_over_the_foothills_at_top_speed() {
        // Level for 3 km, and then as steep as the Flatirons.
        let land = |p: DVec2| ((p.x - 3000.0) * 0.8).clamp(0.0, 900.0);
        let mut d = Drone::new(DVec3::Z * 60.0, 0.0, 0.0);
        let fast = Wish {
            fast: 1.0,
            ..forward()
        };
        let mut most = 0.0f64;
        for _ in 0..1800 {
            let height = d.position.z - land(d.position.truncate());
            most = most.max(d.velocity().length());
            let ahead = limits::rising(d.position, d.velocity(), land);
            d.step(&fast, height, &ahead.collect::<Vec<_>>(), DT);
            assert!(d.position.z > land(d.position.truncate()) + 1.0);
        }
        assert!(most > 0.9 * TOP && d.position.x > 4500.0);
    }
}
