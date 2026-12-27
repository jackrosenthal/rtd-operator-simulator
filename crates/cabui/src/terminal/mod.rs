//! INIT TOUCHmon operator terminal.

mod canned;
mod page;
mod passes;

pub use canned::Canned;

use rtd_core::time::ServiceTime;

use crate::event::{Event, Request, Sound};
use crate::gfx::{Image, Painter};
use crate::input::{
    DeviceInput, FareLevel, Occurrence, Operator, PrinterState, Ribbon, clock, dollars,
};
use crate::{Device, Key};
use page::Page;
pub(crate) use page::day_code;
use passes::{Pass, Tab};

pub const SIZE: (u32, u32) = (640, 480);

const BOOT_SECONDS: f32 = 12.0;
/// From a touch to the reaction.
const LATENCY: f32 = 0.12;
const REFRESH: f32 = 0.1;
const HOLD_SECONDS: f32 = 1.5;
const ASSIGNMENT_SECONDS: f32 = 4.0;
const RECEIPT_SECONDS: f32 = 2.5;
/// A received request leaves the status bar after this long.
const RECEIPT_SHOWN: f32 = 60.0;
const NOTICE_SECONDS: f32 = 4.0;
const CANCEL_SECONDS: f32 = 60.0;
/// Seconds between reminders to depart.
const REMINDER_PERIOD: f64 = 60.0;
/// Meters, and seconds at the current speed, before the last stop.
const LAST_STOP: f64 = 300.0;
const LAST_STOP_SECONDS: f64 = 20.0;

#[derive(Clone, Debug, PartialEq)]
enum Screen {
    OperatorId {
        entry: String,
    },
    ConfirmOperator(Operator),
    Status,
    SystemLog,
    BlockNumber {
        route: String,
        block: String,
        on_block: bool,
        /// Seconds until the automatic assignment.
        waiting: Option<f32>,
    },
    ConfirmBlock(usize),
    Trips {
        block: usize,
        selected: usize,
    },
    Home,
    /// Connections at a stop of the current trip.
    Stop(usize),
    Navigation,
    Messages {
        menu: Option<usize>,
        selected: usize,
        code: String,
    },
    SmartMedia {
        top: usize,
    },
    Fares {
        level: FareLevel,
    },
    Print,
    Settings,
    Printer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Overlay {
    TalkRequest,
    PriorityRequest,
    /// Index into the inbox.
    Message(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Login,
    Home,
    Messages,
    SmartMedia,
    Settings,
    PriorityRequest,
    TalkRequest,
    Digit(u8),
    Erase,
    Clear,
    /// Route or block entry.
    Field {
        block: bool,
    },
    /// Login, OK, Accept, Yes, and Send.
    Confirm,
    /// Back, No, and Cancel.
    Back,
    Logoff,
    BlockLogin,
    Request(Request),
    Select(usize),
    Scroll(i32),
    ReadMessages,
    Stop(usize),
    Navigation,
    OutOfBus,
    Audible,
    Fares,
    Passes,
    Level(FareLevel),
    LockFare,
    Send(Canned),
    Quantity(i8),
    Tab(Tab),
    Print(usize),
    CancelPasses,
    SystemLog,
    Brightness(i8),
    Printer,
    UnlockPaper,
    RealignPaper,
    TestPrint,
}

#[derive(Clone, Debug)]
struct Sent {
    label: String,
    age: f32,
    /// Seconds since dispatch received the request.
    received: Option<f32>,
    audible: bool,
}

#[derive(Clone, Debug)]
struct Incoming {
    time: ServiceTime,
    text: String,
    priority: bool,
    read: bool,
}

#[derive(Clone, Debug)]
struct Tap {
    time: ServiceTime,
    text: String,
    paid: String,
    ribbon: Ribbon,
}

#[derive(Clone, Copy, Debug)]
struct Press {
    action: Action,
    age: f32,
    fired: bool,
    lifted: bool,
}

#[derive(Clone, Debug)]
struct PassDesk {
    tab: Tab,
    quantity: u8,
    message: String,
    /// The latest passes, while a cancellation is possible.
    printed: Option<(u8, f32)>,
}

impl Default for PassDesk {
    fn default() -> Self {
        Self {
            tab: Tab::Local,
            quantity: 1,
            message: String::new(),
            printed: None,
        }
    }
}

impl PassDesk {
    fn show(&mut self, pass: &Pass, quantity: u8) {
        self.message = format!(
            "{quantity} x {} = {}",
            pass.label,
            dollars(pass.cents * u32::from(quantity))
        );
        self.printed = Some((quantity, 0.0));
        self.quantity = 1;
    }
}

/// Everything which a logoff clears.  Of a session with a block, the logon
/// survives a stop of the engine.
#[derive(Debug)]
struct Session {
    screen: Screen,
    overlay: Option<Overlay>,
    operator: Option<Operator>,
    /// The block, and the trip which the operator chose.
    block: Option<(usize, usize)>,
    /// Error box, and seconds left.
    notice: Option<(String, f32)>,
    sent: Option<Sent>,
    inbox: Vec<Incoming>,
    /// Newest first.
    taps: Vec<Tap>,
    out_of_bus: bool,
    fare_locked: bool,
    /// The door opened this screen, so driving off closes the screen.
    opened_by_door: bool,
    passes: PassDesk,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            screen: Screen::OperatorId {
                entry: String::new(),
            },
            overlay: None,
            operator: None,
            block: None,
            notice: None,
            sent: None,
            inbox: Vec::new(),
            taps: Vec::new(),
            out_of_bus: false,
            fare_locked: false,
            opened_by_door: false,
            passes: PassDesk::default(),
        }
    }
}

