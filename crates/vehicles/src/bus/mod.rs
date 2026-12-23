//! RTD's buses.

pub mod common;
pub mod gillig;
mod gillig_cab;
mod gillig_cabin;

use rtd_core::vehicle::VehicleSpec;

use crate::model::{Level, VehicleModel};

/// How much of a vehicle to build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    /// The bus the player drives, with a working cab.
    Player,
    /// Other buses: a simple interior, and fewer parts.
    Traffic,
}

impl Detail {
    pub fn levels(self) -> &'static [Level] {
        match self {
            Detail::Player => &Level::ALL,
            Detail::Traffic => &Level::ALL[1..],
        }
    }
}

/// Builds the model for a spec from `assets/vehicles`.
pub fn build(spec: &VehicleSpec, detail: Detail) -> VehicleModel {
    gillig::build(spec, detail)
}
