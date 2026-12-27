//! Room on board, and whom a full vehicle leaves at a stop.

use std::collections::HashSet;

use rtd_core::network::StopIx;
use serde::{Deserialize, Serialize};

use crate::VehicleId;
use crate::activity::Place;
use crate::event::{Assistance, EventKind};
use crate::interior::SeatKind;
use crate::person::{Mobility, Vision};
use crate::rider::Rider;
use crate::world::{Phase, World};

/// How far behind the frontmost standing spot the front of a bus reaches.
const FRONT: f32 = 2.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Fullness {
    /// Seats are free.
    Seats,
    StandingRoom,
    /// Standees fill the front of the aisle, and places behind them are free.
    /// Nobody boards until they move back, by themselves or because of
    /// `OperatorAction::AskToMove`.
    Blocked,
    /// Every seat and standing spot is taken or spoken for.
    Full,
}

/// Riders whom the vehicle left at a stop, on purpose or for lack of room.
/// Leaves out those who came too late, and those whose bicycles did not fit
/// on the rack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassUp {
    pub stop: StopIx,
    pub riders: u16,
    /// Riders with a mobility aid or without sight, whom RTD never lets an
    /// operator pass.
    pub protected: u16,
    /// The doors opened at the stop.
    pub served: bool,
    pub fullness: Fullness,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PassUpVerdict {
    /// No room was left.  The operator owes dispatch message 10, "Full Bus".
    Justified,
    /// Room was left behind standees, whom the operator should have asked to
    /// move back.
    AskFirst,
    /// Even a full bus must stop for a protected rider.
    MustServe,
    Unjustified,
}

impl PassUp {
    pub fn verdict(&self) -> PassUpVerdict {
        match self.fullness {
            _ if self.protected > 0 && !self.served => PassUpVerdict::MustServe,
            Fullness::Full => PassUpVerdict::Justified,
            Fullness::Blocked => PassUpVerdict::AskFirst,
            _ => PassUpVerdict::Unjustified,
        }
    }
}

pub(crate) fn protected(r: &Rider) -> bool {
    r.person.mobility != Mobility::Unaided || matches!(r.person.vision, Vision::Blind { .. })
}

impl World {
    /// Free places for wheelchairs in all cars.
    pub fn free_areas(&self, vehicle: VehicleId) -> usize {
        let cabin = self.cabin_index(Some(vehicle)).map(|c| &self.cabins[c]);
        let areas = cabin.into_iter().flat_map(|c| c.areas.iter().flatten());
        areas.filter(|a| a.is_none()).count()
    }

    /// `None` when no trip is under way.
    pub fn fullness(&self, vehicle: VehicleId) -> Option<Fullness> {
        let c = self.cabin_index(Some(vehicle))?;
        let cars = 0..self.cabins[c].cars.len();
        if cars.clone().all(|k| self.room(c, k, 0, None) <= 0) {
            return Some(Fullness::Full);
        }
        if self.blocked(c, 0) {
            return Some(Fullness::Blocked);
        }
        let seats = cars.clone().any(|k| {
            let taken = &self.cabins[c].seats[k];
            taken.iter().any(Option::is_none)
        });
        Some(if seats {
            Fullness::Seats
        } else {
            Fullness::StandingRoom
        })
    }

    /// Whether a full bus may drive past a stop, given by the index in the
    /// plan: nobody on board rang, and nobody protected waits there.
    pub fn may_pass(&self, vehicle: VehicleId, stop: usize) -> bool {
        let Some(cabin) = self.cabin(vehicle) else {
            return false;
        };
        let waits = |r: &Rider| {
            r.journey.vehicle == Some(vehicle)
                && r.plan.other_route.is_none()
                && usize::from(r.journey.origin) == stop
                && matches!(r.place, Place::Ground { .. })
                && r.journey.boarded.is_none()
        };
        self.fullness(vehicle) == Some(Fullness::Full)
            && !cabin.stop_requested
            && !cabin.serves_every_stop()
            && !self.riders.iter().any(|r| waits(r) && protected(r))
    }

