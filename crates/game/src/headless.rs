//! Runs without a window: pictures, and the automatic operator.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};
use glam::DVec3;
use jiff::civil::Date;
use rtd_core::time::ServiceTime;
use rtd_ops::career::Career;
use rtd_ops::incidents::{Kind, Trouble};
use rtd_ops::output::{NoticeKind, Phase};
use rtd_passengers::{ActivityKind, EventKind, Ticket};
use rtd_render::{Capture, Cost, Gpu, Memory};

use crate::app::Game;
use crate::config::Config;
use crate::data::{Catalog, load_world};
use crate::devices::Devices;
use crate::job::{Begin, Job, seed_for};
use crate::play::Play;
use crate::ride::Ride;
use crate::ride::trial::{self, Near};
use crate::sim::autopilot::Autopilot;
use crate::sim::cost::PARTS;
use crate::sim::foot::curb_bays;
use crate::sim::{PLAYER, Realism, Sim};
use crate::ui::hud::Panel;
use crate::view::View;
use crate::view::camera::Mode;
use crate::weather;

/// Which work to load from the command line.
#[derive(Clone, Debug, clap::Args)]
pub struct WorkArgs {
    /// Route short name, e.g., 15 or A.
    #[arg(long, default_value = "15")]
    pub route: String,
    /// Service date; today by default.
    #[arg(long)]
    pub date: Option<Date>,
    /// Take the first trip which leaves at or after this time, e.g., 08:30.
    #[arg(long, default_value = "08:00", value_parser = clock)]
    pub time: ServiceTime,
    /// GTFS trip id, instead of a route and a time.
    #[arg(long)]
    pub trip: Option<String>,
    /// Only trips whose sign contains this text.
    #[arg(long)]
    pub headsign: Option<String>,
    /// Drive this vehicle type instead of the schedule's, e.g., gillig-lf40-6300.
    #[arg(long)]
    pub vehicle: Option<String>,
    /// Wear this livery, e.g., boulder-bolt on a 40-foot Gillig of 2014.
    #[arg(long)]
    pub livery: Option<String>,
    /// Drive the vehicle with this fleet number; once per car of a train.
    #[arg(long)]
    pub number: Vec<u32>,
    #[arg(long, value_enum, default_value = "climate")]
    pub weather: weather::Choice,
    /// Report at the garage instead of starting at the first stop.
    #[arg(long)]
    pub report: bool,
    /// Repeats the same riders and incidents.
    #[arg(long)]
    pub seed: Option<u64>,
    /// Multiplies the share of riders with mobility devices in a picture or a
    /// drive without a window.
    #[arg(long, default_value_t = 1.0, help_heading = "Development")]
    pub mobility_aids: f32,
}

/// `H:MM` or `H:MM:SS`; hours past 24 belong to the day before.
pub fn clock(text: &str) -> Result<ServiceTime, String> {
    let parts: Vec<i32> = text
        .split(':')
        .map(|p| p.parse().map_err(|_| format!("{text} is not a time")))
        .collect::<Result<_, _>>()?;
    match parts[..] {
        [h, m] => Ok(ServiceTime::hms(h, m, 0)),
        [h, m, s] => Ok(ServiceTime::hms(h, m, s)),
        _ => Err(format!("{text} is not a time")),
    }
}

pub fn trouble(text: &str) -> Result<Kind, String> {
    match text {
        "low-air" => Ok(Kind::Breakdown(Trouble::LowAir)),
        "flat-tire" => Ok(Kind::Breakdown(Trouble::FlatTire)),
        "blood" => Ok(Kind::Spill { blood: true }),
        "spill" => Ok(Kind::Spill { blood: false }),
        _ => Err(format!("{text} is not a kind of trouble")),
    }
}

pub fn today() -> Date {
    let now = jiff::Timestamp::now();
    now.in_tz("America/Denver").map_or_else(
        |_| jiff::tz::TimeZone::UTC.to_datetime(now).date(),
        |z| z.date(),
    )
}

