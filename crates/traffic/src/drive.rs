//! How a driver moves along a course: following, stopping, and right of way.

use glam::DVec2;
use rtd_core::world::{Control, JunctionIx};
use rtd_world::Turn;

use crate::course::{Course, Gate};
use crate::geom::Rect;
use crate::signals::Aspect;
use crate::space::{LEVEL, Owner, Space};
use crate::streets::Hub;

/// Fixed habits of one driver.
#[derive(Clone, Copy, Debug)]
pub struct Temper {
    /// Fraction of the speed limit.
    pub pace: f64,
    /// Seconds behind the vehicle ahead.
    pub headway: f64,
    /// Meters behind a stopped vehicle.
    pub standoff: f64,
    pub accel: f64,
    pub brake: f64,
    pub lateral: f64,
    /// Seconds to spare when crossing in front of someone.
    pub margin: f64,
    /// Blocks intersections, runs late yellows, and rolls through stop signs.
    pub careless: bool,
    /// Seconds before setting off on green.
    pub react: f64,
    /// From 0 to 1: lets others in below [`YIELDS`], and a bus without the
    /// yield light below [`YIELDS_UNLIT`].
    pub courtesy: f64,
}

/// Share of drivers who let someone in.  Assumed.
pub const YIELDS: f64 = 0.7;
/// The same for a bus which only signals.  Assumed.
pub const YIELDS_UNLIT: f64 = 0.35;

/// Something in the way.
#[derive(Clone, Copy, Debug)]
pub struct Ahead {
    pub owner: Owner,
    /// Meters from the front bumper; 0 when touching.
    pub gap: f64,
    /// Length along the course.
    pub depth: f64,
    /// Meters left of the course, for the left and the right side.
    pub left: f64,
    pub right: f64,
    /// Speed along the course.
    pub speed: f64,
    /// Cosine of the angle between the course and where the obstacle faces.
    pub facing: f64,
}

/// What a driver looks for.
#[derive(Clone, Copy, Debug)]
pub struct Sweep {
    pub x: f64,
    /// Meters left of the course, now and wanted.
    pub aside: (f64, f64),
    /// Meters which the vehicle can move aside per meter forward.
    pub swing: f64,
    /// Half of the width of the vehicle's path.
    pub half: f64,
    pub look: f64,
    pub speed: f64,
    pub length: f64,
    pub me: Owner,
}

/// Meters which a passing vehicle moves aside per meter forward.
pub const SWING: f64 = 0.8;

/// Same for a lane change at a speed.
pub fn drift(speed: f64) -> f64 {
    (1.3 / speed.max(0.1)).min(0.45)
}

impl Sweep {
    /// Right and left side of the path at a distance ahead.
    fn sides(&self, ahead: f64) -> (f64, f64) {
        let reach = self.swing * ahead.max(0.0);
        let to = self.aside.0 + (self.aside.1 - self.aside.0).clamp(-reach, reach);
        (to - self.half, to + self.half)
    }
}

/// Points along a course, dense nearby.
#[derive(Default)]
pub struct Scratch {
    points: Vec<(f64, DVec2, DVec2, f64)>,
    near: Vec<u32>,
    /// For other lookups.
    pub close: Vec<u32>,
    pub found: Vec<Ahead>,
}

impl Scratch {
    /// Finds everything in the way, nearest first.  Returns how many bodies
    /// were tested.
    pub fn sweep(&mut self, space: &Space, course: &Course, s: &Sweep) -> usize {
        self.found.clear();
        self.points.clear();
        let mut d = 0.0;
        let mut height = 0.0;
        while d < s.look + 4.0 {
            let (p, t) = course.at(s.x + d);
            if d == 0.0 {
                height = p.z;
            }
            self.points.push((d, p.truncate(), t, p.z));
            d += if d < 24.0 { 4.0 } else { 8.0 };
        }
        let wide = s.aside.0.abs().max(s.aside.1.abs()) + s.half + 1.0;
        space.near(self.points.iter().map(|p| p.1), wide, &mut self.near);
        for &i in &self.near {
            let b = &space.bodies[i as usize];
            if b.owner == s.me || (b.z - height).abs() > LEVEL + s.look * 0.04 {
                continue;
            }
            let found = if b.owner == Owner::Player {
                self.test_long(&b.rect, b.z, b.velocity, b.owner, s)
            } else {
                self.test(&b.rect, b.z, b.velocity, b.owner, s)
            };
            self.found.extend(found);
        }
        self.found.sort_by(|a, b| a.gap.total_cmp(&b.gap));
        self.near.len()
    }

