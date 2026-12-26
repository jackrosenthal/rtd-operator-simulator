//! Ways on foot around walls, columns, and posts.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use glam::{DVec2, DVec3};

use crate::activity::Place;
use crate::world::{Phase, World};

/// Half of the room which a person takes up, in meters.
const BODY: f64 = 0.35;
/// How far around the straight line people look for a way, in meters.
const REACH: f64 = 12.0;
/// Solids nearest to the straight line which a way goes around.
const MOST: usize = 12;
/// Places to turn around each end of a solid.
const TURNS: usize = 6;

/// A wall between two points, or a column where both agree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Solid {
    pub a: DVec2,
    pub b: DVec2,
    /// Half of the thickness.
    pub radius: f64,
    /// Bottom and top elevation.
    pub z: (f64, f64),
}

fn nearest(p: DVec2, a: DVec2, b: DVec2) -> DVec2 {
    let d = b - a;
    a + d * ((p - a).dot(d) / d.length_squared().max(1e-9)).clamp(0.0, 1.0)
}

fn cross(a: DVec2, b: DVec2, p: DVec2, q: DVec2) -> bool {
    let side = |a: DVec2, b: DVec2, p: DVec2| (b - a).perp_dot(p - a);
    side(a, b, p) * side(a, b, q) < 0.0 && side(p, q, a) * side(p, q, b) < 0.0
}

/// Meters from the straight way between `from` and `to` to the middle of `s`.
fn apart(from: DVec2, to: DVec2, s: &Solid) -> f64 {
    if cross(from, to, s.a, s.b) {
        return 0.0;
    }
    let off = |p: DVec2, a: DVec2, b: DVec2| nearest(p, a, b).distance(p);
    let ends = [
        off(from, s.a, s.b),
        off(to, s.a, s.b),
        off(s.a, from, to),
        off(s.b, from, to),
    ];
    ends.into_iter().fold(f64::INFINITY, f64::min)
}

impl Solid {
    /// Meters from the face to `p`.
    fn distance(&self, p: DVec2) -> f64 {
        nearest(p, self.a, self.b).distance(p) - self.radius
    }

    /// Whether the solid stands in the way of a person who walks at `z`, and
    /// does not merely hang above or lie underfoot.
    fn at_level(&self, z: f64) -> bool {
        self.z.0 < z + 1.8 && self.z.1 > z + 0.3
    }

    /// Whoever stands too close, or sits in a solid, may leave or come, but not
    /// cross to the other side.
    fn blocks(&self, from: DVec2, to: DVec2) -> bool {
        let room = [from, to].map(|p| self.distance(p)).into_iter();
        let room = room.fold(BODY, f64::min) + self.radius;
        apart(from, to, self) < room - 1e-6
    }

    /// Whether the solid leaves room for a person at `p`.
    fn clears(&self, p: DVec2) -> bool {
        self.distance(p) >= BODY
    }
}

/// Points between `from` and `to` for a way around `solids`, or `None` when no
/// way is near.
fn around(from: DVec2, to: DVec2, solids: &[Solid]) -> Option<Vec<DVec2>> {
    let mut near: Vec<&Solid> = solids.iter().collect();
    near.sort_by(|a, b| apart(from, to, a).total_cmp(&apart(from, to, b)));
    let mut points = vec![from, to];
    for s in near.iter().take(MOST) {
        let out = (s.radius + BODY + 0.03) / (std::f64::consts::PI / TURNS as f64).cos();
        let ends = if s.a == s.b { 1 } else { 2 };
        for end in [s.a, s.b].into_iter().take(ends) {
            let turns = (0..TURNS).map(|k| {
                let angle = std::f64::consts::TAU * k as f64 / TURNS as f64;
                end + DVec2::from_angle(angle) * out
            });
            // Farther out, solids are missing from the list.
            let close = |p: &DVec2| nearest(*p, from, to).distance(*p) < REACH;
            let free = |p: &DVec2| solids.iter().all(|s| s.clears(*p));
            points.extend(turns.filter(close).filter(free));
        }
    }
    // A* from point to point.
    let mut best = vec![(f64::INFINITY, 0); points.len()];
    let mut done = vec![false; points.len()];
    best[0].0 = 0.0;
    let millimeters = |d: f64| (d * 1000.0) as u64;
    let mut open = BinaryHeap::from([(Reverse(0), 0)]);
    while let Some((_, at)) = open.pop() {
        if std::mem::replace(&mut done[at], true) {
            continue;
        }
        if at == 1 {
            let mut way = Vec::new();
            let mut k = best[1].1;
            while k != 0 {
                way.push(points[k]);
                k = best[k].1;
            }
            way.reverse();
            return Some(way);
        }
        for next in 1..points.len() {
            let length = best[at].0 + points[at].distance(points[next]);
            if done[next]
                || length >= best[next].0
                || solids.iter().any(|s| s.blocks(points[at], points[next]))
            {
                continue;
            }
            best[next] = (length, at);
            let whole = length + points[next].distance(to);
            open.push((Reverse(millimeters(whole)), next));
        }
    }
    None
}

impl World {
    /// What people on foot walk around near the stops.  Replaces the previous
    /// list.
    pub fn set_solids(&mut self, solids: Vec<Solid>) {
        if solids == self.solids {
            return;
        }
        self.solids = solids;
        // Riders may have come before the walls.
        for i in 0..self.riders.len() {
            let plan = &self.riders[i].plan;
            let waits =
                matches!(plan.phase, Phase::Waiting | Phase::Arriving) && plan.rest.is_none();
            let Place::Ground { stop, pos } = self.riders[i].place else {
                continue;
            };
            if !waits || self.goes_by_ramp(i) {
                continue;
            }
            if let Some(&to) = plan.path.back() {
                let to = self.clear_of_solids(to);
                let from = self.set_out(pos, to);
                let r = &mut self.riders[i];
                r.plan.path = [to].into();
                r.place = Place::Ground { stop, pos: from };
            } else {
                let pos = self.clear_of_solids(pos);
                self.riders[i].place = Place::Ground { stop, pos };
            }
        }
    }

