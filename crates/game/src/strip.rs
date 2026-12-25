//! A whole piece of work in pictures: the computer drives from sign-on to the
//! debrief, and the game is drawn along the way.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use image::RgbaImage;
use image::imageops::{self, FilterType};
use rtd_core::time::ServiceTime;
use rtd_ops::output::{NoticeKind, Phase};
use rtd_render::{Capture, Gpu};
use rtd_world::TileEvent;
use rustc_hash::FxHashMap;

use crate::app::Game;
use crate::config::Config;
use crate::files;
use crate::headless::WorkArgs;
use crate::sim::Sim;
use crate::sim::autopilot::Autopilot;
use crate::sim::leg::LegKind;
use crate::ui::hud::Panel;
use crate::view::camera::Mode;

const COLUMNS: u32 = 4;
/// Width and height of a picture on the sheet.
const CELL: (u32, u32) = (480, 270);
/// Pictures per trip, half of them at stops.
const PICTURES: usize = 14;

struct Camera {
    capture: Capture,
    gpu: Gpu,
    folder: PathBuf,
    sheet: Vec<RgbaImage>,
}

impl Camera {
    fn frame(&self, game: &mut Game) {
        let raw = egui::RawInput::default();
        game.frame(0.02, raw, glam::Vec2::ZERO, self.capture.target());
    }

    fn take(&mut self, game: &mut Game, name: &str) -> Result<()> {
        for _ in 0..4 {
            self.frame(game);
        }
        let n = self.sheet.len() + 1;
        let path = self.folder.join(format!("{n:02}-{name}.png"));
        self.capture.save_png(&self.gpu, &path)?;
        let picture = image::open(&path)?.into_rgba8();
        let small = imageops::resize(&picture, CELL.0, CELL.1, FilterType::Triangle);
        self.sheet.push(small);
        println!("{}", path.display());
        Ok(())
    }

    fn finish(self) -> Result<()> {
        let rows = (self.sheet.len() as u32).div_ceil(COLUMNS);
        let mut sheet = RgbaImage::new(CELL.0 * COLUMNS, CELL.1 * rows);
        for (i, p) in self.sheet.iter().enumerate() {
            let i = i as u32;
            let (x, y) = (i % COLUMNS * CELL.0, i / COLUMNS * CELL.1);
            imageops::replace(&mut sheet, p, x.into(), y.into());
        }
        let path = self.folder.join("strip.png");
        image::DynamicImage::from(sheet).into_rgb8().save(&path)?;
        println!("{}", path.display());
        Ok(())
    }
}

/// Plays one trip, from sign-on when `work` says so, and writes the pictures
/// into `folder`.
pub fn play(
    config: Config,
    dir: PathBuf,
    work: &WorkArgs,
    folder: &Path,
    (width, height): (u32, u32),
) -> Result<()> {
    files::protect();
    std::fs::create_dir_all(folder)?;
    let job = work.job(&crate::headless::catalog(&dir)?)?;
    let mut game = Game::new(Gpu::headless(&config.flags.gpu)?, config, dir);
    let gpu = game.gpu();
    let mut camera = Camera {
        capture: Capture::new(&gpu, width, height),
        gpu,
        folder: folder.to_owned(),
        sheet: Vec::new(),
    };
    game.open("play", &work.route, Some(job))?;
    while game.busy() {
        camera.frame(&mut game);
        std::thread::sleep(Duration::from_millis(5));
    }
    let sim = &mut game.play_mut().context("no work")?.sim;
    sim.autopilot = Some(Box::new(Autopilot::taking_over(sim)));
    let trip = if work.report {
        0
    } else {
        sim.trip().unwrap_or(0)
    };
    let plan = sim.ops.trip_plan(trip).clone();
    let length = plan.stops.last().map_or(0.0, |s| s.dist);
    let spacing = length / (PICTURES / 2) as f64;

    let mut tiles = FxHashMap::default();
    if work.report {
        show(&mut game, &mut tiles, Mode::Seat, Panel::Terminal);
        camera.take(&mut game, "sign-on")?;
    }
    let (mut moving, mut standing) = (spacing * 0.3, 0.0);
    let mut last = None;
    loop {
        let p = game.play_mut().context("no work")?;
        let sim = &mut p.sim;
        if sim.complete() {
            break;
        }
        for _ in 0..12 {
            sim.step();
        }
        keep(&mut tiles, sim.stream_all(400.0));
        for n in sim.notices.drain(..) {
            if matches!(n.kind, NoticeKind::Violation(_) | NoticeKind::Phase(_)) {
                println!("{}  {}", ServiceTime(n.time as i32), n.text);
            }
        }
        let on_trip = sim.leg.kind == LegKind::Trip(trip);
        let over = match sim.ops.phase() {
            Phase::InService { trip: t } | Phase::Layover { trip: t } => t > trip,
            Phase::PullIn | Phase::HandOver | Phase::PostTrip | Phase::Complete => true,
            _ => false,
        };
        let open = sim.player.lead().doors.iter().any(|&d| d > 0.95);
        let boarding = open && sim.riders.at_doors(crate::sim::PLAYER).next().is_some();
        let shot = if over {
            None
        } else if on_trip && boarding && sim.dist >= standing {
            standing = sim.dist + spacing;
            let modes = [Mode::Curb, Mode::Passenger, Mode::Seat];
            Some(("stop", modes[camera.sheet.len() % 3]))
        } else if sim.speed() > 6.0 && (sim.dist >= moving || !on_trip && last != Some(false)) {
            if on_trip {
                moving = sim.dist + spacing;
            }
            let mode = if camera.sheet.len().is_multiple_of(2) {
                Mode::Follow
            } else {
                Mode::Seat
            };
            Some((if on_trip { "drive" } else { "pull-out" }, mode))
        } else {
            None
        };
        if let Some((name, mode)) = shot {
            last = Some(on_trip);
            show(&mut game, &mut tiles, mode, Panel::None);
            camera.take(&mut game, name)?;
        }
        if over {
            break;
        }
    }
    report(&game.play_mut().context("no work")?.sim);
    game.finish_shift();
    camera.take(&mut game, "debrief")?;
    camera.finish()
}

/// Draws the surroundings of the vehicle as they are now.
fn show(
    game: &mut Game,
    tiles: &mut FxHashMap<rtd_core::geo::TileId, TileEvent>,
    mode: Mode,
    panel: Panel,
) {
    if let Some(p) = game.play_mut() {
        p.panel = panel;
        keep(tiles, p.sim.stream_all(900.0));
    }
    game.look_from(mode);
    game.load(tiles.drain().map(|t| t.1).collect());
    game.view_mut().renderer.flush_uploads();
}

/// Remembers what happened last to each tile.
fn keep(tiles: &mut FxHashMap<rtd_core::geo::TileId, TileEvent>, events: Vec<TileEvent>) {
    for e in events {
        let id = match &e {
            TileEvent::Loaded(t) => t.id(),
            TileEvent::Unloaded(id) => *id,
        };
        tiles.insert(id, e);
    }
}

fn report(sim: &Sim) {
    let d = sim.ops.debrief(&Default::default());
    let r = &d.record;
    println!(
        "{} departures, {} on time; {} boarded; {} rules broken",
        r.departures,
        r.on_time,
        d.trips.iter().map(|t| t.tally.boarded).sum::<u32>(),
        r.charges.len()
    );
}
