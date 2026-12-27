//! Sound for the simulator.  Call [`AudioEngine::update`] once per frame with
//! everything near the listener, and [`AudioEngine::play`] for events.

mod acoustics;
mod bank;
mod dsp;
mod foley;
mod mixer;
mod scene;
mod source;
mod synth;
mod tones;
mod vehicle;
mod voice;
mod world;

use std::path::Path;

use glam::{DQuat, DVec3};
use rtd_core::vehicle::{Controls, VehicleSpec, VehicleState};
use rtd_core::voice::RiderVoice;

use mixer::OutputSettings;
use scene::Mix;

pub use foley::Foley;
pub use synth::ambience::CarKind;
pub use synth::signal::BLINK_PERIOD;
pub use synth::tires::Pavement;
pub use tones::Tone;

/// Identifies one bus, or one car of a train.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VehicleId(pub u64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Exterior,
    Cab(VehicleId),
    Cabin(VehicleId),
}

impl Place {
    pub fn vehicle(self) -> Option<VehicleId> {
        match self {
            Place::Exterior => None,
            Place::Cab(id) | Place::Cabin(id) => Some(id),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Listener {
    pub position: DVec3,
    /// Rotates head axes (x forward, y left, z up) into the world.
    pub orientation: DQuat,
    pub place: Place,
}

impl Default for Listener {
    fn default() -> Self {
        Self {
            position: DVec3::ZERO,
            orientation: DQuat::IDENTITY,
            place: Place::Exterior,
        }
    }
}

/// Linear gains, 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Volumes {
    pub master: f32,
    pub vehicle: f32,
    pub traffic: f32,
    pub ambience: f32,
    pub announcements: f32,
    pub voices: f32,
    pub radio: f32,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            master: 1.0,
            vehicle: 1.0,
            traffic: 1.0,
            ambience: 1.0,
            announcements: 1.0,
            voices: 1.0,
            radio: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Weather {
    /// 0 to 1, drizzle to downpour.
    pub rain: f32,
    /// Snow on the ground, 0 to 1, which hushes the city.
    pub snow_cover: f32,
    /// Meters per second.
    pub wind: f32,
    pub celsius: f32,
    /// Water on the road, 0 dry to 1 standing.
    pub wetness: f32,
}

impl Default for Weather {
    fn default() -> Self {
        Self {
            rain: 0.0,
            snow_cover: 0.0,
            wind: 2.0,
            celsius: 18.0,
            wetness: 0.0,
        }
    }
}

/// What surrounds the listener, for echoes and shelter from the weather.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Enclosure {
    #[default]
    Open,
    /// Between tall buildings.
    Street,
    Garage,
    Tunnel,
    /// The underground bus concourse at Union Station, and similar halls.
    Concourse,
}

impl Enclosure {
    fn covered(self) -> bool {
        !matches!(self, Enclosure::Open | Enclosure::Street)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Ambience {
    /// Service hour; hours past 24 wrap.
    pub hour: f32,
    /// 1 to 366.
    pub day_of_year: u16,
    /// Traffic nearby which is too far to simulate, 0 to 1.
    pub traffic: f32,
    /// Density of buildings, 0 to 1.
    pub urban: f32,
    /// Trees and fields, 0 to 1.
    pub greenery: f32,
    pub enclosure: Enclosure,
}

impl Default for Ambience {
    fn default() -> Self {
        Self {
            hour: 12.0,
            day_of_year: 160,
            traffic: 0.4,
            urban: 0.5,
            greenery: 0.3,
            enclosure: Enclosure::Open,
        }
    }
}

/// A bus, or one car of a train.
#[derive(Clone, Copy, Debug)]
pub struct VehicleInput<'a> {
    pub id: VehicleId,
    pub spec: &'a VehicleSpec,
    pub state: &'a VehicleState,
    /// Without controls, the engine judges the pedals from the motion.
    pub controls: Option<&'a Controls>,
    pub details: Details,
}

/// What a vehicle's sound needs beyond [`VehicleState`].  Leave a field of
/// `None` for an estimate.
#[derive(Clone, Copy, Debug)]
pub struct Details {
    /// A car behind the first of a train, whose horn and bell stay silent.
    pub trailing: bool,
    pub engine_off: bool,
    pub passengers: u16,
    /// Blower speed, 0 to 1.
    pub hvac: f32,
    pub cooling: bool,
    /// Open windows, 0 to 1.
    pub windows_open: f32,
    pub cab_window: f32,
    /// How loose and rattly the body is, 0 to 1.
    pub wear: f32,
    /// 0 to 1.
    pub retarder: Option<f32>,
    pub compressor: Option<bool>,

    pub pavement: Pavement,
    /// 0 new pavement or rail to 1 broken or corrugated.
    pub roughness: f32,
    /// Meters between pavement or rail joints, or 0 without joints.
    pub joints: f32,
    /// Sideways tire slide in meters per second.
    pub tire_scrub: Option<f32>,
    pub abs_active: bool,

    /// Track curvature in 1/m.
    pub curvature: Option<f32>,
    /// Track set in a street.
    pub embedded_track: bool,
    /// Increment when the front of the car reaches a switch or rail crossing.
    pub switches: u32,
    pub track_brakes: bool,
    /// Share of the most current the car draws.
    pub line_current: Option<f32>,
    /// Raised, with the wire live.
    pub pantograph: bool,
    /// Sounds long, long, short, long, from when set until cleared.  Clear
    /// once the front of the train is in the crossing.
    pub crossing_signal: bool,
}

impl Default for Details {
    fn default() -> Self {
        Self {
            trailing: false,
            engine_off: false,
            passengers: 0,
            hvac: 0.5,
            cooling: false,
            windows_open: 0.0,
            cab_window: 0.0,
            wear: 0.4,
            retarder: None,
            compressor: None,
            pavement: Pavement::Asphalt,
            roughness: 0.2,
            joints: 0.0,
            tire_scrub: None,
            abs_active: false,
            curvature: None,
            embedded_track: false,
            switches: 0,
            track_brakes: false,
            line_current: None,
            pantograph: true,
            crossing_signal: false,
        }
    }
}

/// Traffic other than RTD's vehicles.
#[derive(Clone, Copy, Debug)]
pub struct CarInput {
    pub id: u64,
    pub position: DVec3,
    /// Meters per second.
    pub speed: f32,
    pub throttle: f32,
    pub kind: CarKind,
    pub pavement: Pavement,
    pub horn: bool,
    pub siren: bool,
}

/// Something other than a vehicle which sounds continuously.
#[derive(Clone, Copy, Debug)]
pub struct Fixture {
    pub id: u64,
    pub position: DVec3,
    pub kind: FixtureKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FixtureKind {
    CrossingBell {
        ringing: bool,
    },
    /// People waiting or walking by.
    Crowd {
        people: u16,
    },
    /// Ventilation, escalators, and other machinery, 0 to 1.
    Machinery {
        level: f32,
    },
    /// A wheeled suitcase; move the fixture along with the owner.
    Suitcase {
        speed: f32,
    },
}

/// Everything near the listener this frame.  Order is irrelevant, and the
/// engine drops whatever is too far to hear.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene<'a> {
    /// Seconds since the last update.
    pub dt: f32,
    pub listener: Listener,
    pub weather: Weather,
    pub ambience: Ambience,
    pub vehicles: &'a [VehicleInput<'a>],
    pub cars: &'a [CarInput],
    pub fixtures: &'a [Fixture],
}

/// A place which may move with a vehicle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    World(DVec3),
    /// Meters in body axes from the vehicle's origin.
    Aboard(VehicleId, DVec3),
}

/// Values for the `{names}` in a template, e.g., `[("stop", "Civic Center Station")]`.
/// `routes` takes several values separated by commas, and `vehicle` takes a
/// fleet number.
pub type Variables<'a> = &'a [(&'a str, &'a str)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radio {
    Dispatch,
    /// A second dispatcher.
    Relief,
    /// The player, or another operator.
    Operator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Manner {
    Murmur,
    Normal,
    Raised,
    Shout,
}

#[derive(Clone, Copy, Debug)]
pub enum Event<'a> {
    /// Queues an announcement from `assets/service/announcements.toml`.  For
    /// a train, send the event to each car.  Stop names are as written in the
    /// network pack.
    Announce {
        vehicle: VehicleId,
        id: &'a str,
        variables: Variables<'a>,
    },
    /// Queues several announcements which no other line may split.
    Announcements {
        vehicle: VehicleId,
        ids: &'a [&'a str],
        variables: Variables<'a>,
    },
    /// The operator speaks over the PA, which cuts off the automatic voice.
    Operator {
        vehicle: VehicleId,
        /// A template: operator phrases, or operator lines from
        /// `assets/service/speech.toml`.
        text: &'a str,
        variables: Variables<'a>,
        outside: bool,
    },
    /// Radio traffic in the listener's vehicle, e.g.,
    /// `Bus {vehicle}.  You're clear to leave.`
    Radio {
        from: Radio,
        text: &'a str,
        variables: Variables<'a>,
    },
    /// Text without a recording plays as an unintelligible mumble of about the
    /// same length.
    Speak {
        spot: Spot,
        /// Selects from [`AudioEngine::rider_voices`], wrapping around.
        voice: u16,
        text: &'a str,
        manner: Manner,
    },
    Tone {
        spot: Spot,
        tone: Tone,
    },
    Foley {
        spot: Spot,
        foley: Foley,
        /// 0 to 1.
        strength: f32,
    },
    Impact {
        spot: Spot,
        /// 0 to 1.
        strength: f32,
        /// A collision, as opposed to a tire against a curb.
        metal: bool,
    },
    Thunder {
        /// Meters.  The engine delays the sound by the travel time.
        distance: f32,
    },
}

pub struct AudioEngine {
    mix: Option<Mix>,
}

impl AudioEngine {
    /// Plays on the default device.  Without a device, or without the voice
    /// pack, the engine logs a warning and leaves out what is missing.
    pub fn new(data_dir: &Path, volumes: Volumes) -> Self {
        let mix = Mix::new(OutputSettings::Device, data_dir, volumes)
            .inspect_err(|e| tracing::warn!("no sound: {e:#}"))
            .ok();
        Self { mix }
    }

