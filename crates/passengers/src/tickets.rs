//! Tickets from the bus printer: who stands at the farebox for one, what
//! riders say, and what they make of what comes out.
//!
//! RTD publishes no count of who asks for a ticket, so every share here is an
//! assumption.

use std::sync::LazyLock;

use glam::{Vec2, Vec3};
use rand::RngExt;
use rand_pcg::Pcg32;
use serde::{Deserialize, Serialize};

use crate::activity::*;
use crate::event::*;
use crate::mind::{Cause, Emotion};
use crate::person::*;
use crate::rider::Rider;
use crate::speech::Act;
use crate::world::{Phase, World};
use crate::{RiderId, VehicleId};

/// Seconds to take a ticket off the printer and turn away, and until the
/// fingers close on the paper.
pub const TAKES: f32 = 1.3;
pub const GRABS: f32 = 0.55;
/// Share of the turn toward the printer made in each step.
const TURNS: f32 = 0.2;

/// What the printer on a bus issues.  Riders call every one a transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Ticket {
    ThreeHour,
    DiscountThreeHour,
    Day,
    DiscountDay,
    AirportDay,
    /// Three hours, with the airport, for a Free Ride Coupon.
    Coupon,
    /// Printed at the pre-trip inspection, and good for one customer when the
    /// printer fails.
    Test,
}

/// How a ticket compares with the fare paid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fit {
    Right,
    /// Worth more than the fare.
    Better,
    /// Worth less, or no good to the rider.
    Wrong,
}

impl Ticket {
    /// The ticket for a product in `fares.toml`.  An upgrade, `from>to`,
    /// prints the ticket upgraded to.
    pub fn of(product: &str) -> Option<Self> {
        let id = product.rsplit('>').next()?;
        [
            Self::ThreeHour,
            Self::DiscountThreeHour,
            Self::Day,
            Self::DiscountDay,
            Self::AirportDay,
            Self::Coupon,
        ]
        .into_iter()
        .find(|t| t.id() == id)
    }

    /// Id in `fares.toml`, and empty for the test ticket.
    pub fn id(self) -> &'static str {
        match self {
            Self::ThreeHour => "standard-3-hour",
            Self::DiscountThreeHour => "discount-3-hour",
            Self::Day => "standard-day",
            Self::DiscountDay => "discount-day",
            Self::AirportDay => "airport-day",
            Self::Coupon => "free-ride-coupon",
            Self::Test => "",
        }
    }

    pub fn cents(self) -> u16 {
        #[derive(Deserialize)]
        struct File {
            products: Vec<Product>,
        }
        #[derive(Deserialize)]
        struct Product {
            id: String,
            price_cents: u16,
        }
        static FILE: LazyLock<File> = LazyLock::new(|| {
            rtd_core::assets::load("service/fares.toml").expect("shipped fares are valid")
        });
        let product = FILE.products.iter().find(|p| p.id == self.id());
        product.map_or(0, |p| p.price_cents)
    }

    pub fn day(self) -> bool {
        matches!(self, Self::Day | Self::DiscountDay | Self::AirportDay)
    }

    /// What a payment at the farebox buys.
    pub fn bought(fare: &Fare) -> Option<Self> {
        Some(match (fare.media, fare.product) {
            (FareMedia::Coupon, _) => Self::Coupon,
            (FareMedia::Cash | FareMedia::TicketBook, p) => match p {
                FareProduct::ThreeHour => Self::ThreeHour,
                FareProduct::ThreeHourDiscount => Self::DiscountThreeHour,
                FareProduct::Day => Self::Day,
                FareProduct::DayDiscount => Self::DiscountDay,
                FareProduct::AirportDay => Self::AirportDay,
                _ => return None,
            },
            _ => return None,
        })
    }

    /// How `self` serves a rider who paid for `paid`.
    pub fn fit(self, paid: Self) -> Fit {
        // Zones and hours, and whether only discount riders may use the ticket.
        let worth = |t: Self| match t {
            Self::ThreeHour => (0, 0),
            Self::DiscountThreeHour | Self::Coupon => (1, 0),
            Self::Day => (0, 1),
            Self::DiscountDay | Self::AirportDay | Self::Test => (1, 1),
        };
        let discount = |t| matches!(t, Self::DiscountThreeHour | Self::DiscountDay);
        let (got, due) = (worth(self), worth(paid));
        if self == paid || self == Self::Test {
            Fit::Right
        } else if got.0 < due.0 || got.1 < due.1 || discount(self) && !discount(paid) {
            Fit::Wrong
        } else {
            Fit::Better
        }
    }
}

