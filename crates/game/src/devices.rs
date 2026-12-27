//! The screens in the cab: fills their inputs from the shift, and acts on
//! what the operator touches.

use rtd_cabui as ui;
use rtd_cabui::signs::{Odk, Sign as Board, SignKind};
use rtd_cabui::{Device, DeviceInput, Event, Image, Key, Occurrence, PrinterState};
use rtd_cabui::{light_rail, rail};
use rtd_core::vehicle::{Blinker, Gear, VehicleClass};
use rtd_ops::dispatch::{Canned, Message, Topic};
use rtd_ops::input::{Action, RailAspect, Sign};
use rtd_ops::output::{Phase, Status};
use rtd_passengers::{EventKind, FareMedia, FareProduct, Ticket};
use rtd_schedule::directions::Way;

use crate::sim::printer::Fault;
use crate::sim::{PLAYER, Player, Sim};

/// Seconds between updates.
const PERIOD: f64 = 0.05;
const PSI: f32 = 6_894.76;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Screen {
    Terminal,
    Validator,
    Farebox,
    Cluster,
    /// The sign controller.
    Controller,
    /// The paper of the ticket printer.
    Ticket,
    Sign(SignKind),
    /// Lit buttons and the display in a light rail cab.
    Buttons,
    Display,
    TrainCode,
    Announcement,
    /// Screens of a commuter rail cab.
    CabSignal,
    TrainDisplay,
    ControlDisplay,
}

impl Screen {
    /// The screen with a name in [`rtd_vehicles::VehicleModel::screens`].
    pub fn named(name: &str) -> Option<Self> {
        // The rear cab's and the other side's signs show the same.
        for (start, kind) in [
            ("sign.train", SignKind::Dash),
            ("sign.front.", SignKind::Front),
            ("sign.side.", SignKind::Side),
            ("sign.inside", SignKind::Interior),
        ] {
            if name.starts_with(start) {
                return Some(Self::Sign(kind));
            }
        }
        Some(match name {
            "terminal" => Self::Terminal,
            "validator" => Self::Validator,
            "farebox" => Self::Farebox,
            "cluster" => Self::Cluster,
            "sign.controller" => Self::Controller,
            "printer.ticket" => Self::Ticket,
            "sign.front" => Self::Sign(SignKind::Front),
            "sign.side" => Self::Sign(SignKind::Side),
            "sign.rear" => Self::Sign(SignKind::Rear),
            "sign.block" => Self::Sign(SignKind::Dash),
            "sign.interior" => Self::Sign(SignKind::Interior),
            "console.buttons" => Self::Buttons,
            "console.display" => Self::Display,
            "train_code" => Self::TrainCode,
            "announcement" => Self::Announcement,
            "cab_signal" => Self::CabSignal,
            "train_display" => Self::TrainDisplay,
            "control_display" => Self::ControlDisplay,
            _ => return None,
        })
    }
}

/// A device, with the picture which the screen shows now.
struct Panel {
    screen: Screen,
    device: Box<dyn Device>,
    image: Image,
    /// Counts redraws.
    version: u64,
}

/// What the game sees of a device's screen.
pub struct Picture<'a> {
    pub image: &'a Image,
    pub version: u64,
    /// Of a white pixel, in nits.
    pub luminance: f32,
}

pub struct Devices {
    terminal: ui::Terminal,
    terminal_image: Image,
    terminal_version: u64,
    panels: Vec<Panel>,
    input: DeviceInput,
    owed: f64,
    /// Messages already passed on, by the time received.
    read: f64,
    /// The operator logged on by employee number, but not yet to a block.
    employee: Option<String>,
    /// The sign which `input.sign.codes` last followed.
    sign: Sign,
    /// When the layover began.
    layover: Option<f64>,
    /// A lesson has the operator's attention, and the terminal stays silent.
    pub lesson: bool,
}

/// Codes of the signs which belong to no route, from `announcements.toml`.
const SIGN_CODES: [(&str, Sign); 7] = [
    ("0991", Sign::Interline),
    ("0103", Sign::DropOffOnly),
    ("03DB", Sign::BusFull),
    ("098B", Sign::Garage),
    ("098C", Sign::Garage),
    ("0990", Sign::Garage),
    ("098D", Sign::Garage),
];

