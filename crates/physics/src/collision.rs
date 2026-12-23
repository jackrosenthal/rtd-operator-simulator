//! Collision between vehicles, and between vehicles and fixed obstacles.
//!
//! Vehicles are chains of upright boxes, and obstacles are segments with a
//! radius: a wall is a thin segment, and a pole is a segment of zero length.

use std::collections::HashMap;

use glam::DVec2;

use crate::GRAVITY;

/// One box: a car, a section of a bus, or a rail car.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// Bodies in one group belong to one vehicle, and never collide.
    pub group: u32,
    pub center: DVec2,
    pub yaw: f64,
    /// Half of the length and half of the width.
    pub half: DVec2,
    /// Bottom and top elevation.
    pub z: (f64, f64),
    /// Velocity of the center of mass.
    pub velocity: DVec2,
    pub yaw_rate: f64,
    /// Center of mass ahead of the box's center.
    pub mass_offset: f64,
    /// 0 for an immovable body.
    pub inverse_mass: f64,
    pub inverse_inertia: f64,
    /// Restricts motion to a direction, e.g., for rail cars.
    pub rail: Option<DVec2>,
}

impl Body {
    /// A solid box with mass centered.
    pub fn new(group: u32, center: DVec2, yaw: f64, size: DVec2, z: (f64, f64), mass: f64) -> Self {
        Self {
            group,
            center,
            yaw,
            half: size / 2.0,
            z,
            velocity: DVec2::ZERO,
            yaw_rate: 0.0,
            mass_offset: 0.0,
            inverse_mass: 1.0 / mass,
            inverse_inertia: 12.0 / (mass * size.length_squared()),
            rail: None,
        }
    }

    pub fn mass_center(&self) -> DVec2 {
        self.center + DVec2::from_angle(self.yaw) * self.mass_offset
    }

    fn velocity_at(&self, point: DVec2) -> DVec2 {
        self.velocity + (point - self.mass_center()).perp() * self.yaw_rate
    }

    /// Velocity change along `direction` at `point` per unit impulse.
    fn mobility(&self, point: DVec2, direction: DVec2) -> f64 {
        let along = self.rail.map_or(1.0, |rail| rail.dot(direction).powi(2));
        let lever = (point - self.mass_center()).perp_dot(direction);
        self.inverse_mass * along + lever * lever * self.inverse_inertia
    }

    fn push(&mut self, point: DVec2, impulse: DVec2) {
        self.velocity += self.constrain(impulse) * self.inverse_mass;
        self.yaw_rate += (point - self.mass_center()).perp_dot(impulse) * self.inverse_inertia;
    }

    fn constrain(&self, v: DVec2) -> DVec2 {
        self.rail.map_or(v, |rail| rail * rail.dot(v))
    }

    fn corners(&self) -> [DVec2; 4] {
        let x = DVec2::from_angle(self.yaw) * self.half.x;
        let y = DVec2::from_angle(self.yaw).perp() * self.half.y;
        [
            self.center + x + y,
            self.center - x + y,
            self.center - x - y,
            self.center + x - y,
        ]
    }

    fn bounds(&self) -> Bounds {
        let axis = DVec2::from_angle(self.yaw).abs();
        let extent = DVec2::new(
            axis.x * self.half.x + axis.y * self.half.y,
            axis.y * self.half.x + axis.x * self.half.y,
        );
        Bounds {
            min: self.center - extent,
            max: self.center + extent,
        }
    }

    fn overlaps_z(&self, z: (f64, f64)) -> bool {
        self.z.0 < z.1 && z.0 < self.z.1
    }
}

/// A fixed obstacle.
#[derive(Clone, Copy, Debug)]
pub struct Segment {
    pub a: DVec2,
    pub b: DVec2,
    pub radius: f64,
    /// Bottom and top elevation.
    pub z: (f64, f64),
}

#[derive(Clone, Copy, Debug)]
struct Bounds {
    min: DVec2,
    max: DVec2,
}

