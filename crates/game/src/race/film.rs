//! Pictures of races, and a check of the courses against the map.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use egui::RawInput;
use glam::Vec2;
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_race::client::{Client, Run};
use rtd_race::course::{Course, IDS};
use rtd_race::host::Line;
use rtd_race::wire::{Entry, Hour, Load, Settings, Sky};
use rtd_render::{Capture, Gpu};
use rtd_world::Focus;

use super::arena::{conflicts, plan};
use super::pavement::Pavement;
use crate::app::Game;
use crate::config::Config;
use crate::data::load_world;

/// Frames per second of a film.
const RATE: f32 = 30.0;
/// Frames in which light and detail settle.
const SETTLE: u32 = 8;
/// The player's place on the grid.
const PLACE: usize = 5;

#[derive(clap::Args, Clone, Debug)]
pub struct FilmArgs {
    /// Write pictures of a bus race into a folder, with the computer at every
    /// wheel.  With --film, that many frames from each moment, 30 to the
    /// second.
    #[arg(long, value_name = "FOLDER", group = "filmed")]
    pub race_pictures: Option<PathBuf>,
    /// With --race-pictures, seconds after the start.
    #[arg(
        long,
        value_delimiter = ',',
        allow_hyphen_values = true,
        default_value = "-1.5,6,25,50"
    )]
    race_at: Vec<f32>,
    /// With --race-pictures, the course, the time, and the weather, e.g.,
    /// lodo,night,snow.
    #[arg(long, default_value = "lodo", value_parser = scene)]
    race_scene: Settings,
    /// With --race-pictures, look down at the bus from this many meters up.
    #[arg(long, value_name = "METERS")]
    race_above: Option<f64>,
    /// Without a window, host a race for this many players, and let the computer
    /// drive.  The race starts once all are there.  --race-pictures and
    /// --race-scene work here too.
    #[arg(
        long,
        value_name = "PLAYERS",
        conflicts_with = "race_join",
        help_heading = "Development"
    )]
    race_host: Option<usize>,
    /// Without a window, join the race at an address, and let the computer
    /// drive.
    #[arg(long, value_name = "ADDRESS", help_heading = "Development")]
    race_join: Option<String>,
    /// List what the map has in the way of each course.
    #[arg(long)]
    pub race_check: bool,
    /// With --race-check, write a plan of the ground around each course into a
    /// folder: white where a bus fits, gray where none may drive, and dark where
    /// something stands.
    #[arg(
        long,
        value_name = "FOLDER",
        requires = "race_check",
        help_heading = "Development"
    )]
    pub race_survey: Option<PathBuf>,
}

impl FilmArgs {
    /// Whether this process takes part in a race over the network.
    pub fn takes_part(&self) -> bool {
        self.race_host.is_some() || self.race_join.is_some()
    }
}

fn scene(text: &str) -> Result<Settings, String> {
    let mut s = Settings {
        laps: 2,
        ..Settings::default()
    };
    for word in text.split(',') {
        match word {
            "day" => s.hour = Hour::Day,
            "evening" => s.hour = Hour::Evening,
            "night" => s.hour = Hour::Night,
            "clear" => s.sky = Sky::Clear,
            "rain" => s.sky = Sky::Rain,
            "snow" => s.sky = Sky::Snow,
            id => {
                let course = IDS.iter().position(|i| *i == id);
                s.course = course.ok_or_else(|| format!("no course is called {id}"))? as u8;
            }
        }
    }
    Ok(s)
}

