//! Pictures of the keys, buttons, sticks, and pedals which a step needs.

use crate::config::Config;
use crate::input::{Axis, Button, Command, Device, Input, Source};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Do(Command),
    /// Turning the head, with the mouse or a stick.
    Look,
}

/// A control to use, and what the control does in a word or two.
#[derive(Clone, Copy, Debug)]
pub struct Cue {
    pub what: What,
    pub hold: bool,
    pub says: &'static str,
}

pub const fn tap(c: Command, says: &'static str) -> Cue {
    Cue {
        what: What::Do(c),
        hold: false,
        says,
    }
}

pub const fn hold(c: Command, says: &'static str) -> Cue {
    Cue {
        what: What::Do(c),
        hold: true,
        says,
    }
}

pub const fn look() -> Cue {
    Cue {
        what: What::Look,
        hold: true,
        says: "Look",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Key,
    /// A round button of a gamepad.
    Round,
    /// A stick, a trigger, a pedal, a wheel, or the mouse.
    Wide,
}

/// A cue in the words of the device in use.
#[derive(Clone, Debug, PartialEq)]
pub struct Cap {
    pub label: String,
    pub shape: Shape,
    pub hold: bool,
    pub says: &'static str,
    /// The player presses the control now.
    pub lit: bool,
}

/// The axis which does the same as a command, and in which direction.
fn axis(c: Command) -> Option<(Axis, f32)> {
    Some(match c {
        Command::SteerLeft => (Axis::Steering, -1.0),
        Command::SteerRight => (Axis::Steering, 1.0),
        Command::Accelerate => (Axis::Accelerator, 1.0),
        Command::Brake => (Axis::BrakePedal, 1.0),
        _ => return None,
    })
}

fn analog(input: &Input, config: &Config, c: Command) -> Option<(String, bool)> {
    let (axis, way) = axis(c)?;
    let device = input.device();
    let of_device = |s: &Source| match device {
        Device::Keyboard => false,
        Device::Pad => !matches!(s, Source::Raw(_)),
        Device::Wheel => true,
    };
    let travels = config.bindings.axes.get(&axis)?;
    let t = travels.iter().find(|t| of_device(&t.source))?;
    let label = match (device, axis) {
        (Device::Wheel, Axis::Steering) => "Steering wheel".into(),
        (Device::Wheel, Axis::Accelerator) => "Accelerator pedal".into(),
        (Device::Wheel, Axis::BrakePedal) => "Brake pedal".into(),
        _ => match t.source.label().trim_end_matches(" X") {
            stick if axis == Axis::Steering && way < 0.0 => format!("{stick} ←"),
            stick if axis == Axis::Steering => format!("{stick} →"),
            other => other.to_owned(),
        },
    };
    Some((label, input.axis(config, axis) * way > 0.15))
}

/// The key's own label is easy to miss for these.
fn spelled(label: String) -> String {
    match label.as_str() {
        "Comma" => ",  Comma".into(),
        "Period" => ".  Period".into(),
        "Slash" => "/  Slash".into(),
        "Left" => "←".into(),
        "Right" => "→".into(),
        "Up" => "↑".into(),
        "Down" => "↓".into(),
        "Space" => "Space bar".into(),
        _ => label,
    }
}

fn button(input: &Input, config: &Config, c: Command) -> Option<(String, Shape)> {
    let list = config.bindings.buttons.get(&c)?;
    let key = |b: &&Button| matches!(b, Button::Key(_));
    let preferred = match input.device() {
        Device::Keyboard => list.iter().find(key),
        _ => list.iter().find(|b| !key(b)),
    };
    let b = preferred.or_else(|| list.first())?;
    let label = b.label();
    Some(match b {
        Button::Key(_) => (spelled(label), Shape::Key),
        Button::Pad(_) if label.len() == 1 => (label, Shape::Round),
        _ => (label, Shape::Wide),
    })
}

pub fn cap(input: &Input, config: &Config, cue: &Cue) -> Cap {
    let mut cue = *cue;
    let (label, shape, lit) = match cue.what {
        What::Look => {
            cue.hold = input.device() == Device::Keyboard;
            let label = if cue.hold {
                cue.says = "and move the mouse";
                "Right mouse button"
            } else {
                "Right stick"
            };
            (label.into(), Shape::Wide, false)
        }
        What::Do(c) => match analog(input, config, c) {
            Some((label, lit)) => (label, Shape::Wide, lit),
            None => {
                let lit = input.held(&config.bindings, c);
                let (label, shape) = button(input, config, c)
                    .unwrap_or_else(|| ("Set a key in Settings".into(), Shape::Wide));
                (label, shape, lit)
            }
        },
    };
    Cap {
        label,
        shape,
        hold: cue.hold,
        says: cue.says,
        lit,
    }
}

/// The name of the control for a command, on the device in use.
pub fn name(input: &Input, config: &Config, c: Command) -> Option<String> {
    button(input, config, c).map(|b| b.0)
}

#[cfg(test)]
mod tests {
    use winit::keyboard::KeyCode;

    use super::*;

    #[test]
    fn cues_follow_the_device_and_the_bindings() {
        let mut config = Config::default();
        let mut input = Input::default();
        config
            .bindings
            .buttons
            .insert(Command::Brake, vec![Button::Key(KeyCode::KeyJ)]);
        let brake = hold(Command::Brake, "Brake");
        assert_eq!(cap(&input, &config, &brake).label, "J");
        input.pad(gilrs::Button::South, true);
        let c = cap(&input, &config, &brake);
        assert_eq!((c.label.as_str(), c.shape), ("Left trigger", Shape::Wide));
        let door = tap(Command::FrontDoor, "Front door");
        let c = cap(&input, &config, &door);
        assert_eq!(
            (c.label.as_str(), c.shape, c.lit),
            ("A", Shape::Round, true)
        );
        // A pad has no button for the farebox announcement.
        let announce = tap(Command::Announce, "Announce");
        assert_eq!(cap(&input, &config, &announce).label, "Y");
        input.key(KeyCode::KeyJ, true);
        assert!(cap(&input, &config, &brake).lit);
    }
}
