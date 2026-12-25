//! Draws riders.  Shares and rates come from `docs/research/passengers.md`.
//!
//! Traits are drawn independently of each other, except where the research
//! supports a link, e.g., age with the use of a cane.  Personality depends on
//! none of the other traits.

use rand::RngExt;
use rand::seq::IndexedRandom;
use rand_pcg::Pcg32;
use rtd_core::network::Mode;

use crate::character::{Destination, Mix, RouteCharacter, SituationKind};
use crate::env::{Environment, Rates};
use crate::names::{self, Heritage};
use crate::person::*;
use crate::trip::{TripPlan, TripStop};
use crate::world::hour_of;

pub(crate) struct Context<'a> {
    /// Seconds since the service day began.
    pub time: f64,
    pub env: &'a Environment,
    pub rates: &'a Rates,
    pub plan: &'a TripPlan,
    pub origin: &'a TripStop,
    pub destination: &'a TripStop,
    pub character: Option<&'a RouteCharacter>,
    /// The average mix of riders at this hour.
    pub baseline: Option<&'a Mix>,
}

impl Context<'_> {
    fn situation(&self, kind: SituationKind) -> f32 {
        self.character.map_or(1.0, |r| r.situation(kind, self.time))
    }

    /// Multiplier of the average share of riders with the item.
    fn carries(&self, item: &Item) -> f32 {
        let belongings = self
            .character
            .and_then(|r| r.mix.belongings.get(item.key()));
        belongings.copied().unwrap_or_else(|| match item {
            Item::Suitcase { .. } => self.situation(SituationKind::Luggage),
            Item::Bicycle { .. } => self.situation(SituationKind::BikeOnRack),
            Item::Stroller { .. } => self.situation(SituationKind::Stroller),
            Item::GroceryBags { .. } | Item::FoldingCart => {
                self.situation(SituationKind::GroceryLoad)
            }
            Item::ToolBag => self.situation(SituationKind::WorkGear),
            _ => 1.0,
        })
    }

    fn draw(&self, stop: &TripStop) -> Option<&Destination> {
        self.character.and_then(|r| r.destination(&stop.name))
    }

    pub fn skiing(&self) -> bool {
        let resort = |s: &TripStop| s.name.contains("Eldora Mountain");
        self.env.is_on("ski-day") && (resort(self.origin) || resort(self.destination))
    }
}

/// The rider who decides, and any companions.
pub(crate) struct Party {
    pub leader: Person,
    pub companions: Vec<Person>,
}

fn chance(rng: &mut Pcg32, p: f32) -> bool {
    rng.random::<f32>() < p
}

fn weighted<T: Copy>(rng: &mut Pcg32, items: &[(T, f32)]) -> T {
    let total: f32 = items.iter().map(|i| i.1.max(0.0)).sum();
    let mut pick = rng.random::<f32>() * total;
    for (item, w) in items {
        pick -= w.max(0.0);
        if pick <= 0.0 && *w > 0.0 {
            return *item;
        }
    }
    items[items.len() - 1].0
}

/// Bell-shaped, from 0 to 1.
fn bell(rng: &mut Pcg32) -> f32 {
    (rng.random::<f32>() + rng.random::<f32>() + rng.random::<f32>()) / 3.0
}

/// 1 inside the hours, falling to 0 two hours outside.
fn during(hour: f32, from: f32, to: f32) -> f32 {
    let outside = (from - hour).max(hour - to).max(0.0);
    (1.0 - outside / 2.0).max(0.0)
}

fn named(stop: &TripStop, words: &[&str]) -> bool {
    words.iter().any(|w| stop.name.contains(w))
}

const SCHOOLS: &[&str] = &["School", "High", "Academy"];
const COLLEGES: &[&str] = &["Auraria", "College", "University", "CU ", "Campus"];
const HOSPITALS: &[&str] = &[
    "Hospital",
    "Medical",
    "Anschutz",
    "Clinic",
    "Health",
    "Fitzsimons",
];
const AIRPORT: &[&str] = &["Airport"];
const SIGHTS: &[&str] = &[
    "Union Station",
    "16th St",
    "Zoo",
    "Museum",
    "Civic Center",
    "Larimer",
    "Pearl",
];

