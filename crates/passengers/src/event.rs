use rtd_core::network::StopIx;
use serde::{Deserialize, Serialize};

use crate::person::{FareMedia, FareProduct, Language};
use crate::tickets::{Fit, NoTicket, Ticket};
use crate::{RiderId, VehicleId};

/// Something a rider did which another system may answer, record, or play.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    /// Seconds since the service day began.
    pub time: f64,
    pub rider: RiderId,
    /// The vehicle aboard or at the door.
    pub vehicle: Option<VehicleId>,
    pub kind: EventKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum EventKind {
    Spoke(Speech),
    /// The rider signaled the approaching vehicle.
    Signaled {
        stop: StopIx,
    },
    TapAttempt {
        product: FareProduct,
        media: FareMedia,
        /// The media carries a usable fare.
        valid: bool,
    },
    CashInserted {
        cents: u16,
        due: u16,
        product: FareProduct,
    },
    PassShown {
        product: FareProduct,
    },
    /// A prepaid ticket or a coupon went into the farebox.
    TicketInserted {
        product: FareProduct,
        media: FareMedia,
    },
    /// Paid, and stands at the farebox for a ticket.
    TicketAwaited {
        ticket: Ticket,
        count: u8,
    },
    TicketRequested {
        ticket: Ticket,
        count: u8,
    },
    /// Paid, and walks on without a ticket by choice.
    TicketDeclined {
        spoken: bool,
    },
    TicketTaken {
        ticket: Ticket,
        count: u8,
        fit: Fit,
        paid: bool,
    },
    /// Gave back a ticket of the wrong kind, or one too many.
    TicketReturned {
        ticket: Ticket,
        count: u8,
    },
    /// Paid, and gave up waiting for a ticket.
    TicketForgotten {
        ticket: Ticket,
        count: u8,
    },
    /// Boarded without paying, and says so or walks on by.
    FareMissing {
        explained: bool,
    },
    Boarded {
        door: u8,
    },
    Alighted {
        stop: Option<StopIx>,
        door: u8,
    },
    /// Pulled the cord or pressed the button.
    StopRequest,
    AssistanceNeeded(Assistance),
    BikeLoaded,
    BikeUnloaded,
    /// The rider has brought bags to a luggage bay for the operator.
    BagStowRequested {
        bags: u8,
        bay: u8,
    },
    /// The bag stands beside a bay, ready for the operator.  `bag` indexes
    /// `Rider::bags`.
    BagSetDown {
        bag: u8,
    },
    BagStowed {
        bag: u8,
        bay: u8,
        /// The owner has a seat, or has agreed to stand.
        seat: bool,
    },
    /// Nobody loaded the bags in all the time the rider waited.
    BagRefused,
    BagRetrievalRequested {
        bags: u8,
        bay: u8,
    },
    /// The operator set the bag on the ground, for the owner to take, or to
    /// reach another bag.
    BagSetOut {
        bag: u8,
        claimed: bool,
    },
    BagRetrieved {
        bag: u8,
    },
    /// The vehicle left with the owner, and without the bag.
    BagLeftOutside {
        bag: u8,
    },
    BagForgotten {
        bag: u8,
    },
    /// Cash for help with bags.
    TipOffered {
        cents: u32,
        /// The operator did more than load ordinary bags.
        extra_effort: bool,
    },
    Complaint {
        topic: Topic,
        severity: f32,
    },
    Commendation {
        topic: Topic,
    },
    Stumbled,
    Fell {
        injury: Injury,
    },
    MedicalEmergency,
    /// Got off with paramedics.
    LeftForCare,
    StrollerBoarded {
        folded: bool,
        /// See `Person::needs_stroller_open`.
        needed: bool,
    },
    /// The operator asked to fold a stroller which somebody needs open.
    StrollerRefused,
    /// Brings food out on board.
    EatsAboard,
    /// A dog barks and lunges at riders.
    AnimalUnruly,
    /// Behavior other riders notice.  `level` runs from 0 to 1.
    Disturbance {
        kind: Disturbance,
        level: f32,
    },
    SeatGivenTo {
        rider: RiderId,
    },
    MissedStop {
        stop: StopIx,
        fault: Fault,
    },
    MissedConnection {
        route: String,
    },
    /// The vehicle left the rider behind.
    LeftBehind {
        stop: StopIx,
        reason: LeftBehind,
    },
    GaveUpWaiting {
        stop: StopIx,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Speech {
    /// As spoken, in `language`.
    pub text: String,
    pub language: Language,
    /// English meaning, when `language` is not English.
    pub gloss: Option<String>,
    pub to: Listener,
    pub manner: Manner,
    /// Set when an answer matters: pass back in `OperatorAction::Answer`.
    pub question: Option<Question>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Listener {
    Operator,
    Rider(RiderId),
    Everyone,
    Phone,
    /// A small child in the speaker's arms or stroller.
    Child,
    Self_,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Manner {
    Murmur,
    Normal,
    Raised,
    Shout,
    /// Signed, or shown on a phone screen or a card.
    Silent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Question {
    DoesThisGoTo(StopIx),
    TellMeWhen(StopIx),
    HowMuch,
    WhenIsTheConnection,
    LetMeOffHere,
    /// Whether the stroller may stay open.  `needed` for a disability, which
    /// the rider need not prove.
    StrollerOpen {
        needed: bool,
    },
    /// Whether a pet without a carrier may ride.  Refusing puts both off at
    /// the next stop.
    PetAboard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Assistance {
    Ramp,
    Kneel,
    /// Riders sit in the securement area.
    ClearSecurementArea,
    Straps,
    ReleaseStraps,
    /// The bridge plate of a train, at the next stop.
    Plate,
    StopAnnouncements,
    AfterFall,
    /// Standees block the front, and places behind them are free; see
    /// `OperatorAction::AskToMove`.
    MoveBack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Topic {
    Lateness,
    PassedUp,
    Driving,
    Courtesy,
    Access,
    Fare,
    MissedStop,
    Crowding,
    OtherRiders,
    Temperature,
    Helpfulness,
    SmoothRide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Injury {
    None,
    Bruised,
    NeedsAmbulance,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Disturbance {
    LoudMedia,
    LoudCall,
    Argument,
    Distress,
    Intoxication,
    /// Smoke or fumes from drug use.
    DrugUse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fault {
    Operator,
    Asleep,
    Distracted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LeftBehind {
    PassedUp,
    Full,
    /// Places were free, behind standees who blocked the front.
    AisleBlocked,
    /// The vehicle left ahead of schedule.
    LeftEarly,
    ArrivedLate,
    NoRamp,
    /// The securement areas are taken, or those who sit there have nowhere
    /// else to go.
    NoSecurement,
    BikeRackFull,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tone {
    Warm,
    Neutral,
    Curt,
}

/// What the operator says or does to riders.  Driving, doors, the ramp, and
/// kneeling arrive through the vehicle state instead.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum OperatorAction {
    /// Greets whoever is boarding.
    Greet {
        tone: Tone,
    },
    Answer {
        rider: RiderId,
        tone: Tone,
    },
    /// Says a question will have to wait, or shrugs.
    Refuse {
        rider: RiderId,
    },
    /// Announces the next stop.  Set `stop` to the pattern's stop index.
    AnnounceStop {
        stop: u16,
    },
    Apologize,
    /// Asks riders to clear the securement area, or to move back when `rider`
    /// is `None`.  Standees then go to the rear of the bus.
    AskToMove {
        rider: Option<RiderId>,
        tone: Tone,
    },
    /// Tells riders to sit or hold on before pulling out.
    HoldOn,
    /// Offers and attaches the straps.
    Secure {
        rider: RiderId,
    },
    WaiveFare {
        rider: RiderId,
        tone: Tone,
    },
    InsistOnFare {
        rider: RiderId,
        tone: Tone,
    },
    /// Tickets for a rider who waits, and takes them off the printer; see
    /// `World::awaiting_ticket`.
    IssueTickets {
        rider: RiderId,
        ticket: Ticket,
        count: u8,
    },
    /// Tells a waiting rider that no ticket will come.
    DenyTicket {
        rider: RiderId,
        reason: NoTicket,
    },
    CheckOn {
        rider: RiderId,
    },
    /// Speaks calmly to a rider who is upset or in distress.
    Deescalate {
        rider: RiderId,
    },
    /// Asks a rider to stop a behavior, e.g., loud music or eating.
    Remind {
        rider: RiderId,
        tone: Tone,
    },
    /// Moves the rider's next bag into or out of a bay; see
    /// `World::bag_work`.  `bay` picks one of the open bays.
    HandleBags {
        rider: RiderId,
        bay: Option<u8>,
    },
    AskToFold {
        rider: RiderId,
    },
    /// Asks, “Is that a service animal?”
    AskAboutAnimal {
        rider: RiderId,
    },
    ControlAnimal {
        rider: RiderId,
    },
    /// Counts the line, and asks everybody past the last seat about standing.
    /// Those who would rather not wait for the next trip.
    CountLine,
    ReplyToTip {
        rider: RiderId,
        accepted: bool,
        tone: Tone,
    },
    /// Calls dispatch for medical or police help.
    CallForHelp {
        rider: RiderId,
    },
}
