//! Drives the same scenes at several qualities, and reports the frame times.
//!
//! The scenes run in a second process.  When one of them stops the game, e.g.,
//! because of a limit of the graphics card, another process goes on with the
//! next.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use jiff::civil::Date;
use rtd_core::time::ServiceTime;
use rtd_render::{Gpu, Memory, Renderer};
use serde::{Deserialize, Serialize};
use wgpu::DeviceType;

use crate::app::Game;
use crate::config::{Graphics, Preset};
use crate::data::Catalog;
use crate::files;
use crate::headless::WorkArgs;
use crate::job::Job;
use crate::log;
use crate::sim::autopilot::Autopilot;
use crate::ui::overlay::resident;
use crate::weather::Choice;

/// Seconds to leave out after a scene appears.
const WARM_UP: f64 = 5.0;
/// Seconds without a new street before a scene counts as loaded.
const QUIET: f64 = 3.0;
/// Seconds of the drive to report together.
const STRETCH: f64 = 5.0;
/// Seconds before giving up on a scene which does not load.
const PATIENCE: f64 = 180.0;
/// A quality plays smoothly when 95% of the frames take fewer milliseconds.
const SMOOTH: f32 = 1000.0 / 30.0;

struct Scene {
    name: &'static str,
    route: &'static str,
    headsign: Option<&'static str>,
    hour: i32,
    weather: Choice,
    /// Meters along the trip.
    at: f64,
}

const SCENES: [Scene; 3] = [
    Scene {
        name: "Colfax, noon",
        route: "15",
        headsign: None,
        hour: 12,
        weather: Choice::Clear,
        at: 6000.0,
    },
    Scene {
        name: "Downtown, evening rain",
        route: "0",
        headsign: None,
        hour: 18,
        weather: Choice::Rain,
        at: 300.0,
    },
    Scene {
        name: "Boulder Canyon, snow",
        route: "NB1",
        headsign: Some("nederland"),
        hour: 9,
        weather: Choice::Snow,
        at: 12_000.0,
    },
];

impl Scene {
    fn job(&self, catalog: &Catalog) -> Result<Job> {
        // A weekday, so that reports compare.
        let date = Date::constant(2026, 12, 22);
        let (first, last) = catalog.schedule.dates().context("an empty schedule")?;
        let work = |headsign: Option<&str>| WorkArgs {
            route: self.route.into(),
            date: Some(date.clamp(first, last)),
            time: ServiceTime::hms(self.hour, 0, 0),
            trip: None,
            headsign: headsign.map(Into::into),
            vehicle: None,
            livery: None,
            number: Vec::new(),
            weather: self.weather,
            report: false,
            seed: Some(1),
            mobility_aids: 1.0,
        };
        work(self.headsign)
            .job(catalog)
            .or_else(|_| work(None).job(catalog))
    }
}

/// What the report says about one scene at one quality.
#[derive(Serialize, Deserialize)]
struct Row {
    quality: String,
    scene: String,
    /// Absent when the scene did not finish.
    result: Option<Figures>,
}

/// Times are in milliseconds, and counts are per frame.
#[derive(Serialize, Deserialize)]
struct Figures {
    mean: f32,
    within_95: f32,
    within_99: f32,
    worst: f32,
    cpu: f64,
    physics: f64,
    draws: f64,
    triangles: f64,
    card_mb: f64,
    memory_mb: f64,
    /// Height drawn on average, before upscaling.
    height: f64,
    /// Meters of streets loaded.
    streets: f64,
    /// Times on the graphics card.
    passes: Vec<(String, f64)>,
    card_95: f32,
    cpu_95: f32,
    /// Between one frame time and the next, on average.
    step: f32,
    /// Seconds into the drive when the slowest frame came, and the processor's
    /// share of that frame.
    slowest: (f64, f32),
    /// Megabytes moved to larger buffers during the slowest frame, and during
    /// the whole drive.
    moved: (f64, f64),
    /// Megabytes on the graphics card at the end, by [`Memory::GROUPS`], and
    /// the part of them kept free.  Zeros where the driver reports none.
    held: [f64; Memory::GROUPS.len()],
    empty: f64,
    /// Size of the picture at the end, before upscaling.
    drawn: (u32, u32),
    stretches: Vec<Stretch>,
}

