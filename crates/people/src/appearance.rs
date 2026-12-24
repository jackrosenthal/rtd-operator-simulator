use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use rand_distr::StandardNormal;
use rand_pcg::Pcg32;
use rtd_passengers::{
    Body, FacialHair, Footwear, Gender, Hair, HairColor, Headwear, Item, Language, Look, Mobility,
    Occupation, Outfit, Person, Purpose,
};

/// Everything that decides how a person looks.  Equal appearances make equal
/// characters.
#[derive(Clone, Debug)]
pub struct Appearance {
    pub age: u8,
    pub gender: Gender,
    pub body: Body,
    pub look: Look,
    pub pregnant: bool,
    /// 0 to 1.
    pub fitness: f32,
    /// Shares of MakeHuman's three sets of facial features (African, Asian,
    /// and European); most people mix them.
    pub features: [f32; 3],
    pub clothes: Clothes,
    pub shoes: Shoes,
    /// Worn or carried on the body.  Things held in the hands are
    /// `Prop`s.
    pub backpack: bool,
}

/// Clothing beyond what `Outfit` tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Clothes {
    /// As `Look::outfit` says.
    Everyday,
    Ski,
    /// Airline or airport staff.
    Airport,
    /// RTD bus or train operator.
    Operator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shoes {
    Sneakers,
    DressShoes,
    Flats,
    WorkBoots,
    WinterBoots,
    SkiBoots,
    SnowboardBoots,
}

impl Shoes {
    /// Rigid boots, which change how the wearer walks.
    pub fn stiff(self) -> bool {
        matches!(self, Shoes::SkiBoots)
    }
}

/// People who are not riders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Anybody on a sidewalk.
    Pedestrian,
    /// In high school or college.
    Student,
    OfficeWorker,
    ConstructionWorker,
    Jogger,
    Cyclist,
    Skier,
    Traveler,
    Child,
    /// RTD bus or train operator.
    Operator,
    /// Uniformed officer.
    Security,
}

fn rng(seed: u64, stream: u64) -> Pcg32 {
    Pcg32::seed_from_u64(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ stream)
}

/// Mix of features, from the skin tone and home languages.  Tone alone says
/// little, so mixes stay wide.
fn features(rng: &mut Pcg32, tone: u8, languages: &[Language]) -> [f32; 3] {
    let t = f32::from(tone.clamp(1, 10));
    let mut w = [
        ((t - 5.0) / 3.0).clamp(0.05, 1.4),
        if (2.0..=6.5).contains(&t) { 0.35 } else { 0.08 },
        ((7.5 - t) / 4.0).clamp(0.12, 1.2),
    ];
    for l in languages {
        match l {
            Language::Vietnamese | Language::Chinese | Language::Korean => w = [0.02, 1.6, 0.1],
            Language::Amharic => w = [1.0, 0.05, 0.6],
            Language::Somali => w = [1.3, 0.05, 0.4],
            Language::Arabic => w = [0.25, 0.1, 1.0],
            Language::Russian => w = [0.03, 0.15, 1.2],
            Language::Nepali => w = [0.1, 0.7, 0.7],
            Language::Spanish => w = [0.2, 0.55, 0.7],
            _ => {}
        }
    }
    let w = w.map(|x: f32| (x * (rng.sample::<f32, _>(StandardNormal) * 0.55).exp()).powf(1.4));
    let sum: f32 = w.iter().sum();
    w.map(|x| x / sum)
}

fn shoes(rng: &mut Pcg32, look: &Look, age: u8) -> Shoes {
    match (look.footwear, look.outfit) {
        (Footwear::WorkBoots, _) => Shoes::WorkBoots,
        (Footwear::WinterBoots, _) => Shoes::WinterBoots,
        (Footwear::SkiBoots, _) => Shoes::SkiBoots,
        (Footwear::SnowboardBoots, _) => Shoes::SnowboardBoots,
        (_, Outfit::Suit) => Shoes::DressShoes,
        (_, Outfit::Office | Outfit::Dressy | Outfit::Security) => {
            if rng.random_bool(0.6) {
                Shoes::DressShoes
            } else {
                Shoes::Flats
            }
        }
        _ if age > 12 && rng.random_bool(0.10) => Shoes::WorkBoots,
        _ => Shoes::Sneakers,
    }
}

