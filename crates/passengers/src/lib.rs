//! Riders as individuals: who they are, where they are going, how they feel,
//! what they think, and what they do at stops and on board.

mod activity;
mod character;
pub mod demand;
mod event;
mod interior;
#[allow(dead_code)]
mod mind;
mod person;
mod rider;
#[allow(dead_code)]
mod trip;

use serde::{Deserialize, Serialize};

pub use activity::*;
pub use character::*;
pub use event::*;
pub use interior::*;
pub use mind::*;
pub use person::*;
pub use rider::*;
pub use trip::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RiderId(pub u64);

/// A bus, or a whole train.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct VehicleId(pub u32);
