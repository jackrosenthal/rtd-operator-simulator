//! Flying a drone over the living city.

pub mod album;
pub mod board;
mod drone;
mod flight;
mod life;
mod limits;
mod patrons;
pub mod places;

use std::sync::Arc;

use glam::DVec2;
use rtd_world::World;
use winit::keyboard::KeyCode as Key;

use crate::config::Config;
use crate::data::{Catalog, Pending};
use crate::input::{Bindings, Button, Command, Device, Input};
use crate::sound::Sounds;
use crate::ui::explore::{Readout, StartPage};
use crate::view::View;
use crate::weather;
use drone::Drone;
pub use drone::{LENS, Wish};
use flight::{Flight, Ground, PACES};
pub use flight::{Light, Plan};
pub use places::Place;

/// Seconds for which a message shows.
const MESSAGE: f64 = 6.0;

struct Departure {
    ground: Pending<Option<Ground>>,
    plan: Plan,
    drone: Option<Drone>,
}

/// The start page, and the flight if there is one.
#[derive(Default)]
pub struct Explore {
    pub page: Option<StartPage>,
    /// Loads what the next flight needs.
    departure: Option<Departure>,
    flight: Option<Flight>,
    /// Streets of the last flight.
    landed: Option<World>,
    /// Steps of the mouse wheel since the last frame.
    pub wheel: f32,
    message: Option<(String, f64)>,
    /// Flies the drone instead of the player.
    pub script: Option<Wish>,
    /// Whether the interface stays out of the frame which becomes a picture.
    pub clean: bool,
    /// How much faster than normal the clock runs, as a position in [`PACES`].
    pub pace: usize,
}

impl Explore {
    /// Whether a flight is on, or loads.
    pub fn on(&self) -> bool {
        self.flight.is_some() || self.departure.is_some()
    }

    pub fn loading(&self) -> bool {
        self.departure.is_some() || self.flight.as_ref().is_some_and(Flight::loading)
    }

    pub fn flight(&self) -> Option<&Flight> {
        self.flight.as_ref()
    }

    pub fn flight_mut(&mut self) -> Option<&mut Flight> {
        self.flight.as_mut()
    }

    /// Streets which the last flight left.
    pub fn land(&mut self) -> Option<World> {
        self.landed.take()
    }

    pub fn say(&mut self, text: String) {
        self.message = Some((text, MESSAGE));
    }

    /// Whether the flight can go to `plan` without other streets.
    pub fn near(&self, plan: &Plan) -> bool {
        self.flight
            .as_ref()
            .is_some_and(|f| f.plan.date == plan.date)
    }

    /// Starts to load a flight.  `streets` waits for the streets, unless another
    /// flight has them.
    pub fn go(
        &mut self,
        catalog: &Arc<Catalog>,
        mut plan: Plan,
        view: &mut View,
        streets: impl FnOnce() -> Option<World> + Send + 'static,
    ) {
        if let Some((a, b)) = catalog.schedule.dates() {
            plan.date = plan.date.clamp(a, b);
        }
        self.message = None;
        let near = self.near(&plan);
        let old = self.flight.take();
        if near {
            self.flight = old.map(|f| f.jump(plan));
            return;
        }
        let drone = old.as_ref().map(|f| f.drone.clone());
        let world = old.map(|f| f.end(view)).or_else(|| self.land());
        let (catalog, date) = (catalog.clone(), plan.date);
        self.departure = Some(Departure {
            ground: Pending::spawn(move || {
                let world = world.or_else(streets)?;
                Some(Ground::load(&catalog, world, date))
            }),
            plan,
            drone,
        });
    }

    /// Ends the flight, and keeps the streets.
    pub fn end(&mut self, view: &mut View) {
        self.departure = None;
        if let Some(f) = self.flight.take() {
            let mut world = f.end(view);
            // Others ask for tiles anew.
            world.update(&[]);
            self.landed = Some(world);
        }
    }