impl WorkArgs {
    pub fn job(&self, catalog: &Catalog) -> Result<Job> {
        let date = self.date.unwrap_or_else(today);
        let schedule = &catalog.schedule;
        let day = schedule.day(date);
        let net = &schedule.net;
        let mut best: Option<(ServiceTime, rtd_schedule::VehicleIx, usize)> = None;
        for v in day.ids() {
            let vehicle = day.vehicle(v);
            if vehicle.equipment.spec.is_none() {
                continue;
            }
            for (i, t) in vehicle.trips.iter().enumerate() {
                let trip = &net.trips[t.ix()];
                let pattern = &net.patterns[trip.pattern.ix()];
                let route = &net.routes[pattern.route.ix()];
                let matches = match &self.trip {
                    Some(id) => trip.id == *id,
                    None => route.short_name.eq_ignore_ascii_case(&self.route),
                };
                let sign = self
                    .headsign
                    .as_ref()
                    .is_none_or(|h| pattern.headsign.to_lowercase().contains(&h.to_lowercase()));
                let start = day.timeline(v, i).start();
                // The night before belongs to the date before.
                let late_enough = match self.trip {
                    Some(_) => start.0 >= 0,
                    None => start >= self.time,
                };
                if matches && sign && late_enough && best.is_none_or(|b| start < b.0) {
                    best = Some((start, v, i));
                }
            }
        }
        let (_, v, trip) = best.with_context(|| {
            format!(
                "no trip of route {} after {} on {date}",
                self.route, self.time
            )
        })?;
        let vehicle = day.vehicle(v);
        let specs = &schedule.curated.specs;
        let spec = self
            .vehicle
            .as_ref()
            .map(|id| {
                let i = specs.iter().position(|s| s.id == *id);
                i.map(|i| rtd_schedule::SpecIx(i as u16))
                    .with_context(|| format!("no vehicle type is called {id}"))
            })
            .transpose()?;
        let kind = spec.or(vehicle.equipment.spec);
        if let (Some(livery), Some(s)) = (&self.livery, kind) {
            let all = rtd_vehicles::Livery::all(&specs[s.0 as usize].id);
            let choices: Vec<_> = all.iter().map(|l| l.id).collect();
            anyhow::ensure!(
                choices.contains(&livery.as_str()),
                "the vehicle never wore {livery}; choices: {}",
                choices.join(", ")
            );
        }
        let numbers = match kind {
            Some(s) if self.number.is_empty() => {
                crate::fleet::numbers(&day, v, s, self.livery.as_deref())
            }
            _ => self.number.clone(),
        };
        Ok(Job {
            date,
            block: vehicle.block,
            block_date: vehicle.date,
            trip,
            stop: 0,
            begin: if self.report {
                Begin::Report
            } else {
                Begin::FirstStop
            },
            spec,
            livery: self.livery.clone(),
            numbers,
            weather: self.weather,
            seed: self.seed.unwrap_or_else(|| seed_for(date, vehicle.block)),
        })
    }
}

#[derive(Clone, Debug)]
pub struct Shot {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub camera: Mode,
    /// Degrees to the left and up from the seat, and the magnification.
    pub look: (f32, f32, f32),
    /// Meters of streets to load.
    pub distance: f64,
    /// Seconds to simulate first.
    pub after: f64,
    /// Meters along the trip where the vehicle appears.
    pub at: Option<f64>,
    /// The seat of a rider who looks.
    pub seat: Option<Near>,
    pub trouble: Option<Kind>,
    /// Whether to list what each source costs.
    pub costs: bool,
    pub frames: u32,
    /// Whether the vehicle drives on from frame to frame.
    pub moving: bool,
    /// Frames which a moving picture writes.
    pub written: u32,
    /// Degrees by which the head turns to the left per second.
    pub turning: f32,
    /// Meters per second of a person beside the vehicle, who takes the camera.
    pub walking: Option<f64>,
    /// Whether the internal resolution falls and rises meanwhile.
    pub strain: bool,
}

/// Slow frames at the start of a drive under strain, enough for the internal
/// resolution to fall twice.
const SLOW: u32 = 45;

pub fn catalog(dir: &Path) -> Result<Catalog> {
    Catalog::load(dir).with_context(|| {
        format!(
            "reading the schedule in {}; build the data packs first with \
             `cargo run --release -p rtd-data -- all`",
            dir.display()
        )
    })
}

/// Time between frames of a picture.  Motion needs more than zero.
const STILL: f32 = 1e-4;