impl Fare {
    /// Cents due at the farebox.
    pub fn due(&self) -> u16 {
        let Some(t) = Ticket::bought(self).filter(|_| self.media == FareMedia::Cash) else {
            return 0;
        };
        t.cents() * u16::from(self.riders) - self.credit
    }
}

/// Why the operator prints no ticket.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NoTicket {
    NotPaid,
    PrinterDown,
}

/// A rider who stands at the farebox for a ticket.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Awaiting {
    pub rider: RiderId,
    /// What the payment bought, and for how many people.
    pub ticket: Ticket,
    pub count: u8,
    /// The rider has said which.
    pub asked: bool,
    /// Came back from the seat for a forgotten ticket.
    pub returned: bool,
    pub paid: bool,
    /// Cents put into the farebox.
    pub cents: u16,
    pub media: FareMedia,
    /// Seconds at the farebox so far.
    pub waited: f64,
}

/// A rider's dealings about a ticket.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Errand {
    decided: bool,
    waits: bool,
    /// Has a use for the ticket.
    wants: bool,
    paid: bool,
    due: Option<(Ticket, u8)>,
    /// Tickets in hand, and the least useful kind.
    held: Option<(Ticket, u8)>,
    since: f64,
    asks_at: Option<f64>,
    asked: u8,
    until: f64,
    returns_at: Option<f64>,
    returned: bool,
    /// The operator said that the printer is down.
    excused: bool,
    /// The rider sees a ticket on the way, and stays at least so long.
    stays: Option<f64>,
}

impl Errand {
    pub fn due(&self) -> Option<(Ticket, u8)> {
        self.due
    }

    /// Rides on without a ticket that the rider has a use for.
    pub fn lacks(&self) -> bool {
        let Some((due, n)) = self.due.filter(|_| self.wants && self.paid) else {
            return false;
        };
        self.held
            .is_none_or(|(t, held)| held < n || t.fit(due) == Fit::Wrong)
    }
}

/// How likely a rider who pays by the ride has a use for the ticket.
fn use_for(r: &Rider, ticket: Ticket) -> f32 {
    if ticket != Ticket::ThreeHour && ticket != Ticket::DiscountThreeHour {
        return 0.97;
    }
    if r.journey.transfer.is_some() {
        return 0.93;
    }
    match r.person.purpose {
        // Back again within three hours.
        Purpose::Groceries
        | Purpose::Shopping
        | Purpose::Errand
        | Purpose::Medical
        | Purpose::Worship
        | Purpose::JobInterview => 0.55,
        Purpose::Visiting | Purpose::Leisure | Purpose::Sightseeing => 0.35,
        _ => 0.15,
    }
}

/// A leader who pays cash often pays for the friends as well.
pub(crate) fn treat(rng: &mut Pcg32, leader: &mut Person, companions: &mut [Person]) {
    let fare = &mut leader.fare;
    let cash = fare.media == FareMedia::Cash && fare.valid && fare.credit == 0;
    if !cash || rng.random::<f32>() > 0.7 {
        return;
    }
    let alone = fare.due();
    for p in companions {
        if p.fare.product == fare.product {
            fare.riders += 1;
            fare.cash += alone;
            p.fare = Fare {
                product: FareProduct::NotRequired,
                media: FareMedia::None,
                ..p.fare
            };
        }
    }
}

