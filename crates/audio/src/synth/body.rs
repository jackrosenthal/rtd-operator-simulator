//! The bus or rail car body: doors, ramp, wipers, ventilation, and rattles.

use super::Synth;
use crate::dsp::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct MoverParams {
    pub kind: Mover,
    /// 0 closed or stowed, to 1 open.
    pub position: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mover {
    /// Air-powered bus door.
    #[default]
    AirDoor,
    /// Motor-driven rail car door.
    ElectricDoor,
    Ramp,
    /// Luggage bay door, lifted by hand on gas struts.
    BayDoor,
}

/// A door or ramp: its actuator, and the knocks at each end of travel.
pub struct Panel {
    rng: Rng,
    last: Option<f32>,
    speed: Smooth,
    moving: Smooth,
    motor: Phase,
    air: Svf,
    slide: Svf,
    knock: Option<(Mover, Modes)>,
    exhaust: Hiss,
}

impl Panel {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            last: None,
            speed: Smooth::new(),
            moving: Smooth::new(),
            motor: Phase::default(),
            air: Svf::default(),
            slide: Svf::default(),
            knock: None,
            exhaust: Hiss::new(seed + 9),
        }
    }
}

impl Synth for Panel {
    type Params = MoverParams;

    fn render(&mut self, p: &MoverParams, out: &mut [f32], fs: f32) {
        if self.knock.as_ref().is_none_or(|k| k.0 != p.kind) {
            let modes: &[(f32, f32, f32)] = match p.kind {
                Mover::AirDoor => &[
                    (92.0, 0.09, 1.0),
                    (230.0, 0.06, 0.8),
                    (610.0, 0.05, 0.4),
                    (1700.0, 0.03, 0.25),
                ],
                Mover::ElectricDoor => {
                    &[(120.0, 0.06, 1.0), (480.0, 0.04, 0.7), (1250.0, 0.04, 0.5)]
                }
                Mover::Ramp => &[
                    (75.0, 0.12, 1.0),
                    (310.0, 0.16, 0.9),
                    (770.0, 0.22, 0.7),
                    (1890.0, 0.15, 0.4),
                ],
                Mover::BayDoor => &[
                    (62.0, 0.32, 1.0),
                    (118.0, 0.28, 0.9),
                    (193.0, 0.22, 0.7),
                    (345.0, 0.15, 0.5),
                    (620.0, 0.06, 0.5),
                    (1850.0, 0.04, 0.45),
                    (3400.0, 0.02, 0.3),
                ],
            };
            self.knock = Some((p.kind, Modes::new(modes, fs)));
        }
        let Some((_, knock)) = &mut self.knock else {
            return;
        };
        let last = self.last.replace(p.position).unwrap_or(p.position);
        let seconds = out.len() as f32 / fs;
        let velocity = self
            .speed
            .next((p.position - last) / seconds, 0.05, 1.0 / seconds);
        let resting = last == p.position && self.moving.value < 1e-4;
        if resting && self.exhaust.pressure == 0.0 && knock.quiet() {
            out.fill(0.0);
            return;
        }
        let mut kick = 0.0;
        if last != p.position {
            if p.position <= 0.0 {
                // A bay door drops shut; the others are driven.
                kick = if p.kind == Mover::BayDoor { 3.0 } else { 1.0 };
                self.exhaust.pressure = 0.5;
            } else if p.position >= 1.0 {
                kick = 0.6;
            } else if last <= 0.0 {
                kick = 0.45;
                self.exhaust.pressure = 0.8;
            }
        }
        let rate = velocity.abs().min(2.0);
        self.air.set(3100.0, 0.7, fs);
        self.slide.set(700.0, 0.6, fs);
        self.exhaust.tune(0.25, fs);
        for o in out {
            let moving = self
                .moving
                .next(if rate > 0.02 { 1.0 } else { 0.0 }, 0.03, fs);
            let white = self.rng.white();
            let rub = self.slide.band(white) * moving * rate.min(1.0);
            let drive = match p.kind {
                Mover::AirDoor => {
                    level(72.0) * self.air.band(white) * moving
                        + level(82.0) * self.exhaust.next(0.16, fs)
                }
                Mover::ElectricDoor => {
                    self.motor.step(140.0 + 420.0 * rate, fs);
                    level(68.0)
                        * moving
                        * (self.motor.harmonic(1.0) + 0.5 * self.motor.harmonic(3.0))
                }
                Mover::Ramp => {
                    self.motor.step(165.0 + 60.0 * rate, fs);
                    level(74.0)
                        * moving
                        * (self.motor.harmonic(1.0)
                            + 0.6 * self.motor.harmonic(2.0)
                            + 0.4 * self.motor.harmonic(5.0)
                            + 0.3 * white)
                }
                Mover::BayDoor => level(64.0) * moving * self.air.band(white),
            };
            *o = drive + level(66.0) * rub + level(88.0) * knock.next(kick);
            kick = 0.0;
        }
        knock.settle();
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FanParams {
    /// 0 to 1.
    pub speed: f32,
    /// Refrigerant compressor running.
    pub cooling: bool,
    /// dB SPL at one meter, at full speed.
    pub spl: f32,
    /// Blade passes per second at full speed.
    pub pitch: f32,
}

/// Heating, ventilation, and air conditioning.
pub struct Fan {
    rng: Rng,
    speed: Smooth,
    cooling: Smooth,
    blades: Phase,
    hum: Phase,
    flow: LowPass,
    duct: Svf,
}

impl Fan {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            speed: Smooth::new(),
            cooling: Smooth::new(),
            blades: Phase::default(),
            hum: Phase::default(),
            flow: LowPass::default(),
            duct: Svf::default(),
        }
    }
}

