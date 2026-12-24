//! Tickets from the bus printer, for the tally and for coaching.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::debrief::TicketTally;
use crate::rules::Facts;

/// What became of a ticket, or of a customer who may want one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TicketEvent {
    /// Asked aloud, after paying.
    Requested,
    /// Chose to ride without a ticket.
    Declined,
    /// A customer took tickets off the printer.
    Taken {
        count: u8,
        /// The kind matches the fare.
        right: bool,
        paid: bool,
    },
    /// Came back from a customer, or never found one, and went into the
    /// farebox.
    Voided { count: u8 },
    /// Paid, and rides on without the ticket which the customer waited for.
    Forgotten,
    /// The operator explained that the printer is down.
    Excused,
    /// Someone who paid keeps the test ticket, because the printer failed.
    TestTicket,
}

#[derive(Default)]
pub(crate) struct Tickets {
    /// Customers with a request in the air.
    asked: BTreeSet<u64>,
    refused: u32,
    unpaid: u32,
    wrong: u32,
    any: bool,
}

impl Tickets {
    pub fn record(&mut self, rider: u64, event: TicketEvent, tally: &mut TicketTally) {
        self.any = true;
        match event {
            TicketEvent::Requested => {
                tally.requested += 1;
                self.asked.insert(rider);
            }
            TicketEvent::Declined => tally.declined += 1,
            TicketEvent::Taken { count, right, paid } => {
                tally.taken += u32::from(count);
                self.asked.remove(&rider);
                self.wrong += u32::from(paid && !right);
                self.unpaid += u32::from(!paid);
            }
            TicketEvent::Voided { count } => tally.voided += u32::from(count),
            TicketEvent::Forgotten => {
                tally.forgotten += 1;
                self.refused += u32::from(self.asked.remove(&rider));
            }
            TicketEvent::Excused => {
                self.asked.remove(&rider);
            }
            TicketEvent::TestTicket => {
                tally.taken += 1;
                self.asked.remove(&rider);
            }
        }
    }

    /// Facts on leaving a stop where somebody dealt with tickets.
    pub fn leave(&mut self) -> Option<Facts> {
        let t = std::mem::take(self);
        t.any.then(|| {
            Facts::new()
                .number("ticket_requests_forgotten", f64::from(t.refused))
                .number("tickets_without_fare", f64::from(t.unpaid))
                .number("tickets_of_wrong_kind", f64::from(t.wrong))
        })
    }
}