fn maneuver(sim: &Sim) -> Option<ui::Maneuver> {
    let step = sim.turns.iter().find(|s| s.dist > sim.dist)?;
    Some(ui::Maneuver {
        turn: match step.way {
            Way::Left => ui::Turn::Left,
            Way::Right => ui::Turn::Right,
            Way::Straight => ui::Turn::Straight,
            Way::BearLeft => ui::Turn::KeepLeft,
            Way::BearRight => ui::Turn::KeepRight,
        },
        distance: step.dist - sim.dist,
        onto: Some(step.onto.clone()).filter(|s| !s.is_empty()),
    })
}

fn sign_code(sign: &Sign, garage: Option<&str>) -> Option<&'static str> {
    match (sign, garage) {
        (Sign::Garage, Some("east-metro")) => Some("098C"),
        (Sign::Garage, Some("boulder")) => Some("0990"),
        (Sign::Garage, Some("commerce-city")) => Some("098D"),
        _ => SIGN_CODES.iter().find(|(_, s)| s == sign).map(|c| c.0),
    }
}

/// The sign of one of the block's routes.
fn route_sign(sim: &Sim, code: &str) -> Option<Sign> {
    let directions = &sim.schedule.curated.directions;
    let trips = || (sim.trip().unwrap_or(0)..sim.ops.trip_count()).map(|t| sim.ops.trip_plan(t));
    let planned = trips()
        .find(|t| {
            let sign = directions.sign_code(&t.route, &t.headsign);
            sign.is_some_and(|s| s.code == code)
        })
        .map(|t| (&t.route, &t.headsign));
    let (route, headsign) = planned.or_else(|| {
        trips().find_map(|t| {
            let sign = directions.signs(&t.route).iter().find(|s| s.code == code)?;
            Some((&t.route, &sign.text))
        })
    })?;
    Some(Sign::Trip {
        route: route.clone(),
        headsign: headsign.clone(),
    })
}

impl Devices {
    pub fn new(sim: &Sim) -> Self {
        let trips = (0..sim.ops.trip_count())
            .map(|t| {
                let plan = sim.ops.trip_plan(t);
                ui::TripPlan {
                    route: plan.route.clone(),
                    headsign: plan.headsign.clone(),
                    stops: plan
                        .stops
                        .iter()
                        .map(|s| ui::StopPlan {
                            name: s.name.clone(),
                            arrival: s.arrival,
                            departure: s.departure,
                            timepoint: s.timepoint,
                            transfers: s.connections.clone(),
                        })
                        .collect(),
                }
            })
            .collect();
        let directions = &sim.schedule.curated.directions;
        let route_codes = (0..sim.ops.trip_count())
            .flat_map(|t| directions.signs(&sim.ops.trip_plan(t).route))
            .map(|s| s.code.clone())
            .collect();
        let status = sim.ops.status();
        let route = sim.ops.trip_plan(0).route.clone();
        let digits: String = status
            .block
            .chars()
            .rev()
            .take_while(char::is_ascii_digit)
            .collect();
        let number = digits
            .chars()
            .rev()
            .collect::<String>()
            .parse::<u32>()
            .unwrap_or(1);
        let employee = sim.ops.setup.assignment.employee.clone();
        let operator = ui::Operator {
            name: format!("Operator {employee}"),
            employee,
        };
        let input = DeviceInput {
            service_date: sim.job.date,
            vehicle: status.vehicle.clone(),
            operators: vec![operator.clone()],
            blocks: vec![ui::Block {
                radio_route: ui::radio_route(&route),
                route,
                number: number % 100,
                trips,
            }],
            assigned_block: Some(0),
            sign: ui::SignInput {
                route_codes,
                ..Default::default()
            },
            ..DeviceInput::default()
        };
        let mut terminal = ui::Terminal::booted();
        if status.operator.is_some() {
            terminal.sign_on(operator, 0, sim.trip().unwrap_or(0));
        }
        let panel = |screen, device: Box<dyn Device>| Panel {
            image: device.image(),
            screen,
            device,
            version: 0,
        };
        let panels = if sim.rail() {
            let commuter = sim.spec.class == VehicleClass::CommuterRail;
            let board = |slot, kind| panel(Screen::Sign(slot), Box::new(Board::new(kind)));
            if commuter {
                vec![
                    board(SignKind::Front, SignKind::CommuterFront),
                    board(SignKind::Side, SignKind::CommuterSide),
                    board(SignKind::Interior, SignKind::TrainInterior),
                    panel(Screen::CabSignal, Box::<rail::CabSignal>::default()),
                    panel(Screen::TrainDisplay, Box::<rail::TrainDisplay>::default()),
                    panel(
                        Screen::ControlDisplay,
                        Box::<rail::ControlDisplay>::default(),
                    ),
                ]
            } else {
                let run = number % 100;
                vec![
                    board(SignKind::Front, SignKind::TrainFront),
                    board(SignKind::Side, SignKind::TrainSide),
                    board(SignKind::Interior, SignKind::TrainInterior),
                    board(SignKind::Dash, SignKind::Dash),
                    panel(
                        Screen::Buttons,
                        Box::<light_rail::ConsoleButtons>::default(),
                    ),
                    panel(
                        Screen::Display,
                        Box::new(light_rail::ConsoleDisplay::booted().night(daylight(sim) < DUSK)),
                    ),
                    panel(
                        Screen::TrainCode,
                        Box::new(light_rail::TrainCodePanel::new(0, run as u8)),
                    ),
                    panel(
                        Screen::Announcement,
                        Box::<light_rail::AnnouncementPanel>::default(),
                    ),
                ]
            }
        } else {
            let mut list = vec![
                panel(Screen::Validator, Box::new(ui::Validator::booted())),
                panel(Screen::Farebox, Box::<ui::Farebox>::default()),
                panel(Screen::Cluster, Box::<ui::Cluster>::default()),
                panel(Screen::Controller, Box::<Odk>::default()),
                panel(Screen::Ticket, Box::<ui::PaperTicket>::default()),
            ];
            list.extend(
                [
                    SignKind::Front,
                    SignKind::Side,
                    SignKind::Rear,
                    SignKind::Dash,
                    SignKind::Interior,
                ]
                .map(|k| panel(Screen::Sign(k), Box::new(Board::new(k)))),
            );
            list
        };
        Self {
            terminal_image: terminal.image(),
            terminal,
            terminal_version: 0,
            panels,
            input,
            owed: 0.0,
            read: f64::NEG_INFINITY,
            employee: None,
            sign: Sign::Blank,
            layover: None,
            lesson: false,
        }
    }