/// Averages over [`STRETCH`] of the drive.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Stretch {
    frames: u32,
    /// Meters along the trip at the start.
    at: f64,
    frame: f64,
    card: f64,
    /// Drawing surfaces, with their depth.
    surfaces: f64,
}

/// Passes from one process to the next.
#[derive(Default, Serialize, Deserialize)]
pub struct Progress {
    seconds: f64,
    /// Index of the scene and quality to drive next, or now while `driving`.
    next: usize,
    driving: bool,
    done: bool,
    /// Lines on the computer.
    about: Vec<(String, String)>,
    /// Quality and scene of `next`.
    now: (String, String),
    rows: Vec<Row>,
}

impl Progress {
    pub fn load(path: &Path) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        Ok(toml::from_str(&text)?)
    }

    /// Writes the report too, so that a crash loses at most one scene.
    fn save(&self, path: &Path) -> Result<()> {
        let part = path.with_extension("part");
        std::fs::write(&part, toml::to_string(self)?)?;
        std::fs::rename(&part, path)?;
        if !self.rows.is_empty() {
            std::fs::write(path.with_extension("txt"), self.report()?)?;
        }
        Ok(())
    }

    /// The report names no person and no computer.
    fn report(&self) -> Result<String> {
        let mut t = String::new();
        writeln!(t, "RTD Operator Simulator benchmark\n")?;
        for (name, value) in &self.about {
            writeln!(t, "{name:<13}{value}")?;
        }
        writeln!(t, "{:<13}{:.0} s\n", "Per scene", self.seconds)?;
        writeln!(
            t,
            "{:<12}{:<24}{:>6}{:>9}{:>8}{:>8}{:>8}{:>8}{:>9}{:>7}{:>8}{:>9}{:>8}{:>8}{:>9}",
            "quality",
            "scene",
            "fps",
            "mean ms",
            "95%",
            "99%",
            "worst",
            "CPU ms",
            "physics",
            "draws",
            "M tris",
            "card MB",
            "RAM MB",
            "height",
            "streets"
        )?;
        let mut rows: Vec<&Row> = self.rows.iter().collect();
        let mut qualities: Vec<&str> = Vec::new();
        for r in &rows {
            if !qualities.contains(&r.quality.as_str()) {
                qualities.push(&r.quality);
            }
        }
        let rank = |q: &str| qualities.iter().position(|x| *x == q);
        rows.sort_by_key(|r| rank(&r.quality));
        for r in &rows {
            write!(t, "{:<12}{:<24}", r.quality, r.scene)?;
            let Some(f) = &r.result else {
                writeln!(t, "  did not finish; rtd-sim.log has the reason")?;
                continue;
            };
            writeln!(
                t,
                "{:>6.0}{:>9.1}{:>8.1}{:>8.1}{:>8.1}{:>8.1}{:>9.2}{:>7.0}{:>8.2}{:>9.0}{:>8.0}{:>8.0}{:>9.0}",
                1e3 / f.mean.max(0.01),
                f.mean,
                f.within_95,
                f.within_99,
                f.worst,
                f.cpu,
                f.physics,
                f.draws,
                f.triangles / 1e6,
                f.card_mb,
                f.memory_mb,
                f.height,
                f.streets,
            )?;
        }
        writeln!(
            t,
            "streets: meters of streets loaded; reports up to version 0.4.2 loaded 2000 at every quality"
        )?;
        if self.done {
            let smooth = |q: &&&str| {
                let mut rows = self.rows.iter().filter(|r| r.quality == **q);
                rows.all(|r| r.result.as_ref().is_some_and(|f| f.within_95 < SMOOTH))
            };
            match qualities.iter().rfind(smooth) {
                Some(q) => writeln!(
                    t,
                    "\nUse {q}: 95% of the frames arrive in time for 30 per second."
                )?,
                None => writeln!(t, "\nNo quality holds 30 frames per second.")?,
            }
        } else {
            writeln!(t, "\nThe benchmark is not finished.")?;
        }
        self.pacing(&mut t, &rows)?;
        self.memory(&mut t, &rows)?;
        self.passes(&mut t, &qualities)?;
        self.stretches(&mut t, &qualities)?;
        Ok(t)
    }

    /// Tells slow work apart from frames which arrive unevenly.
    fn pacing(&self, t: &mut String, rows: &[&Row]) -> Result<()> {
        writeln!(
            t,
            "\n{:<12}{:<24}{:>9}{:>9}{:>8}{:>12}{:>9}{:>10}{:>10}",
            "quality",
            "scene",
            "card 95%",
            "CPU 95%",
            "step",
            "slowest at",
            "its CPU",
            "its moves",
            "all moves"
        )?;
        for r in rows {
            let Some(f) = &r.result else { continue };
            writeln!(
                t,
                "{:<12}{:<24}{:>9.1}{:>9.1}{:>8.1}{:>10.1} s{:>9.1}{:>10.0}{:>10.0}",
                r.quality,
                r.scene,
                f.card_95,
                f.cpu_95,
                f.step,
                f.slowest.0,
                f.slowest.1,
                f.moved.0,
                f.moved.1
            )?;
        }
        writeln!(
            t,
            "step: ms between the times of two frames in a row, on average"
        )?;
        writeln!(t, "moves: MB copied to larger buffers, as the scene grows")?;
        Ok(())
    }

    fn memory(&self, t: &mut String, rows: &[&Row]) -> Result<()> {
        let figures = || {
            let rows = rows.iter().filter_map(|r| Some((r, r.result.as_ref()?)));
            rows.filter(|(_, f)| f.held.iter().sum::<f64>() > 0.0)
        };
        if figures().next().is_none() {
            writeln!(t, "\nThe graphics driver reports no memory.")?;
            return Ok(());
        }
        writeln!(t, "\nMB on the graphics card at the end of each scene")?;
        write!(t, "{:<12}{:<24}", "quality", "scene")?;
        for name in Memory::GROUPS.iter().chain(&["total", "empty"]) {
            write!(t, "{name:>9}")?;
        }
        writeln!(t, "{:>12}", "drawn at")?;
        for (r, f) in figures() {
            write!(t, "{:<12}{:<24}", r.quality, r.scene)?;
            for mb in f.held.iter().chain(&[f.held.iter().sum(), f.empty]) {
                write!(t, "{mb:>9.0}")?;
            }
            writeln!(t, "{:>12}", format!("{}x{}", f.drawn.0, f.drawn.1))?;
        }
        writeln!(
            t,
            "total: everything on the card, where card MB above counts the scene alone"
        )?;
        writeln!(t, "gaps: lost between the other parts")?;
        writeln!(
            t,
            "empty: room in the textures and models for streets to come, or left by earlier scenes"
        )?;
        Ok(())
    }

    fn stretches(&self, t: &mut String, qualities: &[&str]) -> Result<()> {
        let first = qualities.first();
        for r in self
            .rows
            .iter()
            .filter(|r| Some(&r.quality.as_str()) == first)
        {
            let runs: Vec<&[Stretch]> = qualities
                .iter()
                .map(|q| {
                    let mut rows = self.rows.iter();
                    let row = rows.find(|x| x.quality == *q && x.scene == r.scene);
                    row.and_then(|x| x.result.as_ref())
                        .map_or(&[][..], |f| &f.stretches)
                })
                .collect();
            let count = runs.iter().map(|s| s.len()).max().unwrap_or(0);
            if count == 0 {
                continue;
            }
            write!(t, "\n{:<24}", r.scene)?;
            for q in qualities {
                write!(t, "{q:>27}")?;
            }
            write!(t, "\n{:>8}{:>16}", "seconds", "meters")?;
            for _ in qualities {
                write!(t, "{:>9}{:>9}{:>9}", "frame", "card", "surfaces")?;
            }
            writeln!(t)?;
            for i in 0..count {
                let at = runs.iter().find_map(|s| s.get(i)).map_or(0.0, |s| s.at);
                write!(t, "{:>8.0}{at:>16.0}", i as f64 * STRETCH)?;
                for run in &runs {
                    match run.get(i) {
                        Some(s) => write!(t, "{:>9.1}{:>9.1}{:>9.1}", s.frame, s.card, s.surfaces)?,
                        None => write!(t, "{:>27}", "-")?,
                    }
                }
                writeln!(t)?;
            }
        }
        Ok(())
    }

    fn passes(&self, t: &mut String, qualities: &[&str]) -> Result<()> {
        let mut names: Vec<&str> = Vec::new();
        for (name, _) in self
            .rows
            .iter()
            .flat_map(|r| &r.result)
            .flat_map(|f| &f.passes)
        {
            if !names.contains(&name.as_str()) {
                names.push(name);
            }
        }
        if names.is_empty() {
            writeln!(t, "\nThe graphics card reports no times per pass.")?;
            return Ok(());
        }
        for scene in &SCENES {
            let figures = |q: &str| {
                let mut rows = self.rows.iter();
                let row = rows.find(|r| r.quality == q && r.scene == scene.name)?;
                row.result.as_ref()
            };
            if qualities.iter().all(|q| figures(q).is_none()) {
                continue;
            }
            write!(t, "\n{:<24}", scene.name)?;
            for q in qualities {
                write!(t, "{q:>12}")?;
            }
            writeln!(t, "   ms on the graphics card")?;
            for name in names.iter().map(|n| Some(*n)).chain([None]) {
                write!(t, "  {:<22}", name.unwrap_or("total"))?;
                for q in qualities {
                    let passes = figures(q).into_iter().flat_map(|f| &f.passes);
                    let ms: Vec<f64> = passes
                        .filter(|p| name.is_none_or(|n| n == p.0))
                        .map(|p| p.1)
                        .collect();
                    if ms.is_empty() {
                        write!(t, "{:>12}", "-")?;
                    } else {
                        write!(t, "{:>12.2}", ms.iter().sum::<f64>())?;
                    }
                }
                writeln!(t)?;
            }
        }
        Ok(())
    }
}

