//! The shift: phases, duties, and everything that happens on the way.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, ensure};
use glam::{DVec3, Vec3Swizzles};
use jiff::civil::Date;
use rtd_core::vehicle::Blinker;

use crate::baggage::{Baggage, Moved};
use crate::breakdown::{Breakdown, Progress};
use crate::debrief::TripTally;
use crate::dispatch::{
    Canned, Channel, ControlCenter, HoldReason, Instruction, Message, Reply, Topic,
};
use crate::driving::{Check, Driving, Job, dry_speed};
use crate::fares::Farebox;
use crate::findings::{Ledger, LedgerEvent, Sample, Scene};
use crate::incidents::{Equipment, Generator, Incident, Kind, Rates, Trouble};
use crate::input::{
    Action, Event, Glance, Observation, Place, RiderEvent, RiderEventKind, RoadSurface, Room, Sign,
    StopScene, Struck, Traction,
};
use crate::output::{
    Duty, Hold, NextStop, Notice, NoticeKind, Phase, Radio, Sent, SentKind, Status, TripStatus,
};
use crate::plan::{
    Assignment, End, FreeRunning, Piece, Placement, ServiceClass, Start, StopPlan, TripPlan,
};
use crate::pretrip::{Checklist, Inspection};
use crate::rail::{self, Rail};
use crate::rules::{Category, Facts, RuleBook, Severity};
use crate::spill::Spill;
use crate::storm::{self, Delays, Passage, RoadState, Storm};
use crate::tickets::Tickets;
use crate::tracking::{Motion, StopStatus, TrackEvent, Tracker};

/// Time to send a required message before the rule counts, in seconds.  Game
/// settings.
const REPORT_GRACE: f64 = 180.0;
/// Seconds of idling which cool an engine in weather of `HOT` °C, 85 °F, or
/// more.
const COOLDOWN: f64 = 30.0;
const HOT: f32 = 29.4;
const HELP_GRACE: f64 = 120.0;
/// Distance which counts as leaving a place.
const MOVED_OFF: f64 = 30.0;
/// Meters left where the drive to the first stop is over.
const GATE: f32 = 5.0;

/// How to run a shift.
#[derive(Clone, Debug)]
pub struct Setup {
    pub assignment: Assignment,
    pub date: Date,
    /// Repeats the same defects, incidents, and radio delays.
    pub seed: u64,
    pub rates: Rates,
    pub storm: Option<Storm>,
}

/// Where the player starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartAt {
    /// At the division, or at the relief point.
    Report,
    /// At a stop of a trip, ready to drive.  Trips count across the shift.
    Trip { trip: usize, stop: usize },
}

/// Why the operator pays attention to a time limit.
#[derive(Clone, Debug)]
struct FollowUp {
    from: f64,
    due: f64,
    scene: Scene,
    kind: FollowUpKind,
}

#[derive(Clone, Debug, PartialEq)]
enum FollowUpKind {
    LateOver15 {
        recovery_insufficient: bool,
        late: f64,
    },
    LateTerminal {
        late: f64,
    },
    /// Rail: call Control when two minutes late.
    LateTrain,
    FullBus,
    MissedStop {
        released: bool,
    },
    NightStop {
        alone: bool,
        hours: bool,
        core: bool,
        released: bool,
    },
    Emergency,
    UnclaimedBag,
    Printer,
}

/// From an animal's first bark until the bus drives on.
#[derive(Clone, Debug)]
struct Unruly {
    owner: u64,
    since: f64,
    asked: bool,
    message: bool,
    /// Stood with every door open.
    opened: bool,
    cleared: bool,
}

#[derive(Clone, Debug)]
struct HoldState {
    stop: usize,
    seconds: f64,
    reason: HoldReason,
    until: Option<f64>,
    met: bool,
}

#[derive(Clone, Debug)]
struct Layover {
    since: f64,
    /// The vehicle rolls, so that the arrival is yet to come.
    moved: bool,
    engine_off: Option<f64>,
    engine_on_since: Option<f64>,
    longest_idle: f64,
    odometer: f64,
    swept: bool,
    last_of_piece: bool,
    restricted: bool,
    /// The engine cools down before the operator shuts the engine off.
    hot: bool,
}

#[derive(Clone, Debug)]
struct Accident {
    scene: Scene,
    injury: bool,
    odometer: f64,
    secured: bool,
    message: bool,
    /// Another motorist is involved.
    motorist: bool,
    exchanged: bool,
    witnesses: bool,
    cleared: bool,
    left_early: bool,
    report_filed: bool,
}

/// Meters short of the sign from which customers at the sign still find the bus.
const AT_SIGN: f64 = 6.0;

/// What happened at the stop being served.
#[derive(Clone, Debug, Default)]
struct Visit {
    others_boarded: bool,
    aids_boarded: Vec<u64>,
    aid_refused: bool,
    area_occupied: bool,
    area_cleared: bool,
    offered: BTreeSet<u64>,
    forms: u32,
    ramp_used: bool,
    hazards_with_ramp: bool,
    hazards_without_ramp: bool,
    route_called: bool,
    doors_closed_at: Option<f64>,
    unseated: u16,
    since: f64,
    released_by_dispatch: bool,
    /// Served the stop from behind another bus.
    behind: bool,
    /// The bus in front still serves the stop.
    bus_ahead: bool,
    /// Pulled forward, and opened the doors again at the sign.
    second_stop: bool,
    visually_impaired: bool,
}

pub struct Operations {
    pub setup: Setup,
    pub ledger: Ledger,
    pub log: Vec<Notice>,
    pub inspection: Inspection,
    pub farebox: Farebox,
    pub(crate) tallies: BTreeMap<usize, TripTally>,
    pub(crate) comments: Vec<(f64, String, bool)>,
    /// `(piece, trip in the piece)` per trip of the shift.
    trips: Vec<(usize, usize)>,
    piece: usize,
    trip: usize,
    phase: Phase,
    tracker: Option<Tracker>,
    driving: Driving,
    rail: Rail,
    center: ControlCenter,
    generator: Generator,
    time: f64,
    fresh: Vec<Notice>,

    signed_in: Option<f64>,
    logged_on: bool,
    farebox_on: bool,
    sign: Sign,
    walked_around: bool,
    briefed: bool,
    orders_read: bool,
    report_submitted: bool,
    took_over: bool,
    announcements_work: bool,

    sent: Vec<(f64, Message)>,
    pending_sent: Option<Sent>,
    inbox: Vec<Reply>,
    permissions: BTreeSet<&'static str>,
    hold: Option<HoldState>,
    follow_ups: Vec<FollowUp>,
    layover: Option<Layover>,
    accident: Option<Accident>,
    breakdown: Option<Breakdown>,
    spill: Option<Spill>,
    /// A trade bus comes to the next terminal.
    trade: bool,
    unruly: Option<Unruly>,
    animals_asked: BTreeMap<u64, u32>,
    relief: Option<ReliefState>,
    visit: Visit,
    announced: BTreeSet<usize>,
    late_reported: BTreeSet<usize>,
    active_detour: bool,
    /// An emergency aboard, and whether help is on the way.
    emergency: Option<bool>,
    /// Customers aboard who need an ambulance.
    patients: BTreeSet<u64>,
    open_defects: Vec<String>,
    unreported_defects: Vec<String>,
    articles: u32,
    found_articles: u32,

    was_in_division: bool,
    doors_were_open: bool,
    ramp_was_out: bool,
    drive_time: f64,
    parked_gap: Option<f64>,
    last_place: String,
    stop_requested: bool,
    warned_hot: f64,
    checked_yard: bool,
    /// When the parking brake was last on before the pull-out.
    held: Option<f64>,

    baggage: Baggage,
    tickets: Tickets,
    /// Offered and unanswered, in cents, by customer.
    /// Cents, and whether extra effort earned them.
    tips: BTreeMap<u64, (u32, bool)>,
    delays: Delays,
    /// Deviation on leaving the last stop, and meters driven since, in all
    /// and on snow.
    leg: (f64, f64, f64),
    passage: Passage,
    /// Road updates of the trip, last first.
    road_updates: Vec<(f64, RoadState)>,
    road_closed: bool,
    chains_needed: bool,
}

#[derive(Clone, Copy, Debug)]
struct ReliefState {
    due: f64,
    arrived: f64,
    present: bool,
    /// When the control center gets someone there after all.
    expected: Option<f64>,
}

impl Operations {
    pub fn new(setup: Setup, start: StartAt) -> Result<Self> {
        let pieces = &setup.assignment.pieces;
        ensure!(
            !pieces.is_empty() && pieces.iter().all(|p| !p.trips.is_empty()),
            "an assignment needs at least one trip in every piece"
        );
        ensure!(
            pieces
                .iter()
                .flat_map(|p| &p.trips)
                .all(|t| t.stops.len() > 1 && t.path.len() == t.path_dist.len()),
            "a trip needs two stops, and a distance per path point"
        );
        let trips: Vec<(usize, usize)> = pieces
            .iter()
            .enumerate()
            .flat_map(|(i, p)| (0..p.trips.len()).map(move |j| (i, j)))
            .collect();
        let vehicle = &pieces[0].vehicle;
        let book = match vehicle.class {
            rtd_core::vehicle::VehicleClass::CommuterRail => RuleBook::rail(true)?,
            rtd_core::vehicle::VehicleClass::LightRail => RuleBook::rail(false)?,
            _ => RuleBook::bus()?,
        };
        let from = f64::from(pieces[0].starts_at().0);
        let to = pieces[pieces.len() - 1]
            .trips
            .last()
            .map_or(from, |t| f64::from(t.end().0));
        let first = match start {
            StartAt::Report => 0,
            StartAt::Trip { trip, .. } => trip,
        };
        ensure!(first < trips.len(), "the shift has no trip {first}");
        let mut ops = Self {
            ledger: Ledger::new(book),
            log: Vec::new(),
            inspection: Self::inspection(&setup, 0),
            farebox: Farebox::default(),
            tallies: BTreeMap::new(),
            comments: Vec::new(),
            piece: trips[first].0,
            trip: first,
            trips,
            phase: Phase::Report,
            tracker: None,
            driving: Driving::default(),
            rail: Rail::default(),
            center: ControlCenter::new(setup.seed),
            generator: Generator::new(setup.seed, &setup.rates, from, to),
            time: from,
            fresh: Vec::new(),
            signed_in: None,
            logged_on: false,
            farebox_on: false,
            sign: Sign::Blank,
            walked_around: false,
            briefed: false,
            orders_read: false,
            report_submitted: false,
            took_over: false,
            announcements_work: vehicle.announcements,
            sent: Vec::new(),
            pending_sent: None,
            inbox: Vec::new(),
            permissions: BTreeSet::new(),
            hold: None,
            follow_ups: Vec::new(),
            layover: None,
            accident: None,
            breakdown: None,
            spill: None,
            trade: false,
            unruly: None,
            animals_asked: BTreeMap::new(),
            relief: None,
            visit: Visit::default(),
            announced: BTreeSet::new(),
            late_reported: BTreeSet::new(),
            active_detour: false,
            emergency: None,
            patients: BTreeSet::new(),
            open_defects: Vec::new(),
            unreported_defects: Vec::new(),
            articles: 0,
            found_articles: 0,
            was_in_division: false,
            doors_were_open: false,
            ramp_was_out: false,
            drive_time: 0.0,
            parked_gap: None,
            last_place: String::new(),
            stop_requested: false,
            warned_hot: f64::NEG_INFINITY,
            checked_yard: false,
            held: None,
            baggage: Baggage::default(),
            tickets: Tickets::default(),
            tips: BTreeMap::new(),
            delays: Delays::default(),
            leg: (0.0, 0.0, 0.0),
            passage: Passage::default(),
            road_updates: Vec::new(),
            road_closed: false,
            chains_needed: false,
            setup,
        };
        match start {
            StartAt::Report => {
                if matches!(ops.piece().start, Start::Relief { .. }) {
                    ops.phase = Phase::TakeOver;
                }
                ops.last_place = ops.start_place();
            }
            StartAt::Trip { trip, stop } => {
                let plan = ops.trip_plan(trip).clone();
                ensure!(
                    stop + 1 < plan.stops.len(),
                    "trip {trip} has no departure from stop {stop}"
                );
                ops.time = f64::from(plan.stops[stop].departure.0);
                ops.equip();
                ops.board(trip, stop);
            }
        }
        Ok(ops)
    }

    fn inspection(setup: &Setup, piece: usize) -> Inspection {
        let vehicle = &setup.assignment.pieces[piece].vehicle;
        let list = if vehicle.is_rail() {
            // RTD's rail checklist, SOP 102.3, is not public.
            Checklist {
                section: Vec::new(),
            }
        } else {
            let month = setup.date.month();
            Checklist::bus(vehicle, !(5..=9).contains(&month))
        };
        let mut inspection = Inspection::new(list);
        inspection.seed_defects(setup.seed ^ piece as u64, setup.rates.defect);
        inspection
    }

    // ------------------------------------------------------- Queries ----

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn piece(&self) -> &Piece {
        &self.setup.assignment.pieces[self.piece]
    }

    pub fn trip_plan(&self, trip: usize) -> &TripPlan {
        let (p, t) = self.trips[trip];
        &self.setup.assignment.pieces[p].trips[t]
    }

    pub fn trip_count(&self) -> usize {
        self.trips.len()
    }

    /// The current or next trip, with the state of every stop.
    /// The vehicle appears `dist` meters along the trip's path, past the first
    /// stop.
    pub fn resume(&mut self, dist: f64, time: f64) {
        if matches!(self.phase, Phase::Layover { .. }) {
            self.leave_layover(time);
        }
        if let Some(t) = &mut self.tracker {
            t.resume(dist);
        }
    }

    pub fn tracker(&self) -> Option<&Tracker> {
        self.tracker.as_ref()
    }

    /// Automatic stop announcements work.
    pub fn announcements_work(&self) -> bool {
        self.announcements_work
    }

