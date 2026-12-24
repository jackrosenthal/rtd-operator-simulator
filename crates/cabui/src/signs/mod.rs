//! LED signs outside and inside the vehicle, and the operator's controller.

mod layout;
mod odk;

pub use layout::{SignPage, code_text, pages, rail_pages};
pub use odk::{Odk, SoftKey};

use rtd_core::voice::announced_stop;

use crate::Device;
use crate::dots::{DotFont, Dots};
use crate::gfx::{BLACK, Image, Painter, Rgb, Scene, rgb};
use crate::input::DeviceInput;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SignKind {
    Front,
    Side,
    Rear,
    /// Block number in the lower curb-side corner of the windshield.
    Dash,
    /// Next stop, on the front bulkhead.
    Interior,
    /// Light rail cars.
    TrainFront,
    /// In the side windows of light rail cars.
    TrainSide,
    /// Inside light rail cars.
    TrainInterior,
    /// Silverliner V, with RTD's logo in red at the right.
    CommuterFront,
    CommuterSide,
}

const AMBER: Rgb = rgb(0xffb020);
const RED: Rgb = rgb(0xff3828);
const PAGE_SECONDS: f32 = 3.0;
const SCROLL_DOTS_PER_SECOND: f32 = 30.0;
/// Pixels of the image for each LED.
pub const PITCH: u32 = 6;

impl SignKind {
    /// Columns and rows of LEDs.
    pub const fn matrix(self) -> (usize, usize) {
        match self {
            Self::Front => (160, 16),
            Self::Side => (96, 8),
            Self::Rear => (48, 16),
            Self::Dash => (40, 12),
            Self::Interior => (120, 8),
            Self::TrainFront => (112, 16),
            Self::TrainSide | Self::TrainInterior => (96, 16),
            Self::CommuterFront => (96, 32),
            Self::CommuterSide => (176, 16),
        }
    }

    fn color(self) -> Rgb {
        match self {
            Self::TrainInterior => RED,
            _ => AMBER,
        }
    }

    /// Columns at the right for RTD's logo.
    const fn logo_columns(self) -> usize {
        match self {
            Self::CommuterFront | Self::CommuterSide => 32,
            _ => 0,
        }
    }
}

/// One sign.  The image has `PITCH` pixels per LED.
#[derive(Debug)]
pub struct Sign {
    kind: SignKind,
    pages: Vec<Dots>,
    age: f32,
    lit: bool,
    ambient: f32,
    painter: Painter,
}

impl Sign {
    pub fn new(kind: SignKind) -> Self {
        Self {
            kind,
            pages: Vec::new(),
            age: 0.0,
            lit: false,
            ambient: 1.0,
            painter: Painter::default(),
        }
    }

    /// The LEDs which light now.
    pub fn dots(&self) -> Dots {
        let (w, h) = self.kind.matrix();
        let mut panel = Dots::new(w, h);
        if !self.lit {
            return panel;
        }
        // A page wider than the sign scrolls from the right edge until gone.
        let seconds = |page: &Dots| {
            if page.width > w {
                (page.width + w) as f32 / SCROLL_DOTS_PER_SECOND
            } else {
                PAGE_SECONDS
            }
        };
        let cycle: f32 = self.pages.iter().map(seconds).sum();
        let mut t = if cycle > 0.0 { self.age % cycle } else { 0.0 };
        for page in &self.pages {
            let length = seconds(page);
            if t < length {
                let x = if page.width > w {
                    w as i32 - (t * SCROLL_DOTS_PER_SECOND) as i32
                } else {
                    0
                };
                panel.blit(page, x, 0);
                break;
            }
            t -= length;
        }
        panel
    }

    fn content(&self, input: &DeviceInput) -> Vec<Dots> {
        let sign = &input.sign;
        let trip = sign.trip.as_ref();
        let codes: Vec<&str> = sign
            .codes
            .iter()
            .flatten()
            .filter_map(|c| code_text(c))
            .collect();
        let message = layout::public_message(sign.message);
        match self.kind {
            SignKind::Front | SignKind::Side => {
                let trip = trip.filter(|_| codes.is_empty());
                let mut texts = trip.map_or(Vec::new(), |(r, h)| pages(r, h));
                texts.extend(codes.into_iter().chain(message).map(SignPage::text));
                if self.kind == SignKind::Front {
                    texts.iter().map(layout::front).collect()
                } else {
                    texts.iter().flat_map(layout::side).collect()
                }
            }
            SignKind::Rear if codes.is_empty() => trip
                .map(|(route, _)| layout::centered(&route.to_uppercase(), self.kind.matrix()))
                .into_iter()
                .collect(),
            SignKind::Rear => Vec::new(),
            SignKind::Dash => sign
                .run
                .iter()
                .map(|run| {
                    let text = DotFont::Dash.render(run);
                    let (w, h) = self.kind.matrix();
                    let mut panel = Dots::new(w, h);
                    panel.blit(&text, (w as i32 - text.width as i32) / 2, 0);
                    panel
                })
                .collect(),
            SignKind::Interior => {
                let mut out: Vec<Dots> = input
                    .next_stop_name()
                    .map(|stop| layout::interior(&announced_stop(stop).replace(" & ", "+")))
                    .into_iter()
                    .collect();
                if input.stop_requested {
                    out.push(layout::interior("Stop Requested"));
                }
                out
            }
            SignKind::TrainFront
            | SignKind::TrainSide
            | SignKind::TrainInterior
            | SignKind::CommuterFront
            | SignKind::CommuterSide => {
                let texts = match (codes.first(), trip) {
                    (Some(text), _) => vec![(*text).to_owned()],
                    (None, Some((line, headsign))) => rail_pages(line, headsign),
                    (None, None) => Vec::new(),
                };
                texts
                    .iter()
                    .map(|t| match self.kind.logo_columns() {
                        0 => layout::train(t, self.kind),
                        logo => layout::commuter(t, self.kind, logo),
                    })
                    .collect()
            }
        }
    }
}

impl Device for Sign {
    fn size(&self) -> (u32, u32) {
        let (w, h) = self.kind.matrix();
        (w as u32 * PITCH, h as u32 * PITCH)
    }

    fn update(&mut self, input: &DeviceInput, dt: f32) {
        self.ambient = input.ambient_light;
        self.lit = input.ignition;
        self.age += dt;
        let pages = self.content(input);
        if pages != self.pages {
            self.pages = pages;
            self.age = 0.0;
        }
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        let color = self.kind.color();
        // Daylight shows the dots which are off.
        let day = self.ambient > 0.15;
        let mut scene = Scene::new(if day { rgb(0x040404) } else { BLACK });
        scene.dots(
            0.0,
            0.0,
            PITCH as f32,
            self.dots(),
            color,
            day.then_some(rgb(0x0e0d0b)),
        );
        let (w, h) = self.kind.matrix();
        if self.lit && self.kind.logo_columns() > 0 {
            let logo = layout::logo();
            let x = (w - 1 - logo.width) as u32 * PITCH;
            let y = (h - logo.height).saturating_sub(4).max(1) as u32 * PITCH;
            scene.dots(x as f32, y as f32, PITCH as f32, logo, RED, None);
        }
        self.painter.draw(scene, image)
    }

    fn luminance(&self) -> f32 {
        if self.lit {
            50.0 + 25950.0 * self.ambient.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}
