//! Pictures and films from the drone, without a window.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use rtd_render::{Capture, Gpu};

use super::flight::PACES;
use super::places::{Entry, Leg, list};
use super::{Place, Plan, Wish};
use crate::app::Game;
use crate::config::Config;
use crate::headless::{print_costs, print_memory, today};
use crate::show::shots::moment;

/// Seconds to fly before a picture, and frames which settle the light.
const LIFE: f64 = 2.0;
const FRAMES: u32 = 24;
/// Frames per second in a film.
const RATE: f64 = 30.0;

pub struct Order {
    pub folder: PathBuf,
    /// Replaces the built-in list of places.
    pub list: Option<PathBuf>,
    /// Only these places, or all.
    pub only: Vec<String>,
    pub size: (u32, u32),
    pub costs: bool,
    /// Writes every frame of each place's script.
    pub film: bool,
}

pub fn draw(mut config: Config, dir: PathBuf, order: &Order) -> Result<()> {
    crate::files::protect();
    std::fs::create_dir_all(&order.folder)?;
    config.play.hud = false;
    config.graphics.live_menu = false;
    let (width, height) = order.size;
    let mut entries = list(order.list.as_deref())?;
    for id in &order.only {
        ensure!(
            entries.iter().any(|e| e.id == *id),
            "no place is named {id}"
        );
    }
    entries.retain(|e| order.only.is_empty() || order.only.contains(&e.id));
    let mut game = Game::new(Gpu::headless(&config.flags.gpu)?, config, dir);
    let gpu = game.gpu();
    let capture = Capture::new(&gpu, width, height);
    game.open("title", "", None)?;
    let mut settings = game.view_mut().renderer.settings().clone();
    settings.frame_budget = 0.0;
    game.view_mut().renderer.set_settings(settings);
    for e in &entries {
        let began = Instant::now();
        game.explore.script = Some(Wish::default());
        game.fly_to(plan(e)?);
        while game.busy() {
            frame(&mut game, &capture, 0.02);
            std::thread::sleep(Duration::from_millis(5));
        }
        ensure!(game.flying(), "the flight does not start");
        let loaded = began.elapsed().as_secs_f64();
        for _ in 0..(LIFE / 0.1) as u32 {
            game.draw_world = false;
            frame(&mut game, &capture, 0.1);
        }
        game.draw_world = true;
        for _ in 0..FRAMES {
            frame(&mut game, &capture, 1e-4);
        }
        let flight = game.explore.flight().context("no flight")?;
        let (vehicles, people) = flight.count();
        println!(
            "{}: loaded in {loaded:.1} s, {:.0} m up, {vehicles} vehicles, {people} on foot",
            e.id,
            flight.height()
        );
        if order.film && order.costs {
            race(&mut game, &capture, e)?;
            continue;
        }
        if order.film {
            film(&mut game, &gpu, &capture, e, &order.folder)?;
            continue;
        }
        let path = order.folder.join(format!("{}.png", e.id));
        capture.save_png(&gpu, &path)?;
        println!("{}", path.display());
        if order.costs {
            costs(&mut game, &capture, e.script.first())?;
        }
    }
    Ok(())
}

fn plan(e: &Entry) -> Result<Plan> {
    let mut date = today();
    if let Some([month, day]) = e.date {
        date = jiff::civil::Date::new(date.year(), month, day)?;
    }
    Ok(Plan {
        place: Some(Place::from(e)),
        date,
        time: moment(&e.time, date)?,
        weather: e.weather,
    })
}

fn frame(game: &mut Game, capture: &Capture, dt: f64) {
    let raw = egui::RawInput::default();
    game.frame(dt, raw, glam::Vec2::ZERO, capture.target());
}

fn film(game: &mut Game, gpu: &Gpu, capture: &Capture, e: &Entry, folder: &Path) -> Result<()> {
    let mut n = 0;
    let mut times = Vec::new();
    for leg in &e.script {
        game.explore.script = Some(leg.wish());
        game.explore.pace = leg.pace.min(PACES.len() - 1);
        for _ in 0..(leg.seconds * RATE).round() as u32 {
            // The game draws twice as often.
            for _ in 0..2 {
                frame(game, capture, 0.5 / RATE);
                times.push(game.last_frame().cpu);
            }
            capture.save_png(gpu, &folder.join(format!("{}-{n:04}.png", e.id)))?;
            n += 1;
        }
    }
    game.explore.pace = 0;
    times.sort_by(f32::total_cmp);
    println!(
        "{}: {n} frames, {RATE} per second, CPU {:.1} ms, at most {:.1} ms",
        e.id,
        times.get(times.len() / 2).unwrap_or(&0.0),
        times.last().unwrap_or(&0.0),
    );
    Ok(())
}

/// Flies the script in real time without pictures, and prints how well the city
/// keeps up.
fn race(game: &mut Game, capture: &Capture, e: &Entry) -> Result<()> {
    const FRAME: Duration = Duration::from_micros(16_667);
    let reach = game.config.graphics.menu_distance();
    game.draw_world = false;
    let (start, mut last, mut told) = (Instant::now(), Instant::now(), 0);
    let mut worst = Duration::ZERO;
    for leg in &e.script {
        game.explore.script = Some(leg.wish());
        let end = Instant::now() + Duration::from_secs_f64(leg.seconds);
        while Instant::now() < end {
            let began = Instant::now();
            let dt = (began - last).as_secs_f64();
            last = began;
            frame(game, capture, dt);
            game.view_mut().renderer.trickle_uploads();
            worst = worst.max(began.elapsed());
            let passed = start.elapsed().as_secs();
            if passed > told {
                told = passed;
                let f = game.explore.flight().context("no flight")?;
                println!(
                    "{passed:>4} s  {:>4.0} m/s  {:>4.0} m up  all there within {:>4.0} m  \
                     slowest frame {:>3.0} ms",
                    f.drone.velocity().length(),
                    f.height(),
                    f.clear_to(reach),
                    worst.as_secs_f64() * 1e3,
                );
                worst = Duration::ZERO;
            }
            std::thread::sleep(FRAME.saturating_sub(began.elapsed()));
        }
    }
    game.draw_world = true;
    Ok(())
}

/// Counts what the drone's view costs, at rest or during a leg.
fn costs(game: &mut Game, capture: &Capture, leg: Option<&Leg>) -> Result<()> {
    // Some maps are only drawn anew now and then in motion.
    let counted = if leg.is_some() { 48 } else { 8 };
    if let Some(leg) = leg {
        game.explore.script = Some(leg.wish());
        for _ in 0..(leg.seconds * RATE) as u32 {
            frame(game, capture, 1.0 / RATE);
        }
    }
    game.view_mut().renderer.set_counting(true);
    let mut all = Vec::new();
    for _ in 0..counted {
        frame(game, capture, 0.016);
        all.extend(game.with_flight(|v| v.renderer.costs(&v.scene)));
    }
    game.view_mut().renderer.set_counting(false);
    print_costs(&all.concat(), counted);
    game.with_flight(|v| print_memory(v)).context("no flight")
}