    /// Like [`Self::test`], piece by piece, since a long vehicle may stand at an
    /// angle to the course, or in a bend.
    fn test_long(
        &self,
        rect: &Rect,
        z: f64,
        velocity: DVec2,
        owner: Owner,
        s: &Sweep,
    ) -> Option<Ahead> {
        let n = (rect.half.x / 1.5).ceil().max(1.0);
        let half = DVec2::new(rect.half.x / n, rect.half.y);
        let pieces = (0..n as usize).filter_map(|k| {
            let along = (2.0 * k as f64 + 1.0) * half.x - rect.half.x;
            let center = rect.center + rect.axis * along;
            self.test(
                &Rect {
                    center,
                    half,
                    ..*rect
                },
                z,
                velocity,
                owner,
                s,
            )
        });
        pieces.reduce(|a, b| {
            let gap = a.gap.min(b.gap);
            let near = if b.gap < a.gap { &b } else { &a };
            Ahead {
                gap,
                depth: (a.gap + a.depth).max(b.gap + b.depth) - gap,
                left: a.left.max(b.left),
                right: a.right.min(b.right),
                ..*near
            }
        })
    }

    pub fn test(
        &self,
        rect: &Rect,
        z: f64,
        velocity: DVec2,
        owner: Owner,
        s: &Sweep,
    ) -> Option<Ahead> {
        let k = self
            .points
            .iter()
            .enumerate()
            .map(|(k, p)| (p.1.distance_squared(rect.center), k))
            .min_by(|a, b| a.0.total_cmp(&b.0))?
            .1;
        // Another road passes over or under.
        if (self.points[k].3 - z).abs() > LEVEL {
            return None;
        }
        // Refine on the two neighboring stretches.
        let mut best = (f64::MAX, 0.0, 0.0, DVec2::X);
        for j in [k.saturating_sub(1), k] {
            let Some(&(d1, p1, t1, _)) = self.points.get(j + 1) else {
                continue;
            };
            let (d0, p0, _, _) = self.points[j];
            let step = p1 - p0;
            let length = step.length();
            if length < 1e-6 {
                continue;
            }
            let t = step / length;
            let mut along = (rect.center - p0).dot(t);
            // The course goes on behind the first point.
            if j > 0 {
                along = along.max(0.0);
            }
            let along = along.min(length);
            let q = p0 + t * along;
            let gap = q.distance_squared(rect.center);
            if gap < best.0 {
                let left = t.perp_dot(rect.center - q);
                let mean = if along > length / 2.0 {
                    (t + t1).normalize_or(t)
                } else {
                    t
                };
                best = (gap, d0 + (d1 - d0) * along / length, left, mean);
            }
        }
        let (_, along, left, t) = best;
        let (reach, half) = (rect.reach(t), rect.reach(t.perp()));
        let gap = along - reach;
        if gap > s.look || along + reach < -s.length {
            return None;
        }
        if matches!(owner, Owner::Gate(_)) && t.dot(rect.axis.perp()) < 0.3 {
            return None;
        }
        let facing = rect.axis.dot(t);
        let sides = s.sides(gap);
        let sides = if facing < -0.8 && matches!(owner, Owner::Vehicle(_)) {
            (sides.0 + 0.2, sides.1 - 0.2)
        } else {
            sides
        };
        let sides = if owner == Owner::Player {
            // Corners swing out in a turn, and the player's vehicle stays put.
            let (a, b) = (k.saturating_sub(1), (k + 1).min(self.points.len() - 1));
            let (a, b) = (&self.points[a], &self.points[b]);
            let bend = a.2.angle_to(b.2).abs() / (b.0 - a.0).max(1.0);
            let swing = 0.15 + (8.0 * bend).min(0.7);
            (sides.0 - swing, sides.1 + swing)
        } else {
            sides
        };
        let speed = velocity.dot(t);
        let drift = velocity.dot(t.perp());
        // Seconds until this vehicle gets there.
        let arrive = (gap / s.speed.max(3.0)).clamp(0.0, 4.0);
        let soft = matches!(owner, Owner::Walker(_));
        let mut span = (left - half, left + half);
        if drift.abs() > 0.2 && gap > 0.0 {
            let later = drift * arrive;
            if soft {
                span = (span.0.min(span.0 + later), span.1.max(span.1 + later));
            }
            // Gone before this vehicle arrives.
            let clear = if drift > 0.0 {
                (sides.1 - (left - half)) / drift
            } else {
                (sides.0 - (left + half)) / drift
            };
            let slow = s.speed < 1.0;
            if !slow && clear + 0.8 < arrive {
                return None;
            }
        }
        if span.0 > sides.1 || span.1 < sides.0 {
            return None;
        }
        if gap < 0.0 {
            // Beside this vehicle: only what is ahead of the bumper counts,
            // and one of the two gives way.
            let front = along + reach;
            const MARGIN: f64 = 0.3;
            let touching = left - half < sides.1 - MARGIN && left + half > sides.0 + MARGIN;
            let behind = match (owner, s.me) {
                (Owner::Vehicle(a), Owner::Vehicle(b)) if front.abs() < 0.5 => a > b,
                _ => front < 0.3,
            };
            if behind || !touching {
                return None;
            }
        }
        Some(Ahead {
            owner,
            gap: gap.max(0.0),
            depth: 2.0 * reach,
            left: left + half,
            right: left - half,
            speed,
            facing,
        })
    }
}

