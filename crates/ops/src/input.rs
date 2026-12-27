//! What the game tells operations, every tick and on operator commands.
//!
//! Units are SI, and times are seconds since the service day began.  Leave an
//! `Option` as `None` when the game cannot measure the value: rules which need
//! the value are then skipped, and never counted against the operator.

use rtd_core::vehicle::{Controls, VehicleState};
use serde::{Deserialize, Serialize};

use crate::dispatch::Message;
use crate::fares::FareEvent;
use crate::tickets::TicketEvent;

/// One tick, at about 10 Hz.
#[derive(Clone, Copy, Debug)]
pub struct Observation<'a> {
    pub time: f64,
    pub controls: &'a Controls,
    /// The bus, or the lead car of a train.
    pub vehicle: &'a VehicleState,
    pub ride: Ride,
    pub around: &'a Surroundings,
    pub cabin: &'a Cabin,
    /// What happened since the previous tick.
    pub events: &'a [Event],
}

/// Filtered motion at the passenger cabin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ride {
    /// Positive when speeding up.
    pub longitudinal: f32,
    pub lateral: f32,
    pub jerk: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Surroundings {
    pub speed_limit: Option<f32>,
    /// What suits the road when dry, where less than the limit.  For example,
    /// the advisory speed of a curve.
    pub advisory_speed: Option<f32>,
    /// The chain law is on, where the vehicle drives.
    pub chain_law: bool,
    pub surface: RoadSurface,
    pub traction: Traction,
    pub place: Place,
    /// The vehicle ahead in the lane.
    pub lead: Option<Lead>,
    /// From the front door sill to the curb or platform edge.
    pub curb_gap: Option<f32>,
    /// From the rear wheels to the curb.
    pub rear_curb_gap: Option<f32>,
    /// The next highway-rail crossing for a bus, or road crossing for a train.
    pub crossing: Option<Crossing>,
    /// Speed of general traffic in the next lane.
    pub adjacent_traffic_speed: Option<f32>,
    /// Degrees Celsius.
    pub air_temperature: Option<f32>,
    /// Below 20 °F for the last 24 hours.
    pub cold_spell: bool,
    pub full_daylight: Option<bool>,
    /// Someone or something suddenly entered the path: hard braking is the
    /// right response.
    pub hazard: bool,
    pub next_stop: Option<StopScene>,
    /// A vehicle with transferring customers is in sight, and has yet to
    /// arrive.
    pub connection_in_sight: Option<bool>,
    /// Seconds until the next vehicle of the route.
    pub follower_headway: Option<f32>,
    /// Meters left of the drive to the first stop, while the vehicle keeps to
    /// the planned way there.
    pub to_first_stop: Option<f32>,
    /// Trains only.
    pub rail: Option<RailScene>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoadSurface {
    #[default]
    Dry,
    Wet,
    PackedSnow,
    Ice,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Traction {
    #[default]
    Tires,
    Chains,
    AutoSock,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// Inside a division's gates, or a rail yard.
    pub division: bool,
    /// Inside a bus station or its loop.
    pub station: bool,
    pub sixteenth_street: bool,
    pub freeway: bool,
    pub express_lane: bool,
    /// The express lane has a physical barrier.
    pub barrier_separated: bool,
    /// The signed US 36 bus shoulder.
    pub bus_shoulder: bool,
    pub in_intersection: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lead {
    pub id: u32,
    /// Bumper to bumper.
    pub gap: f32,
    pub speed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Crossing {
    pub id: u32,
    /// From the front of the vehicle to the nearest rail, or to the nearest
    /// edge of the road for a train.  Negative once past.
    pub distance: f32,
    /// Lights flash, or a gate is not fully up.
    pub warning_active: bool,
    /// A traffic signal, an exempt sign, an officer, or a street railway in a
    /// business district removes the duty to stop.
    pub stop_exempt: bool,
    pub gated: bool,
    /// Trains do not sound the horn.  `None` where no source tells.
    pub quiet_zone: Option<bool>,
}

/// The scene at a stop of the current trip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StopScene {
    /// Index into `TripPlan::stops`.
    pub stop: usize,
    /// Customers who want this trip.
    pub waiting: u16,
    pub mobility_aid_waiting: bool,
    pub visually_impaired_waiting: bool,
    /// A parked car, a snowbank, or another bus keeps the bus off the curb.
    pub obstructed: bool,
    /// Another bus in front serves the stop.
    pub bus_ahead: bool,
    /// Construction or a detour closed the stop.
    pub closed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RailScene {
    pub track: Track,
    pub on_curve: bool,
    /// Restricted speed is in effect.
    pub restricted: bool,
    /// The next signal which governs the track.
    pub signal: Option<SignalAhead>,
    /// From the front of the train to the high block, or to the platform's
    /// stopping mark.  Positive when short.
    pub berth_offset: Option<f32>,
    /// The platform beside the train.
    pub platform: Option<PlatformSide>,
    /// The train protection system is cut in and working.
    pub train_control_active: Option<bool>,
    /// Positive train control warns of a speed limit ahead, and brakes unless
    /// the operator slows down.
    pub train_control_warning: bool,
    /// The train protection system is braking the train.
    pub penalty_braking: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Track {
    #[default]
    Main,
    /// In a downtown street.
    Downtown,
    Crossover,
    Auxiliary,
    Yard,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SignalAhead {
    pub id: u32,
    pub distance: f32,
    pub aspect: RailAspect,
    /// Bars at an intersection, which hold a train like any traffic light.
    pub street: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlatformSide {
    Left,
    Right,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cabin {
    pub aboard: u16,
    /// Nobody else fits.
    pub full: bool,
    /// Customers who need care and have yet to sit or hold on.
    pub vulnerable_unseated: u16,
    /// Somebody stands in the aisle.
    pub standees: bool,
    pub stop_requested: bool,
    pub seat_belt: Option<bool>,
    pub in_seat: bool,
    pub phone_in_use: bool,
}

impl Default for Cabin {
    fn default() -> Self {
        Self {
            aboard: 0,
            full: false,
            vulnerable_unseated: 0,
            standees: false,
            stop_requested: false,
            seat_belt: None,
            in_seat: true,
            phone_in_use: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Event {
    /// The operator looked at a mirror, or checked a direction.
    Glance(Glance),
    /// The front of the vehicle entered a signalized intersection.
    SignalEntered {
        aspect: Aspect,
        /// The vehicle could have stopped comfortably when yellow began.
        could_stop: bool,
    },
    /// A signal turned against the vehicle, which stands in the intersection.
    BlockedIntersection,
    TurnBegan {
        left: bool,
        /// A four-lane highway, or a limit over 40 mph.
        fast_road: bool,
    },
    TurnEnded,
    /// The rear wheels are around a right turn, too.
    RightTurnMade {
        /// How close they came to the curb, in meters.
        rear_gap: f32,
    },
    RoundaboutExited,
    /// Clearance from the mirror.
    PassedBicyclist {
        clearance: f32,
    },
    PassedFlashingVehicle {
        lanes_between: u8,
        lane_change_possible: bool,
    },
    EmergencyVehicle {
        yielded: bool,
    },
    Pedestrian {
        yielded: bool,
    },
    LaneChanged {
        crossed_double_white: bool,
    },
    CurbStruck,
    Collision(Collision),
    /// A vehicle of another route opened its doors at the stop or station.
    ConnectionMade {
        route: String,
    },
    /// A vehicle of another route waits for customers who change to that route.
    ConnectionHeld {
        route: String,
    },
    /// The front of the train passed a wayside signal.
    RailSignal(RailSignal),
    Rider(RiderEvent),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Glance {
    LeftMirror,
    RightMirror,
    InteriorMirror,
    /// Along a railroad track or a cross street.
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aspect {
    Green,
    Yellow,
    Red,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Collision {
    pub with: Struck,
    pub impact_speed: f32,
    pub preventable: bool,
    pub injury: bool,
    /// For the report, e.g., `a car`.
    pub what: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Struck {
    Person,
    /// The front of the bus struck the rear of the vehicle.
    VehicleAhead,
    Vehicle,
    Object,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RailSignal {
    pub aspect: RailAspect,
    /// A bar signal at a street intersection, instead of a block signal.
    pub street: bool,
    /// The controller authorized passing a stop signal.
    pub authorized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RailAspect {
    Clear,
    Approach,
    Stop,
    /// Unlit, or contradictory: treated as the most restrictive.
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RiderEvent {
    pub rider: u64,
    pub kind: RiderEventKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RiderEventKind {
    Boarded,
    Alighted,
    StopRequest,
    Fare(FareEvent),
    /// The same, for a ride to or from Denver Airport.
    AirportFare(FareEvent),
    Ticket(TicketEvent),
    /// Brought bags to a luggage bay.
    BagStowRequested {
        bags: u8,
    },
    /// Set a bag down beside a bay, ready for the operator.
    BagSetDown,
    /// The operator put one bag into a bay.  `seat` tells whether the owner
    /// has a seat, or has agreed to stand.
    BagStowed {
        seat: bool,
    },
    /// Gave up waiting for the operator to load the bags.
    BagRefused,
    /// Got off, and waits at a luggage bay.
    BagRetrievalRequested {
        bags: u8,
    },
    /// The operator set one bag on the ground.  The owner of an unclaimed bag
    /// rides on.
    BagSetOut {
        claimed: bool,
    },
    /// Has one bag back.
    BagRetrieved,
    /// Rides on without a bag which stayed on the sidewalk.
    BagLeftOutside,
    /// Left without a bag which is still in a bay.
    BagForgotten,
    /// Put a bicycle on the front rack, or took one off.
    BikeHandled,
    /// Offers cash for help with bags.
    TipOffered {
        cents: u32,
        /// The operator did more than load ordinary bags.
        extra_effort: bool,
    },
    /// Boarded with a wheelchair or another mobility aid.
    MobilityAidBoarded,
    /// Boarded or left a train over the bridge plate, or could not, since the
    /// operator did not lay the plate.
    HighBlock {
        helped: bool,
    },
    StrollerBoarded {
        folded: bool,
        /// Somebody's disability rules folding out.
        needed: bool,
    },
    /// Was told to fold a stroller which has to stay open.
    StrollerRefused,
    /// An animal aboard threatens customers.
    AnimalUnruly,
    /// The securement area or the ramp kept the customer off.
    MobilityAidNotBoarded,
    /// Someone sits in the securement area which a boarding customer needs.
    SecurementAreaOccupied,
    /// Running toward the stop, in view of the operator.
    Running,
    /// The runner boarded, or gave up.
    RunnerDone {
        boarded: bool,
        /// Stopping would have been unsafe.
        unsafe_to_wait: bool,
    },
    /// Asked to get off between stops.
    NightStopRequest {
        alone: bool,
    },
    /// Wanted the stop which the vehicle passed.
    MissedStop,
    /// Customers without a mobility aid still waited when the vehicle left a
    /// stop which it served.
    LeftAtStop {
        customers: u16,
        room: Room,
    },
    Fell {
        needs_ambulance: bool,
    },
    MedicalEmergency,
    /// The ambulance stands beside the vehicle.
    AmbulanceHere,
    /// Got off with paramedics.
    LeftForCare,
    Disturbance {
        violent: bool,
    },
    LeftArticle,
    /// A complaint or commendation which reaches RTD's customer care.
    Comment {
        text: String,
        favorable: bool,
    },
}

/// Room for the customers whom a vehicle leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Room {
    Full,
    /// Standees kept others from the places in the back.
    BehindStandees,
    Free,
}

/// What the operator does apart from driving.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    SignIn,
    /// Checks an item of `pretrip.toml` by its id.
    Inspect(String),
    /// Writes a defect up, during any inspection or in service.
    ReportDefect(String),
    /// Takes the vehicle to the mechanic, or gets the missing supply.
    ResolveDefect(String),
    LogOn {
        employee: String,
        block: String,
    },
    ProgramFarebox,
    LogOff,
    SetSign(Sign),
    /// Calls a stop of the current trip by voice.
    AnnounceStop(usize),
    /// Calls the route and destination to customers outside.
    AnnounceRoute,
    ClearSecurementArea,
    OfferSecurement(u64),
    /// Gives a customer who cannot board the form and a three-hour pass, and
    /// tells how the ride will continue.
    GivePassUpForm(u64),
    AskAboutAnimal(u64),
    /// Asks the owner to control an unruly animal.
    ControlAnimal,
    /// Looks into the bays, along the latches, and over the sidewalk.
    CheckBays,
    ReplyToTip {
        rider: u64,
        accepted: bool,
    },
    StateFare(u64),
    /// Refuses to continue, or blocks the door, over a fare.
    DetainCustomer(u64),
    /// Apologizes, and lets a customer off at a safe place between stops.
    ReleaseCustomer(u64),
    /// Reads train orders and special instructions (rail).
    ReadOrders,
    Send(Message),
    /// Reads the oldest unread message from the control center.
    AcknowledgeMessage,
    WalkAround,
    /// Sets the reflectors out behind a disabled bus, or picks them up.
    SetReflectors(bool),
    /// Keeps customers away from a spill with the tape from the chain box.
    RopeOff,
    /// Goes on with another bus, which has this fleet number.
    TradeBus(String),
    SweepInterior,
    /// Tells the relief operator about detours, defects, and stop requests.
    BriefRelief,
    /// Hands the vehicle to the relief operator, or takes over from one.
    ChangeOperator,
    /// Ends the current trip before the last stop.
    TurnShort,
    SubmitInspectionReport,
    FileAccidentReport,
    /// Asks the people at the scene of an accident for their names.
    HandOutWitnessCards,
    /// Trades licenses and insurers with the other driver.
    ExchangeInformation,
    SignOut,
    /// Jumps past the current phase.  The game treats the phase's duties as
    /// done, and grades none of them.
    SkipPhase,
    /// Leaves the whole trip out, also before the departure.
    SkipTrip,
}

/// What the destination signs show.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sign {
    #[default]
    Blank,
    Trip {
        route: String,
        headsign: String,
    },
    /// Moving between terminals to start another route.
    Interline,
    Garage,
    BusFull,
    DropOffOnly,
}
