//! Masabi Justride validator.

use jiff::civil::Date;
use rtd_core::time::ServiceTime;

use crate::Device;
use crate::event::{Event, Sound};
use crate::gfx::{Area, BLACK, Image, Painter, Rgb, Scene, WHITE, area, bold, regular, rgb};
use crate::input::{DeviceInput, FareLevel, FareResult, Occurrence, Ribbon, clock};

pub const SIZE: (u32, u32) = (240, 320);

const LOGO_SECONDS: f32 = 6.0;
const CONFIG_SECONDS: f32 = 14.0;
const BOOT_SECONDS: f32 = 20.0;
/// From the card to the answer.
const READ_SECONDS: f32 = 0.35;
const GOOD_SECONDS: f32 = 1.5;
const BAD_SECONDS: f32 = 2.5;

/// Unlit pixels of the LCD, which glow a little.
const GROUND: Rgb = rgb(0x0d1416);
const GREEN: Rgb = rgb(0x7ac943);
const YELLOW: Rgb = rgb(0xf4c020);
const RED: Rgb = rgb(0xd8282c);

/// Lamps on the face, apart from the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValidatorLights {
    /// The four LEDs above the contactless symbol, from the left.
    pub leds: [Option<Rgb>; 4],
    /// The barcode window.
    pub scanner: bool,
}

#[derive(Clone, Debug)]
enum State {
    Idle,
    Reading(f32, FareResult),
    Answer(f32, FareResult),
}

#[derive(Debug)]
pub struct Validator {
    on: Option<f32>,
    state: State,
    level: FareLevel,
    painter: Painter,
    events: Vec<Event>,
    ambient: f32,
    now: String,
    date: Date,
    vehicle: String,
}

impl Default for Validator {
    fn default() -> Self {
        Self {
            on: None,
            state: State::Idle,
            level: FareLevel::Local,
            painter: Painter::default(),
            events: Vec::new(),
            ambient: 1.0,
            now: clock(ServiceTime(0)),
            date: Date::default(),
            vehicle: String::new(),
        }
    }
}

fn color(ribbon: Ribbon) -> Rgb {
    match ribbon {
        Ribbon::Green => GREEN,
        Ribbon::Yellow => YELLOW,
        Ribbon::Red => RED,
    }
}

impl Validator {
    /// Skips the boot, for a vehicle which already runs when the game starts.
    pub fn booted() -> Self {
        Self {
            on: Some(BOOT_SECONDS),
            ..Self::default()
        }
    }

    fn ready(&self) -> bool {
        self.on.is_some_and(|t| t >= BOOT_SECONDS)
    }

    pub fn lights(&self) -> ValidatorLights {
        let leds = match &self.state {
            _ if !self.ready() => [None; 4],
            State::Idle => [Some(GREEN), None, None, None],
            // The LEDs fill while the reader works.
            State::Reading(t, _) => {
                std::array::from_fn(|i| (t / READ_SECONDS * 4.0 >= i as f32).then_some(GREEN))
            }
            State::Answer(_, r) => [Some(color(r.ribbon())); 4],
        };
        ValidatorLights {
            leds,
            scanner: self.ready(),
        }
    }

    fn sound(&mut self, ribbon: Ribbon) {
        self.events.push(Event::Sound(match ribbon {
            Ribbon::Green => Sound::ValidatorValid,
            Ribbon::Yellow => Sound::ValidatorAttention,
            Ribbon::Red => Sound::ValidatorInvalid,
        }));
    }
}

/// What the customer reads: a heading, and a line or two of detail.
fn answer(result: &FareResult, level: FareLevel) -> (&'static str, String) {
    let heading = match (result.message.as_str(), result.ribbon()) {
        (_, Ribbon::Green) => "Valid",
        (_, Ribbon::Yellow) => "Show ID",
        ("read-error", _) => "Try again",
        _ => "Not valid",
    };
    let detail = match (result.message.as_str(), result.expires) {
        ("transfer", Some(end)) => {
            let end = clock(end);
            format!("Transfer until {} {}M", &end[..5], half(&end))
        }
        ("read-error", _) => "Hold card to reader".to_owned(),
        (_, _) if result.ribbon() == Ribbon::Red => sentence(&result.text(level)),
        ("fare" | "stored-value" | "discount-stored-value", _) => {
            sentence(&result.text(level)).replace("Sv disc show id", "Discount")
        }
        _ => match level {
            FareLevel::Local => "Local".to_owned(),
            FareLevel::Airport => "Airport".to_owned(),
        },
    };
    (heading, detail)
}

