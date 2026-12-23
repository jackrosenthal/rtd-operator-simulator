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
    /// How fast the hands turn the wheel, up to 1.
    turning: f32,
    /// The brake key was down in the last frame.
    braking: bool,
    /// Seconds since somebody last let go of the brake key.
    lifted: f32,
    /// Two quick taps call for full braking.
    hard: bool,
    /// The same for the accelerator key.
    going: bool,
    eased: f32,
    floored: bool,
    speed: f32,
    /// Deceleration in m/s², smoothed.
    felt: f32,
}

/// Longest pause between two taps of the brake key, in seconds.
const TAP: f32 = 0.35;

/// A tap turns the wheel at this share of the full rate, for a fine aim.
const GENTLE: f32 = 0.35;

/// Deceleration in m/s² which a held key asks for: firm enough for service,
/// and easing off as the bus stops, so that standing riders keep their feet.
fn service_braking(speed: f32) -> f32 {
    0.6 + 0.7 * (speed.abs() / 4.0).min(1.0)
}

/// Acceleration in m/s² which a held key asks for.
const SERVICE_POWER: f32 = 1.1;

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
        // driver uses only a few degrees of lock, but a tight corner at
        // walking speed needs all of it.
        let limit = if config.assists.steering {
            let v = speed.abs();
            (30.0 / (v * v + 30.0)).max(2.0 - v / 3.0).clamp(0.045, 1.0)
        } else {
            1.0
        };
        let turn = sign(Command::SteerLeft, Command::SteerRight);
        let analog = input.axis(config, Axis::Steering);
        if turn == 0.0 {
            self.turning = GENTLE;
        }
        self.now.steering = if turn != 0.0 {
            let toward_center = turn * self.now.steering < 0.0;
            let rate = if toward_center { 1.6 } else { 0.75 } * limit.max(0.12);
            self.turning = (self.turning + dt / 0.35).min(1.0);
            approach(self.now.steering, turn * limit, rate * self.turning * dt)
        } else if analog != 0.0 {
            approach(self.now.steering, analog, 2.5 * dt)
        } else if self.mouse_steering {
            approach(self.now.steering, self.mouse, 2.5 * dt)
        } else {
            // The wheels straighten as the bus rolls.
            let rate = (speed.abs() * 0.15).min(1.4) * limit.max(0.12);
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
        let go = held(Command::Accelerate);
        if go && !self.going {
            self.floored = self.eased < TAP;
        }
        self.eased = if go { 0.0 } else { self.eased + dt };
        self.going = go;
        let gas = go.then_some((1.0, 0.9));
        let gas = gas.map(|full| {
            let short = SERVICE_POWER + self.felt;
            match self.floored {
                true => full,
                false if self.now.throttle < 0.15 => (0.15, 0.9),
                false => (
                    if short > 0.0 { 1.0 } else { 0.15 },
                    0.7 * short.abs().min(1.0),
                ),
            }
        });
        self.now.throttle = foot(self.now.throttle, gas, Axis::Accelerator, 0.25);
        let brake = press.then(|| match self.hard {
            true => (1.0, 3.0),
            // Firmly, to hold the bus and to release the interlock.
            false if speed.abs() < 0.1 => (0.7, 0.6),
            false if self.now.brake < 0.2 => (0.2, 1.0),
            false => {
                let short = service_braking(speed) - self.felt;
                (if short > 0.0 { 0.8 } else { 0.15 }, 0.3 * short.abs())
            }
        });
        self.now.brake = foot(self.now.brake, brake, Axis::BrakePedal, 0.35);

        // Triggers and pedals push the lever, as the keys do.
        let lever = sign(Command::Brake, Command::Accelerate)
            + input.axis(config, Axis::Accelerator)
            - input.axis(config, Axis::BrakePedal);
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
            eased: TAP,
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

    struct Arrival {
        /// Farthest from the path, in meters.
        off: f64,
        /// From the mark, in meters.
        miss: DVec3,
        /// Degrees.
        heading: f64,
        harsh: u32,
    }

    /// A player with keys alone swerves 3 m to the curb, and stops at a mark.
    fn pull_in(spec: &VehicleSpec) -> Arrival {
        const END: f64 = 95.0;
        let path = |x: f64| {
            let t = ((x - 35.0) / 40.0).clamp(0.0, 1.0);
            -3.0 * t * t * (3.0 - 2.0 * t)
        };
        let (config, ground) = (Config::default(), Plane::default());
        let (mut input, mut pedals) = (Input::default(), Pedals::default());
        let mut bus = Bus::new(spec);
        bus.place(DVec3::ZERO, 0.0, 11.0, Gear::Drive, &ground);
        let mut controls = Controls {
            gear: Gear::Drive,
            ..Controls::default()
        };
        let mut seen = std::collections::VecDeque::new();
        let (mut off, mut harsh) = (0.0f64, 0);
        let mut steering = 0.0;
        let axle = |steered| spec.axles.iter().find(|a| a.steered == steered).unwrap();
        let base = f64::from((axle(true).offset - axle(false).offset).abs());
        for i in 0..(60.0 / DT) as u32 {
            let s = bus.state();
            let forward = s.orientation * DVec3::X;
            seen.push_back((s.position, forward, f64::from(s.speed), steering));
            // Eyes and fingers take 0.2 s, and decide ten times a second.
            if seen.len() > (0.2 / DT) as usize {
                seen.pop_front();
            }
            if i % (0.1 / DT) as u32 == 0 {
                let (p, f, v, now) = seen[0];
                let reach = (v * 1.3).max(7.0);
                let x = p.x + reach;
                let local = (path(x) - p.y) * f.x - reach * f.y;
                let bend = 2.0 * local / (reach * reach);
                let want = -(bend * base).atan() / bus.max_steer();
                let left = (END - p.x).max(0.0);
                let pace = (2.0 * 0.8 * left).sqrt().min(11.0);
                let slack = 0.03;
                for (key, down) in [
                    (KeyCode::KeyD, want - now > slack),
                    (KeyCode::KeyA, now - want > slack),
                    (KeyCode::KeyS, v > pace * 1.04 || left < 0.3),
                    (KeyCode::KeyW, v < pace - 1.0 && left > 1.0),
                ] {
                    input.key(key, down);
                }
            }
            let now = pedals.update(&input, &config, s.speed, DT as f32);
            steering = f64::from(now.steering);
            controls.steering = now.steering;
            (controls.throttle, controls.brake) = (now.throttle, now.brake);
            bus.step(&controls, &ground);
            harsh += u32::from(bus.comfort().harsh.is_some());
            let p = bus.state().position;
            off = off.max((p.y - path(p.x)).abs());
            if p.x > END - 3.0 && bus.state().speed.abs() < 0.02 {
                break;
            }
        }
        let s = bus.state();
        let f = s.orientation * DVec3::X;
        let miss = s.position - DVec3::new(END, -3.0, s.position.z);
        Arrival {
            off,
            miss,
            heading: f.y.atan2(f.x).to_degrees(),
            harsh,
        }
    }

    #[test]
    fn keys_alone_bring_every_bus_to_the_curb() {
        for spec in vehicle_specs().unwrap() {
            if matches!(spec.powertrain, Powertrain::ElectricRail { .. }) {
                continue;
            }
            let end = pull_in(&spec);
            assert!(end.off < 0.5, "{} strays {} m", spec.id, end.off);
            let DVec3 { x, y, .. } = end.miss;
            assert!(
                x.abs() < 3.0 && y.abs() < 0.15,
                "{} misses by {x}, {y} m",
                spec.id
            );
            assert!(
                end.heading.abs() < 1.5,
                "{} ends at {}°",
                spec.id,
                end.heading
            );
            assert!(end.harsh <= 2, "{} jolts {} times", spec.id, end.harsh);
        }
    }
}