    /// Goes on loading.  Fails when there are no streets.
    pub fn load(&mut self, catalog: &Arc<Catalog>, config: &Config, view: &mut View) -> bool {
        if let Some(d) = &self.departure
            && let Some(ground) = d.ground.poll()
            && let Some(d) = self.departure.take()
        {
            let Some(ground) = ground.flatten() else {
                return false;
            };
            let flight = Flight::new(catalog.clone(), ground, d.plan, d.drone, view);
            self.flight = Some(flight);
        }
        if let Some(f) = &mut self.flight {
            let g = &config.graphics;
            f.load(view, g.menu_distance(), g.field_of_view);
        }
        true
    }

    /// Flies on, and returns the commands for the game, and the plan for the next
    /// date once this one is over.
    pub fn fly(
        &mut self,
        dt: f64,
        mouse: glam::Vec2,
        input: &mut Input,
        config: &mut Config,
        view: &mut View,
        sounds: &mut Sounds,
    ) -> (Vec<Command>, Option<Plan>) {
        if input.take(&[Button::Key(Key::KeyH), Button::Pad(gilrs::Button::North)]) {
            config.play.drone_controls = !config.play.drone_controls;
        }
        let freeze = input.take(&[Button::Key(Key::KeyP), Button::Pad(gilrs::Button::West)]);
        if let Some(f) = self.flight.as_mut().filter(|_| freeze) {
            f.freeze();
            sounds.set_paused(self.silent());
        }
        self.hasten(input, sounds);
        if input.take(&[Button::Key(Key::KeyT), Button::Pad(gilrs::Button::Select)]) {
            config.play.drone_departures = !config.play.drone_departures;
        }
        let save = self.still() && input.take(&[Button::Pad(gilrs::Button::South)]);
        let notches = std::mem::take(&mut self.wheel);
        let wish = self
            .script
            .unwrap_or_else(|| wish(input, config, mouse, notches, dt));
        self.dim(input, dt);
        let mut commands = input.take_pressed(&config.bindings);
        if save {
            commands.push(Command::Screenshot);
        }
        if commands.contains(&Command::Hud) {
            config.play.hud = !config.play.hud;
        }
        if let Some(m) = &mut self.message {
            m.1 -= dt;
        }
        if self.message.as_ref().is_some_and(|m| m.1 <= 0.0) {
            self.message = None;
        }
        let Some(f) = &mut self.flight else {
            return (commands, None);
        };
        let g = &config.graphics;
        let pace = PACES[self.pace];
        f.fly(view, &wish, dt, pace, g.menu_distance(), g.field_of_view);
        let camera = f.camera(g.field_of_view);
        sounds.around(&f.outdoors(), &camera, dt as f32);
        f.hurry(dt, pace);
        (commands, f.overdue())
    }

    /// Whether time stands still for a picture.
    pub fn still(&self) -> bool {
        self.flight.as_ref().is_some_and(|f| f.light().is_some())
    }

    /// Whether the flight makes no sound: at a high pace, engines would whine.
    pub fn silent(&self) -> bool {
        self.still() || PACES[self.pace] > 2.0
    }

    /// Changes how fast the clock runs.
    fn hasten(&mut self, input: &mut Input, sounds: &mut Sounds) {
        use gilrs::Button as Pad;
        // The pad's cross changes the light of a still picture.
        let pad = |b| (!self.still()).then_some(Button::Pad(b));
        let mut pressed = |key, b| {
            let buttons: Vec<_> = pad(b).into_iter().chain([Button::Key(key)]).collect();
            usize::from(input.take(&buttons))
        };
        let more = pressed(Key::Period, Pad::DPadRight);
        let less = pressed(Key::Comma, Pad::DPadLeft);
        let pace = (self.pace + more).saturating_sub(less).min(PACES.len() - 1);
        if pace != self.pace {
            self.pace = pace;
            sounds.set_paused(self.silent());
        }
    }

    /// Changes the light of a still picture with a gamepad.
    fn dim(&mut self, input: &mut Input, dt: f64) {
        use gilrs::Button as Pad;
        /// Seconds of the day which pass in one.
        const PACE: f64 = 5400.0;
        let Some(f) = &mut self.flight else {
            return;
        };
        let Some(mut light) = f.light() else {
            return;
        };
        let down = |b| f64::from(u8::from(input.down(Button::Pad(b))));
        light.time += (down(Pad::DPadRight) - down(Pad::DPadLeft)) * PACE * dt;
        if input.take(&[Button::Pad(Pad::East)]) {
            let all = weather::Choice::ALL;
            let i = all.iter().position(|w| w.0 == light.weather);
            light.weather = all[i.map_or(0, |i| (i + 1) % all.len())].0;
        }
        f.set_light(Some(light));
    }

