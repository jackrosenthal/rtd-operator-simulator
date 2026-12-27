//! Which lane a bus takes on each road of a way.

use rtd_core::world::{Lane, LaneKind, TURN_LEFT, TURN_RIGHT, TURN_THROUGH};

/// Cost of one meter to the side, so that an extra lane on the right is
/// worthwhile from about 250 m.
const SHIFT: f64 = 36.0;
const WRONG: f64 = 600.0;
/// Cost of a merge out of a lane which ends.
const MERGE: f64 = 250.0;
/// Meters to the side within which one lane leads straight into another.
const STRAIGHT: f64 = 2.0;

/// One road of a way.
#[derive(Clone, Debug, Default)]
pub struct Stretch {
    /// Lanes which the driver may use, from left to right, with the meters from
    /// the centerline to the right.
    pub lanes: Vec<(f64, Lane)>,
    /// Meters.
    pub length: f64,
    /// Whether the way goes straight on into the next stretch.
    pub through: bool,
    /// The lane to keep to, e.g., at a stop or before a turn.
    pub keep: Option<usize>,
}

impl Stretch {
    /// Whether a lane is for turns only.
    fn leaves(&self, k: usize) -> bool {
        let lane = &self.lanes[k].1;
        let turns = lane.turns & (TURN_LEFT | TURN_THROUGH | TURN_RIGHT);
        lane.kind != LaneKind::Bus && turns != 0 && turns & TURN_THROUGH == 0
    }

    /// Whether a lane is a bus lane which goes on.
    fn serves(&self, k: usize) -> bool {
        let lane = &self.lanes[k].1;
        let turns = lane.turns & (TURN_LEFT | TURN_THROUGH | TURN_RIGHT);
        lane.kind == LaneKind::Bus && turns != TURN_LEFT
    }

    /// The rightmost bus lane which goes on, or else the rightmost lane.
    fn preferred(&self) -> usize {
        let last = self.lanes.len().saturating_sub(1);
        let bus = (0..self.lanes.len()).rfind(|&k| self.serves(k));
        bus.unwrap_or(last)
    }

    /// Lanes for turns which lead straight into a bus lane past the turn, given
    /// such lanes of the next stretch.
    fn feeders(&self, next: &Self, feeders: &[bool]) -> Vec<bool> {
        let leads = |k: usize| {
            let onto = |m: usize| next.serves(m) || feeders.get(m) == Some(&true);
            let near = |m: usize| (next.lanes[m].0 - self.lanes[k].0).abs() < STRAIGHT;
            self.leaves(k) && (0..next.lanes.len()).any(|m| near(m) && onto(m))
        };
        (0..self.lanes.len()).map(leads).collect()
    }

    fn general(&self) -> impl Iterator<Item = usize> {
        (0..self.lanes.len()).filter(|&k| self.lanes[k].1.kind != LaneKind::Bus)
    }

    /// The lanes with those of the next stretch which they lead to.  The traffic
    /// links lanes in the same way.
    fn onto(&self, next: &Self) -> Vec<(usize, usize)> {
        let from: Vec<usize> = self.general().filter(|&k| !self.leaves(k)).collect();
        let to: Vec<usize> = next.general().collect();
        let pairs = |skip: usize| -> Vec<(usize, usize)> {
            let more = from.len() > to.len();
            let (a, b) = if more { (skip, 0) } else { (0, skip) };
            let ahead = to.iter().skip(b).copied();
            from.iter().skip(a).copied().zip(ahead).collect()
        };
        let total = |p: &[(usize, usize)]| -> f64 {
            let aside = p
                .iter()
                .map(|&(k, m)| (self.lanes[k].0 - next.lanes[m].0).abs());
            aside.sum()
        };
        (0..=from.len().abs_diff(to.len()))
            .map(pairs)
            .min_by(|a, b| total(a).total_cmp(&total(b)))
            .unwrap_or_default()
    }
}

