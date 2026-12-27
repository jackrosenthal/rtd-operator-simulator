//! What RTD has scheduled: which trips run on a date, which vehicle works each
//! block, and where every vehicle should be at a given time.
//!
//! ```no_run
//! # fn main() -> anyhow::Result<()> {
//! use rtd_schedule::Schedule;
//!
//! let schedule = Schedule::load(&rtd_core::pack::data_dir())?;
//! let day = schedule.day(jiff::civil::date(2026, 12, 25));
//! let noon = 12.0 * 3600.0;
//! for v in day.active(noon) {
//!     println!("{:?}", day.place(v, noon));
//! }
//! # Ok(())
//! # }
//! ```

pub mod calendar;
mod calls;
pub mod curated;
mod day;
pub mod directions;
mod fleet;
mod motion;
mod observed;
mod posted;
mod punctuality;
mod rail;
mod search;
mod seeded;
#[cfg(test)]
mod tests;
mod timeline;
mod work;

use std::path::Path;
use std::sync::{Arc, OnceLock};

use anyhow::Result;
use jiff::civil::Date;
use rstar::primitives::GeomWithData;
use rstar::{PointDistance, RTree};
use rtd_core::network::{Network, StopIx};
use rtd_core::pack;

pub use calendar::DayType;
pub use calls::Connection;
pub use curated::{Confidence, Curated, GarageIx, SpecIx};
pub use day::{Call, Day, Kept, Vehicle, VehicleIx};
pub use fleet::Equipment;
pub use motion::{Leg, LegKind, Placement, along};
pub use posted::{Limits, Posted};
pub use punctuality::Delay;
pub use rail::SpeedZone;
pub use search::{TripHit, TripQuery};
pub use timeline::Timeline;
pub use work::Piece;

pub struct Schedule {
    pub net: Network,
    pub curated: Curated,
    /// Boarding locations, without the stations that enclose them.
    stop_tree: RTree<GeomWithData<[f64; 2], StopIx>>,
    /// Per stop: the stop, or a station's gates and platforms.
    members: Vec<Vec<StopIx>>,
    posted: OnceLock<Posted>,
}

impl Schedule {
    pub fn load(data_dir: &Path) -> Result<Arc<Self>> {
        let net = pack::load(&data_dir.join("pack/network.bin"))?;
        Ok(Self::new(net, Curated::load()?))
    }

    pub fn new(net: Network, curated: Curated) -> Arc<Self> {
        let mut members: Vec<Vec<StopIx>> = (0..net.stops.len() as u32)
            .map(|i| vec![StopIx(i)])
            .collect();
        for (i, s) in net.stops.iter().enumerate() {
            if let Some(p) = s.parent {
                members[p.ix()].push(StopIx(i as u32));
            }
        }
        let points = net
            .stops
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.is_station)
            .map(|(i, s)| GeomWithData::new([s.pos[0] as f64, s.pos[1] as f64], StopIx(i as u32)))
            .collect();
        Arc::new(Self {
            stop_tree: RTree::bulk_load(points),
            members,
            net,
            curated,
            posted: OnceLock::new(),
        })
    }

    /// Compiles a service date; takes tens of milliseconds, so call from a
    /// loading screen or a background thread.
    pub fn day(self: &Arc<Self>, date: Date) -> Day {
        Day::new(self.clone(), date)
    }

    /// A station's gates and platforms, or the stop alone.
    pub fn stops_in(&self, place: StopIx) -> &[StopIx] {
        &self.members[place.ix()]
    }

    /// The station which encloses a stop, or the stop.
    pub fn place_of(&self, stop: StopIx) -> StopIx {
        self.net.stops[stop.ix()].parent.unwrap_or(stop)
    }

    /// Whether two stops are the same, or gates of one station.
    pub fn same_place(&self, a: StopIx, b: StopIx) -> bool {
        self.place_of(a) == self.place_of(b)
    }

    /// Straight-line meters between two stops.
    pub fn stop_distance(&self, a: StopIx, b: StopIx) -> f32 {
        let p = |s: StopIx| glam::Vec3::from(self.net.stops[s.ix()].pos).truncate();
        p(a).distance(p(b))
    }

    /// Replaces `out` with the stops within `radius` meters of a stop, itself
    /// included, and their distances, nearest first.
    pub fn stops_near(&self, stop: StopIx, radius: f64, out: &mut Vec<(StopIx, f32)>) {
        let p = self.net.stops[stop.ix()].pos;
        self.stops_near_point([p[0] as f64, p[1] as f64], radius, out);
    }

    pub fn stops_near_point(&self, p: [f64; 2], radius: f64, out: &mut Vec<(StopIx, f32)>) {
        out.clear();
        out.extend(
            self.stop_tree
                .locate_within_distance(p, radius * radius)
                .map(|s| (s.data, s.distance_2(&p).sqrt() as f32)),
        );
        out.sort_by(|a, b| a.1.total_cmp(&b.1));
    }
}
