//! Displays in the cab of a Silverliner V, and what every train cab shows.

use crate::event::{Event, Sound};
use crate::gfx::{Area, BLACK, Image, Painter, Rgb, Scene, WHITE, area, bold, regular, rgb};
use crate::input::{DeviceInput, clock};
use crate::light_rail::ConsoleButton;
use crate::{Device, Key};

const MPH: f32 = 0.447_04;
const MILE: f32 = 1609.344;

const GREEN: Rgb = rgb(0x30d050);
const YELLOW: Rgb = rgb(0xffd020);
const RED: Rgb = rgb(0xf03028);
const GRAY: Rgb = rgb(0x90989c);
const OFF: Rgb = rgb(0x20282c);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Aspect {
    #[default]
    Clear,
    Approach,
    Stop,
    /// No signal reaches the cab.
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrainControl {
    #[default]
    Active,
    Starting,
    /// The train runs on cab signals alone.
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Car {
    pub number: String,
    pub doors_left: bool,
    pub doors_right: bool,
    pub fault: bool,
}

/// Why train control lowers the speed ahead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Signal,
    SpeedRestriction,
    WorkZone,
    Switch,
}

/// Tiles in the grid of the light rail vehicle display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Indication {
    /// Lit by open doors without the game's help.
    Doors,
    TrackBrakes,
    Sanding,
    WheelSlip,
    DiscBrakes,
    BrakeCutOut,
    TrainStopTrip,
    Pantograph,
    Propulsion,
    Auxiliary,
    Climate,
    LowBattery,
}

impl Indication {
    pub const ALL: [Self; 12] = [
        Self::Doors,
        Self::TrackBrakes,
        Self::Sanding,
        Self::WheelSlip,
        Self::DiscBrakes,
        Self::BrakeCutOut,
        Self::TrainStopTrip,
        Self::Pantograph,
        Self::Propulsion,
        Self::Auxiliary,
        Self::Climate,
        Self::LowBattery,
    ];

    /// Row and column.
    pub(crate) fn cell(self) -> (usize, usize) {
        (self as usize / 6, self as usize % 6)
    }