/// Runs the scenes in other processes with the same flags, and prints the
/// report.
pub fn supervise(folder: &Path, seconds: f64) -> Result<()> {
    let now = jiff::Timestamp::now().strftime("%Y-%m-%d-%H%M%S");
    std::fs::create_dir_all(folder)?;
    let path = folder.join(format!("benchmark-{now}.toml"));
    let mut progress = Progress {
        seconds,
        ..Progress::default()
    };
    progress.save(&path)?;
    loop {
        let child = Command::new(std::env::current_exe()?)
            .args(std::env::args_os().skip(1))
            .arg("--benchmark-part")
            .arg(&path)
            .spawn()?;
        let limit = Duration::from_secs_f64(seconds + WARM_UP + PATIENCE + 60.0);
        let status = watch(child, &path, limit)?;
        progress = Progress::load(&path)?;
        // The player can close the window.
        if progress.done || status.success() {
            break;
        }
        anyhow::ensure!(progress.driving, "the benchmark did not start");
        let (quality, scene) = std::mem::take(&mut progress.now);
        tracing::error!("{scene} at {quality} stopped the game: {status}");
        progress.rows.push(Row {
            quality,
            scene,
            result: None,
        });
        progress.next += 1;
        progress.driving = false;
        progress.save(&path)?;
    }
    std::fs::remove_file(&path)?;
    let report = path.with_extension("txt");
    println!("{}\nSaved {}", progress.report()?, report.display());
    Ok(())
}

