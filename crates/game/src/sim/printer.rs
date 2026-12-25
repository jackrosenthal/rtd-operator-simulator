//! The ticket printer on the dash: from a touch of the terminal to the ticket
//! which a customer takes off the printer, and the paper.

use rtd_ops::dispatch::{Message, Topic};
use rtd_ops::incidents::{Equipment, Incident};
use rtd_ops::input::{Action, Event, RiderEvent, RiderEventKind};
use rtd_ops::output::NoticeKind;
use rtd_ops::tickets::TicketEvent;
use rtd_passengers::{
    Awaiting, EventKind, Fit, GRABS, NoTicket, OperatorAction, RiderId, TAKES, Ticket,
};

use super::{PLAYER, Sim, TICK_DT};

/// Tickets on a full roll, and the last ones, with a gray stripe on the back.
const ROLL: u16 = 700;
const STRIPE: u16 = 28;
/// Seconds before the first ticket moves, and for each ticket.  Assumed.
const WAKES: f64 = 0.5;
const PRINTS: f64 = 1.1;
/// Seconds in which the lid opens after the terminal unlocks the box.
const UNLOCKED: f64 = 30.0;
/// Meters per second at which a ticket that nobody took goes into the farebox.
const LEAVING: f64 = 1.5;
/// Seconds until a lost printer answers again, and until a street supervisor
/// brings a roll.  Assumed.
const OFFLINE: f64 = 1500.0;
const SUPPLY: f64 = 900.0;

/// Item of the pre-trip inspection.
const TEST: &str = "test-ticket";

/// One kind of ticket, and how many.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Batch {
    pub ticket: Ticket,
    pub count: u8,
}

#[derive(Clone, Copy, Debug)]
struct Job {
    /// Tickets still to come out.
    batch: Batch,
    /// Seconds until the next one is out.
    next: f64,
}

/// A customer's hand at the printer.
#[derive(Clone, Copy, Debug)]
struct Take {
    age: f64,
    grabbed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Jam,
    /// The terminal lost the printer.
    Offline,
}

/// Steps to change the roll, in the order of the Operators Guide, A74.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Change {
    /// The lid opens within 30 seconds.
    Unlocked,
    Open,
    /// The spindle is in the new roll.
    Loaded,
    /// The paper feeds from the bottom.
    Fed,
    /// An inch hangs over the edge, under the arrows of the guides.
    Guided,
}

impl Change {
    /// What the operator does next, and the seconds which that takes.
    pub fn next(self) -> (&'static str, f64) {
        match self {
            Self::Unlocked => ("Press the button on top, and lift the lid", 1.5),
            Self::Open => ("Move the spindle into the new roll", 4.0),
            Self::Loaded => ("Set the roll in, with the paper from the bottom", 3.0),
            Self::Fed => ("Pull an inch of paper under the white arrows", 2.0),
            Self::Guided => ("Close the lid gently", 1.5),
        }
    }
}

/// The ticket printed at the pre-trip inspection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TestTicket {
    #[default]
    Missing,
    Kept,
    Given,
}

pub struct Printer {
    /// Tickets left on the roll.
    pub paper: u16,
    pub spare: bool,
    pub fault: Option<Fault>,
    job: Option<Job>,
    /// Printed, and still at the slot.
    pub slot: Option<Batch>,
    take: Option<Take>,
    /// Off the printer, with more for the same customer to come.
    taken: Option<(RiderId, Batch)>,
    /// Back from a customer, until the operator cancels the ticket.
    pub returned: Option<Batch>,
    pub change: Option<Change>,
    /// Time at which the box locks again, or the current step ends.
    until: f64,
    working: bool,
    pub test: TestTicket,
    /// The rider whom the helper serves, and when the helper touches the
    /// screen.
    helps: Option<(RiderId, f64)>,
    /// Told dispatch about the fault.
    reported: bool,
    /// When a street supervisor brings another roll.
    supply: Option<f64>,
    /// When the terminal finds the printer again.
    back: f64,
    /// Decides which touches of Realign Paper free a jam.
    luck: u64,
    /// What the helper printed last, for the terminal to show.
    pub helped: Option<Batch>,
    pub record: Record,
}

/// What went through the printer.
#[derive(Clone, Copy, Debug, Default)]
pub struct Record {
    pub printed: u32,
    pub taken: u32,
    pub voided: u32,
    pub requested: u32,
    pub declined: u32,
    pub forgotten: u32,
    pub returned: u32,
    /// Riders who paid with cash, a ticket, or a coupon.
    pub payers: u32,
    /// Seconds riders stood at the farebox for tickets.
    pub waits: f64,
}

