//! Keys, buttons, sticks, wheels, and pedals.

mod binding;
mod pedals;
mod steam;

use rustc_hash::{FxHashMap, FxHashSet};
use winit::keyboard::KeyCode;

pub use binding::{Axis, Bindings, Button, Command, Source, Travel};
pub use pedals::Pedals;

use crate::config;

/// A physical input which the settings screen waits for.
#[derive(Clone, Debug, PartialEq)]
pub enum Captured {
    Button(Button),
    Travel(Travel),
}

/// What the player uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Device {
    #[default]
    Keyboard,
    Pad,
    /// A steering wheel, or anything else without the layout of a gamepad.
    Wheel,
}

#[derive(Default)]
pub struct Input {
    pads: Option<gilrs::Gilrs>,
    held: FxHashSet<Button>,
    /// By device name.
    raw: FxHashMap<(String, Source), f32>,
    pressed: Vec<Button>,
    /// Axis positions when the settings screen began to wait.
    listening: Option<FxHashMap<(String, Source), f32>>,
    captured: Option<Captured>,
    device: Device,
    /// Axis positions when `device` last changed.
    rests: FxHashMap<(String, Source), f32>,
}

impl Input {
    pub fn new() -> Self {
        let pads = match gilrs::Gilrs::new() {
            Ok(g) => Some(g),
            Err(e) => {
                tracing::warn!("no gamepads or steering wheels: {e}");
                None
            }
        };
        Self {
            pads,
            ..Self::default()
        }
    }

    pub fn controllers(&self) -> Vec<String> {
        self.pads
            .iter()
            .flat_map(|g| g.gamepads().map(|(_, p)| p.name().to_owned()))
            .collect()
    }

    /// Whether a connected controller may keep to itself until the player
    /// holds its Menu button.
    pub fn may_sleep(&self) -> bool {
        let pads = self.pads.iter().flat_map(|g| g.gamepads());
        let mut models = pads.filter_map(|(_, p)| steam::Model::of(&p));
        models.any(steam::Model::may_sleep)
    }

    pub fn key(&mut self, code: KeyCode, down: bool) {
        self.button(Button::Key(code), down);
    }

    /// A button of a gamepad, for tests and scripts.
    #[cfg(test)]
    pub fn pad(&mut self, button: gilrs::Button, down: bool) {
        self.button(Button::Pad(button), down);
    }

    /// The device used last.
    pub fn device(&self) -> Device {
        self.device
    }

    fn button(&mut self, button: Button, down: bool) {
        if down {
            self.device = match (button, self.device) {
                (Button::Key(_), _) => Device::Keyboard,
                (Button::Paddle(_), _) => Device::Pad,
                // Buttons on a wheel's rim may carry a gamepad's names.
                (Button::Raw(_), _) | (_, Device::Wheel) => Device::Wheel,
                _ => Device::Pad,
            };
        }
        if !down {
            self.held.remove(&button);
        } else if self.held.insert(button) {
            if self.listening.take().is_some() {
                self.captured = Some(Captured::Button(button));
            } else {
                self.pressed.push(button);
            }
        }
    }

    /// Forgets held keys, e.g., when the window loses focus.
    pub fn release_all(&mut self) {
        self.held.clear();
    }

    /// Reads controllers.  Call once per frame.
    pub fn poll(&mut self) {
        let mut events = Vec::new();
        if let Some(g) = &mut self.pads {
            while let Some(e) = g.next_event() {
                let pad = g.gamepad(e.id);
                events.push((pad.name().to_owned(), steam::Model::of(&pad), e.event));
            }
        }
        for (device, model, e) in events {
            use gilrs::EventType::*;
            if let Some(model) = model
                && !matches!(e, Disconnected)
            {
                self.steam(device, model, e);
                continue;
            }
            match e {
                ButtonPressed(b, code) => {
                    self.button(Button::from_pad(b, code.into_u32()), true);
                }
                ButtonReleased(b, code) => {
                    self.button(Button::from_pad(b, code.into_u32()), false);
                }
                ButtonChanged(b, value, _) => {
                    use gilrs::Button::{LeftTrigger2, RightTrigger2};
                    if matches!(b, LeftTrigger2 | RightTrigger2) {
                        self.moved(device, Source::Trigger(b), value);
                    }
                }
                AxisChanged(a, value, code) => {
                    self.moved(device, Source::from_pad(a, code.into_u32()), value);
                }
                Disconnected => {
                    self.raw.retain(|k, _| k.0 != device);
                    self.held.retain(|b| matches!(b, Button::Key(_)));
                }
                _ => {}
            }
        }
    }

    fn steam(&mut self, device: String, model: steam::Model, e: gilrs::EventType) {
        use gilrs::EventType::*;
        use steam::Part;
        let (code, down, value) = match e {
            ButtonPressed(_, c) => (c, Some(true), None),
            ButtonReleased(_, c) => (c, Some(false), None),
            ButtonChanged(_, v, c) | AxisChanged(_, v, c) => (c, None, Some(v)),
            _ => return,
        };
        match (model.part(code.into_u32()), down, value) {
            (Some(Part::Button(b)), Some(down), _) => self.button(b, down),
            (Some(Part::Trigger(b)), Some(down), _) => self.button(Button::Pad(b), down),
            (Some(Part::Trigger(b)), _, Some(v)) => self.moved(device, Source::Trigger(b), v),
            (Some(Part::Stick(s)), _, Some(v)) => self.moved(device, s, v),
            _ => {}
        }
    }

