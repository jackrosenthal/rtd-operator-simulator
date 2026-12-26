use serde::{Deserialize, Serialize};

/// Everything about a rider that is settled before the trip starts.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Person {
    pub given_name: String,
    pub family_name: String,
    pub age: u8,
    pub gender: Gender,
    pub body: Body,
    pub look: Look,
    /// Most comfortable language first.
    pub languages: Vec<Language>,
    /// 0 (no English) to 1 (fluent).
    pub english: f32,
    pub purpose: Purpose,
    pub occupation: Occupation,
    pub fare: Fare,
    /// 0 (first ride on the route) to 1 (rides daily, and knows the operator).
    pub familiarity: f32,
    pub mobility: Mobility,
    pub vision: Vision,
    pub hearing: Hearing,
    pub cognition: Option<Cognition>,
    pub pregnant: bool,
    pub belongings: Vec<Item>,
    pub personality: Personality,
    pub condition: Condition,
    pub securement: SecurementPreference,
}

impl Item {
    /// Key in `route_character.toml`.
    pub(crate) fn key(&self) -> &'static str {
        match self {
            Self::Backpack => "backpack",
            Self::Handbag => "handbag",
            Self::ToteBag => "tote-bag",
            Self::GroceryBags { .. } => "grocery-bags",
            Self::FoldingCart => "folding-cart",
            Self::Suitcase { .. } => "suitcase",
            Self::Bicycle { .. } => "bicycle",
            Self::Stroller { .. } => "stroller",
            Self::LargeBags { .. } => "large-bags",
            Self::Bedroll => "bedroll",
            Self::ToolBag => "tool-bag",
            Self::Laptop => "laptop",
            Self::CoffeeCup => "coffee-cup",
            Self::Book => "book",
            Self::Skateboard => "skateboard",
            Self::Skis | Self::Snowboard => "skis",
            _ => "",
        }
    }
}

impl Person {
    pub fn is_child(&self) -> bool {
        self.age < 13
    }

    pub fn is_teen(&self) -> bool {
        (13..18).contains(&self.age)
    }

    pub fn is_older(&self) -> bool {
        self.age >= 65
    }

    /// Rides in a wheelchair or on a scooter, and boards by ramp.
    pub fn wheeled(&self) -> bool {
        matches!(
            self.mobility,
            Mobility::ManualWheelchair | Mobility::PowerWheelchair | Mobility::Scooter
        )
    }

    /// Boards light rail trains from the high block, which RTD keeps for
    /// customers with mobility devices, and those for whom steps are difficult.
    pub fn avoids_steps(&self) -> bool {
        match self.mobility {
            Mobility::Unaided => false,
            Mobility::Cane => self.age >= 75,
            _ => true,
        }
    }

    /// Entitled to a priority seat under RTD's policy.
    pub fn needs_priority_seat(&self) -> bool {
        self.mobility != Mobility::Unaided
            || self.pregnant
            || self.age >= 75
            || matches!(self.vision, Vision::Blind { .. })
    }

    pub fn has(&self, test: impl Fn(&Item) -> bool) -> bool {
        self.belongings.iter().any(test)
    }

    pub fn bike(&self) -> bool {
        self.has(|i| matches!(i, Item::Bicycle { .. }))
    }

    pub fn stroller(&self) -> bool {
        self.has(|i| matches!(i, Item::Stroller { .. }))
    }

    /// A disability of the child or the adult rules folding out.
    pub fn needs_stroller_open(&self) -> bool {
        self.has(|i| matches!(i, Item::Stroller { needed: true, .. }))
    }

    /// Rides in a securement area.
    pub fn takes_area(&self) -> bool {
        self.wheeled() || self.needs_stroller_open()
    }