impl Printer {
    pub fn new(seed: u64, begun: bool) -> Self {
        // Rolls run from full to nearly empty at the start of a shift.
        let used = (seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) % u64::from(ROLL - 5);
        Self {
            paper: ROLL - used as u16,
            spare: true,
            fault: None,
            job: None,
            slot: None,
            take: None,
            taken: None,
            returned: None,
            change: None,
            until: 0.0,
            working: false,
            test: if begun {
                TestTicket::Kept
            } else {
                TestTicket::Missing
            },
            helps: None,
            reported: false,
            supply: None,
            back: 0.0,
            luck: seed.wrapping_mul(0xD134_2543_DE82_EF95) >> 20,
            helped: None,
            record: Record::default(),
        }
    }

    /// Another bus brings a printer which works.
    pub fn renew(&mut self) {
        self.fault = None;
        self.job = None;
        self.reported = false;
        self.supply = None;
    }

    fn test(&mut self) {
        if self.works() {
            self.paper -= 1;
            self.record.printed += 1;
            self.test = TestTicket::Kept;
        }
    }

    pub fn low(&self) -> bool {
        self.paper <= STRIPE
    }

    /// Whether the terminal would print.
    pub fn works(&self) -> bool {
        self.fault.is_none() && self.paper > 0 && self.change.is_none()
    }

    /// Whether the lid stands open.
    pub fn opened(&self) -> bool {
        self.change.is_some_and(|c| c > Change::Unlocked)
    }

    pub fn reported(&self) -> bool {
        self.reported
    }

    /// Whether tickets are on the way to a customer.
    pub fn busy(&self) -> bool {
        self.job.is_some() || self.take.is_some() || self.taken.is_some()
    }

    /// How far the paper is out of the slot, from 0 to 1.
    pub fn paper_out(&self) -> f32 {
        match (self.slot, self.job) {
            (Some(_), _) => 1.0,
            // Prints first, and then feeds.
            (None, Some(j)) => (1.0 - j.next / (0.55 * PRINTS)).clamp(0.0, 1.0) as f32,
            _ => 0.0,
        }
    }

    /// The kind at the slot.
    pub fn shows(&self) -> Option<Ticket> {
        self.slot.or(self.job.map(|j| j.batch)).map(|b| b.ticket)
    }

    /// Takes back every ticket which no customer holds.
    fn clear(&mut self) -> u8 {
        let job = self.job.take().map(|j| j.batch);
        [job, self.slot.take(), self.returned.take()]
            .iter()
            .flatten()
            .map(|b| b.count)
            .sum()
    }

    /// Unlocks the box from the terminal's Printer screen.
    pub fn unlock(&mut self, time: f64) {
        if self.change.is_none() {
            self.change = Some(Change::Unlocked);
            self.until = time + UNLOCKED;
            self.working = false;
        }
    }

    /// Feeds the paper again, which frees some jams.
    pub fn realign(&mut self) {
        if self.fault == Some(Fault::Jam) {
            if self.luck.is_multiple_of(3) {
                self.fault = None;
            }
            self.luck /= 3;
        }
    }

    /// Seconds left to open the lid.
    pub fn locks_in(&self, time: f64) -> Option<f64> {
        (self.change == Some(Change::Unlocked) && !self.working).then_some(self.until - time)
    }

    /// Whether a step of the change is under way.
    pub fn at_work(&self) -> bool {
        self.working
    }

    /// Begins the next step of the roll change.
    pub fn go_on(&mut self, time: f64) {
        if let Some(c) = self.change.filter(|_| !self.working) {
            self.working = true;
            self.until = time + c.next().1;
        }
    }

    /// Closes the lid early.  The paper may then miss the guides.
    pub fn close(&mut self) {
        match self.change.take() {
            Some(Change::Loaded | Change::Fed) => {
                self.finish_change();
                self.fault = Some(Fault::Jam);
            }
            Some(Change::Guided) => self.finish_change(),
            _ => {}
        }
        self.working = false;
    }

    fn finish_change(&mut self) {
        self.change = None;
        if self.spare && self.paper < ROLL / 2 {
            self.spare = false;
            // The straight-edge stub uses one.
            self.paper = ROLL - 1;
        }
        if self.fault == Some(Fault::Jam) {
            self.fault = None;
        }
    }