/// The lane for each stretch, at the least cost in meters of driving away from
/// the bus lane or the right lane.  A stretch without lanes has no lane.
pub fn choose_lanes(way: &[Stretch]) -> Vec<Option<usize>> {
    let mut best: Vec<Vec<(f64, usize)>> = vec![Vec::new(); way.len()];
    let mut feeders: Vec<bool> = Vec::new();
    for (i, s) in way.iter().enumerate().rev() {
        let next = way.get(i + 1);
        let through = s.through && next.is_some_and(|n| !n.lanes.is_empty());
        let links = next.filter(|_| through).map(|n| s.onto(n));
        feeders = match next {
            Some(n) if through => s.feeders(n, &feeders),
            _ => vec![false; s.lanes.len()],
        };
        let preferred = s.preferred();
        best[i] = (0..s.lanes.len())
            .map(|k| {
                let (offset, lane) = s.lanes[k];
                let mut cost = match s.keep {
                    Some(to) => k.abs_diff(to) as f64 * WRONG,
                    None => k.abs_diff(preferred) as f64 * s.length,
                };
                if let Some(links) = links.as_ref().filter(|_| !feeders[k]) {
                    if s.keep.is_none() && s.leaves(k) {
                        cost += WRONG;
                    }
                    if lane.kind != LaneKind::Bus && links.iter().all(|p| p.0 != k) {
                        cost += MERGE;
                    }
                }
                let ahead = next.map_or(&[][..], |n| &n.lanes).iter().enumerate();
                let onward = ahead.map(|(m, (o, _))| {
                    let shift = if through { (o - offset).abs() } else { 0.0 };
                    (best[i + 1][m].0 + SHIFT * shift, m)
                });
                let (rest, m) = onward
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .unwrap_or_default();
                (cost + rest, m)
            })
            .collect();
    }
    let mut at = None;
    (0..way.len())
        .map(|i| {
            let first = || {
                let costs = best[i].iter().enumerate();
                let least = costs.min_by(|a, b| a.1.0.total_cmp(&b.1.0));
                least.map(|b| b.0)
            };
            let lane = at.or_else(first).filter(|&k| k < best[i].len());
            let next = way.get(i + 1).filter(|n| !n.lanes.is_empty());
            at = lane.and(next).and_then(|_| Some(best[i][lane?].1));
            lane
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A street with lanes 3.5 m wide, whose left edge is on the centerline.
    fn street(length: f64, turns: &[u8]) -> Stretch {
        let lane = |(k, &turns): (usize, &u8)| {
            let lane = Lane {
                kind: LaneKind::Drive,
                forward: true,
                width: 3.5,
                turns,
            };
            (1.75 + 3.5 * k as f64, lane)
        };
        Stretch {
            lanes: turns.iter().enumerate().map(lane).collect(),
            length,
            through: true,
            keep: None,
        }
    }

    #[test]
    fn a_bus_leaves_a_lane_which_ends_or_turns_and_takes_a_long_one() {
        let lanes = |way: &[Stretch]| -> Vec<usize> {
            choose_lanes(way).into_iter().map(Option::unwrap).collect()
        };
        let two = || street(400.0, &[0, 0]);
        // A short lane on the right, and a long one.
        assert_eq!(lanes(&[two(), street(80.0, &[0, 0, 0]), two()]), [1, 1, 1]);
        assert_eq!(lanes(&[two(), street(900.0, &[0, 0, 0]), two()]), [1, 2, 1]);
        // A lane for right turns only, without and with a stop there.
        let turn = street(400.0, &[0, 0, TURN_RIGHT]);
        assert_eq!(lanes(&[two(), turn.clone(), two()]), [1, 1, 1]);
        let stop = Stretch {
            keep: Some(2),
            ..turn
        };
        assert_eq!(lanes(&[two(), stop, two()]), [1, 2, 1]);
        // The bus lane begins past the turn, in line with the turn lane.
        let turn = street(100.0, &[0, 0, TURN_RIGHT]);
        let mut bus = street(100.0, &[0, 0, TURN_THROUGH]);
        bus.lanes[2].1.kind = LaneKind::Bus;
        let way = [two(), turn.clone(), turn, bus, two()];
        assert_eq!(lanes(&way), [1, 2, 2, 2, 1]);
    }
}
