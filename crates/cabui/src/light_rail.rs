//! Displays and lit buttons in the cab of the Siemens SD-160.

use crate::event::{Event, Sound};
use crate::gfx::{
    Area, BLACK, Image, Mark, Painter, Rgb, Scene, WHITE, area, bold, mono, regular, rgb,
};
use crate::input::DeviceInput;
use crate::rail::{Indication, RailInput};
use crate::{Device, Key};

const MPH: f32 = 0.447_04;
/// Auxiliary systems, after the battery turns on.
const START_SECONDS: f32 = 25.0;

struct Palette {
    ground: Rgb,
    line: Rgb,
    ink: Rgb,
    light: Rgb,
    shadow: Rgb,
    logo: Rgb,
    unit: Rgb,
}

const DAY: Palette = Palette {
    ground: rgb(0xcdd2dc),
    line: rgb(0x7f8799),
    ink: rgb(0x14171c),
    light: rgb(0xf2f3f6),
    shadow: rgb(0x787f8f),
    logo: rgb(0x7c2430),
    unit: rgb(0x464d5c),
};
const NIGHT: Palette = Palette {
    ground: rgb(0x1c2028),
    line: rgb(0x424856),
    ink: rgb(0xc4c8d0),
    light: rgb(0x6c7280),
    shadow: rgb(0x0c0e12),
    logo: rgb(0xb04050),
    unit: rgb(0x8c92a0),
};
const ALARM: Rgb = rgb(0xff4a1c);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Drive,
    Faults(usize),
    Volume,
    Train,
}

/// Vehicle display in the middle of the console.
///
/// Digits 1 to 5 press the keys at the left, 6 to 9 and 0 the keys at the
/// right, and `Back` is the key marked C.
#[derive(Debug)]
pub struct ConsoleDisplay {
    on: Option<f32>,
    page: Page,
    night: bool,
    /// From 1 to 5.
    brightness: u8,
    /// Of the warning tones, from 1 to 5.
    volume: u8,
    faults: usize,
    ambient: f32,
    scene: Scene,
    painter: Painter,
}

impl Default for ConsoleDisplay {
    fn default() -> Self {
        Self {
            on: None,
            page: Page::Drive,
            night: false,
            brightness: 5,
            volume: 3,
            faults: 0,
            ambient: 1.0,
            scene: Scene::new(BLACK),
            painter: Painter::default(),
        }
    }
}

const TILE: f32 = 59.6;
const GRID: Area = area(218.0, 306.0, 576.0, 421.0);
const BODY: Area = area(136.0, 16.0, 572.0, 298.0);

fn raised(s: &mut Scene, p: &Palette, a: Area) {
    s.rect(a, p.shadow);
    s.rect(area(a.x, a.y, a.x + a.w - 2.0, a.y + a.h - 2.0), p.light);
    s.rect(
        area(a.x + 4.0, a.y + 4.0, a.x + a.w - 2.0, a.y + a.h - 2.0),
        p.ground,
    );
}

fn sun(s: &mut Scene, (x, y): (f32, f32), color: Rgb, fill: Rgb) {
    for i in 0..8 {
        let (dy, dx) = (std::f32::consts::FRAC_PI_4 * i as f32).sin_cos();
        let ray = vec![
            (x + dx * 14.0, y + dy * 14.0),
            (x + dx * 20.0, y + dy * 20.0),
        ];
        s.line(ray, 2.0, color);
    }
    s.circle((x, y), 10.0, color);
    s.circle((x, y), 8.0, fill);
}

impl ConsoleDisplay {
    pub const SIZE: (u32, u32) = (640, 480);

    /// Skips the start, for a train which already runs when the game starts.
    pub fn booted() -> Self {
        Self {
            on: Some(START_SECONDS),
            ..Self::default()
        }
    }

    /// Starts with the night colors, or the day's, until somebody presses key 5.
    pub fn night(self, night: bool) -> Self {
        Self { night, ..self }
    }

    /// From 1 to 5.
    pub fn volume(&self) -> u8 {
        self.volume
    }

