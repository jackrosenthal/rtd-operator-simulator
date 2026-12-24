//! Everything not on one of RTD's vehicles: traffic, crossings, crowds, the
//! city, the weather, and wildlife.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::io::Cursor;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};

use glam::DVec3;
use kira::sound::PlaybackState;
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use kira::{Decibels, Frame, PlaybackRate};

use crate::acoustics::Mount;
use crate::dsp::{Rng, Svf, smoothstep};
use crate::mixer::{Bus, Emitter, EmitterSpec, Mixer, Source, Stem, ease, speech_gain};
use crate::scene::gain;
use crate::synth::Synth;
use crate::synth::ambience::*;
use crate::synth::body::{CasterParams, Casters, Fan, FanParams};
use crate::synth::signal::*;
use crate::synth::tires::TireParams;
use crate::{CarInput, Enclosure, Fixture, FixtureKind, Scene, Weather};

const CARS: usize = 12;
const CAR_RANGE: f64 = 150.0;
const FIXTURES: usize = 10;
const FIXTURE_RANGE: f64 = 500.0;

struct CarRig {
    id: u64,
    body: Stem<Car>,
    horn: Option<Stem<Horn>>,
    siren: Option<Emitter>,
}

enum FixtureRig {
    Bell(Stem<Bell>),
    Crowd(Box<Emitter>, Vec<StaticSoundHandle>),
    Machinery(Stem<Fan>),
    Suitcase(Stem<Casters>),
}

impl FixtureRig {
    fn new(mixer: &mut Mixer, f: &Fixture, murmurs: &[StaticSoundData]) -> Option<Self> {
        let spec = EmitterSpec::point(Mount::World);
        let seed = f.id as u32;
        match f.kind {
            FixtureKind::CrossingBell { .. } => {
                Some(Self::Bell(mixer.stem(Bus::Traffic, spec, Bell::new(seed))))
            }
            FixtureKind::Machinery { .. } => Some(Self::Machinery(mixer.stem(
                Bus::Ambience,
                spec,
                Fan::new(seed),
            ))),
            FixtureKind::Suitcase { .. } => Some(Self::Suitcase(mixer.stem(
                Bus::Voices,
                spec,
                Casters::new(seed),
            ))),
            FixtureKind::Crowd { .. } if murmurs.is_empty() => None,
            FixtureKind::Crowd { .. } => {
                let mut emitter = mixer.emitter(Bus::Voices, spec.spread(0.5).sounds(3))?;
                let loops = murmur_loops(&mut emitter, murmurs, f.id);
                Some(Self::Crowd(Box::new(emitter), loops))
            }
        }
    }

    fn into_source(self) -> Box<dyn Source> {
        match self {
            Self::Bell(s) => Box::new(s),
            Self::Crowd(e, _) => e,
            Self::Machinery(s) => Box::new(s),
            Self::Suitcase(s) => Box::new(s),
        }
    }

    fn source(&mut self) -> &mut dyn Source {
        match self {
            Self::Bell(s) => s,
            Self::Crowd(e, _) => &mut **e,
            Self::Machinery(s) => s,
            Self::Suitcase(s) => s,
        }
    }
}

/// Two of a kind on either side, so that the sound surrounds the listener.
type Pair<S> = [Stem<S>; 2];

pub(crate) struct World {
    city: Pair<City>,
    rain: Pair<Rain>,
    wind: Pair<Wind>,
    crickets: Pair<Crickets>,
    cars: Vec<CarRig>,
    fixtures: HashMap<u64, FixtureRig>,
    leaving: Vec<(f64, Box<dyn Source>)>,
    siren: Option<StaticSoundData>,
    wildlife: Wildlife,
}

impl World {
    pub fn new(mixer: &Mixer, data: &Path, blocking: bool) -> Self {
        fn pair<S: Synth>(mixer: &Mixer, make: fn(u32) -> S, seed: u32) -> Pair<S> {
            [seed, seed + 1].map(|seed| {
                let spec = EmitterSpec::point(Mount::World).spread(0.7);
                mixer.stem(Bus::Ambience, spec, make(seed))
            })
        }
        Self {
            city: pair(mixer, City::new, 900),
            rain: pair(mixer, Rain::new, 910),
            wind: pair(mixer, Wind::new, 920),
            crickets: pair(mixer, Crickets::new, 930),
            cars: Vec::new(),
            fixtures: HashMap::new(),
            leaving: Vec::new(),
            siren: None,
            wildlife: Wildlife::new(data, blocking),
        }
    }

