use glam::{DVec3, Vec3};
use rtd_core::network::StopIx;
use serde::{Deserialize, Serialize};

use crate::person::FareMedia;
use crate::{RiderId, VehicleId};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Place {
    /// World position.  The height is the stop's; draw the rider on whatever
    /// surface lies below.
    Ground { stop: Option<StopIx>, pos: DVec3 },
    /// Body coordinates of one car, at floor level.
    Aboard {
        vehicle: VehicleId,
        car: u8,
        pos: Vec3,
    },
}

/// What the body is doing, for the animation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Activity {
    pub kind: ActivityKind,
    /// Seconds since the activity began.
    pub elapsed: f32,
    /// Total seconds, when the end is known.
    pub duration: Option<f32>,
}

impl Activity {
    pub fn new(kind: ActivityKind, duration: Option<f32>) -> Self {
        Self {
            kind,
            elapsed: 0.0,
            duration,
        }
    }

    /// 0 to 1, for activities of known length.
    pub fn progress(&self) -> Option<f32> {
        self.duration
            .map(|d| (self.elapsed / d.max(0.01)).clamp(0.0, 1.0))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ActivityKind {
    // At a stop.
    Stand,
    SitOnBench,
    LeanOnShelter,
    LookForVehicle,
    /// Arm out toward the approaching bus.
    SignalVehicle,
    /// Shakes head or steps back, because the bus is not the rider's.
    WaveOff,
    ShiverOrStamp,
    FanSelf,

    // Moving, on the ground or on board.  See `Rider::speed`.
    Walk,
    Run,
    /// Rolls in a wheelchair or on a scooter.
    Roll,

    // Boarding.
    WaitForRamp,
    TravelRamp {
        boarding: bool,
    },
    StepUp,
    LoadBike,
    UnloadBike,
    FoldStroller,
    /// Stands by an open luggage bay.
    WaitAtBay,
    /// Lifts a bag from the ground into a bay.
    StowBag,
    RetrieveBag,
    /// Bends to a bag on the ground.
    PickUpBag,
    SetDownBag,
    Tap {
        media: FareMedia,
    },
    PayCash,
    ShowPass,
    /// Digs through pockets or a bag.
    SearchForFare,
    TalkToOperator,
    /// Stands at the farebox for a ticket from the printer.
    AwaitTicket,
    /// Takes the ticket out of the operator's hand.
    TakeTicket,

    // On board.
    SitDown,
    Sit,
    StandUp,
    /// Stands with a hand on a pole, strap, or seat back.
    HoldOn,
    StandFree,
    StowItem,
    PositionChair,
    /// The operator attaches or releases the straps.
    Securement {
        attaching: bool,
    },
    RideSecured {
        rear_facing: bool,
    },
    RideUnsecured,
    PullCord,
    WaitAtDoor,
    GiveUpSeat,

    // Reactions to the ride.
    Brace,
    Stumble,
    Fall,
    OnFloor,
    GetUp,

    // Passing the time, seated or standing.  See `Rider::seat`.
    UsePhone,
    Read,
    Doze,
    LookOutWindow,
    Converse {
        with: RiderId,
    },
    SootheChild,
    Eat,

    // Trouble.
    Argue,
    Pace,
    Rock,
    Weep,
    MedicalEmergency,

    StepOff,
}

/// Outward signs of the inner state.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cues {
    pub posture: Posture,
    pub gaze: Gaze,
    pub expression: Expression,
    pub gesture: Gesture,
}

impl Default for Cues {
    fn default() -> Self {
        Self {
            posture: Posture::Relaxed,
            gaze: Gaze::Ahead,
            expression: Expression::Neutral,
            gesture: Gesture::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Posture {
    Relaxed,
    Upright,
    Tense,
    Slumped,
    Huddled,
    Leaning,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gaze {
    Ahead,
    Down,
    Phone,
    Window,
    ApproachingVehicle,
    Operator,
    Door,
    Around,
    Rider(RiderId),
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Expression {
    Neutral,
    Smile,
    Laugh,
    Frown,
    Annoyed,
    Angry,
    Worried,
    Frightened,
    Pained,
    Sad,
    Weary,
    Confused,
    Embarrassed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gesture {
    None,
    Wave,
    Nod,
    ShakeHead,
    Shrug,
    CheckTime,
    TapFoot,
    CrossArms,
    RubHands,
    ClutchBag,
    CoverEars,
    Point,
    Sign,
    HandOnHeart,
}
