//! Turns a rider's state into a first-person thought.
//!
//! A line applies when the rider meets every condition in its first field, so
//! a thought can only mention what is true of the rider.  `[a|b]` picks one
//! variant, and `{name}` fills in a fact from the trip.

use std::collections::VecDeque;

use rand::RngExt;
use rand_pcg::Pcg32;

use crate::mind::{Cause, Emotion};
use crate::person::*;

type Need = u64;

const ANY: Need = 0;
const CHILD: Need = 1;
const TEEN: Need = 1 << 1;
const GROWN: Need = 1 << 2;
const ELDER: Need = 1 << 3;
const HOMEWARD: Need = 1 << 4;
const OUTBOUND: Need = 1 << 5;
const DEADLINE: Need = 1 << 6;
const TRANSFER: Need = 1 << 7;
const NEW: Need = 1 << 8;
const REGULAR: Need = 1 << 9;
const WORRIER: Need = 1 << 10;
const EASY: Need = 1 << 11;
const SHORT: Need = 1 << 12;
const FUNNY: Need = 1 << 13;
const KIND: Need = 1 << 14;
const SOCIAL: Need = 1 << 15;
const WHEELS: Need = 1 << 16;
const AID: Need = 1 << 17;
const BLIND: Need = 1 << 18;
const DEAF: Need = 1 << 19;
const SIGHTED: Need = 1 << 20;
const PARENT: Need = 1 << 21;
const TIRED: Need = 1 << 22;
const WORK: Need = 1 << 23;
const NIGHT: Need = 1 << 24;
const SCHOOL: Need = 1 << 25;
const COLLEGE: Need = 1 << 26;
const MEDICAL: Need = 1 << 27;
const GROCERY: Need = 1 << 28;
const FLYING: Need = 1 << 29;
const GAME: Need = 1 << 30;
const TOURIST: Need = 1 << 31;
const INTERVIEW: Need = 1 << 32;
const SHELTER: Need = 1 << 33;
const BAGS: Need = 1 << 34;
const SEATED: Need = 1 << 35;
const STANDING: Need = 1 << 36;
const MORNING: Need = 1 << 37;
const DARK: Need = 1 << 38;
const PHONE: Need = 1 << 39;
const PREGNANT: Need = 1 << 40;
const ROUTINE: Need = 1 << 41;
const BIKE: Need = 1 << 42;
const HEARS: Need = 1 << 43;
const UNHOUSED: Need = 1 << 44;
const WORSHIP: Need = 1 << 45;
const VISIT: Need = 1 << 46;
const BUS: Need = 1 << 47;
const TRAIN: Need = 1 << 48;
const LANDED: Need = 1 << 49;
const LATER: Need = 1 << 50;
const OFFICE: Need = 1 << 51;
const SKIER: Need = 1 << 52;
const AIRWORK: Need = 1 << 53;
const ASHORE: Need = 1 << 54;
const CITY: Need = 1 << 55;
const MOUNTAIN: Need = 1 << 56;
/// A deadline that people set, not an airline.
const APPT: Need = 1 << 57;

