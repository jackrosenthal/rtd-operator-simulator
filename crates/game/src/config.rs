//! Settings which the player changes, saved as TOML.

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use rtd_render::GpuArgs;
use serde::{Deserialize, Serialize};
use wgpu::DeviceType;

use crate::files;
use crate::input::Bindings;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub graphics: Graphics,
    pub sound: Sound,
    pub play: Play,
    pub race: Race,
    pub assists: Assists,
    pub steering: Steering,
    pub bindings: Bindings,
    /// Never saved.
    #[serde(skip)]
    pub flags: Flags,
}

/// Choices from the command line.
#[derive(clap::Args, Clone, Debug, PartialEq)]
pub struct Flags {
    /// Folder with the settings, saved shifts, screenshots, and logs.
    #[arg(id = "config", long = "config", value_name = "FOLDER", default_value_os_t = files::config_dir())]
    pub folder: PathBuf,
    /// With --menu-shots, leave out the menu.
    #[arg(long, requires = "menu_shots", help_heading = "Development")]
    pub bare: bool,
    /// Read the scenes behind the menu from this file, to try changes without a
    /// build.
    #[arg(long, value_name = "FILE", help_heading = "Development")]
    pub shots: Option<PathBuf>,
    /// Read the places for --places from this file.
    #[arg(long, value_name = "FILE", help_heading = "Development")]
    pub flights: Option<PathBuf>,
    /// Read where vehicles stand while the player picks one from this file.
    #[arg(long, value_name = "FILE", help_heading = "Development")]
    pub stands: Option<PathBuf>,
    #[command(flatten)]
    pub net: Net,
    #[command(flatten)]
    pub gpu: GpuArgs,
}

/// The local network of a bus race.
#[derive(clap::Args, Clone, Copy, Debug, PartialEq)]
pub struct Net {
    /// UDP port at which this game hosts a bus race.
    #[arg(long, value_name = "PORT", default_value_t = rtd_race::net::PORT)]
    pub race_port: u16,
    /// Milliseconds by which bus races send everything late, to try a slow
    /// network.
    #[arg(
        long,
        value_name = "MS",
        default_value_t = 0.0,
        help_heading = "Development"
    )]
    pub race_delay: f32,
    /// Milliseconds by which that delay varies.
    #[arg(
        long,
        value_name = "MS",
        default_value_t = 0.0,
        help_heading = "Development"
    )]
    pub race_jitter: f32,
    /// Percent of the packets which bus races lose.
    #[arg(
        long,
        value_name = "PERCENT",
        default_value_t = 0.0,
        help_heading = "Development"
    )]
    pub race_loss: f32,
}

impl Default for Net {
    fn default() -> Self {
        Self {
            race_port: rtd_race::net::PORT,
            race_delay: 0.0,
            race_jitter: 0.0,
            race_loss: 0.0,
        }
    }
}

impl Net {
    pub fn rough(&self) -> rtd_race::net::Rough {
        rtd_race::net::Rough {
            delay: self.race_delay,
            jitter: self.race_jitter,
            loss: self.race_loss,
        }
    }
}