pub fn screenshot(catalog: &Catalog, config: &Config, work: &WorkArgs, shot: &Shot) -> Result<()> {
    let began = Instant::now();
    let job = work.job(catalog)?;
    let world = load_world(&catalog.dir);
    let realism = Realism {
        incidents: config.play.incidents,
        ridership: config.play.ridership,
        traffic: config.play.traffic,
    };
    let mut sim = Sim::new(catalog, world, job, realism, true)?;
    let mut ride = shot.seat.map(|s| {
        let seat = s.seat(&sim);
        Ride::new(&mut sim, seat)
    });
    sim.riders.settings.rates.mobility_aids = work.mobility_aids;
    let mut view = View::new(
        Gpu::headless(&config.flags.gpu)?,
        config.graphics.renderer(),
        &catalog.dir,
    );
    let radius = config.graphics.view_distance.min(shot.distance);
    let mut events = sim.stream_all(radius.min(500.0));
    if let Some(at) = shot.at {
        sim.jump(at);
        events.extend(sim.stream_all(500.0));
    }
    if let Some(t) = shot.trouble {
        sim.ops.plan_incident(sim.time + 60.0, t);
    }
    let mut devices = Devices::new(&sim);
    view.rig.field_of_view = config.graphics.field_of_view;
    view.rig
        .select(shot.camera, &crate::view::subject(&sim, 1.0));
    if let Some(r) = &mut ride {
        r.follow(&sim, 1.0, &mut view.rig, 0.0);
    }
    // Riders need the benches before they come to the stop.
    view.update(&sim, &devices, 1.0, 1.0, std::mem::take(&mut events));
    view.finish(&sim);
    sim.riders.set_fixtures(view.fixtures().unwrap_or_default());
    sim.set_doors(view.doors());
    let steps = (shot.after / rtd_physics::DT) as u64;
    for i in 0..steps {
        sim.step();
        if i % 60 == 0 {
            events.extend(sim.stream_all(400.0));
        }
    }
    // One tick fills the streets with the rest of the fleet.
    for _ in 0..24 {
        sim.step();
    }
    events.extend(sim.stream_all(radius));
    println!("simulated in {:.1} s", began.elapsed().as_secs_f64());
    let gpu = view.renderer.gpu().clone();
    let capture = Capture::new(&gpu, shot.width, shot.height);
    let status = sim.ops.status();
    for _ in 0..60 {
        devices.update(&mut sim, &status, &[], 0.1);
    }
    view.update(&sim, &devices, 1.0, 1.0, events);
    view.rig
        .select(shot.camera, &crate::view::subject(&sim, 1.0));
    if let Some(r) = &mut ride {
        r.follow(&sim, 1.0, &mut view.rig, 0.0);
    }
    view.rig.face(shot.look);
    let (at, facing) = sim.poses(1.0)[0];
    let back = facing * DVec3::NEG_X;
    if shot.walking.is_some() {
        let (left, up, _) = shot.look;
        let eyes = at + facing * DVec3::new(1.5, -2.6, 1.65);
        let yaw = back.y.atan2(back.x) as f32 + left.to_radians();
        view.rig.mode = Mode::Free;
        view.rig.free = (eyes, yaw, up.to_radians());
    }
    view.finish(&sim);
    view.update(&sim, &devices, 1.0, 1.0, Vec::new());
    view.renderer.flush_uploads();
    // From here on, time stands still unless the vehicle moves.
    let mut frame = std::time::Duration::ZERO;
    // Upscaling gathers detail over many frames, all at one resolution.
    let mut settings = view.renderer.settings().clone();
    let budget = if shot.strain {
        settings.frame_budget
    } else {
        0.0
    };
    settings.frame_budget = budget;
    let frames = if settings.render_scale < 1.0 {
        shot.frames.max(32)
    } else {
        shot.frames
    };
    view.renderer.set_settings(settings);
    for i in 1..=frames {
        let mut events = Vec::new();
        let mut dt = STILL;
        if shot.moving {
            dt = 1.0 / 60.0;
            if shot.strain {
                let share = if i <= SLOW { 1.5 } else { 0.4 };
                view.renderer.pretend(budget * share);
            }
            for _ in 0..(f64::from(dt) / rtd_physics::DT).round() as u32 {
                sim.step();
            }
            let status = sim.ops.status();
            devices.update(&mut sim, &status, &[], f64::from(dt));
            if i % 60 == 0 {
                events = sim.stream_all(radius);
            }
            view.rig.turn((shot.turning * dt).to_radians(), 0.0);
            if let Some(speed) = shot.walking {
                view.rig.free.0 += back * speed * f64::from(dt);
            }
            if let Some(r) = &mut ride {
                r.step(&mut sim, glam::Vec2::ZERO, view.rig.turned(), dt);
                r.follow(&sim, 1.0, &mut view.rig, dt);
            }
        }
        let start = Instant::now();
        view.update(&sim, &devices, 1.0, dt, events);
        sim.set_doors(view.doors());
        frame = start.elapsed();
        let camera = view.camera(&sim, 1.0);
        view.render(&camera, 0.016, capture.target(), |_| {});
        if shot.moving && i + shot.written > frames {
            let stem = shot.path.file_stem().unwrap_or_default();
            let name = format!("{}-{i}.png", stem.to_string_lossy());
            capture.save_png(&gpu, &shot.path.with_file_name(name))?;
        }
    }
    if !shot.moving {
        capture.save_png(&gpu, &shot.path)?;
    }
    if shot.costs {
        // Mirrors and shadows take turns, so one frame does not tell all.
        const FRAMES: u32 = 8;
        let mut costs = Vec::new();
        view.renderer.set_counting(true);
        for _ in 0..FRAMES {
            view.update(&sim, &devices, 1.0, STILL, Vec::new());
            let camera = view.camera(&sim, 1.0);
            view.render(&camera, 0.016, capture.target(), |_| {});
            costs.extend(view.renderer.costs(&view.scene));
        }
        print_costs(&costs, FRAMES);
        print_memory(&view);
        print_work(&view, shot.width * shot.height);
    }
    let s = view.renderer.stats();
    println!(
        "{}: {} instances, {} draws, {} triangles, {:.0} MB, scene update {:.2} ms, {:.1} s",
        shot.path.display(),
        s.instances,
        s.draws,
        s.triangles,
        s.scene_bytes as f64 / 1e6,
        frame.as_secs_f64() * 1e3,
        began.elapsed().as_secs_f64(),
    );
    Ok(())
}

