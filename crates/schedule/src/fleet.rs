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
    let mut order: Vec<usize> = (0..vehicles.len()).collect();
    order.sort_by_key(|&i| (vehicles[i].pull_out(), i));
    let mut lot = Lot {
        curated,
        day: calendar::ymd(date),
        parity: date.day_of_year() as u64 % 2,
        pools: FxHashMap::default(),
        back: FxHashMap::default(),
    };
    for i in order {
        let v = &mut vehicles[i];
        let (choices, confidence) = choose_specs(&schedule.net, curated, v);
        let cars = cars(schedule, v);
        for &spec in &choices {
            let numbers = lot.take(v, spec, cars);
            if !numbers.is_empty() {
                v.equipment = Equipment {
                    spec: Some(spec),
                    fleet_numbers: numbers,
                    confidence,
                };
                break;
            }
        }
        if v.equipment.spec.is_none() {
            v.equipment.spec = choices.first().copied();
        }
    }
}

/// Vehicles standing in the garages through one service date.
struct Lot<'a> {
    curated: &'a Curated,
    day: u32,
    parity: u64,
    /// Fleet numbers in the date's order of use.
    pools: FxHashMap<(Option<GarageIx>, SpecIx), Vec<u32>>,
    /// When each fleet number is back in the garage.
    back: FxHashMap<u32, i32>,
}

impl Lot<'_> {
    /// One number per car, preferring the block's garage.
    fn take(&mut self, v: &Vehicle, spec: SpecIx, cars: usize) -> Vec<u32> {
        let (out, home) = (v.pull_out().0 - v.shift, v.pull_in().0 - v.shift);
        // Vehicles out overnight use even-hashed and odd-hashed numbers on
        // alternate dates, so tonight's last buses never share a number with
        // tomorrow's first buses.
        let overnight = home > 86_400 - TURNAROUND || out < 5 * 3600;
        let class = self.curated.specs[spec.0 as usize].class;
        // Commuter cars run in pairs: an odd number and the next even number.
        let pair = if class == VehicleClass::CommuterRail {
            2
        } else {
            1
        };
        let mut taken = Vec::new();
        for _ in 0..(cars as u32).div_ceil(pair) {
            let tries = [(v.garage, overnight), (None, overnight), (None, false)];
            let pick = tries.into_iter().find_map(|(garage, split)| {
                let (parity, back) = (self.parity, &self.back);
                let pool = Self::pool(&mut self.pools, self.curated, self.day, garage, spec);
                pool.iter().copied().find(|n| {
                    back.get(n).is_none_or(|&t| t + TURNAROUND <= out)
                        && (!split || seeded::hash(n) % 2 == parity)
                        && (pair == 1 || n % 2 == 1)
                })
            });
            let Some(n) = pick else { break };
            for n in n..n + pair {
                self.back.insert(n, home);
                taken.push(n);
            }
        }
        taken
    }

    fn pool<'p>(
        pools: &'p mut FxHashMap<(Option<GarageIx>, SpecIx), Vec<u32>>,
        curated: &Curated,
        day: u32,
        garage: Option<GarageIx>,
        spec: SpecIx,
    ) -> &'p [u32] {
        pools.entry((garage, spec)).or_insert_with(|| {
            let mut all: Vec<u32> = match garage {
                Some(g) => curated.rosters.get(&(g, spec)).cloned().unwrap_or_default(),
                None => fleet_numbers(&curated.specs[spec.0 as usize].fleet_numbers).collect(),
            };
            all.sort_by_key(|&n| seeded::hash((n, day)));
            all
        })
    }
}

/// Vehicle types for a block, preferred first.  Decided from the block's label,
/// so the block keeps a vehicle type from day to day.
fn choose_specs(net: &Network, curated: &Curated, v: &Vehicle) -> (Vec<SpecIx>, Confidence) {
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
        let usual = seeded::weighted(seed, &weigh(&main.vehicles));
        let other = seeded::weighted(seed, &weigh(&main.alternates));
        let mut choices: Vec<_> = usual.into_iter().chain(other).collect();
        if seed / 1000 % 100 < ALTERNATE_PERCENT {
            choices.reverse();
        }
        choices.extend(main.vehicles.iter().chain(&main.alternates));
        if !choices.is_empty() {
            return (choices, main.confidence);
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
    let usual = seeded::weighted(seed, &options);
    let rest = options.iter().map(|o| o.0);
    (usual.into_iter().chain(rest).collect(), Confidence::Assumed)
}

/// Cars in the train: one of the line's usual lengths, the same for the whole
/// block.
fn cars(schedule: &Schedule, v: &Vehicle) -> usize {
    if v.mode == Mode::Bus {
        return 1;
    }
    let net = &schedule.net;
    let block = &net.blocks[v.block.ix()];
    Curated::block_routes(net, &block.trips)
        .iter()
        .find_map(|(r, _)| schedule.curated.lines.get(&r.short_name))
        .and_then(|l| {
            let options: Vec<_> = l.cars.iter().map(|&c| (c, 1)).collect();
            seeded::weighted(seeded::hash(&block.label), &options)
        })
        .map_or(2, usize::from)
}
