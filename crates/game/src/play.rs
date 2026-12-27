//! A shift under the player's hands: controls, cameras, display, and sound.

use std::collections::{HashMap, VecDeque};
use std::path::Path;

use glam::Vec3;
use rtd_cabui::Key;
use rtd_core::vehicle::Blinker;
use rtd_ops::career::ShiftRecord;
use rtd_ops::input::{Action, Glance};
use rtd_ops::output::{NoticeKind, Phase, Status};
use rtd_passengers::{OperatorAction, RiderId, Ticket, Tone};
use rtd_physics::DT;
use rtd_render::Camera;
use rtd_vehicles::{ControlKind, control_position, operate};

use crate::config::Config;
use crate::devices::{Devices, Screen};
use crate::input::{Command, Input, Pedals};
use crate::ride::{Ride, Wish};
use crate::save::Saved;
use crate::sim::autopilot::Autopilot;
use crate::sim::cab::{self, Switched};
use crate::sim::{PLAYER, Player, Sim, worth_showing};
use crate::sound::Sounds;
use crate::training::panel::{Choice, Scene};
use crate::training::{Eyes, News, Seen, Training, cues, lessons::Task};
use crate::ui::hud::{self, Panel, Toast};
use crate::view::View;
use crate::view::camera::{Look, Mode};
use crate::view::own::Modeled;
use crate::view::switches::switches;

/// Longer frames slow the game down instead of piling up work.
const LONGEST_FRAME: f64 = 0.1;
/// How many times faster time passes on demand.
const HURRY: f64 = 15.0;
/// Seconds before the same advice about the driving appears again.
const REPEAT: f64 = 20.0;

/// What a frame asks of the application.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Pause,
    Overlay,
    Screenshot,
    /// Another lesson, by number, or the list of lessons.
    Lesson(Option<usize>),
    Ride(Wish),
}

pub struct Play {
    pub sim: Sim,
    pub pedals: Pedals,
    /// How far the keys turn the view, from -1 to 1.
    pan: glam::Vec2,
    pub panel: Panel,
    pub toasts: Vec<Toast>,
    /// When each message about the driving last appeared.
    said: HashMap<String, f64>,
    /// What the player earned before this session.
    pub earlier: Option<ShiftRecord>,
    status: Status,
    pub devices: Devices,
    /// Seconds not yet simulated.
    owed: f64,
    /// Position between the last two physics steps.
    pub f: f64,
    saved_at: Option<(usize, usize)>,
    turning: bool,
    /// The camera sits in the operator's seat.
    seated: bool,
    /// The terminal's panel is on the left.
    aside: bool,
    /// Seconds left to hold the brake for the interlock assist.
    tap: f32,
    pub training: Option<Training>,
    /// The player is a rider, and the computer drives.
    pub ride: Option<Ride>,
    /// The drive began as a lesson, so nobody keeps a record.
    pub practice: bool,
    /// A button of the training which the player clicked.
    chosen: Option<Choice>,
    /// Whether the player looks into a mirror.
    looking: Option<Look>,
    /// The player holds a gamepad.
    pad: bool,
    /// Names of the controls for another try, the next step, and the menu.
    names: [Option<String>; 3],
    /// A switch which the player clicked, for the next frame.
    clicked: Option<Command>,
    /// A button in the cab which the player holds down.
    pressing: Option<String>,
    touching: Option<Screen>,
    /// Microseconds of simulation per frame, newest last.
    pub cost: VecDeque<f32>,
}

impl Play {
    pub fn new(sim: Sim, earlier: Option<ShiftRecord>) -> Self {
        let status = sim.ops.status();
        Self {
            devices: Devices::new(&sim),
            sim,
            pedals: Pedals::default(),
            pan: glam::Vec2::ZERO,
            panel: Panel::default(),
            toasts: Vec::new(),
            said: HashMap::new(),
            earlier,
            status,
            owed: 0.0,
            f: 1.0,
            saved_at: None,
            turning: false,
            seated: true,
            aside: false,
            tap: 0.0,
            training: None,
            ride: None,
            practice: false,
            chosen: None,
            looking: None,
            pad: false,
            names: Default::default(),
            clicked: None,
            pressing: None,
            touching: None,
            cost: VecDeque::new(),
        }
    }

    pub fn say(&mut self, text: impl Into<String>) {
        self.toasts.push(Toast {
            text: text.into(),
            color: crate::ui::theme::TEXT,
            until: self.sim.time + 5.0,
        });
    }

