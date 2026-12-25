//! What riders say aloud, sign, or show on a screen.

use rand::RngExt;
use rand_pcg::Pcg32;

use crate::event::{Listener, Manner, Question, Speech, Topic};
use crate::person::{Hearing, Language, Person, Purpose};
use crate::tickets::Ticket;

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
    BikeInside,
    FareNotWorking,
    FareShort,
    NoFare,
    PayLater,
    AskTransfer,
    AskTickets,
    AskDayPass,
    AskAirportPass,
    AskUpgrade,
    AskForCoupon,
    NoTransfer,
    StillWaiting,
    ForgotTransfer,
    LastDriverForgot,
    ThankForTicket,
    /// Paid for the ticket named here.
    WrongTicket(Ticket),
    BetterTicket,
    TooManyTickets,
    TooFewTickets,
    NoTicketFine,
    ButIPaid,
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
    NeedStrollerOpen,
    KeepStrollerOpen,
    WillFold,
    ServiceAnimal,
    OnlyAPet,
    DogTrouble,
    DogSorry,
    PutFoodAway,
    HasToEat,
}

impl Act {
    fn manner(self) -> Manner {
        match self {
            Self::BackDoor | Self::WaitForMe | Self::CallForHelp | Self::BagOutside => {
                Manner::Shout
            }
            Self::MyStop | Self::Argue | Self::Quarrel | Self::Ouch | Self::DogTrouble => {
                Manner::Raised
            }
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
    let few_words = p.english < 0.6;
    let t = p.personality;
    let (curt, warm) = (t.patience < 0.35, t.kindness > 0.7);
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
        Act::BikeInside => &["Getting my bike off the rack!", "One minute, please.  I've got a bike back here."],
        Act::FareNotWorking => &["It's not reading my card.", "Huh. It worked yesterday.", "It says declined, but there's money on it."],
        Act::FareShort => &["I'm a little short. Is that okay?", "This is all the change I've got.", "I've got two dollars. Can I still ride?"],
        Act::NoFare => &["I don't have the fare today. Can I get a ride?", "I lost my card. Could you help me out?"],
        Act::PayLater => &["I'll get you next time.", "Thanks. Next one's on me."],
        Act::AskTransfer if few_words => &["Transfer, please.", "One transfer?", "Transfer? For the {other}.", "Ticket, please?"],
        Act::AskTransfer if older => &["I'll need a transfer, dear.", "Could I have a transfer, please?", "A transfer, if you would.", "And a transfer. Thank you, dear.", "May I have a transfer to the {other}, please?"],
        Act::AskTransfer if curt => &["Transfer.", "Transfer, please.", "Need a transfer.", "Can I get a transfer? I've got to catch the {other}.", "And my transfer."],
        Act::AskTransfer if warm => &["Can I have a transfer, please?", "Could I please get a transfer when you have a second?", "Hi! Could I get a transfer, please?", "Could I bug you for a transfer?", "A transfer too, please, if you don't mind."],
        Act::AskTransfer if t.sociability > 0.65 => &["Can I grab a transfer from you?", "Let me get a transfer, boss.", "Hook me up with a transfer?", "Can I get a transfer? Taking the {other} after this."],
        Act::AskTransfer => &["Can I have a transfer, please?", "Can I get a transfer?", "Transfer, please.", "Could I get a transfer for the {other}?", "I need a transfer, please.", "Can I get one of those transfers?", "Hey, can I get a transfer?"],
        Act::AskTickets if few_words => &["{Count} {tickets}, please.", "For {count}. {Count} {tickets}."],
        Act::AskTickets => &["{Count} {tickets}, please.", "That's for {count} of us. Can we get {count} {tickets}?", "I paid for {count}. {Count} {tickets}, please.", "Could we get {count} {tickets}?", "I've got all {count} of us. {Count} {tickets}, please."],
        Act::AskDayPass if few_words || curt => &["Day pass.", "Day pass, please.", "All day, please."],
        Act::AskDayPass if older => &["A day pass today, please.", "I'd like the day pass, dear.", "Day pass, please. I have errands all over."],
        Act::AskDayPass => &["Day pass, please.", "Can I get a day pass?", "I'll do the day pass.", "One day pass, please.", "Could I get the all-day one, please?", "That's for a day pass. I'll be back and forth all day."],
        Act::AskAirportPass if few_words => &["Airport, please.", "Airport pass, please."],
        Act::AskAirportPass => &["Airport day pass, please.", "One for the airport, please.", "That's ten for the airport.", "Can I get the airport pass?", "Going out to DIA. Airport pass, please."],
        Act::AskUpgrade => &["I've already got a pass. Can I pay the difference to the airport?", "Can I upgrade this one for the airport?", "This one doesn't cover the airport, so I put in the rest.", "Upgrade to the airport, please."],
        Act::AskForCoupon => &["I had a free ride coupon. Do I get a ticket for that?", "That was a coupon. Can I get the ticket, please?", "I put a free ride coupon in there."],
        Act::NoTransfer if few_words => &["No transfer. Thank you.", "No, no ticket."],
        Act::NoTransfer if older => &["No transfer for me today, thank you.", "I won't need a transfer, dear.", "Just the one bus today, thank you."],
        Act::NoTransfer if curt => &["No transfer.", "Don't need one.", "I'm good."],
        Act::NoTransfer => &["I don't need a transfer, thanks.", "No transfer, thanks.", "I'm good, no transfer.", "Just this bus. No transfer.", "Don't worry about a transfer.", "Save the paper, I'm only going to {stop}.", "I'm just going to {stop}, so no transfer.", "Keep the transfer. I'm walking from {stop}."],
        Act::StillWaiting if few_words => &["Please, the ticket?", "{Ticket}, please?"],
        Act::StillWaiting if curt => &["So... my {ticket}?", "Still waiting on that {ticket}.", "Any day now.", "Hello? The {ticket}?"],
        Act::StillWaiting => &["Did it print?", "Could I still get that {ticket}?", "Sorry, I'm just waiting for my {ticket}.", "Is the printer being slow today?"],
        Act::ForgotTransfer if few_words => &["Excuse me. No ticket. I pay.", "Please, my {ticket}?"],
        Act::ForgotTransfer if curt => &["You never gave me my {ticket}.", "I paid, and I didn't get a {ticket}."],
        Act::ForgotTransfer if older => &["Excuse me, dear. I think we forgot my {ticket}.", "I'm sorry to bother you. I never got my {ticket}."],
        Act::ForgotTransfer => &["Hey, sorry, I didn't get my {ticket}.", "I forgot to grab a {ticket}. Can I still get one?", "Excuse me, could I get that {ticket}? I paid back at the stop.", "Sorry, me again. I need a {ticket} after all.", "I just realized I need a {ticket} for the {other}."],
        Act::LastDriverForgot => &["The last driver didn't give me a transfer.", "I paid on the other bus, but the driver never gave me a transfer.", "The printer was down on the last bus. They told me to just tell you.", "I had a transfer. I swear I had it a minute ago."],
        Act::ThankForTicket if curt => &["Thanks.", "'Kay.", "Got it."],
        Act::ThankForTicket if older => &["Thank you, dear.", "Thank you kindly."],
        Act::ThankForTicket => &["Thanks.", "Thank you!", "Perfect, thanks.", "Great, thank you.", "Appreciate it."],
        Act::WrongTicket(Ticket::Day | Ticket::DiscountDay) => &["Oh, I paid for a day pass.", "This says three hours. I need the day pass.", "Sorry, that was for the day pass.", "No, I put in enough for all day."],
        Act::WrongTicket(Ticket::AirportDay | Ticket::Coupon) => &["This says no airport. I'm going to the airport.", "Sorry, I need the airport one.", "Will this get me to the airport? It says it won't."],
        Act::WrongTicket(_) if curt => &["That's a discount one. I'm not a discount.", "Wrong one."],
        Act::WrongTicket(_) => &["This says discount. I paid the full fare.", "Oh, this is the discount one. They'll check that on the train.", "I think you hit the wrong button."],
        Act::BetterTicket => &["Oh, this is more than I paid for. Thank you!", "A better one? I'll take it.", "You sure? I only paid for the regular one."],
        Act::TooManyTickets => &["Just the {count}, thanks. Here.", "You gave me an extra. Here you go.", "Oh, I only needed {count}."],
        Act::TooFewTickets => &["There's {count} of us.", "I paid for {count}. Could I get the rest?", "We need {count}, please."],
        Act::NoTicketFine if curt => &["Whatever.", "Figures.", "Fine."],
        Act::NoTicketFine => &["Okay. No problem.", "All right, thanks anyway.", "Ah, okay. Worth asking.", "Okay. I'll tell the next driver."],
        Act::ButIPaid => &["I just paid! You watched me pay!", "I put the money in. Look at the thing.", "What do you mean? I paid."],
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
        Act::NeedStrollerOpen => &["We have a disability, and the stroller has to stay open. Can we use the wheelchair spot?", "My little one can't come out of the stroller. It's medical. Is the front spot free?"],
        Act::KeepStrollerOpen => &["Is it okay if I leave the stroller open? The baby just fell asleep.", "Can I roll this on the way it is?"],
        Act::WillFold => &["Okay, give me a second.", "Oh, sure. Come here, baby.", "Right. Hang on."],
        Act::ServiceAnimal => &["Yes.", "Yes, this is my service dog.", "Yes. Working right now."],
        Act::OnlyAPet => &["No, just my dog. Is that okay?", "No, only a pet. We're not going far."],
        Act::DogTrouble => &["Hey! No! Down!", "Leave it! Leave it!", "Whoa, whoa! Get back here!"],
        Act::PutFoodAway => &["Oh, right. I'll save it.", "Sorry, I skipped lunch. Putting it away.", "Okay, okay. It can wait."],
        Act::HasToEat => &["I'm diabetic. I have to eat something now.", "My sugar's low. I need this, sorry.", "It's medical. I'll keep it clean."],
        Act::DogSorry => &["Sorry. I've got the leash.", "I'm so sorry. This never happens."],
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
        Act::AskTransfer => &[
            ("¿Me da un transfer, por favor?", "Can I have a transfer, please?"), ("Un transfer, por favor.", "A transfer, please."),
            ("¿Me regala un transfer?", "Could you give me a transfer?"), ("Necesito un transfer para el {other}.", "I need a transfer for the {other}."),
        ],
        Act::AskDayPass => &[("Un pase de todo el día, por favor.", "An all-day pass, please."), ("El pase del día, por favor.", "The day pass, please.")],
        Act::AskAirportPass | Act::AskUpgrade => &[("Para el aeropuerto, por favor.", "For the airport, please."), ("El pase del aeropuerto, por favor.", "The airport pass, please.")],
        Act::NoTransfer => &[("No necesito transfer, gracias.", "I don't need a transfer, thanks."), ("Sin transfer, gracias.", "No transfer, thanks.")],
        Act::StillWaiting => &[("¿Y mi boleto?", "And my ticket?"), ("¿Ya salió el boleto?", "Did the ticket come out?")],
        Act::ForgotTransfer => &[("Disculpe, no me dio el transfer.", "Excuse me, you didn't give me the transfer."), ("Perdón, me faltó el transfer.", "Sorry, I still need the transfer.")],
        Act::LastDriverForgot => &[("El otro chofer no me dio transfer.", "The other driver didn't give me a transfer.")],
        Act::WrongTicket(Ticket::Day | Ticket::DiscountDay) => &[("Este no es. Pagué el de todo el día.", "This isn't it. I paid for the all-day one.")],
        Act::WrongTicket(Ticket::AirportDay | Ticket::Coupon) => &[("Este no sirve para el aeropuerto.", "This one isn't good for the airport.")],
        Act::WrongTicket(_) => &[("Creo que este no es el mío.", "I don't think this one is mine.")],
        Act::ThankForTicket => &[("Gracias.", "Thank you."), ("Muy amable.", "Very kind.")],
        Act::NoTicketFine => &[("Está bien, gracias.", "That's fine, thanks."), ("Bueno, ni modo.", "Oh well.")],
        Act::ButIPaid => &[("¡Pero si ya pagué!", "But I already paid!")],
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
        Act::PutFoodAway => &[("Perdón, ya lo guardo.", "Sorry, I'm putting it away.")],
        Act::HasToEat => &[("Tengo diabetes, tengo que comer algo.", "I have diabetes, I have to eat something.")],
        Act::Sorry | Act::DogSorry => &[("Perdón.", "Sorry.")],
        Act::NeedStrollerOpen => &[("La carriola tiene que ir abierta, por una discapacidad. ¿Podemos usar el lugar de sillas de ruedas?", "The stroller has to stay open, because of a disability. Can we use the wheelchair spot?")],
        Act::KeepStrollerOpen => &[("¿Puedo dejar la carriola abierta? El bebé va dormido.", "Can I leave the stroller open? The baby is asleep.")],
        Act::WillFold => &[("Sí, un momento.", "Yes, one moment.")],
        Act::ServiceAnimal => &[("Sí, es de servicio.", "Yes, a service dog.")],
        Act::OnlyAPet => &[("No, es mi mascota nada más.", "No, only my pet.")],
        Act::DogTrouble => &[("¡No! ¡Quieto!", "No! Stay!")],
        _ => return None,
    })
}

