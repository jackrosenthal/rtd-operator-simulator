//! Screens, and the way from the menu to a shift and back.  Knows no window:
//! the caller brings input and a target to draw on.

mod race;
mod yard;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use egui::RawInput;
use jiff::civil::Date;
use rtd_ops::career::Career;
use rtd_ops::debrief::Debrief;
use rtd_ops::output::Phase;
use rtd_render::{Capture, Gpu, Target};
use rtd_world::World;

use crate::config::{Config, Preset};
use crate::data::{Catalog, Missing, Pending, load_world};
use crate::explore::{Explore, Plan};
use crate::files;
use crate::headless::today;
use crate::input::{Command, Input};
use crate::job::Job;
use crate::play::{Ask, Play};
use crate::race::BusRace;
use crate::ride::Wish;
use crate::ride::trial::Near;
use crate::save::{Saved, merge};
use crate::scenario;
use crate::show::garage::Garage;
use crate::show::still::Still;
use crate::show::{Look, Show, Streets};
use crate::sim::{Realism, Sim};
use crate::sound::Sounds;
use crate::training::lessons::{Craft, LESSONS, Lesson};
use crate::training::menu::{self, Paused};
use crate::training::panel::Choice;
use crate::ui::explore::{self, MenuChoice, StartPage, StillChoice};
use crate::ui::paint::Painter;
use crate::ui::pick::PickScreen;
use crate::ui::poster::{self, Poster};
use crate::ui::screens::{self, ExtrasChoice, PauseChoice, Scenic, TitleChoice};
use crate::ui::settings::SettingsScreen;
use crate::ui::thumbs::Thumbs;
use crate::ui::work::{Outcome, WorkScreen};
use crate::ui::{overlay, ride, theme};
use crate::view::camera::Mode;
use crate::view::{View, subject};

enum Screen {
    Title,
    Missing(Missing),
    Work,
    /// Picks a vehicle for the work.
    Pick,
    Suggested,
    Extras,
    /// Chooses where and when to fly the drone.
    Explore,
    /// In the air, or on the way there.
    Flight,
    FlightMenu,
    Race,
    /// Picks a trip to ride along on.
    Ride,
    Career,
    Settings,
    Loading(Loading),
    Play,
    Pause,
    PauseSettings,
    /// Offers the training on the first start.
    Welcome,
    /// Picks what to learn to drive.
    Learn,
    Lessons(Craft),
    Debrief(Box<Debrief>),
}

struct Loading {
    title: String,
    detail: String,
    sim: Option<Pending<Result<Sim>>>,
    earlier: Option<rtd_ops::career::ShiftRecord>,
    /// How many streets were on the way, and when that last changed.
    waited: Option<(usize, std::time::Instant)>,
    lesson: Option<usize>,
    /// The player gets on as a rider.
    rides: bool,
    /// Frames left to draw behind the loading screen, once all is there.
    unseen: Option<u32>,
}

/// Frames until the exposure and the sharpness of a new picture settle.
const UNSEEN: u32 = 12;

pub struct Game {
    pub config: Config,
    pub input: Input,
    pub ctx: egui::Context,
    painter: Painter,
    dir: PathBuf,
    booting: Option<Pending<Result<Catalog>>>,
    /// Until a show or a shift takes the streets.
    streets: Option<Pending<Option<World>>>,
    catalog: Option<Arc<Catalog>>,
    /// The city behind the title.
    show: Option<Show>,
    still: Option<Still>,
    pub explore: Explore,
    poster: Poster,
    /// Nobody uses the window.
    pub idle: bool,
    screen: Screen,
    work: Option<WorkScreen>,
    pick: Option<PickScreen>,
    /// Where the player picks the vehicle.
    garage: Option<Garage>,
    /// Pictures for the choice of what to learn.
    thumbs: Thumbs,
    race: Option<BusRace>,
    rides: Option<WorkScreen>,
    settings: SettingsScreen,
    career: Career,
    saved: Option<Saved>,
    view: View,
    play: Option<Play>,
    /// Seconds since the vehicle last moved, or since memory was last tidied.
    stood: f64,
    sounds: Sounds,
    today: Date,
    overlay: overlay::Overlay,
    /// A failure to show on the title screen.
    trouble: Option<String>,
    pub quit: bool,
    pub want_screenshot: bool,
    /// Whether frames show the world behind the interface.
    pub draw_world: bool,
}

/// Starts to load the schedule and the streets.
fn boot(dir: &Path) -> (Pending<Result<Catalog>>, Pending<Option<World>>) {
    let (a, b) = (dir.to_owned(), dir.to_owned());
    (
        Pending::spawn(move || Catalog::load(&a)),
        Pending::spawn(move || load_world(&b)),
    )
}

impl Game {
    pub fn new(gpu: Gpu, config: Config, dir: PathBuf) -> Self {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let career = Career::load(&files::career(&config.flags.folder)).unwrap_or_else(|e| {
            tracing::warn!("starting a new career record: {e:#}");
            Career::default()
        });
        let saved = Saved::load(&config.flags.folder);
        // Both take seconds, as the renderer does.
        let (booting, streets) = boot(&dir);
        Self {
            settings: SettingsScreen::new(gpu.adapters()),
            view: View::new(gpu, config.graphics.renderer(), &dir),
            sounds: Sounds::new(&dir, &config.sound),
            input: Input::new(),
            painter: Painter::default(),
            ctx,
            config,
            booting: Some(booting),
            streets: Some(streets),
            catalog: None,
            show: None,
            still: None,
            explore: Explore::default(),
            poster: Poster::default(),
            idle: false,
            screen: Screen::Title,
            work: None,
            pick: None,
            garage: None,
            thumbs: Thumbs::default(),
            race: None,
            rides: None,
            career,
            saved,
            play: None,
            stood: 0.0,
            today: today(),
            overlay: overlay::Overlay::default(),
            trouble: None,
            quit: false,
            want_screenshot: false,
            draw_world: true,
            dir,
        }
    }

    pub fn gpu(&self) -> Gpu {
        self.view.renderer.gpu().clone()
    }

    fn reboot(&mut self) {
        let (booting, streets) = boot(&self.dir);
        self.booting = Some(booting);
        self.streets = Some(streets);
        self.screen = Screen::Title;
    }

