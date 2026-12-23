//! RTD's buses.

pub mod byd;
mod byd_cab;
mod byd_cabin;
pub mod common;
pub mod cutaway;
mod cutaway_cab;
mod cutaway_cabin;
pub mod gillig;
mod gillig_cab;
mod gillig_cabin;
pub mod mci;
mod mci_cab;
mod mci_cabin;
pub mod xcelsior;
mod xcelsior_cabin;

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
    if spec.id.starts_with("mci") {
        mci::build(spec, detail)
    } else if spec.id.starts_with("newflyer") {
        xcelsior::build(spec, detail)
    } else if spec.id.starts_with("byd") {
        byd::build(spec, detail)
    } else if spec.id.starts_with("ford") {
        cutaway::build(spec, detail)
    } else {
        gillig::build(spec, detail)
    }
}
