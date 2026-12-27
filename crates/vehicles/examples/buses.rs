//! Renders buses to PNG files, without a window.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;
use glam::{DVec3, Quat};
use rtd_core::pack::DataArgs;
use rtd_core::vehicle::{Blinker, Controls, VehicleSpec, VehicleState};
use rtd_render::*;
use rtd_vehicles::bus::{self, Detail};
use rtd_vehicles::{Animator, Identity, Level, Placed, Scheme, Signals, Uploaded, VehicleModel};

mod studio;
use studio::look;

#[derive(Parser)]
struct Args {
    /// Names of files in `assets/vehicles`.
    #[arg(required = true)]
    vehicles: Vec<String>,
    #[arg(long, default_value = ".")]
    out: PathBuf,
    /// Subset of the views; all by default.
    #[arg(long, value_delimiter = ',')]
    views: Vec<String>,
    #[command(flatten)]
    sky: studio::Sky,
    /// Route and headsign on the signs.
    #[arg(long, num_args = 2, default_values = ["SKIP", "Table Mesa"])]
    trip: Vec<String>,
    /// Id of a livery, retired or not, in place of the fleet number's.
    #[arg(long)]
    livery: Option<String>,
    /// Camera position and target as `x,y,z,x,y,z,fov`, in place of the views.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    camera: Vec<f64>,
    /// Added to the names of the images.
    #[arg(long, default_value = "")]
    tag: String,
    /// Opens the doors, and lowers the ramp or lift.
    #[arg(long)]
    open: bool,
    /// Sets a control of the cab, e.g., `barrier=0.5`.
    #[arg(long = "switch")]
    switches: Vec<String>,
    /// Prints triangle and draw counts, and renders no images.
    #[arg(long)]
    count: bool,
    /// Fleet number, which selects the livery.
    #[arg(long)]
    number: Option<u32>,
    /// Garage letter of a contractor's bus.
    #[arg(long, default_value = "")]
    garage: String,
    #[arg(long, default_value_t = 960)]
    width: u32,
    #[arg(long, default_value_t = 540)]
    height: u32,
    #[command(flatten)]
    data: DataArgs,
    #[command(flatten)]
    gpu: GpuArgs,
}

fn views(id: &str, m: &VehicleModel) -> Vec<(&'static str, Camera)> {
    let l = f64::from(m.length);
    let e = m.eye.as_dvec3();
    let seat = |to: [f64; 3], fov| look(e.into(), [e.x + to[0], e.y + to[1], e.z + to[2]], fov);
    // Behind the operator.
    let inside = match id.split('-').next() {
        Some("mci") => (-2.7, -0.1, e.z + 0.45),
        Some("byd") => (-3.3, 0.0, 1.95),
        Some("ford") => (-2.7, 0.0, 2.2),
        _ => (-1.35, -0.25, 1.95),
    };
    // Between the buildings, with the whole bus in view.
    let side = |y: f64| {
        let wide = (l * 0.5 + 0.4) / (y.abs() - 1.3);
        let fov = 2.0 * (wide * 9.0 / 16.0).atan().to_degrees();
        look([-l * 0.5, y, 1.7], [-l * 0.5, 0.0, 1.6], fov as f32)
    };
    vec![
        (
            "front",
            look([6.6, -5.6, 1.9], [-l * 0.33, 0.0, 1.45], 40.0),
        ),
        (
            "rear",
            look([-l - 5.6, -5.4, 2.5], [-l + 2.6, 0.0, 1.45], 40.0),
        ),
        ("curb", side(-9.7)),
        ("street", side(18.5)),
        ("driver", seat([1.0, -0.05, -0.14], 62.0)),
        ("dash", seat([0.72, -0.06, -0.52], 52.0)),
        ("left", seat([0.8, 0.75, -0.12], 62.0)),
        ("right", seat([0.8, -0.85, -0.16], 62.0)),
        (
            "inside",
            look(
                [inside.0, inside.1, inside.2],
                [-l * 0.6, 0.0, inside.2 - 0.6],
                66.0,
            ),
        ),
    ]
}