impl Synth for Fan {
    type Params = FanParams;

    fn render(&mut self, p: &FanParams, out: &mut [f32], fs: f32) {
        self.flow.set(650.0 + 900.0 * self.speed.value, fs);
        self.duct.set(240.0, 0.9, fs);
        for o in out {
            let speed = self.speed.next(p.speed, 0.8, fs);
            let cooling = self
                .cooling
                .next(if p.cooling { 1.0 } else { 0.0 }, 0.3, fs);
            let white = self.rng.white();
            self.blades.step(p.pitch * (0.3 + 0.7 * speed), fs);
            self.hum.step(118.0, fs);
            let air = self.flow.next(white) * 2.2 + self.duct.band(white) * 0.9;
            let tone = self.blades.harmonic(1.0) * 0.10 + self.blades.harmonic(2.0) * 0.04;
            let motor = cooling * (self.hum.harmonic(1.0) + 0.5 * self.hum.harmonic(2.0)) * 0.22;
            *o = level(p.spl) * (speed.powf(1.7) * (air + tone) + motor);
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RattleParams {
    /// How fast the suspension moves, in meters per second.
    pub shake: f32,
    /// Engine turning speed, which buzzes loose panels at idle.
    pub rpm: f32,
    /// Body twist: the rate the body leans, in m/s^3 of lateral jerk.
    pub twist: f32,
    pub occupancy: f32,
    /// Older, looser bodies: 0 to 1.
    pub age: f32,
}

/// Windows, seat frames, grab rails, and trim.
pub struct Rattle {
    rng: Rng,
    shake: Smooth,
    window: Option<Modes>,
    rail: Option<Modes>,
    trim: Svf,
    buzz: Phase,
    squeak: Phase,
    creak: f32,
    pitch: f32,
}

impl Rattle {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            shake: Smooth::new(),
            window: None,
            rail: None,
            trim: Svf::default(),
            buzz: Phase::default(),
            squeak: Phase::default(),
            creak: 0.0,
            pitch: 0.0,
        }
    }
}

impl Synth for Rattle {
    type Params = RattleParams;