    fn side_keys(&self, s: &mut Scene, p: &Palette) {
        for i in 0..5 {
            let y = 96.0 * i as f32;
            raised(s, p, area(0.0, y, 72.0, y + 90.0));
            raised(s, p, area(580.0, y, 640.0, y + 90.0));
        }
        // Wrench.
        s.line(vec![(33.0, 40.0), (43.0, 72.0)], 9.0, p.ink);
        s.line(vec![(33.0, 40.0), (43.0, 72.0)], 5.0, p.ground);
        s.circle((30.0, 30.0), 11.0, p.ink);
        s.circle((30.0, 30.0), 8.0, p.ground);
        s.line(vec![(27.0, 15.0), (30.0, 29.0)], 7.0, p.ground);
        // Horn, and a volume ramp.
        let horn = vec![
            (24.0, 120.0),
            (50.0, 126.0),
            (46.0, 148.0),
            (30.0, 152.0),
            (24.0, 120.0),
        ];
        s.line(horn, 2.0, p.ink);
        s.line(vec![(42.0, 125.0), (39.0, 150.0)], 2.0, p.ink);
        s.polygon(vec![(24.0, 172.0), (50.0, 162.0), (50.0, 172.0)], p.ink);
        sun(s, (38.0, 333.0), p.ink, p.ground);
        // Day and night.
        s.polygon(vec![(70.0, 386.0), (70.0, 474.0), (2.0, 474.0)], p.ink);
        sun(s, (37.0, 429.0), p.line, p.ground);
        s.polygon(vec![(44.0, 422.0), (44.0, 436.0), (30.0, 436.0)], p.ink);
        // Information.
        s.circle((611.0, 404.0), 5.0, p.ink);
        s.circle((611.0, 404.0), 3.0, p.ground);
        let i = vec![
            (603.0, 416.0),
            (615.0, 416.0),
            (615.0, 446.0),
            (621.0, 446.0),
            (621.0, 454.0),
            (601.0, 454.0),
            (601.0, 446.0),
            (607.0, 446.0),
            (607.0, 424.0),
            (603.0, 424.0),
            (603.0, 416.0),
        ];
        s.line(i, 2.0, p.ink);
    }

    fn effort(s: &mut Scene, p: &Palette, effort: f32) {
        let mut y = 170.0;
        for (h, color) in [
            (20.0, 0x58c8e8),
            (38.0, 0xf0ead8),
            (40.0, 0x3cc850),
            (32.0, 0x5a2418),
            (40.0, 0xffd050),
            (14.0, 0x181410),
        ] {
            s.rect(area(80.0, y, 102.0, y + h), rgb(color));
            y += h;
        }
        s.rect(area(102.0, 167.0, 122.0, 170.0), p.shadow);
        s.rect(area(122.0, 168.0, 128.0, 360.0), p.light);
        s.rect(area(80.0, 354.0, 128.0, 360.0), p.light);
        // Traction rises from the middle, and braking falls.
        let effort = effort.clamp(-1.0, 1.0);
        if effort > 0.01 {
            let green = rgb(0x3cc850);
            s.rect(area(102.0, 268.0 - 98.0 * effort, 122.0, 268.0), green);
        } else if effort < -0.01 {
            s.rect(area(102.0, 300.0, 122.0, 300.0 - 54.0 * effort), ALARM);
        }
    }