    pub fn log_on(&self) -> ui::LogOn {
        self.terminal.log_on()
    }

    pub fn picture(&self, screen: Screen) -> Option<Picture<'_>> {
        if screen == Screen::Terminal {
            return Some(Picture {
                image: &self.terminal_image,
                version: self.terminal_version,
                luminance: self.terminal.luminance(),
            });
        }
        let p = self.panels.iter().find(|p| p.screen == screen)?;
        Some(Picture {
            image: &p.image,
            version: p.version,
            luminance: p.device.luminance(),
        })
    }

    fn device(&mut self, screen: Screen) -> Option<&mut dyn Device> {
        if screen == Screen::Terminal {
            return Some(&mut self.terminal);
        }
        self.panels
            .iter_mut()
            .find(|p| p.screen == screen)
            .map(|p| &mut *p.device as &mut dyn Device)
    }

    /// A finger on a screen, in pixels of the picture.
    pub fn touch(&mut self, screen: Screen, x: f32, y: f32) {
        if let Some(d) = self.device(screen) {
            d.touch(x, y);
        }
    }

    pub fn release(&mut self, screen: Screen) {
        if let Some(d) = self.device(screen) {
            d.release();
        }
    }

    pub fn key(&mut self, screen: Screen, key: Key) {
        if let Some(d) = self.device(screen) {
            d.key(key);
        }
    }

    /// Opens the terminal's Print screen.
    pub fn open_print(&mut self) {
        self.terminal.open_print();
    }

    /// Prints one ticket with the terminal, or returns why not.
    pub fn print(&mut self, ticket: Ticket) -> Option<&'static str> {
        self.terminal.quick_print(ticket.id());
        self.terminal.refusal()
    }

    /// Moves the terminal's highlight, for players without a pointer.
    pub fn steer(&mut self, dx: f32, dy: f32) {
        self.terminal.steer(dx, dy);
    }

    pub fn press_highlighted(&mut self) {
        self.terminal.press_cursor(true);
        self.terminal.press_cursor(false);
    }

    pub fn hide_highlight(&mut self) {
        self.terminal.hide_cursor();
    }

    /// Returns the sounds to play.
    pub fn update(
        &mut self,
        sim: &mut Sim,
        status: &Status,
        heard: &[rtd_passengers::Event],
        dt: f64,
    ) -> Vec<ui::Sound> {
        for e in heard {
            self.input
                .events
                .extend(occurrence(e, sim, self.input.fare_level));
        }
        self.owed += dt;
        if self.owed < PERIOD {
            return Vec::new();
        }
        let dt = std::mem::take(&mut self.owed) as f32;
        self.observe(sim, status);
        if let Some(b) = sim.printer.helped.take() {
            self.terminal.show_printed(b.ticket.id(), b.count);
        }
        let mut events = Vec::new();
        self.terminal.update(&self.input, dt);
        events.extend(self.terminal.events());
        if self.terminal.draw(&mut self.terminal_image) {
            self.terminal_version += 1;
        }
        for p in &mut self.panels {
            p.device.update(&self.input, dt);
            events.extend(p.device.events());
            if p.device.draw(&mut p.image) {
                p.version += 1;
            }
        }
        self.input.events.clear();
        let mut sounds = Vec::new();
        for e in events {
            if let Event::Sound(s) = e {
                sounds.push(s);
            } else {
                self.obey(e, sim, status);
            }
        }
        sounds
    }

    /// When the bus should leave the place where the bus waits.
    fn departure(&self, sim: &Sim, status: &Status) -> Option<f64> {
        let next = status.trip.as_ref()?.next.first()?;
        let due = match status.phase {
            // After a late arrival, the operator gets a minute.
            Phase::Layover { .. } => match self.layover? {
                since if since > next.scheduled => since + 60.0,
                _ => next.scheduled,
            },
            Phase::InService { .. } if next.timepoint => {
                let t = sim.ops.tracker()?;
                let arrived = t.records[next.stop].arrived?;
                let waits = arrived < next.scheduled && next.stop + 1 < t.trip.stops.len();
                waits.then_some(next.scheduled)?
            }
            _ => return None,
        };
        let lead = sim.player.lead();
        let hold = status.hold.as_ref();
        let stays = hold.is_some_and(|h| h.stop == next.stop && sim.time < h.until)
            || status.at_accident
            || status.trouble.is_some()
            || status.spill
            || status.waits_for_supervisor
            || lead.ramp > 0.02
            || lead.kneel > 0.05
            || sim.unseated() > 0;
        (!stays && lead.speed.abs() < 0.1).then_some(due)
    }

    fn observe(&mut self, sim: &Sim, status: &Status) {
        self.layover =
            matches!(status.phase, Phase::Layover { .. }).then(|| self.layover.unwrap_or(sim.time));
        self.input.departure = self.departure(sim, status);
        self.input.reminders = !sim.rail() && !sim.free() && !self.lesson;
        let lead = sim.player.lead();
        let i = &mut self.input;
        i.time = sim.time;
        i.ignition = sim.engine_on || sim.rail();
        i.ambient_light = daylight(sim);
        i.speed = lead.speed;
        i.doors_open = lead.doors.iter().any(|&d| d > 0.02);
        i.stop_requested = sim.riders.cabin(PLAYER).is_some_and(|c| c.stop_requested);
        let in_trip = matches!(
            status.phase,
            Phase::InService { .. } | Phase::Layover { .. } | Phase::TakeOver
        );
        i.progress = status
            .trip
            .as_ref()
            .zip(sim.trip())
            .filter(|_| in_trip)
            .map(|(t, trip)| ui::Progress {
                block: 0,
                trip,
                next_stop: t.next.first().map(|n| n.stop),
                distance: t.next.first().map_or(0.0, |n| n.distance),
                deviation: Some(t.deviation),
                off_route: t.off_route,
                maneuver: maneuver(sim),
            });
        i.at_stop = i
            .progress
            .as_ref()
            .is_some_and(|p| p.distance.abs() < 25.0 && p.next_stop.is_some());
        let p = &sim.printer;
        i.printer = match p.fault {
            Some(Fault::Jam) => PrinterState::PaperJam,
            Some(Fault::Offline) => PrinterState::Disconnected,
            None if p.paper == 0 || p.opened() => PrinterState::PaperOut,
            None if p.low() => PrinterState::PaperLow,
            None => PrinterState::Ready,
        };
        if let Some(ticket) = p.shows() {
            let face = ui::TicketFace {
                kind: ticket_kind(ticket),
                route: status
                    .trip
                    .as_ref()
                    .map_or(String::new(), |t| t.route.clone()),
                operator: i
                    .operators
                    .first()
                    .map_or(String::new(), |o| o.employee.clone()),
            };
            i.ticket = Some(face);
        }
        i.sign.trip = match &status.sign {
            Sign::Trip { route, headsign } => Some((route.clone(), headsign.clone())),
            _ => None,
        };
        if self.sign != status.sign {
            self.sign = status.sign.clone();
            let garage = sim.garage_id();
            i.sign.codes = [sign_code(&self.sign, garage).map(str::to_owned), None];
        }
        if let Player::Train(train) = &sim.player {
            i.rail = Some(cab(sim, train));
            i.sign.run = Some(status.block.clone());
        }
        for m in &status.radio.inbox {
            if m.time > self.read {
                self.read = m.time;
                i.events.push(Occurrence::Message {
                    text: m.text.clone(),
                    priority: m.instruction.is_some(),
                });
            }
        }
        let c = &mut i.cluster;
        c.gear = match sim.controls.gear {
            Gear::Reverse => 'R',
            Gear::Neutral => 'N',
            Gear::Drive => 'D',
        };
        c.air_primary = lead.air_pressure[0] * PSI;
        c.air_secondary = lead.air_pressure[1] * PSI;
        c.odometer += f64::from(lead.speed.abs()) * PERIOD;
        c.outside = Some(sim.weather.temperature(sim.time));
        c.telltales = telltales(sim);
    }

    fn obey(&mut self, event: Event, sim: &mut Sim, status: &Status) {
        match event {
            Event::OperatorLoggedOn { employee } => self.employee = Some(employee),
            Event::BlockLoggedOn { .. } => {
                let employee = self.employee.clone().unwrap_or_default();
                sim.act(Action::LogOn {
                    employee,
                    block: status.block.clone(),
                });
            }
            Event::OperatorLoggedOff | Event::BlockLoggedOff => sim.act(Action::LogOff),
            Event::MessageSent(c) => {
                if let Some(c) = canned(c) {
                    sim.act(Action::Send(Message::Canned(c)));
                }
            }
            Event::RequestToTalk(r) => sim.act(Action::Send(match r {
                ui::Request::Routine => Message::RequestToTalk(None),
                ui::Request::Fire => Message::PriorityRequest(Topic::Fire),
                ui::Request::Medical => Message::PriorityRequest(Topic::Medical),
                ui::Request::Police | ui::Request::OtherEmergency => {
                    Message::PriorityRequest(Topic::Security)
                }
            })),
            Event::MessageAcknowledged => sim.act(Action::AcknowledgeMessage),
            Event::FareLevelSet(level) => self.input.fare_level = level,
            Event::FareboxProgrammed { .. } => sim.act(Action::ProgramFarebox),
            Event::SignOverride { second, code } => {
                let known = SIGN_CODES.iter().find(|c| Some(c.0) == code.as_deref());
                let of_route = code.as_deref().filter(|_| !second);
                if let Some(sign) = of_route.and_then(|c| route_sign(sim, c)) {
                    self.input.sign.codes[0] = None;
                    sim.act(Action::SetSign(sign));
                    return;
                }
                self.input.sign.codes[usize::from(second)] = code;
                if let Some((_, sign)) = known.filter(|_| !second) {
                    // Shows the typed garage, even when the block ends elsewhere.
                    self.sign = sign.clone();
                    sim.act(Action::SetSign(sign.clone()));
                } else if !second
                    && self.input.sign.codes[0].is_none()
                    && let Some(t) = &status.trip
                {
                    sim.act(Action::SetSign(Sign::Trip {
                        route: t.route.clone(),
                        headsign: t.headsign.clone(),
                    }));
                }
            }
            Event::PublicMessage(n) => self.input.sign.message = n,
            Event::StationAnnounced(stop) => sim.act(Action::AnnounceStop(stop)),
            Event::PassesPrinted { product, quantity } => {
                if let Some(ticket) = Ticket::of(&product) {
                    sim.print(ticket, quantity);
                }
            }
            Event::PassesCanceled { .. } => sim.cancel_tickets(),
            Event::TestTicketPrinted => sim.print_test(),
            Event::PrinterUnlocked => sim.printer.unlock(sim.time),
            Event::PaperRealigned => sim.printer.realign(),
            _ => {}
        }
    }
}

