//! Tires on pavement.

use super::Synth;
use crate::dsp::*;

#[derive(Clone, Copy, Debug, Default)]
pub struct TireParams {
    /// Meters per second.
    pub speed: f32,
    pub surface: Pavement,
    /// 0 dry to 1 standing water.
    pub wetness: f32,
    /// 0 new pavement to 1 broken.
    pub roughness: f32,
    /// 0 to 1: sliding, from hard cornering or locked wheels.
    pub slip: f32,
    /// Speed of the tread over the ground, in meters per second: positive for
    /// a spinning wheel, and negative for a locked one.
    pub spin: f32,
    /// Meters between pavement joints, or 0 without joints.
    pub joints: f32,
    /// Meters the axle sits behind the vehicle's first axle.
    pub offset: f32,
    /// dB louder than one bus axle.
    pub gain: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pavement {
    #[default]
    Asphalt,
    Concrete,
    Pavers,
    Gravel,
    PackedSnow,
    Slush,
    Ice,
    /// Traction sand or gravel over pavement or ice.
    Sanded,
}

/// Levels are dB relative to asphalt.
struct Texture {
    low: f32,
    roar: f32,
    /// Center of the tread roar.
    hz: f32,
    /// Loose grains struck per meter.
    grains: f32,
    grain_level: f32,
    /// Rubber shrieks on pavement, and only scrapes on snow and ice.
    grip: f32,
    /// Water, or slush, thrown up beyond what the weather leaves.
    splash: f32,
}

impl Pavement {
    fn texture(self) -> Texture {
        let paved = Texture {
            low: 0.0,
            roar: 0.0,
            hz: 850.0,
            grains: 0.0,
            grain_level: 0.0,
            grip: 1.0,
            splash: 0.0,
        };
        match self {
            Pavement::Asphalt => paved,
            Pavement::Concrete => Texture {
                low: 1.0,
                roar: 3.5,
                hz: 1050.0,
                ..paved
            },
            Pavement::Pavers => Texture {
                low: 8.0,
                roar: 4.0,
                hz: 560.0,
                ..paved
            },
            Pavement::Gravel => Texture {
                low: 6.0,
                roar: 2.0,
                hz: 700.0,
                grains: 90.0,
                grain_level: 80.0,
                grip: 0.1,
                ..paved
            },
            // Crushed crystals creak, and swallow the roar.
            Pavement::PackedSnow => Texture {
                low: 1.0,
                roar: -9.0,
                hz: 430.0,
                grains: 140.0,
                grain_level: 73.0,
                grip: 0.0,
                ..paved
            },
            Pavement::Slush => Texture {
                low: 3.0,
                roar: -5.0,
                hz: 480.0,
                grains: 22.0,
                grain_level: 78.0,
                grip: 0.0,
                splash: 1.6,
            },
            Pavement::Ice => Texture {
                low: -6.0,
                roar: -11.0,
                hz: 1300.0,
                grains: 14.0,
                grain_level: 66.0,
                grip: 0.0,
                ..paved
            },
            Pavement::Sanded => Texture {
                low: 1.0,
                roar: 0.0,
                hz: 900.0,
                grains: 260.0,
                grain_level: 74.0,
                grip: 0.25,
                ..paved
            },
        }
    }

    /// Resonances of one grain under the tread, or against the wheel well.
    fn grain(self) -> &'static [(f32, f32, f32)] {
        match self {
            Pavement::PackedSnow => &[
                (540.0, 0.014, 1.0),
                (1150.0, 0.012, 0.7),
                (2300.0, 0.006, 0.35),
            ],
            // Lumps hit the wheel wells.
            Pavement::Slush => &[(130.0, 0.035, 1.0), (340.0, 0.025, 0.8), (900.0, 0.01, 0.4)],
            Pavement::Ice => &[(2100.0, 0.008, 1.0), (4700.0, 0.006, 0.8)],
            Pavement::Sanded => &[
                (3100.0, 0.004, 1.0),
                (5600.0, 0.003, 0.9),
                (8200.0, 0.002, 0.6),
            ],
            _ => &[
                (850.0, 0.006, 0.8),
                (1900.0, 0.004, 1.0),
                (3700.0, 0.003, 0.7),
            ],
        }
    }
}

pub struct Tires {
    rng: Rng,
    speed: Smooth,
    slip: Smooth,
    wet: Smooth,
    tread: Phase,
    travel: f32,
    rumble: Svf,
    roar: Svf,
    air: Svf,
    spray: Svf,
    squeal: [Svf; 2],
    pitch: LowPass,
    thump: Option<Modes>,
    grains: Option<(Pavement, Modes)>,
    spin: Smooth,
    scrape: Svf,
}

