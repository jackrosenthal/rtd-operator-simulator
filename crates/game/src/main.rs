//! Drive the buses and trains of the Regional Transportation District.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod added;
mod app;
mod benchmark;
mod config;
mod data;
mod devices;
mod explore;
mod files;
mod fleet;
mod headless;
mod hop;
mod input;
mod job;
mod log;
mod play;
mod race;
mod ride;
mod save;
mod scenario;
mod shopper;
mod show;
mod sim;
mod sound;
mod strip;
mod training;
mod ui;
mod view;
mod walkthrough;
mod weather;
mod window;

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use rtd_core::pack::DataArgs;

use headless::{Shot, WorkArgs};
use rtd_ops::incidents::Kind;
use view::camera::Mode;

/// Drive the buses and trains of the Regional Transportation District.
#[derive(Parser)]
#[command(version = log::VERSION)]
struct Cli {
    #[command(flatten)]
    data: DataArgs,
    #[command(flatten)]
    flags: config::Flags,
    /// Which messages to log, e.g., debug, or warn,rtd_sim=debug.
    #[arg(long, value_name = "FILTER")]
    log: Option<String>,
    /// Render one picture to a PNG file, and exit.
    #[arg(long, value_name = "PNG")]
    screenshot: Option<PathBuf>,
    /// With --screenshot, list what each source of the picture costs.
    #[arg(long)]
    costs: bool,
    /// With --screenshot, frames to gather light over: 4 for a quick check, and
    /// 16 or more to judge light or to show the picture to others.
    #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u32).range(1..), conflicts_with = "screen")]
    frames: u32,
    /// With --screenshot, keep driving at 60 frames per second meanwhile, and
    /// write the last four frames, e.g., out-29.png to out-32.png.
    #[arg(long, requires = "screenshot", conflicts_with = "screen")]
    moving: bool,
    /// With --moving, write this many frames instead, e.g., to look for
    /// flashes.
    #[arg(long, default_value_t = 4, requires = "moving")]
    written: u32,
    /// With --moving, turn the operator's head to the left by this many degrees
    /// per second.
    #[arg(
        long,
        allow_hyphen_values = true,
        default_value_t = 0.0,
        requires = "moving"
    )]
    turning: f32,
    /// With --moving, walk along the right side of the vehicle toward the rear
    /// at this many meters per second.  --look counts from the way ahead.
    #[arg(long, requires = "moving")]
    walking: Option<f64>,
    /// With --moving, pretend that the first frames are slow and the later ones
    /// fast, so that the internal resolution falls and rises as in the game.
    #[arg(long, requires = "moving")]
    strain: bool,
    /// Let the computer drive without pictures, and report the results.
    #[arg(long)]
    autopilot: bool,
    /// Let the computer play a trip, and write pictures of the drive into a
    /// folder.
    #[arg(long, value_name = "FOLDER")]
    strip: Option<PathBuf>,
    /// Let a scripted player take the training, and write a picture of every
    /// step into a folder.
    #[arg(long, value_name = "FOLDER")]
    rehearse: Option<PathBuf>,
    /// With --rehearse, only these lessons, e.g., 2,3.
    #[arg(long, value_delimiter = ',')]
    lessons: Vec<usize>,
    /// With --rehearse, seconds which the scripted player takes to react.
    #[arg(long, default_value_t = 0.25)]
    reaction: f64,
    /// Write pictures of each shot behind the menu into a folder: the start, the
    /// middle, and the end.
    #[arg(long, value_name = "FOLDER", group = "filmed")]
    menu_shots: Option<PathBuf>,
    /// Write a picture of each place where a drone flight can start into a folder.
    #[arg(long, value_name = "FOLDER")]
    places: Option<PathBuf>,
    /// With --places, fly the script of each place, and write 30 pictures a
    /// second.
    #[arg(long, requires = "places")]
    fly: bool,
    /// Write a picture of each vehicle type in each livery into a folder, for
    /// the screen where the player picks one.
    #[arg(long, value_name = "FOLDER", group = "filmed")]
    vehicle_pictures: Option<PathBuf>,
    /// With --menu-shots or --places, only these.  With --vehicle-pictures, only
    /// these vehicle types.
    #[arg(long, value_delimiter = ',')]
    only: Vec<String>,
    /// With --menu-shots, write this many frames in a row instead, 60 to the
    /// second, to look for flicker.  The resolution changes as in the game.  With
    /// --vehicle-pictures, film that screen instead, at 30 frames to the second,
    /// while the vehicle turns and changes the livery.
    #[arg(long, value_name = "FRAMES", requires = "filmed")]
    film: Option<u32>,
    /// With --menu-shots, only the picture from the middle of each shot.
    #[arg(long, requires = "menu_shots", conflicts_with = "film")]
    middle: bool,
    /// Draw the picture which the title shows while the city loads.
    #[arg(long, value_name = "FILE")]
    poster: Option<PathBuf>,
    /// With --menu-shots, --places, --vehicle-pictures, or --poster, the quality.
    #[arg(long, value_enum)]
    quality: Option<config::Preset>,
    /// With --screenshot, draw a screen of the game instead of the bare scene:
    /// title, welcome, learn, lessons, lessons-light-rail, lessons-commuter-rail,
    /// work, pick, suggested, extras, explore, flight, race, rides, ride, ride-off,
    /// ride-end, career, settings, controls, missing, play, pause, terminal,
    /// riders, duties, walk, bags, debrief, or a rider's ticket: ticket-request,
    /// -screen, -printer, -reach, -aisle, -front, -taken, or -unhappy.
    #[arg(long)]
    screen: Option<String>,
    /// Trips to drive on autopilot.
    #[arg(long, default_value_t = 1)]
    trips: usize,
    /// Print every message.
    #[arg(long)]
    verbose: bool,
    /// Drive three scenes at several graphics qualities, and write a report of
    /// the frame times.  Takes about ten minutes.
    #[arg(long)]
    benchmark: bool,
    /// With --benchmark, seconds to measure per scene.
    #[arg(long, default_value_t = 40.0, help_heading = "Development")]
    benchmark_seconds: f64,
    /// Go on with the benchmark whose progress is in this file, as --benchmark
    /// does.
    #[arg(long, value_name = "FILE", help_heading = "Development")]
    benchmark_part: Option<PathBuf>,
    #[command(flatten)]
    race: race::film::FilmArgs,
    #[command(flatten)]
    work: WorkArgs,
    /// Try every menu and key without a window, and save pictures to a folder.
    #[arg(long, value_name = "FOLDER")]
    walkthrough: Option<PathBuf>,
    /// With --walkthrough, leave out the settings, the panels, and the lesson.
    #[arg(long, requires = "walkthrough")]
    quick: bool,
    #[arg(long, value_enum, default_value = "seat")]
    camera: Mode,
    /// Where the operator looks in a picture from the seat: degrees to the left
    /// and up, and the magnification.
    #[arg(long, value_parser = look, allow_hyphen_values = true, default_value = "0,0,1")]
    look: (f32, f32, f32),
    /// Seconds to simulate before the picture, or before the autopilot stops.
    #[arg(long, default_value_t = 0.0)]
    after: f64,
    /// Meters along the trip where the vehicle appears.
    #[arg(long)]
    at: Option<f64>,
    /// Look from a rider's window seat, close to a place in the vehicle: the car
    /// from 0, and meters behind the front, below 0 on the left side.
    #[arg(long, value_name = "CAR,METERS", value_parser = ride::trial::near, allow_hyphen_values = true)]
    seat: Option<ride::trial::Near>,
    /// Ride a trip from end to end without pictures, and report faults.
    #[arg(long, help_heading = "Development")]
    ride_check: bool,
    /// Film a ride into a folder, 30 pictures to the second, for as long as
    /// --after says.
    #[arg(long, value_name = "FOLDER", help_heading = "Development")]
    ride_film: Option<PathBuf>,
    /// Bring an incident about after a minute: low-air, flat-tire, blood, or
    /// spill.
    #[arg(long, value_parser = headless::trouble, help_heading = "Development")]
    trouble: Option<Kind>,
    /// Meters of streets to load for a picture, up to the setting.  The game
    /// loads all of the setting.
    #[arg(long, default_value_t = 1200.0)]
    distance: f64,
    /// Picture size.
    #[arg(long, default_value = "960x540", value_parser = size)]
    size: (u32, u32),
}