impl World {
    /// The rider whom the operator would print a ticket for next.
    pub fn awaiting_ticket(&self, vehicle: VehicleId) -> Option<Awaiting> {
        self.riders
            .iter()
            .filter(|r| r.journey.vehicle == Some(vehicle) && r.plan.phase == Phase::AwaitingTicket)
            .filter_map(|r| {
                let e = &r.plan.ticket;
                let (ticket, count) = e.due?;
                let held = e.held.map_or(0, |h| h.1);
                Some(Awaiting {
                    rider: r.id,
                    ticket,
                    count: count.saturating_sub(held).max(1),
                    asked: e.asked > 0,
                    returned: e.returned,
                    paid: e.paid,
                    cents: r.person.fare.cash,
                    media: r.person.fare.media,
                    waited: self.clock - e.since,
                })
            })
            .max_by(|a, b| a.waited.total_cmp(&b.waited))
    }

    /// After the fare, and any talk: waits for a ticket, or walks on.
    pub(crate) fn leave_farebox(&mut self, i: usize, c: usize) {
        if !self.riders[i].plan.ticket.decided && self.cabins[c].bus() {
            self.decide_on_ticket(i);
        }
        if self.riders[i].plan.ticket.waits {
            self.riders[i].plan.phase = Phase::AwaitingTicket;
            self.riders[i].plan.path.clear();
            self.set_activity(i, ActivityKind::AwaitTicket, None);
        } else {
            self.find_place(i, c);
        }
    }

    fn decide_on_ticket(&mut self, i: usize) {
        self.riders[i].plan.ticket.decided = true;
        let clock = self.clock;
        let r = &self.riders[i];
        let p = &r.person;
        let f = p.fare;
        if p.is_child() || r.leader.is_some() {
            return;
        }
        let t = p.personality;
        let Some(ticket) = Ticket::bought(&f).filter(|_| f.valid) else {
            // Some hope for a ticket without the fare.
            let unpaid = !f.valid && matches!(f.media, FareMedia::None | FareMedia::Cash);
            if unpaid && self.roll(i, 0.2) {
                self.riders[i].plan.ticket = Errand {
                    decided: true,
                    waits: true,
                    wants: true,
                    due: Some((Ticket::ThreeHour, 1)),
                    since: clock,
                    asks_at: Some(clock + 0.3),
                    until: clock + 9.0,
                    ..Errand::default()
                };
            }
            return;
        };
        let usual = matches!(ticket, Ticket::ThreeHour | Ticket::DiscountThreeHour);
        let plain = usual && f.riders == 1;
        let hurry = r.journey.deadline.is_some_and(|d| d - clock < 900.0);
        let need = use_for(r, ticket);
        let wants = self.roll(i, need);
        let asks = if plain {
            0.14 + 0.25 * t.assertiveness + if hurry { 0.1 } else { 0.0 }
        } else {
            0.86
        };
        let mut e = Errand {
            decided: true,
            waits: true,
            wants,
            paid: true,
            due: Some((ticket, f.riders)),
            since: clock,
            ..Errand::default()
        };
        let roll = self.riders[i].plan.rng.random::<f32>();
        if wants {
            let patience = (16.0 + 26.0 * t.patience) * if hurry { 0.7 } else { 1.0 };
            e.until = clock + f64::from(patience);
            e.asks_at = if roll < asks {
                Some(clock + 0.2)
            } else if t.assertiveness > 0.25 || !plain {
                Some(clock + 6.0 + 5.0 * f64::from(roll))
            } else {
                None
            };
        } else if roll < 0.3 {
            e.waits = false;
            self.say(i, Act::NoTransfer, None);
            self.emit(i, EventKind::TicketDeclined { spoken: true });
        } else if roll < 0.62 {
            e.waits = false;
            self.emit(i, EventKind::TicketDeclined { spoken: false });
        } else {
            // Takes a ticket out of habit, if one comes soon.
            e.until = clock + 5.0 + 6.0 * f64::from(roll);
        }
        self.riders[i].plan.ticket = e;
        if e.waits {
            self.emit(
                i,
                EventKind::TicketAwaited {
                    ticket,
                    count: f.riders,
                },
            );
        }
    }