fn ticket_kind(ticket: Ticket) -> ui::TicketKind {
    use ui::TicketKind as K;
    match ticket {
        Ticket::ThreeHour => K::ThreeHour,
        Ticket::DiscountThreeHour => K::DiscountThreeHour,
        Ticket::Day => K::Day,
        Ticket::DiscountDay => K::DiscountDay,
        Ticket::AirportDay => K::AirportDay,
        Ticket::Coupon => K::Coupon,
        Ticket::Test => K::Test,
    }
}

/// Light sensor reading below which operators want night colors.
const DUSK: f32 = 0.05;

/// What a display's light sensor reads: from 0, night, to 1, full daylight.
pub fn daylight(sim: &Sim) -> f32 {
    ambient(sim.job.date, sim.time, &sim.weather)
}

/// Daylight outdoors from 0 to 1.
pub fn ambient(date: jiff::civil::Date, time: f64, weather: &crate::weather::Day) -> f32 {
    let sky = rtd_render::Environment {
        unix_time: crate::weather::unix_time(date, time),
        ..Default::default()
    };
    let sun = sky.celestial().sun.z.asin().to_degrees();
    let clouds = weather.sky(time).clouds;
    (illuminance(sun) * (1.0 - 0.8 * clouds * clouds) / 10_000.0).min(1.0)
}