    fn step_change(&mut self, time: f64) {
        let Some(c) = self.change else { return };
        if time < self.until {
            return;
        }
        if !self.working {
            if c == Change::Unlocked {
                self.change = None;
            }
            return;
        }
        self.working = false;
        self.change = match c {
            Change::Unlocked => Some(Change::Open),
            Change::Open => Some(Change::Loaded),
            Change::Loaded => Some(Change::Fed),
            Change::Fed => Some(Change::Guided),
            Change::Guided => {
                self.finish_change();
                None
            }
        };
    }
}

impl Sim {
    /// The bus has a printer and customers who pay.
    pub fn prints_tickets(&self) -> bool {
        !self.rail() && !self.free_ride()
    }

    fn free_ride(&self) -> bool {
        self.trip_plan()
            .is_some_and(|t| t.class == rtd_ops::plan::ServiceClass::Free)
    }

    /// Prints what the operator touched on the terminal.
    pub fn print(&mut self, ticket: Ticket, count: u8) {
        let p = &mut self.printer;
        if !p.works() {
            return;
        }
        let count = u16::from(count).min(p.paper) as u8;
        p.paper -= u16::from(count);
        p.record.printed += u32::from(count);
        let same = |b: Batch| b.ticket == ticket;
        // Another kind sends the earlier tickets to the farebox.
        let stale = p.returned.is_some()
            || p.slot.is_some_and(|b| !same(b))
            || p.job.is_some_and(|j| !same(j.batch));
        let old = if stale { p.clear() } else { 0 };
        match &mut p.job {
            Some(j) => j.batch.count += count,
            None => {
                p.job = Some(Job {
                    batch: Batch { ticket, count },
                    next: WAKES + PRINTS,
                });
            }
        }
        if old > 0 {
            self.void(old);
        }
    }

    /// The test ticket of the pre-trip inspection.
    pub fn print_test(&mut self) {
        if self.ops.status().phase == rtd_ops::output::Phase::PreTrip {
            self.act(Action::Inspect(TEST.into()));
        } else {
            self.printer.test();
        }
    }

    /// The printer's part in an action of the operator.
    pub(super) fn print_for(&mut self, action: &Action) {
        if !self.prints_tickets() {
            return;
        }
        match action {
            Action::Inspect(id) if id == TEST => self.printer.test(),
            // The form comes with the offer of a 3-hour pass.
            Action::GivePassUpForm(_) if self.printer.works() => {
                self.printer.paper -= 1;
                self.printer.record.printed += 1;
                self.printer.record.taken += 1;
            }
            _ => {}
        }
    }

    /// Cancels the last tickets, which go into the farebox when they are still
    /// here.
    pub fn cancel_tickets(&mut self) {
        let count = self.printer.clear();
        if count > 0 {
            self.void(count);
        }
    }

    fn void(&mut self, count: u8) {
        self.printer.record.voided += u32::from(count);
        self.ticket_event(0, TicketEvent::Voided { count });
    }

    fn ticket_event(&mut self, rider: u64, event: TicketEvent) {
        self.events.push(Event::Rider(RiderEvent {
            rider,
            kind: RiderEventKind::Ticket(event),
        }));
    }

    /// Tells the rider at the farebox that no ticket comes.  Someone who paid
    /// before the printer failed gets the test ticket.
    pub fn no_ticket(&mut self) {
        let Some(a) = self.riders.awaiting_ticket(PLAYER) else {
            return;
        };
        let rider = a.rider;
        if !a.paid {
            let reason = NoTicket::NotPaid;
            self.talk(OperatorAction::DenyTicket { rider, reason });
        } else if self.printer.test == TestTicket::Kept && !self.printer.works() {
            self.printer.test = TestTicket::Given;
            let (ticket, count) = (Ticket::Test, a.count);
            self.talk(OperatorAction::IssueTickets {
                rider,
                ticket,
                count,
            });
        } else {
            let reason = if self.printer.works() {
                NoTicket::NotPaid
            } else {
                NoTicket::PrinterDown
            };
            self.talk(OperatorAction::DenyTicket { rider, reason });
            if reason == NoTicket::PrinterDown {
                self.ticket_event(rider.0, TicketEvent::Excused);
            }
        }
    }

