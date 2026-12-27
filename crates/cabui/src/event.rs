use crate::input::FareLevel;
use crate::light_rail::{CodeKey, ConsoleButton};
use crate::terminal::Canned;

/// What a device asks of the game.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Sound(Sound),
    /// The operator confirmed an employee number.
    OperatorLoggedOn {
        employee: String,
    },
    OperatorLoggedOff,
    /// Indexes into `DeviceInput::blocks` and its trips.
    BlockLoggedOn {
        block: usize,
        trip: usize,
    },
    BlockLoggedOff,
    MessageSent(Canned),
    RequestToTalk(Request),
    MessageAcknowledged,
    /// The operator left the seat, or came back.
    OutOfBus(bool),
    /// The level which the next tap pays.
    FareLevelSet(FareLevel),
    PassesPrinted {
        /// Id in `fares.toml`, or `from>to` for an upgrade.
        product: String,
        quantity: u8,
    },
    PassesCanceled {
        quantity: u8,
    },
    /// The Printer screen printed the pre-trip test ticket.
    TestTicketPrinted,
    PrinterUnlocked,
    PaperRealigned,
    /// `#` and then `*` on the farebox closed the record.
    FareboxSegmented,
    FareboxProgrammed {
        cents: u32,
        employee: String,
        route: String,
        run: String,
        trip: String,
    },
    FareRecorded {
        class: FareClass,
        cents: u32,
    },
    /// The signs show a typed code, or without codes, the trip again.
    SignOverride {
        /// The code belongs to the second of two alternating pages.
        second: bool,
        code: Option<String>,
    },
    /// Block number for the windshield sign.
    SignRun(String),
    /// Zero clears the message.
    PublicMessage(u8),
    /// The operator answered a train control warning.
    TrainControlAcknowledged,
    /// Pressed, or with `false`, released.
    ConsoleButton(ConsoleButton, bool),
    /// A key of the train to wayside panel, with the thumbwheels' numbers.
    TrainCode {
        key: CodeKey,
        route: u8,
        train: u8,
    },
    /// The train operator plays the announcement of a stop, by index in the
    /// trip.
    StationAnnounced(usize),
    AnnouncementsMuted(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Routine,
    Fire,
    Police,
    Medical,
    OtherEmergency,
}

/// The farebox's counting keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FareClass {
    Full,
    DayPass,
    Discount,
    Wheelchair,
    Bicycle,
    Partial,
    AccessARide,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    TerminalTouch,
    TerminalRequestReceived,
    TerminalSingleCall,
    TerminalPriorityMessage,
    TerminalMessage,
    /// Time to depart, or the trip ends at the next stop.
    TerminalReminder,
    TerminalPrinter,
    ValidatorValid,
    ValidatorAttention,
    ValidatorInvalid,
    FareboxKey,
    FareboxSegment,
    FareboxFullFare,
    FareboxExcess,
    FareboxDayPass,
    SignKey,
    /// One tone at each change of the train control display.
    TrainAlert,
    TrainPenalty,
}

impl Sound {
    /// The id in `announcements.toml` for sounds which RTD documents, and a
    /// name in the same style for the rest.
    pub fn id(self) -> &'static str {
        match self {
            Self::TerminalTouch => "mdt-touch",
            Self::TerminalRequestReceived => "mdt-request-received",
            Self::TerminalSingleCall => "mdt-single-call",
            Self::TerminalPriorityMessage => "mdt-priority-message",
            Self::TerminalMessage => "mdt-message",
            Self::TerminalReminder => "mdt-reminder",
            Self::TerminalPrinter => "mdt-printer",
            Self::ValidatorValid => "validator-valid",
            Self::ValidatorAttention => "validator-attention",
            Self::ValidatorInvalid => "validator-invalid",
            Self::FareboxKey => "farebox-key",
            Self::FareboxSegment => "farebox-segment",
            Self::FareboxFullFare => "farebox-full-fare",
            Self::FareboxExcess => "farebox-excess",
            Self::FareboxDayPass => "farebox-day-pass",
            Self::SignKey => "sign-key",
            Self::TrainAlert => "train-alert",
            Self::TrainPenalty => "train-penalty",
        }
    }
}
