//! Renders trains to PNG files, without a window.

use std::f32::consts::PI;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;
use glam::{DVec3, Quat, Vec3};
use rtd_cabui::light_rail::{
    AnnouncementPanel, ConsoleButton, ConsoleButtons, ConsoleDisplay, TrainCodePanel,
};
use rtd_cabui::rail::{CabSignal, Car, ControlDisplay, RailInput, TrainDisplay};
use rtd_cabui::signs::{Sign, SignKind};
use rtd_cabui::{Device, DeviceInput, SignInput};
use rtd_core::vehicle::{Controls, VehicleClass, VehicleSpec, VehicleState};
use rtd_render::*;
use rtd_vehicles::bus::Detail;
use rtd_vehicles::rail;
use rtd_vehicles::{Animator, Identity, Level, Placed, Scheme, Signals, Uploaded, VehicleModel};

#[derive(Parser)]
struct Args {
    /// Name of a file in `assets/vehicles`.
    vehicle: String,
    /// Car number, which selects the order.
    #[arg(long, default_value_t = 269)]
    number: u32,
    #[arg(long, default_value = ".")]
    out: PathBuf,
    /// Subset of the views; all by default.
    #[arg(long, value_delimiter = ',')]
    views: Vec<String>,
    /// After dark, with the lamps on.
    #[arg(long)]
    night: bool,
    #[arg(long)]
    open: bool,
    /// Angle of the joint, in degrees, and of the leading truck.
    #[arg(long, default_value_t = 0.0, allow_hyphen_values = true)]
    bend: f32,
    /// Height of the contact wire in meters.
    #[arg(long, default_value_t = 5.6)]
    wire: f32,
    /// Coupled cars.
    #[arg(long, default_value_t = 1)]
    cars: usize,
    /// Prints triangle and draw counts, and renders no images.
    #[arg(long)]
    count: bool,
    /// Camera position and target as `x,y,z,x,y,z,fov`, in place of the views.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    camera: Vec<f64>,
    #[arg(long, default_value_t = 960)]
    width: u32,
    #[arg(long, default_value_t = 540)]
    height: u32,
}

fn look(p: [f64; 3], t: [f64; 3], fov: f32) -> Camera {
    Camera {
        fov_y: fov.to_radians(),
        ..Camera::look_at(p.into(), t.into())
    }
}

fn views(m: &VehicleModel) -> Vec<(&'static str, Camera)> {
    let l = f64::from(m.length);
    let e = m.eye.as_dvec3();
    vec![
        ("front", look([8.5, 0.0, 1.9], [0.0, 0.0, 1.9], 26.0)),
        ("quarter", look([5.5, 4.6, 1.75], [-3.2, 0.0, 1.75], 42.0)),
        ("curb", look([4.5, -6.5, 1.75], [-5.5, 0.0, 1.7], 46.0)),
        (
            "side",
            look([-l * 0.5, l * 2.45, 2.6], [-l * 0.5, 0.0, 2.6], 13.4),
        ),
        (
            "rear",
            look([-l - 6.0, -5.0, 2.6], [-l + 3.0, 0.0, 1.7], 42.0),
        ),
        ("roof", look([3.0, 7.0, 9.5], [-l * 0.38, 0.0, 3.0], 46.0)),
        (
            "joint",
            look([-l * 0.5 + 3.0, 6.0, 1.6], [-l * 0.5, 0.0, 1.5], 46.0),
        ),
        ("truck", look([-3.2, 4.2, 0.5], [-4.9, 0.0, 0.5], 34.0)),
        ("coupler", look([1.7, 1.5, 1.35], [-0.5, 0.0, 0.65], 42.0)),
        (
            "driver",
            look(e.into(), [e.x + 1.0, e.y - 0.05, e.z - 0.20], 66.0),
        ),
        (
            "console",
            look(
                [e.x - 0.02, e.y - 0.05, e.z - 0.02],
                [e.x + 0.62, e.y - 0.06, e.z - 0.60],
                62.0,
            ),
        ),
        (
            "desk",
            look(
                [e.x - 0.05, e.y, e.z],
                [e.x + 0.35, e.y + 0.45, e.z - 0.50],
                58.0,
            ),
        ),
        (
            "inside",
            look([-3.2, 0.0, 2.45], [-l * 0.6, 0.0, 1.9], 66.0),
        ),
        ("doorway", look([-9.2, 0.35, 2.4], [-9.3, -1.5, 0.9], 72.0)),
        (
            "bulkhead",
            look([-6.0, 0.15, 2.4], [-1.0, -0.05, 2.0], 62.0),
        ),
    ]
}