pub fn run(
    config: Config,
    dir: PathBuf,
    folder: &Path,
    args: &FilmArgs,
    film: Option<u32>,
    size: (u32, u32),
) -> Result<()> {
    crate::files::protect();
    std::fs::create_dir_all(folder)?;
    let mut game = Game::new(Gpu::headless(&config.flags.gpu)?, config, dir);
    let gpu = game.gpu();
    let capture = Capture::new(&gpu, size.0, size.1);
    let frame = |game: &mut Game, dt: f32| {
        let raw = RawInput::default();
        game.frame(f64::from(dt), raw, Vec2::ZERO, capture.target());
    };
    game.open("race", "", None)?;
    let race = game.race_mut().context("no race")?;
    let roster = race.roster.clone();
    let buses = roster.models().len();
    let entry = |k: usize| Entry {
        name: format!("Bus {}", k + 1),
        ride: rtd_race::wire::Ride {
            bus: (k * 3 % buses) as u8,
            livery: String::new(),
        },
        seat: (k == PLACE).then_some(0),
    };
    let load = Load {
        settings: args.race_scene.clone(),
        seed: 11,
        grid: (0..rtd_race::SEATS).map(entry).collect(),
    };
    let mut run = Run::rehearsal(load, &roster)?;
    run.me = Some(PLACE);
    run.now.step = 0;
    // The host of this race never speaks.
    let (send, _orders) = channel();
    let (_news, hear) = channel();
    let mut client = Client::new(Line { send, hear }, roster);
    client.seat = Some(0);
    client.run = Some(run);
    client.hold(true);
    race.client = Some(client);
    game.draw_world = false;
    while game.busy() {
        frame(&mut game, 0.05);
        std::thread::sleep(Duration::from_millis(5));
    }
    let race = game.race_mut().context("no race")?;
    if let Some(a) = &mut race.arena {
        a.crane = args.race_above;
    }
    let advance = |game: &mut Game, dt: f32| -> Result<f32> {
        let client = game.race_mut().and_then(|r| r.client.as_mut());
        let run = client.and_then(|c| c.run.as_mut()).context("no race")?;
        run.rehearse(dt);
        Ok(run.now.time())
    };
    let step = 1.0 / RATE;
    for &at in &args.race_at {
        ensure!(
            at.is_finite() && at < 600.0,
            "{at} s is no moment of a race"
        );
        game.draw_world = false;
        while advance(&mut game, step)? < at - SETTLE as f32 * step {
            frame(&mut game, step);
        }
        game.draw_world = true;
        for _ in 0..SETTLE {
            advance(&mut game, step)?;
            frame(&mut game, step);
        }
        for n in 0..film.unwrap_or(1) {
            advance(&mut game, step)?;
            frame(&mut game, step);
            let name = match film {
                Some(_) => format!("race-{at}-{n:04}.png"),
                None => format!("race-{at}.png"),
            };
            capture.save_png(&gpu, &folder.join(name))?;
        }
    }
    println!("{}", folder.display());
    Ok(())
}