struct Line(Need, &'static str);

/// Facts a thought may mention.  A line which needs a missing fact does not
/// apply.
#[derive(Clone, Debug, Default)]
pub(crate) struct Facts {
    pub destination: String,
    pub next: Option<String>,
    pub route: String,
    pub going_to: String,
    pub deadline: Option<String>,
    pub transfer: Option<(String, u16)>,
    pub event: Option<String>,
    pub seated: bool,
    pub aboard: bool,
    pub train: bool,
    pub dark: bool,
    pub morning: bool,
    /// Between city blocks, or up a canyon.  Neither holds on a highway.
    pub city: bool,
    pub mountain: bool,
    /// Something that others on the route talk about.
    pub topic: Option<String>,
    /// A bag in a bay, and which bay.
    pub bag: Option<(String, &'static str)>,
}

impl Facts {
    fn fill(&self, name: &str, cause: Cause) -> Option<String> {
        let minutes = || match cause {
            Cause::Waiting { minutes }
            | Cause::BusLate { minutes }
            | Cause::BusLeftEarly { minutes }
            | Cause::RunningLate { minutes }
            | Cause::Storm { minutes }
            | Cause::ArrivingLate { minutes } => Some(minutes.max(1)),
            _ => None,
        };
        Some(match name {
            "stop" => self.destination.clone(),
            "next" => self.next.clone()?,
            "route" => self.route.clone(),
            "ride" => if self.train { "train" } else { "bus" }.to_owned(),
            "going" => self.going_to.clone(),
            "time" => self.deadline.clone()?,
            "other" => self.transfer.as_ref()?.0.clone(),
            "wait" => format!("{} minutes", self.transfer.as_ref()?.1),
            "event" => self.event.clone()?,
            "topic" => self.topic.clone()?,
            "bag" => self.bag.as_ref()?.0.clone(),
            "bay" => self.bag.as_ref()?.1.to_owned(),
            "min" => match minutes()? {
                1 => "a minute".to_owned(),
                n => match NUMBERS.get(usize::from(n)) {
                    Some(word) => format!("{word} minutes"),
                    None => format!("{n} minutes"),
                },
            },
            _ => return None,
        })
    }
}

const NUMBERS: [&str; 13] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
    "eleven", "twelve",
];

fn traits(p: &Person, f: &Facts) -> Need {
    let t = p.personality;
    let when = |yes: bool, n: Need| if yes { n } else { 0 };
    let blind = matches!(p.vision, Vision::Blind { .. });
    let home = f.going_to == "home";
    when(p.is_child(), CHILD)
        | when(p.is_teen(), TEEN)
        | when(p.age >= 18, GROWN)
        | when(p.is_older(), ELDER)
        | when(home, HOMEWARD)
        | when(!home, OUTBOUND)
        | when(f.deadline.is_some(), DEADLINE)
        | when(
            f.deadline.is_some() && p.purpose != Purpose::AirportDeparture,
            APPT,
        )
        | when(f.transfer.is_some(), TRANSFER)
        | when(p.familiarity < 0.3, NEW)
        | when(p.familiarity > 0.6, REGULAR)
        | when(t.worry > 0.55, WORRIER)
        | when(t.patience > 0.55, EASY)
        | when(t.patience < 0.42, SHORT)
        | when(t.humor > 0.55, FUNNY)
        | when(t.kindness > 0.62, KIND)
        | when(t.sociability > 0.55, SOCIAL)
        | when(p.wheeled(), WHEELS)
        | when(p.mobility != Mobility::Unaided, AID)
        | when(blind, BLIND)
        | when(!blind, SIGHTED)
        | when(p.hearing == Hearing::Deaf, DEAF)
        | when(p.hearing != Hearing::Deaf, HEARS)
        | when(p.stroller(), PARENT)
        | when(p.condition.fatigue > 0.55, TIRED)
        | when(
            p.purpose == Purpose::WorkCommute || p.purpose == Purpose::AirportWork,
            WORK,
        )
        | when(p.purpose == Purpose::NightShift, NIGHT)
        | when(p.purpose == Purpose::School, SCHOOL)
        | when(p.purpose == Purpose::College, COLLEGE)
        | when(p.purpose == Purpose::Medical, MEDICAL)
        | when(p.purpose == Purpose::Groceries, GROCERY)
        | when(p.purpose == Purpose::AirportDeparture, FLYING)
        | when(p.purpose == Purpose::AirportArrival, LANDED)
        | when(p.purpose == Purpose::SportsEvent, GAME)
        | when(p.purpose == Purpose::Sightseeing, TOURIST)
        | when(p.purpose == Purpose::JobInterview, INTERVIEW)
        | when(p.purpose == Purpose::Worship, WORSHIP)
        | when(p.purpose == Purpose::Visiting, VISIT)
        | when(p.purpose == Purpose::Shelter, SHELTER)
        | when(
            p.has(|i| {
                matches!(
                    i,
                    Item::GroceryBags { .. }
                        | Item::Suitcase { .. }
                        | Item::LargeBags { .. }
                        | Item::FoldingCart
                )
            }),
            BAGS,
        )
        | when(f.aboard && f.seated && !p.wheeled(), SEATED)
        | when(f.aboard && !f.seated && !p.wheeled(), STANDING)
        | when(f.city, CITY)
        | when(f.mountain, MOUNTAIN)
        | when(f.morning, MORNING)
        | when(!f.morning, LATER)
        | when(f.dark, DARK)
        | when(p.occupation == Occupation::Office, OFFICE)
        | when(p.has(|i| matches!(i, Item::Skis | Item::Snowboard)), SKIER)
        | when(p.purpose == Purpose::AirportWork, AIRWORK)
        | when(!f.aboard, ASHORE)
        | when(p.has(|i| matches!(i, Item::Phone)) && !blind, PHONE)
        | when(p.pregnant, PREGNANT)
        | when(p.cognition.is_some(), ROUTINE)
        | when(p.bike(), BIKE)
        | when(p.condition.unhoused, UNHOUSED)
        | when(f.train, TRAIN)
        | when(!f.train, BUS)
}

#[rustfmt::skip]
fn lines(cause: Cause) -> &'static [Line] {
    use Line as L;
    match cause {
        Cause::Waiting { .. } => &[
            L(GROWN, "[Any minute now.|Should be here soon.|Okay. Any time now.]"),
            L(ANY, "I've been standing here {min}."),
            L(GROWN, "{min} so far. [Not terrible.|Could be worse.|Feels longer.]"),
            L(PHONE, "The app said four minutes, four minutes ago."),
            L(PHONE | REGULAR, "I should have checked the app before I left."),
            L(REGULAR, "I left the house [on time|early] for this."),
            L(NEW, "I hope this is the right side of the street."),
            L(NEW, "Is this even the right stop? The sign says {route}. [Okay.|I think it's fine.]"),
            L(FUNNY, "If I light a cigarette, the {ride} will come. And I don't even smoke."),
            L(FUNNY, "[I have now read every sticker on this pole.|I know this curb very well now.]"),
            L(EASY, "[It'll come when it comes.|No rush.|Nice to just stand still for once.]"),
            L(TEEN, "[This is taking forever.|Bro, where is it.|I could've walked by now.]"),
            L(ELDER, "My knees don't care for this waiting."),
            L(ELDER | EASY, "I've waited longer than this for less."),
            L(BLIND, "That engine's too light. Not mine yet."),
            L(BLIND, "Traffic, traffic, a truck. I'll know the bus when I hear it."),
            L(DEAF, "Keep looking up the road. I won't hear it pull in."),
            L(WHEELS, "I hope there's room in the wheelchair spot."),
            L(PARENT, "Please stay asleep, please stay asleep."),
            L(NIGHT, "[Quiet out. Just me and the streetlights.|Everyone else is headed to bed.]"),
            L(WORK | DEADLINE, "If it comes in the next couple of minutes, I'm still fine for {time}."),
            L(CHILD, "[Is it that one?|Is that our bus?|Can I press the button this time?]"),
            L(CHILD, "I'm going to count red cars until it comes."),
        ],
        Cause::BusLate { .. } => &[
            L(ANY, "It's {min} late now."),
            L(ANY, "[{min} late.|Late by {min}, and counting.] [Come on.|Come on, {route}.|Where is it?]"),
            L(REGULAR, "[It's the {route}, of course it's late.|This one's usually good. Something must have happened.]"),
            L(REGULAR | SHORT, "[Again.|Every single week.|Third time this month.]"),
            L(WORRIER, "What if it isn't coming at all?"),
            L(WORRIER | PHONE, "I keep refreshing the app and it keeps saying the same thing."),
            L(EASY, "Traffic, probably. [Nothing to do about it.|It happens.]"),
            L(KIND, "I hope the driver's all right. [It isn't like them to be this late.|Must be a rough day out there.]"),
            L(FUNNY, "[I'm aging at this stop.|Maybe they're building the bus first.]"),
            L(FLYING | DEADLINE, "My flight's at {time}. [If this gets any later, I'm sprinting.|I should have left an hour earlier.]"),
            L(APPT | OUTBOUND, "I'm supposed to be at {going} by {time}. [This isn't going to work.|It's going to be close.]"),
            L(TRANSFER, "There goes my {other}, if this keeps up."),
            L(TEEN | SCHOOL | OUTBOUND, "I'm so going to get marked tardy."),
            L(TEEN | HOMEWARD, "Mom's going to think I missed the bus."),
            L(MEDICAL | DEADLINE, "They'll make me reschedule if I'm late. That took six weeks to get."),
            L(INTERVIEW, "Today. Of all days, today."),
            L(FLYING, "I built in an extra hour. [Good thing.|I'm starting to use it.]"),
            L(NIGHT, "If I miss clock-in again they'll write me up."),
            L(ROUTINE, "It comes at the same time every day. It isn't the same time today."),
            L(BLIND, "Did it go by without stopping? No. I would have heard it."),
            L(PARENT, "There's maybe ten minutes left before this kid melts down."),
            L(HOMEWARD, "I just want to be home."),
            L(CHILD, "[We've been here a hundred years.|My feet are bored.]"),
        ],
        Cause::BusOnTime => &[
            L(ANY, "[Right on time.|Look at that, on time.|There we go. On the dot.]"),
            L(REGULAR, "On time. [I could kiss it.|That's how it should be.]"),
            L(FLYING | DEADLINE, "On time. {time} flight, no problem."),
            L(APPT | OUTBOUND, "On time. I'll make {time} easy."),
            L(FUNNY, "On time. Somebody write this down."),
            L(ROUTINE, "Same time as always. Good."),
        ],
        Cause::BusLeftEarly { .. } => &[
            L(ANY, "It left {min} early. [I was on time.|I did everything right.|How is that fair?]"),
            L(REGULAR | SHORT, "You can't leave {min} early. People plan around that sign."),
            L(EASY, "Early, huh. Well, next one."),
            L(DEADLINE | OUTBOUND, "It went early, and now I'm the one who's late."),
        ],
        Cause::BusInSight => &[
            L(SIGHTED, "[There it is.|Finally, there it is.|I see it.|Here we go.]"),
            L(SIGHTED | NEW, "Is that the {route}? [Yes. Okay.|It says {route}. Okay.]"),
            L(SIGHTED | FUNNY, "[A thing of beauty.|Behold. A {ride}.]"),
            L(BLIND, "That's it. That's the sound."),
            L(CHILD, "[It's coming! It's coming!|That's ours! That's ours!]"),
            L(BAGS, "Here it comes. Got everything? Got everything."),
        ],
        Cause::PassedUp { full: false } => &[
            L(ANY, "[Hey! They just drove right by me.|It didn't even slow down.|I was standing right here.]"),
            L(SHORT, "Unbelievable. [I had my arm out.|They looked right at me.]"),
            L(WHEELS, "[It saw the chair and kept going.|Passed up again. It's always the chair.]"),
            L(BLIND, "That was a bus. That was my bus, and it didn't stop."),
            L(WORRIER, "Did I do something wrong? Was I supposed to wave?"),
            L(DEADLINE | OUTBOUND, "That was my ride to {going}. What do I tell them now?"),
            L(ELDER, "Thirty years I've ridden, and I still get left at the curb."),
        ],
        Cause::PassedUp { full: true } => &[
            L(SIGHTED, "Packed. [No way I was getting on that.|People up against the doors.]"),
            L(EASY, "Full. Fair enough. Next one."),
            L(SHORT, "Full, so they just leave us here? Run more buses."),
        ],
        Cause::JustMissed => &[
            L(ANY, "[No, no, no.|Wait! Oh, come on.|So close.]"),
            L(SHORT, "They saw me running. They had to have seen me."),
            L(FUNNY, "Great form, no medal."),
            L(EASY, "My own fault. I'll catch the next one."),
            L(ELDER, "I can't run like I used to."),
        ],
        Cause::OperatorWaited => &[
            L(ANY, "[They waited for me. Bless them.|They waited. I can't believe they waited.]"),
            L(DEADLINE | OUTBOUND, "They held the {ride}. That just saved my whole day."),
            L(SHORT, "Okay. That was decent of them."),
        ],
        Cause::DarkStop => &[
            L(GROWN, "[I don't love this corner at night.|They could put a light here.|Keys in hand. Just in case.]"),
            L(WORRIER, "Somebody's walking this way. [They're just walking. It's fine.|Stand up straight.]"),
        ],
        Cause::Cold => &[
            L(ANY, "[I can't feel my fingers.|It's too cold for this.|Should've worn the other coat.]"),
            L(REGULAR, "I'd give five dollars for a shelter with a heater."),
            L(FUNNY, "[My eyelashes are frozen. That's new.|Colorado. Sunny and freezing. Pick one.]"),
            L(ELDER, "The cold gets right into my hands these days."),
            L(UNHOUSED, "Two more hours till the library opens. Get warm on the {ride} till then."),
            L(WHEELS, "These rims are like ice."),
            L(PARENT, "Tuck the blanket in. Is the baby warm enough?"),
            L(CHILD, "[My nose is cold.|I can see my breath! I'm a dragon.]"),
        ],
        Cause::Heat => &[
            L(ANY, "[There's no shade anywhere at this stop.|It must be ninety-five out here.|I'm melting.]"),
            L(ELDER, "I shouldn't be out in this heat too long. Doctor said."),
            L(FUNNY, "I'm going to need a spatula to get off this bench."),
            L(PREGNANT, "I need to sit down somewhere cool."),
        ],
        Cause::Rain => &[
            L(ANY, "[My socks are soaked.|Of course it's raining.|Rain down the back of my neck. Lovely.]"),
            L(EASY, "We need the rain."),
            L(GROCERY | BAGS, "These paper bags aren't going to make it."),
        ],
        Cause::Snow => &[
            L(ANY, "[They haven't shoveled this stop.|It's really coming down now.]"),
            L(WHEELS, "Nobody plowed the curb cut. [How am I supposed to get to the ramp?|I'll have to use the driveway.]"),
            L(EASY, "It's pretty, at least."),
            L(CHILD, "I caught one on my tongue!"),
        ],
        Cause::CabinCold => &[
            L(ANY, "[It's as cold in here as it is outside.|Is the heat even on?]"),
        ],
        Cause::CabinHot => &[
            L(ANY, "[It's so stuffy in here.|Could somebody crack a window?|They've got the heat on full blast.]"),
        ],
        Cause::WarmInside => &[
            L(ANY, "[Oh, that heat feels good.|Warm. Finally warm.|I can feel my toes again.]"),
            L(UNHOUSED, "Warm seat, and nobody asking me anything. [I'll take it.|Good.]"),
        ],
        Cause::CoolInside => &[
            L(ANY, "[Air conditioning. Thank you.|Oh, it's nice in here.]"),
        ],
        Cause::HardBrake => &[
            L(ANY, "[Whoa! What was that?|Hey! Easy!|Jeez. Was that necessary?|Easy on the brakes.]"),
            L(STANDING, "Hold on tight with this one."),
            L(SEATED, "I almost ate the seat in front of me."),
            L(SEATED | BAGS, "There go my bags, all over the floor."),
            L(SEATED | GROCERY | BAGS, "Please don't let that be the eggs."),
            L(ELDER, "One of these days I'm going to break a hip on here."),
            L(PREGNANT, "Hand on the belly. We're okay. We're okay."),
            L(KIND, "[Somebody must have cut them off, I hope.|Is everybody okay?]"),
            L(WHEELS, "The chair slid. I felt it slide."),
            L(BLIND, "No warning at all, for me. My stomach's still back there."),
            L(PARENT, "I've got you, I've got you."),
            L(CHILD, "[Do it again!|I bumped my nose.]"),
            L(FUNNY, "And that's why we don't stand and drink coffee."),
        ],
        Cause::HardAcceleration => &[
            L(ANY, "[Whoa. We're not in a race.|Let me sit down first!|Easy, easy.]"),
            L(STANDING, "I wasn't holding on yet!"),
            L(ELDER, "They always take off before I'm seated."),
        ],
        Cause::SharpTurn => &[
            L(ANY, "[Whoa, that corner.|That was a sharp one.|Lean, lean, lean.]"),
            L(STANDING, "I'm basically hugging this pole."),
            L(WHEELS, "Turns are the worst part in a chair."),
            L(CHILD, "Wheeee!"),
            L(BAGS | SEATED, "My bags just crossed the aisle without me."),
        ],
        Cause::RoughRide => &[
            L(ANY, "[Who taught this person to drive?|Stop, go, stop, go. I'm getting queasy.|I just want to get there in one piece.]"),
            L(REGULAR, "This isn't the usual driver."),
            L(SHORT, "I ought to report this."),
            L(WORRIER, "[I don't feel safe on here.|Should I just get off and walk?]"),
            L(EASY, "Must be trying to make up time."),
            L(STANDING, "Both hands on the pole till my stop."),
            L(ELDER, "I'm not getting up until this thing stops completely."),
        ],
        Cause::SmoothRide => &[
            L(ANY, "[Smooth driver today.|This one knows how to drive.|I could fall asleep like this.]"),
            L(REGULAR, "Oh good, it's the smooth one today."),
            L(ELDER, "Now this is a driver who thinks about people."),
            L(STANDING, "I'm not even holding on."),
            L(PARENT, "Still asleep. Bless this driver."),
            L(COLLEGE | SEATED, "I can actually read on this one."),
        ],
        Cause::MovedBeforeSettled => &[
            L(ANY, "[Can I sit down first?|I'm not even past the yellow line!|Give me two seconds.]"),
            L(ELDER, "Wait till I'm sitting. Please, just wait till I'm sitting."),
            L(WHEELS, "I'm not in position yet!"),
            L(BLIND, "I haven't found the seat yet."),
        ],
        Cause::Stumbled => &[
            L(ANY, "[Whoa. Caught it.|Almost went down there.|I'm fine. Everybody saw that. I'm fine.]"),
            L(ELDER, "Too close. That was too close."),
            L(FUNNY, "And the judges give it a six."),
        ],
        Cause::FellDown => &[
            L(ANY, "[Ow. Ow. Okay. Can I stand?|I'm on the floor. Why am I on the floor?|My wrist.]"),
            L(ELDER, "Don't move yet. Check the hip first."),
            L(WORRIER, "Everybody's staring. Just get up."),
        ],
        Cause::SawFall => &[
            L(ANY, "[Oh no, are they okay?|That looked bad.|Somebody help them up.]"),
            L(SHORT, "Now somebody's hurt. I knew it."),
        ],
        Cause::DoorsClosedOnMe => &[
            L(ANY, "[Hey, the door! I'm in the door!|Watch the door!]"),
        ],
        Cause::LongStop => &[
            L(ANY, "[Why are we just sitting here?|Is something wrong?|Okay, let's go.]"),
            L(REGULAR, "Must be ahead of schedule. We always sit here."),
            L(EASY, "[Little break. Fine.|Somebody needs an extra minute. That's all right.]"),
            L(DEADLINE | OUTBOUND, "Every minute we sit here is a minute I don't have."),
        ],
        Cause::RunningLate { .. } => &[
            L(ANY, "We're running {min} behind."),
            L(FLYING | DEADLINE, "{min} behind. The flight's at {time}, and there's security. [Think.|Okay. Okay.]"),
            L(APPT | OUTBOUND, "{min} behind. I need to be at {going} by {time}. [Think.|Come on.|Okay. Okay.]"),
            L(DEADLINE | WORRIER, "Do I call ahead now, or wait and see?"),
            L(HOMEWARD, "Late again. Dinner's going to be cold."),
            L(HOMEWARD | TIRED, "I don't even mind being late. I mind being awake."),
            L(TRANSFER, "The {other} isn't going to wait for me."),
            L(EASY, "We'll get there."),
            L(SHORT, "[Every light. We're hitting every light.|Why is everyone paying in quarters today?]"),
            L(SHELTER, "Late's fine. Stay on the road all night if you want."),
            L(KIND, "The driver looks more stressed than I am."),
            L(TEEN | SCHOOL | OUTBOUND, "First period's basically over."),
        ],
        Cause::MayMissConnection => &[
            L(TRANSFER, "[I'm not going to make the {other}.|The {other} leaves right as we pull in.]"),
            L(TRANSFER | WORRIER, "If I miss the {other}, the next one is {wait} out."),
            L(TRANSFER | EASY, "Might make the {other}. Might not. We'll see."),
            L(TRANSFER, "Stand by the door, and be ready to run for the {other}."),
        ],
        Cause::MissedConnection => &[
            L(TRANSFER, "There goes the {other}. {wait} till the next one."),
            L(TRANSFER | SHORT, "I watched the {other} pull out. I watched it."),
            L(TRANSFER | DEADLINE, "Missed the {other}. Now I have to make that phone call."),
            L(TRANSFER | EASY, "Missed it. I guess I'm getting a coffee."),
            L(TRANSFER | DARK, "{wait} out here in the dark. Great."),
        ],
        Cause::MadeConnection => &[
            L(TRANSFER, "[The {other}'s still here! Go, go.|I made the {other}. I actually made it.]"),
        ],
        Cause::ArrivingOnTime => &[
            L(ANY, "[Made it.|Right on time.|Here already? Nice.]"),
            L(FLYING | DEADLINE, "[{time} flight. I've got time for a terrible breakfast burrito.|Look at that. I can even walk to the gate.]"),
            L(APPT | OUTBOUND, "[Plenty of time before {time}.|I'll even have time for coffee before {time}.]"),
            L(INTERVIEW, "On time. Deep breath. You've got this."),
            L(HOMEWARD, "[Home stretch.|Shoes off in five minutes.]"),
            L(REGULAR, "That's the way it's supposed to go."),
        ],
        Cause::ArrivingLate { .. } => &[
            L(ANY, "{min} late. [But here.|Okay, walk fast.]"),
            L(FLYING | DEADLINE, "{min} late, and a {time} flight. Run."),
            L(APPT | OUTBOUND, "{min} late, and they said {time}. [Run.|Rehearse the apology.]"),
            L(HOMEWARD, "Finally. {min} late, but home."),
            L(MEDICAL, "I hope they'll still see me."),
            L(SHORT, "{min} of my life I'm not getting back."),
        ],
        Cause::StopSkipped => &[
            L(ANY, "[Hey, that was my stop!|I rang the bell! I rang it!|We just went right past it.]"),
            L(BLIND, "That was too long. We should have stopped by now. Did they skip me?"),
            L(ELDER, "That's a long walk back for these legs."),
            L(WHEELS, "I can't just walk back two blocks. There's no curb cut on that side."),
            L(APPT | OUTBOUND, "Past my stop, and I'm due at {time}."),
            L(ROUTINE, "This isn't my stop. My stop has the blue sign. This isn't it."),
        ],
        Cause::MissedStopAsleep => &[
            L(ANY, "[Wait. Where are we?|Oh no. I fell asleep.|Did I miss it? I missed it.]"),
            L(NIGHT, "Fell asleep again. Every time after a double."),
            L(FUNNY, "Well rested, wrong neighborhood."),
        ],
        Cause::MissedStopDistracted => &[
            L(PHONE, "[That was my stop. I was looking at my phone.|One video. I watched one video.]"),
            L(ANY, "Wasn't that {stop}? That was {stop}. [Shoot.|Oh, for crying out loud.]"),
            L(NEW, "I didn't know that was it. Nobody said."),
        ],
        Cause::MyStopSoon => &[
            L(ANY, "[Next one's me.|Almost there.|Okay, this is me.]"),
            L(BAGS, "Next stop. Get the bags together."),
            L(NEW, "{stop}. It's the next one. I think it's the next one."),
            L(CHILD, "[Can I pull it? Can I pull the cord?|I want to press it!]"),
            L(AID, "Next one. Stay put till we've stopped."),
        ],
        Cause::LostOnRoute => &[
            L(NEW, "[Nothing out there looks familiar.|Did we pass it already?|I have no idea where we are.]"),
            L(NEW | PHONE, "The blue dot says we're close. The blue dot has lied before."),
            L(BLIND, "I've lost count of the turns. I should ask."),
            L(ROUTINE, "I don't know this street. I'm supposed to look for {stop}."),
        ],
        Cause::StopsAnnounced => &[
            L(NEW, "Good, they're calling the stops. {next}. [Not me yet.|Keep listening.]"),
            L(BLIND, "{next}. Good. [I know exactly where I am.|That's what I need.]"),
            L(ANY, "{next}. [Not mine.|Okay.]"),
        ],
        Cause::StopsNotAnnounced => &[
            L(BLIND, "Nobody's calling the stops. How am I supposed to know?"),
            L(NEW, "They could at least say the stops."),
            L(SIGHTED | NEW, "I can't read the street signs from in here."),
        ],
        Cause::DoorNotOpened => &[
            L(ANY, "[The back door's still shut.|Is it going to open?|Did they forget the back?]"),
        ],
        Cause::Greeted => &[
            L(ANY, "[Friendly driver.|That was nice.]"),
            L(MORNING, "Well, good morning to you too."),
            L(LATER, "[A driver with a smile, this late in the day.|Somebody's in a good mood.]"),
            L(REGULAR, "They always say hello. [I look forward to it.|Little things.]"),
            L(SHELTER, "Said hello like I was anybody else. [Huh.|That's rare.]"),
            L(TIRED, "First kind word I've had all day."),
        ],
        Cause::OperatorCurt => &[
            L(ANY, "[Okay, no need to snap.|What's their problem?|A simple hello wouldn't kill you.]"),
            L(KIND, "Rough shift, maybe. Still."),
            L(WORRIER, "Did I do something? I just asked."),
            L(SHORT, "Don't talk to me like that."),
            L(NEW, "I won't ask again, then."),
        ],
        Cause::OperatorKind => &[
            L(ANY, "[They didn't have to do that.|That's a good driver.|Nice of them.]"),
            L(WHEELS, "Asked me what I needed instead of just grabbing the chair. That's how you do it."),
            L(ELDER, "Somebody raised that one right."),
        ],
        Cause::QuestionAnswered => &[
            L(ANY, "[Okay, good. Right bus.|Good, that's what I needed to know.]"),
            L(NEW, "{stop}. They'll tell me. [Breathe.|Okay, good.]"),
            L(BLIND, "They said they'd call it. [I'll believe it when I hear it.|Good.]"),
        ],
        Cause::QuestionIgnored => &[
            L(ANY, "[Hello? I asked you something.|Guess I'll figure it out myself.]"),
            L(WORRIER, "They didn't hear me. Or they did."),
            L(NEW, "So is this the right one or not?"),
        ],
        Cause::OperatorApologized => &[
            L(ANY, "[Well, at least they said sorry.|Okay. They know. That helps.]"),
            L(SHORT, "Sorry doesn't get me there. But fine."),
        ],
        Cause::AskedToMove { curtly: false } => &[
            L(ANY, "[Sure, no problem.|Oh. Of course.|Right, that's the wheelchair spot.]"),
        ],
        Cause::AskedToMove { curtly: true } => &[
            L(ANY, "[You could just ask nicely.|I was going to move. Relax.]"),
        ],
        Cause::HelpCalled => &[
            L(ANY, "[Help's coming. Good.|They called it in. Okay.]"),
        ],
        Cause::CalmedByOperator => &[
            L(ANY, "[Okay. Okay. Breathe.|They're not mad at me. Okay.|That voice helps.]"),
        ],
        Cause::FareProblem => &[
            L(ANY, "[Please just read it. Please.|It worked yesterday.|Everybody's waiting on me.]"),
            L(WORRIER, "The whole line's watching me dig for change."),
            L(SHORT, "This stupid machine."),
        ],
        Cause::FareWaived => &[
            L(ANY, "[They let me ride. Thank God.|They just waved me on. I'll pay double next time.]"),
            L(UNHOUSED, "Didn't make a thing of it. Didn't make me say it out loud."),
        ],
        Cause::FareInsisted => &[
            L(ANY, "[It's a couple of dollars. Come on.|I know the rule. I just don't have it.]"),
        ],
        Cause::GotTicket => &[
            L(ANY, "[Got my transfer. Don't lose it this time.|Transfer goes in the front pocket. Front pocket.]"),
            L(TRANSFER, "Transfer in hand. Now the {other}."),
            L(WORRIER, "What time does it say? Okay. Okay, that's plenty."),
        ],
        Cause::NoTicket => &[
            L(ANY, "[I should've asked for a transfer.|Paid, and nothing to show for it.|Were they going to give me a transfer, or...]"),
            L(TRANSFER, "I need that transfer for the {other}."),
            L(WORRIER, "Do I go back up and ask? They look busy."),
            L(SHORT, "How hard is it to print a transfer?"),
        ],
        Cause::WrongTicket => &[
            L(ANY, "[That's not what I paid for.|Wrong one. It happens.]"),
            L(SHORT, "Read the buttons. Come on."),
            L(KIND, "All those buttons. I'd mix them up too."),
        ],
        Cause::PaysAgain => &[
            L(TRANSFER, "[No transfer. So I pay again on the {other}. Great.|The {other} driver had better believe me about the transfer.]"),
            L(TRANSFER | SHORT, "Two fares for one trip. Never again."),
        ],
        Cause::RampDeployed => &[
            L(WHEELS, "[Ramp's down. Line it up.|There's the ramp. No fuss. Good.]"),
            L(AID, "The ramp makes all the difference."),
            L(KIND, "Take your time, friend. [Nobody's in that much of a hurry.|We'll wait.]"),
        ],
        Cause::RampRefused => &[
            L(WHEELS, "[They left me. They saw me and they left me.|That's my ride too. I pay the same as anybody.]"),
            L(WHEELS | SHORT, "I got the bus number. I'm calling."),
            L(WHEELS | DEADLINE, "I gave myself an extra half hour for exactly this. It still wasn't enough."),
        ],
        Cause::WaitingForRamp => &[
            L(WHEELS, "[They do see me, right?|I need the ramp. Hello?|Everyone else is getting on.]"),
        ],
        Cause::SecuredWell => &[
            L(WHEELS, "[Four straps, nice and tight. Good.|That's solid.|Not going anywhere now.]"),
        ],
        Cause::NotSecured => &[
            L(WHEELS, "[We're moving, and I'm not strapped in.|Brakes on. Grab the rail. Pray.]"),
        ],
        Cause::SecurementAreaTaken => &[
            L(WHEELS, "[There's people in the spot. There's always people in the spot.|Is anyone going to move, or do I have to ask?]"),
        ],
        Cause::HoldingUpTheBus => &[
            L(WHEELS, "[I can feel everyone looking at their watches.|Sorry, everybody. Actually, no. Not sorry.|It takes as long as it takes.]"),
            L(ELDER, "I'm going as fast as I can, dear."),
        ],
        Cause::BikeRackFull => &[
            L(BIKE, "[Rack's full. Both spots.|Two bikes already. I guess I'm riding there.]"),
        ],
        Cause::StrollerTrouble => &[
            L(PARENT, "[Fold, you stupid thing. Fold.|Baby in one arm, stroller in the other, fare in my teeth.]"),
        ],
        Cause::StrollerRefused => &[
            L(ANY, "[I told them why. I shouldn't have to tell the whole bus.|If I could fold this, I would have folded this.]"),
        ],
        Cause::OwnDogUnruly => &[
            L(ANY, "[Not here. Please, not here.|Everybody's looking at us.]"),
        ],
        Cause::UnrulyDog { .. } => &[
            L(ANY, "[That dog is too close.|Is that leash going to hold?|Nobody move. Just sit still.]"),
        ],
        Cause::PetTurnedAway => &[
            L(ANY, "[A carrier. For a dog this size?|It's four stops. We could have walked by now.]"),
        ],
        Cause::FoundSeat => &[
            L(ANY, "[Oh, a seat.|Sit. Finally.|Window seat. Perfect.]"),
            L(TIRED, "[I may never stand up again.|Off my feet. Oh, that's good.]"),
            L(ELDER, "There we are. [Now I'm fine.|Down we go.]"),
            L(PREGNANT, "Sitting down has never felt this good."),
            L(FUNNY, "Best seat in the house."),
        ],
        Cause::NoSeat => &[
            L(ANY, "[Standing it is.|No seats. Figures.|Not one seat open.]"),
            L(TIRED | WORK | HOMEWARD, "Ten hours on my feet, and now this."),
            L(ELDER, "[Nobody's looking up. They never look up.|I'd rather not ask.]"),
            L(PREGNANT, "I don't want to have to ask. [Is it not obvious?|My back is killing me.]"),
            L(EASY, "I sit all day. Standing's fine."),
        ],
        Cause::SeatOffered => &[
            L(ANY, "[That was kind of them.|People can still surprise you.]"),
            L(ELDER, "Well, thank you, dear. [Somebody's mother did a good job.|I must look worse than I feel.]"),
            L(PREGNANT, "Oh, thank goodness. Somebody noticed."),
        ],
        Cause::GaveSeat => &[
            L(ANY, "[They need it more than I do.|I can stand for ten minutes.]"),
        ],
        Cause::Crowded => &[
            L(ANY, "[We're packed in like sardines.|Whose elbow is that?|I can't even get to my phone.]"),
            L(WORRIER, "How am I going to get to the door from here?"),
            L(TEEN, "There's so many people touching me right now."),
            L(PARENT, "There is nowhere for this stroller to go."),
            L(BLIND, "Too many voices. I can't tell where the door is."),
            L(SHORT, "Move back! There's a mile of room back there!"),
            L(FUNNY, "I know this man's shampoo now."),
        ],
        Cause::LoudRider { .. } => &[
            L(HEARS, "[Headphones. They're not expensive.|Nobody wants to hear that.|We get it. You have a speaker.]"),
            L(HEARS | FUNNY, "At least it's a good song. No. No, it isn't."),
            L(HEARS | TIRED, "I just want ten minutes of quiet."),
        ],
        Cause::RiderInDistress { .. } => &[
            L(ANY, "[They're having a hard time.|I hope they've got somebody.|They seem scared.]"),
            L(KIND, "Should I say something? Maybe just ask if they're okay."),
            L(WORRIER, "I don't know what to do. [Just give them some room.|Does the driver see this?]"),
            L(CHILD, "Why is that person sad?"),
        ],
        Cause::Argument => &[
            L(ANY, "[Here we go.|Can everybody just calm down?|Not today, please.]"),
            L(WORRIER, "Don't make eye contact. [Where's the other door?|Please just get off.]"),
            L(KIND, "They're both having a bad day."),
            L(CHILD, "I don't like the yelling."),
        ],
        Cause::MedicalEmergency { .. } => &[
            L(ANY, "[Somebody's hurt. Stop the bus.|Is there a nurse on here?|They're not breathing right.]"),
            L(KIND, "Stay with them. Just hold their hand."),
        ],
        Cause::ChildRestless => &[
            L(PARENT, "[Snacks. I have snacks somewhere.|Almost there, sweetheart. Almost.|Where did the other mitten go?|If we get through this without crying, I get a cookie.]"),
            L(GROWN, "[Inside voice. Inside voice.|Please sit on your bottom.|Everybody was this age once. Everybody.]"),
        ],
        Cause::PleasantChat => &[
            L(SOCIAL, "[You meet all kinds on the {route}.|Nice person. I never got their name.]"),
            L(REGULAR | SOCIAL, "Same faces every day. It's kind of nice."),
        ],
        Cause::BagBelow => &[
            L(ANY, "{bag}, {bay} bay. {bag}, {bay} bay. [Got it.|Don't forget.]"),
            L(SKIER, "[I hope nobody's bag is sitting on {bag}.|{bag} had better not be all the way in the back.]"),
            L(FLYING, "[Did I leave the charger in {bag}?|Is there a tag on {bag}? I think there's a tag.|Next time, I pack half of this.]"),
            L(LANDED, "[{bag} still has the airline tag on it. So do I, basically.|Half of what's in {bag} is laundry.]"),
            L(WORRIER, "Every stop, I watch to see if somebody walks off with {bag}."),
        ],
        Cause::BagsLifted => &[
            L(ANY, "[They just picked it up like it was nothing.|I could've lifted that. I'm glad I didn't have to.|That bag's not light, either.]"),
            L(ELDER, "I couldn't have bent down there myself. Not anymore."),
            L(KIND, "All those bags, every trip. [Their poor back.|I should have a couple of dollars somewhere.]"),
        ],
        Cause::BayShut => &[
            L(ANY, "[I guess it's riding with me.|Nobody's opening that, are they?|Fine. It can have the aisle.]"),
            L(SKIER, "Skis in the aisle. Everybody's going to love me."),
        ],
        Cause::WaitingForBag => &[
            L(ANY, "[Not that one. Not that one. Behind it.|Mine's all the way in the back, of course.|{bag}. Right there, in the {bay} bay.]"),
            L(FLYING, "[Come on, come on, bags close at forty-five minutes.|I can see it. It's right there. Just grab it.]"),
            L(EASY, "Everybody wants their bag first. [It's fine.|I'll wait.]"),
        ],
        Cause::GotBagBack => &[
            L(ANY, "[Got it. Okay. Now, which way?|There you are.]"),
            L(FLYING, "Got the bag. Go, go, go."),
        ],
        Cause::BagDrivenOff => &[
            L(ANY, "[My bag. My bag's on there!|Stop! My bag's still under there!]"),
        ],
        Cause::SkiDay => &[
            L(SKIER | MORNING, "[First chair. We're going to make first chair.|Please be a bluebird day.|Snow report said six. I'm calling it eight.]"),
            L(SKIER | MORNING, "[I waxed them last night. Actually waxed them.|Who needs sleep.]"),
            L(SKIER | MORNING | TIRED, "I got up at five for this. On my day off."),
            L(SKIER | HOMEWARD, "[My legs are gone. They're just gone.|One more run, I said. That was the one.|Wet socks. Wet gloves. Worth it.]"),
            L(SKIER | HOMEWARD | SEATED, "[If I close my eyes I'm still going downhill.|I could eat an entire pizza.]"),
            L(SKIER | FUNNY, "No parking fee, no ski rack, no driving. I'm a genius."),
        ],
        Cause::SkiBoots => &[
            L(SKIER, "[Clunk. Clunk. Heel first. Hold the rail.|These steps were not built for ski boots.]"),
            L(SKIER | OUTBOUND, "Why did I put the boots on already?"),
            L(SKIER | HOMEWARD, "I should have changed out of these at the lodge."),
            L(SKIER | FUNNY, "I walk like a robot, and I've never been happier."),
        ],
        Cause::IcyRoad => &[
            L(ANY, "[That's ice. That's all ice.|Don't look down at the creek.|Slow. Slow is good. Slow is great.]"),
            L(SEATED, "I'm leaning, like that's going to help."),
            L(WORRIER, "[The guardrail is right there. Is that a guardrail?|I'm not talking to anybody until we're down.]"),
            L(REGULAR, "[This is the bad curve. After this one it opens up.|Every winter I say I'll move closer to town.]"),
            L(KIND, "Nobody bother the driver right now."),
            L(NEW, "People do this every day?"),
            L(CHILD, "The bus is walking on tiptoes."),
        ],
        Cause::CarefulDriver => &[
            L(ANY, "[Out of the canyon. I can breathe now.|Not one slip, the whole way.|That driver just earned a week off.]"),
            L(REGULAR, "I've seen people try that road faster, and I've seen them in the creek."),
            L(WORRIER, "Okay. You can let go of the seat now."),
            L(FUNNY, "I aged a little, but we made it."),
        ],
        Cause::Storm { .. } => &[
            L(ANY, "[It's a mess out there. I'm just glad it's running.|Better late than in a ditch.|Take all the time you need up there.]"),
            L(DEADLINE | OUTBOUND, "Everybody's going to be late today. [They'll understand.|It's not just me.]"),
            L(REGULAR, "{min} late, in this? That's not bad."),
        ],
        Cause::QuietCabin => &[
            L(ANY, "[Nobody says a word at this hour.|So quiet in here.]"),
            L(TIRED, "Quiet. Good. Nobody talk to me."),
            L(REGULAR, "Same quiet faces."),
        ],
        Cause::LivelyCabin => &[
            L(HEARS, "[Everybody's talking at once.|It's loud in here tonight, but it's a good loud.]"),
            L(HEARS | TIRED, "I don't have the energy for this much energy."),
            L(HEARS | SOCIAL, "I like it when it's like this."),
        ],
        Cause::Overheard => &[
            L(HEARS, "[The two behind me won't stop talking about {topic}.|Somebody's going on about {topic}.|All anybody talks about is {topic}.]"),
        ],
        Cause::Fumes => &[
            L(ANY, "[What is that smell?|Somebody's smoking something back there.|I need a window.]"),
            L(PARENT, "I need to get the baby away from that."),
            L(KIND, "I hope they're okay. I also can't breathe."),
        ],
        Cause::Trip => &[
            L(AIRWORK | OUTBOUND, "[Badge, vest, radio. Badge, vest, radio.|If the bag belts are down again, I'm turning around.|I've been to the airport three hundred times and flown twice.]"),
            L(AIRWORK | HOMEWARD, "[Ten hours of rolling other people's suitcases.|Everyone's flying somewhere. I'm flying to my bed.]"),
            L(SKIER | MORNING, "[Goggles. Did I pack the goggles?|I hope the line's not crazy.]"),
            L(WORK | OUTBOUND | GROWN, "[Another day.|Did I leave the stove on? No. I didn't even use the stove.|I need to ask about those hours.]"),
            L(WORK | OUTBOUND | OFFICE, "[Three meetings before lunch. Why.|Forty-one unread, and I haven't sat down yet.]"),
            L(WORK | HOMEWARD | OFFICE, "I'm not answering one more email today."),
            L(WORK | OUTBOUND | DEADLINE, "On the clock at {time}. [Coffee first.|Same as yesterday.]"),
            L(WORK | HOMEWARD, "[Done. Done, done, done.|What do we have for dinner? Pasta. We have pasta.]"),
            L(NIGHT | OUTBOUND, "[The building's nice when it's empty.|Lunch at three in the morning. You never get used to it.]"),
            L(NIGHT | HOMEWARD, "[Everybody's starting, and I'm finishing.|Blackout curtains. Bed. Nothing else.]"),
            L(SCHOOL | OUTBOUND, "[I did not finish that reading.|There's a quiz. I forgot there's a quiz.|Is it a pizza day?]"),
            L(SCHOOL | HOMEWARD, "[Finally out.|I have so much homework.|I'm so hungry I could eat this backpack.]"),
            L(COLLEGE, "[Eight pages by Thursday. I have a title.|One more semester.|If I nap at two, I can study till ten.]"),
            L(MEDICAL | OUTBOUND, "[Bring up the dizziness this time. Don't forget.|I have my list of questions. I have my card.|It's just a checkup.]"),
            L(MEDICAL | HOMEWARD, "[Well, that's done.|Two weeks, then we'll see what they say.]"),
            L(GROCERY | OUTBOUND, "[Milk, rice, onions, and something else.|Get in, get out, stick to the list.]"),
            L(GROCERY | HOMEWARD | BAGS, "[Nine dollars for eggs.|I bought more than I can carry. Again.]"),
            L(FLYING, "[ID, phone, charger. ID, phone, charger.|I always pack too many shoes.|Window seat, please be a window seat.]"),
            L(LANDED | NEW, "[So those are the mountains.|Denver. Okay. Where's downtown?]"),
            L(LANDED | HOMEWARD, "[My own bed tonight.|Three flights. Never again.]"),
            L(GAME | OUTBOUND, "[We've got a chance tonight.|This is our year. I say it every year.|Hot dog first, then find the seats.]"),
            L(GAME | HOMEWARD, "[What a game.|I've lost my voice.|We should have pulled the pitcher in the sixth.]"),
            L(TOURIST, "[Is that the capitol? With the gold roof?|Mile high. That explains the stairs.|We should do the art museum tomorrow.]"),
            L(INTERVIEW | OUTBOUND, "[Tell them about the inventory project. Slow down. Smile.|Is this shirt wrinkled? It's wrinkled.]"),
            L(INTERVIEW | HOMEWARD, "[I think it went okay. Did it go okay?|They said they'd call by Friday.]"),
            L(WORSHIP, "[I hope they do the good hymns.|I'll save a seat for my sister.]"),
            L(VISIT | OUTBOUND, "[I should've called first. No, it's fine.|She'll have cooked too much. Good.]"),
            L(VISIT | HOMEWARD, "[It was good to see them.|I should go more often.]"),
            L(SHELTER, "[End of the line, then back again.|Rest your eyes. Keep a hand on the bag.|One day at a time.]"),
            L(CHILD, "[Dogs. There's a dog out there.|I'm being so good right now.|How do they make the doors go?]"),
            L(HOMEWARD, "Home soon."),
            L(HOMEWARD | GROWN, "I'm going to sit on the porch and do nothing."),
            L(GROWN | OUTBOUND, "[One thing at a time today.|Don't forget the return envelope.|I had a list. The list is on the counter.|I should have worn the other jacket.]"),
            L(GROWN | HOMEWARD, "[Shower, then food. No. Food, then shower.|If the dishes did themselves, that'd be great.|I hope somebody fed the cat.]"),
            L(WORK | OUTBOUND, "[Please let the break room have coffee.|New person starts today. I should be nice.|Payday's Friday. Hang on till Friday.]"),
            L(WORK | HOMEWARD | GROWN, "[My feet are finished.|Tomorrow's problem. That's tomorrow's problem.]"),
        ],
        Cause::Fatigue => &[
            L(GROWN, "[Don't fall asleep. Don't fall asleep.|My eyes are closing on their own.|I could sleep standing up.]"),
            L(NIGHT, "Thirty hours in three days. My feet know every one."),
            L(TEEN, "I should not have stayed up till two."),
        ],
        Cause::Hunger => &[
            L(ANY, "[I should have eaten something.|Somebody on here has french fries.|My stomach's talking.]"),
            L(CHILD, "Is it snack time?"),
        ],
        Cause::Pain => &[
            L(ANY, "[My back is not happy today.|Shift the weight. There. No. There.]"),
            L(ELDER, "Everything creaks. Rain's coming, my knee says."),
        ],
        Cause::NewToRoute => &[
            L(NEW, "[Is it this one or the next one? Watch the signs.|So I pull the cord? Do I just pull it?|Everybody else seems to know what they're doing.]"),
            L(NEW | PHONE, "Okay, {stop}. [Seven stops, the map says.|Don't zone out.]"),
        ],
        Cause::Regular => &[
            L(REGULAR | BUS, "[I could draw this route with my eyes closed.|There's the lady with the red scarf. Right on schedule.|The {route} gets me where I'm going, mostly.]"),
            L(REGULAR | TRAIN, "[Same car, same seat.|I know which door opens by the stairs.]"),
            L(REGULAR | ELDER, "I remember when this ride was thirty-five cents."),
        ],
        Cause::Weather => &[
            L(SIGHTED | MORNING, "[Clear day. You can see all the way to the peaks.|Pretty light this morning.]"),
            L(SIGHTED | LATER, "[Look at that sky.|Clouds stacking up over the mountains. Afternoon storm.]"),
        ],
        Cause::Scenery => &[
            L(SIGHTED | MOUNTAIN, "[Look at the ice on those rocks.|The creek's frozen over at the edges.|You forget it's this pretty. Then you come around the bend.]"),
            L(SIGHTED | MOUNTAIN | REGULAR, "I've seen a bighorn right there. Twice."),
            L(CITY | SIGHTED | SEATED, "[That used to be a diner.|Another coffee place. How many do we need?|They finally painted that building.|I've never noticed that mural before.]"),
            L(CITY | SIGHTED | SEATED | REGULAR, "[They're tearing that one down too.|New sign on the corner store.]"),
            L(CITY | BLIND, "[That's the bakery. You can smell it from here.|Rail crossing. Two more bends, then the hill.]"),
            L(CITY | CHILD, "[I see a digger!|That man has a big hat.]"),
            L(CITY | NEW | SIGHTED, "[Lots of murals here.|This city goes on forever.]"),
        ],
        Cause::Idle => &[
            L(GROWN, "[I should call my mother.|What was that song?|Did I lock the door? I locked the door.|Trash goes out tonight.|I need new shoes.]"),
            L(GROWN, "[How is the month already half gone?|Whose birthday is it this week? It's somebody's.|I owe Denise twenty dollars.|That sound the fridge makes can't be good.|I never did call the dentist.]"),
            L(GROWN, "[Did I take it out of the dryer?|Soup. I could make soup.|I've had that jacket eleven years.|There was one more thing. What was it?|We're out of dish soap. Dish soap, dish soap.]"),
            L(FUNNY, "[If I were a sandwich, I'd be a turkey club.|That pigeon has somewhere to be.|I've been humming the same four notes since yesterday.]"),
            L(WORRIER, "[Did I say something weird yesterday? I think I said something weird.|Forty dollars till Friday. That's okay. That's doable.]"),
            L(KIND, "[That kid gave up a seat without anybody asking. Good kid.|Whoever left that newspaper folded it so nicely.]"),
            L(TEEN, "[They still haven't texted back.|What if I just dyed my hair.|I'm down to nine percent.|She said \"fine.\" With a period.|I should learn to drive. Then again, traffic.]"),
            L(ELDER, "[I should write to Ruthie.|Everybody's looking at those phones.]"),
            L(PHONE, "[No bars. Never any bars on this block.|One more level, then I'll look up.]"),
            L(EASY, "[Just breathe and look out the window.|Not a bad day, really.]"),
            L(CHILD, "[If I had a bus, I'd paint it purple.|I'm going to be a bus driver. Or a shark.]"),
        ],
        Cause::InnerDistress => &[
            L(ANY, "[It's too much. It's all too much.|Count the poles. One, two, three. Count the poles.|They're all talking at once.|I just need to get somewhere quiet.]"),
            L(KIND, "I don't want to scare anybody."),
        ],
        Cause::Intoxicated => &[
            L(GROWN, "[I'm fine. I'm totally fine.|Who's moving, me or the {ride}?|I love this city. I love it.|Don't miss the stop. Don't miss the stop.]"),
        ],
    }
}

