//! The operator out of the seat: the walk-around, the luggage bays, and tips.

use std::f32::consts::{FRAC_PI_2, PI};

use glam::{DVec2, DVec3, Vec2, Vec3};
use rtd_ops::input::Action;
use rtd_passengers::{
    Attendant, Bag, BagPlace, BagWork, EventKind, LuggageBay, OperatorAction, RiderId, Tone,
};

use super::{PLAYER, Sim, TICK_DT};

/// Room between a person's middle and the side of the vehicle.
const ELBOW: f64 = 0.35;
const REACH: f64 = 1.9;
/// Seconds to look over one item of the inspection.
const LOOK: f64 = 1.6;
/// Seconds from the seat of a train to the front door.
const TO_DOOR: f64 = 5.0;
/// Seconds of help at the plate before a train leaves whoever does not move.
const HELPS: f64 = 300.0;
/// Seconds to pace off the reflectors' distances, and to come back.
const PACE: f64 = 45.0;

/// Something in reach.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Seat,
    /// Index into `VehicleSpec::luggage_doors`.
    Bay(usize),
    /// The next bag of a rider.
    Bags(RiderId),
    /// The front door, from outside.
    Entrance,
    /// Riders in line, and seats for them.
    Line(usize, usize),
    Tip(RiderId, u32),
    /// Id of a section of the inspection.
    Section(String),
    /// To set the reflectors out, or to pick them up.
    Reflectors(bool),
    /// To fold the bridge plate out to a high block, or away.
    Plate(bool),
}

#[derive(Clone, Debug)]
struct Work {
    /// A section of the inspection, or the reflectors.
    on: Target,
    left: f64,
    total: f64,
}

/// The operator on the ground.
#[derive(Clone, Debug)]
pub struct Foot {
    pub pos: DVec3,
    /// Radians counterclockwise from east.
    facing: f64,
    pub target: Option<Target>,
    work: Option<Work>,
    seen: Vec<String>,
    around: bool,
}

/// The operator on foot, as the camera sees them.
#[derive(Clone, Copy, Debug)]
pub struct OnFoot {
    pub feet: DVec3,
    /// Lifts or carries a bag.
    pub lifts: bool,
    /// More bags wait.
    pub bags: bool,
    /// Meters which a camera behind the operator keeps from the middle of the
    /// vehicle.
    pub berth: f64,
    /// Where they look first, in radians from the heading of the vehicle.
    pub look: f32,
}

/// Sides of the vehicle to inspect: the section, meters behind the front as a
/// share of the length, and the side.
const SIDES: [(&str, f64, f64); 4] = [
    ("approach", 0.0, 0.0),
    ("curb_side", 0.5, -1.0),
    ("rear", 1.0, 0.0),
    ("street_side", 0.5, 1.0),
];

fn body(sim: &Sim, p: DVec3) -> DVec3 {
    let s = sim.player.lead();
    s.orientation.inverse() * (p - s.position)
}

fn world(sim: &Sim, p: DVec3) -> DVec3 {
    let s = sim.player.lead();
    s.position + s.orientation * p
}

fn half(sim: &Sim) -> f64 {
    f64::from(sim.spec.width) / 2.0
}

fn front_door(sim: &Sim) -> DVec3 {
    let x = sim.spec.doors.first().map_or(1.0, |d| f64::from(d.offset));
    DVec3::new(-x, -half(sim), 0.0)
}

/// Right-hand bays, in the order in which riders know them.
pub fn curb_bays(spec: &rtd_core::vehicle::VehicleSpec) -> impl Iterator<Item = usize> + '_ {
    (0..spec.luggage_doors.len()).filter(|&i| spec.luggage_doors[i].right_side)
}

/// Seconds before a rider puts the money away.
const TIP_WAITS: f64 = 9.0;

/// A tip which waits for an answer.
#[derive(Clone, Copy, Debug)]
pub struct Tip {
    pub rider: RiderId,
    pub cents: u32,
    pub extra_effort: bool,
    pub until: f64,
}

