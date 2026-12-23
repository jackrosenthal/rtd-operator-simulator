//! Drives the same scenes at each graphics preset, and reports the frame times.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result};
use jiff::civil::Date;
use rtd_core::time::ServiceTime;
use rtd_render::Gpu;
use rustc_hash::FxHashMap;

use crate::app::Game;
use crate::config::Preset;
use crate::data::Catalog;
use crate::files;
use crate::headless::WorkArgs;
use crate::job::Job;
use crate::log;
use crate::sim::autopilot::Autopilot;
use crate::weather::Choice;

/// Seconds to leave out after a scene appears.
const WARM_UP: f64 = 5.0;
/// Seconds before giving up on a scene which does not load.
const PATIENCE: f64 = 180.0;
/// A preset plays smoothly when 95% of the frames take fewer milliseconds.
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
            weather: self.weather,
            report: false,
            seed: Some(1),
        };
        work(self.headsign)
            .job(catalog)
            .or_else(|_| work(None).job(catalog))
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
}

impl Run {
    fn record(&mut self, game: &mut Game, dt: f64) {
        self.frames.push(dt as f32 * 1e3);
        let cost = game.last_frame();
        self.cpu += f64::from(cost.cpu);
        self.sim += f64::from(cost.sim);
        let renderer = &game.view_mut().renderer;
        let s = renderer.stats();
        self.draws += u64::from(s.draws);
        self.triangles += s.triangles;
        self.bytes = self.bytes.max(s.scene_bytes);
    }

    fn within(&self, share: f32) -> f32 {
        let mut sorted = self.frames.clone();
        sorted.sort_by(f32::total_cmp);
        let last = sorted.len().saturating_sub(1) as f32;
        sorted.get((share * last) as usize).copied().unwrap_or(0.0)
    }

    /// Milliseconds per frame.
    fn mean(&self) -> f32 {
        self.frames.iter().sum::<f32>() / self.frames.len().max(1) as f32
    }
}

enum Stage {
    Next,
    /// Streets load around the first stop, and then around the scene.
    Loading {
        since: Instant,
        jumped: bool,
    },
    Driving {
        seconds: f64,
        run: Run,
    },
}

pub struct Benchmark {
    /// Seconds to measure in each scene.
    seconds: f64,
    stage: Stage,
    /// Scenes, and presets within a scene, by index.
    next: (usize, usize),
    /// By preset and then by scene.
    runs: FxHashMap<(usize, usize), Run>,
    size: (u32, u32),
}

impl Benchmark {
    pub fn new(seconds: f64) -> Self {
        files::protect();
        Self {
            seconds,
            stage: Stage::Next,
            next: (0, 0),
            runs: FxHashMap::default(),
            size: (0, 0),
        }
    }

    /// Call after each frame.  Returns the report's path at the end.
    pub fn update(
        &mut self,
        game: &mut Game,
        dt: f64,
        size: (u32, u32),
    ) -> Result<Option<PathBuf>> {
        self.size = size;
        let (scene, preset) = self.next;
        match &mut self.stage {
            Stage::Next => {
                let Some(place) = SCENES.get(scene) else {
                    return self.write(&game.gpu()).map(Some);
                };
                // The schedule loads first.
                let Some(catalog) = game.catalog() else {
                    anyhow::ensure!(!game.lacks_packs(), "the data packs are missing");
                    return Ok(None);
                };
                let (choice, name) = Preset::ALL[preset];
                tracing::info!("benchmark: {}, {name}", place.name);
                game.config.graphics.preset = choice;
                game.apply_settings();
                game.start(place.job(&catalog)?, None, false);
                self.stage = Stage::Loading {
                    since: Instant::now(),
                    jumped: false,
                };
            }
            Stage::Loading { since, jumped } => {
                anyhow::ensure!(
                    since.elapsed().as_secs_f64() < PATIENCE && (game.busy() || game.playing()),
                    "{} did not load",
                    SCENES[scene].name
                );
                if !game.playing() {
                    return Ok(None);
                }
                let Some(p) = game.play_mut() else {
                    return Ok(None);
                };
                if *jumped {
                    self.stage = Stage::Driving {
                        seconds: 0.0,
                        run: Run::default(),
                    };
                } else {
                    p.sim.jump(SCENES[scene].at);
                    p.sim.autopilot = Some(Box::new(Autopilot::taking_over(&p.sim)));
                    *jumped = true;
                }
            }
            Stage::Driving { seconds, run } => {
                *seconds += dt;
                if *seconds > WARM_UP {
                    run.record(game, dt);
                }
                if *seconds > WARM_UP + self.seconds {
                    self.runs.insert((preset, scene), std::mem::take(run));
                    self.next = if preset + 1 < Preset::ALL.len() {
                        (scene, preset + 1)
                    } else {
                        (scene + 1, 0)
                    };
                    self.stage = Stage::Next;
                }
            }
        }
        Ok(None)
    }