    fn body(&self, s: &mut Scene, p: &Palette, input: &DeviceInput, rail: &RailInput) {
        let text = mono(23).color(p.ink);
        let small = mono(20).color(p.ink);
        match self.page {
            Page::Drive => {
                if self.on.is_some_and(|t| t < START_SECONDS) {
                    s.text(166.0, 62.0, text, "Please wait while auxiliary");
                    s.text(166.0, 93.0, text, "systems initialize");
                }
            }
            Page::Faults(top) => {
                s.text(BODY.x, 40.0, text, "Faults");
                if input.faults.is_empty() {
                    s.text(BODY.x, 80.0, small, "No active faults");
                }
                let rows = input.faults.iter().enumerate().skip(top).take(4);
                for (row, (i, fault)) in rows.enumerate() {
                    let y = 56.0 + 60.0 * row as f32;
                    let lines = small.fill(&format!("{} {fault}", i + 1), BODY.w);
                    let a = area(BODY.x, y, BODY.x + BODY.w, y + 56.0);
                    s.lines_in(a, small, &lines[..lines.len().min(2)], 25.0);
                }
            }
            Page::Volume => {
                s.text(BODY.x, 40.0, text, "Volume");
                for i in 0..5 {
                    let x = BODY.x + 40.0 * f32::from(i);
                    let h = 14.0 + 12.0 * f32::from(i);
                    let on = i < self.volume;
                    let color = if on { p.ink } else { p.line };
                    s.rect(area(x, 140.0 - h, x + 28.0, 140.0), color);
                }
            }
            Page::Train => {
                s.text(BODY.x, 40.0, text, "Train");
                for (i, car) in rail.cars.iter().enumerate() {
                    let y = 80.0 + 32.0 * i as f32;
                    let doors = match (car.doors_left, car.doors_right) {
                        (false, false) => "doors closed",
                        (true, false) => "left open",
                        (false, true) => "right open",
                        (true, true) => "both open",
                    };
                    let fault = if car.fault { "  FAULT" } else { "" };
                    let line = format!("{} {:<5}{doors}{fault}", i + 1, car.number);
                    s.text(BODY.x, y, small, line);
                }
            }
        }
    }

    fn scene(&self, input: &DeviceInput, rail: &RailInput) -> Scene {
        let p = if self.night { &NIGHT } else { &DAY };
        let mut s = Scene::new(p.ground);
        self.side_keys(&mut s, p);
        Self::effort(&mut s, p, rail.effort);
        s.logo(Mark::Older, area(131.0, 316.0, 215.0, 350.0), p.logo);

        let doors = rail.cars.iter().any(|c| c.doors_left || c.doors_right);
        for tile in Indication::ALL {
            let (row, column) = tile.cell();
            let x = GRID.x + TILE * column as f32;
            let y = GRID.y + 59.0 * row as f32;
            let a = area(x, y, x + TILE, y + if row == 0 { 59.0 } else { 56.0 });
            s.panel(a, 0.0, p.ground, Some((p.line, 2.0)));
            if rail.indications.contains(&tile) || tile == Indication::Doors && doors {
                let a = a.inset(2.0);
                s.rect(a, ALARM);
                let lines = tile.lines();
                s.lines_in(a.inset(2.0), mono(14), lines, 14.0);
            }
        }
        s.panel(
            area(78.0, 365.0, 218.0, 421.0),
            0.0,
            p.ground,
            Some((p.line, 2.0)),
        );
        s.text(83.0, 414.0, regular(11).color(p.unit), "Speed");
        s.text(190.0, 414.0, regular(11).color(p.unit), "MPH");
        let speed = (input.speed.abs() / MPH).round();
        let digits = regular(54).right().color(p.ink);
        s.text(184.0, 413.0, digits, format!("{speed:.0}"));

        for (x0, x1) in [
            (78.0, 318.0),
            (320.0, 372.0),
            (374.0, 426.0),
            (428.0, 480.0),
            (482.0, 576.0),
        ] {
            raised(&mut s, p, area(x0, 427.0, x1, 478.0));
        }
        let number = rail.cars.first().map_or("", |c| c.number.as_str());
        let number = number.trim_end_matches(char::is_alphabetic);
        let line = format!("Veh.No   {number}");
        s.text(94.0, 461.0, mono(23).color(p.ink), line);
        self.body(&mut s, p, input, rail);
        s
    }
}

impl Device for ConsoleDisplay {
    fn size(&self) -> (u32, u32) {
        Self::SIZE
    }

    fn update(&mut self, input: &DeviceInput, dt: f32) {
        self.ambient = input.ambient_light;
        self.faults = input.faults.len();
        let Some(rail) = input.rail.as_ref().filter(|_| input.ignition) else {
            self.on = None;
            self.page = Page::Drive;
            self.scene = Scene::new(BLACK);
            return;
        };
        *self.on.get_or_insert(0.0) += dt;
        if let Page::Faults(top) = &mut self.page {
            *top = (*top).min(self.faults.saturating_sub(1));
        }
        self.scene = self.scene(input, rail);
    }

