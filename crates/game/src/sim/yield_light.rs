//! The "Yield to bus" light at the back of a bus.

use rtd_core::vehicle::{Blinker, VehicleState};
use rtd_vehicles::Signals;

/// 12 mph, in m/s.
const OUT: f32 = 5.36;

/// Lights with the left signal, once the doors have opened and closed after a
/// full stop, until the bus reaches 12 mph (Operators Guide, article 79).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum YieldLight {
    #[default]
    Off,
    /// A door is open, at a full stop.
    Serving,
    Armed,
}

impl YieldLight {
    pub fn step(&mut self, bus: &VehicleState) {
        let open = bus.doors.iter().any(|&d| d > 0.05);
        *self = match *self {
            _ if bus.speed.abs() > OUT => Self::Off,
            _ if open && bus.speed.abs() < 0.1 => Self::Serving,
            Self::Serving if !open => Self::Armed,
            state => state,
        };
    }

    pub fn on(self, blinker: Blinker) -> bool {
        self == Self::Armed && blinker == Blinker::Left
    }
}

/// Puts the light out where the left signal alone would flash the light.
pub fn show(signals: &mut Signals, on: bool) {
    if on {
        signals.lamps.remove("lamp.yield");
    } else {
        signals.lamps.insert("lamp.yield".into(), 0.0);
    }
}

/// Whether the light of a bus in service is on.  Such a bus signals left at low
/// speed only after a stop.
pub fn pulls_out(speed: f32) -> bool {
    speed.abs() < OUT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_a_stop_with_a_door_cycle() {
        let bus = |speed: f32, door: f32| VehicleState {
            speed,
            doors: vec![door, 0.0],
            ..Default::default()
        };
        let mut light = YieldLight::default();
        let mut after = |speed, door| {
            light.step(&bus(speed, door));
            light.on(Blinker::Left)
        };
        assert!(!after(0.0, 0.0), "no door has opened");
        assert!(!after(0.0, 1.0), "a door is open");
        assert!(after(0.0, 0.0));
        assert!(after(5.0, 0.0));
        assert!(!after(5.5, 0.0), "the bus is too fast");
        assert!(!after(2.0, 0.0), "slowing down is no stop");
    }
}
