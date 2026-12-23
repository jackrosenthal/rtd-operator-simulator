//! Chooses equipment for blocks.  RTD publishes no assignments, so the choices
//! are plausible, and repeat for a given date.

use jiff::civil::Date;
use rtd_core::network::*;
use rtd_core::vehicle::VehicleClass;
use rustc_hash::FxHashMap;

use crate::curated::{Confidence, Curated, GarageIx, SpecIx, fleet_numbers};
use crate::day::Vehicle;
use crate::{Schedule, calendar, seeded};

/// Share of blocks that get an alternate vehicle type.
const ALTERNATE_PERCENT: u64 = 12;
/// Seconds in the garage before a vehicle leaves again.
const TURNAROUND: i32 = 2700;

/// A generated assignment, never a record of what RTD ran.
#[derive(Clone, Debug, Default)]
pub struct Equipment {
    /// `None` when no vehicle file fits the mode.
    pub spec: Option<SpecIx>,
    /// One number for a bus, and one per car for a train.
    pub fleet_numbers: Vec<u32>,
    /// Confidence that the route uses the vehicle type.
    pub confidence: Confidence,
}

pub(crate) fn assign(schedule: &Schedule, date: Date, vehicles: &mut [Vehicle]) {
    let curated = &schedule.curated;
    for v in vehicles.iter_mut() {
        (v.equipment.spec, v.equipment.confidence) = choose_spec(&schedule.net, curated, v);
    }

    let mut order: Vec<usize> = (0..vehicles.len()).collect();
    order.sort_by_key(|&i| (vehicles[i].pull_out(), i));
    let day = calendar::ymd(date);
    let parity = date.day_of_year() as u64 % 2;
    let mut pools: FxHashMap<(Option<GarageIx>, SpecIx), Vec<u32>> = FxHashMap::default();
    // When each fleet number is back in the garage.
    let mut back: FxHashMap<u32, i32> = FxHashMap::default();
    for i in order {
        let v = &mut vehicles[i];
        let Some(spec) = v.equipment.spec else {
            continue;
        };
        let class = curated.specs[spec.0 as usize].class;
        let mut pool = |garage: Option<GarageIx>| -> Vec<u32> {
            pools
                .entry((garage, spec))
                .or_insert_with(|| {
                    let mut all: Vec<u32> = match garage {
                        Some(g) => curated.rosters.get(&(g, spec)).cloned().unwrap_or_default(),
                        None => {
                            fleet_numbers(&curated.specs[spec.0 as usize].fleet_numbers).collect()
                        }
                    };
                    all.sort_by_key(|&n| seeded::hash((n, day)));
                    all
                })
                .clone()
        };
        let (out, home) = (v.pull_out().0 - v.shift, v.pull_in().0 - v.shift);
        // Vehicles out overnight use even-hashed and odd-hashed numbers on
        // alternate dates, so tonight's last buses never share a number with
        // tomorrow's first buses.
        let overnight = home > 86_400 - TURNAROUND || out < 5 * 3600;
        let cars = cars(schedule, v);
        let married = class == VehicleClass::CommuterRail;
        for _ in 0..cars.div_ceil(if married { 2 } else { 1 }) {
            let free = |n: &u32| back.get(n).is_none_or(|&t| t + TURNAROUND <= out);
            let tonight = |n: &u32| !overnight || seeded::hash(n) % 2 == parity;
            let start = |n: &u32| !married || n % 2 == 1;
            let pick = [v.garage, None]
                .into_iter()
                .find_map(|g| {
                    pool(g)
                        .into_iter()
                        .find(|n| free(n) && tonight(n) && start(n))
                })
                .or_else(|| pool(None).into_iter().find(|n| free(n) && start(n)));
            let Some(n) = pick else { break };
            for n in n..=n + married as u32 {
                back.insert(n, home);
                v.equipment.fleet_numbers.push(n);
            }
        }
    }
}

fn choose_spec(net: &Network, curated: &Curated, v: &Vehicle) -> (Option<SpecIx>, Confidence) {
    // Decide from the block's label, so the block keeps a vehicle type from day
    // to day.
    let block = &net.blocks[v.block.ix()];
    let seed = seeded::hash(&block.label);
    let routes = Curated::block_routes(net, &block.trips);
    let assigned: Vec<_> = routes
        .iter()
        .filter_map(|(r, _)| curated.routes.get(&r.id))
        .collect();
    if let Some(main) = assigned.first() {
        let fits_all = |s: &&SpecIx| {
            assigned
                .iter()
                .all(|a| a.vehicles.contains(s) || a.alternates.contains(s))
        };
        let weigh = |specs: &[SpecIx]| -> Vec<(SpecIx, u64)> {
            let stock = |s: SpecIx| {
                v.garage
                    .and_then(|g| curated.rosters.get(&(g, s)))
                    .map_or(1, |r| 1 + r.len() as u64)
            };
            let fit: Vec<_> = specs.iter().filter(fits_all).copied().collect();
            let from = if fit.is_empty() { specs } else { &fit };
            from.iter().map(|&s| (s, stock(s))).collect()
        };
        let alternate = seed / 1000 % 100 < ALTERNATE_PERCENT;
        let pick = alternate
            .then(|| seeded::weighted(seed, &weigh(&main.alternates)))
            .flatten()
            .or_else(|| seeded::weighted(seed, &weigh(&main.vehicles)));
        if pick.is_some() {
            return (pick, main.confidence);
        }
    }
    let class = match v.mode {
        Mode::Bus => VehicleClass::TransitBus,
        Mode::LightRail => VehicleClass::LightRail,
        Mode::CommuterRail => VehicleClass::CommuterRail,
    };
    let options: Vec<_> = curated
        .specs
        .iter()
        .enumerate()
        .filter(|(_, s)| s.class == class)
        .map(|(i, s)| {
            let count = fleet_numbers(&s.fleet_numbers).count() as u64;
            (SpecIx(i as u16), count)
        })
        .collect();
    (seeded::weighted(seed, &options), Confidence::Assumed)
}

fn cars(schedule: &Schedule, v: &Vehicle) -> usize {
    match v.mode {
        Mode::Bus => 1,
        Mode::LightRail => 2,
        Mode::CommuterRail => {
            let pattern = &schedule.net.patterns[schedule.net.trips[v.trips[0].ix()].pattern.ix()];
            if schedule.net.routes[pattern.route.ix()].short_name == "A" {
                4
            } else {
                2
            }
        }
    }
}