impl Tires {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            speed: Smooth::new(),
            slip: Smooth::new(),
            wet: Smooth::new(),
            tread: Phase(seed as f32 * 0.37 % 1.0),
            travel: 0.0,
            rumble: Svf::default(),
            roar: Svf::default(),
            air: Svf::default(),
            spray: Svf::default(),
            squeal: Default::default(),
            pitch: LowPass::default(),
            thump: None,
            grains: None,
            spin: Smooth::new(),
            scrape: Svf::default(),
        }
    }
}

impl Synth for Tires {
    type Params = TireParams;

    fn render(&mut self, p: &TireParams, out: &mut [f32], fs: f32) {
        let thump = self.thump.get_or_insert_with(|| {
            Modes::new(
                &[(58.0, 0.09, 1.0), (96.0, 0.07, 0.7), (210.0, 0.03, 0.35)],
                fs,
            )
        });
        if self.grains.as_ref().is_none_or(|g| g.0 != p.surface) {
            self.grains = Some((p.surface, Modes::new(p.surface.grain(), fs)));
        }
        let grains = &mut self.grains.as_mut().expect("just set").1;
        let v = self.speed.value;
        let t = p.surface.texture();
        self.rumble.set(70.0 + 2.0 * v, 0.8, fs);
        self.roar.set(t.hz + 8.0 * v, 0.75, fs);
        self.air.set(2400.0, 0.5, fs);
        self.spray
            .set(if t.splash > 0.0 { 1900.0 } else { 4200.0 }, 0.5, fs);
        self.scrape
            .set(420.0 + 45.0 * self.spin.value.abs(), 1.1, fs);
        self.pitch.set(5.0, fs);
        let wobble = self.pitch.value();
        let squeal_hz = 760.0 * (1.0 + 0.8 * wobble);
        self.squeal[0].set(squeal_hz, 14.0, fs);
        self.squeal[1].set(squeal_hz * 2.02, 14.0, fs);

        let slabs = p.joints > 0.0;
        // 30 dB per tenfold speed, from the usual pass-by measurements.
        let pace = (v / 14.0).powf(1.5);
        let (low_gain, roar_gain) = (db(t.low + 6.0 * p.roughness), db(t.roar));
        let gain = db(p.gain);
        let [pave, bump, grain, shriek, scuff] =
            [80.0, 84.0, t.grain_level, 92.0, 82.0].map(|spl| gain * level(spl));
        for o in out {
            let v = self.speed.next(p.speed.abs(), 0.06, fs);
            let slip = self.slip.next(p.slip, 0.05, fs);
            let spin = self.spin.next(p.spin, 0.04, fs);
            let wet = self.wet.next(p.wetness.max(t.splash), 0.3, fs);
            let white = self.rng.white();
            let mut kick = 0.0;
            let before = self.travel;
            self.travel += v / fs;
            if slabs {
                let slab = |x: f32| ((x - p.offset) / p.joints).floor();
                if slab(self.travel) != slab(before) {
                    kick = 0.35 + 0.65 * p.roughness;
                }
            }
            if self.travel > 1e4 && !slabs {
                self.travel = 0.0;
            }
            // Cracks and patches.
            if self
                .rng
                .poisson(v * (0.02 + 0.9 * p.roughness * p.roughness), fs)
            {
                kick += self.rng.range(0.1, 0.8) * (0.3 + p.roughness);
            }
            self.pitch.next(self.rng.white());
            self.tread.step((v + spin).max(0.0) / 0.062, fs);
            let blocks = (self.tread.harmonic(1.0) + 0.4 * self.tread.harmonic(2.0)) * 0.10;

            let low = self.rumble.band(white) * low_gain;
            let mid = (self.roar.band(white) + blocks) * roar_gain;
            let high = self.air.band(white) * 0.22 * roar_gain;
            let splash = self.spray.band(white) * wet * 1.5;
            let struck = t.grains > 0.0 && self.rng.poisson((v + 0.5 * spin.abs()) * t.grains, fs);
            let grit = grains.next(if struck {
                self.rng.range(0.1, 0.9)
            } else {
                0.0
            });
            // A sliding tread packs and tears what lies under it.
            let scrape =
                (1.0 - t.grip) * (slip + spin.abs() * 0.12).min(1.0) * self.scrape.band(white);
            let screech = slip
                * t.grip
                * (1.0 - 0.8 * wet.min(1.0))
                * (v / 4.0).min(1.0)
                * (self.squeal[0].band(white) * 3.0 + self.squeal[1].band(white) * 1.2);
            *o = pave * pace * (0.7 * low + mid + high + splash)
                + bump * (v / 14.0).min(1.5) * thump.next(kick)
                + grain * ((v + spin.abs()) / 6.0).min(1.5) * grit
                + scuff * ((v + spin.abs()) / 4.0).min(1.0) * scrape
                + shriek * screech;
        }
        thump.settle();
        grains.settle();
    }
}