/// Ground with rails, and lines 1 m apart beside the track.
fn studio(scene: &mut Scene, up: &Uploader, l: f32) {
    let mut m = MeshData::new();
    m.quad(
        Surface::Asphalt.into(),
        [(-90., -60.), (60., -60.), (60., 60.), (-90., 60.)].map(|(x, y)| Vec3::new(x, y, -0.15)),
    );
    let steel = up.add_material(&Material::metal([0.45, 0.42, 0.40], 0.35));
    let tie = up.add_material(&Material::plain([0.32, 0.31, 0.29], 0.9));
    for side in [-1.0f32, 1.0] {
        let y = side * 0.752;
        m.cuboid(
            steel,
            Vec3::new(-90.0, y - 0.036, -0.13),
            Vec3::new(40.0, y + 0.036, 0.0),
        );
        for i in 0..=l.ceil() as i32 {
            let x = -i as f32;
            m.cuboid(
                tie,
                Vec3::new(x - 0.02, side * 2.6 - 0.02, -0.15),
                Vec3::new(x + 0.02, side * 2.6 + 0.02, -0.10),
            );
        }
    }
    for i in -20..90 {
        let x = -i as f32 * 0.75;
        m.cuboid(
            tie,
            Vec3::new(x - 0.11, -1.25, -0.16),
            Vec3::new(x + 0.11, 1.25, -0.12),
        );
    }
    scene.add(Instance::new(
        up.upload_mesh(&m),
        Transform::at(DVec3::ZERO),
    ));
}