impl Temper {
    /// The intelligent driver model.
    pub fn follow(&self, v: f64, wanted: f64, gap: f64, lead: f64) -> f64 {
        let free = 1.0 - (v / wanted.max(0.1)).powi(4);
        let close = v * (v - lead) / (2.0 * (self.accel * self.brake).sqrt());
        let desired = self.standoff + (v * self.headway + close).max(0.0);
        self.accel * (free - (desired / gap.max(0.1)).powi(2))
    }

    /// Acceleration to be behind the rear of someone in the lane beside, now
    /// `gap` meters ahead, when both lanes become one after `left` meters.
    pub fn fall_back(&self, v: f64, gap: f64, lead: f64, left: f64) -> f64 {
        let time = (left / v.max(1.0)).max(0.7);
        let short = self.standoff + v * self.headway * 0.5 - gap - (lead - v) * time;
        (-2.0 * short / (time * time)).clamp(-4.5, self.accel)
    }

    pub fn cruise(&self, v: f64, wanted: f64) -> f64 {
        if v > wanted {
            // Coast or brake lightly down to a lower speed.
            return ((wanted - v) * 0.8).max(-self.brake);
        }
        self.accel * (1.0 - (v / wanted.max(0.1)).powi(4))
    }

    /// Acceleration to stop `gap` meters ahead.
    pub fn stop(&self, v: f64, wanted: f64, gap: f64) -> f64 {
        if gap <= 0.1 {
            return if v > 0.0 { -(v / 0.4).min(6.0) } else { 0.0 };
        }
        let need = v * v / (2.0 * gap);
        // Hold a steady rate once braking begins, and creep up to the point.
        if need > self.brake * 0.7 {
            return -(need * 1.05);
        }
        let creep = (2.0 * self.brake * 0.6 * gap).sqrt();
        self.cruise(v, wanted.min(creep.max(0.4)))
    }
}

/// A bumper this far past the stop line, in meters, is in the intersection.
pub const OVER: f64 = -0.5;

