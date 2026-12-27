//! Facts missing from the feed, from `assets/service`.

use anyhow::Result;
use glam::{DVec2, DVec3};
use rtd_core::network::*;
use rtd_core::vehicle::{VehicleClass, VehicleSpec};
use rtd_core::{assets, geo};
use rustc_hash::FxHashMap;
use serde::Deserialize;

use crate::directions::Directions;
use crate::observed::Observed;
use crate::punctuality::Punctuality;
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
    pub mode: Mode,
    /// E.g., `east-metro`; a rail yard's id is its name.
    pub id: String,
    pub name: String,
    /// Where vehicles park; the elevation is unknown, and set to 0.
    pub pos: DVec3,
    pub confidence: Confidence,
}

/// Side of a train, facing the direction of travel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    Left,
    Right,
    Unknown,
}

/// Way that a train faces at a platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Travel {
    North,
    South,
    East,
    West,
}

impl Travel {
    pub fn direction(self) -> DVec2 {
        match self {
            Self::North => DVec2::Y,
            Self::South => DVec2::NEG_Y,
            Self::East => DVec2::X,
            Self::West => DVec2::NEG_X,
        }
    }
}

/// Where a train stops at a rail station.
#[derive(Clone, Debug, Deserialize)]
pub struct RailPlatform {
    /// GTFS `stop_id`.
    pub stop_id: String,
    pub travel: Travel,
    pub doors: Side,
    /// A second platform on the far side of the same track.
    pub also: Option<Side>,
    #[serde(default)]
    pub confidence: Confidence,
}

/// A speed limit between two points on a line, in either direction.
#[derive(Clone, Debug)]
pub struct SpeedLimit {
    pub mode: Mode,
    /// Route short name, when the limit was estimated for one line.
    pub line: Option<String>,
    pub mph: f32,
    pub start: DVec2,
    pub end: DVec2,
    pub confidence: Confidence,
}

/// Where a sign with a speed limit stands, in place of the computed place.
#[derive(Clone, Debug, Deserialize)]
pub struct SurveyedSign {
    pub lat: f64,
    pub lon: f64,
    pub travel: Travel,
    /// Read from the photo.  A sign shows the limit of the trips which pass, so
    /// this counts only on a track which no trip takes that way.
    pub mph: Option<u8>,
    /// On a pole of the wires between the tracks.
    #[serde(default)]
    pub pole: bool,
    #[serde(default)]
    pub confidence: Confidence,
}

