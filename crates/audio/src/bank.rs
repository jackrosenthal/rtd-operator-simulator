//! Mixes the synthesizers of one volume group in a single kira sound.  A kira
//! track for each would cost more than the synthesis.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use kira::Frame;
use kira::info::Info;
use kira::sound::{Sound, SoundData};
use triple_buffer::{Input, Output, triple_buffer};

use crate::dsp::Smooth;
use crate::source::{INAUDIBLE, Path, Travel};
use crate::synth::Synth;

/// Kira's internal buffer size.
const BLOCK: usize = 128;

/// The path to the listener, with the balance between the ears.
#[derive(Clone, Copy, Debug, Default)]
pub struct Route {
    pub path: Path,
    pub left: f32,
    pub right: f32,
}

trait Channel: Send {
    /// Adds to `out`, and returns false once finished.
    fn mix(&mut self, out: &mut [Frame], fs: f32) -> bool;
}

struct Voice<S: Synth> {
    synth: S,
    params: Output<S::Params>,
    route: Output<Route>,
    alive: Arc<AtomicBool>,
    travel: Travel,
    left: Smooth,
    right: Smooth,
    /// Samples since the synthesizer last made a sound.
    silence: usize,
}

impl<S: Synth> Channel for Voice<S> {
    fn mix(&mut self, out: &mut [Frame], fs: f32) -> bool {
        if !self.alive.load(Ordering::Relaxed) {
            return false;
        }
        let route = *self.route.read();
        let params = *self.params.read();
        let loudest = self.left.value.max(self.right.value);
        if route.path.gain <= INAUDIBLE && loudest <= INAUDIBLE {
            self.travel.restart();
            return true;
        }
        let mut block = [0.0; BLOCK];
        let block = &mut block[..out.len()];
        self.synth.render(&params, block, fs);
        if block.iter().all(|x| *x == 0.0) {
            self.silence += block.len();
            if self.silence > self.travel.memory(fs) {
                self.travel.restart();
                return true;
            }
        } else {
            self.silence = 0;
        }
        self.travel.process(&route.path, block, fs);
        for (o, x) in out.iter_mut().zip(block) {
            // A blown-up filter must not take the mix with it.
            let x = if x.is_finite() { *x } else { 0.0 };
            o.left += x * self.left.next(route.path.gain * route.left, 0.03, fs);
            o.right += x * self.right.next(route.path.gain * route.right, 0.03, fs);
        }
        true
    }
}

/// Dropping the handle removes the synthesizer.
pub struct VoiceHandle<P: Send> {
    params: Input<P>,
    pub route: Input<Route>,
    alive: Arc<AtomicBool>,
}

impl<P: Send> VoiceHandle<P> {
    pub fn set(&mut self, params: P) {
        self.params.write(params);
    }
}

impl<P: Send> Drop for VoiceHandle<P> {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
    }
}

/// Adds synthesizers to a playing [`Bank`].
pub struct BankHandle(Sender<Box<dyn Channel>>);

impl BankHandle {
    pub fn add<S: Synth>(&self, synth: S) -> VoiceHandle<S::Params> {
        let (params, params_out) = triple_buffer(&S::Params::default());
        let (route, route_out) = triple_buffer(&Route::default());
        let alive = Arc::new(AtomicBool::new(true));
        let voice = Voice {
            synth,
            params: params_out,
            route: route_out,
            alive: alive.clone(),
            travel: Travel::default(),
            left: Smooth::at(0.0),
            right: Smooth::at(0.0),
            silence: 0,
        };
        // Fails only while shutting down.
        let _ = self.0.send(Box::new(voice));
        VoiceHandle {
            params,
            route,
            alive,
        }
    }
}

pub struct Bank;

struct BankSound {
    voices: Vec<Box<dyn Channel>>,
    arrivals: Receiver<Box<dyn Channel>>,
}

impl SoundData for Bank {
    type Error = std::convert::Infallible;
    type Handle = BankHandle;

    fn into_sound(self) -> Result<(Box<dyn Sound>, BankHandle), Self::Error> {
        let (sender, arrivals) = channel();
        let sound = BankSound {
            voices: Vec::with_capacity(512),
            arrivals,
        };
        Ok((Box::new(sound), BankHandle(sender)))
    }
}

impl Sound for BankSound {
    fn on_start_processing(&mut self) {
        self.voices.extend(self.arrivals.try_iter());
    }

    fn process(&mut self, out: &mut [Frame], dt: f64, _info: &Info) {
        let fs = (1.0 / dt) as f32;
        out.fill(Frame::ZERO);
        for part in out.chunks_mut(BLOCK) {
            self.voices.retain_mut(|v| v.mix(part, fs));
        }
    }

    fn finished(&self) -> bool {
        false
    }
}
