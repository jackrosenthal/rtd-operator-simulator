//! Lamps, instruments, and controls that only trains have.

use rtd_core::vehicle::{Blinker, Controls, Gear, VehicleClass, VehicleState};

use crate::animate::Signals;

/// Whether the car at `index` of a train, from the front, runs backward.
/// Commuter cars couple in pairs, back to back.
pub fn turned(class: VehicleClass, index: usize) -> bool {
    class == VehicleClass::CommuterRail && index % 2 == 1
}

/// Sets the lamps at the ends of the car at `index` of a train: the train
/// shows headlights ahead and red lamps behind, and coupled ends stay dark.
pub fn end_lamps(signals: &mut Signals, class: VehicleClass, index: usize, count: usize) {
    let (first, last) = (index == 0, index + 1 == count);
    let mut dark = |name: &str, dark: bool| {
        if dark {
            signals.lamps.insert(name.into(), 0.0);
        } else {
            signals.lamps.remove(name);
        }
    };
    for name in ["lamp.low_beam", "lamp.high_beam", "lamp.ditch"] {
        dark(name, !first);
    }
    for name in ["lamp.end.b", "lamp.end.upper.b"] {
        dark(name, !last);
    }
    // The only cab of a turned car is at the back.
    if turned(class, index) && last {
        signals.lamps.insert("lamp.end".into(), 1.0);
    } else {
        signals.lamps.remove("lamp.end");
    }
}

/// Brightness of a lamp which `Animator` does not know.
pub(crate) fn lamp(name: &str, s: &VehicleState, c: &Controls, flash: bool) -> f32 {
    let on = |v: bool| f32::from(u8::from(v));
    let braking = c.master < -0.05 || c.emergency_brake;
    match name {
        // The red lamps of the leading end stay dark.
        "lamp.end.b" => {
            if braking {
                1.0
            } else {
                0.4 * on(c.headlights)
            }
        }
        "lamp.end.upper.b" => 0.6 * on(c.headlights),
        "lamp.interior.b" => on(c.interior_lights),
        // The rear cab faces the other way.
        "lamp.turn_left.b" | "lamp.turn_right.b" => {
            let left = name == "lamp.turn_right.b";
            on(flash
                && match c.blinker {
                    Blinker::Off => false,
                    Blinker::Left => left,
                    Blinker::Right => !left,
                    Blinker::Hazard => true,
                })
        }
        "lamp.ditch" => on(c.headlights),
        _ => {
            let door = |prefix: &str| {
                let i: usize = name.strip_prefix(prefix)?.parse().ok()?;
                Some(s.doors.get(i).is_some_and(|&d| d > 0.0))
            };
            if let Some(open) = door("lamp.door.") {
                on(open)
            } else {
                on(door("lamp.closed.") == Some(false))
            }
        }
    }
}

/// Reading of an instrument which `Animator` does not know.
pub(crate) fn reading(name: &str) -> f32 {
    match name {
        "pantograph" => WIRE,
        _ => 0.0,
    }
}

/// Height at which the pantograph rides until the game says otherwise.
const WIRE: f32 = 5.6;

/// Caps of the SD-160's console, in the order of `rtd_cabui`'s
/// `ConsoleButton`, with labels.  The controls are named `console.<name>`.
pub const CAPS: [(&str, &str); 37] = [
    ("breaker_off", "Main circuit breaker off"),
    ("battery_off", "Battery off"),
    ("pantograph_down", "Pantograph down"),
    ("turn_left", "Left turn lamps"),
    ("battery_on", "Battery on"),
    ("breaker_on", "Main circuit breaker on"),
    ("hazard", "Hazard lamps"),
    ("train_stop", "Automatic train stop"),
    ("no_train_stop", "No automatic train stop"),
    ("bypass_active", "Bypass active"),
    ("passenger_emergency", "Passenger emergency"),
    ("door_status", "Door status"),
    ("major_fault", "Major fault"),
    ("pantograph_up", "Pantograph up"),
    ("release_left", "Release left doors"),
    ("open_left", "Open left doors"),
    ("cab_access_left", "Cab access, left"),
    ("uncouple", "Uncouple"),
    ("window_heater", "Windshield and cab window heater"),
    ("gong", "Gong"),
    ("passenger_lights_off", "Passenger lights off"),
    ("passenger_lights_on", "Passenger lights on"),
    ("passenger_intercom", "Passenger intercom"),
    ("close", "Close doors"),
    ("intercom_request", "Intercom request"),
    ("turn_right", "Right turn lamps"),
    ("blank", "Spare"),
    ("transmit_1", "Transmit 1"),
    ("transmit_2", "Transmit 2"),
    ("test_lamp", "Lamp test"),
    ("release_right", "Release right doors"),
    ("open_right", "Open right doors"),
    ("cab_access_right", "Cab access, right"),
    ("loud_bell", "Loud bell"),
    ("bell", "Bell"),
    ("wig_wag", "Wig-wag lamps"),
    ("beam", "High and low beam"),
];