    /// The report names no person and no computer.
    fn report(&self, gpu: &Gpu) -> Result<String> {
        let info = gpu.adapter.get_info();
        let mut t = String::new();
        writeln!(t, "RTD Operator Simulator benchmark\n")?;
        writeln!(t, "Game         {}", env!("CARGO_PKG_VERSION"))?;
        writeln!(t, "Computer     {}", log::computer())?;
        writeln!(t, "Graphics     {} ({:?})", info.name, info.device_type)?;
        writeln!(t, "Driver       {} {}", info.driver, info.driver_info)?;
        writeln!(t, "Interface    {:?}", info.backend)?;
        writeln!(t, "Resolution   {}x{}", self.size.0, self.size.1)?;
        writeln!(t, "Per scene    {:.0} s\n", self.seconds)?;
        writeln!(
            t,
            "{:<8}{:<24}{:>6}{:>9}{:>8}{:>8}{:>8}{:>8}{:>9}{:>7}{:>8}{:>7}",
            "preset",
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
            "MB"
        )?;
        let mut smooth = None;
        for (p, (_, preset)) in Preset::ALL.into_iter().enumerate() {
            let mut all = true;
            for (s, scene) in SCENES.iter().enumerate() {
                let Some(run) = self.runs.get(&(p, s)) else {
                    continue;
                };
                let n = run.frames.len().max(1) as f64;
                let mean = run.mean();
                all &= run.within(0.95) < SMOOTH;
                writeln!(
                    t,
                    "{preset:<8}{:<24}{:>6.0}{mean:>9.1}{:>8.1}{:>8.1}{:>8.1}{:>8.1}{:>9.2}\
                     {:>7.0}{:>8.2}{:>7.0}",
                    scene.name,
                    1e3 / mean.max(0.01),
                    run.within(0.95),
                    run.within(0.99),
                    run.within(1.0),
                    run.cpu / n,
                    run.sim / n,
                    run.draws as f64 / n,
                    run.triangles as f64 / n / 1e6,
                    run.bytes as f64 / 1e6,
                )?;
            }
            if all {
                smooth = Some(preset);
            }
        }
        writeln!(
            t,
            "\n{}",
            match smooth {
                Some(p) => format!("Use {p}: 95% of the frames arrive in time for 30 per second."),
                None => "No preset holds 30 frames per second.".into(),
            }
        )?;
        Ok(t)
    }

    fn write(&self, gpu: &Gpu) -> Result<PathBuf> {
        let text = self.report(gpu)?;
        let now = jiff::Timestamp::now().strftime("%Y-%m-%d-%H%M%S");
        let path = files::config_dir().join(format!("benchmark-{now}.txt"));
        std::fs::create_dir_all(files::config_dir())?;
        std::fs::write(&path, &text).with_context(|| format!("writing {}", path.display()))?;
        println!("{text}\nSaved {}", path.display());
        Ok(path)
    }
}
