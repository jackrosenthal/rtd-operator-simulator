//! The operator on the ground, who moves bags between the curb and the bays.

use std::collections::VecDeque;
use std::f64::consts::{FRAC_PI_2, PI};

use glam::{DVec3, Vec3};
use rand::RngExt;

use crate::activity::{Activity, ActivityKind, Place};
use crate::baggage::{BagPlace, CLEAR_OF_DOOR, STANDOFF, at_work};
use crate::event::EventKind;
use crate::speech::Act;
use crate::world::{HOLDER, Phase, World};
use crate::{RiderId, VehicleId};

/// A rider, and an index into `Rider::bags`.
pub type BagId = (RiderId, u8);

/// Meters per second, on foot beside the vehicle.
const PACE: f32 = 1.5;
/// Seconds to pick up a bag, and to set one down.
const PICK_UP: f32 = 1.0;
pub(crate) const SET_DOWN: f32 = 1.2;

/// The operator, out of the seat.
#[derive(Clone, Debug)]
pub struct Attendant {
    /// World position, at the height of the vehicle's wheels.
    pub pos: DVec3,
    /// Radians counterclockwise from the world's x axis.
    pub facing: f32,
    /// Position and facing one step ago.
    pub before: (DVec3, f32),
    pub speed: f32,
    pub activity: Activity,
    /// In the operator's hands.
    pub load: Option<BagId>,
    /// The bay in use.
    pub bay: Option<u8>,
    job: Option<Job>,
    /// The way to a place to stand, without a bag.
    way: VecDeque<DVec3>,
}

#[derive(Clone, Debug)]
struct Job {
    bag: BagId,
    bay: usize,
    loads: bool,
    step: Step,
    path: VecDeque<DVec3>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// Walks to the bag, or to the bay.
    Going,
    /// Takes the bag off the ground, or out of the bay.
    Taking,
    Carrying,
    /// Puts the bag into the bay, or on the ground.
    Placing,
}

/// The next step for a rider's bags.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BagWork {
    pub bag: BagId,
    pub bay: u8,
    /// Into the bay, rather than out.
    pub loads: bool,
    /// The bag belongs to somebody who rides on, and lies in front of the bag
    /// which the rider wants.
    pub in_the_way: bool,
}

/// The line at the door, and the room aboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Places {
    pub waiting: usize,
    pub seats: usize,
    /// Everybody past the last seat has said whether standing suits them.
    pub asked: bool,
}

impl Attendant {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    fn act(&mut self, kind: ActivityKind, duration: Option<f32>) {
        if self.activity.kind != kind || duration.is_some() {
            self.activity = Activity::new(kind, duration);
        }
    }

    /// Moves along `path`.  Returns whether the end is reached.
    fn walk(&mut self, path: &mut VecDeque<DVec3>, dt: f32) -> bool {
        if path.is_empty() {
            return true;
        }
        let turn = crate::world::advance(&mut self.pos, path, PACE * dt);
        if let Some(facing) = turn {
            self.facing = facing;
        }
        let done = path.is_empty();
        self.speed = if done { 0.0 } else { PACE };
        self.act(
            if done {
                ActivityKind::Stand
            } else {
                ActivityKind::Walk
            },
            None,
        );
        done
    }
}

impl World {
    /// The operator, when out of the seat.
    pub fn attendant(&self, vehicle: VehicleId) -> Option<&Attendant> {
        self.cabin(vehicle)?.attendant.as_ref()
    }

    /// Puts the operator at a world position, facing a direction, or back in
    /// the seat.  An operator with a bag to move finishes that work first.
    pub fn post_operator(&mut self, vehicle: VehicleId, at: Option<(DVec3, f32)>) {
        let Some(c) = self.cabin_index(Some(vehicle)) else {
            return;
        };
        self.cabins[c].line_waits = false;
        let old = &mut self.cabins[c].attendant;
        if old.as_ref().is_some_and(Attendant::busy) {
            return;
        }
        *old = at.map(|(pos, facing)| match old.take() {
            Some(a) => Attendant { pos, facing, ..a },
            None => Attendant {
                pos,
                facing,
                before: (pos, facing),
                speed: 0.0,
                activity: Activity::new(ActivityKind::Stand, None),
                load: None,
                bay: None,
                job: None,
                way: VecDeque::new(),
            },
        });
    }

