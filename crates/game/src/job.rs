//! What the player chose to drive.

use jiff::civil::Date;
use rtd_core::network::BlockIx;
use rtd_schedule::SpecIx;
use serde::{Deserialize, Serialize};

use crate::weather;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Begin {
    /// At the garage or the relief point, with sign-on ahead.
    Report,
    /// At the first stop of the trip, ready to go.
    #[default]
    FirstStop,
    /// At the first stop, without riders, duties, or a schedule to keep.
    Free,
    /// The same in the training lot, away from the streets, or for a train on
    /// an empty line.
    Lot,
}

/// One piece of a vehicle's work on a date.
#[derive(Clone, Debug)]
pub struct Job {
    /// The day whose clock the game runs on.
    pub date: Date,
    pub block: BlockIx,
    /// Service date of the block; the day before for work past midnight.
    pub block_date: Date,
    /// Position in the vehicle's trips.
    pub trip: usize,
    /// Where to begin within the trip.
    pub stop: usize,
    pub begin: Begin,
    /// Replaces the schedule's vehicle type.
    pub spec: Option<SpecIx>,
    /// Id of the livery; without one, the fleet number decides.
    pub livery: Option<String>,
    /// Fleet number of each car; empty for the schedule's.
    pub numbers: Vec<u32>,
    pub weather: weather::Choice,
    pub seed: u64,
}

/// The same work on the same date brings the same riders and incidents.
pub fn seed_for(date: Date, block: BlockIx) -> u64 {
    (u64::from(rtd_schedule::calendar::ymd(date)) << 24) ^ u64::from(block.0)
}
