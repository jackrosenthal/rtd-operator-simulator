//! The operator out of the seat: the walk-around, the luggage bays, and tips.

use glam::{DVec2, DVec3, Vec2};
use rtd_ops::input::Action;
use rtd_passengers::{
    ActivityKind, Bag, BagKind, BagPlace, EventKind, OperatorAction, Place, RiderId, Tone,
};

use super::{PLAYER, Sim, TICK_DT};

/// Room between a person's middle and the side of the vehicle.
const ELBOW: f64 = 0.35;
const REACH: f64 = 1.9;
/// Seconds to look over one item of the inspection.
const LOOK: f64 = 1.6;
/// Seconds between the seat and the bays.
const WALK: f64 = 12.0;

/// Something in reach.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Seat,
    /// Index into `VehicleSpec::luggage_doors`.
    Bay(usize),
    Bags(RiderId),
    Tip(RiderId, u32),
    /// Id of a section of the inspection.
    Section(String),
}

#[derive(Clone, Debug)]
struct Work {
    section: String,
    left: f64,
    total: f64,
}

/// The operator on the ground.
#[derive(Clone, Debug)]
pub struct Foot {
    pub pos: DVec3,
    pub target: Option<Target>,
    work: Option<Work>,
    seen: Vec<String>,
    around: bool,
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

/// A tip which waits for an answer.
#[derive(Clone, Copy, Debug)]
pub struct Tip {
    pub rider: RiderId,
    pub cents: u32,
    pub until: f64,
}

impl Sim {
    /// Why the operator cannot leave the seat now.
    fn must_stay(&self) -> Option<&'static str> {
        if self.rail() {
            Some("The train needs an operator in the cab.")
        } else if self.speed().abs() > 0.05 {
            Some("Stop first.")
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
        if let Some(f) = &self.foot {
            if f.pos.distance(world(self, front_door(self))) > 3.0 {
                return Some("Walk back to the front door first.");
            }
            self.foot = None;
            return None;
        }
        let stay = self.must_stay();
        if stay.is_none() {
            self.foot = Some(Foot {
                pos: world(self, front_door(self) - DVec3::Y * 0.9),
                target: None,
                work: None,
                seen: Vec::new(),
                around: false,
            });
        }
        stay
    }

    /// Moves the operator on foot; `wish` is forward and left, at most 1 long.
    pub fn stride(&mut self, wish: Vec2, heading: f64, dt: f64) {
        let Some(mut f) = self.foot.take() else {
            return;
        };
        if f.work.is_none() {
            let step = DVec2::from_angle(heading).rotate(wish.as_dvec2()) * dt;
            let mut to = f.pos + step.extend(0.0);
            let mut b = body(self, to);
            let (side, back) = (half(self) + ELBOW, f64::from(self.spec.length) + ELBOW);
            if b.y.abs() < side && b.x < ELBOW && b.x > -back {
                // Slide along the nearest face.
                let out = [
                    (side - b.y.abs(), DVec3::new(b.x, side.copysign(b.y), b.z)),
                    (ELBOW - b.x, DVec3::new(ELBOW, b.y, b.z)),
                    (b.x + back, DVec3::new(-back, b.y, b.z)),
                ];
                if let Some(o) = out.iter().min_by(|a, b| a.0.total_cmp(&b.0)) {
                    b = o.1;
                }
                to = world(self, b);
            }
            let ground = self
                .world
                .as_ref()
                .and_then(|w| w.ground_within(to.truncate(), f.pos.z, 1.2));
            to.z = ground.map_or(self.player.lead().position.z, |h| h.z);
            f.pos = to;
        }
        self.foot = Some(f);
    }

