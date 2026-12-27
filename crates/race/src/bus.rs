//! How a racing bus handles: heavy, quick to recover, and fond of sliding.

use std::f32::consts::FRAC_PI_2;

use glam::Vec2;
use serde::{Deserialize, Serialize};

use crate::body::Body;
use crate::course::Course;
use crate::{DT, wrap};

/// Meters per second: at full power, with a boost, and after a cone.
pub const TOP: f32 = 25.0;
const BOOSTED: f32 = 34.0;
const SLOWED: f32 = 13.0;
const REVERSE: f32 = 7.0;
/// Meters per second squared.
const POWER: f32 = 12.0;
const KICK: f32 = 17.0;
const BRAKE: f32 = 20.0;
const COAST: f32 = 2.5;
/// Sideways acceleration in a turn, and in a slide.
const GRIP: f32 = 13.5;
const LOOSE: f32 = 21.0;
/// Radius of the tightest turn at a crawl.
const CIRCLE: f32 = 10.0;
/// How fast sideways motion dies, per second.
const BITE: f32 = 7.0;
const GLIDE: f32 = 2.6;
/// Slowest slide.
const SLIDE: f32 = 9.0;
/// Seconds of sliding for each level of charge, and seconds of boost.
pub const LEVELS: [f32; 3] = [0.8, 1.7, 2.8];
const BOOSTS: [f32; 3] = [0.7, 1.3, 2.1];
/// Seconds without progress, though the player tries, after which the bus
/// returns to the middle of the street.
const STUCK: f32 = 2.5;
/// Seconds during which others pass through a bus which returned.
const GHOST: f32 = 2.0;
/// Meters beyond the edge which only a mistake can reach.
const LOST: f32 = 6.0;
/// Largest angle between the sections.
const FOLD: f32 = 0.95;

/// What a player holds down, as sent over the network.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Controls {
    /// Positive to the left.
    pub steer: i8,
    /// Positive to go, and negative to brake.
    pub pedal: i8,
    pub buttons: u8,
}

impl Controls {
    pub const SLIDE: u8 = 1;
    pub const PICKUP: u8 = 2;
    pub const RETURN: u8 = 4;

    /// From -1 to 1.
    pub fn new(steer: f32, pedal: f32, buttons: u8) -> Self {
        let whole = |v: f32| (v.clamp(-1.0, 1.0) * 127.0) as i8;
        Self {
            steer: whole(steer),
            pedal: whole(pedal),
            buttons,
        }
    }

    pub fn steer(self) -> f32 {
        f32::from(self.steer.max(-127)) / 127.0
    }

    pub fn pedal(self) -> f32 {
        f32::from(self.pedal.max(-127)) / 127.0
    }

