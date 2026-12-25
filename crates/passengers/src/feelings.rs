//! How events and circumstances change what riders feel, think, and say.

use rand::RngExt;

use crate::activity::*;
use crate::baggage::{Bag, BagPlace};
use crate::character::{CabinTone, SituationKind};
use crate::event::*;
use crate::meal::Meal;
use crate::mind::{Cause, Emotion, Thought};
use crate::person::*;
use crate::rest::FixtureKind;
use crate::speech::Act;
use crate::stroller::Stroller;
use crate::thoughts::{self, Facts, Topic as ThoughtTopic, spoken_stop};
use crate::world::{CHANGE, Canyon, Phase, World, hour_of};
use crate::{RiderId, VehicleId};

impl World {
    pub(crate) fn chance(&mut self, i: usize, p: f32) -> bool {
        self.riders[i].plan.rng.random::<f32>() < p
    }

    // ---- Moments of a trip ----

    pub(crate) fn on_boarding(&mut self, i: usize, c: usize) {
        let cabin = &self.cabins[c];
        let origin = usize::from(self.riders[i].journey.origin);
        let stop = &cabin.plan.stops[origin];
        let late = ((self.clock - f64::from(stop.departure.0)) / 60.0) as f32;
        let bus = cabin.bus();
        let ramp = cabin.states.first().is_some_and(|s| s.ramp > 0.9);
        let waited = cabin.berthed.is_some() && late > 0.3;
        let ran = self.riders[i].plan.ran;
        if late < 2.0 && self.chance(i, 0.35) {
            self.feel(i, Cause::BusOnTime, Emotion::Happy, 0.12);
        } else if late < 2.0 {
            self.feel(i, Cause::BusOnTime, Emotion::Calm, 0.04);
        }
        if ran && waited {
            self.feel(i, Cause::OperatorWaited, Emotion::Grateful, 0.5);
            self.say(i, Act::ThankForWaiting, None);
        } else {
            let p = &self.riders[i].person;
            // A London study counted greetings from 23 percent of boarding
            // riders; regulars greet more.
            let greets = 0.10 + 0.25 * p.personality.sociability + 0.15 * p.familiarity;
            if bus && !p.is_child() && self.chance(i, greets) {
                self.say(i, Act::Greet, None);
            }
        }
        if self.riders[i].person.wheeled() && ramp {
            self.feel(i, Cause::RampDeployed, Emotion::Relieved, 0.25);
            self.feel(i, Cause::RampDeployed, Emotion::Calm, 0.12);
        }
        let angry = self.riders[i].mind.level(Emotion::Frustrated)
            + self.riders[i].mind.level(Emotion::Angry);
        let bold = self.riders[i].person.personality.assertiveness;
        if bus
            && late > 6.0
            && self.riders[i].person.age > 15
            && self.chance(i, 0.25 * bold * angry)
        {
            self.complain(i, Topic::Lateness);
        }
        let feels = self.env.feels_like();
        let inside = self.cabins[c].temperature;
        if feels < 2.0 && inside > 15.0 {
            self.feel(i, Cause::WarmInside, Emotion::Relieved, 0.18);
        } else if feels > 31.0 && inside < 26.0 {
            self.feel(i, Cause::CoolInside, Emotion::Relieved, 0.18);
        }
        if self.riders[i].bags.iter().any(Bag::ski_gear) {
            let up = self.riders[i].journey.going_to == "Eldora";
            let joy = if up {
                0.35 + 0.01 * self.env.fresh_snow.min(30.0)
            } else {
                0.12
            };
            self.feel(i, Cause::SkiDay, Emotion::Happy, joy);
            if !up {
                self.feel(i, Cause::SkiDay, Emotion::Tired, 0.3);
            }
        }
        self.riders[i].mind.needs.punctuality *= 0.6;
    }

    pub(crate) fn on_settling(&mut self, i: usize, c: usize) {
        let load = self.cabins[c].load as f32 / self.cabins[c].seat_count().max(1) as f32;
        let needs = self.riders[i].person.needs_priority_seat();
        if self.riders[i].seat.is_some() {
            let tired = self.riders[i].person.condition.fatigue;
            let k = if load > 0.7 || needs { 0.12 } else { 0.04 };
            self.feel(i, Cause::FoundSeat, Emotion::Relieved, k + 0.12 * tired);
            self.riders[i].mind.needs.rest = 0.0;
        } else if load > 0.9 {
            self.feel(
                i,
                Cause::NoSeat,
                Emotion::Frustrated,
                if needs { 0.35 } else { 0.08 },
            );
            if needs {
                self.feel(i, Cause::NoSeat, Emotion::Hurt, 0.2);
            }
            self.riders[i].mind.needs.rest = if needs { 0.9 } else { 0.4 };
        }
        // Climbing aboard in ski boots crowds out other thoughts.
        if self.riders[i].person.look.footwear == Footwear::SkiBoots && self.chance(i, 0.35) {
            let plan = &mut self.riders[i].plan;
            plan.topic = Some((Cause::SkiBoots, Emotion::Happy, 0.2));
            plan.think_at = self.clock + 1.0;
        }
    }

    pub(crate) fn on_alighting(&mut self, i: usize, c: usize) {
        let cabin = &self.cabins[c];
        let bus = cabin.bus();
        let front = self.riders[i].plan.door == 0;
        let stop = usize::from(self.riders[i].journey.destination);
        let late = (self.clock - f64::from(cabin.plan.stops[stop].arrival.0)) / 60.0;
        let deadline = self.riders[i].journey.deadline;
        let slack = deadline.map(|d| d - self.clock);
        if late >= 4.0 && slack.is_none_or(|s| s < 0.0) {
            let k = if deadline.is_some() { 0.35 } else { 0.12 };
            let cause = Cause::ArrivingLate {
                minutes: late as u16,
            };
            self.feel(i, cause, Emotion::Frustrated, k);
        } else if late < 3.0 {
            self.feel(
                i,
                Cause::ArrivingOnTime,
                Emotion::Relieved,
                if deadline.is_some() { 0.25 } else { 0.08 },
            );
        }
        if let Some(t) = self.riders[i].journey.transfer.clone() {
            if self.clock + CHANGE > t.departs {
                self.feel(i, Cause::MissedConnection, Emotion::Frustrated, 0.45);
                self.feel(i, Cause::MissedConnection, Emotion::Sad, 0.15);
                self.emit(i, EventKind::MissedConnection { route: t.route });
            } else if self.riders[i].plan.connection_worry {
                self.feel(i, Cause::MadeConnection, Emotion::Relieved, 0.5);
            }
        }
        self.miss_ticket(i);
        if !bus || self.riders[i].person.is_child() {
            return;
        }
        let m = &self.riders[i].mind;
        let (grateful, upset) = (
            m.level(Emotion::Grateful),
            m.level(Emotion::Angry) + 0.6 * m.level(Emotion::Frustrated),
        );
        let p = self.riders[i].person.personality;
        let often = self.rate(i, SituationKind::ThanksOperator);
        let usual = if front {
            0.10 + 0.32 * p.kindness
        } else {
            0.08
        };
        let thanks = usual * often + 0.4 * grateful - 0.8 * upset;
        if self.chance(i, thanks) {
            self.say(
                i,
                if self.riders[i].plan.canyon == Canyon::After && self.env.slick() {
                    Act::CanyonPraise
                } else if grateful > 0.4 {
                    Act::ThankWarmly
                } else {
                    Act::Thank
                },
                None,
            );
        }
        // Few riders write to RTD about one trip.
        if grateful > 0.45 && self.chance(i, 0.05 * grateful) {
            let topic = match self.strongest(i, Emotion::Grateful) {
                Some(Cause::SmoothRide | Cause::CarefulDriver) => Topic::SmoothRide,
                Some(Cause::Greeted | Cause::OperatorKind) => Topic::Courtesy,
                Some(Cause::RampDeployed | Cause::SecuredWell) => Topic::Access,
                _ => Topic::Helpfulness,
            };
            self.emit(i, EventKind::Commendation { topic });
            if front {
                self.say(i, Act::Praise, None);
            }
        } else if upset > 0.7 && self.chance(i, 0.06 * upset * (0.5 + p.assertiveness)) {
            let topic = match self.strongest(i, Emotion::Frustrated) {
                Some(Cause::StopSkipped | Cause::DoorNotOpened) => Topic::MissedStop,
                Some(Cause::OperatorCurt | Cause::QuestionIgnored) => Topic::Courtesy,
                Some(Cause::Crowded | Cause::NoSeat) => Topic::Crowding,
                Some(
                    Cause::HardBrake
                    | Cause::HardAcceleration
                    | Cause::SharpTurn
                    | Cause::RoughRide
                    | Cause::FellDown,
                ) => Topic::Driving,
                Some(Cause::RampRefused | Cause::NotSecured | Cause::WaitingForRamp) => {
                    Topic::Access
                }
                _ => Topic::Lateness,
            };
            self.emit(
                i,
                EventKind::Complaint {
                    topic,
                    severity: upset.min(1.0),
                },
            );
        }
    }