    fn render(&mut self, p: &RattleParams, out: &mut [f32], fs: f32) {
        let window = self.window.get_or_insert_with(|| {
            Modes::new(
                &[
                    (170.0, 0.05, 0.8),
                    (420.0, 0.03, 1.0),
                    (980.0, 0.02, 0.8),
                    (2300.0, 0.012, 0.5),
                ],
                fs,
            )
        });
        let rail = self.rail.get_or_insert_with(|| {
            Modes::new(
                &[
                    (1350.0, 0.10, 0.6),
                    (2870.0, 0.08, 0.5),
                    (4400.0, 0.05, 0.3),
                ],
                fs,
            )
        });
        self.trim.set(1500.0, 0.8, fs);
        let loose = 0.4 + 0.6 * p.age;
        // Firing at 35 Hz sits on the panels' resonance.
        let idle_buzz = if p.rpm > 300.0 {
            (-((p.rpm - 690.0) / 90.0).powi(2)).exp()
                + 0.5 * (-((p.rpm - 1130.0) / 70.0).powi(2)).exp()
        } else {
            0.0
        };
        for o in out {
            let shake = self.shake.follow(p.shake.abs(), 0.004, 0.09, fs);
            let hard = (shake * 6.0).min(1.6);
            let kick = |rng: &mut Rng, rate: f32| {
                if rng.poisson(rate, fs) {
                    rng.white()
                } else {
                    0.0
                }
            };
            let glass = kick(&mut self.rng, hard * hard * 160.0) * hard;
            let metal = kick(&mut self.rng, hard * hard * 26.0) * hard;
            if self
                .rng
                .poisson((shake * 1.6 + p.twist.abs() * 0.1) * loose, fs)
                && self.creak < 0.02
            {
                self.creak = self.rng.range(0.3, 1.0);
                self.pitch = self.rng.range(620.0, 1700.0);
            }
            self.creak *= 1.0 - 1.0 / (0.07 * fs);
            self.squeak.step(self.pitch * (0.85 + 0.3 * self.creak), fs);
            let squeak = self.creak * (self.squeak.harmonic(1.0) + 0.5 * self.squeak.harmonic(2.0));
            self.buzz.step(p.rpm / 20.0, fs);
            let chatter = (self.buzz.0 * std::f32::consts::TAU).sin().max(0.0).powi(6);
            let buzz = self.trim.band(self.rng.white()) * chatter * idle_buzz;
            // Riders soak up sound.
            let full = db(-4.0 * p.occupancy);
            *o = full
                * (level(74.0) * loose * (window.next(glass) + 0.5 * rail.next(metal))
                    + level(56.0) * squeak * loose
                    + level(62.0) * buzz * loose);
        }
        window.settle();
        rail.settle();
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WiperParams {
    /// Sweeps per second, each way; 0 parks the blades.
    pub rate: f32,
    /// Seconds between wipes.
    pub pause: f32,
    /// 0 dry to 1 streaming.
    pub water: f32,
}

pub struct Wiper {
    rng: Rng,
    sweep: f32,
    wait: f32,
    reverse: bool,
    motor: Phase,
    running: Smooth,
    swish: Svf,
    chatter: Phase,
    slap: Option<Modes>,
}

impl Wiper {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            sweep: 0.0,
            wait: 0.0,
            reverse: false,
            motor: Phase::default(),
            running: Smooth::new(),
            swish: Svf::default(),
            chatter: Phase::default(),
            slap: None,
        }
    }
}

impl Synth for Wiper {
    type Params = WiperParams;

