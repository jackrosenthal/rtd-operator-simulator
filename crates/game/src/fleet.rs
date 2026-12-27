//! Which types and fleet numbers the player's vehicle can have.

use rtd_core::network::{Mode, Route};
use rtd_core::vehicle::{VehicleClass, VehicleSpec};
use rtd_schedule::{Confidence, Day, SpecIx, VehicleIx};
use rtd_vehicles::{Identity, Livery, Scheme};

/// Numbers of a type in a livery for the work of `v`, best first.  Without a
/// livery, of the whole type.
pub fn candidates(day: &Day, v: VehicleIx, spec: SpecIx, livery: Option<&str>) -> Vec<u32> {
    let kind = &day.schedule.curated.specs[spec.0 as usize];
    let mut all = day.fleet(v, spec);
    let chosen = Livery::all(&kind.id)
        .into_iter()
        .find(|l| Some(l.id) == livery);
    if let Some(l) = chosen {
        let worn = l.numbers(kind);
        all.retain(|n| worn.contains(n));
        if all.is_empty() {
            return worn;
        }
    }
    all
}

/// One number per car.  Keeps the schedule's when they fit.
pub fn numbers(day: &Day, v: VehicleIx, spec: SpecIx, livery: Option<&str>) -> Vec<u32> {
    let given = &day.vehicle(v).equipment;
    let all = candidates(day, v, spec, livery);
    let fits = |n: &u32| livery.is_none() || all.contains(n);
    if given.spec == Some(spec)
        && !given.fleet_numbers.is_empty()
        && given.fleet_numbers.iter().all(fits)
    {
        return given.fleet_numbers.clone();
    }
    all.into_iter()
        .take(given.fleet_numbers.len().max(1))
        .collect()
}

/// Id of the livery which the schedule's vehicle wears.
pub fn worn(day: &Day, v: VehicleIx) -> Option<String> {
    let given = &day.vehicle(v).equipment;
    let kind = &day.schedule.curated.specs[given.spec?.0 as usize];
    let number = given.fleet_numbers.first().copied();
    let who = number.map_or_else(
        || Identity::first(kind),
        |number| Identity {
            number,
            garage: String::new(),
        },
    );
    Scheme::of(&kind.id, &who).map(|s| s.id)
}

pub fn mode_of(spec: &VehicleSpec) -> Mode {
    match spec.class {
        VehicleClass::LightRail => Mode::LightRail,
        VehicleClass::CommuterRail => Mode::CommuterRail,
        _ => Mode::Bus,
    }
}

/// Types which can do the work of `v`: the schedule's, then the others which
/// run on the route, with how sure that is, and then the rest of the mode.
pub fn kinds(day: &Day, v: VehicleIx, route: &Route) -> Vec<(SpecIx, Option<Confidence>)> {
    let curated = &day.schedule.curated;
    let vehicle = day.vehicle(v);
    let mut all: Vec<(SpecIx, Option<Confidence>)> = Vec::new();
    let mut add = |spec: SpecIx, sure| {
        let kind = &curated.specs[spec.0 as usize];
        if all.iter().all(|a| a.0 != spec) && !Livery::all(&kind.id).is_empty() {
            all.push((spec, sure));
        }
    };
    if let Some(spec) = vehicle.equipment.spec {
        add(spec, Some(vehicle.equipment.confidence));
    }
    if let Some(a) = curated.routes.get(&route.id) {
        for &spec in a.vehicles.iter().chain(&a.alternates) {
            add(spec, Some(a.confidence));
        }
    }
    for (i, kind) in curated.specs.iter().enumerate() {
        if mode_of(kind) == vehicle.mode {
            add(SpecIx(i as u16), None);
        }
    }
    all
}