/// Waits for the end, and stops a process which makes no progress, e.g., after
/// the graphics driver gave up.
fn watch(mut child: Child, path: &Path, limit: Duration) -> Result<ExitStatus> {
    let written = || std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let mut last = (written(), Instant::now());
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        if written() != last.0 {
            last = (written(), Instant::now());
        } else if last.1.elapsed() > limit {
            child.kill()?;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[derive(Default)]
struct Run {
    /// Milliseconds between frames.
    frames: Vec<f32>,
    cpu: f64,
    sim: f64,
    draws: u64,
    triangles: u64,
    bytes: u64,
    height: u64,
    passes: Vec<(&'static str, f64)>,
    /// Frames with timings from the graphics card.
    timed: u32,
    /// Milliseconds on the graphics card, and on the processor, per frame.
    card: Vec<f32>,
    cpus: Vec<f32>,
    /// See [`rtd_render::Stats::copied`].
    copied: Vec<u64>,
    stretches: Vec<Stretch>,
}

/// The time which `share` of the frames stay within.
fn within(times: &[f32], share: f32) -> f32 {
    let mut times = times.to_vec();
    times.sort_by(f32::total_cmp);
    let last = times.len().saturating_sub(1) as f32;
    times.get((share * last) as usize).copied().unwrap_or(0.0)
}

impl Run {
    /// `seconds` and `at` tell how far the drive went, in time and in meters.
    fn record(&mut self, game: &mut Game, dt: f64, seconds: f64, at: f64) {
        self.frames.push(dt as f32 * 1e3);
        let cost = game.last_frame();
        self.cpus.push(cost.cpu);
        self.cpu += f64::from(cost.cpu);
        self.sim += f64::from(cost.sim);
        let renderer = &game.view_mut().renderer;
        let s = renderer.stats();
        self.draws += u64::from(s.draws);
        self.triangles += s.triangles;
        self.bytes = self.bytes.max(s.scene_bytes);
        self.copied.push(s.copied);
        self.height += u64::from(renderer.resolution().1);
        let timings = renderer.timings();
        let card: f32 = timings.iter().map(|t| t.1).sum();
        self.card.push(card);
        let i = (seconds / STRETCH) as usize;
        if self.stretches.len() <= i {
            let new = Stretch {
                at,
                ..Stretch::default()
            };
            self.stretches.resize(i + 1, new);
        }
        let surfaces = timings
            .iter()
            .filter(|t| ["depth", "opaque"].contains(&t.0));
        let s = &mut self.stretches[i];
        s.frames += 1;
        s.frame += dt * 1e3;
        s.card += f64::from(card);
        s.surfaces += surfaces.map(|t| f64::from(t.1)).sum::<f64>();
        self.timed += u32::from(!timings.is_empty());
        for &(name, ms) in timings {
            match self.passes.iter_mut().find(|p| p.0 == name) {
                Some(p) => p.1 += f64::from(ms),
                None => self.passes.push((name, f64::from(ms))),
            }
        }
    }

    fn figures(mut self, renderer: &Renderer, streets: f64) -> Figures {
        let memory = renderer.memory();
        let mb = |bytes: u64| bytes as f64 / 1e6;
        let held = Memory::GROUPS.map(|group| {
            let parts = memory.iter().filter(|m| m.group() == group);
            mb(parts.map(|m| m.bytes).sum())
        });
        for s in &mut self.stretches {
            let n = f64::from(s.frames.max(1));
            s.frame /= n;
            s.card /= n;
            s.surfaces /= n;
        }
        let frames = &self.frames;
        let steps = frames.windows(2).map(|w| (w[1] - w[0]).abs());
        let slowest = (0..frames.len()).max_by(|&a, &b| frames[a].total_cmp(&frames[b]));
        let slowest = slowest.unwrap_or(0);
        let before: f32 = frames.iter().take(slowest).sum();
        // The time between two frames holds the work of the earlier one.
        let its_cpu = self.cpus.get(slowest.saturating_sub(1)).copied();
        let copied = |i: usize| self.copied.get(i).map_or(0.0, |&b| b as f64 / 1e6);
        let moved = |i: usize| copied(i) - copied(i.saturating_sub(1));
        let (first, last) = (copied(0), copied(frames.len().saturating_sub(1)));
        let n = frames.len().max(1) as f64;
        let timed = f64::from(self.timed.max(1));
        let passes = self.passes.iter();
        Figures {
            mean: frames.iter().sum::<f32>() / n as f32,
            within_95: within(frames, 0.95),
            within_99: within(frames, 0.99),
            worst: within(frames, 1.0),
            cpu: self.cpu / n,
            physics: self.sim / n,
            draws: self.draws as f64 / n,
            triangles: self.triangles as f64 / n,
            card_mb: self.bytes as f64 / 1e6,
            height: self.height as f64 / n,
            streets,
            memory_mb: resident().unwrap_or(0.0),
            passes: passes.map(|&(p, ms)| (p.to_owned(), ms / timed)).collect(),
            card_95: within(&self.card, 0.95),
            cpu_95: within(&self.cpus, 0.95),
            step: steps.sum::<f32>() / n as f32,
            slowest: (f64::from(before) / 1e3, its_cpu.unwrap_or(0.0)),
            moved: (moved(slowest.saturating_sub(1)), last - first),
            held,
            empty: mb(memory.iter().map(|m| m.spare).sum()),
            drawn: renderer.resolution(),
            stretches: self.stretches,
        }
    }
}

/// Integrated graphics skip Ultra, which would only show a slide show.
fn qualities(gpu: &Gpu) -> &'static [(Preset, &'static str)] {
    match gpu.adapter.get_info().device_type {
        DeviceType::DiscreteGpu => &Preset::ALL,
        _ => &Preset::ALL[..3],
    }
}

enum Stage {
    Next,
    /// Streets load around the first stop, and then around the scene.
    Loading {
        since: Instant,
        jumped: bool,
        /// When streets were last on the way.
        busy: Instant,
    },
    Driving {
        seconds: f64,
        run: Run,
    },
}

pub struct Benchmark {
    path: PathBuf,
    progress: Progress,
    stage: Stage,
}

impl Benchmark {
    /// Goes on with the progress in the file `path`.
    pub fn new(path: PathBuf) -> Result<Self> {
        files::protect();
        Ok(Self {
            progress: Progress::load(&path)?,
            path,
            stage: Stage::Next,
        })
    }

    /// Call after each frame.  Returns whether all scenes are done.
    pub fn update(&mut self, game: &mut Game, dt: f64, size: (u32, u32)) -> Result<bool> {
        let gpu = game.gpu();
        let qualities = qualities(&gpu);
        let place = SCENES.get(self.progress.next / qualities.len());
        match &mut self.stage {
            Stage::Next => {
                let Some(place) = place else {
                    self.progress.done = true;
                    self.progress.save(&self.path)?;
                    return Ok(true);
                };
                // The schedule loads first.
                let Some(catalog) = game.catalog() else {
                    anyhow::ensure!(!game.lacks_packs(), "the data packs are missing");
                    return Ok(false);
                };
                let (preset, name) = qualities[self.progress.next % qualities.len()];
                tracing::info!("benchmark: {}, {name}", place.name);
                self.progress.about = about(&gpu, size);
                self.progress.now = (name.to_owned(), place.name.to_owned());
                self.progress.driving = true;
                self.progress.save(&self.path)?;
                game.config.graphics = Graphics {
                    fullscreen: game.config.graphics.fullscreen,
                    vsync: game.config.graphics.vsync,
                    preset,
                    view_distance: game.config.graphics.view_distance,
                    ..Graphics::default()
                };
                game.apply_settings();
                game.start(place.job(&catalog)?, None, None);
                self.stage = Stage::Loading {
                    since: Instant::now(),
                    jumped: false,
                    busy: Instant::now(),
                };
            }
            Stage::Loading {
                since,
                jumped,
                busy,
            } => {
                anyhow::ensure!(
                    since.elapsed().as_secs_f64() < PATIENCE && (game.busy() || game.playing()),
                    "the scene did not load"
                );
                let Some(place) = place.filter(|_| game.playing()) else {
                    return Ok(false);
                };
                let loading = game.view_mut().loading();
                let Some(p) = game.play_mut() else {
                    return Ok(false);
                };
                if !*jumped {
                    p.sim.jump(place.at);
                    *jumped = true;
                    *busy = Instant::now();
                } else if loading || !p.sim.settled() {
                    *busy = Instant::now();
                } else if busy.elapsed().as_secs_f64() > QUIET {
                    p.sim.autopilot = Some(Box::new(Autopilot::taking_over(&p.sim)));
                    game.view_mut().renderer.reserve(false);
                    self.stage = Stage::Driving {
                        seconds: 0.0,
                        run: Run::default(),
                    };
                }
            }
            Stage::Driving { seconds, run } => {
                *seconds += dt;
                if *seconds > WARM_UP {
                    let at = game.play_mut().map_or(0.0, |p| p.sim.dist);
                    run.record(game, dt, *seconds - WARM_UP, at);
                }
                if *seconds > WARM_UP + self.progress.seconds {
                    let (quality, scene) = std::mem::take(&mut self.progress.now);
                    let streets = game.config.graphics.view_distance;
                    let renderer = &game.view_mut().renderer;
                    self.progress.rows.push(Row {
                        quality,
                        scene,
                        result: Some(std::mem::take(run).figures(renderer, streets)),
                    });
                    self.progress.next += 1;
                    self.progress.driving = false;
                    self.progress.save(&self.path)?;
                    self.stage = Stage::Next;
                }
            }
        }
        Ok(false)
    }
}

fn about(gpu: &Gpu, (width, height): (u32, u32)) -> Vec<(String, String)> {
    let info = gpu.adapter.get_info();
    [
        ("Game", log::VERSION.to_owned()),
        ("Computer", log::computer()),
        (
            "Graphics",
            format!("{} ({:?})", info.name, info.device_type),
        ),
        ("Driver", format!("{} {}", info.driver, info.driver_info)),
        ("Interface", format!("{:?}", info.backend)),
        ("Resolution", format!("{width}x{height}")),
    ]
    .map(|(name, value)| (name.to_owned(), value))
    .into()
}