/// Fills the car's displays with `rtd-cabui`'s images.
fn show(
    placed: &Placed,
    scene: &mut Scene,
    up: &Uploader,
    spec: &VehicleSpec,
    cars: &[u32],
    night: bool,
) {
    let commuter = spec.class == VehicleClass::CommuterRail;
    let (line, headsign, run) = if commuter {
        ("A", "Denver Airport", "104")
    } else {
        ("E", "Union Station", "17")
    };
    let car = |n: &u32| Car {
        number: n.to_string(),
        doors_left: false,
        doors_right: false,
        fault: false,
    };
    let input = DeviceInput {
        ignition: true,
        ambient_light: if night { 0.0 } else { 1.0 },
        vehicle: cars[0].to_string(),
        speed: 0.0,
        sign: SignInput {
            trip: Some((line.into(), headsign.into())),
            run: Some(run.into()),
            ..Default::default()
        },
        rail: Some(RailInput {
            line: line.into(),
            train: run.into(),
            cars: cars.iter().map(car).collect(),
            lamps: vec![
                ConsoleButton::TrainStop,
                ConsoleButton::PantographUp,
                ConsoleButton::PassengerLightsOn,
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    for (name, &image) in &placed.displays {
        let sign = |kind| -> Box<dyn Device> { Box::new(Sign::new(kind)) };
        let mut device: Box<dyn Device> = match name.as_str() {
            "console.buttons" => Box::new(ConsoleButtons::default()),
            "console.display" => Box::new(ConsoleDisplay::booted()),
            "train_code" => Box::new(TrainCodePanel::new(74, 20)),
            "announcement" => Box::new(AnnouncementPanel::default()),
            "cab_signal" => Box::new(CabSignal::default()),
            "train_display" => Box::new(TrainDisplay::default()),
            "control_display" => Box::new(ControlDisplay::default()),
            "sign.inside" | "sign.inside.b" => sign(SignKind::TrainInterior),
            n if n.contains("dash") || n.contains("run") => sign(SignKind::Dash),
            n if n.contains("front") && commuter => sign(SignKind::CommuterFront),
            n if n.contains("front") => sign(SignKind::TrainFront),
            _ if commuter => sign(SignKind::CommuterSide),
            _ => sign(SignKind::TrainSide),
        };
        for _ in 0..3 {
            device.update(&input, 0.5);
        }
        placed.set_luminance(scene, name, device.luminance());
        let mut out = device.image();
        device.draw(&mut out);
        let size = (out.width(), out.height());
        up.update_image(
            image,
            Image {
                width: size.0,
                height: size.1,
                rgba: out.data().to_vec(),
            },
        );
    }
}

fn main() -> Result<()> {
    let args = Args::parse();
    let spec: VehicleSpec = rtd_core::assets::load(&format!("vehicles/{}.toml", args.vehicle))
        .with_context(|| format!("no vehicle {}", args.vehicle))?;
    if args.count {
        for detail in [Detail::Player, Detail::Traffic] {
            let m = rail::build(&spec, args.number, detail);
            let draws = |l: Level| -> usize {
                m.nodes
                    .iter()
                    .flat_map(|n| &n.meshes)
                    .filter(|(k, _)| *k == l)
                    .map(|(_, m)| m.sections.len())
                    .sum()
            };
            println!(
                "{} {detail:?}: triangles {:?}, draws {:?}, nodes {}",
                spec.id,
                Level::ALL.map(|l| m.triangles(l)),
                Level::ALL.map(draws),
                m.nodes.len()
            );
            if detail == Detail::Player {
                for level in [Level::Cab, Level::Near, Level::Far] {
                    let mut top: Vec<(usize, &str)> = m
                        .nodes
                        .iter()
                        .filter_map(|n| {
                            let (_, mesh) = n.meshes.iter().find(|(l, _)| *l == level)?;
                            Some((mesh.indices.len() / 3, n.name.as_str()))
                        })
                        .collect();
                    top.sort_by(|a, b| b.cmp(a));
                    println!("  {level:?}: {:?}", &top[..top.len().min(60)]);
                }
            }
        }
        return Ok(());
    }
    let mut renderer = Renderer::new(Gpu::headless()?, Settings::new(Quality::High));
    let up = renderer.uploader().clone();
    let capture = Capture::new(renderer.gpu(), args.width, args.height);
    let model = rail::build(&spec, args.number, Detail::Player);
    let mut scene = Scene::new();
    scene.environment.unix_time = utc(2025, 6, 21, if args.night { 4.6 } else { 16.5 });
    studio(&mut scene, &up, spec.length);
    let who = Identity {
        number: args.number,
        ..Default::default()
    };
    let mut uploaded = Uploaded::new(&model, &up);
    if let Some(scheme) = Scheme::of(&spec.id, &who) {
        uploaded = uploaded.dress(&model, &up, scheme, 4096);
    }
    let open = if args.open { 1.0 } else { 0.0 };
    let bend = args.bend.to_radians();
    let controls = Controls {
        headlights: args.night,
        interior_lights: true,
        doors_open: vec![args.open; spec.doors.len()],
        ..Default::default()
    };
    let mut lead = None;
    for i in 0..args.cars {
        let state = VehicleState {
            doors: vec![open; spec.doors.len()],
            wheel_rotation: vec![0.4; spec.axles.len()],
            suspension: vec![0.0; spec.axles.len()],
            articulation: bend,
            steer_angle: bend * -0.5,
            ..Default::default()
        };
        let mut signals = Signals::default();
        signals.readings.insert("pantograph".into(), args.wire);
        rail::end_lamps(&mut signals, spec.class, i, args.cars);
        let turned = rail::turned(spec.class, i);
        let back = i + usize::from(turned);
        let home = Transform::new(
            DVec3::X * (-f64::from(spec.length) * back as f64),
            Quat::from_rotation_z(if turned { PI } else { 0.0 }),
        );
        let placed = Placed::new(&model, &uploaded, &up, &mut scene, home, 0, &who);
        let pose = Animator::new(&model).update(&model, &state, &controls, &signals, 0.0);
        placed.update(&mut scene, home, &pose);
        let numbers: Vec<u32> = (0..args.cars as u32).map(|k| args.number + k).collect();
        show(&placed, &mut scene, &up, &spec, &numbers, args.night);
        lead.get_or_insert(placed);
    }
    let lead = lead.context("no cars")?;
    let list = match args.camera[..] {
        [x, y, z, tx, ty, tz, fov] => {
            vec![("camera", look([x, y, z], [tx, ty, tz], fov as f32))]
        }
        _ => views(&model),
    };
    for (name, camera) in list {
        if args.camera.is_empty() && !args.views.is_empty() && !args.views.iter().any(|v| v == name)
        {
            continue;
        }
        scene.views = if name == "driver" {
            lead.views(&model, &scene, camera.position)
        } else {
            Vec::new()
        };
        scene.cut();
        renderer.flush_uploads();
        // Exposure and temporal filters settle over a few frames.
        for _ in 0..8 {
            renderer.render(&mut scene, &camera, 1.0 / 60.0, capture.target(), |_| {});
        }
        let night = if args.night { "-night" } else { "" };
        let path = args.out.join(format!("{}-{name}{night}.png", spec.id));
        capture.save_png(renderer.gpu(), &path)?;
        println!("{}", path.display());
    }
    Ok(())
}