impl Sim {
    /// Why the operator cannot leave the seat now.
    fn must_stay(&self) -> Option<&'static str> {
        if self.speed().abs() > 0.05 {
            Some("Stop first.")
        } else if self.rail() {
            if self.beside_plate().is_none() {
                Some("Stay in the cab, except to help customers at a high block.")
            } else if !self.controls.parking_brake {
                Some("Set the parking brake before you leave the cab.")
            } else {
                None
            }
        } else if !self.controls.parking_brake {
            Some("Set the parking brake before you leave the seat.")
        } else if self.player.lead().doors.first().is_some_and(|&d| d < 0.9) {
            Some("Open the front door first.")
        } else {
            None
        }
    }

    /// Leaves the seat, or sits down again.  Returns why not.
    pub fn walk(&mut self) -> Option<&'static str> {
        if self.rail() && self.foot.is_some() {
            if self.controls.ramp || self.player.lead().ramp > 0.0 {
                return Some("Fold the bridge plate away first.");
            }
            self.foot = None;
            return None;
        }
        if let Some(f) = &self.foot {
            if f.pos.distance(world(self, front_door(self))) > 3.0 {
                return Some("Walk back to the front door first.");
            }
            self.foot = None;
            self.controls.doors_open[0] = true;
            return None;
        }
        let stay = self.must_stay();
        if stay.is_none() {
            let ground = front_door(self) - DVec3::Y * 0.9;
            let at = self.beside_plate().map_or(ground, |p| p.0.as_dvec3());
            self.foot = Some(Foot {
                pos: world(self, at),
                facing: 0.0,
                target: None,
                work: None,
                seen: Vec::new(),
                around: false,
            });
        }
        stay
    }

    /// In the axes of the first car, where the operator stands to handle the
    /// bridge plate, and the way to face.
    pub fn beside_plate(&self) -> Option<(Vec3, f32)> {
        let cabin = self.riders.cabin(PLAYER).filter(|_| self.rail())?;
        let door = &cabin.cars[0].doors[cabin.door_at_ramp()?];
        let side = door.sill.y.signum();
        let at = Vec3::new(door.sill.x + 0.2, -0.3 * side, door.plate?);
        Some((at, side * FRAC_PI_2))
    }

    /// Where an operator who leaves the seat looks first, in radians from the
    /// heading of the vehicle.
    fn first_look(&self) -> f32 {
        self.beside_plate().map_or(PI, |p| p.1)
    }

    /// Moves the operator on foot; `wish` is forward and left, at most 1 long.
    pub fn stride(&mut self, wish: Vec2, heading: f64, dt: f64) {
        let lifts = self.riders.attendant(PLAYER).is_some_and(Attendant::busy);
        let Some(mut f) = self.foot.take() else {
            return;
        };
        if f.work.is_none() && !lifts && !self.rail() {
            f.facing = heading;
            let step = DVec2::from_angle(heading).rotate(wish.as_dvec2()) * dt;
            let to = f.pos + step.extend(0.0);
            // Steps back from a door at a walk, and may stand below an open one.
            let aside = self.outside(to) - to;
            let most = if step != DVec2::ZERO || self.bays_move() {
                1.4 * dt + step.length()
            } else {
                0.0
            };
            f.pos = self.on_ground(to + aside.clamp_length_max(most));
        }
        self.foot = Some(f);
    }

    fn bays_move(&self) -> bool {
        let doors = self.player.lead().luggage_doors.iter();
        let mut wanted = self.controls.luggage_doors_open.iter().zip(doors);
        wanted.any(|(&open, &now)| if open { now < 0.98 } else { now > 0.0 })
    }

    /// The operator on foot, `f` of a physics step after the last one.
    pub fn on_foot(&self, f: f64) -> Option<OnFoot> {
        let mut feet = self.foot.as_ref()?.pos;
        let lifter = self.riders.attendant(PLAYER).filter(|a| a.busy());
        if let Some(a) = lifter {
            feet = self.on_ground(a.before.0.lerp(a.pos, self.tick_fraction(f)));
        }
        let bays = self.controls.luggage_doors_open.contains(&true);
        let sweep = if bays { LuggageBay::SWEEP } else { 0.0 };
        Some(OnFoot {
            feet,
            lifts: lifter.is_some(),
            bags: self.riders.bags_wait(PLAYER),
            berth: half(self) + ELBOW + f64::from(sweep),
            look: self.first_look(),
        })
    }

    /// The nearest place for a person outside the vehicle: slides along the
    /// nearest face.
    fn outside(&self, p: DVec3) -> DVec3 {
        let b = body(self, p);
        let (side, back) = (self.side(b), f64::from(self.spec.length) + ELBOW);
        if b.y.abs() >= side || b.x >= ELBOW || b.x <= -back {
            return p;
        }
        let out = [
            (side - b.y.abs(), DVec3::new(b.x, side.copysign(b.y), b.z)),
            (ELBOW - b.x, DVec3::new(ELBOW, b.y, b.z)),
            (b.x + back, DVec3::new(-back, b.y, b.z)),
        ];
        let nearest = out.iter().min_by(|a, b| a.0.total_cmp(&b.0));
        nearest.map_or(p, |o| world(self, o.1))
    }

    /// The same place, on the road, a curb, or a platform.
    pub fn on_ground(&self, p: DVec3) -> DVec3 {
        let world = self.world.as_ref();
        let hit = world.and_then(|w| w.ground_within(p.truncate(), p.z, 1.2));
        p.with_z(hit.map_or(self.player.lead().position.z, |h| h.z))
    }

    /// How far from the middle of the vehicle a person beside `b` has to stay:
    /// farther beside a bay whose door is up or on the way.
    fn side(&self, b: DVec3) -> f64 {
        let doors = &self.player.lead().luggage_doors;
        let swings = self.spec.luggage_doors.iter().enumerate().any(|(i, d)| {
            let moves =
                self.controls.luggage_doors_open[i] || doors.get(i).is_some_and(|d| *d > 0.0);
            let along = (b.x + f64::from(d.offset)).abs();
            moves && d.right_side == (b.y < 0.0) && along < f64::from(d.width) / 2.0 + ELBOW
        });
        let sweep = if swings { LuggageBay::SWEEP } else { 0.0 };
        half(self) + ELBOW + f64::from(sweep)
    }

    /// Runs with every tick.
    pub(super) fn step_foot(&mut self) {
        for e in &self.heard {
            if let EventKind::TipOffered {
                cents,
                extra_effort,
            } = e.kind
            {
                self.tips.push(Tip {
                    rider: e.rider,
                    cents,
                    extra_effort,
                    until: self.time + TIP_WAITS,
                });
            }
        }
        // A rider whom nobody answers puts the money away.
        let now = self.time;
        if let Some(i) = self.tips.iter().position(|t| t.until < now) {
            let t = self.tips.remove(i);
            self.reply_to_tip(t.rider, false, Tone::Curt);
        }
        if self.rail() {
            let target = self.plate_target();
            if let Some(f) = &mut self.foot {
                f.target = target;
            }
            return;
        }
        if !self.porter.busy() {
            let base = self.player.lead().position.z;
            let at = self.foot.as_ref();
            let at = at.map(|f| (f.pos.with_z(base), f.facing as f32));
            self.riders.post_operator(PLAYER, at);
        }
        let lifts = self.riders.attendant(PLAYER).filter(|a| a.busy());
        let lifts = lifts.map(|a| self.on_ground(a.pos));
        let Some(mut f) = self.foot.take() else {
            return;
        };
        if let Some(pos) = lifts {
            f.pos = pos;
            f.target = f.target.filter(|t| matches!(t, Target::Bags(_)));
            self.foot = Some(f);
            return;
        }
        f.target = self.target(&f);
        if let Some(w) = &mut f.work {
            w.left -= TICK_DT;
            if w.left <= 0.0 {
                let on = w.on.clone();
                f.work = None;
                match on {
                    Target::Section(id) => {
                        self.inspect(&id);
                        f.seen.push(id);
                    }
                    Target::Reflectors(out) => self.act(Action::SetReflectors(out)),
                    _ => {}
                }
            }
        }
        let b = body(self, f.pos);
        for (id, x, y) in SIDES {
            let at = DVec2::new(-x * f64::from(self.spec.length), y * (half(self) + 1.0));
            if b.truncate().distance(at) < 3.0 && !f.seen.iter().any(|s| s == id) {
                f.seen.push(id.into());
            }
        }
        if !f.around && SIDES.iter().all(|s| f.seen.iter().any(|x| x == s.0)) {
            f.around = true;
            self.act(Action::WalkAround);
        }
        self.foot = Some(f);
    }

    fn plate_target(&self) -> Option<Target> {
        let wanted = self.riders.plate_wanted(PLAYER) || self.plate_lesson;
        match (self.controls.ramp, self.player.lead().ramp) {
            (false, r) if r <= 0.0 && !wanted => Some(Target::Seat),
            (false, r) if r <= 0.0 => Some(Target::Plate(true)),
            (true, r) if r >= 1.0 && !wanted => Some(Target::Plate(false)),
            _ => None,
        }
    }

    fn inspect(&mut self, section: &str) {
        let list = &self.ops.inspection;
        let items: Vec<String> = list
            .list
            .section
            .iter()
            .filter(|s| s.id == section)
            .flat_map(|s| &s.item)
            .filter(|i| !list.is_checked(&i.id))
            .map(|i| i.id.clone())
            .collect();
        for i in items {
            self.act(Action::Inspect(i));
        }
    }

    fn unchecked(&self, section: &str) -> usize {
        let list = &self.ops.inspection;
        let items = list.list.section.iter().filter(|s| s.id == section);
        items
            .flat_map(|s| &s.item)
            .filter(|i| !list.is_checked(&i.id))
            .count()
    }

    /// Steps up to the next bag.  False while nobody waits, or another bag is
    /// in hand.
    pub fn stand_by_bags(&mut self) -> bool {
        let lifts = self.riders.attendant(PLAYER).is_none_or(Attendant::busy);
        let next = self.riders.next_bag(PLAYER).filter(|_| !lifts);
        let Some(work) = next.and_then(|r| self.riders.bag_work(PLAYER, r, None)) else {
            return false;
        };
        let bay = self.cabins[0].interior.bays[usize::from(work.bay)].door;
        let at =
            self.bay_position(bay) - DVec3::Y * (self.side(self.bay_position(bay)) - half(self));
        let at = self.on_ground(world(self, at));
        let Some(mut f) = self.foot.take() else {
            return false;
        };
        f.pos = at;
        f.target = next.map(Target::Bags);
        self.foot = Some(f);
        true
    }

    /// Whose bag is in reach: the one at the operator's feet, or else the next
    /// in turn, from beside an open bay.
    fn bag_in_reach(&self, f: &Foot) -> Option<RiderId> {
        let near = |p: DVec3| (p - f.pos).truncate().length();
        let feet = self.riders.riders().iter().filter_map(|r| {
            let on_ground = |b: &Bag| match b.place {
                BagPlace::Ground { pos, .. } => Some(near(pos)),
                _ => None,
            };
            let away = r.bags.iter().filter_map(on_ground);
            let away = away.min_by(f64::total_cmp).filter(|a| *a < 1.0)?;
            self.riders.bag_work(PLAYER, r.id, Some(f.pos))?;
            Some((away, r.id))
        });
        let feet = feet.min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1);
        feet.or_else(|| {
            let open = curb_bays(&self.spec).filter(|&i| {
                self.player
                    .lead()
                    .luggage_doors
                    .get(i)
                    .is_some_and(|d| *d > 0.98)
            });
            let beside = |i: usize| near(world(self, self.bay_position(i))) < REACH + 0.6;
            open.into_iter()
                .any(beside)
                .then(|| self.riders.next_bag(PLAYER))?
        })
    }

    fn bay_position(&self, i: usize) -> DVec3 {
        let d = &self.spec.luggage_doors[i];
        let side = if d.right_side { -1.0 } else { 1.0 };
        DVec3::new(-f64::from(d.offset), side * half(self), 0.0)
    }

    fn target(&self, f: &Foot) -> Option<Target> {
        if let Some(t) = self.tips.first() {
            return Some(Target::Tip(t.rider, t.cents));
        }
        let near = |p: DVec3| (p - f.pos).truncate().length();
        let entrance = near(world(self, front_door(self))) < 1.7;
        let bay = (0..self.spec.luggage_doors.len())
            .map(|i| (near(world(self, self.bay_position(i))), i))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|b| b.0 < REACH);
        if (entrance || bay.is_some())
            && let Some(l) = self.riders.line_and_seats(PLAYER)
            && !l.asked
            && self.riders.bags_wait(PLAYER)
        {
            return Some(Target::Line(l.waiting, l.seats));
        }
        if let Some(r) = self.bag_in_reach(f) {
            return Some(Target::Bags(r));
        }
        if let Some((_, i)) = bay {
            return Some(Target::Bay(i));
        }
        let b = body(self, f.pos).truncate();
        if entrance {
            let open = self.controls.doors_open[0];
            return Some(if open == self.riders.bags_wait(PLAYER) {
                Target::Entrance
            } else {
                Target::Seat
            });
        }
        let status = self.ops.status();
        let rear = DVec2::new(-f64::from(self.spec.length), 0.0);
        if (status.trouble.is_some() || status.reflectors_out) && b.distance(rear) < 3.0 {
            let out = !status.reflectors_out;
            if out || status.trouble.is_none() {
                return Some(Target::Reflectors(out));
            }
        }
        let pre_trip = matches!(
            self.ops.phase(),
            rtd_ops::output::Phase::PreTrip | rtd_ops::output::Phase::Report
        );
        SIDES
            .iter()
            .find(|(id, x, y)| {
                let length = f64::from(self.spec.length);
                let at = DVec2::new(-x * length, y * half(self));
                let reach = if *y == 0.0 { 3.0 } else { length * 0.42 };
                pre_trip && b.distance(at) < reach && self.unchecked(id) > 0
            })
            .map(|s| Target::Section(s.0.into()))
    }

    /// What pressing the key would do, and the progress of work under way.
    pub fn prompt(&self) -> Option<(String, Option<f32>)> {
        let f = self.foot.as_ref()?;
        let (out, ramp) = (self.controls.ramp, self.player.lead().ramp);
        if self.rail() && ramp > 0.0 && ramp < 1.0 {
            return Some(if out {
                ("Folding the bridge plate out".into(), Some(ramp))
            } else {
                ("Folding the bridge plate away".into(), Some(1.0 - ramp))
            });
        }
        if let Some(w) = &f.work {
            let done = 1.0 - w.left / w.total;
            let text = match w.on {
                Target::Reflectors(true) => "Setting the reflectors out",
                Target::Reflectors(_) => "Picking the reflectors up",
                _ => "Looking closely",
            };
            return Some((text.into(), Some(done as f32)));
        }
        let text = match f.target.as_ref()? {
            Target::Seat if self.rail() => "Go back to the cab".into(),
            Target::Seat => "Board, and sit down".into(),
            Target::Plate(true) => "Fold out the bridge plate".into(),
            Target::Plate(false) => "Fold the bridge plate away".into(),
            Target::Bay(i) if self.controls.luggage_doors_open[*i] => "Close the bay".into(),
            Target::Bay(_) => "Open the bay".into(),
            Target::Bags(r) => return self.bag_prompt(*r, f.pos),
            Target::Entrance if self.controls.doors_open[0] => {
                "Close the entrance while you handle bags".into()
            }
            Target::Entrance => "Open the entrance".into(),
            Target::Line(waiting, seats) => {
                format!("Count the line: {waiting} customers for {seats} seats")
            }
            Target::Tip(_, cents) => {
                format!("Decline the ${} tip politely", f64::from(*cents) / 100.0)
            }
            Target::Reflectors(true) => "Set the reflectors out".into(),
            Target::Reflectors(false) => "Pick the reflectors up".into(),
            Target::Section(id) => {
                let list = &self.ops.inspection.list.section;
                let title = &list.iter().find(|s| s.id == *id)?.title;
                format!("Inspect: {}", title.to_lowercase())
            }
        };
        Some((text, None))
    }

    fn bag_prompt(&self, rider: RiderId, near: DVec3) -> Option<(String, Option<f32>)> {
        let bag = |id: (RiderId, u8)| {
            let r = self.riders.rider(id.0)?;
            Some(r.bags.get(usize::from(id.1))?.describe())
        };
        if let Some(a) = self.riders.attendant(PLAYER).filter(|a| a.busy()) {
            let name = a.load.and_then(bag);
            let done = a.activity.elapsed / a.activity.duration?.max(0.1);
            let text = name.map_or("Lifting".into(), |n| format!("Lifting {n}"));
            return Some((text, Some(done.clamp(0.0, 1.0))));
        }
        let BagWork {
            bag: id,
            loads,
            in_the_way,
            ..
        } = self.riders.bag_work(PLAYER, rider, Some(near))?;
        let name = bag(id)?;
        let text = if loads {
            let to = self.riders.rider(rider)?.journey.destination;
            let stops = &self.riders.cabin(PLAYER)?.plan.stops;
            format!("Load {name} for {}", stops.get(usize::from(to))?.name)
        } else if in_the_way {
            format!("Move {name} out of the way")
        } else {
            format!("Hand over {name}")
        };
        Some((text, None))
    }

    /// Does what the prompt says.
    pub fn use_target(&mut self) {
        let Some(target) = self.foot.as_ref().and_then(|f| f.target.clone()) else {
            return;
        };
        match target {
            Target::Seat => {
                self.walk();
            }
            Target::Bay(i) => {
                let open = &mut self.controls.luggage_doors_open[i];
                *open = !*open;
                if !self.controls.luggage_doors_open.contains(&true) {
                    self.act(Action::CheckBays);
                }
            }
            Target::Bags(rider) => {
                let near = self.foot.as_ref().map(|f| f.pos);
                let work = self.riders.bag_work(PLAYER, rider, near);
                let bay = work.map(|w| w.bay);
                self.talk(OperatorAction::HandleBags { rider, bay });
            }
            Target::Entrance => {
                let open = &mut self.controls.doors_open[0];
                *open = !*open;
            }
            Target::Line(..) => self.talk(OperatorAction::CountLine),
            Target::Tip(rider, _) => self.answer_tip(rider, false),
            Target::Section(id) => {
                let total = self.unchecked(&id) as f64 * LOOK;
                if let Some(f) = &mut self.foot
                    && f.work.is_none()
                {
                    f.work = Some(Work {
                        on: Target::Section(id),
                        left: total,
                        total,
                    });
                }
            }
            Target::Plate(out) => self.controls.ramp = out,
            Target::Reflectors(_) => {
                if let Some(f) = &mut self.foot
                    && f.work.is_none()
                {
                    f.work = Some(Work {
                        on: target,
                        left: PACE,
                        total: PACE,
                    });
                }
            }
        }
    }

    /// What the second key would do.
    pub fn other_prompt(&self) -> Option<&'static str> {
        let target = self.foot.as_ref()?.target.as_ref()?;
        matches!(target, Target::Tip(..)).then_some("Accept")
    }

    /// Does what the prompt offers beside the first choice.
    pub fn use_other(&mut self) {
        let target = self.foot.as_ref().and_then(|f| f.target.clone());
        if let Some(Target::Tip(rider, _)) = target {
            self.answer_tip(rider, true);
        }
    }

    fn answer_tip(&mut self, rider: RiderId, accepted: bool) {
        self.reply_to_tip(rider, accepted, Tone::Warm);
    }

    fn reply_to_tip(&mut self, rider: RiderId, accepted: bool, tone: Tone) {
        self.tips.retain(|t| t.rider != rider);
        self.act(Action::ReplyToTip {
            rider: rider.0,
            accepted,
        });
        self.talk(OperatorAction::ReplyToTip {
            rider,
            accepted,
            tone,
        });
    }
}

