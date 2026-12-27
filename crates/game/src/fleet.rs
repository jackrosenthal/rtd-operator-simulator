//! Which fleet numbers the player's vehicle can have.

use rtd_schedule::{Day, SpecIx, VehicleIx};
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
