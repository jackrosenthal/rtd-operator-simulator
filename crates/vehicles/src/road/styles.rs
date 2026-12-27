//! Every model on the road, and how often each appears.

use super::car::Rack;
use super::cars;
use super::cycle::{self, Bike};
use super::figure::{LOOKS, Look};
use super::heavy;
use super::wheel::Rim;
use super::{Kind, Kit, Spot};

/// Paint on new cars in the United States, by share.
const PAINTS: [(f32, u32); 16] = [
    (0.23, 0xe8e8e4),
    (0.04, 0xdcdad0),
    (0.18, 0x111214),
    (0.04, 0x1b1f26),
    (0.10, 0x55595d),
    (0.08, 0x7b7f83),
    (0.03, 0x474f52),
    (0.10, 0xb0b4b7),
    (0.04, 0x1e3a66),
    (0.03, 0x2f5f94),
    (0.02, 0x5c7a8c),
    (0.05, 0x8a1519),
    (0.02, 0x5c1418),
    (0.015, 0x39483a),
    (0.015, 0x8d8168),
    (0.01, 0xb5541c),
];

#[derive(Clone, Copy, Debug)]
pub enum Paint {
    /// Any private vehicle's color.
    Any,
    Fixed(u32),
    /// Mostly white, as on work vehicles.
    Work,
}

/// One model.
pub struct Variant {
    pub kind: Kind,
    pub name: &'static str,
    /// Share among the variants of the kind.
    pub share: f32,
    pub length: f32,
    pub height: f32,
    pub(super) rims: Rim,
    paint: Paint,
    pub(super) sections: usize,
    /// Radians that the body pitches per m/s2.
    pub(super) dive: f32,
    /// Flashes in fast bursts.
    pub(super) siren: bool,
    pub(super) make: fn(&mut Kit, usize),
}

impl Variant {
    /// Length of the front section.
    pub fn first(&self) -> f32 {
        if self.sections > 1 { 5.9 } else { self.length }
    }

    pub(super) fn cycle(&self) -> bool {
        matches!(self.kind, Kind::Bicycle | Kind::Motorcycle | Kind::Scooter)
    }

    pub(super) fn paint(&self, roll: f32) -> u32 {
        match self.paint {
            Paint::Fixed(c) => c,
            Paint::Work if roll < 0.7 => 0xe9e9e6,
            Paint::Work => PAINTS[(roll * 53.0) as usize % PAINTS.len()].1,
            Paint::Any => {
                let mut left = roll;
                for (share, c) in PAINTS {
                    if left < share {
                        return c;
                    }
                    left -= share;
                }
                PAINTS[0].1
            }
        }
    }

    /// Rear axles of heavy trucks carry two tires a side.
    pub(super) fn rim(&self, w: &Spot) -> Rim {
        match self.rims {
            Rim::Truck { .. } => Rim::Truck { dual: !w.steers },
            r => r,
        }
    }

    pub(super) fn tire(&self, w: &Spot) -> f32 {
        match self.rims {
            Rim::Truck { .. } => 0.285,
            _ if self.kind == Kind::Motorcycle => 0.12,
            _ if self.kind == Kind::Scooter => 0.05,
            _ if self.kind == Kind::Bicycle => 0.036,
            _ => w.at.z * 0.66,
        }
    }
}

/// A variant of `kind` for the vehicle with the seed `look`.  Skis ride on
/// roofs only when the season is `cold`.
pub fn pick(kind: Kind, look: u32, cold: bool) -> usize {
    let all = || {
        let kept = |v: &Variant| v.kind == kind && (cold || v.name != "wagon-skis");
        (0..VARIANTS.len()).filter(move |&i| kept(&VARIANTS[i]))
    };
    let total: f32 = all().map(|i| VARIANTS[i].share).sum();
    let mut left = super::placed::share(look, 11) * total;
    let mut last = 0;
    for i in all() {
        last = i;
        left -= VARIANTS[i].share;
        if left < 0.0 {
            break;
        }
    }
    last
}

/// Few variants stand in for all parked cars, since each variant adds
/// draws, however few cars show it.
const PARKED: [(f32, &str); 7] = [
    (0.20, "sedan"),
    (0.12, "saloon"),
    (0.14, "hatchback"),
    (0.20, "crossover"),
    (0.16, "hauler"),
    (0.13, "pickup"),
    (0.05, "minivan"),
];

/// What stands in the yards of garages, in white.
const YARD: [&str; 2] = ["van", "minibus"];

/// The variant of a parked car with the seed `look`, which has to be of `kind`
/// if given.
pub fn pick_parked(kind: Option<Kind>, look: u32) -> usize {
    let all = || {
        let index = |name| VARIANTS.iter().position(|v| v.name == name);
        let found = PARKED.iter().filter_map(move |p| Some((p.0, index(p.1)?)));
        found.filter(move |p| kind.is_none_or(|k| VARIANTS[p.1].kind == k))
    };
    let total: f32 = all().map(|p| p.0).sum();
    let mut left = super::placed::share(look, 12) * total;
    let mut last = 0;
    for (share, i) in all() {
        last = i;
        left -= share;
        if left < 0.0 {
            break;
        }
    }
    last
}