/// Lux on open ground under a clear sky, for the sun's height in degrees.
fn illuminance(sun: f32) -> f32 {
    const LOG10: [(f32, f32); 7] = [
        (-18.0, -3.0),
        (-12.0, -2.1),
        (-6.0, 0.5),
        (0.0, 2.6),
        (5.0, 3.6),
        (10.0, 4.0),
        (20.0, 4.5),
    ];
    let next = LOG10.partition_point(|p| p.0 < sun).clamp(1, 6);
    let ((x0, y0), (x1, y1)) = (LOG10[next - 1], LOG10[next]);
    let t = ((sun - x0) / (x1 - x0)).clamp(0.0, 1.0);
    10f32.powf(y0 + (y1 - y0) * t)
}

/// Both crates list the messages of the same menus.
fn canned(c: ui::Canned) -> Option<Canned> {
    let text = c.entry().1;
    Canned::MENUS
        .iter()
        .flat_map(|(_, list)| list.iter())
        .copied()
        .find(|m| m.entry().1 == text)
}

fn telltales(sim: &Sim) -> Vec<ui::Telltale> {
    use rtd_core::vehicle::Blinker;
    use ui::Telltale as T;
    let c = &sim.controls;
    let lead = sim.player.lead();
    let left = matches!(c.blinker, Blinker::Left | Blinker::Hazard);
    let right = matches!(c.blinker, Blinker::Right | Blinker::Hazard);
    [
        (left, T::LeftTurn),
        (right, T::RightTurn),
        (c.high_beams, T::HighBeam),
        (c.parking_brake, T::ParkingBrake),
        (lead.air_pressure[0] < 60.0, T::LowAir),
        (lead.doors.iter().any(|&d| d > 0.02), T::DoorOpen),
        (lead.kneel > 0.05, T::Kneeling),
        (lead.ramp > 0.02, T::RampOut),
        (lead.wheel_slip, T::WheelSlip),
    ]
    .into_iter()
    .filter_map(|(on, t)| on.then_some(t))
    .collect()
}

