//! Chooses equipment for blocks.  RTD publishes no assignments, so the choices
//! are plausible, and repeat for a given date.

use std::collections::BTreeMap;

use jiff::civil::Date;
use rtd_core::network::*;
use rtd_core::vehicle::VehicleClass;
use rustc_hash::FxHashMap;

use crate::curated::{Confidence, Curated, GarageIx, SpecIx, fleet_numbers};
use crate::day::Vehicle;
use crate::observed::{Band, Shares};
use crate::{DayType, Schedule, calendar, seeded};

/// Share of blocks that get an alternate vehicle type.
const ALTERNATE_PERCENT: u64 = 12;
/// Seconds in the garage before a vehicle leaves again.
const TURNAROUND: i32 = 2700;
/// Every pull-out and pull-in of a service date falls between these times, with
/// some minutes to spare.
const FIRST_OUT: i32 = 5400;
const LAST_IN: i32 = 28 * 3600 + 900;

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
    let length = calendar::service_day_length;
    let before = date.yesterday().map_or(86_400, length);
    let mut lot = Lot {
        curated,
        day: calendar::ymd(date),
        parity: (date - Date::ZERO).get_days().unsigned_abs() % 2,
        late: length(date) + FIRST_OUT - TURNAROUND,
        early: LAST_IN + TURNAROUND - before,
        pools: FxHashMap::default(),
        back: FxHashMap::default(),
    };
    for i in order {
        let v = &mut vehicles[i];
        let (choices, confidence) = choose_specs(&schedule.net, curated, v, lot.day);
        let cars = cars(schedule, v, lot.day);
        // Another type at the block's garage comes before another garage's bus.
        let taken = [v.garage, None].into_iter().find_map(|garage| {
            choices.iter().find_map(|&spec| {
                let numbers = lot.take(v, garage, spec, cars);
                (!numbers.is_empty()).then_some((spec, numbers))
            })
        });
        let (spec, fleet_numbers) = match taken {
            Some((spec, numbers)) => (Some(spec), numbers),
            None => (choices.first().copied(), Vec::new()),
        };
        v.equipment = Equipment {
            spec,
            fleet_numbers,
            confidence,
        };
    }
}

/// Vehicles standing in the garages through one service date.
struct Lot<'a> {
    curated: &'a Curated,
    day: u32,
    parity: u32,
    /// A return after `late` may meet the next date's first pull-outs, and a
    /// pull-out before `early` the previous date's last returns.
    late: i32,
    early: i32,
    /// Fleet numbers in the date's order of use.
    pools: FxHashMap<(Option<GarageIx>, SpecIx), Vec<u32>>,
    /// When each fleet number is back in the garage.
    back: FxHashMap<u32, i32>,
}

impl Lot<'_> {
    /// One number per car, from one garage or from any.  Fewer or no numbers
    /// when too few vehicles are free.
    fn take(
        &mut self,
        v: &Vehicle,
        garage: Option<GarageIx>,
        spec: SpecIx,
        cars: usize,
    ) -> Vec<u32> {
        let (out, home) = (v.pull_out().0 - v.shift, v.pull_in().0 - v.shift);
        // Vehicles out overnight use one half of the fleet on even dates, and
        // the other half on odd dates.
        let overnight = home > self.late || out < self.early;
        let class = self.curated.specs[spec.0 as usize].class;
        // Commuter cars run in pairs: an odd number and the next even number.
        let pair = if class == VehicleClass::CommuterRail {
            2
        } else {
            1
        };
        let mut taken = Vec::new();
        for _ in 0..(cars as u32).div_ceil(pair) {
            let pool = Self::pool(&mut self.pools, self.curated, self.day, garage, spec);
            let pick = pool.iter().copied().find(|n| {
                self.back.get(n).is_none_or(|&t| t + TURNAROUND <= out)
                    && (!overnight || n / 2 % 2 == self.parity)
                    && (pair == 1 || n % 2 == 1)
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
                None => {
                    let homes = curated.rosters.iter().filter(|(k, _)| k.1 == spec);
                    homes.flat_map(|(_, numbers)| numbers).copied().collect()
                }
            };
            // No file lists rail cars by yard.
            if all.is_empty() && garage.is_none() {
                let numbers = fleet_numbers(&curated.specs[spec.0 as usize].fleet_numbers);
                all.extend(numbers.filter(|n| !curated.idle_cars.contains(n)));
            }
            all.sort_by_key(|&n| seeded::hash((n, day)));
            all
        })
    }
}