#[derive(Clone, Debug)]
pub struct Line {
    /// Usual cars per train, least first.
    pub cars: Vec<u8>,
    /// Longest train.
    pub max: u8,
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
    /// By route short name, e.g., `E`.
    pub lines: FxHashMap<String, Line>,
    /// By GTFS `stop_id`.
    /// A platform where trains turn around has one entry for each way.
    pub rail_platforms: FxHashMap<String, Vec<RailPlatform>>,
    pub rail_speeds: Vec<SpeedLimit>,
    pub speed_signs: Vec<SurveyedSign>,
    /// Grade crossings which a source names as a quiet zone.
    pub quiet_crossings: Vec<DVec2>,
    /// Fleet numbers kept at a garage.
    pub(crate) rosters: FxHashMap<(GarageIx, SpecIx), Vec<u32>>,
    /// Rail cars which never enter service.
    pub(crate) idle_cars: Vec<u32>,
    pub directions: Directions,
    pub(crate) observed: Observed,
    pub(crate) punctuality: Punctuality,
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
struct RailFile {
    #[serde(default)]
    idle: IdleRow,
    line: Vec<LineRow>,
    station: Vec<RailStationRow>,
    segment: Vec<SpeedRow>,
    estimate: Vec<SpeedRow>,
    speed_sign: Vec<SurveyedSign>,
    yard: Vec<YardRow>,
    crossings: CrossingRows,
}

#[derive(Default, Deserialize)]
struct CrossingRows {
    list: Vec<CrossingRow>,
}

#[derive(Deserialize)]
struct CrossingRow {
    lat: f64,
    lon: f64,
    /// `true`, or `"unverified"`.
    quiet_zone: Option<toml::Value>,
}

impl CrossingRow {
    fn quiet(&self) -> bool {
        self.quiet_zone == Some(toml::Value::Boolean(true))
    }
}

#[derive(Default, Deserialize)]
struct IdleRow {
    cars: Vec<String>,
}

#[derive(Deserialize)]
struct LineRow {
    id: String,
    cars: CarsRow,
}

#[derive(Deserialize)]
struct CarsRow {
    usual: Vec<u8>,
    #[serde(default)]
    usual_confidence: Confidence,
    max: u8,
}

#[derive(Deserialize)]
struct RailStationRow {
    berths: Vec<RailPlatform>,
}

#[derive(Deserialize)]
struct SpeedRow {
    line: Option<String>,
    #[serde(default)]
    confidence: Confidence,
    limits: Vec<LimitRow>,
}

#[derive(Deserialize)]
struct LimitRow {
    mph: f32,
    start: [f64; 2],
    end: [f64; 2],
}

#[derive(Deserialize)]
struct YardRow {
    name: String,
    mode: String,
    lat: Option<f64>,
    lon: Option<f64>,
    #[serde(default)]
    confidence: Confidence,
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

/// An operator other than RTD.
#[derive(Deserialize)]
struct OperatorFile {
    #[serde(flatten)]
    garages: DivisionFile,
    #[serde(flatten)]
    routes: AssignmentFile,
    #[serde(flatten)]
    fleet: RosterFile,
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
    /// Fleet numbers of a type in service, at whichever garage.
    pub(crate) fn kept(&self, spec: SpecIx) -> Vec<u32> {
        let homes = self.rosters.iter().filter(|(k, _)| k.1 == spec);
        let mut all: Vec<u32> = homes.flat_map(|(_, n)| n).copied().collect();
        // No file lists rail cars by yard.
        if all.is_empty() {
            let numbers = fleet_numbers(&self.specs[spec.0 as usize].fleet_numbers);
            all.extend(numbers.filter(|n| !self.idle_cars.contains(n)));
        }
        all
    }

