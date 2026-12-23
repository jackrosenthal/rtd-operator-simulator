//! Shares seen in RTD's vehicle positions.  `docs/research/observed-service.md`
//! gives the method and limits.

use std::collections::BTreeMap;

use rtd_core::network::*;
use rtd_core::time::ServiceTime;
use rustc_hash::FxHashMap;
use serde::Deserialize;

use crate::DayType;
use crate::curated::{GarageIx, SpecIx};

/// Time of day, by the hours which divide the files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Band {
    Early,
    Am,
    Midday,
    Pm,
    Evening,
    Night,
}

impl Band {
    pub const COUNT: usize = 6;

    pub fn of(time: ServiceTime) -> Self {
        match time.0.div_euclid(3600) {
            ..6 => Self::Early,
            6..9 => Self::Am,
            9..15 => Self::Midday,
            15..19 => Self::Pm,
            19..22 => Self::Evening,
            _ => Self::Night,
        }
    }
}

/// Values by name, e.g., a block label, and day type.
pub(crate) struct ByDay<T>(FxHashMap<String, [Option<T>; 3]>);

impl<T> Default for ByDay<T> {
    fn default() -> Self {
        Self(FxHashMap::default())
    }
}

impl<T> ByDay<T> {
    pub fn insert(&mut self, name: String, day: DayType, value: T) {
        self.0.entry(name).or_default()[day as usize] = Some(value);
    }

    pub fn get(&self, name: &str, day: DayType) -> Option<&T> {
        self.0.get(name)?[day as usize].as_ref()
    }
}

/// Options with integer weights, for [`crate::seeded::weighted`].
pub(crate) type Shares<T> = Vec<(T, u64)>;

#[derive(Default)]
pub(crate) struct Trains {
    bands: [Option<Shares<u8>>; Band::COUNT],
}

#[derive(Default)]
pub(crate) struct Observed {
    /// First day of the runboard whose blocks were observed, as YYYYMMDD.
    runboard: u32,
    block_garages: ByDay<GarageIx>,
    route_garages: ByDay<Shares<GarageIx>>,
    block_specs: ByDay<Shares<SpecIx>>,
    route_specs: ByDay<Shares<SpecIx>>,
    /// By route short name.
    trains: ByDay<Trains>,
}

/// A block as the files name one: a label on a day type of a runboard.
pub(crate) struct BlockKey<'a> {
    label: &'a str,
    pub day: DayType,
    /// Labels are reused, so an entry says little about another runboard.
    same_runboard: bool,
}

#[derive(Deserialize)]
pub(crate) struct GarageFile {
    runboard: u32,
    route: Vec<RouteGarages>,
    block: Vec<BlockGarage>,
}

#[derive(Deserialize)]
struct RouteGarages {
    route: String,
    day: DayType,
    garages: BTreeMap<String, f64>,
}

#[derive(Deserialize)]
struct BlockGarage {
    block: String,
    day: DayType,
    garage: String,
}

#[derive(Deserialize)]
pub(crate) struct FleetFile {
    route: Vec<RouteVehicles>,
    block: Vec<BlockVehicles>,
}

#[derive(Deserialize)]
struct RouteVehicles {
    route: String,
    day: DayType,
    vehicles: BTreeMap<String, f64>,
}

#[derive(Deserialize)]
struct BlockVehicles {
    block: String,
    day: DayType,
    vehicles: BTreeMap<String, f64>,
}

#[derive(Deserialize)]
pub(crate) struct TrainFile {
    period: Vec<Period>,
}

#[derive(Deserialize)]
struct Period {
    first_day: String,
    line: Vec<TrainRow>,
}

#[derive(Deserialize)]
struct TrainRow {
    line: String,
    day: DayType,
    bands: BTreeMap<Band, BTreeMap<String, f64>>,
}

/// Skips names which `find` does not know.
fn shares<T>(from: BTreeMap<String, f64>, find: impl Fn(&str) -> Option<T>) -> Shares<T> {
    from.into_iter()
        .filter_map(|(id, share)| Some((find(&id)?, (share * 1000.0).round() as u64)))
        .collect()
}

impl Observed {
    pub fn read_garages(&mut self, file: GarageFile, find: impl Fn(&str) -> Option<GarageIx>) {
        self.runboard = file.runboard;
        for r in file.route {
            self.route_garages
                .insert(r.route, r.day, shares(r.garages, &find));
        }
        for b in file.block {
            if let Some(garage) = find(&b.garage) {
                self.block_garages.insert(b.block, b.day, garage);
            }
        }
    }

    pub fn read_fleet(&mut self, file: FleetFile, find: impl Fn(&str) -> Option<SpecIx>) {
        for r in file.route {
            self.route_specs
                .insert(r.route, r.day, shares(r.vehicles, &find));
        }
        for b in file.block {
            self.block_specs
                .insert(b.block, b.day, shares(b.vehicles, &find));
        }
    }

    /// Keeps the latest period with each line and day type, since the lines
    /// changed in June 2026.
    pub fn read_trains(&mut self, mut file: TrainFile) {
        file.period.sort_by(|a, b| a.first_day.cmp(&b.first_day));
        for row in file.period.into_iter().flat_map(|p| p.line) {
            let mut trains = Trains::default();
            for (band, cars) in row.bands {
                trains.bands[band as usize] = Some(shares(cars, |n| n.parse().ok()));
            }
            self.trains.insert(row.line, row.day, trains);
        }
    }

    pub fn key<'a>(&self, net: &'a Network, block: BlockIx) -> BlockKey<'a> {
        let block = &net.blocks[block.ix()];
        let service = &net.services[net.trips[block.trips[0].ix()].service.ix()];
        // The feed may add a service for a few dates of the runboard.
        let last = net
            .services
            .iter()
            .filter(|s| s.start_date == self.runboard)
            .map(|s| s.end_date)
            .max();
        BlockKey {
            label: &block.label,
            day: DayType::of(service),
            same_runboard: last
                .is_some_and(|last| (self.runboard..=last).contains(&service.start_date)),
        }
    }

    pub fn block_garage(&self, key: &BlockKey) -> Option<GarageIx> {
        let found = self.block_garages.get(key.label, key.day).copied();
        found.filter(|_| key.same_runboard)
    }

    pub fn route_garages(&self, route: &Route, day: DayType) -> Option<&Shares<GarageIx>> {
        self.route_garages.get(&route.id, day)
    }

    pub fn block_specs(&self, key: &BlockKey) -> Option<&Shares<SpecIx>> {
        let found = self.block_specs.get(key.label, key.day);
        found.filter(|_| key.same_runboard)
    }

    pub fn route_specs(&self, route: &Route, day: DayType) -> Option<&Shares<SpecIx>> {
        self.route_specs.get(&route.id, day)
    }

    /// Cars per train on trips which start in a band.
    pub fn train_lengths(&self, line: &str, day: DayType, band: Band) -> Option<&Shares<u8>> {
        self.trains.get(line, day)?.bands[band as usize].as_ref()
    }
}
