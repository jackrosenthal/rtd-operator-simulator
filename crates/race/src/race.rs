//! The rules of a race: the start, laps, pickups, and the finish.

use std::sync::Arc;

use glam::Vec2;
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;
use serde::{Deserialize, Serialize};

use crate::body::Body;
use crate::bus::{self, Bus, Controls};
use crate::course::Course;
use crate::{DT, RATE, SEATS, wrap};

/// Step at which the race starts, after the countdown.
pub const GO: u32 = 4 * RATE;
pub const MOST_LAPS: u8 = 5;
/// Seconds which others have left once the first bus finishes.
pub const PATIENCE: f32 = 45.0;
/// Pickups side by side in a row, as shares of the way to the edge.
pub const ROW: [f32; 3] = [0.55, 0.0, -0.55];
/// Seconds until a pickup returns.
const RETURN: f32 = 4.0;
/// Seconds during which cones stay, and the most of them.
const CONE_LIFE: f32 = 40.0;
pub(crate) const MOST_CONES: usize = 18;
/// Meters within which others feel the horn.
pub const LOUD: f32 = 18.0;
/// Meters to a bus ahead which a transfer reaches.
const TRANSFER: f32 = 150.0;
/// Meters before the finish without transfers.
const SETTLED: f32 = 300.0;
/// Seconds before the start at which pressing the pedal earns a boost.
const EARLY: std::ops::RangeInclusive<f32> = 0.12..=0.75;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pickup {
    /// A boost.
    GreenWave,
    /// Pushes the buses nearby aside.
    Horn,
    /// Leaves three cones behind the bus.
    RoadWork,
    /// Trades places with the next bus ahead.
    Transfer,
}

impl Pickup {
    pub fn name(self) -> &'static str {
        match self {
            Self::GreenWave => "Green Wave",
            Self::Horn => "Air Horn",
            Self::RoadWork => "Road Work",
            Self::Transfer => "Transfer",
        }
    }
}

/// What stays the same during a race.
#[derive(Clone, Debug)]
pub struct Track {
    pub course: Arc<Course>,
    /// By place on the grid.
    pub bodies: Vec<Body>,
    pub laps: u8,
    pub pickups: bool,
    pub seed: u64,
}

impl Track {
    /// Meters from the start to the finish.
    pub fn distance(&self) -> f32 {
        self.course.length * f32::from(self.laps)
    }

