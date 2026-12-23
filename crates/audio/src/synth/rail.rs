//! Steel wheels on steel rails, track brakes, and the pantograph.

use super::Synth;
use crate::dsp::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct TruckParams {
    pub speed: f32,
    /// 0 to 1: share of the way from straight track to the sharpest street
    /// curve.
    pub curve: f32,
    pub wetness: f32,
    /// Corrugation and flat spots, 0 to 1.
    pub roughness: f32,
    /// Track set in pavement, which damps the rails.
    pub embedded: bool,
    /// Meters between rail joints, or 0 for welded rail.
    pub joints: f32,
    /// Counts switches and crossings reached by the front of the car.
    pub switches: u32,
    /// Meters the truck's center sits behind the front of the car.
    pub offset: f32,
    pub wheelbase: f32,
    /// Magnetic track brakes, 0 to 1.
    pub track_brake: f32,
    pub sliding: bool,
    /// dB louder than a light rail truck.
    pub gain: f32,
}

/// One truck: two axles.
pub struct Truck {
    rng: Rng,
    speed: Smooth,
    curve: Smooth,
    travel: f32,
    /// Distances at which an axle meets a switch.
    hits: Vec<f32>,
    switches: Trigger,
    rumble: Svf,
    roll: Svf,
    ring: Svf,
    hum: Phase,
    joint: Option<Modes>,
    squeal: [Phase; 4],
    voice: [Smooth; 4],
    wants: [f32; 4],
    drift: LowPass,
    flange: Svf,
    brake: Smooth,
    grind: Svf,
    clamp: Option<Modes>,
    clamped: bool,
    flat: Phase,
}

/// Wheel resonances which squeal, in Hz.
const SQUEAL: [f32; 4] = [1130.0, 2060.0, 3340.0, 4870.0];

impl Truck {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            speed: Smooth::new(),
            curve: Smooth::new(),
            travel: 0.0,
            hits: Vec::with_capacity(16),
            switches: Trigger::default(),
            rumble: Svf::default(),
            roll: Svf::default(),
            ring: Svf::default(),
            hum: Phase::default(),
            joint: None,
            squeal: Default::default(),
            voice: Default::default(),
            wants: [0.0; 4],
            drift: LowPass::default(),
            flange: Svf::default(),
            brake: Smooth::new(),
            grind: Svf::default(),
            clamp: None,
            clamped: false,
            flat: Phase::default(),
        }
    }
}

impl Synth for Truck {
    type Params = TruckParams;

