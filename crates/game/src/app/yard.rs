//! The step in which the player picks a vehicle, in the yard of a garage.

use rtd_render::Target;
use rtd_world::World;

use super::{Game, Screen};
use crate::data::{Pending, load_world};
use crate::input::Axis;
use crate::job::Job;
use crate::show::Streets;
use crate::show::garage::{Garage, Visit};
use crate::show::orbit::Frame;
use crate::ui::pick::{Outcome, PADS, Pad, PickScreen};

impl Game {
    /// Opens the step for a piece of work, or starts the work when no vehicle
    /// has a model.
    pub(super) fn offer(&mut self, job: Job) -> Option<Screen> {
        let catalog = self.catalog.clone()?;
        let chosen = self.work.as_ref().and_then(|w| w.chosen());
        let day = chosen.map(|c| c.0).filter(|d| d.date == job.date);
        let day = day.unwrap_or_else(|| catalog.schedule.day(job.date).into());
        let picks = &self.config.play.picks;
        let kept = |route: &str| picks.get(route).cloned();
        match PickScreen::new(&catalog, day, job.clone(), kept) {
            Some(p) => {
                self.pick = Some(p);
                Some(Screen::Pick)
            }
            None => {
                self.start(job, None, None);
                None
            }
        }
    }

    pub(super) fn picking(&mut self, ui: &mut egui::Ui) -> Option<Screen> {
        let (Some(p), Some(catalog)) = (&mut self.pick, self.catalog.clone()) else {
            return Some(Screen::Title);
        };
        let (units, device) = (self.config.play.units, self.input.device());
        match p.show(ui, &catalog, self.garage.as_mut(), units, device) {
            Outcome::Stay => None,
            Outcome::Back => Some(Screen::Work),
            Outcome::Drive(job) => {
                let (route, pick) = p.kept(&catalog);
                let picks = &mut self.config.play.picks;
                match pick {
                    Some(pick) => picks.insert(route, pick),
                    None => picks.remove(&route),
                };
                if let Err(e) = self.config.save() {
                    tracing::warn!("the settings were not saved: {e:#}");
                }
                self.start(*job, None, None);
                None
            }
        }
    }

    /// Reads the gamepad for the step, before other commands take the buttons.
    pub(super) fn read_pad(&mut self, dt: f64) {
        let Some(p) = self.pick.as_mut() else { return };
        if !matches!(self.screen, Screen::Pick) {
            return;
        }
        let axis = |a| self.input.axis(&self.config, a);
        let dt = dt as f32;
        let closer = axis(Axis::Accelerator) - axis(Axis::BrakePedal);
        p.pad = Pad {
            turn: [axis(Axis::LookX) * -2.2 * dt, axis(Axis::LookY) * 1.2 * dt],
            zoom: (-closer * 1.4 * dt).exp(),
            pressed: self.input.take_pad(&PADS),
        };
    }

    /// Loads the yard from the moment when the player looks at a trip, and
    /// takes the yard down when the player goes elsewhere.
    pub(super) fn tend_yard(&mut self, dt: f64) {
        let Some(catalog) = self.catalog.clone() else {
            return;
        };
        let trip = match &self.screen {
            Screen::Pick => self.pick.as_ref().map(|p| (p.day.clone(), p.vehicle)),
            Screen::Work => self.work.as_ref().and_then(|w| w.chosen()),
            _ => {
                if let Some(g) = self.garage.take() {
                    let streets = g.close(&mut self.view);
                    self.streets = Some(Pending::spawn(move || streets.take()));
                }
                return;
            }
        };
        if let Some((day, vehicle)) = trip {
            let visit = Visit::new(&day, vehicle);
            if self.garage.as_ref().is_none_or(|g| g.visit != visit) {
                let streets = self.vacate();
                let list = self.config.flags.stands.as_deref();
                let garage = Garage::new(catalog.clone(), streets, day, visit, list);
                self.garage = Some(garage);
            }
        }
        let Some(g) = &mut self.garage else { return };
        match self
            .pick
            .as_ref()
            .filter(|_| matches!(self.screen, Screen::Pick))
        {
            Some(p) => {
                let subject = p.subject(&catalog);
                g.update(&mut self.view, &subject, dt as f32, &p.frame);
            }
            None => g.wait(&mut self.view),
        }
    }

    /// Takes down whatever scene uses the streets, and brings the streets.
    pub(super) fn vacate(&mut self) -> Streets {
        if let Some(g) = self.garage.take() {
            return g.close(&mut self.view);
        }
        let show = self.show.take().map(|s| s.close(&mut self.view));
        let early = self.streets.take();
        let played: Option<World> = self.play.take().and_then(|p| p.sim.into_world());
        self.view.clear();
        self.view.tiles.clear(&mut self.view.scene);
        let dir = self.dir.clone();
        Streets::new(move || {
            played
                .or_else(|| show.and_then(Streets::take))
                .or_else(|| early.and_then(Pending::wait).flatten())
                .or_else(|| load_world(&dir))
        })
    }

    /// Whether the yard or the vehicle in there is not complete yet.
    pub fn arranging(&self) -> bool {
        matches!(self.screen, Screen::Pick)
            && self.garage.as_ref().is_none_or(|g| !g.done(&self.view))
    }

    /// Draws the yard without the menu, with the vehicle in the middle.  Returns
    /// whether the picture is complete.
    pub fn portrait(&mut self, dt: f32, target: Target<'_>) -> bool {
        let (Some(g), Some(p), Some(c)) = (&mut self.garage, &self.pick, &self.catalog) else {
            return false;
        };
        let frame = Frame {
            aspect: f64::from(target.width) / f64::from(target.height),
            free: [-1.0, -1.0, 1.0, 1.0],
        };
        g.update(&mut self.view, &p.subject(c), dt, &frame);
        g.render(&mut self.view, dt, target, |_| {});
        g.done(&self.view)
    }

    /// The yard and the choice, for pictures.
    pub fn yard_mut(&mut self) -> Option<(&mut Garage, &mut PickScreen)> {
        self.garage.as_mut().zip(self.pick.as_mut())
    }
}
