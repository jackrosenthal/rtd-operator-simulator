//! What the examples share: cameras, weather, and pictures on the displays.

use rtd_cabui::light_rail::{
    AnnouncementPanel, ConsoleButton, ConsoleButtons, ConsoleDisplay, TrainCodePanel,
};
use rtd_cabui::rail::{CabSignal, Car, ControlDisplay, RailInput, TrainDisplay};
use rtd_cabui::signs::{Odk, Sign, SignKind};
use rtd_cabui::{
    Block, Cluster, Device, DeviceInput, Farebox, Operator, Progress, SignInput, StopPlan,
    Terminal, TripPlan, Validator,
};
use rtd_core::time::ServiceTime;
use rtd_core::vehicle::{VehicleClass, VehicleSpec};
use rtd_render::*;
use rtd_vehicles::Placed;

pub fn look(p: [f64; 3], t: [f64; 3], fov: f32) -> Camera {
    Camera {
        fov_y: fov.to_radians(),
        ..Camera::look_at(p.into(), t.into())
    }
}

/// A summer day in the sun by default.
#[derive(clap::Args)]
pub struct Sky {
    /// After dark, with the lamps on.
    #[arg(long)]
    pub night: bool,
    /// A thaw after salting.
    #[arg(long)]
    pub winter: bool,
    /// Hour of the day in UTC, in place of the usual hour.
    #[arg(long)]
    pub hour: Option<f64>,
    #[arg(long)]
    pub overcast: bool,
    /// Without street lamps.
    #[arg(long)]
    pub unlit: bool,
    /// High beams.
    #[arg(long)]
    pub high: bool,
}

impl Sky {
    pub fn environment(&self) -> Environment {
        let mut e = environment(self.night, self.winter);
        if let Some(hour) = self.hour {
            e.unix_time = (e.unix_time / 86_400.0).floor() * 86_400.0 + hour * 3600.0;
        }
        if self.overcast {
            e.weather = Weather {
                wetness: e.weather.wetness,
                snow_cover: e.weather.snow_cover,
                ..Weather::overcast()
            };
        }
        e
    }
}

pub fn environment(night: bool, winter: bool) -> Environment {
    let (month, day) = if winter { (1, 15) } else { (6, 21) };
    let hour = match (night, winter) {
        (true, _) => 4.6,
        (false, true) => 18.0,
        (false, false) => 16.5,
    };
    Environment {
        unix_time: utc(2025, month, day, hour),
        weather: Weather {
            wetness: if winter { 0.35 } else { 0.0 },
            snow_cover: if winter { 0.1 } else { 0.0 },
            ..Weather::clear()
        },
        ..Default::default()
    }
}

