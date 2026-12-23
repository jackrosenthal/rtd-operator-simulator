//! Everything not attached to a vehicle the player hears up close: the city,
//! the weather, insects, and passing cars.

use super::Synth;
use super::engine::{Engine, EngineKind, EngineParams};
use super::tires::{TireParams, Tires};
use crate::dsp::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct CityParams {
    /// Traffic within a few blocks, 0 to 1.
    pub traffic: f32,
    /// Buildings, ventilation, and people, 0 to 1.
    pub urban: f32,
    pub wetness: f32,
}

/// Distant traffic and city hum.
pub struct City {
    rng: Rng,
    traffic: Smooth,
    urban: Smooth,
    low: [LowPass; 2],
    roll: Svf,
    far: Svf,
    hum: Phase,
    /// Swells as vehicles pass nearby streets.
    swell: Smooth,
    aim: f32,
    clock: f32,
}

impl City {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            traffic: Smooth::new(),
            urban: Smooth::new(),
            low: Default::default(),
            roll: Svf::default(),
            far: Svf::default(),
            hum: Phase::default(),
            swell: Smooth::at(0.5),
            aim: 0.5,
            clock: 0.0,
        }
    }
}

impl Synth for City {
    type Params = CityParams;

    fn render(&mut self, p: &CityParams, out: &mut [f32], fs: f32) {
        self.low[0].set(130.0, fs);
        self.low[1].set(260.0, fs);
        self.roll.set(620.0, 0.5, fs);
        self.far.set(3200.0, 0.5, fs);
        self.clock -= out.len() as f32 / fs;
        if self.clock < 0.0 {
            self.clock = self.rng.range(2.0, 7.0);
            self.aim = self.rng.range(0.2, 1.0);
        }
        for o in out {
            let traffic = self.traffic.next(p.traffic, 1.5, fs);
            let urban = self.urban.next(p.urban, 1.5, fs);
            let swell = self.swell.next(self.aim, 2.2, fs);
            let white = self.rng.white();
            let rumble = self.low[0].next(white);
            let rumble = self.low[1].next(rumble) * 7.0;
            let roll = self.roll.band(white) * (0.45 + 0.75 * swell);
            let hiss = self.far.band(white) * p.wetness * 0.5;
            self.hum.step(120.0, fs);
            let hum = self.hum.harmonic(1.0) + 0.4 * self.hum.harmonic(2.0);
            *o = level(43.0 + 21.0 * traffic) * (rumble + roll + hiss)
                + level(30.0 + 22.0 * urban) * (rumble + 0.12 * hum);
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WindParams {
    /// Meters per second past the listener or the body.
    pub speed: f32,
    pub gusts: f32,
}

pub struct Wind {
    rng: Rng,
    speed: Smooth,
    gust: Smooth,
    aim: f32,
    clock: f32,
    body: Svf,
    whistle: Svf,
}

impl Wind {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            speed: Smooth::new(),
            gust: Smooth::at(0.0),
            aim: 0.0,
            clock: 0.0,
            body: Svf::default(),
            whistle: Svf::default(),
        }
    }
}

impl Synth for Wind {
    type Params = WindParams;