    fn strongest(&self, i: usize, emotion: Emotion) -> Option<Cause> {
        self.riders[i]
            .mind
            .appraisals()
            .filter(|a| a.emotion == emotion)
            .max_by(|a, b| a.delta.total_cmp(&b.delta))
            .map(|a| a.cause)
    }

    pub(crate) fn complain(&mut self, i: usize, topic: Topic) {
        if self.riders[i].plan.complained {
            return;
        }
        self.riders[i].plan.complained = true;
        let m = &self.riders[i].mind;
        let severity =
            (m.level(Emotion::Angry) + 0.6 * m.level(Emotion::Frustrated)).clamp(0.1, 1.0);
        self.say(i, Act::Complain(topic), None);
        self.emit(i, EventKind::Complaint { topic, severity });
    }

    // ---- Once a second ----

    pub(crate) fn update_mind(&mut self, i: usize, c: Option<usize>) {
        if self.riders[i].plan.phase == Phase::Leaving {
            self.riders[i].mind.decay(1.0);
            self.maybe_think(i, c);
            self.update_cues(i, c);
            return;
        }
        self.riders[i].mind.decay(1.0);
        match self.riders[i].place {
            Place::Ground { .. } => self.feel_the_wait(i, c),
            Place::Aboard { .. } => {
                if let Some(c) = c {
                    self.feel_the_ride(i, c);
                }
            }
        }
        if let Some((_, until)) = self.riders[i].plan.question
            && self.clock > until
        {
            self.riders[i].plan.question = None;
            self.feel(i, Cause::QuestionIgnored, Emotion::Confused, 0.35);
            self.feel(i, Cause::QuestionIgnored, Emotion::Frustrated, 0.2);
        }
        let clock = self.clock;
        self.riders[i].plan.off_here.take_if(|until| clock > *until);
        self.maybe_think(i, c);
        self.pass_the_time(i, c);
        self.update_cues(i, c);
    }

    fn feel_the_wait(&mut self, i: usize, c: Option<usize>) {
        let r = &self.riders[i];
        if !matches!(r.plan.phase, Phase::Waiting | Phase::ToVehicle) {
            return;
        }
        let feels = self.env.feels_like();
        let shelter = c.is_some_and(|c| {
            self.cabins[c].plan.stops[usize::from(r.journey.origin)]
                .amenities
                .shelter
        });
        let lit = c.is_none_or(|c| {
            self.cabins[c].plan.stops[usize::from(r.journey.origin)]
                .amenities
                .lit
        });
        let dressed = 14.0 * r.person.look.warmth;
        let chill =
            ((8.0 - dressed - feels + if shelter { -3.0 } else { 0.0 }) / 14.0).clamp(0.0, 1.0);
        let heat = ((feels - if shelter { 34.0 } else { 30.0 }) / 9.0).clamp(0.0, 1.0);
        let wet =
            self.env.precipitation > 0.3 && !shelter && !r.person.has(|x| *x == Item::Umbrella);
        let r = &mut self.riders[i];
        r.mind.needs.warmth += (chill - r.mind.needs.warmth) * 0.01;
        r.mind.needs.cooling += (heat - r.mind.needs.cooling) * 0.01;
        if !r.plan.climate_noted {
            let cause = if r.mind.needs.warmth > 0.22 {
                Some(Cause::Cold)
            } else if r.mind.needs.cooling > 0.22 {
                Some(Cause::Heat)
            } else if wet {
                Some(if self.env.snowing {
                    Cause::Snow
                } else {
                    Cause::Rain
                })
            } else {
                None
            };
            if let Some(cause) = cause {
                r.plan.climate_noted = true;
                self.feel(i, cause, Emotion::Frustrated, 0.14);
            } else if self.env.dark && !lit && self.chance(i, 0.004) {
                self.feel(i, Cause::DarkStop, Emotion::Anxious, 0.14);
            }
        }
        let Some(c) = c else { return };
        if self.riders[i].plan.other_route.is_some() {
            return;
        }
        let stop = &self.cabins[c].plan.stops[usize::from(self.riders[i].journey.origin)];
        let headway = self.cabins[c].plan.headway;
        let site = stop.stop;
        // Real-time signs take the edge off a wait.
        let informed = if stop.amenities.departure_display {
            0.7
        } else {
            1.0
        };
        let comfort = if shelter { 0.85 } else { 1.0 };
        let late = ((self.clock - f64::from(stop.departure.0)) / 60.0).max(0.0) as f32;
        let waited = ((self.clock - self.riders[i].journey.arrived) / 60.0) as u16;
        let berthed = self.cabins[c].berthed == Some(usize::from(self.riders[i].journey.origin));
        if berthed {
            return;
        }
        let deadline = self.riders[i].journey.deadline;
        let ride = f64::from(
            self.cabins[c].plan.stops[usize::from(self.riders[i].journey.destination)]
                .arrival
                .0,
        );
        let slack = deadline.map(|d| (d - ride) / 60.0 - f64::from(late));
        let mark = late as u16 / 3;
        if mark > self.riders[i].plan.late_mark {
            self.riders[i].plan.late_mark = mark;
            let k = informed * comfort;
            let minutes = late as u16;
            let cause = if self.env.slick() && self.chance(i, 0.6) {
                Cause::Storm { minutes }
            } else {
                Cause::BusLate { minutes }
            };
            self.feel(i, cause, Emotion::Frustrated, 0.17 * k);
            if slack.is_some_and(|s| s < 3.0) {
                self.feel(i, cause, Emotion::Anxious, 0.28 * k);
            }
            self.riders[i].mind.needs.punctuality =
                slack.map_or(0.15, |s| (1.0 - s as f32 / 15.0).clamp(0.0, 1.0));
            if slack.is_some_and(|s| s < 0.0) && !self.riders[i].plan.asked && self.chance(i, 0.3) {
                self.riders[i].plan.asked = true;
                self.say(i, Act::PhoneLate, None);
            }
        } else if waited / 5 > self.riders[i].plan.wait_mark {
            self.riders[i].plan.wait_mark = waited / 5;
            let cause = Cause::Waiting { minutes: waited };
            self.feel(i, cause, Emotion::Bored, 0.12 * comfort);
            self.riders[i].mind.needs.information = informed * 0.5;
        }
        let limit = (headway / 60.0).clamp(12.0, 35.0)
            * (0.7 + 0.9 * self.riders[i].person.personality.patience);
        if late > limit && self.riders[i].leader.is_none() && self.chance(i, 0.004) {
            self.emit(i, EventKind::GaveUpWaiting { stop: site });
            let id = self.riders[i].id;
            for r in &mut self.riders {
                if r.id == id || r.leader == Some(id) {
                    r.journey.vehicle = None;
                    r.plan.timer = 0.0;
                }
            }
        }
    }

