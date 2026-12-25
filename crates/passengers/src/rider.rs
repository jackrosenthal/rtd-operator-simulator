use serde::{Deserialize, Serialize};

use crate::activity::{Activity, ActivityKind, Cues, Place};
use crate::baggage::Bag;
use crate::meal::Meal;
use crate::mind::Mind;
use crate::person::Person;
use crate::stroller::Stroller;
use crate::world::{Phase, Plan};
use crate::{RiderId, VehicleId};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rider {
    pub id: RiderId,
    pub person: Person,
    /// The adult or friend this rider follows.
    pub leader: Option<RiderId>,
    pub place: Place,
    /// Place and facing one step ago, to draw the rider in between.
    pub before: (Place, f32),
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

    /// The place for the rider's bike: an index into `RACK_TRAYS`, or a slot of
    /// `BikeStorage::Stands`.
    pub fn tray(&self) -> Option<usize> {
        self.plan.tray.map(usize::from)
    }

    /// The same, while nobody holds the bike.
    pub fn racked(&self) -> Option<usize> {
        self.tray().filter(|_| self.bike_rides())
    }

    fn bike_rides(&self) -> bool {
        use crate::ActivityKind::{LoadBike, UnloadBike};
        self.plan.bike_loaded && !matches!(self.activity.kind, LoadBike | UnloadBike)
    }

    /// The bay in which the rider's bike lies.
    pub fn bike_below(&self) -> Option<usize> {
        let bay = self.plan.bike_bay.map(usize::from);
        bay.filter(|_| self.bike_rides())
    }

    /// On the way through a door, down to the ground.
    pub(crate) fn steps_off(&self) -> bool {
        self.plan.phase == Phase::AtDoor && !self.person.wheeled() && !self.plan.path.is_empty()
    }

    /// Whether the rider needs an ambulance.
    pub fn hurt(&self) -> bool {
        self.plan.phase == Phase::Emergency
    }

    /// Eats on board, without having told the operator of a medical need.
    pub fn eats(&self) -> bool {
        self.activity.kind == ActivityKind::Eat && self.plan.meal != Meal::Explained
    }

    /// Plays media or talks on the phone for all to hear.
    pub fn loud(&self) -> bool {
        self.plan.loud.is_some() && self.plan.phase == Phase::Riding
    }

    pub fn help_called(&self) -> bool {
        self.hurt() && self.plan.helped
    }

    /// Carries the folded stroller, with the baby on the arm.
    pub fn stroller_folded(&self) -> bool {
        match self.plan.stroller {
            Stroller::Folded => true,
            Stroller::Folding => self.activity.kind != crate::ActivityKind::FoldStroller,
            _ => false,
        }
    }

    /// The bag which the rider sets down or picks up.
    pub fn bag_on_the_way(&self) -> Option<&Bag> {
        self.bags.get(usize::from(self.plan.bag_slot?.0))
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
