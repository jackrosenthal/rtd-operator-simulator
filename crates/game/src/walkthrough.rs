//! A scripted player, who goes through every menu and tries every key.  Finds
//! buttons by the text on the screen, and reports what does not work.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail, ensure};
use egui::{Event, FullOutput, Modifiers, Pos2, Rect, Shape, vec2};
use rtd_render::{Capture, Gpu};
use winit::keyboard::KeyCode;

use crate::app::Game;
use crate::config::{Config, Preset};
use crate::input::{Bindings, Button, Command};
use crate::play::Play;
use crate::ride::{Ride, Stance};
use crate::show::orbit::Angle;
use crate::window;

/// Text on the screen, in the order of drawing.
type Seen = Arc<Mutex<Vec<(Rect, String)>>>;

/// Notes down the text of every frame.
struct Reader(Seen);

impl egui::Plugin for Reader {
    fn debug_name(&self) -> &'static str {
        "reader"
    }

    fn output_hook(&mut self, _: &egui::Context, output: &mut FullOutput) {
        fn read(shape: &Shape, clip: Rect, out: &mut Vec<(Rect, String)>) {
            match shape {
                Shape::Vec(list) => list.iter().for_each(|s| read(s, clip, out)),
                Shape::Text(t) => {
                    let rect = t.galley.rect.translate(t.pos.to_vec2());
                    if clip.contains(rect.center()) {
                        out.push((rect, t.galley.text().to_owned()));
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for s in &output.shapes {
            read(&s.shape, s.clip_rect, &mut out);
        }
        *self.0.lock().unwrap() = out;
    }
}

struct Player {
    game: Game,
    capture: Capture,
    seen: Seen,
    folder: PathBuf,
    events: Vec<Event>,
    pointer: Pos2,
    time: f64,
    pictures: usize,
    problems: Vec<String>,
    quick: bool,
}

/// Seconds per frame.
const FRAME: f64 = 1.0 / 30.0;

/// Plays through the interface, with pictures and the player's files in
/// `folder`.  Fails when something did not work.  When `quick`, leaves out the
/// parts which few changes break.
pub fn run(
    mut config: Config,
    dir: PathBuf,
    folder: &Path,
    size: (u32, u32),
    quick: bool,
) -> Result<()> {
    let home = folder.join("config");
    let _ = std::fs::remove_dir_all(&home);
    config.flags.folder = home;
    config.graphics.preset = Preset::Low;
    config.graphics.render_scale = Some(0.4);
    config.graphics.view_distance = 800.0;
    config.graphics.mirrors = false;
    config.graphics.live_menu = !quick;
    config.sound.master = 0.0;
    config.bindings = Bindings::default();
    config.play.training_offered = false;
    let mut p = Player::new(config.clone(), dir.clone(), folder.to_owned(), size)?;
    p.quick = quick;
    let began = Instant::now();
    p.part("the first start", Player::welcome);
    p.part("the title and its pages", Player::menus);
    if !quick {
        p.part("settings", Player::settings);
        p.part("a bus race", Player::race);
    }
    p.part("flying the drone", Player::explore);
    p.part("choosing work", Player::choose_work);
    if !p.game.playing() {
        // The later parts need a shift, however begun.
        p.part("a suggested drive", Player::suggested)
            .context("no shift starts")?;
    }
    p.part("Escape while driving", Player::escapes);
    p.part("keys at the first stop", Player::keys);
    if !quick {
        p.part("panels", Player::panels);
    }
    p.part("pausing", Player::pausing);
    p.part("leaving the seat", Player::seat);
    p.part("driving", Player::driving);
    p.part("skipping a layover", Player::skipping);
    let saved = p.part("closing the game", Player::closing);
    let mut problems = std::mem::take(&mut p.problems);
    let pictures = p.pictures;
    drop(p);
    let mut p = Player::new(Config::load(config.flags), dir, folder.to_owned(), size)?;
    (p.pictures, p.quick) = (pictures, quick);
    if let Some(saved) = saved {
        p.part("resuming a saved shift", |p| p.resuming(&saved));
    }
    p.part("ending a shift", Player::ending);
    p.part("riding along", Player::riding);
    if !quick {
        p.part("the lesson", Player::lesson);
    }
    p.part("quitting", Player::quitting);
    problems.append(&mut p.problems);
    println!("took {:.0} s", began.elapsed().as_secs_f64());
    ensure!(problems.is_empty(), "{} problems", problems.len());
    Ok(())
}

impl Player {
    fn new(config: Config, dir: PathBuf, folder: PathBuf, size: (u32, u32)) -> Result<Self> {
        std::fs::create_dir_all(&folder)?;
        let mut game = Game::new(Gpu::headless(&config.flags.gpu)?, config, dir);
        let seen = Seen::default();
        // Only the pictures need the world, which draws slowly without a GPU.
        game.draw_world = false;
        game.ctx.add_plugin(Reader(seen.clone()));
        Ok(Self {
            // As most windows.
            capture: Capture::with_format(
                &game.gpu(),
                wgpu::TextureFormat::Bgra8Unorm,
                size.0,
                size.1,
            ),
            game,
            seen,
            folder,
            events: Vec::new(),
            pointer: Pos2::ZERO,
            time: 0.0,
            pictures: 0,
            problems: Vec::new(),
            quick: false,
        })
    }

    fn part<T>(&mut self, name: &str, play: impl FnOnce(&mut Self) -> Result<T>) -> Option<T> {
        let (began, before) = (Instant::now(), self.problems.len());
        let result = play(self);
        self.picture(name);
        let result = result.map_err(|e| self.problem(&format!("{name}: {e:#}")));
        let problems = self.problems.len() - before;
        println!(
            "{name}: {problems} problems, {:.0} s",
            began.elapsed().as_secs_f64()
        );
        result.ok()
    }

    fn problem(&mut self, text: &str) {
        println!("  PROBLEM {text}");
        self.problems.push(text.to_owned());
        self.picture("problem");
    }

    fn expect(&mut self, holds: bool, text: &str) {
        if !holds {
            self.problem(text);
        }
    }

    fn picture(&mut self, name: &str) {
        self.pictures += 1;
        self.game.draw_world = true;
        // The exposure settles over a few frames.
        for _ in 0..6 {
            self.pass(0.0);
        }
        self.game.draw_world = false;
        let name = format!("{:02}-{}.png", self.pictures, name.replace(' ', "-"));
        let saved = self
            .capture
            .save_png(&self.game.gpu(), &self.folder.join(name));
        if let Err(e) = saved {
            println!("  no picture: {e:#}");
        }
    }

    // ---------------------------------------------------- Input and time ----

    fn frame(&mut self) {
        self.pass(FRAME);
    }

    fn pass(&mut self, dt: f64) {
        self.time += dt;
        let raw = egui::RawInput {
            time: Some(self.time),
            events: std::mem::take(&mut self.events),
            focused: true,
            ..Default::default()
        };
        self.game
            .frame(dt, raw, glam::Vec2::ZERO, self.capture.target());
    }

    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.frame();
        }
    }

    /// As the window passes a key on, after egui had a look.
    fn key(&mut self, code: KeyCode, pressed: bool) {
        let name = format!("{code:?}");
        let short = name.trim_start_matches("Key").trim_start_matches("Digit");
        let wanted = self.game.ctx.egui_wants_keyboard_input();
        if let Some(key) = egui::Key::from_name(short) {
            self.events.push(Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        let taken = wanted || code == KeyCode::Tab;
        window::key(&mut self.game, code, pressed, taken);
    }

    fn press(&mut self, code: KeyCode) {
        self.key(code, true);
        self.frames(2);
        self.key(code, false);
        self.frames(2);
    }

    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            self.events.push(Event::Text(c.to_string()));
            self.frame();
        }
        self.frame();
    }

    fn click_at(&mut self, at: Pos2) {
        self.pointer = at;
        self.events.push(Event::PointerMoved(at));
        self.frame();
        for pressed in [true, false] {
            self.events.push(Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            });
            self.frame();
        }
        self.frames(2);
    }

    /// Clicks the first text for which `which` holds.
    fn click_where(&mut self, what: &str, which: impl Fn(&Rect, &str) -> bool) -> Result<()> {
        let found = {
            let seen = self.seen.lock().unwrap();
            seen.iter().find(|(r, t)| which(r, t)).map(|s| s.0.center())
        };
        self.click_at(found.with_context(|| format!("“{what}” is not on the screen"))?);
        Ok(())
    }

    fn click(&mut self, text: &str) -> Result<()> {
        self.click_where(text, |_, t| t == text)
    }

    /// Clicks the last text drawn with `text`, e.g., in a list which opened.
    fn click_top(&mut self, text: &str) -> Result<()> {
        let at = self.places(text).last().map(Rect::center);
        self.click_at(at.with_context(|| format!("“{text}” is not on the screen"))?);
        Ok(())
    }

    fn places(&self, text: &str) -> Vec<Rect> {
        let seen = self.seen.lock().unwrap();
        seen.iter().filter(|s| s.1 == text).map(|s| s.0).collect()
    }

    fn sees(&self, text: &str) -> bool {
        self.seen.lock().unwrap().iter().any(|s| s.1.contains(text))
    }

    fn need(&self, text: &str) -> Result<()> {
        ensure!(self.sees(text), "“{text}” is missing");
        Ok(())
    }

    /// Turns the wheel over `at` until `text` shows.
    fn scroll_to(&mut self, text: &str, at: Pos2) -> Result<()> {
        self.events.push(Event::PointerMoved(at));
        for way in [-1.0, 1.0] {
            for _ in 0..80 {
                if self.sees(text) {
                    // The scrolling glides to its end.
                    self.frames(12);
                    if self.sees(text) {
                        return Ok(());
                    }
                }
                self.events.push(Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, way * 120.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                    modifiers: Modifiers::NONE,
                });
                self.frames(3);
            }
        }
        bail!("“{text}” is not in the list")
    }

    /// Draws until `ready`, for at most `seconds` of real time.
    fn wait(&mut self, seconds: u64, ready: impl Fn(&Self) -> bool) -> bool {
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(seconds) {
            self.frame();
            if ready(self) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    fn play(&mut self) -> Result<&mut Play> {
        self.game.play_mut().context("no shift is under way")
    }

    fn wait_for_shift(&mut self) -> Result<()> {
        ensure!(self.wait(300, |p| !p.game.busy()), "the shift never loads");
        self.frames(3);
        if self.sees("Continue") {
            self.problem("a key pressed earlier pauses the new shift");
            self.click("Continue")?;
            self.frames(3);
        }
        ensure!(self.game.playing(), "the shift does not start");
        Ok(())
    }

    // ------------------------------------------------------------- Menus ----

    fn title(&mut self) -> Result<()> {
        ensure!(
            self.wait(120, |p| p.sees("Quit") && !p.game.busy()),
            "the title does not show"
        );
        self.frames(2);
        Ok(())
    }

    fn welcome(&mut self) -> Result<()> {
        ensure!(
            self.wait(120, |p| p.sees("Start training") && !p.game.busy()),
            "a new player is not offered the training"
        );
        self.frames(2);
        self.picture("welcome");
        self.click("Not now")?;
        self.title()
    }

    fn menus(&mut self) -> Result<()> {
        self.title()?;
        self.picture("title");
        self.expect(
            !self.sees("Resume Shift"),
            "a new player is offered a shift to resume",
        );
        for (entry, shows) in [
            ("Pick a Route", "Find a route or a street"),
            ("Scenarios", "Colfax at rush hour"),
            ("Learn to Drive", "Commuter Rail"),
            ("Extras", "Explore"),
            ("Career", "Finish your first shift to see your record here."),
            ("Settings", "Graphics"),
        ] {
            let ways = ["Escape", "Back"];
            for back in &ways[..if self.quick { 1 } else { 2 }] {
                self.title()?;
                self.click(entry)?;
                self.frames(3);
                self.expect(self.sees(shows), &format!("{entry} does not open"));
                self.picture(entry);
                if *back == "Back" {
                    self.click("Back")?;
                } else {
                    self.press(KeyCode::Escape);
                }
                self.frames(2);
                if !self.sees("Quit") {
                    self.problem(&format!("{back} does not leave {entry}"));
                    self.click("Back")?;
                }
            }
        }
        Ok(())
    }

    fn race(&mut self) -> Result<()> {
        self.title()?;
        self.click("Extras")?;
        self.click("Bus Race")?;
        self.click("Join a Race")?;
        self.frames(3);
        self.need("Looking for races on your local network")?;
        self.picture("races on the network");
        self.press(KeyCode::Escape);
        self.click("Race Alone")?;
        ensure!(
            self.wait(20, |p| p.sees("Start")),
            "the lobby does not open"
        );
        self.picture("the lobby");
        self.click("Start")?;
        let begun = self.wait(300, |p| p.sees("Lap 1 of") && !p.game.busy());
        ensure!(begun, "the race does not begin");
        self.key(KeyCode::ArrowUp, true);
        let moves = self.wait(30, |p| p.game.race_speed().is_some_and(|v| v > 8.0));
        self.expect(moves, "the bus does not drive");
        self.picture("racing");
        self.key(KeyCode::ArrowUp, false);
        self.press(KeyCode::Escape);
        self.need("Paused")?;
        self.click("Leave")?;
        self.frames(3);
        self.need("Host a Race")?;
        self.press(KeyCode::Escape);
        self.need("Explore")?;
        self.press(KeyCode::Escape);
        self.title()
    }

    fn settings(&mut self) -> Result<()> {
        self.click("Settings")?;
        for (tab, shows) in [
            ("Graphics", "Quality"),
            ("Sound", "Voices"),
            ("Controls", "Wheels, pedals, and sticks"),
            ("Play", "Units"),
        ] {
            self.click(tab)?;
            self.expect(self.sees(shows), &format!("the tab {tab} does not open"));
            self.picture(tab);
        }
        self.click("Kilometers and Celsius")?;
        let metric = self.game.config.play.units == crate::config::Units::Metric;
        self.expect(metric, "the units do not change");
        self.click("Miles and Fahrenheit")?;
        for (label, help) in [
            (
                "Trip info",
                "Shows the next stop, the schedule, and your speed",
            ),
            ("Hints", "Shows what to do next, and which key to press"),
        ] {
            let on = |p: &Self| (p.game.config.play.hud, p.game.config.play.hints);
            let before = on(self);
            let at = self.places(help).first().map(Rect::left_center);
            let at = at.with_context(|| format!("no switch for {label}"))? - vec2(36.0, 0.0);
            self.click_at(at);
            self.expect(on(self) != before, &format!("{label} does not switch"));
            self.click_at(at);
            self.expect(on(self) == before, &format!("{label} does not switch back"));
        }
        self.bindings()?;
        self.press(KeyCode::Escape);
        self.expect(self.sees("Quit"), "Escape does not leave the settings");
        let kept = self.game.config.flags.folder.join("settings.toml").exists();
        self.expect(kept, "the settings are not saved");
        Ok(())
    }

    /// Gives a command another key, keeps one with Escape, and restores all.
    fn bindings(&mut self) -> Result<()> {
        self.click("Controls")?;
        let middle = self.places("Back").first().context("no way back")?.center();
        let list = Pos2::new(middle.x - 300.0, middle.y + 320.0);
        self.scroll_to("Greet", list)?;
        let beside = |p: &Self| -> Result<Pos2> {
            let row = *p.places("Greet").first().context("no line for Greet")?;
            let seen = p.seen.lock().unwrap();
            let entry = seen.iter().find(|(r, t)| {
                (r.center().y - row.center().y).abs() < 12.0
                    && r.left() > row.right()
                    && t != "Clear"
            });
            Ok(entry.context("no key for Greet")?.0.center())
        };
        let at = beside(self)?;
        self.click_at(at);
        self.expect(
            self.sees("Press a key or button"),
            "a click on a key does not ask for another",
        );
        self.press(KeyCode::Escape);
        self.expect(
            self.sees("Wheels, pedals, and sticks") || self.sees("Greet"),
            "Escape leaves the settings while they wait for a key",
        );
        self.expect(
            !self.sees("Press a key or button"),
            "Escape does not stop the wait for a key",
        );
        let at = beside(self)?;
        self.click_at(at);
        self.press(KeyCode::F6);
        let bound = |p: &Self| {
            let keys = p.game.config.bindings.buttons.get(&Command::Greet);
            keys.is_some_and(|k| k.contains(&Button::Key(KeyCode::F6)))
        };
        self.expect(bound(self), "a new key is not bound");
        self.scroll_to("Reset to defaults", list)?;
        self.click("Reset to defaults")?;
        self.expect(!bound(self), "the defaults do not come back");
        Ok(())
    }

    fn explore(&mut self) -> Result<()> {
        self.title()?;
        self.click("Extras")?;
        self.click("Explore")?;
        self.frames(3);
        self.need("Denver Airport")?;
        self.picture("explore");
        if let Some(field) = self.places("Find a stop or a station").first() {
            self.click_at(field.center());
        }
        self.type_text("table mesa station");
        self.frames(3);
        self.click("US 36 & Table Mesa Station")?;
        self.picture("explore a stop");
        self.click("Night")?;
        self.click("Fly")?;
        ensure!(
            self.wait(300, |p| p.game.flying()),
            "the flight never loads"
        );
        self.frames(20);
        let here = |p: &Self| p.game.explore.flight().map(|f| f.drone.position);
        for (code, way) in [(KeyCode::KeyW, "forward"), (KeyCode::KeyE, "up")] {
            let before = here(self).context("no flight")?;
            self.key(code, true);
            self.frames(30);
            self.key(code, false);
            let after = here(self).context("no flight")?;
            let moved = after.distance(before);
            self.expect(moved > 2.0, &format!("the drone does not fly {way}"));
        }
        self.picture("in the air");
        self.press(KeyCode::KeyH);
        self.expect(
            !self.sees("Hide the controls"),
            "H does not hide the controls",
        );
        self.press(KeyCode::KeyH);
        self.station_watch()?;
        self.still_picture()?;
        self.press(KeyCode::Escape);
        self.need("Place, time, and weather")?;
        self.click("Place, time, and weather")?;
        self.frames(2);
        self.click("Stay here")?;
        self.click("Noon")?;
        self.click("Go")?;
        ensure!(self.wait(300, |p| p.game.flying()), "noon never comes");
        self.frames(20);
        let noon = self.game.explore.flight().map(|f| f.now() / 3600.0);
        self.expect(
            noon.is_some_and(|t| (12.0..12.1).contains(&t)),
            "the clock is wrong",
        );
        self.press(KeyCode::Escape);
        self.click("Main menu")?;
        self.title()
    }

    /// Lets the clock run faster over the departures.
    fn station_watch(&mut self) -> Result<()> {
        let now = |p: &Self| p.game.explore.flight().map_or(0.0, |f| f.now());
        let passes = |p: &mut Self| {
            let before = now(p);
            p.frames(60);
            now(p) - before
        };
        self.press(KeyCode::KeyT);
        let normal = passes(self);
        self.press(KeyCode::Period);
        let faster = passes(self);
        self.expect(
            faster > normal * 1.5,
            &format!("the clock gains {faster:.2} s in place of {normal:.2} s"),
        );
        self.picture("a faster clock");
        self.press(KeyCode::Comma);
        self.press(KeyCode::KeyT);
        Ok(())
    }

    /// Freezes the moment under the drone, and saves a picture.
    fn still_picture(&mut self) -> Result<()> {
        let now = |p: &Self| p.game.explore.flight().map(|f| f.now());
        self.press(KeyCode::KeyP);
        self.need("Save the picture")?;
        let before = now(self);
        self.frames(20);
        self.expect(now(self) == before, "time goes on in a still picture");
        self.picture("a still picture");
        self.click("Save the picture")?;
        let wanted = std::mem::take(&mut self.game.want_screenshot);
        self.expect(wanted, "the button saves no picture");
        let target = self.capture.target();
        let (format, width, height) = (target.format, target.width, target.height);
        let saved = self.game.screenshot(format, width, height)?;
        println!("  screenshot {}", saved.display());
        self.frames(3);
        self.click("Continue")?;
        self.frames(20);
        self.expect(now(self) > before, "time stays still after a picture");
        Ok(())
    }

    fn choose_work(&mut self) -> Result<()> {
        self.title()?;
        self.click("Pick a Route")?;
        ensure!(
            self.wait(60, |p| p.sees(" min")),
            "no departures are listed"
        );
        self.garages()?;
        self.click("Find a route or a street")?;
        self.type_text("Colfax");
        self.frames(3);
        self.expect(
            self.sees("15"),
            "a search for Colfax does not list Route 15",
        );
        self.picture("search");
        self.route("24")?;
        self.click("One way")?;
        self.click("Both directions")?;
        self.click_where("a departure", |_, t| {
            t.ends_with(" am") || t.ends_with(" pm")
        })?;
        self.frames(3);
        self.need("Pick your bus")?;
        self.picture("work");
        self.scroll_details("Weather")?;
        let list = self.weather_list().context("no list of weather")?;
        self.click_at(list);
        self.click_top("Clear")?;
        for (start, button) in [
            ("Free drive", "Drive"),
            ("At the first stop", "Start shift"),
        ] {
            self.scroll_details(start)?;
            self.click(start)?;
            self.click("Pick your bus")?;
            self.expect(
                self.sees(button),
                &format!("{start} does not offer {button}"),
            );
            self.press(KeyCode::Escape);
            self.need("Pick your bus")?;
        }
        self.pick_bus()?;
        self.click("Start shift")?;
        self.frames(2);
        self.expect(
            !self.game.playing(),
            "no picture shows while the shift loads",
        );
        self.picture("loading");
        self.wait_for_shift()?;
        Ok(())
    }

    /// Tries the views, the doors, and the choice with the pointer and keys.
    fn pick_bus(&mut self) -> Result<()> {
        self.click("Pick your bus")?;
        // The yard is complete only once drawn.
        self.game.draw_world = true;
        ensure!(
            self.wait(300, |p| !p.game.arranging()),
            "the yard never loads"
        );
        self.picture("pick your bus");
        let chosen = |p: &mut Self| p.game.yard_mut().map(|(_, s)| s.choice());
        let first = chosen(self);
        self.press(KeyCode::ArrowDown);
        let second = chosen(self);
        self.expect(first != second, "the down arrow picks no other bus");
        self.press(KeyCode::ArrowRight);
        let third = chosen(self);
        self.expect(second != third, "the right arrow picks no other livery");
        if self.sees("Doors") {
            self.click("Doors")?;
            let open = self
                .game
                .yard_mut()
                .is_some_and(|y| y.0.exhibit.tries.doors);
            self.expect(open, "the button does not open the doors");
        }
        self.press(KeyCode::Digit4);
        let angle = self.game.yard_mut().map(|y| y.0.orbit.angle);
        self.expect(
            angle == Some(Angle::Rear),
            "the 4 key does not show the rear",
        );
        self.game.draw_world = true;
        ensure!(
            self.wait(300, |p| !p.game.arranging()),
            "another bus never comes"
        );
        self.game.draw_world = false;
        self.frames(60);
        self.picture("another bus");
        self.press(KeyCode::ArrowUp);
        let last = chosen(self);
        self.expect(first == last, "the up arrow does not go back");
        Ok(())
    }

    fn suggested(&mut self) -> Result<()> {
        while !self.sees("Quit") {
            self.click("Back")?;
            self.frames(3);
        }
        self.click("Scenarios")?;
        self.click("Drive")?;
        self.wait_for_shift()
    }

    /// Every garage lists the routes which its buses serve.
    fn garages(&mut self) -> Result<()> {
        self.click("All garages")?;
        self.click_top("Boulder Division")?;
        self.frames(3);
        for route in ["JUMP", "DASH", "SKIP"] {
            let list = self.route_area();
            if self.scroll_to(route, list).is_err() {
                self.problem(&format!("Boulder's garage does not list {route}"));
            }
        }
        self.picture("Boulder garage");
        self.click("Boulder Division")?;
        self.click_top("All garages")
    }

    fn route_area(&self) -> Pos2 {
        let seen = self.seen.lock().unwrap();
        let bus = seen.iter().find(|s| s.1 == "Bus").map(|s| s.0.center());
        bus.unwrap_or_default() + vec2(0.0, 300.0)
    }

    fn weather_list(&self) -> Option<Pos2> {
        let row = *self.places("Weather").first()?;
        let seen = self.seen.lock().unwrap();
        let entry = seen
            .iter()
            .find(|(r, _)| (r.center().y - row.center().y).abs() < 12.0 && r.left() > row.right());
        entry.map(|e| e.0.center())
    }

    fn scroll_details(&mut self, text: &str) -> Result<()> {
        let at = self.places("Pick your bus").first().copied();
        let at = at.context("no button to start")?.center() - vec2(-60.0, 90.0);
        self.scroll_to(text, at)
    }

    /// Replaces the search, and picks a route by its number.
    fn route(&mut self, number: &str) -> Result<()> {
        for _ in 0..8 {
            self.press(KeyCode::Backspace);
        }
        self.type_text(number);
        self.frames(3);
        // The search box shows the number too.
        let at = self.places(number).get(1).map(Rect::center);
        self.click_at(at.with_context(|| format!("no route {number} is listed"))?);
        self.frames(3);
        Ok(())
    }
}

/// What a key can change, in words.
fn state(game: &mut Game) -> BTreeMap<&'static str, String> {
    let mut out = BTreeMap::new();
    let (rig, hud) = (game.view_mut().rig.clone(), game.config.play.hud);
    let Some(p) = game.play_mut() else { return out };
    let c = p.sim.controls.clone();
    out.insert("panel", format!("{:?}", p.panel));
    out.insert("paper", p.sim.printer.paper.to_string());
    out.insert("mouse steering", p.pedals.mouse_steering.to_string());
    out.insert("engine", p.sim.engine_on.to_string());
    out.insert("chains", p.sim.chains.to_string());
    out.insert("on foot", p.sim.foot.is_some().to_string());
    out.insert("computer", p.sim.autopilot.is_some().to_string());
    out.insert("messages", p.toasts.iter().map(|t| &*t.text).collect());
    out.insert("steering", format!("{:.2}", c.steering));
    out.insert("throttle", format!("{:.2}", c.throttle));
    out.insert("brake", format!("{:.2}", c.brake));
    out.insert("parking brake", c.parking_brake.to_string());
    out.insert("emergency brake", c.emergency_brake.to_string());
    out.insert("gear", format!("{:?}", c.gear));
    out.insert("doors", format!("{:?}", c.doors_open));
    out.insert("kneeler", c.kneel.to_string());
    out.insert("ramp", c.ramp.to_string());
    out.insert("signals", format!("{:?}", c.blinker));
    out.insert("headlights", c.headlights.to_string());
    out.insert("high beams", c.high_beams.to_string());
    out.insert("interior lights", c.interior_lights.to_string());
    out.insert("wipers", format!("{:?}", c.wipers));
    out.insert("horn", c.horn.to_string());
    out.insert("bell", c.bell.to_string());
    let subject = crate::view::subject(&p.sim, 1.0);
    let camera = rig.camera(&subject);
    out.insert("camera", format!("{:?}", rig.mode));
    out.insert("mirror", format!("{:?}", rig.look));
    // The cab shakes a little.
    let ahead = camera.rotation * glam::Vec3::X;
    out.insert("view", format!("{:.1}", ahead));
    let height = camera.position.z - subject.position.z;
    out.insert("height", format!("{height:.0}"));
    out.insert("zoom", format!("{:.2}", camera.fov_y));
    out.insert("display", hud.to_string());
    out
}

