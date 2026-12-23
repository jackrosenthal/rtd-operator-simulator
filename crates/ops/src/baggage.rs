//! Bags in a coach's bays: who waits, who helped, and how long.

use std::collections::BTreeMap;

use crate::input::RiderEventKind;
use crate::rules::Facts;

#[derive(Default)]
pub(crate) struct Baggage {
    /// Bags to load or return, by customer.
    waiting: BTreeMap<u64, (u32, Need)>,
    open: bool,
    /// The bays opened at the current stop.
    used: bool,
    checked: bool,
    without_help: u32,
    /// Bags in the bays whose owners have left.
    forgotten: u32,
    /// The bays carried bags since the operator last emptied them.
    carried: bool,
    /// The trip whose bags are in hand, and whether the route is SkyRide.
    pub trip: usize,
    pub airport: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Need {
    Load,
    Return,
}

/// Something a bag did, for the tally.
pub(crate) enum Moved {
    Loaded,
    Returned,
}

impl Baggage {
    pub fn rider(&mut self, rider: u64, kind: &RiderEventKind) -> Option<Moved> {
        use RiderEventKind as K;
        match *kind {
            K::BagStowRequested { bags } => {
                self.waiting.insert(rider, (bags.into(), Need::Load));
            }
            K::BagRetrievalRequested { bags } => {
                self.waiting.insert(rider, (bags.into(), Need::Return));
            }
            K::BagStowed { by_operator } => {
                self.finish_one(rider, by_operator);
                self.carried = true;
                return Some(Moved::Loaded);
            }
            K::BagRetrieved { by_operator } => {
                self.finish_one(rider, by_operator);
                return Some(Moved::Returned);
            }
            K::BagForgotten => self.forgotten += 1,
            _ => {}
        }
        None
    }

    fn finish_one(&mut self, rider: u64, by_operator: bool) {
        self.without_help += u32::from(!by_operator);
        if let Some((left, _)) = self.waiting.get_mut(&rider) {
            *left = left.saturating_sub(1);
            if *left == 0 {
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
        let sum = |need| {
            self.waiting
                .values()
                .filter(|w| w.1 == need)
                .map(|w| w.0)
                .sum()
        };
        (sum(Need::Load), sum(Need::Return))
    }

    /// Bags rode along, and nobody has checked the bays since.
    pub fn unchecked(&self) -> bool {
        self.carried
    }

    /// Facts on leaving a stop, when somebody used or wanted the bays.
    pub fn leave(&mut self) -> Option<Facts> {
        let facts = (self.used || !self.waiting.is_empty()).then(|| {
            Facts::new()
                .number("customers_waiting_at_bay", self.waiting.len() as f64)
                .bool("bays_checked", self.checked)
                .number("bags_without_help", f64::from(self.without_help))
                .tag("airport_route", self.airport)
        });
        self.waiting.clear();
        self.used = false;
        self.checked = false;
        self.without_help = 0;
        facts
    }
}