    /// Advances by `dt` seconds of real time.  `mouse` is the pointer's
    /// motion while the player looks around, in pixels.
    pub fn update(
        &mut self,
        dt: f64,
        input: &mut Input,
        config: &mut Config,
        view: &mut View,
        sounds: &mut Sounds,
        mouse: glam::Vec2,
    ) -> Vec<Ask> {
        let mut asks = Vec::new();
        let dt = dt.min(LONGEST_FRAME);
        if self.panel == Panel::Terminal {
            self.steer_terminal(input);
        } else {
            self.devices.hide_highlight();
        }
        config.bindings.rail = self.sim.rail();
        let mut pressed = input.take_pressed(&config.bindings);
        pressed.extend(self.clicked.take());
        let chosen = self.chosen.take();
        let chosen = chosen.or_else(|| self.choice(&pressed));
        for &c in &pressed {
            if self.allows(c) {
                self.command(c, config, view, sounds, &mut asks);
            } else {
                self.deed(c, &mut asks);
            }
        }
        self.look(input, config, view, mouse, dt as f32);
        self.looking = view.rig.look;
        self.seated = view.rig.mode == Mode::Seat;
        self.train_step(chosen, &pressed, input, config, view, sounds, dt, &mut asks);
        if self.sim.autopilot.is_none() {
            // The driving keys fly the free camera instead.
            let driving = view.rig.mode != Mode::Free && self.sim.foot.is_none();
            self.drive(driving.then_some(input), config, dt as f32);
        }
        if let (Some(name), Some(cab)) = (&self.pressing, view.cab()) {
            operate(name, 1.0, &mut self.sim.controls, &mut cab.signals);
        }

        self.sim.automatic_bags = config.assists.baggage;
        self.sim.automatic_tickets = config.assists.transfers;
        self.stride(input, config, view, dt);
        self.ride_on(input, config, view, dt as f32);

        let began = std::time::Instant::now();
        let parked = self.sim.controls.parking_brake && self.sim.speed().abs() < 0.05;
        let hurry = parked && input.held(&config.bindings, Command::Hurry);
        self.owed += if hurry { dt * HURRY } else { dt };
        let mut heard = Vec::new();
        while self.owed >= DT {
            self.owed -= DT;
            self.sim.step();
            heard.append(&mut self.sim.heard);
        }
        self.f = self.owed / DT;
        let subject = crate::view::subject(&self.sim, self.f);
        view.rig
            .follow_foot(self.sim.on_foot(self.f), &subject, dt as f32);
        if let Some(r) = &mut self.ride {
            r.follow(&self.sim, self.f, &mut view.rig, dt as f32);
        }
        self.cost.push_back(began.elapsed().as_secs_f32() * 1e6);
        if self.cost.len() > 240 {
            self.cost.pop_front();
        }

        self.devices.lesson = self.training.is_some();
        let tones = self.devices.update(&mut self.sim, &self.status, &heard, dt);
        sounds.devices(&tones);
        sounds.barrier(view.cab().map_or(0.0, |c| c.barrier()));

        let notices = std::mem::take(&mut self.sim.notices);
        // Dispatch talks to the operator alone.
        let told: &[_] = if self.ride.is_some() {
            &[]
        } else {
            &notices[..]
        };
        sounds.events(&self.sim, &heard, told);
        for n in &notices {
            match &n.kind {
                NoticeKind::Phase(Phase::Complete) => {}
                // Practice has no schedule.
                _ if self.sim.practicing() => {}
                NoticeKind::Violation(_) | NoticeKind::Coaching(_) if self.practice => {}
                _ if self.ride.is_some() => {}
                k if worth_showing(k) => {
                    let now = self.sim.time;
                    if let NoticeKind::Warning { .. } | NoticeKind::Coaching(_) = k {
                        if self.said.get(&n.text).is_some_and(|t| now - t < REPEAT) {
                            continue;
                        }
                        self.said.insert(n.text.clone(), now);
                    }
                    self.toasts.retain(|t| t.text != n.text);
                    self.toasts.extend(hud::toast(k, &n.text, now));
                }
                _ => {}
            }
        }
        let now = self.sim.time;
        self.toasts.retain(|t| t.until > now);
        self.status = self.sim.ops.status();
        self.save_progress(&config.flags.folder);
        asks
    }