fn half(clock: &str) -> char {
    if clock.ends_with('a') { 'A' } else { 'P' }
}

fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |c| {
        format!("{c}{}", chars.as_str().to_lowercase())
    })
}

impl Device for Validator {
    fn size(&self) -> (u32, u32) {
        SIZE
    }

    fn update(&mut self, input: &DeviceInput, dt: f32) {
        self.ambient = input.ambient_light;
        self.level = input.fare_level;
        if !self.ready() {
            self.now = clock(input.now());
            self.date = input.date();
            self.vehicle.clone_from(&input.vehicle);
        }
        if !input.ignition {
            self.on = None;
            self.state = State::Idle;
            return;
        }
        *self.on.get_or_insert(0.0) += dt;
        if !self.ready() {
            return;
        }
        self.state = match std::mem::replace(&mut self.state, State::Idle) {
            State::Reading(t, r) if t + dt >= READ_SECONDS => {
                self.sound(r.ribbon());
                State::Answer(0.0, r)
            }
            State::Reading(t, r) => State::Reading(t + dt, r),
            State::Answer(t, r) => {
                let length = if r.ribbon() == Ribbon::Green {
                    GOOD_SECONDS
                } else {
                    BAD_SECONDS
                };
                if t + dt < length {
                    State::Answer(t + dt, r)
                } else {
                    State::Idle
                }
            }
            State::Idle => State::Idle,
        };
        // A new tap replaces the previous answer.
        for event in &input.events {
            if let Occurrence::Tapped(result) = event {
                self.state = State::Reading(0.0, result.clone());
            }
        }
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        let scene = match (&self.state, self.on) {
            (_, None) => Scene::new(BLACK),
            (_, Some(t)) if t < LOGO_SECONDS => {
                let mut s = Scene::new(GROUND);
                s.text(120.0, 170.0, bold(34).center().color(WHITE), "justride");
                s
            }
            (_, Some(t)) if t < CONFIG_SECONDS => unconfigured(),
            (_, Some(t)) if t < BOOT_SECONDS => {
                diagnostics(&self.now, self.date, &self.vehicle, self.level)
            }
            (State::Idle, _) => idle(self.level),
            (State::Reading(..), _) => {
                let mut s = Scene::new(GROUND);
                s.lines_in(
                    area(10.0, 100.0, 230.0, 220.0),
                    bold(34).center().color(WHITE),
                    &["Please", "wait"],
                    42.0,
                );
                s
            }
            (State::Answer(_, r), _) => result(r, self.level),
        };
        self.painter.draw(scene, image)
    }

