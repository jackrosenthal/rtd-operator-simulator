//! A race of buses for up to eight players on one local network: the rules, the
//! handling, computer drivers, and the network.  Draws nothing.

pub mod body;
pub mod bus;
pub mod client;
pub mod course;
pub mod driver;
pub mod find;
pub mod host;
pub mod net;
pub mod race;
pub mod wire;

/// Steps per second.
pub const RATE: u32 = 60;
pub const DT: f32 = 1.0 / RATE as f32;
pub const SEATS: usize = 8;

/// The same direction as an angle from -pi to pi.
pub fn wrap(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}