/// A vehicle on the way through an intersection.
#[derive(Clone, Debug)]
pub struct Claim {
    pub owner: Owner,
    pub mv: Option<u8>,
    pub arm: Option<u8>,
    /// Lane on the way out, when known.
    pub to: Option<u8>,
    /// Meters from the front bumper to the stop line; negative once past.
    pub ahead: f64,
    /// Length of the stretch between the stop line and the exit.
    pub span: f64,
    pub length: f64,
    pub speed: f64,
    pub accel: f64,
    /// Speed which others expect on the way to the line.
    pub pace: f64,
    pub rank: Rank,
    /// When the vehicle came to a stop at the line.
    pub since: Option<f64>,
    pub responding: bool,
    /// Whoever the vehicle stands behind.
    pub behind: Option<Owner>,
    /// First in that queue.
    pub root: Option<Owner>,
    /// Has stood behind someone for a while, short of others' ways.
    pub queued: bool,
    /// Has the right of way, but stands and waits for someone else.
    pub balks: bool,
    /// Stands until a train has passed.
    pub stays: bool,
}

/// Whether one vehicle waits for another to move, maybe through others.
fn follows(c: &Claim, me: Owner) -> bool {
    c.behind == Some(me) || c.root == Some(me)
}

/// Right of way, lowest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// Faces a red signal.
    Held,
    /// Turns right on red.
    RightOnRed,
    /// Leaves a driveway, or waits at a stop or yield sign.
    Minor,
    MinorRight,
    /// Turns left across oncoming traffic.
    Left,
    /// Takes turns.
    Equal,
    Major,
    /// Has a green arrow, or a green light and no turn to make.
    Protected,
}

pub fn rank(gate: &Gate, aspect: Option<Aspect>) -> Rank {
    let hub = &gate.hub;
    let (control, turn) = (gate.control, gate.turn);
    // A ramp or a turn lane past an island.
    let link = gate.arm.is_some_and(|a| hub.arms[a as usize].link);
    let joins = gate.mv.is_some_and(|m| hub.moves[m as usize].yields);
    if let Some(a) = aspect {
        return match a {
            Aspect::GreenArrow | Aspect::YellowArrow => Rank::Protected,
            Aspect::Green | Aspect::Yellow if turn != Turn::Left && !joins => Rank::Protected,
            Aspect::Green | Aspect::Yellow | Aspect::FlashingYellowArrow => Rank::Left,
            Aspect::FlashingYellow if turn == Turn::Left => Rank::Left,
            Aspect::FlashingYellow => Rank::Major,
            Aspect::FlashingRed => Rank::Minor,
            Aspect::Red if turn == Turn::Right => Rank::RightOnRed,
            Aspect::Red => Rank::Held,
        };
    }
    match control {
        Control::AllWayStop => Rank::Equal,
        Control::MinorStop | Control::Yield if turn == Turn::Right => Rank::MinorRight,
        Control::MinorStop | Control::Yield => Rank::Minor,
        _ if link && hub.merge => Rank::Minor,
        _ if link && turn == Turn::Right => Rank::MinorRight,
        _ if link && turn == Turn::Left => Rank::Minor,
        _ if turn == Turn::Left => Rank::Left,
        _ => Rank::Major,
    }
}

/// Seconds to cover a distance from a speed, up to a street's usual speed.
fn time_over(d: f64, v: f64, accel: f64, top: f64) -> f64 {
    if d <= 0.0 {
        return 0.0;
    }
    let top = top.max(v).max(2.0);
    let ramp = (top * top - v * v) / (2.0 * accel);
    if d < ramp {
        ((v * v + 2.0 * accel * d).sqrt() - v) / accel
    } else {
        (top - v) / accel + (d - ramp) / top
    }
}

/// Seconds until someone else has covered `past` meters.
fn time_out(c: &Claim, past: f64) -> f64 {
    match c.owner {
        _ if c.stays => f64::INFINITY,
        // Only the player knows whether the bus speeds up.
        Owner::Player => past / c.speed.max(0.5),
        _ => time_over(past, c.speed, c.accel.min(1.5), 9.0),
    }
}

