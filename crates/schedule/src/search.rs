//! Finding routes, trips, and dates for menus.

use jiff::civil::Date;
use rtd_core::network::*;
use rtd_core::time::ServiceTime;

use crate::curated::{GarageIx, SpecIx};
use crate::day::{Day, VehicleIx};
use crate::{DayType, Schedule, calendar};

/// Every condition set must hold.
#[derive(Clone, Debug, Default)]
pub struct TripQuery {
    pub route: Option<RouteIx>,
    pub direction: Option<u8>,
    /// Earliest and latest start, on the day's clock.
    pub after: Option<ServiceTime>,
    pub before: Option<ServiceTime>,
    pub garage: Option<GarageIx>,
    pub spec: Option<SpecIx>,
    pub mode: Option<Mode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TripHit {
    pub vehicle: VehicleIx,
    /// Position in [`crate::Vehicle::trips`].
    pub index: usize,
    pub trip: TripIx,
    pub start: ServiceTime,
}

impl Day {
    /// Matching trips by start time.
    pub fn find_trips(&self, q: &TripQuery) -> Vec<TripHit> {
        let mut out = Vec::new();
        for v in self.ids() {
            let vehicle = self.vehicle(v);
            if q.garage.is_some() && q.garage != vehicle.garage
                || q.spec.is_some() && q.spec != vehicle.equipment.spec
                || q.mode.is_some_and(|m| m != vehicle.mode)
            {
                continue;
            }
            for (index, &trip) in vehicle.trips.iter().enumerate() {
                let line = self.timeline(v, index);
                let start = line.start();
                if q.route.is_none_or(|r| r == line.pattern.route)
                    && q.direction.is_none_or(|d| d == line.pattern.direction)
                    && q.after.is_none_or(|t| start >= t)
                    && q.before.is_none_or(|t| start <= t)
                {
                    out.push(TripHit {
                        vehicle: v,
                        index,
                        trip,
                        start,
                    });
                }
            }
        }
        out.sort_by_key(|h| (h.start, h.vehicle));
        out
    }

    /// Routes with at least one trip by a vehicle from `garage`, or from any, in
    /// feed order.
    pub fn routes(&self, garage: Option<GarageIx>) -> Vec<RouteIx> {
        let net = &self.schedule.net;
        let mut runs = vec![false; net.routes.len()];
        let vehicles = self.vehicles.iter();
        let from = vehicles.filter(|v| garage.is_none() || v.garage == garage);
        for t in from.flat_map(|v| &v.trips) {
            runs[net.patterns[net.trips[t.ix()].pattern.ix()].route.ix()] = true;
        }
        (0..net.routes.len() as u32)
            .map(RouteIx)
            .filter(|r| runs[r.ix()])
            .collect()
    }
}

impl Schedule {
    /// Routes whose name matches, best match first: the exact short name, then
    /// short names with the prefix, then long names containing the text.
    pub fn find_routes(&self, text: &str) -> Vec<RouteIx> {
        let text = text.trim().to_lowercase();
        let rank = |r: &Route| {
            let short = r.short_name.to_lowercase();
            if short == text || r.id.to_lowercase() == text {
                Some(0)
            } else if short.starts_with(&text) {
                Some(1)
            } else {
                r.long_name.to_lowercase().contains(&text).then_some(2)
            }
        };
        let mut out: Vec<_> = self
            .net
            .routes
            .iter()
            .enumerate()
            .filter_map(|(i, r)| Some((rank(r)?, RouteIx(i as u32))))
            .collect();
        out.sort();
        out.into_iter().map(|(_, r)| r).collect()
    }

    /// First and last dates with service.
    pub fn dates(&self) -> Option<(Date, Date)> {
        let days = || {
            self.net
                .services
                .iter()
                .flat_map(|s| s.added.iter().chain([&s.start_date, &s.end_date]))
                .filter_map(|&d| calendar::from_ymd(d))
        };
        Some((days().min()?, days().max()?))
    }

    /// First regular date of a day type on or after `from`.
    pub fn next_date(&self, day_type: DayType, from: Date) -> Option<Date> {
        let (_, last) = self.dates()?;
        from.series(jiff::Span::new().days(1))
            .take_while(|&d| d <= last)
            .find(|&d| {
                calendar::day_type(&self.net, d) == Some(day_type)
                    && !calendar::is_holiday(&self.net, d)
            })
    }
}