    fn render(&mut self, p: &TruckParams, out: &mut [f32], fs: f32) {
        let joint = self.joint.get_or_insert_with(|| {
            Modes::new(
                &[
                    (120.0, 0.07, 1.0),
                    (340.0, 0.05, 0.8),
                    (870.0, 0.06, 0.6),
                    (2100.0, 0.05, 0.25),
                ],
                fs,
            )
        });
        let clamp = self.clamp.get_or_insert_with(|| {
            Modes::new(
                &[(210.0, 0.08, 1.0), (640.0, 0.12, 0.7), (1700.0, 0.1, 0.4)],
                fs,
            )
        });
        let axles = [p.offset - p.wheelbase / 2.0, p.offset + p.wheelbase / 2.0];
        if self.switches.fired(p.switches) {
            // The points, and then the frog.
            for a in axles {
                for at in [0.0, 9.0] {
                    if self.hits.len() < self.hits.capacity() {
                        self.hits.push(self.travel + a + at);
                    }
                }
            }
        }
        let v = self.speed.value;
        self.rumble.set(95.0, 0.7, fs);
        self.roll.set(620.0 + 18.0 * v, 0.55, fs);
        self.ring.set(2100.0, 0.7, fs);
        self.flange.set(5200.0, 0.6, fs);
        self.grind.set(480.0 + 30.0 * v, 0.6, fs);
        self.drift.set(2.5, fs);
        // Each resonance sticks and slips on its own, a second or so at a time.
        let tight = self.curve.value * (1.0 - 0.85 * p.wetness) * smoothstep(0.8, 4.0, v);
        for (i, want) in self.wants.iter_mut().enumerate() {
            if self.rng.unit() < out.len() as f32 / fs * 2.2 {
                let odds = tight * [0.8, 0.9, 0.6, 0.35][i];
                *want = if self.rng.unit() < odds {
                    self.rng.range(0.3, 1.0)
                } else {
                    0.0
                };
            }
        }
        let damping = if p.embedded { 0.55 } else { 1.0 };

        let pace = (v / 15.0).powf(1.5);
        let rough = db(8.0 * p.roughness);
        let knock = (v / 12.0).min(1.6).powf(0.8);
        for o in out {
            let v = self.speed.next(p.speed.abs(), 0.06, fs);
            let curve = self.curve.next(p.curve, 0.2, fs);
            let before = self.travel;
            self.travel += v / fs;
            let mut kick = 0.0;
            for a in axles {
                if p.joints > 0.0 {
                    let slab = |x: f32| ((x - a) / p.joints).floor();
                    if slab(self.travel) != slab(before) {
                        kick += 0.7;
                    }
                }
            }
            self.hits.retain(|h| {
                let hit = *h <= self.travel;
                kick += if hit { 1.0 } else { 0.0 };
                !hit
            });
            let white = self.rng.white();
            self.hum.step(v / 0.045, fs);
            let rolling = self.rumble.band(white) * 0.6
                + self.roll.band(white) * damping
                + self.ring.band(white) * 0.4 * damping
                + self.hum.harmonic(1.0) * (0.06 + 0.35 * p.roughness);

            // A flat spot bangs once a turn.
            if self.flat.step(v / 2.26, fs) && p.roughness > 0.5 {
                kick += (p.roughness - 0.5) * 0.8;
            }

            let drift = 1.0 + 0.03 * self.drift.next(self.rng.white());
            let mut squeal = 0.0;
            for i in 0..4 {
                let amp = self.voice[i].follow(self.wants[i], 0.05, 0.12, fs);
                self.squeal[i].step(SQUEAL[i] * drift, fs);
                squeal +=
                    amp * (self.squeal[i].harmonic(1.0) + 0.15 * self.squeal[i].harmonic(2.0));
            }
            let rub = self.flange.band(white) * curve * (v / 8.0).min(1.0);

            let brake = self.brake.next(p.track_brake, 0.03, fs);
            let mut snap = 0.0;
            if (p.track_brake > 0.5) != self.clamped {
                self.clamped = !self.clamped;
                snap = if self.clamped { 1.0 } else { 0.4 };
            }
            let dragging = brake * (v / 3.0).min(1.0);
            let lock = if p.sliding { (v / 5.0).min(1.0) } else { 0.0 };
            let grinding = self.grind.band(white) * (dragging + 0.7 * lock) * 1.6;

            *o = db(p.gain)
                * (level(86.0) * pace * rough * rolling
                    + level(88.0) * knock * joint.next(kick)
                    + level(97.0) * squeal * 0.7
                    + level(82.0) * rub
                    + level(96.0) * grinding
                    + level(94.0) * clamp.next(snap));
        }
        joint.settle();
        clamp.settle();
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct PantographParams {
    pub speed: f32,
    /// Amperes, as a share of the most the car draws.
    pub current: f32,
    /// 0 to 1: frost or rain on the wire.
    pub ice: f32,
    /// Raised, with the wire live.
    pub live: bool,
}

/// The carbon strip sliding on the wire, and arcs where contact breaks.
pub struct Pantograph {
    rng: Rng,
    speed: Smooth,
    slide: Svf,
    arc: f32,
    buzz: Phase,
    crackle: Svf,
}

impl Pantograph {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            speed: Smooth::new(),
            slide: Svf::default(),
            arc: 0.0,
            buzz: Phase::default(),
            crackle: Svf::default(),
        }
    }
}

impl Synth for Pantograph {
    type Params = PantographParams;

    fn render(&mut self, p: &PantographParams, out: &mut [f32], fs: f32) {
        self.slide.set(1700.0, 0.6, fs);
        self.crackle.set(5200.0, 0.5, fs);
        for o in out {
            let v = self.speed.next(p.speed.abs(), 0.1, fs);
            let white = self.rng.white();
            let rate = (0.04 + 0.5 * p.ice) * v * (0.2 + p.current);
            if p.live && self.rng.poisson(rate.min(30.0), fs) {
                self.arc = self.rng.range(0.3, 1.0);
            }
            self.arc *= 1.0 - 1.0 / (0.045 * fs);
            self.buzz.step(120.0, fs);
            // Current reverses or ripples, so the arc restrikes at 120 Hz.
            let strike = 1.0 - self.buzz.0;
            let gate = if self.rng.unit() < 0.3 { 1.0 } else { 0.25 };
            *o = level(62.0) * (v / 15.0) * self.slide.band(white)
                + level(90.0) * self.arc * strike * gate * self.crackle.high(white);
        }
    }
}
