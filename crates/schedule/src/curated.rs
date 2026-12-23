//! Facts missing from the feed, from `assets/service`.

use anyhow::Result;
use glam::DVec3;
use rtd_core::network::*;
use rtd_core::vehicle::{VehicleClass, VehicleSpec};
use rtd_core::{assets, geo};
use rustc_hash::FxHashMap;
use serde::Deserialize;

use crate::seeded;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Confidence {
    /// A plausible placeholder.
    #[default]
    Assumed,
    Inferred,
    Confirmed,
}

/// Index into [`Curated::garages`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GarageIx(pub u16);

/// Index into [`Curated::specs`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SpecIx(pub u16);

#[derive(Clone, Debug)]
pub struct Garage {
    /// E.g., `east-metro`.
    pub id: String,
    pub name: String,
    /// Where vehicles park; the elevation is 0.
    pub pos: DVec3,
    pub confidence: Confidence,
}

#[derive(Clone, Debug)]
pub struct Assignment {
    pub garage: Option<GarageIx>,
    pub vehicles: Vec<SpecIx>,
    /// Seen occasionally.
    pub alternates: Vec<SpecIx>,
    /// The weaker of the garage's and the vehicles' confidence.
    pub confidence: Confidence,
}

/// A bus station's gates and circulation.  The feed decides which routes use a
/// gate.
#[derive(Clone, Debug, Deserialize)]
pub struct Station {
    /// GTFS `stop_id` of the station.
    pub id: String,
    pub name: String,
    /// `clockwise`, `counterclockwise`, `through`, `one-way`, `mixed`, or
    /// `unknown`.
    pub direction: String,
    #[serde(default)]
    pub confidence: Confidence,
    pub circulation: Option<String>,
    #[serde(default)]
    pub circulation_confidence: Confidence,
    pub max_speed_mph: Option<f32>,
    #[serde(default)]
    pub gates: Vec<Gate>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Gate {
    pub gate: String,
    /// GTFS `stop_id` of the gate.
    pub stop_id: String,
    /// First named streets before and after the gate.
    #[serde(default)]
    pub entry: Vec<String>,
    #[serde(default)]
    pub exit: Vec<String>,
    /// Median minutes between trips which end and start at the gate.
    pub layover_min: Option<f32>,
}

#[derive(Default)]
pub struct Curated {
    pub garages: Vec<Garage>,
    pub specs: Vec<VehicleSpec>,
    /// By GTFS `route_id`.
    pub routes: FxHashMap<String, Assignment>,
    pub stations: Vec<Station>,
    /// Fleet numbers kept at a garage.
    pub(crate) rosters: FxHashMap<(GarageIx, SpecIx), Vec<u32>>,
}

#[derive(Deserialize)]
struct DivisionFile {
    division: Vec<DivisionRow>,
}

#[derive(Deserialize)]
struct DivisionRow {
    id: String,
    name: String,
    lat: f64,
    lon: f64,
    parking: Option<[f64; 2]>,
    #[serde(default)]
    buses: BusCounts,
    #[serde(default)]
    confidence: Confidence,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct BusCounts {
    forty_foot: u32,
    coach: u32,
    articulated: u32,
}

#[derive(Deserialize)]
struct StationFile {
    station: Vec<Station>,
}

#[derive(Deserialize)]
struct AssignmentFile {
    route: Vec<AssignmentRow>,
}

#[derive(Deserialize)]
struct AssignmentRow {
    id: String,
    division: Option<String>,
    #[serde(default)]
    vehicles: Vec<String>,
    #[serde(default)]
    alternates: Vec<String>,
    #[serde(default)]
    confidence: Confidence,
    #[serde(default)]
    vehicle_confidence: Confidence,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RosterFile {
    roster: Vec<RosterRow>,
    sighting: Vec<SightingRow>,
}

#[derive(Deserialize)]
struct RosterRow {
    vehicle: String,
    numbers: Vec<String>,
    garage: Option<String>,
    #[serde(default)]
    candidates: Vec<String>,
}

#[derive(Deserialize)]
struct SightingRow {
    garage: String,
    numbers: Vec<String>,
}

/// Expands entries such as `1501` and `1501-1554`.
pub(crate) fn fleet_numbers(ranges: &[String]) -> impl Iterator<Item = u32> + '_ {
    ranges.iter().flat_map(|r| {
        let (a, b) = r.split_once('-').unwrap_or((r, r));
        let ends = a.trim().parse::<u32>().ok().zip(b.trim().parse().ok());
        ends.into_iter().flat_map(|(a, b)| a..=b)
    })
}

impl Curated {
    /// Reads whichever files exist.
    pub fn load() -> Result<Self> {
        let mut out = Self {
            specs: assets::vehicle_specs()?,
            ..Self::default()
        };
        let mut counts = Vec::new();
        if assets::exists("service/divisions.toml") {
            let file: DivisionFile = assets::load("service/divisions.toml")?;
            for d in file.division {
                let [lat, lon] = d.parking.unwrap_or([d.lat, d.lon]);
                out.garages.push(Garage {
                    id: d.id,
                    name: d.name,
                    pos: geo::project(lat, lon).extend(0.0),
                    confidence: d.confidence,
                });
                counts.push(d.buses);
            }
        }
        if assets::exists("service/route_assignments.toml") {
            let file: AssignmentFile = assets::load("service/route_assignments.toml")?;
            for r in file.route {
                let specs = |ids: &[String]| ids.iter().filter_map(|id| out.spec(id)).collect();
                let assignment = Assignment {
                    garage: r.division.as_deref().and_then(|id| out.garage(id)),
                    vehicles: specs(&r.vehicles),
                    alternates: specs(&r.alternates),
                    confidence: r.confidence.min(r.vehicle_confidence),
                };
                out.routes.insert(r.id, assignment);
            }
        }
        if assets::exists("service/stations.toml") {
            out.stations = assets::load::<StationFile>("service/stations.toml")?.station;
        }
        if assets::exists("service/fleet_garages.toml") {
            out.read_rosters(assets::load("service/fleet_garages.toml")?, &counts);
        }
        Ok(out)
    }