/// Whether a vehicle may cross everyone else's way through an intersection.
/// `me` is the vehicle's own claim.
pub fn clear(hub: &Hub, me: &Claim, others: &[Claim], margin: f64) -> bool {
    let Some(mine) = me.mv else {
        // A way the graph lacks, e.g., out of a bus station: wait for an
        // empty intersection.
        return others.iter().all(|c| {
            c.owner == me.owner
                || c.arm.is_some() && c.arm == me.arm
                || c.ahead > 25.0
                || c.ahead < -c.span
                || c.rank <= Rank::RightOnRed && c.ahead > OVER
        });
    };
    let top = match hub.moves[mine as usize].turn {
        Turn::Through => 13.0,
        Turn::Left => 7.0,
        _ => 5.0,
    };
    others.iter().all(|c| {
        if c.owner == me.owner {
            return true;
        }
        let inside = c.ahead < OVER;
        let (Some(theirs), Some(zone)) =
            (c.mv, c.mv.and_then(|m| hub.zone(mine as usize, m as usize)))
        else {
            // The graph may lack the way of the player's bus.
            let comes = c.owner == Owner::Player && c.arm != me.arm && c.rank > me.rank;
            if c.mv.is_none() && !inside && comes {
                let end = time_over(me.ahead + me.span + me.length, me.speed, me.accel, top);
                return time_over(c.ahead, c.speed, c.accel, c.pace) > end + margin * 0.4;
            }
            return c.mv.is_some() || !inside;
        };
        let their_zone = hub.zone(theirs as usize, mine as usize).unwrap_or(zone);
        let to_zone = c.ahead + their_zone.start;
        let joins = hub.moves[mine as usize].to == hub.moves[theirs as usize].to;
        let past = c.ahead + their_zone.end + if joins { 2.0 } else { c.length };
        if past < 0.0 {
            return true;
        }
        let begin = time_over(me.ahead + zone.start, me.speed, me.accel, top);
        // A player who crept past the line still waits for a turn.
        let creeps = c.owner == Owner::Player && c.since.is_some() && c.rank == me.rank;
        let inside = inside && !(creeps && c.speed < 0.3 && to_zone > 0.3);
        if inside {
            if follows(c, me.owner) {
                return true;
            }
            // Two who wait for each other inside: one of them goes.
            let waits = c.speed < 0.3 && c.ahead + their_zone.start > 0.3;
            if waits && me.ahead < OVER && me.speed < 0.3 && order(me.owner) < order(c.owner) {
                return true;
            }
            // Two past their lines at red keep watching each other.
            let alike = (-4.0..OVER).contains(&me.ahead);
            if c.queued && to_zone > 0.3 || !alike && overshot(c, to_zone) {
                return true;
            }
            // Someone already crossing goes first.
            return time_out(c, past) + 0.3 < begin;
        }
        // Someone at the end of a queue lets others through in front.
        if c.queued && !c.responding {
            return true;
        }
        if c.balks && (!me.balks || order(me.owner) < order(c.owner)) {
            return true;
        }
        let first = match c.rank.cmp(&me.rank) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
            // Whoever is inside already goes first.
            std::cmp::Ordering::Equal if me.ahead < OVER => false,
            std::cmp::Ordering::Equal => match (c.since, me.since) {
                (Some(a), Some(b)) => (a, order(c.owner)) < (b, order(me.owner)),
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (None, None) => (c.ahead, order(c.owner)) < (me.ahead, order(me.owner)),
            },
        };
        if !first && !c.responding {
            return true;
        }
        if c.rank <= Rank::RightOnRed {
            return true;
        }
        // Waiting vehicles of equal rank go one at a time.
        if c.rank == Rank::Equal && c.since.is_none() && c.ahead > 12.0 {
            return true;
        }
        let end = time_over(me.ahead + zone.end + me.length, me.speed, me.accel, top);
        // The player's bus is long, and may not slow down for others.
        let end = end + if c.owner == Owner::Player { 1.5 } else { 0.0 };
        let arrive = time_over(to_zone, c.speed, c.accel.min(1.5), c.pace);
        if joins {
            // Leave room to speed up in front of them.
            return arrive > end + margin * 0.6 || time_out(c, past) + 0.5 < begin;
        }
        arrive > end + margin * 0.4
    })
}

