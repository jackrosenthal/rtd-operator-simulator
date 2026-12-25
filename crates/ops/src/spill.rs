//! Blood or waste aboard, from the first report until the bus is clean.

use crate::dispatch::Topic;
use crate::findings::Scene;
use crate::rules::Facts;

/// Meters which count as driving on.
const AWAY: f64 = 30.0;

#[derive(Clone, Debug)]
pub(crate) struct Spill {
    pub scene: Scene,
    /// A supervisor cleans blood on the spot.  Anything else calls for a bus
    /// trade.
    pub blood: bool,
    pub standing: bool,
    pub roped: bool,
    called: bool,
    /// Odometer where the bus waits for the supervisor.
    stood: Option<f64>,
    /// When the supervisor is done.
    pub done: Option<f64>,
    left_early: bool,
}

impl Spill {
    pub fn new(blood: bool, scene: Scene) -> Self {
        Self {
            scene,
            blood,
            standing: false,
            roped: false,
            called: false,
            stood: None,
            done: None,
            left_early: false,
        }
    }

    pub fn topic(&self) -> Option<Topic> {
        (!self.called).then_some(if self.blood {
            Topic::Blood
        } else {
            Topic::Spill
        })
    }

    /// True for the first call.
    pub fn call(&mut self) -> bool {
        !std::mem::replace(&mut self.called, true)
    }

    /// Whether the bus has to stay where it stands.
    pub fn waits(&self) -> bool {
        self.done.is_some()
    }

    pub fn step(&mut self, speed: f32, odometer: f64) {
        self.standing = speed.abs() < 0.1;
        if !self.waits() {
            return;
        }
        match self.stood {
            None if self.standing => self.stood = Some(odometer),
            Some(at) if odometer - at > AWAY => self.left_early = true,
            _ => {}
        }
    }

    pub fn duties(&self) -> Vec<(&'static str, bool)> {
        let call = if self.blood {
            "Call dispatch about the blood"
        } else {
            "Call dispatch about the spill"
        };
        let mut list = vec![
            ("Rope the spill off with caution tape", self.roped),
            (call, self.called),
        ];
        if self.waits() {
            list.push(("Wait for the supervisor", false));
        }
        list
    }

    pub fn facts(&self) -> Facts {
        Facts::new()
            .bool("area_roped_off", self.roped)
            .bool("dispatch_called", self.called)
            .bool("departed_without_clearance", self.left_early)
    }
}
