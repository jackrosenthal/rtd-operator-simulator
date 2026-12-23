//! What riders say aloud, sign, or show on a screen.

use rand::RngExt;
use rand_pcg::Pcg32;

use crate::event::{Listener, Manner, Question, Speech, Topic};
use crate::person::{Hearing, Language, Person, Purpose};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Act {
    Greet,
    Thank,
    ThankForHelp,
    ThankWarmly,
    ThankForWaiting,
    AskGoesTo,
    AskTellMe,
    AskFare,
    AskConnection,
    AskOffHere,
    BackDoor,
    WaitForMe,
    MyStop,
    RampPlease,
    StrapsPlease,
    NoStraps,
    ReleasePlease,
    AreaPlease,
    BikeOff,
    FareNotWorking,
    FareShort,
    NoFare,
    PayLater,
    OfferSeat,
    AcceptSeat,
    Excuse,
    Ouch,
    AreYouOkay,
    CallForHelp,
    Complain(Topic),
    Argue,
    CoolDown,
    Praise,
    PhoneLate,
    PhoneChat,
    SmallTalk,
    Tip,
    TipTaken,
    TipDeclined,
    BagGoesTo,
    AskForBag,
    BayPlease,
    BikeBelow,
    BagOutside,
    KeepBag,
    WillStand,
    NextTrip,
    CanyonPraise,
    Quarrel,
    Comfort,
    Muse,
    Distress,
    Sorry,
    NotMine,
}

impl Act {
    fn manner(self) -> Manner {
        match self {
            Self::BackDoor | Self::WaitForMe | Self::CallForHelp | Self::BagOutside => {
                Manner::Shout
            }
            Self::MyStop | Self::Argue | Self::Quarrel | Self::Ouch => Manner::Raised,
            Self::Muse | Self::Distress | Self::Comfort => Manner::Murmur,
            _ => Manner::Normal,
        }
    }

    fn listener(self, other: Option<Listener>) -> Listener {
        other.unwrap_or(match self {
            Self::PhoneLate | Self::PhoneChat => Listener::Phone,
            Self::Muse | Self::Distress => Listener::Self_,
            Self::Excuse | Self::Ouch => Listener::Everyone,
            Self::Comfort => Listener::Child,
            _ => Listener::Operator,
        })
    }
}

