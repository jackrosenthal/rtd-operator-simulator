//! Switches of the cab, from commands to positions.

use rtd_core::vehicle::{Blinker, Controls, Door, Gear, MobilityAid, VehicleSpec, Wipers};

use super::is_rail;
use crate::input::Command;

/// What a switch did, for the caller to sound or explain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switched {
    Yes,
    /// The switch works only when stopped, or this vehicle lacks the switch.
    No,
    /// The command does not belong to a switch.
    Unrelated,
}

/// Which doors a command moves: on a train, `front` means the right side.  A
/// lift's door moves only with the lift.
pub fn doors(spec: &VehicleSpec, front: bool) -> impl Iterator<Item = usize> + '_ {
    let rail = is_rail(spec.class);
    let lift = |i: usize| spec.doors[i].mobility_aid == Some(MobilityAid::Lift);
    (0..spec.doors.len()).filter(move |&i| match front {
        _ if rail => spec.doors[i].right_side == front,
        true => i == 0,
        false => i > 0 && !lift(i),
    })
}

/// A ramp or a lift at the door obeys the switch.
fn powered(door: &Door) -> bool {
    matches!(
        door.mobility_aid,
        Some(MobilityAid::Ramp | MobilityAid::Lift)
    )
}

/// Stows the ramp or the lift.  A lift's door then closes by itself.
fn stow_lift(c: &mut Controls, spec: &VehicleSpec) {
    c.ramp = false;
    for (open, door) in c.doors_open.iter_mut().zip(&spec.doors) {
        *open &= door.mobility_aid != Some(MobilityAid::Lift);
    }
}

pub fn press(command: Command, c: &mut Controls, spec: &VehicleSpec, speed: f32) -> Switched {
    let stopped = speed.abs() < 1.3;
    match command {
        Command::FrontDoor | Command::RearDoor => {
            let list: Vec<usize> = doors(spec, command == Command::FrontDoor).collect();
            let rail = is_rail(spec.class);
            let shut = |i: usize| !c.doors_open[i];
            let open = match rail {
                true => (0..c.doors_open.len()).all(shut),
                false => list.iter().all(|&i| shut(i)),
            };
            if list.is_empty() || (open && !stopped) {
                return Switched::No;
            }
            if rail && !open {
                c.doors_open.fill(false);
                return Switched::Yes;
            }
            for i in list {
                c.doors_open[i] = open;
            }
            if !open {
                stow_lift(c, spec);
            }
        }
        Command::Kneel if !is_rail(spec.class) && (stopped || c.kneel) => c.kneel = !c.kneel,
        Command::Ramp if stopped && spec.doors.iter().any(powered) => {
            c.ramp = !c.ramp;
            if c.ramp {
                for (open, door) in c.doors_open.iter_mut().zip(&spec.doors) {
                    *open |= powered(door);
                }
            } else {
                stow_lift(c, spec);
            }
        }
        Command::Kneel | Command::Ramp => return Switched::No,
        Command::ParkingBrake => c.parking_brake = !c.parking_brake,
        Command::GearDrive => c.gear = Gear::Drive,
        Command::GearNeutral => c.gear = Gear::Neutral,
        Command::GearReverse if speed.abs() < 0.5 => c.gear = Gear::Reverse,
        Command::GearReverse => return Switched::No,
        Command::SignalLeft => signal(c, Blinker::Left),
        Command::SignalRight => signal(c, Blinker::Right),
        Command::Hazards => signal(c, Blinker::Hazard),
        Command::Headlights => c.headlights = !c.headlights,
        Command::HighBeams => c.high_beams = !c.high_beams,
        Command::InteriorLights => c.interior_lights = !c.interior_lights,
        Command::Wipers => {
            c.wipers = match c.wipers {
                Wipers::Off => Wipers::Intermittent,
                Wipers::Intermittent => Wipers::Low,
                Wipers::Low => Wipers::High,
                Wipers::High => Wipers::Off,
            }
        }
        _ => return Switched::Unrelated,
    }
    Switched::Yes
}