    /// Runs with every tick.
    pub(super) fn step_foot(&mut self) {
        for e in &self.heard {
            if let EventKind::TipOffered { cents } = e.kind {
                self.tips.push(Tip {
                    rider: e.rider,
                    cents,
                    until: self.time + 9.0,
                });
            }
        }
        // A rider whom nobody answers puts the money away.
        let now = self.time;
        if let Some(i) = self.tips.iter().position(|t| t.until < now) {
            let t = self.tips.remove(i);
            self.answer_tip(t.rider, false);
        }
        let Some(mut f) = self.foot.take() else {
            return;
        };
        f.target = self.target(&f);
        if let Some(w) = &mut f.work {
            w.left -= TICK_DT;
            if w.left <= 0.0 {
                let id = w.section.clone();
                f.work = None;
                self.inspect(&id);
                f.seen.push(id);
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

    /// Riders at the head of a line beside a bay, with bags to move.
    fn at_bays(&self) -> Vec<(RiderId, DVec3)> {
        let list = self.riders.riders().iter().filter(|r| {
            r.journey.vehicle == Some(PLAYER)
                && matches!(
                    r.activity.kind,
                    ActivityKind::WaitAtBay | ActivityKind::StowBag | ActivityKind::RetrieveBag
                )
        });
        list.filter_map(|r| match r.place {
            Place::Ground { pos, .. } => Some((r.id, pos)),
            Place::Aboard { .. } => None,
        })
        .collect()
    }

    /// Steps up to the first rider with bags.  False while nobody waits.
    pub fn stand_by_bags(&mut self) -> bool {
        let Some((_, at)) = self.at_bays().first().copied() else {
            return false;
        };
        let away = self.player.lead().orientation * DVec3::new(1.1, -0.8, 0.0);
        let Some(mut f) = self.foot.take() else {
            return false;
        };
        f.pos = at + away;
        f.target = self.target(&f);
        self.foot = Some(f);
        true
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
        let bay = (0..self.spec.luggage_doors.len())
            .map(|i| (near(world(self, self.bay_position(i))), i))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|b| b.0 < REACH);
        if let Some((_, i)) = bay {
            let open = self.controls.luggage_doors_open[i];
            let waiting = self
                .at_bays()
                .into_iter()
                .filter(|r| near(r.1) < REACH + 0.6)
                .min_by(|a, b| near(a.1).total_cmp(&near(b.1)));
            return Some(match waiting {
                Some((r, _)) if open => Target::Bags(r),
                _ => Target::Bay(i),
            });
        }
        let b = body(self, f.pos).truncate();
        if near(world(self, front_door(self))) < 1.7 {
            return Some(Target::Seat);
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
        if let Some(w) = &f.work {
            let done = 1.0 - w.left / w.total;
            return Some(("Looking closely".into(), Some(done as f32)));
        }
        let text = match f.target.as_ref()? {
            Target::Seat => "Board, and sit down".into(),
            Target::Bay(i) if self.controls.luggage_doors_open[*i] => "Close the bay".into(),
            Target::Bay(_) => "Open the bay".into(),
            Target::Bags(r) => {
                let r = self.riders.rider(*r)?;
                let busy = matches!(
                    r.activity.kind,
                    ActivityKind::StowBag | ActivityKind::RetrieveBag
                );
                if busy {
                    let done = r.activity.elapsed / r.activity.duration.unwrap_or(6.0).max(0.1);
                    return Some(("Lifting".into(), Some(done.clamp(0.0, 1.0))));
                }
                let below = |b: &&Bag| matches!(b.place, BagPlace::Bay(_));
                match r.bags.iter().find(below) {
                    Some(b) => format!("Hand over the {}", name(b.kind)),
                    None => format!("Load the {}", name(r.bags.first()?.kind)),
                }
            }
            Target::Tip(_, cents) => {
                format!("Take the ${} tip", f64::from(*cents) / 100.0)
            }
            Target::Section(id) => {
                let list = &self.ops.inspection.list.section;
                let title = &list.iter().find(|s| s.id == *id)?.title;
                format!("Inspect: {}", title.to_lowercase())
            }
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
            Target::Bags(rider) => self.talk(OperatorAction::HandleBags { rider }),
            Target::Tip(rider, _) => self.answer_tip(rider, true),
            Target::Section(id) => {
                let total = self.unchecked(&id) as f64 * LOOK;
                if let Some(f) = &mut self.foot
                    && f.work.is_none()
                {
                    f.work = Some(Work {
                        section: id,
                        left: total,
                        total,
                    });
                }
            }
        }
    }

    pub fn answer_tip(&mut self, rider: RiderId, accepted: bool) {
        self.tips.retain(|t| t.rider != rider);
        self.act(Action::ReplyToTip {
            rider: rider.0,
            accepted,
        });
        self.talk(OperatorAction::ReplyToTip {
            rider,
            accepted,
            tone: Tone::Warm,
        });
    }
}

fn name(bag: BagKind) -> &'static str {
    match bag {
        BagKind::CarryOn => "carry-on",
        BagKind::Checked => "suitcase",
        BagKind::Duffel => "duffel",
        BagKind::Skis | BagKind::SkiPoles => "skis",
        BagKind::Snowboard => "snowboard",
        BagKind::SkiBag => "ski bag",
        BagKind::BoardBag => "snowboard bag",
        BagKind::BootBag => "boot bag",
    }
}

/// Handles bags without the player, in the time the work takes.
#[derive(Clone, Copy, Debug, Default)]
pub struct Porter {
    stage: Stage,
    until: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Seated,
    Going,
    Working,
    Returning,
}

impl Porter {
    pub fn busy(&self) -> bool {
        self.stage != Stage::Seated
    }

    /// Runs with every tick.
    pub fn step(&mut self, sim: &mut Sim) {
        let now = sim.time;
        let waiting = sim.at_bays();
        match self.stage {
            Stage::Seated => {
                if !waiting.is_empty() && sim.speed().abs() < 0.05 {
                    sim.controls.parking_brake = true;
                    self.stage = Stage::Going;
                    self.until = now + WALK;
                }
            }
            Stage::Going if now > self.until => {
                self.stage = Stage::Working;
                self.until = now + 3.0;
            }
            Stage::Working => {
                for i in curb_bays(&sim.spec).collect::<Vec<_>>() {
                    let at = world(sim, sim.bay_position(i));
                    if waiting.iter().any(|w| w.1.distance(at) < 5.0) {
                        sim.controls.luggage_doors_open[i] = true;
                    }
                }
                for &(rider, _) in &waiting {
                    sim.talk(OperatorAction::HandleBags { rider });
                    self.until = now + 3.0;
                }
                if let Some(t) = sim.tips.first().copied() {
                    sim.answer_tip(t.rider, true);
                }
                if now > self.until {
                    sim.controls.luggage_doors_open.fill(false);
                    sim.act(Action::CheckBays);
                    self.stage = Stage::Returning;
                    self.until = now + WALK * 0.7;
                }
            }
            Stage::Returning if now > self.until => self.stage = Stage::Seated,
            Stage::Going | Stage::Returning => {}
        }
        if self.busy() {
            sim.controls.parking_brake = true;
        }
    }
}