#[rustfmt::skip]
fn english(act: Act, p: &Person) -> &'static [&'static str] {
    let young = p.age < 18;
    let older = p.is_older();
    match act {
        Act::Greet if older => &["Good {day}, dear.", "Hello there.", "Good {day}."],
        Act::Greet if young => &["Hey.", "Hi.", "'Sup."],
        Act::Greet => &["Hey, how's it going?", "{Day}.", "Hi there.", "Good {day}.", "How you doing?"],
        Act::Thank if young => &["Thanks.", "Thank you!"],
        Act::Thank => &["Thank you!", "Thanks, have a good one.", "Thanks.", "Thank you, driver.", "Take care."],
        Act::ThankForHelp => &["Thank you!", "Thanks, I appreciate it.", "Oh, perfect. Thanks.", "Great, thank you."],
        Act::ThankWarmly => &["Thank you so much. I really appreciate it.", "Thanks for the smooth ride.", "Thank you. You made my day easier."],
        Act::ThankForWaiting => &["Thank you for waiting!", "You're a lifesaver. Thank you.", "Oh, thank you, thank you."],
        Act::AskGoesTo if p.english < 0.6 => &["This bus... {stop}?", "Excuse me, {stop}? Yes?"],
        Act::AskGoesTo => &["Does this one go to {stop}?", "Hi, is this the right bus for {stop}?", "Do you stop at {stop}?"],
        Act::AskTellMe if p.english < 0.6 => &["{stop}, you tell me, please?"],
        Act::AskTellMe => &["Could you let me know when we get to {stop}?", "Would you call out {stop} for me, please?"],
        Act::AskFare => &["How much is it?", "What's the fare?", "Is it two seventy-five?"],
        Act::AskConnection => &["Do you know if the {other} will still be there?", "Any chance we'll make the {other}?"],
        Act::AskOffHere => &["Could you let me off up here, past the corner?", "Any chance you can drop me along here? It's a long walk back.", "Hi, could I get off before the stop? It's dark."],
        Act::BackDoor => &["Back door!", "Back door, please!", "Can you get the back door?"],
        Act::WaitForMe => &["Wait! Wait!", "Hold the bus!", "Hold on, please!"],
        Act::MyStop => &["Hey, that was my stop!", "I rang the bell!", "Excuse me! That was {stop}!"],
        Act::RampPlease => &["Can I get the ramp, please?", "Ramp, please. Thanks.", "Hi, I'll need the ramp."],
        Act::StrapsPlease => &["Could you strap me in, please?", "I'd like the straps, please."],
        Act::NoStraps => &["I'm good, no straps. I've got my brakes on.", "No straps for me, thanks."],
        Act::ReleasePlease => &["This is me. Could you get the straps?", "I'm off here, when you get a second."],
        Act::AreaPlease => &["Excuse me, I need to get in there.", "Sorry, could you folks scoot back for me?"],
        Act::BikeOff => &["I've got a bike on the front.", "Grabbing my bike!"],
        Act::FareNotWorking => &["It's not reading my card.", "Huh. It worked yesterday.", "It says declined, but there's money on it."],
        Act::FareShort => &["I'm a little short. Is that okay?", "This is all the change I've got.", "I've got two dollars. Can I still ride?"],
        Act::NoFare => &["I don't have the fare today. Can I get a ride?", "I lost my card. Could you help me out?"],
        Act::PayLater => &["I'll get you next time.", "Thanks. Next one's on me."],
        Act::OfferSeat => &["Here, take my seat.", "Would you like to sit down?", "Please, sit. I'm getting off soon."],
        Act::AcceptSeat => &["Thank you, that's very kind.", "Oh, bless you.", "Thanks so much."],
        Act::Excuse => &["Excuse me.", "Sorry, coming through.", "Pardon me, this is my stop."],
        Act::Ouch => &["Whoa!", "Hey!", "Ow!"],
        Act::AreYouOkay => &["Are you okay?", "Do you need a hand?", "Easy. Don't get up too fast."],
        Act::CallForHelp => &["Driver! Somebody needs help back here!", "Can you stop? This person needs an ambulance!"],
        Act::Complain(Topic::Lateness) => &["You know you're way behind, right?", "I've been out there forever. What happened?", "This is the second time this week."],
        Act::Complain(Topic::PassedUp) => &["The last one drove right past me.", "One of you guys just left me standing here."],
        Act::Complain(Topic::Driving) => &["Can you take it easy up there?", "There are people standing back here!", "Could you slow down, please?"],
        Act::Complain(Topic::Access) => &["You have to put the ramp down. That's the law.", "The last driver wouldn't even open the door for me."],
        Act::Complain(Topic::MissedStop) => &["I pulled the cord way back there.", "You missed my stop."],
        Act::Complain(Topic::OtherRiders) => &["Driver, can you do something about that?", "Could you ask them to turn it down?"],
        Act::Complain(Topic::Temperature) => &["Can you turn the heat down?", "Any chance of some air back here?"],
        Act::Complain(Topic::Helpfulness) => &["Is anybody going to load these?", "I'm not allowed to load this myself, you know."],
        Act::Complain(_) => &["I want your number. I'm calling this in.", "This isn't right."],
        Act::Argue => &["Don't talk to me like that!", "I'm not the problem here!", "I paid to ride this bus same as anyone!", "What did you say to me?"],
        Act::CoolDown => &["Okay. Fine. I'm sitting down.", "Forget it. It's been a long day.", "All right. Sorry. All right."],
        Act::Praise => &["You're a good driver, you know that?", "Best driver on the {route}.", "That was a nice, smooth ride."],
        Act::PhoneLate => &["Hey, it's me. The bus is late. Ten, fifteen minutes?", "I'm on my way. I know. The bus is running behind.", "Can you tell them I'm coming? We're stuck."],
        Act::PhoneChat if young => &["I'm on the bus. The bus. Where else would I be?", "Tell her I said no. Wait, don't tell her.", "Ten minutes. Save me a seat.", "Mom, I have it. I have it in my bag."],
        Act::PhoneChat => &[
            "No, I'm on the bus. The bus. Yeah.", "So then what did she say?", "I'll call you back when I'm off.", "Uh-huh. Uh-huh. No, tomorrow.",
            "Can you take the chicken out of the freezer?", "He said that? To your face?", "I'm calling about my appointment on the ninth.", "You're breaking up. Hello? There you are.",
            "Happy birthday! I know it was yesterday.", "No, the other pharmacy. By the bank.", "I'm in public. I'll tell you later.", "Leave it on the counter, and I'll look at it.",
            "Yes, I can hold.", "It's under my husband's name. H, A, R.", "Did the dog eat?", "Put your brother on.",
        ],
        Act::SmallTalk => &[
            "Some weather, huh?", "Busy one today.", "How's your {day} going?", "You catch the game last night?", "How long have you been driving this one?",
            "You working a double today?", "They ever let you pick your bus?", "You must know every pothole on this road.", "Last week's driver took it like a race.",
            "How many of these do you do in a day?", "You get a break at the end, at least?", "My cousin used to drive. Said the people were the best part. And the worst part.",
            "I don't know how you get this thing around that corner.",
        ],
        Act::Tip => &["Here, this is for you. Thanks for the help.", "Let me give you something for that.", "This isn't much, but thank you."],
        Act::TipTaken => &["You earned it.", "Have a good one.", "Get yourself a coffee."],
        Act::TipDeclined => &["Are you sure?  Well, thank you.", "Oh.  Thanks anyway!", "All right.  I appreciate you."],
        Act::BagGoesTo => &["{stop}, please.", "This one's going to {stop}.", "I'm getting off at {stop}."],
        Act::AskForBag => &["Mine's {bag}.", "Could I get {bag}, please?", "I've got {bag} under there."],
        Act::BikeBelow => &["The rack's full.  Could my bike go underneath?", "No room up front.  Can I lay my bike in the bay?"],
        Act::BayPlease => &["I've got {bag} for underneath.", "Could you help me with {bag}, please?", "Excuse me, can you get {bag}?"],
        Act::BagOutside => &["Stop! My bag's still outside!", "Hey! You left my bag on the sidewalk!"],
        Act::KeepBag => &["Sure, I'll take {small} with me.", "Okay, {small} can ride up top."],
        Act::WillStand => &["I don't mind standing.", "Sure, I'll stand.", "Standing's fine."],
        Act::NextTrip => &["No, I'll wait for the next one.", "I can't stand that long. I'll get the next one."],
        Act::CanyonPraise => &["Nice driving up there. I mean it.", "Thank you for taking it slow in the canyon.", "I wouldn't have wanted to drive that. Thanks."],
        Act::Quarrel => &["You bumped me. Say something.", "Man, I was here first.", "Back up. Give me some room."],
        Act::Comfort => &["Almost there, sweetie.", "Shh, shh. I know.", "Look, look, see the big truck?", "Where's your foot? There's your foot.", "You're okay. You're okay.", "Do you want the crackers or the bear?", "I know, I know. Buses are long."],
        Act::Muse => &["Love this song.", "Whoo. Okay.", "Where'd I put it... where'd I put it..."],
        Act::Distress => &["No, no, no. Not here.", "Leave me alone. Please leave me alone.", "I have to get out. I have to get out."],
        Act::Sorry => &["Sorry about that.", "My bad. Turning it off.", "Oh, sorry. I didn't realize."],
        Act::NotMine => &["Not mine, thanks!", "I'm waiting on the {other}."],
    }
}