/// Types seen on the block, and then on the block's most frequent route, which
/// the block's garage keeps.  Each day draws a type by the observed shares.
fn seen_specs(
    net: &Network,
    curated: &Curated,
    v: &Vehicle,
    routes: &[(&Route, usize)],
    day: u32,
) -> Vec<SpecIx> {
    let observed = &curated.observed;
    let key = observed.key(net, v.block);
    let seed = seeded::hash((&net.blocks[v.block.ix()].label, day));
    let route = routes
        .iter()
        .find_map(|(r, _)| observed.route_specs(r, key.day));
    let mut out = Vec::new();
    for seen in [observed.block_specs(&key), route].into_iter().flatten() {
        let mut kept: Shares<SpecIx> = seen
            .iter()
            .filter(|s| {
                v.garage
                    .is_none_or(|g| curated.rosters.contains_key(&(g, s.0)))
            })
            .copied()
            .collect();
        kept.sort_by_key(|s| std::cmp::Reverse(s.1));
        out.extend(seeded::weighted(seed, &kept));
        out.extend(kept.iter().map(|s| s.0));
    }
    let mut unique = Vec::new();
    for s in out {
        if !unique.contains(&s) {
            unique.push(s);
        }
    }
    unique
}

/// Vehicle types for a block, preferred first.  Without observations, decided
/// from the block's label, so the block keeps a vehicle type from day to day.
fn choose_specs(
    net: &Network,
    curated: &Curated,
    v: &Vehicle,
    day: u32,
) -> (Vec<SpecIx>, Confidence) {
    let block = &net.blocks[v.block.ix()];
    let seed = seeded::hash(&block.label);
    let routes = Curated::block_routes(net, &block.trips);
    let seen = seen_specs(net, curated, v, &routes, day);
    if !seen.is_empty() {
        return (seen, Confidence::Confirmed);
    }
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

/// Cars in the train, the same for the whole block.  Drawn from the mean of the
/// shares for each trip's line and time of day, so that trips match the shares
/// on average.
fn cars(schedule: &Schedule, v: &Vehicle, day: u32) -> usize {
    if v.mode == Mode::Bus {
        return 1;
    }
    let net = &schedule.net;
    let curated = &schedule.curated;
    let mut weights: BTreeMap<u8, u64> = BTreeMap::new();
    let mut max = u8::MAX;
    for t in &v.trips {
        let trip = &net.trips[t.ix()];
        let route = &net.routes[net.patterns[trip.pattern.ix()].route.ix()];
        let Some(line) = curated.lines.get(&route.short_name) else {
            continue;
        };
        max = max.min(line.max);
        let day_type = DayType::of(&net.services[trip.service.ix()]);
        let band = Band::of(trip.start);
        match curated
            .observed
            .train_lengths(&route.short_name, day_type, band)
        {
            Some(shares) => {
                for &(n, share) in shares {
                    *weights.entry(n).or_default() += share;
                }
            }
            None => {
                for &n in &line.cars {
                    *weights.entry(n).or_default() += 1000 / line.cars.len() as u64;
                }
            }
        }
    }
    let options: Vec<_> = weights.into_iter().collect();
    let seed = seeded::hash((&net.blocks[v.block.ix()].label, day));
    seeded::weighted(seed, &options).map_or(2, |n| usize::from(n.min(max)))
}
