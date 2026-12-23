//! The kira track graph: one track per volume setting, two reverbs, and a
//! limiter on the way out.

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Result, anyhow};
use glam::{DQuat, DVec3};
use kira::backend::cpal::CpalBackend;
use kira::backend::{Backend, Renderer};
use kira::effect::reverb::ReverbBuilder;
use kira::listener::ListenerHandle;
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle, StaticSoundSettings};
use kira::track::{
    MainTrackBuilder, SendTrackBuilder, SendTrackHandle, SpatialTrackBuilder, SpatialTrackHandle,
    TrackBuilder, TrackHandle,
};
use kira::{AudioManager, AudioManagerSettings, Capacities, Decibels, Frame, Mix, Tween};
use triple_buffer::Input;

use crate::acoustics::{self, Mount, Shell};
use crate::bank::{Bank, BankHandle, Route, VoiceHandle};
use crate::dsp::level;
use crate::source::{Limiter, Path, Propagation};
use crate::synth::Synth;
use crate::{Enclosure, Listener, VehicleId, Volumes};

pub(crate) enum Output {
    Device(CpalBackend),
    Offline(Option<Box<Renderer>>),
}

#[derive(Default)]
pub(crate) enum OutputSettings {
    #[default]
    Device,
    Offline(u32),
}

impl Backend for Output {
    type Settings = OutputSettings;
    type Error = anyhow::Error;

    fn setup(settings: OutputSettings, buffer: usize) -> Result<(Self, u32)> {
        Ok(match settings {
            OutputSettings::Device => {
                let (device, rate) =
                    CpalBackend::setup(Default::default(), buffer).map_err(|e| anyhow!("{e}"))?;
                (Self::Device(device), rate)
            }
            OutputSettings::Offline(rate) => (Self::Offline(None), rate),
        })
    }

    fn start(&mut self, renderer: Renderer) -> Result<()> {
        match self {
            Self::Device(device) => device.start(renderer).map_err(|e| anyhow!("{e}")),
            Self::Offline(slot) => {
                *slot = Some(Box::new(renderer));
                Ok(())
            }
        }
    }
}

/// Which volume setting governs a sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bus {
    Vehicle,
    Traffic,
    Ambience,
    Announcements,
    Voices,
    Radio,
}

const BUSES: [Bus; 6] = [
    Bus::Vehicle,
    Bus::Traffic,
    Bus::Ambience,
    Bus::Announcements,
    Bus::Voices,
    Bus::Radio,
];

pub(crate) struct Mixer {
    pub manager: AudioManager<Output>,
    buses: Vec<TrackHandle>,
    /// One for each bus.
    banks: Vec<BankHandle>,
    room: SendTrackHandle,
    hall: SendTrackHandle,
    ears: ListenerHandle,
    pub fs: f32,
    listener: Listener,
    /// Each vehicle, as open as its doors and windows make it near the listener.
    shells: HashMap<VehicleId, Shell>,
    dt: f32,
    ducked: bool,
    volumes: Volumes,
}

fn decibels(linear: f32) -> Decibels {
    if linear < 1e-4 {
        Decibels::SILENCE
    } else {
        Decibels(20.0 * linear.log10())
    }
}

pub(crate) fn ease(seconds: f32) -> Tween {
    Tween {
        duration: Duration::from_secs_f32(seconds.max(0.001)),
        ..Default::default()
    }
}

impl Mixer {
    pub fn new(settings: OutputSettings, volumes: Volumes) -> Result<Self> {
        // cpal reports the device's rate only to kira; synthesizers read the
        // rate from each block, and one-shots are resampled.
        let fs = match settings {
            OutputSettings::Offline(rate) => rate as f32,
            OutputSettings::Device => 48_000.0,
        };
        let mut manager = AudioManager::<Output>::new(AudioManagerSettings {
            capacities: Capacities {
                sub_track_capacity: 16,
                send_track_capacity: 4,
                ..Default::default()
            },
            main_track_builder: MainTrackBuilder::new().with_effect(Limiter),
            backend_settings: settings,
            ..Default::default()
        })?;
        let wet = |feedback, damping| {
            SendTrackBuilder::new()
                .volume(Decibels::SILENCE)
                .with_effect(
                    ReverbBuilder::new()
                        .feedback(feedback)
                        .damping(damping)
                        .mix(Mix::WET),
                )
        };
        let room = manager.add_send_track(wet(0.35, 0.6))?;
        let hall = manager.add_send_track(wet(0.86, 0.35))?;
        let mut buses = Vec::new();
        let mut banks = Vec::new();
        for _ in BUSES {
            let builder = TrackBuilder::new()
                .with_send(room.id(), Decibels::IDENTITY)
                .with_send(hall.id(), Decibels::IDENTITY);
            let mut track = manager.add_sub_track(builder)?;
            banks.push(track.play(Bank).map_err(|e| anyhow!("{e}"))?);
            buses.push(track);
        }
        let origin = mint::Vector3 {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        };
        let level = mint::Quaternion { v: origin, s: 1.0 };
        let ears = manager.add_listener(origin, level)?;
        let mut mixer = Self {
            manager,
            buses,
            banks,
            room,
            hall,
            ears,
            fs,
            listener: Listener::default(),
            shells: HashMap::new(),
            dt: 1.0 / 60.0,
            ducked: false,
            volumes: volumes.clone(),
        };
        mixer.set_volumes(volumes);
        Ok(mixer)
    }

