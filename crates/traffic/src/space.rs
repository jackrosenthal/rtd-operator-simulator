//! What occupies the street during one step.

use glam::DVec2;
use rustc_hash::FxHashMap;

use crate::geom::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// Position in the vehicle list.
    Vehicle(u32),
    Player,
    Walker(u32),
    /// Cones, barriers, or debris.
    Fixed,
    /// The way into a grade crossing.  Only traffic which moves along the
    /// left normal of the box's axis meets the gate.
    Gate(u32),
}

#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub rect: Rect,
    pub z: f64,
    pub velocity: DVec2,
    pub owner: Owner,
}

const CELL: f64 = 12.0;

/// Meters which traffic keeps from the player's vehicle.
const ROOM: f64 = 0.3;

/// Bodies by position.
#[derive(Default)]
pub struct Space {
    pub bodies: Vec<Body>,
    cells: FxHashMap<(i32, i32), Vec<u32>>,
    spare: Vec<Vec<u32>>,
}

fn cell(p: DVec2) -> (i32, i32) {
    let c = (p / CELL).floor();
    (c.x as i32, c.y as i32)
}

impl Space {
    pub fn clear(&mut self) {
        self.bodies.clear();
        for (_, mut v) in self.cells.drain() {
            v.clear();
            self.spare.push(v);
        }
    }

    pub fn add(&mut self, body: Body) {
        let ix = self.bodies.len() as u32;
        let extent = DVec2::new(body.rect.reach(DVec2::X), body.rect.reach(DVec2::Y));
        let (a, b) = (
            cell(body.rect.center - extent),
            cell(body.rect.center + extent),
        );
        for y in a.1..=b.1 {
            for x in a.0..=b.0 {
                self.cells
                    .entry((x, y))
                    .or_insert_with(|| self.spare.pop().unwrap_or_default())
                    .push(ix);
            }
        }
        self.bodies.push(body);
    }

    /// Replaces `out` with every body near the points, each once, in order.
    pub fn near(&self, points: impl Iterator<Item = DVec2>, reach: f64, out: &mut Vec<u32>) {
        out.clear();
        let mut last = None;
        for p in points {
            let (a, b) = (cell(p - reach), cell(p + reach));
            if last == Some((a, b)) {
                continue;
            }
            last = Some((a, b));
            for y in a.1..=b.1 {
                for x in a.0..=b.0 {
                    if let Some(v) = self.cells.get(&(x, y)) {
                        out.extend_from_slice(v);
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
    }

    /// The velocity of a vehicle or an obstacle which overlaps a box.
    pub fn vehicle_at(&self, rect: &Rect, z: f64) -> Option<DVec2> {
        let extent = DVec2::new(rect.reach(DVec2::X), rect.reach(DVec2::Y));
        let (a, b) = (cell(rect.center - extent), cell(rect.center + extent));
        (a.1..=b.1)
            .flat_map(|y| (a.0..=b.0).map(move |x| (x, y)))
            .flat_map(|c| self.cells.get(&c).into_iter().flatten())
            .map(|&i| &self.bodies[i as usize])
            .find(|o| {
                !matches!(o.owner, Owner::Gate(_) | Owner::Walker(_))
                    && (o.z - z).abs() < LEVEL
                    && rect.overlap(&o.rect) > 0.0
            })
            .map(|o| o.velocity)
    }

    /// The way from the nearest moving vehicle to a point, when that vehicle is
    /// within `reach`.
    pub fn mover_beside(&self, p: DVec2, z: f64, reach: f64) -> Option<DVec2> {
        let (a, b) = (cell(p - reach), cell(p + reach));
        (a.1..=b.1)
            .flat_map(|y| (a.0..=b.0).map(move |x| (x, y)))
            .flat_map(|c| self.cells.get(&c).into_iter().flatten())
            .map(|&i| &self.bodies[i as usize])
            .filter(|o| {
                !matches!(o.owner, Owner::Gate(_) | Owner::Walker(_))
                    && (o.z - z).abs() < LEVEL
                    && o.velocity.length() > 0.5
            })
            .map(|o| {
                let (r, n) = (p - o.rect.center, o.rect.axis.perp());
                let at = DVec2::new(r.dot(o.rect.axis), r.dot(n));
                let out = at - at.clamp(-o.rect.half, o.rect.half);
                o.rect.axis * out.x + n * out.y
            })
            .filter(|out| out.length() < reach)
            .min_by(|a, b| a.length().total_cmp(&b.length()))
    }

    /// The deepest overlap of a box with a solid body other than `me`, where
    /// they touch, and whose body that is.
    pub fn deepest(&self, rect: &Rect, z: f64, me: Owner) -> Option<(f64, DVec2, Owner)> {
        let extent = DVec2::new(rect.reach(DVec2::X), rect.reach(DVec2::Y)) + ROOM;
        let (a, b) = (cell(rect.center - extent), cell(rect.center + extent));
        let mut out: Option<(f64, &Body)> = None;
        for c in (a.1..=b.1).flat_map(|y| (a.0..=b.0).map(move |x| (x, y))) {
            for &i in self.cells.get(&c).into_iter().flatten() {
                let o = &self.bodies[i as usize];
                let soft = matches!(o.owner, Owner::Gate(_) | Owner::Walker(_));
                if o.owner == me || (o.z - z).abs() > LEVEL || soft {
                    continue;
                }
                let room = if o.owner == Owner::Player { ROOM } else { 0.0 };
                let deep = rect.overlap(&o.rect) + room;
                if deep > 0.0 && out.is_none_or(|b| deep > b.0) {
                    out = Some((deep, o));
                }
            }
        }
        out.map(|(deep, o)| (deep, rect.contact(&o.rect), o.owner))
    }

    /// Whether anything but `skip` overlaps a box grown by `margin`.
    pub fn blocked(&self, rect: &Rect, z: f64, margin: f64, skip: Option<Owner>) -> bool {
        let grown = Rect {
            half: rect.half + margin,
            ..*rect
        };
        let extent = DVec2::new(grown.reach(DVec2::X), grown.reach(DVec2::Y));
        let (a, b) = (cell(grown.center - extent), cell(grown.center + extent));
        (a.1..=b.1).any(|y| {
            (a.0..=b.0).any(|x| {
                self.cells.get(&(x, y)).is_some_and(|v| {
                    v.iter().any(|&i| {
                        let o = &self.bodies[i as usize];
                        Some(o.owner) != skip
                            && !matches!(o.owner, Owner::Gate(_))
                            && (o.z - z).abs() < LEVEL
                            && grown.overlap(&o.rect) > 0.0
                    })
                })
            })
        })
    }
}

/// Bodies this far above or below are on another road.
pub const LEVEL: f64 = 3.5;
