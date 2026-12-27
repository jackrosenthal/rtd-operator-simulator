use std::sync::LazyLock;

use jiff::civil::Date;
use rtd_core::time::ServiceTime;
use serde::Deserialize;

use crate::dash::ClusterInput;
use crate::rail::RailInput;

/// What the devices know.  Names follow `rtd-ops`.  Units are SI, and times
/// are seconds since the service day began.
#[derive(Clone, Debug)]
pub struct DeviceInput {
    /// Date of the service day.
    pub service_date: Date,
    pub time: f64,
    /// Devices boot when the ignition turns on, and go dark when off.
    pub ignition: bool,
    /// From 0, night, to 1, full daylight.
    pub ambient_light: f32,
    /// Fleet number.
    pub vehicle: String,
    /// Employees whom the terminal recognizes.
    pub operators: Vec<Operator>,
    /// Blocks in service today.
    pub blocks: Vec<Block>,
    /// Index into `blocks` of the work which dispatch assigned to the
    /// operator.
    pub assigned_block: Option<usize>,
    /// `None` until operations tracks a trip.
    pub progress: Option<Progress>,
    pub sign: SignInput,
    pub stop_requested: bool,
    pub doors_open: bool,
    /// The bus stands near a stop of the trip.
    pub at_stop: bool,
    /// When the bus should leave the place where the bus waits, or `None` while
    /// the bus moves or has to stay.
    pub departure: Option<f64>,
    /// The terminal beeps at `departure`, and before the last stop.
    pub reminders: bool,
    pub speed: f32,
    pub radio: Radio,
    pub printer: PrinterState,
    /// Face of the ticket at the printer.
    pub ticket: Option<TicketFace>,
    /// Defects for the terminal's System Log.
    pub faults: Vec<String>,
    /// The level which the next tap pays, from `Event::FareLevelSet`.
    pub fare_level: FareLevel,
    /// What happened since the previous update.
    pub events: Vec<Occurrence>,
    pub cluster: ClusterInput,
    pub rail: Option<RailInput>,
}

