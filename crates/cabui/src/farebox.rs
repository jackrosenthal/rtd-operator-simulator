//! Farebox displays and keypad.  RTD's guide gives the keys, the sign-on
//! steps, and the sounds.

use crate::event::{Event, FareClass, Sound};
use crate::gfx::{Image, Painter, Rgb, Scene, area, bold, rgb};
use crate::input::{DeviceInput, Occurrence, dollars};
use crate::{Device, Key};

/// The fare display at the left, and the text display at the right.
pub const SIZE: (u32, u32) = (480, 80);

const FULL: u32 = 275;
const AIRPORT: u32 = 1000;
const DISCOUNT: u32 = 135;
/// Money on the display returns to zero after this long without a key.
const IDLE_SECONDS: f32 = 20.0;
const FLASH_SECONDS: f32 = 1.0;
const NOTICE_SECONDS: f32 = 2.0;

const LIT: Rgb = rgb(0xff4030);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FareboxKey {
    Digit(u8),
    /// `* Output`.
    Star,
    /// `# Input`.
    Hash,
    /// The green button.
    Dump,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Fare,
    Employee,
    Route,
    Run,
    Trip,
}

#[derive(Clone, Debug, PartialEq)]
enum State {
    /// Counting fares.
    Service,
    /// `#` waits for `*`, or shows the fare set after a flash.
    Prefix(f32),
    Entry(Field, String),
}

#[derive(Debug)]
pub struct Farebox {
    on: bool,
    state: State,
    fare: u32,
    employee: String,
    route: String,
    run: String,
    trip: String,
    deposited: u32,
    idle: f32,
    notice: Option<(String, f32)>,
    clock: f32,
    ambient: f32,
    painter: Painter,
    events: Vec<Event>,
}

impl Default for Farebox {
    fn default() -> Self {
        Self {
            on: false,
            state: State::Service,
            fare: FULL,
            employee: String::new(),
            route: String::new(),
            run: String::new(),
            trip: String::new(),
            deposited: 0,
            idle: 0.0,
            notice: None,
            clock: 0.0,
            ambient: 1.0,
            painter: Painter::default(),
            events: Vec::new(),
        }
    }
}

impl Farebox {
    fn sound(&mut self, sound: Sound) {
        self.events.push(Event::Sound(sound));
    }

    fn record(&mut self, class: FareClass, name: &str) {
        self.events.push(Event::FareRecorded {
            class,
            cents: self.deposited,
        });
        self.notice = Some((name.to_owned(), NOTICE_SECONDS));
        self.deposited = 0;
    }

    fn count(&mut self, digit: u8) {
        let (class, name) = match digit {
            1 => (FareClass::Full, "FULL FARE"),
            2 => (FareClass::DayPass, "DAY PASS"),
            3 => (FareClass::Discount, "DISCOUNT"),
            4 => (FareClass::Wheelchair, "WHEELCHAIR"),
            5 => (FareClass::Bicycle, "BICYCLE"),
            6 => (FareClass::Partial, "PARTIAL"),
            7 => (FareClass::AccessARide, "ACCESS-A-RIDE"),
            // The hold key keeps the money on the display.
            0 => {
                self.idle = 0.0;
                self.notice = Some(("HOLD".to_owned(), NOTICE_SECONDS));
                return;
            }
            _ => return,
        };
        if class == FareClass::DayPass {
            self.sound(Sound::FareboxDayPass);
        }
        self.record(class, name);
    }