    fn feel_the_ride(&mut self, i: usize, c: usize) {
        self.watch_for_stop(i, c);
        self.ask_off_between_stops(i, c);
        let cabin = &self.cabins[c];
        let settled = self.riders[i].plan.phase == Phase::Riding;
        let destination = &cabin.plan.stops[usize::from(self.riders[i].journey.destination)];
        let due = f64::from(destination.arrival.0) + f64::from(cabin.delay.max(0.0));
        let late = cabin.delay / 60.0;
        let seats = cabin.seat_count().max(1) as f32;
        let load = cabin.load as f32;
        let (speed, rough, smooth) = (
            cabin.speed,
            cabin.roughness,
            self.clock - cabin.smooth_since,
        );
        let temperature = cabin.temperature;
        let mood = cabin.mood;
        let stopped = if cabin.berthed.is_some() {
            self.clock - cabin.stopped_at
        } else {
            0.0
        };
        let moving_door = cabin.next_stop;
        // Standing at a timepoint until the scheduled minute bothers nobody.
        let early = cabin
            .berthed
            .is_some_and(|s| self.clock < f64::from(cabin.plan.stops[s].departure.0));

        // Time.
        let slack = self.riders[i].journey.deadline.map(|d| d - due);
        let mark = (late.max(0.0) / 4.0) as u16;
        if mark > self.riders[i].plan.late_mark {
            self.riders[i].plan.late_mark = mark;
            let minutes = late as u16;
            let cause = if self.env.slick() {
                Cause::Storm { minutes }
            } else {
                Cause::RunningLate { minutes }
            };
            match slack {
                Some(s) if s < 60.0 => {
                    self.feel(i, cause, Emotion::Anxious, 0.35);
                    self.feel(i, cause, Emotion::Frustrated, 0.2);
                }
                _ => self.feel(i, cause, Emotion::Frustrated, 0.10),
            }
            self.riders[i].mind.needs.punctuality =
                slack.map_or(0.1, |s| (1.0 - s as f32 / 900.0).clamp(0.0, 1.0));
        }
        if let Some(t) = &self.riders[i].journey.transfer
            && !self.riders[i].plan.connection_worry
            && due + 90.0 > t.departs
            && late > 1.5
        {
            self.riders[i].plan.connection_worry = true;
            self.feel(i, Cause::MayMissConnection, Emotion::Anxious, 0.35);
        }
        if stopped > 75.0 && !early && !self.riders[i].plan.crowd_noted && self.chance(i, 0.02) {
            self.riders[i].plan.crowd_noted = true;
            self.feel(i, Cause::LongStop, Emotion::Frustrated, 0.12);
        }

        // The ride itself.
        if speed > 3.0 && settled {
            if rough > 1.6 && !self.riders[i].plan.rough_noted && self.chance(i, 0.06) {
                self.riders[i].plan.rough_noted = true;
                self.feel(i, Cause::RoughRide, Emotion::Frustrated, 0.25);
                self.feel(i, Cause::RoughRide, Emotion::Anxious, 0.2);
            } else if smooth > 300.0
                && rough < 0.1
                && !self.riders[i].plan.smooth_noted
                && self.chance(i, 0.003)
            {
                self.riders[i].plan.smooth_noted = true;
                self.feel(i, Cause::SmoothRide, Emotion::Calm, 0.2);
                self.feel(i, Cause::SmoothRide, Emotion::Grateful, 0.12);
            }
        }

        self.feel_the_road(i, c);

        // The cabin.
        let packed = ((load / seats - 1.05) / 0.4).clamp(0.0, 1.0);
        let r = &self.riders[i];
        let standing = settled && r.seat.is_none() && r.securement.is_none();
        self.riders[i].mind.needs.space = packed;
        if packed > 0.3 && !self.riders[i].plan.crowd_noted && self.chance(i, 0.03) {
            self.riders[i].plan.crowd_noted = true;
            let k = if standing { 0.26 } else { 0.13 };
            self.feel(i, Cause::Crowded, Emotion::Frustrated, k * packed);
            self.feel(i, Cause::Crowded, Emotion::Anxious, 0.5 * k * packed);
        }
        if standing {
            let r = &mut self.riders[i];
            let toll = 0.0004
                + 0.0012 * r.person.condition.fatigue
                + if r.person.needs_priority_seat() {
                    0.002
                } else {
                    0.0
                };
            r.mind.needs.rest = (r.mind.needs.rest + toll).min(1.0);
            let rest = r.mind.needs.rest;
            r.mind.drift(Emotion::Tired, rest, 0.004);
        }
        let cold = ((13.0 - temperature) / 10.0).clamp(0.0, 1.0);
        let hot = ((temperature - 27.0) / 8.0).clamp(0.0, 1.0);
        let r = &mut self.riders[i];
        r.mind.needs.warmth += (cold - r.mind.needs.warmth) * 0.008;
        r.mind.needs.cooling += (hot - r.mind.needs.cooling) * 0.008;
        if !r.plan.climate_noted
            && (r.mind.needs.cooling > 0.3 || (cold > 0.0 && r.mind.needs.warmth > 0.3))
        {
            r.plan.climate_noted = true;
            let cause = if hot > 0.0 {
                Cause::CabinHot
            } else {
                Cause::CabinCold
            };
            self.feel(i, cause, Emotion::Frustrated, 0.16);
            let bold = self.riders[i].person.personality.assertiveness;
            if self.riders[i].person.age > 15 && self.chance(i, 0.1 * bold) {
                self.complain(i, Topic::Temperature);
            }
        }

        // Newcomers wonder where they are when nobody calls the stops.
        let lost = self.riders[i].person.familiarity < 0.3
            || matches!(self.riders[i].person.vision, Vision::Blind { .. });
        if lost && settled && self.riders[i].leader.is_none() {
            let r = &self.riders[i];
            let ridden = moving_door.saturating_sub(usize::from(r.journey.origin));
            let unheard = self.cabins[c].announced.is_none_or(|a| a + 2 < moving_door);
            if unheard && ridden >= 3 && self.chance(i, 0.006) {
                self.feel(i, Cause::StopsNotAnnounced, Emotion::Anxious, 0.22);
            } else if unheard && self.chance(i, 0.003) {
                self.feel(i, Cause::LostOnRoute, Emotion::Confused, 0.3);
            }
        }

        // Moods spread a little through a car.
        let r = &mut self.riders[i];
        for (e, level) in [
            (Emotion::Anxious, mood[0]),
            (Emotion::Frustrated, mood[1]),
            (Emotion::Happy, mood[2]),
        ] {
            if level > r.mind.level(e) {
                r.mind.drift(e, level, 0.004);
            }
        }
        self.mind_the_neighbors(i, c);
        self.mind_the_dog(i, c);
        self.act_out(i, c);
    }

    /// Nerves on an icy mountain road, and relief at its end.
    fn feel_the_road(&mut self, i: usize, c: usize) {
        let cabin = &self.cabins[c];
        let Some(route) = self.characters.route(&cabin.plan.route) else {
            return;
        };
        if route.mountain_road.is_empty() || self.riders[i].plan.phase != Phase::Riding {
            return;
        }
        let along = |k: usize| {
            let name = cabin.plan.stops.get(k).map_or("", |s| s.name.as_str());
            route
                .mountain_road
                .iter()
                .any(|m| name.contains(m.as_str()))
        };
        let inside = along(cabin.next_stop) && cabin.next_stop > 0 && along(cabin.next_stop - 1);
        let gone_by = cabin.next_stop > 0 && !along(cabin.next_stop) && along(cabin.next_stop - 1);
        let (speed, sideways, rough) = (cabin.speed, cabin.motion.lateral.abs(), cabin.roughness);
        let nerves = self.rate(i, SituationKind::CanyonNerves);
        let worry = self.riders[i].person.personality.worry;
        let used_to_it = self.riders[i].person.familiarity;
        match self.riders[i].plan.canyon {
            Canyon::Before | Canyon::After if inside => {
                self.riders[i].plan.canyon = Canyon::Inside;
                if self.env.slick() {
                    self.feel(
                        i,
                        Cause::IcyRoad,
                        Emotion::Anxious,
                        nerves * (0.12 + 0.3 * worry - 0.1 * used_to_it),
                    );
                }
            }
            Canyon::Inside if gone_by => {
                self.riders[i].plan.canyon = Canyon::After;
                if self.env.slick() && rough < 0.5 {
                    self.feel(i, Cause::CarefulDriver, Emotion::Relieved, 0.35);
                    self.feel(i, Cause::CarefulDriver, Emotion::Grateful, 0.4);
                }
            }
            Canyon::Inside if self.env.slick() && speed > 4.0 => {
                // Curves taken at speed frighten; gentle ones wear at the
                // nerves of those who worry.
                let push = ((sideways - 0.8) / 1.2).clamp(0.0, 1.0);
                if push > 0.0 && self.chance(i, 0.10 * push) {
                    self.feel(i, Cause::IcyRoad, Emotion::Afraid, nerves * 0.25 * push);
                } else if self.chance(i, 0.003 * worry) {
                    self.feel(i, Cause::IcyRoad, Emotion::Anxious, 0.12 * nerves);
                }
            }
            _ => {}
        }
    }

