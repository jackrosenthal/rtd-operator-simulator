//! Divides blocks into pieces of work.  The feed holds no operator runs, so
//! every piece is generated, and never one of RTD's runs.

use std::ops::Range;

use rtd_core::network::*;
use rtd_core::time::ServiceTime;

use crate::day::{Day, VehicleIx};

/// Limits from `docs/research/bus-operations.md`, in seconds.
const MAX_WORK: i32 = 10 * 3600;
const MIN_WORK: i32 = 2 * 3600;
/// Preferred length when a block needs dividing.
const TARGET: i32 = 8 * 3600;

/// Consecutive trips for one operator.  Always generated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Positions in [`crate::Vehicle::trips`].
    pub trips: Range<usize>,
    pub start: ServiceTime,
    pub end: ServiceTime,
    /// The operator takes over the vehicle on the street, at the first stop of
    /// the first trip, instead of pulling out.
    pub relieves: bool,
    /// Another operator takes over at the last stop of the last trip.
    pub relieved: bool,
}

impl Day {
    /// Whole blocks of at most 10 hours stay whole.  Longer blocks are cut
    /// between trips, preferably at stations and during layovers.
    pub fn pieces(&self, v: VehicleIx) -> Vec<Piece> {
        let vehicle = self.vehicle(v);
        let net = &self.schedule.net;
        let n = vehicle.trips.len();
        let (out, home) = (vehicle.pull_out(), vehicle.pull_in());
        let line = |i: usize| self.timeline(v, i);
        // The new operator takes over when the previous trip ends.
        let relief = |i: usize| match i {
            0 => out,
            _ if i == n => home,
            _ => line(i - 1).end(),
        };
        // Cost in seconds of a worse length, for cutting before trip `i`.
        let penalty = |i: usize| -> f64 {
            if i == 0 || i == n {
                return 0.0;
            }
            let (before, after) = (line(i - 1), line(i));
            let last = before.pattern.stops[before.pattern.stops.len() - 1].stop;
            let first = after.pattern.stops[0].stop;
            let station = |s: StopIx| net.stops[s.ix()].parent.is_some();
            let mut cost = 0.0;
            if !station(first) {
                cost += 1800.0;
            }
            if !self.schedule.same_place(last, first) {
                cost += 2700.0;
            }
            if after.start() - before.end() < 300 {
                cost += 1200.0;
            }
            cost
        };
        // best[i]: least cost of covering trips `..i`, and where the last piece
        // starts.
        let mut best = vec![(f64::INFINITY, 0); n + 1];
        best[0].0 = 0.0;
        for i in 1..=n {
            for j in 0..i {
                let length = relief(i) - relief(j);
                let whole = j == 0 && i == n;
                if length > MAX_WORK && i - j > 1 || length < MIN_WORK && !whole {
                    continue;
                }
                let off = (length - TARGET) as f64;
                let cost = if whole {
                    0.0
                } else {
                    // Squared, so equal pieces beat a long and a short piece.
                    off * off / TARGET as f64 + penalty(i) + 3600.0
                };
                if best[j].0 + cost < best[i].0 {
                    best[i] = (best[j].0 + cost, j);
                }
            }
        }
        let mut cuts = vec![n];
        while let Some(&i) = cuts.last()
            && i > 0
        {
            // Unreachable only when the minimum length cannot be met.
            cuts.push(if best[i].0.is_finite() { best[i].1 } else { 0 });
        }
        cuts.reverse();
        cuts.windows(2)
            .map(|w| Piece {
                trips: w[0]..w[1],
                start: relief(w[0]),
                end: relief(w[1]),
                relieves: w[0] > 0,
                relieved: w[1] < n,
            })
            .collect()
    }
}
