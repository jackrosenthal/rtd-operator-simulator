//! Bus Race: input, streets, and sound around the race.

use gilrs::Button as Pad;
use rtd_race::bus::Controls;
use winit::keyboard::KeyCode;

use super::{Game, Screen, scenery};
use crate::data::Pending;
use crate::input::{Axis, Button, Command};
use crate::race::arena::Arena;
use crate::race::chase::Eyes;
use crate::race::{BusRace, Page};
use crate::ui::race::{self as pages, Go};
use crate::ui::screens::Scenic;

const SLIDE: [Button; 3] = [
    Button::Key(KeyCode::Space),
    Button::Pad(Pad::RightTrigger),
    Button::Pad(Pad::South),
];
const PICKUP: [Button; 5] = [
    Button::Key(KeyCode::KeyE),
    Button::Key(KeyCode::ShiftLeft),
    Button::Key(KeyCode::ShiftRight),
    Button::Pad(Pad::LeftTrigger),
    Button::Pad(Pad::West),
];
const RETURN: [Button; 2] = [Button::Key(KeyCode::KeyR), Button::Pad(Pad::North)];
const BACK: [Button; 2] = [Button::Key(KeyCode::KeyC), Button::Pad(Pad::East)];

impl Game {
    /// Opens the race's menu.
    pub(super) fn offer_race(&mut self) -> Option<Screen> {
        if self.race.is_none() {
            match BusRace::new(&self.config, &self.dir) {
                Ok(race) => self.race = Some(race),
                Err(e) => {
                    self.warn(&format!("Bus Race did not start: {e:#}."));
                    return Some(Screen::Title);
                }
            }
        }
        Some(Screen::Race)
    }

    pub fn race_mut(&mut self) -> Option<&mut BusRace> {
        self.race.as_mut()
    }

    /// Meters per second of the player's bus.
    pub fn race_speed(&self) -> Option<f32> {
        let run = self.race.as_ref()?.client.as_ref()?.run.as_ref()?;
        Some(run.now.racers[run.me?].bus.speed())
    }

    /// Whether others may wait for this machine's part of a race.
    pub fn racing(&self) -> bool {
        self.race.as_ref().is_some_and(|r| r.client.is_some())
    }

    /// Whether the streets of a race still load.
    pub(super) fn paving(&self) -> bool {
        let Some(race) = &self.race else { return false };
        let loads = race.arena.as_ref().is_some_and(|a| !a.clear());
        loads || race.racing() && race.arena.is_none()
    }

    fn steer(&self) -> Controls {
        let bound = |c| self.input.held(&self.config.bindings, c);
        let either = |c, key| bound(c) || self.input.down(Button::Key(key));
        let sign = |a: bool, b: bool| f32::from(a) - f32::from(b);
        let axis = |a| self.input.axis(&self.config, a);
        let steer = sign(
            either(Command::SteerLeft, KeyCode::ArrowLeft),
            either(Command::SteerRight, KeyCode::ArrowRight),
        );
        let pedal = sign(
            either(Command::Accelerate, KeyCode::ArrowUp),
            either(Command::Brake, KeyCode::ArrowDown),
        );
        let any = |list: &[Button]| list.iter().any(|&b| self.input.down(b));
        let mut buttons = 0;
        for (list, bit) in [
            (&SLIDE[..], Controls::SLIDE),
            (&PICKUP[..], Controls::PICKUP),
            (&RETURN[..], Controls::RETURN),
        ] {
            if any(list) {
                buttons |= bit;
            }
        }
        Controls::new(
            steer - axis(Axis::Steering),
            pedal + axis(Axis::Accelerator) - axis(Axis::BrakePedal),
            buttons,
        )
    }

    /// Runs the race, and the streets below the race.  Takes everything down
    /// once the player is elsewhere.
    pub(super) fn tend_race(&mut self, dt: f64) {
        let Some(mut race) = self.race.take() else {
            return;
        };
        if !matches!(self.screen, Screen::Race) {
            race.leave();
            self.unpave(&mut race);
            return;
        }
        let controls = if race.robot {
            race.robotic()
        } else if race.driving() && !race.paused {
            self.steer()
        } else {
            Controls::default()
        };
        race.update(&self.config, dt as f32, controls);
        self.pave(&mut race);
        self.roll(&mut race, dt as f32);
        self.race = Some(race);
    }