    pub fn status(&self) -> Status {
        let trip = self.tracker.as_ref().map(|t| TripStatus {
            route: t.trip.route.clone(),
            headsign: t.trip.headsign.clone(),
            deviation: t.deviation(self.time),
            dist: t.dist(),
            next: t
                .records
                .iter()
                .enumerate()
                .filter(|(i, r)| {
                    matches!(r.status, StopStatus::Ahead | StopStatus::Serving)
                        || r.status == StopStatus::Excluded && t.next_stop().is_some_and(|n| *i > n)
                })
                .map(|(i, r)| {
                    let s = &t.trip.stops[i];
                    let last = i + 1 == t.trip.stops.len();
                    NextStop {
                        stop: i,
                        name: s.name.clone(),
                        distance: s.dist - t.dist(),
                        scheduled: f64::from(if last { s.arrival.0 } else { s.departure.0 }),
                        timepoint: s.timepoint,
                        connections: s.connections.clone(),
                        closed: r.status == StopStatus::Excluded,
                    }
                })
                .collect(),
            stop_requested: self.stop_requested,
            off_route: t.off_route(),
        });
        let piece = self.piece();
        Status {
            time: self.time,
            phase: self.phase,
            run: self.setup.assignment.run.clone(),
            block: piece.block.clone(),
            vehicle: piece.vehicle.number.clone(),
            operator: self
                .logged_on
                .then(|| self.setup.assignment.employee.clone()),
            farebox_on: self.farebox_on,
            sign: self.sign.clone(),
            trip,
            radio: Radio {
                sent: self.pending_sent.clone(),
                inbox: self.inbox.clone(),
            },
            hold: self.hold.as_ref().filter(|h| !h.met).map(|h| Hold {
                stop: h.stop,
                until: h.until.unwrap_or_else(|| self.hold_until(h, self.time)),
                reason: match &h.reason {
                    HoldReason::Connection { route } => format!("Connection with route {route}"),
                    HoldReason::Headway => "Spacing".into(),
                    HoldReason::Traffic => "Traffic".into(),
                    HoldReason::Road => "Road blocked".into(),
                },
            }),
            fares: self.farebox.prompts(),
            duties: self.duties(),
            at_accident: self.at_accident(),
            trouble: self
                .breakdown
                .as_ref()
                .filter(|b| !b.repaired)
                .map(|b| b.trouble),
            reflectors_out: self.breakdown.as_ref().is_some_and(|b| b.reflectors_out),
            spill: self.spill.is_some(),
            waits_for_supervisor: self.spill.as_ref().is_some_and(Spill::waits),
            injury: self.accident.as_ref().is_some_and(|a| a.injury),
        }
    }

    /// Whether the vehicle still has to stay where an accident happened.
    fn at_accident(&self) -> bool {
        self.accident
            .as_ref()
            .is_some_and(|a| !a.cleared && !a.left_early)
    }

    fn duties(&self) -> Vec<Duty> {
        let duty = |text: &str, done: bool| Duty {
            text: text.into(),
            done,
        };
        let rail = self.is_rail();
        let sign_on = |list: &mut Vec<Duty>| {
            list.push(duty("Log on to the terminal", self.logged_on));
            if !rail {
                list.push(duty("Program the farebox", self.farebox_on));
            }
        };
        let mut list = Vec::new();
        if let Some(a) = self.accident.as_ref().filter(|_| self.at_accident()) {
            list.push(duty("Set the parking brake", a.secured));
            list.push(duty("Send message 4 or 5 about the accident", a.message));
            if a.motorist {
                list.push(duty(
                    "Exchange information with the other driver",
                    a.exchanged,
                ));
            }
            list.push(duty("Hand out witness cards", a.witnesses));
            list.push(duty("Wait until the supervisor lets you go", false));
        }
        if let Some(b) = &self.breakdown {
            list.extend(b.duties().into_iter().map(|(text, done)| duty(text, done)));
        }
        if let Some(s) = &self.spill {
            list.extend(s.duties().into_iter().map(|(text, done)| duty(text, done)));
        }
        match self.phase {
            Phase::Report => list.push(duty("Sign in", self.signed_in.is_some())),
            Phase::PreTrip if rail => {
                list.push(duty("Read the train orders", self.orders_read));
                list.push(duty(
                    "Inspect the train from the ground",
                    self.walked_around,
                ));
                sign_on(&mut list);
            }
            Phase::PreTrip => {
                list.push(duty(
                    "Complete the pre-trip inspection",
                    self.inspection.required_ratio() >= 1.0,
                ));
                if !self.inspection.unsafe_to_pull_out().is_empty() {
                    list.push(duty("Take the defects to the mechanic", false));
                }
                sign_on(&mut list);
                list.push(duty("Set the sign for the first trip", self.sign_ok()));
            }
            Phase::TakeOver => {
                list.push(duty("Be at the relief point", self.signed_in.is_some()));
                list.push(duty("Take the vehicle over", self.took_over));
                list.push(duty("Walk around the vehicle", self.walked_around));
                sign_on(&mut list);
            }
            Phase::Layover { .. } => {
                if let Some(l) = &self.layover {
                    list.push(duty("Walk through the vehicle", l.swept));
                    if self.idle_rule() && l.restricted {
                        let text = if l.hot {
                            "Idle 30 seconds to cool, then shut the engine down"
                        } else {
                            "Shut the engine down"
                        };
                        list.push(duty(text, l.engine_off.is_some()));
                    }
                }
                if self.trade_ready() {
                    list.push(duty("Take the trade bus", false));
                } else if !self.logged_on || !rail && !self.farebox_on {
                    sign_on(&mut list);
                }
                list.push(duty("Set the sign for the next trip", self.sign_ok()));
            }
            Phase::HandOver => {
                let present = self.relief.is_some_and(|r| r.present);
                if present {
                    list.push(duty("Brief the relief operator", self.briefed));
                    list.push(duty("Log off", !self.logged_on));
                    list.push(duty("Hand the vehicle over", false));
                } else if rail {
                    list.push(duty(
                        "Call Control: the relief is late",
                        self.called_control(),
                    ));
                } else {
                    list.push(duty(
                        "Send No Relief Operator, and wait three minutes",
                        self.sent_since(0.0, |m| *m == Message::Canned(Canned::NoRelief)),
                    ));
                }
            }
            Phase::PullIn => {
                list.push(duty("Show the garage sign", self.sign == Sign::Garage));
            }
            Phase::PostTrip => {
                if let Some(l) = &self.layover {
                    list.push(duty("Walk through the vehicle", l.swept));
                }
                list.push(duty("Turn in the inspection report", self.report_submitted));
                if let Some(a) = &self.accident {
                    list.push(duty("File the accident report", a.report_filed));
                }
                list.push(duty("Sign out", false));
            }
            Phase::PullOut | Phase::InService { .. } | Phase::Break | Phase::Complete => {}
        }
        let bags = |n: u32| {
            if n == 1 {
                "1 bag".into()
            } else {
                format!("{n} bags")
            }
        };
        let (load, unload) = self.baggage.work();
        if load > 0 {
            list.push(duty(&format!("Load {}", bags(load)), false));
        }
        if unload > 0 {
            list.push(duty(&format!("Return {}", bags(unload)), false));
        }
        if load + unload == 0 && self.baggage.open() {
            list.push(duty("Close and latch the luggage bays", false));
        }
        if self.chains_needed {
            list.push(duty("Put the chains on", false));
        }
        list
    }

    fn is_rail(&self) -> bool {
        self.piece().vehicle.is_rail()
    }

    /// Diesel and hybrid buses only.
    fn idle_rule(&self) -> bool {
        self.piece().vehicle.combustion
    }

    fn start_place(&self) -> String {
        match &self.piece().start {
            Start::PullOut { division, .. } => division.clone(),
            Start::Relief { place, .. } => place.clone(),
        }
    }

    fn in_service(&self) -> bool {
        matches!(self.phase, Phase::InService { .. })
    }

    fn scene(&self) -> Scene {
        Scene {
            time: self.time,
            place: self.last_place.clone(),
            trip: matches!(
                self.phase,
                Phase::InService { .. } | Phase::Layover { .. } | Phase::HandOver
            )
            .then_some(self.trip),
        }
    }

    fn sent_since(&self, from: f64, what: impl Fn(&Message) -> bool) -> bool {
        self.sent.iter().any(|(t, m)| *t >= from && what(m))
    }

    fn called_control(&self) -> bool {
        self.relief.is_some_and(|r| {
            self.sent_since(r.due, |m| {
                matches!(
                    m,
                    Message::RequestToTalk(_) | Message::Canned(Canned::NoRelief)
                )
            })
        })
    }

    fn sign_ok(&self) -> bool {
        let Some(t) = &self.tracker else {
            let next = self.trip_plan(self.trip);
            return matches!(&self.sign, Sign::Trip { route, .. } if *route == next.route);
        };
        match &self.sign {
            Sign::Trip { route, headsign } => {
                *route == t.trip.route && *headsign == t.trip.headsign
            }
            Sign::BusFull => true,
            Sign::DropOffOnly => self.permissions.contains("drop-off-only"),
            _ => false,
        }
    }

    // ---------------------------------------------------------- Step ----

    /// Advances operations by one tick, and returns what happened.
    pub fn step(&mut self, o: &Observation<'_>) -> Vec<Notice> {
        let dt = (o.time - self.time).clamp(0.0, 1.0);
        self.time = o.time;
        self.stop_requested = o.cabin.stop_requested;
        let speed = f64::from(o.vehicle.speed);
        if speed.abs() > 0.1 {
            self.drive_time += dt;
        }
        self.locate(o);
        self.ledger.sample(Sample {
            time: o.time,
            speed: o.vehicle.speed,
            acceleration: o.ride.longitudinal,
            speed_limit: o.around.speed_limit,
            lead_gap: o.around.lead.map(|l| l.gap),
            deviation: self.tracker.as_ref().map(|t| t.deviation(o.time)),
            doors_open: o.vehicle.doors.iter().any(|&d| d > 0.1),
            hazard: o.around.hazard,
        });

        self.follow_scene(o);
        self.track(o);
        self.pull_forward(o);
        self.drive(o);
        self.trouble(o);
        let odometer = self.driving.odometer();
        if let Some(s) = &mut self.spill {
            s.step(o.vehicle.speed, odometer);
        }
        self.bays(o, dt);
        self.await_help(o, dt);
        self.snow(o, dt);
        for e in o.events {
            match e {
                Event::Glance(Glance::RightMirror) => self.baggage.glance(),
                Event::Rider(r) => self.rider(o, r),
                Event::ConnectionMade { route } => {
                    if let Some(h) = &mut self.hold
                        && matches!(&h.reason, HoldReason::Connection { route: r } if r == route)
                        && !h.met
                    {
                        h.met = true;
                        self.note(
                            NoticeKind::Info,
                            "The connection is made.  Leave when ready.",
                        );
                    }
                }
                Event::ConnectionHeld { route } => {
                    self.note(
                        NoticeKind::Info,
                        format!("Route {route} waits for your customers."),
                    );
                    self.commend(
                        "Held a connection",
                        format!("Sounded the horn for customers who change to route {route}."),
                    );
                }
                _ => {}
            }
        }
        self.doors(o);
        self.places(o);
        self.radio(o);
        self.incidents();
        self.unruly_animal(o);
        self.schedule_reports(o);
        self.settle();
        std::mem::take(&mut self.fresh)
    }

    fn note(&mut self, kind: NoticeKind, text: impl Into<String>) {
        let n = Notice {
            time: self.time,
            kind,
            text: text.into(),
        };
        self.log.push(n.clone());
        self.fresh.push(n);
    }

    fn check(&mut self, check: Check) {
        let scene = self.scene();
        self.check_at(check, &scene);
    }

    fn check_at(&mut self, check: Check, scene: &Scene) {
        let events = self.ledger.check(check.trigger, &check.facts, scene, |f| {
            check.adjust.apply(f)
        });
        self.announce(events);
    }

    fn announce(&mut self, events: Vec<LedgerEvent>) {
        for e in events {
            match e {
                LedgerEvent::Warning { rule } => {
                    let text = self.said(&rule);
                    self.note(NoticeKind::Warning { rule }, text);
                }
                LedgerEvent::Filed(i) => {
                    let f = &self.ledger.findings[i];
                    if !f.counts() {
                        continue;
                    }
                    let report = f.summary();
                    let text = match &f.context {
                        Some(c) => format!("{}: {c}.", f.title),
                        None => self.said(&f.rule),
                    };
                    let kind = if f.severity == Severity::Advice {
                        NoticeKind::Coaching(i)
                    } else {
                        NoticeKind::Violation(i)
                    };
                    self.note(kind, text);
                    if let Some(n) = self.log.last_mut() {
                        n.text = report;
                    }
                }
            }
        }
    }

    /// What the player reads about a broken rule, without the readings.
    fn said(&self, rule: &str) -> String {
        self.ledger.book.get(rule).map_or_else(String::new, |r| {
            format!("{}.", r.say.as_ref().unwrap_or(&r.title))
        })
    }

    fn commend(&mut self, title: &str, detail: impl Into<String>) {
        let scene = self.scene();
        self.ledger.commend(&scene, title, detail);
        self.note(NoticeKind::Commendation, title);
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        let text = match phase {
            Phase::Report => "Report for work.".into(),
            Phase::PreTrip => "Signed in.  Inspect the vehicle, and log on.".into(),
            Phase::PullOut => "Pulled out.".into(),
            Phase::TakeOver => "Take the vehicle over at the relief point.".into(),
            Phase::Layover { trip } => {
                let t = self.trip_plan(trip);
                format!("Next trip: {} to {} at {}.", t.route, t.headsign, t.start())
            }
            Phase::InService { trip } => {
                let t = self.trip_plan(trip);
                format!("In service: {} to {}.", t.route, t.headsign)
            }
            Phase::HandOver => "At the relief point.".into(),
            Phase::PullIn => "Out of service.  Pull in.".into(),
            Phase::PostTrip => "Back at the garage.".into(),
            Phase::Break => "Off until the next piece.".into(),
            Phase::Complete => "Signed out.".into(),
        };
        self.note(NoticeKind::Phase(phase), text);
    }

