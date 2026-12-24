//! The shoulders of US 36 on which buses may drive while traffic crawls.

use glam::{DVec2, DVec3};
use rtd_core::world::{RoadGraph, Shoulder};
use rtd_traffic::{Activity, Vehicle};

use super::course::{Course, angle_between};
use super::pilot::Shift;

/// Traffic at which the shoulder opens, and the bus's highest speed there:
/// 35 mph (Trailblazer, page A40).
pub const OPEN: f64 = 15.65;
/// The most by which a bus may pass traffic, less a margin: 15 mph.
const FASTER: f64 = 6.0;
/// Beside standing traffic, below 15 mph.
const CRAWL: f64 = 6.2;
/// Meters to move onto the shoulder or back.
const OVER: f64 = 90.0;
/// Meters between the course and a shoulder right beside.
const BESIDE: std::ops::Range<f64> = 2.2..5.6;

struct Strip {
    points: Vec<DVec3>,
    /// Meters along, for each point.
    dist: Vec<f64>,
    /// Around the points, with room for the lanes beside.
    bounds: (DVec2, DVec2),
    width: f64,
    /// Where a ramp's lane crosses the way.
    ramps: Vec<(f64, f64)>,
}

impl Strip {
    fn new(s: &Shoulder) -> Self {
        let points: Vec<_> = s
            .points
            .iter()
            .map(|p| DVec3::from(p.map(f64::from)))
            .collect();
        let mut dist = vec![0.0];
        for w in points.windows(2) {
            dist.push(dist[dist.len() - 1] + w[0].truncate().distance(w[1].truncate()));
        }
        let flat = || points.iter().map(|p| p.truncate());
        let bounds = (
            flat().fold(DVec2::INFINITY, DVec2::min) - 15.0,
            flat().fold(DVec2::NEG_INFINITY, DVec2::max) + 15.0,
        );
        Self {
            points,
            dist,
            bounds,
            width: s.width.into(),
            ramps: s
                .ramps
                .iter()
                .map(|r| (r.start.into(), r.end.into()))
                .collect(),
        }
    }

    fn length(&self) -> f64 {
        self.dist[self.dist.len() - 1]
    }

    /// Meters along and to the left, and the direction there.
    fn project(&self, p: DVec2) -> Option<(f64, f64, f64)> {
        if p.clamp(self.bounds.0, self.bounds.1) != p {
            return None;
        }
        let mut best: Option<(f64, f64, f64)> = None;
        for (i, w) in self.points.windows(2).enumerate() {
            let (a, d) = (w[0].truncate(), (w[1] - w[0]).truncate());
            if a.distance_squared(p) > 400.0 && a.distance(p) > d.length() + 20.0 {
                continue;
            }
            let f = (p - a).dot(d) / d.length_squared().max(1e-9);
            let from_end = (a + d * f.clamp(0.0, 1.0)).distance(p);
            if best.is_none_or(|b| from_end < b.1.abs()) && (-0.05..=1.05).contains(&f) {
                let left = from_end.copysign(d.perp_dot(p - a));
                best = Some((self.dist[i] + d.length() * f, left, d.to_angle()));
            }
        }
        best
    }
}

/// Where a bus is along a shoulder.
#[derive(Clone, Copy, Debug)]
pub struct Beside {
    pub strip: usize,
    /// Meters until the shoulder ends.
    pub remains: f64,
    /// Meters to the next ramp's lane.
    pub ramp: Option<f64>,
    /// Whether the bus stands clear of the general lanes.
    pub on: bool,
    /// Mean speed in the lanes at the left, in m/s.
    pub traffic: Option<f64>,
    /// The same from there to 400 m ahead.
    pub farther: Option<f64>,
}

impl Beside {
    /// The highest speed which the rules allow beside this traffic.
    pub fn limit(&self) -> f64 {
        let traffic = self.traffic.unwrap_or(OPEN);
        if traffic < 1.0 {
            CRAWL
        } else {
            (traffic + FASTER).min(OPEN - 0.7)
        }
    }
}

pub struct Shoulders(Vec<Strip>);

impl Shoulders {
    pub fn new(roads: Option<&RoadGraph>) -> Self {
        let list = roads.map_or(&[][..], |r| &r.shoulders);
        let usable = list.iter().filter(|s| s.points.len() > 1);
        Self(usable.map(Strip::new).collect())
    }