/// Whether a vehicle already stands in the player's way.
pub fn obstructs(hub: &Hub, me: &Claim, others: &[Claim]) -> bool {
    others.iter().any(|c| {
        let zone = c.owner == Owner::Player && c.ahead + c.span > 0.0;
        let zone = zone
            .then(|| hub.zone(me.mv? as usize, c.mv? as usize))
            .flatten();
        zone.is_some_and(|z| me.ahead + z.start < 0.3 && me.ahead + z.end + me.length > 0.0)
    })
}

fn order(o: Owner) -> u32 {
    match o {
        Owner::Vehicle(i) => i,
        _ => u32::MAX,
    }
}

/// Where two ways join without a stop, whoever yields keeps behind the others
/// who come first, and everyone keeps behind the player's bus.  Lists gaps,
/// speeds, and meters left to where they meet.
pub fn ahead_of_merge<'a>(
    hub: &'a Hub,
    me: &'a Claim,
    others: &'a [Claim],
) -> impl Iterator<Item = (f64, f64, f64)> + 'a {
    let mine = me.mv.map(usize::from);
    let near = me.ahead < 60.0_f64.max(me.speed * 5.0);
    let yields = mine.is_some_and(|m| hub.moves[m].yields);
    others
        .iter()
        .filter(move |c| hub.merge && near && c.owner != me.owner && c.mv != me.mv)
        .filter(move |c| (yields || c.owner == Owner::Player) && !follows(c, me.owner))
        .filter_map(move |c| {
            let (a, b) = (mine?, c.mv? as usize);
            let same = c.to.is_none() || me.to.is_none() || c.to == me.to;
            if !same || hub.moves[a].to != hub.moves[b].to {
                return None;
            }
            let (x, y) = (hub.zone(a, b)?, hub.zone(b, a)?);
            let front = (me.ahead + x.end) - (c.ahead + y.end);
            let left = (me.ahead + x.start).max(0.0);
            // Meters which they gain on the way there.
            let time = (left / me.speed.max(3.0)).clamp(1.5, 4.0);
            // In a crawling queue, whoever is ahead goes first.
            let mut closing = (c.speed - me.speed - 2.0).max(0.0) * time;
            // Whoever crawls takes a gap in dense traffic, and drivers farther
            // back make room.
            if c.owner != Owner::Player {
                closing = closing.min(35.0);
            }
            // In front of the player, the rear needs room, too.
            let lead = if c.owner == Owner::Player {
                let gain = (me.speed - c.speed).max(0.0) * time;
                (me.length + 2.0 - gain).max(1.0)
            } else {
                1.0
            };
            (front > -lead - closing).then_some((front - c.length, c.speed, left))
        })
}

/// What a driver decides at an intersection.
pub enum Decision {
    Go,
    /// Stop this many meters ahead.
    Stop(f64),
}

