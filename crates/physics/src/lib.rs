//! Bus dynamics, train dynamics, and collision.
//!
//! Every simulation advances by [`DT`] per `step` call, repeats exactly for
//! the same inputs, and allocates only during construction.  The game
//! supplies the world through [`Ground`] and [`Track`].

mod air;
mod body;
mod bus;
pub mod collision;
mod comfort;
mod ground;
mod powertrain;
mod tire;
mod track;
mod train;

pub use air::{AirBrakes, LOW_AIR_PSI};
pub use body::DoorLeaf;
pub use bus::{Bus, BusConfig, BusTelemetry};
pub use comfort::{Comfort, HarshEvent};
pub use ground::{Footing, Ground, GroundSample, Plane, RoadCondition, road_friction};
pub use track::{ConstantTrack, Overhead, Track, TrackSample};
pub use train::{BrakeState, MAX_CARS, Train, TrainConfig, TrainTelemetry};

/// Seconds per `step`.
pub const DT: f64 = 1.0 / 120.0;

pub const GRAVITY: f64 = 9.81;

/// Internal integration steps per [`DT`], needed by stiff tires and couplers.
const SUBSTEPS: usize = 4;
const SUB_DT: f64 = DT / SUBSTEPS as f64;

/// Moves `value` toward `target` by at most `step`.
fn approach(value: f64, target: f64, step: f64) -> f64 {
    value + (target - value).clamp(-step, step)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