    pub fn garage(&self, id: &str) -> Option<GarageIx> {
        let i = self.garages.iter().position(|g| g.id == id)?;
        Some(GarageIx(i as u16))
    }

    pub fn spec(&self, id: &str) -> Option<SpecIx> {
        let i = self.specs.iter().position(|s| s.id == id)?;
        Some(SpecIx(i as u16))
    }

    /// The station with a GTFS `stop_id`.
    pub fn station(&self, id: &str) -> Option<&Station> {
        self.stations.iter().find(|s| s.id == id)
    }

    fn read_rosters(&mut self, file: RosterFile, counts: &[BusCounts]) {
        let mut seen = FxHashMap::default();
        for s in &file.sighting {
            if let Some(g) = self.garage(&s.garage) {
                seen.extend(fleet_numbers(&s.numbers).map(|n| (n, g)));
            }
        }
        for r in &file.roster {
            let Some(spec) = self.spec(&r.vehicle) else {
                continue;
            };
            let class = self.specs[spec.0 as usize].class;
            // An entry with several possible garages is divided in proportion
            // to the garages' vehicle counts.
            let homes: Vec<(GarageIx, u64)> = r
                .garage
                .iter()
                .chain(&r.candidates)
                .filter_map(|id| self.garage(id))
                .map(|g| {
                    let c = &counts[g.0 as usize];
                    let share = match class {
                        VehicleClass::ArticulatedBus => c.articulated,
                        VehicleClass::Coach => c.coach,
                        _ => c.forty_foot,
                    };
                    (g, share.max(1) as u64)
                })
                .collect();
            for n in fleet_numbers(&r.numbers) {
                let home = seen
                    .get(&n)
                    .copied()
                    .or_else(|| seeded::weighted(seeded::hash(n), &homes));
                if let Some(home) = home {
                    self.rosters.entry((home, spec)).or_default().push(n);
                }
            }
        }
    }

    /// Routes in a block with their number of trips, most trips first.
    pub(crate) fn block_routes<'a>(net: &'a Network, trips: &[TripIx]) -> Vec<(&'a Route, usize)> {
        let mut routes: Vec<(RouteIx, usize)> = Vec::new();
        for t in trips {
            let r = net.patterns[net.trips[t.ix()].pattern.ix()].route;
            match routes.iter_mut().find(|x| x.0 == r) {
                Some(x) => x.1 += 1,
                None => routes.push((r, 1)),
            }
        }
        routes.sort_by_key(|&(r, n)| (std::cmp::Reverse(n), r));
        routes
            .into_iter()
            .map(|(r, n)| (&net.routes[r.ix()], n))
            .collect()
    }

    /// Garage of the block's most frequent assigned route.  Decided over the
    /// whole block, so every day type agrees.
    pub(crate) fn garage_for(&self, net: &Network, block: BlockIx) -> Option<GarageIx> {
        Self::block_routes(net, &net.blocks[block.ix()].trips)
            .into_iter()
            .find_map(|(r, _)| self.routes.get(&r.id)?.garage)
    }
}
