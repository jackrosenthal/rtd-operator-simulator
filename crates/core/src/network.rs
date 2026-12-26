//! Scheduled service, compiled from RTD's GTFS feed.  All cross references
//! are indices into the `Network` vectors.

use serde::{Deserialize, Serialize};

use crate::time::ServiceTime;

macro_rules! index_type {
    ($($name:ident),*) => {$(
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub struct $name(pub u32);
        impl $name {
            pub fn ix(self) -> usize { self.0 as usize }
        }
    )*};
}
pub(crate) use index_type;

index_type!(
    RouteIx, StopIx, ShapeIx, PatternIx, TimingIx, TripIx, BlockIx, ServiceIx
);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Network {
    pub feed_version: String,
    pub routes: Vec<Route>,
    pub stops: Vec<Stop>,
    pub shapes: Vec<Shape>,
    pub patterns: Vec<Pattern>,
    pub timings: Vec<Timing>,
    pub trips: Vec<Trip>,
    pub blocks: Vec<Block>,
    pub services: Vec<Service>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mode {
    Bus,
    LightRail,
    CommuterRail,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Route {
    /// GTFS `route_id`, e.g., `101E`.
    pub id: String,
    /// Public name, e.g., `E`.
    pub short_name: String,
    pub long_name: String,
    pub mode: Mode,
    pub color: [u8; 3],
    pub text_color: [u8; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Stop {
    pub id: String,
    pub name: String,
    /// GTFS `stop_desc`, e.g., `Vehicles Travelling West`.
    pub desc: String,
    pub pos: [f32; 3],
    /// Gate or track, from `platform_code`.
    pub gate: Option<String>,
    /// Enclosing station, when the stop is a gate or platform.
    pub parent: Option<StopIx>,
    pub is_station: bool,
    pub wheelchair: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shape {
    pub id: String,
    /// Path which the middle of the vehicle follows, on right turns of buses the
    /// middle of the front axle: lane-accurate, with elevation.
    pub path: Vec<[f32; 3]>,
    /// Cumulative meters along `path`; same length.
    pub dist: Vec<f32>,
    /// Map-matched edges, in travel order.  `RoadGraph` edges for buses and
    /// `RailGraph` edges for trains.
    pub legs: Vec<PathLeg>,
    /// Right turns on which the path swings wide, each as two stretches which
    /// meet: on the old street, and on the new one.
    pub swings: Vec<Swing>,
}

/// Room which a bus needs to the left on a stretch of a [`Shape::path`].
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Swing {
    /// Extent along `Shape::path`, in meters, of the front axle.
    pub start: f32,
    pub end: f32,
    /// Largest distance from the lane's left edge to the bus's front corner, in
    /// meters, or 0 where the bus stays in the lane.
    pub left: f32,
    /// The bus crosses into lanes of traffic the other way.
    pub oncoming: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct PathLeg {
    /// `None` where the shape leaves the mapped graph.
    pub edge: Option<u32>,
    pub forward: bool,
    /// Extent along `Shape::path`, in meters.
    pub start: f32,
    pub end: f32,
}

/// Trips sharing the same stops, shape, and headsign.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pattern {
    pub route: RouteIx,
    pub direction: u8,
    pub headsign: String,
    pub shape: ShapeIx,
    pub stops: Vec<PatternStop>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PatternStop {
    pub stop: StopIx,
    /// Meters along the shape's `path`.
    pub dist: f32,
    pub timepoint: bool,
    pub pickup: bool,
    pub drop_off: bool,
}

/// `(arrival, departure)` offsets in seconds from the trip's start, one per
/// pattern stop.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Timing(pub Vec<(i32, i32)>);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Trip {
    pub id: String,
    pub pattern: PatternIx,
    pub timing: TimingIx,
    pub start: ServiceTime,
    pub service: ServiceIx,
    pub block: BlockIx,
}

/// One vehicle's consecutive trips on one service day type.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Block {
    /// RTD's block label, e.g., `113 21`.
    pub label: String,
    /// Every service whose trips the block contains; a weekday block may mix
    /// `WK` trips with `MT` or `FR` trips.
    pub services: Vec<ServiceIx>,
    /// Sorted by start time.
    pub trips: Vec<TripIx>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Service {
    pub id: String,
    /// Monday first.
    pub weekdays: [bool; 7],
    /// Inclusive `YYYYMMDD` range.
    pub start_date: u32,
    pub end_date: u32,
    pub added: Vec<u32>,
    pub removed: Vec<u32>,
}
