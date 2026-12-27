//! The way of riders up a ramp to a high block, where the front door of a light
//! rail train stops, and back down.

use std::collections::VecDeque;

use glam::{DVec3, Vec3};
use rtd_core::vehicle::VehicleState;

use crate::activity::{Activity, ActivityKind, Place};
use crate::rider::Rider;
use crate::trip::axes;
use crate::world::{Phase, VehicleCabin, World};
use crate::{Interior, VehicleId};

/// Room for each rider in line, in meters.
const SPACING: f64 = 1.3;
/// Half of the width of a ramp.
const HALF: f64 = 0.7;
/// Largest distance between the middle of the door and the end of the way for
/// which the plate still reaches the landing.
const MISS: f32 = 1.0;
/// Largest distance from the sill to the end of the way.
const OUT: f32 = 2.2;
/// Gap between the car and the landing that the plate bridges.
const GAP: f32 = 0.45;

/// Meters along `way` and the place there closest to `p`, unless `p` is off the
/// ramp.
fn along(way: &[DVec3], p: DVec3) -> Option<(f64, DVec3)> {
    let mut before = 0.0;
    let mut best: Option<(f64, f64, DVec3)> = None;
    for w in way.windows(2) {
        let (a, d) = (w[0], w[1] - w[0]);
        let flat = d.truncate();
        let t = (p - a).truncate().dot(flat) / flat.length_squared().max(1e-9);
        let t = t.clamp(0.0, 1.0);
        let q = a + d * t;
        let away = q.truncate().distance(p.truncate());
        let level = (q.z - p.z).abs() < 0.35;
        if level && away < HALF && best.is_none_or(|b| away < b.0) {
            best = Some((away, before + d.length() * t, q));
        }
        before += d.length();
    }
    best.map(|b| (b.1, b.2))
}

/// The place `back` meters before the end of `way`.
fn before_end(way: &[DVec3], back: f64) -> DVec3 {
    let mut left = back;
    for w in way.windows(2).rev() {
        let length = w[0].distance(w[1]);
        if left <= length {
            return w[1].lerp(w[0], left / length.max(1e-9));
        }
        left -= length;
    }
    way[0]
}

/// The path from `from` to the place `back` meters before the end of `way`.
/// Whoever is not on the ramp comes by the foot.
fn climb(way: &[DVec3], from: DVec3, back: f64) -> VecDeque<DVec3> {
    let mut marks = vec![0.0];
    for w in way.windows(2) {
        marks.push(marks[marks.len() - 1] + w[0].distance(w[1]));
    }
    let goal = (marks[marks.len() - 1] - back).max(0.0);
    let here = along(way, from).map(|a| a.0);
    let start = here.unwrap_or(-1.0);
    let points = marks.iter().zip(way).map(|(m, p)| (*m, *p));
    let mut path: VecDeque<DVec3> = if goal >= start {
        let between = points.filter(|(m, _)| start < *m && *m < goal);
        between.map(|p| p.1).collect()
    } else {
        let between = points.filter(|(m, _)| goal < *m && *m < start);
        between.map(|p| p.1).rev().collect()
    };
    path.push_back(before_end(way, back));
    path
}

impl VehicleCabin {
    /// The way up the ramp where the vehicle stands.
    pub(crate) fn way_here(&self) -> &[DVec3] {
        let stop = self.berthed.and_then(|b| self.plan.stops.get(b));
        stop.map_or(&[], |s| &s.high_block)
    }

    /// Where the ramp ends at this door, in body axes, when the operator can
    /// put down the plate there.
    pub(crate) fn landing(&self, car: usize, door: usize) -> Option<Vec3> {
        let d = &self.cars[car].doors[door];
        let end = *self.way_here().last()?;
        if car > 0 || d.plate.is_none() {
            return None;
        }
        let at = self.to_car(car, end);
        let out = (at.y - d.sill.y) * d.sill.y.signum();
        ((at.x - d.sill.x).abs() < MISS && (0.0..OUT).contains(&out)).then_some(at)
    }

    /// The open door of the first car beside a ramp.
    pub fn door_at_ramp(&self) -> Option<usize> {
        let doors = self.cars.first()?.doors.len();
        (0..doors).find(|&n| self.door_open(0, n) && self.landing(0, n).is_some())
    }

