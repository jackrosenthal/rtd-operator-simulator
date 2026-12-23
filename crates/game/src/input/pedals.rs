use super::{Axis, Command, Input};
use crate::config::Config;

/// The driver's hands and feet this instant.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Driving {
    /// -1 left to 1 right.
    pub steering: f32,
    pub throttle: f32,
    pub brake: f32,
    /// Rail master controller, -1 to 1.
    pub master: f32,
}

/// Turns held keys into pedal and wheel positions which move as fast as feet
/// and hands do.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pedals {
    now: Driving,
    pub mouse_steering: bool,
    mouse: f32,
    /// The brake key was down in the last frame.
    braking: bool,
    /// Seconds since somebody last let go of the brake key.
    lifted: f32,
    /// Two quick taps call for full braking.
    hard: bool,
    speed: f32,
    /// Deceleration in m/s², smoothed.
    felt: f32,
}

/// Longest pause between two taps of the brake key, in seconds.
const TAP: f32 = 0.35;

/// Deceleration in m/s² which a held key asks for: firm enough for service,
/// and easing off as the bus stops, so that standing riders keep their feet.
fn service_braking(speed: f32) -> f32 {
    0.6 + 0.7 * (speed.abs() / 4.0).min(1.0)
}

fn approach(value: f32, target: f32, step: f32) -> f32 {
    value + (target - value).clamp(-step, step)
}

impl Pedals {
    pub fn mouse_moved(&mut self, dx: f32, config: &Config) {
        if self.mouse_steering {
            let gain = 0.0016 * config.steering.mouse_sensitivity;
            self.mouse = (self.mouse + dx * gain).clamp(-1.0, 1.0);
        }
    }

    /// `speed` is in m/s.
    pub fn update(&mut self, input: &Input, config: &Config, speed: f32, dt: f32) -> Driving {
        let b = &config.bindings;
        let held = |c| input.held(b, c);
        let sign = |neg, pos| f32::from(i8::from(held(pos)) - i8::from(held(neg)));

        // Turning the wheel to lock takes a couple of seconds.  At speed, a
        // driver uses only a few degrees of lock.
        let limit = if config.assists.steering {
            (30.0 / (speed.abs() * speed.abs() + 30.0)).clamp(0.045, 1.0)
        } else {
            1.0
        };
        let turn = sign(Command::SteerLeft, Command::SteerRight);
        let analog = input.axis(config, Axis::Steering);
        self.now.steering = if turn != 0.0 {
            let toward_center = turn * self.now.steering < 0.0;
            let rate = if toward_center { 1.6 } else { 0.75 } * limit.max(0.12);
            approach(self.now.steering, turn * limit, rate * dt)
        } else if analog != 0.0 {
            approach(self.now.steering, analog, 2.5 * dt)
        } else if self.mouse_steering {
            approach(self.now.steering, self.mouse, 2.5 * dt)
        } else {
            // The wheels straighten as the bus rolls.
            let rate = (0.25 + speed.abs() * 0.12).min(1.4) * limit.max(0.12);
            approach(self.now.steering, 0.0, rate * dt)
        };

        let press = held(Command::Brake);
        if press && !self.braking {
            self.hard = self.lifted < TAP;
        }
        self.lifted = if press { 0.0 } else { self.lifted + dt };
        self.braking = press;

        let felt = (self.speed.abs() - speed.abs()) / dt.max(1e-3);
        self.felt += (felt - self.felt) * (dt / 0.12).min(1.0);
        self.speed = speed;

        let foot = |now: f32, down: Option<(f32, f32)>, axis: Axis, release: f32| match down {
            Some((to, rate)) => approach(now, to, rate * dt),
            None => approach(now, input.axis(config, axis), dt / release),
        };
        let gas = held(Command::Accelerate).then_some((1.0, 0.9));
        self.now.throttle = foot(self.now.throttle, gas, Axis::Accelerator, 0.25);
        let brake = press.then(|| match self.hard {
            true => (1.0, 3.0),
            // Firmly, to hold the bus and to release the interlock.
            false if speed.abs() < 0.1 => (0.7, 0.6),
            false if self.now.brake < 0.2 => (0.2, 0.6),
            false => {
                let short = service_braking(speed) - self.felt;
                (if short > 0.0 { 0.8 } else { 0.15 }, 0.2 * short.abs())
            }
        });
        self.now.brake = foot(self.now.brake, brake, Axis::BrakePedal, 0.35);

        let lever = sign(Command::Brake, Command::Accelerate);
        let analog = input.axis(config, Axis::Master);
        self.now.master = if held(Command::Coast) {
            approach(self.now.master, 0.0, 2.0 * dt)
        } else if lever != 0.0 {
            let next = self.now.master + lever * 0.7 * dt;
            // The lever clicks into coast.
            if self.now.master * next < 0.0 {
                0.0
            } else {
                next.clamp(-1.0, 1.0)
            }
        } else if analog != 0.0 {
            approach(self.now.master, analog, 2.0 * dt)
        } else {
            self.now.master
        };
        self.now
    }

    /// Puts every pedal at rest, e.g., after a teleport.
    pub fn reset(&mut self) {
        *self = Self {
            mouse_steering: self.mouse_steering,
            lifted: TAP,
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use glam::DVec3;
    use rtd_core::assets::vehicle_specs;
    use rtd_core::vehicle::{Controls, Gear, Powertrain, VehicleSpec};
    use rtd_physics::{Bus, DT, Plane};
    use winit::keyboard::KeyCode;

    use super::*;

    /// Brakes from 30 mph with the key alone.  Returns the distance, the
    /// highest deceleration, and whether anything was harsh.
    fn stop(spec: &VehicleSpec, taps: bool) -> (f64, f64, bool) {
        let (config, ground) = (Config::default(), Plane::default());
        let (mut input, mut pedals) = (Input::default(), Pedals::default());
        let mut bus = Bus::new(spec);
        bus.place(DVec3::ZERO, 0.0, 13.4, Gear::Drive, &ground);
        let mut controls = Controls {
            gear: Gear::Drive,
            ..Controls::default()
        };
        let (mut peak, mut harsh) = (0.0f64, false);
        let steps = |s: f64| (s / DT) as u32;
        for i in 0..steps(30.0) {
            let t = f64::from(i) * DT;
            let down = t > 1.0 && !(taps && (1.1..1.2).contains(&t));
            input.key(KeyCode::KeyS, down);
            let speed = bus.state().speed;
            let now = pedals.update(&input, &config, speed, DT as f32);
            (controls.throttle, controls.brake) = (now.throttle, now.brake);
            bus.step(&controls, &ground);
            peak = peak.max(-bus.comfort().longitudinal);
            harsh |= bus.comfort().harsh.is_some();
            if t > 1.5 && speed < 0.02 {
                break;
            }
        }
        (bus.state().position.x, peak, harsh)
    }

    #[test]
    fn a_held_key_brakes_smoothly_and_two_taps_brake_hard() {
        for spec in vehicle_specs().unwrap() {
            if matches!(spec.powertrain, Powertrain::ElectricRail { .. }) {
                continue;
            }
            let (gentle, peak, harsh) = stop(&spec, false);
            let (hard, ..) = stop(&spec, true);
            assert!(!harsh && peak <= 2.1, "{}: {peak} m/s²", spec.id);
            assert!(gentle < 100.0, "{} needs {gentle} m", spec.id);
            assert!(hard < 0.6 * gentle, "{} needs {hard} m", spec.id);
        }
    }
}
