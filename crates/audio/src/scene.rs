//! Keeps the set of playing sounds in step with the scene, and schedules
//! speech.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use glam::{DQuat, DVec3};
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use kira::{Decibels, StartTime};
use rtd_core::voice::{RiderVoice, next_station};
use serde::Deserialize;
use tracing::{debug, warn};

use crate::acoustics::Mount;
use crate::dsp::{Rng, level};
use crate::mixer::{
    Bus, Emitter, EmitterSpec, Mixer, OutputSettings, body_point, ease, speech_gain,
};
use crate::source::Speaker;
use crate::tones::{self, Tone};
use crate::vehicle::{self, Rig};
use crate::voice::{GAP, Paused, Voices};
use crate::world::World;
use crate::*;

/// Vehicles other than the listener's which sound at once.
const VEHICLES: usize = 7;
const VEHICLE_RANGE: f64 = 400.0;
/// Seconds from the ding to "Stop requested".
const DING: f64 = 1.1;
/// Seconds an announcement may wait for its turn.
const PATIENCE: f64 = 20.0;
/// Riders and other brief sounds at once.
const TRANSIENTS: usize = 40;

#[derive(Deserialize)]
struct Script {
    announcements: Vec<Announcement>,
    exterior_volume: ExteriorVolume,
    station_names: HashMap<String, String>,
}

#[derive(Deserialize)]
struct Announcement {
    id: String,
    service: String,
    #[serde(rename = "where")]
    place: String,
    text: String,
    chime: Option<String>,
    /// Played only at these stations.
    #[serde(default)]
    stations: Vec<String>,
}

#[derive(Deserialize)]
struct ExteriorVolume {
    night_steps: f32,
    night_from: String,
    night_until: String,
}

/// A loudspeaker which says one thing at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Channel {
    Interior(VehicleId),
    Exterior(VehicleId),
    Radio,
}

#[derive(Default)]
struct Queue {
    lines: VecDeque<(f64, Line, Vec<Paused<StaticSoundData>>)>,
    playing: Vec<StaticSoundHandle>,
    until: f64,
}

struct Line {
    channel: Channel,
    spl: f32,
    /// Plays before the words.
    chime: Option<Tone>,
    /// Goes before the lines which wait, but not before this time, when the
    /// ding has rung.
    first: Option<f64>,
}

/// Speech waiting for its clips.
enum Request {
    Line(Line),
    Rider {
        spot: Spot,
        spl: f32,
        /// The clip says something else, so blur the words.
        mumble: bool,
    },
    Murmurs,
}

struct Transient {
    emitter: Emitter,
    spot: Spot,
    until: f64,
}

#[derive(Clone, Copy)]
struct Pose {
    position: DVec3,
    orientation: DQuat,
    joint: Option<f32>,
    articulation: f32,
}

pub(crate) struct Mix {
    pub mixer: Mixer,
    script: Script,
    voices: Option<Voices>,
    requests: HashMap<u64, Request>,
    queues: HashMap<Channel, Queue>,
    transients: Vec<Transient>,
    rigs: Vec<Rig>,
    /// Fading out.
    leaving: Vec<(f64, Rig)>,
    /// The vehicle the listener is in, or was in last.
    own: Option<VehicleId>,
    poses: HashMap<VehicleId, Pose>,
    world: World,
    murmurs: Vec<StaticSoundData>,
    tones: HashMap<Tone, StaticSoundData>,
    rng: Rng,
    clock: f64,
    listener: Listener,
    ambience: Ambience,
}

impl Mix {
    pub fn new(settings: OutputSettings, data: &Path, volumes: Volumes) -> Result<Self> {
        let offline = matches!(settings, OutputSettings::Offline(_));
        let mixer = Mixer::new(settings, volumes)?;
        let mut voices = Voices::open(data, offline)
            .inspect_err(|e| warn!("no voices: {e:#}"))
            .ok();
        let mut requests = HashMap::new();
        if let Some(v) = &mut voices {
            let clips = ["3", "8", "24"]
                .iter()
                .filter_map(|n| Some((v.find("murmur", n)?, 0.0)))
                .collect();
            requests.insert(v.load(clips), Request::Murmurs);
        }
        Ok(Self {
            world: World::new(&mixer, data, offline),
            mixer,
            script: rtd_core::assets::load("service/announcements.toml")?,
            voices,
            requests,
            queues: HashMap::new(),
            transients: Vec::new(),
            rigs: Vec::new(),
            leaving: Vec::new(),
            own: None,
            poses: HashMap::new(),
            murmurs: Vec::new(),
            tones: HashMap::new(),
            rng: Rng::new(20_251),
            clock: 0.0,
            listener: Listener::default(),
            ambience: Ambience::default(),
        })
    }

