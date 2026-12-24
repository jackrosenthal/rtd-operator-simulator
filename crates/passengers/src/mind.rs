use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::RiderId;
use crate::person::{Language, Person};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Emotion {
    Calm,
    Happy,
    Relieved,
    Grateful,
    Anxious,
    Afraid,
    Frustrated,
    Angry,
    Sad,
    Embarrassed,
    Confused,
    Bored,
    Tired,
    Hurt,
}

impl Emotion {
    pub const ALL: [Self; 14] = [
        Self::Calm,
        Self::Happy,
        Self::Relieved,
        Self::Grateful,
        Self::Anxious,
        Self::Afraid,
        Self::Frustrated,
        Self::Angry,
        Self::Sad,
        Self::Embarrassed,
        Self::Confused,
        Self::Bored,
        Self::Tired,
        Self::Hurt,
    ];

    /// -1 (unpleasant) to 1 (pleasant).
    pub fn valence(self) -> f32 {
        match self {
            Self::Happy | Self::Grateful => 1.0,
            Self::Relieved => 0.8,
            Self::Calm => 0.4,
            Self::Bored | Self::Tired => -0.2,
            Self::Confused | Self::Embarrassed => -0.4,
            Self::Anxious | Self::Frustrated | Self::Sad => -0.7,
            Self::Afraid | Self::Angry | Self::Hurt => -1.0,
        }
    }

    /// Seconds for the feeling to fade by half once its cause is over.
    fn half_life(self) -> f32 {
        match self {
            Self::Afraid => 75.0,
            Self::Relieved | Self::Embarrassed | Self::Confused => 120.0,
            Self::Anxious | Self::Happy => 240.0,
            Self::Frustrated | Self::Angry => 300.0,
            Self::Grateful => 420.0,
            Self::Hurt | Self::Sad => 900.0,
            Self::Calm | Self::Bored | Self::Tired => 600.0,
        }
    }
}

/// Unmet needs, each from 0 (satisfied) to 1 (urgent).
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Needs {
    /// Arriving in time.
    pub punctuality: f32,
    /// A seat, or relief from standing.
    pub rest: f32,
    pub warmth: f32,
    pub cooling: f32,
    /// Room, away from strangers.
    pub space: f32,
    pub safety: f32,
    /// Knowing where the vehicle is, and which stop is next.
    pub information: f32,
    pub respect: f32,
    pub quiet: f32,
}

/// What a feeling or a thought is about.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Cause {
    // Waiting.
    Waiting {
        minutes: u16,
    },
    BusLate {
        minutes: u16,
    },
    BusOnTime,
    BusLeftEarly {
        minutes: u16,
    },
    BusInSight,
    PassedUp {
        full: bool,
    },
    JustMissed,
    OperatorWaited,
    DarkStop,
    // Weather and cabin climate.
    Cold,
    Heat,
    Rain,
    Snow,
    CabinCold,
    CabinHot,
    WarmInside,
    CoolInside,
    // Driving.
    HardBrake,
    HardAcceleration,
    SharpTurn,
    RoughRide,
    SmoothRide,
    MovedBeforeSettled,
    Stumbled,
    FellDown,
    SawFall,
    DoorsClosedOnMe,
    LongStop,
    // Service on board.
    RunningLate {
        minutes: u16,
    },
    MayMissConnection,
    MissedConnection,
    MadeConnection,
    ArrivingOnTime,
    ArrivingLate {
        minutes: u16,
    },
    StopSkipped,
    MissedStopAsleep,
    MissedStopDistracted,
    MyStopSoon,
    LostOnRoute,
    StopsAnnounced,
    StopsNotAnnounced,
    DoorNotOpened,
    // The operator.
    Greeted,
    OperatorCurt,
    OperatorKind,
    QuestionAnswered,
    QuestionIgnored,
    OperatorApologized,
    AskedToMove {
        curtly: bool,
    },
    HelpCalled,
    CalmedByOperator,
    // Fares.
    FareProblem,
    FareWaived,
    FareInsisted,
    GotTicket,
    /// No ticket came.
    NoTicket,
    WrongTicket,
    /// Has to pay the next bus as well.
    PaysAgain,
    // Access.
    RampDeployed,
    RampRefused,
    WaitingForRamp,
    SecuredWell,
    NotSecured,
    SecurementAreaTaken,
    HoldingUpTheBus,
    BikeRackFull,
    StrollerTrouble,
    /// Told to fold a stroller which has to stay open.
    StrollerRefused,
    OwnDogUnruly,
    UnrulyDog {
        who: RiderId,
    },
    PetTurnedAway,
    // Other riders.
    FoundSeat,
    NoSeat,
    SeatOffered,
    GaveSeat,
    Crowded,
    LoudRider {
        who: RiderId,
    },
    RiderInDistress {
        who: RiderId,
    },
    Argument,
    MedicalEmergency {
        who: RiderId,
    },
    ChildRestless,
    PleasantChat,
    // Bags and gear.
    BagBelow,
    BagsLifted,
    WaitingForBag,
    /// Nobody opened the luggage bay.
    BayShut,
    GotBagBack,
    BagDrivenOff,
    SkiDay,
    SkiBoots,
    // Mountain roads.
    IcyRoad,
    CarefulDriver,
    Storm {
        minutes: u16,
    },
    // The mood on board.
    QuietCabin,
    LivelyCabin,
    Overheard,
    Fumes,
    // The rider's circumstances.
    Trip,
    Fatigue,
    Hunger,
    Pain,
    NewToRoute,
    Regular,
    Weather,
    Scenery,
    Idle,
    InnerDistress,
    Intoxicated,
}

