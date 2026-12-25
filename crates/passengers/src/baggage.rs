//! Bags and ski gear: what riders bring, how they hand bags to the operator,
//! and tips.

use std::collections::VecDeque;

use glam::{DVec3, Vec3};
use rand::RngExt;
use rand_pcg::Pcg32;
use serde::{Deserialize, Serialize};

use crate::activity::ActivityKind;
use crate::event::{EventKind, Tone, Topic};
use crate::mind::{Cause, Emotion};
use crate::person::*;
use crate::porter::{BagId, SET_DOWN};
use crate::speech::Act;
use crate::world::{Phase, World};
use crate::{LuggageBay, RiderId, SituationKind, VehicleId};

/// Meters from the vehicle's side to a person of the given height at an open
/// bay: near enough to reach in, with the head outside.
pub fn at_work(height: f32) -> f32 {
    0.10 + 0.39 * height
}

/// Meters from a bag on the ground to whoever picks the bag up or sets it
/// down, on the side away from the vehicle.
pub const STANDOFF: f32 = 0.42;

/// Meters from the vehicle's side to a person beside a bay whose door moves.
pub const CLEAR_OF_DOOR: f32 = LuggageBay::SWEEP + 0.45;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bag {
    pub kind: BagKind,
    /// Length, width, and height in meters, as the bag stands or lies.
    pub size: [f32; 3],
    pub mass: f32,
    pub color: BagColor,
    pub place: BagPlace,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BagKind {
    CarryOn,
    Checked,
    Duffel,
    /// Loose skis, strapped together.
    Skis,
    /// Skis and poles in a padded bag.
    SkiBag,
    SkiPoles,
    Snowboard,
    BoardBag,
    /// Holds a helmet, goggles, and layers.
    BootBag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BagColor {
    Black,
    Gray,
    Blue,
    Red,
    Green,
    Purple,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum BagPlace {
    /// With the rider.
    Hand,
    /// On the ground, at a world position, set down by somebody who faced a
    /// direction.
    Ground { pos: DVec3, facing: f32 },
    /// In the operator's hands.
    Operator,
    /// Index into `Interior::bays`.
    Bay(u8),
    /// The rider left without the bag.
    Forgotten,
}

impl Bag {
    pub fn ski_gear(&self) -> bool {
        matches!(
            self.kind,
            BagKind::Skis
                | BagKind::SkiPoles
                | BagKind::SkiBag
                | BagKind::Snowboard
                | BagKind::BoardBag
        )
    }

    /// Too big for the cabin of a coach.
    fn for_bay(&self) -> bool {
        matches!(self.kind, BagKind::Checked | BagKind::Duffel)
            || self.ski_gear() && self.kind != BagKind::SkiPoles
    }

    /// As the owner tells others, e.g., `my blue duffel`.
    pub(crate) fn mine(&self) -> String {
        self.describe().replacen("the ", "my ", 1)
    }

    /// E.g., `the blue duffel`.
    pub fn describe(&self) -> String {
        let color = match self.color {
            BagColor::Black => "black",
            BagColor::Gray => "gray",
            BagColor::Blue => "blue",
            BagColor::Red => "red",
            BagColor::Green => "green",
            BagColor::Purple => "purple",
        };
        match self.kind {
            BagKind::CarryOn => format!("the {color} carry-on"),
            BagKind::Checked => format!("the big {color} suitcase"),
            BagKind::Duffel => format!("the {color} duffel"),
            BagKind::Skis => format!("the {color} skis"),
            BagKind::SkiPoles => "the poles".to_owned(),
            BagKind::SkiBag => format!("the {color} ski bag"),
            BagKind::BoardBag => format!("the {color} snowboard bag"),
            BagKind::Snowboard => format!("the {color} snowboard"),
            BagKind::BootBag => format!("the {color} boot bag"),
        }
    }
}

fn color(rng: &mut Pcg32) -> BagColor {
    match rng.random_range(0..100) {
        0..48 => BagColor::Black,
        48..64 => BagColor::Gray,
        64..80 => BagColor::Blue,
        80..88 => BagColor::Red,
        88..94 => BagColor::Green,
        _ => BagColor::Purple,
    }
}

fn bag(rng: &mut Pcg32, kind: BagKind) -> Bag {
    let (size, mass) = match kind {
        BagKind::CarryOn => ([0.36, 0.23, 0.55], 6.0..11.0),
        BagKind::Checked => ([0.50, 0.30, 0.74], 13.0..23.5),
        BagKind::Duffel => ([0.75, 0.35, 0.35], 8.0..18.0),
        BagKind::Skis => ([1.72, 0.14, 0.12], 5.5..8.0),
        BagKind::SkiPoles => ([1.20, 0.10, 0.06], 0.4..0.6),
        BagKind::SkiBag => ([1.78, 0.20, 0.14], 7.0..10.0),
        BagKind::Snowboard => ([1.55, 0.30, 0.12], 4.0..6.0),
        BagKind::BoardBag => ([1.62, 0.32, 0.16], 6.0..9.0),
        BagKind::BootBag => ([0.45, 0.35, 0.40], 2.5..6.0),
    };
    let scale = if kind == BagKind::SkiPoles {
        1.0
    } else {
        rng.random_range(0.92..1.08)
    };
    Bag {
        kind,
        size: size.map(|s: f32| s * scale),
        mass: rng.random_range(mass),
        color: color(rng),
        place: BagPlace::Hand,
    }
}

/// The bags behind the rider's `Item::Suitcase`, `Item::Skis`, and
/// `Item::Snowboard`.  Buses without bays take skis and boards only in a case.
pub(crate) fn pack(rng: &mut Pcg32, p: &Person, cased: bool) -> Vec<Bag> {
    let mut bags = Vec::new();
    // Skis are bagged for a flight, and mostly loose for a day trip.
    let flight = matches!(
        p.purpose,
        Purpose::AirportDeparture | Purpose::AirportArrival
    );
    let bagged = match cased {
        true => 1.0,
        false if flight => 0.95,
        false => 0.2,
    };
    for item in &p.belongings {
        match item {
            Item::Suitcase { large: true } => {
                let kind = if rng.random::<f32>() < 0.75 {
                    BagKind::Checked
                } else {
                    BagKind::Duffel
                };
                bags.push(bag(rng, kind));
                if rng.random::<f32>() < 0.3 {
                    bags.push(bag(rng, BagKind::CarryOn));
                } else if rng.random::<f32>() < 0.12 {
                    bags.push(bag(rng, BagKind::Checked));
                }
            }
            Item::Suitcase { large: false } => bags.push(bag(rng, BagKind::CarryOn)),
            Item::Skis => {
                if rng.random::<f32>() < bagged {
                    bags.push(bag(rng, BagKind::SkiBag));
                } else {
                    bags.push(bag(rng, BagKind::Skis));
                    bags.push(bag(rng, BagKind::SkiPoles));
                }
                if rng.random::<f32>() < 0.3 {
                    bags.push(bag(rng, BagKind::BootBag));
                }
            }
            Item::Snowboard => {
                let kind = if rng.random::<f32>() < bagged {
                    BagKind::BoardBag
                } else {
                    BagKind::Snowboard
                };
                bags.push(bag(rng, kind));
            }
            _ => {}
        }
    }
    bags
}

/// The bay door where somebody waits, and what lies inside.
#[derive(Clone, Debug, Default)]
pub(crate) struct BayLine {
    pub waiting: VecDeque<RiderId>,
    /// The bag loaded last comes out first.
    pub stowed: Vec<BagId>,
}

impl World {
    pub(crate) fn below(&self, i: usize) -> bool {
        self.riders[i]
            .bags
            .iter()
            .any(|b| matches!(b.place, BagPlace::Bay(_)))
    }

    /// Sends a rider with big bags to a bay.  Returns whether there is
    /// something to stow and room for the bags.
    pub(crate) fn head_for_bay(&mut self, i: usize, c: usize) -> bool {
        let plan = &self.riders[i].plan;
        if self.cabins[c].cars[0].bays.is_empty() || plan.keeps_bags || plan.presented {
            return false;
        }
        let j = &self.riders[i].journey;
        let stops = &self.cabins[c].plan.stops;
        if [j.origin, j.destination].map(|s| stops[usize::from(s)].bays_closed) != [false; 2] {
            self.riders[i].plan.keeps_bags = true;
            return false;
        }
        // A bag below needs its rider aboard.
        if !self.fits(i, c, 0) {
            return false;
        }
        let below = 0.35 * self.rate(i, SituationKind::BayLuggage);
        let r = &mut self.riders[i];
        // A rider with a carry-on may like the bay better than the aisle.
        let easy = r.plan.rng.random::<f32>() < below;
        let wants = r
            .bags
            .iter()
            .any(|b| b.for_bay() || b.kind == BagKind::CarryOn && easy);
        if !wants {
            r.plan.keeps_bags = true;
            return false;
        }
        self.join_bay_line(i, c, Phase::Stowing);
        true
    }

    /// After getting off, a rider whose bag rode below goes to fetch it.
    pub(crate) fn fetch_from_bay(&mut self, i: usize, c: usize) -> bool {
        let gone = |b: &Bag| !matches!(b.place, BagPlace::Hand | BagPlace::Forgotten);
        if !self.riders[i].bags.iter().any(gone) {
            return false;
        }
        let p = &self.riders[i].person;
        let foggy = 0.5 + p.condition.fatigue + p.condition.intoxication;
        let forgets = 0.002 * foggy * self.settings.rates.incidents;
        if self.riders[i].plan.rng.random::<f32>() < forgets {
            self.give_up_bags(i, c);
            return false;
        }
        self.join_bay_line(i, c, Phase::Retrieving);
        true
    }

    /// Bags in the bays stay there without an owner.
    pub(crate) fn give_up_bags(&mut self, i: usize, c: usize) {
        let id = self.riders[i].id;
        for k in 0..self.riders[i].bags.len() {
            if matches!(self.riders[i].bags[k].place, BagPlace::Bay(_)) {
                self.riders[i].bags[k].place = BagPlace::Forgotten;
                let left = self.riders[i].bags[k].clone();
                self.emit(i, EventKind::BagForgotten { bag: k as u8 });
                self.cabins[c].forgotten_bags.push(left);
            }
        }
        for l in &mut self.cabins[c].bay_lines {
            l.stowed.retain(|s| s.0 != id);
        }
    }

    pub(crate) fn join_bay_line(&mut self, i: usize, c: usize, phase: Phase) {
        let id = self.riders[i].id;
        let held = self.riders[i].bags.iter().find_map(|b| match b.place {
            BagPlace::Bay(n) => Some(usize::from(n)),
            _ => None,
        });
        let bay = held.unwrap_or_else(|| self.shortest_line(c));
        self.cabins[c].bay_lines[bay].waiting.push_back(id);
        let r = &mut self.riders[i];
        r.plan.bay = Some(bay as u8);
        r.plan.phase = phase;
        r.plan.rest = None;
        r.plan.path.clear();
        r.plan.timer = f32::INFINITY;
        r.plan.asked = false;
        r.plan.bag_since = self.clock;
        r.plan.bag_turn = self.clock;
        r.plan.bag_slot = None;
    }

    /// An open bay before a closed one, and then the one with fewer people.
    fn shortest_line(&self, c: usize) -> usize {
        let cabin = &self.cabins[c];
        (0..cabin.bay_lines.len())
            .min_by_key(|&b| (!cabin.bay_open(b), cabin.bay_lines[b].waiting.len()))
            .unwrap_or(0)
    }

    pub(crate) fn leave_bay_line(&mut self, i: usize, c: usize) {
        let id = self.riders[i].id;
        for l in &mut self.cabins[c].bay_lines {
            l.waiting.retain(|w| *w != id);
        }
    }

    /// Runs while a rider brings bags to a bay, or waits for bags from one.
    pub(crate) fn wait_at_bay(&mut self, i: usize, c: usize, dt: f32) {
        let stowing = self.riders[i].plan.phase == Phase::Stowing;
        if self.riders[i].plan.bag_slot.is_some() {
            self.move_bag(i, c, dt);
            return;
        }
        let mut bay = usize::from(self.riders[i].plan.bay.unwrap_or(0));
        if stowing && !self.cabins[c].bay_open(bay) {
            let better = self.shortest_line(c);
            if self.cabins[c].bay_open(better) {
                let id = self.riders[i].id;
                self.leave_bay_line(i, c);
                self.cabins[c].bay_lines[better].waiting.push_back(id);
                self.riders[i].plan.bay = Some(better as u8);
                bay = better;
            }
        }
        let id = self.riders[i].id;
        let cabin = &self.cabins[c];
        let mut line = cabin.bay_lines[bay].waiting.iter();
        let place = line.position(|w| *w == id).unwrap_or(0);
        let up = cabin.bay_open(bay);
        let sill = cabin.cars[0].bays[bay].sill;
        let side = sill.y.signum();
        // Two rows, which leave the operator a lane around the bags.
        let (row, nth) = (place / 5, (place % 5) as f32);
        let out = 2.9 + 0.65 * row as f32;
        let spot = Vec3::new(sill.x - 0.7 - 0.65 * nth, sill.y + side * out, 0.0);
        let spot = cabin.to_world(0, spot);
        if !self.stand_at(i, c, spot, dt) {
            return;
        }
        let small = |b: &Bag| b.kind == BagKind::CarryOn;
        let r = &mut self.riders[i];
        if stowing && r.plan.keeps_small.is_none() && r.bags.iter().any(small) {
            r.plan.keeps_small = Some(r.plan.rng.random::<f32>() < 0.8);
        }
        let keeps = r.plan.keeps_small == Some(true);
        let kind = |b: &Bag| {
            if stowing {
                b.place == BagPlace::Hand && b.kind != BagKind::SkiPoles && !(keeps && small(b))
            } else {
                !matches!(b.place, BagPlace::Hand | BagPlace::Forgotten)
            }
        };
        let count = self.riders[i].bags.iter().filter(|b| kind(b)).count() as u8;
        if stowing && count == 0 && !self.riders[i].plan.asked {
            self.leave_bay_line(i, c);
            let r = &mut self.riders[i];
            r.plan.keeps_bags = true;
            r.plan.phase = Phase::Waiting;
            r.plan.timer = 0.0;
            return;
        }
        if !self.riders[i].plan.asked {
            self.riders[i].plan.asked = true;
            self.riders[i].plan.bag_since = self.clock;
            let bay = bay as u8;
            self.emit(
                i,
                if stowing {
                    EventKind::BagStowRequested { bags: count, bay }
                } else {
                    EventKind::BagRetrievalRequested { bags: count, bay }
                },
            );
            if !stowing && self.roll(i, 0.7) {
                self.say(i, Act::AskForBag, None);
            }
        }
        if stowing {
            if up && place == 0 {
                self.offer_bag(i, c, bay);
                return;
            }
        } else {
            let ours = |b: &Bag| match b.place {
                BagPlace::Ground { pos, .. } => Some(pos),
                _ => None,
            };
            let found = self.riders[i].bags.iter().enumerate();
            let found = found.filter_map(|(k, b)| Some((k as u8, ours(b)?))).next();
            if found.is_some() {
                self.riders[i].plan.bag_slot = found;
                return;
            }
            if count == 0 {
                self.leave_bay_line(i, c);
                self.finish_retrieving(i, c);
                return;
            }
        }
        self.wear_thin(i, c, stowing, up);
    }

    /// Walks to a spot, and faces the vehicle.  Returns whether there.
    pub(crate) fn stand_at(&mut self, i: usize, c: usize, spot: DVec3, dt: f32) -> bool {
        let Some(pos) = self.on_foot(i) else {
            return false;
        };
        let away = (spot - pos).length() as f32;
        if away > 0.05 {
            let pace = self.riders[i].person.body.pace.min(1.5 * away + 0.2);
            self.riders[i].plan.path = VecDeque::from([spot]);
            self.moving(i);
            if !self.walk(i, pace, dt) {
                return false;
            }
        }
        self.riders[i].speed = 0.0;
        self.riders[i].facing = self.toward(c);
        if matches!(
            self.riders[i].activity.kind,
            ActivityKind::Walk | ActivityKind::Roll
        ) {
            self.set_activity(i, ActivityKind::WaitAtBay, None);
        }
        true
    }

    /// Picks a place for the rider's next bag, or goes back to the line.
    fn offer_bag(&mut self, i: usize, c: usize, bay: usize) {
        let id = self.riders[i].id;
        let small = |b: &Bag| b.kind == BagKind::CarryOn;
        let keeps = self.riders[i].plan.keeps_small == Some(true);
        let bags = self.riders[i].bags.iter();
        let next = bags.enumerate().find(|(_, b)| {
            b.place == BagPlace::Hand && b.kind != BagKind::SkiPoles && !(keeps && small(b))
        });
        let Some((k, _)) = next else {
            self.leave_bay_line(i, c);
            self.riders[i].plan.presented = true;
            self.riders[i].plan.asked = false;
            self.riders[i].plan.phase = Phase::Waiting;
            self.riders[i].plan.timer = 0.0;
            if keeps && self.roll(i, 0.5) {
                self.say(i, Act::KeepBag, None);
            } else if self.roll(i, 0.75) {
                self.say(i, Act::BagGoesTo, None);
            }
            return;
        };
        let bag = (id, k as u8);
        self.riders[i].plan.bag_slot = Some((bag.1, self.slot(c, bay, bag)));
    }

    /// Sets a bag down, or picks one up.
    fn move_bag(&mut self, i: usize, c: usize, dt: f32) {
        let Some((k, at)) = self.riders[i].plan.bag_slot else {
            return;
        };
        let stowing = self.riders[i].plan.phase == Phase::Stowing;
        let kind = if stowing {
            ActivityKind::SetDownBag
        } else {
            ActivityKind::PickUpBag
        };
        if self.riders[i].activity.kind != kind {
            let spot = self.beside(c, at);
            if self.stand_at(i, c, spot, dt) {
                self.set_activity(i, kind, Some(SET_DOWN));
                self.riders[i].plan.timer = SET_DOWN;
                if !stowing {
                    // The hands have the bag from here on.
                    self.riders[i].bags[usize::from(k)].place = BagPlace::Hand;
                }
            }
            return;
        }
        if self.riders[i].plan.timer > 0.0 {
            return;
        }
        let facing = self.riders[i].facing;
        if stowing {
            self.riders[i].bags[usize::from(k)].place = BagPlace::Ground { pos: at, facing };
            self.emit(i, EventKind::BagSetDown { bag: k });
        } else {
            self.emit(i, EventKind::BagRetrieved { bag: k });
        }
        self.riders[i].plan.bag_slot = None;
        self.set_activity(i, ActivityKind::WaitAtBay, None);
    }

    /// Riders never lift a bag into a bay or out.  They ask, complain, and at
    /// last carry their bags aboard.
    fn wear_thin(&mut self, i: usize, c: usize, stowing: bool, up: bool) {
        let cabin = &self.cabins[c];
        let origin = &cabin.plan.stops[usize::from(self.riders[i].journey.origin)];
        let early = f64::from(origin.departure.0) - self.clock > 240.0;
        if stowing && early && !cabin.any_door_open() || cabin.attendant.is_some() && up {
            // Nobody expects a parked coach to load yet, or hurries an operator
            // at work.
            self.riders[i].plan.bag_turn = self.riders[i].plan.bag_turn.max(self.clock - 15.0);
        }
        let waited = self.clock - self.riders[i].plan.bag_turn;
        let level = self.riders[i].plan.bag_fretted;
        if level == 0 && waited > 25.0 {
            self.riders[i].plan.bag_fretted = 1;
            self.say(i, Act::BayPlease, None);
            if !stowing {
                let flying = self.riders[i].person.purpose == Purpose::AirportDeparture;
                let worry = if flying { 0.35 } else { 0.12 };
                self.feel(i, Cause::WaitingForBag, Emotion::Anxious, worry);
            }
        } else if level == 1 && waited > 70.0 {
            self.riders[i].plan.bag_fretted = 2;
            self.feel(i, Cause::BayShut, Emotion::Frustrated, 0.35);
            self.emit(
                i,
                EventKind::Complaint {
                    topic: Topic::Helpfulness,
                    severity: 0.6,
                },
            );
            self.say(i, Act::Complain(Topic::Helpfulness), None);
        } else if level == 2 && stowing && waited > 100.0 {
            self.leave_bay_line(i, c);
            let r = &mut self.riders[i];
            r.plan.keeps_bags = true;
            r.plan.phase = Phase::Waiting;
            r.plan.timer = 0.0;
            r.plan.asked = false;
            self.emit(i, EventKind::BagRefused);
        }
    }

    pub(crate) fn finish_stowing(&mut self, c: usize, bag: BagId, bay: u8) {
        let Some(i) = self.index(bag.0) else {
            return;
        };
        let seat = self.has_place(c, i);
        let bag = bag.1;
        self.emit(i, EventKind::BagStowed { bag, bay, seat });
        self.feel(i, Cause::BagsLifted, Emotion::Grateful, 0.2);
        let near = self.on_foot(i).is_some();
        if near && self.riders[i].plan.rng.random::<f32>() < 0.4 {
            self.say(i, Act::ThankForHelp, None);
        }
    }

    fn finish_retrieving(&mut self, i: usize, c: usize) {
        if self.riders[i].plan.bag_fretted > 0 {
            self.feel(i, Cause::GotBagBack, Emotion::Relieved, 0.3);
        }
        let rode = self.riders[i].journey.boarded.is_some();
        self.feel(i, Cause::BagsLifted, Emotion::Grateful, 0.25);
        if !rode {
            // Waits indoors for the next trip.
        } else if let Some(cents) = self.tip(i) {
            let extra_effort = self.took_extra_effort(i);
            self.emit(
                i,
                EventKind::TipOffered {
                    cents,
                    extra_effort,
                },
            );
            self.say(i, Act::Tip, None);
        } else if self.riders[i].plan.rng.random::<f32>() < 0.85 {
            self.say(i, Act::ThankForHelp, None);
        }
        let heading = self.cabins[c].heading(0, 0.0);
        self.walk_away(i, heading);
        self.riders[i].journey.vehicle = None;
    }

    /// The vehicle leaves while a bag stands on the ground.
    pub(crate) fn leave_bags_outside(&mut self, c: usize) {
        let id = Some(self.cabins[c].id);
        for i in 0..self.riders.len() {
            if self.riders[i].journey.vehicle != id {
                continue;
            }
            let aboard = self.on_foot(i).is_none();
            for k in 0..self.riders[i].bags.len() {
                let place = self.riders[i].bags[k].place;
                if !matches!(place, BagPlace::Ground { .. }) {
                    continue;
                }
                if aboard {
                    self.riders[i].bags[k].place = BagPlace::Forgotten;
                    self.emit(i, EventKind::BagLeftOutside { bag: k as u8 });
                    self.feel(i, Cause::BagDrivenOff, Emotion::Angry, 0.5);
                    self.feel(i, Cause::BagDrivenOff, Emotion::Afraid, 0.4);
                    self.say(i, Act::BagOutside, None);
                } else {
                    self.riders[i].bags[k].place = BagPlace::Hand;
                }
            }
        }
    }

    /// Many or heavy bags, bags of somebody who ran up at the last moment, or
    /// help for somebody who struggles.
    fn took_extra_effort(&self, i: usize) -> bool {
        let r = &self.riders[i];
        let mass: f32 = r.bags.iter().map(|b| b.mass).sum();
        r.bags.len() >= 4 || mass > 40.0 || r.plan.ran || r.person.needs_priority_seat()
    }

    /// Cents that the rider offers for help with bags.  Most say thanks.
    fn tip(&mut self, i: usize) -> Option<u32> {
        let rate = self.rate(i, SituationKind::BaggageTip);
        let r = &mut self.riders[i];
        let p = &r.person;
        if p.age < 18 {
            return None;
        }
        // A tip takes cash, and most riders now carry little.
        let cash = if p.fare.media == FareMedia::Cash || p.age >= 60 {
            0.8
        } else {
            0.4
        };
        let means = match p.occupation {
            Occupation::LookingForWork | Occupation::Student => 0.3,
            Occupation::Office | Occupation::Retired => 1.2,
            _ => 0.9,
        };
        let count = r.bags.len() as f32;
        let mass: f32 = r.bags.iter().map(|b| b.mass).sum();
        let mood = 0.6 + 0.5 * r.mind.valence().max(-1.0) + r.mind.level(Emotion::Grateful);
        let chance = 0.22
            * rate
            * cash
            * means
            * mood
            * (0.6 + 0.8 * p.personality.kindness)
            * (0.7 + mass / 45.0);
        if r.plan.rng.random::<f32>() >= chance.clamp(0.0, 0.6) {
            return None;
        }
        let each = if r.plan.rng.random::<f32>() < 0.7 {
            100.0
        } else {
            200.0
        };
        let base = each * count.max(1.0) * if mass > 30.0 { 1.5 } else { 1.0 };
        // Riders hand over the bills that they have.
        let dollars = match (base / 100.0_f32).round() as u32 {
            0..=1 => [1, 1, 2, 5][r.plan.rng.random_range(0..4)],
            2..=3 => [2, 3, 5, 5][r.plan.rng.random_range(0..4)],
            _ => [5, 5, 10][r.plan.rng.random_range(0..3)],
        };
        Some(dollars * 100)
    }

    pub(crate) fn reply_to_tip(&mut self, i: usize, accepted: bool, tone: Tone) {
        match (accepted, tone) {
            (_, Tone::Curt) => self.feel(i, Cause::OperatorCurt, Emotion::Embarrassed, 0.1),
            (true, _) => {
                self.feel(i, Cause::OperatorKind, Emotion::Happy, 0.1);
                self.say(i, Act::TipTaken, None);
            }
            (false, _) => {
                self.feel(i, Cause::OperatorKind, Emotion::Grateful, 0.1);
                self.say(i, Act::TipDeclined, None);
            }
        }
    }

    /// Somebody works at an open bay, so the vehicle must not move.
    pub fn person_at_bay(&self, vehicle: VehicleId) -> bool {
        self.cabin(vehicle)
            .is_some_and(|c| c.bay_lines.iter().any(|l| !l.waiting.is_empty()))
    }
}
