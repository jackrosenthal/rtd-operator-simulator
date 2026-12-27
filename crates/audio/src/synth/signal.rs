//! Horns, bells, alarms, and the turn signal's clicker.

use super::Synth;
use crate::dsp::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HornKind {
    /// Two electric disc horns.
    #[default]
    Bus,
    /// Light rail road horn.
    LightRail,
    /// Five-chime air horn on commuter trains.
    Chime,
    /// Another driver's horn.
    Car,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HornParams {
    pub kind: HornKind,
    pub on: bool,
}

pub struct Horn {
    rng: Rng,
    notes: [Phase; 5],
    lips: [Smooth; 5],
    valve: Smooth,
    bright: LowPass,
    air: Svf,
}

impl Horn {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            notes: Default::default(),
            lips: Default::default(),
            valve: Smooth::new(),
            bright: LowPass::default(),
            air: Svf::default(),
        }
    }
}

impl Synth for Horn {
    type Params = HornParams;

    fn render(&mut self, p: &HornParams, out: &mut [f32], fs: f32) {
        // The commuter horn is tuned like the common American five-chime
        // (D#4 F#4 G#4 B4 D#5).  The actual model on RTD's cars was not found.
        let (notes, attack, release, spl, bright): (&[f32], _, _, _, _) = match p.kind {
            HornKind::Bus => (&[415.0, 502.0], 0.012, 0.03, 104.0, 3800.0),
            HornKind::LightRail => (&[370.0, 466.0], 0.03, 0.06, 106.0, 3000.0),
            HornKind::Chime => (
                &[311.1, 370.0, 415.3, 493.9, 622.3],
                0.09,
                0.14,
                118.0,
                3200.0,
            ),
            HornKind::Car => (&[440.0, 523.0], 0.01, 0.03, 102.0, 4200.0),
        };
        if !p.on && self.valve.value < 1e-4 {
            out.fill(0.0);
            return;
        }
        self.bright.set(bright, fs);
        self.air.set(2600.0, 0.6, fs);
        let gain = level(spl) / (notes.len() as f32).sqrt();
        for o in out {
            let valve = self
                .valve
                .follow(if p.on { 1.0 } else { 0.0 }, attack, release, fs);
            let mut sum = 0.0;
            for (i, hz) in notes.iter().enumerate() {
                // Each horn speaks a moment after the last, and sags in pitch
                // as the air dies.
                let lip = self.lips[i].next(valve, 0.004 + 0.02 * i as f32 * attack / 0.09, fs);
                let bend = 1.0 - 0.035 * (1.0 - lip) * (attack / 0.09).min(1.0);
                self.notes[i].step(hz * bend, fs);
                let x = self.notes[i].harmonic(1.0);
                // A stiff diaphragm clips against its nozzle.
                let push = 1.0 + 5.0 * lip;
                sum += lip * ((x + 0.35) * push).tanh();
            }
            let air = self.air.band(self.rng.white())
                * valve
                * if p.kind == HornKind::Chime {
                    0.25
                } else {
                    0.03
                };
            *o = gain * (self.bright.next(sum) * 1.1 + air);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BellKind {
    /// Light rail gong, struck by an electric hammer.
    #[default]
    Gong,
    /// Commuter train bell.
    Train,
    /// Grade crossing.
    Crossing,
    /// 16th Street shuttle, and a bus's courtesy bell.
    Bus,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BellParams {
    pub kind: BellKind,
    pub on: bool,
}

/// A bell struck over and over while switched on.
pub struct Bell {
    rng: Rng,
    kind: Option<BellKind>,
    modes: Modes,
    until: f32,
    idle: bool,
}

impl Bell {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            kind: None,
            modes: Modes::default(),
            until: 0.0,
            idle: true,
        }
    }
}

/// Partials of a struck bell, over the strike note.
pub fn bell_modes(hz: f32, ring: f32) -> [(f32, f32, f32); 7] {
    [
        (hz * 0.5, ring, 0.25),
        (hz, ring * 0.8, 0.6),
        (hz * 1.004, ring * 0.7, 0.3),
        (hz * 1.52, ring * 0.45, 0.4),
        (hz * 2.02, ring * 0.35, 0.5),
        (hz * 2.71, ring * 0.22, 0.3),
        (hz * 4.13, ring * 0.12, 0.25),
    ]
}

impl Synth for Bell {
    type Params = BellParams;

    fn render(&mut self, p: &BellParams, out: &mut [f32], fs: f32) {
        let (hz, ring, period, spl) = match p.kind {
            BellKind::Gong => (870.0, 1.3, 0.42, 96.0),
            BellKind::Train => (760.0, 1.6, 0.30, 100.0),
            BellKind::Crossing => (1120.0, 0.7, 0.27, 98.0),
            BellKind::Bus => (1340.0, 1.1, 0.45, 86.0),
        };
        if self.kind != Some(p.kind) {
            self.kind = Some(p.kind);
            self.modes = Modes::new(&bell_modes(hz, ring), fs);
        }
        if p.on {
            self.idle = false;
        } else if self.idle {
            out.fill(0.0);
            return;
        } else {
            self.until = 0.0;
        }
        let gain = level(spl);
        let mut loudest = 0f32;
        for o in out {
            let mut kick = 0.0;
            if p.on {
                self.until -= 1.0 / fs;
                if self.until <= 0.0 {
                    self.until = period * self.rng.range(0.985, 1.015);
                    kick = self.rng.range(0.85, 1.1);
                }
            }
            let y = self.modes.next(kick);
            loudest = loudest.max(y.abs());
            *o = gain * y;
        }
        self.idle = !p.on && loudest < 1e-4;
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AlarmParams {
    /// Beeps, or 0 for silence.
    pub hz: f32,
    pub period: f32,
    /// Share of the period the tone sounds; 1 for a steady buzzer.
    pub duty: f32,
    pub spl: f32,
}

/// Kneeling, ramp, backup, low air, and door alarms.
pub struct Alarm {
    clock: Phase,
    tone: Phase,
    gate: Smooth,
    params: AlarmParams,
}

impl Alarm {
    pub fn new(_seed: u32) -> Self {
        Self {
            clock: Phase::default(),
            tone: Phase::default(),
            gate: Smooth::at(0.0),
            params: AlarmParams::default(),
        }
    }
}

impl Synth for Alarm {
    type Params = AlarmParams;

    fn render(&mut self, p: &AlarmParams, out: &mut [f32], fs: f32) {
        if p.hz > 0.0 {
            if self.params.hz <= 0.0 {
                self.clock.0 = 0.0;
            }
            self.params = *p;
        } else if self.gate.value < 1e-4 {
            self.params.hz = 0.0;
            out.fill(0.0);
            return;
        }
        let q = self.params;
        for o in out {
            self.clock.step(1.0 / q.period.max(0.01), fs);
            let on = p.hz > 0.0 && self.clock.0 < q.duty;
            let gate = self.gate.next(if on { 1.0 } else { 0.0 }, 0.002, fs);
            self.tone.step(q.hz, fs);
            let x = self.tone.harmonic(1.0)
                + 0.3 * self.tone.harmonic(3.0)
                + 0.12 * self.tone.harmonic(5.0);
            *o = level(q.spl) * gate * x * 1.3;
        }
    }
}

/// Seconds from one flash of the turn signals to the next.  The lamps are lit
/// for the first half.
pub const BLINK_PERIOD: f32 = 0.70;

#[derive(Clone, Copy, Debug, Default)]
pub struct ClickerParams {
    pub on: bool,
}

pub struct Clicker {
    clock: f32,
    lit: bool,
    click: Option<[Modes; 2]>,
}

impl Clicker {
    pub fn new(_seed: u32) -> Self {
        Self {
            clock: 0.0,
            lit: false,
            click: None,
        }
    }
}

impl Synth for Clicker {
    type Params = ClickerParams;

    fn render(&mut self, p: &ClickerParams, out: &mut [f32], fs: f32) {
        let [tick, tock] = self.click.get_or_insert_with(|| {
            [
                Modes::new(
                    &[
                        (1350.0, 0.012, 0.8),
                        (2900.0, 0.009, 1.0),
                        (4700.0, 0.006, 0.6),
                    ],
                    fs,
                ),
                Modes::new(
                    &[
                        (1020.0, 0.014, 0.9),
                        (2300.0, 0.010, 0.8),
                        (3900.0, 0.006, 0.4),
                    ],
                    fs,
                ),
            ]
        });
        if !p.on && !self.lit && tick.quiet() && tock.quiet() {
            self.clock = 0.0;
            out.fill(0.0);
            return;
        }
        for o in out {
            let mut kicks = [0.0, 0.0];
            let lit = p.on && (self.clock / BLINK_PERIOD).fract() < 0.5;
            self.clock = if p.on {
                (self.clock + 1.0 / fs) % (BLINK_PERIOD * 64.0)
            } else {
                0.0
            };
            if lit != self.lit {
                self.lit = lit;
                kicks[if lit { 0 } else { 1 }] = 1.0;
            }
            *o = level(72.0) * (tick.next(kicks[0]) + 0.8 * tock.next(kicks[1]));
        }
        tick.settle();
        tock.settle();
    }
}

/// The horn signal federal rules require at grade crossings: long, long,
/// short, long, with the last held until the train occupies the crossing.
#[derive(Clone, Copy, Debug, Default)]
pub struct CrossingSignal {
    clock: f32,
}

impl CrossingSignal {
    /// Whether to sound the horn.  Pass `active` until the front of the train
    /// is in the crossing.
    pub fn update(&mut self, active: bool, dt: f32) -> bool {
        if !active {
            self.clock = 0.0;
            return false;
        }
        let t = self.clock;
        self.clock += dt;
        // (start, end) of each blast but the last.
        let blasts = [(0.0, 3.2), (4.1, 7.3), (8.2, 9.2)];
        t >= 10.1 || blasts.iter().any(|b| (b.0..b.1).contains(&t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossing_signal_is_long_long_short_long() {
        let mut s = CrossingSignal::default();
        let dt = 0.05;
        let mut blasts: Vec<f32> = Vec::new();
        let mut was = false;
        for _ in 0..(15.0 / dt) as usize {
            let on = s.update(true, dt);
            if on && !was {
                blasts.push(0.0);
            }
            if on {
                *blasts.last_mut().unwrap() += dt;
            }
            was = on;
        }
        assert_eq!(blasts.len(), 4);
        assert!(blasts[0] > 3.0 && blasts[1] > 3.0 && blasts[2] < 1.5 && blasts[3] > 3.0);
        assert!(!s.update(false, dt));
    }
}