/// `limit` is the hardest braking the driver accepts for a yellow light.
pub fn decide(
    gate: &Gate,
    me: &Claim,
    others: &[Claim],
    aspect: Option<(Aspect, f64)>,
    temper: &Temper,
    now: f64,
) -> Decision {
    let line = me.ahead - 0.3;
    let hold = |d: f64| Decision::Stop(d.max(0.0));
    if me.ahead < OVER {
        // Inside: a waiting left turn finishes once the way is clear.
        if me.rank == Rank::Left
            && let Some(point) = waiting_point(gate, me)
            && me.ahead + point > if me.speed < 1.0 { -4.0 } else { -2.0 }
            && !clear(&gate.hub, me, others, temper.margin * 0.7)
        {
            return hold(me.ahead + point);
        }
        let red = matches!(aspect, Some((Aspect::Red, _)));
        // After the light turns red, only someone who still moves through
        // keeps a left turn waiting.
        if red
            && gate.turn == Turn::Left
            && let Some(point) = waiting_point(gate, me)
            && me.ahead + point > -4.0
        {
            let turning = Claim {
                rank: Rank::Left,
                ..me.clone()
            };
            let crosses = |c: &Claim| {
                let one = std::slice::from_ref(c);
                c.ahead < OVER && c.speed > 0.5 && !clear(&gate.hub, &turning, one, 0.0)
            };
            if others.iter().any(crosses) {
                return hold(me.ahead + point);
            }
        }
        // Whoever stands just past the line when the light turns red waits for
        // a gap.
        let short = me.ahead > -4.0 && !obstructs(&gate.hub, me, others);
        if red && me.speed < 0.5 && short {
            let last = Claim {
                rank: Rank::Minor,
                ..me.clone()
            };
            if !clear(&gate.hub, &last, others, temper.margin) {
                return hold(0.0);
            }
        }
        return Decision::Go;
    }
    let braking = me.speed * me.speed / (2.0 * me.ahead.max(0.1));
    let pause = if temper.careless { 0.0 } else { 0.8 };
    let stopped = me.since.is_some_and(|t| now - t > pause);
    if let Some((a, since)) = aspect {
        let late = temper.careless && since < 1.2 && me.speed > 6.0;
        match a {
            Aspect::Yellow | Aspect::YellowArrow if braking < 2.8 && !late => return hold(line),
            Aspect::Red if me.rank == Rank::RightOnRed => {
                if !stopped || !clear(&gate.hub, me, others, temper.margin + 1.0) {
                    return hold(line);
                }
                return Decision::Go;
            }
            // Too late to stop: the all-red interval covers the rest.
            Aspect::Red if since < 1.0 && braking > 4.5 => return Decision::Go,
            Aspect::Red => return hold(line),
            Aspect::FlashingRed if !stopped => return hold(line),
            _ if a.go() && me.speed < 0.3 && since < temper.react => return hold(line),
            _ => {}
        }
        if me.rank == Rank::Left && me.ahead < 40.0 {
            if clear(&gate.hub, me, others, temper.margin * 0.7) {
                return Decision::Go;
            }
            // Pull into the intersection to wait, one car at a time.
            let queued = others.iter().any(|c| {
                c.owner != me.owner && c.mv == me.mv && c.ahead < OVER && -c.ahead < c.span * 0.6
            });
            return match waiting_point(gate, me) {
                Some(p) if !queued && a.go() => hold(me.ahead + p),
                _ => hold(line),
            };
        }
        // Behind a flashing red light, everyone else goes first.
        if me.rank == Rank::Minor && !clear(&gate.hub, me, others, temper.margin) {
            return hold(line);
        }
        // Even on green, let someone finish who is still inside.
        if me.ahead < 30.0 && !vacated(&gate.hub, me, others) {
            return hold(line);
        }
        return Decision::Go;
    }
    match gate.control {
        Control::AllWayStop | Control::MinorStop if !stopped => hold(line),
        // Freeway traffic follows whoever joins, and never stops at a line.
        _ if gate.hub.merge => Decision::Go,
        _ if me.rank >= Rank::Major => {
            if me.ahead < 25.0 && !vacated(&gate.hub, me, others) {
                hold(line)
            } else {
                Decision::Go
            }
        }
        _ => {
            if me.ahead < 35.0 && !clear(&gate.hub, me, others, temper.margin) {
                hold(line)
            } else {
                Decision::Go
            }
        }
    }
}

/// Whether someone waits at a red light with the bumper just past the line,
/// short of a zone which starts `to_zone` meters ahead.
fn overshot(c: &Claim, to_zone: f64) -> bool {
    c.rank == Rank::Held && c.speed < 0.3 && c.ahead > -4.0 && to_zone > 0.3
}

