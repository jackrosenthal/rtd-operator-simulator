//! Eating on board, which RTD's guide asks operators to discourage politely,
//! except for riders whose health needs the food.

use serde::{Deserialize, Serialize};

use crate::event::{EventKind, Tone};
use crate::mind::{Cause, Emotion};
use crate::person::Person;
use crate::speech::Act;
use crate::world::World;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Meal {
    #[default]
    None,
    Snack,
    /// Low blood sugar, for example.
    Needed,
    /// The rider told the operator about the need.
    Explained,
}

impl Meal {
    /// One rider in 150 brings a snack out, and one in six of those has to; both
    /// are guesses.
    pub fn of(person: &Person) -> Self {
        let roll = person.look.seed / 7 % 900;
        match roll {
            _ if person.age < 10 || person.look.face_mask => Self::None,
            0 => Self::Needed,
            1..=5 => Self::Snack,
            _ => Self::None,
        }
    }
}

impl World {
    pub(crate) fn starts_meal(&mut self, i: usize) {
        if self.riders[i].plan.meal != Meal::Explained {
            self.emit(i, EventKind::EatsAboard);
        }
    }

    /// True when the rider eats, so that the request is about the food.
    pub(crate) fn asked_to_put_food_away(&mut self, i: usize, tone: Tone) -> bool {
        let curt = tone == Tone::Curt;
        match self.riders[i].plan.meal {
            Meal::None | Meal::Explained => return false,
            Meal::Needed => {
                self.riders[i].plan.meal = Meal::Explained;
                self.say(i, Act::HasToEat, None);
            }
            Meal::Snack => {
                self.riders[i].plan.meal = Meal::None;
                self.riders[i].plan.idle_at = self.clock + 2.0;
                self.say(i, Act::PutFoodAway, None);
            }
        }
        if curt {
            self.feel(i, Cause::OperatorCurt, Emotion::Angry, 0.25);
        }
        true
    }
}