fn main() -> Result<()> {
    let args = Args::parse();
    let specs = args
        .vehicles
        .iter()
        .map(|id| -> Result<VehicleSpec> {
            rtd_core::assets::load(&format!("vehicles/{id}.toml"))
                .with_context(|| format!("no vehicle {id}"))
        })
        .collect::<Result<Vec<_>>>()?;
    if args.count {
        for s in &specs {
            for detail in [Detail::Player, Detail::Traffic] {
                let m = bus::build(s, detail);
                let draws = |l: Level| -> usize {
                    m.nodes
                        .iter()
                        .flat_map(|n| &n.meshes)
                        .filter(|(k, _)| *k == l)
                        .map(|(_, m)| m.sections.len())
                        .sum()
                };
                println!(
                    "{} {detail:?}: triangles {:?}, draws {:?}",
                    s.id,
                    Level::ALL.map(|l| m.triangles(l)),
                    Level::ALL.map(draws)
                );
            }
        }
        return Ok(());
    }
    let mut settings = Settings::new(Quality::High);
    if !args.camera.is_empty() {
        // Wide lenses from inside would otherwise drop the finest level.
        settings.lod_bias = 0.5;
    }
    let mut renderer = Renderer::new(Gpu::headless(&args.gpu)?, settings, &args.data.dir);
    let up = renderer.uploader().clone();
    let capture = Capture::new(renderer.gpu(), args.width, args.height);
    for spec in &specs {
        let model = bus::build(spec, Detail::Player);
        let mut scene = Scene::new();
        scene.environment = args.sky.environment();
        studio::street(&mut scene, &up, args.sky.night && !args.sky.unlit);
        let who = Identity {
            number: args.number.unwrap_or(Identity::first(spec).number),
            garage: args.garage.clone(),
        };
        let mut uploaded = Uploaded::new(&model, &up);
        let scheme = match &args.livery {
            Some(id) => Some(
                Scheme::named(&spec.id, id, &who)
                    .with_context(|| format!("no livery {id} for {}", spec.id))?,
            ),
            None => Scheme::of(&spec.id, &who),
        };
        if let Some(scheme) = scheme {
            uploaded = uploaded.dress(&model, &up, scheme, 4096);
        }
        let home = Transform::new(DVec3::ZERO, Quat::IDENTITY);
        let placed = Placed::new(&model, &uploaded, &up, &mut scene, home, 0, &who);
        let open = if args.open { 1.0 } else { 0.0 };
        let state = VehicleState {
            doors: vec![open; spec.doors.len()],
            luggage_doors: vec![open; spec.luggage_doors.len()],
            ramp: open,
            wheel_rotation: vec![0.0; spec.axles.len()],
            suspension: vec![0.0; spec.axles.len()],
            air_pressure: [118.0, 108.0],
            engine_rpm: 700.0,
            ..Default::default()
        };
        let controls = Controls {
            parking_brake: true,
            headlights: args.sky.night,
            high_beams: args.sky.high,
            interior_lights: args.sky.night || spec.lit_by_day(),
            blinker: if args.open {
                Blinker::Hazard
            } else {
                Blinker::Off
            },
            doors_open: vec![args.open; spec.doors.len()],
            ..Default::default()
        };
        let mut signals = Signals::default();
        for s in &args.switches {
            let (name, at) = s.split_once('=').context("a switch needs a position")?;
            signals.switches.insert(name.into(), at.parse()?);
        }
        let pose = Animator::new(&model).update(&model, &state, &controls, &signals, 0.0);
        placed.update(&mut scene, home, &pose);
        let trip = (args.trip[0].as_str(), args.trip[1].as_str());
        let input = studio::input(spec, trip, &[who.number], args.sky.night);
        studio::show(&placed, &mut scene, &up, spec.class, &input);
        let list = match args.camera[..] {
            [x, y, z, tx, ty, tz, fov] => {
                vec![("camera", look([x, y, z], [tx, ty, tz], fov as f32))]
            }
            _ => views(&spec.id, &model),
        };
        for (name, camera) in list {
            if args.camera.is_empty()
                && !args.views.is_empty()
                && !args.views.iter().any(|v| v == name)
            {
                continue;
            }
            scene.views = if camera.position.distance(model.eye.as_dvec3()) < 1.0 {
                placed.views(&model, &scene, camera.position)
            } else {
                Vec::new()
            };
            scene.cut();
            renderer.flush_uploads();
            // Exposure and temporal filters settle over a few frames.
            for _ in 0..8 {
                renderer.render(&mut scene, &camera, 1.0 / 60.0, capture.target(), |_| {});
            }
            let night = if args.sky.night { "-night" } else { "" };
            let path = args
                .out
                .join(format!("{}-{name}{night}{}.png", spec.id, args.tag));
            capture.save_png(renderer.gpu(), &path)?;
            println!("{}", path.display());
        }
    }
    Ok(())
}