fn purpose(rng: &mut Pcg32, c: &Context) -> Purpose {
    let hour = hour_of(c.time) as f32;
    let (from, to) = (c.origin, c.destination);
    let near = |words| named(from, words) || named(to, words);
    if let Some(e) = &c.env.event {
        let close = |s: &TripStop| s.pos.truncate().distance(e.venue) < 1200.0;
        let before = close(to) && (e.start - 9000.0..e.start + 1200.0).contains(&c.time);
        let after = close(from) && (e.end - 1200.0..e.end + 4500.0).contains(&c.time);
        if (before || after) && chance(rng, 0.7) {
            return if e.sports {
                Purpose::SportsEvent
            } else {
                Purpose::Leisure
            };
        }
    }
    // Staff and townspeople ride with the skiers, who follow the weekend and
    // the snow.
    let skiers = if c.env.weekend() { 0.7 } else { 0.5 } + 0.01 * c.env.fresh_snow;
    if c.skiing() && chance(rng, skiers.min(0.88)) {
        return Purpose::Leisure;
    }
    let fallback = [
        (Purpose::WorkCommute, 0.5),
        (Purpose::Errand, 0.15),
        (Purpose::Visiting, 0.1),
        (Purpose::Leisure, 0.1),
        (Purpose::Groceries, 0.1),
        (Purpose::Medical, 0.05),
    ];
    let mut list: Vec<(Purpose, f32)> = match c.baseline {
        Some(b) => b.purposes.iter().map(|(p, w)| (*p, *w)).collect(),
        None => fallback.to_vec(),
    };
    let ride = (to.arrival.0 - from.departure.0) as f32 / 60.0;
    let weekend = c.env.weekend();
    let weekday = if weekend { 0.2 } else { 1.0 };
    let cold = ((2.0 - c.env.feels_like()) / 10.0).clamp(0.0, 1.0);
    let bells = during(hour, 6.5, 8.5).max(during(hour, 14.5, 16.5));
    let serves_airport = c.plan.stops.iter().any(|s| named(s, AIRPORT));
    for (p, w) in &mut list {
        if let Some(r) = c.character {
            *w *= r.mix.purposes.get(p).copied().unwrap_or(1.0);
        }
        *w *= match p {
            Purpose::School if weekend || !c.env.school_day => 0.0,
            Purpose::School => bells * if near(SCHOOLS) { 3.0 } else { 1.0 },
            Purpose::College => weekday * if near(COLLEGES) { 4.0 } else { 1.0 },
            Purpose::Medical => weekday * if near(HOSPITALS) { 4.0 } else { 1.0 },
            Purpose::WorkCommute if weekend => 0.5,
            Purpose::Leisure | Purpose::Shopping if weekend => 1.8,
            Purpose::JobInterview if weekend => 0.0,
            Purpose::Worship => {
                if c.env.weekday == 6 {
                    30.0 * during(hour, 8.0, 12.5)
                } else {
                    0.3
                }
            }
            Purpose::Sightseeing if near(SIGHTS) => 2.5,
            // Riders who come aboard to rest stay for most of the line.
            Purpose::Shelter => (1.0 + cold) * (ride / 25.0).clamp(0.05, 2.0),
            // Shifts at the airport start early, in the afternoon, and late.
            Purpose::AirportWork => {
                0.7 + 1.6
                    * during(hour, 2.5, 5.0)
                        .max(during(hour, 12.5, 14.0))
                        .max(during(hour, 20.5, 23.0))
            }
            _ => 1.0,
        };
        for d in [c.draw(to), c.draw(from)].into_iter().flatten() {
            if d.draws(*p) {
                *w *= 2.2;
            }
        }
        // Whoever rides to or from the airport stop has business there.
        let (arrives, departs) = (named(to, AIRPORT), named(from, AIRPORT));
        if arrives || departs {
            *w *= match p {
                Purpose::AirportWork => 1.0,
                Purpose::AirportDeparture if arrives => 1.0,
                Purpose::AirportArrival if departs => 1.0,
                Purpose::NightShift | Purpose::WorkCommute => 0.1,
                _ => 0.0,
            };
        } else if serves_airport
            && matches!(
                p,
                Purpose::AirportWork | Purpose::AirportDeparture | Purpose::AirportArrival
            )
        {
            // Air travelers on this trip ride to or from the airport stop.
            *w = 0.0;
        }
    }
    weighted(rng, &list)
}

fn age(rng: &mut Pcg32, purpose: Purpose, c: &Context) -> u8 {
    let k = |key: &str| {
        c.character
            .and_then(|r| r.mix.ages.get(key))
            .copied()
            .unwrap_or(1.0)
    };
    let (young, older, teen) = (k("young-adult"), k("older"), k("teen"));
    let adult = |rng: &mut Pcg32| {
        let band = [
            (18, 13.0 * young),
            (25, 24.0),
            (35, 19.0),
            (45, 17.0),
            (55, 17.0),
            (65, 7.0 * older),
            (75, 3.0 * older),
        ];
        let from = weighted(rng, &band);
        from + rng.random_range(0..if from == 18 { 7 } else { 10 })
    };
    match purpose {
        Purpose::School => rng.random_range(12..19),
        Purpose::College => *[18, 19, 19, 20, 20, 21, 21, 22, 23, 25, 28, 34, 41]
            .choose(rng)
            .unwrap_or(&20),
        Purpose::WorkCommute
        | Purpose::NightShift
        | Purpose::AirportWork
        | Purpose::JobInterview => loop {
            let a = adult(rng);
            if a < 72 {
                return a;
            }
        },
        Purpose::Medical | Purpose::Worship if chance(rng, 0.4) => rng.random_range(60..89),
        Purpose::Leisure | Purpose::Shopping | Purpose::Visiting if chance(rng, 0.12 * teen) => {
            rng.random_range(14..18)
        }
        _ => adult(rng),
    }
}

/// Shares of RTD's 2026 bus survey.
const HERITAGE: [(Heritage, f32); 9] = [
    (Heritage::European, 54.0),
    (Heritage::Latino, 18.0),
    (Heritage::Black, 14.0),
    (Heritage::EastAfrican, 3.0),
    (Heritage::EastAsian, 3.0),
    (Heritage::Vietnamese, 1.5),
    (Heritage::SouthAsian, 2.5),
    (Heritage::MiddleEastern, 1.5),
    (Heritage::Native, 2.5),
];

fn heritage(rng: &mut Pcg32, c: &Context) -> Heritage {
    let mut list = HERITAGE;
    if let Some(r) = c.character {
        for (h, w) in &mut list {
            // Riders who speak a language at home exceed those most at ease in
            // the language by about two to one.
            let share = match h {
                Heritage::Latino => r.languages.get(&Language::Spanish),
                Heritage::Vietnamese => r.languages.get(&Language::Vietnamese),
                Heritage::EastAfrican => r.languages.get(&Language::Amharic),
                Heritage::EastAsian => r.languages.get(&Language::Chinese),
                Heritage::SouthAsian => r.languages.get(&Language::Nepali),
                Heritage::MiddleEastern => r.languages.get(&Language::Arabic),
                _ => None,
            };
            if let Some(s) = share {
                *w = 200.0 * s;
            }
        }
    }
    weighted(rng, &list)
}