    /// Averages of the moods that spread, and riders whom others notice.
    pub(crate) fn survey_cabins(&mut self) {
        for c in &mut self.cabins {
            let mut sum = [0.0; 3];
            let mut n = 0.0_f32;
            c.noticed.clear();
            for r in &self.riders {
                let Place::Aboard { vehicle, car, pos } = r.place else {
                    continue;
                };
                if vehicle != c.id {
                    continue;
                }
                n += 1.0;
                for (s, e) in
                    sum.iter_mut()
                        .zip([Emotion::Anxious, Emotion::Frustrated, Emotion::Happy])
                {
                    *s += r.mind.level(e);
                }
                let kind = if self.clock < r.plan.argue_until {
                    Disturbance::Argument
                } else if let Some(kind) = r.plan.loud {
                    kind
                } else if r.plan.uses_drugs && r.plan.phase == Phase::Riding {
                    Disturbance::DrugUse
                } else if r.person.condition.distress > 0.4 && r.mind.level(Emotion::Afraid) > 0.2 {
                    Disturbance::Distress
                } else {
                    continue;
                };
                c.noticed.push((r.id, car, pos, kind));
            }
            c.mood = sum.map(|s| s / n.max(1.0));
        }
    }

    fn together(&self, i: usize, other: RiderId) -> bool {
        let r = &self.riders[i];
        r.leader == Some(other)
            || self
                .index(other)
                .is_some_and(|j| self.riders[j].leader == Some(r.id))
    }

    fn mind_the_neighbors(&mut self, i: usize, c: usize) {
        if self.clock < self.riders[i].plan.cooled_at || self.cabins[c].noticed.is_empty() {
            return;
        }
        let Place::Aboard { car, pos, .. } = self.riders[i].place else {
            return;
        };
        let me = self.riders[i].id;
        let near = self.cabins[c]
            .noticed
            .iter()
            .find(|n| n.0 != me && n.1 == car && (n.2 - pos).length() < 5.0)
            .copied()
            .filter(|n| !self.together(i, n.0));
        let Some((who, _, _, kind)) = near else {
            return;
        };
        if !self.chance(i, 0.05) {
            return;
        }
        self.riders[i].plan.cooled_at = self.clock + 180.0;
        match kind {
            Disturbance::Argument => {
                self.feel(i, Cause::Argument, Emotion::Anxious, 0.35);
            }
            Disturbance::Distress | Disturbance::Intoxication => {
                self.feel(i, Cause::RiderInDistress { who }, Emotion::Sad, 0.14);
                self.feel(i, Cause::RiderInDistress { who }, Emotion::Anxious, 0.14);
            }
            Disturbance::DrugUse => {
                self.feel(i, Cause::Fumes, Emotion::Anxious, 0.2);
                self.feel(i, Cause::Fumes, Emotion::Frustrated, 0.15);
                let bold = self.riders[i].person.personality.assertiveness;
                if self.riders[i].person.age > 15 && self.chance(i, 0.2 * bold) {
                    self.complain(i, Topic::OtherRiders);
                }
            }
            Disturbance::LoudMedia | Disturbance::LoudCall => {
                if self.riders[i].person.hearing == Hearing::Deaf {
                    return;
                }
                self.feel(i, Cause::LoudRider { who }, Emotion::Frustrated, 0.2);
                self.riders[i].mind.needs.quiet = 0.6;
                let bold = self.riders[i].person.personality.assertiveness;
                if self.riders[i].person.age > 15 && self.chance(i, 0.12 * bold) {
                    self.complain(i, Topic::OtherRiders);
                }
            }
        }
    }

    /// Distress, anger, and noise that others can see or hear.
    fn act_out(&mut self, i: usize, c: usize) {
        if self.clock < self.riders[i].plan.idle_at || self.riders[i].plan.phase != Phase::Riding {
            return;
        }
        let r = &self.riders[i];
        let distress = r.person.condition.distress;
        if distress > 0.4 && r.mind.level(Emotion::Afraid) > 0.2 && self.chance(i, 0.02) {
            let level = distress;
            self.emit(
                i,
                EventKind::Disturbance {
                    kind: Disturbance::Distress,
                    level,
                },
            );
            self.say(i, Act::Distress, None);
        }
        if let Some(kind) = self.riders[i].plan.loud
            && self.chance(i, 0.01)
        {
            self.emit(i, EventKind::Disturbance { kind, level: 0.5 });
            if kind == Disturbance::LoudCall {
                self.say(i, Act::PhoneChat, None);
            }
        }
        if self.riders[i].plan.uses_drugs && self.chance(i, 0.004) {
            let kind = Disturbance::DrugUse;
            self.emit(i, EventKind::Disturbance { kind, level: 0.4 });
        }
        let r = &self.riders[i];
        if r.person.age < 16 || self.clock < r.plan.argue_until + 60.0 {
            return;
        }
        // Tempers make arguments.  At average moods, about 3 boardings in
        // 10,000 lead to a quarrel, and 1 in 10,000 to abuse of the operator.
        let temper = r.mind.level(Emotion::Angry) + 0.6 * r.mind.level(Emotion::Frustrated);
        let short = (1.2 - r.person.personality.patience) * self.settings.rates.incidents;
        let quarrel = 4e-6 * temper * short * self.rate(i, SituationKind::Argument);
        let abuse = 1.5e-6 * temper * short * self.rate(i, SituationKind::OperatorAbuse);
        if self.chance(i, quarrel) {
            self.quarrel(i);
        } else if self.cabins[c].bus() && self.chance(i, abuse) {
            self.start_argument(i);
        }
    }

    /// Starts an argument with the nearest grown rider.
    fn quarrel(&mut self, i: usize) {
        let Place::Aboard { vehicle, car, pos } = self.riders[i].place else {
            return;
        };
        let near = self
            .riders
            .iter()
            .filter(|r| r.id != self.riders[i].id && r.person.age > 15)
            .filter_map(|r| match r.place {
                Place::Aboard {
                    vehicle: v,
                    car: k,
                    pos: p,
                } if v == vehicle && k == car => Some(((p - pos).length(), r.id)),
                _ => None,
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, other)) = near.filter(|n| n.0 < 3.0) else {
            return;
        };
        self.say(i, Act::Quarrel, Some(Listener::Rider(other)));
        for id in [self.riders[i].id, other] {
            let Some(k) = self.index(id) else { continue };
            self.riders[k].plan.argue_until = self.clock + 25.0;
            self.set_activity(k, ActivityKind::Argue, Some(25.0));
            self.feel(k, Cause::Argument, Emotion::Angry, 0.4);
        }
        let kind = Disturbance::Argument;
        self.emit(i, EventKind::Disturbance { kind, level: 0.5 });
    }

    fn start_argument(&mut self, i: usize) {
        let t = self.riders[i].plan.rng.random_range(12.0..35.0);
        self.riders[i].plan.argue_until = self.clock + t;
        self.set_activity(i, ActivityKind::Argue, Some(t as f32));
        self.say(i, Act::Argue, None);
        let level = self.riders[i].mind.level(Emotion::Angry).max(0.4);
        self.emit(
            i,
            EventKind::Disturbance {
                kind: Disturbance::Argument,
                level,
            },
        );
    }

    // ---- Thoughts ----

    fn facts(&self, i: usize, c: Option<usize>) -> Facts {
        let r = &self.riders[i];
        let hour = hour_of(self.clock);
        let mut f = Facts {
            route: r.journey.route.clone(),
            going_to: r.journey.going_to.clone(),
            deadline: r.plan.starts.clone(),
            transfer: r
                .journey
                .transfer
                .as_ref()
                .map(|t| (t.route.clone(), t.minutes_to_next)),
            event: self.env.event.as_ref().map(|e| e.name.clone()),
            seated: r.seat.is_some(),
            aboard: matches!(r.place, Place::Aboard { .. }),
            dark: self.env.dark,
            morning: (4.0..12.0).contains(&hour),
            destination: r.plan.stop_name.clone(),
            bag: r.bags.iter().find_map(|b| match b.place {
                BagPlace::Bay(n) => {
                    let bays = c.map_or(2, |c| self.cabins[c].cars[0].bays.len());
                    let name = match usize::from(n) {
                        0 => "front",
                        n if n + 1 == bays => "back",
                        _ => "middle",
                    };
                    Some((b.describe(), name))
                }
                _ => None,
            }),
            ..Facts::default()
        };
        if let Some(c) = c {
            let plan = &self.cabins[c].plan;
            f.next = plan
                .stops
                .get(self.cabins[c].next_stop)
                .map(|s| spoken_stop(&s.name));
            f.train = !self.cabins[c].bus();
            let at = self.cabins[c].next_stop.max(1);
            let blocks = plan
                .stops
                .get(at)
                .is_some_and(|s| s.dist - plan.stops[at - 1].dist < 900.0);
            f.mountain = f.aboard && r.plan.canyon == Canyon::Inside;
            f.city = blocks && !f.mountain && !f.train;
        }
        f
    }