/// What the displays of a vehicle in service know.
pub fn input(spec: &VehicleSpec, trip: (&str, &str), cars: &[u32], night: bool) -> DeviceInput {
    let (route, headsign) = trip;
    let rail = matches!(
        spec.class,
        VehicleClass::CommuterRail | VehicleClass::LightRail
    );
    let stop = |name: &str, minute: i32, timepoint| StopPlan {
        name: name.into(),
        arrival: ServiceTime::hms(10, minute, 0),
        departure: ServiceTime::hms(10, minute, 0),
        timepoint,
        transfers: Vec::new(),
    };
    let trips = vec![TripPlan {
        route: route.into(),
        headsign: headsign.into(),
        stops: vec![
            stop("Broadway & Table Mesa Dr", 25, true),
            stop("Broadway & Baseline Rd", 31, false),
            stop("Broadway & Euclid Ave", 34, false),
            stop("Broadway & University Ave", 37, true),
            stop("Broadway & Alpine Ave", 44, true),
        ],
    }];
    let run = if rail { "17" } else { "101" };
    DeviceInput {
        time: 10.0 * 3600.0 + 32.0 * 60.0,
        ambient_light: if night { 0.0 } else { 1.0 },
        vehicle: cars[0].to_string(),
        operators: vec![Operator {
            employee: "13186".into(),
            name: "Operator 13186".into(),
        }],
        blocks: vec![Block {
            route: route.into(),
            radio_route: 1,
            number: 1,
            trips,
        }],
        assigned_block: Some(0),
        progress: Some(Progress {
            block: 0,
            trip: 0,
            next_stop: Some(2),
            distance: 260.0,
            deviation: Some(45.0),
            off_route: false,
            maneuver: None,
        }),
        sign: SignInput {
            trip: Some((route.into(), headsign.into())),
            run: Some(run.into()),
            ..Default::default()
        },
        rail: rail.then(|| RailInput {
            line: route.into(),
            train: run.into(),
            cars: cars
                .iter()
                .map(|n| Car {
                    number: n.to_string(),
                    doors_left: false,
                    doors_right: false,
                    fault: false,
                })
                .collect(),
            lamps: vec![
                ConsoleButton::TrainStop,
                ConsoleButton::PantographUp,
                ConsoleButton::PassengerLightsOn,
            ],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn device(name: &str, class: VehicleClass, input: &DeviceInput) -> Box<dyn Device> {
    let commuter = class == VehicleClass::CommuterRail;
    let rail = commuter || class == VehicleClass::LightRail;
    let kind = match name {
        "terminal" => {
            let mut t = Terminal::booted();
            t.sign_on(input.operators[0].clone(), 0, 0);
            return Box::new(t);
        }
        "validator" => return Box::new(Validator::booted()),
        "farebox" => return Box::<Farebox>::default(),
        "cluster" => return Box::<Cluster>::default(),
        "sign.controller" => return Box::<Odk>::default(),
        "console.buttons" => return Box::<ConsoleButtons>::default(),
        "console.display" => return Box::new(ConsoleDisplay::booted()),
        "train_code" => return Box::new(TrainCodePanel::new(74, 20)),
        "announcement" => return Box::<AnnouncementPanel>::default(),
        "cab_signal" => return Box::<CabSignal>::default(),
        "train_display" => return Box::<TrainDisplay>::default(),
        "control_display" => return Box::<ControlDisplay>::default(),
        "sign.inside" | "sign.inside.b" => SignKind::TrainInterior,
        "sign.interior" => SignKind::Interior,
        "sign.block" | "sign.train" | "sign.train.b" => SignKind::Dash,
        n if n.starts_with("sign.front") => match (commuter, rail) {
            (true, _) => SignKind::CommuterFront,
            (_, true) => SignKind::TrainFront,
            _ => SignKind::Front,
        },
        "sign.rear" => SignKind::Rear,
        _ => match (commuter, rail) {
            (true, _) => SignKind::CommuterSide,
            (_, true) => SignKind::TrainSide,
            _ => SignKind::Side,
        },
    };
    Box::new(Sign::new(kind))
}

/// Fills the displays with `rtd-cabui`'s images.
pub fn show(
    placed: &Placed,
    scene: &mut Scene,
    up: &Uploader,
    class: VehicleClass,
    input: &DeviceInput,
) {
    for (name, &image) in &placed.displays {
        let mut device = device(name, class, input);
        for _ in 0..3 {
            device.update(input, 0.5);
        }
        placed.set_luminance(scene, name, device.luminance());
        let mut out = device.image();
        device.draw(&mut out);
        placed.show(
            up,
            image,
            Image {
                width: out.width(),
                height: out.height(),
                rgba: out.data().to_vec(),
            },
        );
    }
}

/// A street along x, with traffic lanes, sidewalks, and buildings.
#[allow(dead_code)]
pub fn street(scene: &mut Scene, up: &Uploader, lamps: bool) {
    use glam::{DVec3, Vec3};
    let mut m = MeshData::new();
    let mut slab = |mat: MaterialId, x: [f32; 2], y: [f32; 2], z: f32| {
        m.quad(
            mat,
            [(x[0], y[0]), (x[1], y[0]), (x[1], y[1]), (x[0], y[1])]
                .map(|(x, y)| Vec3::new(x, y, z)),
        );
    };
    let far = [-160.0, 220.0];
    slab(Surface::Asphalt.into(), far, [-2.6, 12.0], 0.0);
    slab(Surface::Sidewalk.into(), far, [-9.0, -2.75], 0.15);
    slab(Surface::Sidewalk.into(), far, [12.15, 18.0], 0.15);
    slab(Surface::GrassDry.into(), far, [-90.0, -9.0], 0.1);
    slab(Surface::GrassDry.into(), far, [18.0, 90.0], 0.1);
    let paint = up.add_material(&Material::plain([0.6; 3], 0.7));
    let yellow = up.add_material(&Material::plain([0.55, 0.36, 0.03], 0.7));
    for i in -13..18 {
        let x = i as f32 * 12.0;
        slab(paint, [x, x + 3.0], [1.85, 1.97], 0.006);
        slab(paint, [x, x + 3.0], [8.4, 8.52], 0.006);
    }
    slab(yellow, far, [5.1, 5.2], 0.006);
    slab(yellow, far, [5.35, 5.45], 0.006);
    let curb: MaterialId = Surface::ConcreteWall.into();
    m.cuboid(
        curb,
        Vec3::new(far[0], -2.75, 0.0),
        Vec3::new(far[1], -2.6, 0.155),
    );
    m.cuboid(
        curb,
        Vec3::new(far[0], 12.0, 0.0),
        Vec3::new(far[1], 12.15, 0.155),
    );
    scene.add(Instance::new(
        up.upload_mesh(&m),
        Transform::at(DVec3::ZERO),
    ));
    let walls = [Surface::BrickRed, Surface::Stucco, Surface::BrickTan].map(|s| {
        up.add_material(&Material {
            shading: Shading::Facade {
                bay: 3.0,
                story: 3.6,
                window: [1.6, 1.9],
                lit: 0.4,
            },
            ..Material::surface(s)
        })
    });
    for i in 0..22 {
        let (side, k) = (if i % 2 == 0 { 1.0 } else { -1.0 }, i / 2);
        let h = 7.2 + 3.6 * ((i * 7) % 4) as f32;
        let mut b = MeshData::new();
        let x = k as f32 * 34.0 - 150.0;
        let y: f32 = if side > 0.0 { 19.0 } else { -10.0 };
        let y2 = y + side * 14.0;
        let wall = |b: &mut MeshData, p: [f32; 2], q: [f32; 2]| {
            let len = (q[0] - p[0]).hypot(q[1] - p[1]);
            let n = Vec3::new(q[1] - p[1], p[0] - q[0], 0.0).normalize();
            let c = [(p, 0.0, 0.0), (q, 0.0, len), (q, h, len), (p, h, 0.0)];
            let v = c.map(|(p, z, u)| {
                b.vertex(Vec3::new(p[0], p[1], z + 0.1), n, glam::Vec2::new(u, z))
            });
            b.triangles(walls[i % 3], &[v[0], v[1], v[2], v[0], v[2], v[3]]);
        };
        let (a, c) = (x, x + 26.0);
        let (lo, hi) = (y.min(y2), y.max(y2));
        wall(&mut b, [a, lo], [c, lo]);
        wall(&mut b, [c, lo], [c, hi]);
        wall(&mut b, [c, hi], [a, hi]);
        wall(&mut b, [a, hi], [a, lo]);
        scene.add(Instance::new(
            up.upload_mesh(&b),
            Transform::at(DVec3::ZERO),
        ));
    }
    if lamps {
        for i in -4..7 {
            for y in [-3.4f64, 12.8] {
                scene.add_light(Light::street_light(DVec3::new(
                    f64::from(i) * 34.0 + 14.0,
                    y,
                    8.5,
                )));
            }
        }
    }
}