/// What the operator has to do next to log on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogOn {
    Number,
    ConfirmNumber,
    CheckStatus,
    AwaitBlock,
    AcceptBlock,
    ChooseTrip,
    Done,
}

#[derive(Debug)]
pub struct Terminal {
    /// Seconds since the ignition turned on, and `None` when off.
    on: Option<f32>,
    session: Session,
    audible: bool,
    /// From 1 to 10.
    brightness: u8,
    ambient: f32,
    press: Option<Press>,
    keys: Vec<Key>,
    /// Touches of a shortcut, still to come.
    quick: Vec<Action>,
    /// Middle of the button which a gamepad highlights.
    cursor: Option<(f32, f32)>,
    doors_open: bool,
    call: bool,
    handset_lifted: bool,
    /// The departure of the latest reminder, and the periods since then.
    reminded: Option<(f64, i64)>,
    /// Block and trip whose last stop was announced to the operator.
    ending: Option<(usize, usize)>,
    page: Page,
    stale: f32,
    painter: Painter,
    events: Vec<Event>,
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            on: None,
            session: Session::default(),
            audible: true,
            brightness: 10,
            ambient: 1.0,
            press: None,
            keys: Vec::new(),
            quick: Vec::new(),
            cursor: None,
            doors_open: false,
            call: false,
            handset_lifted: false,
            reminded: None,
            ending: None,
            page: Page::blank(),
            stale: 0.0,
            painter: Painter::default(),
            events: Vec::new(),
        }
    }
}

impl Terminal {
    /// Skips the boot, for a vehicle which already runs when the game starts.
    pub fn booted() -> Self {
        Self {
            on: Some(BOOT_SECONDS),
            ..Self::default()
        }
    }

    /// For an operator who logged on before the game started: skips the
    /// screens and their events.
    pub fn sign_on(&mut self, operator: Operator, block: usize, trip: usize) {
        self.session.operator = Some(operator);
        self.session.block = Some((block, trip));
        self.home();
    }

    pub fn log_on(&self) -> LogOn {
        match self.session.screen {
            Screen::OperatorId { .. } => LogOn::Number,
            Screen::ConfirmOperator(_) => LogOn::ConfirmNumber,
            Screen::Status | Screen::SystemLog => LogOn::CheckStatus,
            Screen::BlockNumber { .. } => LogOn::AwaitBlock,
            Screen::ConfirmBlock(_) => LogOn::AcceptBlock,
            Screen::Trips { .. } => LogOn::ChooseTrip,
            _ => LogOn::Done,
        }
    }

    fn sound(&mut self, sound: Sound) {
        self.events.push(Event::Sound(sound));
    }

    fn notice(&mut self, text: impl Into<String>) {
        self.session.notice = Some((text.into(), NOTICE_SECONDS));
    }