    pub(super) fn step_printer(&mut self) {
        if !self.prints_tickets() {
            return;
        }
        let time = self.time;
        self.record_tickets();
        self.printer.step_change(time);
        let p = &mut self.printer;
        for n in self.notices.iter().rev() {
            if n.time < time - 2.0 * TICK_DT {
                break;
            }
            let fault = match n.kind {
                NoticeKind::Incident(Incident::Equipment(Equipment::PrinterJam)) => Fault::Jam,
                NoticeKind::Incident(Incident::Equipment(Equipment::PrinterOffline)) => {
                    Fault::Offline
                }
                _ => continue,
            };
            p.fault = Some(fault);
            p.job = None;
            p.back = time + OFFLINE;
        }
        if p.fault == Some(Fault::Offline) && time > p.back {
            p.fault = None;
        }
        if p.supply.is_some_and(|t| time > t) {
            p.supply = None;
            p.spare = true;
        }
        let waiting = self.riders.awaiting_ticket(PLAYER);
        self.feed();
        self.serve(waiting);
        if waiting.is_none() && self.speed().abs() > LEAVING {
            let b = self.printer.slot.take();
            let old = b.or(self.printer.returned.take());
            if let Some(b) = old {
                self.void(b.count);
            }
        }
        if self.automatic_tickets || self.autopilot.is_some() {
            self.help_print(waiting);
        }
    }

    /// Moves the paper.
    fn feed(&mut self) {
        let p = &mut self.printer;
        let Some(j) = &mut p.job else { return };
        j.next -= TICK_DT;
        if j.next > 0.0 {
            return;
        }
        j.next += PRINTS;
        j.batch.count -= 1;
        let ticket = j.batch.ticket;
        p.slot.get_or_insert(Batch { ticket, count: 0 }).count += 1;
        if j.batch.count == 0 {
            p.job = None;
        }
    }

    /// The customer at the farebox takes each ticket off the printer.
    fn serve(&mut self, waiting: Option<Awaiting>) {
        let p = &mut self.printer;
        let Some(a) = waiting else {
            p.take = None;
            p.taken = None;
            return;
        };
        if (p.slot.is_some() || p.busy())
            && let Some(at) = self.cabins[0].printer
        {
            self.riders.hold_for_ticket(a.rider, at);
        }
        if let Some(t) = &mut p.take {
            t.age += TICK_DT;
            let grabs = !t.grabbed && t.age >= f64::from(GRABS);
            t.grabbed |= grabs;
            if t.age >= f64::from(TAKES) {
                p.take = None;
            }
            if grabs && let Some(b) = p.slot.take() {
                let had = p.taken.filter(|t| t.1.ticket == b.ticket);
                let count = b.count + had.map_or(0, |t| t.1.count);
                p.taken = Some((a.rider, Batch { count, ..b }));
            }
        }
        if p.take.is_none() && p.slot.is_some() {
            p.take = Some(Take {
                age: 0.0,
                grabbed: false,
            });
            self.riders.reach_for_ticket(a.rider);
        }
        // Customers look at their tickets once no more come.
        let more = |b: Option<Batch>, t: Ticket| b.is_some_and(|b| b.ticket == t);
        let (job, slot) = (p.job.map(|j| j.batch), p.slot);
        let done = |t: &mut (RiderId, Batch)| !more(job, t.1.ticket) && !more(slot, t.1.ticket);
        if let Some((rider, Batch { ticket, count })) = p.taken.take_if(done) {
            let action = OperatorAction::IssueTickets {
                rider,
                ticket,
                count,
            };
            self.riders.act(PLAYER, action);
        }
    }

    /// Keeps the books on what riders did about tickets in the last tick.
    fn record_tickets(&mut self) {
        let heard = std::mem::take(&mut self.heard);
        for e in &heard {
            let r = &mut self.printer.record;
            let id = e.rider.0;
            match e.kind {
                EventKind::CashInserted { .. } | EventKind::TicketInserted { .. } => r.payers += 1,
                EventKind::TicketRequested { .. } => {
                    r.requested += 1;
                    let paid = self
                        .riders
                        .awaiting_ticket(PLAYER)
                        .is_none_or(|a| a.rider != e.rider || a.paid);
                    if paid {
                        self.ticket_event(id, TicketEvent::Requested);
                    }
                }
                EventKind::TicketDeclined { .. } => {
                    r.declined += 1;
                    self.ticket_event(id, TicketEvent::Declined);
                }
                EventKind::TicketTaken {
                    ticket,
                    count,
                    fit,
                    paid,
                } => {
                    r.taken += u32::from(count);
                    let event = if ticket == Ticket::Test {
                        TicketEvent::TestTicket
                    } else {
                        TicketEvent::Taken {
                            count,
                            right: fit == Fit::Right,
                            paid,
                        }
                    };
                    self.ticket_event(id, event);
                }
                EventKind::TicketReturned { ticket, count } => {
                    r.returned += u32::from(count);
                    let more = self.printer.returned.map_or(0, |b| b.count);
                    let count = count + more;
                    self.printer.returned = Some(Batch { ticket, count });
                }
                EventKind::TicketForgotten { .. } => {
                    r.forgotten += 1;
                    self.ticket_event(id, TicketEvent::Forgotten);
                }
                _ => {}
            }
        }
        self.heard = heard;
        if self.riders.awaiting_ticket(PLAYER).is_some() {
            self.printer.record.waits += TICK_DT;
        }
    }