    /// Brings the streets of the race which the player should see.
    fn pave(&mut self, race: &mut BusRace) {
        let Some(load) = race.wants(self.config.graphics.live_menu) else {
            if race.client.is_none() {
                self.unpave(race);
            }
            return;
        };
        if race.arena.as_ref().is_some_and(|a| a.load == load) {
            return;
        }
        let Some((run, catalog)) = race.shown().zip(self.catalog.clone()) else {
            return;
        };
        let (track, me) = (run.track.clone(), run.me);
        if let Some(a) = race.arena.as_mut().filter(|a| a.suits(&load)) {
            a.renew(&mut self.view, load, track, &race.roster, me);
            return;
        }
        let streets = match race.arena.take() {
            Some(a) => a.close(&mut self.view),
            None => self.vacate(),
        };
        race.arena = Some(Arena::new(catalog, streets, load, track, &race.roster, me));
    }

    fn unpave(&mut self, race: &mut BusRace) {
        race.demo = None;
        self.sounds.set_paused(true);
        if let Some(a) = race.arena.take() {
            let streets = a.close(&mut self.view);
            self.streets = Some(Pending::spawn(move || streets.take()));
        }
    }

    /// Moves everything on the streets.
    fn roll(&mut self, race: &mut BusRace, dt: f32) {
        let Some(mut arena) = race.arena.take() else {
            return;
        };
        arena.stream(&mut self.view, self.config.graphics.view_distance, dt);
        if arena.bare() {
            race.trouble = Some("The streets did not load.  See the log.".to_owned());
            race.leave();
            race.arena = Some(arena);
            self.unpave(race);
            return;
        }
        let shown = !arena.loading();
        race.arena = Some(arena);
        race.report();
        let racing = race.racing();
        if shown && !racing {
            race.rehearse(dt);
        }
        // The clock of a race alone stands while the menu is open.
        let still = race.paused && race.alone();
        let dt = if still { 0.0 } else { dt };
        let eyes = Eyes {
            back: racing && !race.paused && BACK.iter().any(|&b| self.input.down(b)),
            around: !racing || finished(race),
            lens: self.config.graphics.field_of_view,
        };
        let Some(mut arena) = race.arena.take() else {
            return;
        };
        if let Some(run) = race.shown().filter(|r| r.load == arena.load) {
            arena.update(&mut self.view, run, eyes, dt);
            let quiet = !racing || still || !arena.clear();
            self.sounds.set_paused(quiet);
            if !quiet {
                self.sounds.race(&arena, run, dt);
            }
        }
        race.arena = Some(arena);
    }

    pub(super) fn race(
        &mut self,
        ui: &mut egui::Ui,
        menu: bool,
        poster: egui::TextureId,
    ) -> Option<Screen> {
        let Some(race) = &mut self.race else {
            return Some(Screen::Extras);
        };
        race.thumbs.begin();
        if race.racing() {
            if menu {
                race.pause(!race.paused);
            }
            pages::race(ui, race, self.input.device());
            return None;
        }
        let scenic = match race.arena.as_ref().filter(|a| a.drawn()) {
            Some(a) => Scenic {
                cover: a.cover(),
                caption: &a.track.course.place,
                still: None,
                poster: None,
            },
            None => scenery(&self.show, &self.still, poster),
        };
        // The page changes the race, which lends the caption.
        let (cover, still, poster) = (scenic.cover, scenic.still, scenic.poster);
        let caption = scenic.caption.to_owned();
        let scenic = Scenic {
            cover,
            caption: &caption,
            still,
            poster,
        };
        let go = pages::menu(ui, race, &scenic);
        match go? {
            Go::Back if race.client.is_some() => race.leave(),
            Go::Back if race.page != Page::Front => race.page = Page::Front,
            Go::Back => {
                self.keep_race();
                return Some(Screen::Extras);
            }
            Go::Keep => self.keep_race(),
        }
        None
    }

    fn keep_race(&mut self) {
        let Some(race) = &self.race else { return };
        let before = self.config.race.clone();
        race.keep(&mut self.config);
        if self.config.race != before
            && let Err(e) = self.config.save()
        {
            tracing::warn!("the settings were not saved: {e:#}");
        }
    }
}

/// Whether the player's bus crossed the finish.
fn finished(race: &BusRace) -> bool {
    race.shown().is_some_and(|r| {
        let done = |me| r.now.finish(&r.track, me).is_some();
        r.me.is_none_or(done)
    })
}
