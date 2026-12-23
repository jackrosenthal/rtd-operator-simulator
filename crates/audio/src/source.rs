//! The effects between a source and the listener.

use kira::Frame;
use kira::effect::{Effect, EffectBuilder};
use kira::info::Info;
use triple_buffer::{Input, Output, triple_buffer};

use crate::dsp::*;

/// How sound travels from a source to the listener.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Path {
    /// Meters, for delay and Doppler.
    pub distance: f32,
    /// Linear.
    pub gain: f32,
    pub low_pass: f32,
    pub high_pass: f32,
}

impl Default for Path {
    fn default() -> Self {
        Self {
            distance: 0.0,
            gain: 0.0,
            low_pass: 20_000.0,
            high_pass: 10.0,
        }
    }
}

/// Beyond this distance the delay stops growing.
const LONGEST: f32 = 230.0;
const SPEED_OF_SOUND: f32 = 340.0;
/// Gain which drops a 120 dB source to 0 dB.
pub const INAUDIBLE: f32 = 1e-6;

/// Delays sound by its travel time, which bends the pitch of anything moving,
/// and applies the path's filters, but not its gain.
pub struct Travel {
    line: Vec<f32>,
    write: usize,
    /// A critically damped spring follows the distance, for a pitch without
    /// steps.
    distance: Option<f32>,
    rate: f32,
    /// Fades across jumps, e.g., when the camera moves.
    fade: f32,
    low: [Svf; 2],
    high: LowPass,
    low_hz: Smooth,
    high_hz: Smooth,
}

impl Default for Travel {
    fn default() -> Self {
        Self {
            // Allocated here, away from the audio thread, and long enough for
            // LONGEST at 48 kHz; the delay is shorter at higher rates.
            line: vec![0.0; 1 << 15],
            write: 0,
            distance: None,
            rate: 0.0,
            fade: 1.0,
            low: Default::default(),
            high: LowPass::default(),
            low_hz: Smooth::new(),
            high_hz: Smooth::new(),
        }
    }
}

impl Travel {
    /// Samples after which silence going in means silence coming out.
    pub fn memory(&self, fs: f32) -> usize {
        (self.distance.unwrap_or(0.0) / SPEED_OF_SOUND * fs) as usize + fs as usize / 10
    }

    /// Forgets everything on the way.
    pub fn restart(&mut self) {
        if self.distance.take().is_some() {
            self.line.fill(0.0);
            self.rate = 0.0;
        }
    }

    pub fn process(&mut self, path: &Path, samples: &mut [f32], fs: f32) {
        let mask = self.line.len() - 1;
        let target = path.distance.min(LONGEST);
        let mut distance = *self.distance.get_or_insert(target);
        let block = samples.len() as f32 / fs;
        let low = self.low_hz.next(path.low_pass, 0.06, 1.0 / block);
        for f in &mut self.low {
            f.set(low, 0.7, fs);
        }
        let high = self.high_hz.next(path.high_pass, 0.06, 1.0 / block);
        self.high.set(high, fs);
        let jumped = (target - distance).abs() > 25.0;
        // Tiny numbers slow the processor down.
        if self.rate.abs() < 1e-6 && (target - distance).abs() < 1e-5 {
            self.rate = 0.0;
            distance = target;
        }
        const STIFFNESS: f32 = 28.0;
        for x in samples {
            if jumped {
                self.fade = (self.fade - 1.0 / (0.012 * fs)).max(0.0);
                if self.fade == 0.0 {
                    distance = target;
                    self.rate = 0.0;
                }
            } else {
                self.fade = (self.fade + 1.0 / (0.012 * fs)).min(1.0);
                let pull =
                    STIFFNESS * STIFFNESS * (target - distance) - 2.0 * STIFFNESS * self.rate;
                self.rate += pull / fs;
                distance += self.rate / fs;
            }
            self.line[self.write & mask] = *x;
            let delay = (distance.max(0.0) / SPEED_OF_SOUND * fs).min(mask as f32 - 2.0);
            let whole = delay as usize;
            let part = delay - whole as f32;
            let a = self.line[self.write.wrapping_sub(whole) & mask];
            let b = self.line[self.write.wrapping_sub(whole + 1) & mask];
            self.write = self.write.wrapping_add(1);
            let y = self.low[0].low(lerp(a, b, part));
            let y = self.low[1].low(y);
            *x = self.high.high(y) * self.fade;
        }
        self.distance = Some(distance);
    }
}

