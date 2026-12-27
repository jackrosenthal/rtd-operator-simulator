//! Ways through a vehicle and out of its doors, for the eyes of a rider.

use glam::{DQuat, DVec3, Vec3};
use rtd_core::vehicle::{MobilityAid, section_at};
use rtd_passengers::{Doorway, Interior};

use crate::sim::Sim;

/// Meters from the floor to the eyes.
pub const SITS: f32 = 1.2;
pub const STANDS: f32 = 1.62;
/// Meters before and after a corner over which a walk turns.
const ROUND: f64 = 0.3;
/// Meters before and after a joint over which the floor turns.
const JOINT: f32 = 0.6;
/// Speeds in m/s, and the change per second.
const PACE: (f64, f64) = (1.2, 2.6);
const HASTE: f64 = 2.4;
/// Seconds for a walk of average length.
const LASTS: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Point {
    /// In a car, in the coordinates of the straight body.
    Aboard(usize, Vec3),
    Ground(DVec3),
}

/// The vehicle at one moment, and which way is ahead on the ground.
pub struct Floor<'a> {
    pub sim: &'a Sim,
    pub poses: Vec<(DVec3, DQuat)>,
    pub ground: DQuat,
}

impl<'a> Floor<'a> {
    pub fn new(sim: &'a Sim, f: f64, ground: DQuat) -> Self {
        Self {
            sim,
            poses: sim.poses(f),
            ground,
        }
    }

    /// Place and orientation in the world.
    pub fn at(&self, p: Point) -> (DVec3, DQuat) {
        let (car, p) = match p {
            Point::Ground(p) => return (p, self.ground),
            Point::Aboard(car, p) => (car, p),
        };
        // The sections of a bus have poses, and so have the cars of a train.
        let front = self.poses[car.min(self.poses.len() - 1)];
        let bend = self.sim.player.states().get(car);
        let bend = bend.map_or(0.0, |s| s.articulation);
        let joint = self.sim.spec.articulation;
        let (origin, turn) = section_at(front, joint, bend, p.x);
        let place = origin + turn * p.as_dvec3();
        let Some(j) = joint.filter(|j| (p.x + j).abs() < JOINT) else {
            return (place, turn);
        };
        let rear = section_at(front, joint, bend, -j - 1.0).1;
        let share = f64::from((JOINT - j - p.x) / (2.0 * JOINT));
        (place, front.1.slerp(rear, share))
    }
}

/// The floor of the aisle beside `x`.
pub fn aisle(interior: &Interior, x: f32) -> Vec3 {
    let line = &interior.aisle;
    let (Some(first), Some(last)) = (line.first(), line.last()) else {
        return Vec3::new(x, 0.0, 0.0);
    };
    if x >= first.x {
        return *first;
    }
    let pair = line.windows(2).find(|w| x >= w[1].x);
    pair.map_or(*last, |w| {
        let long = w[0].x - w[1].x;
        w[0].lerp(w[1], if long > 0.0 { (w[0].x - x) / long } else { 0.0 })
    })
}

/// Corners of the aisle between two places, in order.
fn along(interior: &Interior, from: f32, to: f32) -> Vec<Vec3> {
    let mut way = vec![aisle(interior, from)];
    let inside = |p: &&Vec3| p.x < from.max(to) && p.x > from.min(to);
    let corners = interior.aisle.iter().filter(inside).copied();
    if from > to {
        way.extend(corners);
    } else {
        way.extend(corners.rev());
    }
    way.push(aisle(interior, to));
    way
}

/// The eyes on the way between two places on the floor of a car.
pub fn inside(car: usize, interior: &Interior, from: f32, to: f32) -> Vec<Point> {
    along(interior, from, to)
        .into_iter()
        .map(|p| Point::Aboard(car, p + Vec3::Z * STANDS))
        .collect()
}

/// The eyes of whoever sits, and halfway up in front of the seat.
pub fn seat(car: usize, interior: &Interior, seat: usize) -> [Point; 2] {
    let s = &interior.seats[seat];
    let (sin, cos) = s.facing.sin_cos();
    let ahead = Vec3::new(cos, sin, 0.0);
    [(0.04, SITS), (0.28, 0.5 * (SITS + STANDS))]
        .map(|(x, z)| Point::Aboard(car, s.pos + ahead * x + Vec3::Z * z))
}

/// Doors of a car which are open for walkers.
pub fn open_doors(sim: &Sim, car: usize) -> impl Iterator<Item = Doorway> + '_ {
    let doors = sim.player.states().get(car).map(|s| &s.doors[..]);
    let cabin = sim.cabins.get(car).map(|c| &c.interior.doors[..]);
    let doors = doors.unwrap_or_default().iter().zip(&sim.spec.doors);
    doors
        .zip(cabin.unwrap_or_default())
        .filter(|((open, d), _)| **open > 0.9 && d.mobility_aid != Some(MobilityAid::Lift))
        .map(|(_, d)| *d)
}