    /// Whether the operator has bags to move, or somebody waits at a bay.
    pub fn bags_wait(&self, vehicle: VehicleId) -> bool {
        let outside = |b: &crate::Bag| matches!(b.place, BagPlace::Ground { .. });
        self.person_at_bay(vehicle)
            || self.attendant(vehicle).is_some_and(Attendant::busy)
            || self
                .riders
                .iter()
                .any(|r| r.journey.vehicle == Some(vehicle) && r.bags.iter().any(outside))
    }

    /// The rider gets off here, or has done so.
    pub(crate) fn claims(&self, c: usize, i: usize) -> bool {
        let j = &self.riders[i].journey;
        let here = self.cabins[c].berthed;
        self.riders[i].plan.phase == Phase::Retrieving
            || j.boarded.is_some() && here.is_some_and(|b| usize::from(j.destination) <= b)
    }

    /// Whose bags come next: those who got off, and then those who board, each
    /// in the order in which they came.
    pub fn next_bag(&self, vehicle: VehicleId) -> Option<RiderId> {
        let c = self.cabin_index(Some(vehicle))?;
        let ours = self.riders.iter();
        let ours = ours.filter(|r| r.journey.vehicle == Some(vehicle));
        ours.filter(|r| self.work_for(c, r.id, None).is_some())
            .min_by(|a, b| {
                let key = |r: &crate::Rider| (r.plan.phase != Phase::Retrieving, r.plan.bag_since);
                let (a, b) = (key(a), key(b));
                a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
            })
            .map(|r| r.id)
    }

    /// What the operator would do now for a rider's bags.  Bags go into the
    /// open bay nearest to `near`, or else where they come out most easily.
    pub fn bag_work(
        &self,
        vehicle: VehicleId,
        rider: RiderId,
        near: Option<DVec3>,
    ) -> Option<BagWork> {
        self.work_for(self.cabin_index(Some(vehicle))?, rider, near)
    }

    fn work_for(&self, c: usize, rider: RiderId, near: Option<DVec3>) -> Option<BagWork> {
        let i = self.index(rider)?;
        let r = &self.riders[i];
        let cabin = &self.cabins[c];
        if r.plan.phase == Phase::Retrieving {
            return cabin.bay_lines.iter().enumerate().find_map(|(b, line)| {
                let wanted = line.stowed.iter().any(|s| s.0 == rider);
                let &bag = line.stowed.last().filter(|_| wanted && cabin.bay_open(b))?;
                Some(BagWork {
                    bag,
                    bay: b as u8,
                    loads: false,
                    in_the_way: !self.index(bag.0).is_some_and(|o| self.claims(c, o)),
                })
            });
        }
        if self.claims(c, i) {
            return None;
        }
        let left_out = |b: &crate::Bag| matches!(b.place, BagPlace::Ground { .. });
        let k = r.bags.iter().position(left_out)?;
        let open = (0..cabin.bay_lines.len()).filter(|&b| cabin.bay_open(b));
        let bay = match near {
            Some(p) => open.min_by(|&a, &b| {
                let away = |b: usize| self.sill(c, b).distance(p);
                away(a).total_cmp(&away(b))
            }),
            None => {
                let bag = self.lying((rider, k as u8))?;
                let away = |b: usize| (4.0 * self.sill(c, b).distance(bag)) as u32;
                open.min_by_key(|&b| (self.burial(c, b, r.journey.destination), away(b)))
            }
        }?;
        Some(BagWork {
            bag: (rider, k as u8),
            bay: bay as u8,
            loads: true,
            in_the_way: false,
        })
    }

    fn sill(&self, c: usize, bay: usize) -> DVec3 {
        self.cabins[c].to_world(0, self.cabins[c].cars[0].bays[bay].sill.with_z(0.0))
    }

    /// How badly a bag for `destination` fits into a bay: bags for earlier
    /// stops which it would bury, whether it lies with its like, and how many
    /// layers fill the bay.
    fn burial(&self, c: usize, bay: usize, destination: u16) -> (usize, bool, usize) {
        let stowed = &self.cabins[c].bay_lines[bay].stowed;
        let stops = || {
            let owners = stowed.iter().filter_map(|s| self.index(s.0));
            owners.map(|i| self.riders[i].journey.destination)
        };
        (
            stops().filter(|&d| d < destination).count(),
            !stowed.is_empty() && !stops().any(|d| d == destination),
            stowed.len() / 6,
        )
    }

