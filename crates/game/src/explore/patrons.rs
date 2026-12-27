//! Riders of the buses and trains below the drone: they come to the stop, wait,
//! board, and get off.  Simpler than the player's riders, who have minds.

use std::f64::consts::PI;

use glam::{DVec2, DVec3};
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;
use rtd_core::network::{Mode, PatternStop, StopIx};
use rtd_core::ridership::{Ridership, StopRidership};
use rtd_core::time::ServiceTime;
use rtd_core::vehicle::VehicleSpec;
use rtd_schedule::curated::{RailPlatform, Side};
use rtd_schedule::{Call, Day, VehicleIx, along};
use rtd_traffic::{DT, Doing, Gait, Traffic, Vehicle, Walker, WalkerId, WalkerKind, With};
use rtd_world::World;
use rustc_hash::FxHashMap;

/// Meters around the middle of the picture in which stops have riders, and more
/// for the riders to leave.
const REACH: f64 = 190.0;
const BEYOND: f64 = 80.0;
/// Seconds between two looks at the schedule, and how far ahead those reach.
const EVERY: f64 = 5.0;
const AHEAD: f64 = 900.0;
/// Seconds behind schedule after which nobody waits any longer.
const LOST: f64 = 1200.0;
/// Riders at a stop where the counts are missing.
const USUAL: StopRidership = StopRidership {
    boardings: 0.8,
    alightings: 0.8,
    load: 8.0,
};
/// Most riders who board one vehicle at a stop.
const MOST: u32 = 30;
/// Seconds between two riders at the door of a bus who pay, and who do not.
const PAYS: f64 = 1.9;
const FOLLOWS: f64 = 1.2;
/// Half the width of a train, with the gap to the platform.
const EDGE: f64 = 1.45;
/// Sets riders apart from passersby.
const RIDER: u32 = 1 << 31;

/// A vehicle, a trip of the vehicle, and a stop of the trip.
type Key = (VehicleIx, usize, usize);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    /// On the way to the place to wait.
    Comes(DVec3),
    Waits,
    /// To the door, and then a step inside.
    Boards(DVec3, DVec3),
    Inside(DVec3),
    /// Out of the door, and then along the street.
    Alights(DVec3, DVec3),
    Leaves(DVec3),
}

/// Whoever boards or leaves one vehicle at one stop.
struct Party {
    /// When the vehicle ought to leave.
    due: f64,
    /// On the curb, or at the edge of the platform.
    edge: DVec3,
    ahead: DVec2,
    /// Away from the vehicle.
    out: DVec2,
    rail: bool,
    /// When riders come to the stop, the last one first.
    coming: Vec<f64>,
    alighting: u32,
    /// Seconds for which the vehicle has to stand.
    takes: f64,
    /// When the next rider gets on, and the next one off.
    next: Option<[f64; 2]>,
    gone: bool,
}

pub struct Patrons {
    parties: FxHashMap<Key, Party>,
    /// One for each of `walkers`.
    parts: Vec<(Key, Part)>,
    walkers: Vec<Walker>,
    planned: Option<(DVec2, f64)>,
    count: u32,
    rng: Pcg32,
}

impl Default for Patrons {
    fn default() -> Self {
        Self {
            parties: FxHashMap::default(),
            parts: Vec::new(),
            walkers: Vec::new(),
            planned: None,
            count: 0,
            rng: Pcg32::seed_from_u64(1),
        }
    }
}

/// A whole number of riders around an average.
fn draw(mean: f32, rng: &mut Pcg32) -> u32 {
    let wanted = mean * rng.random_range(0.5..1.5) + rng.random::<f32>();
    (wanted.max(0.0) as u32).min(MOST)
}

fn free(world: &World, p: DVec3) -> bool {
    let mut free = true;
    world.obstacles_near(p.truncate(), 0.6, |o| {
        let high = o.z.0 < p.z + 1.7 && o.z.1 > p.z + 0.2;
        free &= !high || o.distance(p.truncate()) > 0.4;
    });
    free
}

fn on_ground(world: &World, p: DVec3) -> DVec3 {
    let hit = world.ground_within(p.truncate(), p.z + 0.3, 1.5);
    p.with_z(hit.map_or(p.z, |h| h.z))
}

