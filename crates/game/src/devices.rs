//! The screens in the cab: fills their inputs from the shift, and acts on
//! what the operator touches.

use rtd_cabui as ui;
use rtd_cabui::signs::{Odk, Sign as Board, SignKind};
use rtd_cabui::{Device, DeviceInput, Event, Image, Key, Occurrence};
use rtd_core::vehicle::Gear;
use rtd_ops::dispatch::{Canned, Message, Topic};
use rtd_ops::input::{Action, Sign};
use rtd_ops::output::{Phase, Status};
use rtd_passengers::{EventKind, FareMedia, FareProduct};

use crate::sim::{PLAYER, Sim};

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
    Sign(SignKind),
}

impl Screen {
    /// The screen with a name in [`rtd_vehicles::VehicleModel::screens`].
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "terminal" => Self::Terminal,
            "validator" => Self::Validator,
            "farebox" => Self::Farebox,
            "cluster" => Self::Cluster,
            "sign.controller" => Self::Controller,
            "sign.front" => Self::Sign(SignKind::Front),
            "sign.side" => Self::Sign(SignKind::Side),
            "sign.rear" => Self::Sign(SignKind::Rear),
            "sign.block" => Self::Sign(SignKind::Dash),
            "sign.interior" => Self::Sign(SignKind::Interior),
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
        let status = sim.ops.status();
        let route = sim.ops.trip_plan(0).route.clone();
        let digits: String = status
            .block
            .chars()
            .rev()
            .take_while(char::is_ascii_digit)
            .collect();
        let number = digits.chars().rev().collect::<String>().parse::<u32>();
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
                number: number.unwrap_or(1) % 100,
                trips,
            }],
            assigned_block: Some(0),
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
            Vec::new()
        } else {
            let mut list = vec![
                panel(Screen::Validator, Box::new(ui::Validator::booted())),
                panel(Screen::Farebox, Box::<ui::Farebox>::default()),
                panel(Screen::Cluster, Box::<ui::Cluster>::default()),
                panel(Screen::Controller, Box::<Odk>::default()),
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
        }
    }

    pub fn picture(&self, screen: Screen) -> Option<Picture<'_>> {
        if screen == Screen::Terminal {
            return Some(Picture {
                image: &self.terminal_image,
                version: self.terminal_version,
            });
        }
        let p = self.panels.iter().find(|p| p.screen == screen)?;
        Some(Picture {
            image: &p.image,
            version: p.version,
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

    fn observe(&mut self, sim: &Sim, status: &Status) {
        let lead = sim.player.lead();
        let i = &mut self.input;
        i.time = sim.time;
        i.ignition = sim.engine_on || sim.rail();
        i.ambient_light = daylight(sim.time);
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
                maneuver: None,
            });
        i.at_stop = i
            .progress
            .as_ref()
            .is_some_and(|p| p.distance.abs() < 25.0 && p.next_stop.is_some());
        i.sign.trip = match &status.sign {
            Sign::Trip { route, headsign } => Some((route.clone(), headsign.clone())),
            _ => None,
        };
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
            Event::StationAnnounced(stop) => sim.act(Action::AnnounceStop(stop)),
            _ => {}
        }
    }
}

/// From 0, night, to 1, day.
pub fn daylight(time: f64) -> f32 {
    let h = (time / 3600.0).rem_euclid(24.0) as f32;
    ((h - 6.5) / 1.5).min((18.0 - h) / 1.5).clamp(0.0, 1.0)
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
                expires: Some(rtd_core::time::ServiceTime(sim.time as i32 + 3 * 3600)),
            }))
        }
        EventKind::CashInserted { cents, .. } => Some(Occurrence::CashInserted {
            cents: u32::from(*cents),
        }),
        _ => None,
    }
}