/// One step in the reasoning behind a rider's mood.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Appraisal {
    /// Simulation time in seconds since the service day began.
    pub time: f64,
    pub cause: Cause,
    pub emotion: Emotion,
    /// Change in the emotion's strength.
    pub delta: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Thought {
    pub time: f64,
    /// In English, whatever language the rider thinks in.
    pub text: String,
    pub language: Language,
    pub cause: Cause,
    pub emotion: Emotion,
}

const HISTORY: usize = 24;
const THOUGHTS: usize = 12;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Mind {
    levels: [f32; Emotion::ALL.len()],
    baseline: [f32; Emotion::ALL.len()],
    pub needs: Needs,
    appraisals: VecDeque<Appraisal>,
    pub(crate) thoughts: VecDeque<Thought>,
}

impl Mind {
    pub(crate) fn new(p: &Person) -> Self {
        let t = p.personality;
        let c = p.condition;
        let mut baseline = [0.0; Emotion::ALL.len()];
        baseline[Emotion::Calm as usize] = 0.35 + 0.25 * t.patience - 0.4 * c.distress;
        baseline[Emotion::Happy as usize] = 0.12 * t.humor + 0.10 * t.sociability;
        baseline[Emotion::Anxious as usize] =
            0.16 * t.worry + 0.10 * (1.0 - p.familiarity) + 0.5 * c.distress;
        baseline[Emotion::Afraid as usize] = 0.35 * c.distress;
        baseline[Emotion::Tired as usize] = 0.7 * c.fatigue;
        baseline[Emotion::Hurt as usize] = 0.5 * c.pain;
        baseline[Emotion::Confused as usize] = 0.2 * c.intoxication + 0.25 * c.distress;
        Self {
            levels: baseline,
            baseline,
            needs: Needs::default(),
            appraisals: VecDeque::with_capacity(HISTORY),
            thoughts: VecDeque::with_capacity(THOUGHTS),
        }
    }

    /// 0 to 1.
    pub fn level(&self, e: Emotion) -> f32 {
        self.levels[e as usize]
    }

    /// The feeling which most colors behavior.  Mild feelings yield to calm.
    pub fn dominant(&self) -> Emotion {
        let strongest = Emotion::ALL
            .into_iter()
            .skip(1)
            .max_by(|a, b| self.level(*a).total_cmp(&self.level(*b)))
            .unwrap_or(Emotion::Calm);
        if self.level(strongest) > 0.3 && self.level(strongest) > 0.8 * self.level(Emotion::Calm) {
            strongest
        } else {
            Emotion::Calm
        }
    }

    /// -1 (miserable) to 1 (delighted).
    pub fn valence(&self) -> f32 {
        let sum: f32 = Emotion::ALL
            .into_iter()
            .map(|e| e.valence() * self.level(e))
            .sum();
        sum.clamp(-1.0, 1.0)
    }

    /// Recent reasons for the mood, oldest first.
    pub fn appraisals(&self) -> impl DoubleEndedIterator<Item = &Appraisal> {
        self.appraisals.iter()
    }

    /// Recent thoughts, oldest first.
    pub fn thoughts(&self) -> impl DoubleEndedIterator<Item = &Thought> {
        self.thoughts.iter()
    }

    pub(crate) fn feel(&mut self, time: f64, cause: Cause, emotion: Emotion, delta: f32) {
        let level = &mut self.levels[emotion as usize];
        let before = *level;
        // Diminishing returns near the top of the scale.
        *level = if delta > 0.0 {
            before + delta * (1.0 - before)
        } else {
            (before + delta).max(0.0)
        };
        let applied = *level - before;
        if emotion.valence() * applied < 0.0 && emotion != Emotion::Calm {
            let calm = &mut self.levels[Emotion::Calm as usize];
            *calm = (*calm - 0.5 * applied.abs()).max(0.0);
        }
        if applied > 0.0 {
            let fades: &[Emotion] = match emotion {
                Emotion::Relieved | Emotion::Grateful => {
                    &[Emotion::Anxious, Emotion::Afraid, Emotion::Frustrated]
                }
                Emotion::Happy => &[Emotion::Frustrated, Emotion::Bored, Emotion::Sad],
                Emotion::Calm => &[Emotion::Angry, Emotion::Afraid, Emotion::Anxious],
                _ => &[],
            };
            for f in fades {
                self.levels[*f as usize] *= 1.0 - 0.6 * applied;
            }
        }
        if applied.abs() < 0.004 {
            return;
        }
        if self.appraisals.len() == HISTORY {
            self.appraisals.pop_front();
        }
        self.appraisals.push_back(Appraisal {
            time,
            cause,
            emotion,
            delta: applied,
        });
    }

    /// Moves a level without recording a reason, for slow drifts.
    pub(crate) fn drift(&mut self, emotion: Emotion, toward: f32, rate: f32) {
        let level = &mut self.levels[emotion as usize];
        *level += (toward - *level) * rate.clamp(0.0, 1.0);
    }

    pub(crate) fn decay(&mut self, dt: f32) {
        for e in Emotion::ALL {
            let keep = 0.5_f32.powf(dt / e.half_life());
            let base = self.baseline[e as usize];
            let level = &mut self.levels[e as usize];
            *level = base + (*level - base) * keep;
        }
    }

    pub(crate) fn think(&mut self, thought: Thought) {
        if self.thoughts.len() == THOUGHTS {
            self.thoughts.pop_front();
        }
        self.thoughts.push_back(thought);
    }

    /// Lowers the resting level of distress after help arrives.
    pub(crate) fn soothe(&mut self, factor: f32) {
        for e in [Emotion::Anxious, Emotion::Afraid, Emotion::Confused] {
            self.baseline[e as usize] *= factor;
            self.levels[e as usize] *= factor;
        }
    }
}