fn changed(a: &BTreeMap<&str, String>, b: &BTreeMap<&str, String>) -> Vec<String> {
    a.iter()
        .filter(|(k, v)| b.get(*k) != Some(v))
        .map(|(k, v)| format!("{k} from {v} to {}", b.get(k).map_or("nothing", |s| s)))
        .collect()
}

/// What each key changes, and whether a second press changes that back.
const EFFECTS: &[(Command, &str, bool)] = &[
    (Command::FrontDoor, "doors", true),
    (Command::RearDoor, "doors", true),
    (Command::Kneel, "kneeler", true),
    (Command::Ramp, "ramp", true),
    (Command::SignalLeft, "signals", true),
    (Command::SignalRight, "signals", true),
    (Command::Hazards, "signals", true),
    (Command::Headlights, "headlights", true),
    (Command::HighBeams, "high beams", true),
    (Command::InteriorLights, "interior lights", true),
    (Command::Wipers, "wipers", false),
    (Command::ParkingBrake, "parking brake", true),
    (Command::GearReverse, "gear", false),
    (Command::GearDrive, "gear", false),
    (Command::GearNeutral, "gear", false),
    (Command::PrintThreeHour, "paper", false),
    (Command::PrintDiscount, "paper", false),
    (Command::PrintDay, "paper", false),
    (Command::PrintAirport, "paper", false),
    // The terminal then starts up for a while.
    (Command::Engine, "engine", true),
    (Command::MouseSteer, "mouse steering", true),
    (Command::Autopilot, "computer", true),
    (Command::Hud, "display", true),
    (Command::Riders, "panel", true),
    (Command::Terminal, "panel", true),
    (Command::Duties, "panel", true),
    (Command::Camera, "camera", false),
    (Command::CameraSeat, "camera", false),
    (Command::CameraFollow, "camera", false),
    (Command::CameraPassenger, "camera", false),
    (Command::CameraCurb, "camera", false),
    (Command::CameraFree, "camera", false),
];