impl Default for DeviceInput {
    fn default() -> Self {
        Self {
            service_date: jiff::civil::date(2026, 12, 22),
            time: 0.0,
            ignition: true,
            ambient_light: 1.0,
            vehicle: String::new(),
            operators: Vec::new(),
            blocks: Vec::new(),
            assigned_block: None,
            progress: None,
            sign: SignInput::default(),
            stop_requested: false,
            doors_open: false,
            at_stop: false,
            departure: None,
            reminders: true,
            speed: 0.0,
            radio: Radio::default(),
            printer: PrinterState::default(),
            ticket: None,
            faults: Vec::new(),
            fare_level: FareLevel::Local,
            events: Vec::new(),
            cluster: ClusterInput::default(),
            rail: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operator {
    pub employee: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// Public name of the first trip's route, e.g., `120X`.
    pub route: String,
    /// The number which the operator types for the route.
    pub radio_route: u32,
    pub number: u32,
    pub trips: Vec<TripPlan>,
}

impl Block {
    /// As the status bar shows the block: `101`, or `120X 71`.
    pub fn label(&self) -> String {
        if self.route.bytes().all(|b| b.is_ascii_digit()) {
            format!("{}{:02}", self.route, self.number)
        } else {
            format!("{} {}", self.route, self.number)
        }
    }
}

/// The number typed for a route with letters.  RTD prints the real numbers on
/// the train card, so these are the game's: digits stay, and letters add
/// thousands.
pub fn radio_route(route: &str) -> u32 {
    let digits: String = route.chars().filter(char::is_ascii_digit).collect();
    let letters: String = route
        .chars()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let base: u32 = digits.parse().unwrap_or(0);
    let thousands = match letters.as_str() {
        "" => 0,
        "L" => 1,
        "X" => 2,
        "D" => 3,
        "T" => 4,
        "FF" => 5,
        "AB" => 6,
        "B" => 7,
        "A" => 8,
        "F" => 9,
        // Names: 10000 and up, from the letters in base 27.
        name => {
            let n = name
                .bytes()
                .fold(0u32, |n, b| n.wrapping_mul(27) + u32::from(b - b'A' + 1));
            return 10_000 + (n * 100 + base) % 89_999;
        }
    };
    thousands * 1000 + base
}

#[derive(Clone, Debug, PartialEq)]
pub struct TripPlan {
    pub route: String,
    pub headsign: String,
    pub stops: Vec<StopPlan>,
}

impl TripPlan {
    pub fn start(&self) -> Option<ServiceTime> {
        self.stops.first().map(|s| s.departure)
    }

    pub fn end(&self) -> Option<ServiceTime> {
        self.stops.last().map(|s| s.arrival)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StopPlan {
    pub name: String,
    pub arrival: ServiceTime,
    pub departure: ServiceTime,
    pub timepoint: bool,
    /// Other routes at the stop.
    pub transfers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Progress {
    /// Index into `DeviceInput::blocks`.
    pub block: usize,
    /// Index into the block's trips.
    pub trip: usize,
    /// Index into the trip's stops.
    pub next_stop: Option<usize>,
    /// Meters to the next stop, negative once past.
    pub distance: f64,
    /// Seconds behind schedule, negative when early.  `None` without a fix.
    pub deviation: Option<f64>,
    pub off_route: bool,
    pub maneuver: Option<Maneuver>,
}

/// What the signs show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignInput {
    /// Route, or rail line, and GTFS headsign.
    pub trip: Option<(String, String)>,
    /// Codes from `Event::SignOverride`, which replace the trip.
    pub codes: [Option<String>; 2],
    /// Codes of the block's routes, which Dest A accepts too.
    pub route_codes: Vec<String>,
    /// Number from `Event::PublicMessage`, and zero for no message.
    pub message: u8,
    /// Block or train number in the windshield.
    pub run: Option<String>,
}

/// The next navigation instruction.
#[derive(Clone, Debug, PartialEq)]
pub struct Maneuver {
    pub turn: Turn,
    pub distance: f64,
    pub onto: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Straight,
    KeepLeft,
    KeepRight,
    Left,
    Right,
    Around,
    Arrive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Radio {
    /// `None` without a GPS fix.
    pub satellites: Option<u8>,
    /// Off in fallback.
    pub data: bool,
    pub voice: bool,
    pub wlan: bool,
    /// Dispatch has a voice call open to the vehicle.
    pub call: bool,
    pub handset_lifted: bool,
}

impl Default for Radio {
    fn default() -> Self {
        Self {
            satellites: Some(9),
            data: true,
            voice: true,
            wlan: false,
            call: false,
            handset_lifted: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrinterState {
    #[default]
    Ready,
    PaperLow,
    PaperOut,
    PaperJam,
    Disconnected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TicketFace {
    pub kind: TicketKind,
    pub route: String,
    /// Employee number.
    pub operator: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TicketKind {
    ThreeHour,
    DiscountThreeHour,
    Day,
    DiscountDay,
    AirportDay,
    Coupon,
    /// Proof that somebody paid before the printer failed.
    Test,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FareLevel {
    #[default]
    Local,
    Airport,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Occurrence {
    /// Text from dispatch.
    Message { text: String, priority: bool },
    /// A customer presented a card, phone, or barcode to the validator.
    Tapped(FareResult),
    /// Coins or bills reached the farebox.
    CashInserted { cents: u32 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FareResult {
    /// Id of a `validator_messages` entry in `fares.toml`.
    pub message: String,
    /// What the customer presented, as the terminal lists the tap, e.g.,
    /// `TAP-N-RIDE`, `MYRIDE`, or `ECOPASS`.
    pub media: String,
    /// Fare, or remaining balance, as the message calls for.
    pub cents: u32,
    pub expires: Option<ServiceTime>,
}

/// The color which the terminal gives a tap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ribbon {
    Green,
    Yellow,
    Red,
}

#[derive(Clone, Debug, Deserialize)]
pub struct FareMessage {
    pub id: String,
    pub text: String,
    pub ribbon: Ribbon,
}

/// The validator messages of `fares.toml`.
pub fn fare_messages() -> &'static [FareMessage] {
    #[derive(Deserialize)]
    struct File {
        validator_messages: Vec<FareMessage>,
    }
    static MESSAGES: LazyLock<Vec<FareMessage>> = LazyLock::new(|| {
        rtd_core::assets::load::<File>("service/fares.toml")
            .expect("shipped fares are valid")
            .validator_messages
    });
    &MESSAGES
}

impl FareResult {
    /// An unknown message counts as a rejection.
    pub fn ribbon(&self) -> Ribbon {
        fare_messages()
            .iter()
            .find(|m| m.id == self.message)
            .map_or(Ribbon::Red, |m| m.ribbon)
    }

    /// The message with prices, service level, and expiration filled in.
    pub fn text(&self, level: FareLevel) -> String {
        let Some(m) = fare_messages().iter().find(|m| m.id == self.message) else {
            return self.message.to_uppercase();
        };
        m.text
            .replace("${amount}", &dollars(self.cents))
            .replace("${balance}", &dollars(self.cents))
            .replace(
                "{service}",
                match level {
                    FareLevel::Local => "LOC",
                    FareLevel::Airport => "AIR",
                },
            )
            .replace("{expires}", &self.expires.map_or(String::new(), clock))
    }
}

pub(crate) fn dollars(cents: u32) -> String {
    format!("${}.{:02}", cents / 100, cents % 100)
}

/// `09:37a`, as the terminal writes times.
pub(crate) fn clock(t: ServiceTime) -> String {
    let m = t.0.div_euclid(60).rem_euclid(1440);
    let (h, half) = (m / 60, if m < 720 { 'a' } else { 'p' });
    format!("{:02}:{:02}{half}", (h + 11) % 12 + 1, m % 60)
}

impl DeviceInput {
    pub(crate) fn now(&self) -> ServiceTime {
        ServiceTime(self.time.floor() as i32)
    }

    /// The trip in progress.
    pub(crate) fn trip(&self) -> Option<&TripPlan> {
        let p = self.progress.as_ref()?;
        self.blocks.get(p.block)?.trips.get(p.trip)
    }

    pub(crate) fn next_stop_name(&self) -> Option<&str> {
        let next = self.progress.as_ref()?.next_stop?;
        Some(&self.trip()?.stops.get(next)?.name)
    }

    /// The calendar date, which leads the service date after midnight.
    pub(crate) fn date(&self) -> Date {
        let days = self.now().0.div_euclid(86_400);
        self.service_date
            .checked_add(jiff::Span::new().days(i64::from(days)))
            .unwrap_or(self.service_date)
    }
}