    fn home(&mut self) {
        self.session.screen = Screen::Home;
        self.session.overlay = None;
        self.session.opened_by_door = false;
    }

    fn send(&mut self, label: String, audible: bool) {
        self.session.sent = Some(Sent {
            label,
            age: 0.0,
            received: None,
            audible,
        });
    }

    fn send_canned(&mut self, message: Canned) {
        self.send(message.status(), false);
        self.events.push(Event::MessageSent(message));
        self.home();
    }

    fn request(&mut self, request: Request) {
        let label = match request {
            Request::Routine => "RTT",
            _ => "PRTT",
        };
        self.send(label.to_owned(), true);
        self.events.push(Event::RequestToTalk(request));
        self.home();
    }

    /// The trip in progress, or the chosen trip until operations tracks one.
    fn trip(&self, input: &DeviceInput) -> Option<(usize, usize)> {
        let (block, chosen) = self.session.block?;
        let trip = input
            .progress
            .as_ref()
            .filter(|p| p.block == block)
            .map_or(chosen, |p| p.trip);
        let trips = input.blocks.get(block)?.trips.len();
        (trip < trips).then_some((block, trip))
    }

    fn unread(&self) -> usize {
        self.session.inbox.iter().filter(|m| !m.read).count()
    }

    fn next_message(&mut self, priority: bool) {
        self.session.overlay = self
            .session
            .inbox
            .iter()
            .position(|m| !m.read && (m.priority || !priority))
            .map(Overlay::Message);
    }

    fn receive(&mut self, input: &DeviceInput) {
        for event in &input.events {
            match event {
                Occurrence::Message { text, priority } => {
                    self.session.inbox.push(Incoming {
                        time: input.now(),
                        text: text.clone(),
                        priority: *priority,
                        read: false,
                    });
                    if *priority {
                        self.sound(Sound::TerminalPriorityMessage);
                        if !matches!(self.session.overlay, Some(Overlay::Message(i)) if self.session.inbox[i].priority)
                        {
                            self.next_message(true);
                        }
                    } else {
                        self.sound(Sound::TerminalMessage);
                    }
                }
                Occurrence::Tapped(result) => {
                    let valid = result.ribbon() != Ribbon::Red;
                    let paid = result
                        .expires
                        .filter(|_| result.cents == 0 && valid)
                        .map_or_else(|| dollars(result.cents), clock);
                    self.session.taps.insert(
                        0,
                        Tap {
                            time: input.now(),
                            text: if valid {
                                result.media.clone()
                            } else {
                                result.text(input.fare_level)
                            },
                            paid,
                            ribbon: result.ribbon(),
                        },
                    );
                    self.session.taps.truncate(50);
                    if let Screen::SmartMedia { top } = &mut self.session.screen {
                        *top = 0;
                    }
                    if input.fare_level != FareLevel::Local && !self.session.fare_locked {
                        self.events.push(Event::FareLevelSet(FareLevel::Local));
                    }
                }
                Occurrence::CashInserted { .. } => {}
            }
        }
    }

    fn follow_vehicle(&mut self, input: &DeviceInput) {
        let working = self.session.block.is_some();
        if input.doors_open
            && !self.doors_open
            && input.at_stop
            && working
            && matches!(
                self.session.screen,
                Screen::Home | Screen::Stop(_) | Screen::Navigation
            )
        {
            self.session.screen = Screen::SmartMedia { top: 0 };
            self.session.opened_by_door = true;
        }
        self.doors_open = input.doors_open;
        if self.session.opened_by_door && !input.doors_open && input.speed > 1.0 {
            if matches!(
                self.session.screen,
                Screen::SmartMedia { .. } | Screen::Fares { .. } | Screen::Print
            ) {
                self.session.screen = Screen::Home;
            }
            self.session.opened_by_door = false;
        }

        if input.radio.call && !self.call {
            self.session.sent = None;
            self.sound(Sound::TerminalSingleCall);
        }
        self.call = input.radio.call;
        if input.radio.handset_lifted
            && !self.handset_lifted
            && !input.radio.call
            && self.session.sent.is_none()
        {
            self.send("RTT".to_owned(), true);
            self.events.push(Event::RequestToTalk(Request::Routine));
        }
        self.handset_lifted = input.radio.handset_lifted;

        if let (Some((block, trip)), Some(progress)) = (self.trip(input), &input.progress)
            && trip + 1 == input.blocks[block].trips.len()
            && progress.next_stop.is_none()
        {
            self.log_off_block();
        }
    }