    fn command(
        &mut self,
        c: Command,
        config: &mut Config,
        view: &mut View,
        sounds: &mut Sounds,
        asks: &mut Vec<Ask>,
    ) {
        let sim = &mut self.sim;
        let toggle = |panel: &mut Panel, to: Panel| {
            *panel = if *panel == to { Panel::None } else { to };
        };
        let camera = |view: &mut View, mode: Mode| {
            let subject = crate::view::subject(sim, 1.0);
            view.rig.select(mode, &subject);
        };
        match c {
            Command::Pause if self.panel != Panel::None => self.panel = Panel::None,
            Command::Pause => asks.push(Ask::Pause),
            Command::Overlay => asks.push(Ask::Overlay),
            Command::Screenshot => asks.push(Ask::Screenshot),
            Command::Hud => config.play.hud = !config.play.hud,
            Command::Camera => camera(view, view.rig.mode.next()),
            Command::CameraSeat => camera(view, Mode::Seat),
            Command::CameraFollow => camera(view, Mode::Follow),
            Command::CameraFree => camera(view, Mode::Free),
            Command::CameraPassenger => camera(view, Mode::Passenger),
            Command::CameraCurb => camera(view, Mode::Curb),
            Command::Riders => toggle(&mut self.panel, Panel::Riders),
            Command::Terminal => {
                toggle(&mut self.panel, Panel::Terminal);
                if self.panel == Panel::Terminal && sim.riders.awaiting_ticket(PLAYER).is_some() {
                    self.devices.open_print();
                }
            }
            Command::PrintThreeHour => self.print(Ticket::ThreeHour),
            Command::PrintDiscount => self.print(Ticket::DiscountThreeHour),
            Command::PrintDay => self.print(Ticket::Day),
            Command::PrintAirport => self.print(Ticket::AirportDay),
            Command::Duties => toggle(&mut self.panel, Panel::Duties),
            Command::Greet => {
                sim.talk(OperatorAction::Greet { tone: Tone::Warm });
                sounds.operator("Good to see you.");
            }
            Command::Announce
                if !sim.rail() && sim.player.lead().doors.iter().any(|&d| d > 0.5) =>
            {
                sim.act(Action::AnnounceRoute);
                if let Some(t) = sim.trip_plan() {
                    sounds.operator(&format!("Route {} to {}.", t.route, t.headsign));
                }
            }
            Command::Announce => {
                let next = sim.ops.tracker().and_then(|t| {
                    let i = t.next_stop()?;
                    Some((i, t.trip.stops[i].name.clone()))
                });
                if let Some((i, name)) = next {
                    sim.act(Action::AnnounceStop(i));
                    sounds.operator(&format!("Next stop, {name}."));
                }
            }
            Command::Walk => {
                if let Some(why) = sim.walk() {
                    self.say(why);
                }
            }
            Command::FrontDoor if sim.foot.is_some() => sim.use_target(),
            Command::RearDoor if sim.foot.is_some() => sim.use_other(),
            Command::Skip if sim.free() => {}
            Command::Skip => {
                if sim.skips_stops() {
                    self.say("Pause the game to skip a trip.");
                } else {
                    sim.skip();
                    self.pedals.reset();
                }
            }
            Command::Autopilot => {
                let on = sim.autopilot.is_none();
                sim.autopilot = on.then(|| Box::new(Autopilot::taking_over(sim)));
                self.pedals.reset();
                self.say(if on {
                    "The computer drives.  Press again to take over."
                } else {
                    "You have the wheel."
                });
            }
            Command::Engine => {
                if sim.speed().abs() < 0.3 {
                    sim.engine_on = !sim.engine_on;
                }
            }
            Command::MouseSteer => {
                self.pedals.mouse_steering = !self.pedals.mouse_steering;
                self.say(if self.pedals.mouse_steering {
                    "The mouse steers."
                } else {
                    "The mouse looks around."
                });
            }
            Command::Chains => {
                let refused = sim.switch_chains();
                let now = if sim.chains {
                    "Chains on.  Stay below 25 mph."
                } else {
                    "Chains off."
                };
                self.say(refused.unwrap_or(now));
            }
            Command::GlanceLeft => sim.look_aside(true),
            Command::GlanceRight => sim.look_aside(false),
            Command::GlanceInterior => sim.glance(Glance::InteriorMirror),
            Command::LookAhead => view.rig.center(),
            _ => {
                let speed = sim.speed() as f32;
                if let Player::Train(t) = &mut sim.player {
                    // The computer driver leaves one side locked.
                    t.enable_doors(true, true);
                }
                let spec = &sim.spec;
                match cab::press(c, &mut sim.controls, spec, speed) {
                    Switched::No => self.say(format!("{}: not now.", c.label())),
                    Switched::Yes | Switched::Unrelated => {}
                }
            }
        }
    }

