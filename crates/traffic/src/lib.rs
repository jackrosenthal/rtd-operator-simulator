//! Everything that moves around the player: scheduled buses and trains,
//! traffic, people on foot, and the signals and gates they obey.
//!
//! [`Traffic::step`] advances the simulation by [`DT`].  Between steps, read
//! the state from the slices and queries, and blend poses with
//! [`Section::pose_at`].  The simulation repeats exactly for the same seed,
//! date, and sequence of inputs.
//!
//! Times are seconds on the clock of an [`rtd_schedule::Day`].

mod course;
mod curbs;
mod demand;
mod drive;
mod fleet;
mod flow;
mod geom;
mod incidents;
mod others;
mod rail;
mod shoulder;
mod signals;
mod space;
mod streets;
mod traffic;
mod vehicle;
mod walkers;
mod watch;

pub use curbs::{Curbs, Occupant, Space};
pub use demand::Weather;
pub use fleet::ELBOW_ROOM;
pub use geom::Rect;
pub use incidents::{Prop, PropKind, Scene, SceneKind};
pub use others::Visitor;
pub use rail::{
    Crossing, CrossingAhead, RailAspect, RailSignal, RailSignalAhead, RailSignalKind, SignalIx,
    TRACK_CURVE, by_sight, sight_speed,
};
pub use signals::{Aspect, BusAspect, Period, WalkSign};
pub use traffic::{
    Config, Event, Head, HeadId, Player, PlayerKind, SignalHead, StopLine, Traffic, Work,
};
pub use vehicle::{
    Activity, Kind, Lights, Pose, Section, Service, Shape, Turning, Vehicle, VehicleId,
};
pub use walkers::{Crowd, Doing, Door, Gait, PersonAhead, Walker, WalkerId, WalkerKind, With};
pub use watch::Lead;

/// Seconds per step.
pub const DT: f64 = 0.1;
