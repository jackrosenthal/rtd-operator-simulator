//! Short electronic sounds and other one-shots, rendered when played.

use crate::dsp::*;
use crate::synth::signal::bell_modes;

/// Beeps and chimes.  `StopRequested`, `TrainChime`, `Reminder`, and
/// `ValidatorAccepted` follow recordings of RTD's, measured in
/// docs/research/onboard-systems.md.  The others are design choices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    /// A rider pulled the cord.
    StopRequested,
    /// A cab display wants a look.
    Attention,
    /// Precedes an announcement on a light rail train.
    TrainChime,
    /// The operator terminal: dispatch received a request to talk.
    RequestReceived,
    /// The operator terminal: dispatch is calling.
    SingleCall,
    /// The operator terminal: a priority message covers the screen.
    PriorityMessage,
    /// The operator terminal: time to depart, or the last stop is near.
    Reminder,
    /// Farebox: `#` and then `*`.
    FareboxWarble,
    FareboxAccepted,
    /// More than the fare was deposited.
    FareboxExcess,
    ValidatorAccepted,
    /// The operator has to look at the customer's proof.
    ValidatorCheck,
    ValidatorRejected,
    /// A key press on a cab display.
    Key,
    /// The ticket printer: the motor feeds one ticket out.
    TicketPrinter,
    /// A coin falling into the farebox.
    Coin,
    /// The operator's barrier: the lever draws the claw off the strike.
    Unlatch,
    /// The operator's barrier: the door meets the strike, and the claw snaps
    /// shut.
    Latch,
}

impl Tone {
    /// dB SPL at one meter.
    pub(crate) fn spl(self) -> f32 {
        match self {
            // As loud as the announcements.
            Tone::StopRequested => 84.0,
            Tone::Attention => 80.0,
            Tone::Key => 58.0,
            Tone::TicketPrinter => 62.0,
            Tone::Coin | Tone::Unlatch => 66.0,
            Tone::Latch => 74.0,
            Tone::SingleCall | Tone::PriorityMessage => 82.0,
            _ => 76.0,
        }
    }

    /// Samples with a peak near 1.
    pub(crate) fn render(self, fs: f32) -> Vec<f32> {
        // (start, seconds, hz) of plain beeps.
        let beeps: &[(f32, f32, f32)] = match self {
            Tone::TrainChime => return train_chime(fs),
            Tone::TicketPrinter => return printer(fs),
            // A square wave through a small speaker.
            Tone::Reminder => {
                let levels = [(1.0, 1.0), (3.0, 0.4), (5.0, 0.2), (7.0, 0.08)];
                return beep(997.6, 0.72, 0.006, &levels, fs);
            }
            Tone::ValidatorAccepted => return beep(2435.0, 0.2, 0.03, &[(1.0, 1.0)], fs),
            Tone::ValidatorCheck => {
                let one = beep(2435.0, 0.1, 0.02, &[(1.0, 1.0)], fs);
                let gap = vec![0.0; (0.08 * fs) as usize];
                return [one.clone(), gap, one].concat();
            }
            Tone::StopRequested => return ding(fs),
            Tone::Attention => {
                let mut a = ring(&bell_modes(784.0, 1.0), 1.4, fs);
                let b = ring(&bell_modes(622.3, 1.2), 1.4, fs);
                let at = (0.42 * fs) as usize;
                a.resize(at + b.len(), 0.0);
                for (o, x) in a[at..].iter_mut().zip(&b) {
                    *o = (*o + x) * 0.8;
                }
                return a;
            }
            Tone::Coin => {
                let modes = [
                    (3150.0, 0.18, 0.5),
                    (5230.0, 0.14, 0.6),
                    (7900.0, 0.08, 0.4),
                ];
                return ring(&modes, 0.3, fs);
            }
            Tone::Unlatch => return ring(&[(1450.0, 0.02, 0.7), (3900.0, 0.03, 0.5)], 0.12, fs),
            Tone::Latch => {
                // A thud of the hollow door, and then the snap.
                let mut a = ring(&[(130.0, 0.08, 1.0), (310.0, 0.06, 0.6)], 0.3, fs);
                let b = ring(&[(1700.0, 0.025, 0.7), (4300.0, 0.03, 0.5)], 0.12, fs);
                let at = (0.018 * fs) as usize;
                for (o, x) in a[at..].iter_mut().zip(&b) {
                    *o = (*o + 0.7 * x) * 0.7;
                }
                return a;
            }
            Tone::RequestReceived => &[(0.0, 0.09, 1200.0), (0.13, 0.14, 1600.0)],
            Tone::SingleCall => &[(0.0, 0.7, 1000.0)],
            Tone::PriorityMessage => &[
                (0.0, 0.14, 1450.0),
                (0.18, 0.14, 1050.0),
                (0.36, 0.14, 1450.0),
                (0.54, 0.14, 1050.0),
            ],
            Tone::FareboxWarble => &[
                (0.0, 0.05, 1900.0),
                (0.05, 0.05, 2300.0),
                (0.10, 0.05, 1900.0),
                (0.15, 0.05, 2300.0),
                (0.20, 0.05, 1900.0),
                (0.25, 0.05, 2300.0),
            ],
            Tone::FareboxAccepted => &[(0.0, 0.16, 2100.0)],
            Tone::FareboxExcess => &[(0.0, 0.1, 2100.0), (0.2, 0.1, 2100.0), (0.4, 0.1, 2100.0)],
            Tone::ValidatorRejected => &[(0.0, 0.15, 400.0), (0.25, 0.15, 400.0)],
            Tone::Key => &[(0.0, 0.03, 1800.0)],
        };
        let end = beeps.iter().map(|b| b.0 + b.1).fold(0.0, f32::max) + 0.02;
        let mut out = vec![0.0; (end * fs) as usize];
        for &(start, seconds, hz) in beeps {
            let mut phase = Phase::default();
            let from = (start * fs) as usize;
            for (i, o) in out[from..].iter_mut().enumerate() {
                let t = i as f32 / fs;
                let gate = smoothstep(0.0, 0.004, t) * smoothstep(seconds, seconds - 0.006, t);
                phase.step(hz, fs);
                *o += gate * 0.8 * (phase.harmonic(1.0) + 0.2 * phase.harmonic(3.0));
            }
        }
        out
    }
}

