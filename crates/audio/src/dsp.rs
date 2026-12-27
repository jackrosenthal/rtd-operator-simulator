//! Building blocks for the synthesizers.  All run at the output sample rate,
//! `fs`, one sample at a time.

use std::f32::consts::{PI, TAU};

/// Amplitude whose RMS plays at `spl` dB, one meter from the source.
/// Full scale is 100 dB.
pub fn level(spl: f32) -> f32 {
    db((spl - 100.0).max(-100.0))
}

/// Decibels as a linear gain, quickly enough to call for every sample.
pub fn db(db: f32) -> f32 {
    let octaves = (db * 0.166_096_4 + 127.0).clamp(1.0, 254.0);
    let whole = octaves as u32;
    let x = octaves - whole as f32;
    let curve = 1.0
        + x * (std::f32::consts::LN_2
            + x * (0.240_227 + x * (0.055_504 + x * (0.009_618 + x * 0.001_504))));
    f32::from_bits(whole << 23) * curve
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 0 below `a`, 1 above `b`, and smooth between.
pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Scales to a peak of 1.
pub fn normalize(out: &mut [f32]) {
    let peak = out.iter().fold(1e-9f32, |a, b| a.max(b.abs()));
    out.iter_mut().for_each(|x| *x /= peak);
}

/// Uniform and Gaussian-like noise, repeatable from the seed.
#[derive(Clone)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9) | 1)
    }

    /// 0 to 1.
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }

    /// -1 to 1; white noise with an RMS of 0.58.
    pub fn white(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        lerp(a, b, self.unit())
    }

    /// True `rate` times a second on average.
    pub fn poisson(&mut self, rate: f32, fs: f32) -> bool {
        self.unit() < rate / fs
    }
}

/// Follows a target exponentially, to keep parameter steps from clicking.
#[derive(Clone, Copy, Default)]
pub struct Smooth {
    pub value: f32,
    primed: bool,
}

impl Smooth {
    /// Starts at the first target.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn at(value: f32) -> Self {
        Self {
            value,
            primed: true,
        }
    }

    pub fn next(&mut self, target: f32, seconds: f32, fs: f32) -> f32 {
        if !self.primed {
            *self = Self::at(target);
        }
        let left = target - self.value;
        if left.abs() < 1e-9 {
            // Decaying forever slows the processor down.
            self.value = target;
        } else {
            self.value += left / (seconds * fs).max(1.0);
        }
        self.value
    }

    /// Rises and falls at different speeds.
    pub fn follow(&mut self, target: f32, rise: f32, fall: f32, fs: f32) -> f32 {
        let seconds = if target > self.value { rise } else { fall };
        self.next(target, seconds, fs)
    }
}

/// One-pole low-pass filter, 6 dB per octave.
#[derive(Clone, Copy, Default)]
pub struct LowPass {
    a: f32,
    y: f32,
}

impl LowPass {
    pub fn new(hz: f32, fs: f32) -> Self {
        let mut f = Self::default();
        f.set(hz, fs);
        f
    }

    pub fn set(&mut self, hz: f32, fs: f32) {
        self.a = 1.0 - (-TAU * hz.min(fs * 0.45) / fs).exp();
    }

    pub fn next(&mut self, x: f32) -> f32 {
        self.y += self.a * (x - self.y);
        self.y
    }

    pub fn high(&mut self, x: f32) -> f32 {
        x - self.next(x)
    }

    pub fn value(&self) -> f32 {
        self.y
    }
}

/// State variable filter: 12 dB per octave, stable while its frequency moves.
#[derive(Clone, Copy, Default)]
pub struct Svf {
    g: f32,
    k: f32,
    a1: f32,
    s1: f32,
    s2: f32,
}

impl Svf {
    pub fn new(hz: f32, q: f32, fs: f32) -> Self {
        let mut f = Self::default();
        f.set(hz, q, fs);
        f
    }

    pub fn set(&mut self, hz: f32, q: f32, fs: f32) {
        self.g = (PI * hz.clamp(5.0, fs * 0.45) / fs).tan();
        self.k = 1.0 / q;
        self.a1 = 1.0 / (1.0 + self.g * (self.g + self.k));
    }

    fn step(&mut self, x: f32) -> (f32, f32) {
        let band = self.a1 * (self.s1 + self.g * (x - self.s2));
        let low = self.s2 + self.g * band;
        self.s1 = 2.0 * band - self.s1;
        self.s2 = 2.0 * low - self.s2;
        (low, band)
    }

    pub fn low(&mut self, x: f32) -> f32 {
        self.step(x).0
    }

    /// Unity gain at the center.
    pub fn band(&mut self, x: f32) -> f32 {
        self.step(x).1 * self.k
    }

    pub fn high(&mut self, x: f32) -> f32 {
        let (low, band) = self.step(x);
        x - self.k * band - low
    }
}

/// Sine of a positive number of turns, within 0.1%, and several times faster
/// than the standard library's.
fn sine(turns: f32) -> f32 {
    let x = 0.5 - (turns - (turns as i32) as f32);
    let y = x * (8.0 - 16.0 * x.abs());
    y * (0.775 + 0.225 * y.abs())
}

/// A phase in turns, 0 to 1.
#[derive(Clone, Copy, Default)]
pub struct Phase(pub f32);