    fn maybe_think(&mut self, i: usize, c: Option<usize>) {
        if self.clock < self.riders[i].plan.think_at || self.riders[i].plan.asleep {
            return;
        }
        let topic = self.riders[i].plan.topic.take();
        let (cause, emotion, strength) = match topic {
            Some(t) => t,
            None => {
                if self.remark_on_the_route(i, c) {
                    return;
                }
                let cause = self.wander(i, c);
                (cause, self.riders[i].mind.dominant(), 0.1)
            }
        };
        let gap = if strength > 0.15 {
            9.0..24.0
        } else {
            30.0..95.0
        };
        let mut facts = self.facts(i, c);
        if cause == Cause::Overheard {
            facts.topic = self.topic(i);
        }
        let r = &mut self.riders[i];
        r.plan.think_at = self.clock + r.plan.rng.random_range(gap);
        let topic = ThoughtTopic {
            cause,
            emotion,
            strength,
        };
        let text = thoughts::compose(
            &mut r.plan.rng,
            &r.person,
            &facts,
            topic,
            &mut r.plan.own,
            &mut self.shared,
        );
        if let Some(text) = text {
            r.mind.think(Thought {
                time: self.clock,
                text,
                language: r
                    .person
                    .languages
                    .first()
                    .copied()
                    .unwrap_or(Language::English),
                cause,
                emotion,
            });
        }
    }

    fn remark_on_the_route(&mut self, i: usize, c: Option<usize>) -> bool {
        let Some(c) = c else { return false };
        let r = &self.riders[i];
        if r.person.is_child() || r.person.familiarity < 0.4 || r.plan.remarked {
            return false;
        }
        let cabin = &self.cabins[c];
        let Some(route) = self.characters.route(&cabin.plan.route) else {
            return false;
        };
        let at = match self.riders[i].place {
            Place::Aboard { .. } => cabin.next_stop,
            Place::Ground { .. } => usize::from(self.riders[i].journey.origin),
        };
        let name = cabin.plan.stops.get(at).map_or("", |s| s.name.as_str());
        let fitting: Vec<&str> = route
            .remarks
            .iter()
            .filter(|r| r.near.as_deref().is_none_or(|n| name.contains(n)))
            .filter(|r| {
                // Only somebody with a long memory talks of years.
                let p = &self.riders[i].person;
                !r.text.contains("years") || (p.age >= 45 && p.familiarity > 0.6)
            })
            .map(|r| r.text.as_str())
            .filter(|t| !self.shared.contains(&t.replace("  ", " ")))
            .collect();
        if fitting.is_empty() || self.riders[i].plan.rng.random::<f32>() > 0.2 {
            return false;
        }
        let text =
            fitting[self.riders[i].plan.rng.random_range(0..fitting.len())].replace("  ", " ");
        self.shared.remember(&text);
        let r = &mut self.riders[i];
        r.plan.remarked = true;
        r.plan.think_at = self.clock + r.plan.rng.random_range(30.0..95.0);
        r.mind.think(Thought {
            time: self.clock,
            text,
            language: r
                .person
                .languages
                .first()
                .copied()
                .unwrap_or(Language::English),
            cause: Cause::Scenery,
            emotion: r.mind.dominant(),
        });
        true
    }

    /// What an idle mind turns to.
    fn wander(&mut self, i: usize, c: Option<usize>) -> Cause {
        let r = &self.riders[i];
        let p = &r.person;
        let aboard = matches!(r.place, Place::Aboard { .. });
        let waited = ((self.clock - r.journey.arrived) / 60.0).max(0.0) as u16;
        let moving = c.is_some_and(|c| self.cabins[c].speed > 3.0);
        let clear = self.env.precipitation < 0.1 && !self.env.dark;
        let late = c.map_or(0.0, |c| self.cabins[c].delay);
        let k = p.condition;
        let route = c.and_then(|c| self.characters.route(&self.cabins[c].plan.route));
        let tone = route.and_then(|r| r.tone(self.clock));
        let load = c.map_or(0, |c| self.cabins[c].load);
        let noisy = c.is_some_and(|c| !self.cabins[c].noticed.is_empty());
        let below = r.bags.iter().any(|b| matches!(b.place, BagPlace::Bay(_)));
        let skier = r.bags.iter().any(Bag::ski_gear);
        let on = |yes: bool, w: f32| if yes { w } else { 0.0 };
        let list = [
            (Cause::Trip, 3.0),
            (Cause::Idle, 2.2),
            (
                Cause::Waiting { minutes: waited },
                on(
                    r.plan.phase == Phase::Waiting && waited >= 1 && r.journey.vehicle.is_some(),
                    1.6,
                ),
            ),
            (
                Cause::Scenery,
                on(
                    aboard && moving && !self.env.dark,
                    1.8 * p.personality.attention,
                ),
            ),
            (Cause::Regular, on(aboard && p.familiarity > 0.6, 0.7)),
            (Cause::NewToRoute, on(aboard && p.familiarity < 0.3, 2.0)),
            (Cause::Weather, on(clear && self.env.temperature > 5.0, 0.4)),
            (Cause::Fatigue, on(k.fatigue > 0.55, 2.5 * k.fatigue)),
            (Cause::Hunger, on(k.hunger > 0.6, 1.5)),
            (Cause::Pain, on(k.pain > 0.3, 1.5)),
            (Cause::InnerDistress, on(k.distress > 0.3, 9.0 * k.distress)),
            (
                Cause::Intoxicated,
                on(k.intoxication > 0.3, 5.0 * k.intoxication),
            ),
            (Cause::ChildRestless, on(p.stroller(), 1.0)),
            (Cause::SkiDay, on(skier, 5.0)),
            (
                Cause::BagBelow,
                on(aboard && below && !r.plan.bag_minded, 1.6),
            ),
            (
                Cause::QuietCabin,
                on(
                    aboard && load > 2 && !noisy && tone == Some(CabinTone::Quiet),
                    1.0,
                ),
            ),
            (
                Cause::LivelyCabin,
                on(aboard && load > 12 && tone == Some(CabinTone::Lively), 1.0),
            ),
            (
                Cause::Overheard,
                on(
                    aboard && load > 8 && tone != Some(CabinTone::Quiet) && route.is_some(),
                    0.8,
                ),
            ),
            (
                Cause::RunningLate {
                    minutes: (late / 60.0) as u16,
                },
                on(aboard && late > 240.0, 1.0),
            ),
        ];
        let total: f32 = list.iter().map(|l| l.1).sum();
        let mut pick = self.riders[i].plan.rng.random::<f32>() * total;
        for (cause, w) in list {
            pick -= w;
            if pick <= 0.0 && w > 0.0 {
                self.riders[i].plan.bag_minded |= cause == Cause::BagBelow;
                return cause;
            }
        }
        Cause::Idle
    }

    // ---- Outward signs ----