    /// Starts on the next bag of a rider.  Without an operator on the ground,
    /// nobody lifts the bag.
    pub(crate) fn handle_bags(&mut self, c: usize, rider: RiderId, bay: Option<u8>) {
        let Some(mut a) = self.cabins[c].attendant.take() else {
            return;
        };
        if a.job.is_none()
            && let Some(mut w) = self.work_for(c, rider, None)
        {
            if let Some(b) = bay.filter(|&b| {
                let there = usize::from(b) < self.cabins[c].bay_lines.len();
                w.loads && there && self.cabins[c].bay_open(b.into())
            }) {
                w.bay = b;
            }
            let mut job = Job {
                bag: w.bag,
                bay: w.bay.into(),
                loads: w.loads,
                step: Step::Going,
                path: VecDeque::new(),
            };
            let to = if w.loads {
                self.lying(w.bag).map(|at| self.beside(c, at))
            } else {
                Some(self.at_sill(c, job.bay))
            };
            if let Some(to) = to {
                job.path = self.way(c, a.pos, to);
                a.bay = Some(w.bay);
                a.job = Some(job);
            }
        }
        self.cabins[c].attendant = Some(a);
    }

    fn lying(&self, bag: BagId) -> Option<DVec3> {
        let r = &self.riders[self.index(bag.0)?];
        match r.bags.get(usize::from(bag.1))?.place {
            BagPlace::Ground { pos, .. } => Some(pos),
            _ => None,
        }
    }

    /// Where to stand to handle a bag on the ground, facing the vehicle.
    pub(crate) fn beside(&self, c: usize, bag: DVec3) -> DVec3 {
        bag + self.outward(c) * f64::from(STANDOFF)
    }

    fn at_sill(&self, c: usize, bay: usize) -> DVec3 {
        self.sill(c, bay) + self.outward(c) * f64::from(at_work(1.72))
    }

    /// From one place beside the vehicle to another, around the bags on the
    /// ground.
    fn way(&self, c: usize, from: DVec3, to: DVec3) -> VecDeque<DVec3> {
        let out = self.outward(c);
        let along = DVec3::new(-out.y, out.x, 0.0);
        let flat = |p: DVec3| ((p - to).dot(along), (p - to).dot(out));
        let start = flat(from);
        let (low, high) = (start.0.min(0.0), start.0.max(0.0));
        if high - low < 0.3 {
            return VecDeque::from([to]);
        }
        let bags = self.riders.iter().flat_map(|r| &r.bags);
        let lane = bags
            .filter_map(|b| match b.place {
                BagPlace::Ground { pos, .. } => {
                    Some((flat(pos), f64::from(0.5 * b.size[0] + 0.25)))
                }
                _ => None,
            })
            .filter(|((x, y), half)| x + half > low && x - half < high && *y < 6.0)
            .map(|((_, y), _)| y + f64::from(STANDOFF))
            .fold(start.1.max(0.0), f64::max);
        let turn = |x: f64| to + along * x + out * lane;
        VecDeque::from([turn(start.0), turn(0.0), to])
    }

    /// Away from the vehicle's side with the bays, level.
    fn outward(&self, c: usize) -> DVec3 {
        let side = self.cabins[c].cars[0].bays[0].sill.y.signum();
        let a = self.cabins[c].heading(0, 0.0) + f64::from(side) * FRAC_PI_2;
        DVec3::new(a.cos(), a.sin(), 0.0)
    }

    pub(crate) fn toward(&self, c: usize) -> f32 {
        let o = self.outward(c);
        (o.y.atan2(o.x) + PI) as f32
    }

    fn put(&mut self, bag: BagId, place: BagPlace) {
        if let Some(i) = self.index(bag.0)
            && let Some(b) = self.riders[i].bags.get_mut(usize::from(bag.1))
        {
            b.place = place;
        }
    }

    /// Seconds to swing a bag over the sill.
    fn lift_time(&mut self, bag: BagId, loads: bool) -> f32 {
        let Some(i) = self.index(bag.0) else {
            return 1.0;
        };
        let r = &mut self.riders[i];
        let mass = r.bags.get(usize::from(bag.1)).map_or(0.0, |b| b.mass);
        let search = if loads {
            0.0
        } else {
            r.plan.rng.random_range(0.0..1.5)
        };
        2.7 + 0.05 * mass + search
    }

