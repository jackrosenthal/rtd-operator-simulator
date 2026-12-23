//! The compressed air system.

use super::Synth;
use crate::dsp::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct AirParams {
    pub compressor: bool,
    /// Strokes per second.
    pub strokes: f32,
    /// Counts dryer purges.
    pub purges: u32,
    /// Counts settings and releases of the parking brake.
    pub park_set: u32,
    pub park_released: u32,
    /// Service brake application, 0 to 1.
    pub brake: f32,
    /// Antilock braking is cycling the modulator valves.
    pub abs: bool,
    /// Speed of the kneeling system: positive while exhausting, and negative
    /// while refilling.
    pub kneel: f32,
}

pub struct Air {
    rng: Rng,
    stroke: Phase,
    pumping: Smooth,
    head: Option<Modes>,
    valve: Svf,
    purges: Trigger,
    purge: Hiss,
    park_set: Trigger,
    park_released: Trigger,
    park: Hiss,
    pop: Option<Modes>,
    brake: f32,
    service: Hiss,
    modulator: Phase,
    apply: Svf,
    applying: Smooth,
    kneeling: Smooth,
    kneel_out: Svf,
}

impl Air {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            stroke: Phase::default(),
            pumping: Smooth::new(),
            head: None,
            valve: Svf::default(),
            purges: Trigger::default(),
            purge: Hiss::new(seed + 1),
            park_set: Trigger::default(),
            park_released: Trigger::default(),
            park: Hiss::new(seed + 2),
            pop: None,
            brake: 0.0,
            service: Hiss::new(seed + 3),
            modulator: Phase::default(),
            apply: Svf::default(),
            applying: Smooth::new(),
            kneeling: Smooth::new(),
            kneel_out: Svf::default(),
        }
    }
}

impl Synth for Air {
    type Params = AirParams;

    fn render(&mut self, p: &AirParams, out: &mut [f32], fs: f32) {
        let head = self.head.get_or_insert_with(|| {
            Modes::new(
                &[(180.0, 0.03, 1.0), (430.0, 0.02, 0.8), (1150.0, 0.01, 0.5)],
                fs,
            )
        });
        let pop = self.pop.get_or_insert_with(|| {
            Modes::new(
                &[(130.0, 0.05, 1.0), (390.0, 0.03, 0.8), (1500.0, 0.012, 0.6)],
                fs,
            )
        });
        let mut kick = 0.0;
        if self.purges.fired(p.purges) {
            self.purge.pressure = 1.0;
            kick = 0.6;
        }
        if self.park_set.fired(p.park_set) {
            self.park.pressure = 1.0;
            kick = 1.0;
        }
        if self.park_released.fired(p.park_released) {
            self.park.pressure = self.park.pressure.max(0.3);
            kick = 0.7;
        }
        // The quick-release valves dump whatever the pedal gives back.
        let change = p.brake - self.brake;
        self.brake = p.brake;
        if change < 0.0 {
            self.service.pressure = (self.service.pressure - change * 1.1).min(1.0);
        }
        let block = out.len() as f32 / fs;
        let rush = (change.max(0.0) / block * 0.4).min(1.0);
        self.purge.tune(0.8, fs);
        self.park.tune(0.6, fs);
        self.service.tune(0.35, fs);
        self.apply.set(3800.0, 0.8, fs);
        self.valve.set(2400.0, 0.7, fs);
        self.kneel_out
            .set(if p.kneel > 0.0 { 2300.0 } else { 3600.0 }, 0.6, fs);

        for o in out {
            // Heavy vehicles cycle a few times a second, each a chuff of air.
            if p.abs && self.modulator.step(4.6, fs) {
                self.service.pressure = 0.75;
                kick = 0.22;
            }
            let pumping = self
                .pumping
                .next(if p.compressor { 1.0 } else { 0.0 }, 0.08, fs);
            let hit = self.stroke.step(p.strokes, fs) && pumping > 0.01;
            let knock = if hit {
                self.rng.range(0.8, 1.1) * pumping
            } else {
                0.0
            };
            let suck = (1.0 - self.stroke.0).powi(3) * pumping * self.valve.band(self.rng.white());
            let applying = self.applying.next(rush, 0.03, fs);
            let kneeling = self.kneeling.next(p.kneel.abs().min(1.0), 0.05, fs);
            let white = self.rng.white();
            *o = level(78.0) * (head.next(knock) * 0.8 + suck * 0.4)
                + level(100.0) * self.purge.next(0.42, fs)
                + level(97.0) * self.park.next(0.24, fs)
                + level(96.0) * pop.next(kick)
                + level(86.0) * self.service.next(0.2, fs)
                + level(68.0) * applying * self.apply.band(white)
                + level(77.0) * kneeling * self.kneel_out.band(white);
            kick = 0.0;
        }
        head.settle();
        pop.settle();
    }
}