impl Bounds {
    fn overlaps(&self, other: &Self) -> bool {
        self.min.cmple(other.max).all() && other.min.cmple(self.max).all()
    }
}

/// Fixed obstacles in a uniform grid.
#[derive(Clone, Debug, Default)]
pub struct Obstacles {
    segments: Vec<Segment>,
    cells: HashMap<(i32, i32), Vec<u32>>,
}

const CELL: f64 = 16.0;

impl Obstacles {
    pub fn new(segments: Vec<Segment>) -> Self {
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (i, s) in segments.iter().enumerate() {
            // Stepping along the segment avoids filling the whole bounding
            // box of a long diagonal wall.
            let pieces = ((s.b - s.a).length() / CELL).ceil().max(1.0);
            for piece in 0..pieces as usize {
                let from = s.a.lerp(s.b, piece as f64 / pieces);
                let to = s.a.lerp(s.b, (piece + 1) as f64 / pieces);
                let bounds = Bounds {
                    min: from.min(to) - s.radius,
                    max: from.max(to) + s.radius,
                };
                for cell in cells_in(&bounds) {
                    let list = cells.entry(cell).or_default();
                    if list.last() != Some(&(i as u32)) {
                        list.push(i as u32);
                    }
                }
            }
        }
        Self { segments, cells }
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    fn query(&self, bounds: &Bounds, out: &mut Vec<u32>) {
        out.clear();
        for cell in cells_in(bounds) {
            if let Some(list) = self.cells.get(&cell) {
                out.extend_from_slice(list);
            }
        }
        out.sort_unstable();
        out.dedup();
    }
}

fn cells_in(bounds: &Bounds) -> impl Iterator<Item = (i32, i32)> + use<> {
    let min = (bounds.min / CELL).floor().as_ivec2();
    let max = (bounds.max / CELL).floor().as_ivec2();
    (min.y..=max.y).flat_map(move |y| (min.x..=max.x).map(move |x| (x, y)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Other {
    /// Index into the bodies.
    Body(usize),
    /// Index into [`Obstacles::segments`].
    Obstacle(usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Contact {
    /// Index into the bodies.
    pub body: usize,
    pub other: Other,
    pub point: DVec2,
    /// Unit vector pushing `body` away from `other`.
    pub normal: DVec2,
    pub depth: f64,
    /// Speed at which the surfaces met.
    pub closing_speed: f64,
    /// N·s along `normal`.
    pub impulse: f64,
    friction_impulse: f64,
    bounce: f64,
}

/// Finds and resolves contacts, reusing buffers between steps.
#[derive(Clone, Debug, Default)]
pub struct Collider {
    order: Vec<usize>,
    bounds: Vec<Bounds>,
    nearby: Vec<u32>,
    contacts: Vec<Contact>,
}

const FRICTION: f64 = 0.4;
/// Sheet metal and bumpers return little of the closing speed.
const RESTITUTION: f64 = 0.12;
const BOUNCE_SPEED: f64 = 0.7;
const ITERATIONS: usize = 10;
const ALLOWED_DEPTH: f64 = 0.01;
const CORRECTION: f64 = 0.3;

impl Collider {
    pub fn new() -> Self {
        Self::default()
    }

    /// Changes the velocities of touching bodies, separates overlapping
    /// bodies, and returns this step's contacts.
    pub fn step(&mut self, bodies: &mut [Body], obstacles: &Obstacles) -> &[Contact] {
        self.contacts.clear();
        self.find_pairs(bodies);
        for (i, body) in bodies.iter().enumerate() {
            if body.inverse_mass == 0.0 {
                continue;
            }
            obstacles.query(&self.bounds[i], &mut self.nearby);
            for &index in &self.nearby {
                let segment = &obstacles.segments[index as usize];
                if body.overlaps_z(segment.z) {
                    let other = Other::Obstacle(index as usize);
                    let hit = box_segment(body, segment);
                    self.contacts.extend(hit.contacts(i, other));
                }
            }
        }
        for c in &mut self.contacts {
            let speed = -relative_velocity(bodies, c).dot(c.normal);
            c.closing_speed = speed.max(0.0);
            c.bounce = if speed > BOUNCE_SPEED {
                RESTITUTION * speed
            } else {
                0.0
            };
        }
        for _ in 0..ITERATIONS {
            for c in &mut self.contacts {
                solve(bodies, c);
            }
        }
        for c in &self.contacts {
            separate(bodies, c);
        }
        &self.contacts
    }

    /// Sweeps along x, and tests the pairs whose bounds overlap.
    fn find_pairs(&mut self, bodies: &[Body]) {
        self.bounds.clear();
        self.bounds.extend(bodies.iter().map(Body::bounds));
        let bounds = &self.bounds;
        // Keeping the previous order makes the sort nearly linear.
        if self.order.len() != bodies.len() {
            self.order.clear();
            self.order.extend(0..bodies.len());
        }
        for i in 1..self.order.len() {
            let mut j = i;
            while j > 0 {
                let (a, b) = (self.order[j - 1], self.order[j]);
                if (bounds[a].min.x, a) <= (bounds[b].min.x, b) {
                    break;
                }
                self.order.swap(j - 1, j);
                j -= 1;
            }
        }
        for (n, &i) in self.order.iter().enumerate() {
            for &j in &self.order[n + 1..] {
                if bounds[j].min.x > bounds[i].max.x {
                    break;
                }
                let (a, b) = (&bodies[i], &bodies[j]);
                if a.group != b.group
                    && a.inverse_mass + b.inverse_mass > 0.0
                    && a.overlaps_z(b.z)
                    && bounds[i].overlaps(&bounds[j])
                {
                    let hit = box_box(a, b);
                    self.contacts.extend(hit.contacts(i, Other::Body(j)));
                }
            }
        }
    }
}

fn relative_velocity(bodies: &[Body], c: &Contact) -> DVec2 {
    let v = bodies[c.body].velocity_at(c.point);
    match c.other {
        Other::Body(j) => v - bodies[j].velocity_at(c.point),
        Other::Obstacle(_) => v,
    }
}

fn mobility(bodies: &[Body], c: &Contact, direction: DVec2) -> f64 {
    let own = bodies[c.body].mobility(c.point, direction);
    match c.other {
        Other::Body(j) => own + bodies[j].mobility(c.point, direction),
        Other::Obstacle(_) => own,
    }
}

fn apply(bodies: &mut [Body], c: &Contact, impulse: DVec2) {
    bodies[c.body].push(c.point, impulse);
    if let Other::Body(j) = c.other {
        bodies[j].push(c.point, -impulse);
    }
}

fn solve(bodies: &mut [Body], c: &mut Contact) {
    let response = mobility(bodies, c, c.normal);
    // A rail car cannot yield to a push across the rails.
    if response < 1e-12 {
        return;
    }
    let speed = relative_velocity(bodies, c).dot(c.normal);
    let before = c.impulse;
    c.impulse = (before + (c.bounce - speed) / response).max(0.0);
    let change = c.normal * (c.impulse - before);
    apply(bodies, c, change);

    let tangent = c.normal.perp();
    let response = mobility(bodies, c, tangent);
    if response < 1e-12 {
        return;
    }
    let slide = relative_velocity(bodies, c).dot(tangent);
    let before = c.friction_impulse;
    let limit = FRICTION * c.impulse;
    c.friction_impulse = (before - slide / response).clamp(-limit, limit);
    let change = tangent * (c.friction_impulse - before);
    apply(bodies, c, change);
}

/// Moves bodies apart without adding speed.
fn separate(bodies: &mut [Body], c: &Contact) {
    let excess = (c.depth - ALLOWED_DEPTH).max(0.0) * CORRECTION;
    let own = bodies[c.body].mobility(bodies[c.body].mass_center(), c.normal);
    let other = match c.other {
        Other::Body(j) => bodies[j].mobility(bodies[j].mass_center(), c.normal),
        Other::Obstacle(_) => 0.0,
    };
    let total = own + other;
    if excess == 0.0 || total < 1e-12 {
        return;
    }
    let shift = c.normal * (excess / total);
    let body = &mut bodies[c.body];
    body.center += body.constrain(shift) * body.inverse_mass;
    if let Other::Body(j) = c.other {
        let body = &mut bodies[j];
        body.center -= body.constrain(shift) * body.inverse_mass;
    }
}

/// Up to two points sharing one normal.
struct Hit {
    normal: DVec2,
    points: [(DVec2, f64); 2],
    count: usize,
}

impl Hit {
    const NONE: Self = Self {
        normal: DVec2::ZERO,
        points: [(DVec2::ZERO, 0.0); 2],
        count: 0,
    };

    fn add(&mut self, point: DVec2, depth: f64) {
        if depth <= 0.0 {
            return;
        }
        if self.count < 2 {
            self.points[self.count] = (point, depth);
            self.count += 1;
        } else {
            let shallow = usize::from(self.points[1].1 < self.points[0].1);
            if depth > self.points[shallow].1 {
                self.points[shallow] = (point, depth);
            }
        }
    }

    fn contacts(self, body: usize, other: Other) -> impl Iterator<Item = Contact> {
        self.points
            .into_iter()
            .take(self.count)
            .map(move |(point, depth)| Contact {
                body,
                other,
                point,
                normal: self.normal,
                depth,
                closing_speed: 0.0,
                impulse: 0.0,
                friction_impulse: 0.0,
                bounce: 0.0,
            })
    }
}

/// The normal pushes `a` away from `b`.
fn box_box(a: &Body, b: &Body) -> Hit {
    let delta = a.center - b.center;
    let mut best = (f64::INFINITY, DVec2::ZERO, false);
    for (reference, incident, a_is_reference) in [(a, b, true), (b, a, false)] {
        let x = DVec2::from_angle(reference.yaw);
        let ix = DVec2::from_angle(incident.yaw);
        for (axis, half) in [(x, reference.half.x), (x.perp(), reference.half.y)] {
            let reach =
                incident.half.x * ix.dot(axis).abs() + incident.half.y * ix.perp().dot(axis).abs();
            let distance = delta.dot(axis);
            let depth = half + reach - distance.abs();
            if depth <= 0.0 {
                return Hit::NONE;
            }
            // The bias keeps one reference face while two depths are close.
            if depth < best.0 - 1e-3 {
                let normal = if distance >= 0.0 { axis } else { -axis };
                best = (depth, normal, a_is_reference);
            }
        }
    }
    let (_, normal, a_is_reference) = best;
    let (reference, incident, outward) = if a_is_reference {
        (a, b, -normal)
    } else {
        (b, a, normal)
    };

    let x = DVec2::from_angle(reference.yaw);
    let along_x = outward.dot(x).abs() > 0.5;
    let (face, side) = if along_x {
        (reference.half.x, reference.half.y)
    } else {
        (reference.half.y, reference.half.x)
    };
    let tangent = outward.perp();

    // The incident face is the edge most opposed to the reference face.
    let corners = incident.corners();
    let (mut from, mut to, mut facing) = (corners[0], corners[1], f64::INFINITY);
    for i in 0..4 {
        let (p, q) = (corners[i], corners[(i + 1) % 4]);
        let score = ((p + q) / 2.0 - incident.center)
            .normalize_or_zero()
            .dot(outward);
        if score < facing {
            (from, to, facing) = (p, q, score);
        }
    }
    let mut hit = Hit {
        normal,
        ..Hit::NONE
    };
    let (s, t) = (
        (from - reference.center).dot(tangent),
        (to - reference.center).dot(tangent),
    );
    for (start, end, u, v) in [(from, to, s, t), (to, from, t, s)] {
        let clipped = u.clamp(-side, side);
        let fraction = if (v - u).abs() < 1e-9 {
            0.0
        } else {
            ((clipped - u) / (v - u)).clamp(0.0, 1.0)
        };
        let point = start.lerp(end, fraction);
        hit.add(point, face - (point - reference.center).dot(outward));
    }
    hit
}

fn box_segment(body: &Body, segment: &Segment) -> Hit {
    let x = DVec2::from_angle(body.yaw);
    let local = |p: DVec2| DVec2::new((p - body.center).dot(x), (p - body.center).dot(x.perp()));
    let world = |p: DVec2| body.center + x * p.x + x.perp() * p.y;
    let (a, b) = (local(segment.a), local(segment.b));
    let radius = segment.radius;
    let Some((start, end)) = clip(a, b, body.half + radius) else {
        return Hit::NONE;
    };

    // Normals point from the obstacle toward the box's center.
    let mut best = (f64::INFINITY, DVec2::ZERO, false);
    for axis in [DVec2::X, DVec2::NEG_X, DVec2::Y, DVec2::NEG_Y] {
        let nearest = a.dot(axis).min(b.dot(axis));
        let depth = body.half.dot(axis.abs()) + radius - nearest;
        if depth <= 0.0 {
            return Hit::NONE;
        }
        if depth < best.0 {
            best = (depth, -axis, false);
        }
    }
    let direction = (b - a).normalize_or_zero();
    if direction != DVec2::ZERO {
        let across = direction.perp();
        let distance = -a.dot(across);
        let normal = if distance >= 0.0 { across } else { -across };
        let depth = body.half.dot(across.abs()) + radius - distance.abs();
        if depth <= 0.0 {
            return Hit::NONE;
        }
        if depth < best.0 - 1e-3 {
            best = (depth, normal, true);
        }
    }

    let (_, normal, along_segment) = best;
    let mut hit = Hit {
        normal: x * normal.x + x.perp() * normal.y,
        ..Hit::NONE
    };
    if along_segment {
        let line = a.dot(normal) + radius;
        let (low, high) = {
            let (s, t) = (a.dot(direction), b.dot(direction));
            (s.min(t) - radius, s.max(t) + radius)
        };
        for corner in [
            body.half,
            DVec2::new(-body.half.x, body.half.y),
            -body.half,
            DVec2::new(body.half.x, -body.half.y),
        ] {
            if (low..=high).contains(&corner.dot(direction)) {
                hit.add(world(corner), line - corner.dot(normal));
            }
        }
    }
    if hit.count == 0 {
        let face = body.half.dot(normal.abs());
        let middle = (start + end) / 2.0;
        for point in [start, end] {
            // A segment end inside the box, or where the segment leaves.
            let depth = face + radius + point.dot(normal);
            let point = point.clamp(-body.half, body.half);
            hit.add(world(point), depth.min(face + radius));
            if (start - end).length_squared() < 1e-6 {
                break;
            }
        }
        if hit.count == 0 {
            hit.add(world(middle.clamp(-body.half, body.half)), best.0);
        }
    }
    hit
}

/// The part of `a` to `b` inside a box centered on the origin.
fn clip(a: DVec2, b: DVec2, half: DVec2) -> Option<(DVec2, DVec2)> {
    let d = b - a;
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    for (origin, delta, half) in [(a.x, d.x, half.x), (a.y, d.y, half.y)] {
        if delta.abs() < 1e-12 {
            if origin.abs() > half {
                return None;
            }
            continue;
        }
        let (s, t) = ((-half - origin) / delta, (half - origin) / delta);
        enter = enter.max(s.min(t));
        leave = leave.min(s.max(t));
    }
    (enter <= leave).then(|| (a + d * enter, a + d * leave))
}

/// Deceleration of a sliding wreck, for vehicles without a dynamics model.
pub fn slide(body: &mut Body, friction: f64, dt: f64) {
    let speed = body.velocity.length();
    if speed > 0.0 {
        body.velocity *= (1.0 - friction * GRAVITY * dt / speed).max(0.0);
    }
    let spin = friction * GRAVITY * dt * 3.0 / body.half.length().max(0.1);
    body.yaw_rate = crate::approach(body.yaw_rate, 0.0, spin);
}

#[cfg(test)]
mod tests {
    use super::*;

    const Z: (f64, f64) = (0.0, 3.0);

    fn momentum(bodies: &[Body]) -> DVec2 {
        bodies.iter().map(|b| b.velocity / b.inverse_mass).sum()
    }

    fn energy(bodies: &[Body]) -> f64 {
        let one = |b: &Body| {
            b.velocity.length_squared() / b.inverse_mass
                + b.yaw_rate * b.yaw_rate / b.inverse_inertia
        };
        bodies.iter().map(one).sum::<f64>() / 2.0
    }

    #[test]
    fn a_bus_shoves_a_parked_car() {
        let mut bus = Body::new(1, DVec2::ZERO, 0.0, DVec2::new(12.0, 2.6), Z, 13_000.0);
        bus.velocity = DVec2::new(8.0, 0.0);
        let car = Body::new(
            2,
            DVec2::new(8.2, 0.4),
            0.3,
            DVec2::new(4.6, 1.8),
            Z,
            1_600.0,
        );
        let mut bodies = [bus, car];
        let (before, start) = (momentum(&bodies), energy(&bodies));
        let mut collider = Collider::new();
        let obstacles = Obstacles::default();
        let mut struck = 0.0_f64;
        for _ in 0..120 {
            for b in &mut bodies {
                b.center += b.velocity * crate::DT;
                b.yaw += b.yaw_rate * crate::DT;
            }
            for c in collider.step(&mut bodies, &obstacles) {
                struck = struck.max(c.closing_speed);
            }
        }
        assert!((struck - 8.0).abs() < 0.5, "{struck}");
        assert!((momentum(&bodies) - before).length() < 1e-6 * before.length());
        assert!(energy(&bodies) <= start * (1.0 + 1e-9));
        assert!((6.0..8.0).contains(&bodies[0].velocity.x));
        assert!(bodies[1].velocity.x > 6.5, "{:?}", bodies[1]);
    }

    #[test]
    fn poles_spin_a_body_struck_off_center() {
        let mut car = Body::new(1, DVec2::ZERO, 0.0, DVec2::new(4.6, 1.8), Z, 1_600.0);
        car.velocity = DVec2::new(10.0, 0.0);
        let pole = DVec2::new(2.35, 0.7);
        let obstacles = Obstacles::new(vec![Segment {
            a: pole,
            b: pole,
            radius: 0.15,
            z: Z,
        }]);
        let mut bodies = [car];
        let count = Collider::new().step(&mut bodies, &obstacles).len();
        assert_eq!(count, 1);
        assert!(bodies[0].velocity.x < 9.0);
        assert!(bodies[0].yaw_rate > 0.5, "{:?}", bodies[0]);
    }

    #[test]
    fn separate_heights_and_one_group_never_touch() {
        let at = |group, x, z| Body::new(group, DVec2::new(x, 0.0), 0.0, DVec2::ONE, z, 1.0);
        let mut bodies = [at(1, 0.0, Z), at(2, 0.5, (5.0, 8.0)), at(1, 0.4, Z)];
        let contacts = Collider::new()
            .step(&mut bodies, &Obstacles::default())
            .len();
        assert_eq!(contacts, 0);
    }

    #[test]
    fn a_long_diagonal_wall_is_found_along_its_whole_length() {
        let end = DVec2::new(300.0, 170.0);
        let obstacles = Obstacles::new(vec![Segment {
            a: DVec2::ZERO,
            b: end,
            radius: 0.05,
            z: Z,
        }]);
        let mut collider = Collider::new();
        for i in 0..=100 {
            let center = end * (f64::from(i) / 100.0);
            let mut bodies = [Body::new(1, center, 0.2, DVec2::new(4.0, 2.0), Z, 1e3)];
            let contacts = collider.step(&mut bodies, &obstacles);
            assert!(!contacts.is_empty(), "missed at {center}");
        }
    }
}