/// Works the bays, or the bridge plate, without the player.
#[derive(Clone, Copy, Debug, Default)]
pub struct Porter {
    /// On the way out, at work, or on the way back.
    out: bool,
    checked: bool,
    /// Seconds from the seat toward the front door of a train.
    walked: f64,
    /// Seconds for which customers have needed the plate at this stop.
    helped: f64,
}

impl Porter {
    pub fn busy(&self) -> bool {
        self.out
    }

    /// Whether the operator of a train goes through the door of the cab.
    pub fn at_cab_door(&self) -> bool {
        self.walked > 0.0 && self.walked < 3.0
    }

    /// Whether the operator of a train has reached the front door.
    pub fn at_plate(&self) -> bool {
        self.walked >= TO_DOOR
    }

    fn lay_plate(&mut self, sim: &mut Sim) {
        if sim.autopilot.is_none() || sim.speed().abs() > 0.05 {
            *self = Self::default();
            return;
        }
        let wanted = sim.riders.plate_wanted(PLAYER) && self.helped < HELPS;
        let out = sim.player.lead().ramp > 0.0;
        if wanted {
            self.helped += TICK_DT;
        }
        let step = if wanted || out { TICK_DT } else { -TICK_DT };
        self.walked = (self.walked + step).clamp(0.0, TO_DOOR);
        sim.controls.ramp = wanted && self.at_plate();
        self.out = self.walked > 0.0;
    }