/// One soft strike which dies away.
fn ding(fs: f32) -> Vec<f32> {
    let mut phase = Phase::default();
    (0..(0.9 * fs) as usize)
        .map(|i| {
            let t = i as f32 / fs;
            phase.step(2048.0, fs);
            phase.harmonic(1.0) * smoothstep(0.0, 0.08, t) * db(-80.0 * (t - 0.11).max(0.0))
        })
        .collect()
}

/// `levels` pairs multiples of the pitch with amplitudes.
fn beep(hz: f32, seconds: f32, fall: f32, levels: &[(f32, f32)], fs: f32) -> Vec<f32> {
    let mut phase = Phase::default();
    let mut out: Vec<f32> = (0..(seconds * fs) as usize)
        .map(|i| {
            let t = i as f32 / fs;
            phase.step(hz, fs);
            let wave: f32 = levels.iter().map(|(n, a)| a * phase.harmonic(*n)).sum();
            wave * smoothstep(0.0, 0.004, t) * smoothstep(seconds, seconds - fall, t)
        })
        .collect();
    normalize(&mut out);
    out
}

/// C5 and then F5, with the harmonics heard in videos of the D Line.
/// docs/research/onboard-systems.md gives the measurements.
fn train_chime(fs: f32) -> Vec<f32> {
    // (start, hz, levels of the harmonics)
    let notes: [(f32, f32, &[f32]); 2] = [
        (
            0.0,
            522.0,
            &[0.5, 1.0, 0.1, 0.3, 0.22, 0.14, 0.14, 0.2, 0.1],
        ),
        (
            0.35,
            699.0,
            &[1.0, 0.56, 0.9, 0.28, 0.06, 0.4, 0.22, 0.05, 0.14],
        ),
    ];
    let mut out = vec![0.0; (1.0 * fs) as usize];
    for (start, hz, levels) in notes {
        let mut phase = Phase::default();
        for (i, o) in out[(start * fs) as usize..].iter_mut().enumerate() {
            let t = i as f32 / fs;
            let gate = smoothstep(0.0, 0.006, t) * smoothstep(0.34, 0.24, t) * (-2.5 * t).exp();
            phase.step(hz, fs);
            for (n, level) in levels.iter().enumerate() {
                *o += gate * level * phase.harmonic(n as f32 + 1.0);
            }
        }
    }
    normalize(&mut out);
    // Clips of speech average -20 dBFS, and play at the same gain.
    out.iter_mut().for_each(|x| *x *= 0.35);
    out
}

/// A stepper motor behind plastic, at one pitch while the paper feeds, with
/// the rustle of the paper.  Half a second of silence and a click come first.
fn printer(fs: f32) -> Vec<f32> {
    let mut rng = Rng::new(74);
    let mut motor = Phase::default();
    let mut case = Svf::new(900.0, 1.2, fs);
    let mut paper = Svf::new(4200.0, 0.7, fs);
    let mut out: Vec<f32> = (0..(1.7 * fs) as usize)
        .map(|i| {
            let t = i as f32 / fs - 0.5;
            let click = 0.5 * (-t.abs() * 400.0).exp();
            let feed = smoothstep(0.0, 0.03, t) * smoothstep(1.12, 1.08, t);
            // The head burns the logo, and then lines of text.
            let lines = 0.75 + 0.25 * (t * 9.0 * std::f32::consts::TAU).sin().signum();
            motor.step(330.0, fs);
            let hum: f32 = [1.0, 0.6, 0.5, 0.25, 0.2]
                .iter()
                .enumerate()
                .map(|(n, level)| level * motor.harmonic(n as f32 + 1.0))
                .sum();
            let rustle = paper.band(rng.white());
            case.band(hum * feed * lines + click * rng.white()) + 0.35 * rustle * feed
        })
        .collect();
    normalize(&mut out);
    out
}