/// Megabytes on the graphics card by name, and those in main memory.
pub fn print_memory(view: &View) {
    let s = view.renderer.stats();
    println!("\n{} lights, {} in the fullest cell", s.lights, s.crowd);
    let card = view.renderer.memory();
    let mb = |bytes: u64| bytes as f64 / 1e6;
    println!("\n{:<32}{:>8}{:>8}", "megabytes", "held", "spare");
    let total = Memory {
        name: "total".into(),
        bytes: card.iter().map(|m| m.bytes).sum(),
        spare: card.iter().map(|m| m.spare).sum(),
    };
    for m in card.iter().chain([&total]) {
        println!("{:<32}{:>8.0}{:>8.0}", m.name, mb(m.bytes), mb(m.spare));
    }
    if !view.renderer.uploader().compresses() {
        println!(
            "Images are uncompressed here, unlike on a graphics card.  Add \
             --compress-textures to measure what a card holds."
        );
    }
    println!("\nMegabytes of meshes:");
    let mut meshes: Vec<_> = view.renderer.mesh_memory(&view.scene).into_iter().collect();
    meshes.sort_by_key(|m| std::cmp::Reverse(m.1));
    for (label, bytes) in meshes {
        println!("{label:<32}{:>8.0}", mb(bytes));
    }
}

/// Milliseconds, thousands of vertices and triangles, and pixels shaded per
/// pixel of the picture, by pass.
fn print_work(view: &View, pixels: u32) {
    println!(
        "\n{:<16}{:>8}{:>10}{:>10}{:>8}",
        "pass", "ms", "k vertex", "k tri", "shaded"
    );
    let work: HashMap<_, _> = view.renderer.work().iter().copied().collect();
    for (name, ms) in view.renderer.timings() {
        let w = work.get(name).copied().unwrap_or_default();
        println!(
            "{name:<16}{ms:>8.2}{:>10}{:>10}{:>8.2}",
            w.vertices / 1000,
            w.triangles / 1000,
            w.pixels as f64 / f64::from(pixels),
        );
    }
}