    fn remind(&mut self, input: &DeviceInput) {
        let Some((block, trip)) = self.trip(input).filter(|_| input.reminders) else {
            return;
        };
        if let Some(at) = input.departure.filter(|&at| input.time >= at) {
            let now = (at, ((input.time - at) / REMINDER_PERIOD) as i64);
            if self.reminded != Some(now) {
                self.reminded = Some(now);
                self.sound(Sound::TerminalReminder);
            }
        }
        let last = input.blocks[block].trips[trip].stops.len().checked_sub(1);
        let near = LAST_STOP.max(f64::from(input.speed) * LAST_STOP_SECONDS);
        if self.ending != Some((block, trip))
            && input.progress.as_ref().is_some_and(|p| {
                p.next_stop == last && !p.off_route && (20.0..near).contains(&p.distance)
            })
        {
            self.ending = Some((block, trip));
            self.sound(Sound::TerminalReminder);
        }
    }

    fn log_off_block(&mut self) {
        if self.session.block.take().is_some() {
            self.events.push(Event::BlockLoggedOff);
        }
    }

    fn tick(&mut self, input: &DeviceInput, dt: f32) {
        if let Some((_, left)) = &mut self.session.notice {
            *left -= dt;
            if *left <= 0.0 {
                self.session.notice = None;
            }
        }
        if let Some(sent) = &mut self.session.sent {
            sent.age += dt;
            match &mut sent.received {
                Some(age) => {
                    *age += dt;
                    if *age > RECEIPT_SHOWN {
                        self.session.sent = None;
                    }
                }
                None if input.radio.data && sent.age > RECEIPT_SECONDS => {
                    sent.received = Some(0.0);
                    if sent.audible {
                        self.sound(Sound::TerminalRequestReceived);
                    }
                }
                None => {}
            }
        }
        if let Some((_, age)) = &mut self.session.passes.printed {
            *age += dt;
            if *age > CANCEL_SECONDS {
                self.session.passes.printed = None;
            }
        }
        if let Screen::BlockNumber { waiting, .. } = &mut self.session.screen
            && let Some(left) = waiting
        {
            *left -= dt;
            if *left <= 0.0 {
                *waiting = None;
                if let Some(block) = input.assigned_block.filter(|&b| b < input.blocks.len()) {
                    self.session.screen = Screen::ConfirmBlock(block);
                }
            }
        }
    }