    pub(crate) fn await_ticket(&mut self, i: usize, c: usize) {
        let clock = self.clock;
        let e = self.riders[i].plan.ticket;
        // Others wait behind.
        let car = self.riders[i].plan.car;
        let cabin = &mut self.cabins[c];
        let doors = &cabin.cars[car].doors;
        for (free, door) in cabin.door_free[car].iter_mut().zip(doors) {
            if door.entrance {
                *free = free.max(clock + 0.8);
            }
        }
        let r = &self.riders[i].activity;
        if r.kind == ActivityKind::TakeTicket && r.elapsed >= TAKES {
            self.set_activity(i, ActivityKind::AwaitTicket, None);
        }
        if e.stays.is_some_and(|t| clock < t) {
            return;
        }
        if self.cabins[c].speed > 1.2 || clock >= e.until {
            self.give_up_on_ticket(i, c);
        } else if e.asks_at.is_some_and(|t| clock >= t) {
            let plain = Ticket::ThreeHour;
            let (ticket, count) = e.due.unwrap_or((plain, 1));
            let act = match (e.returned, e.asked) {
                (true, 0) => Act::ForgotTransfer,
                (_, 0) => self.request_for(i, ticket, count),
                _ => Act::StillWaiting,
            };
            self.say(i, act, None);
            let e = &mut self.riders[i].plan.ticket;
            e.asked += 1;
            e.asks_at = (e.asked == 1).then_some(clock + 11.0);
            if e.asked == 1 {
                self.emit(i, EventKind::TicketRequested { ticket, count });
            } else {
                self.feel(i, Cause::NoTicket, Emotion::Frustrated, 0.12);
            }
        }
    }

    fn request_for(&self, i: usize, ticket: Ticket, count: u8) -> Act {
        match ticket {
            _ if self.riders[i].person.fare.credit > 0 => Act::AskUpgrade,
            _ if count > 1 => Act::AskTickets,
            Ticket::Day | Ticket::DiscountDay => Act::AskDayPass,
            Ticket::AirportDay => Act::AskAirportPass,
            Ticket::Coupon => Act::AskForCoupon,
            _ => Act::AskTransfer,
        }
    }

    /// Nobody printed a ticket, or the bus pulls away.
    fn give_up_on_ticket(&mut self, i: usize, c: usize) {
        let e = self.riders[i].plan.ticket;
        self.riders[i].plan.ticket.waits = false;
        if e.wants && e.paid {
            let (ticket, count) = e.due.unwrap_or((Ticket::ThreeHour, 1));
            self.emit(i, EventKind::TicketForgotten { ticket, count });
            self.feel(i, Cause::NoTicket, Emotion::Frustrated, 0.22);
            self.feel(i, Cause::NoTicket, Emotion::Anxious, 0.1);
            let bold = self.riders[i].person.personality.assertiveness;
            if !e.returned && self.roll(i, 0.35 + 0.5 * bold) {
                let later = self.riders[i].plan.rng.random_range(20.0..70.0);
                self.riders[i].plan.ticket.returns_at = Some(self.clock + later);
            }
        } else if e.paid {
            self.emit(i, EventKind::TicketDeclined { spoken: false });
        }
        self.find_place(i, c);
    }