    pub fn set_volumes(&mut self, volumes: Volumes) {
        self.volumes = volumes;
        self.apply_volumes(0.05);
    }

    fn apply_volumes(&mut self, seconds: f32) {
        let v = &self.volumes;
        let master = decibels(v.master);
        self.manager.main_track().set_volume(master, ease(seconds));
        for (track, bus) in self.buses.iter_mut().zip(BUSES) {
            let (volume, duck) = match bus {
                Bus::Vehicle => (v.vehicle, 4.0),
                Bus::Traffic => (v.traffic, 5.0),
                Bus::Ambience => (v.ambience, 6.0),
                Bus::Announcements => (v.announcements, 0.0),
                Bus::Voices => (v.voices, 3.0),
                Bus::Radio => (v.radio, 0.0),
            };
            let duck = if self.ducked { duck } else { 0.0 };
            track.set_volume(Decibels(decibels(volume).0 - duck), ease(seconds));
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        for track in &mut self.buses {
            if paused {
                track.pause(ease(0.15));
            } else {
                track.resume(ease(0.15));
            }
        }
    }

    /// Lowers everything but speech while someone important talks.
    pub fn duck(&mut self, on: bool) {
        if on != self.ducked {
            self.ducked = on;
            self.apply_volumes(if on { 0.2 } else { 0.7 });
        }
    }

    pub fn listen(
        &mut self,
        listener: Listener,
        shells: HashMap<VehicleId, Shell>,
        enclosure: Enclosure,
        dt: f32,
    ) {
        self.listener = listener;
        self.shells = shells;
        self.dt = dt.clamp(0.001, 0.1);
        let inside = listener.place.vehicle().is_some();
        let (room, hall) = match enclosure {
            Enclosure::Open => (-60.0, -60.0),
            Enclosure::Street => (-27.0, -34.0),
            Enclosure::Garage => (-14.0, -13.0),
            Enclosure::Tunnel => (-16.0, -11.0),
            Enclosure::Concourse => (-16.0, -9.0),
        };
        // A cabin has its own short reflections, and keeps most of the
        // outside's echo out.
        let (room, hall) = if inside {
            (-19.0f32, hall - 7.0)
        } else {
            (room, hall)
        };
        self.room.set_volume(Decibels(room), ease(0.5));
        self.hall.set_volume(Decibels(hall), ease(0.5));
    }

    /// Direction and distance from the listener, in kira's axes: x right, y
    /// up, and z behind.
    fn relative(&self, position: DVec3) -> (DVec3, mint::Vector3<f32>) {
        let offset = position - self.listener.position;
        let ear = self.listener.orientation.inverse() * offset;
        let ear = mint::Vector3 {
            x: -ear.y as f32,
            y: ear.z as f32,
            z: -ear.x as f32,
        };
        (offset, ear)
    }

    fn path(&self, offset: DVec3, mount: Mount, vehicle: Option<VehicleId>) -> Path {
        // Sound crosses the listener's walls, or else the source's.
        let walls = self.listener.place.vehicle().or(vehicle);
        let shell = walls.and_then(|id| self.shells.get(&id));
        let shell = shell.copied().unwrap_or_default();
        acoustics::path(offset, mount, vehicle, self.listener.place, shell)
    }

    pub fn emitter(&mut self, bus: Bus, spec: EmitterSpec) -> Option<Emitter> {
        self.emitter_with(bus, spec, |t| t)
    }

    /// `extra` adds effects ahead of the path to the listener.
    pub fn emitter_with(
        &mut self,
        bus: Bus,
        spec: EmitterSpec,
        extra: impl FnOnce(SpatialTrackBuilder) -> SpatialTrackBuilder,
    ) -> Option<Emitter> {
        let mut builder = SpatialTrackBuilder::new()
            .sound_capacity(spec.sounds)
            .sub_track_capacity(0)
            .persist_until_sounds_finish(false)
            .attenuation_function(None)
            .spatialization_strength(spec.spread);
        builder = extra(builder);
        let path = builder.add_effect(Propagation(Path::default()));
        let here = mint::Vector3 {
            x: 0.0,
            y: 0.0,
            z: -1.0,
        };
        let index = BUSES.iter().position(|b| *b == bus)?;
        let track = self.buses[index]
            .add_spatial_sub_track(self.ears.id(), here, builder)
            .inspect_err(|e| tracing::warn!("audio track: {e}"))
            .ok()?;
        Some(Emitter {
            track,
            path,
            mount: spec.mount,
        })
    }

    /// Adds a synthesizer.
    pub fn stem<S: Synth>(&self, bus: Bus, spec: EmitterSpec, synth: S) -> Stem<S> {
        let index = BUSES
            .iter()
            .position(|b| *b == bus)
            .expect("every bus is listed");
        Stem {
            params: self.banks[index].add(synth),
            mount: spec.mount,
            spread: spec.spread,
        }
    }

    /// Moves a source, and works out its path to the listener.
    pub fn locate(&self, source: &mut dyn Source, position: DVec3, vehicle: Option<VehicleId>) {
        let (offset, ear) = self.relative(position);
        source.aim(self.path(offset, source.mount(), vehicle), ear, self.dt);
    }

    pub fn one_shot(&self, samples: Vec<f32>) -> StaticSoundData {
        StaticSoundData {
            sample_rate: self.fs as u32,
            frames: samples.into_iter().map(Frame::from_mono).collect(),
            settings: StaticSoundSettings::default(),
            slice: None,
        }
    }

    /// Renders interleaved stereo.  Only for offline output.
    pub fn render(&mut self, out: &mut [f32]) {
        if let Output::Offline(Some(renderer)) = self.manager.backend_mut() {
            renderer.on_start_processing();
            renderer.process(out, 2);
        }
    }
}

pub(crate) struct EmitterSpec {
    pub mount: Mount,
    /// Sounds playing at once.
    pub sounds: usize,
    /// 0 surrounds the listener, and 1 comes from a point.
    pub spread: f32,
}

impl EmitterSpec {
    pub fn point(mount: Mount) -> Self {
        Self {
            mount,
            sounds: 2,
            spread: 0.75,
        }
    }

