//! Infers the garage of each bus from where the bus rests, and the garage of
//! each block from the buses which run the block.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::Result;
use glam::DVec2;
use serde::Deserialize;

use super::feed::DayType;
use super::runs::{Ping, Run};

/// Reports this close to the parked buses, in meters, are in the yard.
const YARD: f64 = 300.0;
/// A silence this long means the bus was parked.
const PARKED: i64 = 5 * 3600 / 2;
/// Weight of a day on another garage's block, against a day seen in a yard.  Buses
/// visit other yards for repairs, so a single visit must not outweigh the work.
const BLOCK_WEIGHT: f64 = 0.25;
/// Days before and after a date which decide the bus's garage on that date.
const WINDOW: i64 = 10;

#[derive(Deserialize)]
struct Divisions {
    division: Vec<Division>,
}

#[derive(Deserialize)]
struct Division {
    id: String,
    /// Latitude and longitude.
    parking: Option<[f64; 2]>,
}

pub struct Garages {
    pub ids: Vec<String>,
    yards: Vec<DVec2>,
}

impl Garages {
    pub fn load() -> Result<Self> {
        let file: Divisions = rtd_core::assets::load("service/divisions.toml")?;
        let (ids, yards) = file
            .division
            .into_iter()
            .filter_map(|d| Some((d.id, d.parking?)))
            .map(|(id, [lat, lon])| (id, rtd_core::geo::project(lat, lon)))
            .unzip();
        Ok(Self { ids, yards })
    }

    fn at(&self, pos: DVec2) -> Option<usize> {
        self.yards.iter().position(|y| y.distance(pos) < YARD)
    }
}

/// Evidence for the garage of each bus: Unix day, garage, and weight.
pub struct Homes {
    votes: HashMap<u32, Vec<(i64, usize, f64)>>,
}

impl Homes {
    /// Uses the days on which each bus stood in a yard.  `pings` must be sorted
    /// by vehicle and time.
    pub fn from_yards(garages: &Garages, pings: &[Ping]) -> Self {
        let mut seen: BTreeSet<(u32, i64, usize)> = BTreeSet::new();
        for (i, p) in pings.iter().enumerate() {
            let parked = |q: Option<&Ping>| {
                q.is_some_and(|q| q.vehicle == p.vehicle && (q.time - p.time).abs() > PARKED)
            };
            // Buses on a route pass some yards, so a trip only counts beside a rest.
            let resting = p.trip == 0
                || parked(pings.get(i + 1))
                || i.checked_sub(1).is_some_and(|i| parked(pings.get(i)));
            if let Some(yard) = resting.then(|| garages.at(p.pos)).flatten() {
                seen.insert((p.vehicle, (p.time - 7 * 3600) / 86400, yard));
            }
        }
        let mut votes: HashMap<u32, Vec<_>> = HashMap::new();
        for (vehicle, day, yard) in seen {
            votes.entry(vehicle).or_default().push((day, yard, 1.0));
        }
        Self { votes }
    }

    /// Adds the days on which each bus ran a block of a known garage.
    pub fn add_blocks<'a>(&mut self, runs: impl Iterator<Item = &'a Run>, blocks: &Blocks) {
        let mut seen: BTreeSet<(u32, i64, usize)> = BTreeSet::new();
        for r in runs {
            let evidence = blocks.get(&(r.block.to_string(), r.day_type));
            if let Some((garage, share, _)) = evidence.and_then(|e| e.garage())
                && share >= 0.8
            {
                seen.insert((r.vehicle, super::runs::midnight(r.date) / 86400, garage));
            }
        }
        for (vehicle, day, garage) in seen {
            self.votes
                .entry(vehicle)
                .or_default()
                .push((day, garage, BLOCK_WEIGHT));
        }
    }

    /// The bus's garage around a Unix day, and the share of evidence agreeing.
    pub fn on(&self, vehicle: u32, day: i64) -> Option<(usize, f64)> {
        let votes = self.votes.get(&vehicle)?;
        let nearest = votes.iter().map(|v| (v.0 - day).abs()).min()?;
        let mut totals: BTreeMap<usize, f64> = BTreeMap::new();
        for v in votes
            .iter()
            .filter(|v| (v.0 - day).abs() <= WINDOW.max(nearest))
        {
            *totals.entry(v.1).or_default() += v.2;
        }
        let (garage, weight) = totals.iter().max_by(|a, b| a.1.total_cmp(b.1))?;
        Some((*garage, weight / totals.values().sum::<f64>()))
    }

    pub fn votes(&self, vehicle: u32) -> &[(i64, usize, f64)] {
        self.votes.get(&vehicle).map_or(&[], |v| v)
    }
}

