//! Bags in a coach's bays: who waits, how the operator works, and how long.

use std::collections::BTreeMap;

use crate::input::RiderEventKind;
use crate::rules::Facts;

#[derive(Default)]
pub(crate) struct Baggage {
    /// Bags to load or return, by customer.
    waiting: BTreeMap<u64, Request>,
    requests: u32,
    open: bool,
    /// The bays opened at the current stop.
    used: bool,
    checked: bool,
    visit: Visit,
    /// Bags in the bays whose owners have left.
    forgotten: u32,
    /// The bays carried bags since the operator last emptied them.
    carried: bool,
    /// The trip whose bags are in hand.
    pub trip: usize,
}

/// What happened to bags at the current stop.
#[derive(Default)]
struct Visit {
    door_open: u32,
    out_of_turn: u32,
    moved_aside: u32,
    boarded: u32,
    seatless: u32,
}

struct Request {
    bags: u32,
    /// Whether a bag stands ready beside the bay.
    ready: bool,
    loads: bool,
    turn: u32,
}

/// Something a bag did, for the tally.
pub(crate) enum Moved {
    Loaded,
    Returned,
}

impl Baggage {
    /// `entrance` tells whether the front door stands open.
    pub fn rider(&mut self, rider: u64, kind: &RiderEventKind, entrance: bool) -> Option<Moved> {
        use RiderEventKind as K;
        match *kind {
            K::BagStowRequested { bags } => self.request(rider, bags, true),
            K::BagRetrievalRequested { bags } => self.request(rider, bags, false),
            K::BagSetDown => {
                if let Some(r) = self.waiting.get_mut(&rider) {
                    r.ready = true;
                }
            }
            K::BagStowed { seat } => {
                self.visit.door_open += u32::from(entrance);
                self.visit.seatless += u32::from(!seat);
                let turn = self.waiting.get(&rider).map(|r| r.turn);
                let earlier = |r: &Request| r.ready && turn.is_some_and(|t| r.turn < t);
                self.visit.out_of_turn += u32::from(self.waiting.values().any(earlier));
                self.finish_one(rider);
                self.carried = true;
                return Some(Moved::Loaded);
            }
            K::BagSetOut { claimed } => {
                self.visit.door_open += u32::from(entrance);
                self.visit.moved_aside += u32::from(!claimed);
            }
            K::BagRetrieved => {
                self.finish_one(rider);
                return Some(Moved::Returned);
            }
            K::BagRefused => {
                self.waiting.remove(&rider);
            }
            K::Boarded => self.visit.boarded += u32::from(self.open),
            K::BagForgotten => self.forgotten += 1,
            _ => {}
        }
        None
    }

    fn request(&mut self, rider: u64, bags: u8, loads: bool) {
        self.requests += 1;
        let request = Request {
            bags: bags.into(),
            ready: false,
            loads,
            turn: self.requests,
        };
        self.waiting.insert(rider, request);
    }

    fn finish_one(&mut self, rider: u64) {
        if let Some(r) = self.waiting.get_mut(&rider) {
            r.bags = r.bags.saturating_sub(1);
            if r.bags == 0 {
                self.waiting.remove(&rider);
            }
        }
    }

    pub fn doors(&mut self, open: bool) {
        if open {
            self.used = true;
            self.checked = false;
        }
        self.open = open;
    }

    /// Returns how many forgotten bags turned up.
    pub fn check(&mut self) -> u32 {
        self.checked = !self.open;
        self.carried = false;
        std::mem::take(&mut self.forgotten)
    }

    /// The operator looked along the bays on the way back to the seat.
    pub fn glance(&mut self) {
        self.checked |= !self.open;
    }

    pub fn busy(&self) -> bool {
        self.open || !self.waiting.is_empty()
    }

    pub fn open(&self) -> bool {
        self.open
    }

    /// Bags to load, and bags to return.
    pub fn work(&self) -> (u32, u32) {
        let sum = |loads| {
            let same = self.waiting.values().filter(|r| r.loads == loads);
            same.map(|r| r.bags).sum()
        };
        (sum(true), sum(false))
    }

    /// Bags rode along, and nobody has checked the bays since.
    pub fn unchecked(&self) -> bool {
        self.carried
    }

    /// Facts on leaving a stop, when somebody used or wanted the bays.
    /// `exempt` marks stops whose signs keep luggage out of the bays.
    pub fn leave(&mut self, exempt: bool) -> Option<Facts> {
        let v = std::mem::take(&mut self.visit);
        let facts = (self.used || !self.waiting.is_empty()).then(|| {
            Facts::new()
                .number("customers_waiting_at_bay", self.waiting.len() as f64)
                .bool("bays_checked", self.checked)
                .number("bags_with_entrance_open", f64::from(v.door_open))
                .number("bags_out_of_turn", f64::from(v.out_of_turn))
                .number("bags_moved_aside", f64::from(v.moved_aside))
                .number("boarded_with_bay_open", f64::from(v.boarded))
                .number("bags_without_seat", f64::from(v.seatless))
                .bool("exempt_stop_bays_used", exempt && self.used)
        });
        self.waiting.clear();
        self.used = false;
        self.checked = false;
        facts
    }
}