    fn render(&mut self, p: &WindParams, out: &mut [f32], fs: f32) {
        self.clock -= out.len() as f32 / fs;
        if self.clock < 0.0 {
            self.clock = self.rng.range(0.6, 3.5);
            self.aim = self.rng.range(-0.6, 1.0) * p.gusts;
        }
        let v = self.speed.value * (1.0 + self.gust.value);
        self.body.set(140.0 + 22.0 * v, 0.6, fs);
        self.whistle.set(480.0 + 55.0 * v, 9.0, fs);
        for o in out {
            let v = self.speed.next(p.speed, 0.3, fs);
            let gust = self.gust.next(self.aim, 0.9, fs);
            let now = (v * (1.0 + gust)).max(0.0);
            let white = self.rng.white();
            // Aerodynamic noise grows with the cube of speed or faster.
            let force = (now / 20.0).powf(2.4);
            *o = level(80.0) * force * (self.body.band(white) * 1.6 + 0.10 * white)
                + level(70.0) * force * smoothstep(7.0, 16.0, now) * self.whistle.band(white);
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct RainParams {
    /// 0 to 1, drizzle to downpour.
    pub rate: f32,
    pub on: Shelter,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shelter {
    /// Falling on streets and leaves.
    #[default]
    Ground,
    /// Drumming on a metal roof, heard from below.
    Roof,
    Windshield,
}

pub struct Rain {
    rng: Rng,
    rate: Smooth,
    wash: Svf,
    fizz: Svf,
    drops: Option<(Shelter, Modes)>,
}

impl Rain {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            rate: Smooth::new(),
            wash: Svf::default(),
            fizz: Svf::default(),
            drops: None,
        }
    }
}

impl Synth for Rain {
    type Params = RainParams;

    fn render(&mut self, p: &RainParams, out: &mut [f32], fs: f32) {
        if p.rate <= 0.0 && self.rate.value < 1e-3 {
            out.fill(0.0);
            return;
        }
        if self.drops.as_ref().is_none_or(|d| d.0 != p.on) {
            let modes: &[(f32, f32, f32)] = match p.on {
                Shelter::Ground => &[(2600.0, 0.006, 1.0), (4800.0, 0.004, 0.8)],
                Shelter::Roof => &[
                    (240.0, 0.03, 0.7),
                    (520.0, 0.022, 1.0),
                    (1050.0, 0.014, 0.8),
                    (2300.0, 0.008, 0.4),
                ],
                Shelter::Windshield => &[
                    (900.0, 0.009, 1.0),
                    (2100.0, 0.006, 0.9),
                    (4300.0, 0.004, 0.5),
                ],
            };
            self.drops = Some((p.on, Modes::new(modes, fs)));
        }
        let Some((_, drops)) = &mut self.drops else {
            return;
        };
        let (wash, spl, mix, count) = match p.on {
            Shelter::Ground => (2900.0, 64.0, 1.0, 260.0),
            Shelter::Roof => (900.0, 68.0, 0.35, 420.0),
            Shelter::Windshield => (1700.0, 60.0, 0.2, 160.0),
        };
        self.wash.set(wash, 0.4, fs);
        self.fizz.set(6500.0, 0.5, fs);
        for o in out {
            let rate = self.rate.next(p.rate, 1.0, fs);
            // Big drops are rarer and hit harder.
            let kick = if self.rng.poisson(rate * count, fs) {
                self.rng.unit().powi(4) * 2.4 * (0.5 + 0.5 * rate)
            } else {
                0.0
            };
            let white = self.rng.white();
            let sheet = self.wash.band(white) + 0.5 * self.fizz.band(white);
            *o = level(spl) * (drops.next(kick) * 1.6 + mix * rate.powf(0.8) * sheet * 1.5);
        }
        drops.settle();
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CricketParams {
    /// 0 to 1.
    pub chorus: f32,
    pub celsius: f32,
}

/// Crickets chirp faster as the night warms.
pub struct Crickets {
    singers: [(f32, f32, Phase); 5],
    chorus: Smooth,
    trill: Phase,
    rng: Rng,
    bed: Svf,
}

impl Crickets {
    pub fn new(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        Self {
            singers: std::array::from_fn(|_| {
                (rng.range(4100.0, 4900.0), rng.unit(), Phase::default())
            }),
            chorus: Smooth::new(),
            trill: Phase::default(),
            rng,
            bed: Svf::default(),
        }
    }
}

impl Synth for Crickets {
    type Params = CricketParams;

    fn render(&mut self, p: &CricketParams, out: &mut [f32], fs: f32) {
        if p.chorus <= 0.0 && self.chorus.value < 1e-3 {
            out.fill(0.0);
            return;
        }
        // Dolbear's law for the snowy tree cricket.
        let chirps = ((p.celsius - 4.0) * 7.0 / 60.0).clamp(0.4, 4.0);
        self.bed.set(4500.0, 6.0, fs);
        for o in out {
            let chorus = self.chorus.next(p.chorus, 2.0, fs);
            self.trill.step(38.0, fs);
            let wing = (self.trill.0 * std::f32::consts::PI).sin().powi(2);
            let mut sum = 0.0;
            for (i, (hz, beat, tone)) in self.singers.iter_mut().enumerate() {
                *beat = (*beat + chirps * (1.0 + 0.03 * i as f32) / fs).fract();
                tone.step(*hz, fs);
                // Three pulses fill the first part of each beat.
                let on = smoothstep(0.0, 0.03, *beat) * smoothstep(0.32, 0.26, *beat);
                sum += on * wing * tone.harmonic(1.0) / (1.0 + i as f32 * 0.7);
            }
            let bed = self.bed.band(self.rng.white()) * 0.35;
            *o = level(52.0) * chorus * (sum + bed);
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CarParams {
    /// Meters per second.
    pub speed: f32,
    /// 0 to 1.
    pub throttle: f32,
    pub kind: CarKind,
    pub tires: TireParams,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CarKind {
    #[default]
    Car,
    Pickup,
    /// Semis, dump trucks, and other operators' buses.
    Truck,
    Electric,
}

/// A whole passing vehicle from one point.
pub struct Car {
    engine: Engine,
    tires: Tires,
    hum: Phase,
    scratch: Vec<f32>,
}

impl Car {
    pub fn new(seed: u32) -> Self {
        Self {
            engine: Engine::new(seed),
            tires: Tires::new(seed + 1),
            hum: Phase::default(),
            scratch: Vec::with_capacity(1024),
        }
    }
}

/// A plausible engine speed for a car, which nobody simulates in detail.
fn guess_rpm(kind: CarKind, speed: f32, throttle: f32) -> f32 {
    let (idle, shift, first) = match kind {
        CarKind::Truck => (650.0, 1650.0, 420.0),
        CarKind::Pickup => (620.0, 2300.0, 480.0),
        _ => (750.0, 2500.0, 520.0),
    };
    let shift = shift * (0.75 + 0.5 * throttle);
    // Each gear is about 0.7 of the one below.
    let mut rpm = speed * first;
    while rpm > shift {
        rpm *= 0.7;
    }
    rpm.max(idle)
}

impl Synth for Car {
    type Params = CarParams;

    fn render(&mut self, p: &CarParams, out: &mut [f32], fs: f32) {
        self.scratch.clear();
        self.scratch.resize(out.len(), 0.0);
        self.tires.render(
            &TireParams {
                speed: p.speed,
                ..p.tires
            },
            out,
            fs,
        );
        if p.kind == CarKind::Electric {
            // The pedestrian warning tone, below 30 km/h.
            let v = p.speed.abs();
            let warn = smoothstep(0.1, 0.5, v) * smoothstep(8.5, 7.0, v);
            for o in out.iter_mut() {
                self.hum.step(330.0 + 28.0 * v, fs);
                *o += level(56.0) * warn * (self.hum.harmonic(1.0) + 0.5 * self.hum.harmonic(1.5));
            }
            return;
        }
        let (cylinders, kind, spl) = match p.kind {
            CarKind::Truck => (6, EngineKind::Diesel, (76.0, 94.0)),
            CarKind::Pickup => (8, EngineKind::Gasoline, (62.0, 86.0)),
            _ => (4, EngineKind::Gasoline, (56.0, 80.0)),
        };
        let params = EngineParams {
            rpm: guess_rpm(p.kind, p.speed.abs(), p.throttle),
            load: p.throttle,
            fan: 0.0,
            cylinders,
            kind,
            spl,
        };
        self.engine.render(&params, &mut self.scratch, fs);
        for (o, e) in out.iter_mut().zip(&self.scratch) {
            *o += e;
        }
    }
}
