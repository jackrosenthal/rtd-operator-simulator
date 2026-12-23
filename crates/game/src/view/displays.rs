//! Pictures on a vehicle's signs and screens.

use rtd_cabui::signs::{Sign, SignKind};
use rtd_cabui::{Device, DeviceInput, Image};
use rtd_render::Uploader;
use rtd_vehicles::Placed;

use crate::devices::{Devices, Screen};

/// Signs on the outside of a bus which somebody else drives.
pub struct Signs {
    signs: Vec<(&'static str, Sign, Image)>,
    input: DeviceInput,
    waited: f32,
}

const PERIOD: f32 = 0.2;

impl Signs {
    pub fn new() -> Self {
        let sign = |name, kind| {
            let s = Sign::new(kind);
            let image = s.image();
            (name, s, image)
        };
        Self {
            signs: vec![
                sign("sign.front", SignKind::Front),
                sign("sign.side", SignKind::Side),
                sign("sign.rear", SignKind::Rear),
            ],
            input: DeviceInput {
                ignition: true,
                ..DeviceInput::default()
            },
            waited: PERIOD,
        }
    }

    pub fn update(&mut self, trip: Option<(&str, &str)>, placed: &Placed, up: &Uploader, dt: f32) {
        self.waited += dt;
        if self.waited < PERIOD {
            return;
        }
        let dt = std::mem::take(&mut self.waited);
        let shown = &mut self.input.sign.trip;
        let same = match (&*shown, trip) {
            (Some((r, h)), Some((route, headsign))) => r == route && h == headsign,
            (None, None) => true,
            _ => false,
        };
        if !same {
            *shown = trip.map(|(r, h)| (r.to_owned(), h.to_owned()));
        }
        for (name, sign, image) in &mut self.signs {
            sign.update(&self.input, dt);
            if sign.draw(image)
                && let Some(&texture) = placed.displays.get(*name)
            {
                up.update_image(texture, convert(image));
            }
        }
    }
}

/// What the screens of the player's vehicle showed last.
#[derive(Default)]
pub struct Shown(Vec<(Screen, u64)>);

impl Shown {
    pub fn update(&mut self, devices: &Devices, placed: &Placed, up: &Uploader) {
        for (name, &texture) in &placed.displays {
            let Some(screen) = Screen::named(name) else {
                continue;
            };
            let Some(p) = devices.picture(screen) else {
                continue;
            };
            let last = self.0.iter_mut().find(|(s, _)| *s == screen);
            match last {
                Some((_, v)) if *v == p.version => continue,
                Some((_, v)) => *v = p.version,
                None => self.0.push((screen, p.version)),
            }
            up.update_image(texture, convert(p.image));
        }
    }
}

fn convert(image: &Image) -> rtd_render::Image {
    rtd_render::Image {
        width: image.width(),
        height: image.height(),
        rgba: image.data().to_vec(),
    }
}