    /// Touches the terminal for one ticket.
    fn print(&mut self, ticket: Ticket) {
        if !self.sim.prints_tickets() {
            self.say("Nobody pays on board here.");
        } else if let Some(why) = self.devices.print(ticket) {
            self.say(why);
        }
    }

    /// The pad's arrows and A work the terminal while the panel is open.
    fn steer_terminal(&mut self, input: &mut Input) {
        use gilrs::Button as B;
        const USED: [B; 5] = [B::DPadUp, B::DPadDown, B::DPadLeft, B::DPadRight, B::South];
        for b in input.take_pad(&USED) {
            match b {
                B::DPadUp => self.devices.steer(0.0, -1.0),
                B::DPadDown => self.devices.steer(0.0, 1.0),
                B::DPadLeft => self.devices.steer(-1.0, 0.0),
                B::DPadRight => self.devices.steer(1.0, 0.0),
                _ => self.devices.press_highlighted(),
            }
        }
    }

    fn look(
        &mut self,
        input: &Input,
        config: &Config,
        view: &mut View,
        mouse: glam::Vec2,
        dt: f32,
    ) {
        self.pad = input.device() == crate::input::Device::Pad;
        let held = |c| input.held(&config.bindings, c);
        let rig = &mut view.rig;
        rig.look = if self.ride.is_some() {
            None
        } else if held(Command::GlanceLeft) {
            Some(Look::LeftMirror)
        } else if held(Command::GlanceRight) {
            Some(Look::RightMirror)
        } else if held(Command::GlanceInterior) {
            Some(Look::Interior)
        } else {
            None
        };
        if self.pedals.mouse_steering {
            self.pedals.mouse_moved(mouse.x, config);
        } else if mouse != glam::Vec2::ZERO {
            let gain = 0.0025 * config.steering.look_sensitivity / rig.magnification();
            rig.turn(-mouse.x * gain, -mouse.y * gain);
        }
        let stick = |a| input.axis(config, a);
        use crate::input::Axis;
        let sign = |a, b| f32::from(i8::from(held(a)) - i8::from(held(b)));
        let keys = glam::vec2(
            sign(Command::LookRight, Command::LookLeft),
            sign(Command::LookUp, Command::LookDown),
        );
        self.pan += (keys * 0.6 - self.pan) * (dt * 10.0).min(1.0);
        let pan = glam::vec2(stick(Axis::LookX), stick(Axis::LookY)) + self.pan;
        if pan != glam::Vec2::ZERO {
            // A close view needs a finer aim.
            let rate = 2.2 * config.steering.look_sensitivity * dt / rig.magnification();
            rig.turn(-pan.x * rate, pan.y * rate);
        }
        rig.zoom(sign(Command::ZoomIn, Command::ZoomOut) * 8.0 * dt);
        if rig.mode == Mode::Free {
            let wish = Vec3::new(
                sign(Command::Accelerate, Command::Brake),
                sign(Command::SteerLeft, Command::SteerRight),
                sign(Command::MoveUp, Command::MoveDown),
            );
            rig.fly(wish, held(Command::Horn), dt);
        }
    }

    /// Walks with the driving keys.
    fn stride(&mut self, input: &Input, config: &Config, view: &mut View, dt: f64) {
        if self.sim.foot.is_some() {
            let fast = input.held(&config.bindings, Command::Horn);
            let pace = if fast { 3.2 } else { 1.7 };
            let heading = f64::from(view.rig.free.1);
            self.sim.stride(walks(input, config) * pace, heading, dt);
        }
    }