fn size(text: &str) -> Result<(u32, u32), String> {
    let (w, h) = text.split_once('x').ok_or("write the size as 960x540")?;
    let side = |s: &str| s.parse().map_err(|_| format!("{s} is not a number"));
    Ok((side(w)?, side(h)?))
}

fn look(text: &str) -> Result<(f32, f32, f32), String> {
    let parts: Vec<f32> = text
        .split(',')
        .map(|p| p.trim().parse())
        .collect::<Result<_, _>>()
        .map_err(|e| format!("{e}"))?;
    match parts[..] {
        [yaw, pitch, zoom] => Ok((yaw, pitch, zoom)),
        [yaw, pitch] => Ok((yaw, pitch, 1.0)),
        _ => Err("write the angles as 20,-35".into()),
    }
}

/// A Windows program without a console window prints to the terminal from which
/// the player started the game, if any.
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    // SAFETY: the call takes no pointers.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

fn main() -> Result<()> {
    #[cfg(windows)]
    attach_console();
    let cli = Cli::parse();
    let copy = if cli.benchmark_part.is_some() {
        log::Copy::Same
    } else if cli.screenshot.is_none()
        && cli.strip.is_none()
        && cli.rehearse.is_none()
        && cli.menu_shots.is_none()
        && cli.vehicle_pictures.is_none()
        && cli.race.race_pictures.is_none()
        && !cli.race.race_check
        && !cli.race.takes_part()
        && cli.poster.is_none()
        && cli.places.is_none()
        && !cli.autopilot
        && !cli.ride_check
        && cli.ride_film.is_none()
        && cli.walkthrough.is_none()
    {
        log::Copy::New
    } else {
        log::Copy::Off
    };
    log::start(copy, &cli.flags.folder, cli.log.as_deref());
    if cli.benchmark && cli.benchmark_part.is_none() {
        return benchmark::supervise(&cli.flags.folder, cli.benchmark_seconds);
    }
    let mut config = config::Config::load(cli.flags);
    let dir = cli.data.dir;
    if let (Some(path), Some(screen)) = (&cli.screenshot, &cli.screen) {
        return headless::screen(
            config, dir, &cli.work, screen, path, cli.size, cli.after, cli.costs, cli.at, cli.seat,
            cli.look,
        );
    }
    if let Some(folder) = cli.walkthrough {
        return walkthrough::run(config, dir, &folder, cli.size, cli.quick);
    }
    if let Some(folder) = cli.rehearse {
        return training::rehearsal::run(
            config,
            dir,
            &folder,
            &cli.lessons,
            cli.size,
            cli.reaction,
        );
    }
    if let Some(q) = cli.quality {
        config.graphics.preset = q;
    }
    if let Some(path) = &cli.poster {
        return show::strip::draw_poster(config, dir, path);
    }
    if let Some(folder) = &cli.menu_shots {
        use show::strip::{self, Takes};
        let takes = match cli.film {
            Some(frames) => Takes::Film(frames),
            None if cli.middle => Takes::Middle,
            None => Takes::Three,
        };
        return strip::draw(config, dir, folder, &cli.only, cli.size, cli.costs, takes);
    }
    if let Some(folder) = cli.places {
        let order = explore::album::Order {
            folder,
            list: config.flags.flights.clone(),
            only: cli.only,
            size: cli.size,
            costs: cli.costs,
            film: cli.fly,
        };
        return explore::album::draw(config, dir, &order);
    }
    if let Some(folder) = &cli.vehicle_pictures {
        use show::portraits;
        return match cli.film {
            Some(n) => portraits::film(config, &dir, &cli.work, folder, n, cli.size),
            None => portraits::draw(&config, &dir, &cli.work, folder, &cli.only),
        };
    }
    if cli.race.race_check {
        return race::film::check(&dir, cli.race.race_survey.as_deref());
    }
    if cli.race.takes_part() {
        return race::film::take_part(config, dir, &cli.race, cli.size);
    }
    if let Some(folder) = &cli.race.race_pictures {
        return race::film::run(config, dir, folder, &cli.race, cli.film, cli.size);
    }
    if let Some(folder) = cli.strip {
        return strip::play(config, dir, &cli.work, &folder, cli.size);
    }
    if let Some(path) = cli.screenshot {
        let catalog = headless::catalog(&dir)?;
        let shot = Shot {
            path,
            width: cli.size.0,
            height: cli.size.1,
            camera: cli.camera,
            look: cli.look,
            distance: cli.distance,
            after: cli.after,
            at: cli.at,
            seat: cli.seat,
            trouble: cli.trouble,
            costs: cli.costs,
            frames: cli.frames,
            moving: cli.moving,
            written: cli.written,
            turning: cli.turning,
            walking: cli.walking,
            strain: cli.strain,
        };
        return headless::screenshot(&catalog, &config, &cli.work, &shot);
    }
    if let Some(folder) = &cli.ride_film {
        return ride::trial::film(
            config, dir, &cli.work, folder, cli.size, cli.at, cli.seat, cli.after,
        );
    }
    if cli.ride_check {
        return ride::trial::check(&headless::catalog(&dir)?, &cli.work, cli.seat);
    }
    if cli.autopilot {
        let catalog = headless::catalog(&dir)?;
        return headless::autopilot(
            &catalog,
            &cli.work,
            cli.trips,
            cli.at,
            cli.trouble,
            cli.after,
            cli.verbose,
        );
    }
    limit_threads();
    // Folders can name a person.
    let packaged = dir.parent() == std::env::current_exe()?.parent();
    tracing::info!(packaged, graphics = ?config.graphics, "starting");
    window::run(config, dir, cli.benchmark_part).inspect_err(|e| tracing::error!("stopped: {e:#}"))
}

/// Leaves half of the processor to the graphics, which share the power budget
/// on a laptop.
fn limit_threads() {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let pool = rayon::ThreadPoolBuilder::new().num_threads((threads / 2).clamp(2, 8));
    if let Err(e) = pool.build_global() {
        tracing::warn!("the worker threads keep their number: {e}");
    }
}