    pub fn holds(self, button: u8) -> bool {
        self.buttons & button != 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bus {
    /// Center of the body, or of the section ahead of the joint.
    pub position: Vec2,
    pub velocity: Vec2,
    pub heading: f32,
    /// Heading of the section behind the joint.
    pub tail: f32,
    /// Radians per second.
    pub spin: f32,
    /// Wheels, from -1 to 1 for left.
    pub steer: f32,
    /// Side of a slide: 1 for left, -1 for right, 0 for none.
    pub slide: i8,
    /// Whether the button of a slide was down in the last step.
    pub held: bool,
    /// Seconds of sliding.
    pub charge: f32,
    /// Seconds left.
    pub boost: f32,
    pub slowed: f32,
    pub ghost: f32,
    /// Seconds without progress.
    pub stuck: f32,
    /// Meters along the course, over all laps.  Negative before the start.
    pub along: f32,
    /// Meters to the left of the middle.
    pub offset: f32,
    /// Meters per second of the latest blow, which fades.
    pub blow: f32,
}

impl Bus {
    pub fn placed(position: Vec2, heading: f32, along: f32) -> Self {
        Self {
            position,
            heading,
            tail: heading,
            along,
            ..Self::default()
        }
    }

    pub fn forward(&self) -> Vec2 {
        Vec2::from_angle(self.heading)
    }

    /// Meters per second ahead.
    pub fn speed(&self) -> f32 {
        self.velocity.dot(self.forward())
    }

    /// Levels of boost which the slide has earned.
    pub fn level(&self) -> usize {
        LEVELS.iter().filter(|&&s| self.charge >= s).count()
    }

    pub fn joint(&self, body: &Body) -> Vec2 {
        self.position - self.forward() * body.length / 2.0
    }

    /// The line in the middle of each section, from the front to the rear.
    pub fn spines(&self, body: &Body) -> [Option<(Vec2, Vec2)>; 2] {
        let reach = self.forward() * body.half();
        let tail = body.tail.map(|t| {
            let back = -Vec2::from_angle(self.tail);
            let joint = self.joint(body);
            (joint, joint + back * (t.length - body.radius))
        });
        [Some((self.position + reach, self.position - reach)), tail]
    }

    pub fn finite(&self) -> bool {
        let small = |v: f32, limit: f32| v.is_finite() && v.abs() <= limit;
        [self.position.x, self.position.y]
            .into_iter()
            .all(|v| small(v, 1e4))
            && [self.velocity.x, self.velocity.y, self.spin, self.blow]
                .into_iter()
                .all(|v| small(v, 200.0))
            && [self.heading, self.tail, self.steer, self.offset]
                .into_iter()
                .all(|v| small(v, 100.0))
            && [
                self.charge,
                self.boost,
                self.slowed,
                self.ghost,
                self.stuck,
                self.along,
            ]
            .into_iter()
            .all(|v| small(v, 1e5))
            && (-1..=1).contains(&self.slide)
    }

    /// Puts the bus back into the middle of the street.
    pub fn restore(&mut self, course: &Course) {
        let s = course.station(self.along);
        *self = Self {
            velocity: s.forward * 5.0,
            ghost: GHOST,
            held: self.held,
            ..Self::placed(s.middle, s.forward.to_angle(), self.along)
        };
    }

    pub fn step(&mut self, body: &Body, controls: Controls, course: &Course) {
        for t in [&mut self.boost, &mut self.slowed, &mut self.ghost] {
            *t = (*t - DT).max(0.0);
        }
        self.blow *= 1.0 - 6.0 * DT;
        let (steer, pedal) = (controls.steer(), controls.pedal());
        self.steer += (steer - self.steer).clamp(-7.0 * DT, 7.0 * DT);
        self.slip(controls);
        let speed = self.speed();
        let mut ahead = speed + self.push(body, pedal, speed) * DT;
        if pedal == 0.0 && speed.abs() < 0.2 {
            ahead = 0.0;
        }
        let forward = self.forward();
        let mut aside = self.velocity.dot(forward.perp());
        let bite = if self.slide == 0 { BITE } else { GLIDE };
        let lost = aside * (1.0 - (-bite * DT).exp());
        aside -= lost;
        // The wheels turn part of the sideways motion into speed.
        if ahead > 2.0 {
            ahead = (ahead * ahead + 0.7 * lost.abs() * aside.abs() * 2.0).sqrt();
        }
        self.velocity = forward * ahead + forward.perp() * aside;

        let quick = if self.slide == 0 { 9.0 } else { 6.0 };
        let turn = self.turn(ahead);
        self.spin += (turn - self.spin) * (1.0 - (-quick * DT).exp());
        self.heading = wrap(self.heading + self.spin * DT);
        self.position += self.velocity * DT;
        self.trail(body);
        self.walls(body, course);

        let (along, offset) = course.locate(self.position, self.along);
        (self.along, self.offset) = (along, offset);
        let s = course.station(along);
        let lost = offset > s.left + LOST || offset < -s.right - LOST;
        let tries = pedal.abs() > 0.3 && self.velocity.length() < 1.5;
        self.stuck = if tries { self.stuck + DT } else { 0.0 };
        if lost || self.stuck > STUCK {
            self.restore(course);
        }
    }

    /// Starts, charges, and ends a slide.
    fn slip(&mut self, controls: Controls) {
        let (steer, held) = (controls.steer(), controls.holds(Controls::SLIDE));
        let speed = self.speed();
        if self.slide == 0 {
            if held && steer.abs() > 0.25 && speed > SLIDE {
                self.slide = if steer > 0.0 { 1 } else { -1 };
                self.charge = 0.0;
            }
        } else if !held {
            if let Some(level) = self.level().checked_sub(1) {
                self.boost = self.boost.max(BOOSTS[level]);
            }
            (self.slide, self.charge) = (0, 0.0);
        } else if speed < SLIDE * 0.7 {
            (self.slide, self.charge) = (0, 0.0);
        } else {
            let into = steer * f32::from(self.slide);
            self.charge += DT * (0.75 + 0.35 * into);
        }
        self.held = held;
    }

    /// Acceleration ahead.
    fn push(&self, body: &Body, pedal: f32, speed: f32) -> f32 {
        let nimble = body.mass.powf(-0.3);
        let slowed = self.slowed > 0.0;
        if self.boost > 0.0 && !slowed && pedal >= 0.0 {
            return KICK * nimble * (1.0 - speed / BOOSTED);
        }
        let top = if slowed { SLOWED } else { TOP };
        if speed > top {
            return -(speed - top) * if slowed { 3.0 } else { 0.9 } - pedal.min(0.0).abs() * BRAKE;
        }
        if pedal > 0.0 {
            let start = if speed < 0.0 { BRAKE } else { 0.0 };
            return start + POWER * nimble * pedal * (1.0 - (speed / top).max(0.0).powi(2));
        }
        if pedal < 0.0 {
            return if speed > 0.5 {
                BRAKE * pedal
            } else {
                POWER * 0.6 * pedal * (1.0 + speed / REVERSE).max(0.0)
            };
        }
        -COAST * speed.clamp(-1.0, 1.0)
    }

    /// Radians per second which the wheels ask for.
    fn turn(&self, speed: f32) -> f32 {
        let fast = speed.abs().max(1.0);
        if self.slide == 0 {
            let most = (fast / CIRCLE).min(GRIP / fast);
            let rolls = (speed / 2.0).clamp(-1.0, 1.0);
            return self.steer * most * rolls;
        }
        let side = f32::from(self.slide);
        // Steering tightens or opens the slide.
        let share = 0.62 + 0.38 * self.steer * side;
        side * share * (LOOSE / fast).min(1.5)
    }

    /// Pulls the section behind the joint along.
    fn trail(&mut self, body: &Body) {
        let Some(t) = body.tail else {
            self.tail = self.heading;
            return;
        };
        let swing = self.forward().perp() * self.spin * body.length / 2.0;
        let pull = self.velocity - swing;
        let along = Vec2::from_angle(self.tail);
        let rate = along.perp_dot(pull) / t.axle;
        let bite = if self.slide == 0 { 1.0 } else { 0.6 };
        let tail = wrap(self.tail + rate * bite * DT - self.heading);
        self.tail = wrap(self.heading + tail.clamp(-FOLD, FOLD));
    }

    /// Keeps the bus between the edges of the course.
    fn walls(&mut self, body: &Body, course: &Course) {
        let half = body.half();
        for arm in [half, 0.0, -half] {
            let p = self.position + self.forward() * arm;
            let (along, offset) = course.locate(p, self.along + arm);
            let s = course.station(along);
            let side = if offset > 0.0 { 1.0 } else { -1.0 };
            let edge = if offset > 0.0 { s.left } else { s.right };
            let deep = offset.abs() - (edge - body.radius);
            if deep <= 0.0 {
                continue;
            }
            // Points away from the wall.
            let normal = s.side() * -side;
            self.position += normal * deep;
            let into = -self.velocity.dot(normal);
            // Rubs the bus straight.
            let askew = wrap(s.forward.to_angle() - self.heading);
            if askew.abs() < FRAC_PI_2 && arm != 0.0 {
                self.heading = wrap(self.heading + askew * (deep * 0.12).min(0.08));
            }
            if into <= 0.0 {
                continue;
            }
            self.velocity += normal * into * 1.3;
            let slide = s.forward * self.velocity.dot(s.forward);
            self.velocity -= slide * (into * 0.012).min(0.2);
            if askew.abs() < FRAC_PI_2 {
                self.spin += askew.signum() * (into * 0.05 * arm.abs() / half.max(1.0)).min(0.6);
            }
            self.blow = self.blow.max(into);
            if into > 6.0 {
                (self.slide, self.charge) = (0, 0.0);
            }
        }
        let Some(t) = body.tail else { return };
        let end = self.joint(body) - Vec2::from_angle(self.tail) * (t.length - body.radius);
        let (along, offset) = course.locate(end, self.along - body.length / 2.0 - t.length);
        let s = course.station(along);
        let edge = if offset > 0.0 { s.left } else { s.right };
        let deep = offset.abs() - (edge - body.radius);
        if deep > 0.0 {
            let turn = (deep / t.length).min(0.2) * offset.signum();
            // A rear end too far to the left has to swing to the right.
            let tail = wrap(self.tail + turn - self.heading);
            self.tail = wrap(self.heading + tail.clamp(-FOLD, FOLD));
        }
    }
}

/// Closest points of two lines.
pub fn closest(a: (Vec2, Vec2), b: (Vec2, Vec2)) -> (Vec2, Vec2) {
    let onto = |p: Vec2, l: (Vec2, Vec2)| {
        let d = l.1 - l.0;
        l.0 + d * ((p - l.0).dot(d) / d.length_squared().max(1e-6)).clamp(0.0, 1.0)
    };
    let (da, db) = (a.1 - a.0, b.1 - b.0);
    let cross = da.perp_dot(db);
    if cross.abs() > 1e-4 {
        let (t, u) = (
            (b.0 - a.0).perp_dot(db) / cross,
            (b.0 - a.0).perp_dot(da) / cross,
        );
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            let p = a.0 + da * t;
            return (p, p);
        }
    }
    let ends = [
        (a.0, onto(a.0, b)),
        (a.1, onto(a.1, b)),
        (onto(b.0, a), b.0),
        (onto(b.1, a), b.1),
    ];
    let far = |e: &(Vec2, Vec2)| e.0.distance_squared(e.1);
    ends.into_iter()
        .min_by(|x, y| far(x).total_cmp(&far(y)))
        .unwrap_or((a.0, b.0))
}

/// Meters between a point and the bus's middle line.
pub fn distance(bus: &Bus, body: &Body, p: Vec2) -> f32 {
    let spines = bus.spines(body);
    let all = spines.into_iter().flatten();
    all.map(|s| {
        let (a, b) = closest(s, (p, p + Vec2::splat(1e-3)));
        a.distance(b)
    })
    .fold(f32::INFINITY, f32::min)
}

/// Bounces two buses off each other.
pub fn bump(a: (&mut Bus, &Body), b: (&mut Bus, &Body)) {
    /// Bounce, and the least speed at which two buses part.
    const BOUNCE: f32 = 0.55;
    const PART: f32 = 1.6;
    let ((bus_a, body_a), (bus_b, body_b)) = (a, b);
    if bus_a.ghost > 0.0 || bus_b.ghost > 0.0 {
        return;
    }
    let reach = |b: &Body| b.length + b.tail.map_or(0.0, |t| t.length * 2.0);
    let far = (reach(body_a) + reach(body_b)) / 2.0 + 3.0;
    if bus_a.position.distance_squared(bus_b.position) > far * far {
        return;
    }
    let mut worst: Option<(f32, Vec2, Vec2)> = None;
    for sa in bus_a.spines(body_a).into_iter().flatten() {
        for sb in bus_b.spines(body_b).into_iter().flatten() {
            let (p, q) = closest(sa, sb);
            let deep = body_a.radius + body_b.radius - p.distance(q);
            if deep > 0.0 && worst.is_none_or(|w| deep > w.0) {
                let apart = (p - q).normalize_or_zero();
                let away = if apart == Vec2::ZERO {
                    (bus_a.position - bus_b.position).normalize_or(Vec2::X)
                } else {
                    apart
                };
                worst = Some((deep, away, p.midpoint(q)));
            }
        }
    }
    let Some((deep, normal, at)) = worst else {
        return;
    };
    let (la, lb) = (1.0 / body_a.mass, 1.0 / body_b.mass);
    let all = la + lb;
    bus_a.position += normal * deep * la / all;
    bus_b.position -= normal * deep * lb / all;
    let closing = -(bus_a.velocity - bus_b.velocity).dot(normal);
    if closing <= -PART {
        return;
    }
    let change = (closing.max(0.0) * (1.0 + BOUNCE)).max(closing + PART);
    for (bus, body, light, sign) in [
        (&mut *bus_a, body_a, la, 1.0),
        (&mut *bus_b, body_b, lb, -1.0),
    ] {
        let kick = normal * sign * change * light / all;
        bus.velocity += kick;
        let arm = at - bus.position;
        bus.spin += (arm.perp_dot(kick) * 3.0 / body.length.powi(2)).clamp(-1.2, 1.2);
        bus.blow = bus.blow.max(closing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::Roster;
    use crate::course::tests::oval;

    fn body(id: &str) -> Body {
        let r = Roster::load().unwrap();
        r.get(r.find(id).unwrap()).unwrap().body
    }

    #[test]
    fn walls_hold_a_bus_which_never_turns() {
        let c = oval();
        for id in ["gillig-lf40-6300", "newflyer-xd60-9300"] {
            let b = body(id);
            let (p, h, s) = c.grid(0);
            let mut bus = Bus::placed(p, h, s);
            for _ in 0..60 * 60 {
                bus.step(&b, Controls::new(0.0, 1.0, 0), &c);
                assert!(bus.finite());
                let s = c.station(bus.along);
                assert!(bus.offset < s.left && -bus.offset < s.right);
            }
            assert!(bus.along > 500.0, "{id} got {} m far", bus.along);
        }
    }

    #[test]
    fn a_long_slide_earns_a_boost() {
        let c = oval();
        let b = body("gillig-lf40-6300");
        let (p, h, s) = c.grid(0);
        let mut bus = Bus::placed(p, h, s);
        for _ in 0..200 {
            bus.step(&b, Controls::new(0.0, 1.0, 0), &c);
        }
        let slide = Controls::new(0.4, 1.0, Controls::SLIDE);
        while bus.level() == 0 {
            bus.step(&b, slide, &c);
            assert!(bus.slide == 1);
        }
        bus.step(&b, Controls::new(0.0, 1.0, 0), &c);
        assert!(bus.boost > 0.0 && bus.slide == 0);
    }

    #[test]
    fn the_lighter_bus_gives_way() {
        let (long, short) = (body("newflyer-xd60-9300"), body("ford-e450-cutaway"));
        let mut a = Bus::placed(Vec2::ZERO, 0.0, 0.0);
        let mut b = Bus::placed(Vec2::new(0.0, 2.2), 0.0, 0.0);
        a.velocity = Vec2::new(0.0, 4.0);
        bump((&mut a, &long), (&mut b, &short));
        assert!(b.velocity.y > a.velocity.y);
        assert!(b.velocity.length() > 4.0 - a.velocity.length());
    }
}