    pub fn update(
        &mut self,
        mixer: &mut Mixer,
        scene: &Scene,
        weather: &Weather,
        murmurs: &[StaticSoundData],
        clock: f64,
    ) {
        self.leaving.retain(|(until, _)| *until > clock);
        self.beds(mixer, scene, weather);
        self.traffic(mixer, scene, weather, clock);
        self.fixtures(mixer, scene, murmurs, clock);
        self.wildlife.update(mixer, scene, weather);
    }

    /// A recorded strike, at 100 dB SPL.
    pub fn thunder(&self) -> Option<StaticSoundData> {
        self.wildlife.thunder.clone()
    }

    fn beds(&mut self, mixer: &Mixer, scene: &Scene, weather: &Weather) {
        let a = &scene.ambience;
        let covered = a.enclosure.covered();
        let hush = 1.0 - 0.45 * weather.snow_cover;
        let muffle = if covered { 0.35 } else { 1.0 };
        let night = smoothstep(6.8, 5.2, a.hour.rem_euclid(24.0)).max(smoothstep(
            19.0,
            21.0,
            a.hour.rem_euclid(24.0),
        ));
        let summer = summer(a.day_of_year);
        let street = a.enclosure == Enclosure::Street;
        let city = CityParams {
            traffic: a.traffic * hush * muffle,
            urban: a.urban * hush * muffle,
            wetness: weather.wetness,
        };
        let rain = RainParams {
            rate: weather.rain,
            on: Shelter::Ground,
        };
        let wind = WindParams {
            speed: weather.wind * if street { 0.7 } else { 1.0 },
            gusts: if street { 0.7 } else { 0.45 },
        };
        let crickets = CricketParams {
            chorus: if covered || weather.rain > 0.3 {
                0.0
            } else {
                night * summer * a.greenery * smoothstep(9.0, 16.0, weather.celsius)
            },
            celsius: weather.celsius,
        };
        // Beds turn with the head, so that neither side falls silent.
        fn set<S: Synth>(mixer: &Mixer, scene: &Scene, pair: &mut Pair<S>, params: S::Params) {
            for (stem, side) in pair.iter_mut().zip([1.0, -1.0]) {
                stem.params.set(params);
                let ear = scene.listener.orientation * DVec3::new(0.3, side, 0.0);
                mixer.locate(stem, scene.listener.position + ear * 0.9, None);
            }
        }
        set(mixer, scene, &mut self.city, city);
        set(mixer, scene, &mut self.rain, rain);
        set(mixer, scene, &mut self.wind, wind);
        set(mixer, scene, &mut self.crickets, crickets);
    }

