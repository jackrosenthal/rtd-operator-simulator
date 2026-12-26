//! Riders as individuals: who they are, where they are going, how they feel,
//! what they think, and what they do at stops and on board.

mod activity;
mod animal;
mod arrivals;
mod baggage;
mod behavior;
mod character;
mod conversation;
mod crowding;
pub mod demand;
mod env;
mod event;
mod feelings;
mod generate;
mod interior;
mod meal;
mod mind;
mod names;
mod outing;
mod person;
mod porter;
mod ramp;
mod rest;
mod rider;
pub mod scripted;
mod speech;
mod stroller;
mod thoughts;
mod tickets;
mod trip;
mod ways;
mod world;

use serde::{Deserialize, Serialize};

pub use activity::*;
pub use baggage::{Bag, BagColor, BagKind, BagPlace, CLEAR_OF_DOOR, STANDOFF, at_work};
pub use character::*;
pub use crowding::{Fullness, PassUp, PassUpVerdict};
pub use env::*;
pub use event::*;
pub use interior::*;
pub use mind::*;
pub use outing::{Outing, SHOPPER};
pub use person::*;
pub use porter::{Attendant, BagId, BagWork, Places};
pub use rest::{Fixture, FixtureKind};
pub use rider::*;
pub use tickets::{Awaiting, Fit, GRABS, NoTicket, TAKES, Ticket};
pub use trip::*;
pub use ways::Solid;
pub use world::{Motion, VehicleCabin, VehicleInput, World};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RiderId(pub u64);

/// A bus, or a whole train.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct VehicleId(pub u32);