    pub fn press(&mut self, key: FareboxKey) {
        if !self.on {
            return;
        }
        self.sound(Sound::FareboxKey);
        self.idle = 0.0;
        match (std::mem::replace(&mut self.state, State::Service), key) {
            (State::Service, FareboxKey::Hash) => self.state = State::Prefix(0.0),
            (State::Service, FareboxKey::Digit(d)) => self.count(d),
            (State::Service, FareboxKey::Dump) => {
                self.deposited = 0;
                self.notice = Some(("DUMP".to_owned(), NOTICE_SECONDS));
            }
            (State::Service, FareboxKey::Star) => {}
            (State::Prefix(_), FareboxKey::Star) => {
                self.sound(Sound::FareboxSegment);
                self.events.push(Event::FareboxSegmented);
                self.notice = Some(("NEW RECORD".to_owned(), NOTICE_SECONDS));
            }
            (State::Prefix(t), FareboxKey::Digit(1 | 3)) if t < FLASH_SECONDS => {
                // The display still flashes, so the farebox ignores the key.
                self.state = State::Prefix(t);
            }
            (State::Prefix(_), FareboxKey::Digit(d @ (1 | 3))) => {
                self.fare = if d == 1 { FULL } else { AIRPORT };
                self.state = State::Entry(Field::Fare, String::new());
            }
            (State::Prefix(_), FareboxKey::Hash) => {
                self.state = State::Entry(Field::Employee, String::new());
            }
            (State::Prefix(t), FareboxKey::Digit(_)) => self.state = State::Prefix(t),
            (State::Entry(Field::Fare, text), FareboxKey::Digit(_)) => {
                self.state = State::Entry(Field::Fare, text);
            }
            (State::Entry(field, mut text), FareboxKey::Digit(d)) => {
                if text.len() < 6 {
                    text.push(char::from(b'0' + d));
                }
                self.state = State::Entry(field, text);
            }
            (State::Entry(field, _), FareboxKey::Star) => {
                self.state = State::Entry(field, String::new());
            }
            (State::Entry(field, text), FareboxKey::Hash) => {
                self.store(field, text);
                let next = match field {
                    Field::Fare => Field::Employee,
                    Field::Employee => Field::Route,
                    Field::Route => Field::Run,
                    Field::Run | Field::Trip => Field::Trip,
                };
                self.state = State::Entry(next, String::new());
            }
            (State::Entry(field, text), FareboxKey::Dump) => {
                self.store(field, text);
                self.finish();
            }
            (State::Prefix(_), FareboxKey::Dump) => self.finish(),
        }
    }

    /// An empty entry keeps the previous value.
    fn store(&mut self, field: Field, text: String) {
        if text.is_empty() {
            return;
        }
        match field {
            Field::Fare => {}
            Field::Employee => self.employee = text,
            Field::Route => self.route = text,
            Field::Run => self.run = text,
            Field::Trip => self.trip = text,
        }
    }

    fn finish(&mut self) {
        self.events.push(Event::FareboxProgrammed {
            cents: self.fare,
            employee: self.employee.clone(),
            route: self.route.clone(),
            run: self.run.clone(),
            trip: self.trip.clone(),
        });
        self.notice = Some(("READY".to_owned(), NOTICE_SECONDS));
    }

    fn insert(&mut self, cents: u32) {
        let before = self.deposited;
        self.deposited += cents;
        self.idle = 0.0;
        if self.deposited == self.fare {
            self.sound(Sound::FareboxFullFare);
            self.record(FareClass::Full, "FULL FARE");
        } else if self.deposited > self.fare && before <= self.fare {
            self.sound(Sound::FareboxExcess);
        }
    }

    fn text(&self) -> String {
        if let Some((text, _)) = &self.notice {
            return text.clone();
        }
        match &self.state {
            State::Prefix(t) if *t < FLASH_SECONDS => {
                if ((t * 8.0) as u32).is_multiple_of(2) {
                    "FARE SET".to_owned()
                } else {
                    String::new()
                }
            }
            State::Prefix(_) => format!("FARE {}", dollars(self.fare)),
            State::Entry(Field::Fare, _) => format!("FARE {}", dollars(self.fare)),
            State::Entry(field, text) => {
                let (name, stored) = match field {
                    Field::Fare => ("FARE", ""),
                    Field::Employee => ("EMPL", self.employee.as_str()),
                    Field::Route => ("ROUTE", self.route.as_str()),
                    Field::Run => ("RUN", self.run.as_str()),
                    Field::Trip => ("TRIP", self.trip.as_str()),
                };
                format!("{name} {}", if text.is_empty() { stored } else { text })
            }
            State::Service if self.deposited > self.fare => {
                format!("OVER {}", dollars(self.deposited - self.fare))
            }
            State::Service if self.deposited == DISCOUNT => "DISCOUNT?".to_owned(),
            State::Service => format!("RTE {}", self.route),
        }
    }
}