    fn job<'a>(piece: &'a Piece, tracker: Option<&Tracker>, in_service: bool) -> Job<'a> {
        Job {
            vehicle: &piece.vehicle,
            class: tracker.map(|t| t.trip.class),
            in_service,
            at_stop: tracker.is_some_and(|t| t.serving().is_some()),
            mountain: tracker.is_some_and(on_mountain),
        }
    }

    fn locate(&mut self, o: &Observation<'_>) {
        let place = &o.around.place;
        if place.division {
            self.last_place = match (&self.phase, &self.piece().end) {
                (Phase::PullIn | Phase::PostTrip, End::PullIn { division, .. }) => division.clone(),
                _ => self.start_place(),
            };
        } else if let Some(t) = &self.tracker
            && let Some(i) = t.next_stop()
        {
            let s = &t.trip.stops[i];
            let here = t.records[i].arrived.is_some();
            let word = if here { "at" } else { "before" };
            self.last_place = format!("{word} {}", s.name);
        } else if self.phase == Phase::PullIn {
            self.last_place = "on the pull-in".into();
        }
    }

    // ------------------------------------------------------- Driving ----

    fn drive(&mut self, o: &Observation<'_>) {
        let in_service = self.in_service();
        let piece = &self.setup.assignment.pieces[self.piece];
        let job = Self::job(piece, self.tracker.as_ref(), in_service);
        let rail = piece.vehicle.is_rail();
        let mut checks = self.driving.step(o, job);
        let mut triggers;
        if rail {
            // The driving checks describe a bus on a road.
            checks = self.rail.step(o, job);
            triggers = self.rail.continuous(o);
        } else {
            triggers = self.driving.continuous(o, job);
        }
        let on_duty = self.signed_in.map(|t| o.time - t);
        let hours = Facts::new()
            .number("driving_time_since_rest", self.drive_time)
            .number("on_duty_time_since_rest", on_duty)
            .number("spread_time", on_duty)
            .tag("regular_run", true)
            .number(
                "off_duty_before_report",
                self.setup
                    .assignment
                    .rest_before
                    .map(|h| f64::from(h) * 3600.0),
            );
        let scene = self.scene();
        if let Some((_, facts)) = triggers.first_mut() {
            facts.merge(hours);
        }
        for c in checks {
            self.check_at(c, &scene);
        }
        let events = self.ledger.watch(&triggers, &scene);
        if triggers.iter().any(|(t, _)| *t == "mountain_road_slick")
            && events.iter().any(|e| {
                matches!(e, LedgerEvent::Warning { rule, .. }
                    if !rule.starts_with("smooth-") && rule != "interior-lights")
            })
        {
            self.passage.spoil();
        }
        self.announce(events);

        for e in o.events {
            if let Event::Collision(c) = e {
                self.passage.spoil();
                self.accident = Some(Accident {
                    scene: scene.clone(),
                    injury: c.injury,
                    odometer: self.driving.odometer(),
                    secured: false,
                    message: false,
                    motorist: matches!(c.with, Struck::Vehicle | Struck::VehicleAhead),
                    exchanged: false,
                    witnesses: false,
                    cleared: false,
                    left_early: false,
                    report_filed: false,
                });
                let fault = if c.preventable {
                    "Preventable"
                } else {
                    "Not preventable"
                };
                let next = if c.injury {
                    "Someone is hurt.  Secure the vehicle, help, and send message 4."
                } else {
                    "Secure the vehicle, and send message 5."
                };
                let words = format!("Hit {} {}.  {fault}.  {next}", c.what, self.last_place);
                self.note(NoticeKind::Info, words);
            }
        }
        if let Some(a) = &mut self.accident {
            let moved = self.driving.odometer() - a.odometer;
            if o.controls.parking_brake && moved < MOVED_OFF {
                a.secured = true;
            }
            if moved > MOVED_OFF && !a.cleared {
                a.left_early = true;
            }
        }
    }

    fn trouble(&mut self, o: &Observation<'_>) {
        let odometer = self.driving.odometer();
        let progress = self
            .breakdown
            .as_mut()
            .map(|b| b.step(o, odometer, MOVED_OFF));
        match progress {
            Some(Progress::Recovered) => {
                self.note(
                    NoticeKind::Incident(Incident::Repaired),
                    "The air pressure is back.  Go on when ready.",
                );
            }
            Some(Progress::Over) => self.settle_breakdown(),
            Some(Progress::Same) | None => {}
        }
    }

    fn settle_breakdown(&mut self) {
        if let Some(b) = self.breakdown.take().filter(Breakdown::standing) {
            self.check_at(Check::new("bus_disabled", b.facts()), &b.scene);
        }
    }

    /// Brings an incident about at a set time.
    pub fn plan_incident(&mut self, time: f64, kind: Kind) {
        self.generator.plan(time, kind);
    }

    fn settle_spill(&mut self) {
        if let Some(s) = self.spill.take() {
            self.check_at(Check::new("spill_aboard", s.facts()), &s.scene);
        }
    }

    /// Whether the trade bus stands at the terminal.
    fn trade_ready(&self) -> bool {
        self.trade
            && matches!(self.phase, Phase::Layover { .. })
            && self
                .layover
                .as_ref()
                .is_some_and(|l| !l.moved && !l.last_of_piece)
    }

    fn trade_bus(&mut self, number: String) {
        if !self.trade_ready() {
            self.refuse("No trade bus is here.");
            return;
        }
        let swept = self.layover.as_ref().is_some_and(|l| l.swept);
        self.check(Check::new(
            "bus_trade",
            Facts::new()
                .bool("post_trip_done", swept)
                .number("defects_unwritten", self.unreported_defects.len() as f64),
        ));
        self.settle_spill();
        self.trade = false;
        self.open_defects.clear();
        self.unreported_defects.clear();
        self.logged_on = false;
        self.farebox_on = false;
        self.sign = Sign::Blank;
        self.inbox.clear();
        let vehicle = &mut self.setup.assignment.pieces[self.piece].vehicle;
        vehicle.number = number;
        self.announcements_work = vehicle.announcements;
        self.note(
            NoticeKind::Info,
            "The trade bus is yours.  Log on, and set the sign.",
        );
    }

    // ------------------------------------------------ Trip and stops ----

    fn follow_scene(&mut self, o: &Observation<'_>) {
        if let (Some(t), Some(scene)) = (&mut self.tracker, o.around.next_stop)
            && let Some(r) = t.records.get_mut(scene.stop)
            && matches!(r.status, StopStatus::Ahead | StopStatus::Serving)
        {
            r.scene = Some(scene);
        }
    }

    fn track(&mut self, o: &Observation<'_>) {
        if !matches!(
            self.phase,
            Phase::PullOut
                | Phase::TakeOver
                | Phase::Layover { .. }
                | Phase::InService { .. }
                | Phase::HandOver
        ) {
            return;
        }
        let Some(tracker) = &mut self.tracker else {
            return;
        };
        let heading = (o.vehicle.orientation * DVec3::X).xy();
        let events = tracker.step(Motion {
            time: o.time,
            position: o.vehicle.position.xy(),
            heading: heading.normalize_or_zero(),
            speed: f64::from(o.vehicle.speed),
            doors_open: o.vehicle.doors.iter().any(|&d| d > 0.1),
            approaching: o.around.to_first_stop.is_some_and(|d| d > GATE),
        });
        for e in events {
            match e {
                TrackEvent::Arrived(i) => self.arrived(o, i),
                TrackEvent::DoorsOpened(i) => self.doors_opened(o, i),
                TrackEvent::Departed(i) => self.departed(o, i),
                TrackEvent::Passed(i) => self.passed(o, i),
                TrackEvent::LeftRoute => {
                    self.note(
                        NoticeKind::LeftRoute,
                        "Off route.  When lost, stop and call.",
                    );
                }
                TrackEvent::Rejoined => {
                    self.note(NoticeKind::Rejoined, "Back on the route.");
                }
            }
            if self.tracker.is_none() {
                break;
            }
        }
        self.update_hold();
    }

    fn stop_plan(&self, i: usize) -> Option<&StopPlan> {
        self.tracker.as_ref()?.trip.stops.get(i)
    }

    fn is_last_stop(&self, i: usize) -> bool {
        self.tracker
            .as_ref()
            .is_some_and(|t| i + 1 == t.trip.stops.len())
    }

    fn arrived(&mut self, o: &Observation<'_>, i: usize) {
        self.visit = Visit {
            since: o.time,
            ..Visit::default()
        };
        self.announcement(i);
        self.settle_leg(i, o.time);
        let Some(stop) = self.stop_plan(i) else {
            return;
        };
        let (name, sched, timepoint) = (
            stop.name.clone(),
            f64::from(stop.arrival.0),
            stop.timepoint && i > 0,
        );
        self.note(
            NoticeKind::Arrived {
                trip: self.trip,
                stop: i,
            },
            format!("Arrived at {name}."),
        );
        if matches!(self.phase, Phase::PullOut) {
            self.start_layover(self.trip, false);
        }
        if i == 0 && self.logged_on && self.sign == Sign::Interline {
            self.sign = self.trip_sign(self.trip);
        }
        if self.is_rail() {
            if timepoint {
                self.check(Check::new(
                    "timepoint_arrival",
                    Facts::new().number("schedule_deviation", o.time - sched),
                ));
            }
            if i > 0 {
                let facts = rail::berth(o.around.rail.unwrap_or_default());
                self.check(Check::new("station_stop", facts));
            }
        } else {
            self.signal_approach(i);
        }
    }

    /// Follows a bus which served a stop from behind another one.
    fn pull_forward(&mut self, o: &Observation<'_>) {
        let Some(t) = self.tracker.as_ref().filter(|_| self.visit.behind) else {
            return;
        };
        let Some(i) = t.serving() else { return };
        let short = t.trip.stops[i].dist - t.dist();
        if short > AT_SIGN {
            self.visit.bus_ahead = t.records[i].scene.is_some_and(|s| s.bus_ahead);
        } else if !self.visit.second_stop
            && o.vehicle.speed.abs() < 0.3
            && o.vehicle.doors.iter().any(|&d| d > 0.1)
        {
            self.visit.second_stop = true;
            self.visit.route_called = false;
        }
    }

    /// Near-side stops need the right signal about 100 feet ahead.
    fn signal_approach(&mut self, i: usize) {
        let Some(stop) = self.stop_plan(i) else {
            return;
        };
        let near_side = match stop.placement {
            Placement::Unknown => None,
            p => Some(p == Placement::NearSide),
        };
        if i > 0 {
            let run = self.driving.signal_run(Blinker::Right).unwrap_or(0.0);
            self.check(Check::new(
                "stop_approach",
                Facts::new()
                    .number("right_signal_distance", run)
                    .tag("near_side_stop", near_side),
            ));
        }
    }

    fn announcement(&mut self, i: usize) {
        if i == 0 || !self.in_service() || !self.stop_plan(i).is_some_and(|s| s.announce) {
            return;
        }
        let done = self.announcements_work || self.announced.contains(&i);
        let rail = self.is_rail();
        let (trigger, metric) = if rail {
            ("station_approach", "station_announced")
        } else {
            ("announcement_point", "stop_announced")
        };
        self.check(Check::new(trigger, Facts::new().bool(metric, done)));
    }

    fn doors_opened(&mut self, o: &Observation<'_>, i: usize) {
        let rail = self.is_rail();
        let Some(tracker) = &mut self.tracker else {
            return;
        };
        let record = &mut tracker.records[i];
        record.curb_gap = o.around.curb_gap;
        let scene = record.scene.unwrap_or_default();
        let short = record.short_of_sign;
        let gate = tracker.trip.stops[i].gate.is_some() && o.around.place.station;
        // Route AB1 runs the same coaches as the regional routes.
        let regional = matches!(
            tracker.trip.class,
            ServiceClass::Regional | ServiceClass::Airport
        );
        let behind = scene.bus_ahead && short.is_some_and(|s| s > AT_SIGN);
        self.visit.behind = behind;
        self.visit.visually_impaired = scene.visually_impaired_waiting;
        if !rail {
            let gap = o.around.curb_gap.map(f64::from);
            if gate {
                let plan = &tracker.trip.stops[i];
                let civic = plan.name.contains("Civic Center Station");
                let boulder = plan.name.contains("Downtown Boulder Station");
                let first = plan.gate.as_deref() == Some("1");
                let artic =
                    self.piece().vehicle.class == rtd_core::vehicle::VehicleClass::ArticulatedBus;
                let swings = civic && !first && (artic || regional) || boulder && regional;
                // RTD places the rear wheels only at these two stations.
                let rear = o.around.rear_curb_gap.filter(|_| civic || boulder);
                self.check(Check::new(
                    "doors_open_at_gate",
                    Facts::new()
                        .number("front_door_curb_gap", gap)
                        .number("rear_wheel_curb_gap", rear.map(f64::from))
                        .tag("tail_swings", swings),
                ));
            } else {
                // Whoever reaches the curb anyway steps down safely.
                let blocked = scene.obstructed && gap.is_none_or(|g| g > 0.1524);
                self.check(Check::new(
                    "doors_open_at_stop",
                    Facts::new()
                        .number("curb_gap", gap)
                        .number("distance_short_of_sign", short.filter(|_| !behind))
                        .tag("stop_obstructed", blocked)
                        .tag("stop_unobstructed", !blocked),
                ));
            }
        }
        // Serving any stop releases a customer whose stop was missed.
        for f in &mut self.follow_ups {
            if let FollowUpKind::MissedStop { released } = &mut f.kind {
                *released = true;
            }
        }
        let tally = self.tally();
        tally.served += 1;
        if let Some(g) = o.around.curb_gap.filter(|_| !scene.obstructed) {
            tally.curb_gaps.push(g);
        }
        if let Some(at) = self.relief_stop()
            && at == i
            && self.in_service()
            && self.relief.is_none()
        {
            self.reach_relief(o.time);
        } else if self.is_last_stop(i) && self.in_service() {
            self.finish_trip(o);
        }
    }

    fn departed(&mut self, o: &Observation<'_>, i: usize) {
        let Some(tracker) = &self.tracker else { return };
        let r = tracker.records[i];
        let rolled = r.departed.unwrap_or(o.time);
        self.leave_relief(rolled);
        self.leave_bays(
            self.tracker
                .as_ref()
                .is_some_and(|t| t.trip.stops[i].bays_closed),
        );
        if let Some(facts) = self.tickets.leave() {
            self.check(Check::new("tickets_departure", facts));
        }
        if !self.in_service() {
            self.leave_layover(rolled);
        }
        self.stop_departure(o, i, r.scene.unwrap_or_default());
        self.leave_schedule(i, rolled);
        if self.is_rail()
            && let Some(opened) = r.doors_opened
        {
            self.check(Check::new(
                "station_stop",
                Facts::new().number("dwell", rolled - opened),
            ));
        }
        self.driving.left_stop();
        self.permissions.remove("clear");
    }

    fn passed(&mut self, o: &Observation<'_>, i: usize) {
        let Some(tracker) = &self.tracker else { return };
        let arrived = tracker.records[i].arrived.is_some();
        let scene = tracker.records[i].scene.unwrap_or_default();
        let stop = &tracker.trip.stops[i];
        let (pickup, name) = (stop.pickup, stop.name.clone());
        let requested = o.cabin.stop_requested && stop.drop_off;
        if !self.in_service() {
            self.leave_layover(o.time);
        }
        if !arrived {
            self.announcement(i);
        }
        self.settle_leg(i, o.time);
        self.tally().passed += 1;
        self.note(
            NoticeKind::Passed {
                trip: self.trip,
                stop: i,
            },
            format!("Passed {name}."),
        );
        if scene.waiting > 0 && pickup && !scene.closed && !self.is_last_stop(i) {
            // Nobody may pass a customer with a mobility aid or a visual
            // impairment.
            let protected = scene.mobility_aid_waiting || scene.visually_impaired_waiting;
            let full = o.cabin.full;
            let allowed = full
                || self.permissions.contains("drop-off-only")
                || self.permissions.contains("leapfrog");
            self.tally().passed_up += u32::from(scene.waiting);
            let mut check = Check::new(
                "stop_passed_with_customers_waiting",
                Facts::new().bool("pass_up_authorized", allowed && !protected),
            );
            check.adjust.context = Some(format!(
                "{} waiting at {name}",
                customers(scene.waiting.into())
            ));
            self.check(check);
            if full && !self.is_rail() {
                self.follow_up(FollowUpKind::FullBus, REPORT_GRACE);
            }
        }
        if requested && !scene.closed && !self.is_last_stop(i) {
            self.follow_up(FollowUpKind::MissedStop { released: false }, 90.0);
        }
        self.leave_schedule(i, o.time);
        if self.is_last_stop(i) && self.in_service() {
            self.finish_trip(o);
        }
    }

    fn follow_up(&mut self, kind: FollowUpKind, grace: f64) {
        let same = std::mem::discriminant(&kind);
        if self
            .follow_ups
            .iter()
            .any(|f| std::mem::discriminant(&f.kind) == same)
        {
            return;
        }
        self.follow_ups.push(FollowUp {
            from: self.time,
            due: self.time + grace,
            scene: self.scene(),
            kind,
        });
    }

    /// Checks which close when the wheels leave a stop.
    fn stop_departure(&mut self, o: &Observation<'_>, i: usize, scene: StopScene) {
        let v = std::mem::take(&mut self.visit);
        let rail = self.is_rail();
        if !rail {
            let glances = |g| {
                self.driving
                    .glances_known
                    .then(|| self.driving.glances(g) as f64)
            };
            let facts = Facts::new()
                .number("vulnerable_customers_unseated", f64::from(v.unseated))
                .bool(
                    "left_signal_on",
                    o.controls.blinker == Blinker::Left
                        || self.driving.signal_run(Blinker::Left).is_some(),
                )
                .number("right_mirror_checks", glances(Glance::RightMirror))
                .number("left_mirror_checks", glances(Glance::LeftMirror));
            self.check(Check::new("stop_departure", facts));
            // Hazard lights belong to the ramp, and not to a routine stop.
            let mut facts = Facts::new();
            facts = if v.ramp_used {
                facts
                    .bool("hazards_on", v.hazards_with_ramp)
                    .tag("ramp_or_lift_in_use", true)
                    .tag("16th_street", o.around.place.sixteenth_street)
            } else {
                facts
                    .bool("hazards_on", v.hazards_without_ramp)
                    .tag("routine_stop", true)
            };
            self.check(Check::new("doors_open_at_stop", facts));
        } else {
            self.check(Check::new(
                "stop_departure",
                Facts::new().number("vulnerable_customers_unseated", f64::from(v.unseated)),
            ));
        }
        if v.behind {
            let facts = Facts::new()
                .bool("bus_ahead_still_serving", v.bus_ahead && !v.second_stop)
                .bool("second_stop_made", v.second_stop)
                .tag("visually_impaired_waiting", scene.visually_impaired_waiting);
            self.check(Check::new("shared_stop_departure", facts));
            if v.second_stop && v.visually_impaired && !scene.visually_impaired_waiting {
                self.commend(
                    "Stopped a second time",
                    "The customer who could not see the bus boarded at the sign.",
                );
            }
        }
        if v.visually_impaired || scene.visually_impaired_waiting {
            // The exterior announcement gives the route when the doors open.
            self.check(Check::new(
                "visually_impaired_customer_waiting",
                Facts::new().bool(
                    "route_and_destination_announced_outside",
                    v.route_called || self.announcements_work,
                ),
            ));
        }
        let aid = !v.aids_boarded.is_empty();
        if aid {
            let facts = Facts::new()
                .bool(
                    "securement_area_cleared",
                    v.area_cleared || !v.area_occupied,
                )
                .bool("mobility_aid_boarded_first", !v.others_boarded);
            self.check(Check::new("mobility_aid_waiting", facts));
            let offered = v.aids_boarded.iter().all(|r| v.offered.contains(r));
            self.check(Check::new(
                "mobility_aid_boarded",
                Facts::new().bool("securement_offered", offered),
            ));
            if offered && v.ramp_used && v.hazards_with_ramp && !v.others_boarded {
                self.commend(
                    "Ramp boarding by the book",
                    "Boarded the customer first, used the four-ways, and offered securement.",
                );
            }
        }
        if v.aid_refused || scene.mobility_aid_waiting && !aid {
            let facts = Facts::new()
                .bool(
                    "message_12_sent",
                    self.sent_since(v.since, |m| *m == Message::Canned(Canned::AdaPassUp)),
                )
                .bool("dispatcher_cleared_departure", v.released_by_dispatch)
                .bool("pass_up_form_given", v.forms > 0);
            self.check(Check::new("mobility_aid_not_boarded", facts));
        }
        if self.stop_plan(i).is_some_and(|s| !s.connections.is_empty()) {
            self.check(Check::new(
                "transfer_point_departure",
                Facts::new().bool(
                    "connecting_vehicle_in_sight_unserved",
                    o.around.connection_in_sight,
                ),
            ));
        }
    }

    fn left_at_stop(&mut self, left: u16, room: Room) {
        self.tally().passed_up += u32::from(left);
        let why = match room {
            Room::Full if self.is_rail() => return,
            Room::Full => return self.follow_up(FollowUpKind::FullBus, REPORT_GRACE),
            Room::BehindStandees => "with free places behind the standees",
            Room::Free => "with room on board",
        };
        let mut check = Check::new(
            "stop_passed_with_customers_waiting",
            Facts::new().bool("pass_up_authorized", false),
        );
        check.adjust.context = Some(format!("Left {} {why}", customers(left.into())));
        self.check(check);
    }

    /// Schedule checks for leaving or passing a stop.
    fn leave_schedule(&mut self, i: usize, at: f64) {
        let Some(tracker) = &self.tracker else { return };
        let stop = tracker.trip.stops[i].clone();
        let arrived = tracker.records[i].arrived;
        let stop_status = tracker.records[i].status;
        let deviation = at - f64::from(stop.departure.0);
        self.finish_hold(i, at);
        self.leg = (deviation, 0.0, 0.0);
        if deviation <= 60.0 {
            self.delays = Delays::default();
        }
        if i == 0 {
            self.expect_snow();
        }
        if stop_status != StopStatus::Passed {
            self.note(
                NoticeKind::Departed {
                    trip: self.trip,
                    stop: i,
                    deviation,
                },
                format!("Left {}, {}.", stop.name, describe_deviation(deviation)),
            );
        }
        if i == 0 {
            let ok = self.sign_ok();
            self.check(Check::new(
                "trip_departure",
                Facts::new().bool("sign_matches_trip", ok),
            ));
        }
        if self.is_last_stop(i) {
            return;
        }
        let rail = self.is_rail();
        if rail {
            self.check(Check::new(
                "station_departure",
                Facts::new().number("schedule_deviation", deviation),
            ));
        }
        if !stop.timepoint && i > 0 {
            return;
        }
        let on_time = self.ledger.book.on_time;
        let tally = self.tally();
        if deviation < -on_time.early_tolerance_s {
            tally.early += 1;
        } else if deviation > on_time.late_tolerance_s {
            tally.late += 1;
        } else {
            tally.on_time += 1;
        }
        tally.worst_deviation = if deviation.abs() > tally.worst_deviation.abs() {
            deviation
        } else {
            tally.worst_deviation
        };
        let mut check = Check::new(
            "timepoint_departure",
            Facts::new()
                .number("schedule_deviation", deviation)
                .number("wait_past_schedule", deviation)
                .tag("free_running", stop.free_running == FreeRunning::Yes),
        );
        if deviation < 0.0 && stop.free_running == FreeRunning::Unknown {
            check.adjust.severity = Some((Severity::Advice, false));
            check.adjust.note = Some(
                "Most local routes run free from the last timepoint before downtown.  RTD's list \
                 is not public, so the game gives no points here."
                    .into(),
            );
        }
        let limit = on_time.late_tolerance_s;
        if deviation > limit && deviation - self.delays.total() <= limit {
            check.adjust.excuse = Some(format!(
                "Causes beyond the operator: {}.",
                self.delays.describe()
            ));
            self.tally().late_with_cause += 1;
        } else if deviation > 0.0 && self.active_detour {
            check.adjust.excuse = Some("A detour delayed the trip.".into());
        }
        self.check(check);
        if let Some(a) = arrived
            && i > 0
            && f64::from(stop.departure.0) - a >= 45.0
            && (-10.0..=60.0).contains(&deviation)
        {
            let early = f64::from(stop.departure.0) - a;
            self.commend(
                "Held at a timepoint",
                format!(
                    "Reached {} {} early, and waited for the scheduled time.",
                    stop.name,
                    duration(early)
                ),
            );
        }
    }

    pub(crate) fn tally(&mut self) -> &mut TripTally {
        self.tallies.entry(self.trip).or_default()
    }

    // --------------------------------------------------------- Holds ----

    fn hold_until(&self, h: &HoldState, now: f64) -> f64 {
        let Some(t) = &self.tracker else { return now };
        let base = f64::from(t.trip.stops[h.stop].departure.0);
        let arrived = t.records[h.stop].arrived.unwrap_or(base);
        base.max(arrived) + h.seconds
    }

    fn update_hold(&mut self) {
        let Some(h) = &self.hold else { return };
        if h.until.is_none()
            && let Some(t) = &self.tracker
            && t.records[h.stop].arrived.is_some()
        {
            let until = self.hold_until(h, self.time);
            if let Some(h) = &mut self.hold {
                h.until = Some(until);
            }
        }
    }

    /// Judges a hold when the vehicle leaves the stop.
    fn finish_hold(&mut self, stop: usize, at: f64) {
        let Some(h) = self.hold.take_if(|h| h.stop == stop) else {
            return;
        };
        let until = h.until.unwrap_or(at + h.seconds);
        let held = (h.seconds - (until - at)).max(0.0);
        let complete = at >= until - 5.0;
        if let HoldReason::Connection { route } = &h.reason {
            self.check(Check::new(
                "hold_requested",
                Facts::new()
                    .number("hold_time", held)
                    .tag("connection_made", h.met)
                    .tag("connection_not_made", !h.met),
            ));
            if h.met {
                self.commend(
                    "Made a connection",
                    format!("Waited for customers from route {route}."),
                );
            }
        } else {
            self.check(Check::new(
                "hold_departure",
                Facts::new().bool("hold_completed", complete),
            ));
        }
        self.delays.holds += held;
    }

    // --------------------------------------------- Phases and duties ----

    fn equip(&mut self) {
        self.signed_in = Some(self.time);
        self.logged_on = true;
        self.farebox_on = true;
        self.walked_around = true;
        self.orders_read = true;
        self.took_over = true;
        self.checked_yard = true;
    }

    fn trip_sign(&self, trip: usize) -> Sign {
        let t = self.trip_plan(trip);
        Sign::Trip {
            route: t.route.clone(),
            headsign: t.headsign.clone(),
        }
    }

    /// Puts the operator at a stop, ready to leave.
    fn board(&mut self, trip: usize, stop: usize) {
        self.trip = trip;
        self.piece = self.trips[trip].0;
        self.sign = self.trip_sign(trip);
        self.emergency = None;
        self.patients.clear();
        self.tracker = Some(Tracker::join(self.trip_plan(trip).clone(), stop));
        self.announced.clear();
        if stop == 0 {
            self.enter(Phase::Layover { trip });
        } else {
            self.enter(Phase::InService { trip });
        }
    }

    fn start_layover(&mut self, trip: usize, after_trip: bool) {
        self.trip = trip;
        if after_trip || self.tracker.is_none() {
            self.tracker = Some(Tracker::new(self.trip_plan(trip).clone()));
            self.announced.clear();
        }
        self.layover = Some(self.new_layover(false));
        self.enter(Phase::Layover { trip });
    }

    fn new_layover(&self, last_of_piece: bool) -> Layover {
        Layover {
            since: self.time,
            moved: false,
            engine_off: None,
            engine_on_since: None,
            longest_idle: 0.0,
            odometer: self.driving.odometer(),
            swept: false,
            last_of_piece,
            restricted: true,
            hot: false,
        }
    }

    fn leave_layover(&mut self, at: f64) {
        if matches!(self.phase, Phase::TakeOver) {
            self.leave_yard_or_relief(true);
        }
        self.close_layover(at);
        self.enter(Phase::InService { trip: self.trip });
    }

    fn close_layover(&mut self, at: f64) {
        let Some(l) = self.layover.take() else { return };
        self.leave_bays(false);
        if self.baggage.unchecked() {
            self.check(Check::new(
                "bay_sweep",
                Facts::new().bool("bays_empty", false),
            ));
            self.baggage.check();
        }
        if l.last_of_piece {
            self.check(Check::new(
                "last_terminal",
                Facts::new().bool("interior_sweep_complete", l.swept),
            ));
        }
        if !self.idle_rule() {
            return;
        }
        let stay = at - l.since;
        let idle = l
            .longest_idle
            .max(l.engine_on_since.map_or(0.0, |t| at - t.max(l.since)));
        let mut facts = Facts::new()
            .number("continuous_idle_time", idle.max(0.0))
            .tag("idling_restricted", l.restricted)
            .tag("hot", l.hot);
        // A bus which leaves again within the idle limit may keep running.
        if stay > 180.0 {
            facts = facts.number(
                "time_to_engine_off",
                l.engine_off.map_or(stay, |t| (t - l.since).max(0.0)),
            );
        } else {
            facts = facts.number("time_to_engine_off", if l.hot { COOLDOWN } else { 0.0 });
        }
        self.check(Check::new("layover_arrival", facts));
    }

    /// Checks which close on leaving the yard, or a relief point.
    fn leave_yard_or_relief(&mut self, relief: bool) {
        if self.checked_yard {
            return;
        }
        self.checked_yard = true;
        let rail = self.is_rail();
        if !relief {
            let due = f64::from(self.piece().starts_at().0);
            // The way through a large garage takes minutes.
            let left = self.held.unwrap_or(self.time);
            let mut facts = Facts::new().number("schedule_deviation", left - due);
            if rail {
                self.check(Check::new(
                    "yard_departure",
                    Facts::new()
                        .bool("ground_inspection_complete", self.walked_around)
                        .bool("defects_recorded", self.unreported_defects.is_empty()),
                ));
            } else {
                let known = self
                    .inspection
                    .unsafe_to_pull_out()
                    .iter()
                    .filter(|i| self.inspection.is_checked(&i.id))
                    .count();
                facts = facts
                    .number(
                        "pretrip_required_items_checked",
                        self.inspection.required_ratio(),
                    )
                    .bool("ramp_cycled", self.inspection.is_checked("ramp-cycle"))
                    .number("known_safety_defects", known as f64);
            }
            self.check(Check::new("pull_out", facts));
        }
        if rail {
            self.check(Check::new(
                "train_takeover",
                Facts::new()
                    .bool("train_orders_read", self.orders_read)
                    .bool("special_instructions_read", self.orders_read),
            ));
        } else {
            self.check(Check::new(
                "vehicle_takeover",
                Facts::new()
                    .bool("radio_logged_on", self.logged_on)
                    .bool("farebox_programmed", self.farebox_on)
                    .bool("walkaround_complete", self.walked_around)
                    .tag("relief", relief),
            ));
        }
    }

    fn relief_stop(&self) -> Option<usize> {
        let last = self.trips[self.trip].1 + 1 == self.piece().trips.len();
        match self.piece().end {
            End::Relief { stop, .. } if last => Some(stop),
            _ => None,
        }
    }

    fn reach_relief(&mut self, time: f64) {
        let End::Relief { at, .. } = self.piece().end else {
            return;
        };
        let absent = self.generator.chance(self.setup.rates.no_relief);
        let due = f64::from(at.0);
        self.relief = Some(ReliefState {
            due,
            arrived: time,
            present: !absent,
            expected: None,
        });
        self.enter(Phase::HandOver);
        if absent {
            self.note(
                NoticeKind::Incident(Incident::NoRelief),
                "Nobody is at the relief point.",
            );
        }
    }

    /// The vehicle left a relief point with the same operator.
    fn leave_relief(&mut self, at: f64) {
        if self.phase != Phase::HandOver {
            return;
        }
        let Some(r) = &mut self.relief else { return };
        let from = r.due.max(r.arrived);
        let absent = !r.present;
        // Someone meets the vehicle at the end of the trip.
        r.present = true;
        r.expected = None;
        self.enter(Phase::InService { trip: self.trip });
        if !absent {
            return;
        }
        if self.is_rail() {
            let called = self
                .sent
                .iter()
                .find(|(t, _)| *t >= from)
                .map_or(at - from, |(t, _)| t - from);
            self.check(Check::new(
                "relief_operator_absent",
                Facts::new().number("time_to_call_control", called),
            ));
        } else {
            let sent = self.sent_since(from - 60.0, |m| *m == Message::Canned(Canned::NoRelief));
            self.check(Check::new(
                "relief_operator_absent",
                Facts::new()
                    .bool("message_22_sent", sent)
                    .number("wait_time", at - from),
            ));
        }
    }

    fn finish_trip(&mut self, o: &Observation<'_>) {
        let Some(t) = &self.tracker else { return };
        let end = f64::from(t.trip.end().0);
        let miles = (t.dist() - t.trip.stops[0].dist) / 1609.34;
        let route = t.trip.route.clone();
        let delays = self.delays;
        self.praise_passage();
        self.road_updates.clear();
        let tally = self.tally();
        tally.finished = true;
        tally.arrival_deviation = o.time - end;
        tally.delays = delays;
        tally.miles = miles;
        self.praise_trip();
        self.permissions.clear();
        self.hold = None;
        self.active_detour = false;
        if let Some(r) = &self.relief
            && r.present
        {
            self.enter(Phase::HandOver);
            return;
        }
        let next = self.trip + 1;
        if next < self.trips.len() && self.trips[next].0 == self.piece {
            self.start_layover(next, true);
            let plan = self.trip_plan(next);
            if plan.route != route {
                let text = format!(
                    "Interline: the block continues as route {} to {}.",
                    plan.route, plan.headsign
                );
                self.note(NoticeKind::Info, text);
            }
            // The terminal changes the sign with the trip.
            if self.logged_on && self.sign != Sign::Blank {
                let moves = self
                    .trip_plan(next)
                    .stops
                    .first()
                    .zip(self.trip_plan(next - 1).stops.last())
                    .is_some_and(|(a, b)| a.id != b.id && plan_changes(self, next));
                self.sign = if moves {
                    Sign::Interline
                } else {
                    self.trip_sign(next)
                };
            }
        } else {
            self.layover = Some(self.new_layover(true));
            self.tracker = None;
            self.enter(Phase::PullIn);
        }
    }

    /// Phase changes which follow from where the vehicle is.
    fn places(&mut self, o: &Observation<'_>) {
        let place: Place = o.around.place;
        match self.phase {
            Phase::PreTrip if self.was_in_division && !place.division => {
                self.leave_yard_or_relief(false);
                self.tracker = Some(Tracker::new(self.trip_plan(self.trip).clone()));
                self.enter(Phase::PullOut);
            }
            Phase::PreTrip if o.controls.parking_brake => self.held = Some(self.time),
            Phase::PullIn if place.division => {
                self.settle_sweep_if_moved(0.0);
                self.enter(Phase::PostTrip);
            }
            Phase::PullIn => self.settle_sweep_if_moved(MOVED_OFF),
            Phase::PostTrip if o.controls.parking_brake && self.parked_gap.is_none() => {
                if let Some(l) = o.around.lead {
                    self.parked_gap = Some(f64::from(l.gap));
                    self.check(Check::new(
                        "yard_parked",
                        Facts::new().number("gap_to_coach_ahead", f64::from(l.gap)),
                    ));
                }
            }
            _ => {}
        }
        self.idle(o);
        self.was_in_division = place.division;
        if let Some(r) = &mut self.relief
            && let Some(at) = r.expected
            && self.time >= at
        {
            r.expected = None;
            r.present = true;
            self.note(NoticeKind::Info, "The relief operator is here.");
        }
    }

    fn settle_sweep_if_moved(&mut self, limit: f64) {
        let due = self
            .layover
            .as_ref()
            .is_some_and(|l| l.last_of_piece && self.driving.odometer() - l.odometer >= limit);
        if due {
            let at = self.time;
            self.close_layover(at);
        }
    }

    fn idle(&mut self, o: &Observation<'_>) {
        let running = o.vehicle.engine_rpm > 50.0;
        let Some(l) = &mut self.layover else { return };
        if o.vehicle.speed.abs() > 0.5 {
            // For example, on the way to the next trip's first stop.
            l.engine_on_since = None;
            l.moved = true;
            return;
        }
        if std::mem::take(&mut l.moved) {
            l.since = o.time;
            l.engine_off = None;
        }
        // The limits lift below 10 °F, and after 24 hours below 20 °F.
        l.restricted = o.around.air_temperature.is_none_or(|c| c >= -12.2) && !o.around.cold_spell;
        l.hot |= o.around.air_temperature.is_some_and(|c| c >= HOT);
        if running {
            let since = *l.engine_on_since.get_or_insert(o.time);
            l.longest_idle = l.longest_idle.max(o.time - since.max(l.since));
        } else {
            l.engine_on_since = None;
            l.engine_off.get_or_insert(o.time);
        }
    }

    fn doors(&mut self, o: &Observation<'_>) {
        let open = o.vehicle.doors.iter().any(|&d| d > 0.1);
        if self.doors_were_open && !open {
            self.driving.doors_closed();
            self.visit.doors_closed_at = Some(o.time);
        }
        let ramp = o.vehicle.ramp > 0.5;
        let hazards = o.controls.blinker == Blinker::Hazard;
        if ramp && !self.ramp_was_out {
            self.check(Check::new(
                "ramp_deployed",
                Facts::new()
                    .bool("bus_kneeled", o.vehicle.kneel > 0.5)
                    .bool("parking_brake_set", o.controls.parking_brake)
                    .tag("street_level_boarding", !o.around.place.station),
            ));
            self.visit.ramp_used = true;
        }
        if ramp {
            self.visit.hazards_with_ramp |= hazards;
        } else if open && !self.visit.ramp_used {
            self.visit.hazards_without_ramp = hazards;
        }
        self.visit.unseated = o.cabin.vulnerable_unseated;
        // Doors open away from a stop let a customer off.
        if open
            && !self.doors_were_open
            && self.tracker.as_ref().is_some_and(|t| t.serving().is_none())
        {
            self.release();
        }
        self.ramp_was_out = ramp;
        self.doors_were_open = open;
    }

    fn release(&mut self) {
        for f in &mut self.follow_ups {
            match &mut f.kind {
                FollowUpKind::MissedStop { released }
                | FollowUpKind::NightStop { released, .. } => *released = true,
                _ => {}
            }
        }
    }

    // ----------------------------------------------------- Customers ----

    fn rider(&mut self, o: &Observation<'_>, e: &RiderEvent) {
        use RiderEventKind as K;
        let time = o.time;
        let entrance = o.vehicle.doors.first().is_some_and(|&d| d > 0.1);
        match self.baggage.rider(e.rider, &e.kind, entrance) {
            Some(Moved::Loaded) => self.bag_tally().bags_loaded += 1,
            Some(Moved::Returned) => self.bag_tally().bags_returned += 1,
            None => {}
        }
        match &e.kind {
            K::Boarded => {
                self.tally().boarded += 1;
                if self.visit.aids_boarded.is_empty()
                    && self.current_scene().is_some_and(|s| s.mobility_aid_waiting)
                {
                    self.visit.others_boarded = true;
                }
            }
            K::Alighted => {
                self.unruly = self.unruly.take().filter(|u| u.owner != e.rider);
            }
            K::StopRequest => {}
            &K::StrollerBoarded { folded, needed } => self.check(Check::new(
                "stroller_boarded",
                Facts::new()
                    .bool("stroller_folded", folded)
                    .tag("disability_reason", needed),
            )),
            K::StrollerRefused => self.check(Check::new(
                "open_stroller_requested",
                Facts::new().bool("stroller_allowed_open", false),
            )),
            K::AnimalUnruly => {
                self.note(NoticeKind::Customer, "An animal is out of control.");
                self.unruly.get_or_insert(Unruly {
                    owner: e.rider,
                    since: time,
                    asked: false,
                    message: false,
                    opened: false,
                    cleared: false,
                });
            }
            &K::LeftAtStop { customers, room } => self.left_at_stop(customers, room),
            K::Fare(f) => {
                let class = match self.tracker.as_ref().map(|t| t.trip.class) {
                    // Rides which stay off the airport cost the usual fare.
                    None | Some(ServiceClass::Airport) => ServiceClass::Local,
                    Some(class) => class,
                };
                self.farebox.apply(time, class, e.rider, f);
            }
            K::AirportFare(f) => {
                self.farebox.apply(time, ServiceClass::Airport, e.rider, f);
            }
            &K::Ticket(t) => {
                let tally = self.tallies.entry(self.trip).or_default();
                self.tickets.record(e.rider, t, &mut tally.tickets);
            }
            K::MobilityAidBoarded => {
                self.tally().boarded += 1;
                self.visit.aids_boarded.push(e.rider);
            }
            &K::HighBlock { helped } => self.check(Check::new(
                "rider_approaching_high_block",
                Facts::new().bool("boarding_assistance_given", helped),
            )),
            K::MobilityAidNotBoarded => self.visit.aid_refused = true,
            K::SecurementAreaOccupied => self.visit.area_occupied = true,
            K::Running => {}
            K::RunnerDone {
                boarded,
                unsafe_to_wait,
            } => {
                self.check(Check::new(
                    "customer_running_for_bus",
                    Facts::new().bool("customer_boarded_or_unsafe", *boarded || *unsafe_to_wait),
                ));
                if *boarded {
                    self.commend(
                        "Waited for a running customer",
                        "The customer made the bus.",
                    );
                }
            }
            K::NightStopRequest { alone } => {
                let hour = time.rem_euclid(86_400.0) / 3600.0;
                let local = self.tracker.as_ref().is_some_and(|t| {
                    t.trip.class == ServiceClass::Local && !o.around.place.freeway
                });
                let core = self
                    .tracker
                    .as_ref()
                    .and_then(|t| t.next_stop().map(|i| t.trip.stops[i].night_stop_core))
                    .unwrap_or(false);
                self.follow_up(
                    FollowUpKind::NightStop {
                        alone: *alone,
                        hours: local && !(5.0..19.0).contains(&hour),
                        core,
                        released: false,
                    },
                    90.0,
                );
                self.note(
                    NoticeKind::Customer,
                    "A customer asks to get off between stops.",
                );
            }
            K::MissedStop => {
                self.follow_up(FollowUpKind::MissedStop { released: false }, 90.0);
            }
            K::Fell { needs_ambulance } => {
                self.tally().falls += 1;
                self.note(NoticeKind::Customer, "A customer fell.");
                if *needs_ambulance {
                    self.patients.insert(e.rider);
                    self.emergency.get_or_insert(false);
                    self.follow_up(FollowUpKind::Emergency, HELP_GRACE);
                }
            }
            K::AmbulanceHere => {
                self.note(
                    NoticeKind::Info,
                    "The ambulance is here.  Open the doors for the paramedics.",
                );
            }
            K::LeftForCare => {
                self.note(NoticeKind::Info, "The customer left with the paramedics.");
                self.patients.remove(&e.rider);
                if self.patients.is_empty() && self.emergency == Some(true) {
                    self.scene_secure(30.0);
                }
            }
            K::MedicalEmergency => {
                self.patients.insert(e.rider);
                self.note(
                    NoticeKind::Customer,
                    "Medical emergency aboard.  Stop, and send a priority request.",
                );
                self.emergency.get_or_insert(false);
                self.follow_up(FollowUpKind::Emergency, HELP_GRACE);
            }
            K::Disturbance { violent } => {
                self.note(NoticeKind::Customer, "A customer is causing a disturbance.");
                if *violent {
                    self.emergency.get_or_insert(false);
                    self.follow_up(FollowUpKind::Emergency, HELP_GRACE);
                }
            }
            K::LeftArticle => self.articles += 1,
            K::BagLeftOutside => {
                self.note(NoticeKind::Customer, "A bag stayed on the sidewalk.");
                self.check(Check::new(
                    "bag_left_outside",
                    Facts::new().bool("bag_aboard", false),
                ));
            }
            K::TipOffered {
                cents,
                extra_effort,
            } => {
                self.tips.insert(e.rider, (*cents, *extra_effort));
                self.note(
                    NoticeKind::Customer,
                    format!("A customer offers {} for the help.", dollars(*cents)),
                );
            }
            K::BagRefused => self.check(Check::new(
                "bag_refused",
                Facts::new().bool("operator_loaded_bags", false),
            )),
            K::BikeHandled => self.check(Check::new(
                "bike_rack_use",
                Facts::new().bool(
                    "secured",
                    o.controls.parking_brake && o.controls.gear == rtd_core::vehicle::Gear::Neutral,
                ),
            )),
            K::BagStowRequested { .. }
            | K::BagSetDown
            | K::BagStowed { .. }
            | K::BagRetrievalRequested { .. }
            | K::BagSetOut { .. }
            | K::BagRetrieved
            | K::BagForgotten => {}
            K::Comment { text, favorable } => {
                self.comments.push((time, text.clone(), *favorable));
            }
        }
    }

    fn current_scene(&self) -> Option<StopScene> {
        let t = self.tracker.as_ref()?;
        t.records[t.serving()?].scene
    }

    // --------------------------------------------------------- Radio ----

    fn radio(&mut self, o: &Observation<'_>) {
        let recovery = self.recovery();
        let standing = crate::dispatch::Standing {
            vehicle: &self.setup.assignment.pieces[self.piece].vehicle.number,
            place: &self.last_place,
            deviation: self.tracker.as_ref().map(|t| t.deviation(o.time)),
            recovery,
            follower_headway: o.around.follower_headway.map(f64::from),
        };
        if let Some(s) = &mut self.pending_sent {
            // The control center's computer confirms receipt within seconds.
            s.received |= self.sent.last().is_some_and(|(t, _)| o.time - t > 2.0);
        }
        for r in self.center.step(o.time, standing) {
            self.receive(r);
        }
        // The dispatcher sees early buses on the map.
        if let Some(t) = &self.tracker
            && self.in_service()
            && t.deviation(o.time) < -120.0
            && t.serving().is_none()
            && o.time - self.warned_hot > 600.0
            && t.next_stop()
                .is_some_and(|i| t.trip.stops[i].free_running == FreeRunning::No)
        {
            self.warned_hot = o.time;
            self.receive(Reply {
                time: o.time,
                channel: Channel::Text,
                text: "Running hot.  Hold at the next timepoint.".into(),
                instruction: None,
            });
        }
    }

    /// Scheduled seconds between this trip's end and the next trip.
    fn recovery(&self) -> f64 {
        let next = self.trip + 1;
        if next < self.trips.len() && self.trips[next].0 == self.piece {
            f64::from(self.trip_plan(next).start() - self.trip_plan(self.trip).end())
        } else {
            f64::INFINITY
        }
    }

    fn receive(&mut self, r: Reply) {
        use Instruction as I;
        if r.channel == Channel::Voice {
            self.pending_sent = None;
        }
        match &r.instruction {
            Some(I::Hold {
                stop,
                reason,
                seconds,
            }) => {
                let stop = stop.or_else(|| {
                    self.tracker.as_ref().and_then(|t| {
                        let next = t.next_stop()?;
                        (next..t.trip.stops.len() - 1).find(|&i| {
                            t.trip.stops[i].timepoint || i == next && t.records[i].arrived.is_some()
                        })
                    })
                });
                if let Some(stop) = stop {
                    self.hold = Some(HoldState {
                        stop,
                        seconds: *seconds,
                        reason: reason.clone(),
                        until: None,
                        met: false,
                    });
                }
            }
            Some(I::Detour { closed_stops }) => {
                if let Some(t) = &mut self.tracker {
                    t.close_stops(closed_stops);
                }
                self.active_detour = true;
            }
            Some(I::DropOffOnly) => {
                self.permissions.insert("drop-off-only");
            }
            Some(I::Leapfrog) => {
                self.permissions.insert("leapfrog");
            }
            Some(I::ShortTurn) => {
                self.permissions.insert("short-turn");
            }
            Some(I::VehicleTrade) if !self.is_rail() => self.trade = true,
            Some(I::ClearToDepart) => {
                if self
                    .spill
                    .as_ref()
                    .and_then(|s| s.done)
                    .is_some_and(|t| t <= self.time)
                {
                    self.settle_spill();
                }
                self.visit.released_by_dispatch = true;
                self.emergency = None;
                if let Some(a) = &mut self.accident {
                    a.cleared = true;
                }
                if let Some(u) = &mut self.unruly {
                    u.cleared = u.message;
                }
                if let Some(b) = self.breakdown.as_mut().filter(|b| b.called && !b.repaired) {
                    b.repaired = true;
                    self.note(
                        NoticeKind::Incident(Incident::Repaired),
                        "The repair is done.",
                    );
                }
            }
            _ => {}
        }
        let text = r.text.clone();
        self.note(NoticeKind::Received(r.instruction.clone()), text);
        self.inbox.push(r);
    }

    fn send(&mut self, m: Message) {
        let spill = self.spill.as_ref().and_then(Spill::topic);
        let m = match m {
            Message::RequestToTalk(None) => Message::RequestToTalk(spill),
            m => m,
        };
        let (kind, text) = match &m {
            Message::Canned(c) => {
                let (code, label) = c.entry();
                let text = match code {
                    Some(n) => format!("Sent message {n}, {label}."),
                    None => format!("Sent {label}."),
                };
                (SentKind::Canned(*c), text)
            }
            Message::RequestToTalk(_) => (SentKind::RequestToTalk, "Asked to talk.".into()),
            Message::PriorityRequest(_) => (
                SentKind::PriorityRequest,
                "Sent a priority request to talk.".into(),
            ),
        };
        self.pending_sent = Some(Sent {
            kind,
            received: false,
        });
        match &m {
            Message::Canned(Canned::FareUnpaid) => self.farebox.record_unpaid(),
            Message::Canned(Canned::AccidentInjury | Canned::AccidentNoInjury) => {
                if let Some(a) = &mut self.accident {
                    a.message = true;
                    let wait = 900.0 + 60.0 * self.generator.pick(15) as f64;
                    self.center.push(Reply {
                        time: self.time + wait,
                        channel: Channel::Voice,
                        text: "The supervisor is done with your scene.  You are clear to go."
                            .into(),
                        instruction: Some(Instruction::ClearToDepart),
                    });
                }
            }
            Message::Canned(Canned::MechanicalOutOfService) => {
                if let Some(b) = self.breakdown.as_mut().filter(|b| !b.called) {
                    b.called = true;
                    let wait = 900.0 + 60.0 * self.generator.pick(20) as f64;
                    self.center.push(Reply {
                        time: self.time + wait,
                        channel: Channel::Voice,
                        text: "The mechanic is done with your bus.  You are clear to go.".into(),
                        instruction: Some(Instruction::ClearToDepart),
                    });
                }
            }
            Message::Canned(Canned::AggressivePet) => {
                if let Some(u) = &mut self.unruly {
                    u.message = true;
                    self.emergency = Some(true);
                    let wait = 300.0 + 60.0 * self.generator.pick(6) as f64;
                    self.center.push(Reply {
                        time: self.time + wait,
                        channel: Channel::Voice,
                        text: "The officers are done.  You are clear to go.".into(),
                        instruction: Some(Instruction::ClearToDepart),
                    });
                }
            }
            Message::Canned(Canned::NoRelief) => {
                let at_end = self
                    .tracker
                    .as_ref()
                    .is_some_and(|t| t.next_stop().is_none_or(|i| i + 1 == t.trip.stops.len()));
                if let Some(r) = &mut self.relief
                    && !r.present
                    && at_end
                {
                    r.expected = Some(self.time + 600.0);
                }
            }
            Message::RequestToTalk(Some(Topic::Blood | Topic::Spill)) => {
                if let Some(s) = self.spill.as_mut()
                    && s.call()
                    && s.blood
                {
                    let done = self.time + 900.0 + 60.0 * self.generator.pick(15) as f64;
                    s.done = Some(done);
                    self.center.push(Reply {
                        time: done,
                        channel: Channel::Voice,
                        text: "The supervisor cleaned the bus.  You are clear to go.".into(),
                        instruction: Some(Instruction::ClearToDepart),
                    });
                }
            }
            Message::PriorityRequest(topic @ (Topic::Medical | Topic::Security)) => {
                self.emergency = self.emergency.map(|_| true);
                // Paramedics decide when a scene with a patient ends.
                if *topic == Topic::Security || self.patients.is_empty() {
                    let wait = 480.0 + 60.0 * self.generator.pick(8) as f64;
                    self.scene_secure(wait);
                }
            }
            _ => {}
        }
        self.rail.called(self.time);
        self.sent.push((self.time, m.clone()));
        self.note(NoticeKind::Sent, text);
        self.center.receive(self.time, m);
    }

    // ----------------------------------------------------- Incidents ----

    fn incidents(&mut self) {
        let ready = self.in_service()
            && self.hold.is_none()
            && !self.active_detour
            && !self.at_accident()
            && self.breakdown.is_none()
            && self.spill.is_none()
            && self.tracker.as_ref().is_some_and(|t| t.begun());
        if !ready {
            return;
        }
        let Some(kind) = self.generator.poll(self.time) else {
            return;
        };
        let Some(t) = &self.tracker else { return };
        let next = t.next_stop().unwrap_or(0);
        let last = t.trip.stops.len() - 1;
        let bus = self.piece().vehicle.number.clone();
        match kind {
            Kind::Detour => {
                if self.is_rail() || next + 5 >= last {
                    return;
                }
                let start = next + 2 + self.generator.pick(last - next - 4);
                let count = 2 + self.generator.pick(3);
                let Some(t) = &self.tracker else { return };
                let stops: Vec<usize> = (start..(start + count).min(last))
                    .take_while(|&i| !t.trip.stops[i].timepoint)
                    .collect();
                if stops.is_empty() {
                    return;
                }
                let (from, to) = (
                    t.trip.stops[stops[0]].name.clone(),
                    t.trip.stops[stops[stops.len() - 1]].name.clone(),
                );
                self.note(
                    NoticeKind::Incident(Incident::Detour {
                        stops: stops.clone(),
                    }),
                    format!("The street is closed from {from} to {to}."),
                );
                self.receive(Reply {
                    time: self.time,
                    channel: Channel::Text,
                    text: format!("Detour: closed from {from} to {to}.  Serve safe flag stops."),
                    instruction: Some(Instruction::Detour {
                        closed_stops: stops,
                    }),
                });
            }
            Kind::Connection => {
                let found = (next..last).find(|&i| {
                    let s = &t.trip.stops[i];
                    s.timepoint && !s.connections.is_empty()
                });
                let Some(stop) = found else { return };
                let routes = t.trip.stops[stop].connections.clone();
                let name = t.trip.stops[stop].name.clone();
                let route = routes[self.generator.pick(routes.len())].clone();
                self.note(
                    NoticeKind::Incident(Incident::ConnectionRequest {
                        route: route.clone(),
                        stop,
                    }),
                    format!("Route {route} runs late to {name}, with customers for you."),
                );
                self.receive(Reply {
                    time: self.time,
                    channel: Channel::Text,
                    text: format!("Hold up to 3 minutes at {name} for route {route}."),
                    instruction: Some(Instruction::Hold {
                        stop: Some(stop),
                        reason: HoldReason::Connection { route },
                        seconds: 180.0,
                    }),
                });
            }
            Kind::Headway => {
                // Holding a late vehicle makes no sense.
                if t.deviation(self.time) > 60.0 {
                    return;
                }
                let seconds = 60.0 * (1 + self.generator.pick(3)) as f64;
                self.note(
                    NoticeKind::Incident(Incident::HeadwayHold),
                    "The vehicle ahead runs late.",
                );
                self.receive(Reply {
                    time: self.time,
                    channel: Channel::Voice,
                    text: format!(
                        "{bus}, hold {} at your next timepoint for spacing.",
                        duration(seconds)
                    ),
                    instruction: Some(Instruction::Hold {
                        stop: None,
                        reason: HoldReason::Headway,
                        seconds,
                    }),
                });
            }
            Kind::Breakdown(trouble) => {
                let class = self.piece().vehicle.class;
                // Cutaways have hydraulic brakes.
                let hydraulic = class == rtd_core::vehicle::VehicleClass::Cutaway;
                if self.is_rail() || hydraulic && trouble == Trouble::LowAir {
                    return;
                }
                self.breakdown = Some(Breakdown::new(
                    trouble,
                    self.scene(),
                    self.driving.odometer(),
                ));
                self.note(
                    NoticeKind::Incident(Incident::Breakdown(trouble)),
                    trouble.describe(),
                );
            }
            Kind::Spill { blood } => {
                // The guide's procedure is for buses.
                if self.is_rail() {
                    return;
                }
                self.spill = Some(Spill::new(blood, self.scene()));
                let text = if blood {
                    "A customer says that there is blood on a seat."
                } else {
                    "A customer says that a seat is soiled.  Nobody knows with what."
                };
                self.note(NoticeKind::Incident(Incident::Spill { blood }), text);
            }
            Kind::Equipment(e) => {
                if e == Equipment::Announcements {
                    self.announcements_work = false;
                }
                if matches!(e, Equipment::PrinterJam | Equipment::PrinterOffline) {
                    if self.is_rail() {
                        return;
                    }
                    self.follow_up(FollowUpKind::Printer, 420.0);
                }
                let id = format!("{e:?}");
                self.open_defects.push(id.clone());
                self.unreported_defects.push(id);
                self.note(NoticeKind::Incident(Incident::Equipment(e)), e.describe());
            }
        }
    }

    // ------------------------------------------------ Bags and snow ----

    fn scene_secure(&mut self, wait: f64) {
        self.center.push(Reply {
            time: self.time + wait,
            channel: Channel::Voice,
            text: "The scene is secure.  You are clear to go when ready.".into(),
            instruction: Some(Instruction::ClearToDepart),
        });
    }

    fn await_help(&mut self, o: &Observation<'_>, dt: f64) {
        let late = self
            .tracker
            .as_ref()
            .is_some_and(|t| t.deviation(o.time) > 0.0);
        if late && self.emergency == Some(true) && o.vehicle.speed.abs() < 0.3 {
            self.delays.emergencies += dt;
        }
    }

    fn bays(&mut self, o: &Observation<'_>, dt: f64) {
        self.baggage
            .doors(o.vehicle.luggage_doors.iter().any(|&d| d > 0.1));
        if self.in_service() && self.tracker.is_some() {
            self.baggage.trip = self.trip;
        }
        if self.baggage.busy() && o.vehicle.speed.abs() < 0.3 {
            self.bag_tally().baggage_time += dt;
            // Time before the scheduled departure delays nobody.
            if self
                .tracker
                .as_ref()
                .is_some_and(|t| t.deviation(o.time) > 0.0)
            {
                self.delays.bags += dt;
            }
        }
    }

    /// Bags still come out after the trip ends at the last stop.
    fn bag_tally(&mut self) -> &mut TripTally {
        self.tallies.entry(self.baggage.trip).or_default()
    }

    /// Checks which close when the vehicle leaves someone's bags.
    fn leave_bays(&mut self, exempt: bool) {
        if let Some(facts) = self.baggage.leave(exempt) {
            self.check(Check::new("bay_departure", facts));
        }
    }

    fn unruly_animal(&mut self, o: &Observation<'_>) {
        const STOPS_WITHIN: f64 = 180.0;
        let Some(u) = &mut self.unruly else { return };
        let speed = o.vehicle.speed.abs();
        u.opened |= speed < 0.1 && o.vehicle.doors.iter().all(|&d| d > 0.9);
        let ends = if u.opened {
            speed > 1.0
        } else {
            o.time - u.since > STOPS_WITHIN
        };
        if !ends {
            return;
        }
        let u = u.clone();
        self.unruly = None;
        let facts = Facts::new()
            .bool("customer_asked_to_control", u.asked)
            .bool("message_28_sent", u.message)
            .bool("stopped_with_doors_open", u.opened)
            .bool("dispatcher_cleared_departure", u.cleared);
        self.check(Check::new("animal_unruly", facts));
        if u.asked && u.opened && u.cleared {
            self.commend(
                "Kept customers safe from an animal",
                "Stopped, opened the doors, sent message 28, and waited for dispatch.",
            );
        }
    }

    fn answer_tip(&mut self, rider: u64, accepted: bool) {
        match self.tips.remove(&rider) {
            Some((cents, effort)) if accepted => {
                self.bag_tally().tips.push(cents);
                self.check(Check::new(
                    "tip_accepted",
                    Facts::new().bool("extra_effort", effort),
                ));
            }
            Some(_) => {}
            None => self.refuse("The customer offers no tip."),
        }
    }

    fn check_bays(&mut self) {
        let found = self.baggage.check();
        if found > 0 {
            self.found_articles += found;
            self.commend(
                "Found a bag in the bays",
                "Nobody claims the bag.  Call dispatch, and turn the bag in at the garage.",
            );
            self.follow_up(FollowUpKind::UnclaimedBag, 600.0);
        } else {
            self.note(
                NoticeKind::Info,
                "The bays are clear, and the latches hold.",
            );
        }
    }

    fn expect_snow(&mut self) {
        self.passage = Passage::default();
        self.road_closed = false;
        let mountain = self
            .tracker
            .as_ref()
            .is_some_and(|t| t.trip.mountain.is_some());
        self.road_updates = match self.setup.storm {
            Some(s) if mountain => storm::updates(s, &self.setup.rates, &mut self.generator)
                .into_iter()
                .map(|(t, u)| (self.time + t, u))
                .collect(),
            _ => Vec::new(),
        };
    }

    fn snow(&mut self, o: &Observation<'_>, dt: f64) {
        self.chains_needed = o.around.chain_law && o.around.traction == Traction::Tires;
        while let Some((_, state)) = self.road_updates.pop_if(|u| u.0 <= o.time) {
            self.road_update(state);
        }
        let Some(t) = &self.tracker else { return };
        let speed = f64::from(o.vehicle.speed);
        let slick = storm::slick(o.around.surface);
        self.leg.1 += speed * dt;
        if slick {
            self.leg.2 += speed * dt;
        }
        let mountain = on_mountain(t);
        if self.road_closed && speed < 0.3 && t.deviation(o.time) > 0.0 {
            self.delays.weather += dt;
        }
        let past = t
            .trip
            .mountain
            .as_ref()
            .is_some_and(|m| t.dist() > t.trip.stops[m.to].dist);
        if mountain && slick {
            let tag = if o.around.surface == RoadSurface::Ice {
                "road_icy"
            } else {
                "road_packed_snow"
            };
            let share = self.ledger.book.surface_speed(tag);
            let limit = dry_speed(o).zip(share).map(|(l, s)| l * s);
            self.passage.drive(speed, limit, dt);
        }
        if mountain && self.road_closed && speed > 1.0 {
            self.road_closed = false;
            self.check(Check::new(
                "closed_road",
                Facts::new().bool("entered_closed_road", true),
            ));
        }
        if past {
            self.praise_passage();
        }
    }

    /// Praises what went well on a trip long enough to tell.
    fn praise_trip(&mut self) {
        let t = self.tally().clone();
        if t.skipped || t.served < 5 || t.miles < 3.0 {
            return;
        }
        let trip = Some(self.trip);
        let own = self.ledger.findings.iter();
        let own = own.filter(|f| f.trip == trip && f.counts());
        let (advice, broken): (Vec<_>, Vec<_>) = own.partition(|f| f.severity == Severity::Advice);
        let rough = advice.iter().filter(|f| f.category == Category::Comfort);
        let (rough, clean) = (rough.count(), broken.is_empty());
        if clean {
            let detail = format!("Served {} stops without breaking a rule.", t.served);
            self.commend("By the book", detail);
        }
        if rough as f64 <= t.miles / 5.0 {
            let detail = format!("Drove {:.0} miles with hardly a jolt.", t.miles);
            self.commend("Smooth ride", detail);
        }
        if t.departures() >= 3 && f64::from(t.on_time) >= 0.8 * f64::from(t.departures()) {
            let detail = format!(
                "Left {} of {} timepoints on time.",
                t.on_time,
                t.departures()
            );
            self.commend("On time", detail);
        }
        if t.boarded >= 10 && t.passed_up == 0 {
            let detail = format!("Picked up {} customers, and passed nobody.", t.boarded);
            self.commend("Room for everybody", detail);
        }
    }

    fn praise_passage(&mut self) {
        let p = std::mem::take(&mut self.passage);
        let miles = p.distance / 1609.34;
        self.tally().snow_miles += miles;
        let Some(m) = self.tracker.as_ref().and_then(|t| t.trip.mountain.clone()) else {
            return;
        };
        if p.careful() {
            self.commend(
                "Careful in the snow",
                format!(
                    "Drove {miles:.1} snowy miles of {} at a speed which suits the road.",
                    m.name
                ),
            );
        }
    }

    fn road_update(&mut self, state: RoadState) {
        let Some(t) = &self.tracker else { return };
        let Some(m) = t.trip.mountain.clone() else {
            return;
        };
        let stop = t.trip.stops[m.from].name.clone();
        // A vehicle on the road already gets no order to stay off.
        let ahead = t.next_stop().is_some_and(|i| i <= m.from);
        let name = &m.name;
        let (text, instruction) = match state {
            RoadState::Snowy => (
                format!("Snow on {name}.  Take the time the road needs."),
                Some(Instruction::Continue),
            ),
            RoadState::ChainLaw => (
                format!("The chain law is on in {name}.  Chain up before you go in."),
                None,
            ),
            RoadState::Blocked { seconds } if ahead => (
                format!(
                    "A slide-off blocks {name}.  Hold {} at {stop}.",
                    duration(seconds)
                ),
                Some(Instruction::Hold {
                    stop: Some(m.from),
                    reason: HoldReason::Road,
                    seconds,
                }),
            ),
            RoadState::Closed if ahead => {
                self.road_closed = true;
                (
                    format!("{name} is closed.  End your trip at {stop}, and tell your customers."),
                    Some(Instruction::ShortTurn),
                )
            }
            RoadState::Open if self.road_closed => {
                self.road_closed = false;
                (
                    format!("{name} is open again."),
                    Some(Instruction::Continue),
                )
            }
            _ => return,
        };
        self.note(
            NoticeKind::Incident(Incident::Road {
                name: m.name.clone(),
                state,
            }),
            format!("Road report for {}.", m.name),
        );
        self.receive(Reply {
            time: self.time,
            channel: Channel::Text,
            text,
            instruction,
        });
    }

    /// Blames the snow for time lost since the last stop.
    fn settle_leg(&mut self, i: usize, time: f64) {
        let Some(stop) = self.stop_plan(i) else {
            return;
        };
        let lost = time - f64::from(stop.arrival.0) - self.leg.0;
        let (_, driven, snowy) = self.leg;
        if i > 0 && lost > 0.0 && snowy > 0.5 * driven {
            self.delays.weather += lost;
        }
    }

    // ----------------------------------------------------- Follow-up ----

    fn schedule_reports(&mut self, o: &Observation<'_>) {
        // The dispatcher already knows about a bus which cannot go on.
        let known = self.at_accident() || self.breakdown.as_ref().is_some_and(|b| b.called);
        if !self.in_service() || known {
            return;
        }
        let Some(t) = &self.tracker else { return };
        let late = t.deviation(o.time);
        let recovery = self.recovery();
        let insufficient = late > recovery;
        if self.is_rail() {
            if late >= 120.0 && self.late_reported.insert(self.trip * 3) {
                self.follow_up(FollowUpKind::LateTrain, 60.0);
            }
            return;
        }
        if late >= 900.0 && insufficient && self.late_reported.insert(self.trip * 3) {
            self.follow_up(
                FollowUpKind::LateOver15 {
                    recovery_insufficient: insufficient,
                    late,
                },
                REPORT_GRACE,
            );
        }
        if late - recovery > 300.0 && self.late_reported.insert(self.trip * 3 + 1) {
            self.follow_up(
                FollowUpKind::LateTerminal {
                    late: late - recovery,
                },
                REPORT_GRACE,
            );
        }
    }

    fn settle(&mut self) {
        let now = self.time;
        let list = std::mem::take(&mut self.follow_ups);
        // One report of lateness lasts the whole trip.
        let trip_from = self
            .stop_plan(0)
            .map_or(now, |s| f64::from(s.departure.0) - 300.0);
        for f in list {
            use FollowUpKind as K;
            // Messages sent shortly before also count.
            let from = match f.kind {
                K::LateOver15 { .. } | K::LateTerminal { .. } | K::LateTrain => {
                    trip_from.min(f.from - 300.0)
                }
                _ => f.from - 300.0,
            };
            let canned = |c: Canned| self.sent_since(from, |m| *m == Message::Canned(c));
            let talked = self.sent_since(from, |m| matches!(m, Message::RequestToTalk(_)));
            let done = match &f.kind {
                K::LateOver15 { .. } => canned(Canned::LateOver15),
                K::LateTerminal { .. } => talked || canned(Canned::LateOver15),
                K::LateTrain => talked || canned(Canned::LateOver15),
                K::UnclaimedBag | K::Printer => talked,
                K::FullBus => canned(Canned::FullBus),
                K::MissedStop { released } | K::NightStop { released, .. } => *released,
                K::Emergency => self.sent_since(from, |m| {
                    matches!(
                        m,
                        Message::PriorityRequest(_)
                            | Message::Canned(Canned::SupervisorNeeded | Canned::AccidentInjury)
                    )
                }),
            };
            if !done && now < f.due {
                self.follow_ups.push(f);
                continue;
            }
            let (trigger, facts) = match f.kind {
                K::LateOver15 {
                    recovery_insufficient,
                    late,
                } => (
                    "running_late",
                    Facts::new()
                        .number("schedule_deviation", late)
                        .bool("message_18_sent", done)
                        .tag("recovery_insufficient", recovery_insufficient)
                        .tag("systemwide_delay", self.setup.storm.is_some()),
                ),
                K::LateTerminal { late } => (
                    "running_late",
                    Facts::new()
                        .number("predicted_terminal_departure_deviation", late)
                        .bool("rtt_sent", done),
                ),
                K::LateTrain => (
                    "running_late",
                    Facts::new()
                        .bool("reported_to_control", done)
                        .tag("late_2_min_or_more", true),
                ),
                K::FullBus => (
                    "full_bus_pass_up",
                    Facts::new().bool("message_10_sent", done),
                ),
                K::MissedStop { .. } => (
                    "requested_stop_missed",
                    Facts::new().bool("customer_released_at_next_safe_location", done),
                ),
                K::NightStop {
                    alone, hours, core, ..
                } => (
                    "night_stop_requested",
                    Facts::new()
                        .bool("night_stop_honored", done)
                        .tag("night_stop_hours", hours)
                        .tag("outside_downtown_core", !core)
                        .tag("customer_alone", alone),
                ),
                K::UnclaimedBag => ("unclaimed_bag", Facts::new().bool("dispatch_called", done)),
                K::Printer => ("printer_failed", Facts::new().bool("dispatch_called", done)),
                K::Emergency => (
                    "emergency_aboard",
                    Facts::new().bool("help_requested", done),
                ),
            };
            self.check_at(Check::new(trigger, facts), &f.scene);
        }
        for case in self.farebox.settle(now, 90.0) {
            // Repeating RTD's script once follows the policy.  Only a third
            // request goes beyond asking once.
            let requests = match case.requests {
                2 => 1,
                n if n > 2 => n - 1,
                n => n,
            };
            self.check(Check::new(
                "fare_unpaid",
                Facts::new()
                    .number("fare_requests", f64::from(requests))
                    .bool("message_100_sent", case.recorded)
                    .bool("customer_detained", case.detained),
            ));
        }
    }

    // ------------------------------------------------------- Actions ----

    /// Performs an operator's action.  An impossible action changes nothing,
    /// and returns a `Refused` notice.
    pub fn act(&mut self, action: Action) -> Vec<Notice> {
        self.apply(action);
        std::mem::take(&mut self.fresh)
    }

    fn refuse(&mut self, text: &str) {
        self.note(NoticeKind::Refused, text);
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::SignIn => self.sign_in(),
            Action::Inspect(id) => match self.inspection.check(&id) {
                None => self.refuse("The checklist has no such item."),
                Some(Ok(())) => {}
                Some(Err(text)) => self.note(NoticeKind::Defect { item: id }, text),
            },
            Action::ReportDefect(id) => {
                self.unreported_defects.retain(|d| *d != id);
                self.inspection.report(&id);
                self.note(NoticeKind::Info, "Wrote the defect up.");
            }
            Action::ResolveDefect(id) => {
                self.unreported_defects.retain(|d| *d != id);
                self.open_defects.retain(|d| *d != id);
                self.inspection.resolve(&id);
                self.note(NoticeKind::Info, "The defect is taken care of.");
            }
            Action::LogOn { employee, block } => {
                let ok = employee == self.setup.assignment.employee && block == self.piece().block;
                if !ok {
                    self.refuse("The employee number or block does not match the assignment.");
                    return;
                }
                self.logged_on = true;
                self.inspection.check("log-on");
                if matches!(self.phase, Phase::PreTrip | Phase::TakeOver) {
                    self.sign = self.trip_sign(self.trip);
                }
                self.note(NoticeKind::Info, "Logged on.");
            }
            Action::ProgramFarebox => self.farebox_on = true,
            Action::LogOff => {
                self.logged_on = false;
                self.farebox_on = false;
                // Logging off deletes the terminal's messages.
                self.inbox.clear();
            }
            Action::SetSign(sign) => {
                if sign == Sign::DropOffOnly && !self.is_rail() {
                    let ok = self.permissions.contains("drop-off-only");
                    self.check(Check::new(
                        "drop_off_only_sign_set",
                        Facts::new().bool("dispatcher_permission", ok),
                    ));
                }
                self.sign = sign;
            }
            Action::AnnounceStop(i) => {
                self.announced.insert(i);
            }
            Action::AnnounceRoute => self.visit.route_called = true,
            Action::ClearSecurementArea => self.visit.area_cleared = true,
            Action::OfferSecurement(r) => {
                self.visit.offered.insert(r);
            }
            Action::GivePassUpForm(_) => self.visit.forms += 1,
            Action::AskAboutAnimal(r) => {
                let times = self.animals_asked.entry(r).or_default();
                *times += 1;
                let facts = Facts::new().number("times_asked", f64::from(*times));
                self.check(Check::new("animal_questioned", facts));
            }
            Action::ControlAnimal => match &mut self.unruly {
                Some(u) => u.asked = true,
                None => self.refuse("No animal is out of control."),
            },
            Action::CheckBays => self.check_bays(),
            Action::ReplyToTip { rider, accepted } => self.answer_tip(rider, accepted),
            Action::StateFare(r) => self.farebox.state_fare(r),
            Action::DetainCustomer(r) => self.farebox.detain(r),
            Action::ReleaseCustomer(_) => self.release(),
            Action::ReadOrders => self.orders_read = true,
            Action::Send(m) => self.send(m),
            Action::AcknowledgeMessage => {
                if !self.inbox.is_empty() {
                    self.inbox.remove(0);
                }
            }
            Action::WalkAround => {
                self.walked_around = true;
                self.driving.walk_around();
            }
            Action::SetReflectors(out) => match &mut self.breakdown {
                Some(b) if b.standing() => {
                    b.set_reflectors(out);
                    let text = if out {
                        "The reflectors stand behind the bus."
                    } else {
                        "The reflectors are back in their box."
                    };
                    self.note(NoticeKind::Info, text);
                }
                _ => self.refuse("Reflectors are for a disabled bus."),
            },
            Action::RopeOff => match &mut self.spill {
                Some(s) if s.standing => {
                    s.roped = true;
                    self.note(NoticeKind::Info, "Caution tape closes the area off.");
                }
                Some(_) => self.refuse("Stop the bus first."),
                None => self.refuse("Caution tape is for a spill."),
            },
            Action::TradeBus(number) => self.trade_bus(number),
            Action::SweepInterior => self.sweep(),
            Action::BriefRelief => self.briefed = true,
            Action::ChangeOperator => self.change_operator(),
            Action::TurnShort => self.turn_short(),
            Action::SubmitInspectionReport => self.report_submitted = true,
            Action::FileAccidentReport => match &mut self.accident {
                Some(a) => a.report_filed = true,
                None => self.refuse("There is no accident to report."),
            },
            Action::HandOutWitnessCards | Action::ExchangeInformation => self.at_scene(&action),
            Action::SignOut => self.sign_out(),
            Action::SkipPhase => self.skip(),
            Action::SkipTrip => match self.phase {
                Phase::Layover { .. } | Phase::InService { .. } => self.skip_trip(),
                _ => self.refuse("No trip is under way."),
            },
        }
    }

    fn sign_in(&mut self) {
        let due = f64::from(self.piece().starts_at().0);
        let early = due - self.time;
        match self.phase {
            Phase::Report => {
                self.signed_in = Some(self.time);
                let cars = self.piece().vehicle.cars;
                self.check(Check::new(
                    "sign_up",
                    Facts::new()
                        .number("time_before_pull_out", early)
                        .tag("one_car_train", cars == 1)
                        .tag("multiple_car_train", cars > 1),
                ));
                self.enter(Phase::PreTrip);
            }
            Phase::TakeOver if self.signed_in.is_none() => {
                self.signed_in = Some(self.time);
                self.check(Check::new(
                    "relief_due",
                    Facts::new().number("arrival_deviation", -early),
                ));
            }
            _ => self.refuse("You are already signed in."),
        }
    }

    fn sweep(&mut self) {
        let Some(l) = &mut self.layover else {
            self.refuse("Walk through the vehicle at a terminal.");
            return;
        };
        l.swept = true;
        if self.articles > 0 {
            let n = std::mem::take(&mut self.articles);
            self.found_articles += n;
            self.commend(
                "Found lost property",
                "Tagged the article, to turn in at the garage.",
            );
        } else {
            self.note(NoticeKind::Info, "The vehicle is empty.");
        }
    }

    fn change_operator(&mut self) {
        match self.phase {
            Phase::TakeOver => {
                self.took_over = true;
                let Start::Relief { stop, .. } = self.piece().start else {
                    return;
                };
                self.tracker = Some(Tracker::join(self.trip_plan(self.trip).clone(), stop));
                self.rail.took_over();
                self.note(NoticeKind::Info, "The vehicle is yours.");
                if stop == 0 {
                    // The first stop's departure starts the trip.
                    self.layover = None;
                }
            }
            Phase::HandOver if self.relief.is_some_and(|r| r.present) => {
                let unbriefed = if self.briefed {
                    0
                } else {
                    self.open_defects.len()
                        + usize::from(self.active_detour)
                        + usize::from(self.stop_requested)
                };
                if self.is_rail() {
                    self.check(Check::new(
                        "train_handover",
                        Facts::new().bool("relief_briefed", self.briefed),
                    ));
                } else {
                    self.check(Check::new(
                        "vehicle_handover",
                        Facts::new().number("known_conditions_unbriefed", unbriefed as f64),
                    ));
                }
                self.logged_on = false;
                self.farebox_on = false;
                self.note(NoticeKind::Info, "The relief operator has the vehicle.");
                self.end_piece();
            }
            Phase::HandOver => self.refuse("The relief operator is not here."),
            _ => self.refuse("Nobody is here to change with."),
        }
    }

    fn turn_short(&mut self) {
        let Phase::InService { .. } = self.phase else {
            self.refuse("No trip is under way.");
            return;
        };
        let ok = self.permissions.contains("short-turn");
        if !self.is_rail() {
            self.check(Check::new(
                "short_turn",
                Facts::new().bool("dispatcher_permission", ok),
            ));
        }
        self.tally().short_turned = true;
        let next = self.trip + 1;
        self.hold = None;
        self.permissions.clear();
        if next < self.trips.len() && self.trips[next].0 == self.piece {
            self.start_layover(next, true);
            self.sign = self.trip_sign(next);
        } else {
            self.tracker = None;
            self.layover = Some(self.new_layover(true));
            self.enter(Phase::PullIn);
        }
    }

    fn sign_out(&mut self) {
        if self.phase != Phase::PostTrip {
            self.refuse("Sign out at the garage, after parking.");
            return;
        }
        let at = self.time;
        self.close_layover(at);
        self.settle_accident();
        let unreported = self.inspection.unreported().len() + self.unreported_defects.len();
        self.check(Check::new(
            "pull_in",
            Facts::new()
                .bool("inspection_report_submitted", self.report_submitted)
                .number("known_defects_unreported", unreported as f64),
        ));
        self.end_piece();
    }

    fn settle_accident(&mut self) {
        let Some(a) = self.accident.take() else {
            return;
        };
        self.check_at(
            Check::new(
                "collision",
                Facts::new()
                    .bool("bus_secured_at_scene", a.secured)
                    .bool("accident_message_sent", a.message)
                    .bool("departed_without_clearance", a.left_early)
                    // An operator who has yet to file still has 24 hours.
                    .number("report_filed_after_shift", a.report_filed.then_some(0.0)),
            ),
            &a.scene,
        );
        self.check_at(
            Check::new(
                "collision_scene",
                Facts::new()
                    .bool("witness_cards_handed_out", a.witnesses)
                    .bool("information_exchanged", a.exchanged)
                    .tag("other_motorist", a.motorist),
            ),
            &a.scene,
        );
    }

    /// The operator's work on foot at the scene of an accident.
    fn at_scene(&mut self, action: &Action) {
        let Some(a) = self.accident.as_mut().filter(|a| a.secured) else {
            self.refuse("First secure the vehicle at the scene of an accident.");
            return;
        };
        let text = if *action == Action::HandOutWitnessCards {
            a.witnesses = true;
            "Asked everyone near for a name, an address, and a phone number."
        } else {
            a.exchanged = true;
            "Exchanged names, licenses, registrations, and insurers."
        };
        self.note(NoticeKind::Info, text);
    }

    fn end_piece(&mut self) {
        self.settle_accident();
        self.settle_breakdown();
        self.settle_spill();
        let now = self.time;
        let events = self.ledger.flush(now);
        self.announce(events);
        self.tracker = None;
        self.relief = None;
        let next = self.piece + 1;
        if next < self.setup.assignment.pieces.len() {
            self.piece = next;
            self.trip = self
                .trips
                .iter()
                .position(|t| t.0 == next)
                .expect("every piece has a trip");
            self.inspection = Self::inspection(&self.setup, next);
            self.signed_in = None;
            self.walked_around = false;
            self.briefed = false;
            self.report_submitted = false;
            self.took_over = false;
            self.checked_yard = false;
            self.held = None;
            self.parked_gap = None;
            self.open_defects.clear();
            self.unreported_defects.clear();
            self.trade = false;
            self.announcements_work = self.piece().vehicle.announcements;
            self.sign = Sign::Blank;
            self.enter(Phase::Break);
        } else {
            self.enter(Phase::Complete);
        }
    }

    /// Skips ahead without grading the skipped duties.
    fn skip(&mut self) {
        match self.phase {
            Phase::Report | Phase::PreTrip | Phase::PullOut | Phase::TakeOver => {
                let stop = match self.piece().start {
                    Start::Relief { stop, .. } => stop,
                    Start::PullOut { .. } => 0,
                };
                self.equip();
                self.layover = None;
                self.board(self.trip, stop);
            }
            Phase::Break => {
                let relief = matches!(self.piece().start, Start::Relief { .. });
                self.last_place = self.start_place();
                self.enter(if relief {
                    Phase::TakeOver
                } else {
                    Phase::Report
                });
            }
            Phase::Layover { trip } => {
                self.layover = None;
                self.sign = self.trip_sign(trip);
                self.note(NoticeKind::Info, "Skipped the layover.");
            }
            Phase::InService { .. } => self.skip_trip(),
            Phase::HandOver => {
                self.briefed = true;
                self.end_piece();
            }
            Phase::PullIn => {
                self.layover = None;
                self.enter(Phase::PostTrip);
            }
            Phase::PostTrip => {
                self.layover = None;
                self.end_piece();
            }
            Phase::Complete => self.refuse("The shift is over."),
        }
    }

    fn skip_trip(&mut self) {
        self.hold = None;
        self.follow_ups.clear();
        self.tally().skipped = true;
        let next = self.trip + 1;
        if next < self.trips.len() && self.trips[next].0 == self.piece {
            self.layover = None;
            self.board(next, 0);
        } else {
            self.tracker = None;
            self.layover = None;
            self.enter(Phase::PullIn);
        }
    }

    /// Where the shift stands on lost property turned in.
    pub fn found_articles(&self) -> u32 {
        self.found_articles
    }

    /// Closes the books when the player quits early.  Unfinished duties are
    /// not graded.
    pub fn close(&mut self) {
        let now = self.time;
        self.settle_accident();
        self.settle_breakdown();
        self.settle_spill();
        let events = self.ledger.flush(now);
        self.announce(events);
    }
}

