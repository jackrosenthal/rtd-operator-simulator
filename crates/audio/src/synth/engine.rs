//! Piston engines, their turbocharger and cooling fan, and the geared
//! transmission behind them.

use super::Synth;
use crate::dsp::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct EngineParams {
    pub rpm: f32,
    /// Share of the torque available, 0 when coasting.
    pub load: f32,
    /// Cooling fan, 0 to 1.
    pub fan: f32,
    pub cylinders: u8,
    pub kind: EngineKind,
    /// dB SPL at one meter: at idle, and flat out.
    pub spl: (f32, f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EngineKind {
    #[default]
    Diesel,
    Gasoline,
}

/// A four-stroke engine.  Each firing knocks the block, and sends a pressure
/// pulse down the exhaust, so pitch and roughness follow from the crankshaft.
pub struct Engine {
    rng: Rng,
    /// Turns of the two-revolution cycle.
    cycle: Phase,
    cylinder: usize,
    /// How far each cylinder strays from an even engine.
    strength: [f32; 8],
    timing: [f32; 8],
    rpm: Smooth,
    load: Smooth,
    knock: f32,
    burst: f32,
    block: Option<Modes>,
    pulse: [f32; 2],
    muffler: [Svf; 3],
    rumble: LowPass,
    dc: LowPass,
    turbo: Smooth,
    shaft: Phase,
    turbo_wander: LowPass,
    intake: Svf,
    fan: Smooth,
    fan_phase: Phase,
    fan_noise: Svf,
    gears: Phase,
    /// Seconds left of cranking.
    starter: f32,
    stopped: bool,
}

impl Engine {
    pub fn new(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        let strength = std::array::from_fn(|_| rng.range(0.86, 1.12));
        let timing = std::array::from_fn(|_| rng.range(-0.012, 0.012));
        Self {
            rng,
            cycle: Phase::default(),
            cylinder: 0,
            strength,
            timing,
            rpm: Smooth::new(),
            load: Smooth::new(),
            knock: 0.0,
            burst: 0.0,
            block: None,
            pulse: [0.0; 2],
            muffler: Default::default(),
            rumble: LowPass::default(),
            dc: LowPass::default(),
            turbo: Smooth::new(),
            shaft: Phase::default(),
            turbo_wander: LowPass::default(),
            intake: Svf::default(),
            fan: Smooth::new(),
            fan_phase: Phase::default(),
            fan_noise: Svf::default(),
            gears: Phase::default(),
            starter: 0.0,
            stopped: false,
        }
    }
}

impl Synth for Engine {
    type Params = EngineParams;

    fn render(&mut self, p: &EngineParams, out: &mut [f32], fs: f32) {
        let diesel = p.kind == EngineKind::Diesel;
        let cylinders = p.cylinders.clamp(3, 8) as usize;
        let block = self.block.get_or_insert_with(|| {
            Modes::new(
                &[
                    (310.0, 0.035, 0.8),
                    (560.0, 0.03, 0.9),
                    (910.0, 0.022, 1.0),
                    (1480.0, 0.016, 0.9),
                    (2150.0, 0.012, 0.7),
                    (3100.0, 0.009, 0.45),
                    (4300.0, 0.007, 0.25),
                ],
                fs,
            )
        });
        if p.rpm < 50.0 && self.rpm.value < 60.0 {
            self.stopped = true;
            self.rpm = Smooth::at(0.0);
            out.fill(0.0);
            return;
        }
        if self.stopped && p.rpm > 300.0 {
            self.stopped = false;
            // Crank before catching.
            self.starter = 0.9;
            self.rpm = Smooth::at(190.0);
        }
        for (f, hz) in self.muffler.iter_mut().zip([68.0, 142.0, 330.0]) {
            f.set(hz, 1.6, fs);
        }
        self.rumble.set(if diesel { 420.0 } else { 700.0 }, fs);
        self.dc.set(18.0, fs);
        self.turbo_wander.set(3.0, fs);
        self.intake.set(900.0 + 0.6 * self.rpm.value, 0.8, fs);
        let fan_hz = (0.25 + 0.75 * self.fan.value) * 26.0;
        self.fan_noise.set(420.0 + 500.0 * self.fan.value, 0.6, fs);

        for o in out {
            let cranking = self.starter > 0.0;
            let target = if cranking {
                self.starter -= 1.0 / fs;
                190.0
            } else {
                p.rpm
            };
            let rpm = self.rpm.next(target, 0.035, fs);
            let load = self
                .load
                .next(if cranking { 0.0 } else { p.load }, 0.06, fs);
            let speed = (rpm / 2100.0).min(1.5);
            let dt = rpm / 120.0 / fs;
            self.cycle.step(rpm / 120.0, fs);

            // Fire in turn as the crank reaches each cylinder's angle.
            let i = self.cylinder;
            let angle = i as f32 / cylinders as f32 + self.timing[i] / cylinders as f32;
            let ahead = (self.cycle.0 - angle).rem_euclid(1.0);
            if ahead < 0.5 {
                self.cylinder = (i + 1) % cylinders;
                if !cranking {
                    let shot = self.strength[i] * self.rng.range(0.9, 1.1);
                    // Diesel knock is loudest unloaded and cold in the bore.
                    let knock = if diesel {
                        0.55 + 0.75 * load
                    } else {
                        0.12 + 0.3 * load
                    };
                    self.knock = shot * knock;
                    self.burst = 1.0;
                    self.pulse[0] += shot * (0.28 + 0.9 * load) / (0.035 * cylinders as f32);
                }
            }
            self.burst *= 1.0 - 1.0 / (0.00035 * fs);
            let kick = self.knock * self.burst * (0.35 + 0.9 * self.rng.white()) * 0.35;
            let mechanical = block.next(kick);

            // The pulse's length is fixed in crank angle.
            let k = (dt / 0.022).min(0.5);
            self.pulse[0] -= self.pulse[0] * k;
            self.pulse[1] += (self.pulse[0] - self.pulse[1]) * k;
            let raw = self.dc.high(self.pulse[1]);
            let pipe = self.muffler[0].band(raw) * 1.1
                + self.muffler[1].band(raw) * 0.8
                + self.muffler[2].band(raw) * (0.25 + 0.45 * load);
            let roar = self.rng.white() * self.pulse[1] * 0.05 * load;
            let exhaust = pipe + self.rumble.next(raw * 0.35 + roar);

            // The turbocharger lags the load.
            let boost = (load * 0.75 + 0.25) * speed;
            let turbo = self.turbo.follow(boost, 0.7, 0.45, fs);
            let whistle = if diesel {
                let wander = self.turbo_wander.next(self.rng.white());
                let hz = 480.0 + 1250.0 * turbo + 60.0 * wander;
                self.shaft.step(hz, fs);
                turbo * turbo * (0.035 * self.shaft.harmonic(1.0) + 0.05 * self.shaft.harmonic(3.0))
            } else {
                0.0
            };
            let breath = self.intake.band(self.rng.white()) * (0.05 + 0.4 * turbo * turbo);

            self.gears.step(rpm / 60.0 * 27.0, fs);
            let gear_train = self.gears.harmonic(1.0) * 0.018 * speed;

            let fan = self.fan.next(p.fan, 1.2, fs);
            self.fan_phase.step(fan_hz * 9.0, fs);
            let blades = self.fan_noise.band(self.rng.white()) * 0.8
                + self.fan_phase.harmonic(1.0) * 0.12
                + self.fan_phase.harmonic(2.0) * 0.05;

            let whir = if cranking {
                let sag = 1.0 - 0.18 * self.cycle.harmonic(cylinders as f32);
                self.shaft.step(610.0 * sag, fs);
                self.shaft.harmonic(1.0) * 0.25 + self.shaft.harmonic(2.0) * 0.12
            } else {
                0.0
            };

            // Combustion noise grows about 30 dB per tenfold speed.
            let effort = (0.25 + 0.75 * load) * (0.3 + 0.7 * speed);
            let gain = level(lerp(p.spl.0 + 3.0, p.spl.1 + 3.0, effort.min(1.0)));
            *o = gain * (exhaust * 0.55 + mechanical * 0.75 + breath + whistle + gear_train + whir)
                + level(p.spl.1 - 8.0) * fan * fan * blades;
        }
        block.settle();
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct GearboxParams {
    pub engine_rpm: f32,
    /// Turns per second of the propeller shaft.
    pub shaft: f32,
    /// 0 to 1.
    pub torque: f32,
    pub retarder: f32,
    pub gear: i8,
}

/// Planetary gears, the hydrodynamic retarder, and the drive axle.
pub struct Gearbox {
    rng: Rng,
    sun: Phase,
    axle: Phase,
    rotor: Phase,
    torque: Smooth,
    retarder: Smooth,
    shaft: Smooth,
    rpm: Smooth,
    oil: Svf,
    wander: LowPass,
    last_gear: i8,
    clunk: Option<Modes>,
}

impl Gearbox {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            sun: Phase::default(),
            axle: Phase::default(),
            rotor: Phase::default(),
            torque: Smooth::new(),
            retarder: Smooth::new(),
            shaft: Smooth::new(),
            rpm: Smooth::new(),
            oil: Svf::default(),
            wander: LowPass::default(),
            last_gear: 0,
            clunk: None,
        }
    }
}

impl Synth for Gearbox {
    type Params = GearboxParams;

    fn render(&mut self, p: &GearboxParams, out: &mut [f32], fs: f32) {
        let clunk = self
            .clunk
            .get_or_insert_with(|| Modes::new(&[(62.0, 0.12, 1.0), (145.0, 0.08, 0.5)], fs));
        let mut kick = 0.0;
        if p.gear != self.last_gear {
            // Drive engaging from rest jolts the driveline.
            let from_rest = self.last_gear == 0 || p.gear == 0;
            kick = if from_rest {
                0.5
            } else {
                0.12 + 0.2 * p.torque
            };
            self.last_gear = p.gear;
        }
        self.wander.set(9.0, fs);
        // Lower gears turn more meshes under load.
        let mesh = match p.gear {
            0 => 0.25,
            1 | -1 => 1.0,
            2 => 0.8,
            3 => 0.5,
            4 => 0.15,
            _ => 0.35,
        };
        let shaft_now = self.shaft.value;
        self.oil.set(180.0 + shaft_now * 14.0, 1.4, fs);
        for o in out {
            let shaft = self.shaft.next(p.shaft.abs(), 0.05, fs);
            let rpm = self.rpm.next(p.engine_rpm, 0.05, fs);
            let torque = self.torque.next(p.torque, 0.08, fs);
            let retarder = self.retarder.next(p.retarder, 0.12, fs);
            self.sun.step(rpm / 60.0 * 33.0, fs);
            self.axle.step(shaft * 9.0, fs);
            self.rotor.step(shaft * 32.0, fs);
            let wander = 1.0 + 4.0 * self.wander.next(self.rng.white());
            let whine = mesh
                * (0.2 + 0.8 * torque)
                * (self.sun.harmonic(1.0) + 0.35 * self.sun.harmonic(2.0));
            let turning = (shaft / 40.0).min(1.0);
            let hypoid = turning
                * (0.35 + torque + retarder)
                * (self.axle.harmonic(1.0)
                    + 0.5 * self.axle.harmonic(2.0)
                    + 0.2 * self.axle.harmonic(3.0));
            let moan = retarder
                * turning.sqrt()
                * wander
                * (self.oil.band(self.rng.white()) * 2.2
                    + 0.45 * self.rotor.harmonic(1.0)
                    + 0.2 * self.rotor.harmonic(2.0));
            *o = level(74.0) * whine
                + level(76.0) * hypoid
                + level(86.0) * moan
                + level(88.0) * clunk.next(kick);
            kick = 0.0;
        }
        clunk.settle();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Strength of one frequency.
    fn tone(samples: &[f32], hz: f32, fs: f32) -> f32 {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, x) in samples.iter().enumerate() {
            let turn = std::f32::consts::TAU * hz * i as f32 / fs;
            re += x * turn.cos();
            im += x * turn.sin();
        }
        re.hypot(im) / samples.len() as f32
    }

    #[test]
    fn fires_three_times_a_turn() {
        let fs = 48_000.0;
        let params = EngineParams {
            rpm: 1200.0,
            load: 0.8,
            fan: 0.0,
            cylinders: 6,
            kind: EngineKind::Diesel,
            spl: (80.0, 96.0),
        };
        let mut engine = Engine::new(5);
        let mut out = vec![0.0; 96_000];
        out.chunks_mut(128)
            .for_each(|b| engine.render(&params, b, fs));
        let settled = &out[48_000..];
        let firing = tone(settled, 60.0, fs);
        for other in [40.0, 50.0, 70.0, 80.0] {
            assert!(firing > 5.0 * tone(settled, other, fs), "{other} Hz");
        }
    }
}
