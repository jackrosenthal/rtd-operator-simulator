//! Bags and ski gear: what riders bring, the bays under a coach, and tips.

use std::collections::VecDeque;

use glam::Vec3;
use rand::RngExt;
use rand_pcg::Pcg32;
use serde::{Deserialize, Serialize};

use crate::activity::{ActivityKind, Place};
use crate::event::{EventKind, Tone};
use crate::mind::{Cause, Emotion};
use crate::person::*;
use crate::speech::Act;
use crate::world::{Phase, World};
use crate::{RiderId, SituationKind, VehicleId};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BagPlace {
    /// With the rider.
    Hand,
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

    /// As the owner would say it, e.g., `the blue duffel`.
    pub(crate) fn describe(&self) -> String {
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
/// `Item::Snowboard`.
pub(crate) fn pack(rng: &mut Pcg32, p: &Person) -> Vec<Bag> {
    let mut bags = Vec::new();
    // Skis are bagged for a flight, and mostly loose for a day trip.
    let flight = matches!(
        p.purpose,
        Purpose::AirportDeparture | Purpose::AirportArrival
    );
    let bagged = if flight { 0.95 } else { 0.2 };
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

/// The bay door where somebody waits, and who comes next.
#[derive(Clone, Debug, Default)]
pub(crate) struct BayLine {
    pub waiting: VecDeque<RiderId>,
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
        let bays = &self.cabins[c].cars[0].bays;
        if bays.is_empty() || self.riders[i].plan.keeps_bags {
            return false;
        }
        let bays = bays.len();
        // A bag below needs its rider aboard.
        if !self.fits(i, c, 0) {
            return false;
        }
        let below = 0.35 * self.rate(i, SituationKind::BayLuggage);
        let r = &mut self.riders[i];
        // A rider with a carry-on may like the bay better than the aisle.
        if r.plan.bay.is_none() {
            let easy = r.plan.rng.random::<f32>() < below;
            let big = r.bags.iter().any(Bag::for_bay);
            let wants = r
                .bags
                .iter()
                .any(|b| b.place == BagPlace::Hand && b.kind == BagKind::CarryOn && easy);
            if !big && !wants {
                return false;
            }
            r.plan.bay = Some(r.plan.rng.random_range(0..bays) as u8);
        } else if self.below(i) {
            return false;
        }
        self.join_bay_line(i, c, Phase::Stowing);
        true
    }

    /// After getting off, a rider whose bag rode below goes to fetch it.
    pub(crate) fn fetch_from_bay(&mut self, i: usize, c: usize) -> bool {
        if !self.below(i) {
            return false;
        }
        let p = &self.riders[i].person;
        let foggy = 0.5 + p.condition.fatigue + p.condition.intoxication;
        let forgets = 0.002 * foggy * self.settings.rates.incidents;
        if self.riders[i].plan.rng.random::<f32>() < forgets {
            for k in 0..self.riders[i].bags.len() {
                if matches!(self.riders[i].bags[k].place, BagPlace::Bay(_)) {
                    self.riders[i].bags[k].place = BagPlace::Forgotten;
                    let left = self.riders[i].bags[k].clone();
                    self.emit(i, EventKind::BagForgotten { bag: k as u8 });
                    self.cabins[c].forgotten_bags.push(left);
                }
            }
            return false;
        }
        self.join_bay_line(i, c, Phase::Retrieving);
        true
    }

    fn join_bay_line(&mut self, i: usize, c: usize, phase: Phase) {
        let id = self.riders[i].id;
        let bay = usize::from(self.riders[i].plan.bay.unwrap_or(0))
            .min(self.cabins[c].bay_lines.len() - 1);
        self.cabins[c].bay_lines[bay].waiting.push_back(id);
        let r = &mut self.riders[i];
        r.plan.bay = Some(bay as u8);
        r.plan.phase = phase;
        r.plan.path.clear();
        r.plan.timer = f32::INFINITY;
        r.plan.asked = false;
        r.plan.bag_help = false;
        r.plan.bag_since = self.clock;
        r.plan.bag_turn = None;
    }

    pub(crate) fn leave_bay_line(&mut self, i: usize, c: usize) {
        let id = self.riders[i].id;
        for l in &mut self.cabins[c].bay_lines {
            l.waiting.retain(|w| *w != id);
        }
    }

    /// Runs while a rider stands at a bay, to stow or to retrieve bags.
    pub(crate) fn work_at_bay(&mut self, i: usize, c: usize, dt: f32) {
        let stowing = self.riders[i].plan.phase == Phase::Stowing;
        let bay = usize::from(self.riders[i].plan.bay.unwrap_or(0));
        let id = self.riders[i].id;
        let place = self.cabins[c].bay_lines[bay]
            .waiting
            .iter()
            .position(|w| *w == id)
            .unwrap_or(0);
        let door = self.cabins[c].cars[0].bays[bay].center;
        let spot = {
            let cabin = &self.cabins[c];
            let side = door.y.signum();
            let out = 0.6 + 0.75 * place as f32;
            cabin.to_world(0, Vec3::new(door.x, door.y + side * out, 0.0))
        };
        let Place::Ground { pos, .. } = self.riders[i].place else {
            return;
        };
        if (spot - pos).length() > 0.3 {
            let pace = self.riders[i].person.body.pace;
            self.riders[i].plan.path = VecDeque::from([spot]);
            self.moving(i);
            self.walk(i, pace, dt);
            return;
        }
        self.riders[i].speed = 0.0;
        let count = self.riders[i]
            .bags
            .iter()
            .filter(|b| {
                if stowing {
                    b.place == BagPlace::Hand && b.kind != BagKind::SkiPoles
                } else {
                    matches!(b.place, BagPlace::Bay(_))
                }
            })
            .count() as u8;
        if !self.riders[i].plan.asked {
            self.riders[i].plan.asked = true;
            let kind = if stowing {
                EventKind::BagStowRequested {
                    bags: count,
                    bay: bay as u8,
                }
            } else {
                EventKind::BagRetrievalRequested {
                    bags: count,
                    bay: bay as u8,
                }
            };
            self.emit(i, kind);
            self.set_activity(i, ActivityKind::WaitAtBay, None);
        }
        let waited = self.clock - self.riders[i].plan.bag_since;
        if !stowing && waited > 45.0 && !self.riders[i].plan.bag_fretted {
            self.riders[i].plan.bag_fretted = true;
            let flying = self.riders[i].person.purpose == Purpose::AirportDeparture;
            self.feel(
                i,
                Cause::WaitingForBag,
                Emotion::Anxious,
                if flying { 0.35 } else { 0.12 },
            );
        }
        if place > 0 {
            return;
        }
        let turn = *self.riders[i].plan.bag_turn.get_or_insert(self.clock);
        let waited = self.clock - turn;
        // Riders with their own skis, and riders whom nobody helps, do the
        // lifting themselves, once the operator opens the bay.
        if self.riders[i].plan.timer == f32::INFINITY {
            if !self.cabins[c].bay_open(bay) {
                if stowing && waited > 60.0 {
                    self.feel(i, Cause::BayShut, Emotion::Frustrated, 0.25);
                    self.leave_bay_line(i, c);
                    let r = &mut self.riders[i];
                    r.plan.keeps_bags = true;
                    r.plan.phase = Phase::Waiting;
                    r.plan.timer = 0.0;
                    r.plan.asked = false;
                }
                return;
            }
            let gear = self.riders[i].bags.iter().any(Bag::ski_gear);
            let patience = if gear { 2.0 } else { 14.0 };
            if self.riders[i].plan.bag_help || waited > patience {
                let helped = self.riders[i].plan.bag_help;
                let mass: f32 = self.riders[i].bags.iter().map(|b| b.mass).sum();
                let each = if helped { 5.0 } else { 7.5 };
                let search = if stowing {
                    0.0
                } else {
                    self.riders[i].plan.rng.random_range(0.0..7.0)
                };
                let t = each * f32::from(count.max(1)) + 0.12 * mass + search;
                self.riders[i].plan.timer = t;
                let kind = if stowing {
                    ActivityKind::StowBag
                } else {
                    ActivityKind::RetrieveBag
                };
                self.set_activity(i, kind, Some(t));
            }
            return;
        }
        if self.riders[i].plan.timer > 0.0 {
            return;
        }
        self.leave_bay_line(i, c);
        if stowing {
            self.finish_stowing(i, bay as u8);
        } else {
            self.finish_retrieving(i, c, bay as u8);
        }
    }

    fn finish_stowing(&mut self, i: usize, bay: u8) {
        let by_operator = self.riders[i].plan.bag_help;
        for k in 0..self.riders[i].bags.len() {
            let b = &mut self.riders[i].bags[k];
            if b.place == BagPlace::Hand && b.kind != BagKind::SkiPoles {
                b.place = BagPlace::Bay(bay);
                self.emit(
                    i,
                    EventKind::BagStowed {
                        bag: k as u8,
                        bay,
                        by_operator,
                    },
                );
            }
        }
        if by_operator {
            self.feel(i, Cause::BagsLifted, Emotion::Grateful, 0.2);
            if self.riders[i].plan.rng.random::<f32>() < 0.6 {
                self.say(i, Act::ThankForHelp, None);
            }
        }
        self.riders[i].plan.phase = Phase::Waiting;
        self.riders[i].plan.timer = 0.0;
        self.riders[i].plan.asked = false;
    }

    fn finish_retrieving(&mut self, i: usize, c: usize, bay: u8) {
        let by_operator = self.riders[i].plan.bag_help;
        self.swap_look_alikes(i, c);
        for k in 0..self.riders[i].bags.len() {
            if matches!(self.riders[i].bags[k].place, BagPlace::Bay(_)) {
                self.riders[i].bags[k].place = BagPlace::Hand;
                self.emit(
                    i,
                    EventKind::BagRetrieved {
                        bag: k as u8,
                        bay,
                        by_operator,
                    },
                );
            }
        }
        if self.riders[i].plan.bag_fretted {
            self.feel(i, Cause::GotBagBack, Emotion::Relieved, 0.3);
        }
        if by_operator {
            self.feel(i, Cause::BagsLifted, Emotion::Grateful, 0.25);
            if let Some(cents) = self.tip(i) {
                self.emit(i, EventKind::TipOffered { cents });
                self.say(i, Act::Tip, None);
            } else if self.riders[i].plan.rng.random::<f32>() < 0.85 {
                self.say(i, Act::ThankForHelp, None);
            }
        }
        let heading = self.cabins[c].heading(0);
        self.walk_away(i, heading);
        self.riders[i].journey.vehicle = None;
    }

    /// Two black suitcases look the same in a dark bay.
    fn swap_look_alikes(&mut self, i: usize, c: usize) {
        let chance = 0.004 * self.settings.rates.incidents;
        if self.riders[i].plan.rng.random::<f32>() >= chance {
            return;
        }
        let vehicle = self.cabins[c].id;
        let Some(k) = self.riders[i]
            .bags
            .iter()
            .position(|b| matches!(b.place, BagPlace::Bay(_)))
        else {
            return;
        };
        let mine = self.riders[i].bags[k].clone();
        let other = (0..self.riders.len()).find_map(|j| {
            let r = &self.riders[j];
            if j == i || r.journey.vehicle != Some(vehicle) {
                return None;
            }
            let m = r.bags.iter().position(|b| {
                b.kind == mine.kind && b.color == mine.color && b.place == mine.place
            })?;
            Some((j, m))
        });
        if let Some((j, m)) = other {
            let theirs = self.riders[j].bags[m].clone();
            self.riders[j].bags[m] = mine;
            self.riders[i].bags[k] = theirs;
            let owner = self.riders[j].id;
            self.emit(i, EventKind::BagMixUp { owner });
        }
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

    pub(crate) fn help_with_bags(&mut self, i: usize) {
        if matches!(
            self.riders[i].plan.phase,
            Phase::Stowing | Phase::Retrieving
        ) {
            self.riders[i].plan.bag_help = true;
        }
    }

    pub(crate) fn reply_to_tip(&mut self, i: usize, accepted: bool, tone: Tone) {
        match (accepted, tone) {
            (true, Tone::Curt) => self.feel(i, Cause::OperatorCurt, Emotion::Embarrassed, 0.1),
            (true, _) => self.feel(i, Cause::OperatorKind, Emotion::Happy, 0.1),
            (false, _) => self.feel(i, Cause::OperatorKind, Emotion::Grateful, 0.1),
        }
    }

    /// Somebody works at an open bay, so the vehicle must not move.
    pub fn person_at_bay(&self, vehicle: VehicleId) -> bool {
        self.cabin(vehicle)
            .is_some_and(|c| c.bay_lines.iter().any(|l| !l.waiting.is_empty()))
    }
}