    pub fn spread(self, spread: f32) -> Self {
        Self { spread, ..self }
    }

    pub fn sounds(self, sounds: usize) -> Self {
        Self { sounds, ..self }
    }
}

/// Something with a position.
pub(crate) trait Source {
    fn mount(&self) -> Mount;
    /// `ear` is the position in kira's axes; see [`Mixer::relative`].
    fn aim(&mut self, path: Path, ear: mint::Vector3<f32>, dt: f32);
    /// Falls silent within a quarter second.
    fn fade_out(&mut self);
}

/// Plays clips from a position.
pub(crate) struct Emitter {
    track: SpatialTrackHandle,
    path: Input<Path>,
    mount: Mount,
}

impl Emitter {
    pub fn play(&mut self, sound: StaticSoundData) -> Option<StaticSoundHandle> {
        self.track
            .play(sound)
            .inspect_err(|e| tracing::debug!("audio: {e}"))
            .ok()
    }
}

impl Source for Emitter {
    fn mount(&self) -> Mount {
        self.mount
    }

    fn aim(&mut self, path: Path, ear: mint::Vector3<f32>, dt: f32) {
        self.path.write(path);
        self.track.set_position(ear, ease(dt));
    }

    fn fade_out(&mut self) {
        self.track.set_volume(Decibels::SILENCE, ease(0.25));
    }
}

/// One synthesizer at one position.
pub(crate) struct Stem<S: Synth> {
    pub params: VoiceHandle<S::Params>,
    mount: Mount,
    spread: f32,
}

impl<S: Synth> Source for Stem<S> {
    fn mount(&self) -> Mount {
        self.mount
    }

    fn aim(&mut self, path: Path, ear: mint::Vector3<f32>, _dt: f32) {
        let distance = (ear.x * ear.x + ear.y * ear.y + ear.z * ear.z).sqrt();
        // Within arm's reach, a source has no clear side.
        let side = ear.x / distance.max(0.7) * self.spread;
        let angle = (side + 1.0) * std::f32::consts::FRAC_PI_4;
        self.params.route.write(Route {
            path,
            left: angle.cos() * std::f32::consts::SQRT_2,
            right: angle.sin() * std::f32::consts::SQRT_2,
        });
    }

    fn fade_out(&mut self) {
        self.params.route.write(Route::default());
    }
}

/// Playback gain for a clip whose speech averages -20 dBFS, for `spl` dB at
/// one meter.
pub(crate) fn speech_gain(spl: f32) -> f32 {
    level(spl) / 0.1
}

/// Turns a point on a vehicle's body into a world position.  Points behind
/// the articulation joint swing with the rear section.
pub(crate) fn body_point(
    position: DVec3,
    orientation: DQuat,
    joint: Option<f32>,
    articulation: f32,
    local: DVec3,
) -> DVec3 {
    let local = match joint {
        Some(j) if local.x < -j as f64 => {
            let hinge = DVec3::new(-j as f64, 0.0, 0.0);
            hinge + DQuat::from_rotation_z(articulation as f64) * (local - hinge)
        }
        _ => local,
    };
    position + orientation * local
}