    /// Where each pickup floats.
    pub fn boxes(&self) -> impl Iterator<Item = Vec2> {
        let rows = self.pickups.then_some(&self.course.pickups);
        rows.into_iter().flatten().flat_map(|&along| {
            let s = self.course.station(along);
            ROW.map(|o| s.at(o * if o > 0.0 { s.left } else { s.right }))
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cone {
    pub position: Vec2,
    /// Step at which somebody put the cone down.
    pub since: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Racer {
    pub bus: Bus,
    pub controls: Controls,
    /// Whether the computer drives.
    pub robot: bool,
    /// Seconds after the start at which each lap ended.
    pub laps: Vec<f32>,
    pub pickup: Option<Pickup>,
    /// Whether the button of a pickup was down in the last step.
    pub(crate) pressed: bool,
    /// Seconds for which the horn still sounds.
    pub horn: f32,
    /// Seconds for which the bus has faced the wrong way.
    pub wrong: f32,
    /// Seconds for which the pedal was down before the start.
    pub(crate) rev: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Race {
    pub step: u32,
    pub racers: Vec<Racer>,
    pub cones: Vec<Cone>,
    /// Step at which each pickup returns.
    pub taken: Vec<u32>,
    /// Step at which the race ended.
    pub ended: Option<u32>,
}

impl Race {
    /// `robots` holds, for each place on the grid, whether the computer drives.
    pub fn new(track: &Track, robots: &[bool]) -> Self {
        let racer = |(place, &robot): (usize, &bool)| {
            let (position, heading, along) = track.course.grid(place);
            Racer {
                bus: Bus::placed(position, heading, along),
                robot,
                ..Racer::default()
            }
        };
        Self {
            step: 0,
            racers: robots.iter().enumerate().map(racer).collect(),
            cones: Vec::new(),
            taken: vec![0; track.boxes().count()],
            ended: None,
        }
    }

    /// Seconds since the start, negative during the countdown.
    pub fn time(&self) -> f32 {
        (self.step as f32 - GO as f32) * DT
    }

    /// Seconds after the start at which a racer finished.
    pub fn finish(&self, track: &Track, racer: usize) -> Option<f32> {
        let laps = &self.racers[racer].laps;
        laps.get(usize::from(track.laps) - 1).copied()
    }

    /// The racers, first place first.
    pub fn order(&self, track: &Track) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.racers.len()).collect();
        order.sort_by(|&a, &b| {
            let time = |i| self.finish(track, i).unwrap_or(f32::INFINITY);
            let along = |i: usize| self.racers[i].bus.along;
            time(a)
                .total_cmp(&time(b))
                .then(along(b).total_cmp(&along(a)))
        });
        order
    }

    /// Whether a race from the network fits the track, and every number makes
    /// sense.
    pub fn fits(&self, track: &Track) -> bool {
        let count = track.bodies.len();
        count <= SEATS
            && self.racers.len() == count
            && self.cones.len() <= MOST_CONES
            && self.taken.len() == track.boxes().count()
            && self
                .cones
                .iter()
                .all(|c| c.position.is_finite() && c.position.abs().max_element() < 1e4)
            && self.racers.iter().all(|r| {
                r.bus.finite()
                    && r.laps.len() <= usize::from(MOST_LAPS)
                    && [r.horn, r.wrong, r.rev]
                        .iter()
                        .chain(&r.laps)
                        .all(|v| v.is_finite() && (0.0..1e5).contains(v))
            })
    }

    /// Goes one step ahead with each racer's `controls` in place.
    pub fn step(&mut self, track: &Track) {
        self.step += 1;
        if self.step <= GO {
            self.count_down();
            return;
        }
        let time = self.time();
        let before: Vec<f32> = self.racers.iter().map(|r| r.bus.along).collect();
        for (r, body) in self.racers.iter_mut().zip(&track.bodies) {
            let holds = |b| r.controls.holds(b);
            if holds(Controls::RETURN) && r.bus.ghost == 0.0 && r.bus.speed().abs() < 6.0 {
                r.bus.restore(&track.course);
            }
            r.bus.step(body, r.controls, &track.course);
            r.horn = (r.horn - DT).max(0.0);
            let ahead = track.course.station(r.bus.along).forward;
            let wrong = r.bus.forward().dot(ahead) < -0.3;
            r.wrong = if wrong { r.wrong + DT } else { 0.0 };
        }
        for i in 1..self.racers.len() {
            let (first, rest) = self.racers.split_at_mut(i);
            let b = &mut rest[0].bus;
            for (j, a) in first.iter_mut().enumerate() {
                bus::bump((&mut a.bus, &track.bodies[j]), (b, &track.bodies[i]));
            }
        }
        if track.pickups {
            self.take(track);
            for i in 0..self.racers.len() {
                let down = self.racers[i].controls.holds(Controls::PICKUP);
                if down && !self.racers[i].pressed {
                    self.spend(track, i);
                }
                self.racers[i].pressed = down;
            }
        }
        for (r, was) in self.racers.iter_mut().zip(before) {
            let line = (r.laps.len() + 1) as f32 * track.course.length;
            if r.laps.len() < usize::from(track.laps) && r.bus.along >= line {
                let share = (r.bus.along - line) / (r.bus.along - was).max(1e-3);
                r.laps.push(time - share.clamp(0.0, 1.0) * DT);
            }
        }
        if self.ended.is_none() && self.over(track) {
            self.ended = Some(self.step);
        }
    }

    fn count_down(&mut self) {
        let go = self.step == GO;
        for r in &mut self.racers {
            let down = r.controls.pedal() > 0.5;
            r.rev = if down { r.rev + DT } else { 0.0 };
            if go && EARLY.contains(&r.rev) {
                r.bus.boost = 1.1;
            }
        }
    }

    fn over(&self, track: &Track) -> bool {
        let times = (0..self.racers.len()).map(|i| self.finish(track, i));
        let first = times.clone().flatten().fold(f32::INFINITY, f32::min);
        let mut players = times.zip(&self.racers).filter(|(_, r)| !r.robot).peekable();
        let alone = players.peek().is_none();
        self.time() > first + PATIENCE || !alone && players.all(|(t, _)| t.is_some())
    }

    /// Lets buses take pickups and run over cones.
    fn take(&mut self, track: &Track) {
        let order = self.order(track);
        for (k, p) in track.boxes().enumerate() {
            if self.taken[k] > self.step {
                continue;
            }
            for (place, &i) in order.iter().enumerate() {
                let body = &track.bodies[i];
                let r = &mut self.racers[i];
                if r.pickup.is_some() || r.laps.len() >= usize::from(track.laps) {
                    continue;
                }
                if bus::distance(&r.bus, body, p) < body.radius + 1.0 {
                    let seed = track.seed ^ (u64::from(self.step) << 8);
                    let behind = place as f32 / (order.len().max(2) - 1) as f32;
                    r.pickup = Some(draw(seed, i as u64, behind));
                    self.taken[k] = self.step + (RETURN * RATE as f32) as u32;
                    break;
                }
            }
        }
        let (step, racers) = (self.step, &mut self.racers);
        self.cones.retain(|c| {
            if step.saturating_sub(c.since) as f32 * DT > CONE_LIFE {
                return false;
            }
            let mut buses = racers.iter_mut().zip(&track.bodies);
            let hit = buses.find(|(r, body)| {
                r.bus.ghost == 0.0 && bus::distance(&r.bus, body, c.position) < body.radius + 0.3
            });
            let Some((r, _)) = hit else { return true };
            r.bus.slowed = 1.2;
            r.bus.blow = r.bus.blow.max(3.0);
            false
        });
    }

    fn spend(&mut self, track: &Track, i: usize) {
        let Some(pickup) = self.racers[i].pickup else {
            return;
        };
        match pickup {
            Pickup::GreenWave => {
                let bus = &mut self.racers[i].bus;
                bus.boost = bus.boost.max(1.7);
                bus.slowed = 0.0;
            }
            Pickup::Horn => {
                let from = self.racers[i].bus.position;
                self.racers[i].horn = 1.0;
                for (j, r) in self.racers.iter_mut().enumerate() {
                    let away = r.bus.position - from;
                    let near = 1.0 - away.length() / LOUD;
                    if j == i || near <= 0.0 || r.bus.ghost > 0.0 {
                        continue;
                    }
                    let push = away.normalize_or(Vec2::X) * (5.0 + 6.0 * near);
                    r.bus.velocity += push / track.bodies[j].mass;
                    r.bus.spin += r.bus.forward().perp_dot(push).signum() * 0.5;
                    r.bus.blow = r.bus.blow.max(4.0);
                }
            }
            Pickup::RoadWork => {
                let (bus, body) = (&self.racers[i].bus, &track.bodies[i]);
                let end = bus.spines(body).into_iter().flatten().last();
                let Some((_, end)) = end else { return };
                let back = -Vec2::from_angle(bus.tail);
                let since = self.step;
                let row = [-2.4, 0.0, 2.4].map(|x| Cone {
                    position: end + back * (body.radius + 2.0) + back.perp() * x,
                    since,
                });
                self.cones.extend(row);
                let extra = self.cones.len().saturating_sub(MOST_CONES);
                self.cones.drain(..extra);
            }
            Pickup::Transfer => {
                let Some(j) = self.transfer(track, i) else {
                    return;
                };
                let (a, b) = (self.racers[i].bus, self.racers[j].bus);
                for (k, there) in [(i, b), (j, a)] {
                    let here = self.racers[k].bus;
                    self.racers[k].bus = Bus {
                        velocity: there.forward() * here.speed().max(6.0),
                        ghost: 1.5,
                        boost: here.boost,
                        held: here.held,
                        offset: there.offset,
                        ..Bus::placed(there.position, wrap(there.heading), there.along)
                    };
                }
            }
        }
        self.racers[i].pickup = None;
    }

    /// The bus with which a transfer would trade places.
    pub fn transfer(&self, track: &Track, i: usize) -> Option<usize> {
        let limit = track.distance() - SETTLED;
        let here = self.racers[i].bus.along;
        let ahead = |&j: &usize| {
            let there = self.racers[j].bus.along;
            j != i && there > here && there < limit.min(here + TRANSFER)
        };
        let along = |j: &usize| self.racers[*j].bus.along;
        (0..self.racers.len())
            .filter(ahead)
            .min_by(|a, b| along(a).total_cmp(&along(b)))
    }
}

/// Those further behind get more help.  `behind` goes from 0 for the leader to 1.
fn draw(seed: u64, stream: u64, behind: f32) -> Pickup {
    let chances = [
        (Pickup::GreenWave, 0.25, 0.50),
        (Pickup::Horn, 0.30, 0.18),
        (Pickup::RoadWork, 0.45, 0.07),
        (Pickup::Transfer, 0.0, 0.25),
    ];
    let mut left: f32 = Pcg32::seed_from_u64(seed.wrapping_add(stream)).random();
    for (pickup, first, last) in chances {
        left -= first + (last - first) * behind;
        if left < 0.0 {
            return pickup;
        }
    }
    Pickup::GreenWave
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::Roster;
    use crate::course::tests::oval;

    fn track(count: usize, laps: u8) -> Track {
        let roster = Roster::load().unwrap();
        let body = roster.get(roster.find("gillig-lf40-6300").unwrap());
        Track {
            course: Arc::new(oval()),
            bodies: vec![body.unwrap().body; count],
            laps,
            pickups: true,
            seed: 1,
        }
    }

    fn started(track: &Track) -> Race {
        let mut race = Race::new(track, &vec![false; track.bodies.len()]);
        race.step = GO;
        race
    }

    /// Puts a bus on the course, moving with `speed`.
    fn put(race: &mut Race, track: &Track, i: usize, along: f32, speed: f32) {
        let s = track.course.station(along);
        let mut bus = Bus::placed(s.middle, s.forward.to_angle(), along);
        bus.velocity = s.forward * speed;
        race.racers[i].bus = bus;
    }

    #[test]
    fn a_lap_counts_once_however_often_a_bus_crosses_the_line() {
        let t = track(1, 3);
        let mut race = started(&t);
        put(&mut race, &t, 0, t.course.length - 0.1, 20.0);
        race.step(&t);
        assert_eq!(race.racers[0].laps.len(), 1);
        put(&mut race, &t, 0, t.course.length + 0.1, -20.0);
        race.step(&t);
        assert!(race.racers[0].bus.along < t.course.length);
        put(&mut race, &t, 0, t.course.length - 0.1, 20.0);
        race.step(&t);
        assert_eq!(race.racers[0].laps.len(), 1);
    }

    #[test]
    fn backing_over_the_start_line_ends_no_lap() {
        let t = track(1, 1);
        let mut race = started(&t);
        put(&mut race, &t, 0, 0.1, -20.0);
        race.step(&t);
        put(&mut race, &t, 0, -0.1, 20.0);
        race.step(&t);
        assert!(race.racers[0].laps.is_empty());
    }

    #[test]
    fn finishers_come_before_those_still_driving() {
        let t = track(3, 1);
        let mut race = started(&t);
        put(&mut race, &t, 0, 500.0, 0.0);
        put(&mut race, &t, 1, 600.0, 0.0);
        put(&mut race, &t, 2, 100.0, 0.0);
        race.racers[2].laps.push(40.0);
        assert_eq!(race.order(&t), [2, 1, 0]);
        race.racers[0].laps.push(39.99);
        assert_eq!(race.order(&t), [0, 2, 1]);
    }

    #[test]
    fn a_transfer_trades_places_but_not_near_the_finish() {
        let t = track(2, 1);
        let mut race = started(&t);
        put(&mut race, &t, 0, 100.0, 10.0);
        put(&mut race, &t, 1, 180.0, 10.0);
        race.racers[0].pickup = Some(Pickup::Transfer);
        race.racers[0].controls.buttons = Controls::PICKUP;
        race.step(&t);
        assert!(race.racers[0].bus.along > 170.0 && race.racers[1].bus.along < 110.0);
        assert_eq!(race.racers[0].pickup, None);

        let near = t.distance() - 100.0;
        put(&mut race, &t, 0, near - 50.0, 10.0);
        put(&mut race, &t, 1, near, 10.0);
        assert_eq!(race.transfer(&t, 0), None);
    }
}