#[rustfmt::skip]
fn spanish(act: Act) -> Option<&'static [(&'static str, &'static str)]> {
    Some(match act {
        Act::Greet => &[("{Buenas}.", "Good {day}."), ("Hola, {buenas}.", "Hi, good {day}.")],
        Act::Thank => &[("¡Gracias!", "Thank you!"), ("Gracias, que le vaya bien.", "Thanks, take care.")],
        Act::ThankForHelp => &[("¡Gracias!", "Thank you!"), ("Muy amable, gracias.", "Very kind, thank you.")],
        Act::ThankWarmly => &[("Muchísimas gracias, muy amable.", "Thank you so much, very kind.")],
        Act::AskGoesTo => &[("¿Este va para {stop}?", "Does this one go to {stop}?"), ("Disculpe, ¿pasa por {stop}?", "Excuse me, does it pass {stop}?")],
        Act::AskTellMe => &[("¿Me avisa cuando lleguemos a {stop}, por favor?", "Will you tell me when we get to {stop}, please?")],
        Act::AskFare => &[("¿Cuánto cuesta?", "How much is it?")],
        Act::AskOffHere => &[("¿Me puede dejar aquí adelante, por favor?", "Can you let me off up here, please?")],
        Act::BackDoor => &[("¡La puerta de atrás, por favor!", "The back door, please!")],
        Act::WaitForMe => &[("¡Espere! ¡Espere!", "Wait! Wait!")],
        Act::MyStop => &[("¡Oiga, esa era mi parada!", "Hey, that was my stop!")],
        Act::RampPlease => &[("La rampa, por favor.", "The ramp, please.")],
        Act::FareNotWorking => &[("No me lee la tarjeta.", "It isn't reading my card.")],
        Act::FareShort | Act::NoFare => &[("No me alcanza. ¿Me puede llevar?", "I don't have enough. Can you take me?")],
        Act::PayLater => &[("Gracias. A la próxima le pago.", "Thanks. I'll pay you next time.")],
        Act::OfferSeat => &[("Siéntese, por favor.", "Please, sit down.")],
        Act::AcceptSeat => &[("Gracias, muy amable.", "Thank you, very kind.")],
        Act::Excuse => &[("Con permiso.", "Excuse me."), ("Permiso, aquí me bajo.", "Excuse me, I get off here.")],
        Act::Ouch => &[("¡Ay!", "Ow!"), ("¡Epa!", "Whoa!")],
        Act::AreYouOkay => &[("¿Está bien?", "Are you okay?")],
        Act::PhoneLate => &[("Ya voy, el bus viene atrasado.", "I'm coming, the bus is running late.")],
        Act::PhoneChat => &[("Sí, mamá. Sí. Ya casi llego.", "Yes, Mom. Yes. I'm almost there."), ("Ando en el bus, te marco al rato.", "I'm on the bus, I'll call you in a while.")],
        Act::Comfort => &[("Ya mero llegamos, mi amor.", "We're almost there, my love.")],
        Act::Complain(Topic::Driving) => &[("¡Más despacio, por favor!", "Slower, please!")],
        Act::Complain(Topic::Lateness) => &[("Viene muy tarde, ¿eh?", "You're running really late, huh?")],
        Act::Sorry => &[("Perdón.", "Sorry.")],
        _ => return None,
    })
}

