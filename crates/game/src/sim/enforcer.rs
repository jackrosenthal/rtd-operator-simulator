//! Positive train control: warns a commuter train which runs too fast for the
//! limits and signals ahead, and then brakes.

use rtd_core::vehicle::Controls;

use super::TICK_DT;

/// Seconds to respond before the brakes apply.
pub const RESPONSE: f64 = 8.0;
/// m/s above the braking curve before a warning, 3 mph.
const MARGIN: f64 = 1.34;
/// Braking in m/s² which the curve assumes.
pub const CURVE: f64 = 0.9;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Enforcer {
    /// Seconds since the warning began.
    warned: Option<f64>,
    /// Brakes the train to a stop.
    pub penalty: bool,
}

impl Enforcer {
    /// `allowed` is the highest speed now which still meets every limit ahead.
    pub fn step(&mut self, speed: f64, allowed: f64, controls: &Controls) {
        if self.penalty {
            // The operator recovers with the handle in braking.
            self.penalty = speed > 0.05 || controls.master > -0.1;
            self.warned = None;
            return;
        }
        self.warned = (speed > allowed + MARGIN).then(|| self.warned.unwrap_or(0.0) + TICK_DT);
        self.penalty = self.warned.is_some_and(|t| t > RESPONSE);
    }

    /// Seconds until the brakes apply.
    pub fn warning(&self) -> Option<f64> {
        self.warned.map(|t| (RESPONSE - t).max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brakes_whoever_ignores_the_warning() {
        let mut e = Enforcer::default();
        let coast = Controls::default();
        for _ in 0..70 {
            e.step(30.0, 25.0, &coast);
        }
        assert!(e.warning().is_some() && !e.penalty);
        e.step(25.0, 25.0, &coast);
        assert_eq!(e.warning(), None);
        for _ in 0..82 {
            e.step(30.0, 25.0, &coast);
        }
        assert!(e.penalty);
        e.step(0.0, 25.0, &coast);
        assert!(e.penalty, "the handle still coasts");
        let braking = Controls {
            master: -0.5,
            ..coast
        };
        e.step(0.0, 25.0, &braking);
        assert!(!e.penalty);
    }
}