    fn render(&mut self, p: &WiperParams, out: &mut [f32], fs: f32) {
        let slap = self
            .slap
            .get_or_insert_with(|| Modes::new(&[(140.0, 0.04, 1.0), (420.0, 0.02, 0.6)], fs));
        let parked = self.sweep <= 0.0 && p.rate <= 0.0;
        if parked && self.running.value < 1e-4 && slap.quiet() {
            out.fill(0.0);
            return;
        }
        for o in out {
            let mut kick = 0.0;
            let parked = self.sweep <= 0.0 && !self.reverse;
            let moving = if parked && (p.rate <= 0.0 || self.wait > 0.0) {
                self.wait -= 1.0 / fs;
                false
            } else {
                // Finish the wipe at a slow pace after switching off.
                let step = p.rate.max(0.7) / fs;
                self.sweep += if self.reverse { -step } else { step };
                if self.sweep >= 1.0 || self.sweep <= 0.0 {
                    kick = 0.5;
                    if self.reverse {
                        self.wait = p.pause;
                    }
                    self.reverse = self.sweep >= 1.0;
                    self.sweep = self.sweep.clamp(0.0, 1.0);
                }
                true
            };
            let running = self.running.next(if moving { 1.0 } else { 0.0 }, 0.04, fs);
            // Blades move fastest in midsweep.
            let pace = (self.sweep * std::f32::consts::PI).sin() * running;
            self.motor.step(92.0 + 46.0 * p.rate, fs);
            let hum = self.motor.harmonic(1.0)
                + 0.6 * self.motor.harmonic(3.0)
                + 0.3 * self.motor.harmonic(7.0);
            self.swish.set(1500.0 + 1400.0 * pace, 0.8, fs);
            let water = self.swish.band(self.rng.white()) * pace * (0.35 + 0.65 * p.water);
            self.chatter.step(310.0 + 130.0 * pace, fs);
            let dry = smoothstep(0.35, 0.0, p.water) * pace * self.chatter.harmonic(1.0) * 0.5;
            *o = level(56.0) * running * hum
                + level(66.0) * (water + dry)
                + level(74.0) * slap.next(kick);
        }
        slap.settle();
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CasterParams {
    /// Meters per second.
    pub speed: f32,
}

/// A suitcase's small hard wheels on concrete or tile.
pub struct Casters {
    rng: Rng,
    speed: Smooth,
    wheel: Phase,
    joint: Phase,
    /// Seconds until the second pair of wheels meets the joint.
    second: f32,
    rumble: Svf,
    shell: Option<Modes>,
}

impl Casters {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            speed: Smooth::new(),
            wheel: Phase::default(),
            joint: Phase(seed as f32 * 0.31 % 1.0),
            second: 0.0,
            rumble: Svf::default(),
            shell: None,
        }
    }
}

impl Synth for Casters {
    type Params = CasterParams;

    fn render(&mut self, p: &CasterParams, out: &mut [f32], fs: f32) {
        // The hollow case amplifies its wheels.
        let shell = self.shell.get_or_insert_with(|| {
            Modes::new(
                &[
                    (190.0, 0.05, 1.0),
                    (460.0, 0.04, 0.9),
                    (980.0, 0.025, 0.6),
                    (2300.0, 0.012, 0.4),
                ],
                fs,
            )
        });
        self.rumble.set(420.0 + 260.0 * self.speed.value, 0.6, fs);
        for o in out {
            let v = self.speed.next(p.speed.abs(), 0.08, fs);
            let white = self.rng.white();
            self.wheel.step(v / 0.157, fs);
            let mut kick = 0.0;
            if self.joint.step(v / 1.5, fs) {
                kick = 1.0;
                self.second = 0.24 / v.max(0.2);
            }
            if self.second > 0.0 {
                self.second -= 1.0 / fs;
                if self.second <= 0.0 {
                    kick = 0.7;
                }
            }
            let grit = if self.rng.poisson(v * 60.0, fs) {
                white * 0.35
            } else {
                0.0
            };
            let roll = self.rumble.band(white) * (1.0 + 0.4 * self.wheel.harmonic(1.0));
            let pace = (v / 1.3).min(2.0);
            *o = level(72.0) * pace * (roll + 0.4 * shell.next(grit + kick * 1.6) * 2.0);
        }
        shell.settle();
    }
}