impl Party {
    fn new(
        key: Key,
        call: &Call,
        late: f64,
        day: &Day,
        ridership: Option<&Ridership>,
        time: f64,
    ) -> Option<Self> {
        let net = &day.schedule.net;
        let pattern = day.pattern_of(call);
        let PatternStop { stop, dist, .. } = &pattern.stops[key.2];
        let stop = &net.stops[stop.ix()];
        let shape = &net.shapes[pattern.shape.ix()];
        let (path, heading) = (shape.path.len() > 1).then(|| along(shape, (*dist).into()))?;
        let ahead = DVec2::from_angle(heading);
        let rail = day.route_of(call).mode != Mode::Bus;
        let pole = DVec3::from(stop.pos.map(f64::from));
        let platform = day.schedule.curated.rail_platforms.get(&stop.id);
        let left = platform.into_iter().flatten().max_by(|a, b| {
            let fit = |p: &RailPlatform| p.travel.direction().dot(ahead);
            fit(a).total_cmp(&fit(b))
        });
        let left = rail && left.is_some_and(|p| p.doors == Side::Left);
        let out = if left { ahead.perp() } else { -ahead.perp() };
        let edge = if rail {
            (path.truncate() + out * EDGE).extend(pole.z)
        } else {
            pole
        };
        let seed = u64::from(key.0.0) << 32 | (key.1 as u64) << 16 | key.2 as u64;
        let mut rng = Pcg32::seed_from_u64(seed);
        let counts = ridership.and_then(|r| r.trip(net, day.trip_of(call)));
        let usual = counts.and_then(|c| c.stops.get(key.2)).unwrap_or(&USUAL);
        let last = key.2 + 1 == pattern.stops.len();
        let boards = pattern.stops[key.2].pickup && !last;
        let boarding = if boards {
            draw(usual.boardings, &mut rng)
        } else {
            0
        };
        let alights = pattern.stops[key.2].drop_off && key.2 > 0;
        let alighting = if alights {
            draw(usual.alightings, &mut rng)
        } else {
            0
        };
        let due = f64::from(call.departure.0) + late;
        // Most come in the last minutes.
        let early = |rng: &mut Pcg32| 20.0 - 170.0 * rng.random_range(0.03f64..1.0).ln();
        let mut coming: Vec<f64> = (0..boarding).map(|_| due - early(&mut rng)).collect();
        coming.sort_by(|a, b| b.total_cmp(a));
        let takes = (f64::from(boarding) * PAYS + 3.0).max(f64::from(alighting) * FOLLOWS + 2.0);
        Some(Self {
            due,
            edge,
            ahead,
            out,
            rail,
            coming,
            alighting,
            takes: if boarding + alighting > 0 { takes } else { 0.0 },
            next: None,
            gone: due < time - 5.0,
        })
    }

    /// Somewhere to wait.
    fn spot(&self, world: &World, rng: &mut Pcg32) -> DVec3 {
        let (back, off) = if self.rail {
            (2.0..55.0, 0.9..2.8)
        } else {
            (-1.5..7.0, 0.2..1.8)
        };
        let mut at = self.edge;
        for _ in 0..8 {
            let p = self.edge.truncate() - self.ahead * rng.random_range(back.clone())
                + self.out * rng.random_range(off.clone());
            at = on_ground(world, p.extend(self.edge.z));
            if free(world, at) {
                break;
            }
        }
        at
    }

    /// Down the street or the platform, one way or the other.
    fn away(&self, from: DVec3, rng: &mut Pcg32) -> DVec3 {
        let way = rng.random_range(22.0..45.0) * if rng.random() { 1.0 } else { -1.0 };
        let side = self.out * rng.random_range(0.3..1.5);
        from + (self.ahead * way + side).extend(0.0)
    }
}

/// Middles of the doorways beside the curb or the platform, front first.
fn doorways(v: &Vehicle, spec: &VehicleSpec, party: &Party) -> Vec<DVec3> {
    let mut out = Vec::new();
    let mut before = 0.0;
    for s in &v.sections {
        let ahead = DVec2::from_angle(s.pose.heading);
        let side = ahead.perp() * ahead.perp().dot(party.out).signum();
        let right = ahead.perp().dot(party.out) < 0.0;
        for d in spec.doors.iter().filter(|d| d.right_side == right) {
            // Each car of a train is a section, and so is each part of a bus.
            let behind = f64::from(d.offset) - if party.rail { 0.0 } else { before };
            if (0.0..s.length).contains(&behind) {
                let at = s.pose.position.truncate() - ahead * behind + side * s.width / 2.0;
                out.push(at.extend(s.pose.position.z));
            }
        }
        before += s.length;
    }
    out
}

impl Patrons {
    pub fn walkers(&self) -> &[Walker] {
        &self.walkers
    }