fn languages(rng: &mut Pcg32, h: Heritage, age: u8) -> (Vec<Language>, f32) {
    // Chance that the family's language comes first.
    let (other, first) = match h {
        Heritage::Latino => (Language::Spanish, 0.42),
        Heritage::EastAfrican => {
            let l = [(Language::Amharic, 0.7), (Language::Somali, 0.3)];
            (weighted(rng, &l), 0.6)
        }
        Heritage::EastAsian => {
            let l = [(Language::Chinese, 0.65), (Language::Korean, 0.35)];
            (weighted(rng, &l), 0.5)
        }
        Heritage::Vietnamese => (Language::Vietnamese, 0.6),
        Heritage::SouthAsian => (Language::Nepali, 0.45),
        Heritage::MiddleEastern => (Language::Arabic, 0.5),
        Heritage::European if chance(rng, 0.03) => (Language::Russian, 0.8),
        Heritage::Black if chance(rng, 0.02) => (Language::French, 0.8),
        _ => return (vec![Language::English], 1.0),
    };
    let young = if age < 20 { 0.4 } else { 1.0 };
    if chance(rng, first * young) {
        let english = rng.random_range(0.1..0.95);
        if english < 0.15 {
            (vec![other], english)
        } else {
            (vec![other, Language::English], english)
        }
    } else if chance(rng, 0.5) {
        (vec![Language::English, other], 1.0)
    } else {
        (vec![Language::English], 1.0)
    }
}

fn mobility(rng: &mut Pcg32, age: u8, c: &Context) -> Mobility {
    let on_route = |key: &str| {
        let known = c.character.filter(|r| !r.mix.mobility.is_empty());
        match known {
            Some(r) => r.mix.mobility.get(key).copied().unwrap_or(1.0),
            None => c.situation(SituationKind::RampBoarding),
        }
    };
    let k = c.rates.mobility_aids
        * match age {
            0..40 => 0.4,
            40..65 => 1.0,
            65..75 => 2.4,
            _ => 5.0,
        };
    // In percent.  Wheelchairs and scooters together average 0.3 percent of
    // boardings, like ramp deployments on New York's local buses.
    let list = [
        (
            Mobility::ManualWheelchair,
            0.12 * k * on_route("manual-wheelchair"),
        ),
        (
            Mobility::PowerWheelchair,
            0.11 * k * on_route("power-wheelchair"),
        ),
        (Mobility::Scooter, 0.04 * k * on_route("scooter")),
        (Mobility::Walker, 0.7 * k * on_route("walker")),
        (Mobility::Cane, 2.2 * k * on_route("cane")),
        (Mobility::Crutches, 0.35 * c.rates.mobility_aids),
    ];
    let aided: f32 = list.iter().map(|l| l.1).sum();
    let mut all = list.to_vec();
    all.push((Mobility::Unaided, (100.0 - aided).max(1.0)));
    weighted(rng, &all)
}

fn look(
    rng: &mut Pcg32,
    h: Heritage,
    g: Gender,
    age: u8,
    outfit: Outfit,
    feels: f32,
    unhoused: bool,
) -> Look {
    let tones = match h {
        Heritage::European => 1..5,
        Heritage::Latino => 3..7,
        Heritage::Black => 6..11,
        Heritage::EastAfrican => 7..10,
        Heritage::EastAsian | Heritage::Vietnamese => 2..6,
        Heritage::SouthAsian => 4..9,
        Heritage::MiddleEastern => 3..7,
        Heritage::Native => 4..7,
    };
    let woman = g == Gender::Woman;
    let hair = if h == Heritage::Black || h == Heritage::EastAfrican {
        let long = if woman { 1.0 } else { 0.3 };
        weighted(
            rng,
            &[
                (Hair::Coily, 1.0),
                (Hair::Buzzed, if woman { 0.15 } else { 1.4 }),
                (Hair::Braids, 1.2 * long),
                (Hair::Locs, 0.4),
                (Hair::Bun, 0.7 * long),
                (Hair::Curly, 0.4),
                (Hair::Bald, if woman { 0.02 } else { 0.3 }),
            ],
        )
    } else if woman {
        weighted(
            rng,
            &[
                (Hair::Long, if age < 55 { 1.2 } else { 0.3 }),
                (Hair::Medium, 1.0),
                (Hair::Ponytail, if age < 55 { 0.8 } else { 0.2 }),
                (Hair::Bun, 0.5),
                (Hair::Short, if age < 55 { 0.3 } else { 1.2 }),
                (Hair::Curly, 0.4),
            ],
        )
    } else {
        weighted(
            rng,
            &[
                (Hair::Short, 1.6),
                (Hair::Buzzed, 0.5),
                (Hair::Medium, 0.5),
                (Hair::Curly, 0.3),
                (Hair::Ponytail, 0.12),
                (Hair::Bald, if age > 45 { 0.5 } else { 0.05 }),
            ],
        )
    };
    let hair_color = if age > 48 && chance(rng, (f32::from(age) - 45.0) / 35.0) {
        if age > 72 && chance(rng, 0.5) {
            HairColor::White
        } else {
            HairColor::Gray
        }
    } else if age < 35 && chance(rng, 0.05) {
        *[
            HairColor::Dyed([70, 120, 200]),
            HairColor::Dyed([190, 60, 120]),
            HairColor::Dyed([60, 150, 110]),
        ]
        .choose(rng)
        .unwrap_or(&HairColor::Black)
    } else if h == Heritage::European {
        weighted(
            rng,
            &[
                (HairColor::Brown, 1.0),
                (HairColor::DarkBrown, 0.8),
                (HairColor::Blond, 0.7),
                (HairColor::Red, 0.12),
                (HairColor::Black, 0.15),
            ],
        )
    } else {
        weighted(rng, &[(HairColor::Black, 1.0), (HairColor::DarkBrown, 0.6)])
    };
    let warmth = ((22.0 - feels) / 26.0).clamp(0.0, 1.0);
    let headwear = match (outfit, h) {
        (Outfit::HighVisibility, _) if chance(rng, 0.08) => Headwear::HardHat,
        (_, Heritage::MiddleEastern | Heritage::EastAfrican)
            if woman && age > 12 && chance(rng, 0.45) =>
        {
            Headwear::Hijab
        }
        (_, Heritage::SouthAsian) if g == Gender::Man && chance(rng, 0.06) => Headwear::Turban,
        (_, Heritage::Black) if woman && chance(rng, 0.08) => Headwear::Headwrap,
        _ if warmth > 0.6 && chance(rng, 0.65) => Headwear::Beanie,
        _ if chance(rng, 0.14) => Headwear::Cap,
        _ if warmth < 0.05 && age > 50 && chance(rng, 0.15) => Headwear::SunHat,
        _ if chance(rng, 0.008) => Headwear::CowboyHat,
        _ => Headwear::None,
    };
    let palette: &[[u8; 3]] = match outfit {
        Outfit::HighVisibility => &[[210, 230, 40], [240, 120, 30]],
        Outfit::Scrubs => &[[40, 90, 130], [30, 110, 110], [90, 60, 120], [50, 50, 60]],
        Outfit::Suit | Outfit::Office => {
            &[[40, 44, 58], [70, 74, 80], [120, 110, 95], [60, 80, 110]]
        }
        Outfit::TeamJersey => &[[51, 0, 111], [12, 35, 64], [251, 79, 20], [111, 38, 61]],
        _ => &[
            [45, 50, 60],
            [90, 95, 100],
            [110, 60, 50],
            [50, 80, 60],
            [60, 85, 125],
            [150, 130, 95],
            [130, 45, 55],
            [35, 35, 38],
            [180, 175, 165],
        ],
    };
    let bottoms = [
        [35, 45, 70],
        [40, 40, 44],
        [85, 78, 62],
        [70, 90, 120],
        [25, 25, 28],
    ];
    let pick = |rng: &mut Pcg32, p: &[[u8; 3]]| *p.choose(rng).unwrap_or(&[60, 60, 60]);
    Look {
        skin_tone: rng.random_range(tones),
        hair,
        hair_color,
        facial_hair: if g == Gender::Man && age > 17 {
            weighted(
                rng,
                &[
                    (FacialHair::None, 1.0),
                    (FacialHair::Stubble, 0.6),
                    (FacialHair::Beard, 0.6),
                    (FacialHair::Mustache, 0.2),
                ],
            )
        } else {
            FacialHair::None
        },
        glasses: chance(rng, if age > 45 { 0.55 } else { 0.25 }),
        headwear,
        outfit,
        footwear: Footwear::Shoes,
        warmth: (warmth + rng.random_range(-0.12..0.12)).clamp(0.0, 1.0),
        colors: [
            pick(rng, palette),
            pick(rng, &bottoms),
            pick(
                rng,
                &[
                    [200, 60, 50],
                    [230, 230, 225],
                    [60, 110, 170],
                    [220, 170, 60],
                ],
            ),
        ],
        wear: if unhoused {
            rng.random_range(0.3..0.9)
        } else {
            rng.random_range(0.0..0.5)
        },
        headphones: chance(rng, if age < 40 { 0.4 } else { 0.12 }),
        face_mask: chance(rng, 0.04),
        seed: rng.random(),
    }
}