    /// The sill, or the cover over the steps while the plate is out.
    pub(crate) fn sill(&self, car: usize, door: usize) -> Vec3 {
        let d = &self.cars[car].doors[door];
        let out = self.states.get(car).is_some_and(|s| s.ramp > 0.02);
        match d.plate.filter(|_| out && self.landing(car, door).is_some()) {
            Some(z) => d.sill.with_z(z),
            None => d.sill,
        }
    }

    /// Whether the operator lays a plate at the front door of the first car.
    pub(crate) fn has_plates(&self) -> bool {
        let plates = |c: &Interior| c.doors.iter().any(|d| d.plate.is_some());
        self.cars.first().is_some_and(plates)
    }

    /// In body axes, the inner and the outer end of the plate on a high block.
    pub fn plate(&self) -> Option<[Vec3; 2]> {
        let out = |s: &VehicleState| s.ramp > 0.95;
        let door = self.door_at_ramp()?;
        let landing = self.landing(0, door)?;
        let sill = self.sill(0, door);
        let end = Vec3::new(sill.x, sill.y + GAP * sill.y.signum(), landing.z);
        self.states.first().is_some_and(out).then_some([sill, end])
    }

    /// Whether `r` can get on or off only by a plate, and none can reach the
    /// platform here.
    pub(crate) fn strands(&self, r: &Rider) -> bool {
        let aboard = matches!(r.place, Place::Aboard { .. });
        self.has_plates()
            && r.person.wheeled()
            && !r.plan.lifted
            && self.berthed.is_some()
            && self.any_door_open()
            && (self.door_at_ramp().is_none() || aboard && r.plan.car > 0)
    }
}

impl World {
    /// Tells the riders about the ramp to the front door at a stop, by the
    /// index in the vehicle's plan.  `way` leads from the platform to where a
    /// rider waits for the door.
    pub fn set_ramp(&mut self, id: VehicleId, stop: usize, way: &[DVec3]) {
        let Some(c) = self.cabin_index(Some(id)) else {
            return;
        };
        let s = &mut self.cabins[c].plan.stops[stop];
        if s.high_block == way || way.len() < 2 {
            return;
        }
        s.high_block = way.to_vec();
        if !self.ramps.iter().any(|r| r == way) {
            self.ramps.push(way.to_vec());
        }
        // Riders may have come before the ramp.
        for i in 0..self.riders.len() {
            let r = &self.riders[i];
            let waits = matches!(r.plan.phase, Phase::Waiting | Phase::Arriving);
            if waits
                && r.journey.vehicle == Some(id)
                && usize::from(r.journey.origin) == stop
                && self.goes_by_ramp(i)
            {
                let early = r.plan.phase == Phase::Waiting;
                self.wait_on_ramp(i, c, stop, early);
            }
        }
    }

    /// Whether a rider on the ground boards from the high block.
    pub(crate) fn goes_by_ramp(&self, i: usize) -> bool {
        let r = &self.riders[i];
        let cabin = self.cabin_index(r.journey.vehicle).map(|c| &self.cabins[c]);
        let stop = cabin.and_then(|c| c.plan.stops.get(usize::from(r.journey.origin)));
        r.person.avoids_steps()
            && r.plan.other_route.is_none()
            && stop.is_some_and(|s| !s.high_block.is_empty())
    }

    /// Puts a rider in line at the top of the ramp, or on the way there.
    pub(crate) fn wait_on_ramp(&mut self, i: usize, c: usize, stop: usize, early: bool) {
        let s = &self.cabins[c].plan.stops[stop];
        let (way, site) = (s.high_block.clone(), s.stop);
        let ahead = |k: &usize| {
            let (r, me) = (&self.riders[*k], &self.riders[i]);
            r.journey.vehicle == me.journey.vehicle
                && r.journey.origin == me.journey.origin
                && matches!(r.plan.phase, Phase::Waiting | Phase::Arriving)
                && self.goes_by_ramp(*k)
        };
        let back = SPACING * (0..i).filter(ahead).count() as f64;
        let (dir, _) = axes(s.heading);
        let facing = (s.heading_beside() + std::f64::consts::FRAC_PI_2) as f32;
        let side = if self.riders[i].id.0.is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let from = way[0] + (dir * side * 26.0).extend(0.0);
        let from = self.set_out(from, way[0]);
        let r = &mut self.riders[i];
        r.plan.rest = None;
        r.facing = facing;
        let (pos, phase, kind) = if early {
            r.plan.path.clear();
            let pos = before_end(&way, back);
            (pos, Phase::Waiting, ActivityKind::Stand)
        } else {
            r.plan.path = climb(&way, from, back);
            let kind = if r.person.wheeled() {
                ActivityKind::Roll
            } else {
                ActivityKind::Walk
            };
            (from, Phase::Arriving, kind)
        };
        r.plan.phase = phase;
        r.activity = Activity::new(kind, None);
        r.place = Place::Ground {
            stop: Some(site),
            pos,
        };
    }