pub(super) fn parks(v: &Variant) -> bool {
    PARKED.iter().any(|p| p.1 == v.name) || YARD.contains(&v.name)
}

const fn car(
    kind: Kind,
    name: &'static str,
    share: f32,
    [length, height]: [f32; 2],
    rims: Rim,
    make: fn(&mut Kit, usize),
) -> Variant {
    Variant {
        kind,
        name,
        share,
        length,
        height,
        rims,
        paint: Paint::Any,
        sections: 1,
        dive: 0.006,
        siren: false,
        make,
    }
}

/// Working vehicle in its owner's color.
const fn work(v: Variant, paint: Paint) -> Variant {
    Variant {
        paint,
        dive: 0.004,
        ..v
    }
}

const TRUCK: Rim = Rim::Truck { dual: false };

pub static VARIANTS: [Variant; 38] = [
    car(
        Kind::Sedan,
        "sedan",
        0.42,
        [4.8, 1.45],
        Rim::Twin(5),
        |k, _| cars::sedan().build(k),
    ),
    car(
        Kind::Sedan,
        "saloon",
        0.33,
        [4.8, 1.44],
        Rim::Cover,
        |k, _| cars::saloon().long(4.8).build(k),
    ),
    car(
        Kind::Sedan,
        "fastback",
        0.25,
        [4.8, 1.44],
        Rim::Alloy(10),
        |k, _| cars::fastback().long(4.8).build(k),
    ),
    car(
        Kind::Hatchback,
        "hatchback",
        0.7,
        [4.3, 1.5],
        Rim::Alloy(7),
        |k, _| cars::hatchback().build(k),
    ),
    car(
        Kind::Hatchback,
        "cube",
        0.3,
        [4.3, 1.62],
        Rim::Alloy(5),
        |k, _| cars::cube().long(4.3).build(k),
    ),
    car(
        Kind::Suv,
        "crossover",
        0.34,
        [4.8, 1.75],
        Rim::Alloy(5),
        |k, _| cars::crossover().build(k),
    ),
    car(
        Kind::Suv,
        "wagon",
        0.17,
        [4.85, 1.68],
        Rim::Twin(5),
        |k, _| cars::wagon(Rack::Bars).build(k),
    ),
    car(
        Kind::Suv,
        "wagon-box",
        0.06,
        [4.85, 2.0],
        Rim::Twin(5),
        |k, _| cars::wagon(Rack::Box).build(k),
    ),
    car(
        Kind::Suv,
        "wagon-skis",
        0.04,
        [4.85, 1.75],
        Rim::Twin(5),
        |k, _| cars::wagon(Rack::Skis).build(k),
    ),
    car(
        Kind::Suv,
        "hauler",
        0.27,
        [4.8, 1.88],
        Rim::Alloy(6),
        |k, _| cars::hauler().long(4.8).build(k),
    ),
    car(
        Kind::Suv,
        "trail",
        0.12,
        [4.8, 1.85],
        Rim::Black(5),
        |k, _| cars::trail().long(4.58).build(k),
    ),
    car(
        Kind::Pickup,
        "pickup",
        0.5,
        [5.9, 1.94],
        Rim::Alloy(6),
        |k, _| cars::pickup().build(k),
    ),
    work(
        car(
            Kind::Pickup,
            "work-pickup",
            0.22,
            [5.9, 1.94],
            Rim::Steel,
            |k, _| cars::work_pickup().build(k),
        ),
        Paint::Work,
    ),
    car(
        Kind::Pickup,
        "midsize",
        0.28,
        [5.9, 1.86],
        Rim::Black(6),
        |k, _| cars::midsize().build(k),
    ),
    car(
        Kind::Minivan,
        "minivan",
        1.0,
        [5.2, 1.8],
        Rim::Alloy(7),
        |k, _| cars::minivan().build(k),
    ),
    work(
        car(
            Kind::CargoVan,
            "van",
            0.6,
            [6.0, 2.7],
            Rim::Steel,
            |k, _| cars::van().build(k),
        ),
        Paint::Work,
    ),
    work(
        car(
            Kind::CargoVan,
            "ladder-van",
            0.4,
            [6.0, 2.35],
            Rim::Steel,
            |k, _| heavy::plumber(k),
        ),
        Paint::Fixed(0xe9e9e6),
    ),
    work(
        car(
            Kind::DeliveryTruck,
            "box-truck",
            0.4,
            [7.6, 3.1],
            TRUCK,
            |k, _| heavy::box_truck(k),
        ),
        Paint::Fixed(0xe9e9e6),
    ),
    work(
        car(
            Kind::DeliveryTruck,
            "cabover",
            0.3,
            [7.6, 3.1],
            TRUCK,
            |k, _| heavy::cabover(k),
        ),
        Paint::Fixed(0xe9e9e6),
    ),
    work(
        car(
            Kind::DeliveryTruck,
            "step-van",
            0.3,
            [7.6, 3.05],
            TRUCK,
            |k, _| heavy::step_van(k),
        ),
        Paint::Fixed(0x23344f),
    ),
    work(
        car(
            Kind::GarbageTruck,
            "rear-loader",
            0.5,
            [9.8, 3.6],
            TRUCK,
            |k, _| heavy::refuse(k, false),
        ),
        Paint::Fixed(0x2f6b45),
    ),
    work(
        car(
            Kind::GarbageTruck,
            "side-loader",
            0.5,
            [9.8, 3.6],
            TRUCK,
            |k, _| heavy::refuse(k, true),
        ),
        Paint::Fixed(0x2c5b8c),
    ),
    work(
        car(
            Kind::DumpTruck,
            "dump-truck",
            1.0,
            [8.5, 3.2],
            TRUCK,
            |k, _| heavy::dump(k),
        ),
        Paint::Work,
    ),
    Variant {
        sections: 2,
        ..work(
            car(Kind::Semi, "sleeper", 0.6, [20.5, 4.1], TRUCK, |k, i| {
                heavy::semi(k, i, true)
            }),
            Paint::Any,
        )
    },
    Variant {
        sections: 2,
        ..work(
            car(Kind::Semi, "day-cab", 0.4, [20.5, 4.1], TRUCK, |k, i| {
                heavy::semi(k, i, false)
            }),
            Paint::Work,
        )
    },
    work(
        car(
            Kind::SchoolBus,
            "school-bus",
            1.0,
            [11.6, 3.15],
            TRUCK,
            |k, _| heavy::school_bus(k),
        ),
        Paint::Fixed(0xf0a310),
    ),
    car(
        Kind::Motorcycle,
        "cruiser",
        0.5,
        [2.2, 1.4],
        Rim::Alloy(5),
        |k, _| cycle::motorcycle(k, false, &LOOKS[4]),
    ),
    car(
        Kind::Motorcycle,
        "sport",
        0.5,
        [2.2, 1.4],
        Rim::Alloy(5),
        |k, _| cycle::motorcycle(k, true, &LOOKS[0]),
    ),
    work(
        car(
            Kind::Scooter,
            "scooter",
            1.0,
            [1.2, 1.75],
            Rim::Alloy(5),
            |k, _| cycle::scooter(k, &LOOKS[3]),
        ),
        Paint::Fixed(0x9ccf3a),
    ),
    car(
        Kind::Bicycle,
        "road-bike",
        0.3,
        [1.8, 1.75],
        Rim::Alloy(5),
        |k, _| cycle::bicycle(k, Bike::Road, &LOOKS[4]),
    ),
    car(
        Kind::Bicycle,
        "commuter",
        0.4,
        [1.8, 1.75],
        Rim::Alloy(5),
        |k, _| {
            cycle::bicycle(
                k,
                Bike::Commuter,
                &Look {
                    long: false,
                    ..LOOKS[5]
                },
            )
        },
    ),
    car(
        Kind::Bicycle,
        "mountain",
        0.3,
        [1.8, 1.75],
        Rim::Alloy(5),
        |k, _| cycle::bicycle(k, Bike::Mountain, &LOOKS[0]),
    ),
    Variant {
        siren: true,
        ..work(
            car(
                Kind::PoliceCar,
                "police",
                1.0,
                [5.1, 1.95],
                Rim::Steel,
                |k, _| heavy::police(k),
            ),
            Paint::Fixed(0xe9e9e6),
        )
    },
    Variant {
        siren: true,
        ..work(
            car(
                Kind::FireEngine,
                "fire-engine",
                1.0,
                [10.0, 3.3],
                TRUCK,
                |k, _| heavy::fire_engine(k),
            ),
            Paint::Fixed(0xa3141a),
        )
    },
    Variant {
        siren: true,
        ..work(
            car(
                Kind::Ambulance,
                "ambulance",
                1.0,
                [6.8, 2.8],
                Rim::Steel,
                |k, _| heavy::ambulance(k),
            ),
            Paint::Fixed(0xe9e9e6),
        )
    },
    work(
        car(
            Kind::Snowplow,
            "snowplow",
            1.0,
            [9.0, 3.3],
            TRUCK,
            |k, _| heavy::plow(k),
        ),
        Paint::Fixed(0xd9641a),
    ),
    work(
        car(Kind::Shuttle, "shuttle", 1.0, [10.7, 3.1], TRUCK, |k, _| {
            heavy::shuttle(k)
        }),
        Paint::Fixed(0xe9e9e6),
    ),
    // Stands in yards only.
    work(
        car(
            Kind::Shuttle,
            "minibus",
            0.0,
            [7.4, 2.9],
            Rim::Steel,
            |k, _| heavy::minibus(k),
        ),
        Paint::Fixed(0xe9e9e6),
    ),
];