    /// The shoulder on or beside which a bus of `width` meters drives.
    pub fn beside(
        &self,
        front: DVec3,
        heading: f64,
        width: f64,
        traffic: &[Vehicle],
    ) -> Option<Beside> {
        let (strip, (along, left, _)) = self
            .0
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((i, s.project(front.truncate())?)))
            .filter(|(_, (_, left, way))| {
                (-2.0..BESIDE.end).contains(left) && angle_between(*way, heading).abs() < 0.5
            })
            .min_by(|a, b| a.1.1.abs().total_cmp(&b.1.1.abs()))?;
        let s = &self.0[strip];
        let lanes: Vec<(f64, f64)> = traffic
            .iter()
            .filter(|v| v.front().distance(front) < 400.0 && v.activity == Activity::Driving)
            .filter_map(|v| {
                let (at, left, way) = s.project(v.front().truncate())?;
                let ahead = v.heading().dot(DVec2::from_angle(way)) > 0.9;
                ((2.0..9.5).contains(&left) && ahead).then_some((at - along, v.speed))
            })
            .collect();
        let mean = |range: std::ops::Range<f64>| {
            let speeds = || lanes.iter().filter(|l| range.contains(&l.0)).map(|l| l.1);
            let n = speeds().count();
            (n > 0).then(|| speeds().sum::<f64>() / n as f64)
        };
        Some(Beside {
            strip,
            remains: s.length() - along,
            ramp: s
                .ramps
                .iter()
                .filter(|r| r.1 > along)
                .map(|r| (r.0 - along).max(0.0))
                .min_by(f64::total_cmp),
            on: left.abs() < (s.width - width) / 2.0 + 0.5,
            traffic: mean(-30.0..110.0),
            farther: mean(110.0..400.0),
        })
    }

    /// Meters from the course to the right, to the way over the shoulder.
    pub fn right(&self, strip: usize, course: &Course, dist: f64) -> Option<f64> {
        let (p, heading) = course.at(dist);
        let (_, left, way) = self.0[strip].project(p.truncate())?;
        (BESIDE.contains(&left) && angle_between(way, heading).abs() < 0.2).then_some(left)
    }
}

/// The computer driver's use of a shoulder, in meters along the course.
#[derive(Clone, Copy, Debug)]
pub struct Bypass {
    strip: usize,
    from: f64,
    until: f64,
    /// Where the shoulder or the way along the freeway ends.
    last: f64,
}

impl Bypass {
    /// From `from` to the end of the shoulder, or to where the course leaves the
    /// freeway.  `None` when that is not worth the lane changes.
    pub fn plan(
        all: &Shoulders,
        course: &Course,
        dist: f64,
        from: f64,
        at: Beside,
    ) -> Option<Self> {
        const WORTH: f64 = 600.0;
        let end = (dist + at.remains).min(course.length());
        let steps = ((end - dist) / 20.0) as usize;
        let last = (0..steps)
            .map(|i| dist + 20.0 * i as f64)
            .take_while(|&s| all.right(at.strip, course, s).is_some())
            .last()?;
        (last - dist > WORTH).then_some(Self {
            strip: at.strip,
            from,
            until: last,
            last,
        })
    }

    /// Leaves the shoulder as soon as possible.
    pub fn end(&mut self, dist: f64) {
        self.until = self.until.min(dist.max(self.from + OVER) + OVER + 20.0);
    }

    /// Stays longer, for want of a gap.  Returns whether the shoulder goes on.
    pub fn stay(&mut self, dist: f64) -> bool {
        self.until = self.until.max(dist + OVER + 20.0).min(self.last);
        self.until < self.last
    }

    /// Meters right of the course.
    pub fn right(&self, all: &Shoulders, course: &Course, dist: f64) -> f64 {
        let ease = |x: f64| {
            let x = x.clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        };
        let share = ease((dist - self.from) / OVER) * ease((self.until - dist) / OVER);
        if share == 0.0 {
            return 0.0;
        }
        share * all.right(self.strip, course, dist).unwrap_or(0.0)
    }

    pub fn shift(&self, all: &Shoulders, course: &Course, dist: f64) -> Shift {
        let right = self.right(all, course, dist);
        Shift {
            at: dist,
            right,
            slope: (self.right(all, course, dist + 5.0) - right) / 5.0,
        }
    }

    pub fn enters(&self, dist: f64) -> bool {
        dist < self.from + 0.7 * OVER
    }

    /// Meters until the bus moves back into the general lane.
    pub fn back(&self, dist: f64) -> f64 {
        self.until - OVER - dist
    }

    pub fn over(&self, dist: f64) -> bool {
        dist > self.until
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip() -> Shoulders {
        let points = (0..200).map(|i| [10.0 * i as f32, 0.0, 0.0]).collect();
        Shoulders(vec![Strip::new(&Shoulder {
            points,
            width: 3.66,
            beside: Vec::new(),
            ramps: Vec::new(),
        })])
    }

    #[test]
    fn tells_the_shoulder_from_the_lane() {
        let all = strip();
        let at = |y: f64, heading| all.beside(DVec3::new(500.0, y, 0.0), heading, 2.6, &[]);
        assert!(at(0.3, 0.0).unwrap().on);
        assert!(!at(3.6, 0.0).unwrap().on);
        assert!(at(7.2, 0.0).is_none(), "a lane lies between");
        assert!(at(0.3, 3.1).is_none(), "the wrong way");
        assert_eq!(at(3.6, 0.0).unwrap().remains.round(), 1490.0);
    }

    #[test]
    fn slows_down_beside_a_standing_queue() {
        let beside = |traffic| Beside {
            strip: 0,
            remains: 0.0,
            ramp: None,
            on: true,
            traffic: Some(traffic),
            farther: None,
        };
        const MPH: f64 = 0.44704;
        assert!(beside(0.0).limit() < 15.0 * MPH);
        assert!(beside(5.0).limit() < 5.0 + 15.0 * MPH);
        assert!(beside(15.0).limit() < 35.0 * MPH);
    }
}