impl Device for Farebox {
    fn size(&self) -> (u32, u32) {
        SIZE
    }

    fn update(&mut self, input: &DeviceInput, dt: f32) {
        self.on = input.ignition;
        self.ambient = input.ambient_light;
        self.clock += dt;
        if let State::Prefix(t) = &mut self.state {
            *t += dt;
        }
        if let Some((_, left)) = &mut self.notice {
            *left -= dt;
            if *left <= 0.0 {
                self.notice = None;
            }
        }
        self.idle += dt;
        if self.idle > IDLE_SECONDS && self.deposited > 0 {
            self.record(FareClass::Partial, "PARTIAL");
        }
        if self.on {
            for event in &input.events {
                if let Occurrence::CashInserted { cents } = event {
                    self.insert(*cents);
                }
            }
        }
    }

    fn key(&mut self, key: Key) {
        let key = match key {
            Key::Digit(d) => FareboxKey::Digit(d),
            Key::Star => FareboxKey::Star,
            Key::Hash => FareboxKey::Hash,
            Key::Enter => FareboxKey::Dump,
            Key::Up | Key::Down | Key::Back => return,
        };
        self.press(key);
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        let mut s = Scene::new(rgb(0x181818));
        let (amount, text) = if self.on {
            (
                format!("{:.2}", f64::from(self.deposited) / 100.0),
                self.text(),
            )
        } else {
            (String::new(), String::new())
        };
        let left = area(6.0, 8.0, 156.0, 72.0);
        let right = area(168.0, 8.0, 474.0, 72.0);
        for a in [left, right] {
            s.panel(a, 3.0, rgb(0x200604), Some((rgb(0x3a3a3a), 2.0)));
        }
        seven_segments(&mut s, &amount, 148.0, 15.0);
        s.text_in(right.inset(10.0), bold(34).color(LIT), &text);
        self.painter.draw(s, image)
    }

    fn luminance(&self) -> f32 {
        if self.on {
            15.0 + 285.0 * self.ambient.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}

/// Digits which end at `right`, 50 pixels tall.
fn seven_segments(s: &mut Scene, text: &str, right: f32, top: f32) {
    // Segments a through g.
    const DIGITS: [u8; 10] = [
        0b0111111, 0b0000110, 0b1011011, 0b1001111, 0b1100110, 0b1101101, 0b1111101, 0b0000111,
        0b1111111, 0b1101111,
    ];
    let (w, h, pitch) = (22.0, 25.0, 33.0);
    let mut x = right - w;
    for c in text.chars().rev() {
        if c == '.' {
            s.circle((x + pitch - 5.5, top + 2.0 * h), 3.0, LIT);
            continue;
        }
        let bits = c.to_digit(10).map_or(0, |d| DIGITS[d as usize]);
        let bars = [
            ((0.0, 0.0), (w, 0.0)),
            ((w, 0.0), (w, h)),
            ((w, h), (w, 2.0 * h)),
            ((0.0, 2.0 * h), (w, 2.0 * h)),
            ((0.0, h), (0.0, 2.0 * h)),
            ((0.0, 0.0), (0.0, h)),
            ((0.0, h), (w, h)),
        ];
        for (i, ((x0, y0), (x1, y1))) in bars.into_iter().enumerate() {
            let along = if x0 == x1 { (0.0, 3.5) } else { (3.5, 0.0) };
            let color = if bits >> i & 1 == 1 {
                LIT
            } else {
                rgb(0x381008)
            };
            s.line(
                vec![
                    (x + x0 + along.0, top + y0 + along.1),
                    (x + x1 - along.0, top + y1 - along.1),
                ],
                4.0,
                color,
            );
        }
        x -= pitch;
    }
}
