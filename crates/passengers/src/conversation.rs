//! Exchanges between two riders, written as whole scripts so that each line
//! answers the one before.

use rand::RngExt;

use crate::activity::{ActivityKind, Place};
use crate::character::CabinTone;
use crate::event::{EventKind, Listener, Manner, Speech};
use crate::mind::{Cause, Emotion};
use crate::person::{Hearing, Language, Purpose};
use crate::world::{Canyon, Phase, World, hour_of};
use crate::{RiderId, VehicleId};

type When = u32;

const ANY: When = 0;
const MORNING: When = 1;
const EVENING: When = 1 << 1;
const LATE: When = 1 << 2;
const ICE: When = 1 << 3;
const COLD: When = 1 << 4;
const HOT: When = 1 << 5;
const UPHILL: When = 1 << 6;
const DOWNHILL: When = 1 << 7;
const FLYING: When = 1 << 8;
const LANDED: When = 1 << 9;
const AIRWORK: When = 1 << 10;
const PUPILS: When = 1 << 11;
const COLLEGE: When = 1 << 12;
const WORKERS: When = 1 << 13;
const GAME: When = 1 << 14;
const ELDERS: When = 1 << 15;
const WEEKDAY: When = 1 << 16;
const ABOARD: When = 1 << 17;
const TOURISTS: When = 1 << 18;
const HOME: When = 1 << 19;
const FULL: When = 1 << 20;
const CANYON: When = 1 << 21;
const AFTERNOON: When = 1 << 22;
/// On the way to the store.
const TO_STORE: When = 1 << 23;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Who {
    Friends,
    Strangers,
    Either,
    /// From the same residence or the next one, on a SeniorShopper trip.
    Neighbors,
    /// The child speaks first.
    Family,
}