    /// Plays into memory, through [`AudioEngine::render`].
    pub fn offline(data_dir: &Path, volumes: Volumes, sample_rate: u32) -> anyhow::Result<Self> {
        let mix = Mix::new(OutputSettings::Offline(sample_rate), data_dir, volumes)?;
        Ok(Self { mix: Some(mix) })
    }

    pub fn set_volumes(&mut self, volumes: Volumes) {
        if let Some(mix) = &mut self.mix {
            mix.mixer.set_volumes(volumes);
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        if let Some(mix) = &mut self.mix {
            mix.mixer.set_paused(paused);
        }
    }

    pub fn rider_voices(&self) -> &[RiderVoice] {
        self.mix.as_ref().map_or(&[], |m| m.rider_voices())
    }

    pub fn update(&mut self, scene: &Scene) {
        if let Some(mix) = &mut self.mix {
            mix.update(scene);
        }
    }

    pub fn play(&mut self, event: Event) {
        if let Some(mix) = &mut self.mix {
            mix.play(event);
        }
    }

    /// Appends interleaved stereo to `out`.  Offline engines only; alternate
    /// with `update`, passing `dt * sample_rate` frames.
    pub fn render(&mut self, frames: usize, out: &mut Vec<f32>) {
        if let Some(mix) = &mut self.mix {
            let start = out.len();
            out.resize(start + frames * 2, 0.0);
            mix.mixer.render(&mut out[start..]);
        }
    }
}