impl Appearance {
    pub fn of(p: &Person) -> Self {
        let mut r = rng(p.look.seed, 1);
        let ski = matches!(
            p.look.footwear,
            Footwear::SkiBoots | Footwear::SnowboardBoots
        ) || p.has(|i| matches!(i, Item::Skis | Item::Snowboard));
        let airport = p.occupation == Occupation::Airport
            || p.purpose == Purpose::AirportWork && r.random_bool(0.6);
        let clothes = if ski {
            Clothes::Ski
        } else if airport && p.look.outfit != Outfit::HighVisibility {
            Clothes::Airport
        } else {
            Clothes::Everyday
        };
        let shoes = shoes(&mut r, &p.look, p.age);
        let active = p.look.outfit == Outfit::Athletic || p.occupation == Occupation::Construction;
        Self {
            age: p.age,
            gender: p.gender,
            body: p.body,
            look: p.look.clone(),
            pregnant: p.pregnant,
            fitness: (r.random_range(0.0..0.7) + if active { 0.3 } else { 0.0 })
                * if p.mobility == Mobility::Unaided {
                    1.0
                } else {
                    0.7
                },
            features: features(&mut r, p.look.skin_tone, &p.languages),
            clothes,
            shoes,
            backpack: p.has(|i| matches!(i, Item::Backpack)),
        }
    }

