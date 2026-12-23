//! Vehicle models, built in code.
//!
//! [`bus::build`] turns a `VehicleSpec` into a [`VehicleModel`]: named nodes
//! with meshes at several levels of detail, plus the controls, displays,
//! mirrors, lamps, and seats that belong to them.  [`Animator`] then moves
//! the nodes to match a `VehicleState` and the operator's `Controls`.

pub mod animate;
pub mod build;
pub mod bus;
pub mod cab;
pub mod canvas;
pub mod interior;
pub mod livery;
pub mod model;
pub mod palette;
pub mod parts;
pub mod patch;
pub mod placed;
pub mod region;
pub mod skin;

pub use animate::{
    Animator, Drive, Input, Key, Path, Pose, Signals, control_position, operate, pick,
};
pub use livery::{Identity, Scheme};
pub use model::{
    Beam, Cargo, CargoKind, Control, ControlKind, Level, Mirror, Motion, Node, Screen,
    VehicleModel, WiperSpec,
};
pub use placed::{Placed, Uploaded};
pub use skin::{Area, Chart, Sheet};
