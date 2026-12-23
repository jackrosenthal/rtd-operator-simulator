/// Canned messages, with the variants of `rtd_ops::Canned`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

    /// As the message list shows the message, e.g., `2 Stuck/Weather`.
    pub(super) fn row(self) -> String {
        match self.entry() {
            (Some(code), text) => format!("{code} {text}"),
            (None, text) => text.to_owned(),
        }
    }

    /// As the status bar shows the message, e.g., `M12`.
    pub(super) fn status(self) -> String {
        self.entry()
            .0
            .map_or("MSG".to_owned(), |code| format!("M{code}"))
    }
}