    pub(crate) fn lines(self) -> &'static [&'static str] {
        match self {
            Self::Doors => &["DOORS!"],
            Self::TrackBrakes => &["TRACK", "BRAKES", "APPL."],
            Self::Sanding => &["SAND"],
            Self::WheelSlip => &["WHEEL", "SLIP"],
            Self::DiscBrakes => &["DISC", "BRAKES", "APPL."],
            Self::BrakeCutOut => &["BRAKE", "CUTOUT"],
            Self::TrainStopTrip => &["ATS", "TRIP"],
            Self::Pantograph => &["PANTO", "DOWN"],
            Self::Propulsion => &["PROP.", "FAULT"],
            Self::Auxiliary => &["AUX.", "FAULT"],
            Self::Climate => &["HVAC", "FAULT"],
            Self::LowBattery => &["LOW", "BATT."],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RailInput {
    /// Line letter.
    pub line: String,
    pub train: String,
    /// From the front.
    pub cars: Vec<Car>,
    /// Share of full traction, negative while braking.
    pub effort: f32,
    /// The mode's top speed trips the brakes, or an automatic train stop did.
    pub tripped: bool,
    pub emergency_brake: bool,
    /// Light rail: tiles on the vehicle display.
    pub indications: Vec<Indication>,
    /// Light rail: lit buttons on the console.
    pub lamps: Vec<ConsoleButton>,
    /// Commuter rail: the aspect in the cab.
    pub cab_signal: Aspect,
    pub control: TrainControl,
    /// Meters per second.
    pub speed_limit: f32,
    /// The next lower limit: distance, speed, and reason.
    pub target: Option<(f32, f32, Target)>,
    /// Seconds until the penalty brake, while train control warns.
    pub warning: Option<f32>,
    pub penalty: bool,
    /// Seconds until the train reaches a crossing.
    pub crossing: Option<f32>,
    pub milepost: Option<f32>,
}

impl Default for RailInput {
    fn default() -> Self {
        Self {
            line: String::new(),
            train: String::new(),
            cars: Vec::new(),
            effort: 0.0,
            tripped: false,
            emergency_brake: false,
            indications: Vec::new(),
            lamps: Vec::new(),
            cab_signal: Aspect::Clear,
            control: TrainControl::Active,
            speed_limit: 55.0 * MPH,
            target: None,
            warning: None,
            penalty: false,
            crossing: None,
            milepost: None,
        }
    }
}

fn mph(speed: f32) -> f32 {
    (speed.abs() / MPH).round()
}

fn light(on: bool, ambient: f32) -> f32 {
    if on {
        30.0 + 370.0 * ambient.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// A row of cars from the side, with doors, faults, and numbers.
fn consist(s: &mut Scene, a: Area, cars: &[Car]) {
    let gap = 6.0;
    let w = ((a.w - gap * 3.0) / 4.0).floor();
    let total = w * cars.len() as f32 + gap * cars.len().saturating_sub(1) as f32;
    let mut x = a.x + (a.w - total) / 2.0;
    for (i, car) in cars.iter().enumerate() {
        let body = Area { x, w, ..a };
        let color = if car.fault { RED } else { GRAY };
        s.panel(body, 8.0, rgb(0x182024), Some((color, 3.0)));
        s.text_in(body, bold(20).center().color(WHITE), &car.number);
        for (open, y) in [
            (car.doors_left, a.y + 5.0),
            (car.doors_right, a.y + a.h - 12.0),
        ] {
            for d in 0..4 {
                let at = x + 12.0 + (w - 24.0) * (d as f32 + 0.5) / 4.0;
                let color = if open { YELLOW } else { rgb(0x40505a) };
                s.rect(area(at - 10.0, y, at + 10.0, y + 7.0), color);
            }
        }
        if i == 0 {
            s.triangle((x - 13.0, a.y + a.h / 2.0), 9.0, (-1.0, 0.0), GREEN);
        }
        x += w + gap;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum View {
    Drive,
    Faults(usize),
}

/// Vehicle display of a commuter train: speed, consist, and faults.  Digit 1
/// shows the main page, and 2 the faults.
#[derive(Debug)]
pub struct TrainDisplay {
    view: View,
    scene: Scene,
    faults: usize,
    on: bool,
    ambient: f32,
    painter: Painter,
}

impl Default for TrainDisplay {
    fn default() -> Self {
        Self {
            view: View::Drive,
            scene: Scene::new(BLACK),
            faults: 0,
            on: false,
            ambient: 1.0,
            painter: Painter::default(),
        }
    }
}

impl TrainDisplay {
    pub const SIZE: (u32, u32) = (640, 480);

    fn drive(s: &mut Scene, input: &DeviceInput, rail: &RailInput) {
        s.text(
            200.0,
            232.0,
            bold(150).center().color(WHITE),
            format!("{:.0}", mph(input.speed)),
        );
        s.text(200.0, 270.0, regular(24).center().color(GRAY), "mph");

        // Effort: traction up, and braking down.
        let bar = area(420.0, 80.0, 460.0, 270.0);
        s.panel(bar, 0.0, OFF, Some((GRAY, 1.5)));
        let mid = 175.0;
        let h = 93.0 * rail.effort.clamp(-1.0, 1.0);
        if h > 0.5 {
            s.rect(area(422.0, mid - h, 458.0, mid), GREEN);
        } else if h < -0.5 {
            s.rect(area(422.0, mid, 458.0, mid - h), YELLOW);
        }
        s.rect(area(414.0, mid - 1.0, 466.0, mid + 1.0), WHITE);
        s.text(476.0, 98.0, regular(18).color(GRAY), "Drive");
        s.text(476.0, 268.0, regular(18).color(GRAY), "Brake");
        s.text(
            476.0,
            181.0,
            bold(20).color(WHITE),
            format!("{:.0}%", rail.effort * 100.0),
        );

        consist(s, area(40.0, 300.0, 600.0, 372.0), &rail.cars);
        let open = rail.cars.iter().any(|c| c.doors_left || c.doors_right);
        let states = [
            (
                if open { "DOORS OPEN" } else { "DOORS CLOSED" },
                if open { YELLOW } else { GREEN },
            ),
            if rail.emergency_brake {
                ("EMERG BRAKE", RED)
            } else if rail.tripped {
                ("TRAIN STOP", RED)
            } else {
                ("BRAKES OK", GREEN)
            },
            if input.faults.is_empty() {
                ("NO FAULTS", GREEN)
            } else {
                ("FAULT", RED)
            },
        ];
        for (i, (text, color)) in states.into_iter().enumerate() {
            let x = 40.0 + 190.0 * i as f32;
            let a = area(x, 388.0, x + 180.0, 424.0);
            s.panel(a, 4.0, color, None);
            s.text_in(a.inset(6.0), bold(20).center().color(BLACK), text);
        }
    }
}

impl Device for TrainDisplay {
    fn size(&self) -> (u32, u32) {
        Self::SIZE
    }

    fn update(&mut self, input: &DeviceInput, _dt: f32) {
        self.ambient = input.ambient_light;
        self.faults = input.faults.len();
        self.on = input.ignition && input.rail.is_some();
        let mut s = Scene::new(BLACK);
        if let Some(rail) = input.rail.as_ref().filter(|_| self.on) {
            s.rect(area(0.0, 0.0, 640.0, 44.0), rgb(0x203848));
            let style = bold(22).color(WHITE);
            let car = rail.cars.first().map_or("", |c| c.number.as_str());
            s.text(16.0, 30.0, style, format!("Car {car}"));
            s.text(
                320.0,
                30.0,
                style.center(),
                format!("{} Line   Train {}", rail.line, rail.train),
            );
            let now = clock(input.now());
            let half = if now.ends_with('a') { "AM" } else { "PM" };
            s.text(624.0, 30.0, style.right(), format!("{} {half}", &now[..5]));
            match &mut self.view {
                View::Drive => Self::drive(&mut s, input, rail),
                View::Faults(top) => {
                    *top = (*top).min(input.faults.len().saturating_sub(1));
                    s.text(20.0, 84.0, bold(26).color(WHITE), "Faults");
                    if input.faults.is_empty() {
                        s.text(20.0, 130.0, regular(22).color(GREEN), "No faults");
                    }
                    for (i, fault) in input.faults.iter().enumerate().skip(*top).take(8) {
                        let y = 100.0 + 40.0 * (i - *top) as f32;
                        let a = area(20.0, y, 620.0, y + 36.0);
                        s.panel(a, 3.0, rgb(0x301414), Some((RED, 1.5)));
                        let text = format!("{}  {fault}", i + 1);
                        s.text_in(a.inset(8.0), regular(20).color(WHITE), &text);
                    }
                }
            }
            for (i, (label, view)) in [("1  Main", View::Drive), ("2  Faults", View::Faults(0))]
                .into_iter()
                .enumerate()
            {
                let x = 16.0 + 160.0 * i as f32;
                let a = area(x, 438.0, x + 150.0, 474.0);
                let on = std::mem::discriminant(&view) == std::mem::discriminant(&self.view);
                let fill = if on { rgb(0x386078) } else { OFF };
                s.panel(a, 4.0, fill, Some((GRAY, 1.5)));
                s.text_in(a, bold(20).center().color(WHITE), label);
            }
        }
        self.scene = s;
    }

    fn key(&mut self, key: Key) {
        self.view = match (key, self.view) {
            (Key::Digit(1) | Key::Back, _) => View::Drive,
            (Key::Digit(2), _) => View::Faults(0),
            (Key::Up, View::Faults(i)) => View::Faults(i.saturating_sub(1)),
            (Key::Down, View::Faults(i)) if i + 1 < self.faults => View::Faults(i + 1),
            (_, view) => view,
        };
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        self.painter.draw(self.scene.clone(), image)
    }

    fn luminance(&self) -> f32 {
        light(self.on, self.ambient)
    }
}

/// Speed and cab signal of a commuter train.
#[derive(Debug)]
pub struct CabSignal {
    scene: Scene,
    on: bool,
    ambient: f32,
    signal: Option<Aspect>,
    painter: Painter,
    events: Vec<Event>,
}

impl Default for CabSignal {
    fn default() -> Self {
        Self {
            scene: Scene::new(BLACK),
            on: false,
            ambient: 1.0,
            signal: None,
            painter: Painter::default(),
            events: Vec::new(),
        }
    }
}

impl CabSignal {
    pub const SIZE: (u32, u32) = (320, 400);
}

impl Device for CabSignal {
    fn size(&self) -> (u32, u32) {
        Self::SIZE
    }

    fn update(&mut self, input: &DeviceInput, _dt: f32) {
        self.ambient = input.ambient_light;
        self.on = input.ignition && input.rail.is_some();
        let mut s = Scene::new(BLACK);
        let rail = input.rail.as_ref().filter(|_| self.on);
        let signal = rail.map(|r| r.cab_signal);
        // Every change sounds a tone.
        if self.signal.is_some() && signal.is_some() && signal != self.signal {
            self.events.push(Event::Sound(Sound::TrainAlert));
        }
        self.signal = signal;
        if let Some(rail) = rail {
            let over = input.speed.abs() > rail.speed_limit + 1.0;
            s.text(110.0, 30.0, regular(20).center().color(GRAY), "SPEED");
            s.text(
                110.0,
                132.0,
                bold(110).center().color(if over { RED } else { WHITE }),
                format!("{:.0}", mph(input.speed)),
            );
            s.text(110.0, 190.0, regular(20).center().color(GRAY), "LIMIT");
            let limit = match rail.cab_signal {
                Aspect::Stop => 0.0,
                _ => mph(rail.speed_limit),
            };
            s.text(
                110.0,
                260.0,
                bold(70).center().color(GREEN),
                format!("{limit:.0}"),
            );
            for (i, (aspect, color, name)) in [
                (Aspect::Clear, GREEN, "CLEAR"),
                (Aspect::Approach, YELLOW, "APPROACH"),
                (Aspect::Stop, RED, "STOP"),
            ]
            .into_iter()
            .enumerate()
            {
                let lit = rail.cab_signal == aspect;
                let y = 60.0 + 88.0 * i as f32;
                s.circle((258.0, y), 31.0, GRAY);
                s.circle((258.0, y), 28.0, if lit { color } else { OFF });
                let ink = if lit { WHITE } else { rgb(0x505a60) };
                s.text(258.0, y + 48.0, bold(15).center().color(ink), name);
            }
            let (text, color) = match rail.control {
                _ if rail.penalty => ("PENALTY BRAKE", RED),
                _ if rail.cab_signal == Aspect::Dark => ("NO CAB SIGNAL", RED),
                TrainControl::Active => ("PTC ACTIVE", GREEN),
                TrainControl::Starting => ("PTC STARTING", YELLOW),
                TrainControl::Failed => ("PTC CUT OUT", RED),
            };
            let a = area(12.0, 338.0, 308.0, 386.0);
            s.panel(a, 4.0, color, None);
            s.text_in(a, bold(26).center().color(BLACK), text);
        }
        self.scene = s;
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        self.painter.draw(self.scene.clone(), image)
    }

    fn luminance(&self) -> f32 {
        light(self.on, self.ambient)
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}

/// Positive train control display of a commuter train.
#[derive(Debug)]
pub struct ControlDisplay {
    scene: Scene,
    on: bool,
    ambient: f32,
    /// From 1 to 5.
    brightness: u8,
    /// Miles of track ahead.
    range: f32,
    warned: bool,
    penalized: bool,
    painter: Painter,
    events: Vec<Event>,
}

impl Default for ControlDisplay {
    fn default() -> Self {
        Self {
            scene: Scene::new(BLACK),
            on: false,
            ambient: 1.0,
            brightness: 5,
            range: 3.0,
            warned: false,
            penalized: false,
            painter: Painter::default(),
            events: Vec::new(),
        }
    }
}

const SOFT_KEYS: [&str; 4] = ["Acknowledge", "Range", "Dim", "Bright"];

fn soft_area(i: usize) -> Area {
    let x = 8.0 + 157.0 * i as f32;
    area(x, 428.0, x + 153.0, 474.0)
}

impl ControlDisplay {
    pub const SIZE: (u32, u32) = (640, 480);

    fn soft_key(&mut self, i: usize) {
        match i {
            0 if self.warned || self.penalized => {
                self.events.push(Event::TrainControlAcknowledged);
            }
            1 => self.range = if self.range > 2.0 { 1.0 } else { 3.0 },
            2 => self.brightness = (self.brightness - 1).max(1),
            3 => self.brightness = (self.brightness + 1).min(5),
            _ => {}
        }
    }

    /// The track ahead, with the limits and the train at the left.
    fn track(&self, s: &mut Scene, rail: &RailInput) {
        let (x0, x1, y) = (70.0, 620.0, 310.0);
        s.rect(area(0.0, 140.0, 640.0, 356.0), rgb(0x081018));
        let at = |meters: f32| x0 + (x1 - x0) * (meters / MILE / self.range).min(1.0);
        let marks = if self.range > 2.0 { 6 } else { 4 };
        for i in 1..=marks {
            let miles = self.range * i as f32 / marks as f32;
            let x = at(miles * MILE);
            s.rect(area(x - 0.5, 160.0, x + 0.5, 324.0), rgb(0x304048));
            let label = match rail.milepost {
                Some(m) => format!("MP {:.1}", m + miles),
                None => format!("{miles:.1}"),
            };
            let style = regular(15).center().color(GRAY);
            if i < marks {
                s.text(x, 346.0, style, label);
            }
        }
        let color = if rail.warning.is_some() || rail.penalty {
            RED
        } else {
            GREEN
        };
        let end = rail.target.map_or(x1, |(d, ..)| at(d));
        s.rect(area(x0, y - 4.0, end, y + 4.0), color);
        s.text(
            (x0 + end) / 2.0,
            y - 16.0,
            bold(20).center().color(WHITE),
            format!("{:.0}", mph(rail.speed_limit)),
        );
        if let Some((distance, speed, reason)) = rail.target
            && distance / MILE < self.range
        {
            let beyond = if speed < 0.5 { RED } else { YELLOW };
            s.rect(area(end, y - 4.0, x1, y + 4.0), beyond);
            s.rect(area(end - 1.5, 176.0, end + 1.5, y), beyond);
            let name = match reason {
                Target::Signal => "Signal",
                Target::SpeedRestriction => "Speed limit",
                Target::WorkZone => "Work zone",
                Target::Switch => "Switch",
            };
            // The label stays on the screen at either end of the track.
            let style = bold(18).center().color(beyond);
            let text = format!("{name}  {:.0} mph", mph(speed));
            let half = style.width(&text) / 2.0;
            s.text(end.clamp(8.0 + half, 632.0 - half), 166.0, style, text);
        }
        s.polygon(
            vec![
                (x0, y),
                (x0 - 14.0, y - 11.0),
                (x0 - 56.0, y - 11.0),
                (x0 - 56.0, y + 11.0),
                (x0 - 14.0, y + 11.0),
            ],
            WHITE,
        );
    }
}

impl Device for ControlDisplay {
    fn size(&self) -> (u32, u32) {
        Self::SIZE
    }

    fn update(&mut self, input: &DeviceInput, _dt: f32) {
        self.ambient = input.ambient_light;
        self.on = input.ignition && input.rail.is_some();
        let mut s = Scene::new(BLACK);
        let rail = input.rail.as_ref().filter(|_| self.on);
        let warned = rail.is_some_and(|r| r.warning.is_some());
        let penalized = rail.is_some_and(|r| r.penalty);
        if warned && !self.warned {
            self.events.push(Event::Sound(Sound::TrainAlert));
        }
        if penalized && !self.penalized {
            self.events.push(Event::Sound(Sound::TrainPenalty));
        }
        (self.warned, self.penalized) = (warned, penalized);
        let Some(rail) = rail else {
            self.scene = s;
            return;
        };

        let small = regular(18).color(GRAY);
        s.text(
            16.0,
            26.0,
            small,
            format!("Train {}{}", rail.line, rail.train),
        );
        if let Some(m) = rail.milepost {
            s.text(320.0, 26.0, small.center(), format!("MP {m:.2}"));
        }
        s.text(624.0, 26.0, small.right(), clock(input.now()));
        s.rect(area(0.0, 36.0, 640.0, 37.5), GRAY);

        let over = input.speed.abs() > rail.speed_limit + 1.0;
        let active = rail.control == TrainControl::Active;
        let target = rail.target.filter(|_| active);
        let readouts = [
            (
                90.0,
                "Speed",
                format!("{:.0}", mph(input.speed)),
                if over { RED } else { WHITE },
            ),
            (
                250.0,
                "Limit",
                if active {
                    format!("{:.0}", mph(rail.speed_limit))
                } else {
                    "--".to_owned()
                },
                GREEN,
            ),
            (
                410.0,
                "Target",
                target.map_or("--".to_owned(), |(_, v, _)| format!("{:.0}", mph(v))),
                YELLOW,
            ),
            (
                555.0,
                "Distance",
                target.map_or("--".to_owned(), |(d, ..)| {
                    if d < 0.2 * MILE {
                        format!("{:.0} ft", (d / 0.3048 / 10.0).round() * 10.0)
                    } else {
                        format!("{:.1} mi", d / MILE)
                    }
                }),
                YELLOW,
            ),
        ];
        for (x, name, value, color) in readouts {
            s.text(x, 58.0, small.center(), name);
            let size = if name == "Distance" { 34 } else { 60 };
            s.text(x, 116.0, bold(size).center().color(color), value);
        }

        if active {
            self.track(&mut s, rail);
        } else {
            let text = match rail.control {
                TrainControl::Starting => "Starting train control",
                _ => "Train control cut out.  Run on cab signals.",
            };
            let style = bold(28).center().color(YELLOW);
            s.lines_in(
                area(20.0, 150.0, 620.0, 350.0),
                style,
                &style.wrap(text, 520.0),
                40.0,
            );
        }

        let prompt = area(8.0, 366.0, 632.0, 420.0);
        let (text, fill) = if rail.penalty {
            ("Penalty brake.  Stop the train.".to_owned(), RED)
        } else if let Some(left) = rail.warning {
            (
                format!("Slow down.  Brakes apply in {:.0} s", left.ceil()),
                YELLOW,
            )
        } else if let Some(left) = rail.crossing.filter(|_| active) {
            (format!("Crossing in {:.0} s", left.ceil()), rgb(0x60b8f0))
        } else {
            (String::new(), OFF)
        };
        s.panel(prompt, 4.0, fill, Some((GRAY, 1.5)));
        s.text_in(prompt.inset(8.0), bold(28).center(), &text);
        for (i, label) in SOFT_KEYS.iter().enumerate() {
            let ready = i > 0 || warned || penalized;
            let ink = if ready { WHITE } else { rgb(0x606a70) };
            s.panel(soft_area(i), 4.0, rgb(0x283840), Some((GRAY, 1.5)));
            s.text_in(soft_area(i), bold(20).center().color(ink), label);
        }
        self.scene = s;
    }

    fn touch(&mut self, x: f32, y: f32) {
        if let Some(i) = (0..SOFT_KEYS.len()).find(|&i| soft_area(i).contains(x, y)) {
            self.soft_key(i);
        }
    }

    fn key(&mut self, key: Key) {
        match key {
            Key::Enter => self.soft_key(0),
            Key::Digit(d @ 1..=4) => self.soft_key(usize::from(d) - 1),
            _ => {}
        }
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        self.painter.draw(self.scene.clone(), image)
    }

    fn luminance(&self) -> f32 {
        light(self.on, self.ambient) * f32::from(self.brightness) / 5.0
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}