    fn act(&mut self, action: Action, input: &DeviceInput) {
        self.session.notice = None;
        match action {
            Action::Login => {
                self.session.overlay = None;
                self.session.screen = Screen::OperatorId {
                    entry: String::new(),
                };
            }
            Action::Home => self.home(),
            Action::Messages => {
                self.session.overlay = None;
                self.session.screen = Screen::Messages {
                    menu: None,
                    selected: 0,
                    code: String::new(),
                };
            }
            Action::SmartMedia => {
                self.session.overlay = None;
                self.session.screen = Screen::SmartMedia { top: 0 };
            }
            Action::Settings => {
                self.session.overlay = None;
                self.session.screen = Screen::Settings;
            }
            Action::TalkRequest => self.session.overlay = Some(Overlay::TalkRequest),
            Action::PriorityRequest => self.session.overlay = Some(Overlay::PriorityRequest),
            Action::Request(request) => self.request(request),
            Action::Digit(d) => self.type_digit(d),
            Action::Erase => {
                if let Some(entry) = self.entry() {
                    entry.pop();
                }
            }
            Action::Clear => {
                if let Some(entry) = self.entry() {
                    entry.clear();
                }
            }
            Action::Field { block } => {
                if let Screen::BlockNumber { on_block, .. } = &mut self.session.screen {
                    *on_block = block;
                }
            }
            Action::Confirm => self.confirm(input),
            Action::Back => self.back(),
            Action::Logoff => self.log_off(),
            Action::BlockLogin => self.session.screen = block_entry(false),
            Action::Select(row) => match &mut self.session.screen {
                Screen::Messages { selected, .. } | Screen::Trips { selected, .. } => {
                    *selected = row;
                }
                _ => {}
            },
            Action::Scroll(by) => self.scroll(by, input),
            Action::ReadMessages => {
                self.next_message(false);
                if self.session.overlay.is_none() {
                    self.session.overlay = self
                        .session
                        .inbox
                        .len()
                        .checked_sub(1)
                        .map(Overlay::Message);
                }
            }
            Action::Stop(stop) => self.session.screen = Screen::Stop(stop),
            Action::Navigation => self.session.screen = Screen::Navigation,
            Action::OutOfBus => {
                self.session.out_of_bus = !self.session.out_of_bus;
                self.events.push(Event::OutOfBus(self.session.out_of_bus));
            }
            Action::Audible => self.audible = !self.audible,
            Action::Fares => {
                self.session.screen = Screen::Fares {
                    level: input.fare_level,
                };
            }
            Action::Passes => {
                self.session.passes = PassDesk {
                    printed: self.session.passes.printed,
                    ..PassDesk::default()
                };
                self.session.screen = Screen::Print;
            }
            Action::Level(new) => {
                if let Screen::Fares { level } = &mut self.session.screen {
                    *level = new;
                }
            }
            Action::LockFare => {
                self.session.fare_locked = !self.session.fare_locked;
                if let Screen::Fares { level } = self.session.screen {
                    let level = if self.session.fare_locked {
                        level
                    } else {
                        FareLevel::Local
                    };
                    self.events.push(Event::FareLevelSet(level));
                    self.session.screen = Screen::SmartMedia { top: 0 };
                }
            }
            Action::Send(message) => self.send_canned(message),
            Action::Quantity(by) => {
                let q = &mut self.session.passes.quantity;
                *q = q.saturating_add_signed(by).clamp(1, 9);
            }
            Action::Tab(tab) => self.session.passes.tab = tab,
            Action::Print(cell) => {
                if let Some(pass) = self
                    .session
                    .passes
                    .tab
                    .passes()
                    .get(cell)
                    .cloned()
                    .flatten()
                {
                    self.print(&pass, input);
                }
            }
            Action::CancelPasses => {
                if let Some((quantity, _)) = self.session.passes.printed.take() {
                    self.session.passes.message = format!("{quantity} canceled");
                    self.events.push(Event::PassesCanceled { quantity });
                }
            }
            Action::SystemLog => self.session.screen = Screen::SystemLog,
            Action::Brightness(by) => {
                self.brightness = self.brightness.saturating_add_signed(by).clamp(1, 10);
            }
            Action::Printer => self.session.screen = Screen::Printer,
            Action::UnlockPaper => {
                self.events.push(Event::PrinterUnlocked);
                self.notice("Paper box unlocked.  Open the lid within 30 seconds.");
            }
            Action::RealignPaper | Action::TestPrint => {
                let fault = fault(input.printer);
                if let Some(fault) = fault
                    .filter(|f| action == Action::TestPrint || *f == "No connection to printer")
                {
                    self.notice(fault);
                    return;
                }
                self.sound(Sound::TerminalPrinter);
                if action == Action::TestPrint {
                    self.notice("Test ticket printed.  Keep the ticket with the bus.");
                    self.events.push(Event::TestTicketPrinted);
                } else {
                    self.events.push(Event::PaperRealigned);
                }
            }
        }
    }

    fn entry(&mut self) -> Option<&mut String> {
        match &mut self.session.screen {
            Screen::OperatorId { entry } => Some(entry),
            Screen::BlockNumber {
                route,
                block,
                on_block,
                waiting,
            } => {
                *waiting = None;
                Some(if *on_block { block } else { route })
            }
            Screen::Messages { code, .. } => Some(code),
            _ => None,
        }
    }

    fn type_digit(&mut self, digit: u8) {
        let length = match self.session.screen {
            Screen::OperatorId { .. } => 6,
            Screen::Messages { .. } => 3,
            _ => 5,
        };
        if let Some(entry) = self.entry()
            && entry.len() < length
        {
            entry.push(char::from(b'0' + digit));
        }
    }

