//! Luggage, skis, and boots: brief sounds of people handling things.  Every
//! rendering differs slightly, as repeated steps do.

use crate::dsp::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Foley {
    BagInBay,
    /// A bag set down in the aisle or on the curb.
    BagOnFloor,
    /// Skis and poles thrown into the bay.
    SkisInBay,
    /// A ski boot on the entry steps, which have metal edges.
    BootOnStep,
    /// A ski boot on the rubber floor of the aisle.
    BootInAisle,
}

/// One struck object: when, how hard, and its modes.
struct Hit(f32, f32, &'static [(f32, f32, f32)]);

const BAG: &[(f32, f32, f32)] = &[(72.0, 0.12, 1.0), (141.0, 0.09, 0.8), (260.0, 0.05, 0.4)];
const FLOOR: &[(f32, f32, f32)] = &[(95.0, 0.07, 1.0), (210.0, 0.05, 0.6), (480.0, 0.02, 0.3)];
const POLE: &[(f32, f32, f32)] = &[
    (1910.0, 0.22, 0.6),
    (3370.0, 0.2, 0.8),
    (5230.0, 0.14, 0.6),
    (8100.0, 0.08, 0.3),
];
const SKI: &[(f32, f32, f32)] = &[(310.0, 0.09, 1.0), (735.0, 0.06, 0.8), (1290.0, 0.04, 0.5)];
const BOOT_STEP: &[(f32, f32, f32)] = &[
    (108.0, 0.09, 1.0),
    (242.0, 0.07, 0.8),
    (790.0, 0.035, 0.7),
    (1660.0, 0.02, 0.4),
];
const BOOT_AISLE: &[(f32, f32, f32)] =
    &[(88.0, 0.07, 1.0), (185.0, 0.05, 0.7), (640.0, 0.02, 0.35)];
const BUCKLE: &[(f32, f32, f32)] = &[(4230.0, 0.09, 0.5), (6120.0, 0.07, 0.4)];

impl Foley {
    /// dB SPL of the peak at one meter.
    pub(crate) fn spl(self) -> f32 {
        match self {
            Foley::BagInBay => 95.0,
            Foley::BagOnFloor => 86.0,
            Foley::SkisInBay => 95.0,
            Foley::BootOnStep => 89.0,
            Foley::BootInAisle => 83.0,
        }
    }

    /// Whether the sound comes from outside the cabin when aboard.
    pub(crate) fn below_floor(self) -> bool {
        matches!(self, Foley::BagInBay | Foley::SkisInBay)
    }

    /// Samples with a peak of 1.
    pub(crate) fn render(self, seed: u32, fs: f32) -> Vec<f32> {
        let mut rng = Rng::new(seed);
        // (strength, start, decay, center) of the rubbing noise.
        let (seconds, hits, (rub, from, decay, hz)) = match self {
            Foley::BagInBay => (0.9, vec![Hit(0.0, 1.0, BAG)], (0.35, 0.05, 0.22, 420.0)),
            Foley::BagOnFloor => (0.5, vec![Hit(0.0, 1.0, FLOOR)], (0.2, 0.0, 0.06, 500.0)),
            Foley::SkisInBay => {
                let mut hits = vec![Hit(0.0, 0.9, SKI), Hit(0.03, 0.5, BAG)];
                for i in 0..9 {
                    let at = 0.02 + rng.unit().powi(2) * 0.75;
                    let strength = rng.range(0.15, 0.7) * (1.0 - at);
                    hits.push(Hit(at, strength, if i % 3 == 0 { SKI } else { POLE }));
                }
                (1.5, hits, (0.12, 0.1, 0.3, 900.0))
            }
            Foley::BootOnStep | Foley::BootInAisle => {
                let sole = if self == Foley::BootOnStep {
                    BOOT_STEP
                } else {
                    BOOT_AISLE
                };
                // The stiff sole lands heel first, and then slaps flat.
                let slap = rng.range(0.08, 0.13);
                let strength = rng.range(0.75, 1.0);
                let hits = vec![
                    Hit(0.0, strength, sole),
                    Hit(slap, 0.6 * strength, sole),
                    Hit(slap + 0.012, rng.range(0.05, 0.16), BUCKLE),
                ];
                (0.5, hits, (0.08, slap, 0.05, 1500.0))
            }
        };
        let n = (seconds * fs) as usize;
        let mut out = vec![0.0; n];
        for Hit(at, strength, modes) in hits {
            let shift = rng.range(0.93, 1.07);
            let modes: Vec<_> = modes
                .iter()
                .map(|m| (m.0 * shift, m.1, m.2 * rng.range(0.7, 1.0)))
                .collect();
            let mut m = Modes::new(&modes, fs);
            let start = (at * fs) as usize;
            for (i, o) in out[start..].iter_mut().enumerate() {
                // A contact of about a millisecond, softer than an impulse.
                let t = i as f32 / (0.0012 * fs);
                let push = if t < 1.0 {
                    (t * std::f32::consts::PI).sin()
                } else {
                    0.0
                };
                *o += strength * m.next(push * 0.06 * 48_000.0 / fs);
            }
        }
        let mut band = Svf::new(hz, 0.7, fs);
        let peak = out.iter().fold(0f32, |a, x| a.max(x.abs()));
        for (i, o) in out.iter_mut().enumerate() {
            let t = i as f32 / fs - from;
            let env = if t < 0.0 {
                0.0
            } else {
                (t / 0.01).min(1.0) * (-t / decay).exp()
            };
            *o += band.band(rng.white()) * rub * peak * env;
            *o *= smoothstep(1.0, 0.92, i as f32 / n as f32);
        }
        normalize(&mut out);
        out
    }
}