    /// An operator who works the printer without the player, and takes as
    /// long as a person.
    fn help_print(&mut self, waiting: Option<Awaiting>) {
        let time = self.time;
        self.tend_paper();
        let Some(a) = waiting else {
            self.printer.helps = None;
            return;
        };
        if self.printer.busy() || self.printer.slot.is_some() || self.foot.is_some() {
            return;
        }
        if self.printer.returned.is_some() {
            self.cancel_tickets();
        }
        match self.printer.helps {
            Some((r, at)) if r == a.rider => {
                if time < at {
                    return;
                }
                self.printer.helps = Some((a.rider, time + 6.0));
                if !a.paid || !self.printer.works() {
                    self.no_ticket();
                } else {
                    let (ticket, count) = (a.ticket, a.count);
                    self.print(ticket, count);
                    self.printer.helped = Some(Batch { ticket, count });
                }
            }
            _ => {
                // A glance at the farebox and at the rider, and four touches.
                let looks = if a.asked { 2.2 } else { 2.8 };
                self.printer.helps = Some((a.rider, time + looks));
            }
        }
    }

    /// Calls dispatch about the printer, or for paper.
    pub fn report_printer(&mut self) {
        let p = &mut self.printer;
        p.reported = true;
        if !p.spare && p.supply.is_none() {
            p.supply = Some(self.time + SUPPLY);
        }
        self.act(Action::Send(Message::RequestToTalk(Some(Topic::Printer))));
    }

    /// Changes the roll, frees jams, and calls dispatch.
    fn tend_paper(&mut self) {
        let time = self.time;
        let stands = self.speed().abs() < 0.05 && self.controls.parking_brake;
        let p = &mut self.printer;
        let lacks = p.fault.is_some() || p.low() && !p.spare;
        if !lacks {
            p.reported = false;
        } else if !p.reported {
            self.report_printer();
            return;
        }
        let p = &mut self.printer;
        let needs = p.fault == Some(Fault::Jam) || p.low() && p.spare;
        if p.change.is_some() {
            p.go_on(time);
        } else if needs && stands && !p.busy() {
            p.unlock(time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opens the box, and works through `steps` of the roll change.
    fn change(p: &mut Printer, steps: usize) -> f64 {
        let mut time = 0.0;
        p.unlock(time);
        for _ in 0..steps {
            p.go_on(time);
            time += 10.0;
            p.step_change(time);
        }
        time
    }

    fn printer(paper: u16) -> Printer {
        let mut p = Printer::new(1, true);
        p.paper = paper;
        p
    }

    #[test]
    fn a_new_roll_needs_every_step() {
        let mut p = printer(5);
        change(&mut p, 4);
        assert!(p.opened() && !p.works());
        p.go_on(50.0);
        p.step_change(60.0);
        assert!(p.works() && !p.low() && !p.spare);
        // Without a spare, the old roll goes back in.
        p.paper = 5;
        change(&mut p, 5);
        assert_eq!(p.paper, 5);
    }

    #[test]
    fn the_box_locks_again_unless_somebody_opens_the_lid() {
        let mut p = printer(5);
        p.unlock(0.0);
        p.step_change(UNLOCKED + 1.0);
        assert!(p.change.is_none() && p.paper == 5);
    }

    #[test]
    fn paper_beside_the_guides_jams_until_realigned() {
        let mut p = printer(5);
        change(&mut p, 2);
        p.close();
        assert_eq!(p.fault, Some(Fault::Jam));
        for _ in 0..40 {
            p.realign();
        }
        assert!(p.works());
    }
}