    fn key(&mut self, key: Key) {
        self.page = match (key, self.page) {
            (Key::Back | Key::Enter, _) => Page::Drive,
            (Key::Digit(1), _) => Page::Faults(0),
            (Key::Digit(2), _) => Page::Volume,
            (Key::Digit(0), _) => Page::Train,
            (Key::Up, Page::Faults(i)) => Page::Faults(i.saturating_sub(1)),
            (Key::Down, Page::Faults(i)) if i + 1 < self.faults => Page::Faults(i + 1),
            (_, page) => page,
        };
        match (key, self.page) {
            (Key::Digit(4), _) => self.brightness = self.brightness % 5 + 1,
            (Key::Digit(5), _) => self.night = !self.night,
            (Key::Up, Page::Volume) => self.volume = (self.volume + 1).min(5),
            (Key::Down, Page::Volume) => self.volume = (self.volume - 1).max(1),
            _ => {}
        }
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        self.painter.draw(self.scene.clone(), image)
    }

    fn luminance(&self) -> f32 {
        if self.on.is_some() {
            let level = 4.0 + 1396.0 * self.ambient.clamp(0.0, 1.0);
            level * f32::from(self.brightness) / 5.0
        } else {
            0.0
        }
    }
}

/// Buttons and indicators of the console, from the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConsoleButton {
    /// Under a clear cover, like the two after.
    BreakerOff,
    BatteryOff,
    PantographDown,
    TurnLeft,
    BatteryOn,
    BreakerOn,
    Hazard,
    TrainStop,
    NoTrainStop,
    BypassActive,
    PassengerEmergency,
    DoorStatus,
    MajorFault,
    PantographUp,
    ReleaseLeft,
    OpenLeft,
    CabAccessLeft,
    Uncouple,
    WindowHeater,
    Gong,
    PassengerLightsOff,
    PassengerLightsOn,
    PassengerIntercom,
    Close,
    IntercomRequest,
    TurnRight,
    Blank,
    Transmit1,
    Transmit2,
    TestLamp,
    ReleaseRight,
    OpenRight,
    CabAccessRight,
    LoudBell,
    Bell,
    WigWag,
    Beam,
}

const PLUM: Rgb = rgb(0x6a2438);
const DARK: Rgb = rgb(0x20262a);
const GREEN: Rgb = rgb(0x1f9c84);
const CRIMSON: Rgb = rgb(0xa01428);
const BLUE: Rgb = rgb(0x2050c8);
const YELLOW: Rgb = rgb(0xf0dc20);
const PALE: Rgb = rgb(0xd0d2d8);

impl ConsoleButton {
    #[rustfmt::skip]
    pub const ALL: [Self; 37] = [
        Self::BreakerOff, Self::BatteryOff, Self::PantographDown, Self::TurnLeft,
        Self::BatteryOn, Self::BreakerOn, Self::Hazard, Self::TrainStop,
        Self::NoTrainStop, Self::BypassActive, Self::PassengerEmergency,
        Self::DoorStatus, Self::MajorFault, Self::PantographUp, Self::ReleaseLeft,
        Self::OpenLeft, Self::CabAccessLeft, Self::Uncouple, Self::WindowHeater,
        Self::Gong, Self::PassengerLightsOff, Self::PassengerLightsOn,
        Self::PassengerIntercom, Self::Close, Self::IntercomRequest, Self::TurnRight,
        Self::Blank, Self::Transmit1, Self::Transmit2, Self::TestLamp,
        Self::ReleaseRight, Self::OpenRight, Self::CabAccessRight, Self::LoudBell,
        Self::Bell, Self::WigWag, Self::Beam,
    ];