    fn confirm(&mut self, input: &DeviceInput) {
        match self.session.overlay {
            Some(Overlay::Message(i)) => {
                self.session.inbox[i].read = true;
                self.events.push(Event::MessageAcknowledged);
                self.session.overlay = None;
                self.next_message(true);
                return;
            }
            Some(Overlay::TalkRequest) => return self.request(Request::Routine),
            Some(Overlay::PriorityRequest) => return,
            None => {}
        }
        match self.session.screen.clone() {
            Screen::OperatorId { entry } => {
                match input.operators.iter().find(|o| o.employee == entry) {
                    Some(o) => self.session.screen = Screen::ConfirmOperator(o.clone()),
                    None => {
                        self.notice(format!("Operator {entry} not found"));
                        self.act_clear();
                    }
                }
            }
            Screen::ConfirmOperator(operator) => {
                self.events.push(Event::OperatorLoggedOn {
                    employee: operator.employee.clone(),
                });
                self.session.operator = Some(operator);
                self.session.screen = Screen::Status;
            }
            Screen::Status if !input.faults.is_empty() => self.session.screen = Screen::SystemLog,
            Screen::Status => self.session.screen = block_entry(true),
            Screen::SystemLog if self.session.block.is_none() => {
                self.session.screen = block_entry(true);
            }
            Screen::BlockNumber {
                route,
                block,
                on_block,
                ..
            } => {
                if !on_block && block.is_empty() {
                    if let Screen::BlockNumber { on_block, .. } = &mut self.session.screen {
                        *on_block = true;
                    }
                    return;
                }
                let found = input.blocks.iter().position(|b| {
                    route.parse() == Ok(b.radio_route) && block.parse() == Ok(b.number)
                });
                match found {
                    Some(i) => self.session.screen = Screen::ConfirmBlock(i),
                    None => {
                        self.notice(format!("Route {route} block {block} not found"));
                        self.session.screen = block_entry(false);
                    }
                }
            }
            Screen::ConfirmBlock(block) => {
                if let Some(b) = input.blocks.get(block) {
                    // The trip whose start is closest to the current time.
                    let now = input.now();
                    let selected = (0..b.trips.len())
                        .min_by_key(|&i| {
                            b.trips[i].start().map_or(i32::MAX, |s| (s.0 - now.0).abs())
                        })
                        .unwrap_or(0);
                    self.session.screen = Screen::Trips { block, selected };
                }
            }
            Screen::Trips { block, selected } => {
                self.log_off_block();
                self.session.block = Some((block, selected));
                self.events.push(Event::BlockLoggedOn {
                    block,
                    trip: selected,
                });
                self.home();
            }
            Screen::Messages {
                menu,
                selected,
                code,
            } => {
                if !code.is_empty() {
                    match code.parse().ok().and_then(Canned::from_code) {
                        Some(message) => self.send_canned(message),
                        None => {
                            self.notice(format!("Message {code} not found"));
                            self.act_clear();
                        }
                    }
                } else if let Some(menu) = menu {
                    self.send_canned(Canned::MENUS[menu].1[selected]);
                } else {
                    self.session.screen = Screen::Messages {
                        menu: Some(selected),
                        selected: 0,
                        code,
                    };
                }
            }
            Screen::Fares { level } => {
                self.events.push(Event::FareLevelSet(level));
                self.session.screen = Screen::SmartMedia { top: 0 };
            }
            _ => {}
        }
    }

    fn act_clear(&mut self) {
        if let Some(entry) = self.entry() {
            entry.clear();
        }
    }

    fn back(&mut self) {
        if let Some(overlay) = self.session.overlay.take() {
            if let Overlay::Message(i) = overlay
                && self.session.inbox[i].priority
                && !self.session.inbox[i].read
            {
                self.session.overlay = Some(overlay);
            }
            return;
        }
        let login = || Screen::OperatorId {
            entry: String::new(),
        };
        self.session.screen = match &self.session.screen {
            Screen::ConfirmOperator(_) | Screen::BlockNumber { .. } => login(),
            Screen::ConfirmBlock(_) | Screen::Trips { .. } => block_entry(false),
            Screen::SystemLog if self.session.block.is_none() => Screen::Status,
            Screen::SystemLog | Screen::Printer => Screen::Settings,
            Screen::Messages { menu: Some(m), .. } => Screen::Messages {
                menu: None,
                selected: *m,
                code: String::new(),
            },
            Screen::Fares { .. } | Screen::Print => Screen::SmartMedia { top: 0 },
            _ => Screen::Home,
        };
    }

