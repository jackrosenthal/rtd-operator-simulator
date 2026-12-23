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

        let pedal = |now: f32, down: bool, axis: Axis, press: f32, release: f32| {
            let analog = input.axis(config, axis);
            if down {
                approach(now, 1.0, dt / press)
            } else {
                approach(now, analog, dt / release)
            }
        };
        self.now.throttle = pedal(
            self.now.throttle,
            held(Command::Accelerate),
            Axis::Accelerator,
            1.1,
            0.25,
        );
        self.now.brake = pedal(
            self.now.brake,
            held(Command::Brake),
            Axis::BrakePedal,
            2.2,
            0.35,
        );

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
            ..Self::default()
        };
    }
}
