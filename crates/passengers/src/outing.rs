//! SeniorShopper trips: neighbors ride to a store, and the same people ride
//! home with their groceries.  `docs/research/senior-shopper.md` describes the
//! service.

use std::ops::Range;

use rand::seq::IndexedRandom;
use rand_distr::{Distribution, Poisson};
use rtd_core::network::{Network, StopIx, TripIx};
use rtd_core::ridership::StopRidership;
use serde::{Deserialize, Serialize};

use crate::RiderId;
use crate::character::Band;
use crate::generate;
use crate::person::Person;
use crate::trip::TripPlan;
use crate::world::World;

/// `Route::short_name` of the SeniorShopper trips.
pub const SHOPPER: &str = "Shopper";

/// Which half of a SeniorShopper group's outing a trip runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outing {
    /// Picks up at residences, and drops off at stores.
    ToStore,
    /// Picks up at stores, and drops off at residences.
    Home,
}

/// Riders on one bus's work, on average, and at one building.  Assumed: RTD
/// asks for at least ten on a trip.
const GROUP: f32 = 16.0;
const BUILDING: (f32, f32) = (3.0, 12.0);
/// Wheelchairs and scooters for which a bus has room.
const CHAIRS: usize = 2;

/// A resident who shops today.
#[derive(Clone, Debug)]
pub(crate) struct Neighbor {
    home: StopIx,
    store: Option<StopIx>,
    person: Person,
    /// The bus left for the store without the rider.
    stayed: bool,
}

/// Somebody due on a trip, with positions in `TripPlan::stops` and
/// `World::neighbors`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Member {
    pub origin: usize,
    pub destination: usize,
    neighbor: usize,
}

impl Outing {
    pub(crate) fn of(net: &Network, trip: TripIx) -> Option<Self> {
        let p = &net.patterns[net.trips[trip.ix()].pattern.ix()];
        (net.routes[p.route.ix()].short_name == SHOPPER).then_some(if p.direction == 0 {
            Self::ToStore
        } else {
            Self::Home
        })
    }

    /// Expected riders by stop, equal for every building of the bus's work and
    /// for every store of the trip.
    pub(crate) fn riders(self, net: &Network, trip: TripIx) -> Vec<StopRidership> {
        let pattern = |t: TripIx| &net.patterns[net.trips[t.ix()].pattern.ix()];
        let block = &net.blocks[net.trips[trip.ix()].block.ix()];
        let mut buildings: Vec<StopIx> = block
            .trips
            .iter()
            .filter(|t| Self::of(net, **t) == Some(Self::ToStore))
            .flat_map(|t| pattern(*t).stops.iter().filter(|s| s.pickup))
            .map(|s| s.stop)
            .collect();
        buildings.sort_unstable();
        buildings.dedup();
        let each = (GROUP / buildings.len().max(1) as f32).clamp(BUILDING.0, BUILDING.1);
        let stops = &pattern(trip).stops;
        let on = stops.iter().filter(|s| s.pickup).count().max(1) as f32;
        let off = stops.iter().filter(|s| s.drop_off).count().max(1) as f32;
        let (board, alight) = match self {
            Self::ToStore => (each, each * on / off),
            Self::Home => (each * off / on, each),
        };
        let mut load = 0.0;
        stops
            .iter()
            .map(|s| {
                let boardings = if s.pickup { board } else { 0.0 };
                let alightings = if s.drop_off { alight } else { 0.0 };
                load += boardings - alightings;
                StopRidership {
                    boardings,
                    alightings,
                    load,
                }
            })
            .collect()
    }
}

impl World {
    /// Who rides a SeniorShopper trip.  Riders on the way home are those whom
    /// the bus took to the store, or everybody when no such trip ran here.
    pub(crate) fn gather(&mut self, plan: &TripPlan, way: Outing) -> Vec<Member> {
        let mut out = Vec::new();
        let (mut homes, mut stores) = (Vec::new(), Vec::new());
        for (k, s) in plan.stops.iter().enumerate() {
            let home = match way {
                Outing::ToStore => s.pickup,
                Outing::Home => s.drop_off,
            };
            if home {
                homes.push(k);
            } else {
                stores.push(k);
            }
        }
        for home in homes {
            let here = plan.stops[home].stop;
            if self.neighbors.iter().all(|n| n.home != here) {
                self.introduce(plan, home, way);
            }
            for i in 0..self.neighbors.len() {
                let n = &self.neighbors[i];
                if n.home != here || way == Outing::Home && n.stayed {
                    continue;
                }
                let known = stores
                    .iter()
                    .find(|k| Some(plan.stops[**k].stop) == n.store);
                let Some(&store) = known.or_else(|| stores.choose(&mut self.rng)) else {
                    continue;
                };
                self.neighbors[i].store = Some(plan.stops[store].stop);
                let (origin, destination) = match way {
                    Outing::ToStore => (home, store),
                    Outing::Home => (store, home),
                };
                if origin < destination {
                    out.push(Member {
                        origin,
                        destination,
                        neighbor: i,
                    });
                }
            }
        }
        out
    }

