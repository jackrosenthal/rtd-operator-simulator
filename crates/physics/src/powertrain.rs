//! Engines, transmissions, and traction motors, reduced to torque and
//! reflected inertia at the driven axles.

use std::f64::consts::TAU;

use rtd_core::vehicle::{Gear, Powertrain, VehicleClass, VehicleSpec};

use crate::{approach, lerp, smoothstep};

pub const RPM: f64 = 60.0 / TAU;

pub struct DriveInput {
    pub throttle: f64,
    /// Brake pedal travel; the first part of the stroke commands the retarder
    /// or regeneration.
    pub pedal: f64,
    pub gear: Gear,
    /// Mean driven-axle speed in rad/s, positive forward.
    pub axle_speed: f64,
    /// Fraction of retardation which anti-lock control permits.
    pub retard_limit: f64,
    pub engine_running: bool,
    /// Meters above sea level.
    pub altitude: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DriveOutput {
    /// Summed over the driven axles, positive forward.
    pub torque: f64,
    /// Rotating inertia reflected to the driven axles.
    pub inertia: f64,
    /// Magnitude of the torque opposing rotation.
    pub retard: f64,
}

#[derive(Clone, Debug)]
pub enum Drive {
    Automatic(Box<Automatic>),
    Electric(Electric),
}

impl Drive {
    /// `driven_radius` is the driven wheels' rolling radius.
    pub fn new(spec: &VehicleSpec, driven_radius: f64) -> Self {
        match &spec.powertrain {
            Powertrain::Diesel { .. } => {
                Self::Automatic(Box::new(Automatic::new(spec, driven_radius)))
            }
            _ => Self::Electric(Electric::new(spec, driven_radius)),
        }
    }

    pub fn step(&mut self, input: &DriveInput, dt: f64) -> DriveOutput {
        match self {
            Self::Automatic(a) => a.step(input, dt),
            Self::Electric(e) => e.step(input, dt),
        }
    }

    /// Engine speed, or motor speed on a battery-electric bus.
    pub fn rpm(&self) -> f64 {
        match self {
            Self::Automatic(a) => a.engine_speed * RPM,
            Self::Electric(e) => e.rpm,
        }
    }

    pub fn gear_number(&self) -> i8 {
        match self {
            Self::Automatic(a) => match a.range {
                Gear::Reverse => -1,
                Gear::Neutral => 0,
                Gear::Drive => a.gear as i8 + 1,
            },
            Self::Electric(e) => match e.range {
                Gear::Reverse => -1,
                Gear::Neutral => 0,
                Gear::Drive => 1,
            },
        }
    }

    /// Retarder or regeneration effort, from 0 to 1.
    pub fn retarder(&self) -> f64 {
        match self {
            Self::Automatic(a) => a.retard,
            Self::Electric(e) => e.regen,
        }
    }

    pub fn converter_locked(&self) -> bool {
        matches!(self, Self::Automatic(a) if a.lock == Lock::Locked)
    }

    /// Net traction energy in joules, negative while regenerating.
    pub fn energy(&self) -> f64 {
        match self {
            Self::Automatic(a) => a.energy,
            Self::Electric(e) => e.energy,
        }
    }

