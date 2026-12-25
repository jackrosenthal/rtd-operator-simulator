//! Trouble which stops a bus on the road, from the first sign until the bus
//! drives on.

use rtd_core::vehicle::{Blinker, Gear};
use serde::{Deserialize, Serialize};

use crate::findings::Scene;
use crate::input::Observation;
use crate::rules::Facts;

/// Pressure in psi at which the governor turns the compressor off early in the
/// day; with this much in both tanks, the bus may go on.
const FULL: f32 = 100.0;
/// Federal rules give the operator ten minutes to set reflectors out.
const REFLECTORS: f64 = 600.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trouble {
    /// The air tanks leak.
    LowAir,
    FlatTire,
}

impl Trouble {
    pub fn describe(self) -> &'static str {
        match self {
            Self::LowAir => {
                "The low air alarm sounds.  Stop at the nearest safe place, out of traffic."
            }
            Self::FlatTire => {
                "The rear of the bus thumps: a flat tire.  Stop at the nearest safe place."
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Breakdown {
    pub trouble: Trouble,
    pub scene: Scene,
    odometer: f64,
    /// Odometer and time where the bus came to a stand.
    stood: Option<(f64, f64)>,
    parked: bool,
    neutral: bool,
    flashers: bool,
    pub called: bool,
    /// Seconds from the stop until the reflectors stood on the road.
    reflectors: Option<f64>,
    pub reflectors_out: bool,
    pub repaired: bool,
    /// Seconds at the roadside.
    waited: f64,
    left_early: bool,
}

/// What a step brought.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Progress {
    Same,
    /// The tanks filled again.
    Recovered,
    /// The bus drove on.
    Over,
}

impl Breakdown {
    pub fn new(trouble: Trouble, scene: Scene, odometer: f64) -> Self {
        Self {
            trouble,
            scene,
            odometer,
            stood: None,
            parked: false,
            neutral: false,
            flashers: false,
            called: false,
            reflectors: None,
            reflectors_out: false,
            repaired: false,
            waited: 0.0,
            left_early: false,
        }
    }

    /// `apart` is the distance in meters which counts as driving on.
    pub fn step(&mut self, o: &Observation<'_>, odometer: f64, apart: f64) -> Progress {
        let Some((place, since)) = self.stood else {
            if o.controls.parking_brake && o.vehicle.speed.abs() < 0.1 {
                self.stood = Some((odometer, o.time));
            }
            return Progress::Same;
        };
        if odometer - place > apart {
            self.left_early = !self.repaired;
            return Progress::Over;
        }
        self.waited = o.time - since;
        self.parked |= o.controls.parking_brake;
        self.neutral |= o.controls.gear == Gear::Neutral;
        self.flashers |= o.controls.blinker == Blinker::Hazard;
        let filled = o.vehicle.air_pressure.iter().all(|p| *p >= FULL);
        if self.trouble == Trouble::LowAir && filled && !self.repaired {
            self.repaired = true;
            return Progress::Recovered;
        }
        Progress::Same
    }

    pub fn standing(&self) -> bool {
        self.stood.is_some()
    }

    pub fn set_reflectors(&mut self, out: bool) {
        self.reflectors_out = out;
        if out {
            self.reflectors.get_or_insert(self.waited);
        }
    }

    /// Duties, and whether they are done.
    pub fn duties(&self) -> Vec<(&'static str, bool)> {
        let mut list = Vec::new();
        if self.repaired {
            if self.reflectors_out {
                list.push(("Pick the reflectors up", false));
            }
            return list;
        }
        list.push((
            "Stop out of traffic, and set the parking brake",
            self.parked,
        ));
        list.push(("Turn the four-ways on", self.flashers));
        if self.trouble == Trouble::LowAir {
            list.push((
                "Shift to neutral, and press the pedal lightly",
                self.neutral,
            ));
        }
        let call = match self.trouble {
            Trouble::LowAir => "Send message 8 if the pressure stays low",
            Trouble::FlatTire => "Send message 8 about the tire",
        };
        list.push((call, self.called));
        if self.called {
            list.push(("Set the reflectors out", self.reflectors.is_some()));
            list.push(("Wait for the mechanic", false));
        }
        list
    }

    pub fn facts(&self) -> Facts {
        // A bus which soon drives on needs neither a call nor reflectors.
        let long = self.waited > REFLECTORS || self.left_early || self.called;
        let gone = self.stood.map(|(at, _)| at - self.odometer);
        Facts::new()
            .number("distance_driven_disabled", gone)
            .bool("bus_secured_at_scene", self.parked)
            .bool("four_ways_on", self.flashers)
            .bool("transmission_in_neutral", self.neutral)
            .bool("message_8_sent", self.called)
            .bool("departed_without_clearance", self.left_early)
            .number(
                "reflectors_out_after",
                self.reflectors.unwrap_or(self.waited),
            )
            .tag("low_air", self.trouble == Trouble::LowAir)
            .tag("trouble_persists", long)
            .tag("stands_over_ten_minutes", self.waited > REFLECTORS)
    }
}