    /// Moves everybody by a step of the traffic around `focus`.
    pub fn step(
        &mut self,
        world: &World,
        day: &Day,
        ridership: Option<&Ridership>,
        traffic: &mut Traffic,
        focus: DVec3,
        time: f64,
    ) {
        let at = focus.truncate();
        let fresh = self
            .planned
            .is_some_and(|(p, t)| p.distance(at) < 25.0 && (0.0..EVERY).contains(&(time - t)));
        if !fresh {
            self.planned = Some((at, time));
            self.plan(day, ridership, traffic, focus, time);
        }
        for w in &mut self.walkers {
            w.previous = (w.position, w.heading);
        }
        self.come(world, time);
        self.serve(world, day, traffic, time);
        self.walk(world);
    }

    /// Nobody, e.g., high above the streets.
    pub fn clear(&mut self, traffic: &mut Traffic) {
        if self.planned.is_some() {
            *self = Self::default();
            traffic.expect_riders(FxHashMap::default());
        }
    }

    fn plan(
        &mut self,
        day: &Day,
        ridership: Option<&Ridership>,
        traffic: &mut Traffic,
        focus: DVec3,
        time: f64,
    ) {
        let near = |p: DVec3, reach: f64| {
            p.truncate().distance(focus.truncate()) < reach && (p.z - focus.z).abs() < 12.0
        };
        self.parties
            .retain(|_, p| near(p.edge, REACH + BEYOND) && time - p.due < LOST);
        for i in (0..self.parts.len()).rev() {
            if !self.parties.contains_key(&self.parts[i].0) {
                self.remove(i);
            }
        }
        let (from, to) = (time - LOST, time + AHEAD);
        let [from, to] = [from, to].map(|t| ServiceTime(t as i32));
        for (i, s) in day.schedule.net.stops.iter().enumerate() {
            if s.is_station || !near(DVec3::from(s.pos.map(f64::from)), REACH) {
                continue;
            }
            let stop = StopIx(i as u32);
            for call in day.calls_between(stop, from, to) {
                let key = (call.vehicle, usize::from(call.trip), usize::from(call.seq));
                if self.parties.contains_key(&key) {
                    continue;
                }
                let due = f64::from(call.departure.0);
                let late = traffic.forecast(call.vehicle, key.1, due).max(0.0);
                if let Some(p) = Party::new(key, call, late, day, ridership, time) {
                    self.parties.insert(key, p);
                }
            }
        }
        let stands = self.parties.iter().map(|(k, p)| (*k, p.takes));
        traffic.expect_riders(stands.collect());
    }

    fn remove(&mut self, i: usize) {
        self.parts.swap_remove(i);
        self.walkers.swap_remove(i);
    }

    fn add(&mut self, key: Key, part: Part, position: DVec3, heading: f64) {
        self.count = (self.count + 1) % RIDER;
        let rng = &mut self.rng;
        let kind = match rng.random_range(0..10) {
            0 | 1 => WalkerKind::Student,
            2 | 3 => WalkerKind::OfficeWorker,
            _ => WalkerKind::Adult,
        };
        let with = match rng.random_range(0..12) {
            0 => With::Tote,
            1 => With::Cup,
            2 => With::Groceries,
            _ => With::Alone,
        };
        let doing = if rng.random::<f64>() < 0.4 {
            Doing::Phone
        } else {
            Doing::Nothing
        };
        self.walkers.push(Walker {
            id: WalkerId(RIDER + self.count),
            kind,
            with,
            look: rng.random(),
            position,
            heading,
            previous: (position, heading),
            speed: 0.0,
            gait: Gait::Walking,
            doing,
            presence: 1.0,
        });
        self.parts.push((key, part));
    }

    /// Lets riders come to the stops.
    fn come(&mut self, world: &World, time: f64) {
        let mut new = Vec::new();
        for (key, p) in &mut self.parties {
            while let Some(at) = p.coming.pop_if(|t| *t <= time) {
                if p.gone {
                    continue;
                }
                let spot = p.spot(world, &mut self.rng);
                // Whoever came earlier stands there already.
                if at < time - 5.0 {
                    let street = (-p.out).to_angle() + self.rng.random_range(-0.7..0.7);
                    new.push((*key, Part::Waits, spot, street));
                } else {
                    let from = p.away(spot, &mut self.rng);
                    new.push((*key, Part::Comes(spot), on_ground(world, from), 0.0));
                }
            }
        }
        for (key, part, position, heading) in new {
            self.add(key, part, position, heading);
        }
    }