    /// Settles the drivetrain at a road speed without a transient.
    pub fn synchronize(&mut self, gear: Gear, axle_speed: f64) {
        if let Self::Automatic(a) = self {
            a.synchronize(gear, axle_speed);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Lock {
    Open,
    /// Clutch pressure from 0 to 1.
    Engaging(f64),
    Locked,
}

/// How a make of transmission differs from the others.
#[derive(Clone, Copy, Debug)]
struct Behavior {
    stall_ratio: f64,
    shift_time: f64,
    /// Lowest gear index in which the lockup clutch engages.
    lockup_from: usize,
    retarder: Retarder,
}

/// What slows the driven axles besides the wheel brakes.
#[derive(Clone, Copy, Debug)]
enum Retarder {
    None,
    /// A rotor in the transmission, with the deceleration of an empty bus in
    /// m/s².
    Hydrodynamic(f64),
    /// The engine's compression, which needs a locked converter and high
    /// engine speed.
    Engine,
}

/// Share of the retarder which acts when the operator lifts off the throttle.
const COAST_RETARD: f64 = 0.12;

/// A combustion engine, a torque converter, and a planetary transmission.
#[derive(Clone, Debug)]
pub struct Automatic {
    behavior: Behavior,
    ratios: Vec<f64>,
    final_drive: f64,
    rated_power: f64,
    rated_torque: f64,
    /// The rating at the present altitude.
    power: f64,
    peak_torque: f64,
    altitude: f64,
    idle: f64,
    max: f64,
    turbocharged: bool,
    engine_inertia: f64,
    /// Converter pump torque over the square of engine speed.
    capacity: f64,
    accessory_power: f64,
    retarder_torque: f64,

    /// Axle torque which the calibration permits, to spare standing riders.
    launch_torque: f64,
    /// Axle acceleration below which a grade or a load holds the bus back, in
    /// rad/s².
    sluggish: f64,

    engine_speed: f64,
    throttle: f64,
    /// Raises the torque limit on a grade, from 0 to 1.
    relief: f64,
    boost: f64,
    /// Follows the throttle up at once and down slowly, so pedal work does
    /// not move the shift points.
    demand: f64,
    /// Certainty that the bus rolls down a hill, from 0 to 1.
    descent: f64,
    range: Gear,
    gear: usize,
    /// Gear being released, and progress of the shift from 0 to 1.
    shifting_from: Option<(usize, f64)>,
    since_shift: f64,
    lock: Lock,
    retard: f64,
    /// Valve timing of the engine brake, from 0 to 1.
    engine_brake: f64,
    previous_axle_speed: f64,
    axle_acceleration: f64,
    energy: f64,
}

/// Index of the lowest gear which the transmission selects to slow the bus.
const LOWEST_BRAKING_GEAR: usize = 1;
/// Kilograms per seated rider.
const SEATED_MASS: f64 = 70.0;
const TURBINE_INERTIA: f64 = 0.35;
const REVERSE_OVER_FIRST: f64 = 1.44;
const GEAR_EFFICIENCY: f64 = 0.92;
/// Shift points move with throttle, as fractions of governed engine speed.
const UPSHIFT: (f64, f64) = (0.62, 0.95);
const DOWNSHIFT: (f64, f64) = (0.42, 0.60);

impl Automatic {
    fn new(spec: &VehicleSpec, radius: f64) -> Self {
        let Powertrain::Diesel {
            power,
            peak_torque,
            idle_rpm,
            max_rpm,
            transmission,
            gears,
            final_drive,
            ..
        } = &spec.powertrain
        else {
            unreachable!("caller matched a mechanical powertrain")
        };
        let light = spec.class == VehicleClass::Cutaway;
        let gasoline = *max_rpm > 3800.0;
        let (stall_ratio, shift_time, lockup_from, retarder) = if light {
            (2.0, 0.40, 2, 0.0)
        } else if transmission.contains("Voith") {
            // First gear is a differential hydrodynamic drive which spans the
            // range of two gears.
            (2.6, 0.45, 1, 1.1)
        } else if transmission.contains("ZF") {
            (1.9, 0.40, 0, 1.0)
        } else {
            (1.9, 0.50, 1, 0.9)
        };
        let behavior = Behavior {
            stall_ratio,
            shift_time,
            lockup_from,
            retarder: if light {
                Retarder::None
            } else if transmission.contains("retarder") {
                Retarder::Hydrodynamic(retarder)
            } else {
                Retarder::Engine
            },
        };
        let peak_torque = f64::from(*peak_torque);
        let idle = f64::from(*idle_rpm) / RPM;
        let max = f64::from(*max_rpm) / RPM;
        let mut ratios: Vec<f64> = gears.iter().map(|g| f64::from(*g)).collect();
        if ratios.is_empty() {
            ratios.push(1.0);
        }
        let launch = f64::from(spec.performance.acceleration);
        let reference_mass = f64::from(spec.curb_mass) + f64::from(spec.seats) * SEATED_MASS;
        let mut engine = Self {
            behavior,
            ratios,
            final_drive: f64::from(*final_drive),
            rated_power: f64::from(*power),
            rated_torque: peak_torque,
            power: f64::from(*power),
            peak_torque,
            altitude: 0.0,
            idle,
            max,
            turbocharged: !gasoline,
            engine_inertia: (peak_torque / 1500.0 * 2.2).max(0.35),
            capacity: 0.0,
            accessory_power: if light { 4e3 } else { 14e3 },
            retarder_torque: match behavior.retarder {
                Retarder::Hydrodynamic(rate) => rate * f64::from(spec.curb_mass) * radius,
                _ => 0.0,
            },
            engine_speed: idle,
            throttle: 0.0,
            launch_torque: launch * reference_mass * radius,
            sluggish: 0.5 * launch / radius,
            relief: 0.0,
            boost: 0.0,
            demand: 0.0,
            descent: 0.0,
            range: Gear::Neutral,
            gear: 0,
            shifting_from: None,
            since_shift: 10.0,
            lock: Lock::Open,
            retard: 0.0,
            engine_brake: 0.0,
            previous_axle_speed: 0.0,
            axle_acceleration: 0.0,
            energy: 0.0,
        };
        let stall = lerp(idle, max, if gasoline { 0.45 } else { 0.70 });
        engine.capacity = engine.full_torque(stall) / (stall * stall);
        engine
    }

    /// Turbochargers recover nearly all of the thin air's loss, and engines
    /// without one lose power with the air's density.
    fn set_altitude(&mut self, altitude: f64) {
        if (altitude - self.altitude).abs() < 5.0 {
            return;
        }
        self.altitude = altitude;
        let loss = if self.turbocharged { 0.018 } else { 0.105 };
        let share = 1.0 - loss * altitude / 1000.0;
        self.power = self.rated_power * share;
        self.peak_torque = self.rated_torque * share;
    }

    /// Full-load torque with the turbocharger at speed.
    fn full_torque(&self, speed: f64) -> f64 {
        let plateau = lerp(self.idle, self.max, 0.35);
        let rise = 0.55 + 0.45 * smoothstep(self.idle * 0.8, plateau, speed);
        let governor = ((self.max * 1.05 - speed) / (self.max * 0.05)).clamp(0.0, 1.0);
        (self.peak_torque * rise).min(self.power / speed.max(1.0)) * governor
    }

    fn engine_torque(&mut self, input: &DriveInput, cut: f64, dt: f64) -> f64 {
        if !input.engine_running {
            return -0.12 * self.peak_torque * (self.engine_speed / 5.0).min(1.0);
        }
        // Calibrations build torque slowly at low speed, where riders stand up,
        // and the driveline has slack.
        let calm = lerp(0.28, 0.12, smoothstep(4.0, 14.0, input.axle_speed));
        let tau = if self.turbocharged { calm } else { 0.35 };
        self.throttle += (input.throttle - self.throttle) * (1.0 - (-dt / tau).exp());
        let fraction = self.engine_speed / self.max;
        let friction = self.peak_torque * (0.05 + 0.07 * fraction);
        let accessory = self.accessory_power * fraction.min(1.0) / self.engine_speed.max(self.idle);
        let air = if self.turbocharged {
            0.60 + 0.40 * self.boost
        } else {
            1.0
        };
        let full = self.full_torque(self.engine_speed) * air;
        // Pedal maps ask for more torque at low engine speed, so that half of
        // the pedal starts a full bus on a hill.
        let eager = 1.0 + smoothstep(0.7 * self.max, self.idle, self.engine_speed);
        let pedal = 1.0 - (1.0 - self.throttle).max(0.0).powf(eager);
        let limit = self.launch_limit(input.axle_speed, dt);
        let throttle =
            (pedal * cut).min((limit + friction + accessory) / (full + friction).max(1.0));
        let spool = throttle * smoothstep(self.idle, self.max * 0.6, self.engine_speed);
        let tau = if spool > self.boost { 0.7 } else { 0.4 };
        self.boost += (spool - self.boost) * (1.0 - (-dt / tau).exp());
        let fueled = lerp(-friction, full, throttle);
        // The idle governor carries friction and accessories, and adds torque
        // as the converter drags the engine down.
        let deficit = (self.idle - self.engine_speed) * 40.0;
        let idle_torque = (deficit + friction + accessory).clamp(0.0, 0.45 * self.peak_torque)
            * smoothstep(self.idle * 1.25, self.idle * 1.02, self.engine_speed)
            * (1.0 - throttle);
        fueled + idle_torque - accessory
    }

    /// Net engine torque at which the axle torque reaches the launch limit.
    fn launch_limit(&mut self, axle_speed: f64, dt: f64) -> f64 {
        let ratio = self.ratio().abs();
        if ratio == 0.0 {
            return f64::MAX;
        }
        let held = self.throttle > 0.5 && self.axle_acceleration < self.sluggish;
        self.relief = step_relief(self.relief, held, dt);
        let speed_ratio = axle_speed.abs() * ratio / self.engine_speed.max(1.0);
        let axle = self.launch_torque * (1.0 + self.relief);
        // Spinning up the engine and gears takes a share.
        let spin =
            (self.engine_inertia + TURBINE_INERTIA) * ratio * self.axle_acceleration.max(0.0);
        axle / (ratio * GEAR_EFFICIENCY * self.multiplication(speed_ratio)) + spin
    }

    fn overall(&self, gear: usize) -> f64 {
        self.ratios[gear] * self.final_drive
    }

    /// Turbine speed over driven-axle speed.
    fn ratio(&self) -> f64 {
        match self.range {
            Gear::Neutral => 0.0,
            Gear::Reverse => -self.overall(0) * REVERSE_OVER_FIRST,
            Gear::Drive => match self.shifting_from {
                Some((from, progress)) => lerp(
                    self.overall(from),
                    self.overall(self.gear),
                    smoothstep(0.35, 0.9, progress),
                ),
                None => self.overall(self.gear),
            },
        }
    }

    fn watch_road(&mut self, input: &DriveInput, dt: f64) {
        let tau = if input.throttle > self.demand {
            0.15
        } else {
            5.0
        };
        self.demand += (input.throttle - self.demand) * (1.0 - (-dt / tau).exp());
        // Speeding up without throttle, or holding speed against the brakes,
        // takes a hill.
        let coasting = input.throttle < 0.02;
        let braked = input.pedal > 0.05;
        let hill = if braked { -0.15 } else { 0.05 };
        if coasting && input.axle_speed > 4.0 && self.axle_acceleration > hill {
            self.descent = approach(self.descent, 1.0, dt / 1.5);
        } else if !coasting {
            self.descent = approach(self.descent, 0.0, dt / 8.0);
        } else if input.axle_speed < 4.0 {
            self.descent = 0.0;
        }
    }

    fn select_gear(&mut self, input: &DriveInput) {
        if self.range != Gear::Drive || self.shifting_from.is_some() {
            return;
        }
        let speed = input.axle_speed.max(0.0);
        let turbine = speed * self.overall(self.gear);
        let holding = self.descent > 0.5;
        let up = self.max
            * if holding {
                0.98
            } else {
                lerp(UPSHIFT.0, UPSHIFT.1, self.demand)
            };
        let mut target = self.gear;
        if self.gear + 1 < self.ratios.len() && turbine > up {
            // A gear which cannot pull the grade would shift back.
            let pulling = self.demand < 0.6 || self.axle_acceleration > 0.05;
            let settled = self.since_shift > if turbine > 0.97 * self.max { 0.9 } else { 2.0 };
            if holding || pulling && settled {
                target += 1;
            }
        } else if self.gear > 0 {
            let step = self.overall(self.gear) / self.overall(self.gear - 1);
            // Stays below the speed at which the last upshift landed.
            let down = lerp(DOWNSHIFT.0, DOWNSHIFT.1, self.demand)
                .min(lerp(UPSHIFT.0, UPSHIFT.1, self.demand) * step * 0.88);
            let settled = self.since_shift > if self.throttle < 0.1 { 0.6 } else { 1.0 };
            // A lower gear raises the speed of the retarder, or of the engine
            // brake.
            let runaway = holding
                && input.pedal > 0.05
                && self.gear > LOWEST_BRAKING_GEAR
                && turbine < 0.80 * self.max * step
                && self.since_shift > 2.5;
            // Off the throttle, first gear would drag on the engine and jolt.
            let ready = self.gear > 1
                || input.throttle > 0.02
                || speed * self.overall(0) < 1.15 * self.idle;
            if turbine < down * self.max && settled && ready || runaway {
                target -= 1;
            }
        }
        if target != self.gear {
            self.shifting_from = Some((self.gear, 0.0));
            self.gear = target;
            self.since_shift = 0.0;
            self.lock = Lock::Open;
        }
    }

    fn synchronize(&mut self, gear: Gear, axle_speed: f64) {
        self.range = gear;
        self.gear = 0;
        while self.gear + 1 < self.ratios.len()
            && axle_speed * self.overall(self.gear) > self.max * 0.75
        {
            self.gear += 1;
        }
        self.shifting_from = None;
        let turbine = (axle_speed * self.ratio()).abs();
        self.engine_speed = turbine.max(self.idle);
        self.lock = if self.gear >= self.behavior.lockup_from && turbine > self.max * 0.5 {
            Lock::Locked
        } else {
            Lock::Open
        };
        self.previous_axle_speed = axle_speed;
        self.descent = 0.0;
    }

    fn step(&mut self, input: &DriveInput, dt: f64) -> DriveOutput {
        let acceleration = (input.axle_speed - self.previous_axle_speed) / dt;
        self.previous_axle_speed = input.axle_speed;
        self.axle_acceleration +=
            (acceleration - self.axle_acceleration) * (1.0 - (-dt / 0.2).exp());
        self.since_shift += dt;
        self.set_altitude(input.altitude);
        self.watch_road(input, dt);

        if input.gear != self.range {
            // The transmission refuses a direction change while rolling.
            let opposing = match input.gear {
                Gear::Drive => input.axle_speed < -3.0,
                Gear::Reverse => input.axle_speed > 3.0,
                Gear::Neutral => false,
            };
            let range = if opposing { Gear::Neutral } else { input.gear };
            if range != self.range {
                self.synchronize_range(range, input.axle_speed);
            }
        }
        if let Some((from, progress)) = self.shifting_from {
            let progress = progress + dt / self.behavior.shift_time;
            self.shifting_from = (progress < 1.0).then_some((from, progress));
        }
        self.select_gear(input);

        let ratio = self.ratio();
        let turbine = input.axle_speed * ratio;
        let cut = match self.shifting_from {
            Some((from, p)) if from < self.gear => {
                1.0 - 0.65 * smoothstep(0.0, 0.3, p) * (1.0 - smoothstep(0.7, 1.0, p))
            }
            _ => 1.0,
        };
        // The clutches overlap in a downshift under power, and the engine
        // speeds up to the lower gear.
        let down = self.shifting_from.is_some_and(|(from, _)| from > self.gear);
        if down && input.throttle > 0.1 && self.engine_speed < 1.1 * turbine {
            self.engine_speed += (1.1 * turbine - self.engine_speed) * (dt / 0.06).min(1.0);
        }
        // Fuel stays cut after an upshift while the engine slows to match.
        let flare = (self.engine_speed - turbine) / (0.15 * self.max);
        let cut = if self.since_shift < 1.5 && self.lock != Lock::Locked {
            cut * (1.0 - 0.85 * flare.clamp(0.0, 1.0) * smoothstep(1.5, 0.8, self.since_shift))
        } else {
            cut
        };
        let engine = self.engine_torque(input, cut, dt);
        self.update_lockup(turbine, dt);

        let turbine_torque = if ratio == 0.0 {
            self.engine_speed += engine / self.engine_inertia * dt;
            0.0
        } else if self.lock == Lock::Locked {
            self.engine_speed = turbine;
            engine
        } else {
            let (pump, mut output) = self.converter(turbine);
            let mut load = pump;
            if let Lock::Engaging(pressure) = self.lock {
                let slip = ((self.engine_speed - turbine) / 8.0).clamp(-1.0, 1.0);
                let clutch = pressure * 1.3 * self.peak_torque * slip;
                load += clutch;
                output += clutch;
            }
            self.engine_speed += (engine - load) / self.engine_inertia * dt;
            output
        };
        self.engine_speed = self.engine_speed.max(0.0);
        self.energy += engine.max(0.0) * self.engine_speed * dt;

        let efficiency = if turbine_torque * turbine >= 0.0 {
            GEAR_EFFICIENCY
        } else {
            1.0 / GEAR_EFFICIENCY
        };
        let mut inertia = TURBINE_INERTIA;
        if self.lock == Lock::Locked {
            inertia += self.engine_inertia;
        }
        DriveOutput {
            torque: turbine_torque * ratio * efficiency,
            inertia: inertia * ratio * ratio,
            retard: self.step_retarder(input, ratio, dt),
        }
    }

    fn synchronize_range(&mut self, range: Gear, axle_speed: f64) {
        let engine_speed = self.engine_speed;
        self.synchronize(range, axle_speed);
        self.engine_speed = engine_speed;
        self.lock = Lock::Open;
    }

    fn update_lockup(&mut self, turbine: f64, dt: f64) {
        let allowed = self.range == Gear::Drive
            && self.shifting_from.is_none()
            && self.gear >= self.behavior.lockup_from;
        self.lock = match self.lock {
            _ if !allowed || turbine < self.max * 0.40 => Lock::Open,
            Lock::Open if turbine > self.max * 0.48 => Lock::Engaging(0.0),
            Lock::Engaging(p)
                if p >= 1.0 || p > 0.3 && (self.engine_speed - turbine).abs() < 1.5 =>
            {
                Lock::Locked
            }
            Lock::Engaging(p) => Lock::Engaging((p + dt / 0.7).min(1.0)),
            lock => lock,
        };
    }

    /// Pump and turbine torque of the fluid coupling.
    fn converter(&self, turbine: f64) -> (f64, f64) {
        let engine = self.engine_speed.max(1.0);
        let speed_ratio = turbine / engine;
        if speed_ratio > 1.0 {
            // The turbine drives the pump on overrun.
            // The oncoming clutch takes up the overrun slowly after a downshift.
            let grip = smoothstep(0.3, 1.6, self.since_shift);
            // The controls slip that clutch rather than spin the engine up at
            // the riders' expense.
            let drag = (self.capacity * turbine * turbine * ((speed_ratio - 1.0) * 1.5).min(0.6))
                .min(0.12 * self.rated_torque)
                * grip;
            return (-drag, -drag);
        }
        let ratio = speed_ratio.max(-0.5);
        let capacity = if ratio < 0.65 {
            1.0
        } else {
            1.0 - ((ratio - 0.65) / 0.35).powi(2)
        };
        // The oncoming clutch slips instead of passing on the engine's flare
        // after a shift.
        let hold = lerp(0.6, 1.3, smoothstep(0.5, 1.3, self.since_shift));
        // Off the throttle, less pressure lets the engine run down gently.
        let hold = hold * lerp(0.4, 1.0, (self.throttle / 0.2).min(1.0));
        let most = hold * self.rated_torque;
        let pump = (self.capacity * capacity * engine * engine).min(most);
        (pump, pump * self.multiplication(ratio))
    }

    /// Turbine torque over pump torque.
    fn multiplication(&self, speed_ratio: f64) -> f64 {
        let stall = self.behavior.stall_ratio;
        (stall - (stall - 1.0) * speed_ratio / 0.88).clamp(1.0, stall * 1.1)
    }

    /// `ratio` is the turbine's speed over the axle's speed.
    fn step_retarder(&mut self, input: &DriveInput, ratio: f64, dt: f64) -> f64 {
        let demand = if self.range != Gear::Drive || input.throttle > 0.02 {
            0.0
        } else {
            (input.pedal / 0.35).clamp(COAST_RETARD, 1.0)
        };
        self.retard += (demand * input.retard_limit - self.retard) * (1.0 - (-dt / 0.35).exp());
        match self.behavior.retarder {
            Retarder::None => {
                self.retard = 0.0;
                0.0
            }
            Retarder::Hydrodynamic(_) => {
                // The rotor loses its grip as the output shaft slows.
                let output_rpm = input.axle_speed * self.final_drive * RPM;
                self.retard * self.retarder_torque * smoothstep(120.0, 650.0, output_rpm)
            }
            Retarder::Engine => {
                let braking = self.lock == Lock::Locked && input.engine_running;
                self.engine_brake = approach(self.engine_brake, f64::from(braking), dt / 0.35);
                let speed = self.engine_speed / self.max;
                let torque = self.power / self.max * (0.2 + 0.8 * speed).min(1.1);
                self.engine_brake
                    * self.retard
                    * torque
                    * smoothstep(0.30, 0.45, speed)
                    * ratio.abs()
                    / GEAR_EFFICIENCY
            }
        }
    }
}

/// A traction motor geared straight to the axle: battery-electric buses, and
/// series and parallel hybrids.
#[derive(Clone, Debug)]
pub struct Electric {
    /// Peak torque at the driven axles.
    peak_torque: f64,
    /// At the driven axles.
    power: f64,
    regen_torque: f64,
    /// Idle and maximum speed of a hybrid's engine.
    engine: Option<(f64, f64)>,

    range: Gear,
    drive: f64,
    /// Extra torque on a hill which holds the bus back, from 0 to 1.
    relief: f64,
    sluggish: f64,
    previous_speed: f64,
    acceleration: f64,
    regen: f64,
    rpm: f64,
    energy: f64,
}

/// Raises the launch torque limit slowly while a hill holds the bus back.
fn step_relief(relief: f64, held: bool, dt: f64) -> f64 {
    let rate = if held { 0.3 } else { 1.0 };
    approach(relief, f64::from(held), rate * dt)
}

/// Motor speed over axle speed: 4.9 differential with a 2:1 reduction.
const MOTOR_RATIO: f64 = 9.8;

impl Electric {
    fn new(spec: &VehicleSpec, radius: f64) -> Self {
        let (power, engine) = match &spec.powertrain {
            Powertrain::DieselHybrid {
                power,
                motor_power,
                system,
                ..
            } => {
                let engine = f64::from(*power);
                let motor = f64::from(*motor_power);
                let parallel = system.contains("Allison") || system.contains("arallel");
                let combined = if parallel {
                    engine + 0.35 * motor
                } else {
                    // The battery covers peaks which the generator cannot.
                    motor.min(engine + 60e3)
                };
                (combined * 0.86, Some((750.0, 2100.0)))
            }
            Powertrain::BatteryElectric { motor_power, .. } => {
                (f64::from(*motor_power) * 0.90, None)
            }
            _ => (0.0, None),
        };
        let curb = f64::from(spec.curb_mass);
        let gross = f64::from(spec.gross_mass);
        let reference_mass = lerp(curb, gross, 0.4);
        Self {
            peak_torque: f64::from(spec.performance.acceleration) * reference_mass * radius,
            power,
            regen_torque: 1.1 * curb * radius,
            engine,
            range: Gear::Neutral,
            drive: 0.0,
            relief: 0.0,
            sluggish: 0.5 * f64::from(spec.performance.acceleration) / radius,
            previous_speed: 0.0,
            acceleration: 0.0,
            regen: 0.0,
            rpm: engine.map_or(0.0, |e| e.0),
            energy: 0.0,
        }
    }

    fn step(&mut self, input: &DriveInput, dt: f64) -> DriveOutput {
        if input.gear != self.range {
            let opposing = match input.gear {
                Gear::Drive => input.axle_speed < -3.0,
                Gear::Reverse => input.axle_speed > 3.0,
                Gear::Neutral => false,
            };
            self.range = if opposing { Gear::Neutral } else { input.gear };
        }
        let direction = match self.range {
            Gear::Reverse => -1.0,
            Gear::Neutral => 0.0,
            Gear::Drive => 1.0,
        };
        let speed = input.axle_speed * direction;
        let powered = input.engine_running && direction != 0.0;

        let demand = if powered { input.throttle } else { 0.0 };
        self.drive = approach(self.drive, demand, dt / 0.5);
        if demand < self.drive {
            self.drive = approach(self.drive, demand, dt / 0.15);
        }
        let acceleration = (speed - self.previous_speed) / dt;
        self.previous_speed = speed;
        self.acceleration += (acceleration - self.acceleration) * (1.0 - (-dt / 0.2).exp());
        let held = self.drive > 0.5 && self.acceleration < self.sluggish;
        self.relief = step_relief(self.relief, held, dt);
        let peak = self.peak_torque * (1.0 + self.relief);
        let limit = peak.min(self.power / speed.max(0.1));
        let mut torque = self.drive * limit;
        if powered {
            // Controllers imitate a converter's creep, and hold the motor
            // against rolling backward.
            let creep = 0.06 * smoothstep(1.6, 0.8, speed) + (-speed).clamp(0.0, 0.5);
            torque = torque.max(creep.min(1.0) * self.peak_torque * (1.0 - input.pedal * 4.0));
        }

        let regen = if powered && input.throttle < 0.02 {
            (0.15 + input.pedal / 0.35).min(1.0) * input.retard_limit
        } else {
            0.0
        };
        self.regen += (regen - self.regen) * (1.0 - (-dt / 0.15).exp());
        let retard = self.regen
            * self.regen_torque.min(self.power / speed.max(0.1))
            * smoothstep(1.0, 4.0, speed);

        let output = torque * speed;
        self.energy += (output / 0.90 - retard * speed * 0.80) * dt;
        self.rpm = match self.engine {
            Some((idle, max)) if input.engine_running => {
                let load = (output / self.power.max(1.0)).clamp(0.0, 1.0);
                let target = lerp(idle, max, load.powf(0.7));
                self.rpm + (target - self.rpm) * (1.0 - (-dt / 0.8).exp())
            }
            Some(_) => self.rpm * (-dt / 0.5).exp(),
            None => input.axle_speed.abs() * MOTOR_RATIO * RPM,
        };
        DriveOutput {
            torque: torque * direction,
            inertia: 0.6 * MOTOR_RATIO * MOTOR_RATIO * direction.abs(),
            retard,
        }
    }
}