    fn traffic(&mut self, mixer: &mut Mixer, scene: &Scene, weather: &Weather, clock: f64) {
        let ears = scene.listener.position;
        let mut near: Vec<(f64, &CarInput)> = scene
            .cars
            .iter()
            .filter_map(|c| {
                let distance = c.position.distance(ears);
                let known = self.cars.iter().any(|r| r.id == c.id);
                // Sirens carry.
                let rank =
                    distance * if known { 0.85 } else { 1.0 } * if c.siren { 0.3 } else { 1.0 };
                (rank < CAR_RANGE).then_some((rank, c))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(CARS);

        for i in (0..self.cars.len()).rev() {
            if !near.iter().any(|(_, c)| c.id == self.cars[i].id) {
                let rig = self.cars.swap_remove(i);
                self.retire(Box::new(rig.body), clock);
                for source in [
                    rig.horn.map(|h| Box::new(h) as Box<dyn Source>),
                    rig.siren.map(|e| Box::new(e) as Box<dyn Source>),
                ] {
                    source.into_iter().for_each(|s| self.retire(s, clock));
                }
            }
        }
        for (_, c) in near {
            let seed = c.id as u32;
            let spec = || EmitterSpec::point(Mount::World);
            if !self.cars.iter().any(|r| r.id == c.id) {
                self.cars.push(CarRig {
                    id: c.id,
                    body: mixer.stem(Bus::Traffic, spec(), Car::new(seed)),
                    horn: None,
                    siren: None,
                });
            }
            let rig = self
                .cars
                .iter_mut()
                .find(|r| r.id == c.id)
                .expect("just added");
            rig.body.params.set(CarParams {
                speed: c.speed.abs(),
                throttle: c.throttle,
                kind: c.kind,
                tires: TireParams {
                    speed: c.speed,
                    surface: c.pavement,
                    wetness: weather.wetness,
                    roughness: 0.2,
                    slip: 0.0,
                    spin: 0.0,
                    joints: 0.0,
                    offset: 0.0,
                    gain: if c.kind == CarKind::Truck { 0.0 } else { -7.0 },
                },
            });
            let position = c.position + DVec3::Z * 0.4;
            mixer.locate(&mut rig.body, position, None);
            if c.horn && rig.horn.is_none() {
                rig.horn = Some(mixer.stem(Bus::Traffic, spec(), Horn::new(seed + 5)));
            }
            if let Some(h) = &mut rig.horn {
                h.params.set(HornParams {
                    kind: HornKind::Car,
                    on: c.horn,
                });
                mixer.locate(h, position, None);
            }
            if c.siren && rig.siren.is_none() {
                let wail = self
                    .siren
                    .get_or_insert_with(|| mixer.one_shot(crate::tones::siren(mixer.fs)))
                    .clone();
                // Two sirens never run in step.
                let wail = wail.loop_region(..).start_position((c.id % 7) as f64 * 0.6);
                rig.siren = mixer.emitter(Bus::Traffic, spec());
                if let Some(e) = &mut rig.siren {
                    e.play(wail.volume(gain(crate::dsp::level(112.0))));
                }
            }
            let siren = rig.siren.take();
            match siren {
                Some(mut e) if c.siren => {
                    mixer.locate(&mut e, position, None);
                    rig.siren = Some(e);
                }
                Some(e) => self.retire(Box::new(e), clock),
                None => {}
            }
        }
    }

    fn fixtures(
        &mut self,
        mixer: &mut Mixer,
        scene: &Scene,
        murmurs: &[StaticSoundData],
        clock: f64,
    ) {
        let ears = scene.listener.position;
        let mut near: Vec<(f64, &Fixture)> = scene
            .fixtures
            .iter()
            .map(|f| (f.position.distance(ears), f))
            .filter(|(d, f)| {
                let bell = matches!(f.kind, FixtureKind::CrossingBell { .. });
                *d < if bell { FIXTURE_RANGE } else { 90.0 }
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(FIXTURES);
        let gone: Vec<u64> = self
            .fixtures
            .keys()
            .filter(|id| !near.iter().any(|(_, f)| f.id == **id))
            .copied()
            .collect();
        for id in gone {
            if let Some(rig) = self.fixtures.remove(&id) {
                self.retire(rig.into_source(), clock);
            }
        }
        for (_, f) in near {
            let rig = match self.fixtures.entry(f.id) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => match FixtureRig::new(mixer, f, murmurs) {
                    Some(rig) => e.insert(rig),
                    None => continue,
                },
            };
            match (&mut *rig, f.kind) {
                (FixtureRig::Bell(s), FixtureKind::CrossingBell { ringing }) => {
                    s.params.set(BellParams {
                        kind: BellKind::Crossing,
                        on: ringing,
                    });
                }
                (FixtureRig::Machinery(s), FixtureKind::Machinery { level }) => {
                    s.params.set(FanParams {
                        speed: level,
                        cooling: true,
                        spl: 68.0,
                        pitch: 88.0,
                    });
                }
                (FixtureRig::Suitcase(s), FixtureKind::Suitcase { speed }) => {
                    s.params.set(CasterParams { speed });
                }
                (FixtureRig::Crowd(_, loops), FixtureKind::Crowd { people }) => {
                    set_murmurs(loops, people as f32 * 0.3, 2.0);
                }
                _ => {}
            }
            mixer.locate(rig.source(), f.position, None);
        }
    }

    fn retire(&mut self, mut source: Box<dyn Source>, clock: f64) {
        source.fade_out();
        self.leaving.push((clock + 0.4, source));
    }
}

/// Starts the crowd loops, silent, each at a different place for each crowd.
pub(crate) fn murmur_loops(
    emitter: &mut Emitter,
    murmurs: &[StaticSoundData],
    id: u64,
) -> Vec<StaticSoundHandle> {
    murmurs
        .iter()
        .filter_map(|m| {
            let start = m.duration().as_secs_f64() * ((id * 37 % 100) as f64 / 100.0);
            let sound = m.loop_region(..).start_position(start);
            emitter.play(sound.volume(Decibels::SILENCE))
        })
        .collect()
}

/// Blends the loops of 3, 8, and 24 talkers.  `raise` lifts voices over
/// noise, in dB.
pub(crate) fn set_murmurs(loops: &mut [StaticSoundHandle], talkers: f32, raise: f32) {
    for (i, l) in loops.iter_mut().enumerate() {
        let near = match i {
            0 => smoothstep(0.4, 1.5, talkers) * smoothstep(5.0, 3.0, talkers),
            1 => smoothstep(3.0, 5.0, talkers) * smoothstep(16.0, 10.0, talkers),
            _ => smoothstep(10.0, 16.0, talkers),
        };
        let spl = 50.0 + 9.0 * talkers.max(1.0).log10() + raise;
        let volume = near * speech_gain(spl);
        let volume = if volume < 1e-3 {
            Decibels::SILENCE
        } else {
            gain(volume)
        };
        l.set_volume(volume, ease(0.4));
    }
}

/// 0 in winter to 1 in July and August.
fn summer(day: u16) -> f32 {
    smoothstep(150.0, 190.0, day as f32) * smoothstep(290.0, 255.0, day as f32)
}

/// One species, from recordings of the National Park Service.
struct Species {
    file: &'static str,
    /// Clean stretches of the recording, in seconds.
    calls: &'static [(f32, f32)],
    /// Removes the wind and traffic below the call.
    low_cut: f32,
    /// First and last day of the year.
    season: (u16, u16),
    /// First and last hour.
    hours: (f32, f32),
    /// Calls per hour where the species is common.
    rate: f32,
    /// Greenery the species needs, 0 to 1.
    wild: f32,
    /// dB SPL at one meter.
    spl: f32,
}

const SPECIES: &[Species] = &[
    // Black-billed magpie.
    Species {
        file: "magpie.mp3",
        calls: &[(3.0, 8.3), (8.8, 11.2), (11.2, 13.2)],
        low_cut: 700.0,
        season: (1, 366),
        hours: (6.0, 19.5),
        rate: 40.0,
        wild: 0.2,
        spl: 88.0,
    },
    // American robin.
    Species {
        file: "robin.mp3",
        calls: &[(0.4, 3.1), (7.8, 13.6), (17.8, 23.2), (26.4, 32.0)],
        low_cut: 1500.0,
        season: (65, 225),
        hours: (4.5, 21.0),
        rate: 80.0,
        wild: 0.25,
        spl: 85.0,
    },
    // Northern flicker.
    Species {
        file: "flicker.mp3",
        calls: &[(0.2, 4.6)],
        low_cut: 1100.0,
        season: (60, 180),
        hours: (6.0, 19.0),
        rate: 14.0,
        wild: 0.3,
        spl: 88.0,
    },
    // Canada goose: flocks winter in Denver's parks.
    Species {
        file: "goose.mp3",
        calls: &[(3.5, 13.0), (13.0, 23.0)],
        low_cut: 260.0,
        season: (270, 80),
        hours: (6.0, 20.0),
        rate: 14.0,
        wild: 0.4,
        spl: 92.0,
    },
    // Red-winged blackbird, on ponds and ditches.
    Species {
        file: "blackbird.mp3",
        calls: &[(4.6, 6.0), (9.6, 10.9), (15.9, 17.7)],
        low_cut: 1500.0,
        season: (60, 210),
        hours: (5.0, 20.0),
        rate: 40.0,
        wild: 0.6,
        spl: 87.0,
    },
    // Western meadowlark, in open fields.
    Species {
        file: "meadowlark.mp3",
        calls: &[(1.9, 3.7), (11.5, 13.2), (21.0, 22.8)],
        low_cut: 1500.0,
        season: (70, 215),
        hours: (5.0, 20.0),
        rate: 60.0,
        wild: 0.8,
        spl: 90.0,
    },
];

const THUNDER: &str = "thunder.mp3";

struct Wildlife {
    loading: Receiver<(Option<usize>, Vec<StaticSoundData>)>,
    /// Calls by species, each at 100 dB SPL.
    calls: Vec<Vec<StaticSoundData>>,
    thunder: Option<StaticSoundData>,
    calling: Vec<(Emitter, StaticSoundHandle, DVec3)>,
    rng: Rng,
}

impl Wildlife {
    fn new(data: &Path, blocking: bool) -> Self {
        let (tx, loading) = channel();
        let dir = data.join("assets/sounds");
        let loader = std::thread::spawn(move || {
            let load = |file: &str| {
                let path = dir.join(file);
                rtd_core::files::read(&path)
                    .map_err(anyhow::Error::from)
                    .and_then(|b| Ok(StaticSoundData::from_cursor(Cursor::new(b))?))
                    .inspect_err(|e| tracing::warn!("no {}: {e}", path.display()))
                    .ok()
            };
            for (i, s) in SPECIES.iter().enumerate() {
                if let Some(sound) = load(s.file) {
                    let calls = s
                        .calls
                        .iter()
                        .map(|c| excerpt(&sound, *c, s.low_cut))
                        .collect();
                    let _ = tx.send((Some(i), calls));
                }
            }
            if let Some(sound) = load(THUNDER) {
                let _ = tx.send((None, vec![excerpt(&sound, (2.8, 34.0), 25.0)]));
            }
        });
        if blocking {
            let _ = loader.join();
        }
        Self {
            loading,
            calls: vec![Vec::new(); SPECIES.len()],
            thunder: None,
            calling: Vec::new(),
            rng: Rng::new(41),
        }
    }

    fn update(&mut self, mixer: &mut Mixer, scene: &Scene, weather: &Weather) {
        while let Ok((species, mut sounds)) = self.loading.try_recv() {
            match species {
                Some(i) => self.calls[i] = sounds,
                None => self.thunder = sounds.pop(),
            }
        }
        self.calling
            .retain(|(_, h, _)| h.state() != PlaybackState::Stopped);
        for (emitter, _, position) in &mut self.calling {
            mixer.locate(emitter, *position, None);
        }
        let a = &scene.ambience;
        if a.enclosure.covered() {
            return;
        }
        let hour = a.hour.rem_euclid(24.0);
        // Birds sing most around dawn, and shelter from rain and wind.
        let dawn = 1.0 + 1.5 * smoothstep(4.5, 5.5, hour) * smoothstep(9.0, 7.0, hour);
        let calm = (1.0 - weather.rain).max(0.0) * smoothstep(12.0, 5.0, weather.wind);
        for (s, calls) in SPECIES.iter().zip(&self.calls) {
            let (day, (first, last)) = (a.day_of_year, s.season);
            let season = if first <= last {
                (first..=last).contains(&day)
            } else {
                day >= first || day <= last
            };
            let awake = season && hour >= s.hours.0 && hour <= s.hours.1;
            let green = smoothstep(s.wild * 0.5, s.wild * 1.2, a.greenery);
            let rate = s.rate * dawn * calm * green / 3600.0;
            let due = self.rng.unit() < rate * scene.dt;
            if !awake || !due || calls.is_empty() || self.calling.len() >= 4 {
                continue;
            }
            let pick = (self.rng.unit() * calls.len() as f32) as usize % calls.len();
            let turn = self.rng.unit() as f64 * std::f64::consts::TAU;
            let away = self.rng.range(12.0, 60.0) as f64;
            let height = self.rng.range(2.0, 9.0) as f64;
            let offset = DVec3::new(turn.cos() * away, turn.sin() * away, height);
            let position = scene.listener.position + offset;
            let sound = calls[pick]
                .volume(gain(crate::dsp::level(s.spl)))
                .playback_rate(PlaybackRate(self.rng.range(0.96, 1.04) as f64));
            let spec = EmitterSpec::point(Mount::World);
            let Some(mut emitter) = mixer.emitter(Bus::Ambience, spec) else {
                return;
            };
            mixer.locate(&mut emitter, position, None);
            if let Some(handle) = emitter.play(sound) {
                self.calling.push((emitter, handle, position));
            }
        }
    }
}

/// Cuts out a stretch of a recording, removes low frequencies, and brings the
/// loudest half second to an RMS of 1.
fn excerpt(sound: &StaticSoundData, (from, to): (f32, f32), low_cut: f32) -> StaticSoundData {
    let fs = sound.sample_rate as f32;
    let end = ((to * fs) as usize).min(sound.frames.len());
    let start = ((from * fs) as usize).min(end);
    let mut filters = [Svf::new(low_cut, 0.7, fs); 2];
    let mut samples: Vec<f32> = sound.frames[start..end]
        .iter()
        .map(|f| {
            let x = f.as_mono().left;
            filters.iter_mut().fold(x, |x, filter| filter.high(x))
        })
        .collect();
    let power = |block: &[f32]| block.iter().map(|x| x * x).sum::<f32>() / block.len() as f32;
    let loudest = samples
        .chunks(fs as usize / 2)
        .map(power)
        .fold(1e-9, f32::max);
    let gain = loudest.sqrt().recip();
    let seconds = samples.len() as f32 / fs;
    for (i, x) in samples.iter_mut().enumerate() {
        let t = i as f32 / fs;
        *x *= gain * smoothstep(0.0, 0.12, t) * smoothstep(seconds, seconds - 0.3, t);
    }
    StaticSoundData {
        sample_rate: sound.sample_rate,
        frames: samples.into_iter().map(Frame::from_mono).collect(),
        settings: Default::default(),
        slice: None,
    }
}
