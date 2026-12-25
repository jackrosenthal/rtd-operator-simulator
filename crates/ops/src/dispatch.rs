//! Messages between the operator and the control center.
//!
//! RTD publishes the canned messages and the order of priorities.  Response
//! times and wording are the game's.

use std::collections::VecDeque;

use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg64;
use serde::{Deserialize, Serialize};

/// From the operator to the control center.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Message {
    Canned(Canned),
    /// The control center calls back in turn.
    RequestToTalk(Option<Topic>),
    /// For police, fire, medical, or another emergency: the control center
    /// calls back first.
    PriorityRequest(Topic),
}

/// Canned messages on the bus terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Canned {
    SupervisorNeeded,
    RedSignal,
    InService,
    OutOfService,
    ExitingYard,
    EnteringYard,
    AckReceipt,
    StuckWeather,
    AccidentInjury,
    AccidentNoInjury,
    MechanicalInService,
    MechanicalOutOfService,
    LiftStuckOut,
    FullBus,
    AdaBoarding,
    AdaPassUp,
    Overload,
    SecurementDeclined,
    DetourTraffic,
    LateOver15,
    FareQuestion,
    NoRelief,
    ReliefMade,
    HoldConnection,
    RouteInfo,
    SecurementConflict,
    AggressivePet,
    FareDispute,
    FareUnpaid,
}

impl Canned {
    /// The terminal's menus, in order.
    pub const MENUS: &'static [(&'static str, &'static [Self])] = &[
        (
            "Emergencies",
            &[
                Self::SupervisorNeeded,
                Self::StuckWeather,
                Self::RedSignal,
                Self::AccidentInjury,
                Self::AccidentNoInjury,
                Self::AggressivePet,
                Self::FareDispute,
            ],
        ),
        (
            "Mechanics",
            &[
                Self::MechanicalInService,
                Self::MechanicalOutOfService,
                Self::LiftStuckOut,
            ],
        ),
        (
            "Passengers",
            &[
                Self::FullBus,
                Self::AdaBoarding,
                Self::AdaPassUp,
                Self::Overload,
                Self::SecurementDeclined,
                Self::SecurementConflict,
            ],
        ),
        (
            "Service",
            &[
                Self::InService,
                Self::OutOfService,
                Self::DetourTraffic,
                Self::LateOver15,
                Self::ExitingYard,
                Self::EnteringYard,
            ],
        ),
        (
            "Driver",
            &[
                Self::FareQuestion,
                Self::NoRelief,
                Self::ReliefMade,
                Self::HoldConnection,
                Self::AckReceipt,
                Self::RouteInfo,
                Self::FareUnpaid,
            ],
        ),
    ];

    /// The code an operator may type, and the text on the terminal.
    pub fn entry(self) -> (Option<u16>, &'static str) {
        match self {
            Self::SupervisorNeeded => (None, "Supervisor Needed"),
            Self::StuckWeather => (Some(2), "Stuck/Weather"),
            Self::RedSignal => (None, "Red Signal"),
            Self::AccidentInjury => (Some(4), "Accident w/Injury"),
            Self::AccidentNoInjury => (Some(5), "Accident w/out Injury"),
            Self::AggressivePet => (Some(28), "Aggressive Pet"),
            Self::FareDispute => (Some(99), "Fare Dispute"),
            Self::MechanicalInService => (Some(7), "Mech Prob: Veh in Serv"),
            Self::MechanicalOutOfService => (Some(8), "Mech Prob: Veh Out of Serv"),
            Self::LiftStuckOut => (Some(9), "WC Lift Stuck Out"),
            Self::FullBus => (Some(10), "Full Bus (PAX Passed)"),
            Self::AdaBoarding => (Some(11), "ADA PAX boarding"),
            Self::AdaPassUp => (Some(12), "ADA PAX passup"),
            Self::Overload => (Some(13), "PAX overload"),
            Self::SecurementDeclined => (Some(14), "securement declined"),
            Self::SecurementConflict => (Some(27), "Securement Area Conflict"),
            Self::InService => (None, "In Service"),
            Self::OutOfService => (None, "Out of Service"),
            Self::DetourTraffic => (Some(17), "Detour/Traffic"),
            Self::LateOver15 => (Some(18), "Late Over 15 Min"),
            Self::ExitingYard => (None, "Exiting Yard"),
            Self::EnteringYard => (None, "Entering Yard"),
            Self::FareQuestion => (Some(21), "Fare Question"),
            Self::NoRelief => (Some(22), "No Relief Operator"),
            Self::ReliefMade => (Some(23), "Driver Relief Made"),
            Self::HoldConnection => (Some(24), "Hold Connecting Bus"),
            Self::AckReceipt => (None, "Ack Receipt of Info"),
            Self::RouteInfo => (Some(26), "Route/Schedule Info"),
            Self::FareUnpaid => (Some(100), "Fare Unpaid"),
        }
    }

    pub fn from_code(code: u16) -> Option<Self> {
        Self::MENUS
            .iter()
            .flat_map(|(_, m)| *m)
            .copied()
            .find(|c| c.entry().0 == Some(code))
    }

    /// The operator need not wait for an answer.
    pub fn informational(self) -> bool {
        matches!(
            self,
            Self::StuckWeather
                | Self::MechanicalInService
                | Self::FullBus
                | Self::FareUnpaid
                | Self::ReliefMade
                | Self::InService
                | Self::OutOfService
                | Self::ExitingYard
                | Self::EnteringYard
                | Self::AckReceipt
                | Self::AdaBoarding
                | Self::SecurementDeclined
        )
    }

    /// The control center records the message, and says nothing.
    fn silent(self) -> bool {
        self.informational()
            && !matches!(
                self,
                Self::StuckWeather | Self::MechanicalInService | Self::FullBus
            )
    }
}