    fn luminance(&self) -> f32 {
        if self.on.is_some() {
            10.0 + 790.0 * self.ambient.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}

fn idle(level: FareLevel) -> Scene {
    let mut s = Scene::new(GROUND);
    let heading = bold(39).center().color(WHITE);
    s.text(120.0, 83.0, heading, "Scan your");
    s.text(120.0, 129.0, heading, "ticket");
    let level = match level {
        FareLevel::Local => "Local",
        FareLevel::Airport => "Airport",
    };
    s.text(120.0, 175.0, regular(39).center().color(WHITE), level);
    s.polygon(
        vec![
            (120.0, 288.0),
            (86.0, 254.0),
            (86.0, 228.0),
            (107.0, 246.0),
            (107.0, 186.0),
            (133.0, 186.0),
            (133.0, 246.0),
            (154.0, 228.0),
            (154.0, 254.0),
        ],
        WHITE,
    );
    s
}

/// Shown until the validator learns the agency's settings.
fn unconfigured() -> Scene {
    let mut s = Scene::new(GROUND);
    // A barcode symbol: three finders, and loose modules.
    let (x0, y0, m) = (71.0, 40.0, 7.0);
    let mut module = |x: usize, y: usize, w: usize, h: usize, color: Rgb| {
        let (x, y) = (x0 + m * x as f32, y0 + m * y as f32);
        s.rect(area(x, y, x + m * w as f32, y + m * h as f32), color);
    };
    for (x, y) in [(0, 0), (9, 0), (0, 9)] {
        module(x, y, 5, 5, WHITE);
        module(x + 1, y + 1, 3, 3, GROUND);
        module(x + 2, y + 2, 1, 1, WHITE);
    }
    for (x, y) in [
        (6, 1),
        (7, 3),
        (6, 6),
        (8, 6),
        (11, 6),
        (13, 7),
        (1, 7),
        (3, 6),
        (7, 9),
        (9, 9),
        (12, 9),
        (10, 11),
        (13, 11),
        (6, 12),
        (9, 13),
        (12, 13),
    ] {
        module(x, y, 1, 1, WHITE);
    }
    let style = bold(30).center().color(WHITE);
    s.text(120.0, 192.0, style, "Scan Config");
    s.text(120.0, 228.0, style, "Barcode");
    let address = regular(20).center().color(WHITE);
    s.text(120.0, 262.0, address, "IP: 0.0.0.0");
    s
}

/// Lines about the device, over the idle screen.  Every value is invented.
fn diagnostics(now: &str, date: Date, vehicle: &str, level: FareLevel) -> Scene {
    let mut s = idle(level);
    s.rect(area(0.0, 0.0, 240.0, 190.0), rgb(0x2a3a4c));
    let style = bold(17).color(WHITE);
    let when = format!(
        "{}/{}/{} {} {}M",
        date.month(),
        date.day(),
        date.year() % 100,
        &now[..5],
        half(now),
    );
    s.text(120.0, 20.0, style.center(), when);
    for (i, line) in [
        "Version: 1.0.0".to_owned(),
        "ID: SIM1".to_owned(),
        "Brand: RTD".to_owned(),
        format!("Username: BUS-{vehicle}"),
        "IP eth0: 192.0.2.10/24".to_owned(),
        "DNS: 192.0.2.1".to_owned(),
        "Gateway: 192.0.2.1".to_owned(),
    ]
    .into_iter()
    .enumerate()
    {
        s.text(4.0, 44.0 + 22.0 * i as f32, style, line);
    }
    s
}

fn result(result: &FareResult, level: FareLevel) -> Scene {
    let ribbon = result.ribbon();
    let ground = color(ribbon);
    let mut s = Scene::new(ground);
    let ink = if ribbon == Ribbon::Yellow {
        BLACK
    } else {
        WHITE
    };
    // A ring with a mark inside.
    s.circle((120.0, 92.0), 50.0, ink);
    s.circle((120.0, 92.0), 41.0, ground);
    match ribbon {
        Ribbon::Green => s.line(vec![(99.0, 94.0), (114.0, 108.0), (141.0, 78.0)], 9.0, ink),
        Ribbon::Yellow => {
            s.line(vec![(120.0, 68.0), (120.0, 97.0)], 9.0, ink);
            s.circle((120.0, 113.0), 5.5, ink);
        }
        Ribbon::Red => {
            s.line(vec![(103.0, 75.0), (137.0, 109.0)], 9.0, ink);
            s.line(vec![(137.0, 75.0), (103.0, 109.0)], 9.0, ink);
        }
    }
    let (heading, detail) = answer(result, level);
    s.text(120.0, 192.0, bold(38).center().color(ink), heading);
    let style = regular(24).center().color(ink);
    let lines = style.wrap(&detail, 220.0);
    let room = Area {
        x: 6.0,
        y: 206.0,
        w: 228.0,
        h: 86.0,
    };
    s.lines_in(room, style, &lines[..lines.len().min(3)], 28.0);
    s
}