impl Phase {
    /// Advances, and returns true on wrapping.
    pub fn step(&mut self, hz: f32, fs: f32) -> bool {
        self.0 += hz / fs;
        let wrapped = self.0 >= 1.0;
        if wrapped {
            self.0 -= self.0.floor();
        }
        wrapped
    }

    /// Sine of a whole multiple of the phase.
    pub fn harmonic(&self, n: f32) -> f32 {
        sine(self.0 * n)
    }
}

/// One decaying sine.  Kicked with an impulse, a set of them rings like a
/// struck object.
#[derive(Clone, Copy)]
struct Mode {
    b: f32,
    r2: f32,
    gain: f32,
    y1: f32,
    y2: f32,
}

#[derive(Clone, Default)]
pub struct Modes(Vec<Mode>);

impl Modes {
    /// Each mode is `(hz, seconds to fall 60 dB, amplitude)`.
    pub fn new(modes: &[(f32, f32, f32)], fs: f32) -> Self {
        Self(
            modes
                .iter()
                .filter(|m| m.0 < fs * 0.45)
                .map(|&(hz, t60, gain)| {
                    let r = (-6.91 / (t60 * fs)).exp();
                    let w = TAU * hz / fs;
                    Mode {
                        b: 2.0 * r * w.cos(),
                        r2: r * r,
                        // An impulse of 1 rings at `gain`.
                        gain: gain * w.sin(),
                        y1: 0.0,
                        y2: 0.0,
                    }
                })
                .collect(),
        )
    }

    pub fn next(&mut self, kick: f32) -> f32 {
        let mut out = 0.0;
        for m in &mut self.0 {
            let y = m.b * m.y1 - m.r2 * m.y2 + kick * m.gain;
            m.y2 = m.y1;
            m.y1 = y;
            out += y;
        }
        out
    }

    /// Silences every mode at once.
    pub fn stop(&mut self) {
        for m in &mut self.0 {
            (m.y1, m.y2) = (0.0, 0.0);
        }
    }

    /// True once `settle` has cleared every mode.
    pub fn quiet(&self) -> bool {
        self.0.iter().all(|m| m.y1 == 0.0 && m.y2 == 0.0)
    }

    /// Clears values too small to hear, which slow down some processors.
    pub fn settle(&mut self) {
        for m in &mut self.0 {
            if m.y1.abs() < 1e-6 && m.y2.abs() < 1e-6 {
                (m.y1, m.y2) = (0.0, 0.0);
            }
        }
    }
}

/// Compressed air escaping through a port: noise that dulls as the pressure
/// falls.
#[derive(Clone)]
pub struct Hiss {
    rng: Rng,
    pub pressure: f32,
    tone: Svf,
    air: LowPass,
}

impl Hiss {
    pub fn new(seed: u32) -> Self {
        Self {
            rng: Rng::new(seed),
            pressure: 0.0,
            tone: Svf::default(),
            air: LowPass::default(),
        }
    }

    /// Call once per block.  `size` is 0 for a pinhole and 1 for an open pipe.
    pub fn tune(&mut self, size: f32, fs: f32) {
        let hz = lerp(6500.0, 1400.0, size) * (0.6 + 0.4 * self.pressure.min(1.0));
        self.tone.set(hz, 0.7, fs);
        self.air.set(lerp(1800.0, 250.0, size), fs);
    }

    /// Pressure falls by 1/e every `decay` seconds.
    pub fn next(&mut self, decay: f32, fs: f32) -> f32 {
        if self.pressure < 1e-4 {
            self.pressure = 0.0;
            return 0.0;
        }
        self.pressure -= self.pressure / (decay * fs);
        let white = self.rng.white();
        let x = self.tone.band(white) * 1.3 + white * 0.25;
        self.air.high(x) * self.pressure * 2.2
    }
}

/// Reports each change of a counter, for passing one-shot events in a block's
/// parameters.
#[derive(Clone, Copy, Default)]
pub struct Trigger(Option<u32>);

impl Trigger {
    pub fn fired(&mut self, count: u32) -> bool {
        self.0.replace(count).is_some_and(|old| old != count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_math_is_close() {
        for i in -600..=200 {
            let x = i as f32 / 5.0;
            assert!((db(x) / 10f32.powf(x / 20.0) - 1.0).abs() < 1e-3, "{x} dB");
        }
        for i in 0..1000 {
            let x = i as f32 / 170.0;
            assert!((sine(x) - (x * TAU).sin()).abs() < 2e-3, "{x} turns");
        }
    }

    #[test]
    fn modes_ring_at_their_frequency_and_decay() {
        let fs = 48_000.0;
        let mut m = Modes::new(&[(1000.0, 0.5, 1.0)], fs);
        let out: Vec<f32> = (0..24_000)
            .map(|i| m.next(if i == 0 { 1.0 } else { 0.0 }))
            .collect();
        let peak = |r: std::ops::Range<usize>| out[r].iter().fold(0f32, |a, b| a.max(b.abs()));
        assert!((peak(0..480) - 1.0).abs() < 0.05);
        assert!(peak(23_000..24_000) < 0.002);
        let crossings = out[..4800]
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        assert!((99..=101).contains(&crossings));
    }
}