    /// Color of the cap, and the legend.
    fn face(self) -> (Rgb, &'static [&'static str]) {
        match self {
            Self::BreakerOff => (PLUM, &["MCB", "OFF"]),
            Self::BatteryOff => (PLUM, &["BATTERY", "OFF"]),
            Self::PantographDown => (PLUM, &["PANTOGRAPH", "DOWN"]),
            Self::TurnLeft | Self::TurnRight => (DARK, &[]),
            Self::BatteryOn => (GREEN, &["BATTERY", "ON"]),
            Self::BreakerOn => (GREEN, &["MCB", "ON"]),
            Self::Hazard => (CRIMSON, &["HAZARD"]),
            Self::TrainStop => (BLUE, &["ATS"]),
            Self::NoTrainStop => (YELLOW, &["NO ATS"]),
            Self::BypassActive => (YELLOW, &["BYPASS", "ACTIVE"]),
            Self::PassengerEmergency => (CRIMSON, &["PASSENGER", "EMERGENCY"]),
            Self::DoorStatus => (CRIMSON, &["DOOR", "STATUS"]),
            Self::MajorFault => (CRIMSON, &["MAJOR", "FAULT"]),
            Self::PantographUp => (GREEN, &["PANTOGRAPH", "UP"]),
            Self::ReleaseLeft => (CRIMSON, &["RELEASE", "LEFT"]),
            Self::OpenLeft => (CRIMSON, &["OPEN", "LEFT"]),
            Self::CabAccessLeft => (CRIMSON, &["CAB", "ACCESS", "LEFT"]),
            Self::Uncouple => (YELLOW, &["UNCOUPLE"]),
            Self::WindowHeater => (YELLOW, &["WINDSHIELD", "CAB WINDOW", "HEATER"]),
            Self::Gong => (PALE, &["GONG"]),
            Self::PassengerLightsOff => (PALE, &["PASSENGER", "LIGHTS", "OFF"]),
            Self::PassengerLightsOn => (GREEN, &["PASSENGER", "LIGHTS", "ON"]),
            Self::PassengerIntercom => (PALE, &["PASSENGER", "INTERCOM"]),
            Self::Close => (GREEN, &["CLOSE"]),
            Self::IntercomRequest => (YELLOW, &["INTERCOM", "REQUEST"]),
            Self::Blank | Self::LoudBell => (PALE, &[]),
            Self::Transmit1 => (PALE, &["TRANSMIT", "1"]),
            Self::Transmit2 => (PALE, &["TRANSMIT", "2"]),
            Self::TestLamp => (PALE, &["TEST", "LAMP"]),
            Self::ReleaseRight => (CRIMSON, &["RELEASE", "RIGHT"]),
            Self::OpenRight => (CRIMSON, &["OPEN", "RIGHT"]),
            Self::CabAccessRight => (CRIMSON, &["CAB", "ACCESS", "RIGHT"]),
            Self::Bell => (PALE, &["BELL"]),
            Self::WigWag => (PALE, &["WIG/WAG"]),
            Self::Beam => (BLUE, &["HI/LO", "BEAM"]),
        }
    }

    fn paint(self, s: &mut Scene, a: Area, lit: bool) {
        let (color, legend) = self.face();
        // The photos show the green caps with dark letters.
        let white = [PLUM, CRIMSON, BLUE].contains(&color);
        let ink = if white { rgb(0xf4f0f0) } else { rgb(0x20241c) };
        s.panel(a, 4.0, rgb(0x101214), Some((rgb(0x2c3034), 1.5)));
        let cap = a.inset(6.0);
        let glow = color.shade(if lit { 0.45 } else { -0.15 });
        s.gradient(cap, 3.0, glow.shade(0.12), glow.shade(-0.08), None);
        let ink = if lit && white { WHITE } else { ink };
        let (x, y) = cap.center();
        match self {
            Self::TurnLeft | Self::TurnRight => {
                let d = if self == Self::TurnLeft { -1.0 } else { 1.0 };
                let arrow = if lit { rgb(0x50ff90) } else { rgb(0x2f6656) };
                s.triangle((x + 9.0 * d, y), 15.0, (d, 0.0), arrow);
                let tail = x - 12.0 * d;
                s.rect(area(tail - 8.0, y - 6.0, tail + 8.0, y + 6.0), arrow);
            }
            Self::LoudBell => {
                let bell = vec![
                    (x - 15.0, y + 11.0),
                    (x - 10.0, y + 5.0),
                    (x - 8.0, y - 8.0),
                    (x, y - 14.0),
                    (x + 8.0, y - 8.0),
                    (x + 10.0, y + 5.0),
                    (x + 15.0, y + 11.0),
                    (x - 15.0, y + 11.0),
                ];
                s.line(bell, 2.0, ink);
                s.circle((x, y + 14.0), 3.0, ink);
                for (side, dy) in [(-1.0, -9.0), (-1.0, 0.0), (1.0, -9.0), (1.0, 0.0)] {
                    let from = (x + side * 18.0, y + dy);
                    let to = (x + side * 29.0, y + dy * 1.5);
                    s.line(vec![from, to], 2.0, ink);
                }
            }
            _ => {
                let fits = |&size: &u16| {
                    let widest = legend.iter().map(|l| bold(size).width(l));
                    widest.fold(0.0, f32::max) <= cap.w - 4.0
                };
                let top = if legend.len() > 2 { 13 } else { 15 };
                let size = (9..=top).rev().find(fits).unwrap_or(9);
                let style = bold(size).center().color(ink);
                s.lines_in(cap.inset(1.0), style, legend, f32::from(size) + 2.0);
            }
        }
    }
}