    /// The nearest place to `p` which no wall or column takes up.
    pub(crate) fn clear_of_solids(&self, p: DVec3) -> DVec3 {
        let mut at = p.truncate();
        for _ in 0..6 {
            let solids = self.solids.iter().filter(|s| s.at_level(p.z));
            let tight = solids
                .map(|s| (s.distance(at), s))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .filter(|t| t.0 < BODY);
            let Some((_, s)) = tight else {
                return at.extend(p.z);
            };
            let face = nearest(at, s.a, s.b);
            let out = (at - face).try_normalize();
            let out = out.unwrap_or_else(|| (s.b - s.a).perp().normalize_or(DVec2::X));
            at = face + out * (s.radius + BODY + 0.02);
        }
        p
    }

    /// Where a person starts who comes from about `from`, on the same side of
    /// the walls as `to`.
    pub(crate) fn set_out(&self, from: DVec3, to: DVec3) -> DVec3 {
        let start = self.clear_of_solids(from);
        let level: Vec<&Solid> = self.solids.iter().filter(|s| s.at_level(to.z)).collect();
        let open = |p: DVec2| {
            let blocked = |s: &&Solid| s.blocks(p, to.truncate()) || !s.clears(p);
            !level.iter().any(blocked)
        };
        if self.detour(start, to).is_some() {
            return start;
        }
        // Turned toward the open side of a wall.
        let way = (from - to).truncate();
        (0..12)
            .flat_map(|k| [f64::from(k), -f64::from(k)])
            .map(|k| to.truncate() + DVec2::from_angle(k * 0.26).rotate(way))
            .find(|&p| open(p))
            .map_or(from, |p| p.extend(from.z))
    }

    /// Points to walk to before `to`, or `None` when no way is near.
    pub(crate) fn detour(&self, from: DVec3, to: DVec3) -> Option<Vec<DVec3>> {
        let [a, b] = [from, to].map(DVec3::truncate);
        let all = self.solids.iter().filter(|s| s.at_level(from.z));
        if !all.clone().any(|s| s.blocks(a, b)) {
            return Some(Vec::new());
        }
        let near = |s: &&Solid| apart(a, b, s) < REACH;
        let solids: Vec<Solid> = all.filter(near).copied().collect();
        let whole = a.distance(b).max(0.01);
        let height = |p: DVec2| from.z + (to.z - from.z) * (a.distance(p) / whole).min(1.0);
        let way = around(a, b, &solids)?;
        Some(way.into_iter().map(|p| p.extend(height(p))).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::character::Characters;
    use crate::env::Settings;

    const FROM: DVec3 = DVec3::ZERO;
    const TO: DVec3 = DVec3::new(10.0, 0.0, 0.0);

    fn solid(a: [f64; 2], b: [f64; 2], radius: f64) -> Solid {
        Solid {
            a: a.into(),
            b: b.into(),
            radius,
            z: (0.0, 3.0),
        }
    }

    fn way(solids: Vec<Solid>) -> Option<Vec<DVec3>> {
        let mut world = World::new(Settings::default(), Characters::default());
        world.set_solids(solids);
        let between = world.detour(FROM, TO)?;
        let all: Vec<DVec3> = [FROM].into_iter().chain(between).chain([TO]).collect();
        for w in all.windows(2) {
            let [a, b] = [w[0], w[1]].map(DVec3::truncate);
            let mut level = world.solids.iter().filter(|s| s.at_level(FROM.z));
            assert!(!level.any(|s| s.blocks(a, b)), "{all:?}");
        }
        Some(all)
    }

    #[test]
    fn people_go_around_a_column() {
        let all = way(vec![solid([5.0, 0.1], [5.0, 0.1], 0.5)]).unwrap();
        let length: f64 = all.windows(2).map(|w| w[0].distance(w[1])).sum();
        assert!(all.len() > 2 && length < 10.4, "{length}");
    }

    #[test]
    fn people_use_the_door_of_a_wall() {
        let wall = [
            solid([5.0, -80.0], [5.0, 3.0], 0.2),
            solid([5.0, 5.0], [5.0, 80.0], 0.2),
        ];
        let all = way(wall.to_vec()).unwrap();
        assert!(all.iter().any(|p| (3.0..5.0).contains(&p.y)), "{all:?}");
        let shut = vec![solid([5.0, -80.0], [5.0, 80.0], 0.2)];
        assert_eq!(way(shut), None);
    }

    #[test]
    fn people_close_to_a_wall_use_the_door_too() {
        let wall = [
            solid([0.4, -80.0], [0.4, 3.0], 0.2),
            solid([0.4, 5.0], [0.4, 80.0], 0.2),
        ];
        let all = way(wall.to_vec()).unwrap();
        assert!(all.iter().any(|p| (3.0..5.0).contains(&p.y)), "{all:?}");
    }

    #[test]
    fn people_pass_under_a_ceiling_and_over_a_curb() {
        let mut over = solid([5.0, 0.0], [5.0, 0.0], 0.5);
        over.z = (2.5, 4.0);
        let mut under = over;
        under.z = (-3.0, 0.1);
        assert_eq!(way(vec![over, under]), Some(vec![FROM, TO]));
    }
}