    fn drive(&mut self, input: Option<&Input>, config: &Config, dt: f32) {
        let sim = &mut self.sim;
        let speed = sim.speed() as f32;
        let d = input.map_or_else(Default::default, |i| {
            self.pedals.update(i, config, speed, dt)
        });
        let held = |c| input.is_some_and(|i| i.held(&config.bindings, c));
        let rail = sim.rail();
        let interlock = sim.player.lead().interlock;
        let c = &mut sim.controls;
        c.steering = d.steering;
        c.throttle = if rail { 0.0 } else { d.throttle };
        c.brake = if rail { 0.0 } else { d.brake };
        c.master = if rail { d.master } else { 0.0 };
        c.horn = held(Command::Horn);
        c.bell = held(Command::Bell);
        c.emergency_brake = held(Command::EmergencyBrake);
        c.deadman_held = config.assists.deadman || d.master != 0.0 || held(Command::Coast);

        // A tap on the brake lets the bus go once the doors have closed.
        let shut = c.doors_open.iter().all(|&o| !o) && !c.ramp && !c.kneel;
        if config.assists.interlock && !rail && interlock && shut && speed.abs() < 0.2 {
            self.tap = 0.25;
        }
        if self.tap > 0.0 {
            self.tap -= dt;
            c.brake = c.brake.max(0.6);
        }
        if let Some(t) = &mut self.training {
            if t.holds_brake(c.throttle > 0.02 || c.master > 0.02) {
                if rail {
                    c.master = c.master.min(-0.5);
                } else {
                    c.brake = c.brake.max(0.6);
                }
            }
            if let Some(cap) = t.cap() {
                let left = (cap as f32 - speed.abs()).clamp(0.0, 1.0);
                c.throttle *= left;
                if c.master > 0.0 {
                    c.master *= left;
                }
            }
        }
        let turning = sim.turning();
        if self.turning && !turning && config.assists.signals {
            let c = &mut sim.controls;
            if matches!(c.blinker, Blinker::Left | Blinker::Right) {
                c.blinker = Blinker::Off;
            }
        }
        self.turning = turning;
    }

    /// Saves after every stop.
    fn save_progress(&mut self, folder: &Path) {
        let at = self
            .sim
            .trip()
            .zip(self.sim.ops.tracker().and_then(|t| t.next_stop()));
        if at == self.saved_at {
            return;
        }
        self.saved_at = at;
        self.save(folder);
    }

    /// Begins a lesson.
    pub fn train(&mut self, lesson: usize) {
        self.practice = true;
        self.panel = Panel::None;
        self.toasts.clear();
        self.training = Some(Training::new(lesson, &mut self.sim));
        self.moved();
    }

    /// Puts the hands and the feet at rest after a jump.
    fn moved(&mut self) {
        self.pedals.reset();
        self.owed = 0.0;
        self.status = self.sim.ops.status();
        if self.sim.practicing() && self.status.operator.is_none() {
            // The terminal asks for the operator again.
            self.devices = Devices::new(&self.sim);
        }
    }

    /// Answers for a button of the training's pause menu.
    pub fn choose(&mut self, c: Choice) {
        self.chosen = Some(c);
    }

    /// What a key means to the training.
    fn choice(&self, pressed: &[Command]) -> Option<Choice> {
        let t = self.training.as_ref()?;
        let done = t.finished();
        pressed.iter().find_map(|c| match c {
            Command::Riders if t.practices() => Some(Choice::Again),
            Command::Skip if done => Some(Choice::Next),
            Command::Skip => Some(Choice::Skip),
            _ => None,
        })
    }

    /// The player gets on as a rider, in `seat` of a car or in a good one.
    pub fn board(&mut self, seat: Option<(usize, usize)>, view: &mut View) {
        self.practice = true;
        self.panel = Panel::None;
        let mut ride = Ride::new(&mut self.sim, seat);
        view.rig.mode = Mode::Passenger;
        ride.follow(&self.sim, self.f, &mut view.rig, 0.0);
        view.rig.center();
        self.ride = Some(ride);
    }

    /// Presses a key in the next frame, for scripts.
    pub fn press(&mut self, c: Command) {
        self.clicked = Some(c);
    }

    /// What a rider does with a command which belongs to the operator.
    fn deed(&mut self, c: Command, asks: &mut Vec<Ask>) {
        // The hints offer the key of a gear only on a gamepad.
        let stray = c == Command::GearDrive && !self.pad;
        let Some(r) = self.ride.as_mut().filter(|_| !stray) else {
            return;
        };
        let (says, wish) = r.command(c, &mut self.sim);
        if let Some(says) = says {
            self.say(says);
        }
        asks.extend(wish.map(Ask::Ride));
    }

    fn ride_on(&mut self, input: &Input, config: &Config, view: &View, dt: f32) {
        let wish = walks(input, config);
        if let Some(r) = &mut self.ride {
            r.step(&mut self.sim, wish, view.rig.turned(), dt);
            r.hint(&self.sim, input, config);
        }
    }

