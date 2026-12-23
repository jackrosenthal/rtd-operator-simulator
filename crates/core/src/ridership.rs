//! Expected riders by trip and stop, averaged over many days.

use serde::{Deserialize, Serialize};

use crate::network::{Network, TripIx};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Ridership {
    /// `Network::feed_version` of the network the pack was built against.
    pub feed_version: String,
    /// Schedule the counts come from, e.g., `202409`.
    pub schedule: String,
    /// One per `Network::trips`.
    pub trips: Vec<TripRidership>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TripRidership {
    pub basis: Basis,
    /// One per pattern stop.
    pub stops: Vec<StopRidership>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Basis {
    /// Counted on a trip of the same route, direction, and day type, which
    /// left at about the same time.
    Matched,
    /// Blended from counted trips before and after.
    Interpolated,
    /// Estimated from other routes at the same stops, or from averages.
    Modeled,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StopRidership {
    pub boardings: f32,
    pub alightings: f32,
    /// Riders on board when the vehicle leaves the stop.
    pub load: f32,
}

impl Ridership {
    /// `None` when the pack belongs to another network, or lacks the trip.
    pub fn trip(&self, net: &Network, trip: TripIx) -> Option<&TripRidership> {
        (self.feed_version == net.feed_version)
            .then(|| self.trips.get(trip.ix()))
            .flatten()
    }
}
