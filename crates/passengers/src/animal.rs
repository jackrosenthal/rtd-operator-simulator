//! Dogs on a leash, which are nearly always service animals, and what the
//! operator may ask about them.

use crate::activity::Place;
use crate::event::{EventKind, OperatorAction, Question};
use crate::mind::{Cause, Emotion};
use crate::person::Dog;
use crate::speech::Act;
use crate::world::{Phase, World};

/// Seconds for which a dog barks and lunges.
const UNRULY: f64 = 25.0;

impl World {
    /// Runs every second.  The odds are assumed: about 1 pet in 100 loses its
    /// temper during a ride, and 1 service dog in 1,000.
    pub(crate) fn mind_the_dog(&mut self, i: usize, c: usize) {
        let odds = match self.riders[i].person.dog() {
            None => return,
            Some(Dog::Service) => 1e-6,
            Some(Dog::Pet) => 1.2e-5,
        };
        if self.riders[i].plan.phase == Phase::Riding
            && self.chance(i, odds * self.settings.rates.incidents)
        {
            self.turn_unruly(i, c);
        }
    }

    fn turn_unruly(&mut self, i: usize, c: usize) {
        self.riders[i].plan.unruly_until = self.clock + UNRULY;
        self.emit(i, EventKind::AnimalUnruly);
        self.say(i, Act::DogTrouble, None);
        self.feel(i, Cause::OwnDogUnruly, Emotion::Embarrassed, 0.4);
        let Place::Aboard { pos, .. } = self.riders[i].place else {
            return;
        };
        let who = self.riders[i].id;
        let vehicle = self.cabins[c].id;
        for j in 0..self.riders.len() {
            let near = matches!(self.riders[j].place, Place::Aboard { vehicle: v, pos: p, .. }
                if v == vehicle && (p - pos).length() < 4.0);
            if near && j != i {
                self.feel(j, Cause::UnrulyDog { who }, Emotion::Afraid, 0.35);
            }
        }
    }

    pub(crate) fn talk_of_dog(&mut self, i: usize, c: usize, action: OperatorAction) {
        let Some(dog) = self.riders[i].person.dog() else {
            return;
        };
        match action {
            OperatorAction::AskAboutAnimal { .. } => {
                let honest = self.riders[i].person.personality.assertiveness < 0.6;
                if dog == Dog::Pet && honest {
                    let q = Question::PetAboard;
                    self.riders[i].plan.question = Some((q, self.clock + 20.0));
                    self.ask(i, Act::OnlyAPet, None, Some(q));
                } else {
                    self.say(i, Act::ServiceAnimal, None);
                }
            }
            OperatorAction::ControlAnimal { .. } => {
                self.riders[i].plan.unruly_until = self.clock.min(self.riders[i].plan.unruly_until);
                self.say(i, Act::DogSorry, None);
            }
            _ => {
                // Off again here, or at the next stop.
                let here = self.cabins[c].berthed.is_some();
                let next = self.cabins[c].next_stop as u16;
                self.feel(i, Cause::PetTurnedAway, Emotion::Frustrated, 0.3);
                let r = &mut self.riders[i];
                r.journey.destination = if here { r.journey.origin } else { next };
                if here {
                    self.go_out_by(i, c, 0);
                }
            }
        }
    }
}