    /// The block first when the block screen shows, and the operator
    /// otherwise.
    fn log_off(&mut self) {
        self.log_off_block();
        if matches!(self.session.screen, Screen::BlockNumber { .. }) {
            self.session.screen = block_entry(false);
        } else if self.session.operator.is_some() {
            self.events.push(Event::OperatorLoggedOff);
            self.session = Session::default();
        }
    }

    fn scroll(&mut self, by: i32, input: &DeviceInput) {
        let step = |i: &mut usize, len: usize| {
            *i = i
                .saturating_add_signed(by as isize)
                .min(len.saturating_sub(1));
        };
        match &mut self.session.screen {
            Screen::Messages { menu, selected, .. } => {
                step(
                    selected,
                    menu.map_or(Canned::MENUS.len(), |m| Canned::MENUS[m].1.len()),
                );
            }
            Screen::Trips { block, selected } => {
                step(
                    selected,
                    input.blocks.get(*block).map_or(0, |b| b.trips.len()),
                );
            }
            Screen::SmartMedia { top } => step(top, self.session.taps.len()),
            Screen::Fares { level } => {
                *level = if by < 0 {
                    FareLevel::Local
                } else {
                    FareLevel::Airport
                };
            }
            _ => {}
        }
    }

    fn print(&mut self, pass: &Pass, input: &DeviceInput) {
        let desk = &mut self.session.passes;
        if let Some(fault) = fault(input.printer) {
            desk.message = fault.to_owned();
            return;
        }
        let quantity = desk.quantity;
        desk.show(pass, quantity);
        self.sound(Sound::TerminalPrinter);
        self.events.push(Event::PassesPrinted {
            product: pass.product.clone(),
            quantity,
        });
    }

    /// Whether the terminal has a trip to print passes for.
    pub fn prints(&self) -> bool {
        self.refusal().is_none()
    }

    /// Why the Print screen does not open now.
    pub fn refusal(&self) -> Option<&'static str> {
        if self.on.is_none_or(|on| on < BOOT_SECONDS) {
            Some("The terminal is starting up.")
        } else if self.session.block.is_none() {
            Some("Log on to the terminal first.")
        } else if matches!(self.session.overlay, Some(Overlay::Message(_))) {
            Some("Answer the message on the terminal first.")
        } else {
            None
        }
    }

    /// Opens the Print screen, as the SmartMedia and Printer buttons do.
    pub fn open_print(&mut self) {
        if self.prints() && self.session.screen != Screen::Print {
            self.session.overlay = None;
            self.session.passes = PassDesk {
                printed: self.session.passes.printed,
                ..PassDesk::default()
            };
            // Driving off closes the screen, also when a hand opened it.
            self.session.opened_by_door = true;
            self.session.screen = Screen::Print;
        }
    }

    /// Whether the Print screen shows.
    pub fn printing(&self) -> bool {
        self.session.screen == Screen::Print && self.session.overlay.is_none()
    }

    /// Prints one pass for a product id of `fares.toml`, for a shortcut of
    /// the host: opens the Print screen, and touches the buttons there.
    pub fn quick_print(&mut self, product: &str) {
        let Some((tab, cell)) = passes::find(product).filter(|_| self.prints()) else {
            return;
        };
        self.open_print();
        self.sound(Sound::TerminalTouch);
        self.quick.extend([Action::Tab(tab), Action::Print(cell)]);
    }

    /// Shows passes which somebody else printed, e.g., an assistant, without
    /// events.
    pub fn show_printed(&mut self, product: &str, quantity: u8) {
        let Some((tab, cell)) = passes::find(product).filter(|_| self.prints()) else {
            return;
        };
        self.open_print();
        self.session.passes.tab = tab;
        if let Some(pass) = &tab.passes()[cell] {
            self.session.passes.show(pass, quantity);
        }
        self.sound(Sound::TerminalPrinter);
    }

    /// Moves a highlight to the next button in a direction, for a gamepad.
    pub fn steer(&mut self, dx: f32, dy: f32) {
        self.cursor = self.page.next_button(self.cursor, dx, dy);
    }

    /// Touches the highlighted button.  With `down` false, lifts the finger.
    pub fn press_cursor(&mut self, down: bool) {
        match self.cursor.filter(|_| down) {
            Some((x, y)) => self.touch(x, y),
            None => self.release(),
        }
    }

    pub fn hide_cursor(&mut self) {
        self.cursor = None;
    }
}