/// The caps of every [`ConsoleButton`], in one image.
#[derive(Debug, Default)]
pub struct ConsoleButtons {
    lit: Vec<ConsoleButton>,
    held: Option<ConsoleButton>,
    painter: Painter,
    events: Vec<Event>,
    on: bool,
    ambient: f32,
}

impl ConsoleButtons {
    const COLUMNS: usize = 8;
    pub const SIZE: (u32, u32) = (8 * 96, 5 * 64);

    /// Where a button is in the image.  The areas serve as texture
    /// coordinates, and as the target of `touch`.
    pub fn cell(button: ConsoleButton) -> [f32; 4] {
        let i = button as usize;
        let x = 96.0 * (i % Self::COLUMNS) as f32;
        let y = 64.0 * (i / Self::COLUMNS) as f32;
        [x, y, 96.0, 64.0]
    }

    pub fn is_lit(&self, button: ConsoleButton) -> bool {
        self.on && (self.lit.contains(&button) || self.held == Some(ConsoleButton::TestLamp))
    }

    pub fn press(&mut self, button: ConsoleButton) {
        self.held = Some(button);
        self.events.push(Event::ConsoleButton(button, true));
    }
}

impl Device for ConsoleButtons {
    fn size(&self) -> (u32, u32) {
        Self::SIZE
    }

    fn update(&mut self, input: &DeviceInput, _dt: f32) {
        self.on = input.ignition;
        self.ambient = input.ambient_light;
        self.lit = input.rail.as_ref().map_or(Vec::new(), |r| r.lamps.clone());
    }

    fn touch(&mut self, x: f32, y: f32) {
        let hit = ConsoleButton::ALL.into_iter().find(|&b| {
            let [bx, by, w, h] = Self::cell(b);
            area(bx, by, bx + w, by + h).contains(x, y)
        });
        if let Some(button) = hit {
            self.press(button);
        }
    }

    fn release(&mut self) {
        if let Some(button) = self.held.take() {
            self.events.push(Event::ConsoleButton(button, false));
        }
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        let mut s = Scene::new(BLACK);
        for button in ConsoleButton::ALL {
            let [x, y, w, h] = Self::cell(button);
            let a = area(x, y, x + w, y + h).inset(3.0);
            button.paint(&mut s, a, self.is_lit(button));
        }
        self.painter.draw(s, image)
    }

    fn luminance(&self) -> f32 {
        if self.on {
            6.0 + 294.0 * self.ambient.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}

/// Keys of the route and train panel.  What the letters mean is unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeKey {
    N,
    C,
    R,
    Star,
}

/// Hanning & Kahl panel on the side desk: thumbwheels for the route and the
/// train, which the switches and signals along the line read, and four keys.
#[derive(Debug)]
pub struct TrainCodePanel {
    /// Two digits of the route, and two of the train.
    digits: [u8; 4],
    held: Option<CodeKey>,
    painter: Painter,
    events: Vec<Event>,
}

impl Default for TrainCodePanel {
    fn default() -> Self {
        Self::new(0, 0)
    }
}

const CODE_KEYS: [(CodeKey, &str); 4] = [
    (CodeKey::N, "N"),
    (CodeKey::C, "C"),
    (CodeKey::R, "R"),
    (CodeKey::Star, "*"),
];

fn wheel_area(i: usize) -> Area {
    let x = 44.0 + 30.0 * i as f32 + if i > 1 { 8.0 } else { 0.0 };
    area(x, 84.0, x + 30.0, 176.0)
}

fn code_area(i: usize) -> Area {
    let x = 196.0 + 80.0 * i as f32;
    area(x, 88.0, x + 74.0, 162.0)
}

impl TrainCodePanel {
    pub const SIZE: (u32, u32) = (560, 220);