    /// The free seat under the pointer, or in the middle of the view of a
    /// player with a gamepad.
    fn seats(&mut self, ctx: &egui::Context, camera: &Camera) {
        let Some(r) = &mut self.ride else { return };
        let screen = ctx.content_rect();
        let pointer = ctx.pointer_hover_pos().filter(|_| !self.pad);
        let p = pointer.unwrap_or(screen.center());
        let found = (!ctx.egui_wants_pointer_input())
            .then(|| r.point(&self.sim, self.f, camera.position, ray(camera, screen, p)))
            .flatten();
        r.aimed = found.map(|s| s.0);
        let Some((seat, at)) = found else { return };
        if let Some(at) = project(camera, screen, at) {
            crate::ui::ride::seat(ctx, at);
        }
        if pointer.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            if ctx.input(|i| i.pointer.primary_clicked()) {
                r.sit(&mut self.sim, seat);
            }
        }
    }

    /// Whether a command works now.  Practice has no people and no work, and
    /// only a train has a place to walk.
    fn allows(&self, c: Command) -> bool {
        if self.ride.is_some() {
            return matches!(
                c,
                Command::Pause
                    | Command::Overlay
                    | Command::Screenshot
                    | Command::Hud
                    | Command::LookAhead
            );
        }
        let Some(t) = &self.training else { return true };
        if c == Command::Skip {
            return false;
        }
        !t.practices()
            || c == Command::Walk && self.sim.rail()
            || !matches!(
                c,
                Command::Riders
                    | Command::Greet
                    | Command::Duties
                    | Command::Walk
                    | Command::Autopilot
                    | Command::Chains
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn train_step(
        &mut self,
        chosen: Option<Choice>,
        pressed: &[Command],
        input: &Input,
        config: &mut Config,
        view: &mut View,
        sounds: &mut Sounds,
        dt: f64,
        asks: &mut Vec<Ask>,
    ) {
        let Some(t) = &mut self.training else {
            view.stage(&self.sim, None);
            return;
        };
        let sim = &mut self.sim;
        let mut news = match chosen {
            Some(Choice::Again) if t.finished() => {
                asks.push(Ask::Lesson(Some(t.lesson)));
                Vec::new()
            }
            Some(Choice::Again) => t.retry(sim),
            Some(Choice::Skip) => t.skip(sim),
            Some(Choice::Next) => {
                let Some(next) = t.next() else {
                    self.training = None;
                    return;
                };
                asks.push(Ask::Lesson(Some(next)));
                Vec::new()
            }
            Some(Choice::Lessons) => {
                asks.push(Ask::Lesson(None));
                Vec::new()
            }
            None => Vec::new(),
        };
        t.learn_block(sim, &config.bindings);
        let camera = view.camera(sim, self.f);
        let (position, turned) = sim.poses(self.f)[0];
        let back = turned.inverse();
        let place = t.sought().zip(view.cab()).and_then(|(n, c)| c.place(n));
        let eye = (back * (camera.position - position)).as_vec3();
        let eyes = Eyes {
            forward: (back * camera.forward().as_dvec3()).as_vec3(),
            sought: place.map(|p| p - eye),
            mirror: view.rig.look,
        };
        t.prepare(sim);
        let praise = t.watch(&Seen {
            sim,
            status: &self.status,
            devices: &self.devices,
            panel: self.panel,
            pressed,
            eyes,
            dt,
        });
        news.extend(t.proceed(sim, praise));
        let cues = t.step().map_or(&[][..], |s| s.cues);
        t.caps = cues.iter().map(|c| cues::cap(input, config, c)).collect();
        view.stage(sim, t.practices().then(|| (t.stage(), t.ground)));
        let lesson = t.lesson();
        for n in news {
            match n {
                News::Praise => sounds.devices(&[rtd_cabui::Sound::ValidatorValid]),
                News::Moved => {
                    self.moved();
                    view.rig.center();
                    view.cut();
                }
                News::Finished => {
                    let done = &mut config.play.lessons;
                    if !done.iter().any(|d| d == lesson.id) {
                        done.push(lesson.id.into());
                    }
                    if let Err(e) = config.save() {
                        tracing::warn!("the lesson was not saved: {e:#}");
                    }
                }
            }
        }
        self.names =
            [Command::Riders, Command::Skip, Command::Pause].map(|c| cues::name(input, config, c));
    }

    /// Where the control or the mirror of the lesson's step is.
    fn sought(&self, view: &mut View) -> Option<glam::DVec3> {
        let name = self.training.as_ref()?.sought()?;
        let at = view.cab()?.place(name)?;
        let (position, turned) = self.sim.poses(self.f)[0];
        Some(position + turned * at.as_dvec3())
    }

    /// A switch of the cab under the pointer.
    fn switches(&mut self, ctx: &egui::Context, config: &Config, camera: &Camera, view: &mut View) {
        let Some(p) = ctx.pointer_hover_pos() else {
            return;
        };
        if let Some(cab) = view.cab() {
            self.modeled_switches(ctx, config, camera, cab, p);
            return;
        }
        if self.sim.autopilot.is_some() || ctx.egui_wants_pointer_input() {
            return;
        }
        let subject = crate::view::subject(&self.sim, self.f);
        let found = switches(&self.sim.spec, subject.eye())
            .into_iter()
            .filter_map(|s| {
                let at = subject.position + subject.orientation * s.at.as_dvec3();
                let at = project(camera, ctx.content_rect(), at)?;
                Some((at.distance(p), at, s.command))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|f| f.0 < 20.0);
        if let Some((_, at, command)) = found {
            hud::switch(ctx, &config.bindings, Some(command), command.label(), at);
            if ctx.input(|i| i.pointer.primary_clicked()) {
                self.clicked = Some(command);
            }
        }
    }

    fn modeled_switches(
        &mut self,
        ctx: &egui::Context,
        config: &Config,
        camera: &Camera,
        cab: &mut Modeled,
        p: egui::Pos2,
    ) {
        let released = ctx.input(|i| !i.pointer.primary_down());
        if let Some(name) = self.pressing.take_if(|_| released) {
            operate(&name, 0.0, &mut self.sim.controls, &mut cab.signals);
        }
        if let Some(s) = self.touching.take_if(|_| released) {
            self.devices.release(s);
        }
        if self.sim.autopilot.is_some() || ctx.egui_wants_pointer_input() {
            return;
        }
        let screen = ctx.content_rect();
        let subject = crate::view::subject(&self.sim, self.f);
        let back = subject.orientation.inverse();
        let origin = (back * (camera.position - subject.position)).as_vec3();
        let ray = back.as_quat() * ray(camera, screen, p);
        if let Some((s, [x, y])) = cab.display(origin, ray) {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                self.devices.touch(s, x, y);
                self.touching = Some(s);
            }
            return;
        }
        let Some((control, at)) = cab.pick(origin, ray) else {
            return;
        };
        let (name, kind) = (control.name.clone(), control.kind);
        let label = control.label.clone();
        if kind == ControlKind::Analog {
            return;
        }
        let at = subject.position + subject.orientation * at.as_dvec3();
        let command = cab::command(&name);
        if let Some(at) = project(camera, screen, at) {
            let label = match command {
                Some(c) if !self.sim.rail() => c.label().to_owned(),
                _ => label,
            };
            hud::switch(ctx, &config.bindings, command, &label, at);
        }
        if !ctx.input(|i| i.pointer.primary_pressed()) {
            return;
        }
        let controls = &mut self.sim.controls;
        match (command, kind) {
            _ if !cab::door_button(&name, controls) => {}
            // These work for as long as the player holds them.
            (Some(Command::Bell | Command::Horn | Command::EmergencyBrake), _) => {
                self.pressing = Some(name);
            }
            (Some(c), _) => self.clicked = Some(c),
            _ if name == "doors" => {
                let speed = self.sim.player.speed() as f32;
                if let Switched::No = cab::door_lever(controls, speed) {
                    self.say("Stop before the doors open.");
                }
            }
            (_, ControlKind::Switch { positions }) => {
                let now = control_position(&name, controls, &cab.signals);
                let last = f32::from(positions.max(2) - 1);
                let next = (now * last).round() + 1.0;
                let to = if next > last { 0.0 } else { next / last };
                operate(&name, to, controls, &mut cab.signals);
            }
            _ => {
                if let Some(key) = farebox_key(&name) {
                    self.devices.key(Screen::Farebox, key);
                }
                self.pressing = Some(name);
            }
        }
    }

    pub fn save(&self, folder: &Path) {
        if self.practice {
            return;
        }
        if let Some(s) = Saved::new(&self.sim, self.earlier.as_ref())
            && let Err(e) = s.write(folder)
        {
            tracing::warn!("the shift was not saved: {e:#}");
        }
    }

    /// Draws the display and the panels.
    pub fn show(&mut self, ctx: &egui::Context, config: &Config, camera: &Camera, view: &mut View) {
        let status = &self.status;
        let sim = &self.sim;
        let place = |r: RiderId| {
            let rider = sim.riders.rider(r)?;
            let head = sim.rider_position(rider) + glam::DVec3::Z * 1.9;
            project(camera, ctx.content_rect(), head)
        };
        let training = self.training.is_some();
        if sim.free() && !(sim.practicing() && self.panel == Panel::Terminal) {
            self.panel = Panel::None;
        }
        hud::speech(ctx, sim, self.panel, place);
        if config.play.thoughts {
            hud::thoughts(ctx, sim, place);
        }
        // The first lesson is about the cab, which the panel would cover.
        let bare = |t: &Training| matches!(t.lesson().steps[0].task, Task::LookAround);
        if let Some(r) = &self.ride {
            if config.play.hud || r.end.is_some() {
                self.clicked = crate::ui::ride::overlay(ctx, sim, r, config);
            }
        } else if config.play.hud && !self.training.as_ref().is_some_and(bare) {
            hud::overlay(ctx, sim, config, status, training);
        }
        let hint =
            (config.play.hints && !training && sim.autopilot.is_none() && sim.foot.is_none())
                .then(|| hud::hint(sim, status, &config.bindings))
                .flatten();
        // The trip of the training has riders who ask.
        let asked = config.play.hints && training && !sim.practicing() && self.panel == Panel::None;
        let ticket = hud::ticket(sim, &config.bindings);
        // The terminal's panel says the same.
        let covered = self.panel == Panel::Terminal && ticket.is_some();
        let hint = hint
            .or_else(|| ticket.filter(|_| asked))
            .filter(|_| !covered);
        let top: f32 = if training { 226.0 } else { 96.0 };
        // Late trips add a line to the clock.
        let clock = ctx.memory(|m| m.area_rect(egui::Id::unique("clock")));
        let top = clock.map_or(top, |r| top.max(r.bottom() + 8.0));
        let hint = hint.as_deref();
        hud::messages(ctx, &self.toasts, hint, sim.time, top, self.panel);
        if let Some((text, done)) = sim.prompt() {
            hud::prompt(ctx, &config.bindings, &text, sim.other_prompt(), done);
        }
        let sought = self.sought(view);
        if let Some(t) = &mut self.training {
            let scene = Scene {
                sim: &self.sim,
                camera,
                units: config.play.units,
                looking: self.looking,
                seated: self.seated,
                panel: self.panel,
                names: self.names.clone(),
                sought,
            };
            self.chosen = t.show(ctx, &scene);
        }
        match self.panel {
            Panel::None if self.seated => self.switches(ctx, config, camera, view),
            Panel::None => self.seats(ctx, camera),
            Panel::Terminal => {
                // Leaves the farebox and the customers in view.
                let turned = view.rig.turned();
                let edge = if self.aside { -0.3 } else { -0.5 };
                self.aside = self.seated && turned < edge;
                hud::terminal(
                    ctx,
                    &mut self.sim,
                    status,
                    &mut self.devices,
                    self.aside,
                    &mut self.panel,
                );
            }
            Panel::Riders => hud::riders(ctx, &mut self.sim, status, &mut self.panel),
            Panel::Duties => hud::duties(ctx, &mut self.sim, status, &mut self.panel),
        }
    }
}

/// Where the driving keys and the sticks walk: forward and left, at most 1
/// long.
fn walks(input: &Input, config: &Config) -> glam::Vec2 {
    use crate::input::Axis;
    let held = |c| input.held(&config.bindings, c);
    let sign = |a, b| f32::from(i8::from(held(a)) - i8::from(held(b)));
    let stick = |a| input.axis(config, a);
    let wish = glam::vec2(
        sign(Command::Accelerate, Command::Brake) + stick(Axis::Accelerator)
            - stick(Axis::BrakePedal)
            + input.forward(),
        sign(Command::SteerLeft, Command::SteerRight) - stick(Axis::Steering),
    );
    wish.clamp_length_max(1.0)
}

/// The key of the farebox which a control of the cab stands for.
fn farebox_key(control: &str) -> Option<Key> {
    Some(match control.strip_prefix("farebox.")? {
        "*" => Key::Star,
        "#" => Key::Hash,
        "dump" => Key::Enter,
        digit => Key::Digit(digit.parse().ok()?),
    })
}

/// Direction from the camera through a point of the screen.
fn ray(camera: &Camera, screen: egui::Rect, p: egui::Pos2) -> Vec3 {
    let scale = (camera.fov_y / 2.0).tan() / (screen.height() / 2.0);
    let d = (p - screen.center()) * scale;
    camera.rotation * Vec3::new(1.0, -d.x, -d.y)
}

/// Where a point of the world appears on the screen, in points.
pub fn project(camera: &Camera, screen: egui::Rect, p: glam::DVec3) -> Option<egui::Pos2> {
    let v = camera.rotation.inverse() * (p - camera.position).as_vec3();
    if v.x < 0.4 {
        return None;
    }
    let scale = screen.height() / 2.0 / (camera.fov_y / 2.0).tan();
    Some(screen.center() - egui::vec2(v.y, v.z) / v.x * scale)
}