    /// The place of number `k` in line at the top of the ramp where `c` stands,
    /// and the path there.
    pub(crate) fn up_ramp(&self, i: usize, c: usize, k: usize) -> (DVec3, VecDeque<DVec3>) {
        let way = self.cabins[c].way_here();
        let back = SPACING * k as f64;
        (before_end(way, back), climb(way, self.position(i), back))
    }

    /// The path to the foot of the ramp on which `p` lies.
    pub(crate) fn down_ramp(&self, p: DVec3) -> VecDeque<DVec3> {
        let on = self.ramps.iter().find(|w| along(w, p).is_some());
        on.map_or_else(VecDeque::new, |w| climb(w, p, f64::INFINITY))
    }

    /// Elevation of a ramp up to a train under `p`.
    pub fn ramp_under(&self, p: DVec3) -> Option<f64> {
        let near = |w: &&Vec<DVec3>| w[0].distance_squared(p) < 400.0;
        let mut found = self.ramps.iter().filter(near);
        found.find_map(|w| along(w, p)).map(|a| a.1.z)
    }

    /// Whether anybody waits for the plate at the front door, or crosses the
    /// plate.
    pub fn plate_wanted(&self, vehicle: VehicleId) -> bool {
        let Some(cabin) = self.cabin(vehicle) else {
            return false;
        };
        let Some(door) = cabin.door_at_ramp() else {
            return false;
        };
        self.riders.iter().any(|r| {
            r.journey.vehicle == Some(vehicle)
                && (r.plan.car, r.plan.door) == (0, door)
                && match r.plan.phase {
                    Phase::ToVehicle => !r.plan.turned_away,
                    Phase::SteppingIn => true,
                    Phase::ToDoor | Phase::AtDoor => cabin.stands_for(r),
                    _ => false,
                }
        })
    }

    /// Whether `r` can neither board nor leave here, whatever the operator does:
    /// the front door of the train is not at the high block.
    pub fn stranded(&self, r: &Rider) -> bool {
        let cabin = r.journey.vehicle.and_then(|v| self.cabin(v));
        cabin.is_some_and(|c| c.strands(r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Up along x to 10 m, across, and back.
    const WAY: [DVec3; 4] = [
        DVec3::ZERO,
        DVec3::new(10.0, 0.0, 0.5),
        DVec3::new(10.0, 1.2, 0.5),
        DVec3::new(6.0, 1.2, 0.8),
    ];

    #[test]
    fn riders_come_by_the_foot_and_go_around() {
        let from = DVec3::new(6.0, 4.0, 0.0);
        let path = climb(&WAY, from, 0.0);
        assert_eq!(Vec::from(path), WAY);
    }

    #[test]
    fn a_rider_on_the_ramp_moves_up_and_leaves_by_the_foot() {
        let second = before_end(&WAY, SPACING);
        let up = climb(&WAY, second, 0.0);
        assert_eq!(Vec::from(up), [WAY[3]]);
        let down = climb(&WAY, second, f64::INFINITY);
        assert_eq!(Vec::from(down), [WAY[2], WAY[1], WAY[0]]);
    }

    #[test]
    fn the_lower_lane_is_not_the_upper_one() {
        let lower = along(&WAY, DVec3::new(8.0, 0.0, 0.4)).unwrap();
        assert!((lower.0 - 8.0).abs() < 0.05, "{lower:?}");
        assert_eq!(along(&WAY, DVec3::new(6.0, 1.2, 0.0)), None);
    }
}
