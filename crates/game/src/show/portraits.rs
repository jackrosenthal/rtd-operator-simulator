//! Pictures of every vehicle type in every livery, and a film of the step in
//! which the player picks one.

use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use egui::{Event, Key, Modifiers, RawInput};
use glam::Vec2;
use image::imageops::{FilterType, resize};
use rtd_core::network::Mode;
use rtd_render::{Capture, Gpu};

use crate::app::Game;
use crate::config::Config;
use crate::fleet::mode_of;
use crate::headless::{WorkArgs, catalog};
use crate::ui::thumbs;

/// A route for each mode, whose garage has a clean background.
const ROUTES: [(Mode, &str); 3] = [
    (Mode::Bus, "15"),
    (Mode::LightRail, "E"),
    (Mode::CommuterRail, "A"),
];
/// Frames in which light and detail settle.
const FRAMES: u32 = 32;
/// Frames of a film per second, and for each livery.
const RATE: f64 = 30.0;
const EACH: u32 = 60;

fn open(
    config: Config,
    dir: &Path,
    work: &WorkArgs,
    size: (u32, u32),
) -> Result<(Game, Gpu, Capture)> {
    crate::files::protect();
    let catalog = catalog(dir)?;
    let job = work.job(&catalog)?;
    drop(catalog);
    let mut game = Game::new(Gpu::headless(&config.flags.gpu)?, config, dir.to_path_buf());
    let gpu = game.gpu();
    let capture = Capture::new(&gpu, size.0, size.1);
    game.open("pick", &work.route, Some(job))?;
    while game.busy() || game.arranging() {
        frame(&mut game, &capture, 0.05, Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok((game, gpu, capture))
}

fn frame(game: &mut Game, capture: &Capture, dt: f64, events: Vec<Event>) {
    let raw = RawInput {
        events,
        ..RawInput::default()
    };
    game.frame(dt, raw, Vec2::ZERO, capture.target());
}

/// Draws the pictures for the cards, or for `only` these vehicle types.
pub fn draw(
    config: &Config,
    dir: &Path,
    work: &WorkArgs,
    folder: &Path,
    only: &[String],
) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let (width, height) = thumbs::SIZE;
    let specs = rtd_core::assets::vehicle_specs()?;
    let wanted = |v: &str| only.is_empty() || only.iter().any(|o| o == v);
    for (mode, route) in ROUTES {
        if !specs.iter().any(|s| wanted(&s.id) && mode_of(s) == mode) {
            continue;
        }
        let work = WorkArgs {
            route: route.to_owned(),
            ..work.clone()
        };
        let size = (width * 2, height * 2);
        let (mut game, gpu, capture) = open(config.clone(), dir, &work, size)?;
        let (_, picker) = game.yard_mut().context("no yard")?;
        let mut all = picker.choices();
        all.retain(|(v, _)| wanted(v));
        for (vehicle, livery) in all {
            let (_, picker) = game.yard_mut().context("no yard")?;
            picker.choose(&vehicle, Some(&livery));
            loop {
                let done = game.portrait(0.5, capture.target());
                let (yard, _) = game.yard_mut().context("no yard")?;
                if done && !yard.orbit.moving() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            for _ in 0..FRAMES {
                game.portrait(1e-4, capture.target());
            }
            let drawn = capture.read(&gpu)?;
            let drawn = image::RgbaImage::from_raw(drawn.width, drawn.height, drawn.rgba)
                .context("the picture has another size")?;
            let small = resize(&drawn, width, height, FilterType::Lanczos3);
            let path = folder.join(thumbs::file(&vehicle, &livery));
            let file = std::io::BufWriter::new(std::fs::File::create(&path)?);
            image::codecs::jpeg::JpegEncoder::new_with_quality(file, 85)
                .encode_image(&image::DynamicImage::from(small).into_rgb8())?;
            println!("{}", path.display());
        }
    }
    Ok(())
}

/// Turns the vehicle, and goes from livery to livery with the arrow key.
pub fn film(
    config: Config,
    dir: &Path,
    work: &WorkArgs,
    folder: &Path,
    frames: u32,
    size: (u32, u32),
) -> Result<()> {
    std::fs::create_dir_all(folder)?;
    let (mut game, gpu, capture) = open(config, dir, work, size)?;
    for i in 0..FRAMES + frames {
        let shown = i.checked_sub(FRAMES);
        let mut events = Vec::new();
        if let Some(n) = shown {
            let (yard, _) = game.yard_mut().context("no yard")?;
            yard.orbit
                .turn(std::f64::consts::TAU / f64::from(frames), 0.0);
            if n > 0 && n % EACH == 0 {
                events = [true, false].map(arrow).to_vec();
            }
        }
        frame(&mut game, &capture, 1.0 / RATE, events);
        if let Some(n) = shown {
            capture.save_png(&gpu, &folder.join(format!("pick-{n:04}.png")))?;
        }
    }
    Ok(())
}

fn arrow(pressed: bool) -> Event {
    Event::Key {
        key: Key::ArrowRight,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}