/// Whether everyone inside will be gone in time.
pub fn vacated(hub: &Hub, me: &Claim, others: &[Claim]) -> bool {
    let Some(mine) = me.mv else {
        return others.iter().all(|c| {
            let same = c.arm.is_some() && c.arm == me.arm;
            c.owner == me.owner || c.ahead > OVER || same || c.ahead < -c.span
        });
    };
    others.iter().all(|c| {
        if c.owner == me.owner || c.ahead >= OVER {
            return true;
        }
        if follows(c, me.owner) {
            return true;
        }
        let Some(theirs) = c.mv else {
            // Where the bus goes from here, only the player knows.
            return c.owner != Owner::Player || c.arm == me.arm || c.ahead < -c.span;
        };
        let (Some(zone), Some(their)) = (
            hub.zone(mine as usize, theirs as usize),
            hub.zone(theirs as usize, mine as usize),
        ) else {
            return true;
        };
        // An oncoming left turn which waits for a gap stays short of the
        // zone.  One from the cross street has yet to finish.
        let from = |m: u8| hub.arms[hub.moves[m as usize].from as usize].dir;
        let oncoming = from(mine).dot(from(theirs)) < -0.5;
        let waits = c.rank == Rank::Left && c.speed < 0.5 && c.ahead + their.start > 0.3;
        let to_zone = c.ahead + their.start;
        if oncoming && waits || c.queued && to_zone > 0.3 || overshot(c, to_zone) {
            return true;
        }
        let joins = hub.moves[mine as usize].to == hub.moves[theirs as usize].to;
        // A long vehicle stands across the way until the rear is in line.
        let past = c.ahead
            + if joins {
                their.end.max(their.start + c.length)
            } else {
                their.end + c.length
            };
        // A bus may swing wide, and cross sooner than the lanes do.
        let swing = if c.owner == Owner::Player { 12.0 } else { 0.0 };
        let start = me.ahead + (zone.start - swing).max(0.0);
        past < 0.0
            || (joins || c.speed > 0.5)
                && time_out(c, past) < time_over(start, me.speed, me.accel, 14.0) + 0.5
    })
}

/// Whether someone has waited long at a side street to join the same way out.
pub fn pleads(hub: &Hub, me: &Claim, others: &[Claim], now: f64) -> bool {
    let out = |c: &Claim| c.mv.map(|m| hub.moves[m as usize].to);
    others.iter().any(|c| {
        matches!(c.rank, Rank::Minor | Rank::MinorRight | Rank::Left)
            && c.owner != me.owner
            && c.arm != me.arm
            && (-0.5..2.0).contains(&c.ahead)
            && c.since.is_some_and(|t| now - t > 15.0)
            && out(c) == out(me)
    })
}

/// Whether everyone in the intersection who conflicts with a move stands.
pub fn stalled(hub: &Hub, me: &Claim, others: &[Claim]) -> bool {
    others.iter().all(|c| {
        c.owner == me.owner
            || c.ahead > OVER
            || c.speed < 0.3
            || matches!((me.mv, c.mv), (Some(a), Some(b)) if !hub.conflict(a as usize, b as usize))
    })
}

/// Meters past the stop line where a left turn waits for oncoming traffic.
pub fn waiting_point(gate: &Gate, me: &Claim) -> Option<f64> {
    let mine = me.mv? as usize;
    let hub = &gate.hub;
    let first = (0..hub.moves.len())
        .filter_map(|m| {
            let opposing = hub.arms[hub.moves[m].from as usize].dir;
            let own = hub.arms[hub.moves[mine].from as usize].dir;
            (own.dot(opposing) < -0.5).then(|| hub.zone(mine, m))?
        })
        .map(|z| z.start)
        .fold(f64::INFINITY, f64::min);
    (first.is_finite() && first > 5.0).then_some(first - 2.0)
}

pub type Claims = rustc_hash::FxHashMap<JunctionIx, Vec<Claim>>;