/// The conditions, words in one of the route's topics (or an empty string),
/// and lines that alternate between the two riders.
struct Script(Who, When, &'static str, &'static [&'static str]);

use Script as S;
use Who::{Either, Family, Friends, Neighbors, Strangers};

#[rustfmt::skip]
const SCRIPTS: &[Script] = &[
    S(Friends, ANY, "", &["Did you call your mom back?", "I texted her.", "That's not calling.", "I know it's not."]),
    S(Friends, AFTERNOON, "", &["What are we doing about dinner?", "Leftovers?", "We had leftovers yesterday.", "Then they're really leftovers."]),
    S(Friends, ANY, "", &["You remember the keys?", "I thought you had the keys.", "...", "I'm kidding. I have the keys."]),
    S(Friends, ANY, "", &["How's your knee?", "Better. Stairs are still a project.", "You doing the exercises?", "I'm thinking about the exercises."]),
    S(Friends, ANY, "", &["She got the job.", "No! The one at the hospital?", "Starts the first.", "Oh, good for her."]),
    S(Friends, ANY, "", &["He wants to get a dog.", "In that apartment?", "That's what I said.", "What kind of dog?", "A big one."]),
    S(Friends, ANY, "", &["What time do you have?", "Quarter past or so.", "Okay. We're okay."]),
    S(Friends, ANY, "", &["Did you see the thing I sent you?", "The video? I was in a meeting.", "So you didn't watch it.", "I watched it twice."]),
    S(Friends, HOME, "", &["I could sleep for a week.", "You say that every day.", "Every day it's true."]),
    S(Friends, MORNING, "", &["You eat anything?", "Coffee.", "That's not anything."]),
    S(Friends, EVENING, "", &["Good night, though.", "It was a good night.", "We should do that more.", "We always say that."]),
    S(Friends, TOURISTS | ABOARD, "", &["Is that our stop?", "Two more, I think.", "You think?", "The map says two more."]),
    S(Friends, TOURISTS, "", &["My ears are still popped.", "Drink some water.", "Everybody here keeps telling me that."]),
    S(Friends, ELDERS, "", &["Did you take the blue one?", "I took the blue one.", "And the white one?", "Let me ride the bus in peace."]),
    S(Friends, WEEKDAY | WORKERS, "", &["Is it true about Kevin?", "Two weeks' notice. Monday.", "Who's doing the schedule, then?", "Guess."]),
    S(Friends, PUPILS | WEEKDAY, "", &["Did you do the thing for third?", "What thing?", "The thing. With the graph.", "Oh, no. Let me see yours."]),
    S(Friends, PUPILS, "", &["She left me on read.", "For how long?", "Since lunch.", "It's been like two hours. Relax."]),
    S(Friends, PUPILS | WEEKDAY | MORNING, "", &["If we have a sub, I'm so happy.", "It's not a sub. I saw the car.", "Don't say that."]),
    S(Friends, PUPILS, "", &["Can I have a chip?", "You always say one.", "One.", "That was four."]),
    S(Friends, PUPILS, "math", &["Who do you have for math?", "Still the same one.", "I'm sorry for you."]),
    S(Friends, PUPILS, "ootball", &["Are you going Friday?", "Is it home or away?", "Home.", "Then yeah. I'm not taking two buses to watch us lose."]),
    S(Friends, COLLEGE, "", &["How did it go?", "I wrote words. They were on the page.", "Same.", "Curve. There has to be a curve."]),
    S(Friends, COLLEGE, "", &["Are you done with the group project?", "My part is.", "Is anybody else's?", "What do you think?"]),
    S(Friends, COLLEGE, "oommate", &["He ate my yogurt again.", "Did it have your name on it?", "It had my name on it twice."]),
    S(Friends, GAME, "", &["Got the tickets?", "On my phone.", "What's your battery at?", "Don't ask me that."]),
    S(Friends, GAME, "", &["I've got a feeling about tonight.", "You had a feeling last time.", "That was a different feeling."]),
    S(Friends, FLYING, "", &["Do you have the passports?", "You had me check at the house.", "Check again.", "I have the passports."]),
    S(Friends, FLYING, "", &["What gate is it?", "It doesn't say yet.", "Is that bad?", "It's hours from now."]),
    S(Friends, LANDED, "", &["I'm never taking the middle seat again.", "You offered.", "I was being nice. I'm done being nice."]),
    S(Friends, UPHILL, "", &["What do you want to start on?", "Something easy. My legs aren't awake.", "That's what you said last time, and then we did the trees.", "That was your idea."]),
    S(Friends, UPHILL, "", &["Did you bring the sunscreen?", "It's snowing.", "That's how I got burned last time."]),
    S(Friends, UPHILL, "", &["Where's your other glove?", "In my pocket.", "Is it?", "It's in one of the pockets."]),
    S(Friends, DOWNHILL, "", &["One more run, you said.", "And it was the best one.", "I can't feel my feet.", "But it was the best one."]),
    S(Friends, DOWNHILL, "", &["My socks are soaked.", "Don't take your boots off in here.", "I already loosened them.", "I can tell."]),
    S(Friends, DOWNHILL, "", &["You okay? That was a big one.", "Only my pride.", "I got it on video.", "Please delete it.", "No."]),

    S(Neighbors, TO_STORE, "", &["Did you bring your list?", "It's on the counter. I can see it from here.", "You'll remember.", "Everything but the one thing I came for."]),
    S(Neighbors, TO_STORE, "", &["Chicken thighs are on sale.", "How much?", "Ninety-nine cents a pound.", "Then I'm making soup."]),
    S(Neighbors, TO_STORE, "", &["Do you want anything from the bakery?", "Are you going that way?", "I'm always going that way.", "Then a rye, if they have one."]),
    S(Neighbors, TO_STORE, "", &["Where are you headed first?", "Pharmacy. The line's short if you get there before ten.", "Oh, that's smart. I'll follow you."]),
    S(Neighbors, TO_STORE | COLD, "", &["It's supposed to snow.", "That's why I'm out today.", "You and the whole building."]),
    S(Neighbors, HOME, "", &["What did you end up with?", "More than I went for.", "That's how they get you."]),
    S(Neighbors, HOME, "", &["They were out of the good bread.", "I got the last one, if you want half.", "You'd split it?", "I can't eat a whole loaf. Take half."]),
    S(Neighbors, HOME, "", &["Is your ice cream going to make it?", "If we hit the lights.", "Then I'm rooting for the lights."]),
    S(Neighbors, HOME, "", &["You need a hand with those upstairs?", "I've got the cart, thanks. You?", "One bag and a cane. I'm traveling light."]),
    S(Neighbors, HOME, "", &["How'd you do?", "Forty-one dollars, and I had coupons.", "It used to fill two bags, forty dollars.", "It used to fill the cart."]),
    S(Neighbors, ANY, "", &["Are you coming to cards tomorrow?", "Who's dealing?", "I am.", "Then I'm bringing my own quarters."]),
    S(Neighbors, ANY, "", &["We missed you at the potluck.", "I was at my daughter's.", "How is she?", "Bossy. She gets it from me."]),
    S(Neighbors, ANY, "", &["How's the new hip?", "Better than the old one.", "You're moving well.", "I'm showing off."]),
    S(Neighbors, ANY, "", &["Is the elevator fixed?", "The left one is.", "So half fixed.", "We've had worse years."]),
    S(Neighbors, ANY, "", &["My granddaughter got into Mines.", "Engineering?", "She says she'll build me a bridge.", "Get that in writing."]),
    S(Neighbors, ANY, "", &["What did you do before you retired?", "Thirty-one years at the phone company. You?", "Nursing. Nights, mostly.", "Then we probably talked."]),

    S(Family, ABOARD, "", &["Can I pull the cord?", "When it's our stop.", "Is it our stop?", "Not yet.", "Now?", "I'll tell you. I promise."]),
    S(Family, ABOARD, "", &["Why does the bus go down like that?", "So people can get on more easily.", "Can our car do that?", "No. Buses are special."]),
    S(Family, ABOARD, "", &["Who's driving?", "The driver, up front.", "Do they get to do it every day?", "Pretty much."]),
    S(Family, ANY, "", &["I'm hungry.", "You just had breakfast.", "That was a long time ago.", "It was an hour ago."]),
    S(Family, ANY, "", &["What's that building?", "I don't know. What do you think it is?", "A castle.", "Then it's a castle."]),
    S(Family, LATE, "", &["Are we late?", "A little.", "Is it my fault?", "No, baby. It's nobody's fault."]),
    S(Family, FLYING, "", &["Will the plane have snacks?", "Probably.", "What if it doesn't?", "Then I have snacks."]),
    S(Family, COLD, "", &["I can see my breath.", "Me too.", "I'm a dragon.", "You're a very cold dragon."]),

    S(Either, UPHILL, "now totals", &["What did they say this morning?", "Good few inches overnight.", "At the base?", "Mid-mountain. It'll be softer up top."]),
    S(Either, UPHILL, "return bus", &["What time are you going down?", "The one before the last one. I'm not getting left up there.", "Smart. It fills right up."]),
    S(Either, UPHILL | ICE, "canyon", &["I couldn't drive this today.", "That's why I don't. I drove it once in a storm.", "And?", "And now I take the bus."]),
    S(Either, ICE | CANYON, "canyon", &["Is it always like this through here?", "In the snow? This is a good day.", "They're taking it slow, at least.", "Slow is good. I like slow."]),
    S(Either, UPHILL, "arking in Nederland", &["At least we don't have to park.", "Have you tried on a Saturday? You end up halfway back to Boulder.", "Never again."]),
    S(Strangers, UPHILL, "", &["First time up this year?", "Third. You?", "First. Go easy on me, knees."]),
    S(Strangers, DOWNHILL, "return bus", &["I really didn't think we'd all fit.", "Last week we didn't.", "What did people do?", "Waited an hour. In ski boots."]),
    S(Strangers, DOWNHILL, "", &["How was your side?", "Windy up top. The trees were good.", "I'm going to feel this tomorrow.", "I feel it now."]),
    S(Either, ABOARD, "bears in the trash", &["Did it get into yours, too?", "Third time. I bought the strap and everything.", "They know about the strap."]),
    S(Either, ABOARD, "center lanes", &["I waited on the wrong side again.", "It's the middle now.", "I know it's the middle. My feet don't know it's the middle."]),
    S(Either, ABOARD, "Lynx", &["So is this one going away, or what?", "Some say it's the Lynx after that.", "But does it still stop here?", "That's what I'd like to know."]),
    S(Strangers, FLYING, "aking the flight", &["What time's yours?", "Not until ten-thirty. I get nervous.", "Mine's before that, and I'm not nervous.", "Now I'm nervous for you."]),
    S(Either, FULL | ABOARD, "there will be a seat", &["I got lucky with this seat.", "I stood the whole way last time.", "With the bags?", "With the bags."]),
    S(Either, AIRWORK, "didn't come", &["Were you out there the day it never showed?", "Me and five others. We split a ride.", "Did they dock you?", "Half a point. I'm still mad."]),
    S(Either, AIRWORK, "", &["You on ramp today?", "Bags till noon, then I float.", "In this wind?", "It's always this wind."]),
    S(Either, AIRWORK | MORNING, "", &["What time did you get up?", "Two-thirty.", "I don't even call that morning."]),
    S(Either, WORKERS, "vertime", &["They ask you to stay again?", "They don't ask.", "Yeah. Me neither."]),
    S(Either, WORKERS, "hiring", &["Is your place still looking?", "Nights. Always nights.", "How are nights?", "Quiet. You get used to lunch at three."]),
    S(Either, ABOARD, "Rent", &["They sent the renewal.", "How bad?", "I read it twice, in case I had it upside down."]),
    S(Either, ABOARD, "Prices", &["Six dollars for eggs.", "Where?", "Doesn't matter where. Everywhere."]),
    S(Either, ABOARD, "Construction", &["How long have those cones been there?", "My son was in middle school.", "And now?", "He drives."]),
    S(Either, ABOARD, "Elk", &["There were six of them on the green this morning.", "Doing what?", "Whatever they wanted."]),
    S(Either, ELDERS, "Grandchildren", &["How's the little one?", "Walking. Nobody told the furniture.", "Oh, it goes so fast."]),

    S(Strangers, LATE, "", &["Do you know if something happened?", "They're only behind. Traffic, I guess.", "It's always traffic.", "Except when it's a train."]),
    S(Strangers, COLD, "", &["Cold enough for you?", "It's the wind that does it.", "It is the wind."]),
    S(Strangers, HOT, "", &["Is the air on?", "I think this is the air.", "Huh."]),
    S(Strangers, ANY, "", &["Is that a good book?", "I'm not sure yet. Somebody just died.", "Oh. Well, don't tell me who."]),
    S(Strangers, ANY, "", &["I like your hat.", "Oh! Thank you. My sister made it.", "Tell her somebody on the bus said so."]),
    S(Strangers, WORKERS | WEEKDAY | MORNING, "", &["You're usually on the other side.", "Somebody had my seat.", "The nerve.", "I'll live."]),
    S(Strangers, ELDERS, "", &["I've been riding since before they had that thing that talks.", "Did somebody call out the stops?", "If they felt like it."]),
];

#[rustfmt::skip]
const SPANISH: &[&[(&str, &str)]] = &[
    &[("¿Trajiste las llaves?", "Did you bring the keys?"), ("Sí, aquí están.", "Yes, here they are."), ("Menos mal.", "Thank goodness.")],
    &[("¿Qué hacemos de cenar?", "What should we make for dinner?"), ("Lo que sea, pero rápido.", "Anything, as long as it's quick."), ("Huevitos, pues.", "Eggs, then.")],
    &[("¿Ya le hablaste a tu mamá?", "Did you call your mom yet?"), ("Al rato le marco.", "I'll call her in a while."), ("Eso dijiste ayer.", "That's what you said yesterday.")],
    &[("¿Cuánto falta?", "How much longer?"), ("Como diez minutos.", "About ten minutes."), ("Qué bueno, ya me cansé.", "Good, I'm tired.")],
];

#[derive(Clone, Debug)]
pub(crate) struct Talk {
    pub riders: [RiderId; 2],
    friends: bool,
    script: Option<(bool, usize)>,
    line: usize,
    next: f64,
}

impl World {
    /// Lets two riders talk, on and off, for as long as they sit or stand
    /// together.
    pub(crate) fn begin_talk(&mut self, i: usize, with: RiderId, friends: bool) {
        let me = self.riders[i].id;
        if self
            .talks
            .iter()
            .any(|t| t.riders.contains(&me) || t.riders.contains(&with))
        {
            return;
        }
        let next = self.clock + self.riders[i].plan.rng.random_range(1.0..12.0);
        self.talks.push(Talk {
            riders: [me, with],
            friends,
            script: None,
            line: 0,
            next,
        });
    }

    /// Somebody seated nearby who looks willing to talk.
    pub(crate) fn sociable_neighbor(&self, i: usize) -> Option<RiderId> {
        let me = &self.riders[i];
        let Place::Aboard { vehicle, car, pos } = me.place else {
            return None;
        };
        let open = |r: &crate::Rider| {
            r.plan.phase == Phase::Riding
                && r.seat.is_some()
                && !r.plan.asleep
                && r.leader.is_none()
                && r.person.age >= 18
                && r.person.english > 0.6
                && r.person.personality.sociability > 0.5
        };
        if !open(me) {
            return None;
        }
        self.riders
            .iter()
            .find(|r| {
                r.id != me.id
                    && open(r)
                    && matches!(r.place, Place::Aboard { vehicle: v, car: k, pos: p }
                        if v == vehicle && k == car && (p - pos).length() < 0.9)
            })
            .map(|r| r.id)
    }

    pub(crate) fn carry_on_talks(&mut self) {
        let mut talks = std::mem::take(&mut self.talks);
        talks.retain_mut(|t| t.next > self.clock || self.carry_on(t));
        talks.append(&mut self.talks);
        self.talks = talks;
    }

    /// Speaks the next line, or starts a script.  `false` ends the talk.
    fn carry_on(&mut self, t: &mut Talk) -> bool {
        let (Some(a), Some(b)) = (self.index(t.riders[0]), self.index(t.riders[1])) else {
            return false;
        };
        let place = |i: usize| match self.riders[i].place {
            Place::Aboard { vehicle, .. } => (Some(vehicle), true),
            Place::Ground { .. } => (self.riders[i].journey.vehicle, false),
        };
        let settled = |i: usize| {
            let r = &self.riders[i];
            matches!(r.plan.phase, Phase::Riding | Phase::Waiting) && r.speed == 0.0
        };
        if place(a) != place(b) || !settled(a) || !settled(b) {
            // Companions pick up again after boarding.
            t.script = None;
            t.next = self.clock + 15.0;
            return t.friends;
        }
        if self.riders[a].plan.asleep || self.riders[b].plan.asleep {
            t.script = None;
            t.next = self.clock + 120.0;
            return true;
        }
        let Some((spanish, k)) = t.script else {
            t.script = self.choose_script(a, b, t.friends, place(a));
            t.line = 0;
            if t.script.is_none() {
                t.next = self.clock + 120.0;
                return t.friends;
            }
            return true;
        };
        let speaker = [a, b][t.line % 2];
        let other = t.riders[(t.line + 1) % 2];
        let (text, gloss, last) = if spanish {
            let (es, en) = SPANISH[k][t.line];
            (es, Some(en.to_owned()), t.line + 1 == SPANISH[k].len())
        } else {
            (SCRIPTS[k].3[t.line], None, t.line + 1 == SCRIPTS[k].3.len())
        };
        let language = if spanish {
            Language::Spanish
        } else {
            Language::English
        };
        self.set_activity(speaker, ActivityKind::Converse { with: other }, None);
        self.emit(
            speaker,
            EventKind::Spoke(Speech {
                text: text.to_owned(),
                language,
                gloss,
                to: Listener::Rider(other),
                manner: Manner::Normal,
                question: None,
            }),
        );
        t.line += 1;
        let rng = &mut self.riders[speaker].plan.rng;
        if !last {
            t.next = self.clock + 0.9 + 0.055 * text.len() as f64 + rng.random_range(0.3..2.5);
            return true;
        }
        let talk = self.talkativeness(speaker);
        let rng = &mut self.riders[speaker].plan.rng;
        t.next = self.clock + rng.random_range(150.0..600.0) / f64::from(talk.max(0.1));
        t.script = None;
        for i in [a, b].into_iter().filter(|_| !t.friends) {
            self.feel(i, Cause::PleasantChat, Emotion::Happy, 0.08);
        }
        // Strangers trade a few words, and leave each other in peace.
        t.friends
            || self.are_neighbors(speaker, other)
            || self.riders[speaker].plan.rng.random::<f32>() < 0.35
    }

    /// Multiplier of ordinary talk, from the route's character at this hour.
    pub(crate) fn talkativeness(&self, i: usize) -> f32 {
        self.characters
            .route(&self.riders[i].journey.route)
            .map_or(1.0, |r| {
                r.chattiness
                    * match r.tone(self.clock) {
                        Some(CabinTone::Quiet) => 0.3,
                        Some(CabinTone::Lively) => 1.4,
                        None => 1.0,
                    }
            })
    }

    fn choose_script(
        &mut self,
        a: usize,
        b: usize,
        friends: bool,
        place: (Option<VehicleId>, bool),
    ) -> Option<(bool, usize)> {
        let neighbors = self.are_neighbors(a, self.riders[b].id);
        let (p, q) = (&self.riders[a].person, &self.riders[b].person);
        if p.hearing == Hearing::Deaf || q.hearing == Hearing::Deaf {
            return None;
        }
        let spanish = |x: &crate::Person| x.languages.first() == Some(&Language::Spanish);
        if friends && spanish(p) && spanish(q) && !p.is_child() && !q.is_child() {
            let k = self.rng.random_range(0..SPANISH.len());
            return self.unsaid(SCRIPTS.len() + k).then_some((true, k));
        }
        if p.english < 0.5 || q.english < 0.5 {
            return None;
        }
        // A teenager and an adult talk too, but no script here suits both.
        let pupils = [p, q]
            .iter()
            .all(|r| r.purpose == Purpose::School && r.age > 12);
        if !pupils && p.age.max(q.age) >= 18 && [p, q].iter().any(|r| r.is_teen()) {
            return None;
        }
        let who = match (p.is_child(), q.is_child()) {
            (true, false) => Who::Family,
            (false, false) if friends => Who::Friends,
            (false, false) if neighbors => Who::Neighbors,
            (false, false) => Who::Strangers,
            _ => return None,
        };
        let cabin = self.cabin_index(place.0).map(|c| &self.cabins[c]);
        let hour = hour_of(self.clock);
        let both = |f: &dyn Fn(&crate::Person) -> bool| f(p) && f(q);
        let purpose = |x: Purpose| both(&|p| p.purpose == x);
        let going =
            |x: &str| self.riders[a].journey.going_to == x && self.riders[b].journey.going_to == x;
        let skiing = |i: usize| self.riders[i].bags.iter().any(crate::Bag::ski_gear);
        let skiing = skiing(a) || skiing(b);
        let feels = self.env.feels_like();
        let when = |yes: bool, n: When| if yes { n } else { 0 };
        let have = when((4.0..11.0).contains(&hour), MORNING)
            | when((12.0..20.0).contains(&hour), AFTERNOON)
            | when(!(4.0..18.0).contains(&hour), EVENING)
            | when(cabin.is_some_and(|c| c.delay > 300.0), LATE)
            | when(self.env.slick(), ICE)
            | when(feels < 0.0 && !place.1, COLD)
            | when(feels > 30.0, HOT)
            | when(skiing && going("Eldora"), UPHILL)
            | when(skiing && !going("Eldora"), DOWNHILL)
            | when(purpose(Purpose::AirportDeparture), FLYING)
            | when(purpose(Purpose::AirportArrival), LANDED)
            | when(purpose(Purpose::AirportWork), AIRWORK)
            | when(pupils || both(&|p| p.age < 18), PUPILS)
            | when(purpose(Purpose::College), COLLEGE)
            | when(
                purpose(Purpose::WorkCommute) || purpose(Purpose::NightShift),
                WORKERS,
            )
            | when(purpose(Purpose::SportsEvent), GAME)
            | when(both(&|p| p.is_older()), ELDERS)
            | when(!self.env.weekend(), WEEKDAY)
            | when(place.1, ABOARD)
            | when(purpose(Purpose::Sightseeing), TOURISTS)
            | when(going("home"), HOME)
            | when(neighbors && going("the store"), TO_STORE)
            | when(self.riders[a].plan.canyon == Canyon::Inside, CANYON)
            | when(cabin.is_some_and(|c| c.load + 4 > c.seat_count()), FULL);
        let topics = self
            .characters
            .route(&self.riders[a].journey.route)
            .map_or(&[][..], |r| &r.topics);
        let topical =
            |words: &str| words.is_empty() || topics.iter().any(|t| t.text.contains(words));
        // Pupils and children do not talk like their elders.
        let young = have & PUPILS != 0;
        let fitting: Vec<(usize, f32)> = SCRIPTS
            .iter()
            .enumerate()
            .filter(|(k, s)| {
                (s.0 == who || (s.0 == Who::Either && who != Who::Family))
                    && s.1 & !have == 0
                    && (!young || s.1 & PUPILS != 0)
                    && topical(s.2)
                    && self.unsaid(*k)
            })
            .map(|(k, s)| {
                let special = s.1.count_ones() as f32 + if s.2.is_empty() { 0.0 } else { 2.0 };
                (k, 1.0 + 1.5 * special)
            })
            .collect();
        let total: f32 = fitting.iter().map(|f| f.1).sum();
        let mut pick = self.rng.random::<f32>() * total;
        let k = fitting.iter().find(|f| {
            pick -= f.1;
            pick <= 0.0
        })?;
        self.said.push_back(k.0);
        if self.said.len() > 60 {
            self.said.pop_front();
        }
        Some((false, k.0))
    }

    fn unsaid(&self, script: usize) -> bool {
        !self.said.contains(&script)
    }
}