/// What a control of a modeled cab does, by the control's name.
pub fn command(control: &str) -> Option<Command> {
    let control = control.strip_prefix("console.").unwrap_or(control);
    Some(match control {
        "open_right" | "close" => Command::FrontDoor,
        "open_left" => Command::RearDoor,
        "bell" => Command::Bell,
        "horn" | "loud_bell" => Command::Horn,
        "hazard" => Command::Hazards,
        "turn_left" => Command::SignalLeft,
        "turn_right" => Command::SignalRight,
        "passenger_lights_on" | "passenger_lights_off" => Command::InteriorLights,
        "emergency_stop" => Command::EmergencyBrake,
        "parking_brake" => Command::ParkingBrake,
        "gear.r" => Command::GearReverse,
        "gear.n" => Command::GearNeutral,
        "gear.d" => Command::GearDrive,
        "headlights" => Command::Headlights,
        "high_beams" => Command::HighBeams,
        "interior_lights" => Command::InteriorLights,
        "wipers" => Command::Wipers,
        "hazards" => Command::Hazards,
        "turn.left" => Command::SignalLeft,
        "turn.right" => Command::SignalRight,
        "kneel" => Command::Kneel,
        "door.0" => Command::FrontDoor,
        // The second door switch of a coach or a cutaway is the lift door's.
        "ramp" | "door.1" => Command::Ramp,
        "terminal" => Command::Terminal,
        _ => return None,
    })
}

/// Whether a door button of a train's console has work to do.  The keys open
/// and close, but each button does only one.
pub fn door_button(control: &str, c: &Controls) -> bool {
    let open = c.doors_open.contains(&true);
    match control {
        "console.open_left" | "console.open_right" => !open,
        "console.close" => open,
        _ => true,
    }
}

/// Moves the door lever: closed, front, both, and closed again.
pub fn door_lever(c: &mut Controls, speed: f32) -> Switched {
    let (front, rest) = c.doors_open.split_at_mut(1);
    match (front[0], rest.iter().any(|&d| d)) {
        (false, false) if speed.abs() >= 1.3 => return Switched::No,
        (false, false) => front[0] = true,
        (true, false) if !rest.is_empty() => rest.fill(true),
        _ => {
            front[0] = false;
            rest.fill(false);
            c.ramp = false;
        }
    }
    Switched::Yes
}

fn signal(c: &mut Controls, to: Blinker) {
    c.blinker = if c.blinker == to { Blinker::Off } else { to };
}

/// A vehicle ready to drive, with the parking brake set.
pub fn at_rest(spec: &VehicleSpec) -> Controls {
    Controls {
        parking_brake: true,
        gear: Gear::Neutral,
        doors_open: vec![false; spec.doors.len()],
        luggage_doors_open: vec![false; spec.luggage_doors.len()],
        headlights: true,
        interior_lights: true,
        deadman_held: true,
        ..Controls::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lift_door_follows_the_lift() {
        let coach: VehicleSpec =
            rtd_core::assets::load("vehicles/mci-d4500ct-3600.toml").expect("the coach");
        let mut c = at_rest(&coach);
        let mut tap = |command| {
            press(command, &mut c, &coach, 0.0);
            (c.doors_open.clone(), c.ramp)
        };
        assert_eq!(tap(Command::FrontDoor), (vec![true, false], false));
        assert_eq!(tap(Command::RearDoor), (vec![true, false], false));
        assert_eq!(tap(Command::Ramp), (vec![true, true], true));
        assert_eq!(tap(Command::RearDoor), (vec![true, true], true));
        assert_eq!(tap(Command::FrontDoor), (vec![false, false], false));
    }

    #[test]
    fn each_side_of_a_train_opens_alone_and_either_key_closes() {
        let train: VehicleSpec =
            rtd_core::assets::load("vehicles/siemens-sd160.toml").expect("the train");
        let mut c = at_rest(&train);
        let mut tap = |command| {
            press(command, &mut c, &train, 0.0);
            let open = |right| {
                let mut doors = c.doors_open.iter().zip(&train.doors);
                doors.any(|(&open, d)| open && d.right_side == right)
            };
            (open(false), open(true))
        };
        assert_eq!(tap(Command::FrontDoor), (false, true));
        assert_eq!(tap(Command::RearDoor), (false, false));
        assert_eq!(tap(Command::RearDoor), (true, false));
        assert_eq!(tap(Command::FrontDoor), (false, false));
    }
}