fn ring(modes: &[(f32, f32, f32)], seconds: f32, fs: f32) -> Vec<f32> {
    let mut m = Modes::new(modes, fs);
    let n = (seconds * fs) as usize;
    let mut out: Vec<f32> = (0..n)
        .map(|i| m.next(if i == 0 { 1.0 } else { 0.0 }) * smoothstep(1.0, 0.9, i as f32 / n as f32))
        .collect();
    normalize(&mut out);
    out
}

/// A collision or a curb strike.  `strength` is 0 to 1.
pub(crate) fn impact(strength: f32, metal: bool, fs: f32) -> Vec<f32> {
    let mut rng = Rng::new((strength * 1e4) as u32 + 3);
    let mut body = Modes::new(
        &[(48.0, 0.25, 1.0), (85.0, 0.2, 0.8), (170.0, 0.12, 0.6)],
        fs,
    );
    // Sheet metal has dozens of short resonances, at no particular pitch.
    let modes: Vec<_> = (0..24)
        .map(|_| {
            let hz = 260.0 * 2f32.powf(rng.range(0.0, 4.6));
            (hz, rng.range(0.015, 0.07), rng.range(0.1, 0.4))
        })
        .collect();
    let mut panel = Modes::new(&modes, fs);
    let mut crush = Svf::new(1100.0, 0.5, fs);
    let mut out: Vec<f32> = (0..(1.4 * fs) as usize)
        .map(|i| {
            let t = i as f32 / fs;
            let hit = if i == 0 { 1.0 } else { 0.0 };
            let (debris, noise) = if metal {
                let fold = rng.poisson(420.0 * (-t * 6.0).exp() * strength, fs);
                let debris = if fold {
                    rng.white() * (0.3 + 0.7 * (-t * 5.0).exp())
                } else {
                    0.0
                };
                (hit + debris, crush.band(rng.white()) * (-t * 9.0).exp())
            } else {
                (0.0, rng.white() * (-t * 45.0).exp() * 0.15)
            };
            body.next(hit) + 0.6 * panel.next(debris) + 0.6 * noise
        })
        .collect();
    normalize(&mut out);
    out
}

/// Thunder `distance` meters away: closer strikes crack before the rumble.
pub(crate) fn thunder(distance: f32, seed: u32, fs: f32) -> Vec<f32> {
    let mut rng = Rng::new(seed);
    let near = smoothstep(4000.0, 400.0, distance);
    let mut rumble = [LowPass::new(lerp(70.0, 160.0, near), fs); 2];
    let mut body = Svf::new(lerp(110.0, 420.0, near), 0.5, fs);
    let mut crack = Svf::new(1900.0, 0.5, fs);
    // Sound from different parts of the channel arrives in claps.
    let claps: Vec<(f32, f32, f32)> = (0..14)
        .map(|i| {
            let at = if i == 0 { 0.02 } else { rng.range(0.0, 7.0) };
            (
                at,
                rng.range(0.25, 1.4),
                rng.range(0.3, 1.0) * (-at * 0.32).exp(),
            )
        })
        .collect();
    let seconds = 11.0;
    let mut out: Vec<f32> = (0..(seconds * fs) as usize)
        .map(|i| {
            let t = i as f32 / fs;
            let env: f32 = claps
                .iter()
                .map(|&(at, len, amp)| {
                    let s = t - at;
                    if s < 0.0 {
                        0.0
                    } else {
                        amp * (s / 0.03).min(1.0) * (-s / len).exp()
                    }
                })
                .sum();
            let white = rng.white();
            let low = rumble[0].next(white);
            let low = rumble[1].next(low) * 9.0;
            let snap = crack.band(white) * near * (-t * 5.0).exp() * 2.0;
            (low * env + body.band(white) * env * 0.5 + snap)
                * smoothstep(seconds, seconds - 2.0, t)
        })
        .collect();
    normalize(&mut out);
    out
}

/// One rise and fall of an emergency vehicle's wail, which loops without a
/// seam, with an RMS near 1.
pub(crate) fn siren(fs: f32) -> Vec<f32> {
    let n = (4.4 * fs) as usize;
    let hz = |i: usize| {
        let t = i as f32 / n as f32;
        // Rises faster than it falls.
        let up = if t < 0.38 { t / 0.38 } else { (1.0 - t) / 0.62 };
        650.0 * 2f32.powf(1.2 * smoothstep(0.0, 1.0, up))
    };
    // Stretch the pitch slightly to end on a whole cycle.
    let turns: f64 = (0..n).map(|i| (hz(i) / fs) as f64).sum();
    let stretch = turns.round() / turns;
    let mut turn = 0.0f64;
    (0..n)
        .map(|i| {
            turn += (hz(i) / fs) as f64 * stretch;
            let p = (turn.fract() as f32) * std::f32::consts::TAU;
            // A horn driver fed a clipped wave.
            (1.6 * p.sin() + 0.3 * (2.0 * p).sin()).tanh() * 1.1 + 0.25 * (3.0 * p).sin()
        })
        .collect()
}