    /// The pointer should disappear and move the view.
    pub fn grabs_pointer(&self) -> bool {
        self.flying()
            || matches!(self.screen, Screen::Play)
                && self
                    .play
                    .as_ref()
                    .is_some_and(|p| p.panel == crate::ui::hud::Panel::None)
    }

    pub fn playing(&self) -> bool {
        matches!(self.screen, Screen::Play)
    }

    /// Whether the player flies the drone.
    pub fn flying(&self) -> bool {
        matches!(self.screen, Screen::Flight) && !self.explore.loading()
    }

    /// For headless captures: opens a screen by name.
    pub fn open(&mut self, name: &str, route: &str, job: Option<Job>) -> Result<()> {
        while self.catalog.is_none() {
            anyhow::ensure!(!matches!(self.screen, Screen::Missing(_)), "no data packs");
            self.poll();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        self.screen = match name {
            "title" => Screen::Title,
            "work" => {
                if let Some(c) = self.catalog.clone() {
                    let mut w = WorkScreen::new(&c, self.today);
                    w.preselect(&c, route, rtd_core::time::ServiceTime::hms(8, 0, 0));
                    self.work = Some(w);
                }
                Screen::Work
            }
            "pick" => {
                let job = job.ok_or_else(|| anyhow::anyhow!("no work"))?;
                let (kind, livery) = (job.spec, job.livery.clone());
                let screen = self.offer(job);
                if let (Some(p), Some(k), Some(c)) = (&mut self.pick, kind, &self.catalog) {
                    let id = &c.schedule.curated.specs[k.0 as usize].id;
                    p.choose(id, livery.as_deref());
                }
                screen.ok_or_else(|| anyhow::anyhow!("no vehicle has a model"))?
            }
            "suggested" => Screen::Suggested,
            "extras" => Screen::Extras,
            "explore" | "flight" => {
                let plan = self.start_page().map(|p| p.plan());
                if let Some(plan) = plan.filter(|_| name == "flight") {
                    self.fly_to(plan);
                    return Ok(());
                }
                Screen::Explore
            }
            "race" => self.offer_race().unwrap_or(Screen::Title),
            "career" => Screen::Career,
            "settings" => Screen::Settings,
            "controls" => {
                self.settings.tab = crate::ui::settings::Tab::Controls;
                Screen::Settings
            }
            "missing" => Screen::Missing(Missing::new(
                &self.dir.join("nowhere"),
                &anyhow::anyhow!("no such file"),
            )),
            "play" | "walk" | "bags" | "pause" | "terminal" | "riders" | "duties" | "debrief"
            | "ticket-request" | "ticket-screen" | "ticket-printer" | "ticket-reach"
            | "ticket-aisle" | "ticket-front" | "ticket-taken" | "ticket-unhappy" => {
                let job = job.ok_or_else(|| anyhow::anyhow!("no work"))?;
                self.start(job, None, None);
                return Ok(());
            }
            "ride" | "ride-off" | "ride-end" => {
                self.ride(job.ok_or_else(|| anyhow::anyhow!("no trip"))?);
                return Ok(());
            }
            "rides" => {
                if let Some(c) = self.catalog.clone() {
                    let mut w = WorkScreen::ride(&c, self.today);
                    w.preselect(&c, route, rtd_core::time::ServiceTime::hms(8, 0, 0));
                    self.rides = Some(w);
                }
                Screen::Ride
            }
            "welcome" => Screen::Welcome,
            "learn" => Screen::Learn,
            "lessons" => Screen::Lessons(Craft::Bus),
            "lessons-light-rail" => Screen::Lessons(Craft::LightRail),
            "lessons-commuter-rail" => Screen::Lessons(Craft::CommuterRail),
            _ => anyhow::bail!("no screen is named {name}"),
        };
        Ok(())
    }

    pub fn catalog(&self) -> Option<Arc<Catalog>> {
        self.catalog.clone()
    }

    pub fn lacks_packs(&self) -> bool {
        matches!(self.screen, Screen::Missing(_))
    }

    /// What the last frame took, in milliseconds.
    pub fn last_frame(&self) -> overlay::Frame {
        self.overlay.last()
    }

    /// Shows a problem on the title screen.
    pub fn warn(&mut self, text: &str) {
        tracing::warn!("{text}");
        self.trouble = Some(text.to_owned());
    }

    /// Frames per second worth drawing now, or 0 without a limit.
    pub fn frame_limit(&self) -> u32 {
        let limit = self.config.graphics.frame_limit;
        let smooth = !matches!(self.config.graphics.preset, Preset::Low | Preset::Medium);
        match self.screen {
            Screen::Play | Screen::Loading(_) | Screen::Flight => limit,
            Screen::Race if self.race.as_ref().is_some_and(|r| r.arena.is_some()) => limit,
            _ if smooth && self.scenic() && self.show.as_ref().is_some_and(|s| !s.resting()) => {
                if limit == 0 {
                    60
                } else {
                    limit.min(60)
                }
            }
            Screen::Pick if self.garage.as_ref().is_some_and(Garage::moving) => {
                if limit == 0 {
                    60
                } else {
                    limit.min(60)
                }
            }
            _ if limit == 0 => 30,
            _ => limit.min(30),
        }
    }

    pub fn play_mut(&mut self) -> Option<&mut Play> {
        self.play.as_mut()
    }

    /// For headless captures, which stream tiles apart from frames.  Waits
    /// until everything in view is ready to draw.
    pub fn load(&mut self, events: Vec<rtd_world::TileEvent>) {
        if let Some(p) = &self.play {
            self.view.load(&p.sim, 0.02, events);
            self.view.finish(&p.sim);
        }
    }

    /// Seats a rider anew, for headless captures.
    pub fn take_seat(&mut self, seat: Near) {
        if let Some(p) = &mut self.play {
            let seat = seat.seat(&p.sim);
            p.board(seat, &mut self.view);
        }
    }

    pub fn look_from(&mut self, mode: Mode) {
        if let Some(p) = &self.play {
            self.view.rig.select(mode, &subject(&p.sim, 1.0));
        }
    }

    pub fn camera(&self) -> Option<rtd_render::Camera> {
        self.play.as_ref().map(|p| self.view.camera(&p.sim, p.f))
    }

    pub fn view_mut(&mut self) -> &mut View {
        &mut self.view
    }

    pub fn pause(&mut self) {
        if self.playing() {
            if let Some(p) = &self.play {
                p.save(&self.config.flags.folder);
            }
            self.sounds.set_paused(true);
            self.screen = Screen::Pause;
        } else if self.flying() {
            self.sounds.set_paused(true);
            self.screen = Screen::FlightMenu;
        }
        // Others would not wait.
        if let Some(r) = self.race.as_mut().filter(|r| r.alone()) {
            r.pause(true);
        }
    }

    pub fn finish_shift(&mut self) {
        self.sounds.set_paused(true);
        let Some(p) = &mut self.play else {
            self.screen = Screen::Title;
            return;
        };
        if p.ride.is_some() {
            self.screen = Screen::Title;
            return;
        }
        if p.practice {
            self.screen = Screen::Learn;
            return;
        }
        if p.sim.free() {
            self.screen = Screen::Title;
            return;
        }
        p.sim.ops.close();
        let mut d = p.sim.ops.debrief(&self.career);
        d.record = merge(p.earlier.as_ref(), d.record);
        if d.record.departures > 0 || !d.record.charges.is_empty() {
            self.career.shifts.push(d.record.clone());
            if !crate::files::protected()
                && let Err(e) = self.career.save(&files::career(&self.config.flags.folder))
            {
                tracing::warn!("the career was not saved: {e:#}");
            }
        }
        Saved::delete(&self.config.flags.folder);
        self.saved = None;
        self.screen = Screen::Debrief(Box::new(d));
    }

    pub fn start(
        &mut self,
        job: Job,
        earlier: Option<rtd_ops::career::ShiftRecord>,
        lesson: Option<usize>,
    ) {
        self.begin(job, earlier, lesson, false);
    }

    /// Loads a trip, and lets the player get on as a rider.
    pub fn ride(&mut self, job: Job) {
        self.begin(job, None, None, true);
    }

    fn begin(
        &mut self,
        job: Job,
        earlier: Option<rtd_ops::career::ShiftRecord>,
        lesson: Option<usize>,
        rides: bool,
    ) {
        let Some(catalog) = self.catalog.clone() else {
            return;
        };
        let net = &catalog.schedule.net;
        let trip = catalog.schedule.day(job.date);
        let detail = trip
            .find(job.block, job.block_date)
            .map(|v| {
                let t = &net.trips[trip.vehicle(v).trips[job.trip].ix()];
                let p = &net.patterns[t.pattern.ix()];
                let r = &net.routes[p.route.ix()];
                format!("Route {} to {}", r.short_name, p.headsign)
            })
            .unwrap_or_default();
        let detail = match lesson {
            Some(i) => LESSONS[i].title.to_owned(),
            None => detail,
        };
        let show = self.show.take().map(|s| s.close(&mut self.view));
        let yard = self.garage.take().map(|g| g.close(&mut self.view));
        let streets = yard.or(show);
        self.pick = None;
        let early = self.streets.take();
        self.view.clear();
        if self.view.rig.perch.take().is_some() {
            self.view.rig.mode = Mode::Seat;
        }
        // The streets of the last shift stay loaded and drawn.
        let world = self.play.take().and_then(|p| p.sim.into_world());
        let landed = self.explore.land();
        if world.is_none() {
            self.view.tiles.clear(&mut self.view.scene);
        }
        let play = &self.config.play;
        // A beginner meets few people, and no surprises.
        let calm = |usual: f32, share: f32| match lesson {
            Some(i) if LESSONS[i].trip() => usual.min(1.0) * share,
            Some(_) => 0.0,
            None => usual,
        };
        let realism = Realism {
            incidents: if rides {
                0.0
            } else {
                calm(play.incidents, 0.0)
            },
            ridership: calm(play.ridership, 0.5),
            traffic: calm(play.traffic, 0.4),
        };
        self.screen = Screen::Loading(Loading {
            title: match lesson {
                Some(_) => "Learn to Drive".to_owned(),
                None => job.date.strftime("%A, %B %-d, %Y").to_string(),
            },
            detail,
            sim: Some(Pending::spawn(move || {
                let world = world
                    .or(landed)
                    .or_else(|| streets.and_then(Streets::take))
                    .or_else(|| early.and_then(Pending::wait).flatten())
                    .or_else(|| load_world(&catalog.dir));
                Sim::new(&catalog, world, job, realism, rides)
            })),
            earlier,
            waited: None,
            lesson,
            rides,
            unseen: None,
        });
    }

    /// Takes finished work from other threads.
    fn poll(&mut self) {
        if let Some(b) = &self.booting
            && let Some(result) = b.poll()
        {
            self.booting = None;
            match result {
                Some(Ok(c)) => {
                    self.catalog = Some(Arc::new(c));
                    let new = !self.config.play.training_offered
                        && self.career.shifts.is_empty()
                        && self.saved.is_none();
                    if new && !files::protected() && matches!(self.screen, Screen::Title) {
                        self.screen = Screen::Welcome;
                    }
                }
                None => self.trouble = Some("The schedule did not load.  See the log.".into()),
                Some(Err(e)) => self.screen = Screen::Missing(Missing::new(&self.dir, &e)),
            }
        }
        if matches!(self.screen, Screen::Flight)
            && self.explore.loading()
            && let Some(catalog) = self.catalog.clone()
        {
            let loads = self.explore.load(&catalog, &self.config, &mut self.view);
            if !loads {
                self.trouble = Some("The streets did not load.  See the log.".into());
                self.screen = Screen::Title;
            } else if !self.explore.loading() {
                self.sounds.set_paused(self.explore.silent());
            }
            return;
        }
        let Screen::Loading(l) = &mut self.screen else {
            return;
        };
        if let Some(p) = &l.sim {
            if let Some(result) = p.poll() {
                l.sim = None;
                match result {
                    Some(Ok(sim)) => {
                        let mut play = Play::new(sim, l.earlier.take());
                        if let Some(i) = l.lesson {
                            play.train(i);
                        }
                        if l.rides {
                            play.board(None, &mut self.view);
                        }
                        self.play = Some(play);
                    }
                    Some(Err(e)) => self.failed(&format!("{e:#}")),
                    None => self.failed("an internal error, which the log describes"),
                }
            }
            return;
        }
        let Some(p) = &mut self.play else { return };
        let events = p.sim.stream(None, self.config.graphics.view_distance);
        if let Some(left) = &mut l.unseen {
            self.view.update(&p.sim, &p.devices, p.f, 0.02, events);
            self.view.renderer.flush_uploads();
            if *left == UNSEEN {
                let gathered = self.view.gathered();
                self.view.renderer.reserve(!gathered);
            }
            *left -= 1;
            if *left == 0 {
                self.sounds.set_paused(false);
                self.screen = Screen::Play;
            }
            return;
        }
        let ready = self.view.prepare(&p.sim, events) && p.sim.settled();
        let left = self.view.waiting();
        let since = match l.waited {
            Some((before, since)) if before == left => since,
            _ => l.waited.insert((left, std::time::Instant::now())).1,
        };
        if ready || since.elapsed().as_secs() > 60 {
            l.unseen = Some(UNSEEN);
            l.waited = None;
            self.view.rig.center();
            self.view.cut();
        }
    }

    fn failed(&mut self, why: &str) {
        self.view.tiles.clear(&mut self.view.scene);
        self.trouble = Some(format!("The shift did not start: {why}."));
        self.screen = Screen::Title;
    }

    /// Whether a load is still under way.
    pub fn busy(&self) -> bool {
        self.booting.is_some()
            || matches!(self.screen, Screen::Loading(_))
            || matches!(self.screen, Screen::Flight) && self.explore.loading()
            || self.scenic() && self.show.as_ref().is_some_and(Show::pending)
            || self.paving()
    }

    /// Whether the menu waits for the city, so that the frame rate matters.
    pub fn opening(&self) -> bool {
        self.busy() || self.scenic() && self.show.as_ref().is_some_and(Show::opening)
    }

    pub fn show_mut(&mut self) -> (&mut Option<Show>, &mut View) {
        (&mut self.show, &mut self.view)
    }

    /// Whether the city belongs behind the screen.
    fn scenic(&self) -> bool {
        match self.screen {
            Screen::Title | Screen::Welcome | Screen::Extras => true,
            Screen::Race => self.race.as_ref().is_some_and(|r| r.arena.is_none()),
            // The lot stays loaded for the next lesson.
            Screen::Learn | Screen::Lessons(_) => self.play.is_none(),
            _ => false,
        }
    }

    /// Loads the city behind the menu without a frame, e.g., while other windows
    /// cover the game.
    pub fn preload(&mut self, dt: f64, width: u32, height: u32) {
        if matches!(self.screen, Screen::Loading(_)) || !self.busy() {
            return;
        }
        self.poll();
        self.stage(dt, width, height);
        self.tend_race(dt);
        // Frees the memory of finished uploads.
        let gpu = self.view.renderer.gpu();
        gpu.queue.submit([]);
        gpu.device.poll(wgpu::PollType::Poll).ok();
    }

    /// Runs the city behind the menu, and pauses the city on other screens.
    fn stage(&mut self, dt: f64, width: u32, height: u32) {
        let scenic = self.scenic();
        let Some(catalog) = self.catalog.clone().filter(|_| scenic) else {
            return;
        };
        if !self.config.graphics.live_menu {
            if let Some(s) = self.show.take() {
                s.close(&mut self.view);
            }
            return;
        }
        if self.show.is_none() {
            // The show takes over the streets of the last shift.
            let world = self.play.take().and_then(|p| p.sim.into_world());
            let world = world.or_else(|| self.explore.land());
            self.view.clear();
            self.view.tiles.clear(&mut self.view.scene);
            self.show = Some(Show::new(
                catalog,
                world,
                self.streets.take(),
                self.today,
                self.config.flags.shots.clone(),
            ));
        }
        let Some(show) = &mut self.show else { return };
        show.idle = self.idle;
        let look = Look {
            aspect: f64::from(width) / f64::from(height.max(1)),
            distance: self.config.graphics.menu_distance(),
        };
        show.update(&mut self.view, dt, look);
        if !show.ready() {
            self.view.feed();
        }
    }

    /// Keeps a picture of the city while the city rests.
    fn rest(&mut self, dt: f64, target: &Target<'_>) {
        let scenic = self.scenic();
        let Some(show) = self.show.as_mut().filter(|_| scenic) else {
            return;
        };
        let rests = show.resting();
        if (!rests || self.still.as_ref().is_some_and(|s| !s.fits(target)))
            && let Some(s) = self.still.take()
        {
            self.painter.release(s.id);
        }
        if rests && self.still.is_none() {
            let still = Still::new(self.view.renderer.gpu(), &mut self.painter, target);
            show.render(&mut self.view, dt as f32, still.target(), |_| {});
            self.still = Some(still);
        }
    }

    /// Runs and draws one frame.  `mouse` is the pointer's motion in pixels
    /// while the game holds the pointer.
    pub fn frame(
        &mut self,
        dt: f64,
        raw: RawInput,
        mouse: glam::Vec2,
        target: Target<'_>,
    ) -> egui::PlatformOutput {
        let began = std::time::Instant::now();
        self.input.poll();
        self.poll();
        let mut camera = None;
        let (playing, flying) = (self.playing(), self.flying());
        // Taken in menus too, so that no press there reaches the vehicle later.
        let pressed = if playing {
            self.advance(dt, mouse);
            Vec::new()
        } else if self.flying() {
            self.fly(dt, mouse);
            Vec::new()
        } else {
            self.read_pad(dt);
            self.input.take_pressed(&self.config.bindings)
        };
        self.stage(dt, target.width, target.height);
        self.tend_yard(dt);
        self.tend_race(dt);
        self.rest(dt, &target);
        let drawn = match &self.screen {
            Screen::Play | Screen::Pause => true,
            Screen::Loading(l) => l.unseen.is_some_and(|left| left < UNSEEN),
            _ => false,
        };
        if let Some(p) = self.play.as_ref().filter(|_| drawn) {
            camera = Some(self.view.camera(&p.sim, p.f));
        }
        let simulated = began.elapsed();

        let ctx = self.ctx.clone();
        let mut raw = raw;
        raw.screen_rect = Some(fit(&ctx, &target, self.config.graphics.ui_scale));
        let gpu = self.gpu();
        let poster = self.poster.hang(&gpu, &mut self.painter, target.format);
        let output = ctx.run_ui(raw, |ui| {
            // The press which opened the pause menu must not close the menu.
            let resume =
                !playing && !flying && (pressed.contains(&Command::Pause) || screens::escape(ui));
            if !self.config.flags.bare {
                self.show(ui, camera.as_ref(), resume, poster);
            }
        });
        let platform = output.platform_output.clone();
        let mut painter = std::mem::take(&mut self.painter);
        let scenic = self.scenic() && self.still.is_none() && self.draw_world;
        let show = self.show.as_mut().filter(|s| scenic && s.ready());
        let air = matches!(self.screen, Screen::Flight | Screen::FlightMenu) && self.draw_world;
        let flight = self.explore.flight_mut().filter(|f| air && f.drawn());
        let picking = matches!(self.screen, Screen::Pick) && self.draw_world;
        let yard = self.garage.as_mut().filter(|g| picking && g.ready());
        let race = self.race.as_mut().and_then(|r| r.arena.as_mut());
        let race = race.filter(|a| a.drawn() && self.draw_world);
        if let Some(camera) = camera.as_ref().filter(|_| self.draw_world) {
            self.view.render(camera, dt as f32, target, |ui| {
                painter.paint(&ctx, ui, output, false);
            });
        } else if let Some(f) = flight {
            let lens = self.config.graphics.field_of_view;
            f.render(&mut self.view, lens, dt as f32, target, |ui| {
                painter.paint(&ctx, ui, output, false);
            });
        } else if let Some(arena) = race {
            arena.render(&mut self.view, dt as f32, target, |ui| {
                painter.paint(&ctx, ui, output, false);
            });
        } else if let Some(show) = show {
            show.render(&mut self.view, dt as f32, target, |ui| {
                painter.paint(&ctx, ui, output, false);
            });
        } else if let Some(yard) = yard {
            yard.render(&mut self.view, dt as f32, target, |ui| {
                painter.paint(&ctx, ui, output, false);
            });
        } else {
            paint(&gpu, &mut painter, &ctx, target, output);
        }
        painter.finish();
        self.painter = painter;
        let sim = self.play.as_ref().and_then(|p| p.cost.back().copied());
        self.overlay.record(
            dt as f32 * 1e3,
            simulated.as_secs_f32() * 1e3,
            began.elapsed().as_secs_f32() * 1e3,
            sim.unwrap_or(0.0) / 1e3,
        );
        if self.playing() || self.flying() {
            self.overlay.report(dt as f32 * 1e3, &self.view);
        }
        platform
    }

    /// Saves a picture of the game as now, and returns where.  `format` is
    /// the format of the frames, since the interface's textures last only while
    /// that stays the same.
    pub fn screenshot(
        &mut self,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Result<PathBuf> {
        let gpu = self.gpu();
        let capture = Capture::with_format(&gpu, format, width, height);
        let mut raw = RawInput::default();
        // Another scale would lay the text out anew.
        let root = raw.viewports.entry(raw.viewport_id).or_default();
        root.native_pixels_per_point = self.ctx.native_pixels_per_point();
        // A still picture shows the city alone.
        self.explore.clean = self.explore.still();
        self.frame(0.0, raw, glam::Vec2::ZERO, capture.target());
        self.explore.clean = false;
        let name = jiff::Timestamp::now().strftime("%Y-%m-%d-%H%M%S");
        let folder = self.config.flags.folder.join("screenshots");
        let path = folder.join(format!("{name}.png"));
        let saved = std::fs::create_dir_all(&folder)
            .map_err(anyhow::Error::from)
            .and_then(|()| capture.save_png(&gpu, &path));
        let text = match &saved {
            Ok(()) => format!("Saved {}.", path.display()),
            Err(e) => format!("The screenshot failed: {e:#}."),
        };
        if self.flying() {
            self.explore.say(text);
        } else if let Some(p) = self.play_mut() {
            p.say(text);
        }
        saved.map(|()| path)
    }

    /// Plays on without a picture, for scripts.
    pub fn tick(&mut self, dt: f64, mouse: glam::Vec2) {
        if self.playing() {
            self.advance(dt, mouse);
        }
        // A jump shows a loading screen, which only waits.
        while self.busy() {
            self.poll();
        }
    }

    /// Waits until everything in view is ready to draw.
    pub fn settle(&mut self) {
        if let Some(p) = &self.play {
            self.view.finish(&p.sim);
            self.view.renderer.flush_uploads();
        }
    }

    /// Runs `f` with the scene below the drone in the view.
    pub fn with_flight<R>(&mut self, f: impl FnOnce(&mut View) -> R) -> Option<R> {
        let flight = self.explore.flight_mut()?;
        Some(flight.with_view(&mut self.view, f))
    }

    /// The page to plan a flight.
    fn start_page(&mut self) -> Option<&mut StartPage> {
        let catalog = self.catalog.as_ref()?;
        let page = &mut self.explore.page;
        Some(page.get_or_insert_with(|| StartPage::new(catalog, self.today)))
    }

    /// Starts to load a flight, or takes the drone to another place or time.
    pub fn fly_to(&mut self, plan: Plan) {
        let Some(catalog) = self.catalog.clone() else {
            return;
        };
        self.screen = Screen::Flight;
        self.sounds.set_paused(true);
        if self.explore.on() {
            self.explore.go(&catalog, plan, &mut self.view, || None);
            return;
        }
        let shown = self.show.take().map(|s| s.close(&mut self.view));
        let early = self.streets.take();
        let last = self.play.take().and_then(|p| p.sim.into_world());
        self.view.clear();
        self.view.tiles.clear(&mut self.view.scene);
        let dir = catalog.dir.clone();
        let streets = move || {
            let shown = shown.and_then(Streets::take);
            last.or(shown)
                .or_else(|| early.and_then(Pending::wait).flatten())
                .or_else(|| load_world(&dir))
        };
        self.explore.go(&catalog, plan, &mut self.view, streets);
    }

    fn fly(&mut self, dt: f64, mouse: glam::Vec2) {
        let (commands, next) = self.explore.fly(
            dt,
            mouse,
            &mut self.input,
            &mut self.config,
            &mut self.view,
            &mut self.sounds,
        );
        for c in commands {
            match c {
                Command::Pause => self.pause(),
                Command::Overlay => self.overlay.on = !self.overlay.on,
                Command::Screenshot => self.want_screenshot = true,
                _ => {}
            }
        }
        if let Some(plan) = next {
            self.fly_to(plan);
        }
    }

    fn flight(&mut self, ui: &mut egui::Ui, leave: bool) -> Option<Screen> {
        if self.explore.loading() {
            let progress = self.explore.flight().map(|f| f.progress());
            screens::loading(ui, "Explore", "", progress);
            if leave {
                self.explore.end(&mut self.view);
                return Some(Screen::Explore);
            }
            return None;
        }
        if self.explore.clean {
            return None;
        }
        let r = (self.explore).readout(self.input.device(), &self.config.bindings)?;
        let cover = self.explore.flight().map_or(0.0, |f| f.cover());
        let p = &self.config.play;
        explore::display(ui.ctx(), &r, p.units, p.hud, p.drone_controls, cover);
        let board = self.explore.flight().and_then(|f| f.board());
        if let Some((b, c)) = board.zip(self.catalog.as_ref())
            && p.hud
            && p.drone_departures
        {
            explore::departures(ui.ctx(), b, &c.schedule.net);
        }
        if p.hud
            && let Some(f) = self.explore.flight_mut()
            && let Some(mut light) = f.light()
        {
            let mut zoom = f.drone.zoom();
            let choice = explore::still(ui.ctx(), &mut light, &mut zoom);
            f.drone.set_zoom(zoom);
            f.set_light((choice != Some(StillChoice::Continue)).then_some(light));
            match choice {
                Some(StillChoice::Save) => self.want_screenshot = true,
                Some(StillChoice::Continue) => self.sounds.set_paused(self.explore.silent()),
                None => {}
            }
        }
        None
    }

    fn flight_menu(&mut self, ui: &mut egui::Ui, resume: bool) -> Option<Screen> {
        let chosen = explore::menu(ui);
        Some(match chosen.or(resume.then_some(MenuChoice::Continue))? {
            MenuChoice::Continue => {
                self.sounds.set_paused(self.explore.silent());
                Screen::Flight
            }
            MenuChoice::Change => {
                let now = (self.explore.flight())
                    .map(|f| (f.plan.clone(), f.now(), f.drone.position.truncate()));
                if let Some((page, (plan, now, here))) = self.start_page().zip(now) {
                    page.resume(&plan, now, here);
                }
                Screen::Explore
            }
            MenuChoice::Settings => Screen::PauseSettings,
            MenuChoice::Quit => {
                self.explore.end(&mut self.view);
                Screen::Title
            }
        })
    }

    fn advance(&mut self, dt: f64, mouse: glam::Vec2) {
        let Some(p) = &mut self.play else {
            self.screen = Screen::Title;
            return;
        };
        self.view.rig.field_of_view = self.config.graphics.field_of_view;
        let asks = p.update(
            dt,
            &mut self.input,
            &mut self.config,
            &mut self.view,
            &mut self.sounds,
            mouse,
        );
        let eye = self.view.camera(&p.sim, p.f).position.truncate();
        let events = p.sim.stream(Some(eye), self.config.graphics.view_distance);
        self.view.update(&p.sim, &p.devices, p.f, dt as f32, events);
        if let Some(f) = self.view.fixtures() {
            p.sim.riders.set_fixtures(f);
        }
        p.sim.parked = self.view.parked(&p.sim);
        p.sim.set_doors(self.view.doors());
        let camera = self.view.camera(&p.sim, p.f);
        let mode = match &p.ride {
            Some(r) if r.outside() => Mode::Walk,
            _ => self.view.rig.mode,
        };
        self.sounds.update(&p.sim, &camera, mode, dt as f32);
        self.stood = match p.sim.speed().abs() < 0.05 {
            true => self.stood + dt,
            false => 0.0,
        };
        // Until people are there, the room for them looks like waste.
        if self.stood > 1.0 && self.view.gathered() {
            self.stood = 0.0;
            self.view.renderer.tidy();
        }
        let done = p.sim.ops.phase() == Phase::Complete;
        if !p.sim.settled() {
            // The vehicle jumped, and the ground there has yet to load.
            self.screen = Screen::Loading(Loading {
                title: "On the way".into(),
                detail: String::new(),
                sim: None,
                earlier: None,
                waited: None,
                lesson: None,
                rides: false,
                unseen: None,
            });
        }
        if done {
            self.finish_shift();
        }
        for a in asks {
            match a {
                Ask::Pause => self.pause(),
                Ask::Overlay => self.overlay.on = !self.overlay.on,
                Ask::Screenshot => self.want_screenshot = true,
                Ask::Lesson(Some(i)) => self.learn(i),
                Ask::Ride(wish) => self.wish(wish),
                Ask::Lesson(None) => {
                    self.sounds.set_paused(true);
                    self.screen = self.lessons();
                }
            }
        }
    }

    fn show(
        &mut self,
        ui: &mut egui::Ui,
        camera: Option<&rtd_render::Camera>,
        resume: bool,
        poster: egui::TextureId,
    ) {
        // Taken out so that screens may replace the value.
        let mut screen = std::mem::replace(&mut self.screen, Screen::Title);
        let next = match &mut screen {
            Screen::Title => self.title(ui, poster),
            Screen::Missing(m) => {
                let (again, quit) = screens::missing(ui, m);
                self.quit |= quit;
                if again {
                    self.reboot();
                    Some(Screen::Title)
                } else {
                    None
                }
            }
            Screen::Work => self.work(ui),
            Screen::Pick => self.picking(ui),
            Screen::Ride => self.pick_ride(ui),
            Screen::Suggested => {
                let (back, pick) = screens::suggested(ui);
                match pick {
                    Some(s) => self.scenario(s),
                    None => back.then_some(Screen::Title),
                }
            }
            Screen::Extras => {
                let scenic = scenery(&self.show, &self.still, poster);
                let (back, pick) = screens::extras(ui, &scenic);
                match pick {
                    Some(ExtrasChoice::Explore) => Some(Screen::Explore),
                    Some(ExtrasChoice::Race) => self.offer_race(),
                    Some(ExtrasChoice::Ride) => Some(Screen::Ride),
                    None => back.then_some(Screen::Title),
                }
            }
            Screen::Explore => {
                let flying = self.explore.on();
                let outcome = self.start_page().map(|p| p.show(ui, flying));
                match outcome {
                    Some(explore::Outcome::Stay) => None,
                    Some(explore::Outcome::Fly(plan)) => {
                        self.fly_to(plan);
                        None
                    }
                    _ if flying => Some(Screen::FlightMenu),
                    _ => Some(Screen::Extras),
                }
            }
            Screen::Flight => self.flight(ui, resume),
            Screen::FlightMenu => self.flight_menu(ui, resume),
            Screen::Race => self.race(ui, resume, poster),
            Screen::Career => screens::career(ui, &self.career).then_some(Screen::Title),
            Screen::Settings | Screen::PauseSettings => {
                let back = self.settings.show(ui, &mut self.config, &mut self.input);
                back.then(|| {
                    self.input.stop_listening();
                    self.apply_settings();
                    if matches!(screen, Screen::PauseSettings) && self.explore.on() {
                        Screen::FlightMenu
                    } else if matches!(screen, Screen::PauseSettings) {
                        Screen::Pause
                    } else {
                        Screen::Title
                    }
                })
            }
            Screen::Loading(l) => {
                let progress = self.play.as_ref().filter(|_| l.sim.is_none()).map(|_| {
                    let left = self.view.tiles.waiting() as f32;
                    1.0 / (1.0 + left / 12.0)
                });
                screens::loading(ui, &l.title, &l.detail, progress);
                None
            }
            Screen::Play => {
                if let (Some(p), Some(c)) = (&mut self.play, camera) {
                    p.show(ui.ctx(), &self.config, c, &mut self.view);
                }
                None
            }
            Screen::Pause => self.paused(ui, resume),
            Screen::Welcome => {
                menu::welcome(ui, &scenery(&self.show, &self.still, poster)).map(|yes| {
                    self.config.play.training_offered = true;
                    self.apply_settings();
                    if yes {
                        Screen::Lessons(Craft::Bus)
                    } else {
                        Screen::Title
                    }
                })
            }
            Screen::Learn => {
                self.thumbs.begin();
                let scenic = scenery(&self.show, &self.still, poster);
                let done = &self.config.play.lessons;
                let (back, pick) = menu::vehicles(ui, done, &mut self.thumbs, &scenic);
                pick.map(Screen::Lessons).or(back.then_some(Screen::Title))
            }
            Screen::Lessons(craft) => {
                let scenic = scenery(&self.show, &self.still, poster);
                let done = &self.config.play.lessons;
                let (back, pick) = menu::lessons(ui, *craft, done, &scenic);
                match pick {
                    Some(i) => {
                        self.learn(i);
                        None
                    }
                    None => back.then_some(Screen::Learn),
                }
            }
            Screen::Debrief(d) => screens::debrief(ui, d).then(|| {
                self.view.clear();
                Screen::Title
            }),
        };
        // Keep a screen which a handler set directly.
        self.screen = match next {
            Some(s) => s,
            None if matches!(self.screen, Screen::Title) => screen,
            None => std::mem::replace(&mut self.screen, Screen::Title),
        };
        self.overlay.show(ui.ctx(), &self.view);
    }

    fn title(&mut self, ui: &mut egui::Ui, poster: egui::TextureId) -> Option<Screen> {
        let date = self.today.strftime("%A, %B %-d, %Y").to_string();
        let saved = self.saved.as_ref().map(|s| s.title.as_str());
        let scenic = scenery(&self.show, &self.still, poster);
        let ready = self.catalog.is_some();
        let choice = screens::title(ui, saved, &date, ready, &scenic);
        if let Some(t) = &self.trouble {
            let at = ui.max_rect().left_bottom() + egui::vec2(40.0, -40.0);
            ui.painter().text(
                at,
                egui::Align2::LEFT_BOTTOM,
                t,
                theme::body(15.0),
                theme::RED,
            );
        }
        match choice? {
            TitleChoice::Resume => {
                let (saved, catalog) = self.saved.clone().zip(self.catalog.clone())?;
                match saved.job(&catalog) {
                    Ok(job) => self.start(job, saved.earned, None),
                    Err(e) => self.trouble = Some(format!("{e:#}.")),
                }
                None
            }
            TitleChoice::Work => {
                let catalog = self.catalog.clone()?;
                if self.work.is_none() {
                    self.work = Some(WorkScreen::new(&catalog, self.today));
                }
                Some(Screen::Work)
            }
            TitleChoice::Suggested => Some(Screen::Suggested),
            TitleChoice::Tutorial => Some(Screen::Learn),
            TitleChoice::Extras => Some(Screen::Extras),
            TitleChoice::Career => Some(Screen::Career),
            TitleChoice::Settings => Some(Screen::Settings),
            TitleChoice::Quit => {
                self.quit = true;
                None
            }
        }
    }

    fn scenario(&mut self, s: &scenario::Scenario) -> Option<Screen> {
        let catalog = self.catalog.clone()?;
        match s.job(&catalog, self.today) {
            Ok(job) => {
                self.start(job, None, None);
                None
            }
            Err(e) => {
                self.trouble = Some(format!("{e:#}."));
                Some(Screen::Title)
            }
        }
    }

    fn work(&mut self, ui: &mut egui::Ui) -> Option<Screen> {
        let (Some(w), Some(c)) = (&mut self.work, self.catalog.clone()) else {
            return Some(Screen::Title);
        };
        match w.show(ui, &c) {
            Outcome::Stay => None,
            Outcome::Back => Some(Screen::Title),
            Outcome::Drive(job) => self.offer(*job),
        }
    }

    /// The list of trips to ride along on.
    fn pick_ride(&mut self, ui: &mut egui::Ui) -> Option<Screen> {
        let catalog = self.catalog.clone()?;
        let today = self.today;
        let rides = self
            .rides
            .get_or_insert_with(|| WorkScreen::ride(&catalog, today));
        match rides.show(ui, &catalog) {
            Outcome::Stay => None,
            Outcome::Back => Some(Screen::Extras),
            Outcome::Drive(job) => {
                self.ride(*job);
                None
            }
        }
    }

    fn wish(&mut self, wish: Wish) {
        self.sounds.set_paused(true);
        let ride = self.play.as_mut().and_then(|p| p.ride.as_mut());
        match (wish, ride.and_then(|r| r.next.take())) {
            (Wish::Next, Some(next)) => self.ride(next.job),
            (Wish::Quit, _) => self.screen = Screen::Title,
            _ => self.screen = Screen::Ride,
        }
    }

    /// The lessons for the vehicle of the current one.
    fn lessons(&self) -> Screen {
        let t = self.play.as_ref().and_then(|p| p.training.as_ref());
        t.map_or(Screen::Learn, |t| Screen::Lessons(t.lesson().craft))
    }

    /// Begins a lesson, at once when the bus is in the right place already.
    pub fn learn(&mut self, lesson: usize) {
        let Lesson { craft, place, .. } = LESSONS[lesson];
        let there = |p: &&mut Play| {
            let now = p.training.as_ref().map(|t| t.lesson());
            now.is_some_and(|l| l.place.joins(place))
        };
        if let Some(p) = self.play.as_mut().filter(there) {
            p.train(lesson);
            self.sounds.set_paused(false);
            self.view.rig.center();
            self.screen = Screen::Play;
            self.view.cut();
            return;
        }
        let Some(catalog) = self.catalog.clone() else {
            return;
        };
        match scenario::training(&catalog, self.today, craft, place) {
            Ok(job) => self.start(job, None, Some(lesson)),
            Err(e) => self.failed(&format!("{e:#}")),
        }
    }

    fn paused(&mut self, ui: &mut egui::Ui, resume: bool) -> Option<Screen> {
        let Some(p) = &mut self.play else {
            return Some(Screen::Title);
        };
        if let Some(t) = &p.training {
            let chosen = menu::pause(ui, t.lesson().title, t.practices());
            match chosen.or(resume.then_some(Paused::Continue))? {
                Paused::Continue => {}
                Paused::Again => p.choose(Choice::Again),
                Paused::Skip => p.choose(Choice::Skip),
                Paused::Lessons => return Some(self.lessons()),
                Paused::Settings => return Some(Screen::PauseSettings),
                Paused::Quit => return Some(Screen::Title),
            }
            self.sounds.set_paused(false);
            return Some(Screen::Play);
        }
        let place = p
            .sim
            .trip_plan()
            .map(|t| format!("Route {} to {}", t.route, t.headsign))
            .unwrap_or_default();
        if p.ride.is_some() {
            let chosen = ride::pause(ui, &place);
            match chosen.or(resume.then_some(ride::Paused::Continue))? {
                ride::Paused::Continue => {}
                ride::Paused::Another => return Some(Screen::Ride),
                ride::Paused::Settings => return Some(Screen::PauseSettings),
                ride::Paused::Quit => return Some(Screen::Title),
            }
            self.sounds.set_paused(false);
            return Some(Screen::Play);
        }
        let chosen = screens::pause(ui, &place, p.sim.skips());
        match chosen.or(resume.then_some(PauseChoice::Continue))? {
            PauseChoice::Continue => {}
            PauseChoice::Settings => return Some(Screen::PauseSettings),
            PauseChoice::Skip => {
                p.sim.skip();
                p.pedals.reset();
            }
            PauseChoice::EndShift => {
                self.finish_shift();
                return None;
            }
        }
        self.sounds.set_paused(false);
        Some(Screen::Play)
    }

    pub fn apply_settings(&mut self) {
        self.sounds.set_volumes(&self.config.sound);
        self.view
            .renderer
            .set_settings(self.config.graphics.renderer());
        if let Err(e) = self.config.save() {
            tracing::warn!("the settings were not saved: {e:#}");
        }
    }

    /// Saves everything before the window closes.
    pub fn close(&mut self) {
        if let (Some(p), Screen::Play | Screen::Pause) = (&self.play, &self.screen) {
            p.save(&self.config.flags.folder);
        }
        if let Err(e) = self.config.save() {
            tracing::warn!("the settings were not saved: {e:#}");
        }
    }
}

/// What the screens draw over the city, or instead of the city.
fn scenery<'a>(
    show: &'a Option<Show>,
    still: &Option<Still>,
    poster: egui::TextureId,
) -> Scenic<'a> {
    let show = show.as_ref().filter(|s| s.ready());
    let cover = show.map_or(1.0, |s| s.cover);
    // The first scene dissolves from the poster, and the others from the dark.
    let opens = show.is_none_or(Show::opens);
    let caption = show.filter(|_| cover < 0.5).and_then(Show::caption);
    Scenic {
        cover: if opens { 0.0 } else { cover },
        caption: caption.unwrap_or(poster::CAPTION),
        still: still.as_ref().map(|s| s.id),
        poster: opens.then_some((poster, cover)),
    }
}