fn occupation(rng: &mut Pcg32, purpose: Purpose, age: u8) -> Occupation {
    match purpose {
        Purpose::School | Purpose::College => Occupation::Student,
        Purpose::AirportWork => Occupation::Airport,
        Purpose::JobInterview => Occupation::LookingForWork,
        Purpose::NightShift => weighted(
            rng,
            &[
                (Occupation::Cleaning, 1.0),
                (Occupation::Security, 0.8),
                (Occupation::Healthcare, 1.0),
                (Occupation::Food, 1.4),
                (Occupation::Warehouse, 1.0),
            ],
        ),
        _ if age < 18 => Occupation::Student,
        _ if age >= 67 && purpose != Purpose::WorkCommute => Occupation::Retired,
        _ => weighted(
            rng,
            &[
                (Occupation::Office, 2.4),
                (Occupation::Healthcare, 1.0),
                (Occupation::Food, 1.3),
                (Occupation::Retail, 1.1),
                (Occupation::Construction, 0.8),
                (Occupation::Cleaning, 0.6),
                (Occupation::Security, 0.3),
                (Occupation::Warehouse, 0.6),
                (Occupation::Education, 0.6),
                (Occupation::Other, 0.8),
                (
                    Occupation::LookingForWork,
                    if purpose == Purpose::WorkCommute {
                        0.0
                    } else {
                        0.4
                    },
                ),
                (
                    Occupation::HomeOrCare,
                    if purpose == Purpose::WorkCommute {
                        0.0
                    } else {
                        0.4
                    },
                ),
            ],
        ),
    }
}

fn footwear(rng: &mut Pcg32, belongings: &[Item], outfit: Outfit, feels: f32) -> Footwear {
    let has = |i: &Item| belongings.contains(i);
    if has(&Item::Skis) && chance(rng, 0.7) {
        Footwear::SkiBoots
    } else if has(&Item::Snowboard) && chance(rng, 0.85) {
        Footwear::SnowboardBoots
    } else if outfit == Outfit::HighVisibility {
        Footwear::WorkBoots
    } else if feels < 0.0 && chance(rng, 0.5) {
        Footwear::WinterBoots
    } else {
        Footwear::Shoes
    }
}

fn outfit(
    rng: &mut Pcg32,
    purpose: Purpose,
    job: Occupation,
    unhoused: bool,
    cold: bool,
) -> Outfit {
    if unhoused {
        return if cold {
            Outfit::Layered
        } else {
            Outfit::Casual
        };
    }
    match purpose {
        Purpose::WorkCommute | Purpose::NightShift | Purpose::AirportWork => match job {
            Occupation::Office if chance(rng, 0.15) => Outfit::Suit,
            Occupation::Office | Occupation::Education => Outfit::Office,
            Occupation::Healthcare => Outfit::Scrubs,
            // Most change at the site.
            Occupation::Construction if chance(rng, 0.35) => Outfit::HighVisibility,
            Occupation::Food => Outfit::Kitchen,
            Occupation::Retail => Outfit::Retail,
            Occupation::Security => Outfit::Security,
            Occupation::Airport if chance(rng, 0.2) => Outfit::HighVisibility,
            _ => Outfit::Casual,
        },
        Purpose::School => Outfit::SchoolClothes,
        Purpose::JobInterview | Purpose::Worship => Outfit::Dressy,
        Purpose::SportsEvent if chance(rng, 0.7) => Outfit::TeamJersey,
        Purpose::Sightseeing => Outfit::Outdoor,
        Purpose::Leisure if chance(rng, 0.2) => Outfit::Dressy,
        _ if chance(rng, 0.12) => Outfit::Athletic,
        _ if chance(rng, 0.15) => Outfit::Outdoor,
        _ => Outfit::Casual,
    }
}