/// What a delay would cost, for riders who are thinking about time.
#[rustfmt::skip]
const STAKES: &[Line] = &[
    Line(WORK | DEADLINE | OUTBOUND, "[My manager's already watching the clock on me.|I open today. Nobody gets in until I do.|I'll have to stay late to make it up.]"),
    Line(NIGHT | DEADLINE | OUTBOUND, "[The last shift can't leave until I'm there.|Third shift late this month. Great.]"),
    Line(SCHOOL | OUTBOUND | DEADLINE, "[One more tardy and it's detention.|The doors lock at the bell.]"),
    Line(COLLEGE | OUTBOUND | DEADLINE, "[The professor shuts the door.|It's a lab. I can't walk in late to a lab.]"),
    Line(MEDICAL | OUTBOUND | DEADLINE, "[Fifteen minutes late and they cancel you.|I fasted for this.]"),
    Line(FLYING, "[The plane won't wait.|Security was forty minutes last time.]"),
    Line(INTERVIEW | OUTBOUND, "Nobody hires the one who shows up late."),
    Line(TRANSFER, "[And then there's the transfer.|And that's before the transfer.]"),
    Line(GAME | OUTBOUND, "We'll miss first pitch."),
    Line(WORSHIP | OUTBOUND, "Everyone turns around when you walk in late."),
    Line(HOMEWARD | GROWN, "[The dog's been in since morning.|The sitter charges by the half hour.|There goes my evening.]"),
];

