use rtd_core::network::{Network, Pattern, TripIx};
use rtd_core::time::ServiceTime;

/// How far a vehicle may stand from a stop and still count as serving the
/// stop, in meters.
const AT_STOP: f64 = 15.0;

/// One trip's schedule along its path.  Distances are meters along the shape,
/// and times are seconds on the service day's clock.
#[derive(Clone, Copy)]
pub struct Timeline<'a> {
    pub pattern: &'a Pattern,
    times: &'a [(i32, i32)],
    start: i32,
}

impl<'a> Timeline<'a> {
    /// `shift` moves the trip onto another day's clock; see
    /// [`crate::Vehicle::shift`].
    pub fn new(net: &'a Network, trip: TripIx, shift: i32) -> Self {
        let t = &net.trips[trip.ix()];
        Self {
            pattern: &net.patterns[t.pattern.ix()],
            times: &net.timings[t.timing.ix()].0,
            start: t.start.0 + shift,
        }
    }

    pub fn arrival(&self, stop: usize) -> ServiceTime {
        ServiceTime(self.start + self.times[stop].0)
    }

    pub fn departure(&self, stop: usize) -> ServiceTime {
        ServiceTime(self.start + self.times[stop].1)
    }

    pub fn start(&self) -> ServiceTime {
        self.departure(0)
    }

    pub fn end(&self) -> ServiceTime {
        self.arrival(self.times.len() - 1)
    }

    fn stop_dist(&self, i: usize) -> f64 {
        self.pattern.stops[i].dist as f64
    }

    /// Scheduled time at a distance, linear between stops.
    pub fn scheduled(&self, dist: f64) -> f64 {
        let n = self
            .pattern
            .stops
            .partition_point(|s| s.dist as f64 <= dist);
        if n == 0 {
            return self.departure(0).0 as f64;
        }
        if n == self.times.len() {
            return self.end().0 as f64;
        }
        let (d0, d1) = (self.stop_dist(n - 1), self.stop_dist(n));
        let (t0, t1) = (self.departure(n - 1).0 as f64, self.arrival(n).0 as f64);
        t0 + (t1 - t0) * (dist - d0) / (d1 - d0)
    }

    /// Actual minus scheduled seconds: negative is early.  A vehicle at a stop
    /// is on time from the scheduled arrival through the departure.
    pub fn deviation(&self, dist: f64, now: f64) -> f64 {
        let on_time = self.scheduled(dist);
        let (mut lo, mut hi) = (on_time, on_time);
        if let Some(i) = self.stop_at(dist) {
            lo = lo.min(self.arrival(i).0 as f64);
            hi = hi.max(self.departure(i).0 as f64);
        }
        now - now.clamp(lo, hi)
    }

    /// The stop a vehicle at `dist` is serving.
    pub fn stop_at(&self, dist: f64) -> Option<usize> {
        let next = self
            .pattern
            .stops
            .partition_point(|s| (s.dist as f64) < dist);
        [next.checked_sub(1), Some(next)]
            .into_iter()
            .flatten()
            .filter(|&i| i < self.times.len())
            .map(|i| ((self.stop_dist(i) - dist).abs(), i))
            .filter(|(gap, _)| *gap <= AT_STOP)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| i)
    }

    /// How many stops the schedule has left by `t`.
    pub(crate) fn stops_departed(&self, t: f64) -> usize {
        let elapsed = t - self.start as f64;
        self.times.partition_point(|&(_, d)| d as f64 <= elapsed)
    }

    /// First stop at or beyond `dist`.
    pub fn next_stop(&self, dist: f64) -> Option<usize> {
        let i = self
            .pattern
            .stops
            .partition_point(|s| (s.dist as f64) < dist);
        (i < self.pattern.stops.len()).then_some(i)
    }

    /// First timepoint at or beyond `dist`.
    pub fn next_timepoint(&self, dist: f64) -> Option<usize> {
        let first = self.next_stop(dist)?;
        (first..self.pattern.stops.len()).find(|&i| self.pattern.stops[i].timepoint)
    }
}