impl Default for Flags {
    fn default() -> Self {
        Self {
            folder: files::config_dir(),
            bare: false,
            shots: None,
            flights: None,
            stands: None,
            net: Net::default(),
            gpu: GpuArgs::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Preset {
    Low,
    Medium,
    #[default]
    High,
    Ultra,
}

impl Preset {
    pub const ALL: [(Preset, &str); 4] = [
        (Preset::Low, "Low"),
        (Preset::Medium, "Medium"),
        (Preset::High, "High"),
        (Preset::Ultra, "Ultra"),
    ];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Graphics {
    /// Name of the adapter to use, instead of the fastest.
    pub adapter: Option<String>,
    /// The adapter which `preset` and `frame_limit` were chosen for.
    pub tuned_for: String,
    pub preset: Preset,
    pub render_scale: Option<f32>,
    /// Meters.
    pub view_distance: f64,
    /// Vertical, in degrees.
    pub field_of_view: f32,
    pub mirrors: bool,
    pub motion_blur: bool,
    /// Each only counts at the Ultra preset, on cards that trace rays.
    pub ray_reflections: bool,
    pub ray_sun_shadows: bool,
    pub ray_lamp_shadows: bool,
    pub ray_bounces: bool,
    pub vsync: bool,
    /// Frames per second, or 0 without a limit.  A limit saves power.
    pub frame_limit: u32,
    pub fullscreen: bool,
    pub ui_scale: f32,
    /// Shows the city behind the title.
    pub live_menu: bool,
}

impl Default for Graphics {
    fn default() -> Self {
        Self {
            adapter: None,
            tuned_for: String::new(),
            preset: Preset::High,
            render_scale: None,
            view_distance: 2000.0,
            field_of_view: 58.0,
            mirrors: true,
            motion_blur: false,
            ray_reflections: true,
            ray_sun_shadows: true,
            ray_lamp_shadows: true,
            ray_bounces: true,
            vsync: true,
            frame_limit: 60,
            fullscreen: false,
            ui_scale: 1.0,
            live_menu: true,
        }
    }
}

impl Graphics {
    /// Chooses the preset on the first start with an adapter.  Shared memory
    /// and power leave integrated graphics about a tenth of the speed of a
    /// dedicated card.
    pub fn tune(&mut self, adapter: &str, kind: DeviceType) {
        if self.tuned_for == adapter {
            return;
        }
        self.tuned_for = adapter.to_owned();
        (self.preset, self.frame_limit) = match kind {
            DeviceType::DiscreteGpu => (Preset::High, 0),
            DeviceType::IntegratedGpu => (Preset::Medium, 60),
            _ => (Preset::Low, 60),
        };
        self.view_distance = if kind == DeviceType::DiscreteGpu {
            2000.0
        } else {
            1200.0
        };
        tracing::info!("chose {:?} graphics for {adapter}", self.preset);
    }

    /// Meters of streets behind the title.  Few pictures load at once, and only
    /// in the direction of the camera.
    pub fn menu_distance(&self) -> f64 {
        match self.preset {
            Preset::Low => 1200.0,
            Preset::Medium => 1800.0,
            Preset::High => 2600.0,
            Preset::Ultra => 3500.0,
        }
    }

    pub fn renderer(&self) -> rtd_render::Settings {
        let mut s = rtd_render::Settings::new(match self.preset {
            Preset::Low => rtd_render::Quality::Low,
            Preset::Medium => rtd_render::Quality::Medium,
            Preset::High => rtd_render::Quality::High,
            Preset::Ultra => rtd_render::Quality::Ultra,
        });
        if let Some(scale) = self.render_scale {
            s.render_scale = scale.clamp(0.4, 1.0);
            s.frame_budget = 0.0;
        }
        if !self.mirrors {
            s.mirror_resolution = 0;
        }
        s.motion_blur = if self.motion_blur { 0.5 } else { 0.0 };
        s.ray_reflections &= self.ray_reflections;
        s.ray_sun_shadows &= self.ray_sun_shadows;
        s.ray_lamp_shadows &= self.ray_lamp_shadows;
        s.ray_bounces &= self.ray_bounces;
        s
    }
}

/// 0 to 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sound {
    pub master: f32,
    pub vehicle: f32,
    pub world: f32,
    pub voices: f32,
}

impl Default for Sound {
    fn default() -> Self {
        Self {
            master: 0.8,
            vehicle: 1.0,
            world: 1.0,
            voices: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Units {
    #[default]
    Imperial,
    Metric,
}

impl Units {
    pub fn speed(self, mps: f64) -> String {
        match self {
            Self::Imperial => format!("{:.0} mph", mps * 2.236_936),
            Self::Metric => format!("{:.0} km/h", mps * 3.6),
        }
    }

    pub fn distance(self, meters: f64) -> String {
        let m = meters.max(0.0);
        match self {
            Self::Imperial if m < 300.0 => {
                format!("{:.0} ft", (m * 3.280_84 / 10.0).round() * 10.0)
            }
            Self::Imperial => format!("{:.1} mi", m / 1609.344),
            Self::Metric if m < 1000.0 => format!("{:.0} m", (m / 10.0).round() * 10.0),
            Self::Metric => format!("{:.1} km", m / 1000.0),
        }
    }

    pub fn temperature(self, celsius: f32) -> String {
        match self {
            Self::Imperial => format!("{:.0} °F", celsius * 1.8 + 32.0),
            Self::Metric => format!("{celsius:.0} °C"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Play {
    pub units: Units,
    /// Next stop, deviation, speed, and hints over the picture.
    pub hud: bool,
    pub hints: bool,
    /// Shows what riders think beside each rider.
    pub thoughts: bool,
    /// Multiplies realistic frequencies of incidents and defects.
    pub incidents: f32,
    /// Multiplies realistic ridership.
    pub ridership: f32,
    /// Multiplies realistic traffic.
    pub traffic: f32,
    /// Lists the drone's controls during a flight.
    pub drone_controls: bool,
    /// Lists the next departures below the drone.
    pub drone_departures: bool,
    /// Ids of the lessons which the player finished.
    pub lessons: Vec<String>,
    /// The game has offered the training.
    pub training_offered: bool,
    /// What the player drives instead of the schedule's vehicle, by the route's
    /// short name.
    pub picks: BTreeMap<String, Pick>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pick {
    /// Id of the vehicle type.
    pub vehicle: String,
    /// Id of the livery.
    pub livery: String,
}

impl Default for Play {
    fn default() -> Self {
        Self {
            units: Units::Imperial,
            hud: true,
            hints: true,
            thoughts: false,
            incidents: 1.0,
            ridership: 1.0,
            traffic: 1.0,
            drone_controls: true,
            drone_departures: false,
            lessons: Vec::new(),
            training_offered: false,
            picks: BTreeMap::new(),
        }
    }
}

/// What the player chose for the last bus race.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Race {
    /// How the others see the player.
    pub name: String,
    /// Address of a host, as the player typed that.
    pub address: String,
    pub pick: Option<Pick>,
}

/// What the game does for the operator.  Everything off is the real job.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Assists {
    /// Limits keyboard steering at speed.
    pub steering: bool,
    /// Taps the brake after the doors close, to release the interlock.
    pub interlock: bool,
    /// Presses the deadman pedal of a train.
    pub deadman: bool,
    /// Cancels the turn signals after a turn.
    pub signals: bool,
    /// Announces stops when the automatic announcements fail.
    pub announcements: bool,
    /// Loads and unloads the baggage bays, in the time the work takes.
    pub baggage: bool,
    /// Prints tickets and hands them over, in the time the work takes.
    pub transfers: bool,
}

impl Default for Assists {
    fn default() -> Self {
        Self {
            steering: true,
            interlock: false,
            deadman: true,
            signals: true,
            announcements: false,
            baggage: false,
            transfers: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Steering {
    /// Exponent of the response of sticks and wheels; 1 is linear.
    pub curve: f32,
    pub deadzone: f32,
    pub mouse_sensitivity: f32,
    pub look_sensitivity: f32,
}

impl Default for Steering {
    fn default() -> Self {
        Self {
            curve: 1.6,
            deadzone: 0.06,
            mouse_sensitivity: 1.0,
            look_sensitivity: 1.0,
        }
    }
}

impl Config {
    fn path(&self) -> PathBuf {
        self.flags.folder.join("settings.toml")
    }

    /// Falls back to the defaults, and keeps an unreadable file as
    /// `settings.toml.bad`.
    pub fn load(flags: Flags) -> Self {
        let default = Self {
            flags: flags.clone(),
            ..Self::default()
        };
        let path = default.path();
        let Ok(text) = std::fs::read_to_string(&path) else {
            return default;
        };
        let read: Result<Self, _> = toml::from_str(&text);
        let mut config = read.unwrap_or_else(|e| {
            tracing::warn!("ignoring {}: {e}", path.display());
            let _ = std::fs::rename(&path, path.with_extension("toml.bad"));
            default
        });
        config.flags = flags;
        config.bindings.complete();
        config
    }

    pub fn save(&self) -> Result<()> {
        let text = toml::to_string_pretty(self).context("encoding the settings")?;
        files::write_atomic(&self.path(), text.as_bytes())
    }
}