    /// Goes on with the bag in hand.
    pub(crate) fn work_bags(&mut self, c: usize, dt: f32) {
        let Some(mut a) = self.cabins[c].attendant.take() else {
            return;
        };
        a.activity.elapsed += dt;
        if let Some(mut job) = a.job.take() {
            if self.go_on(c, &mut a, &mut job, dt) {
                a.bay = None;
            } else {
                a.job = Some(job);
            }
        }
        self.cabins[c].attendant = Some(a);
    }

    /// Returns whether the job is done.
    fn go_on(&mut self, c: usize, a: &mut Attendant, job: &mut Job, dt: f32) -> bool {
        let timed = a.activity.duration.is_some_and(|d| a.activity.elapsed >= d);
        match job.step {
            Step::Going => {
                // The owner may have taken the bag back.
                if job.loads && self.lying(job.bag).is_none() {
                    return true;
                }
                if !a.walk(&mut job.path, dt) {
                    return false;
                }
                a.facing = self.toward(c);
                a.load = Some(job.bag);
                job.step = Step::Taking;
                if job.loads {
                    a.act(ActivityKind::PickUpBag, Some(PICK_UP));
                } else {
                    let t = self.lift_time(job.bag, false);
                    a.act(ActivityKind::RetrieveBag, Some(t));
                    self.cabins[c].bay_lines[job.bay]
                        .stowed
                        .retain(|s| *s != job.bag);
                }
                self.put(job.bag, BagPlace::Operator);
            }
            Step::Taking if timed => {
                job.step = Step::Carrying;
                let to = if job.loads {
                    self.at_sill(c, job.bay)
                } else {
                    self.beside(c, self.slot(c, job.bay, job.bag))
                };
                job.path = self.way(c, a.pos, to);
            }
            Step::Carrying => {
                if !a.walk(&mut job.path, dt) {
                    return false;
                }
                a.facing = self.toward(c);
                job.step = Step::Placing;
                if job.loads {
                    let t = self.lift_time(job.bag, true);
                    a.act(ActivityKind::StowBag, Some(t));
                } else {
                    a.act(ActivityKind::SetDownBag, Some(SET_DOWN));
                }
            }
            Step::Placing if timed => {
                a.load = None;
                a.act(ActivityKind::Stand, None);
                if job.loads {
                    self.put(job.bag, BagPlace::Bay(job.bay as u8));
                    self.cabins[c].bay_lines[job.bay].stowed.push(job.bag);
                    self.cabins[c].bags_loaded = true;
                    self.finish_stowing(c, job.bag, job.bay as u8);
                } else {
                    let pos = a.pos - self.outward(c) * f64::from(STANDOFF);
                    let facing = a.facing;
                    self.put(job.bag, BagPlace::Ground { pos, facing });
                    if let Some(i) = self.index(job.bag.0) {
                        let claimed = self.claims(c, i);
                        self.riders[i].plan.bag_since = self.clock;
                        self.emit(
                            i,
                            EventKind::BagSetOut {
                                bag: job.bag.1,
                                claimed,
                            },
                        );
                    }
                }
                return true;
            }
            Step::Taking | Step::Placing => {}
        }
        false
    }