fn on_mountain(t: &Tracker) -> bool {
    t.trip.mountain.as_ref().is_some_and(|m| {
        (t.trip.stops[m.from].dist + 100.0..t.trip.stops[m.to].dist).contains(&t.dist())
    })
}

pub(crate) fn dollars(cents: u32) -> String {
    match (cents / 100, cents % 100) {
        (d, 0) => format!("${d}"),
        (d, c) => format!("${d}.{c:02}"),
    }
}

fn plan_changes(ops: &Operations, next: usize) -> bool {
    ops.trip_plan(next).route != ops.trip_plan(next - 1).route
}

pub(crate) fn customers(n: u32) -> String {
    if n == 1 {
        "1 customer".into()
    } else {
        format!("{n} customers")
    }
}

/// For example, `2 minutes` or `45 seconds`.
pub(crate) fn duration(seconds: f64) -> String {
    let s = seconds.abs().round() as i64;
    let unit = |n: i64, name: &str| format!("{n} {name}{}", if n == 1 { "" } else { "s" });
    match (s / 60, s % 60) {
        (0, s) => unit(s, "second"),
        (m, 0) => unit(m, "minute"),
        (m, _) if m >= 5 => unit((s + 30) / 60, "minute"),
        (m, s) => format!("{} {}", unit(m, "minute"), unit(s, "second")),
    }
}

pub(crate) fn describe_deviation(seconds: f64) -> String {
    match seconds {
        s if s.abs() < 15.0 => "on time".into(),
        s if s < 0.0 => format!("{} early", duration(s)),
        s => format!("{} late", duration(s)),
    }
}
