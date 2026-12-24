//! Fare handling at the farebox.  RTD's policy is to inform, and never to
//! enforce: the operator states the fare once, records Fare Unpaid, and
//! drives on.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::plan::ServiceClass;

const FARES: &str = "service/fares.toml";

/// What a customer does at the farebox or validator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FareEvent {
    Tapped {
        accepted: bool,
    },
    /// Cents inserted so far, and the customer's claim to a discount.
    Cash {
        inserted: u32,
        discount: bool,
    },
    PassShown {
        valid: bool,
    },
    /// Paid in full with a ticket or a coupon in the farebox, or with cash
    /// for the rest of an upgrade.
    Deposited {
        cents: u32,
    },
    /// A 3-hour pass from another trip.  RTD calls the pass a transfer.
    TransferShown {
        expires: f64,
    },
    /// Young riders, and others who ride free.
    RidesFree,
    /// Boards without paying.
    Unpaid,
    /// Argues about the fare.
    Disputes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FareState {
    Paid,
    /// Holds a pass or transfer, or rides free.
    Exempt,
    /// Put in less than the fare.
    Short {
        due: u32,
    },
    Unpaid {
        due: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prices {
    /// Cents for the cheapest pass which covers one trip.
    pub full: u32,
    pub discount: u32,
}

/// Prices by class of service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FareTable {
    pub standard: Prices,
    pub airport: Prices,
}

#[derive(Deserialize)]
struct FareFile {
    products: Vec<Product>,
    enforcement: Enforcement,
}

#[derive(Deserialize)]
struct Product {
    id: String,
    price_cents: u32,
}

#[derive(Deserialize)]
struct Enforcement {
    script: String,
}

fn shipped() -> &'static FareFile {
    static FILE: LazyLock<FareFile> =
        LazyLock::new(|| rtd_core::assets::load(FARES).expect("shipped fares are valid"));
    &FILE
}

impl Default for FareTable {
    fn default() -> Self {
        let price = |id: &str| {
            shipped()
                .products
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.price_cents)
                .expect("shipped fares list the product")
        };
        Self {
            standard: Prices {
                full: price("standard-3-hour"),
                discount: price("discount-3-hour"),
            },
            // Discount passes include the airport.
            airport: Prices {
                full: price("airport-day"),
                discount: price("discount-3-hour"),
            },
        }
    }
}

impl FareTable {
    pub fn due(&self, class: ServiceClass, discount: bool) -> u32 {
        let prices = match class {
            ServiceClass::Free => return 0,
            ServiceClass::Airport => self.airport,
            _ => self.standard,
        };
        if discount {
            prices.discount
        } else {
            prices.full
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Encounter {
    state: FareState,
    disputed: bool,
    requests: u32,
    recorded: bool,
    detained: bool,
    at: f64,
}

/// One unpaid boarding, once the operator has moved on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FareCase {
    pub rider: u64,
    pub requests: u32,
    pub recorded: bool,
    pub detained: bool,
    pub at: f64,
}

/// What the operator may do about a fare.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FarePrompt {
    pub rider: u64,
    pub state: FareState,
    pub disputed: bool,
    /// The words RTD gives, when the operator has yet to state the fare.
    pub script: Option<String>,
    /// Fare Unpaid has yet to be recorded.
    pub record: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Farebox {
    pub table: FareTable,
    open: BTreeMap<u64, Encounter>,
    pub paid: u32,
    pub exempt: u32,
    pub unpaid: u32,
    pub cash_cents: u32,
}

impl Farebox {
    pub fn apply(&mut self, time: f64, class: ServiceClass, rider: u64, event: &FareEvent) {
        if class == ServiceClass::Free {
            return;
        }
        let full = self.table.due(class, false);
        let state = match *event {
            FareEvent::Tapped { accepted: true } => FareState::Paid,
            FareEvent::Cash { inserted, discount } => {
                let due = self.table.due(class, discount);
                self.cash_cents += inserted;
                // Fareboxes give no change.
                if inserted >= due {
                    FareState::Paid
                } else {
                    FareState::Short {
                        due: due - inserted,
                    }
                }
            }
            FareEvent::Deposited { cents } => {
                self.cash_cents += cents;
                FareState::Paid
            }
            FareEvent::PassShown { valid: true } | FareEvent::RidesFree => FareState::Exempt,
            FareEvent::TransferShown { expires } if expires >= time => FareState::Exempt,
            FareEvent::Disputes => {
                if let Some(e) = self.open.get_mut(&rider) {
                    e.disputed = true;
                }
                return;
            }
            _ => FareState::Unpaid { due: full },
        };
        match state {
            FareState::Paid => self.paid += 1,
            FareState::Exempt => self.exempt += 1,
            _ => {
                let entry = self.open.entry(rider).or_insert(Encounter {
                    state,
                    disputed: false,
                    requests: 0,
                    recorded: false,
                    detained: false,
                    at: time,
                });
                entry.state = state;
                return;
            }
        }
        self.open.remove(&rider);
    }

    pub fn state_fare(&mut self, rider: u64) {
        if let Some(e) = self.open.get_mut(&rider) {
            e.requests += 1;
        }
    }

    pub fn detain(&mut self, rider: u64) {
        if let Some(e) = self.open.get_mut(&rider) {
            e.detained = true;
        }
    }

    /// Records message 100 against the earliest unrecorded customer.
    pub fn record_unpaid(&mut self) {
        if let Some(e) = self
            .open
            .values_mut()
            .filter(|e| !e.recorded)
            .min_by(|a, b| a.at.total_cmp(&b.at))
        {
            e.recorded = true;
        }
    }

    pub fn prompts(&self) -> Vec<FarePrompt> {
        self.open
            .iter()
            .map(|(&rider, e)| {
                let (FareState::Short { due } | FareState::Unpaid { due }) = e.state else {
                    unreachable!("only unpaid fares stay open")
                };
                let fare = format!("${}.{:02}", due / 100, due % 100);
                FarePrompt {
                    rider,
                    state: e.state,
                    disputed: e.disputed,
                    script: match e.requests {
                        0 => Some(format!("The fare is {fare}.")),
                        1 => Some(shipped().enforcement.script.replace("[fare]", &fare)),
                        _ => None,
                    },
                    record: !e.recorded,
                }
            })
            .collect()
    }

    /// Closes encounters which began at least `age` seconds ago.
    pub fn settle(&mut self, time: f64, age: f64) -> Vec<FareCase> {
        let done: Vec<u64> = self
            .open
            .iter()
            .filter(|(_, e)| time - e.at >= age)
            .map(|(&r, _)| r)
            .collect();
        done.into_iter()
            .filter_map(|rider| {
                let e = self.open.remove(&rider)?;
                self.unpaid += 1;
                Some(FareCase {
                    rider,
                    requests: e.requests,
                    recorded: e.recorded,
                    detained: e.detained,
                    at: e.at,
                })
            })
            .collect()
    }
}
