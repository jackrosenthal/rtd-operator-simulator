//! Renders buses to PNG files, without a window.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;
use glam::{DVec3, Quat, Vec3};
use rtd_core::vehicle::{Blinker, Controls, VehicleSpec, VehicleState};
use rtd_render::*;
use rtd_vehicles::bus::{self, Detail};
use rtd_vehicles::{Animator, Identity, Level, Placed, Scheme, Signals, Uploaded, VehicleModel};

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
    /// After dark, with the lamps on.
    #[arg(long)]
    night: bool,
    /// Opens the doors, and lowers the ramp or lift.
    #[arg(long)]
    open: bool,
    /// Prints triangle counts, and renders no images.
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
}

fn views(m: &VehicleModel) -> Vec<(&'static str, Camera)> {
    let l = f64::from(m.length);
    let look = |p: [f64; 3], t: [f64; 3], fov: f32| Camera {
        fov_y: fov.to_radians(),
        ..Camera::look_at(p.into(), t.into())
    };
    let e = m.eye.as_dvec3();
    vec![
        (
            "front",
            look([7.5, -7.5, 2.4], [-l * 0.36, 0.0, 1.45], 38.0),
        ),
        (
            "rear",
            look([-l - 7.0, 7.5, 2.8], [-l * 0.62, 0.0, 1.45], 38.0),
        ),
        (
            "curb",
            look([-l * 0.5, -40.0, 1.5], [-l * 0.5, 0.0, 1.5], 12.0),
        ),
        (
            "street",
            look([-l * 0.5, 40.0, 1.5], [-l * 0.5, 0.0, 1.5], 12.0),
        ),
        (
            "driver",
            look(e.into(), [e.x + 1.0, e.y - 0.05, e.z - 0.14], 62.0),
        ),
        (
            "dash",
            look(e.into(), [e.x + 0.72, e.y - 0.06, e.z - 0.52], 52.0),
        ),
        (
            "inside",
            look([-1.35, -0.25, 1.95], [-l * 0.6, 0.0, 1.35], 66.0),
        ),
    ]
}

/// Ground, and a wall behind the bus with lines 1 m apart.
fn studio(scene: &mut Scene, up: &Uploader, l: f32) {
    let mut m = MeshData::new();
    m.quad(
        Surface::Asphalt.into(),
        [(-60., -60.), (60., -60.), (60., 60.), (-60., 60.)].map(|(x, y)| Vec3::new(x, y, 0.0)),
    );
    let line = up.add_material(&Material::plain([0.25; 3], 0.8));
    for side in [-1.0f32, 1.0] {
        let y = side * 6.0;
        for i in 0..=l.ceil() as i32 {
            let x = -i as f32;
            m.cuboid(
                line,
                Vec3::new(x - 0.01, y - 0.01, 0.0),
                Vec3::new(x + 0.01, y + 0.01, 0.12),
            );
        }
    }
    scene.add(Instance::new(
        up.upload_mesh(&m),
        Transform::at(DVec3::ZERO),
    ));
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
                println!(
                    "{} {detail:?}: {:?}",
                    s.id,
                    Level::ALL.map(|l| m.triangles(l))
                );
            }
        }
        return Ok(());
    }
    let mut renderer = Renderer::new(Gpu::headless()?, Settings::new(Quality::High));
    let up = renderer.uploader().clone();
    let capture = Capture::new(renderer.gpu(), args.width, args.height);
    for spec in &specs {
        let model = bus::build(spec, Detail::Player);
        let mut scene = Scene::new();
        scene.environment.unix_time = utc(2025, 6, 21, if args.night { 4.6 } else { 16.5 });
        studio(&mut scene, &up, spec.length);
        let who = Identity {
            number: args.number.unwrap_or(Identity::first(spec).number),
            garage: args.garage.clone(),
        };
        let mut uploaded = Uploaded::new(&model, &up);
        if let Some(scheme) = Scheme::of(&spec.id, &who) {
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
            headlights: args.night,
            interior_lights: args.night,
            blinker: if args.open {
                Blinker::Hazard
            } else {
                Blinker::Off
            },
            doors_open: vec![args.open; spec.doors.len()],
            ..Default::default()
        };
        let pose =
            Animator::new(&model).update(&model, &state, &controls, &Signals::default(), 0.0);
        placed.update(&mut scene, home, &pose);
        for (name, camera) in views(&model) {
            if !args.views.is_empty() && !args.views.iter().any(|v| v == name) {
                continue;
            }
            scene.views = if name == "driver" {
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
            let night = if args.night { "-night" } else { "" };
            let path = args.out.join(format!("{}-{name}{night}.png", spec.id));
            capture.save_png(renderer.gpu(), &path)?;
            println!("{}", path.display());
        }
    }
    Ok(())
}