    /// Passed-up riders since the last call, by vehicle.
    pub fn drain_pass_ups(&mut self) -> std::vec::Drain<'_, (VehicleId, PassUp)> {
        self.pass_ups.drain(..)
    }

    /// Whom `i` travels with, by the leader's id.
    fn group(&self, i: usize) -> u64 {
        group(&self.riders[i])
    }

    /// Places in a car which nobody has or is about to take, once `chairs`
    /// more wheelchairs are aboard.  Leaves out what is held for `party`.
    pub(crate) fn room(&self, c: usize, car: usize, chairs: usize, party: Option<u64>) -> i32 {
        let cabin = &self.cabins[c];
        let expected = self.expected(c);
        let (mut riders, mut chairs) = (0, chairs);
        for r in &self.riders {
            match r.place {
                Place::Aboard {
                    vehicle, car: k, ..
                } if vehicle == cabin.id && usize::from(k) == car => {
                    let leaving = matches!(
                        r.plan.phase,
                        Phase::ToDoor | Phase::AtDoor | Phase::UnloadingBike
                    );
                    if !r.person.takes_area() {
                        riders += i32::from(!leaving);
                    } else if r.securement.is_none() && !leaving {
                        chairs += 1;
                    }
                }
                Place::Ground { .. }
                    if r.journey.vehicle == Some(cabin.id)
                        && r.journey.boarded.is_none()
                        && Some(group(r)) != party
                        && r.plan.car == car
                        && expected.contains(&group(r)) =>
                {
                    if r.person.takes_area() {
                        chairs += 1;
                    } else {
                        riders += 1;
                    }
                }
                _ => {}
            }
        }
        let mut lost: Vec<bool> = cabin.areas[car].iter().map(Option::is_some).collect();
        for area in lost.iter_mut().filter(|l| !**l) {
            if chairs == 0 {
                break;
            }
            *area = true;
            chairs -= 1;
        }
        if chairs > 0 {
            return -1;
        }
        let interior = &cabin.cars[car];
        let usable = |k: &SeatKind| match k {
            SeatKind::Flip(n) => !lost.get(usize::from(*n)).copied().unwrap_or(false),
            _ => true,
        };
        let seats = interior.seats.iter().filter(|s| usable(&s.kind)).count();
        (seats + interior.standing.len()) as i32 - riders - cabin.held(car) as i32
    }

    /// Parties at the stop which are sure to have places, because one of them
    /// is aboard, or has given a bag to the operator.
    fn expected(&self, c: usize) -> HashSet<u64> {
        let id = self.cabins[c].id;
        let claims = |r: &&Rider| match r.place {
            Place::Aboard { vehicle, .. } => vehicle == id,
            _ => {
                r.journey.vehicle == Some(id)
                    && (r.plan.phase == Phase::Stowing || r.plan.presented)
            }
        };
        self.riders.iter().filter(claims).map(group).collect()
    }

    /// Whether the rider and everybody who travels along can have places.
    pub(crate) fn fits(&self, i: usize, c: usize, car: usize) -> bool {
        let (party, id) = (self.group(i), self.cabins[c].id);
        let (mut walking, mut chairs) = (0, 0);
        for r in &self.riders {
            if group(r) == party
                && r.journey.vehicle == Some(id)
                && r.journey.boarded.is_none()
                && r.plan.other_route.is_none()
            {
                if r.person.takes_area() {
                    chairs += 1;
                } else {
                    walking += 1;
                }
            }
        }
        self.room(c, car, chairs, Some(party)) >= walking
    }

    /// Limit of the front of a bus, in body coordinates.
    fn front(&self, c: usize, car: usize) -> f32 {
        let spots = &self.cabins[c].cars[car].standing;
        spots.iter().map(|s| s.pos.x).fold(f32::MIN, f32::max) - FRONT
    }

    /// Standing spots by whether they lie at the front, and are free.
    fn free_stands(&self, c: usize, car: usize, front: bool) -> impl Iterator<Item = usize> {
        let limit = self.front(c, car);
        let cabin = &self.cabins[c];
        let spots = cabin.cars[car].standing.iter().zip(&cabin.stands[car]);
        spots
            .enumerate()
            .filter(move |(_, (s, who))| who.is_none() && (s.pos.x > limit) == front)
            .map(|(k, _)| k)
    }

    pub(crate) fn blocked(&self, c: usize, car: usize) -> bool {
        self.cabins[c].bus()
            && !self.cabins[c].cars[car].standing.is_empty()
            && self.free_stands(c, car, true).next().is_none()
            && self.free_stands(c, car, false).next().is_some()
    }

    /// Standees at the front of a bus.
    pub(crate) fn front_standees(&self, c: usize) -> Vec<usize> {
        let id = self.cabins[c].id;
        let limit = self.front(c, 0);
        let front = |r: &Rider| {
            r.standing.is_some()
                && r.plan.phase == Phase::Riding
                && matches!(r.place, Place::Aboard { vehicle, pos, .. } if vehicle == id && pos.x > limit)
        };
        (0..self.riders.len())
            .filter(|i| front(&self.riders[*i]))
            .collect()
    }

    /// Goes to the free standing spot farthest back.  Returns whether there is
    /// one.
    pub(crate) fn move_back(&mut self, i: usize, c: usize) -> bool {
        let car = self.riders[i].plan.car;
        let x = |k: &usize| self.cabins[c].cars[car].standing[*k].pos.x;
        let back = self
            .free_stands(c, car, false)
            .min_by(|a, b| x(a).total_cmp(&x(b)));
        let Some(s) = back else { return false };
        let to = self.cabins[c].cars[car].standing[s].pos;
        self.release_place(i, c);
        self.cabins[c].stands[car][s] = Some(self.riders[i].id);
        self.riders[i].standing = Some(s as u16);
        self.route_inside(i, c, to);
        self.riders[i].plan.phase = Phase::ToPlace;
        self.moving(i);
        true
    }

    /// Runs once a second.  Some standees make room without being asked.
    pub(crate) fn shuffle_back(&mut self) {
        for c in 0..self.cabins.len() {
            if !self.cabins[c].any_door_open() || !self.blocked(c, 0) {
                continue;
            }
            for i in self.front_standees(c) {
                let kindness = self.riders[i].person.personality.kindness;
                if self.roll(i, 0.008 * kindness) {
                    self.move_back(i, c);
                }
            }
        }
    }

    /// A rider at the door cannot get past the standees.
    pub(crate) fn meet_crowd(&mut self, i: usize, c: usize) {
        let noted = &mut self.cabins[c].crowd_noted;
        if noted.is_none_or(|t| self.clock - t > 15.0) {
            *noted = Some(self.clock);
            self.emit(i, EventKind::AssistanceNeeded(Assistance::MoveBack));
        }
    }
}

fn group(r: &Rider) -> u64 {
    r.leader.map_or(r.id.0, |l| l.0)
}