    /// Walks to the front for a forgotten ticket, at a stop once nobody
    /// boards.  Returns whether the rider goes.
    pub(crate) fn return_for_ticket(&mut self, i: usize, c: usize) -> bool {
        let r = &self.riders[i];
        let cabin = &self.cabins[c];
        if r.plan.ticket.returns_at.is_none_or(|t| self.clock < t)
            || cabin.berthed.is_none()
            || cabin.speed > 0.1
            || r.plan.rang
            || r.plan.asleep
            || r.person.wheeled()
        {
            return false;
        }
        let car = r.plan.car;
        let Some(farebox) = cabin.cars[car].farebox else {
            return false;
        };
        let open = (0..cabin.cars[car].doors.len())
            .any(|d| cabin.cars[car].doors[d].entrance && cabin.door_open(car, d));
        let vehicle = cabin.id;
        let busy = self.at_doors(vehicle).next().is_some()
            || self.riders.iter().any(|o| {
                o.journey.vehicle == Some(vehicle)
                    && matches!(
                        o.plan.phase,
                        Phase::SteppingIn
                            | Phase::Paying
                            | Phase::AtFarebox
                            | Phase::ToFarebox
                            | Phase::AwaitingTicket
                    )
            });
        if !open || busy {
            return false;
        }
        self.release_place(i, c);
        self.route_inside(i, c, farebox);
        let r = &mut self.riders[i];
        r.plan.phase = Phase::ToFarebox;
        r.plan.ticket.returns_at = None;
        self.moving(i);
        true
    }

    pub(crate) fn go_to_farebox(&mut self, i: usize, c: usize, dt: f32) {
        let pace = self.riders[i].person.body.pace * 0.7;
        if !self.walk(i, pace, dt) {
            return;
        }
        let clock = self.clock;
        let e = &mut self.riders[i].plan.ticket;
        e.waits = true;
        e.returned = true;
        e.asked = 0;
        e.since = clock;
        e.asks_at = Some(clock + 0.2);
        e.until = clock + 25.0;
        self.riders[i].facing = -std::f32::consts::FRAC_PI_2;
        self.leave_farebox(i, c);
    }

    /// Keeps a waiting rider at the farebox for the next moment, because a
    /// ticket is on the way, and turns the rider a little more toward the
    /// printer.
    pub fn hold_for_ticket(&mut self, rider: RiderId, printer: Vec3) {
        let stays = self.clock + 0.5;
        let Some(r) = self.riders.iter_mut().find(|r| r.id == rider) else {
            return;
        };
        r.plan.ticket.stays = Some(stays);
        if let Place::Aboard { pos, .. } = r.place
            && r.plan.phase == Phase::AwaitingTicket
            && !r.person.wheeled()
        {
            let toward = Vec2::from_angle(r.facing).angle_to((printer - pos).truncate());
            r.facing += toward * TURNS;
        }
    }

    /// Has a waiting rider reach for the ticket at the printer.  The ticket
    /// is off the printer after [`GRABS`] seconds.
    pub fn reach_for_ticket(&mut self, rider: RiderId) {
        let waits = |r: &Rider| r.id == rider && r.plan.phase == Phase::AwaitingTicket;
        if let Some(i) = self.riders.iter().position(waits) {
            self.set_activity(i, ActivityKind::TakeTicket, Some(TAKES));
        }
    }

