//! Luminator ODK sign controller, as fitted to MCI coach 3611.

use super::layout::{code_text, preview, public_message};
use super::{SignPage, pages};
use crate::event::{Event, Sound};
use crate::gfx::{BLACK, Image, Painter, Rgb, Scene, WHITE, area, bold, regular, rgb};
use crate::input::DeviceInput;
use crate::{Device, Key};

pub const SIZE: (u32, u32) = (640, 480);

/// From Enter until the sign changes.
const LOAD_SECONDS: f32 = 5.0;
const NOTICE_SECONDS: f32 = 2.5;

const PALE: Rgb = rgb(0xdcecf2);
const TEAL: Rgb = rgb(0x8cc8cc);
const EDGE: Rgb = rgb(0x4c8890);
const ORANGE: Rgb = rgb(0xff9820);

/// The labels along the bottom of the screen, and the oval buttons below.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoftKey {
    Menu,
    Run,
    Route,
    PublicMessage,
    DestA,
    DestB,
}

impl SoftKey {
    pub const ALL: [Self; 6] = [
        Self::Menu,
        Self::Run,
        Self::Route,
        Self::PublicMessage,
        Self::DestA,
        Self::DestB,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Menu => "Menu",
            Self::Run => "Run",
            Self::Route => "Route",
            Self::PublicMessage => "P/R",
            Self::DestA => "DestA",
            Self::DestB => "DestB",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum State {
    Preview,
    Menu,
    Entry(SoftKey, String),
    Loading(f32, Event),
    Notice(String, f32),
}

/// The operator types a code, and Enter changes the sign.
#[derive(Debug)]
pub struct Odk {
    on: bool,
    state: State,
    /// The sign, page by page.
    preview: Vec<SignPage>,
    route: String,
    route_codes: Vec<String>,
    age: f32,
    ambient: f32,
    painter: Painter,
    events: Vec<Event>,
}

impl Default for Odk {
    fn default() -> Self {
        Self {
            on: false,
            state: State::Preview,
            preview: Vec::new(),
            route: String::new(),
            route_codes: Vec::new(),
            age: 0.0,
            ambient: 1.0,
            painter: Painter::default(),
            events: Vec::new(),
        }
    }
}

impl Odk {
    pub fn press(&mut self, key: SoftKey) {
        if !self.on || matches!(self.state, State::Loading(..)) {
            return;
        }
        self.events.push(Event::Sound(Sound::SignKey));
        let again = matches!(&self.state, State::Entry(k, _) if *k == key)
            || key == SoftKey::Menu && self.state == State::Menu;
        self.state = if again {
            State::Preview
        } else if key == SoftKey::Menu {
            State::Menu
        } else {
            State::Entry(key, String::new())
        };
    }

    fn enter(&mut self, key: SoftKey, text: String) {
        let bad = |what: &str| State::Notice(format!("{what} {text} not found"), NOTICE_SECONDS);
        let code = (!text.is_empty()).then(|| text.clone());
        let of_route = key == SoftKey::DestA && self.route_codes.contains(&text);
        let known = of_route || code.as_deref().is_none_or(|c| code_text(c).is_some());
        self.state = match key {
            SoftKey::Menu => State::Preview,
            SoftKey::Run => State::Loading(LOAD_SECONDS, Event::SignRun(text)),
            // The terminal sets the route, and RTD keeps the codes of routes
            // on a website for employees.
            SoftKey::Route => State::Notice("Route set by INIT".to_owned(), NOTICE_SECONDS),
            SoftKey::PublicMessage => match text.parse().unwrap_or(0) {
                n if n == 0 || public_message(n).is_some() => {
                    State::Loading(LOAD_SECONDS, Event::PublicMessage(n))
                }
                _ => bad("Message"),
            },
            SoftKey::DestA | SoftKey::DestB if known => State::Loading(
                LOAD_SECONDS,
                Event::SignOverride {
                    second: key == SoftKey::DestB,
                    code,
                },
            ),
            SoftKey::DestA | SoftKey::DestB => bad("Code"),
        };
    }
}

fn soft_area(i: usize) -> crate::gfx::Area {
    let x = 5.0 + 105.5 * i as f32;
    area(x, 398.0, x + 101.0, 464.0)
}

impl Device for Odk {
    fn size(&self) -> (u32, u32) {
        SIZE
    }

    fn update(&mut self, input: &DeviceInput, dt: f32) {
        self.ambient = input.ambient_light;
        self.on = input.ignition;
        self.age += dt;
        if !self.on {
            self.state = State::Preview;
        }
        let sign = &input.sign;
        let mut preview: Vec<SignPage> = sign
            .codes
            .iter()
            .flatten()
            .filter_map(|c| code_text(c))
            .map(SignPage::text)
            .collect();
        if preview.is_empty()
            && let Some((route, headsign)) = &sign.trip
        {
            preview = pages(route, headsign);
        }
        preview.extend(public_message(sign.message).map(SignPage::text));
        self.preview = preview;
        self.route_codes.clone_from(&sign.route_codes);
        self.route = sign
            .trip
            .as_ref()
            .map_or(String::new(), |(route, _)| route.clone());
        match &mut self.state {
            State::Loading(left, event) => {
                *left -= dt;
                if *left <= 0.0 {
                    self.events.push(event.clone());
                    self.state = State::Preview;
                }
            }
            State::Notice(_, left) => {
                *left -= dt;
                if *left <= 0.0 {
                    self.state = State::Preview;
                }
            }
            _ => {}
        }
    }

    fn touch(&mut self, x: f32, y: f32) {
        if let Some(i) = (0..6).find(|&i| soft_area(i).contains(x, y)) {
            self.press(SoftKey::ALL[i]);
        }
    }

    /// Up and down step the last character, which is the way to A through F.
    fn key(&mut self, key: Key) {
        let State::Entry(field, text) = &mut self.state else {
            return;
        };
        let field = *field;
        self.events.push(Event::Sound(Sound::SignKey));
        let length = match field {
            SoftKey::PublicMessage => 1,
            _ => 4,
        };
        match key {
            Key::Digit(d) if text.len() < length => text.push(char::from(b'0' + d)),
            Key::Up | Key::Down => {
                if let Some(c) = text.pop() {
                    let by = if key == Key::Up { 1 } else { 15 };
                    let next = (c.to_digit(16).unwrap_or(0) + by) % 16;
                    let next = char::from_digit(next, 16).unwrap_or('0');
                    text.push(next.to_ascii_uppercase());
                }
            }
            Key::Star => {
                text.pop();
            }
            Key::Back | Key::Hash => self.state = State::Preview,
            Key::Enter => {
                let text = std::mem::take(text);
                self.enter(field, text);
            }
            Key::Digit(_) => {}
        }
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        if !self.on {
            return self.painter.draw(Scene::new(BLACK), image);
        }
        let mut s = Scene::new(PALE);
        s.rect(area(0.0, 0.0, 640.0, 60.0), rgb(0xc4e2ec));
        let arc: Vec<_> = (0..=24)
            .map(|i| {
                let a = std::f32::consts::PI * (0.12 + 0.76 * i as f32 / 24.0);
                (315.0 - 170.0 * a.cos(), 190.0 - 120.0 * a.sin())
            })
            .collect();
        s.line(arc, 9.0, rgb(0xf0d070));
        s.triangle((20.0, 24.0), 14.0, (0.0, -1.0), ORANGE);
        s.text(20.0, 32.0, bold(16).center().color(WHITE), "!");

        let screen = area(118.0, 118.0, 518.0, 222.0);
        s.panel(screen, 0.0, rgb(0x38302c), None);
        if !self.preview.is_empty() {
            let page = &self.preview[(self.age / 3.0) as usize % self.preview.len()];
            s.dots(126.0, 143.0, 3.0, preview(page), rgb(0xf09860), None);
        }

        let panel = area(70.0, 244.0, 570.0, 376.0);
        if self.state != State::Preview {
            s.panel(panel, 6.0, WHITE, Some((EDGE, 2.0)));
        }
        match &self.state {
            State::Preview => {}
            State::Menu => {
                for (i, line) in [
                    "Front  16 x 160    OK",
                    "Side  8 x 96    OK",
                    "Rear  16 x 48    OK",
                ]
                .iter()
                .enumerate()
                {
                    s.text(96.0, 280.0 + 38.0 * i as f32, regular(26), *line);
                }
            }
            State::Entry(key, text) => {
                s.text(92.0, 322.0, bold(34), format!("{}:", key.label()));
                let field = area(228.0, 276.0, 408.0, 344.0);
                s.panel(field, 0.0, PALE, Some((BLACK, 1.5)));
                s.text(240.0, 325.0, bold(40), format!("{text}|"));
                s.text(424.0, 320.0, regular(24), "then Enter");
                if *key == SoftKey::Route && text.is_empty() {
                    s.text(228.0, 367.0, regular(18), format!("Now {}", self.route));
                }
            }
            State::Loading(left, _) => {
                s.text(320.0, 294.0, bold(28).center(), "Updating signs");
                let done = ((1.0 - left / LOAD_SECONDS) * 20.0).floor() / 20.0;
                let bar = area(100.0, 320.0, 540.0, 350.0);
                s.panel(bar, 0.0, PALE, Some((EDGE, 1.5)));
                s.rect(area(102.0, 322.0, 102.0 + 436.0 * done, 348.0), TEAL);
            }
            State::Notice(text, _) => {
                s.text_in(panel.inset(12.0), bold(30).center(), text);
            }
        }
        for (i, key) in SoftKey::ALL.iter().enumerate() {
            let on = matches!(&self.state, State::Entry(k, _) if k == key)
                || *key == SoftKey::Menu && self.state == State::Menu;
            let color = if on { TEAL.shade(-0.3) } else { TEAL };
            s.gradient(
                soft_area(i),
                10.0,
                color.shade(0.35),
                color,
                Some((EDGE, 1.5)),
            );
            s.text_in(soft_area(i), regular(24).center(), key.label());
        }
        self.painter.draw(s, image)
    }

    fn luminance(&self) -> f32 {
        if self.on {
            60.0 + 440.0 * self.ambient.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}