    pub fn dog(&self) -> Option<Dog> {
        let leashed = self.belongings.iter().find_map(|i| match i {
            Item::Dog(d) => Some(*d),
            _ => None,
        });
        match self.vision {
            Vision::Blind { guide: Guide::Dog } => Some(Dog::Service),
            _ => leashed,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gender {
    Woman,
    Man,
    Nonbinary,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Body {
    /// Standing height in meters.
    pub height: f32,
    pub mass: f32,
    /// Unhurried walking or rolling speed in m/s.
    pub pace: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Footwear {
    Shoes,
    WorkBoots,
    WinterBoots,
    /// Rigid, so the wearer clunks up steps and walks heel first.
    SkiBoots,
    SnowboardBoots,
}

/// What the character models draw.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Look {
    /// Monk Skin Tone scale, 1 (lightest) to 10 (deepest).
    pub skin_tone: u8,
    pub hair: Hair,
    pub hair_color: HairColor,
    pub facial_hair: FacialHair,
    pub glasses: bool,
    pub headwear: Headwear,
    pub outfit: Outfit,
    pub footwear: Footwear,
    /// 0 (T-shirt and shorts) to 1 (parka, gloves, and scarf).
    pub warmth: f32,
    /// sRGB: top or coat, bottoms, accent.
    pub colors: [[u8; 3]; 3],
    /// 0 (new) to 1 (heavily worn clothing).
    pub wear: f32,
    pub headphones: bool,
    pub face_mask: bool,
    /// Varies whatever the fields above leave open, e.g., the face.
    pub seed: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hair {
    Bald,
    Buzzed,
    Short,
    Medium,
    Long,
    Ponytail,
    Bun,
    Curly,
    Coily,
    Braids,
    Locs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HairColor {
    Black,
    DarkBrown,
    Brown,
    Blond,
    Red,
    Gray,
    White,
    Dyed([u8; 3]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FacialHair {
    None,
    Stubble,
    Mustache,
    Beard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Headwear {
    None,
    Cap,
    Beanie,
    SunHat,
    CowboyHat,
    Hijab,
    Headwrap,
    Turban,
    HardHat,
    BikeHelmet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outfit {
    Casual,
    Office,
    Suit,
    Scrubs,
    HighVisibility,
    Kitchen,
    Retail,
    Security,
    SchoolClothes,
    Athletic,
    Outdoor,
    TeamJersey,
    Dressy,
    /// Several layers worn together.
    Layered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Language {
    English,
    Spanish,
    Vietnamese,
    Chinese,
    Amharic,
    Arabic,
    Russian,
    Korean,
    French,
    Nepali,
    Somali,
    AmericanSign,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Purpose {
    WorkCommute,
    /// A shift that starts or ends at night.
    NightShift,
    School,
    College,
    Medical,
    Groceries,
    Shopping,
    Errand,
    Visiting,
    Leisure,
    SportsEvent,
    AirportDeparture,
    AirportArrival,
    AirportWork,
    Sightseeing,
    JobInterview,
    Worship,
    /// Riding to rest, or to stay out of the weather.
    Shelter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Occupation {
    Office,
    Healthcare,
    Food,
    Retail,
    Construction,
    Cleaning,
    Security,
    Warehouse,
    Education,
    Airport,
    Student,
    Retired,
    LookingForWork,
    HomeOrCare,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fare {
    pub product: FareProduct,
    pub media: FareMedia,
    /// The media will read, or the cash covers the fare.
    pub valid: bool,
    /// Cash the rider will put in, in cents.
    pub cash: u16,
    /// Worth in cents of a ticket which the cash upgrades.
    pub credit: u16,
    /// How many people the payment covers.
    pub riders: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FareProduct {
    ThreeHour,
    ThreeHourDiscount,
    Day,
    DayDiscount,
    AirportDay,
    Monthly,
    MonthlyDiscount,
    EcoPass,
    CollegePass,
    ZeroFareYouth,
    ActiveMilitary,
    /// Transfer on a 3-Hour Pass that an earlier vehicle issued.
    Transfer,
    /// Service without fares, e.g., the 16th Street FreeRide.
    NotRequired,
    /// Boards without a fare.
    Unpaid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FareMedia {
    None,
    Cash,
    PaperTicket,
    /// A ticket of a 10-ride book, which goes into the farebox.
    TicketBook,
    /// A Free Ride Coupon, which goes into the farebox.
    Coupon,
    MyRideCard,
    MyRideApp,
    ContactlessCard,
    PhoneWallet,
    /// Shows a card to the operator, e.g., a student ID.
    FlashPass,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mobility {
    Unaided,
    ManualWheelchair,
    PowerWheelchair,
    Scooter,
    Walker,
    Cane,
    Crutches,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Vision {
    Typical,
    Low { white_cane: bool },
    Blind { guide: Guide },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Guide {
    WhiteCane,
    Dog,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hearing {
    Typical,
    HardOfHearing { aids: bool },
    Deaf,
}

/// Disabilities which change how a rider uses the bus: the rider relies on a
/// learned routine and clear answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cognition {
    Intellectual,
    Autism,
    MemoryLoss,
    BrainInjury,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    Backpack,
    Handbag,
    ToteBag,
    GroceryBags {
        count: u8,
    },
    /// Two-wheeled personal cart.
    FoldingCart,
    Suitcase {
        large: bool,
    },
    Bicycle {
        electric: bool,
    },
    Stroller {
        child_age_months: u8,
        /// See `Person::needs_stroller_open`.
        needed: bool,
    },
    /// Kept close, and may hold everything the rider owns.
    LargeBags {
        count: u8,
    },
    Bedroll,
    ToolBag,
    Skis,
    Snowboard,
    Skateboard,
    Umbrella,
    CoffeeCup,
    Book,
    Phone,
    Laptop,
    PetCarrier,
    /// On a leash.  A guide dog is part of `Vision::Blind` instead.
    Dog(Dog),
    Flowers,
    TeamFlag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dog {
    Service,
    Pet,
}

/// Each trait runs from 0 to 1, and is drawn independently of who the rider
/// is.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Personality {
    pub patience: f32,
    pub sociability: f32,
    pub kindness: f32,
    pub worry: f32,
    pub assertiveness: f32,
    /// Attention to surroundings rather than to a phone, a book, or thoughts.
    pub attention: f32,
    pub humor: f32,
}

/// Circumstances on the day of the trip.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct Condition {
    pub unhoused: bool,
    /// 0 (sober) to 1.
    pub intoxication: f32,
    /// 0 to 1: a mental health crisis under way when the trip starts.
    pub distress: f32,
    /// 0 (rested) to 1 (exhausted).
    pub fatigue: f32,
    pub pain: f32,
    pub hunger: f32,
    /// An illness that may become an emergency on board.
    pub unwell: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SecurementPreference {
    /// Not a wheelchair or scooter user.
    NotApplicable,
    /// Asks the operator for the straps, facing forward.
    Straps,
    /// Backs against a rear-facing barrier where the vehicle has one.
    RearFacing,
    /// Sets the brakes, and declines the straps.
    Decline,
}