    /// Reads whichever files exist.
    pub fn load() -> Result<Self> {
        let mut out = Self {
            specs: assets::vehicle_specs()?,
            ..Self::default()
        };
        let mut counts = Vec::new();
        if assets::exists("service/divisions.toml") {
            out.read_divisions(assets::load("service/divisions.toml")?, &mut counts);
        }
        if assets::exists("service/route_assignments.toml") {
            out.read_routes(assets::load("service/route_assignments.toml")?);
        }
        if assets::exists("service/via.toml") {
            let file: OperatorFile = assets::load("service/via.toml")?;
            out.read_divisions(file.garages, &mut counts);
            out.read_routes(file.routes);
            out.read_rosters(file.fleet, &counts);
        }
        if assets::exists("service/stations.toml") {
            out.stations = assets::load::<StationFile>("service/stations.toml")?.station;
        }
        if assets::exists("service/rail.toml") {
            out.read_rail(assets::load("service/rail.toml")?);
        }
        if assets::exists("service/fleet_garages.toml") {
            out.read_rosters(assets::load("service/fleet_garages.toml")?, &counts);
        }
        let mut observed = Observed::default();
        if assets::exists("service/block_garages.toml") {
            let file = assets::load("service/block_garages.toml")?;
            observed.read_garages(file, |id| out.garage(id));
        }
        if assets::exists("service/observed_fleet.toml") {
            let file = assets::load("service/observed_fleet.toml")?;
            observed.read_fleet(file, |id| out.spec(id));
        }
        if assets::exists("service/train_lengths.toml") {
            observed.read_trains(assets::load("service/train_lengths.toml")?);
        }
        out.observed = observed;
        out.directions = Directions::load()?;
        if assets::exists("service/punctuality.toml") {
            out.punctuality = Punctuality::new(assets::load("service/punctuality.toml")?);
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

    fn read_divisions(&mut self, file: DivisionFile, counts: &mut Vec<BusCounts>) {
        for d in file.division {
            let [lat, lon] = d.parking.unwrap_or([d.lat, d.lon]);
            self.garages.push(Garage {
                mode: Mode::Bus,
                id: d.id,
                name: d.name,
                pos: geo::project(lat, lon).extend(0.0),
                confidence: d.confidence,
            });
            counts.push(d.buses);
        }
    }

    fn read_routes(&mut self, file: AssignmentFile) {
        for r in file.route {
            let specs = |ids: &[String]| ids.iter().filter_map(|id| self.spec(id)).collect();
            let assignment = Assignment {
                garage: r.division.as_deref().and_then(|id| self.garage(id)),
                vehicles: specs(&r.vehicles),
                alternates: specs(&r.alternates),
                confidence: r.confidence.min(r.vehicle_confidence),
            };
            self.routes.insert(r.id, assignment);
        }
    }

    fn read_rail(&mut self, file: RailFile) {
        self.idle_cars = fleet_numbers(&file.idle.cars).collect();
        for l in file.line {
            let line = Line {
                cars: l.cars.usual,
                max: l.cars.max,
                confidence: l.cars.usual_confidence,
            };
            self.lines.insert(l.id, line);
        }
        for p in file.station.into_iter().flat_map(|s| s.berths) {
            let id = p.stop_id.clone();
            self.rail_platforms.entry(id).or_default().push(p);
        }
        let point = |[lat, lon]: [f64; 2]| geo::project(lat, lon);
        self.speed_signs = file.speed_sign;
        let modes = [
            (Mode::LightRail, file.segment),
            (Mode::CommuterRail, file.estimate),
        ];
        for (mode, rows) in modes {
            for row in rows {
                self.rail_speeds
                    .extend(row.limits.iter().map(|l| SpeedLimit {
                        mode,
                        line: row.line.clone(),
                        mph: l.mph,
                        start: point(l.start),
                        end: point(l.end),
                        confidence: row.confidence,
                    }));
            }
        }
        let quiet = file.crossings.list.iter().filter(|c| c.quiet());
        self.quiet_crossings = quiet.map(|c| point([c.lat, c.lon])).collect();
        for y in file.yard {
            // A yard without a position cannot place a pull-out.
            let (Some(lat), Some(lon)) = (y.lat, y.lon) else {
                continue;
            };
            self.garages.push(Garage {
                mode: match &*y.mode {
                    "commuter-rail" => Mode::CommuterRail,
                    _ => Mode::LightRail,
                },
                id: y.name.clone(),
                name: y.name,
                pos: point([lat, lon]).extend(0.0),
                confidence: y.confidence,
            });
        }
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

    /// A bus block's usual garage, else one of the garages of the block's most
    /// frequent route, or the yard nearest to a train block's first stop.
    pub(crate) fn garage_for(&self, net: &Network, block: BlockIx) -> Option<GarageIx> {
        let trips = &net.blocks[block.ix()].trips;
        let first = &net.patterns[net.trips[trips[0].ix()].pattern.ix()];
        let mode = net.routes[first.route.ix()].mode;
        if mode == Mode::Bus {
            let key = self.observed.key(net, block);
            return self.observed.block_garage(&key).or_else(|| {
                let routes = Self::block_routes(net, trips);
                let seed = seeded::hash(&net.blocks[block.ix()].label);
                routes
                    .iter()
                    .find_map(|(r, _)| {
                        seeded::weighted(seed, self.observed.route_garages(r, key.day)?)
                    })
                    .or_else(|| {
                        routes
                            .iter()
                            .find_map(|(r, _)| self.routes.get(&r.id)?.garage)
                    })
            });
        }
        let at = net.stops[first.stops[0].stop.ix()].pos;
        let away =
            |g: &Garage| (g.pos.truncate() - DVec2::new(at[0] as f64, at[1] as f64)).length();
        (0u16..)
            .zip(&self.garages)
            .filter(|(_, g)| g.mode == mode)
            .min_by(|a, b| away(a.1).total_cmp(&away(b.1)))
            .map(|(i, _)| GarageIx(i))
    }
}