    pub fn rider_voices(&self) -> &[RiderVoice] {
        self.voices.as_ref().map_or(&[], |v| v.riders())
    }

    pub fn update(&mut self, scene: &Scene) {
        self.clock += scene.dt as f64;
        self.listener = scene.listener;
        self.ambience = scene.ambience;
        let place = scene.listener.place;

        // Where the listener stands along the vehicle.
        let along = |v: &VehicleInput| {
            (v.state.orientation.inverse() * (scene.listener.position - v.state.position)).x
        };
        let shells = scene
            .vehicles
            .iter()
            .map(|v| (v.id, vehicle::shell(v, along(v), place)))
            .collect();
        self.mixer
            .listen(scene.listener, shells, scene.ambience.enclosure, scene.dt);

        let mut weather = scene.weather;
        if scene.ambience.enclosure.covered() {
            weather.rain = 0.0;
            weather.wind *= 0.15;
        }

        self.receive_clips();
        self.update_vehicles(scene, &weather, along);
        self.world
            .update(&mut self.mixer, scene, &weather, &self.murmurs, self.clock);
        self.update_speech();

        let clock = self.clock;
        self.transients.retain(|t| t.until > clock);
        for t in &mut self.transients {
            let (position, id) = resolve(&self.poses, t.spot, scene.listener.position);
            self.mixer.locate(&mut t.emitter, position, id);
        }
    }

