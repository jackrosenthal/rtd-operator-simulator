//! Pictures on a vehicle's signs and screens.

use rtd_cabui::signs::{Sign, SignKind};
use rtd_cabui::{Device, DeviceInput, Image};
use rtd_core::vehicle::VehicleClass;
use rtd_render::{Scene, Uploader};
use rtd_vehicles::Placed;

use crate::devices::{Devices, Screen};

/// Signs on the outside of a bus which somebody else drives.
pub struct Signs {
    signs: Vec<(&'static str, Sign, Image)>,
    input: DeviceInput,
    waited: f32,
}

const PERIOD: f32 = 0.2;

/// Seconds since the last frame, and daylight from 0 to 1.
pub struct Lapse {
    pub dt: f32,
    pub ambient: f32,
}

impl Signs {
    pub fn new(class: VehicleClass) -> Self {
        let sign = |name, kind| {
            let s = Sign::new(kind);
            let image = s.image();
            (name, s, image)
        };
        let signs = match class {
            VehicleClass::LightRail => vec![
                sign("sign.front", SignKind::TrainFront),
                sign("sign.side", SignKind::TrainSide),
            ],
            VehicleClass::CommuterRail => vec![
                sign("sign.front", SignKind::CommuterFront),
                sign("sign.side", SignKind::CommuterSide),
            ],
            _ => vec![
                sign("sign.front", SignKind::Front),
                sign("sign.side", SignKind::Side),
                sign("sign.rear", SignKind::Rear),
            ],
        };
        Self {
            signs,
            input: DeviceInput {
                ignition: true,
                ..DeviceInput::default()
            },
            waited: PERIOD,
        }
    }

    pub fn update(
        &mut self,
        scene: &mut Scene,
        trip: Option<(&str, &str)>,
        placed: &Placed,
        up: &Uploader,
        Lapse { dt, ambient }: Lapse,
    ) {
        self.waited += dt;
        if self.waited < PERIOD {
            return;
        }
        let dt = std::mem::take(&mut self.waited);
        self.input.ambient_light = ambient;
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
            let drawn = sign.draw(image);
            for (n, &texture) in &placed.displays {
                let same = n.strip_prefix(*name);
                if same.is_some_and(|rest| rest.is_empty() || rest.starts_with('.')) {
                    placed.set_luminance(scene, n, sign.luminance());
                    if drawn {
                        placed.show(up, texture, convert(image));
                    }
                }
            }
        }
    }
}

/// What the screens of the player's vehicle showed last.
#[derive(Default)]
pub struct Shown(Vec<(String, u64)>);

impl Shown {
    pub fn update(&mut self, scene: &mut Scene, devices: &Devices, placed: &Placed, up: &Uploader) {
        for (name, &texture) in &placed.displays {
            let Some(screen) = Screen::named(name) else {
                continue;
            };
            let Some(p) = devices.picture(screen) else {
                continue;
            };
            placed.set_luminance(scene, name, p.luminance);
            let last = self.0.iter_mut().find(|(s, _)| s == name);
            match last {
                Some((_, v)) if *v == p.version => continue,
                Some((_, v)) => *v = p.version,
                None => self.0.push((name.clone(), p.version)),
            }
            placed.show(up, texture, convert(p.image));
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