    fn pass_the_time(&mut self, i: usize, c: Option<usize>) {
        let r = &self.riders[i];
        let resting = matches!(r.plan.phase, Phase::Riding | Phase::Waiting) && r.speed == 0.0;
        if !resting
            || self.clock < r.plan.idle_at
            || r.activity.duration.is_some_and(|d| r.activity.elapsed < d)
        {
            return;
        }
        if r.person.wheeled()
            && r.plan.phase == Phase::Riding
            && r.plan.rng.clone().random::<f32>() < 0.6
        {
            return;
        }
        let aboard = r.plan.phase == Phase::Riding;
        let companion = r.leader.or_else(|| {
            let next = self.riders.get(i + 1)?;
            (next.leader == Some(r.id)).then_some(next.id)
        });
        let neighbor = if aboard && companion.is_none() && r.person.personality.sociability > 0.5 {
            self.sociable_neighbor(i)
        } else {
            None
        };
        let talk = self.talkativeness(i);
        let p = &r.person;
        let blind = matches!(p.vision, Vision::Blind { .. });
        let phone = p.has(|x| *x == Item::Phone) && !p.is_child();
        let seated = r.seat.is_some();
        let on = |yes: bool, w: f32| if yes { w } else { 0.0 };
        let stop = c
            .map(|c| self.cabins[c].plan.stops[usize::from(r.journey.origin)].amenities)
            .unwrap_or_default();
        let furnished = !self.fixtures.is_empty();
        let late = c.map_or(0.0, |c| self.cabins[c].delay);
        let away = 1.6 - p.personality.attention;
        let weary = p.condition.fatigue;
        let still = r.activity.kind;
        let base = match (aboard, seated) {
            (true, true) => ActivityKind::Sit,
            (true, false) => ActivityKind::HoldOn,
            _ => ActivityKind::Stand,
        };
        let chosen_bench = i64::from(r.person.age) > 60 || weary > 0.5;
        let warm = r.mind.needs.warmth;
        let options = [
            (base, 2.0),
            (ActivityKind::UsePhone, on(phone && !blind, 4.0 * away)),
            (
                ActivityKind::Read,
                on(p.has(|x| *x == Item::Book) && seated && !blind, 6.0),
            ),
            (
                ActivityKind::LookOutWindow,
                on(aboard && !blind, 2.5 * p.personality.attention),
            ),
            (
                ActivityKind::Doze,
                on(
                    aboard && seated && r.plan.sleepy && r.leader.is_none(),
                    14.0,
                ),
            ),
            (
                ActivityKind::Converse {
                    with: companion.or(neighbor).unwrap_or(RiderId(0)),
                },
                on(companion.is_some(), 5.0) + on(neighbor.is_some(), 0.5 * talk),
            ),
            (ActivityKind::SootheChild, on(p.stroller(), 2.0)),
            (
                ActivityKind::Eat,
                on(aboard && seated && r.plan.meal != Meal::None, 12.0),
            ),
            (
                ActivityKind::LookForVehicle,
                on(!aboard && !blind, 1.0 + if late > 60.0 { 2.0 } else { 0.0 }),
            ),
            (
                ActivityKind::SitOnBench,
                on(
                    !aboard && (stop.bench || furnished) && !p.wheeled(),
                    if chosen_bench { 5.0 } else { 1.5 },
                ),
            ),
            (
                ActivityKind::LeanOnShelter,
                on(!aboard && (stop.shelter || furnished) && !p.wheeled(), 0.8),
            ),
            (ActivityKind::ShiverOrStamp, on(!aboard, 6.0 * warm)),
            (ActivityKind::FanSelf, 5.0 * r.mind.needs.cooling),
            (
                ActivityKind::Pace,
                on(!aboard && p.condition.distress > 0.3, 5.0),
            ),
            (
                ActivityKind::Rock,
                on(aboard && p.condition.distress > 0.3, 5.0),
            ),
        ];
        let total: f32 = options.iter().map(|o| o.1).sum();
        let rng = &mut self.riders[i].plan.rng;
        let mut pick = rng.random::<f32>() * total;
        let wait = rng.random_range(8.0..45.0);
        let kind = options
            .iter()
            .find(|o| {
                pick -= o.1;
                pick <= 0.0 && o.1 > 0.0
            })
            .map_or(base, |o| o.0);
        self.riders[i].plan.idle_at = self.clock + wait;
        let kind = if aboard && self.riders[i].person.wheeled() && kind == base {
            still
        } else {
            kind
        };
        let was = self.riders[i].plan.asleep;
        self.riders[i].plan.asleep = kind == ActivityKind::Doze;
        if kind == ActivityKind::Eat && still != kind {
            self.starts_meal(i);
        }
        if was && kind != ActivityKind::Doze && self.chance(i, 0.6) {
            // Sleepers mostly sleep on.
            self.riders[i].plan.asleep = true;
            return;
        }
        let rests = matches!(kind, ActivityKind::SitOnBench | ActivityKind::LeanOnShelter);
        let rest = self.riders[i].plan.rest;
        let kind = match rest {
            _ if aboard || !furnished => kind,
            Some(_) if rests => return,
            // Restless people get up first.
            Some(_) if kind == ActivityKind::Pace => return self.rise(i),
            None if rests && self.go_rest(i, kind) => return,
            None if rests => base,
            _ => kind,
        };
        self.set_activity(i, kind, None);
        self.chat(i, c, kind);
    }

    fn chat(&mut self, i: usize, c: Option<usize>, kind: ActivityKind) {
        let talk = self.talkativeness(i);
        let sociable = self.riders[i].person.personality.sociability;
        match kind {
            ActivityKind::Converse { with } => {
                let friends = self.together(i, with);
                self.begin_talk(i, with, friends);
            }
            ActivityKind::UsePhone if self.chance(i, 0.03) => self.say(i, Act::PhoneChat, None),
            ActivityKind::SootheChild => {
                if self.chance(i, 0.15) {
                    self.say(i, Act::Comfort, None);
                }
                if self.chance(i, 0.05) {
                    self.feel(i, Cause::ChildRestless, Emotion::Anxious, 0.1);
                }
            }
            // Regulars in the front seats talk with the operator.
            ActivityKind::Sit | ActivityKind::LookOutWindow => {
                let front = matches!(self.riders[i].place, Place::Aboard { pos, car: 0, .. } if pos.x > -5.5);
                let bus = c.is_some_and(|c| self.cabins[c].bus());
                let regular =
                    self.riders[i].person.familiarity > 0.6 && self.riders[i].person.age > 17;
                let often = self.rate(i, SituationKind::ChatWithOperator);
                if front && bus && regular && self.chance(i, 0.05 * talk * often * sociable) {
                    self.say(i, Act::SmallTalk, None);
                }
            }
            _ => {}
        }
        if self.riders[i].person.condition.intoxication > 0.4 && self.chance(i, 0.12) {
            self.say(i, Act::Muse, None);
        }
    }

    fn update_cues(&mut self, i: usize, c: Option<usize>) {
        let r = &self.riders[i];
        let e = r.mind.dominant();
        let level = r.mind.level(e);
        let kind = r.activity.kind;
        let warm = r.mind.needs.warmth;
        let aboard = matches!(r.place, Place::Aboard { .. });
        let blind = matches!(r.person.vision, Vision::Blind { .. });
        let late = c.is_some_and(|c| self.cabins[c].delay > 180.0);
        let coming = !aboard
            && c.is_some_and(|c| {
                let k = &self.cabins[c];
                let left = k.plan.stops[usize::from(r.journey.origin)].dist - k.dist;
                (0.0..250.0).contains(&left)
            });
        let bold = r.person.personality.assertiveness;
        let expression = if r.plan.asleep {
            Expression::Neutral
        } else {
            match e {
                Emotion::Happy if level > 0.6 => Expression::Laugh,
                Emotion::Happy | Emotion::Grateful | Emotion::Relieved => Expression::Smile,
                Emotion::Anxious => Expression::Worried,
                Emotion::Afraid => Expression::Frightened,
                Emotion::Frustrated if level > 0.5 => Expression::Annoyed,
                Emotion::Frustrated => Expression::Frown,
                Emotion::Angry => Expression::Angry,
                Emotion::Sad => Expression::Sad,
                Emotion::Embarrassed => Expression::Embarrassed,
                Emotion::Confused => Expression::Confused,
                Emotion::Tired | Emotion::Bored => Expression::Weary,
                Emotion::Hurt => Expression::Pained,
                Emotion::Calm => Expression::Neutral,
            }
        };
        let posture = match e {
            _ if warm > 0.25 => Posture::Huddled,
            _ if r.plan.asleep => Posture::Slumped,
            Emotion::Anxious | Emotion::Afraid | Emotion::Angry => Posture::Tense,
            Emotion::Tired | Emotion::Sad => Posture::Slumped,
            _ if kind == ActivityKind::LeanOnShelter
                || r.rests().is_some_and(|f| f.kind == FixtureKind::Wall) =>
            {
                Posture::Leaning
            }
            _ if kind == ActivityKind::HoldOn => Posture::Upright,
            _ => Posture::Relaxed,
        };
        let gaze = match kind {
            _ if r.plan.asleep => Gaze::Closed,
            ActivityKind::UsePhone => Gaze::Phone,
            ActivityKind::Read | ActivityKind::SootheChild => Gaze::Down,
            ActivityKind::LookOutWindow => Gaze::Window,
            ActivityKind::Converse { with } => Gaze::Rider(with),
            ActivityKind::TalkToOperator
            | ActivityKind::AwaitTicket
            | ActivityKind::TakeTicket
            | ActivityKind::Argue => Gaze::Operator,
            ActivityKind::LookForVehicle | ActivityKind::SignalVehicle => Gaze::ApproachingVehicle,
            _ if blind => Gaze::Ahead,
            _ if coming => Gaze::ApproachingVehicle,
            ActivityKind::WaitAtDoor => Gaze::Door,
            _ if e == Emotion::Confused || (e == Emotion::Anxious && aboard) => Gaze::Around,
            _ if e == Emotion::Sad || e == Emotion::Embarrassed => Gaze::Down,
            _ => Gaze::Ahead,
        };
        let gesture = match e {
            _ if r.plan.asleep => Gesture::None,
            _ if warm > 0.3 => Gesture::RubHands,
            Emotion::Frustrated | Emotion::Anxious if late && !blind => Gesture::CheckTime,
            Emotion::Frustrated if bold > 0.5 => Gesture::CrossArms,
            Emotion::Frustrated | Emotion::Bored => Gesture::TapFoot,
            Emotion::Anxious | Emotion::Afraid => Gesture::ClutchBag,
            Emotion::Grateful => Gesture::Nod,
            _ => Gesture::None,
        };
        self.riders[i].cues = Cues {
            posture,
            gaze,
            expression,
            gesture,
        };
    }