fn belongings(
    rng: &mut Pcg32,
    purpose: Purpose,
    age: u8,
    c: &Context,
    unhoused: bool,
) -> Vec<Item> {
    let mut items = Vec::new();
    if chance(rng, if unhoused { 0.6 } else { 0.95 }) {
        items.push(Item::Phone);
    }
    // Riders on the way home carry what they bought.
    let homeward = chance(
        rng,
        if c.time % 86_400.0 > 13.0 * 3600.0 {
            0.7
        } else {
            0.35
        },
    );
    match purpose {
        Purpose::School | Purpose::College => items.push(Item::Backpack),
        Purpose::Groceries if homeward && c.carries(&Item::FoldingCart) > 0.2 => {
            items.push(if chance(rng, 0.3) {
                Item::FoldingCart
            } else {
                Item::GroceryBags {
                    count: rng.random_range(1..5),
                }
            })
        }
        Purpose::Shopping if homeward => items.push(Item::ToteBag),
        // Luggage is also common on the way to an airport connection.
        Purpose::Visiting if chance(rng, 0.03 * c.carries(&Item::Suitcase { large: false })) => {
            items.push(Item::Suitcase { large: false });
        }
        Purpose::AirportDeparture | Purpose::AirportArrival => {
            items.push(Item::Suitcase {
                large: chance(rng, 0.55),
            });
            if chance(rng, 0.5) {
                items.push(Item::Backpack);
            }
        }
        Purpose::SportsEvent if chance(rng, 0.1) => items.push(Item::TeamFlag),
        Purpose::Visiting if chance(rng, 0.05) => items.push(Item::Flowers),
        Purpose::Visiting if chance(rng, 0.03) => items.push(Item::PetCarrier),
        Purpose::WorkCommute | Purpose::NightShift
            if chance(rng, 0.12 * c.carries(&Item::ToolBag)) =>
        {
            items.push(Item::ToolBag)
        }
        Purpose::WorkCommute if chance(rng, 0.2 * c.carries(&Item::Laptop)) => {
            items.push(Item::Laptop)
        }
        _ if c.skiing()
            && purpose == Purpose::Leisure
            && chance(rng, 0.88 * c.situation(SituationKind::SkiGear)) =>
        {
            items.push(if age < 35 && chance(rng, 0.4) {
                Item::Snowboard
            } else {
                Item::Skis
            });
        }
        _ => {}
    }
    if unhoused {
        items.push(Item::LargeBags {
            count: rng.random_range(1..4),
        });
        if chance(rng, 0.35) {
            items.push(Item::Bedroll);
        }
    }
    if items.len() < 3 && chance(rng, 0.45) {
        items.push(if chance(rng, 0.55) {
            Item::Backpack
        } else {
            Item::Handbag
        });
    }
    if c.time % 86_400.0 < 10.0 * 3600.0
        && age > 15
        && chance(rng, 0.14 * c.carries(&Item::CoffeeCup))
    {
        items.push(Item::CoffeeCup);
    }
    if chance(rng, 0.06 * c.carries(&Item::Book)) {
        items.push(Item::Book);
    }
    if c.env.precipitation > 0.2 && !c.env.snowing && chance(rng, 0.3) {
        items.push(Item::Umbrella);
    }
    if age < 30 && chance(rng, 0.02 * c.carries(&Item::Skateboard)) {
        items.push(Item::Skateboard);
    }
    items
}

