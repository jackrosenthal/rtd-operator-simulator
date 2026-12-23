use serde::{Deserialize, Serialize};

use crate::activity::{Activity, Cues, Place};
use crate::baggage::Bag;
use crate::mind::Mind;
use crate::person::Person;
use crate::world::Plan;
use crate::{RiderId, VehicleId};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rider {
    pub id: RiderId,
    pub person: Person,
    /// The adult or friend this rider follows.
    pub leader: Option<RiderId>,
    pub place: Place,
    /// Radians counterclockwise, from east on the ground, and from body x
    /// aboard.
    pub facing: f32,
    /// Meters per second relative to the ground, or to the vehicle aboard.
    pub speed: f32,
    pub activity: Activity,
    pub cues: Cues,
    /// Index into `Interior::seats` of the rider's car.
    pub seat: Option<u16>,
    /// Index into `Interior::standing`.
    pub standing: Option<u16>,
    /// Index into `Interior::securements`.
    pub securement: Option<u8>,
    pub mind: Mind,
    pub journey: Journey,
    /// Luggage and ski gear, in hand or stowed.
    pub bags: Vec<Bag>,
    pub(crate) plan: Plan,
}

impl Rider {
    /// Still on the way to the stop.
    pub fn arriving(&self) -> bool {
        self.plan.phase == crate::world::Phase::Arriving
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Journey {
    /// The vehicle the rider waits for or rides.
    pub vehicle: Option<VehicleId>,
    /// Public name of the route the rider wants.
    pub route: String,
    /// Indices into `TripPlan::stops`.
    pub origin: u16,
    pub destination: u16,
    /// Where the rider goes after getting off, e.g., `work`.
    pub going_to: String,
    /// Time of day in seconds when the rider must reach the destination stop.
    pub deadline: Option<f64>,
    pub transfer: Option<Transfer>,
    /// Time of day in seconds when the rider reached the stop.
    pub arrived: f64,
    pub boarded: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transfer {
    pub route: String,
    /// Scheduled departure in seconds.
    pub departs: f64,
    pub minutes_to_next: u16,
}
