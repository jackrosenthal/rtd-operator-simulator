//! Vehicle models, built in code.
//!
//! [`build`] turns a `VehicleSpec` into a [`VehicleModel`]: named nodes
//! with meshes at several levels of detail, plus the controls, displays,
//! mirrors, lamps, and seats that belong to them.  [`Animator`] then moves
//! the nodes to match a `VehicleState` and the operator's `Controls`.

pub mod animate;
mod bake;
pub mod build;
pub mod bus;
pub mod cab;
pub mod canvas;
mod fare;
mod fuse;
mod grime;
pub mod interior;
mod leaves;
pub mod livery;
pub mod model;
pub mod palette;
pub mod parts;
pub mod patch;
pub mod placed;
pub mod rail;
mod recaro;
pub mod region;
pub mod road;
mod shield;
pub mod skin;
mod stock;
pub mod tiles;

pub use animate::{
    Animator, Drive, Input, Key, Path, Pose, Signals, control_position, operate, pick,
};
pub use livery::{Identity, Livery, Scheme};
pub use model::{
    Beam, Cargo, CargoKind, Control, ControlKind, Level, Mirror, Motion, Node, Screen,
    VehicleModel, WiperSpec,
};
pub use placed::{Placed, Uploaded};
pub use skin::{Area, Chart, Sheet};

use rtd_core::vehicle::{VehicleClass, VehicleSpec};

/// Builds any vehicle in `assets/vehicles`.  `number` matters only to trains;
/// see [`rail::build`].
pub fn build(spec: &VehicleSpec, number: u32, detail: bus::Detail) -> VehicleModel {
    let model = match spec.class {
        VehicleClass::LightRail | VehicleClass::CommuterRail => rail::build(spec, number, detail),
        _ => bus::build(spec, detail),
    };
    model.finish()
}
