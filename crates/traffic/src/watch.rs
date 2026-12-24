//! What the player's driver faces: who is ahead, how fast others go, and
//! whether something came up suddenly.

use glam::DVec2;
use rustc_hash::FxHashMap;

use crate::drive::{SWING, Scratch, Sweep};
use crate::space::Owner;
use crate::traffic::Traffic;
use crate::vehicle::{Turning, VehicleId};

/// Whatever is first in the player's way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lead {
    /// `None` for people on foot, and for road work.
    pub vehicle: Option<VehicleId>,
    /// Meters from the front bumper.
    pub distance: f64,
    /// Along the player's way, in m/s.
    pub speed: f64,
}

#[derive(Default)]
pub(crate) struct Watch {
    lead: Option<Lead>,
    adjacent: Option<f64>,
    joining: Option<(f64, bool)>,
    /// When each thing in the way came into the way.
    since: FxHashMap<(u8, u32), f64>,
    /// Until when the last surprise excuses hard braking.
    surprise: f64,
}

/// Seconds during which something new in the way counts as a surprise.
const SUDDEN: f64 = 2.0;

impl Traffic {
    /// The first obstacle on the way of the player's bus, within 120 m.
    pub fn lead(&self) -> Option<Lead> {
        self.watch.lead
    }

    /// Mean speed of the traffic within 60 m in the lanes beside the player's
    /// bus which go the same way.
    pub fn adjacent_speed(&self) -> Option<f64> {
        self.watch.adjacent
    }

    /// The street ahead which the player joins or crosses without a sign or a
    /// signal, e.g., from a busway: meters to the curb, and whether its traffic
    /// leaves room.
    pub fn joining(&self) -> Option<(f64, bool)> {
        self.watch.joining
    }

    /// Whether someone cut in, stepped out, or braked hard ahead of the
    /// player's bus within the last few seconds, so that hard braking was the
    /// right response.
    pub fn hazard(&self) -> bool {
        self.time < self.watch.surprise
    }

    /// Whether the player's bus has room to move.
    pub(crate) fn player_free(&self) -> bool {
        self.watch.lead.is_none_or(|l| l.distance > 12.0)
    }

    pub(crate) fn watch_player(&mut self, scratch: &mut Scratch) {
        self.watch.lead = None;
        self.watch.adjacent = None;
        self.watch.joining = self.player_joins(&mut scratch.close);
        let (Some(course), Some(p)) = (&self.player_course, &self.player) else {
            self.watch.since.clear();
            return;
        };
        let Some(front) = p.sections.first() else {
            return;
        };
        let (at, t) = course.at(self.player_x);
        let nose = p.position.truncate();
        let left = t.perp_dot(nose - at.truncate());
        // While the bus moves over, the lane beside is in the way, too.
        let toward = match p.turning {
            Turning::Left if p.speed > 0.5 => left + 1.0,
            _ => left,
        };
        let speed = p.speed.max(0.0);
        let sweep = Sweep {
            x: self.player_x,
            aside: (left, toward),
            swing: SWING,
            half: front.half.y + 0.2,
            look: 120.0,
            speed,
            length: p.length(),
            me: Owner::Player,
        };
        self.work.tests += scratch.sweep(&self.space, course, &sweep);
        let time = self.time;
        let mut since = FxHashMap::default();
        for a in &scratch.found {
            let (key, vehicle, brakes) = match a.owner {
                Owner::Vehicle(i) => {
                    let v = &self.vehicles[i as usize];
                    ((0, v.id.0), Some(v.id), v.acceleration < -3.5)
                }
                Owner::Walker(i) => ((1, self.walkers()[i as usize].id.0), None, false),
                Owner::Fixed => ((2, 0), None, false),
                _ => continue,
            };
            let began = *self.watch.since.get(&key).unwrap_or(&time);
            since.insert(key, began);
            // Oncoming traffic keeps to its side.
            if vehicle.is_some() && a.facing < -0.7 {
                continue;
            }
            if self.watch.lead.is_none() {
                self.watch.lead = Some(Lead {
                    vehicle,
                    distance: a.gap,
                    speed: a.speed,
                });
            }
            let closing = (speed - a.speed).max(0.0);
            let needed = closing * closing / (2.0 * (a.gap - 1.0).max(0.5));
            let sudden = time - began < SUDDEN || brakes;
            if needed > 1.8 && sudden && a.owner != Owner::Fixed {
                self.watch.surprise = time + 3.0;
            }
        }
        self.watch.since = since;
        let (mut sum, mut n) = (0.0, 0);
        for v in &self.vehicles {
            let r: DVec2 = v.front().truncate() - nose;
            let (along, side) = (r.dot(t), t.perp_dot(r).abs());
            if along.abs() < 60.0
                && (2.2..6.5).contains(&side)
                && v.heading().dot(t) > 0.9
                && (v.front().z - at.z).abs() < 3.0
                && v.activity == crate::vehicle::Activity::Driving
                && !v.kind.small()
            {
                sum += v.speed;
                n += 1;
            }
        }
        self.watch.adjacent = (n > 0).then(|| sum / n as f64);
    }
}