/// Courtesies in the rider's first language.
#[rustfmt::skip]
fn courtesy(language: Language, act: Act) -> Option<(&'static str, &'static str)> {
    let greet = act == Act::Greet;
    if !greet && !matches!(act, Act::Thank | Act::ThankForHelp | Act::ThankWarmly | Act::AcceptSeat) {
        return None;
    }
    Some(match (language, greet) {
        (Language::Vietnamese, true) => ("Xin chào.", "Hello."),
        (Language::Vietnamese, false) => ("Cảm ơn.", "Thank you."),
        (Language::Chinese, true) => ("你好。", "Hello."),
        (Language::Chinese, false) => ("谢谢。", "Thank you."),
        (Language::Korean, true) => ("안녕하세요.", "Hello."),
        (Language::Korean, false) => ("감사합니다.", "Thank you."),
        (Language::Amharic, true) => ("ሰላም።", "Hello."),
        (Language::Amharic, false) => ("አመሰግናለሁ።", "Thank you."),
        (Language::Arabic, true) => ("السلام عليكم.", "Peace be upon you."),
        (Language::Arabic, false) => ("شكراً.", "Thank you."),
        (Language::Russian, true) => ("Здравствуйте.", "Hello."),
        (Language::Russian, false) => ("Спасибо.", "Thank you."),
        (Language::French, true) => ("Bonjour.", "Hello."),
        (Language::French, false) => ("Merci.", "Thank you."),
        (Language::Nepali, true) => ("नमस्ते।", "Hello."),
        (Language::Nepali, false) => ("धन्यवाद।", "Thank you."),
        (Language::Somali, true) => ("Salaan.", "Greetings."),
        (Language::Somali, false) => ("Mahadsanid.", "Thank you."),
        _ => return None,
    })
}