/// What each key changes while the player holds the key.
const HELD: &[(Command, &str)] = &[
    (Command::Accelerate, "throttle"),
    (Command::Brake, "brake"),
    (Command::SteerLeft, "steering"),
    (Command::SteerRight, "steering"),
    (Command::EmergencyBrake, "emergency brake"),
    (Command::Horn, "horn"),
    (Command::Bell, "bell"),
    (Command::GlanceLeft, "mirror"),
    (Command::GlanceRight, "mirror"),
    (Command::GlanceInterior, "mirror"),
    (Command::LookLeft, "view"),
    (Command::LookRight, "view"),
    (Command::LookUp, "view"),
    (Command::LookDown, "view"),
    (Command::ZoomIn, "zoom"),
    (Command::ZoomOut, "zoom"),
];

impl Player {
    fn code(&self, command: Command) -> Result<KeyCode> {
        let keys = self.game.config.bindings.buttons.get(&command);
        keys.into_iter()
            .flatten()
            .find_map(|b| match b {
                Button::Key(k) => Some(*k),
                _ => None,
            })
            .with_context(|| format!("no key for {}", command.label()))
    }

    fn tap(&mut self, command: Command) -> Result<()> {
        let code = self.code(command)?;
        self.press(code);
        Ok(())
    }