/// Why the printer cannot print.
fn fault(state: PrinterState) -> Option<&'static str> {
    match state {
        PrinterState::Ready | PrinterState::PaperLow => None,
        PrinterState::PaperOut => Some("Paper Out"),
        PrinterState::PaperJam => Some("Paper Jam"),
        PrinterState::Disconnected => Some("No connection to printer"),
    }
}

fn block_entry(waiting: bool) -> Screen {
    Screen::BlockNumber {
        route: String::new(),
        block: String::new(),
        on_block: false,
        waiting: waiting.then_some(ASSIGNMENT_SECONDS),
    }
}

impl Device for Terminal {
    fn size(&self) -> (u32, u32) {
        SIZE
    }

    fn update(&mut self, input: &DeviceInput, dt: f32) {
        self.ambient = input.ambient_light;
        if !input.ignition {
            if self.on.take().is_some() {
                let last = std::mem::take(&mut self.session);
                if last.operator.is_some() && last.block.is_some() {
                    self.session = Session {
                        screen: Screen::Home,
                        operator: last.operator,
                        block: last.block,
                        ..Session::default()
                    };
                }
                self.press = None;
            }
            self.keys.clear();
            self.page = Page::blank();
            return;
        }
        let on = self.on.get_or_insert(0.0);
        *on += dt;
        if *on < BOOT_SECONDS {
            self.keys.clear();
            self.press = None;
            self.page = Page::boot(*on / BOOT_SECONDS);
            return;
        }

        self.tick(input, dt);
        self.receive(input);
        self.follow_vehicle(input);
        self.remind(input);

        let mut changed = !input.events.is_empty();
        for action in std::mem::take(&mut self.quick) {
            if self.session.screen == Screen::Print {
                self.act(action, input);
                changed = true;
            }
        }
        for key in std::mem::take(&mut self.keys) {
            let action = match key {
                Key::Digit(d) => Action::Digit(d),
                Key::Star => Action::Erase,
                Key::Hash => Action::Clear,
                Key::Enter => Action::Confirm,
                Key::Up => Action::Scroll(-1),
                Key::Down => Action::Scroll(1),
                Key::Back => Action::Back,
            };
            // Keys obey the same buttons as touch.
            if self.page.offers(action) {
                self.act(action, input);
                self.page = Page::build(self, input);
            }
        }
        if let Some(mut press) = self.press.take() {
            press.age += dt;
            let delay = if press.action == Action::UnlockPaper {
                HOLD_SECONDS
            } else {
                LATENCY
            };
            if !press.fired && press.age >= delay {
                press.fired = true;
                self.act(press.action, input);
                changed = true;
            }
            let abandoned = press.lifted && press.action == Action::UnlockPaper;
            if !abandoned && !(press.fired && press.lifted) {
                self.press = Some(press);
            } else {
                changed = true;
            }
        }
        self.stale += dt;
        if changed || self.stale >= REFRESH {
            self.stale = 0.0;
            self.page = Page::build(self, input);
        }
    }

    fn touch(&mut self, x: f32, y: f32) {
        if let Some(action) = self.page.hit(x, y) {
            self.sound(Sound::TerminalTouch);
            self.press = Some(Press {
                action,
                age: 0.0,
                fired: false,
                lifted: false,
            });
        }
    }

    fn release(&mut self) {
        if let Some(press) = &mut self.press {
            press.lifted = true;
        }
    }

    fn key(&mut self, key: Key) {
        self.keys.push(key);
    }

    fn draw(&mut self, image: &mut Image) -> bool {
        self.painter.draw(self.page.scene_with(self.cursor), image)
    }

    fn luminance(&self) -> f32 {
        if self.on.is_none() {
            return 0.0;
        }
        let auto = 5.0 + 1295.0 * self.ambient.clamp(0.0, 1.0);
        auto * f32::from(self.brightness) / 10.0
    }

    fn events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
}