/// Where a train control stands, unless only `Signals` knows.
pub(crate) fn position(name: &str, c: &Controls) -> Option<f32> {
    let on = |v: bool| f32::from(u8::from(v));
    Some(match name {
        "reverser" => match c.gear {
            Gear::Reverse => 0.0,
            Gear::Drive => 1.0,
            _ => 0.5,
        },
        "turn_signal" => match c.blinker {
            Blinker::Left => 0.0,
            Blinker::Right => 1.0,
            _ => 0.5,
        },
        "emergency_stop" => on(c.emergency_brake),
        "deadman" => on(c.deadman_held),
        _ => return None,
    })
}

/// What a train control does.  Buttons act when pressed; the bells sound
/// while held.
pub(crate) fn operate(name: &str, position: f32, c: &mut Controls, signals: &mut Signals) {
    let on = position > 0.5;
    match name {
        "reverser" => {
            c.gear = [Gear::Reverse, Gear::Neutral, Gear::Drive]
                [(position.clamp(0.0, 1.0) * 2.0).round() as usize];
        }
        "turn_signal" => {
            c.blinker = [Blinker::Left, Blinker::Off, Blinker::Right]
                [(position.clamp(0.0, 1.0) * 2.0).round() as usize];
        }
        "emergency_stop" => c.emergency_brake = on,
        "deadman" => c.deadman_held = on,
        "console.bell" => c.bell = on,
        "console.loud_bell" => c.horn = on,
        _ if on => press(name, c, signals),
        _ => {}
    }
}

fn press(name: &str, c: &mut Controls, signals: &mut Signals) {
    // Doors alternate right and left, front to rear.
    let mut doors = |side: usize, count: usize| {
        for d in c.doors_open.iter_mut().skip(side).step_by(2).take(count) {
            *d = true;
        }
    };
    let blink = |now: Blinker, b: Blinker| if now == b { Blinker::Off } else { b };
    match name {
        "console.open_right" => doors(0, usize::MAX),
        "console.open_left" => doors(1, usize::MAX),
        "console.cab_access_right" => doors(0, 1),
        "console.cab_access_left" => doors(1, 1),
        "console.close" => c.doors_open.fill(false),
        "console.turn_left" => c.blinker = blink(c.blinker, Blinker::Left),
        "console.turn_right" => c.blinker = blink(c.blinker, Blinker::Right),
        "console.hazard" => c.blinker = blink(c.blinker, Blinker::Hazard),
        "console.beam" => c.high_beams = !c.high_beams,
        "console.passenger_lights_on" => c.interior_lights = true,
        "console.passenger_lights_off" => c.interior_lights = false,
        "console.pantograph_down" => {
            signals.readings.insert("pantograph".into(), 0.0);
        }
        "console.pantograph_up" => {
            signals.readings.remove("pantograph");
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animate;

    #[test]
    fn door_buttons_open_one_side() {
        let mut c = Controls {
            doors_open: vec![false; 8],
            ..Default::default()
        };
        let mut s = Signals::default();
        let mut press = |name: &str, c: &mut Controls| {
            animate::operate(name, 1.0, c, &mut s);
            animate::operate(name, 0.0, c, &mut s);
        };
        press("console.cab_access_right", &mut c);
        assert_eq!(c.doors_open.iter().filter(|d| **d).count(), 1);
        assert!(c.doors_open[0]);
        press("console.close", &mut c);
        press("console.open_left", &mut c);
        for (i, open) in c.doors_open.iter().enumerate() {
            assert_eq!(*open, i % 2 == 1, "door {i}");
        }
    }

    #[test]
    fn rail_switches_read_back() {
        let (mut c, mut s) = (Controls::default(), Signals::default());
        for name in ["reverser", "turn_signal"] {
            for at in [0.0, 0.5, 1.0] {
                animate::operate(name, at, &mut c, &mut s);
                assert_eq!(animate::control_position(name, &c, &s), at, "{name}");
            }
        }
    }
}