/// [`Travel`] and the path's gain, as an effect for clips.
pub struct Propagation(pub Path);

struct PropagationEffect {
    path: Output<Path>,
    travel: Travel,
    gain: Smooth,
    block: Vec<f32>,
}

impl EffectBuilder for Propagation {
    type Handle = Input<Path>;

    fn build(self) -> (Box<dyn Effect>, Self::Handle) {
        let (input, path) = triple_buffer(&self.0);
        let effect = PropagationEffect {
            path,
            travel: Travel::default(),
            gain: Smooth::at(0.0),
            block: Vec::with_capacity(1024),
        };
        (Box::new(effect), input)
    }
}

impl Effect for PropagationEffect {
    fn process(&mut self, input: &mut [Frame], dt: f64, _info: &Info) {
        let path = *self.path.read();
        let fs = (1.0 / dt) as f32;
        if path.gain <= INAUDIBLE && self.gain.value <= INAUDIBLE {
            self.travel.restart();
            input.fill(Frame::ZERO);
            return;
        }
        self.block.clear();
        self.block.extend(input.iter().map(|f| f.as_mono().left));
        self.travel.process(&path, &mut self.block, fs);
        for (frame, x) in input.iter_mut().zip(&self.block) {
            *frame = Frame::from_mono(x * self.gain.next(path.gain, 0.03, fs));
        }
    }
}

/// A public address speaker, a radio, or a telephone.
#[derive(Clone, Copy, Debug)]
pub struct Speaker {
    pub low: f32,
    pub high: f32,
    /// Overdrive, 0 to 1.
    pub drive: f32,
    /// Resonance of a small cone, 0 to 1.
    pub cone: f32,
    /// Band-limited noise under the voice, for a radio channel.
    pub static_noise: f32,
}

impl Speaker {
    pub const PA: Self = Self {
        low: 260.0,
        high: 6200.0,
        drive: 0.15,
        cone: 0.35,
        static_noise: 0.0,
    };
    pub const EXTERIOR: Self = Self {
        low: 420.0,
        high: 4200.0,
        drive: 0.35,
        cone: 0.45,
        static_noise: 0.0,
    };
    /// Words too far down the bus to make out.
    pub const MUFFLED: Self = Self {
        low: 120.0,
        high: 650.0,
        drive: 0.0,
        cone: 0.0,
        static_noise: 0.0,
    };
    pub const RADIO: Self = Self {
        low: 380.0,
        high: 2900.0,
        drive: 0.6,
        cone: 0.5,
        static_noise: 0.012,
    };
}

struct SpeakerEffect {
    speaker: Speaker,
    low: [Svf; 2],
    high: [Svf; 2],
    cone: Svf,
    fs: f32,
    rng: Rng,
    /// Opens the squelch while a voice is present.
    squelch: Smooth,
    level: Smooth,
}

impl EffectBuilder for Speaker {
    type Handle = ();

    fn build(self) -> (Box<dyn Effect>, ()) {
        let effect = SpeakerEffect {
            speaker: self,
            low: Default::default(),
            high: Default::default(),
            cone: Svf::default(),
            fs: 48_000.0,
            rng: Rng::new(77),
            squelch: Smooth::at(0.0),
            level: Smooth::at(0.0),
        };
        (Box::new(effect), ())
    }
}