#[rustfmt::skip]
fn interjections(e: Emotion) -> &'static [&'static str] {
    match e {
        Emotion::Frustrated => &["Ugh.", "Seriously?", "Come on.", "Oh, come on."],
        Emotion::Angry => &["Unbelievable.", "You've got to be kidding me.", "No. No way."],
        Emotion::Anxious => &["Okay, okay.", "Oh boy.", "Oh no."],
        Emotion::Afraid => &["Oh God.", "Oh no."],
        Emotion::Relieved => &["Phew.", "Oh, good.", "Okay. Good."],
        Emotion::Happy => &["Ha.", "Nice.", "Hey."],
        Emotion::Grateful => &["Aw.", "Huh."],
        Emotion::Tired => &["Oof.", "Long day."],
        _ => &[],
    }
}

/// Expands `[a|b]` and `{name}`; `None` when a fact is missing.
fn expand(text: &str, rng: &mut Pcg32, facts: &Facts, cause: Cause) -> Option<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find(['[', '{']) {
        out.push_str(&rest[..i]);
        let close = if rest[i..].starts_with('[') { ']' } else { '}' };
        let end = i + rest[i..].find(close)?;
        let inner = &rest[i + 1..end];
        if close == '}' {
            out.push_str(&facts.fill(inner, cause)?);
        } else {
            let options: Vec<&str> = inner.split('|').collect();
            let pick = options[rng.random_range(0..options.len())];
            out.push_str(&expand(pick, rng, facts, cause)?);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// Capitalizes sentence starts, since a fact such as a duration may begin one.
fn sentence_case(s: &str) -> String {
    let mut start = true;
    s.chars()
        .map(|c| {
            let out = if start && c.is_lowercase() {
                c.to_uppercase().next().unwrap_or(c)
            } else {
                c
            };
            if c.is_alphanumeric() {
                start = false;
            } else if matches!(c, '.' | '!' | '?') {
                start = true;
            }
            out
        })
        .collect()
}

const RIDER_MEMORY: usize = 60;
const SHARED_MEMORY: usize = 160;

/// Texts thought recently, so riders repeat neither themselves nor each other.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Recent(VecDeque<String>);

impl Recent {
    pub fn contains(&self, text: &str) -> bool {
        self.0.iter().any(|t| t == text)
    }

    fn lately(&self, text: &str) -> bool {
        self.0.iter().rev().take(24).any(|t| t == text)
    }

    /// Keeps the text from recurring among all riders for a while.
    pub fn remember(&mut self, text: &str) {
        self.push(text, SHARED_MEMORY);
    }

    pub fn keep(&mut self, text: &str) {
        self.push(text, RIDER_MEMORY);
    }

    fn push(&mut self, text: &str, limit: usize) {
        if self.0.len() >= limit {
            self.0.pop_front();
        }
        self.0.push_back(text.to_owned());
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Topic {
    pub cause: Cause,
    pub emotion: Emotion,
    /// Change in the emotion that brought the topic to mind.
    pub strength: f32,
}

/// A thought about the topic, or `None` when nothing fitting and fresh remains.
pub(crate) fn compose(
    rng: &mut Pcg32,
    person: &Person,
    facts: &Facts,
    topic: Topic,
    own: &mut Recent,
    shared: &mut Recent,
) -> Option<String> {
    let Topic {
        cause,
        emotion,
        strength,
    } = topic;
    let have = traits(person, facts);
    let fits = |l: &Line| {
        let child_ok = person.is_child() == (l.0 & CHILD != 0);
        l.0 & !have == 0 && child_ok
    };
    let candidates: Vec<(&Line, f32)> = lines(cause)
        .iter()
        .filter(|l| fits(l))
        .map(|l| (l, 1.0 + 1.3 * l.0.count_ones() as f32))
        .collect();
    let mut text = None;
    for _ in 0..8 {
        let total: f32 = candidates.iter().map(|c| c.1).sum();
        let mut pick = rng.random::<f32>() * total;
        let line = candidates.iter().find(|c| {
            pick -= c.1;
            pick <= 0.0
        })?;
        let Some(t) = expand(line.0.1, rng, facts, cause) else {
            continue;
        };
        let t = sentence_case(&t);
        // A template with fixed words sounds the same each time.
        let once = matches!(
            cause,
            Cause::Overheard | Cause::QuietCabin | Cause::LivelyCabin
        );
        let fixed = !line.0.1.starts_with('[') || once;
        let key = if once {
            format!("{cause:?}")
        } else {
            line.0.1.to_owned()
        };
        let echo = fixed && (own.contains(&key) || shared.lately(&key));
        if own.contains(&t) || shared.contains(&t) || echo {
            continue;
        }
        if fixed {
            own.push(&key, RIDER_MEMORY);
            shared.push(&key, SHARED_MEMORY);
        }
        text = Some(t);
        break;
    }
    let mut text = text?;
    own.push(&text, RIDER_MEMORY);
    shared.push(&text, SHARED_MEMORY);

    let about_time = matches!(
        cause,
        Cause::BusLate { .. }
            | Cause::RunningLate { .. }
            | Cause::BusLeftEarly { .. }
            | Cause::JustMissed
            | Cause::PassedUp { .. }
            | Cause::LongStop
    );
    let short = text.len() < 60;
    if about_time && short && !person.is_child() && rng.random::<f32>() < 0.4 {
        let stakes: Vec<&Line> = STAKES.iter().filter(|l| fits(l)).collect();
        if !stakes.is_empty()
            && let Some(s) = expand(
                stakes[rng.random_range(0..stakes.len())].1,
                rng,
                facts,
                cause,
            )
            && let s = sentence_case(&s)
            && !own.contains(&s)
            && !shared.contains(&s)
        {
            own.push(&s, RIDER_MEMORY);
            shared.push(&s, SHARED_MEMORY);
            text = format!("{text} {s}");
        }
    } else if strength > 0.45 && short && rng.random::<f32>() < 0.22 {
        let options = interjections(emotion);
        if !options.is_empty() {
            let o = options[rng.random_range(0..options.len())];
            if !text.starts_with(o) {
                text = format!("{o} {text}");
            }
        }
    }
    Some(text)
}

/// `E Colfax Ave & Josephine St` as riders say the name: `Josephine`.
pub(crate) fn spoken_stop(name: &str) -> String {
    let part = name.rsplit(" & ").next().unwrap_or(name);
    let part = part.split(" Gate ").next().unwrap_or(part);
    let part = part.split(" Track").next().unwrap_or(part).trim();
    let mut words: Vec<&str> = part.split_whitespace().collect();
    if words.len() > 1 && matches!(words[0], "N" | "S" | "E" | "W") {
        words.remove(0);
    }
    if name.contains(" & ")
        && words.len() > 1
        && matches!(
            words[words.len() - 1],
            "St" | "Ave" | "Blvd" | "Rd" | "Dr" | "Pkwy" | "Ct" | "Way" | "Ln" | "Pl" | "Cir"
        )
    {
        words.pop();
    }
    words
        .into_iter()
        .map(|w| if w == "Stn" { "Station" } else { w })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_shorten_to_what_riders_say() {
        for (name, spoken) in [
            ("E Colfax Ave & N Josephine St", "Josephine"),
            ("Union Station Gate B4", "Union Station"),
            ("Civic Center Station", "Civic Center Station"),
            ("S Broadway & W 1st Ave", "1st"),
        ] {
            assert_eq!(spoken_stop(name), spoken);
        }
    }

    #[test]
    fn lines_with_missing_facts_do_not_apply() {
        use rand::SeedableRng;
        let mut rng = Pcg32::seed_from_u64(1);
        let facts = Facts::default();
        assert_eq!(
            expand("The {other} left.", &mut rng, &facts, Cause::Idle),
            None
        );
        let late = Cause::BusLate { minutes: 1 };
        assert_eq!(
            expand("{min} late.", &mut rng, &facts, late).as_deref(),
            Some("a minute late.")
        );
    }
}