    /// The rider took tickets off the printer, and looks at them.
    pub(crate) fn receive_tickets(&mut self, i: usize, ticket: Ticket, count: u8) {
        if self.riders[i].plan.phase != Phase::AwaitingTicket {
            return;
        }
        let e = self.riders[i].plan.ticket;
        let Some((due, n)) = e.due else { return };
        let p = &self.riders[i].person;
        let t = p.personality;
        let fit = ticket.fit(due);
        let blind = matches!(p.vision, Vision::Blind { .. });
        let sees = if blind {
            0.1
        } else {
            0.45 + 0.55 * t.attention
        };
        if fit == Fit::Wrong && e.wants && e.paid && self.roll(i, sees) {
            self.emit(i, EventKind::TicketReturned { ticket, count });
            self.say(i, Act::WrongTicket(due), None);
            self.feel(i, Cause::WrongTicket, Emotion::Confused, 0.1);
            let k = 0.06 + 0.16 * (1.0 - t.patience);
            self.feel(i, Cause::WrongTicket, Emotion::Frustrated, k);
            let clock = self.clock;
            let e = &mut self.riders[i].plan.ticket;
            e.asked = e.asked.max(1);
            e.asks_at = Some(clock + 12.0);
            e.until = e.until.max(clock + 18.0);
            return;
        }
        let had = e.held.map_or(0, |h| h.1);
        let mut kept = count;
        if had + count > n {
            let extra = had + count - n;
            if self.roll(i, 0.25 + 0.7 * t.kindness) {
                kept = count - extra;
                self.say(i, Act::TooManyTickets, None);
                self.emit(
                    i,
                    EventKind::TicketReturned {
                        ticket,
                        count: extra,
                    },
                );
            }
        }
        self.emit(
            i,
            EventKind::TicketTaken {
                ticket,
                count: kept,
                fit,
                paid: e.paid,
            },
        );
        let clock = self.clock;
        let worst = e
            .held
            .map(|h| h.0)
            .filter(|h| h.fit(due) == Fit::Wrong)
            .unwrap_or(ticket);
        let e = &mut self.riders[i].plan.ticket;
        e.held = Some((worst, had + kept));
        if had + count < n {
            e.asked = e.asked.max(1);
            e.asks_at = Some(clock + 12.0);
            e.until = e.until.max(clock + 18.0);
            self.say(i, Act::TooFewTickets, None);
            return;
        }
        e.waits = false;
        let (asked, wants, paid) = (e.asked, e.wants, e.paid);
        self.riders[i].plan.phase = Phase::AtFarebox;
        if self.riders[i].activity.kind != ActivityKind::TakeTicket {
            self.set_activity(i, ActivityKind::TakeTicket, Some(TAKES));
        }
        self.riders[i].plan.timer = (TAKES - self.riders[i].activity.elapsed).max(0.0);
        if !paid {
            self.feel(i, Cause::GotTicket, Emotion::Grateful, 0.3);
        } else if wants {
            self.feel(i, Cause::GotTicket, Emotion::Calm, 0.05);
            if asked > 1 {
                self.feel(i, Cause::GotTicket, Emotion::Relieved, 0.12);
            }
        }
        if fit == Fit::Better && self.roll(i, 0.3 * t.kindness) {
            self.say(i, Act::BetterTicket, None);
        } else if self.roll(i, 0.25 + 0.4 * t.kindness) {
            self.say(i, Act::ThankForTicket, None);
        }
    }

    /// The operator explains why no ticket comes.
    pub(crate) fn go_without_ticket(&mut self, i: usize, reason: NoTicket) {
        if self.riders[i].plan.phase != Phase::AwaitingTicket {
            return;
        }
        let e = &mut self.riders[i].plan.ticket;
        e.waits = false;
        e.excused = true;
        let (wants, paid) = (e.wants, e.paid);
        self.riders[i].plan.phase = Phase::AtFarebox;
        self.riders[i].plan.timer = 1.0;
        self.set_activity(i, ActivityKind::TalkToOperator, Some(1.0));
        match reason {
            NoTicket::NotPaid if paid => {
                self.feel(i, Cause::NoTicket, Emotion::Angry, 0.3);
                self.say(i, Act::ButIPaid, None);
            }
            NoTicket::NotPaid => {
                self.feel(i, Cause::NoTicket, Emotion::Embarrassed, 0.1);
                self.say(i, Act::NoTicketFine, None);
            }
            NoTicket::PrinterDown => {
                if wants {
                    self.feel(i, Cause::NoTicket, Emotion::Frustrated, 0.1);
                }
                self.say(i, Act::NoTicketFine, None);
            }
        }
    }

    /// Getting off for another bus without a good ticket.
    pub(crate) fn miss_ticket(&mut self, i: usize) {
        let r = &self.riders[i];
        if !r.plan.ticket.lacks() || r.journey.transfer.is_none() {
            return;
        }
        let k = if r.plan.ticket.excused { 0.1 } else { 0.35 };
        self.feel(i, Cause::PaysAgain, Emotion::Frustrated, k);
        if !self.riders[i].plan.ticket.excused && self.roll(i, 0.03) {
            self.emit(
                i,
                EventKind::Complaint {
                    topic: Topic::Fare,
                    severity: 0.55,
                },
            );
        }
    }
}