    /// Works the bays for a computer operator, who comes when bags wait, and
    /// returns to the seat after the last one.  Call with every step.  The
    /// caller moves the doors; see `bay_in_hand`.
    pub fn attend(&mut self, vehicle: VehicleId, dt: f32) {
        let Some(c) = self.cabin_index(Some(vehicle)) else {
            return;
        };
        if self.cabins[c].bay_lines.is_empty() {
            return;
        }
        let stands = self.cabins[c].berthed.is_some() && self.cabins[c].speed.abs() < 0.05;
        let door = self.cabins[c].outside(0, 0);
        let waits = self.bags_wait(vehicle);
        self.cabins[c].line_waits = waits && stands || self.cabins[c].attendant.is_some();
        let Some(a) = &self.cabins[c].attendant else {
            if waits && stands {
                self.post_operator(vehicle, Some((door, self.toward(c))));
            }
            return;
        };
        if a.busy() {
            return;
        }
        let pos = a.pos;
        let away = |b: &usize| self.sill(c, *b).distance(pos);
        let next = (0..self.cabins[c].bay_lines.len())
            .filter(|&b| match waits {
                true => !self.cabins[c].bay_open(b),
                false => !self.cabins[c].bay_shut(b),
            })
            .min_by(|a, b| away(a).total_cmp(&away(b)));
        if next.is_none() && waits {
            if !self.places(c).asked {
                self.count_line(c);
            }
            if let Some(rider) = self.next_bag(vehicle) {
                self.handle_bags(c, rider, None);
                return;
            }
        }
        // Stands by a bay until the door has moved, or somebody brings a bag.
        let line = self.cabins[c].bay_lines.iter();
        let busiest = line.enumerate().max_by_key(|(_, l)| l.waiting.len());
        let by = next.or(busiest.map(|l| l.0).filter(|_| waits));
        let to = by.map_or(door, |b| {
            self.sill(c, b) + self.outward(c) * f64::from(CLEAR_OF_DOOR)
        });
        let toward = self.toward(c);
        let way = self.way(c, pos, to);
        let Some(mut a) = self.cabins[c].attendant.take() else {
            return;
        };
        if a.way.back() != Some(&to) {
            a.way = way;
        }
        let mut path = std::mem::take(&mut a.way);
        let there = pos.distance(to) < 0.05 || a.walk(&mut path, dt);
        a.way = path;
        if there {
            a.facing = toward;
            a.speed = 0.0;
            a.act(ActivityKind::Stand, None);
        }
        a.bay = by.map(|b| b as u8).filter(|_| there);
        if by.is_some() || !there {
            self.cabins[c].attendant = Some(a);
        }
    }

    /// Whether riders at the door wait to board.  Lasts until the next call of
    /// `attend` or `post_operator`.
    pub fn hold_line(&mut self, vehicle: VehicleId) {
        if let Some(c) = self.cabin_index(Some(vehicle)) {
            self.cabins[c].line_waits = true;
        }
    }

    /// The door beside the operator, as an index into
    /// `VehicleSpec::luggage_doors`, while that door has to move, and whether
    /// to open.
    pub fn bay_in_hand(&self, vehicle: VehicleId) -> Option<(usize, bool)> {
        let c = self.cabin(vehicle)?;
        let a = c.attendant.as_ref().filter(|a| !a.busy())?;
        let bay = usize::from(a.bay?);
        let opens = self.bags_wait(vehicle);
        let moves = if opens {
            !c.bay_open(bay)
        } else {
            !c.bay_shut(bay)
        };
        moves.then_some((c.cars[0].bays[bay].door, opens))
    }

    /// What lies in a bay, the bag loaded last at the end.
    pub fn stowed(&self, vehicle: VehicleId, bay: usize) -> &[BagId] {
        let line = self.cabin(vehicle).and_then(|c| c.bay_lines.get(bay));
        line.map_or(&[], |l| &l.stowed)
    }

    /// The nearest free place on the ground beside a bay for a bag.
    pub(crate) fn slot(&self, c: usize, bay: usize, bag: BagId) -> DVec3 {
        let sill = self.cabins[c].cars[0].bays[bay].sill;
        let side = sill.y.signum();
        let long = self
            .index(bag.0)
            .and_then(|i| self.riders[i].bags.get(usize::from(bag.1)))
            .is_some_and(crate::Bag::ski_gear);
        let spot = |k: usize| {
            let k = k as f32;
            let (x, y) = if long {
                (-1.55, 1.35 + 0.26 * k)
            } else {
                // Short of the line at the entrance.
                (0.85 + 0.5 * (k % 2.0), 1.25 + 0.85 * (k / 2.0).floor())
            };
            self.cabins[c].to_world(0, Vec3::new(sill.x + x, sill.y + side * y, 0.0))
        };
        let room = if long { 0.2 } else { 0.45 };
        let taken = |p: DVec3| {
            let all = self.riders.iter().flat_map(|r| &r.bags);
            all.into_iter().any(|b| {
                matches!(b.place, BagPlace::Ground { pos, .. } if pos.truncate().distance(p.truncate()) < room)
            })
        };
        let spots = if long { 5 } else { 4 };
        (0..spots)
            .map(spot)
            .find(|&p| !taken(p))
            .unwrap_or_else(|| spot(spots - 1))
    }