    fn hold(&mut self, command: Command, frames: usize) -> Result<()> {
        let code = self.code(command)?;
        self.key(code, true);
        self.frames(frames);
        self.key(code, false);
        self.frame();
        Ok(())
    }

    // ------------------------------------------------------------- Shift ----

    fn keys(&mut self) -> Result<()> {
        for &(command, what, back) in EFFECTS {
            let before = state(&mut self.game);
            self.tap(command)?;
            let after = state(&mut self.game);
            let label = command.label();
            if before[what] == after[what] {
                let said = changed(&before, &after).join(", ");
                self.problem(&format!("{label} changes no {what}, but {said:?}"));
                continue;
            }
            if !self.game.playing() {
                self.problem(&format!("{label} leaves the drive"));
                self.press(KeyCode::Escape);
            }
            if back {
                self.tap(command)?;
                let now = state(&mut self.game);
                self.expect(
                    now[what] == before[what],
                    &format!("{label} does not go back: {what} is {}", now[what]),
                );
            }
        }
        // The free camera flies with the driving keys.
        for command in [Command::MoveUp, Command::MoveDown] {
            let before = state(&mut self.game);
            self.hold(command, 20)?;
            let after = state(&mut self.game);
            let label = command.label();
            self.expect(
                before["height"] != after["height"],
                &format!("{label} fails"),
            );
        }
        self.tap(Command::CameraSeat)?;
        for &(command, what) in HELD {
            let code = self.code(command)?;
            let before = state(&mut self.game);
            self.key(code, true);
            self.frames(12);
            let during = state(&mut self.game);
            self.key(code, false);
            self.frames(20);
            let label = command.label();
            if before[what] == during[what] {
                let said = changed(&before, &during).join(", ");
                self.problem(&format!("{label} changes no {what}, but {said:?}"));
            }
            let lasts = matches!(what, "view" | "zoom" | "steering");
            let after = state(&mut self.game);
            self.expect(
                lasts || after[what] == before[what],
                &format!("{label} sticks: {what} is {}", after[what]),
            );
        }
        self.hold(Command::LookLeft, 10)?;
        let before = state(&mut self.game);
        self.tap(Command::LookAhead)?;
        self.frames(10);
        let after = state(&mut self.game);
        self.expect(
            before["view"] != after["view"],
            "Look ahead changes no view",
        );
        self.game_keys()
    }

