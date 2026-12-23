//! Drive the buses and trains of the Regional Transportation District.

mod app;
mod config;
mod data;
mod devices;
mod files;
mod headless;
mod input;
mod job;
mod play;
mod save;
mod scenario;
mod sim;
mod sound;
mod strip;
mod tutorial;
mod ui;
mod view;
mod weather;
mod window;

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use tracing_subscriber::EnvFilter;

use headless::{Shot, WorkArgs};
use view::camera::Mode;

/// Drive the buses and trains of the Regional Transportation District.
#[derive(Parser)]
#[command(version)]
struct Cli {
    /// Render one picture to a PNG file, and exit.
    #[arg(long, value_name = "PNG")]
    screenshot: Option<PathBuf>,
    /// With --screenshot, list what each source of the picture costs.
    #[arg(long)]
    costs: bool,
    /// Let the computer drive without pictures, and report the results.
    #[arg(long)]
    autopilot: bool,
    /// Let the computer play a trip, and write pictures of the drive into a
    /// folder.
    #[arg(long, value_name = "FOLDER")]
    strip: Option<PathBuf>,
    /// With --screenshot, draw a screen of the game instead of the bare scene:
    /// title, work, suggested, career, settings, controls, missing, play,
    /// pause, terminal, riders, duties, walk, bags, or debrief.
    #[arg(long)]
    screen: Option<String>,
    /// Trips to drive on autopilot.
    #[arg(long, default_value_t = 1)]
    trips: usize,
    /// Print every message.
    #[arg(long)]
    verbose: bool,
    #[command(flatten)]
    work: WorkArgs,
    #[arg(long, value_enum, default_value = "seat")]
    camera: Mode,
    /// Seconds to simulate before the picture, or before the autopilot stops.
    #[arg(long, default_value_t = 0.0)]
    after: f64,
    /// Meters along the trip where the vehicle appears.
    #[arg(long)]
    at: Option<f64>,
    /// Picture size.
    #[arg(long, default_value = "960x540", value_parser = size)]
    size: (u32, u32),
}

fn size(text: &str) -> Result<(u32, u32), String> {
    let (w, h) = text.split_once('x').ok_or("write the size as 960x540")?;
    let side = |s: &str| s.parse().map_err(|_| format!("{s} is not a number"));
    Ok((side(w)?, side(h)?))
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("warn,rtd_sim=info")),
        )
        .with_writer(std::io::stderr)
        .init();
    let cli = Cli::parse();
    let config = config::Config::load();
    let dir = data::dir();
    if let (Some(path), Some(screen)) = (&cli.screenshot, &cli.screen) {
        return headless::screen(config, dir, &cli.work, screen, path, cli.size, cli.after);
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
            after: cli.after,
            at: cli.at,
            costs: cli.costs,
        };
        return headless::screenshot(&catalog, &config, &cli.work, &shot);
    }
    if cli.autopilot {
        let catalog = headless::catalog(&dir)?;
        return headless::autopilot(
            &catalog,
            &cli.work,
            cli.trips,
            cli.at,
            cli.after,
            cli.verbose,
        );
    }
    window::run(config, dir)
}
