//! Chooses clothes for an [`Appearance`], and sews them.

use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;
use rtd_passengers::{Gender, Outfit};

use crate::appearance::{Appearance, Clothes, Shoes};
use crate::bones::Skeleton;
use crate::cage::{Cage, Coord};
use crate::cloth::{Cut, Skirt};
use crate::materials::{Fabric, Materials, slot};
use crate::mesh::Mesh;
use crate::noise::smoothstep;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Top {
    Tee,
    LongTee,
    Polo,
    Shirt,
    Sweater,
    Hoodie,
    Scrubs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Coat {
    Blazer,
    Windbreaker,
    Fleece,
    Puffer,
    Parka,
    Overcoat,
    Vest,
    WorkJacket,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bottom {
    Jeans,
    Slacks,
    Joggers,
    Leggings,
    Shorts,
    SnowPants,
    KneeSkirt,
    LongSkirt,
}

#[derive(Clone, Debug)]
pub(crate) struct Dress {
    pub top: Top,
    pub coat: Option<Coat>,
    pub open: bool,
    pub tucked: bool,
    pub bottom: Bottom,
    pub gloves: bool,
    /// Linear colors for the slots.
    pub colors: [[f32; 3]; 7],
    pub seed: u32,
    pub loose: f32,
}

fn linear(c: [u8; 3]) -> [f32; 3] {
    rtd_render::srgb(u32::from_be_bytes([0, c[0], c[1], c[2]]))
}

/// Linear color of a Monk Skin Tone.
fn skin(tone: u8) -> [f32; 3] {
    const TONES: [u32; 10] = [
        0xf6ede4, 0xf3e7db, 0xf7ead0, 0xeadaba, 0xd7bd96, 0xa07e56, 0x825c43, 0x604134, 0x3a312a,
        0x292420,
    ];
    let c = rtd_render::srgb(TONES[usize::from(tone.clamp(1, 10)) - 1]);
    // The scale's swatches lack the red of blood in light skin, and are
    // lighter than skin in even light.
    let t = f32::from(tone) / 10.0;
    [
        c[0] * (0.80 + 0.18 * t),
        c[1] * (0.60 + 0.26 * t),
        c[2] * (0.50 + 0.28 * t),
    ]
}

impl Dress {
    pub fn choose(a: &Appearance) -> Self {
        let mut r = Pcg32::seed_from_u64(a.look.seed ^ 0xd8e5);
        let r = &mut r;
        let warm = a.look.warmth;
        let woman = a.gender == Gender::Woman;
        let outfit = a.look.outfit;
        let mut top = match outfit {
            Outfit::Office | Outfit::Dressy | Outfit::Suit | Outfit::Security => Top::Shirt,
            Outfit::Scrubs => Top::Scrubs,
            Outfit::Retail => Top::Polo,
            Outfit::Athletic | Outfit::TeamJersey if warm < 0.45 => Top::Tee,
            Outfit::HighVisibility | Outfit::Kitchen => Top::LongTee,
            _ if warm < 0.35 => *[Top::Tee, Top::Tee, Top::Polo, Top::Shirt]
                .choose(r)
                .unwrap(),
            _ => *[
                Top::Sweater,
                Top::Hoodie,
                Top::Hoodie,
                Top::Shirt,
                Top::LongTee,
            ]
            .choose(r)
            .unwrap(),
        };
        let mut coat = if warm > 0.78 {
            Some(match outfit {
                Outfit::Office | Outfit::Suit | Outfit::Dressy => Coat::Overcoat,
                _ => *[Coat::Puffer, Coat::Puffer, Coat::Parka, Coat::WorkJacket]
                    .choose(r)
                    .unwrap(),
            })
        } else if warm > 0.5 {
            Some(match outfit {
                Outfit::Office | Outfit::Suit => Coat::Blazer,
                _ => *[
                    Coat::Fleece,
                    Coat::Windbreaker,
                    Coat::WorkJacket,
                    Coat::Vest,
                    Coat::Puffer,
                ]
                .choose(r)
                .unwrap(),
            })
        } else if outfit == Outfit::Suit {
            Some(Coat::Blazer)
        } else {
            None
        };
        let mut bottom = match outfit {
            Outfit::Suit | Outfit::Security | Outfit::Retail | Outfit::Kitchen => Bottom::Slacks,
            Outfit::Office | Outfit::Dressy => {
                if woman && r.random_bool(0.3) {
                    Bottom::KneeSkirt
                } else {
                    Bottom::Slacks
                }
            }
            Outfit::Scrubs => Bottom::Joggers,
            Outfit::Athletic if warm < 0.4 => Bottom::Shorts,
            Outfit::Athletic if woman => Bottom::Leggings,
            Outfit::Athletic => Bottom::Joggers,
            Outfit::HighVisibility => Bottom::Jeans,
            _ if warm < 0.3 && r.random_bool(0.5) => Bottom::Shorts,
            _ if woman && r.random_bool(0.2) => Bottom::Leggings,
            _ if woman && r.random_bool(0.08) => Bottom::LongSkirt,
            _ => *[
                Bottom::Jeans,
                Bottom::Jeans,
                Bottom::Slacks,
                Bottom::Joggers,
            ]
            .choose(r)
            .unwrap(),
        };
        let mut colors = a.look.colors;
        let mut shoes = *[
            [44, 42, 44],
            [28, 28, 30],
            [188, 186, 182],
            [92, 96, 104],
            [98, 70, 48],
        ]
        .choose(r)
        .unwrap();
        let mut inner = *[
            [222, 220, 214],
            [60, 62, 68],
            [142, 146, 152],
            [40, 56, 86],
            [120, 48, 44],
        ]
        .choose(r)
        .unwrap();
        let mut tucked = matches!(outfit, Outfit::Office | Outfit::Suit | Outfit::Security)
            && r.random_bool(0.75);
        match a.clothes {
            Clothes::Ski => {
                top = Top::Sweater;
                coat = Some(Coat::Parka);
                bottom = Bottom::SnowPants;
                colors[1] = *[[34, 36, 42], [70, 72, 76], [40, 56, 84], [92, 84, 62]]
                    .choose(r)
                    .unwrap();
                shoes = *[[36, 38, 42], [220, 220, 222], [176, 44, 38], [52, 92, 150]]
                    .choose(r)
                    .unwrap();
            }
            Clothes::Operator => {
                top = Top::Shirt;
                bottom = Bottom::Slacks;
                tucked = r.random_bool(0.7);
                inner = [176, 196, 222];
                colors = [[176, 196, 222], [30, 34, 48], [30, 34, 48]];
                shoes = [24, 24, 26];
                coat = if warm > 0.75 {
                    Some(Coat::WorkJacket)
                } else if warm > 0.45 {
                    Some(Coat::Fleece)
                } else {
                    None
                };
                if coat.is_some() {
                    colors[0] = [26, 32, 50];
                }
            }
            Clothes::Airport => {
                top = Top::Shirt;
                bottom = Bottom::Slacks;
                tucked = true;
                colors[1] = [30, 32, 42];
                if coat.is_some() {
                    inner = [226, 226, 224];
                    colors[0] = [30, 36, 56];
                } else {
                    colors[0] = [214, 220, 230];
                }
            }
            Clothes::Everyday => {}
        }
        if outfit == Outfit::HighVisibility && a.clothes == Clothes::Everyday {
            coat = Some(if warm > 0.6 {
                Coat::WorkJacket
            } else {
                Coat::Vest
            });
            colors[0] = *[[196, 232, 40], [255, 112, 24]].choose(r).unwrap();
        }
        if matches!(a.shoes, Shoes::DressShoes) {
            shoes = *[[26, 22, 22], [66, 38, 26], [36, 30, 30]]
                .choose(r)
                .unwrap();
        }
        // Worn cloth fades toward gray.
        let fade = |c: [u8; 3]| {
            let l = linear(c);
            let k = a.look.wear * 0.35;
            let gray = 0.2;
            l.map(|x| x + (gray - x) * k * 0.5)
        };
        Self {
            top,
            open: matches!(coat, Some(Coat::Blazer | Coat::Vest))
                || coat.is_some() && warm < 0.8 && r.random_bool(0.5),
            coat,
            tucked,
            bottom,
            gloves: warm > 0.82 && r.random_bool(0.6) || a.clothes == Clothes::Ski && warm > 0.6,
            colors: [
                skin(a.look.skin_tone),
                hair_color(a),
                fade(colors[0]),
                fade(colors[1]),
                linear(colors[2]),
                linear(shoes),
                fade(inner),
            ],
            seed: r.random(),
            loose: match outfit {
                Outfit::Layered => 1.35,
                Outfit::Athletic | Outfit::Suit => 0.9,
                _ => r.random_range(0.85..1.35),
            },
        }
    }

    fn long_sleeves(&self) -> bool {
        !matches!(self.top, Top::Tee | Top::Polo | Top::Scrubs)
            || matches!(self.coat, Some(c) if c != Coat::Vest)
    }

    /// Where the sleeves end, as `Coord::arm`.
    pub fn sleeve(&self) -> f32 {
        if self.long_sleeves() { 1.94 } else { 0.62 }
    }

    /// Where the trousers or the skirt end, as `Coord::leg`.
    pub fn inseam(&self) -> f32 {
        match self.bottom {
            Bottom::Shorts => 0.82,
            Bottom::KneeSkirt => 0.6,
            _ => 1.95,
        }
    }
}

fn hair_color(a: &Appearance) -> [f32; 3] {
    use rtd_passengers::HairColor::*;
    linear(match a.look.hair_color {
        Black => [28, 25, 24],
        DarkBrown => [48, 36, 29],
        Brown => [84, 60, 42],
        Blond => [170, 134, 86],
        Red => [130, 62, 32],
        Gray => [128, 126, 124],
        White => [206, 204, 198],
        Dyed(c) => c,
    })
}

/// Below the collar line, which passes the neck at `wide` from the middle.
fn collar(c: &Coord, front: f32, back: f32, wide: f32) -> f32 {
    let t = smoothstep(-0.05, 0.05, c.base.x);
    let line = back + (front - back) * t - c.base.z;
    line.max(c.base.y.abs() - wide)
}

/// Skin which no garment covers, by the coordinate of the vertex.
pub(crate) fn exposed(d: &Dress, c: &Coord) -> bool {
    if c.side != 0.0 && c.arm > c.leg {
        c.arm > d.sleeve() - 0.12
    } else if c.side != 0.0 {
        c.leg > d.inseam() - 0.15 && c.leg < 1.93
    } else {
        c.base.z > 0.50 && (c.base.y.abs() < 0.115 || c.base.z > 0.60)
    }
}

pub(crate) fn sew(
    mesh: &mut Mesh,
    cage: &Cage,
    body: &[glam::Vec3],
    sk: &Skeleton,
    m: &Materials,
    a: &Appearance,
    d: &Dress,
) {
    let drape = cage.drape(body);
    let scale = sk.height / 1.70;
    let loose = d.loose * scale;
    let mut add = |cut: Cut| {
        let done = cut.drape(cage, &drape, sk);
        cut.sew(cage, &done, sk, mesh);
    };

    // Trousers, hidden beneath the top from the hips up.
    let covered: f32 = match (d.coat, d.tucked) {
        (_, true) => 0.145,
        (_, false) => 0.02,
    };
    let skirt = |length: f32, flare: f32| Skirt {
        cut: 0.03,
        length: length * scale,
        flare,
        folds: 0.012,
    };
    let bottom = |fabric: Fabric, ease: f32, cling: f32| {
        let end = d.inseam();
        Cut {
            ease: Box::new(move |c: &Coord| {
                let inner = c.around.sin().min(0.0) * -0.7 * smoothstep(1.0, 0.3, c.leg);
                ease * loose * (1.0 - inner) * (0.5 + 0.5 * smoothstep(0.0, 0.5, c.leg.max(0.0)))
                    + 0.004
            }),
            cling,
            longer: [if end > 1.5 { 0.035 * scale } else { 0.0 }, 0.0],
            folds: 0.007 * loose,
            seed: d.seed,
            ..Cut::new(m.cloth(slot::BOTTOM, fabric), move |c: &Coord| {
                (covered - c.base.z)
                    .min(if c.leg > 0.0 {
                        (end - c.leg) * 0.4
                    } else {
                        1.0
                    })
                    .min(if c.arm > -0.5 { -1.0 } else { 1.0 })
            })
        }
    };
    // Room for the waistband below whatever hangs over the trousers.
    let waist = match d.bottom {
        Bottom::Leggings => 0.004,
        Bottom::SnowPants => 0.034,
        _ => 0.020,
    };
    let over = move |c: &Coord| waist * loose.max(1.0) * smoothstep(0.12, 0.02, c.base.z);
    match d.bottom {
        Bottom::Jeans => add(bottom(Fabric::Denim, 0.010, 0.10)),
        Bottom::Slacks => add(bottom(Fabric::Wool, 0.013, 0.05)),
        Bottom::Joggers => add(bottom(Fabric::Fleece, 0.016, 0.08)),
        Bottom::Leggings => add(Cut {
            folds: 0.001,
            smooth: 4,
            longer: [0.0; 2],
            ..bottom(Fabric::Jersey, 0.001, 1.0)
        }),
        Bottom::Shorts => add(bottom(Fabric::Jersey, 0.016, 0.02)),
        Bottom::SnowPants => add(bottom(Fabric::Nylon, 0.030, 0.03)),
        Bottom::KneeSkirt | Bottom::LongSkirt => {
            let long = d.bottom == Bottom::LongSkirt;
            add(Cut {
                skirt: Some(skirt(
                    if long { 0.74 } else { 0.50 },
                    if long { 0.16 } else { 0.05 },
                )),
                smooth: 10,
                folds: 0.003,
                ease: Box::new(|_| 0.010),
                ..Cut::new(m.cloth(slot::BOTTOM, Fabric::Wool), move |c: &Coord| {
                    (covered - c.base.z)
                        .min(c.base.z - 0.03)
                        .min(if c.arm > -0.5 { -1.0 } else { 1.0 })
                })
            });
        }
    }

    // The top, or what shows of the top under a coat.
    let sleeve = |end: f32| {
        move |c: &Coord| {
            if c.arm > 0.0 {
                (end - c.arm) * 0.26
            } else {
                1.0
            }
        }
    };
    let shirt_slot = if d.coat.is_some() {
        slot::INNER
    } else {
        slot::TOP
    };
    let (fabric, ease, cling, thick) = match d.top {
        Top::Tee => (Fabric::Jersey, 0.012, 0.10, 0.002),
        Top::LongTee => (Fabric::Jersey, 0.010, 0.18, 0.002),
        Top::Polo => (Fabric::Jersey, 0.012, 0.12, 0.002),
        Top::Shirt => (Fabric::Jersey, 0.012, 0.12, 0.002),
        Top::Scrubs => (Fabric::Jersey, 0.018, 0.04, 0.002),
        Top::Sweater => (Fabric::Knit, 0.017, 0.12, 0.005),
        Top::Hoodie => (Fabric::Fleece, 0.022, 0.14, 0.006),
    };
    let (front, back, wide) = match d.top {
        Top::Tee | Top::LongTee | Top::Sweater => (0.527, 0.578, 0.072),
        Top::Scrubs => (0.485, 0.578, 0.075),
        _ => (0.545, 0.590, 0.064),
    };
    let hem = if d.tucked { 0.11 } else { -0.045 };
    let short = matches!(d.top, Top::Tee | Top::Polo | Top::Scrubs);
    let end = if short { 0.62 } else { 1.96 };
    let under = d.coat.is_some();
    let tucked = d.tucked;
    let open = d.open;
    let vest = d.coat == Some(Coat::Vest);
    if !under || open || vest || front > 0.5 {
        add(Cut {
            ease: Box::new(move |c: &Coord| {
                let up = if under { 0.5 } else { 1.0 };
                ease * loose * up * smoothstep(1.02, 0.86, c.torso).max(0.25)
                    + 0.004
                    + 0.004 * smoothstep(1.0, 0.3, c.arm.max(0.0))
                    + if tucked { 0.0 } else { over(c) }
            }),
            cling,
            hem: thick,
            folds: 0.0065 * loose,
            smooth: 8,
            seed: d.seed ^ 5,
            longer: [0.0, if short { 0.0 } else { 0.012 }],
            ..Cut::new(m.cloth(shirt_slot, fabric), move |c: &Coord| {
                let hidden = if under && !vest {
                    // Only the opening of the coat shows the shirt.
                    let gap = if open { 0.12 } else { 0.07 };
                    let near = if open { 1.0 } else { c.base.z - 0.44 };
                    (gap - c.base.y.abs()).min(near).max(c.base.z - 0.50)
                } else {
                    1.0
                };
                (c.base.z - hem)
                    .min(collar(c, front, back, wide))
                    .min(sleeve(end)(c))
                    .min(hidden)
            })
        });
    }

    if let Some(coat) = d.coat {
        let (fabric, ease, cling, thick, quilt) = match coat {
            Coat::Blazer => (Fabric::Wool, 0.020, 0.10, 0.004, 0.0),
            Coat::Windbreaker => (Fabric::Nylon, 0.024, 0.10, 0.002, 0.0),
            Coat::Fleece => (Fabric::Fleece, 0.024, 0.12, 0.006, 0.0),
            Coat::Puffer => (Fabric::Nylon, 0.040, 0.12, 0.010, 13.0),
            Coat::Parka => (Fabric::Nylon, 0.036, 0.06, 0.008, 0.0),
            Coat::Overcoat => (Fabric::Wool, 0.030, 0.06, 0.006, 0.0),
            Coat::Vest => (Fabric::Jersey, 0.026, 0.05, 0.002, 0.0),
            Coat::WorkJacket => (Fabric::Denim, 0.026, 0.12, 0.004, 0.0),
        };
        let long = match coat {
            Coat::Overcoat => 0.52,
            Coat::Parka => 0.17,
            Coat::Blazer => 0.12,
            _ => 0.0,
        };
        let hem = if long > 0.0 { 0.03 } else { -0.02 };
        let (front, back, wide) = match coat {
            Coat::Blazer | Coat::Overcoat | Coat::Vest => (0.50, 0.585, 0.072),
            _ => (0.555, 0.600, 0.066),
        };
        let end = if coat == Coat::Vest { 0.03 } else { 1.95 };
        add(Cut {
            ease: Box::new(move |c: &Coord| {
                ease * loose.max(0.9)
                    * smoothstep(1.06, 0.88, c.torso).max(0.45)
                    * smoothstep(2.3, 1.4, c.arm.max(0.0)).max(0.55)
                    + 0.006
                    + over(c)
            }),
            cling,
            hem: thick,
            quilt,
            folds: 0.008,
            smooth: 12,
            seed: d.seed ^ 11,
            longer: [0.0, if end > 1.0 { 0.02 } else { 0.0 }],
            skirt: (long > 0.0).then(|| Skirt {
                folds: 0.004,
                ..skirt(long, 0.05)
            }),
            ..Cut::new(m.cloth(slot::TOP, fabric), move |c: &Coord| {
                let gap = if open && c.base.x > 0.0 {
                    c.base.y.abs() - 0.018 - 0.05 * smoothstep(0.35, 0.55, c.base.z)
                } else {
                    1.0
                };
                let limb = if end < 1.0 && c.arm > -0.5 {
                    (end - c.arm) * 0.26
                } else {
                    sleeve(end)(c)
                };
                (c.base.z - hem)
                    .min(collar(c, front, back, wide))
                    .min(limb)
                    .min(gap)
            })
        });
    }
    let _ = a;
}