    fn game_keys(&mut self) -> Result<()> {
        self.tap(Command::Overlay)?;
        self.frames(3);
        self.expect(self.sees(" ms"), "the frame times do not show");
        self.tap(Command::Overlay)?;
        self.tap(Command::Screenshot)?;
        let wanted = std::mem::take(&mut self.game.want_screenshot);
        self.expect(wanted, "the screenshot key takes no screenshot");
        let target = self.capture.target();
        let (format, width, height) = (target.format, target.width, target.height);
        let saved = self.game.screenshot(format, width, height)?;
        println!("  screenshot {}", saved.display());
        self.frames(3);
        for command in [Command::Greet, Command::Announce] {
            self.tap(command)?;
        }
        // Handling the chains takes fifteen minutes.
        let before = state(&mut self.game);
        self.tap(Command::Chains)?;
        let after = state(&mut self.game);
        self.expect(
            before["chains"] != after["chains"],
            "the key for chains does not put chains on",
        );
        self.tap(Command::Chains)?;
        if self.play()?.sim.controls.parking_brake {
            let before = self.play()?.sim.time;
            self.hold(Command::Hurry, 30)?;
            let passed = self.play()?.sim.time - before;
            self.expect(passed > 5.0, &format!("time does not hurry: {passed:.1} s"));
        } else {
            self.problem("the parking brake is off after its key was pressed twice");
        }
        Ok(())
    }