    fn moved(&mut self, device: String, source: Source, value: f32) {
        // A stick at rest trembles.
        const MOVED: f32 = 0.3;
        let rest = self.rests.entry((device.clone(), source)).or_insert(value);
        if (value - *rest).abs() > MOVED {
            *rest = value;
            let wheel = matches!(source, Source::Raw(_)) || device.to_lowercase().contains("wheel");
            self.device = if wheel { Device::Wheel } else { Device::Pad };
        }
        self.raw.insert((device.clone(), source), value);
        if let Some(before) = &mut self.listening {
            let rest = *before.entry((device.clone(), source)).or_insert(value);
            if (value - rest).abs() > 0.5 {
                // A pedal rests at one end; a stick or a wheel rests in the
                // middle.
                let full = if rest.abs() > 0.5 {
                    -rest.signum()
                } else {
                    (value - rest).signum()
                };
                let rest = if rest.abs() > 0.5 { rest.signum() } else { 0.0 };
                self.captured = Some(Captured::Travel(Travel {
                    device: Some(device),
                    ..Travel::new(source, rest, full)
                }));
                self.listening = None;
            }
        }
    }

    /// Hands the next key, button, or moved axis to [`Input::take_captured`].
    pub fn listen(&mut self) {
        self.captured = None;
        self.listening = Some(self.raw.clone());
    }

    pub fn stop_listening(&mut self) {
        self.listening = None;
    }

    pub fn take_captured(&mut self) -> Option<Captured> {
        self.captured.take()
    }

    /// Commands whose button went down since the last call.
    pub fn take_pressed(&mut self, bindings: &Bindings) -> Vec<Command> {
        let pressed = std::mem::take(&mut self.pressed);
        bindings
            .buttons
            .keys()
            .copied()
            .filter(|&c| bindings.of(c).any(|b| pressed.contains(&b)))
            .collect()
    }

    /// Takes pad buttons pressed since the last call, so that their commands
    /// do not run.
    pub fn take_pad(&mut self, buttons: &[gilrs::Button]) -> Vec<gilrs::Button> {
        let mut taken = Vec::new();
        self.pressed.retain(|b| match b {
            Button::Pad(p) if buttons.contains(p) => {
                taken.push(*p);
                false
            }
            _ => true,
        });
        taken
    }

    /// Whether one of these buttons was pressed since the last call.  Their
    /// commands do not run.
    pub fn take(&mut self, buttons: &[Button]) -> bool {
        let before = self.pressed.len();
        self.pressed.retain(|b| !buttons.contains(b));
        self.pressed.len() < before
    }

    pub fn down(&self, button: Button) -> bool {
        self.held.contains(&button)
    }

    /// A stick of whichever gamepad moves the most, from -1 to 1.
    pub fn stick(&self, axis: gilrs::Axis) -> f32 {
        self.most(Source::Pad(axis))
    }

    /// A trigger, from 0 to 1.
    pub fn trigger(&self, button: gilrs::Button) -> f32 {
        self.most(Source::Trigger(button))
    }

    fn most(&self, source: Source) -> f32 {
        let all = self.raw.iter().filter(|(k, _)| k.1 == source);
        let most = all
            .map(|(_, &v)| v)
            .max_by(|a, b| a.abs().total_cmp(&b.abs()));
        most.unwrap_or(0.0)
    }

    pub fn held(&self, bindings: &Bindings, command: Command) -> bool {
        bindings.of(command).any(|b| self.held.contains(&b))
    }

    /// How far a gamepad's left stick points forward, for walks.
    pub fn forward(&self) -> f32 {
        const ZONE: f32 = 0.15;
        let up = Source::Pad(gilrs::Axis::LeftStickY);
        let sticks = self.raw.iter().filter(|((_, s), _)| *s == up);
        let tilt = sticks
            .map(|(_, v)| *v)
            .fold(0.0, |a: f32, b| if b.abs() > a.abs() { b } else { a });
        if self.device == Device::Pad && tilt.abs() > ZONE {
            tilt
        } else {
            0.0
        }
    }

    /// The bound input with the greatest deflection, after the dead zone and
    /// the response curve.
    pub fn axis(&self, config: &config::Config, axis: Axis) -> f32 {
        let s = &config.steering;
        let list = config.bindings.axes.get(&axis);
        list.into_iter()
            .flatten()
            .flat_map(|t| {
                let bound = |(name, source): &(String, Source)| {
                    *source == t.source && t.device.as_ref().is_none_or(|d| d == name)
                };
                let raw = self.raw.iter().filter(move |(k, _)| bound(k));
                raw.map(|(_, &v)| t.value(v))
            })
            .map(|v| {
                let v = if axis.signed() { v } else { v.max(0.0) };
                let zone = if axis.signed() { s.deadzone } else { 0.02 };
                let m = ((v.abs() - zone) / (1.0 - zone)).clamp(0.0, 1.0);
                let curve = if axis == Axis::Steering { s.curve } else { 1.0 };
                m.powf(curve).copysign(v)
            })
            .max_by(|a, b| a.abs().total_cmp(&b.abs()))
            .unwrap_or(0.0)
    }
}