/// Takes part in a race over the network at the speed of a real one, and prints
/// how the race went.
pub fn take_part(config: Config, dir: PathBuf, args: &FilmArgs, size: (u32, u32)) -> Result<()> {
    /// Seconds until a race without an end counts as failed.
    const LIMIT: f32 = 600.0;
    crate::files::protect();
    let mut game = Game::new(Gpu::headless(&config.flags.gpu)?, config, dir);
    let gpu = game.gpu();
    let capture = Capture::new(&gpu, size.0, size.1);
    game.open("race", "", None)?;
    game.draw_world = false;
    let race = game.race_mut().context("no race")?;
    race.robot = true;
    race.name = format!("Robot {}", std::process::id());
    if let Some(players) = args.race_host {
        race.seats = players;
        race.host();
    } else if let Some(address) = &args.race_join {
        race.address.clone_from(address);
        race.join_typed();
    }
    let began = Instant::now();
    let mut last = began;
    let mut moments = args.race_at.iter().filter(|_| args.race_pictures.is_some());
    let mut next = moments.next();
    let (mut asked, mut frames) = (false, Vec::new());
    loop {
        let dt = last.elapsed().as_secs_f64();
        last = Instant::now();
        let time = game.race_mut().and_then(|r| Some(r.shown()?.now.time()));
        let shoots = next.is_some_and(|&n| time.is_some_and(|t| t >= n));
        game.draw_world = shoots;
        game.frame(dt, RawInput::default(), Vec2::ZERO, capture.target());
        game.draw_world = false;
        if let (true, Some(n), Some(folder)) = (shoots, next, &args.race_pictures) {
            std::fs::create_dir_all(folder)?;
            let name = format!("lan-{}-{n}.png", std::process::id());
            capture.save_png(&gpu, &folder.join(name))?;
            next = moments.next();
        }
        ensure!(began.elapsed().as_secs_f32() < LIMIT, "the race never ends");
        let race = game.race_mut().context("no race")?;
        if let Some(t) = &race.trouble {
            bail!("{t}");
        }
        let Some(client) = &race.client else { continue };
        if let Some(run) = &client.run {
            if run.going() {
                frames.push((dt as f32, run.now.time()));
            }
            if run.now.ended.is_some() {
                report(run, frames);
                // Lets the others hear the end.
                std::thread::sleep(Duration::from_secs(1));
                return Ok(());
            }
        } else if let Some(lobby) = client.lobby.as_ref().filter(|_| !asked) {
            let here = lobby.players.iter().flatten().count();
            let ready = lobby.players.iter().skip(1).flatten().all(|p| p.ready);
            if !client.host() {
                client.ready(true);
                asked = true;
            } else if args.race_host.is_some_and(|n| here >= n) && ready {
                client.set(args.race_scene.clone());
                client.start();
                asked = true;
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// `frames` has the seconds which each frame took, and the race's time then.
fn report(run: &Run, mut frames: Vec<(f32, f32)>) {
    frames.sort_by(|a, b| a.0.total_cmp(&b.0));
    let part = |p: f32| {
        let i = (frames.len() as f32 * p) as usize;
        frames.get(i).map_or(0.0, |f| f.0 * 1e3)
    };
    println!(
        "{} frames: half within {:.0} ms, and 99 % within {:.0} ms",
        frames.len(),
        part(0.5),
        part(0.99)
    );
    for (took, at) in frames.iter().rev().take(5) {
        println!("  {:.0} ms at {at:.1} s", took * 1e3);
    }
    for (what, d) in ["my bus", "the others"].iter().zip(&run.drift) {
        println!(
            "corrections of {what}: {:.3} m on average, {:.2} m at most, {} of {} above 0.5 m",
            d.sum / d.count.max(1) as f32,
            d.most,
            d.large,
            d.count
        );
    }
    for (k, &i) in run.now.order(&run.track).iter().enumerate() {
        let entry = &run.load.grid[i];
        let time = run.now.finish(&run.track, i);
        let time = time.map_or("no time".to_owned(), |t| format!("{t:.2} s"));
        println!("{}. {}, {time}", k + 1, entry.name);
    }
}

/// Lists what the map has in the way of each course.
pub fn check(dir: &Path, survey: Option<&Path>) -> Result<()> {
    let mut world = load_world(dir).context("no streets")?;
    let mut count = 0;
    for id in IDS {
        let course = Arc::new(Course::load(id)?);
        let along = (0..(course.length / 40.0) as usize).map(|i| i as f32 * 40.0);
        let focuses: Vec<Focus> = along
            .map(|a| Focus {
                pos: course.origin + course.station(a).middle.as_dvec2(),
                radius: TILE_SIZE / 2.0,
            })
            .collect();
        let whole = focuses
            .iter()
            .all(|f| world.covers(TileId::containing(f.pos)));
        if !whole {
            println!("{}: not on this map", course.name);
            count += 1;
            continue;
        }
        world.finish(&focuses);
        let pave = Pavement::survey(&world, course.clone()).context("no ground")?;
        if let Some(folder) = survey {
            std::fs::create_dir_all(folder)?;
            let (plan, corner) = plan(&world, &pave);
            let name = format!("{id}_{}_{}.png", corner.x, corner.y);
            plan.save(folder.join(name))?;
        }
        let found = conflicts(&world, &pave);
        println!("{}: {} in the way", course.name, found.len());
        for f in &found {
            println!("  {f}");
        }
        count += found.len();
    }
    ensure!(count == 0, "{count} problems");
    Ok(())
}