    /// Riders who wait to board here, in the order in which they came.
    fn line(&self, c: usize) -> Vec<usize> {
        let cabin = &self.cabins[c];
        let waits = |r: &crate::Rider| {
            r.journey.vehicle == Some(cabin.id)
                && r.journey.boarded.is_none()
                && r.plan.other_route.is_none()
                && !r.plan.left_behind
                && cabin.berthed == Some(r.journey.origin.into())
                && r.plan.in_line.is_some()
                && matches!(
                    r.plan.phase,
                    Phase::Waiting | Phase::ToVehicle | Phase::Stowing | Phase::LoadingBike
                )
        };
        let mut line: Vec<usize> = (0..self.riders.len())
            .filter(|&i| waits(&self.riders[i]))
            .collect();
        let since = |i: usize| self.riders[i].plan.in_line.unwrap_or_default();
        line.sort_by(|&a, &b| since(a).total_cmp(&since(b)));
        line
    }

    /// Seats without a rider who stays aboard.
    fn free_seats(&self, c: usize) -> usize {
        let cabin = &self.cabins[c];
        let stays = |id: &RiderId| {
            let r = self.index(*id).map(|i| &self.riders[i].journey);
            *id == HOLDER
                || r.is_some_and(|j| cabin.berthed.is_none_or(|b| usize::from(j.destination) > b))
        };
        let taken = cabin.seats.iter().flatten().flatten();
        cabin.seat_count() - taken.filter(|id| stays(id)).count()
    }

    fn places(&self, c: usize) -> Places {
        let line = self.line(c);
        let seats = self.free_seats(c);
        let past = line.iter().skip(seats);
        Places {
            waiting: line.len(),
            seats,
            asked: past.copied().all(|i| self.riders[i].plan.stands.is_some()),
        }
    }

    /// What counting the line would show.
    pub fn line_and_seats(&self, vehicle: VehicleId) -> Option<Places> {
        Some(self.places(self.cabin_index(Some(vehicle))?))
    }

    /// Whether the rider can expect a seat, or agreed to stand.
    pub(crate) fn has_place(&self, c: usize, i: usize) -> bool {
        let r = &self.riders[i];
        r.journey.boarded.is_some()
            || r.plan.stands == Some(true)
            || self
                .line(c)
                .iter()
                .position(|&k| k == i)
                .is_none_or(|n| n < self.free_seats(c))
    }

    pub(crate) fn count_line(&mut self, c: usize) {
        let past: Vec<usize> = self
            .line(c)
            .split_off(self.places(c).seats.min(self.line(c).len()));
        for i in past {
            if self.riders[i].plan.stands.is_some() {
                continue;
            }
            // Those who travel together decide together.
            let leader = self.riders[i].leader.and_then(|l| self.index(l));
            let agreed = leader.and_then(|l| self.riders[l].plan.stands);
            let stops = &self.cabins[c].plan.stops;
            let j = &self.riders[i].journey;
            let [from, to] = [j.origin, j.destination].map(|s| &stops[usize::from(s)]);
            let minutes = (to.arrival.0 - from.departure.0) as f32 / 60.0;
            let p = &self.riders[i].person;
            let frail = p.needs_priority_seat() || p.is_older();
            let willing = (0.95 - 0.006 * minutes - if frail { 0.55 } else { 0.0 }).max(0.05);
            let stands = agreed.unwrap_or_else(|| self.chance(i, willing));
            self.riders[i].plan.stands = Some(stands);
            if agreed.is_none() {
                let answer = if stands {
                    Act::WillStand
                } else {
                    Act::NextTrip
                };
                self.say(i, answer, None);
            }
            if !stands {
                self.wait_for_next(i, c);
            }
        }
    }

    /// Leaves the line, and takes the bags back first.
    fn wait_for_next(&mut self, i: usize, c: usize) {
        let from = usize::from(self.riders[i].journey.origin);
        let stop = self.cabins[c].plan.stops[from].stop;
        self.emit(i, EventKind::GaveUpWaiting { stop });
        self.riders[i].plan.left_behind = true;
        self.leave_bay_line(i, c);
        let held = |b: &crate::Bag| !matches!(b.place, BagPlace::Hand | BagPlace::Forgotten);
        if self.riders[i].bags.iter().any(held) {
            self.join_bay_line(i, c, Phase::Retrieving);
        } else {
            let heading = self.cabins[c].heading(0, 0.0);
            self.walk_away(i, heading);
            self.riders[i].journey.vehicle = None;
        }
    }

    pub(crate) fn on_foot(&self, i: usize) -> Option<DVec3> {
        match self.riders[i].place {
            Place::Ground { pos, .. } => Some(pos),
            Place::Aboard { .. } => None,
        }
    }
}