fn occurrence(e: &rtd_passengers::Event, sim: &Sim, level: ui::FareLevel) -> Option<Occurrence> {
    match &e.kind {
        EventKind::TapAttempt {
            product,
            media,
            valid,
        } => {
            let (message, cents) = match (valid, product, media) {
                (false, ..) => ("expired", 0),
                (_, FareProduct::ThreeHourDiscount | FareProduct::DayDiscount, _) => ("show-id", 0),
                _ if level == ui::FareLevel::Airport => ("airport", 0),
                (_, FareProduct::ThreeHour, FareMedia::MyRideCard | FareMedia::MyRideApp) => {
                    ("fare", 275)
                }
                _ => ("local", 0),
            };
            Some(Occurrence::Tapped(ui::FareResult {
                message: message.into(),
                media: match media {
                    FareMedia::MyRideCard | FareMedia::MyRideApp => "MYRIDE",
                    FareMedia::ContactlessCard | FareMedia::PhoneWallet => "TAP-N-RIDE",
                    _ => "TICKET",
                }
                .into(),
                cents,
                expires: Some(rtd_core::time::ServiceTime(sim.time as i32).pass_expiry()),
            }))
        }
        EventKind::CashInserted { cents, .. } => Some(Occurrence::CashInserted {
            cents: u32::from(*cents),
        }),
        _ => None,
    }
}