pub fn mode<T: Ord + Copy>(items: impl Iterator<Item = T>) -> Option<(T, usize)> {
    let mut counts = BTreeMap::new();
    for i in items {
        *counts.entry(i).or_insert(0) += 1;
    }
    counts.into_iter().max_by_key(|c| c.1)
}

#[derive(Default)]
pub struct BlockEvidence {
    /// Days on which the block's garage could be told.
    pub days: usize,
    /// Days by garage.
    pub garages: BTreeMap<usize, f64>,
    /// Days by vehicle type.
    pub types: BTreeMap<String, f64>,
    /// Routes by scheduled trips observed.
    pub routes: BTreeMap<String, usize>,
    /// Days on which more than one bus ran the block.
    pub swaps: usize,
    pub observed_days: usize,
    pub vehicles: BTreeMap<u32, usize>,
}

pub type Blocks = BTreeMap<(String, DayType), BlockEvidence>;

/// Tallies the buses seen on each block.  Each day counts once, divided among
/// the day's buses by their share of the reports.
pub fn blocks<'a>(
    runs: impl Iterator<Item = &'a Run>,
    homes: &Homes,
    vehicle_type: impl Fn(u32) -> Option<String>,
) -> Blocks {
    type Day = HashMap<u32, usize>;
    type Routes = BTreeMap<String, usize>;
    let mut days: BTreeMap<(String, DayType, u32), (Day, Routes)> = BTreeMap::new();
    for r in runs {
        let key = (r.block.to_string(), r.day_type, r.date);
        let (vehicles, routes) = days.entry(key).or_default();
        *vehicles.entry(r.vehicle).or_default() += r.pings;
        *routes.entry(r.route.to_string()).or_default() += 1;
    }
    let mut blocks = Blocks::new();
    for ((block, day_type, date), (mut vehicles, routes)) in days {
        let total: usize = vehicles.values().sum();
        // One or two reports are logon mistakes, or a stale assignment.
        vehicles.retain(|_, n| *n >= 3 && *n * 20 >= total);
        let total: usize = vehicles.values().sum();
        if total == 0 {
            continue;
        }
        let e = blocks.entry((block, day_type)).or_default();
        e.observed_days += 1;
        e.swaps += usize::from(vehicles.len() > 1);
        for (r, n) in routes {
            *e.routes.entry(r).or_default() += n;
        }
        let day = super::runs::midnight(date) / 86400;
        let mut known = false;
        for (v, n) in vehicles {
            let share = n as f64 / total as f64;
            *e.vehicles.entry(v).or_default() += 1;
            if let Some((yard, _)) = homes.on(v, day) {
                *e.garages.entry(yard).or_default() += share;
                known = true;
            }
            if let Some(t) = vehicle_type(v) {
                *e.types.entry(t).or_default() += share;
            }
        }
        e.days += usize::from(known);
    }
    blocks
}

impl BlockEvidence {
    /// The garage, its share of the evidence, and the confidence word.
    pub fn garage(&self) -> Option<(usize, f64, &'static str)> {
        let total: f64 = self.garages.values().sum();
        let (garage, n) = self.garages.iter().max_by(|a, b| a.1.total_cmp(b.1))?;
        let share = n / total;
        let confidence = match (self.days, share) {
            (5.., 0.9..) => "confirmed",
            (2.., 0.6..) => "inferred",
            _ => "assumed",
        };
        Some((*garage, share, confidence))
    }
}