    fn update_vehicles(
        &mut self,
        scene: &Scene,
        weather: &Weather,
        along: impl Fn(&VehicleInput) -> f64,
    ) {
        self.own = scene.listener.place.vehicle().or(self.own);
        self.poses.clear();
        let mut near: Vec<(f64, &VehicleInput)> = Vec::new();
        for v in scene.vehicles {
            let pose = Pose {
                position: v.state.position,
                orientation: v.state.orientation,
                joint: v.spec.articulation,
                articulation: v.state.articulation,
            };
            self.poses.insert(v.id, pose);
            let middle = v.state.position
                - v.state.orientation * DVec3::new(v.spec.length as f64 / 2.0, 0.0, 0.0);
            let distance = middle.distance(scene.listener.position);
            // Vehicles already sounding keep their place against others at
            // nearly the same distance.
            let known = self.rigs.iter().any(|r| r.id == v.id);
            let rank = match (self.own == Some(v.id), known) {
                (true, _) => -1.0,
                (_, true) => distance * 0.85,
                _ => distance,
            };
            if rank < VEHICLE_RANGE {
                near.push((rank, v));
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(VEHICLES + 1);

        let keep: HashSet<(VehicleId, bool)> = near
            .iter()
            .map(|(_, v)| (v.id, self.own == Some(v.id)))
            .collect();
        for i in (0..self.rigs.len()).rev() {
            if !keep.contains(&(self.rigs[i].id, self.rigs[i].is_own())) {
                let mut rig = self.rigs.swap_remove(i);
                rig.fade_out();
                self.leaving.push((self.clock + 0.4, rig));
            }
        }
        let clock = self.clock;
        self.leaving.retain(|(until, _)| *until > clock);

        for (_, v) in near {
            let i = match self.rigs.iter().position(|r| r.id == v.id) {
                Some(i) => i,
                None => {
                    let own = self.own == Some(v.id);
                    self.rigs
                        .push(Rig::new(&mut self.mixer, v, own, &self.murmurs));
                    self.rigs.len() - 1
                }
            };
            self.rigs[i].update(&self.mixer, v, weather, along(v), scene.dt);
        }
    }

    pub fn play(&mut self, event: Event) {
        match event {
            Event::Announce {
                vehicle,
                id,
                variables,
            } => self.announce(vehicle, &[id], variables),
            Event::Announcements {
                vehicle,
                ids,
                variables,
            } => self.announce(vehicle, ids, variables),
            Event::Operator {
                vehicle,
                text,
                variables,
                outside,
            } => {
                let channel = if outside {
                    Channel::Exterior(vehicle)
                } else {
                    Channel::Interior(vehicle)
                };
                if let Some(q) = self.queues.get_mut(&channel) {
                    q.lines.clear();
                    q.playing.iter_mut().for_each(|h| h.stop(ease(0.08)));
                    q.until = self.clock;
                }
                let spl = if outside { 84.0 } else { 80.0 };
                let line = Line {
                    channel,
                    spl,
                    chime: None,
                    first: None,
                };
                self.say("operator", &[text], variables, line);
            }
            Event::Radio {
                from,
                text,
                variables,
            } => {
                let voice = match from {
                    Radio::Dispatch => "dispatch",
                    Radio::Relief => "dispatch-2",
                    Radio::Operator => "operator",
                };
                let line = Line {
                    channel: Channel::Radio,
                    spl: 77.0,
                    chime: None,
                    first: None,
                };
                self.say(voice, &[text], variables, line);
            }
            Event::Speak {
                spot,
                voice,
                text,
                manner,
            } => self.speak(spot, voice, text, manner),
            Event::Tone { spot, tone } => {
                let data = self.tone(tone);
                self.transient(
                    spot,
                    Bus::Vehicle,
                    data,
                    level(tone.spl()) * 1.4,
                    None,
                    Mount::Interior,
                );
            }
            Event::Foley {
                spot,
                foley,
                strength,
            } => {
                let seed = (self.rng.unit() * 1e6) as u32;
                let data = self.mixer.one_shot(foley.render(seed, self.mixer.fs));
                let amplitude = level(foley.spl() - 14.0 * (1.0 - strength.clamp(0.0, 1.0)));
                let mount = if foley.below_floor() {
                    Mount::Frame
                } else {
                    Mount::Interior
                };
                self.transient(spot, Bus::Vehicle, data, amplitude, None, mount);
            }
            Event::Impact {
                spot,
                strength,
                metal,
            } => {
                let samples = tones::impact(strength, metal, self.mixer.fs);
                let data = self.mixer.one_shot(samples);
                let spl = if metal { 96.0 } else { 84.0 } + 18.0 * strength;
                self.transient(
                    spot,
                    Bus::Vehicle,
                    data,
                    level(spl) * 2.0,
                    None,
                    Mount::Interior,
                );
            }
            Event::Thunder { distance } => {
                // Close strikes crack, which the distant recording lacks.
                let recorded = self.world.thunder().filter(|_| distance > 1200.0);
                let data = recorded.unwrap_or_else(|| {
                    let seed = (self.rng.unit() * 1e6) as u32;
                    self.mixer
                        .one_shot(tones::thunder(distance, seed, self.mixer.fs))
                });
                let travel = Duration::from_secs_f32((distance / 340.0).min(60.0));
                let data = data.start_time(StartTime::Delayed(travel));
                let spl = 98.0 - 20.0 * (distance / 1000.0).max(0.2).log10();
                let turn = self.rng.unit() as f64 * std::f64::consts::TAU;
                let spot =
                    Spot::World(self.listener.position + DVec3::new(turn.cos(), turn.sin(), 0.4));
                self.transient(spot, Bus::Ambience, data, level(spl), None, Mount::Interior);
            }
        }
    }

    fn tone(&mut self, tone: Tone) -> StaticSoundData {
        self.tones
            .entry(tone)
            .or_insert_with(|| self.mixer.one_shot(tone.render(self.mixer.fs)))
            .clone()
    }

    fn announce(&mut self, vehicle: VehicleId, ids: &[&str], variables: Variables) {
        let mut entries = Vec::new();
        for id in ids {
            match self.script.announcements.iter().find(|a| a.id == *id) {
                Some(a) => entries.push(a),
                None => warn!("no announcement {id:?}"),
            }
        }
        let Some(a) = entries.first() else {
            return;
        };
        let is_here = |(k, v): &(&str, &str)| *k == "station" && a.stations.iter().any(|s| s == v);
        if !a.stations.is_empty() && !variables.iter().any(is_here) {
            return;
        }
        let (service, chime) = (a.service.clone(), a.chime.clone());
        let texts: Vec<String> = entries.iter().map(|a| a.text.clone()).collect();
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        let variables: Vec<(&str, String)> = variables
            .iter()
            .map(|&(k, v)| {
                let name = match service.as_str() {
                    "light-rail" => self.script.station_names.get(v).map_or(v, String::as_str),
                    _ => v,
                };
                let name = if k == "next" {
                    next_station(name)
                } else {
                    name
                };
                (k, name.to_owned())
            })
            .collect();
        let variables: Vec<(&str, &str)> = variables.iter().map(|(k, v)| (*k, &**v)).collect();
        let mut line = if a.place == "exterior" {
            let e = &self.script.exterior_volume;
            let hour = self.ambience.hour.rem_euclid(24.0);
            let night = hour >= clock_hours(&e.night_from) || hour < clock_hours(&e.night_until);
            // Assume 3 dB per step, and as much again beside a busy street.
            let steps = if night { e.night_steps } else { 0.0 } + self.ambience.traffic * 1.5;
            Line {
                channel: Channel::Exterior(vehicle),
                spl: 80.0 + 3.0 * steps,
                chime: None,
                first: None,
            }
        } else {
            Line {
                channel: Channel::Interior(vehicle),
                spl: 79.0,
                chime: None,
                first: None,
            }
        };
        match chime.as_deref() {
            Some("two-tone") => line.chime = Some(Tone::TrainChime),
            Some(_) if self.own == Some(vehicle) => {
                line.first = Some(self.clock + DING);
                // The chime sounds at once, even over another announcement.
                let ceiling = Spot::Aboard(vehicle, DVec3::new(-2.0, 0.0, 2.2));
                let data = self.tone(Tone::StopRequested);
                self.transient(
                    ceiling,
                    Bus::Announcements,
                    data,
                    level(Tone::StopRequested.spl()),
                    None,
                    Mount::Interior,
                );
            }
            _ => {}
        }
        self.say(&service, &texts, &variables, line);
    }

    fn say(&mut self, voice: &str, templates: &[&str], variables: Variables, line: Line) {
        let audible = match line.channel {
            Channel::Interior(id) => self.own == Some(id),
            Channel::Exterior(id) => self.rigs.iter().any(|r| r.id == id),
            Channel::Radio => self.own.is_some(),
        };
        let Some(voices) = self.voices.as_mut().filter(|_| audible) else {
            return;
        };
        let variables = variables.iter().map(|(k, v)| (*k, v.to_string())).collect();
        let clips: Vec<_> = templates
            .iter()
            .flat_map(|t| voices.compose(voice, t, &variables))
            .collect();
        if !clips.is_empty() {
            self.requests
                .insert(voices.load(clips), Request::Line(line));
        }
    }

    fn speak(&mut self, spot: Spot, voice: u16, text: &str, manner: Manner) {
        let (position, _) = resolve(&self.poses, spot, self.listener.position);
        let Some(voices) = &mut self.voices else {
            return;
        };
        if voices.riders().is_empty() || position.distance(self.listener.position) > 45.0 {
            return;
        }
        let spl = match manner {
            Manner::Murmur => 52.0,
            Manner::Normal => 63.0,
            Manner::Raised => 71.0,
            Manner::Shout => 81.0,
        };
        let name = voices.riders()[voice as usize % voices.riders().len()]
            .name
            .clone();
        let (clip, mumble) = match voices.find(&name, text) {
            Some(clip) => (Some(clip), false),
            None => {
                debug!("no recording of {text:?}");
                (voices.similar(&name, text.len()), true)
            }
        };
        if let Some(clip) = clip {
            self.requests.insert(
                voices.load(vec![(clip, 0.0)]),
                Request::Rider { spot, spl, mumble },
            );
        }
    }

    fn receive_clips(&mut self) {
        while let Some((ticket, mut clips)) = self.voices.as_mut().and_then(Voices::ready) {
            match self.requests.remove(&ticket) {
                Some(Request::Line(line)) => {
                    if let Some(tone) = line.chime {
                        clips.insert(0, (self.tone(tone), GAP));
                    }
                    let queue = self.queues.entry(line.channel).or_default();
                    if line.first.is_some() {
                        queue.lines.push_front((self.clock, line, clips));
                    } else {
                        queue.lines.push_back((self.clock, line, clips));
                    }
                }
                Some(Request::Rider { spot, spl, mumble }) => {
                    if let Some((clip, _)) = clips.into_iter().next() {
                        let gain = speech_gain(if mumble { spl - 4.0 } else { spl });
                        let blur = mumble.then_some(Speaker::MUFFLED);
                        self.transient(
                            spot,
                            Bus::Voices,
                            clip.reverse(mumble),
                            gain,
                            blur,
                            Mount::Interior,
                        );
                    }
                }
                Some(Request::Murmurs) => {
                    self.murmurs = clips.into_iter().map(|(clip, _)| clip).collect();
                }
                None => {}
            }
        }
    }

    /// Plays the next line on each loudspeaker which has finished its last.
    fn update_speech(&mut self) {
        let clock = self.clock;
        let mut talking = false;
        for (channel, queue) in &mut self.queues {
            if clock >= queue.until {
                queue.playing.clear();
                queue.lines.retain(|(since, ..)| clock - since < PATIENCE);
                if let Some((_, line, clips)) = queue.lines.pop_front() {
                    let emitter = match channel {
                        Channel::Interior(id) => {
                            rig(&mut self.rigs, *id).and_then(|r| r.interior_pa.as_mut())
                        }
                        Channel::Exterior(id) => {
                            rig(&mut self.rigs, *id).and_then(|r| r.exterior_pa.as_mut())
                        }
                        Channel::Radio => self
                            .own
                            .and_then(|id| rig(&mut self.rigs, id))
                            .and_then(|r| r.radio.as_mut()),
                    };
                    if let Some((emitter, _)) = emitter {
                        let mut at = line.first.map_or(0.0, |t| (t - clock).max(0.0));
                        for (clip, pause) in clips {
                            let length = clip.duration().as_secs_f64();
                            let clip = clip
                                .volume(gain(speech_gain(line.spl)))
                                .start_time(StartTime::Delayed(Duration::from_secs_f64(at)));
                            queue.playing.extend(emitter.play(clip));
                            at += length + pause;
                        }
                        queue.until = clock + at + 0.35;
                    }
                }
            }
            if clock < queue.until {
                talking |= match channel {
                    Channel::Interior(_) | Channel::Radio => {
                        self.listener.place.vehicle().is_some()
                    }
                    Channel::Exterior(_) => false,
                };
            }
        }
        self.queues
            .retain(|_, q| clock < q.until || !q.lines.is_empty());
        self.mixer.duck(talking);
    }

    fn transient(
        &mut self,
        spot: Spot,
        bus: Bus,
        sound: StaticSoundData,
        amplitude: f32,
        effect: Option<Speaker>,
        aboard: Mount,
    ) {
        if self.transients.len() >= TRANSIENTS {
            return;
        }
        let mount = match spot {
            Spot::World(_) => Mount::World,
            Spot::Aboard(..) => aboard,
        };
        let delay = match sound.settings.start_time {
            StartTime::Delayed(d) => d,
            _ => Duration::ZERO,
        };
        let seconds = (delay + sound.duration()).as_secs_f64();
        let emitter = self
            .mixer
            .emitter_with(bus, EmitterSpec::point(mount), |t| match effect {
                Some(e) => t.with_effect(e),
                None => t,
            });
        let Some(mut emitter) = emitter else { return };
        let (position, id) = resolve(&self.poses, spot, self.listener.position);
        self.mixer.locate(&mut emitter, position, id);
        emitter.play(sound.volume(gain(amplitude)));
        // Leave time for the travel and the echo.
        self.transients.push(Transient {
            emitter,
            spot,
            until: self.clock + seconds + 1.0,
        });
    }
}

fn rig(rigs: &mut [Rig], id: VehicleId) -> Option<&mut Rig> {
    rigs.iter_mut().find(|r| r.id == id)
}

pub(crate) fn gain(linear: f32) -> Decibels {
    Decibels(20.0 * linear.max(1e-3).log10())
}

fn resolve(
    poses: &HashMap<VehicleId, Pose>,
    spot: Spot,
    fallback: DVec3,
) -> (DVec3, Option<VehicleId>) {
    match spot {
        Spot::World(p) => (p, None),
        Spot::Aboard(id, local) => {
            let position = poses.get(&id).map_or(fallback, |p| {
                body_point(p.position, p.orientation, p.joint, p.articulation, local)
            });
            (position, Some(id))
        }
    }
}

/// Hours in "20:00".
fn clock_hours(text: &str) -> f32 {
    let (h, m) = text.split_once(':').unwrap_or((text, "0"));
    h.parse().unwrap_or(0.0) + m.parse::<f32>().unwrap_or(0.0) / 60.0
}
