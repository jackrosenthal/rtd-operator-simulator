//! Renders the other vehicles on the road to PNG files, without a window.

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use glam::{DQuat, DVec3};
use rtd_core::pack::DataArgs;
use rtd_render::*;
use rtd_vehicles::road::{Fleet, Placed, State, VARIANTS};

#[allow(dead_code)]
mod studio;
use studio::look;

#[derive(Parser)]
struct Args {
    /// Names of variants; all by default.
    variants: Vec<String>,
    #[arg(long, default_value = ".")]
    out: PathBuf,
    /// Four views each by day and by night; `day`, `night`, or `both`.
    #[arg(long, default_value = "both")]
    light: String,
    #[arg(long)]
    winter: bool,
    /// Camera position and target as `x,y,z,x,y,z,fov`, in place of the views.
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    camera: Vec<f64>,
    /// Prints triangle counts, and renders no images.
    #[arg(long)]
    count: bool,
    /// Seed for the paint, plate, and driver.
    #[arg(long, default_value_t = 7)]
    look: u32,
    /// Lists the variants.
    #[arg(long)]
    list: bool,
    /// Seconds, for lamps that flash.
    #[arg(long, default_value_t = 0.1)]
    time: f64,
    #[arg(long, default_value_t = 640)]
    width: u32,
    #[arg(long, default_value_t = 400)]
    height: u32,
    #[command(flatten)]
    data: DataArgs,
    #[command(flatten)]
    gpu: GpuArgs,
}

fn views(l: f64, h: f64) -> Vec<Camera> {
    let r = (l * 0.5).hypot(h * 0.5).max(1.1);
    let mid = [-l * 0.5, 0.0, h * 0.45];
    let d = r * 2.7;
    let at = |x: f64, y: f64, z: f64| look([mid[0] + x * d, y * d, h * 0.45 + z * d], mid, 36.0);
    vec![
        at(0.72, 0.62, 0.2),
        at(-0.75, 0.6, 0.25),
        at(0.0, 0.95, 0.06),
        at(1.0, 0.0, 0.06),
        at(-1.0, 0.0, 0.08),
        at(0.62, -0.6, 0.5),
    ]
}

fn main() -> Result<()> {
    let args = Args::parse();
    let chosen: Vec<usize> = (0..VARIANTS.len())
        .filter(|&i| {
            args.variants.is_empty() || args.variants.iter().any(|n| n == VARIANTS[i].name)
        })
        .collect();
    if args.list {
        for v in &VARIANTS {
            println!("{}", v.name);
        }
        return Ok(());
    }
    if args.count {
        let fleet = Fleet::new(&Uploader::default());
        for i in chosen {
            let t = std::time::Instant::now();
            println!(
                "{:14} {:?} {:?}",
                VARIANTS[i].name,
                fleet.count(i),
                t.elapsed()
            );
        }
        return Ok(());
    }
    let settings = Settings {
        texture_size: 512,
        sky_resolution: 1024,
        shadow_resolution: 1024,
        ..Settings::new(Quality::High)
    };
    let mut renderer = Renderer::new(Gpu::headless(&args.gpu)?, settings, &args.data.dir);
    let up = renderer.uploader().clone();
    let fleet = Fleet::new(&up);
    let (w, h) = (args.width, args.height);
    let capture = Capture::new(renderer.gpu(), w, h);
    for i in chosen {
        let v = &VARIANTS[i];
        for night in [false, true] {
            if args.light != "both" && night != (args.light == "night") {
                continue;
            }
            let mut scene = Scene::new();
            scene.environment = studio::environment(night, args.winter);
            studio::street(&mut scene, &up, night);
            let grime = if args.winter { 1.0 } else { 0.0 };
            let mut placed = Placed::new(&fleet, i, args.look, true, grime, &mut scene);
            let poses = [
                (DVec3::ZERO, DQuat::IDENTITY),
                (DVec3::new(-f64::from(v.first()), 0.0, 0.0), DQuat::IDENTITY),
            ];
            let state = State {
                poses: &poses,
                head: night,
                brake: night,
                left: night,
                beacon: night,
                time: args.time,
                daylight: if night { 0.0 } else { 1.0 },
                ..State::default()
            };
            placed.update(&mut scene, &state, 0.1);
            let list = match args.camera[..] {
                [x, y, z, tx, ty, tz, fov] => vec![look([x, y, z], [tx, ty, tz], fov as f32)],
                _ => views(f64::from(v.length), f64::from(v.height)),
            };
            let cols = if list.len() > 1 { 2 } else { 1 };
            let rows = list.len().div_ceil(cols) as u32;
            let mut sheet = image::RgbaImage::new(w * cols as u32, h * rows);
            for (k, camera) in list.iter().enumerate() {
                scene.cut();
                renderer.flush_uploads();
                // Exposure and temporal filters settle over a few frames.
                for _ in 0..5 {
                    renderer.render(&mut scene, camera, 1.0 / 30.0, capture.target(), |_| {});
                }
                let shot = capture.read(renderer.gpu())?;
                let shot = image::RgbaImage::from_raw(w, h, shot.rgba).expect("size matches");
                let at = (k as u32 % cols as u32 * w, k as u32 / cols as u32 * h);
                image::imageops::replace(&mut sheet, &shot, at.0.into(), at.1.into());
            }
            let when = if night { "night" } else { "day" };
            let path = args.out.join(format!("{}-{when}.png", v.name));
            image::DynamicImage::from(sheet).to_rgb8().save(&path)?;
            println!("{}", path.display());
        }
    }
    Ok(())
}