    fn panels(&mut self) -> Result<()> {
        use crate::ui::hud::Panel;
        for (command, panel, title) in [
            (Command::Terminal, Panel::Terminal, "Sign"),
            (Command::Riders, Panel::Riders, "Close"),
            (Command::Duties, Panel::Duties, "Duties"),
        ] {
            for way in ["Close", "Escape"] {
                self.tap(command)?;
                self.frames(3);
                self.expect(self.sees(title), &format!("{panel:?} does not show"));
                self.picture(&format!("{panel:?}"));
                let open = self.play()?.panel == panel;
                self.expect(open, &format!("{panel:?} does not open"));
                if way == "Close" {
                    self.click("Close")?;
                } else {
                    self.press(KeyCode::Escape);
                }
                let shut = self.play()?.panel == Panel::None;
                self.expect(shut, &format!("{way} does not close {panel:?}"));
                self.expect(
                    self.game.playing(),
                    &format!("{way} on {panel:?} pauses the game"),
                );
                self.resume();
            }
        }
        // Every sign, and the duties, by hand.
        self.tap(Command::Terminal)?;
        for sign in ["Garage", "Bus full", "Drop off only", "Next trip"] {
            let before = format!("{:?}", self.play()?.sim.ops.status().sign);
            self.click(sign)?;
            self.frames(3);
            let after = format!("{:?}", self.play()?.sim.ops.status().sign);
            self.expect(
                before != after,
                &format!("the sign does not change to {sign}"),
            );
        }
        self.tap(Command::Terminal)?;
        self.tap(Command::Duties)?;
        let open = |p: &mut Self| -> Result<usize> {
            let duties = p.play()?.sim.ops.status().duties;
            Ok(duties.iter().filter(|d| !d.done).count())
        };
        let before = open(self)?;
        if self.sees("Do") && !self.places("Do").is_empty() {
            self.click("Do")?;
            self.frames(5);
            let after = open(self)?;
            self.expect(after < before, "a duty stays open after a click on Do");
        }
        self.tap(Command::Duties)
    }

    /// Back to the drive after an unwanted pause.
    fn resume(&mut self) {
        if !self.game.playing() && self.sees("Paused") {
            self.press(KeyCode::Escape);
            self.frames(2);
        }
    }

    /// Each press of Escape opens or closes the pause menu once, however long
    /// the player holds the key.
    fn escapes(&mut self) -> Result<()> {
        const ESCAPE: Event = Event::Key {
            key: egui::Key::Escape,
            physical_key: Some(egui::Key::Escape),
            pressed: true,
            repeat: true,
            modifiers: Modifiers::NONE,
        };
        let holds = [1, 0, 40];
        for &held in &holds[..if self.quick { 1 } else { 3 }] {
            for (press, paused) in [(1, true), (2, false), (3, true), (4, false)] {
                self.key(KeyCode::Escape, true);
                let mut steady = true;
                for _ in 0..held {
                    self.frame();
                    steady &= self.game.playing() != paused;
                    self.events.push(ESCAPE);
                }
                // With no frame in between, both arrive at once, as after a stall.
                self.key(KeyCode::Escape, false);
                for _ in 0..10 {
                    self.frame();
                    steady &= self.game.playing() != paused;
                }
                self.expect(
                    steady && self.sees("Paused") == paused,
                    &format!("press {press} of Escape, held for {held} frames, fails"),
                );
                if held == 40 {
                    self.picture(&format!("press {press}"));
                }
            }
        }
        Ok(())
    }