impl Effect for SpeakerEffect {
    fn init(&mut self, sample_rate: u32, _internal_buffer_size: usize) {
        self.fs = sample_rate as f32;
    }

    fn on_change_sample_rate(&mut self, sample_rate: u32) {
        self.fs = sample_rate as f32;
    }

    fn process(&mut self, input: &mut [Frame], _dt: f64, _info: &Info) {
        let (s, fs) = (self.speaker, self.fs);
        for f in &mut self.low {
            f.set(s.low, 0.7, fs);
        }
        for f in &mut self.high {
            f.set(s.high, 0.7, fs);
        }
        self.cone.set(1700.0, 1.2, fs);
        for frame in input {
            let mut x = frame.as_mono().left;
            if s.static_noise > 0.0 {
                let level = self.level.follow(x.abs(), 0.002, 0.25, fs);
                let open = if level > 0.003 { 1.0 } else { 0.0 };
                // The channel hisses for a moment before the squelch closes.
                let squelch = self.squelch.next(open, 0.012, fs);
                let tail = 1.0 + 5.0 * smoothstep(0.02, 0.004, level);
                x += self.rng.white() * s.static_noise * squelch * tail;
            }
            let x = self.low[0].high(x);
            let x = self.low[1].high(x);
            let push = 1.0 + 6.0 * s.drive;
            let x = (x * push * 1.6).tanh() / push.sqrt() / 1.6;
            let x = self.high[0].low(x);
            let x = self.high[1].low(x);
            *frame = Frame::from_mono(x + s.cone * self.cone.band(x));
        }
    }
}

/// Lifts the level of a vehicle interior, about 72 dB SPL, to a comfortable
/// place for playback.
const MAKEUP: f32 = 2.24;

/// Raises the mix, and holds peaks below full scale, looking ahead so that the gain moves before
/// the peak arrives.
pub struct Limiter;

struct LimiterEffect {
    delay: Vec<Frame>,
    write: usize,
    /// Peaks still in the delay line.
    hold: f32,
    held: usize,
    gain: f32,
    fs: f32,
}

const CEILING: f32 = 0.93;

impl EffectBuilder for Limiter {
    type Handle = ();

    fn build(self) -> (Box<dyn Effect>, ()) {
        let effect = LimiterEffect {
            delay: Vec::new(),
            write: 0,
            hold: 0.0,
            held: 0,
            gain: 1.0,
            fs: 48_000.0,
        };
        (Box::new(effect), ())
    }
}

impl Effect for LimiterEffect {
    fn init(&mut self, sample_rate: u32, _internal_buffer_size: usize) {
        self.fs = sample_rate as f32;
        self.delay = vec![Frame::ZERO; sample_rate as usize / 300];
    }

    fn on_change_sample_rate(&mut self, sample_rate: u32) {
        self.init(sample_rate, 0);
    }

    fn process(&mut self, input: &mut [Frame], _dt: f64, _info: &Info) {
        let n = self.delay.len();
        // Reaches 99% of the way within the look-ahead.
        let attack = 1.0 - (-4.6 / n as f32).exp();
        let release = 1.0 / (0.25 * self.fs);
        for frame in input {
            *frame *= MAKEUP;
            let peak = frame.left.abs().max(frame.right.abs());
            if peak >= self.hold || self.held == 0 {
                self.hold = peak;
                self.held = n * 2;
            } else {
                self.held -= 1;
            }
            let target = (CEILING / self.hold.max(1e-6)).min(1.0);
            let speed = if target < self.gain { attack } else { release };
            self.gain += (target - self.gain) * speed;
            let delayed = std::mem::replace(&mut self.delay[self.write], *frame);
            self.write = (self.write + 1) % n;
            let y = delayed * self.gain;
            *frame = Frame {
                left: y.left.clamp(-0.98, 0.98),
                right: y.right.clamp(-0.98, 0.98),
            };
        }
    }
}