/// Facts that lines may mention.
#[derive(Clone, Debug, Default)]
pub(crate) struct Words {
    pub stop: String,
    pub route: String,
    pub other: Option<String>,
    pub bag: Option<String>,
    /// A bag which fits in the cabin.
    pub small: Option<String>,
    /// Hour of the day, from 0 to 24.
    pub hour: f32,
}

fn fill(line: &str, w: &Words) -> Option<String> {
    let (day, buenas) = match w.hour {
        4.0..12.0 => ("morning", "Buenos días"),
        12.0..17.5 => ("afternoon", "Buenas tardes"),
        _ => ("evening", "Buenas noches"),
    };
    let unknown = [
        ("{other}", &w.other),
        ("{bag}", &w.bag),
        ("{small}", &w.small),
    ];
    if unknown.iter().any(|(k, v)| line.contains(k) && v.is_none()) {
        return None;
    }
    let capital = |s: &str| format!("{}{}", s[..1].to_uppercase(), &s[1..]);
    Some(
        line.replace("{stop}", &w.stop)
            .replace("{route}", &w.route)
            .replace("{other}", w.other.as_deref().unwrap_or_default())
            .replace("{bag}", w.bag.as_deref().unwrap_or_default())
            .replace("{small}", w.small.as_deref().unwrap_or_default())
            .replace("{day}", day)
            .replace("{Day}", &capital(day))
            .replace("{Buenas}", buenas)
            .replace("{buenas}", &buenas.to_lowercase()),
    )
}

/// `None` when the rider would keep quiet, e.g., for lack of shared words.
pub(crate) fn say(
    rng: &mut Pcg32,
    p: &Person,
    act: Act,
    to: Option<Listener>,
    question: Option<Question>,
    words: &Words,
) -> Option<Speech> {
    let first = p.languages.first().copied().unwrap_or(Language::English);
    let to = act.listener(to);
    if p.hearing == Hearing::Deaf {
        // Signs to others who sign, and shows operators a note.
        if to != Listener::Operator || matches!(act, Act::Argue) {
            return None;
        }
        let courteous = matches!(
            act,
            Act::Greet | Act::Thank | Act::ThankForHelp | Act::ThankWarmly
        );
        let line = pick(rng, english(act, p), words)?;
        return Some(Speech {
            text: line,
            language: if courteous {
                Language::AmericanSign
            } else {
                Language::English
            },
            gloss: None,
            to,
            manner: Manner::Silent,
            question,
        });
    }
    let own_words = p.english < 0.45 || (to != Listener::Operator && p.english < 0.9);
    let speech = |text: String, language, gloss| Speech {
        text,
        language,
        gloss,
        to,
        manner: act.manner(),
        question,
    };
    if first == Language::Spanish
        && own_words
        && let Some(lines) = spanish(act)
    {
        let (es, en) = lines[rng.random_range(0..lines.len())];
        return Some(speech(fill(es, words)?, first, Some(fill(en, words)?)));
    }
    if first != Language::English
        && own_words
        && let Some((text, gloss)) = courtesy(first, act)
    {
        return Some(speech(text.to_owned(), first, Some(gloss.to_owned())));
    }
    if p.english < 0.15 {
        return None;
    }
    let line = pick(rng, english(act, p), words)?;
    if p.purpose == Purpose::SportsEvent && act == Act::Thank && rng.random::<f32>() < 0.2 {
        return Some(speech(format!("{line} Go team!"), Language::English, None));
    }
    Some(speech(line, Language::English, None))
}

fn pick(rng: &mut Pcg32, lines: &[&str], w: &Words) -> Option<String> {
    let start = rng.random_range(0..lines.len());
    (0..lines.len()).find_map(|i| fill(lines[(start + i) % lines.len()], w))
}