    // ---- The operator ----

    /// Applies something the operator says or does to riders.
    pub fn act(&mut self, vehicle: VehicleId, action: OperatorAction) {
        let Some(c) = self.cabin_index(Some(vehicle)) else {
            return;
        };
        let of = |w: &Self, id: RiderId| {
            w.index(id)
                .filter(|i| w.riders[*i].journey.vehicle == Some(vehicle))
        };
        match action {
            OperatorAction::Greet { tone } => {
                for i in 0..self.riders.len() {
                    let r = &self.riders[i];
                    let near = matches!(
                        r.plan.phase,
                        Phase::SteppingIn
                            | Phase::Paying
                            | Phase::AtFarebox
                            | Phase::AwaitingTicket
                    );
                    if !near || r.journey.vehicle != Some(vehicle) {
                        continue;
                    }
                    match tone {
                        Tone::Warm => {
                            self.feel(i, Cause::Greeted, Emotion::Happy, 0.16);
                            self.feel(i, Cause::Greeted, Emotion::Grateful, 0.06);
                        }
                        Tone::Neutral => self.feel(i, Cause::Greeted, Emotion::Calm, 0.06),
                        Tone::Curt => self.feel(i, Cause::OperatorCurt, Emotion::Frustrated, 0.12),
                    }
                }
            }
            OperatorAction::Answer { rider, tone } => {
                let Some(i) = of(self, rider) else { return };
                let asked = self.riders[i].plan.question.take();
                if matches!(asked, Some((Question::StrollerOpen { .. }, _))) {
                    self.riders[i].plan.stroller = Stroller::Allowed;
                }
                if tone == Tone::Curt {
                    self.feel(i, Cause::OperatorCurt, Emotion::Frustrated, 0.28);
                    self.feel(i, Cause::OperatorCurt, Emotion::Embarrassed, 0.15);
                    self.provoke(i);
                } else if asked.is_some() {
                    self.feel(i, Cause::QuestionAnswered, Emotion::Relieved, 0.3);
                    if tone == Tone::Warm {
                        self.feel(i, Cause::OperatorKind, Emotion::Grateful, 0.2);
                    }
                    self.say(i, Act::Thank, None);
                }
                self.riders[i].mind.needs.information = 0.0;
                if self.riders[i].plan.phase == Phase::AtFarebox {
                    self.riders[i].plan.timer = self.riders[i].plan.timer.min(0.6);
                }
            }
            OperatorAction::Refuse { rider } => {
                let Some(i) = of(self, rider) else { return };
                match self.riders[i].plan.question.take() {
                    Some((Question::StrollerOpen { .. }, _)) => return self.asked_to_fold(i),
                    Some((Question::PetAboard, _)) => return self.talk_of_dog(i, c, action),
                    _ => {}
                }
                for r in &mut self.riders {
                    if r.id == rider || r.leader == Some(rider) {
                        r.plan.off_here = None;
                    }
                }
                self.feel(i, Cause::QuestionIgnored, Emotion::Frustrated, 0.25);
                self.feel(i, Cause::QuestionIgnored, Emotion::Confused, 0.2);
            }
            OperatorAction::AnnounceStop { stop } => {
                self.cabins[c].announced = Some(stop.into());
                for i in 0..self.riders.len() {
                    let r = &self.riders[i];
                    let aboard =
                        matches!(r.place, Place::Aboard { vehicle: v, .. } if v == vehicle);
                    let p = &r.person;
                    let listens = p.familiarity < 0.3
                        || matches!(p.vision, Vision::Blind { .. })
                        || p.cognition.is_some();
                    if aboard && listens && p.hearing != Hearing::Deaf && !r.plan.rang {
                        self.feel(i, Cause::StopsAnnounced, Emotion::Calm, 0.06);
                        self.riders[i].mind.needs.information *= 0.4;
                    }
                }
            }
            OperatorAction::Apologize => {
                for i in 0..self.riders.len() {
                    let aboard = matches!(self.riders[i].place, Place::Aboard { vehicle: v, .. } if v == vehicle);
                    if aboard && self.riders[i].mind.level(Emotion::Frustrated) > 0.1 {
                        self.feel(i, Cause::OperatorApologized, Emotion::Relieved, 0.2);
                        self.feel(i, Cause::OperatorApologized, Emotion::Frustrated, -0.12);
                    }
                }
            }
            OperatorAction::AskToMove { rider, tone } => self.ask_to_move(c, rider, tone),
            OperatorAction::HoldOn => {
                // Forewarned riders keep their footing through the next move.
                self.cabins[c].shock_after = self.clock + 2.0;
            }
            OperatorAction::Secure { rider } => {
                let Some(i) = of(self, rider) else { return };
                match self.riders[i].plan.phase {
                    Phase::AwaitingStraps => {
                        self.riders[i].plan.phase = Phase::Strapping;
                        self.riders[i].plan.timer = 24.0;
                        self.set_activity(
                            i,
                            ActivityKind::Securement { attaching: true },
                            Some(24.0),
                        );
                    }
                    Phase::ReleasingStraps => {
                        self.riders[i].plan.timer = self.riders[i].plan.timer.min(9.0);
                        self.set_activity(
                            i,
                            ActivityKind::Securement { attaching: false },
                            Some(9.0),
                        );
                    }
                    _ => {}
                }
            }
            OperatorAction::WaiveFare { rider, tone } => {
                let Some(i) = of(self, rider) else { return };
                self.feel(
                    i,
                    Cause::FareWaived,
                    Emotion::Grateful,
                    if tone == Tone::Curt { 0.15 } else { 0.4 },
                );
                self.feel(i, Cause::FareWaived, Emotion::Embarrassed, -0.2);
                self.say(i, Act::PayLater, None);
                self.riders[i].plan.timer = 0.4;
            }
            OperatorAction::InsistOnFare { rider, tone } => self.insist(c, rider, tone),
            OperatorAction::IssueTickets {
                rider,
                ticket,
                count,
            } => {
                if let Some(i) = of(self, rider) {
                    self.receive_tickets(i, ticket, count);
                }
            }
            OperatorAction::DenyTicket { rider, reason } => {
                if let Some(i) = of(self, rider) {
                    self.go_without_ticket(i, reason);
                }
            }
            OperatorAction::CheckOn { rider } => {
                let Some(i) = of(self, rider) else { return };
                self.riders[i].plan.asleep = false;
                self.feel(i, Cause::OperatorKind, Emotion::Grateful, 0.3);
                if self.riders[i].plan.phase == Phase::Down {
                    self.riders[i].plan.timer = self.riders[i].plan.timer.min(4.0);
                }
            }
            OperatorAction::Deescalate { rider } => {
                let Some(i) = of(self, rider) else { return };
                self.feel(i, Cause::CalmedByOperator, Emotion::Calm, 0.4);
                self.feel(i, Cause::CalmedByOperator, Emotion::Grateful, 0.15);
                self.riders[i].mind.soothe(0.55);
                if self.clock < self.riders[i].plan.argue_until && self.chance(i, 0.7) {
                    self.riders[i].plan.argue_until = self.clock;
                    self.feel(i, Cause::CalmedByOperator, Emotion::Angry, -0.4);
                    self.say(i, Act::CoolDown, None);
                }
            }
            OperatorAction::Remind { rider, tone } => {
                let Some(i) = of(self, rider) else { return };
                if self.asked_to_put_food_away(i, tone) {
                    return;
                }
                let heeds = if tone == Tone::Curt { 0.55 } else { 0.88 };
                if self.riders[i].plan.loud.is_some() && self.chance(i, heeds) {
                    self.riders[i].plan.loud = None;
                    self.say(i, Act::Sorry, None);
                    self.feel(
                        i,
                        Cause::AskedToMove {
                            curtly: tone == Tone::Curt,
                        },
                        Emotion::Embarrassed,
                        0.2,
                    );
                } else {
                    self.feel(i, Cause::OperatorCurt, Emotion::Angry, 0.25);
                    self.provoke(i);
                }
            }
            OperatorAction::AskToFold { rider } => {
                let Some(i) = of(self, rider) else { return };
                self.asked_to_fold(i);
            }
            OperatorAction::AskAboutAnimal { rider } | OperatorAction::ControlAnimal { rider } => {
                let Some(i) = of(self, rider) else { return };
                self.talk_of_dog(i, c, action);
            }
            OperatorAction::HandleBags { rider, bay } => self.handle_bags(c, rider, bay),
            OperatorAction::CountLine => self.count_line(c),
            OperatorAction::ReplyToTip {
                rider,
                accepted,
                tone,
            } => {
                if let Some(i) = self.index(rider) {
                    self.reply_to_tip(i, accepted, tone);
                }
            }
            OperatorAction::CallForHelp { rider } => {
                let Some(i) = of(self, rider) else { return };
                if self.riders[i].plan.helped {
                    return;
                }
                self.feel(i, Cause::HelpCalled, Emotion::Relieved, 0.3);
                self.riders[i].plan.helped = true;
                if self.riders[i].plan.phase == Phase::Emergency {
                    let t = self.riders[i].plan.rng.random_range(600.0..900.0);
                    self.riders[i].plan.timer = t;
                }
                for j in 0..self.riders.len() {
                    let worried = self.riders[j].mind.level(Emotion::Afraid) > 0.15;
                    if j != i && worried && self.riders[j].journey.vehicle == Some(vehicle) {
                        self.feel(j, Cause::HelpCalled, Emotion::Relieved, 0.2);
                    }
                }
            }
        }
    }

