//! Strollers, which riders fold before boarding a bus unless somebody needs
//! the stroller open.

use serde::{Deserialize, Serialize};

use crate::activity::ActivityKind;
use crate::event::{EventKind, Question, Topic};
use crate::mind::{Cause, Emotion};
use crate::speech::Act;
use crate::world::World;

/// Seconds to take a baby out, and to fold the stroller.
const FOLDING: f32 = 6.0;
/// Seconds until a rider without an answer boards anyway.
const PATIENCE: f32 = 25.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Stroller {
    #[default]
    Open,
    Folding,
    Folded,
    /// Waits for the operator's answer.
    Asking,
    /// Boards open.
    Allowed,
}

impl World {
    /// Most riders know the rule, and fold the stroller unasked.
    pub(crate) fn folds_unasked(&mut self, i: usize) -> bool {
        let r = &self.riders[i];
        let p = &r.person;
        let folds = r.plan.stroller == Stroller::Open
            && p.stroller()
            && !p.needs_stroller_open()
            && !p.look.seed.is_multiple_of(5);
        if folds {
            self.fold(i);
        }
        folds
    }

    fn fold(&mut self, i: usize) {
        self.riders[i].plan.stroller = Stroller::Folding;
        self.riders[i].plan.timer = FOLDING;
        self.set_activity(i, ActivityKind::FoldStroller, Some(FOLDING));
        self.feel(i, Cause::StrollerTrouble, Emotion::Anxious, 0.1);
    }

    /// True while a stroller keeps the rider from stepping up.
    pub(crate) fn minds_stroller(&mut self, i: usize, c: usize) -> bool {
        if !self.riders[i].person.stroller() || !self.cabins[c].bus() {
            return false;
        }
        let waited = self.riders[i].plan.timer <= 0.0;
        let stroller = self.riders[i].plan.stroller;
        match stroller {
            Stroller::Folded | Stroller::Allowed => return false,
            Stroller::Folding if waited => self.riders[i].plan.stroller = Stroller::Folded,
            Stroller::Asking if waited => self.riders[i].plan.stroller = Stroller::Allowed,
            Stroller::Folding | Stroller::Asking => return true,
            Stroller::Open if self.folds_unasked(i) => return true,
            Stroller::Open => {
                let needed = self.riders[i].person.needs_stroller_open();
                let question = Question::StrollerOpen { needed };
                let act = if needed {
                    Act::NeedStrollerOpen
                } else {
                    Act::KeepStrollerOpen
                };
                let until = self.clock + f64::from(PATIENCE);
                let plan = &mut self.riders[i].plan;
                plan.stroller = Stroller::Asking;
                plan.timer = PATIENCE;
                plan.question = Some((question, until));
                self.set_activity(i, ActivityKind::TalkToOperator, Some(PATIENCE));
                self.ask(i, act, None, Some(question));
                return true;
            }
        }
        false
    }

    pub(crate) fn asked_to_fold(&mut self, i: usize) {
        if self.riders[i].plan.stroller != Stroller::Asking {
            return;
        }
        self.riders[i].plan.question = None;
        if self.riders[i].person.needs_stroller_open() {
            self.emit(i, EventKind::StrollerRefused);
            self.feel(i, Cause::StrollerRefused, Emotion::Angry, 0.35);
            self.feel(i, Cause::StrollerRefused, Emotion::Frustrated, 0.4);
            self.complain(i, Topic::Access);
            self.riders[i].plan.stroller = Stroller::Open;
        } else {
            self.say(i, Act::WillFold, None);
            self.fold(i);
        }
    }
}