fn fare(
    rng: &mut Pcg32,
    c: &Context,
    age: u8,
    discount: bool,
    purpose: Purpose,
    familiarity: f32,
) -> Fare {
    let mut f = Fare {
        product: FareProduct::NotRequired,
        media: FareMedia::None,
        valid: true,
        cash: 0,
        credit: 0,
        riders: 1,
    };
    if c.plan.fare_free {
        return f;
    }
    if age < 20 {
        f.product = FareProduct::ZeroFareYouth;
        f.media = if chance(rng, 0.6) {
            FareMedia::FlashPass
        } else {
            FareMedia::None
        };
        return f;
    }
    let short = c.situation(SituationKind::ShortFare);
    if chance(rng, 0.012 * short) {
        f.product = FareProduct::Unpaid;
        f.valid = false;
        return f;
    }
    let airport = matches!(purpose, Purpose::AirportDeparture | Purpose::AirportArrival);
    let regular = familiarity > 0.55;
    f.product = if airport && !discount {
        FareProduct::AirportDay
    } else {
        weighted(
            rng,
            &[
                (
                    if discount {
                        FareProduct::ThreeHourDiscount
                    } else {
                        FareProduct::ThreeHour
                    },
                    if regular { 22.0 } else { 55.0 },
                ),
                (
                    if discount {
                        FareProduct::MonthlyDiscount
                    } else {
                        FareProduct::Monthly
                    },
                    if regular { 28.0 } else { 3.0 },
                ),
                (
                    if discount {
                        FareProduct::DayDiscount
                    } else {
                        FareProduct::Day
                    },
                    6.0,
                ),
                (
                    FareProduct::EcoPass,
                    if matches!(purpose, Purpose::WorkCommute | Purpose::AirportWork) {
                        22.0
                    } else {
                        4.0
                    },
                ),
                (
                    FareProduct::CollegePass,
                    if purpose == Purpose::College {
                        90.0
                    } else {
                        0.0
                    },
                ),
                (FareProduct::Transfer, 16.0),
                (FareProduct::ActiveMilitary, 0.4),
            ],
        )
    };
    let single = matches!(
        f.product,
        FareProduct::ThreeHour | FareProduct::Day | FareProduct::AirportDay
    );
    let by_ride = matches!(
        f.product,
        FareProduct::ThreeHour | FareProduct::ThreeHourDiscount
    );
    f.media = match f.product {
        FareProduct::ActiveMilitary => FareMedia::FlashPass,
        FareProduct::EcoPass | FareProduct::CollegePass => FareMedia::MyRideCard,
        _ => weighted(
            rng,
            &[
                (
                    FareMedia::Cash,
                    match f.product {
                        FareProduct::ThreeHour | FareProduct::ThreeHourDiscount => 30.0,
                        // Assumed: most buy day passes ahead, at a machine or
                        // in the app.
                        FareProduct::Day | FareProduct::DayDiscount => 12.0,
                        FareProduct::AirportDay => 10.0,
                        _ => 0.0,
                    },
                ),
                (FareMedia::TicketBook, if by_ride { 4.0 } else { 0.0 }),
                (FareMedia::Coupon, if by_ride { 0.6 } else { 0.0 }),
                (FareMedia::PaperTicket, 14.0),
                (FareMedia::MyRideCard, 26.0),
                (FareMedia::MyRideApp, if age < 60 { 26.0 } else { 9.0 }),
                (FareMedia::ContactlessCard, if single { 6.0 } else { 0.0 }),
                (
                    FareMedia::PhoneWallet,
                    if single && age <= 60 { 9.0 } else { 0.0 },
                ),
            ],
        ),
    };
    if f.media == FareMedia::Cash {
        if f.product == FareProduct::AirportDay && chance(rng, 0.25) {
            f.credit = if chance(rng, 0.8) { 275 } else { 550 };
        }
        let due = f.due();
        f.valid = !chance(rng, 0.03 * short);
        // RTD's fareboxes give no change.
        f.cash = if f.valid {
            due + *[0, 0, 0, 25, 15].choose(rng).unwrap_or(&0)
        } else {
            due - *[25, 50, 75, 100].choose(rng).unwrap_or(&50)
        };
    } else if !matches!(f.media, FareMedia::TicketBook | FareMedia::Coupon) {
        f.valid = !chance(rng, 0.02);
    }
    f
}

fn personality(rng: &mut Pcg32) -> Personality {
    Personality {
        patience: bell(rng),
        sociability: bell(rng),
        kindness: 0.25 + 0.75 * bell(rng),
        worry: bell(rng),
        assertiveness: bell(rng),
        attention: 0.2 + 0.8 * bell(rng),
        humor: bell(rng),
    }
}

fn body(rng: &mut Pcg32, g: Gender, age: u8, mobility: Mobility, pregnant: bool) -> Body {
    let spread = bell(rng) - 0.5;
    let grown = match g {
        Gender::Woman => 1.62,
        Gender::Man => 1.76,
        Gender::Nonbinary => 1.69,
    } + 0.32 * spread;
    let height = if age < 17 {
        grown * (0.47 + 0.53 * f32::from(age) / 17.0)
    } else {
        grown
    };
    let bmi = if age < 14 {
        17.0
    } else {
        21.0 + 14.0 * bell(rng)
    };
    let pace = match mobility {
        Mobility::PowerWheelchair | Mobility::Scooter => 1.5,
        Mobility::ManualWheelchair => 1.1,
        Mobility::Walker => 0.6,
        Mobility::Cane | Mobility::Crutches => 0.8,
        Mobility::Unaided => match age {
            0..6 => 0.9,
            6..65 => 1.35,
            65..75 => 1.15,
            _ => 0.9,
        },
    };
    Body {
        height,
        mass: bmi * height * height + if pregnant { 9.0 } else { 0.0 },
        pace: pace * rng.random_range(0.88..1.12) * if pregnant { 0.85 } else { 1.0 },
    }
}

struct Draft {
    purpose: Purpose,
    age: u8,
    heritage: Heritage,
    family_name: Option<String>,
}

