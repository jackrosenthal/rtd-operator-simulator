//! Procedural sound sources.  Each renders mono samples in absolute terms: an
//! RMS of 1 is 100 dB SPL at one meter.

pub mod air;
pub mod ambience;
pub mod body;
pub mod engine;
pub mod motor;
pub mod rail;
pub mod signal;
pub mod tires;

/// A continuous source, steered by parameters that arrive once per frame.
pub trait Synth: Send + 'static {
    type Params: Copy + Default + Send + 'static;

    /// Overwrites `out`, a short block.
    fn render(&mut self, params: &Self::Params, out: &mut [f32], fs: f32);
}