/// What a voice call is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Topic {
    LateDeparture,
    Medical,
    Security,
    Fire,
    VehicleTrouble,
    /// The ticket printer fails.
    Printer,
    Lost,
    /// Ask to run drop-off only.
    DropOffOnly,
    /// Ask to end the trip early.
    ShortTurn,
    /// Ask to pass a follower's stops, or to let the follower pass.
    Leapfrog,
    /// Ask to pass a stop signal, or to report one (rail).
    StopSignal,
    HoursOfService,
    /// Blood on a seat or the floor.
    Blood,
    /// Another substance on a seat or the floor.
    Spill,
    Other,
}

/// From the control center to the operator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reply {
    pub time: f64,
    pub channel: Channel,
    pub text: String,
    pub instruction: Option<Instruction>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Channel {
    /// Shown on the terminal.
    Text,
    Voice,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Instruction {
    Hold {
        /// The stop to hold at, or `None` for the next timepoint.
        stop: Option<usize>,
        reason: HoldReason,
        /// Seconds past the scheduled departure, or past the reply when the
        /// vehicle is already late.
        seconds: f64,
    },
    /// Stops of the current trip which a detour skips.
    Detour {
        closed_stops: Vec<usize>,
    },
    DropOffOnly,
    ShortTurn,
    Leapfrog,
    /// Leave the scene, the customer, or the stop.
    ClearToDepart,
    /// Pass one stop signal at restricted speed.
    PassSignal,
    /// Trade the vehicle at the next terminal or relief point.
    VehicleTrade,
    Police,
    Medical,
    Fire,
    Continue,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum HoldReason {
    Connection {
        route: String,
    },
    Headway,
    Traffic,
    /// Something blocks the road ahead.
    Road,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Priority {
    Emergency,
    High,
    Normal,
}

/// Context the dispatcher sees on the control center's map.
#[derive(Clone, Copy, Debug, Default)]
pub struct Standing<'a> {
    pub vehicle: &'a str,
    pub place: &'a str,
    pub deviation: Option<f64>,
    /// Scheduled recovery at the end of the trip.
    pub recovery: f64,
    /// Seconds until the next vehicle of the route.
    pub follower_headway: Option<f64>,
}

#[derive(Clone, Debug)]
struct Pending {
    due: f64,
    priority: Priority,
    message: Message,
}

/// Answers messages after a delay which depends on priority and workload.
#[derive(Clone, Debug)]
pub struct ControlCenter {
    rng: Pcg64,
    pending: Vec<Pending>,
    scheduled: VecDeque<Reply>,
}

impl ControlCenter {
    pub fn new(seed: u64) -> Self {
        Self {
            rng: Pcg64::seed_from_u64(seed),
            pending: Vec::new(),
            scheduled: VecDeque::new(),
        }
    }

    pub fn receive(&mut self, time: f64, message: Message) {
        let priority = match &message {
            Message::PriorityRequest(_) => Priority::Emergency,
            Message::Canned(
                Canned::AccidentInjury
                | Canned::AccidentNoInjury
                | Canned::AggressivePet
                | Canned::SupervisorNeeded
                | Canned::FareDispute,
            ) => Priority::High,
            Message::Canned(c) if c.silent() => return,
            _ => Priority::Normal,
        };
        let peak = is_peak(time);
        let (low, high) = match priority {
            Priority::Emergency => (3.0, 12.0),
            Priority::High => (10.0, 40.0),
            Priority::Normal if peak => (60.0, 300.0),
            Priority::Normal => (30.0, 150.0),
        };
        // One call at a time: earlier calls of equal or higher priority delay
        // the answer.
        let ahead = self
            .pending
            .iter()
            .filter(|p| p.priority <= priority)
            .count() as f64;
        let due = time + self.rng.random_range(low..high) + ahead * 20.0;
        self.pending.push(Pending {
            due,
            priority,
            message,
        });
    }

    /// Queues a message the control center starts.
    pub fn push(&mut self, reply: Reply) {
        self.scheduled.push_back(reply);
    }

    /// Whether the operator waits on an answer.
    pub fn waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn step(&mut self, time: f64, standing: Standing<'_>) -> Vec<Reply> {
        let mut out = Vec::new();
        while let Some(i) = self.pending.iter().position(|p| p.due <= time) {
            let Pending { message, .. } = self.pending.remove(i);
            out.push(self.answer(time, &message, standing));
        }
        while let Some(i) = self.scheduled.iter().position(|r| r.time <= time) {
            out.extend(self.scheduled.remove(i));
        }
        out
    }

    fn answer(&mut self, time: f64, message: &Message, s: Standing<'_>) -> Reply {
        use Instruction as I;
        let late = s.deviation.unwrap_or(0.0);
        let bus = s.vehicle;
        let place = whereabouts(s.place);
        let (text, instruction) = match message {
            Message::Canned(c) => match c {
                Canned::AccidentInjury => (
                    format!(
                        "{bus}, medical, police, and a street supervisor are on the way.  Stay at the scene until the supervisor clears you."
                    ),
                    Some(I::Medical),
                ),
                Canned::AccidentNoInjury => (
                    format!(
                        "{bus}, a street supervisor is on the way.  Exchange information, and collect witness cards."
                    ),
                    None,
                ),
                Canned::StuckWeather => (
                    format!(
                        "{bus}, copy, stuck.  Try rocking the bus.  A supervisor is coming with sand."
                    ),
                    None,
                ),
                Canned::MechanicalInService => (
                    format!(
                        "{bus}, copy.  Stay in service, and write the defect up.  We will set up a trade at the end of the line."
                    ),
                    Some(I::VehicleTrade),
                ),
                Canned::MechanicalOutOfService => (
                    format!(
                        "{bus}, secure the bus, and stay with your customers.  A mechanic is on the way."
                    ),
                    None,
                ),
                Canned::LiftStuckOut => (
                    format!(
                        "{bus}, set the brake, and do not move with the ramp out.  A mechanic is on the way."
                    ),
                    None,
                ),
                Canned::FullBus => (
                    format!(
                        "{bus}, how many did you pass, and where?  Copy, we will let the follower know."
                    ),
                    Some(I::Continue),
                ),
                Canned::AdaPassUp => {
                    let text = match s.follower_headway {
                        Some(h) if h < 1800.0 => format!(
                            "{bus}, the next bus is {:.0} minutes behind you.  Give the customer the pass-up form and a 3-hour pass.  You are clear to go.",
                            (h / 60.0).max(1.0)
                        ),
                        _ => format!(
                            "{bus}, we are sending a ride for the customer.  Give out the pass-up form and a 3-hour pass.  You are clear to go."
                        ),
                    };
                    (text, Some(I::ClearToDepart))
                }
                Canned::DetourTraffic => (
                    format!(
                        "{bus}, copy the delay.  Keep to the detour, tell your customers, and serve safe flag stops."
                    ),
                    Some(I::Continue),
                ),
                Canned::LateOver15 => (
                    format!(
                        "{bus}, showing you {:.0} minutes down.  Run the trip out, and we will look at your next departure.",
                        late / 60.0
                    ),
                    Some(I::Continue),
                ),
                Canned::FareQuestion => (
                    format!(
                        "{bus}, state the fare once, and let the customer ride.  Send Fare Unpaid if they do not pay."
                    ),
                    Some(I::Continue),
                ),
                Canned::NoRelief => (
                    format!(
                        "{bus}, wait three minutes.  When nobody shows, continue the route, and we will find you an operator."
                    ),
                    Some(I::Continue),
                ),
                Canned::HoldConnection => (
                    format!(
                        "{bus}, copy.  We are asking your connection to hold up to three minutes."
                    ),
                    Some(I::Continue),
                ),
                Canned::RouteInfo => (format!("{bus}, go ahead with your question."), None),
                Canned::SecurementConflict => (
                    format!(
                        "{bus}, ask again, and explain the priority.  You cannot make anyone move.  If the customer cannot board, send ADA Pax Pass-Up."
                    ),
                    None,
                ),
                Canned::AggressivePet => (
                    format!("{bus}, stop, and open both doors.  Police are on the way."),
                    Some(I::Police),
                ),
                Canned::SupervisorNeeded => (
                    format!("{bus}, a street supervisor is on the way.  We have you {place}."),
                    None,
                ),
                Canned::RedSignal => (
                    format!(
                        "{bus}, how long has the signal been red?  Stay put, and we will call the city."
                    ),
                    None,
                ),
                Canned::Overload => (
                    format!(
                        "{bus}, copy the load.  Board who fits safely, and send Full Bus when you pass anyone."
                    ),
                    Some(I::Continue),
                ),
                Canned::FareDispute => (
                    format!(
                        "{bus}, do not argue over the fare.  Drive on when you feel safe.  Otherwise stay put, and police will come."
                    ),
                    Some(I::Continue),
                ),
                _ => (String::new(), None),
            },
            Message::RequestToTalk(topic) => self.talk(topic.unwrap_or(Topic::Other), late, s),
            Message::PriorityRequest(topic) => self.talk(*topic, late, s),
        };
        Reply {
            time,
            channel: Channel::Voice,
            text,
            instruction,
        }
    }

    fn talk(&mut self, topic: Topic, late: f64, s: Standing<'_>) -> (String, Option<Instruction>) {
        use Instruction as I;
        let bus = s.vehicle;
        let place = whereabouts(s.place);
        match topic {
            Topic::Medical => (
                format!(
                    "{bus}, an ambulance is on the way.  We have you {place}.  Stay with the customer."
                ),
                Some(I::Medical),
            ),
            Topic::Security => (
                format!(
                    "{bus}, transit police are on the way.  We have you {place}.  Do not confront anyone."
                ),
                Some(I::Police),
            ),
            Topic::Fire => (
                format!("{bus}, get everyone off and upwind.  The fire department is on the way."),
                Some(I::Fire),
            ),
            Topic::LateDeparture => {
                let short = late - s.recovery;
                if short <= 0.0 {
                    (
                        format!("{bus}, your recovery covers the delay.  Leave on time."),
                        Some(I::Continue),
                    )
                } else if short > 1200.0 {
                    (
                        format!(
                            "{bus}, turn short on this trip, and pick your next trip up on time.  Tell your customers, and put them on the follower."
                        ),
                        Some(I::ShortTurn),
                    )
                } else {
                    (
                        format!(
                            "{bus}, copy.  Leave as soon as you can, and work the time down safely."
                        ),
                        Some(I::Continue),
                    )
                }
            }
            Topic::DropOffOnly | Topic::Leapfrog => {
                let close = s.follower_headway.is_some_and(|h| h <= 300.0);
                if close && late > 300.0 {
                    let (words, i) = if topic == Topic::DropOffOnly {
                        (
                            "run drop-off only until you are back on time",
                            I::DropOffOnly,
                        )
                    } else {
                        ("go ahead and leapfrog with your follower", I::Leapfrog)
                    };
                    (
                        format!(
                            "{bus}, your follower is right behind you.  {}.",
                            capitalize(words)
                        ),
                        Some(i),
                    )
                } else {
                    (
                        format!("{bus}, negative.  Serve all your stops."),
                        Some(I::Continue),
                    )
                }
            }
            Topic::ShortTurn => {
                if late - s.recovery > 600.0 {
                    (
                        format!(
                            "{bus}, approved.  Turn short, and transfer your customers to the follower."
                        ),
                        Some(I::ShortTurn),
                    )
                } else {
                    (
                        format!("{bus}, negative.  Run to the end of the line."),
                        Some(I::Continue),
                    )
                }
            }
            Topic::VehicleTrouble => (
                format!("{bus}, stay in service when the bus is safe, and we will set up a trade."),
                Some(I::VehicleTrade),
            ),
            Topic::Printer => (
                format!(
                    "{bus}, copy the printer.  Keep going.  Ask customers to pay on the next bus, and press 1 on the farebox for each ride."
                ),
                Some(I::Continue),
            ),
            Topic::Lost => (
                format!(
                    "{bus}, stay put.  We have you {place}.  Listen for the turns back to your route."
                ),
                None,
            ),
            Topic::StopSignal => (
                format!(
                    "{bus}, control authorizes you past the signal at restricted speed, prepared to stop short of trains, people, and open switches."
                ),
                Some(I::PassSignal),
            ),
            Topic::HoursOfService => (
                format!("{bus}, copy your hours.  We are arranging a relief."),
                None,
            ),
            Topic::Blood => (
                format!(
                    "{bus}, keep everyone clear.  Stay at the stop.  A street supervisor is on the way with a spill kit."
                ),
                None,
            ),
            Topic::Spill => (
                format!(
                    "{bus}, keep everyone clear of the area.  A trade bus will meet you at the end of the line."
                ),
                Some(I::VehicleTrade),
            ),
            Topic::Other => (format!("{bus}, go ahead."), None),
        }
    }
}

/// For example, `at Colfax & Yosemite`.
fn whereabouts(place: &str) -> String {
    if ["at ", "before ", "on "]
        .iter()
        .any(|w| place.starts_with(w))
    {
        place.into()
    } else {
        format!("at {place}")
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Weekday rush hours keep the control center busiest.
fn is_peak(time: f64) -> bool {
    let hour = (time / 3600.0).rem_euclid(24.0);
    (6.0..9.0).contains(&hour) || (15.0..18.5).contains(&hour)
}