/// Meters ahead in which train control announces a lower limit.
const NOTICE: usize = 1500;

/// Instruments of a train's cab.
fn cab(sim: &Sim, train: &rtd_physics::Train) -> rail::RailInput {
    use light_rail::ConsoleButton as B;
    use rail::Indication as I;
    let (c, t) = (&sim.controls, train.telemetry());
    let limit = sim.leg.line.limit(sim.dist);
    let target = limit.and_then(|now| {
        (0..NOTICE).step_by(25).find_map(|ahead| {
            let next = sim.leg.line.limit(sim.dist + ahead as f64)?;
            (next < now - 0.5).then_some((ahead as f32, next, rail::Target::SpeedRestriction))
        })
    });
    let signal = sim.around.rail.as_ref().and_then(|r| r.signal);
    let emergency = t.brake == rtd_physics::BrakeState::Emergency;
    let open = |right: bool| {
        let mut doors = sim.spec.doors.iter().zip(&c.doors_open);
        doors.any(|(d, &open)| open && d.right_side == right)
    };
    let numbers = &sim.numbers;
    let cars = train
        .states()
        .iter()
        .enumerate()
        .map(|(k, s)| {
            let ajar = |right: bool| {
                let mut doors = sim.spec.doors.iter().zip(&s.doors);
                doors.any(|(d, &v)| v > 0.02 && d.right_side == right)
            };
            rail::Car {
                number: numbers.get(k).map(u32::to_string).unwrap_or_default(),
                doors_left: ajar(false),
                doors_right: ajar(true),
                fault: false,
            }
        })
        .collect();
    let lit = |list: &[(B, bool)]| list.iter().filter(|b| b.1).map(|b| b.0).collect();
    rail::RailInput {
        line: sim.trip_plan().map_or(String::new(), |p| p.route.clone()),
        train: sim.ops.status().block,
        cars,
        effort: c.master,
        emergency_brake: emergency,
        indications: [
            (I::TrackBrakes, t.track_brakes),
            (I::Sanding, t.sanding),
            (I::Pantograph, t.line_voltage > 0.0),
        ]
        .into_iter()
        .filter(|x| x.1)
        .map(|x| x.0)
        .collect(),
        lamps: lit(&[
            (B::PantographUp, true),
            (B::BatteryOn, true),
            (B::BreakerOn, true),
            (B::TrainStop, true),
            (B::PassengerLightsOn, c.interior_lights),
            (B::PassengerLightsOff, !c.interior_lights),
            (B::TurnLeft, c.blinker == Blinker::Left),
            (B::TurnRight, c.blinker == Blinker::Right),
            (B::Hazard, c.blinker == Blinker::Hazard),
            (B::OpenLeft, open(false)),
            (B::OpenRight, open(true)),
            (B::DoorStatus, open(false) || open(true)),
        ]),
        cab_signal: match signal.map(|s| s.aspect) {
            Some(RailAspect::Stop) => rail::Aspect::Stop,
            Some(RailAspect::Approach) => rail::Aspect::Approach,
            _ => rail::Aspect::Clear,
        },
        speed_limit: limit.unwrap_or(24.6),
        target,
        warning: sim.enforcer.warning().map(|t| t as f32),
        penalty: sim.enforcer.penalty,
        crossing: sim
            .around
            .crossing
            .map(|x| x.distance / sim.speed().max(1.0) as f32),
        ..rail::RailInput::default()
    }
}