    /// What the display shows.
    pub fn readout(&self, device: Device, bindings: &Bindings) -> Option<Readout> {
        let f = self.flight.as_ref()?;
        let time = f.shown();
        let sky = f.weather();
        // After midnight, the calendar is ahead of the service day.
        let days = (time / 86_400.0).floor() as i64;
        let span = jiff::Span::new().days(days);
        Some(Readout {
            time,
            date: f.plan.date.checked_add(span).unwrap_or(f.plan.date),
            sky: sky.describe(time),
            celsius: sky.temperature(time),
            height: f.height(),
            speed: f.drone.velocity().length(),
            pace: (self.pace > 0).then(|| f.pace()),
            device,
            menu: name(bindings, Command::Pause, device),
            hide: name(bindings, Command::Hud, Device::Keyboard),
            picture: name(bindings, Command::Screenshot, Device::Keyboard),
            message: self.message.as_ref().map(|m| m.0.clone()),
        })
    }
}

/// The button of a command on the device in use.
fn name(bindings: &Bindings, command: Command, device: Device) -> Option<String> {
    let list = bindings.buttons.get(&command)?;
    let keys = device == Device::Keyboard;
    let mut fit = list.iter().filter(|b| matches!(b, Button::Key(_)) == keys);
    fit.next().map(|b| b.label())
}

/// What the player asks of the drone.
fn wish(input: &Input, config: &Config, mouse: glam::Vec2, notches: f32, dt: f64) -> Wish {
    use gilrs::{Axis, Button as Pad};
    let key = |k| f64::from(u8::from(input.down(Button::Key(k))));
    let pad = |b| f64::from(u8::from(input.down(Button::Pad(b))));
    let zone = config.steering.deadzone.max(0.08);
    let stick = |x, y| {
        let v = DVec2::new(input.stick(x).into(), input.stick(y).into());
        // Gentle near the middle.
        let push = ((v.length() - f64::from(zone)) / (1.0 - f64::from(zone))).clamp(0.0, 1.0);
        v.normalize_or_zero() * push.powf(1.6)
    };
    let (left, right) = (
        stick(Axis::LeftStickX, Axis::LeftStickY),
        stick(Axis::RightStickX, Axis::RightStickY),
    );
    let gain = 0.0025 * f64::from(config.steering.look_sensitivity);
    let trigger = |b| f64::from(input.trigger(b));
    let rise = pad(Pad::RightTrigger) - pad(Pad::LeftTrigger);
    // The pad's cross zooms by ten steps a second.
    let zoom = (pad(Pad::DPadUp) - pad(Pad::DPadDown)) * 10.0 * dt;
    let held = |c| f64::from(u8::from(input.held(&config.bindings, c)));
    let keys = (held(Command::ZoomIn) - held(Command::ZoomOut)) * 10.0 * dt;
    let limit = |v: f64| v.clamp(-1.0, 1.0);
    Wish {
        go: glam::DVec3::new(
            limit(key(Key::KeyW) - key(Key::KeyS) + left.y),
            limit(key(Key::KeyA) - key(Key::KeyD) - left.x),
            limit(key(Key::KeyE) - key(Key::KeyQ) + rise),
        ),
        turn: DVec2::new(
            limit(key(Key::ArrowLeft) - key(Key::ArrowRight) - right.x),
            limit(key(Key::ArrowUp) - key(Key::ArrowDown) + right.y),
        ),
        aim: -mouse.as_dvec2() * gain,
        fast: limit(key(Key::ShiftLeft) + key(Key::ShiftRight) + trigger(Pad::RightTrigger2)),
        slow: limit(key(Key::ControlLeft) + key(Key::ControlRight) + trigger(Pad::LeftTrigger2)),
        zoom: f64::from(notches) + zoom + keys,
    }
}