    /// Draws today's shoppers of a building.
    fn introduce(&mut self, plan: &TripPlan, home: usize, way: Outing) {
        let s = &plan.stops[home];
        let mean = self.settings.rates.demand
            * match way {
                Outing::ToStore => s.boardings,
                Outing::Home => s.alightings,
            };
        let count = Poisson::new(mean).map_or(1, |p| p.sample(&mut self.rng) as usize);
        let time = f64::from(s.departure.0);
        let mut chairs = self.neighbors.iter().filter(|n| n.person.wheeled()).count();
        let context = generate::Context {
            time,
            env: &self.env,
            rates: &self.settings.rates,
            plan,
            origin: &plan.stops[0],
            destination: &plan.stops[plan.stops.len() - 1],
            character: self.characters.route(&plan.route),
            baseline: self.characters.baseline.get(&Band::at(time)),
        };
        for _ in 0..count.max(1) {
            let person = loop {
                let p = generate::neighbor(&mut self.rng, &context);
                if !p.wheeled() || chairs < CHAIRS {
                    break p;
                }
            };
            chairs += usize::from(person.wheeled());
            self.neighbors.push(Neighbor {
                home: s.stop,
                store: None,
                person,
                stayed: false,
            });
        }
    }

    /// Adds the next member due at `origin` to the riders, without placing the
    /// member.
    pub(crate) fn next_member(
        &mut self,
        c: usize,
        origin: usize,
        time: f64,
    ) -> Option<(usize, Range<usize>)> {
        let group = &mut self.cabins[c].group;
        let k = group.iter().position(|m| m.origin == origin)?;
        let m = group.remove(k);
        let mut person = self.neighbors[m.neighbor].person.clone();
        if self.cabins[c].plan.outing == Some(Outing::Home) {
            generate::shop(&mut self.rng, &mut person);
        }
        let range = self.spawn(c, origin, m.destination, time, 1, Some(person));
        self.riders[range.start].plan.neighbor = Some(m.neighbor);
        Some((m.destination, range))
    }

    /// The bus leaves a building: whoever is not on board stays home.
    pub(crate) fn leave_building(&mut self, c: usize, stop: usize) {
        let cabin = &self.cabins[c];
        if cabin.plan.outing != Some(Outing::ToStore) {
            return;
        }
        let (id, home) = (cabin.id, cabin.plan.stops[stop].stop);
        let aboard: Vec<usize> = self.aboard(id).filter_map(|r| r.plan.neighbor).collect();
        for (i, n) in self.neighbors.iter_mut().enumerate() {
            if n.home == home {
                n.stayed = !aboard.contains(&i);
            }
        }
    }

    /// Whether two riders know each other from home.
    pub(crate) fn are_neighbors(&self, i: usize, other: RiderId) -> bool {
        self.riders[i].plan.neighbor.is_some()
            && self
                .index(other)
                .is_some_and(|j| self.riders[j].plan.neighbor.is_some())
    }
}

#[cfg(test)]
mod tests {
    use rtd_core::assets;

    use super::*;
    use crate::scripted::sample_plan;
    use crate::{Characters, Environment, Interior, Item, Settings, VehicleId};

    const BUS: VehicleId = VehicleId(0);

    /// Three buildings and a store, in the order of the way.
    fn plan(way: Outing) -> TripPlan {
        let mut plan = sample_plan(36_000);
        plan.stops.truncate(4);
        plan.route = SHOPPER.to_owned();
        plan.outing = Some(way);
        if way == Outing::Home {
            // The store has stop 3 both ways.
            let ids: Vec<StopIx> = plan.stops.iter().rev().map(|s| s.stop).collect();
            for (s, id) in plan.stops.iter_mut().zip(ids) {
                s.stop = id;
            }
        }
        for s in &mut plan.stops {
            let store = s.stop == StopIx(3);
            s.pickup = store == (way == Outing::Home);
            s.drop_off = !s.pickup;
            s.boardings = if s.pickup { 5.0 } else { 0.0 };
            s.alightings = if s.drop_off { 5.0 } else { 0.0 };
            s.connections.clear();
        }
        plan
    }

    fn begin(world: &mut World, way: Outing, from: usize) {
        let specs = assets::vehicle_specs().unwrap();
        let spec = specs.iter().find(|s| s.id == "gillig-lf40-6300").unwrap();
        let cars = vec![Interior::generic(spec)];
        world.begin_trip(
            BUS,
            plan(way),
            cars,
            36_000.0,
            &Environment::default(),
            from,
        );
    }

    fn faces(world: &World) -> Vec<(StopIx, u64)> {
        let mut out: Vec<_> = world
            .aboard(BUS)
            .map(|r| {
                let n = &world.neighbors[r.plan.neighbor.unwrap()];
                (n.home, r.person.look.seed)
            })
            .collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn the_same_people_ride_home_with_groceries() {
        let mut world = World::new(Settings::default(), Characters::load().unwrap());
        begin(&mut world, Outing::ToStore, 3);
        let out = faces(&world);
        assert!(out.len() >= 3);
        begin(&mut world, Outing::Home, 1);
        assert_eq!(faces(&world), out);
        let laden = |i: &Item| matches!(i, Item::GroceryBags { .. } | Item::FoldingCart);
        assert!(world.aboard(BUS).all(|r| r.person.has(laden)));
    }

    #[test]
    fn whoever_missed_the_bus_does_not_ride_home() {
        let mut world = World::new(Settings::default(), Characters::load().unwrap());
        begin(&mut world, Outing::ToStore, 3);
        let missed = world.aboard(BUS).next().unwrap().clone();
        let home = usize::from(missed.journey.origin);
        world.riders.retain(|r| r.id != missed.id);
        let out = faces(&world);
        world.leave_building(0, home);
        begin(&mut world, Outing::Home, 1);
        assert_eq!(faces(&world), out);
    }
}
