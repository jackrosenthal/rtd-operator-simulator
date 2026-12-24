//! Snow on a mountain road: road updates, and how the operator drives.

use serde::{Deserialize, Serialize};

use crate::incidents::{Generator, Rates};
use crate::input::RoadSurface;

/// A snowstorm during the shift.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Storm {
    /// From 0, flurries, to 1, a storm which closes roads.
    pub severity: f64,
}

/// What the control center knows about a road.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum RoadState {
    Snowy,
    /// The state requires chains on buses.
    ChainLaw,
    /// Something blocks the road for a while.
    Blocked {
        seconds: f64,
    },
    Closed,
    Open,
}

/// Seconds after the start of the trip, and the update.
pub(crate) fn updates(
    storm: Storm,
    rates: &Rates,
    generator: &mut Generator,
) -> Vec<(f64, RoadState)> {
    let mut list = vec![(20.0, RoadState::Snowy)];
    if storm.severity >= 0.5 {
        list.push((60.0, RoadState::ChainLaw));
    }
    if generator.chance(rates.road_closure * storm.severity * storm.severity) {
        list.push((120.0, RoadState::Closed));
        let minutes = 40 + generator.pick(50);
        list.push((120.0 + 60.0 * minutes as f64, RoadState::Open));
    } else if generator.chance(rates.road_delay * storm.severity) {
        let seconds = 60.0 * (8 + generator.pick(15)) as f64;
        list.push((120.0, RoadState::Blocked { seconds }));
    }
    // Last first, to pop from the end.
    list.reverse();
    list
}

pub(crate) fn slick(surface: RoadSurface) -> bool {
    matches!(surface, RoadSurface::PackedSnow | RoadSurface::Ice)
}

/// Driving on snow and ice along one trip's mountain road.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Passage {
    pub distance: f64,
    time: f64,
    too_fast: f64,
    spoiled: bool,
}

impl Passage {
    /// `limit` is the speed which suits the surface.
    pub fn drive(&mut self, speed: f64, limit: Option<f64>, dt: f64) {
        if speed < 1.0 {
            return;
        }
        self.distance += speed * dt;
        self.time += dt;
        if limit.is_some_and(|l| speed > 1.05 * l) {
            self.too_fast += dt;
        }
    }

    pub fn spoil(&mut self) {
        self.spoiled = true;
    }

    /// Far enough to judge, and slow enough throughout.
    pub fn careful(&self) -> bool {
        self.distance > 1500.0 && !self.spoiled && self.too_fast <= 0.02 * self.time
    }
}

/// Delay with a cause beyond the operator, in seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Delays {
    pub bags: f64,
    pub weather: f64,
    pub holds: f64,
    /// Waiting for an ambulance or the police.
    pub emergencies: f64,
}

impl Delays {
    pub fn total(&self) -> f64 {
        self.bags + self.weather + self.holds + self.emergencies
    }

    /// For example, `bags, 4 minutes; snow, 11 minutes`.
    pub fn describe(&self) -> String {
        [
            ("bags", self.bags),
            ("snow", self.weather),
            ("holds", self.holds),
            ("emergencies", self.emergencies),
        ]
        .into_iter()
        .filter(|(_, s)| *s >= 30.0)
        .map(|(name, s)| format!("{name}, {}", crate::operations::duration(s)))
        .collect::<Vec<_>>()
        .join("; ")
    }
}