    /// Two digits each.
    pub fn new(route: u8, train: u8) -> Self {
        Self {
            digits: [route / 10 % 10, route % 10, train / 10 % 10, train % 10],
            held: None,
            painter: Painter::default(),
            events: Vec::new(),
        }
    }

    pub fn route(&self) -> u8 {
        self.digits[0] * 10 + self.digits[1]
    }

    pub fn train(&self) -> u8 {
        self.digits[2] * 10 + self.digits[3]
    }
}

impl Device for TrainCodePanel {
    fn size(&self) -> (u32, u32) {
        Self::SIZE
    }

    fn update(&mut self, _input: &DeviceInput, _dt: f32) {}

    /// The plunger above a digit counts up, and the one below counts down.
    fn touch(&mut self, x: f32, y: f32) {
        if let Some(i) = (0..4).find(|&i| wheel_area(i).contains(x, y)) {
            let up = y < wheel_area(i).center().1;
            self.digits[i] = (self.digits[i] + if up { 1 } else { 9 }) % 10;
        } else if let Some(i) = (0..4).find(|&i| code_area(i).contains(x, y)) {
            self.held = Some(CODE_KEYS[i].0);
            self.events.push(Event::TrainCode {
                key: CODE_KEYS[i].0,
                route: self.route(),
                train: self.train(),
            });
        }
    }

    fn release(&mut self) {
        self.held = None;
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        let mut s = Scene::new(rgb(0x2e2f33));
        for (x, y) in [(20.0, 20.0), (540.0, 20.0), (20.0, 200.0), (540.0, 200.0)] {
            s.circle((x, y), 11.0, rgb(0xb4b8bc));
            s.line(vec![(x - 5.0, y), (x + 5.0, y)], 2.5, rgb(0x303234));
            s.line(vec![(x, y - 5.0), (x, y + 5.0)], 2.5, rgb(0x303234));
        }
        // The maker's plate.
        let plate = area(330.0, 18.0, 500.0, 54.0);
        s.panel(plate, 1.0, rgb(0xd8dadc), None);
        s.rect(area(338.0, 24.0, 364.0, 48.0), rgb(0x4a1418));
        s.triangle((351.0, 34.0), 7.0, (0.0, -1.0), WHITE);
        s.rect(area(348.0, 36.0, 354.0, 44.0), WHITE);
        let small = bold(12).center().color(rgb(0x3a1c20));
        s.text(432.0, 33.0, small, "HANNING & KAHL");
        s.text(432.0, 48.0, small, "GERMANY");

        s.text(75.0, 76.0, bold(18).center().color(WHITE), "Route");
        s.text(142.0, 76.0, bold(18).center().color(WHITE), "Train");
        for (i, digit) in self.digits.iter().enumerate() {
            let a = wheel_area(i);
            let (x, y) = a.center();
            s.panel(a, 1.0, rgb(0x121314), Some((rgb(0x3c3e42), 1.0)));
            for y in [a.y + 10.0, a.y + a.h - 10.0] {
                let plunger = area(x - 6.0, y - 6.0, x + 6.0, y + 6.0);
                s.panel(plunger, 1.0, rgb(0x34363a), Some((rgb(0x56585c), 1.0)));
            }
            s.rect(area(x - 9.0, y - 15.0, x + 9.0, y + 15.0), rgb(0x282a2e));
            let style = regular(24).center().color(rgb(0xe8eaec));
            s.text(x, y + 9.0, style, digit.to_string());
        }
        for (i, (key, name)) in CODE_KEYS.into_iter().enumerate() {
            let a = code_area(i);
            s.panel(a, 5.0, rgb(0x0e0f10), None);
            let color = if self.held == Some(key) {
                rgb(0xfff0a8)
            } else {
                rgb(0xe0b83c)
            };
            s.panel(a.inset(6.0), 3.0, color, Some((color.shade(-0.2), 1.5)));
            let style = regular(28).center().color(rgb(0x3a3010));
            let mut face = a;
            if key == CodeKey::Star {
                face.y += 6.0;
            }
            s.text_in(face, style, name);
        }
        self.painter.draw(s, image)
    }