/// Fits the interface to a target, and returns the screen in points.
fn fit(ctx: &egui::Context, target: &Target<'_>, ui_scale: f32) -> egui::Rect {
    // The interface grows with the window, whatever the display's scale.
    let native = ctx.native_pixels_per_point().unwrap_or(1.0);
    let size = (target.height as f32 / 900.0).clamp(0.7, 2.5);
    let zoom = ui_scale * size / native;
    if (ctx.zoom_factor() - zoom).abs() > 0.01 {
        ctx.set_zoom_factor(zoom);
    }
    let ppp = ctx.pixels_per_point().max(0.1);
    let size = egui::vec2(target.width as f32, target.height as f32) / ppp;
    egui::Rect::from_min_size(egui::Pos2::ZERO, size)
}

/// Draws the interface alone.
fn paint(
    gpu: &Gpu,
    painter: &mut Painter,
    ctx: &egui::Context,
    target: Target<'_>,
    output: egui::FullOutput,
) {
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    painter.paint(
        ctx,
        &mut rtd_render::Ui {
            device: &gpu.device,
            queue: &gpu.queue,
            encoder: &mut encoder,
            target,
        },
        output,
        true,
    );
    gpu.queue.submit([encoder.finish()]);
    painter.finish();
}

/// Draws the poster, before the game takes a few seconds to set up.
pub fn splash(gpu: &Gpu, target: Target<'_>, ui_scale: f32) {
    let ctx = egui::Context::default();
    theme::install(&ctx);
    let mut painter = Painter::default();
    let poster = Poster::default().hang(gpu, &mut painter, target.format);
    let raw = RawInput {
        screen_rect: Some(fit(&ctx, &target, ui_scale)),
        ..RawInput::default()
    };
    let output = ctx.run_ui(raw, |ui| {
        screens::behind(ui, &scenery(&None, &None, poster), 1.0);
    });
    paint(gpu, &mut painter, &ctx, target, output);
}