    /// A plausible person of `kind`, the same for the same seed.  `warmth`
    /// runs from 0 (summer) to 1 (deep cold).
    pub fn seeded(seed: u64, kind: Kind, warmth: f32) -> Self {
        let mut r = rng(seed, 2 + kind as u64);
        let r = &mut r;
        let age: f32 = match kind {
            Kind::Child => r.random_range(6.0..13.0),
            Kind::Student => r.random_range(14.0..24.0),
            Kind::ConstructionWorker | Kind::Operator | Kind::Security => {
                r.random_range(23.0..64.0)
            }
            Kind::Jogger | Kind::Cyclist | Kind::Skier => r.random_range(18.0..62.0),
            Kind::OfficeWorker => r.random_range(23.0..66.0),
            Kind::Pedestrian | Kind::Traveler => {
                let a: f32 = r.random_range(0.0..1.0);
                if r.random_bool(0.16) {
                    r.random_range(65.0..88.0)
                } else {
                    16.0 + 48.0 * a.powf(1.25)
                }
            }
        };
        let gender = match (r.random_range(0..100), kind) {
            (0..2, _) => Gender::Nonbinary,
            (2..88, Kind::ConstructionWorker) | (2..52, _) => Gender::Man,
            _ => Gender::Woman,
        };
        let z: f32 = r.sample(StandardNormal);
        let adult = match gender {
            Gender::Man => 1.757 + 0.072 * z,
            Gender::Woman => 1.62 + 0.067 * z,
            Gender::Nonbinary => 1.69 + 0.08 * z,
        };
        let grown = (((age - 2.0) / 15.0).clamp(0.0, 1.0)).powf(0.85);
        let height =
            (0.87 + (adult - 0.87) * grown - (age - 50.0).max(0.0) * 0.0011).clamp(0.85, 2.05);
        let z: f32 = r.sample(StandardNormal);
        let base = 16.0 + 10.6 * ((age - 8.0) / 27.0).clamp(0.0, 1.0);
        let active = matches!(kind, Kind::Jogger | Kind::Cyclist | Kind::Skier);
        let bmi = (base * (0.17 * z).exp() * if active { 0.88 } else { 1.0 }).clamp(14.0, 45.0);
        let tone = *[1, 2, 2, 3, 3, 3, 4, 4, 5, 5, 6, 6, 7, 8, 9, 10]
            .choose(r)
            .unwrap();
        let clothes = match kind {
            Kind::Operator => Clothes::Operator,
            Kind::Skier => Clothes::Ski,
            _ => Clothes::Everyday,
        };
        let outfit = match kind {
            Kind::OfficeWorker => *[Outfit::Office, Outfit::Office, Outfit::Suit, Outfit::Dressy]
                .choose(r)
                .unwrap(),
            Kind::ConstructionWorker => Outfit::HighVisibility,
            Kind::Security => Outfit::Security,
            Kind::Jogger | Kind::Cyclist => Outfit::Athletic,
            Kind::Child => Outfit::SchoolClothes,
            Kind::Skier => Outfit::Outdoor,
            Kind::Student | Kind::Traveler | Kind::Pedestrian | Kind::Operator => *[
                Outfit::Casual,
                Outfit::Casual,
                Outfit::Casual,
                Outfit::Outdoor,
                Outfit::Athletic,
                Outfit::Office,
            ]
            .choose(r)
            .unwrap(),
        };
        let warmth = (warmth + r.random_range(-0.12..0.12)).clamp(0.0, 1.0);
        let headwear = match kind {
            Kind::ConstructionWorker if r.random_bool(0.3) => Headwear::HardHat,
            Kind::Cyclist => Headwear::BikeHelmet,
            _ if warmth > 0.7 && r.random_bool(0.5) => Headwear::Beanie,
            _ if r.random_bool(0.12) => Headwear::Cap,
            _ => Headwear::None,
        };
        let coiled = tone >= 7;
        let hair = match gender {
            Gender::Man if age > 45.0 && r.random_bool(0.3) => Hair::Bald,
            Gender::Man => *(if coiled {
                [
                    Hair::Buzzed,
                    Hair::Coily,
                    Hair::Short,
                    Hair::Locs,
                    Hair::Buzzed,
                ]
            } else {
                [
                    Hair::Short,
                    Hair::Short,
                    Hair::Buzzed,
                    Hair::Medium,
                    Hair::Curly,
                ]
            })
            .choose(r)
            .unwrap(),
            _ => *(if coiled {
                [
                    Hair::Coily,
                    Hair::Braids,
                    Hair::Bun,
                    Hair::Locs,
                    Hair::Curly,
                ]
            } else {
                [
                    Hair::Long,
                    Hair::Ponytail,
                    Hair::Medium,
                    Hair::Bun,
                    Hair::Curly,
                ]
            })
            .choose(r)
            .unwrap(),
        };
        let gray = ((age - 40.0) / 45.0).clamp(0.0, 1.0);
        let hair_color = if r.random::<f32>() < gray {
            if age > 70.0 {
                HairColor::White
            } else {
                HairColor::Gray
            }
        } else {
            *(if tone >= 6 {
                [
                    HairColor::Black,
                    HairColor::Black,
                    HairColor::DarkBrown,
                    HairColor::Black,
                ]
            } else {
                [
                    HairColor::DarkBrown,
                    HairColor::Brown,
                    HairColor::Blond,
                    HairColor::Red,
                ]
            })
            .choose(r)
            .unwrap()
        };
        let facial_hair = if gender == Gender::Man && age > 19.0 {
            *[
                FacialHair::None,
                FacialHair::None,
                FacialHair::Stubble,
                FacialHair::Beard,
                FacialHair::Mustache,
            ]
            .choose(r)
            .unwrap()
        } else {
            FacialHair::None
        };
        let look = Look {
            skin_tone: tone,
            hair,
            hair_color,
            facial_hair,
            glasses: r.random_bool(if age > 50.0 { 0.55 } else { 0.25 }),
            headwear,
            outfit,
            footwear: match kind {
                Kind::Skier if r.random_bool(0.25) => Footwear::SnowboardBoots,
                Kind::Skier => Footwear::SkiBoots,
                Kind::ConstructionWorker => Footwear::WorkBoots,
                Kind::Operator if r.random_bool(0.3) => Footwear::WorkBoots,
                _ if warmth > 0.75 && r.random_bool(0.6) => Footwear::WinterBoots,
                _ => Footwear::Shoes,
            },
            warmth,
            colors: [
                *TOPS.choose(r).unwrap(),
                *BOTTOMS.choose(r).unwrap(),
                *TOPS.choose(r).unwrap(),
            ],
            wear: r.random_range(0.0..0.5),
            headphones: r.random_bool(0.12),
            face_mask: r.random_bool(0.02),
            seed,
        };
        let shoes = shoes(r, &look, age as u8);
        Self {
            age: age as u8,
            gender,
            body: Body {
                height,
                mass: bmi * height * height,
                pace: 1.35 - (age - 60.0).max(0.0) * 0.011,
            },
            pregnant: false,
            fitness: if active {
                r.random_range(0.5..1.0)
            } else {
                r.random_range(0.0..0.7)
            },
            features: features(r, tone, &[]),
            clothes,
            shoes,
            backpack: match kind {
                Kind::Student => r.random_bool(0.8),
                Kind::Child => r.random_bool(0.7),
                Kind::Traveler => r.random_bool(0.4),
                _ => r.random_bool(0.15),
            },
            look,
        }
    }
}

const TOPS: &[[u8; 3]] = &[
    [32, 34, 40],
    [28, 40, 66],
    [92, 96, 102],
    [214, 210, 200],
    [118, 34, 36],
    [44, 74, 58],
    [148, 118, 82],
    [70, 96, 128],
    [186, 142, 60],
    [96, 62, 92],
    [178, 178, 180],
    [58, 48, 42],
];
const BOTTOMS: &[[u8; 3]] = &[
    [38, 50, 74],
    [58, 76, 108],
    [28, 28, 32],
    [74, 72, 70],
    [122, 104, 80],
    [44, 42, 40],
];