    /// Lets riders on and off the vehicles with open doors.
    fn serve(&mut self, world: &World, day: &Day, traffic: &Traffic, time: f64) {
        let mut new = Vec::new();
        for v in traffic.vehicles() {
            let Some(s) = &v.service else { continue };
            let key = (s.vehicle, s.trip, s.next_stop);
            let Some(p) = self.parties.get_mut(&key) else {
                continue;
            };
            let open = v.speed < 0.1 && v.doors > 0.95;
            if !open || p.gone {
                // The doors closed, or the bus drives on.
                p.gone |= p.next.is_some() && v.doors < 0.5;
                continue;
            }
            let Some(spec) = s.spec.map(|s| &day.schedule.curated.specs[s.0 as usize]) else {
                continue;
            };
            let doors = doorways(v, spec, p);
            let (Some(&front), Some(&rear)) = (doors.first(), doors.last()) else {
                continue;
            };
            let next = p.next.get_or_insert([time + 0.5, time + 0.3]);
            let inside = |d: DVec3| {
                let step = if p.rail { 0.0 } else { 0.35 };
                d - (p.out * 0.9).extend(-step)
            };
            if time >= next[0] {
                let mut waits = self.parts.iter().zip(&self.walkers).enumerate();
                let first = waits.find(|(_, (part, _))| **part == (key, Part::Waits));
                if let Some((i, (_, w))) = first {
                    let at = w.position;
                    let gap = |d: &DVec3| d.truncate().distance(at.truncate());
                    let closest = doors.iter().min_by(|a, b| gap(a).total_cmp(&gap(b)));
                    let door = if p.rail {
                        *closest.unwrap_or(&front)
                    } else {
                        front
                    };
                    next[0] = time + if p.rail { 0.4 } else { PAYS };
                    self.parts[i].1 = Part::Boards(door, inside(door));
                }
            }
            if time >= next[1] && p.alighting > 0 {
                p.alighting -= 1;
                let door = if p.rail {
                    doors[self.rng.random_range(0..doors.len())]
                } else {
                    rear
                };
                next[1] = time + if p.rail { 0.5 } else { FOLLOWS };
                let curb = on_ground(world, door + (p.out * 1.1).extend(0.0));
                let away = p.away(curb, &mut self.rng);
                let part = Part::Alights(curb, away);
                new.push((key, part, inside(door), p.out.to_angle()));
            }
        }
        for (key, part, position, heading) in new {
            self.add(key, part, position, heading);
        }
        for (key, p) in &mut self.parties {
            if p.gone && p.next.take().is_some() || time - p.due > LOST / 2.0 && !p.gone {
                p.gone = true;
                for ((k, part), w) in self.parts.iter_mut().zip(&self.walkers) {
                    if k == key && matches!(part, Part::Waits | Part::Comes(_)) {
                        *part = Part::Leaves(p.away(w.position, &mut self.rng));
                    }
                }
            }
        }
    }

    fn walk(&mut self, world: &World) {
        for i in (0..self.parts.len()).rev() {
            let ((key, part), w) = (&mut self.parts[i], &mut self.walkers[i]);
            let (to, pace) = match *part {
                Part::Waits => {
                    w.speed = 0.0;
                    continue;
                }
                Part::Comes(to) | Part::Leaves(to) => (to, 1.35),
                Part::Boards(to, _) => (to, 1.7),
                Part::Inside(to) | Part::Alights(to, _) => (to, 1.1),
            };
            let way = to.truncate() - w.position.truncate();
            let step = pace * DT;
            if way.length() > step {
                let turn = (way.to_angle() - w.heading + PI).rem_euclid(2.0 * PI) - PI;
                w.heading += turn.clamp(-4.0 * DT, 4.0 * DT);
                w.speed = pace;
                let p = w.position + (way.normalize() * step).extend(0.0);
                w.position = match part {
                    Part::Inside(_) | Part::Alights(..) => {
                        p.with_z(p.z + (to.z - p.z) * (step / way.length()))
                    }
                    _ => on_ground(world, p),
                };
                continue;
            }
            *part = match *part {
                Part::Comes(_) => {
                    let party = self.parties.get(key);
                    w.heading = party.map_or(w.heading, |p| (-p.out).to_angle());
                    Part::Waits
                }
                Part::Boards(_, inside) => Part::Inside(inside),
                Part::Alights(_, away) => Part::Leaves(away),
                Part::Waits | Part::Inside(_) | Part::Leaves(_) => {
                    self.remove(i);
                    continue;
                }
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riders_match_the_counts_on_average() {
        let mut rng = Pcg32::seed_from_u64(3);
        let total: u32 = (0..4000).map(|_| draw(2.4, &mut rng)).sum();
        assert!((2.2..2.6).contains(&(f64::from(total) / 4000.0)));
    }
}
