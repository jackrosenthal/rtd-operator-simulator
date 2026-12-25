//! The operator's job: the shift, the schedule, RTD's rules, fares, the
//! control center, and the evaluation.
//!
//! Build an [`plan::Assignment`] with [`plan::Planner`], and create
//! [`Operations`].  Call [`Operations::step`] about ten times a second with an
//! [`input::Observation`], and [`Operations::act`] when the player does
//! something apart from driving.  Both return [`output::Notice`]s.  Displays
//! read [`Operations::status`].  At the end, [`Operations::debrief`] gives the
//! evaluation, and [`career::Career`] keeps the record.

mod baggage;
mod breakdown;
pub mod career;
pub mod debrief;
pub mod dispatch;
mod driving;
pub mod fares;
pub mod findings;
pub mod incidents;
pub mod input;
mod operations;
pub mod output;
pub mod plan;
pub mod pretrip;
mod rail;
pub mod rules;
mod spill;
pub mod storm;
pub mod tickets;
pub mod tracking;

pub use operations::{Operations, Setup, StartAt};