    fn pausing(&mut self) -> Result<()> {
        self.press(KeyCode::Escape);
        self.frames(5);
        ensure!(self.sees("Paused"), "Escape does not pause");
        self.picture("paused");
        let before = state(&mut self.game);
        let time = self.play()?.sim.time;
        for code in [
            KeyCode::KeyF,
            KeyCode::KeyV,
            KeyCode::KeyL,
            KeyCode::Tab,
            KeyCode::KeyC,
            KeyCode::KeyO,
        ] {
            self.press(code);
        }
        let stopped = self.play()?.sim.time;
        self.expect(stopped == time, "time passes during the pause");
        self.press(KeyCode::Escape);
        self.frames(5);
        self.expect(self.game.playing(), "Escape does not end the pause");
        self.resume();
        let after = state(&mut self.game);
        let list = changed(&before, &after);
        let list: Vec<_> = list
            .into_iter()
            .filter(|c| !c.starts_with("messages") && !c.starts_with("view"))
            .collect();
        self.expect(
            list.is_empty(),
            &format!("keys from the pause reach the vehicle: {list:?}"),
        );
        self.restore(&before)?;
        self.press(KeyCode::Escape);
        self.click("Settings")?;
        self.click("Controls")?;
        self.press(KeyCode::Escape);
        self.frames(3);
        self.expect(
            self.sees("Paused"),
            "Escape in the settings does not lead back to the pause",
        );
        if self.sees("Paused") {
            self.click("Continue")?;
        }
        self.frames(3);
        self.expect(self.game.playing(), "Continue does not continue");
        self.resume();
        // The window loses the focus with a key held down.
        let code = self.code(Command::Accelerate)?;
        self.key(code, true);
        self.frames(5);
        self.game.input.release_all();
        self.game.pause();
        self.frames(3);
        self.press(KeyCode::Escape);
        self.frames(20);
        let throttle = self.play()?.sim.controls.throttle;
        self.expect(throttle < 0.05, "the accelerator sticks after a pause");
        self.key(code, false);
        Ok(())
    }

    /// Undoes what slipped through a pause, so that the later parts still work.
    fn restore(&mut self, before: &BTreeMap<&'static str, String>) -> Result<()> {
        for (what, command) in [
            ("doors", Command::FrontDoor),
            ("engine", Command::Engine),
            ("panel", Command::Pause),
            ("camera", Command::CameraSeat),
        ] {
            if state(&mut self.game)[what] != before[what] {
                self.tap(command)?;
            }
        }
        Ok(())
    }

    fn seat(&mut self) -> Result<()> {
        let sim = &self.play()?.sim;
        ensure!(sim.controls.parking_brake, "the parking brake is off");
        if !sim.controls.doors_open[0] {
            self.tap(Command::FrontDoor)?;
        }
        self.frames(60);
        self.tap(Command::Walk)?;
        self.frames(5);
        if self.play()?.sim.foot.is_none() {
            let said: Vec<_> = self.play()?.toasts.iter().map(|t| t.text.clone()).collect();
            bail!("the operator cannot leave the seat: {said:?}");
        }
        self.picture("on foot");
        let doors = self.play()?.sim.controls.doors_open.clone();
        self.tap(Command::RearDoor)?;
        let same = self.play()?.sim.controls.doors_open == doors;
        self.expect(same, "the key for the rear door works on foot");
        let place = |p: &mut Self| -> Result<glam::DVec3> {
            Ok(p.play()?.sim.foot.as_ref().context("not on foot")?.pos)
        };
        let from = place(self)?;
        self.hold(Command::Accelerate, 12)?;
        let there = place(self)?;
        self.expect(from.distance(there) > 0.2, "the operator does not walk");
        self.hold(Command::Brake, 12)?;
        self.press(KeyCode::Escape);
        self.expect(self.sees("Paused"), "Escape does not pause on foot");
        self.press(KeyCode::Escape);
        self.tap(Command::Walk)?;
        let seated = self.play()?.sim.foot.is_none();
        self.expect(seated, "the operator does not sit down again");
        self.tap(Command::FrontDoor)?;
        Ok(())
    }

    /// Pulls away and stops again, with the keys which the hints name.
    fn driving(&mut self) -> Result<()> {
        for (door, command) in [Command::FrontDoor, Command::RearDoor]
            .into_iter()
            .enumerate()
        {
            if self.play()?.sim.controls.doors_open.get(door) == Some(&true) {
                self.tap(command)?;
            }
        }
        // The computer may have lowered the bus for a customer.
        let c = &self.play()?.sim.controls;
        let (ramp, kneel) = (c.ramp, c.kneel);
        if ramp {
            self.tap(Command::Ramp)?;
            self.frames(300);
        }
        if kneel {
            self.tap(Command::Kneel)?;
            self.frames(150);
        }
        self.frames(90);
        let brake = self.code(Command::Brake)?;
        self.key(brake, true);
        self.frames(10);
        self.tap(Command::GearDrive)?;
        self.tap(Command::ParkingBrake)?;
        let held = self.play()?.sim.controls.parking_brake;
        self.expect(!held, "the parking brake does not release");
        self.key(brake, false);
        self.hold(Command::Accelerate, 150)?;
        self.picture("under way");
        let speed = self.play()?.sim.speed();
        self.expect(
            speed > 1.5,
            &format!("the bus does not move: {speed:.1} m/s"),
        );
        self.tap(Command::FrontDoor)?;
        let open = self.play()?.sim.controls.doors_open.iter().any(|&d| d);
        self.expect(!open, "the doors open while the bus moves");
        self.hold(Command::Brake, 240)?;
        let speed = self.play()?.sim.speed();
        self.expect(
            speed.abs() < 0.3,
            &format!("the bus does not stop: {speed:.1} m/s"),
        );
        self.tap(Command::ParkingBrake)
    }