/// Courtesies in the rider's first language.
#[rustfmt::skip]
fn courtesy(language: Language, act: Act) -> Option<(&'static str, &'static str)> {
    let greet = act == Act::Greet;
    if !greet && !matches!(act, Act::Thank | Act::ThankForHelp | Act::ThankWarmly | Act::ThankForTicket | Act::AcceptSeat) {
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
    /// A ticket the rider paid for, and how many.
    pub ticket: Option<(Ticket, u8)>,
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
    let (ticket, count) = w.ticket.unwrap_or((Ticket::ThreeHour, 1));
    let name = match ticket {
        Ticket::Day | Ticket::DiscountDay => "day pass",
        Ticket::AirportDay => "airport pass",
        Ticket::Coupon => "ticket",
        _ => "transfer",
    };
    let plural = format!("{}s", name.replace("pass", "passe"));
    let words = ["one", "two", "three", "four", "five", "six"];
    let count = words[usize::from(count.max(1) - 1).min(5)];
    Some(
        line.replace("{stop}", &w.stop)
            .replace("{route}", &w.route)
            .replace("{other}", w.other.as_deref().unwrap_or_default())
            .replace("{bag}", w.bag.as_deref().unwrap_or_default())
            .replace("{small}", w.small.as_deref().unwrap_or_default())
            .replace("{ticket}", name)
            .replace("{Ticket}", &capital(name))
            .replace("{tickets}", &plural)
            .replace("{count}", count)
            .replace("{Count}", &capital(count))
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
        // A phone translates what needs an answer.
        question?;
        return Some(Speech {
            manner: Manner::Silent,
            ..speech(pick(rng, english(act, p), words)?, Language::English, None)
        });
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