    /// A curt word may tip a rider who is already angry into an argument.
    fn provoke(&mut self, i: usize) {
        let r = &self.riders[i];
        let anger = r.mind.level(Emotion::Angry) + 0.5 * r.mind.level(Emotion::Frustrated);
        let t = r.person.personality;
        self.feel(i, Cause::OperatorCurt, Emotion::Angry, 0.2);
        if anger > 0.35
            && self.riders[i].person.age > 15
            && self.chance(i, anger * (1.2 - t.patience) * 0.6)
        {
            self.start_argument(i);
        }
    }

    fn ask_to_move(&mut self, c: usize, rider: Option<RiderId>, tone: Tone) {
        let curtly = tone == Tone::Curt;
        let targets: Vec<usize> = match rider {
            Some(id) => self.index(id).into_iter().collect(),
            None => self.front_standees(c),
        };
        for i in targets {
            if self.riders[i].plan.phase != Phase::Riding || self.riders[i].person.wheeled() {
                continue;
            }
            self.feel(i, Cause::AskedToMove { curtly }, Emotion::Embarrassed, 0.08);
            if curtly {
                self.feel(i, Cause::AskedToMove { curtly }, Emotion::Frustrated, 0.2);
            }
            if self.chance(i, if curtly { 0.85 } else { 0.94 }) {
                match rider {
                    Some(_) => self.give_way(i, c),
                    None => drop(self.move_back(i, c)),
                }
            }
        }
    }

    fn insist(&mut self, c: usize, rider: RiderId, tone: Tone) {
        let Some(i) = self.index(rider) else { return };
        if self.riders[i].plan.phase != Phase::AtFarebox {
            return;
        }
        self.feel(i, Cause::FareInsisted, Emotion::Embarrassed, 0.3);
        self.feel(i, Cause::FareInsisted, Emotion::Frustrated, 0.3);
        if tone == Tone::Curt {
            self.feel(i, Cause::FareInsisted, Emotion::Angry, 0.25);
        }
        if self.riders[i].person.fare.cash == 0 && self.chance(i, 0.35) {
            let product = FareProduct::ThreeHour;
            self.emit(
                i,
                EventKind::CashInserted {
                    cents: 275,
                    due: 275,
                    product,
                },
            );
            self.riders[i].plan.timer = 3.0;
            self.set_activity(i, ActivityKind::PayCash, Some(3.0));
            return;
        }
        self.provoke(i);
        if self.clock >= self.riders[i].plan.argue_until && self.cabins[c].berthed.is_some() {
            // Gets off, and tries the next bus.
            self.riders[i].journey.destination = self.riders[i].journey.origin;
            self.go_out_by(i, c, 0);
        }
    }

    // ---- The automatic operator ----

    pub(crate) fn automatic_driver_talk(&mut self, c: usize) {
        if !self.settings.automatic_operator {
            return;
        }
        let cabin = &self.cabins[c];
        let id = cabin.id;
        let next = cabin.next_stop;
        if let Some(s) = cabin.plan.stops.get(next)
            && cabin.announced != Some(next)
            && s.dist - cabin.dist < 260.0
        {
            self.act(id, OperatorAction::AnnounceStop { stop: next as u16 });
        }
    }

    /// Schedules a courteous reply to what riders just did.
    pub(crate) fn reply_automatically(&mut self, from: usize) {
        if !self.settings.automatic_operator {
            return;
        }
        // Time to touch the screen, and print.
        let prints = |count: u8| 3.6 + 1.1 * f64::from(count);
        for k in from..self.events.len() {
            let e = &self.events[k];
            let Some(vehicle) = e.vehicle else { continue };
            let rider = e.rider;
            let tone = Tone::Warm;
            let (delay, action) = match &e.kind {
                EventKind::Boarded { .. } if rider.0.is_multiple_of(2) => {
                    (0.8, OperatorAction::Greet { tone })
                }
                EventKind::Spoke(Speech {
                    question: Some(Question::StrollerOpen { needed: false }),
                    ..
                }) => (1.5, OperatorAction::AskToFold { rider }),
                EventKind::AnimalUnruly => (2.0, OperatorAction::ControlAnimal { rider }),
                EventKind::Spoke(s) if s.question.is_some() => {
                    (1.2, OperatorAction::Answer { rider, tone })
                }
                EventKind::AssistanceNeeded(Assistance::Straps | Assistance::ReleaseStraps) => {
                    (3.0, OperatorAction::Secure { rider })
                }
                EventKind::AssistanceNeeded(Assistance::MoveBack) => {
                    (1.5, OperatorAction::AskToMove { rider: None, tone })
                }
                EventKind::AssistanceNeeded(Assistance::AfterFall) => {
                    (5.0, OperatorAction::CheckOn { rider })
                }
                EventKind::FareMissing { explained: true } => {
                    (1.5, OperatorAction::WaiveFare { rider, tone })
                }
                EventKind::TapAttempt { valid: false, .. } => {
                    (2.0, OperatorAction::WaiveFare { rider, tone })
                }
                EventKind::MedicalEmergency
                | EventKind::Fell {
                    injury: Injury::NeedsAmbulance,
                } => (6.0, OperatorAction::CallForHelp { rider }),
                &EventKind::TicketAwaited { ticket, count }
                | &EventKind::TicketRequested { ticket, count }
                    if self.settings.automatic_tickets =>
                {
                    let action = OperatorAction::IssueTickets {
                        rider,
                        ticket,
                        count,
                    };
                    (prints(count), action)
                }
                EventKind::Disturbance {
                    kind: Disturbance::LoudMedia | Disturbance::LoudCall | Disturbance::DrugUse,
                    ..
                }
                | EventKind::EatsAboard => (20.0, OperatorAction::Remind { rider, tone }),
                EventKind::Disturbance { .. } => (8.0, OperatorAction::Deescalate { rider }),
                _ => continue,
            };
            self.due.push((self.clock + delay, vehicle, action));
        }
    }
}