fn person(rng: &mut Pcg32, c: &Context, d: Draft) -> Person {
    let Draft {
        purpose,
        age,
        heritage,
        family_name,
    } = d;
    let gender = weighted(
        rng,
        &[
            (Gender::Woman, 47.0),
            (Gender::Man, 51.0),
            (Gender::Nonbinary, 2.0),
        ],
    );
    let (mut languages, english) = languages(rng, heritage, age);
    let hour = hour_of(c.time) as f32;
    let feels = c.env.feels_like();
    let mobility = mobility(rng, age, c);
    // Percent, from the prevalence of each disability by age, reduced to match
    // the 8 percent of RTD riders whose disability prevents driving.
    let k = if age >= 65 { 3.0 } else { 1.0 };
    let vision = weighted(
        rng,
        &[
            (Vision::Typical, 100.0),
            (Vision::Low { white_cane: true }, 0.25 * k),
            (Vision::Low { white_cane: false }, 0.8 * k),
            (
                Vision::Blind {
                    guide: Guide::WhiteCane,
                },
                0.25 * k,
            ),
            (Vision::Blind { guide: Guide::Dog }, 0.07 * k),
        ],
    );
    let hearing = weighted(
        rng,
        &[
            (Hearing::Typical, 100.0),
            (Hearing::HardOfHearing { aids: true }, 1.2 * k),
            (Hearing::HardOfHearing { aids: false }, 1.2 * k),
            (Hearing::Deaf, 0.35),
        ],
    );
    if hearing == Hearing::Deaf {
        languages.insert(0, Language::AmericanSign);
    }
    let cognition = weighted(
        rng,
        &[
            (None, 100.0),
            (Some(Cognition::Intellectual), 1.0),
            (Some(Cognition::Autism), 1.2),
            (
                Some(Cognition::MemoryLoss),
                if age >= 70 { 2.5 } else { 0.0 },
            ),
            (Some(Cognition::BrainInjury), 0.4),
        ],
    );
    let pregnant = gender == Gender::Woman && (19..44).contains(&age) && chance(rng, 0.03);
    let unhoused = age > 17 && (purpose == Purpose::Shelter || chance(rng, 0.012));
    let job = occupation(rng, purpose, age);
    let outfit = outfit(rng, purpose, job, unhoused, feels < 8.0);
    let regulars = c.character.map_or(1.0, |r| r.regulars);
    let familiarity = match purpose {
        Purpose::WorkCommute
        | Purpose::NightShift
        | Purpose::School
        | Purpose::College
        | Purpose::AirportWork => {
            if chance(rng, 0.06) {
                0.1
            } else {
                0.6 + 0.4 * bell(rng) * regulars.min(1.5)
            }
        }
        Purpose::Sightseeing | Purpose::AirportArrival => 0.35 * bell(rng),
        Purpose::AirportDeparture | Purpose::JobInterview | Purpose::SportsEvent => 0.8 * bell(rng),
        _ => (0.2 + 0.8 * bell(rng) * regulars).min(1.0),
    }
    .min(1.0);
    let night_out = matches!(purpose, Purpose::Leisure | Purpose::SportsEvent)
        && during(hour, 21.0, 27.0).max(during(hour, 0.0, 2.0)) > 0.5;
    let night = if hour > 20.0 || hour < 3.0 { 2.0 } else { 0.7 };
    let intoxicated = age >= 21
        && chance(
            rng,
            0.001
                * c.rates.incidents
                * c.situation(SituationKind::IntoxicatedRider)
                * if night_out { 20.0 } else { night },
        );
    let crisis = 0.000_15 * c.rates.incidents * c.situation(SituationKind::MentalHealthCrisis);
    let skied = c.skiing() && named(c.origin, &["Eldora"]);
    let worked = skied
        || matches!(
            purpose,
            Purpose::WorkCommute | Purpose::NightShift | Purpose::AirportWork
        ) && hour > 15.0;
    let condition = Condition {
        unhoused,
        intoxication: if intoxicated {
            rng.random_range(0.3..0.9)
        } else {
            0.0
        },
        distress: if age > 13 && chance(rng, crisis) {
            rng.random_range(0.4..0.95)
        } else {
            0.0
        },
        fatigue: (0.55 * bell(rng)
            + if worked { 0.25 } else { 0.0 }
            + if !(5.5..22.0).contains(&hour) {
                0.2
            } else {
                0.0
            })
        .min(1.0),
        pain: if chance(rng, if age > 55 { 0.25 } else { 0.07 }) || mobility == Mobility::Crutches {
            rng.random_range(0.2..0.7)
        } else {
            0.0
        },
        hunger: 0.8
            * bell(rng)
            * if (11.0..13.0).contains(&hour) || (17.0..19.5).contains(&hour) {
                1.3
            } else {
                0.8
            },
        unwell: chance(rng, 1.5e-5 * c.rates.incidents),
    };
    let discount = age >= 65
        || mobility != Mobility::Unaided
        || vision != Vision::Typical
        || cognition.is_some()
        || unhoused
        || chance(rng, 0.12);
    let wheeled = matches!(
        mobility,
        Mobility::ManualWheelchair | Mobility::PowerWheelchair | Mobility::Scooter
    );
    let given = names::given(heritage, gender, age)
        .choose(rng)
        .copied()
        .unwrap_or("Sam");
    let family = names::family(heritage)
        .choose(rng)
        .copied()
        .unwrap_or("Reed");
    let mut belongings = belongings(rng, purpose, age, c, unhoused);
    if age > 17 && !matches!(vision, Vision::Blind { .. }) {
        // Assumed: no count of animals aboard is public.
        let dog = weighted(
            rng,
            &[
                (None, 100.0),
                (Some(Dog::Service), 0.2 * c.rates.mobility_aids),
                (Some(Dog::Pet), 0.1),
            ],
        );
        belongings.extend(dog.map(Item::Dog));
    }
    let mut look = look(rng, heritage, gender, age, outfit, feels, unhoused);
    look.footwear = footwear(rng, &belongings, outfit, feels);
    if c.skiing() && purpose == Purpose::Leisure {
        look.outfit = Outfit::Outdoor;
        look.warmth = look.warmth.max(0.75);
    }
    Person {
        given_name: given.to_owned(),
        family_name: family_name.unwrap_or_else(|| family.to_owned()),
        age,
        gender,
        body: body(rng, gender, age, mobility, pregnant),
        look,
        languages,
        english,
        purpose,
        occupation: job,
        fare: fare(rng, c, age, discount, purpose, familiarity),
        familiarity,
        mobility,
        vision,
        hearing,
        cognition,
        pregnant,
        belongings,
        personality: personality(rng),
        condition,
        securement: if wheeled {
            weighted(
                rng,
                &[
                    (SecurementPreference::Straps, 0.45),
                    (SecurementPreference::RearFacing, 0.2),
                    (SecurementPreference::Decline, 0.35),
                ],
            )
        } else {
            SecurementPreference::NotApplicable
        },
    }
}

/// Draws a resident who shops by the SeniorShopper bus.  Ages and shares are
/// assumed.
pub(crate) fn neighbor(rng: &mut Pcg32, c: &Context) -> Person {
    let age = weighted(rng, &[(55, 1.0), (65, 4.0), (75, 5.0), (85, 2.0)]) + rng.random_range(0..9);
    let mut p = loop {
        let heritage = heritage(rng, c);
        let draft = Draft {
            purpose: Purpose::Groceries,
            age,
            heritage,
            family_name: None,
        };
        let p = person(rng, c, draft);
        if !p.condition.unhoused {
            break p;
        }
    };
    p.familiarity = 0.65 + 0.35 * p.familiarity;
    p.personality.sociability = 0.35 + 0.65 * p.personality.sociability;
    p.belongings
        .retain(|i| !matches!(i, Item::GroceryBags { .. } | Item::Backpack));
    let steady = matches!(p.mobility, Mobility::Unaided | Mobility::Cane);
    p.belongings.push(if steady && chance(rng, 0.4) {
        Item::FoldingCart
    } else {
        Item::ToteBag
    });
    p.belongings.dedup();
    // The fare covers the round trip.
    let f = &mut p.fare;
    f.product = match f.product {
        FareProduct::ThreeHour | FareProduct::ThreeHourDiscount | FareProduct::Transfer
            if matches!(f.media, FareMedia::TicketBook | FareMedia::Coupon) =>
        {
            f.product
        }
        FareProduct::ThreeHour => FareProduct::Day,
        FareProduct::ThreeHourDiscount | FareProduct::Transfer => FareProduct::DayDiscount,
        other => other,
    };
    if f.media == FareMedia::Cash && f.valid {
        f.cash = f.due();
    }
    p
}