    fn skipping(&mut self) -> Result<()> {
        use rtd_ops::output::Phase;
        let phase = |p: &mut Self| -> Result<Phase> { Ok(p.play()?.sim.ops.phase()) };
        for _ in 0..2 {
            let before = phase(self)?;
            self.press(KeyCode::Escape);
            self.frames(2);
            let entry = self.play()?.sim.skips();
            self.click(entry)?;
            ensure!(
                self.wait(120, |p| p.game.playing()),
                "the drive never resumes"
            );
            self.frames(5);
            let after = phase(self)?;
            self.expect(before != after, &format!("{entry} changes nothing"));
            // Enter skips a layover, but no trip by accident.
            self.tap(Command::Skip)?;
            let now = phase(self)?;
            self.expect(now == after, "Enter skips a trip");
        }
        // Back in time, so that a layover remains.
        let sim = &mut self.play()?.sim;
        let start = f64::from(sim.trip_plan().context("no trip")?.start().0);
        sim.time = start - 600.0;
        self.tap(Command::Skip)?;
        let left = start - self.play()?.sim.time;
        self.expect(
            (60.0..=120.0).contains(&left),
            &format!("{left:.0} s remain after Enter skips the layover"),
        );
        Ok(())
    }

    fn closing(&mut self) -> Result<String> {
        let p = self.play()?;
        let trip = p.sim.trip_plan().context("no trip")?;
        let at = format!("{} to {}", trip.route, trip.headsign);
        self.game.close();
        let kept = self.game.config.flags.folder.join("shift.toml").exists();
        ensure!(kept, "the shift is not saved");
        Ok(at)
    }

    fn resuming(&mut self, saved: &str) -> Result<()> {
        self.title()?;
        self.need("Resume Shift")?;
        self.need(saved)?;
        self.picture("title with a shift");
        self.click("Resume Shift")?;
        self.wait_for_shift()?;
        let trip = self.play()?.sim.trip_plan().context("no trip")?.clone();
        let now = format!("{} to {}", trip.route, trip.headsign);
        self.expect(now == saved, &format!("{now} resumes instead of {saved}"));
        Ok(())
    }

    fn ending(&mut self) -> Result<()> {
        self.press(KeyCode::Escape);
        self.click("End the shift")?;
        self.frames(3);
        self.need("End of shift")?;
        self.picture("debrief");
        self.click("Finish")?;
        self.title()?;
        self.expect(
            !self.sees("Resume Shift"),
            "a finished shift can still be resumed",
        );
        Ok(())
    }

    fn lesson(&mut self) -> Result<()> {
        self.title()?;
        self.click("Learn to Drive")?;
        self.frames(3);
        self.picture("learn");
        self.click("Bus")?;
        self.frames(3);
        self.click("Start")?;
        self.wait_for_shift()?;
        self.frames(15);
        self.need("Look to both sides.")?;
        self.picture("lesson");
        self.press(KeyCode::Enter);
        self.frames(15);
        self.need("Find the steering wheel.")?;
        self.press(KeyCode::Escape);
        self.click("Skip this step")?;
        self.frames(15);
        self.need("Look down at the pedals.")?;
        self.press(KeyCode::Escape);
        self.picture("pause in a lesson");
        self.click("Choose a lesson")?;
        self.frames(3);
        self.need("Go and stop")?;
        self.click("Back")?;
        self.frames(3);
        self.need("7 lessons")?;
        self.click("Back")?;
        self.title()
    }

    fn ride(&mut self) -> Result<&Ride> {
        self.play()?.ride.as_ref().context("nobody rides")
    }

    /// Waits until the rider sits, stands, or is outside.
    fn settles(&mut self, what: &str, on: impl Fn(Stance) -> bool) -> Result<()> {
        for _ in 0..300 {
            self.frame();
            let r = self.ride()?;
            if !r.walks() && on(r.stance) {
                return Ok(());
            }
        }
        self.problem(what);
        Ok(())
    }

    fn riding(&mut self) -> Result<()> {
        self.title()?;
        self.click("Extras")?;
        self.frames(3);
        self.click("Ride Along")?;
        ensure!(self.wait(60, |p| p.sees(" min")), "no rides are listed");
        self.click("Find a route or a street")?;
        self.route("24")?;
        self.click_where("a departure", |_, t| {
            t.ends_with(" am") || t.ends_with(" pm")
        })?;
        self.frames(3);
        self.picture("rides");
        // The field for the stop has the same name as the button below.
        self.click_top("Get on")?;
        self.wait_for_shift()?;
        self.frames(30);
        self.need("Get off")?;
        self.picture("riding");
        let first = self.ride()?.stance;
        let size = self.game.ctx.content_rect().size();
        let spots = (0..180).map(|i| {
            let share = vec2(0.05 + 0.1 * (i % 10) as f32, 0.95 - 0.05 * (i / 10) as f32);
            (size * share).to_pos2()
        });
        for at in spots {
            self.events.push(Event::PointerMoved(at));
            self.frames(2);
            if self.ride()?.aimed.is_some() {
                self.picture("a free seat");
                self.click_at(at);
                break;
            }
        }
        let other = |s| s != first && matches!(s, Stance::Seat { .. });
        self.settles("a click on a free seat does not lead there", other)?;
        self.tap(Command::Walk)?;
        let stands = |s| matches!(s, Stance::Aisle { .. });
        self.settles("the rider does not stand up", stands)?;
        let before = self.ride()?.stance;
        self.hold(Command::Accelerate, 40)?;
        let moved = self.ride()?.stance != before;
        self.expect(moved, "the rider does not walk through the aisle");
        self.tap(Command::RearDoor)?;
        let out = |s| matches!(s, Stance::Ground { .. });
        self.settles("the rider does not get off at the first stop", out)?;
        self.frames(5);
        self.picture("off the bus");
        self.tap(Command::FrontDoor)?;
        self.settles("the rider does not get back on", stands)?;
        self.press(KeyCode::Escape);
        self.frames(3);
        self.picture("pause on a ride");
        self.click("Continue")?;
        self.expect(self.game.playing(), "the ride does not go on");
        self.press(KeyCode::Escape);
        self.click("End the ride")?;
        self.title()
    }

    fn quitting(&mut self) -> Result<()> {
        self.click("Quit")?;
        ensure!(self.game.quit, "Quit does not quit");
        Ok(())
    }
}