/// Draws and thousands of triangles per frame by source and view, and the
/// largest meshes.
pub fn print_costs(costs: &[Cost], frames: u32) {
    let mut views: Vec<&str> = costs.iter().map(|c| c.view).collect();
    views.dedup();
    let mut seen = std::collections::HashSet::new();
    views.retain(|v| seen.insert(*v));
    let mut table: BTreeMap<&str, BTreeMap<&str, (u32, u64)>> = BTreeMap::new();
    for c in costs {
        for (row, column) in [
            (c.label, c.view),
            (c.label, "all"),
            ("total", c.view),
            ("total", "all"),
        ] {
            let cell = table.entry(row).or_default().entry(column).or_default();
            cell.0 += c.draws;
            cell.1 += c.triangles;
        }
    }
    views.push("all");
    print!("{:<20}", "draws / k triangles");
    for v in &views {
        print!("{v:>14}");
    }
    println!();
    let mut rows: Vec<_> = table.iter().collect();
    rows.sort_by_key(|(_, r)| r["all"].1);
    for (label, row) in rows.iter().rev() {
        print!("{label:<20}");
        for v in &views {
            let (draws, triangles) = row.get(v).copied().unwrap_or_default();
            let k = triangles / 1000 / u64::from(frames);
            print!("{:>14}", format!("{} / {k}", draws / frames));
        }
        println!();
    }
    let mut meshes: BTreeMap<_, (u32, u32, u64)> = BTreeMap::new();
    for c in costs {
        let key = (c.label, c.view, format!("{:?}", c.mesh), c.level);
        let sum = meshes.entry(key).or_default();
        sum.0 += c.instances;
        sum.1 += c.draws;
        sum.2 += c.triangles;
    }
    let mut meshes: Vec<_> = meshes.into_iter().collect();
    meshes.sort_by_key(|(_, sum)| std::cmp::Reverse(sum.2));
    println!("\nLargest, on average over {frames} frames:");
    let mean = |n: f64| n / f64::from(frames);
    for ((label, view, mesh, level), (times, draws, triangles)) in meshes.iter().take(60) {
        println!(
            "{label:<20}{view:>14}  {mesh} level {level}: {:.1} times, {:.1} draws, {:.1} k triangles",
            mean(f64::from(*times)),
            mean(f64::from(*draws)),
            mean(*triangles as f64) / 1000.0,
        );
    }
}