/// The eyes in a doorway, from the inside to the sidewalk or the platform.
pub fn doorway(floor: &Floor<'_>, car: usize, door: &Doorway) -> [Point; 3] {
    let sill = door.sill;
    let up = Vec3::Z * STANDS;
    let inner = floor.sim.cabins.get(car);
    let inner = inner.map_or(sill, |c| aisle(&c.interior, sill.x));
    let within = Vec3::new(sill.x, sill.y * 0.6, sill.z.max(inner.z.min(sill.z + 0.1)));
    let out = sill + Vec3::Y * 1.3 * sill.y.signum();
    let feet = floor.sim.on_ground(floor.at(Point::Aboard(car, out)).0);
    [
        Point::Aboard(car, within + up),
        Point::Aboard(car, sill + up),
        Point::Ground(feet + DVec3::Z * f64::from(STANDS)),
    ]
}

/// Eyes on the move.
#[derive(Clone, Debug)]
pub struct Walk {
    way: Vec<Point>,
    /// Meters between the points.
    legs: Vec<f64>,
    gone: f64,
    speed: f64,
}

impl Walk {
    pub fn new(way: Vec<Point>, floor: &Floor<'_>) -> Self {
        let at: Vec<DVec3> = way.iter().map(|p| floor.at(*p).0).collect();
        Self {
            legs: at.windows(2).map(|w| w[0].distance(w[1])).collect(),
            way,
            gone: 0.0,
            speed: 0.0,
        }
    }

    fn length(&self) -> f64 {
        self.legs.iter().sum()
    }

    pub fn left(&self) -> f64 {
        self.length() - self.gone
    }

    /// Returns whether the walk goes on.
    pub fn step(&mut self, dt: f64) -> bool {
        let pace = (self.length() / LASTS).clamp(PACE.0, PACE.1);
        let slows = (2.0 * HASTE * self.left().max(0.0)).sqrt();
        self.speed = (self.speed + HASTE * dt).min(pace).min(slows).max(0.05);
        self.gone += self.speed * dt;
        self.left() > 0.005
    }

    fn sample(&self, floor: &Floor<'_>, gone: f64) -> (DVec3, DQuat) {
        let mut gone = gone.clamp(0.0, self.length());
        for (pair, leg) in self.way.windows(2).zip(&self.legs) {
            if gone <= *leg && *leg > 0.0 {
                let (a, b) = (floor.at(pair[0]), floor.at(pair[1]));
                let share = gone / leg;
                return (a.0.lerp(b.0, share), a.1.slerp(b.1, share));
            }
            gone -= leg;
        }
        floor.at(self.way[self.way.len() - 1])
    }

    /// The eyes now.
    pub fn eye(&self, floor: &Floor<'_>) -> (DVec3, DQuat) {
        const SAMPLES: i32 = 4;
        // Shorter near both ends, which stay in place.
        let round = ROUND.min(self.gone).min(self.left().max(0.0));
        let mut sum = DVec3::ZERO;
        for i in -SAMPLES..=SAMPLES {
            let off = round * f64::from(i) / f64::from(SAMPLES);
            sum += self.sample(floor, self.gone + off).0;
        }
        let turn = self.sample(floor, self.gone).1;
        (sum / f64::from(2 * SAMPLES + 1), turn)
    }

    /// Where the walk leads next.
    pub fn ahead(&self, floor: &Floor<'_>) -> DVec3 {
        let [a, b] = [-0.2, 0.6].map(|d| self.sample(floor, self.gone + d).0);
        b - a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cabin() -> Interior {
        Interior {
            aisle: vec![
                Vec3::new(-2.0, 0.0, 0.4),
                Vec3::new(-6.0, 0.0, 0.4),
                Vec3::new(-7.0, 0.2, 0.8),
                Vec3::new(-11.0, 0.2, 0.8),
            ],
            ..Interior::default()
        }
    }

    #[test]
    fn the_aisle_has_a_floor_everywhere() {
        let i = cabin();
        assert_eq!(aisle(&i, 0.0), Vec3::new(-2.0, 0.0, 0.4));
        assert!(aisle(&i, -6.5).distance(Vec3::new(-6.5, 0.1, 0.6)) < 1e-5);
        assert_eq!(aisle(&i, -20.0), Vec3::new(-11.0, 0.2, 0.8));
    }

    #[test]
    fn steps_come_in_the_order_of_the_walk() {
        let i = cabin();
        let xs = |a, b| along(&i, a, b).iter().map(|p| p.x).collect::<Vec<_>>();
        assert_eq!(xs(-3.0, -9.0), [-3.0, -6.0, -7.0, -9.0]);
        assert_eq!(xs(-9.0, -3.0), [-9.0, -7.0, -6.0, -3.0]);
    }
}