    /// Runs with every tick.
    pub fn step(&mut self, sim: &mut Sim) {
        if sim.foot.is_some() {
            *self = Self::default();
            return;
        }
        if sim.rail() {
            self.lay_plate(sim);
            return;
        }
        let waits = sim.riders.bags_wait(PLAYER);
        if !self.out {
            let here = sim.riders.cabin(PLAYER).and_then(|c| c.berthed);
            let gets_off = sim
                .riders
                .aboard(PLAYER)
                .any(|r| here.is_some_and(|h| usize::from(r.journey.destination) <= h));
            if !waits || here.is_none() || gets_off || sim.speed().abs() > 0.05 {
                return;
            }
            self.out = true;
            self.checked = true;
        }
        sim.controls.parking_brake = true;
        if sim.riders.attendant(PLAYER).is_none() {
            if !waits {
                self.out = false;
                return;
            }
            sim.riders.hold_line(PLAYER);
            sim.controls.doors_open[0] = true;
            if sim.player.lead().doors.first().is_none_or(|&d| d > 0.9) {
                sim.riders.attend(PLAYER, TICK_DT as f32);
            }
            return;
        }
        sim.riders.attend(PLAYER, TICK_DT as f32);
        if let Some((door, opens)) = sim.riders.bay_in_hand(PLAYER) {
            sim.controls.luggage_doors_open[door] = opens;
            self.checked &= !opens;
        }
        let shut = sim.player.lead().luggage_doors.iter().all(|&d| d < 0.02);
        let done = !waits && shut;
        if done && !self.checked {
            self.checked = true;
            sim.act(Action::CheckBays);
        }
        // The entrance stays closed until the operator comes back.
        sim.controls.doors_open[0] = done;
        if let Some(t) = sim.tips.first().copied()
            && t.until - sim.time < TIP_WAITS - 2.0
        {
            // A few operators take any tip, but not on the player's record.
            let lax = sim.autopilot.is_some() && t.rider.0 % 6 == 0;
            sim.answer_tip(t.rider, t.extra_effort || lax);
        }
        self.out = sim.riders.attendant(PLAYER).is_some();
    }
}