/// Fills the bags and the cart, and trades a payment at the farebox for the
/// pass which the rider got.
pub(crate) fn shop(rng: &mut Pcg32, p: &mut Person) {
    let most = if p.mobility == Mobility::Unaided {
        4
    } else {
        3
    };
    if !p.has(|i| *i == Item::FoldingCart) {
        p.belongings.retain(|i| *i != Item::ToteBag);
        p.belongings.push(Item::GroceryBags {
            count: rng.random_range(1..=most),
        });
    } else if chance(rng, 0.3) {
        p.belongings.push(Item::GroceryBags { count: 1 });
    }
    let f = &mut p.fare;
    let farebox = matches!(
        f.media,
        FareMedia::Cash | FareMedia::TicketBook | FareMedia::Coupon
    );
    if farebox {
        f.media = FareMedia::PaperTicket;
        f.cash = 0;
    }
}

/// Draws a rider, with companions if at least `room` more riders fit.
pub(crate) fn party(rng: &mut Pcg32, c: &Context, room: usize) -> Party {
    let purpose = purpose(rng, c);
    let mut draft = Draft {
        purpose,
        age: age(rng, purpose, c),
        heritage: heritage(rng, c),
        family_name: None,
    };
    let social = matches!(
        purpose,
        Purpose::Leisure
            | Purpose::Visiting
            | Purpose::SportsEvent
            | Purpose::Sightseeing
            | Purpose::Shopping
            | Purpose::Worship
            | Purpose::AirportDeparture
            | Purpose::AirportArrival
    );
    let with_children = (22..50).contains(&draft.age)
        && !matches!(
            purpose,
            Purpose::NightShift | Purpose::JobInterview | Purpose::AirportWork | Purpose::Shelter
        )
        && chance(
            rng,
            if purpose == Purpose::WorkCommute {
                0.012
            } else {
                0.10
            },
        );
    let grandparent = draft.age >= 65 && chance(rng, 0.04);
    let heritage = draft.heritage;
    if with_children {
        draft.age = draft.age.max(24);
    }
    let mut leader = person(rng, c, draft);
    let wheeled = leader.wheeled();
    let mut companions = Vec::new();
    let mut add = |rng: &mut Pcg32, age: u8, family: Option<String>, leader: &Person| {
        if companions.len() < room {
            let mut p = person(
                rng,
                c,
                Draft {
                    purpose,
                    age,
                    heritage,
                    family_name: family,
                },
            );
            p.familiarity = leader.familiarity.min(p.familiarity);
            if age < 13 {
                p.condition = Condition {
                    fatigue: p.condition.fatigue,
                    hunger: p.condition.hunger,
                    ..Default::default()
                };
                p.belongings.retain(|i| matches!(i, Item::Backpack));
            }
            companions.push(p);
        }
    };
    if with_children || grandparent {
        let family = leader.family_name.clone();
        if with_children
            && !wheeled
            && !matches!(leader.mobility, Mobility::Walker | Mobility::Crutches)
            && chance(
                rng,
                0.45 * c.carries(&Item::Stroller {
                    child_age_months: 0,
                    needed: false,
                }),
            )
        {
            leader.belongings.push(Item::Stroller {
                child_age_months: rng.random_range(2..36),
                needed: chance(rng, 0.03 * c.rates.mobility_aids),
            });
        } else {
            let child = rng.random_range(3..12);
            add(rng, child, Some(family.clone()), &leader);
        }
        if chance(rng, 0.35) {
            let child = rng.random_range(3..15);
            add(rng, child, Some(family), &leader);
        }
    } else if social && chance(rng, 0.4) {
        let more = weighted(rng, &[(1, 7.0), (2, 2.0), (3, 1.0)]);
        for _ in 0..more {
            let near = leader
                .age
                .saturating_add_signed(rng.random_range(-6..7))
                .max(if leader.age < 18 { 13 } else { 18 });
            add(rng, near, None, &leader);
        }
    } else if purpose == Purpose::School && chance(rng, 0.35) {
        let near = leader
            .age
            .saturating_add_signed(rng.random_range(-1..2))
            .clamp(12, 18);
        add(rng, near, None, &leader);
    }
    let bikes = c.rates.bikes
        * c.carries(&Item::Bicycle { electric: false })
        * if c.env.precipitation > 0.1 || c.env.temperature < 2.0 {
            0.004
        } else {
            0.014
        };
    if !wheeled
        && companions.is_empty()
        && leader.mobility == Mobility::Unaided
        && (14..72).contains(&leader.age)
        && !leader.stroller()
        && !matches!(leader.vision, Vision::Blind { .. })
        && !leader.has(|i| {
            matches!(
                i,
                Item::Suitcase { .. } | Item::FoldingCart | Item::LargeBags { .. } | Item::Dog(_)
            )
        })
        && (c.plan.mode != Mode::Bus || c.plan.route != "FreeRide")
        && !c.skiing()
        && chance(rng, bikes)
    {
        leader.belongings.push(Item::Bicycle {
            electric: chance(rng, 0.2),
        });
        leader.look.headwear = Headwear::BikeHelmet;
    }
    crate::tickets::treat(rng, &mut leader, &mut companions);
    Party { leader, companions }
}
