//! Electric traction motors and their power electronics.

use super::Synth;
use crate::dsp::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct MotorParams {
    pub kind: Drive,
    /// Motor turns per second.
    pub speed: f32,
    /// Share of full tractive or dynamic braking effort, 0 to 1.
    pub effort: f32,
    /// The inverter is switching: held briefly at a stop, and off when coasting.
    pub active: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drive {
    /// Permanent-magnet hub or central motor on a bus.
    #[default]
    Bus,
    /// Three-phase induction motors on a 750 V light rail car.
    Inverter,
    /// DC motors behind a chopper: the SD-100.
    Chopper,
    /// Induction motors behind a transformer and converter, on 25 kV.
    Emu,
}

/// The inverter's pulses shake the motor's iron.  As the motor speeds up, the
/// pulse rate first runs free, and then locks to fewer and fewer pulses per
/// cycle, which sounds like changing gears.
pub struct Motor {
    rng: Rng,
    electrical: Phase,
    carrier: Phase,
    mesh: Phase,
    mains: Phase,
    speed: Smooth,
    effort: Smooth,
    on: Smooth,
    ratio: f32,
    blend: f32,
    casing: [Svf; 2],
    brushes: Svf,
}

impl Motor {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            electrical: Phase::default(),
            carrier: Phase::default(),
            mesh: Phase::default(),
            mains: Phase::default(),
            speed: Smooth::new(),
            effort: Smooth::new(),
            on: Smooth::new(),
            ratio: 0.0,
            blend: 1.0,
            casing: Default::default(),
            brushes: Svf::default(),
        }
    }
}

/// Pulses per electrical cycle, or 0 while the carrier runs free.
fn pulse_ratio(kind: Drive, hz: f32) -> f32 {
    let steps: &[(f32, f32)] = match kind {
        Drive::Inverter => &[
            (28.0, 0.0),
            (42.0, 27.0),
            (58.0, 15.0),
            (78.0, 9.0),
            (100.0, 5.0),
        ],
        Drive::Emu => &[(45.0, 0.0), (70.0, 15.0), (100.0, 9.0)],
        _ => return 0.0,
    };
    steps
        .iter()
        .find(|s| hz < s.0)
        .map_or(if kind == Drive::Emu { 5.0 } else { 3.0 }, |s| s.1)
}

impl Synth for Motor {
    type Params = MotorParams;

    fn render(&mut self, p: &MotorParams, out: &mut [f32], fs: f32) {
        let poles = match p.kind {
            Drive::Bus => 8.0,
            _ => 2.0,
        };
        let ratio = pulse_ratio(p.kind, p.speed.abs() * poles);
        if ratio != self.ratio {
            self.ratio = ratio;
            self.blend = 0.0;
        }
        let (free, body) = match p.kind {
            Drive::Bus => (4000.0, 1900.0),
            Drive::Inverter => (760.0, 850.0),
            Drive::Chopper => (400.0, 700.0),
            Drive::Emu => (1050.0, 1200.0),
        };
        self.casing[0].set(body, 0.9, fs);
        self.casing[1].set(body * 2.3, 1.2, fs);
        self.brushes.set(2600.0, 0.7, fs);
        for o in out {
            let speed = self.speed.next(p.speed.abs(), 0.04, fs);
            let effort = self.effort.next(p.effort, 0.07, fs);
            let on = self.on.next(if p.active { 1.0 } else { 0.0 }, 0.03, fs);
            self.blend = (self.blend + 1.0 / (0.03 * fs)).min(1.0);
            let fe = speed * poles;
            self.electrical.step(fe, fs);
            let hz = if ratio == 0.0 { free } else { ratio * fe };
            self.carrier.step(hz, fs);
            let (c, e) = (self.carrier.0, self.electrical.0);
            let tone = |x: f32| (x * std::f32::consts::TAU).sin();
            let turning = (speed / 45.0).min(1.4);

            let magnetic = match p.kind {
                Drive::Bus => {
                    // Slot orders dominate, over a faint switching whine.
                    0.5 * tone(e)
                        + 0.9 * tone(e * 3.0)
                        + 0.5 * tone(e * 6.0)
                        + 0.12 * (tone(c + 2.0 * e) + tone(c - 2.0 * e))
                }
                Drive::Chopper => 1.0 * tone(c) + 0.5 * tone(2.0 * c) + 0.25 * tone(3.0 * c),
                Drive::Inverter | Drive::Emu => {
                    let m = self.blend;
                    m * (0.9 * (tone(c - 2.0 * e) + tone(c + 2.0 * e))
                        + 0.5 * (tone(2.0 * c - e) + tone(2.0 * c + e))
                        + 0.25 * (tone(3.0 * c - 2.0 * e) + tone(3.0 * c + 2.0 * e)))
                        + 0.35 * tone(6.0 * e)
                }
            };
            let magnetic = magnetic * on * (0.18 + 0.82 * effort);
            let ringing = 0.5 * magnetic
                + self.casing[0].band(magnetic)
                + 0.6 * self.casing[1].band(magnetic);

            // Reduction gears.
            self.mesh.step(speed * 19.0, fs);
            let gears = turning
                * (0.4 + 0.6 * effort)
                * (self.mesh.harmonic(1.0) + 0.4 * self.mesh.harmonic(2.0));
            let brushes = if p.kind == Drive::Chopper {
                self.brushes.band(self.rng.white()) * turning * 0.7
            } else {
                0.0
            };
            // Transformer and converter hum.
            self.mains.step(120.0, fs);
            let hum = if p.kind == Drive::Emu {
                self.mains.harmonic(1.0)
                    + 0.5 * self.mains.harmonic(2.0)
                    + 0.2 * self.mains.harmonic(5.0)
            } else {
                0.0
            };
            let (electric, mechanical) = match p.kind {
                Drive::Bus => (level(70.0) * (0.3 + turning), level(72.0)),
                Drive::Chopper => (level(74.0), level(80.0)),
                _ => (level(80.0), level(80.0)),
            };
            *o = electric * ringing + mechanical * (gears + brushes) + level(66.0) * hum;
        }
    }
}
