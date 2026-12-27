//! The camera behind a racing bus.

use glam::{Quat, Vec2};
use rtd_race::body::Body;
use rtd_race::bus::{Bus, TOP, closest};
use rtd_race::wrap;
use rtd_render::Camera;

use super::pavement::Pavement;

/// Meters which the camera keeps to the edges of the course.
const INSIDE: f32 = 1.8;
/// Meters above the street.
const LIFT: f32 = 4.7;
/// Meters more to look over another bus which is in the way.
const OVER: f32 = 3.8;

/// What the player wants to see.
#[derive(Clone, Copy, Debug)]
pub struct Eyes {
    pub back: bool,
    /// Goes around the bus.
    pub around: bool,
    /// Vertical, in degrees.
    pub lens: f32,
}

#[derive(Default)]
pub struct Chase {
    begun: bool,
    yaw: f32,
    /// Height of the street below the camera.
    ground: f32,
    over: f32,
    /// Degrees which speed adds to the lens.
    wide: f32,
    /// Radians around the bus.
    turned: f32,
    clock: f32,
}

impl Chase {
    /// Places the camera anew.
    pub fn cut(&mut self) {
        *self = Self::default();
    }

    /// `others` are the middle lines of the other buses.
    pub fn step(
        &mut self,
        pave: &Pavement,
        bus: &Bus,
        body: &Body,
        others: impl Iterator<Item = (Vec2, Vec2)>,
        eyes: Eyes,
        dt: f32,
    ) -> Camera {
        let speed = bus.velocity.length();
        let mut goal = bus.heading;
        if speed > 3.0 && bus.speed() > 0.0 {
            goal += 0.55 * wrap(bus.velocity.to_angle() - bus.heading);
        }
        let ease = |rate: f32| {
            if self.begun {
                1.0 - (-rate * dt).exp()
            } else {
                1.0
            }
        };
        let (quick, slow) = (ease(6.0), ease(3.0));
        self.yaw = wrap(self.yaw + wrap(goal - self.yaw) * quick);
        let wide = 5.0 * (speed / TOP).min(1.0) + if bus.boost > 0.0 { 9.0 } else { 0.0 };
        self.wide += (wide - self.wide) * slow;
        self.turned = if eyes.around {
            self.turned + 0.3 * dt
        } else {
            0.0
        };
        self.clock += dt;

        let half = body.length / 2.0;
        let tail = body.tail.map_or(0.0, |t| t.length);
        let rear = half + tail;
        let mut yaw = self.yaw + self.turned;
        let mut away = rear + 7.4 + speed * 0.05;
        if eyes.back {
            yaw += std::f32::consts::PI;
            away = half + 7.5;
        }
        let way = Vec2::from_angle(yaw);
        let ahead = way.dot(pave.course.station(bus.along).forward).signum();
        let spot = bus.position - way * away;
        let (along, offset) = pave.course.locate(spot, bus.along - ahead * away);
        let s = pave.course.station(along);
        let offset = offset.clamp(-(s.right - INSIDE).max(0.0), (s.left - INSIDE).max(0.0));
        let ground = pave.height(along, offset);
        self.ground += (ground - self.ground) * quick;
        let end = if eyes.back { half } else { rear };
        let sight = (s.at(offset), bus.position - way * end);
        let gap = others
            .map(|o| closest(sight, o))
            .map(|(a, b)| a.distance(b) - body.radius)
            .fold(f32::INFINITY, f32::min);
        let over = OVER * (1.5 - gap).clamp(0.0, 1.0);
        self.over += (over - self.over) * slow;
        self.begun = true;
        let shake = (bus.blow * 0.012).min(0.12);
        let shake = Vec2::new(
            (self.clock * 61.0).sin() * shake,
            (self.clock * 47.0).sin() * shake,
        );
        let position = pave.world(
            s.at(offset) + shake,
            self.ground + LIFT + self.over + shake.x,
        );
        let aim = bus.position + way * if eyes.back { -rear * 0.4 } else { half + 3.0 };
        let aim = pave.world(aim, pave.under(bus.position, bus.along) + 1.7);
        let look = (aim - position).as_vec3();
        let pitch = look.z.atan2(look.truncate().length());
        let rotation = Quat::from_rotation_z(look.y.atan2(look.x)) * Quat::from_rotation_y(-pitch);
        Camera {
            position,
            rotation,
            fov_y: (eyes.lens + self.wide).clamp(30.0, 100.0).to_radians(),
            near: 0.2,
            ..Camera::default()
        }
    }
}
