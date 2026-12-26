//! Benches, shelter walls, and trash cans where riders wait.

use std::collections::VecDeque;

use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

use crate::activity::{ActivityKind, Place};
use crate::rider::Rider;
use crate::world::{Phase, World};

/// How far riders go for a place to rest, in meters.
const REACH: f64 = 12.0;
/// From a place to rest to where a rider stands up, in meters.
const STEP: f64 = 0.55;
/// Meters up or down to a place on the same floor.  A street may run above a bus
/// hall.
const LEVEL: f64 = 1.0;
/// Meters within which two places to rest are the same one.
const HERE: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FixtureKind {
    /// Room for one on a bench.
    Seat,
    /// Room for one against a wall.
    Wall,
    Can,
}

/// Something on the street which a waiting rider uses or walks around.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Fixture {
    pub kind: FixtureKind,
    pub pos: DVec3,
    /// Direction which a rider there faces, in radians counterclockwise from
    /// east.
    pub facing: f64,
}

impl Fixture {
    fn front(&self) -> DVec3 {
        self.pos + (DVec2::from_angle(self.facing) * STEP).extend(0.0)
    }

    fn activity(&self) -> ActivityKind {
        match self.kind {
            FixtureKind::Seat => ActivityKind::SitOnBench,
            _ => ActivityKind::LeanOnShelter,
        }
    }
}

fn level(a: DVec3, b: DVec3) -> bool {
    (a.z - b.z).abs() < LEVEL
}

impl Rider {
    /// The bench or wall where the rider rests.
    pub fn rests(&self) -> Option<&Fixture> {
        let Place::Ground { pos, .. } = self.place else {
            return None;
        };
        self.plan
            .rest
            .as_ref()
            .filter(|f| self.plan.path.is_empty() && f.pos.distance(pos) < HERE)
    }
}

impl World {
    /// What stands at the stops near the player.  Replaces the previous list.
    pub fn set_fixtures(&mut self, fixtures: Vec<Fixture>) {
        self.fixtures = fixtures;
        // Riders may have come before the benches.
        for i in 0..self.riders.len() {
            let gone = |f: &Fixture| self.fixtures.iter().all(|o| o.pos.distance(f.pos) > HERE);
            if self.riders[i].plan.rest.as_ref().is_some_and(gone) {
                self.rise(i);
            }
            let r = &self.riders[i];
            let waits =
                matches!(r.plan.phase, Phase::Waiting | Phase::Arriving) && r.plan.rest.is_none();
            let Place::Ground { stop, pos } = r.place else {
                continue;
            };
            let vehicle = r.journey.vehicle;
            let Some(cabin) = vehicle.and_then(|v| self.cabin(v)).filter(|_| waits) else {
                continue;
            };
            let Some(s) = cabin.plan.stops.get(usize::from(r.journey.origin)) else {
                continue;
            };
            if self.goes_by_ramp(i) {
                continue;
            }
            let step = (DVec2::from_angle(s.heading) * 0.35).extend(0.0);
            if let Some(&to) = r.plan.path.back() {
                let to = self.clear_of_fixtures(to, step);
                self.riders[i].plan.path.pop_back();
                self.riders[i].plan.path.push_back(to);
            } else {
                let pos = self.clear_of_fixtures(pos, step);
                self.riders[i].place = Place::Ground { stop, pos };
            }
        }
    }

    /// Sends a waiting rider to a free place for `kind`, and tells whether
    /// there is one.  A rider at rest stays.
    pub(crate) fn go_rest(&mut self, i: usize, kind: ActivityKind) -> bool {
        if self.goes_by_ramp(i) {
            return false;
        }
        let from = self.position(i);
        let taken = |f: &Fixture| {
            self.riders
                .iter()
                .filter_map(|r| r.plan.rest)
                .any(|o| o.pos.distance(f.pos) < 0.3)
        };
        let best = self
            .fixtures
            .iter()
            .filter(|f| f.kind != FixtureKind::Can && f.activity() == kind)
            .filter(|f| level(f.pos, from) && f.pos.distance(from) < REACH && !taken(f))
            .min_by(|a, b| a.pos.distance(from).total_cmp(&b.pos.distance(from)))
            .copied();
        let Some(f) = best else { return false };
        let r = &mut self.riders[i];
        r.plan.path = VecDeque::from([f.front(), f.pos]);
        r.plan.rest = Some(f);
        self.moving(i);
        true
    }

    /// Gets a rider up from a bench or a wall.
    pub(crate) fn rise(&mut self, i: usize) {
        let r = &mut self.riders[i];
        if let Some(f) = r.plan.rest.take() {
            r.plan.path = VecDeque::from([f.front()]);
            self.moving(i);
        }
    }

    /// Moves a waiting rider to or from a place to rest, and tells whether the
    /// rider is still under way.
    pub(crate) fn shift(&mut self, i: usize, dt: f32) -> bool {
        if self.riders[i].plan.path.is_empty() {
            return false;
        }
        let pace = self.riders[i].person.body.pace;
        if self.walk(i, pace, dt) {
            let rest = self.riders[i].plan.rest;
            if let Some(f) = rest {
                self.riders[i].facing = f.facing as f32;
            }
            let kind = rest.map_or(ActivityKind::Stand, |f| f.activity());
            self.set_activity(i, kind, None);
        }
        true
    }

    /// The nearest place to `at`, going by steps of `step`, which no bench or
    /// trash can takes up.
    pub(crate) fn clear_of_fixtures(&self, at: DVec3, step: DVec3) -> DVec3 {
        let free = |p: DVec3| {
            self.fixtures
                .iter()
                .filter(|f| f.kind != FixtureKind::Wall && level(f.pos, p))
                .all(|f| f.pos.truncate().distance(p.truncate()) > 0.65)
        };
        (0..20)
            .flat_map(|k| [at + step * f64::from(k), at - step * f64::from(k)])
            .find(|&p| free(p))
            .unwrap_or(at)
    }
}