    fn luminance(&self) -> f32 {
        0.0
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}

/// The four keys under the arrows of the announcement panel.
const SOFT_KEYS: [&str; 4] = ["PREV", "NEXT", "PLAY", "MUTE"];

/// Automatic announcement control panel, left of the console: a teal screen
/// above four keys, which digits 1 to 4 press.
#[derive(Debug, Default)]
pub struct AnnouncementPanel {
    lines: Option<[String; 2]>,
    /// Stops of the trip.
    stops: usize,
    next: Option<usize>,
    /// The stop which the next announcement names.
    stop: Option<usize>,
    /// Steps away from the next stop, by hand.
    offset: isize,
    muted: bool,
    ambient: f32,
    painter: Painter,
    events: Vec<Event>,
}

impl AnnouncementPanel {
    pub const SIZE: (u32, u32) = (320, 128);

    fn step(&mut self, by: isize) {
        if let Some(stop) = self.stop {
            let to = stop.saturating_add_signed(by);
            if to != stop && to < self.stops {
                self.offset += by;
            }
        }
    }
}

impl Device for AnnouncementPanel {
    fn size(&self) -> (u32, u32) {
        Self::SIZE
    }

    fn update(&mut self, input: &DeviceInput, _dt: f32) {
        self.ambient = input.ambient_light;
        let trip = input.trip();
        self.stops = trip.map_or(0, |t| t.stops.len());
        let next = input.progress.as_ref().and_then(|p| p.next_stop);
        let next = next.filter(|&i| i < self.stops);
        // Passing a stop ends a selection by hand.
        if next != self.next {
            (self.next, self.offset) = (next, 0);
        }
        self.stop = next.and_then(|n| n.checked_add_signed(self.offset));
        self.lines = input.rail.as_ref().filter(|_| input.ignition).map(|rail| {
            let name = trip
                .zip(self.stop)
                .map_or("NO TRIP", |(t, i)| t.stops[i].name.as_str());
            [
                format!("{} LINE", rail.line),
                name.trim_end_matches(" Station").to_uppercase(),
            ]
        });
    }

    fn key(&mut self, key: Key) {
        match key {
            Key::Digit(1) => self.step(-1),
            Key::Digit(2) => self.step(1),
            Key::Digit(3) => {
                if let Some(stop) = self.stop {
                    self.events.push(Event::StationAnnounced(stop));
                }
            }
            Key::Digit(4) => {
                self.muted = !self.muted;
                self.events.push(Event::AnnouncementsMuted(self.muted));
            }
            _ => return,
        }
        self.events.push(Event::Sound(Sound::SignKey));
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        let mut s = Scene::new(rgb(0x06302c));
        if let Some([line, stop]) = &self.lines {
            s = Scene::new(rgb(0x0a8478));
            let text = mono(22).color(rgb(0xc8fff0));
            s.text(12.0, 28.0, text, line.as_str());
            if self.muted {
                s.text(308.0, 28.0, text.right(), "MUTED");
            }
            s.text_in(area(12.0, 40.0, 308.0, 76.0), text, stop);
            for (i, name) in SOFT_KEYS.into_iter().enumerate() {
                let style = mono(18).center().color(rgb(0xc8fff0));
                s.text(40.0 + 80.0 * i as f32, 116.0, style, name);
            }
        }
        self.painter.draw(s, image)
    }

    fn luminance(&self) -> f32 {
        if self.lines.is_some() {
            5.0 + 95.0 * self.ambient.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}
