//! Rare events which originate outside the vehicle, or in the vehicle's
//! equipment.  Customers' medical and security events come from the riders.

use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg64;
use serde::{Deserialize, Serialize};

pub use crate::breakdown::Trouble;
use crate::storm::RoadState;

/// The game must bring the incident about: close the stops, break the
/// equipment, or keep the relief operator away.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Incident {
    /// A street closure skips the stops of the current trip.
    Detour {
        stops: Vec<usize>,
    },
    /// A connecting vehicle runs late, and asks for a hold.
    ConnectionRequest {
        route: String,
        stop: usize,
    },
    /// The vehicle ahead runs late, and gaps need evening out.
    HeadwayHold,
    Equipment(Equipment),
    /// The bus cannot go on until `Repaired`.
    Breakdown(Trouble),
    Repaired,
    /// Blood or waste soils a seat or the floor.
    Spill {
        blood: bool,
    },
    /// Nobody waits at the relief point.
    NoRelief,
    /// Snow changes a mountain road, e.g., `Boulder Canyon`.
    Road {
        name: String,
        state: RoadState,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Equipment {
    /// Automatic stop announcements stop.
    Announcements,
    Farebox,
    AirConditioning,
    CheckEngineLight,
    StopRequestBell,
    /// The ticket printer jams.
    PrinterJam,
    /// The terminal loses the ticket printer.
    PrinterOffline,
}

impl Equipment {
    pub fn describe(self) -> &'static str {
        match self {
            Self::Announcements => "The automatic announcements stopped.  Call stops by voice.",
            Self::Farebox => "The farebox jammed.  Customers ride, and dispatch needs a message.",
            Self::AirConditioning => "The air conditioning quit.",
            Self::CheckEngineLight => "The check engine light came on.",
            Self::StopRequestBell => {
                "The stop request bell quit.  Watch for customers at the door."
            }
            Self::PrinterJam => "The ticket printer jammed.  Tell dispatch.",
            Self::PrinterOffline => "The terminal lost the ticket printer.  Tell dispatch.",
        }
    }
}

/// Mean events per hour of service.  All rates are game settings: RTD
/// publishes none.
#[derive(Clone, Copy, Debug)]
pub struct Rates {
    pub detour: f64,
    pub connection: f64,
    pub headway: f64,
    pub equipment: f64,
    /// Low air and flat tires.  RTD reports one road call per 38,587 miles
    /// (April 2025), or about 3,000 hours at 13 mph.  No source gives the share
    /// of each cause, so half of the calls is a guess.
    pub breakdown: f64,
    /// Blood or waste aboard; a guess.
    pub spill: f64,
    /// Chance per relief.
    pub no_relief: f64,
    /// Chance per pre-trip.
    pub defect: f64,
    /// Chances per trip over a mountain road, in the worst storm.
    pub road_delay: f64,
    pub road_closure: f64,
}

impl Default for Rates {
    fn default() -> Self {
        Self {
            detour: 0.03,
            connection: 0.12,
            headway: 0.06,
            equipment: 0.04,
            breakdown: 0.5 / 3000.0,
            spill: 1.0 / 1000.0,
            no_relief: 0.02,
            defect: 0.12,
            road_delay: 0.35,
            road_closure: 0.1,
        }
    }
}

impl Rates {
    pub const NONE: Self = Self {
        detour: 0.0,
        connection: 0.0,
        headway: 0.0,
        equipment: 0.0,
        breakdown: 0.0,
        spill: 0.0,
        no_relief: 0.0,
        defect: 0.0,
        road_delay: 0.0,
        road_closure: 0.0,
    };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Detour,
    Connection,
    Headway,
    Equipment(Equipment),
    Breakdown(Trouble),
    Spill { blood: bool },
}

/// Draws every incident of a shift up front, so the shift repeats for a seed.
#[derive(Clone, Debug)]
pub struct Generator {
    /// Sorted by time, last first.
    due: Vec<(f64, Kind)>,
    rng: Pcg64,
}

impl Generator {
    pub fn new(seed: u64, rates: &Rates, from: f64, to: f64) -> Self {
        let mut rng = Pcg64::seed_from_u64(seed ^ 0x1c1d_e275);
        let mut due = Vec::new();
        for (rate, which) in [
            (rates.detour, 0),
            (rates.connection, 1),
            (rates.headway, 2),
            (rates.equipment, 3),
            (rates.breakdown, 4),
            (rates.spill, 5),
        ] {
            if rate <= 0.0 {
                continue;
            }
            let mut t = from;
            loop {
                let u: f64 = rng.random_range(f64::EPSILON..1.0);
                t -= u.ln() / rate * 3600.0;
                if t >= to {
                    break;
                }
                due.push((
                    t,
                    match which {
                        0 => Kind::Detour,
                        1 => Kind::Connection,
                        2 => Kind::Headway,
                        4 => Kind::Breakdown(
                            [Trouble::LowAir, Trouble::FlatTire][rng.random_range(0..2)],
                        ),
                        5 => Kind::Spill {
                            blood: rng.random_bool(0.3),
                        },
                        _ => Kind::Equipment(
                            [
                                Equipment::Announcements,
                                Equipment::Farebox,
                                Equipment::AirConditioning,
                                Equipment::CheckEngineLight,
                                Equipment::StopRequestBell,
                                Equipment::PrinterJam,
                                Equipment::PrinterOffline,
                            ][rng.random_range(0..7)],
                        ),
                    },
                ));
            }
        }
        due.sort_by(|a, b| b.0.total_cmp(&a.0));
        Self { due, rng }
    }

    /// The next incident due.  Call only while an incident can happen: due
    /// incidents wait.
    pub fn poll(&mut self, time: f64) -> Option<Kind> {
        self.due
            .last()
            .is_some_and(|(t, _)| *t <= time)
            .then(|| self.due.pop().map(|(_, k)| k))
            .flatten()
    }

    /// Adds an incident at a set time.
    pub fn plan(&mut self, time: f64, kind: Kind) {
        let at = self.due.partition_point(|d| d.0 > time);
        self.due.insert(at, (time, kind));
    }

    pub fn chance(&mut self, p: f64) -> bool {
        self.rng.random_bool(p.clamp(0.0, 1.0))
    }

    pub fn pick(&mut self, n: usize) -> usize {
        self.rng.random_range(0..n)
    }
}
