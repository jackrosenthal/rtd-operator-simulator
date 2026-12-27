//! Renders one tree of each species in a row, without a window.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Parser;
use glam::{DVec3, Quat, Vec2, Vec3};
use rtd_core::pack::DataArgs;
use rtd_procgen::kit::{Builder, Frame, Skin, rgb};
use rtd_procgen::trees::{SHAPES, Species, Trees};
use rtd_render::*;

#[derive(Parser)]
struct Args {
    #[command(flatten)]
    data: DataArgs,
    #[command(flatten)]
    gpu: GpuArgs,
    #[arg(long, default_value = "trees.png")]
    out: PathBuf,
    /// Day of the year, 1 to 366.
    #[arg(long, default_value_t = 355)]
    day: u32,
    /// Hours after midnight, local time.
    #[arg(long, default_value_t = 12.0)]
    hour: f64,
    /// Meters from the camera to the trees.
    #[arg(long, default_value_t = 26.0)]
    distance: f64,
    /// Compass heading of the camera; 180 faces the sun at noon.
    #[arg(long, default_value_t = 20.0)]
    heading: f64,
    /// Places in the list of species, e.g., 0,1,2.
    #[arg(long, value_delimiter = ',', default_value = "0,1,2,3")]
    species: Vec<usize>,
    #[arg(long, default_value_t = 10.0)]
    spacing: f64,
    /// Meters from the ground to the camera, which looks at the first row from
    /// 10 m up.
    #[arg(long, default_value_t = 2.4)]
    eye: f64,
    #[arg(long, default_value_t = 16)]
    frames: u32,
    #[arg(long, default_value_t = 1200)]
    width: u32,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let mut renderer = Renderer::new(
        Gpu::headless(&args.gpu)?,
        Settings::new(Quality::Medium),
        &args.data.dir,
    );
    let up = renderer.uploader().clone();
    let trees = Trees::new(&up, args.day);
    let mut scene = Scene::new();
    // Seconds from 1970 to 2026, and seven hours from Denver to UTC.
    let day = 1_767_225_600.0 + f64::from(args.day - 1) * 86400.0;
    scene.environment.unix_time = day + (args.hour + 7.0) * 3600.0;

    let mut ground = Builder::new();
    let grass = Skin::new(Surface::Grass.into(), rgb(0xffffff));
    let flat = Frame {
        o: Vec3::ZERO,
        r: Vec3::X,
        up: Vec3::Y,
        n: Vec3::Z,
    };
    ground.rect(grass, &flat, -400.0, 400.0, -400.0, 400.0, 0.0);
    let ground = up.upload_mesh(&ground.finish());
    scene.add(Instance::new(ground, Transform::at(DVec3::ZERO)));

    let a = args.heading.to_radians();
    let ahead = DVec3::new(a.sin(), a.cos(), 0.0);
    let right = DVec3::new(a.cos(), -a.sin(), 0.0);
    let last = args.species.len() as f64 - 1.0;
    for (i, &s) in args.species.iter().enumerate() {
        let s = *Species::ALL.get(s).context("no such species")?;
        // A second row, farther off, shows the coarser levels.
        for (row, far) in [0.0, 45.0, 130.0].into_iter().enumerate() {
            let (mesh, _) = trees.mesh(s, (i + row) % SHAPES);
            let side = (i as f64 - last / 2.0 + 0.4 * row as f64) * args.spacing;
            let at = ahead * (args.distance + far) + right * side;
            let turn = Quat::from_rotation_z(i as f32 + row as f32);
            scene.add(Instance::new(mesh, Transform::new(at, turn)));
        }
    }
    let eye = DVec3::Z * args.eye;
    let down = if args.eye > 10.0 {
        -args.eye / args.distance
    } else {
        0.12
    };
    let camera = Camera {
        fov_y: 0.96,
        ..Camera::look_at(eye, eye + ahead + DVec3::Z * down)
    };
    let size = Vec2::new(args.width as f32, args.width as f32 * 0.5).as_uvec2();
    let capture = Capture::new(renderer.gpu(), size.x, size.y);
    renderer.flush_uploads();
    scene.cut();
    for i in 0..args.frames {
        let dt = if i < 3 { 2.0 } else { 1.0 / 60.0 };
        renderer.render(&mut scene, &camera, dt, capture.target(), |_| {});
    }
    capture.save_png(renderer.gpu(), &args.out)?;
    println!("{:?}", renderer.stats());
    Ok(())
}
