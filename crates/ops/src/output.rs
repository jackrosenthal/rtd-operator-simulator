//! What operations tells the game and the cab displays.

use serde::{Deserialize, Serialize};

use crate::dispatch::{Canned, Instruction, Reply};
use crate::fares::FarePrompt;
use crate::incidents::{Incident, Trouble};
use crate::input::Sign;

/// Where the operator is in the shift.  Trips count across the whole shift.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    /// At the division, before signing in.
    Report,
    /// In the office and the yard: inspection and sign-on.
    PreTrip,
    /// Between the division and the first stop.
    PullOut,
    /// At a relief point, before or while taking the vehicle over.
    TakeOver,
    /// Before the first stop's departure, including the move between
    /// terminals.
    Layover {
        trip: usize,
    },
    InService {
        trip: usize,
    },
    /// At a relief point, with the relief due.
    HandOver,
    PullIn,
    /// Parked at the division: sweep, inspection report, and sign-out.
    PostTrip,
    /// Between the pieces of a split run.
    Break,
    Complete,
}

/// Everything a cab display needs, rebuilt on request.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub time: f64,
    pub phase: Phase,
    pub run: String,
    pub block: String,
    pub vehicle: String,
    /// The employee number, once logged on.
    pub operator: Option<String>,
    pub farebox_on: bool,
    pub sign: Sign,
    /// The current trip, or the next trip during a layover.
    pub trip: Option<TripStatus>,
    pub radio: Radio,
    pub hold: Option<Hold>,
    pub fares: Vec<FarePrompt>,
    /// What the operator should do now, in order.
    pub duties: Vec<Duty>,
    /// An accident keeps the vehicle here until the supervisor is done.
    pub at_accident: bool,
    /// What keeps the bus at the roadside, from the first sign until the bus
    /// may go on.
    pub trouble: Option<Trouble>,
    pub reflectors_out: bool,
    /// Someone reported blood or waste aboard, and the bus is not clean yet.
    pub spill: bool,
    /// A supervisor comes to the bus, which stays where it stands.
    pub waits_for_supervisor: bool,
    /// Someone was hurt in the last accident.
    pub injury: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TripStatus {
    pub route: String,
    pub headsign: String,
    /// Seconds behind schedule; negative is early.
    pub deviation: f64,
    /// Meters along the trip's path.
    pub dist: f64,
    /// Stops ahead, in order.  The first is the stop being served, if any.
    pub next: Vec<NextStop>,
    pub stop_requested: bool,
    pub off_route: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NextStop {
    /// Index into `TripPlan::stops`.
    pub stop: usize,
    pub name: String,
    pub distance: f64,
    /// Scheduled departure, or arrival at the last stop.
    pub scheduled: f64,
    pub timepoint: bool,
    pub connections: Vec<String>,
    pub closed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Radio {
    /// The most recent message, until the control center answers.
    pub sent: Option<Sent>,
    /// Unread messages, oldest first.
    pub inbox: Vec<Reply>,
}

/// The terminal shows the message in red until the control center receives
/// the message, and then in green.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sent {
    pub kind: SentKind,
    pub received: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SentKind {
    Canned(Canned),
    RequestToTalk,
    PriorityRequest,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hold {
    /// The stop to hold at.
    pub stop: usize,
    pub until: f64,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Duty {
    pub text: String,
    pub done: bool,
}

/// Something that happened, for the player, the sound, and the shift's log.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notice {
    pub time: f64,
    pub kind: NoticeKind,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum NoticeKind {
    Phase(Phase),
    Arrived {
        trip: usize,
        stop: usize,
    },
    Departed {
        trip: usize,
        stop: usize,
        deviation: f64,
    },
    Passed {
        trip: usize,
        stop: usize,
    },
    LeftRoute,
    Rejoined,
    /// An inspection item revealed a defect.
    Defect {
        item: String,
    },
    /// The operator sent a message.
    Sent,
    /// The control center answered or called.
    Received(Option<Instruction>),
    /// The game must bring the incident about.
    Incident(Incident),
    /// A rule is being broken right now.
    Warning {
        rule: String,
    },
    /// Index into the shift's findings.
    Violation(usize),
    /// The same, for a finding without points.
    Coaching(usize),
    Commendation,
    Customer,
    /// The operator asked for something that is impossible now.
    Refused,
    Info,
}