/// Draws a screen of the game after `after` seconds of play, with the computer
/// at the wheel.
#[allow(clippy::too_many_arguments)]
pub fn screen(
    config: Config,
    dir: PathBuf,
    work: &WorkArgs,
    name: &str,
    path: &Path,
    (width, height): (u32, u32),
    after: f64,
    costs: bool,
    at: Option<f64>,
    seat: Option<Near>,
    look: (f32, f32, f32),
) -> Result<()> {
    crate::files::protect();
    let catalog = catalog(&dir)?;
    let job = work.job(&catalog)?;
    drop(catalog);
    let mut game = Game::new(Gpu::headless(&config.flags.gpu)?, config, dir);
    let gpu = game.gpu();
    let capture = Capture::new(&gpu, width, height);
    let frame = |game: &mut Game, dt: f64| {
        let raw = egui::RawInput::default();
        game.frame(dt, raw, glam::Vec2::ZERO, capture.target());
    };
    game.open(name, &work.route, Some(job))?;
    // The city behind the menu starts with the first frame.
    frame(&mut game, 0.02);
    while game.busy() || game.arranging() {
        frame(&mut game, 0.02);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    if name.starts_with("ride-") || name == "ride" {
        if let Some(s) = seat {
            game.take_seat(s);
        }
        trial::pose(&mut game, name, after, at)?;
        if name == "ride" {
            game.view_mut().rig.face(look);
        }
    } else if let Some(p) = game.play_mut() {
        p.sim.autopilot = Some(Box::new(Autopilot::taking_over(&p.sim)));
        // Drawing every frame would take too long in software.
        let mut events = Vec::new();
        for _ in 0..(after / 0.1) as u64 {
            for _ in 0..12 {
                p.sim.step();
            }
            events.extend(p.sim.stream(None, 800.0));
        }
        events.extend(p.sim.stream_all(800.0));
        p.sim.autopilot = None;
        p.panel = match name {
            "terminal" => Panel::Terminal,
            "riders" => Panel::Riders,
            "duties" => Panel::Duties,
            _ => Panel::None,
        };
        if matches!(name, "walk" | "bags") {
            p.sim.controls.parking_brake = true;
            p.sim.controls.doors_open.fill(true);
            for _ in 0..360 {
                p.sim.step();
            }
            if let Some(why) = p.sim.walk() {
                println!("the operator stays seated: {why}");
            }
        }
        if name == "bags" {
            p.sim.controls.doors_open.fill(false);
            for i in curb_bays(&p.sim.spec).collect::<Vec<_>>() {
                p.sim.controls.luggage_doors_open[i] = true;
            }
            for _ in 0..60_000 {
                p.sim.step();
                if p.sim.stand_by_bags() {
                    break;
                }
            }
            p.sim.use_target();
            for _ in 0..3000 {
                p.sim.step();
                // The rest of the picture takes about three seconds more.
                let a = p.sim.riders.attendant(PLAYER);
                if a.is_some_and(|a| a.load.is_some() && a.activity.kind == ActivityKind::Walk) {
                    break;
                }
            }
        }
        if let Some(stage) = name.strip_prefix("ticket-") {
            events.extend(await_ticket(p, stage == "unhappy")?);
        }
        game.load(events);
        game.view_mut().renderer.flush_uploads();
    }
    if let (Some(show), view) = game.show_mut() {
        show.advance(view, 5.0);
    }
    // Long steps let the exposure settle.
    for _ in 0..6 {
        frame(&mut game, 0.5);
    }
    if let Some(stage) = name.strip_prefix("ticket-") {
        let passes = |p: &mut Play, seconds: f64| {
            let status = p.sim.ops.status();
            for _ in 0..(seconds / 0.05) as u64 {
                for _ in 0..6 {
                    p.sim.step();
                }
                p.devices.update(&mut p.sim, &status, &[], 0.05);
            }
        };
        let p = game.play_mut().context("no shift")?;
        let ticket = p.sim.riders.awaiting_ticket(PLAYER).map(|a| a.ticket);
        let bought = ticket.context("nobody waits for a ticket")?;
        let beside = match stage {
            "aisle" => Some(glam::Vec3::new(-0.80, -0.50, 0.38)),
            "front" => Some(glam::Vec3::new(0.15, 0.75, 0.55)),
            _ => None,
        };
        if let Some(from) = beside {
            // Close to the printer, from the aisle or from the dash.
            let sim = &p.sim;
            let slot = sim.cabins[0].printer.context("no printer")?;
            let (at, turn) = sim.poses(1.0)[0];
            let eye = at + turn * (slot + from).as_dvec3();
            let look = turn * -from.as_dvec3().normalize();
            let rig = &mut game.view_mut().rig;
            rig.mode = Mode::Free;
            rig.free = (eye, look.y.atan2(look.x) as f32, look.z.asin() as f32);
        } else if stage != "request" {
            game.view_mut().rig.turn(-0.95, -0.35);
        }
        let p = game.play_mut().context("no shift")?;
        // Discount passes disappoint whoever paid the whole fare.
        let (ticket, seconds) = match stage {
            "printer" => (Some(bought), 1.6),
            "reach" | "aisle" | "front" => (Some(bought), 2.15),
            "taken" => (Some(bought), 2.5),
            "unhappy" => (Some(Ticket::DiscountThreeHour), 3.7),
            _ => (None, 0.0),
        };
        if stage == "screen" {
            p.panel = Panel::Terminal;
            passes(p, 0.2);
            p.devices.open_print();
            passes(p, 0.2);
        }
        if let Some(ticket) = ticket {
            p.devices.print(ticket);
            passes(p, 1.5);
            // The rest needs frames, in which people move.
            game.load(Vec::new());
            for _ in 0..((seconds - 1.5) / 0.05_f64).round() as u32 {
                frame(&mut game, 0.05);
            }
        }
    }
    // People who came into view get dressed.
    game.load(Vec::new());
    frame(&mut game, 0.02);
    game.view_mut().renderer.flush_uploads();
    match name {
        "pause" => game.pause(),
        "debrief" => game.finish_shift(),
        _ => {}
    }
    for _ in 0..3 {
        frame(&mut game, 0.02);
    }
    if costs {
        print_memory(game.view_mut());
    }
    capture.save_png(&gpu, path)?;
    println!("{}", path.display());
    Ok(())
}

/// Lets time pass until a rider asks for a ticket, or `full` fare went into
/// the farebox.
fn await_ticket(p: &mut Play, full: bool) -> Result<Vec<rtd_world::TileEvent>> {
    let mut events = Vec::new();
    let mut driver = Some(Box::new(Autopilot::taking_over(&p.sim)));
    let end = p.sim.time + 3600.0;
    while p.sim.time < end {
        p.sim.autopilot = driver.take();
        for _ in 0..12 {
            p.sim.step();
        }
        events.extend(p.sim.stream(None, 800.0));
        driver = p.sim.autopilot.take();
        // The computer would print before most riders ask.
        while let Some(a) = p.sim.riders.awaiting_ticket(PLAYER)
            && a.paid
            && a.waited < 12.0
            && (!full || a.ticket == Ticket::ThreeHour)
        {
            if a.asked {
                events.extend(p.sim.stream_all(800.0));
                return Ok(events);
            }
            p.sim.step();
        }
    }
    bail!("nobody asked for a ticket within an hour")
}

/// Drives the work without pictures, and reports how the driving went.
/// Stops early after `limit` seconds, unless 0.
pub fn autopilot(
    catalog: &Catalog,
    work: &WorkArgs,
    trips: usize,
    at: Option<f64>,
    trouble: Option<Kind>,
    limit: f64,
    verbose: bool,
) -> Result<()> {
    let job = work.job(catalog)?;
    let world = load_world(&catalog.dir);
    let realism = Realism {
        incidents: 0.0,
        ridership: 1.0,
        traffic: 1.0,
    };
    let mut sim = Sim::new(catalog, world, job, realism, true)?;
    sim.riders.settings.rates.mobility_aids = work.mobility_aids;
    let plan = sim.trip_plan().context("no trip")?;
    println!(
        "{} to {}, {} stops, {:.1} km, {} {}",
        plan.route,
        plan.headsign,
        plan.stops.len(),
        plan.path_dist.last().copied().unwrap_or(0.0) / 1000.0,
        sim.ops.piece().vehicle.number,
        sim.spec.name,
    );
    let last = sim.trip().unwrap_or(0) + trips - 1;
    let last = last.min(sim.ops.trip_count() - 1);
    // A whole shift also drives a late bus back to the garage.
    let spare = if work.report { 4.0 } else { 1.0 } * 3600.0;
    let end = f64::from(sim.ops.trip_plan(last).end().0) + spare;
    let start = Instant::now();
    let (mut stepping, mut worst) = (0.0f64, 0.0f64);
    let mut steps = 0u64;
    let clock = |t: f64| ServiceTime(t as i32);
    if let Some(at) = at {
        sim.jump(at);
    }
    if let Some(t) = trouble {
        sim.ops.plan_incident(sim.time + 60.0, t);
    }
    sim.stream_all(400.0);
    let began = sim.time;
    let mut departures: Vec<f64> = Vec::new();
    // On, and off.
    let mut wheelchairs = [0; 2];
    // By reason, how many stayed behind, and how many of them with a place free.
    let mut stayed: BTreeMap<String, [usize; 2]> = BTreeMap::new();
    while sim.time < end && !sim.complete() {
        sim.stream_all(400.0);
        let before = sim.costs;
        let frame = Instant::now();
        for _ in 0..12 {
            sim.step();
        }
        // Holds what riders did in the last of these steps, a whole tick.
        for e in &sim.heard {
            let rider = sim.riders.rider(e.rider);
            if rider.is_none_or(|r| !r.person.wheeled()) {
                continue;
            }
            tracing::debug!("Wheelchair at {:.0} s: {:?}", sim.time - began, e.kind);
            match e.kind {
                EventKind::Boarded { .. } => wheelchairs[0] += 1,
                EventKind::Alighted { .. } => wheelchairs[1] += 1,
                EventKind::LeftBehind { reason, .. } => {
                    let n = stayed.entry(format!("{reason:?}")).or_default();
                    n[0] += 1;
                    n[1] += usize::from(sim.riders.free_areas(PLAYER) > 0);
                }
                _ => {}
            }
        }
        let cost = frame.elapsed().as_secs_f64();
        if cost > 0.03 {
            let parts: Vec<_> = PARTS
                .iter()
                .zip(sim.costs.0.iter().zip(before.0))
                .map(|(n, (a, b))| (n, ((a - b) * 1e3).round()))
                .filter(|p| p.1 > 3.0)
                .collect();
            tracing::debug!("{} took {:.0} ms: {parts:?}", clock(sim.time), cost * 1e3);
        }
        stepping += cost;
        worst = worst.max(cost);
        steps += 12;
        for n in sim.notices.drain(..) {
            if let NoticeKind::Departed { deviation, .. } = n.kind {
                departures.push(deviation);
            }
            let loud = matches!(
                n.kind,
                NoticeKind::Violation(_)
                    | NoticeKind::Phase(_)
                    | NoticeKind::LeftRoute
                    | NoticeKind::Rejoined
                    | NoticeKind::Passed { .. }
                    | NoticeKind::Refused
            );
            // A violation says the same again once over.
            let warning = matches!(n.kind, NoticeKind::Warning { .. });
            if verbose && !warning || loud {
                println!("{}  {}", clock(n.time), n.text);
            }
        }
        let done = match sim.ops.phase() {
            Phase::Layover { trip } | Phase::InService { trip } => trip > last,
            Phase::PullIn | Phase::PostTrip | Phase::HandOver => !work.report,
            _ => false,
        };
        if done || limit > 0.0 && sim.time - began > limit {
            break;
        }
    }
    let real = start.elapsed().as_secs_f64();
    sim.ops.close();
    let r = &sim
        .autopilot
        .as_ref()
        .context("the autopilot is off")?
        .record;
    let n = departures.len().max(1) as f64;
    let on_time = departures
        .iter()
        .filter(|d| (-60.0..=300.0).contains(*d))
        .count();
    println!(
        "\nDrove {:.1} km in {}, {:.0} times faster than real time",
        r.meters / 1000.0,
        clock(sim.time - began),
        (sim.time - began) / real
    );
    println!(
        "Adherence: {} departures, {:.0}% on time, mean {:+.0} s, final {:+.0} s",
        departures.len(),
        on_time as f64 / n * 100.0,
        departures.iter().sum::<f64>() / n,
        departures.last().copied().unwrap_or(0.0)
    );
    println!(
        "Smoothness: brake {:.2}, start {:.2}, side {:.2} m/s²; jerk {:.2} RMS, {:.1} peak m/s³; \
         {} harsh events",
        r.hardest_brake,
        r.hardest_start,
        r.hardest_turn,
        r.jerk(),
        r.worst_jerk,
        sim.harsh
    );
    let mean = |v: &[f64]| {
        let v: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
        (v.iter().sum::<f64>() / v.len().max(1) as f64, v.len())
    };
    let (error, _) = mean(&r.stop_errors);
    let (gap, measured) = mean(&r.curb_gaps);
    let (rear, _) = mean(&r.rear_gaps);
    println!(
        "Stops: {} served, {error:.2} m from the mark, {gap:.2} m from the curb ({measured} measured), \
         drive wheels {rear:.2} m",
        r.served
    );
    println!(
        "Line: at most {:.2} m off at {:.0} m; longest stall {:.0} s",
        r.farthest_aside, r.farthest_at, r.longest_stall
    );
    println!(
        "Cost: {:.1} µs per physics step; worst 0.1 s took {:.2} ms",
        stepping / steps.max(1) as f64 * 1e6,
        worst * 1e3
    );
    let parts = PARTS.iter().zip(sim.costs.0);
    let parts = parts.map(|(name, s)| format!("{name} {:.0}", s / steps.max(1) as f64 * 1e6));
    println!("  of which {}", parts.collect::<Vec<_>>().join(", "));
    let d = sim.ops.debrief(&Career::default());
    println!(
        "Boarded {}",
        d.trips.iter().map(|t| t.tally.boarded).sum::<u32>()
    );
    let [on, off] = wheelchairs;
    let stayed = (stayed.iter())
        .map(|(why, [n, free])| format!("; {n} left behind, {why}, {free} with a place free"));
    println!(
        "Wheelchairs: {on} on, {off} off{}",
        stayed.collect::<String>()
    );
    let r = sim.printer.record;
    let taken = r.taken.max(1);
    println!(
        "Tickets: {} payers with cash or tickets; {} asked, {} declined; {} printed, {} taken, \
         {} returned, {} wasted, {} forgotten; {:.1} s at the farebox for each",
        r.payers,
        r.requested,
        r.declined,
        r.printed,
        r.taken,
        r.returned,
        r.voided,
        r.forgotten,
        r.waits / f64::from(taken),
    );
    let coverage = sim.ops.ledger.coverage.iter();
    let coverage = coverage.map(|(id, c)| format!("{id} {}/{}", c.complied, c.checks));
    println!("Rules: {}", coverage.collect::<Vec<_>>().join(", "));
    let findings: Vec<_> = sim
        .ops
        .ledger
        .findings
        .iter()
        .filter(|f| f.counts())
        .collect();
    println!("Findings: {}", findings.len());
    for f in findings {
        println!("  {}  {}", clock(f.start), f.summary());
    }
    ensure!(
        departures.len() > 1 || limit > 0.0,
        "the bus never got going"
    );
    Ok(())
}
