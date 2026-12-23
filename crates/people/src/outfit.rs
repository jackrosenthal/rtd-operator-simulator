//! Chooses clothes for an [`Appearance`], and sews them.

use glam::{Vec2, Vec3};
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;
use rtd_passengers::{Gender, Outfit};

use crate::appearance::{Appearance, Clothes, Shoes};
use crate::bones::Skeleton;
use crate::cage::{Cage, Coord};
use crate::cloth::{Cut, Draped, Skirt};
use crate::materials::{Fabric, Materials, slot};
use crate::mesh::Mesh;
use crate::noise::{lerp, smoothstep};
use crate::trim::{Trim, rect};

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
                Outfit::Layered => 1.25,
                Outfit::Athletic | Outfit::Suit => 0.9,
                _ => r.random_range(0.80..1.25),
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
            Bottom::LongSkirt => 1.2,
            _ => 1.95,
        }
    }
}

pub(crate) fn hair_color(a: &Appearance) -> [f32; 3] {
    use rtd_passengers::HairColor::*;
    linear(match a.look.hair_color {
        Black => [28, 25, 24],
        DarkBrown => [48, 36, 29],
        Brown => [84, 60, 42],
        Blond => [156, 126, 88],
        Red => [112, 60, 38],
        Gray => [128, 126, 124],
        White => [206, 204, 198],
        Dyed(c) => c,
    })
}

/// Below the neckline, which passes the base of the neck at `front` and
/// `back`, and climbs to the sides by `rise` meters per meter: about 0.3 for
/// a round neck, and 1 for a V.
fn collar(c: &Coord, front: f32, back: f32, rise: f32) -> f32 {
    let t = smoothstep(-0.05, 0.06, c.base.x);
    let y = c.base.y.abs();
    let line = back + (front - back) * t + rise * t * y + 5.0 * y * y;
    line.max(front + 1.6 * (y - 0.03)) - c.base.z
}

/// Inside the armholes of a vest.
fn armhole(c: &Coord) -> f32 {
    0.154 + 0.26 * (c.base.z - 0.43).max(0.0) - c.base.y.abs()
}

/// Beside the opening of an open coat.
fn opening(c: &Coord) -> f32 {
    c.base.y.abs() - 0.018 - 0.05 * smoothstep(0.35, 0.55, c.base.z)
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
) -> Option<Mesh> {
    let drape = cage.drape(body);
    let scale = sk.height / 1.70;
    let loose = d.loose * scale;
    let mut add = |cut: Cut| {
        let mut done = cut.drape(cage, &drape, sk);
        cut.sew(cage, &mut done, sk, mesh);
        done
    };

    // Trousers, hidden beneath the top from the hips up.
    let hung = matches!(d.bottom, Bottom::KneeSkirt | Bottom::LongSkirt);
    let covered = if d.tucked || hung { 0.145 } else { 0.02 };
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
        Bottom::SnowPants => 0.026,
        _ => 0.020,
    };
    let over = move |c: &Coord| waist * loose.max(1.0) * smoothstep(0.12, 0.02, c.base.z);
    let trousers = match d.bottom {
        Bottom::Jeans => add(bottom(Fabric::Denim, 0.007, 0.14)),
        Bottom::Slacks => add(bottom(Fabric::Wool, 0.009, 0.09)),
        Bottom::Joggers => add(bottom(Fabric::Fleece, 0.012, 0.12)),
        Bottom::Leggings => add(Cut {
            folds: 0.001,
            smooth: 4,
            longer: [0.0; 2],
            ..bottom(Fabric::Jersey, 0.001, 1.0)
        }),
        Bottom::Shorts => add(bottom(Fabric::Jersey, 0.016, 0.02)),
        Bottom::SnowPants => {
            let cut = bottom(Fabric::Nylon, 0.012, 0.16);
            let ease = cut.ease;
            add(Cut {
                // Over the boots.
                ease: Box::new(move |c: &Coord| {
                    ease(c) + 0.036 * scale * smoothstep(1.0, 1.4, c.leg)
                }),
                ..cut
            })
        }
        Bottom::KneeSkirt | Bottom::LongSkirt => {
            let long = d.bottom == Bottom::LongSkirt;
            add(Cut {
                skirt: Some(skirt(
                    if long { 0.66 } else { 0.50 },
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
            })
        }
    };

    // The top, or what shows of the top under a coat.
    let sleeve = |end: f32| {
        move |c: &Coord| {
            if c.arm > 0.0 && c.leg < 0.0 {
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
        Top::Tee | Top::LongTee | Top::Sweater => (0.522, 0.580, 0.12),
        Top::Scrubs => (0.470, 0.580, 1.0),
        _ => (0.540, 0.590, 0.15),
    };
    let hem = if d.tucked { 0.11 } else { 0.03 };
    let short = matches!(d.top, Top::Tee | Top::Polo | Top::Scrubs);
    let end = if short { 0.62 } else { 1.96 };
    let under = d.coat.is_some();
    let tucked = d.tucked;
    let open = d.open;
    let vest = d.coat == Some(Coat::Vest);
    let shirt = {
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
            skirt: (!tucked).then(|| Skirt {
                folds: 0.003,
                ..skirt(0.085, 0.0)
            }),
            ..Cut::new(m.cloth(shirt_slot, fabric), move |c: &Coord| {
                let hidden = if under && !vest {
                    // Only the opening of the coat shows the shirt.
                    let gap = if open { 0.12 } else { 0.07 };
                    let near = if open && c.base.x > 0.02 {
                        1.0
                    } else {
                        c.base.z - 0.44
                    };
                    (gap - c.base.y.abs()).min(near).max(c.base.z - 0.50)
                } else if vest {
                    let front = if open && c.base.x > 0.0 {
                        opening(c)
                    } else {
                        1.0
                    };
                    let covered = armhole(c)
                        .min(collar(c, 0.47, 0.585, 1.0))
                        .min(front)
                        .min(c.base.z - 0.06);
                    0.022 - covered
                } else {
                    1.0
                };
                (c.base.z - hem)
                    .min(collar(c, front, back, wide))
                    .min(sleeve(end)(c))
                    .min(hidden)
            })
        })
    };
    let mut outer = None;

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
            Coat::Vest => 0.0,
            _ => 0.065,
        };
        let hem = if long > 0.0 { 0.03 } else { -0.02 };
        let (front, back, wide) = match coat {
            Coat::Blazer | Coat::Overcoat | Coat::Vest => (0.47, 0.585, 1.0),
            _ => (0.550, 0.598, 0.15),
        };
        let end = if coat == Coat::Vest { 0.03 } else { 1.95 };
        let shoulder = if coat == Coat::Vest { 0.85 } else { 0.45 };
        outer = Some(add(Cut {
            ease: Box::new(move |c: &Coord| {
                ease * loose.max(0.9)
                    * smoothstep(1.06, 0.88, c.torso).max(shoulder)
                    * smoothstep(2.3, 1.4, c.arm.max(0.0)).max(0.55)
                    + 0.006
                    + over(c)
            }),
            cling,
            hem: thick,
            quilt,
            folds: 0.008,
            // As smooth as the shirt below, whose sleeves would poke out.
            smooth: if coat == Coat::Vest { 8 } else { 12 },
            seed: d.seed ^ 11,
            longer: [0.0, if end > 1.0 { 0.02 } else { 0.0 }],
            skirt: (long > 0.0).then(|| Skirt {
                folds: 0.004,
                ..skirt(long, 0.05)
            }),
            ..Cut::new(m.cloth(slot::TOP, fabric), move |c: &Coord| {
                let gap = if open && c.base.x > 0.0 {
                    opening(c)
                } else {
                    1.0
                };
                let limb = if coat == Coat::Vest {
                    armhole(c)
                } else {
                    sleeve(end)(c)
                };
                (c.base.z - hem)
                    .min(collar(c, front, back, wide))
                    .min(limb)
                    .min(gap)
            })
        }));
    }

    let trim = |garment: Draped| Trim {
        layers: vec![(garment.material, garment.sewn.clone())].into(),
        cage,
        garment,
        sk,
        m,
    };
    if d.tucked {
        belt(mesh, &trim(trousers), m);
    }
    let shirt = trim(shirt);
    shirt_trims(mesh, &shirt, m, a, d, shirt_slot, (front, back, wide));
    let outer = match (outer, d.coat) {
        (Some(o), Some(coat)) => {
            let o = trim(o);
            coat_trims(mesh, &o, m, a, d, coat);
            o
        }
        _ => shirt,
    };
    a.backpack.then(|| backpack(&outer, m, sk, d.seed))
}

fn belt(mesh: &mut Mesh, t: &Trim, m: &Materials) {
    let leather = m.cloth(slot::SHOES, Fabric::Leather);
    t.patch(mesh, leather, [200; 3], 0.003, |c| {
        (c.base.z - 0.108)
            .min(0.142 - c.base.z)
            .min(if c.side == 0.0 && c.arm < 0.0 {
                1.0
            } else {
                -1.0
            })
    });
    t.patch(mesh, m.metal, [190, 186, 176], 0.006, |c| {
        rect(c, true, [-0.021, 0.021], [0.106, 0.144])
    });
}

/// A shape on the outside of each upper arm.
fn badge(c: &Coord, t: [f32; 2], half: f32) -> f32 {
    if c.side == 0.0 || c.arm < 0.0 {
        return -1.0;
    }
    ((c.arm - t[0]).min(t[1] - c.arm) * 0.26).min((half - c.around.abs()) * 0.05)
}

/// What a person wears on the chest to be known by.
fn name_tag(mesh: &mut Mesh, t: &Trim, m: &Materials, a: &Appearance) {
    match (a.clothes, a.look.outfit) {
        (Clothes::Operator, _) => {
            // RTD's red, white, and blue at the shoulders, and a name plate.
            t.patch(mesh, m.paper, [236, 238, 240], 0.0016, |c| {
                badge(c, [0.22, 0.46], 0.62)
            });
            t.patch(mesh, m.paper, [0, 72, 144], 0.0022, |c| {
                badge(c, [0.235, 0.345], 0.52)
            });
            t.patch(mesh, m.paper, [204, 32, 44], 0.0022, |c| {
                badge(c, [0.355, 0.445], 0.52)
            });
            t.patch(mesh, m.metal, [212, 178, 96], 0.003, |c| {
                rect(c, true, [-0.108, -0.052], [0.405, 0.421])
            });
        }
        (_, Outfit::Security) => {
            t.stud(
                mesh,
                m.metal,
                [214, 180, 92],
                Vec2::new(0.078, 0.415),
                0.022,
                0.004,
            );
            t.patch(mesh, m.paper, [30, 34, 60], 0.0016, |c| {
                badge(c, [0.22, 0.44], 0.60)
            });
            t.patch(mesh, m.paper, [206, 176, 84], 0.0022, |c| {
                badge(c, [0.27, 0.39], 0.42)
            });
        }
        (_, Outfit::Retail) => t.patch(mesh, m.paper, [238, 238, 234], 0.003, |c| {
            rect(c, true, [0.050, 0.112], [0.395, 0.420])
        }),
        (Clothes::Airport, _) | (_, Outfit::Office | Outfit::Scrubs) => {
            if a.clothes != Clothes::Airport && a.look.seed % 5 > 1 {
                return;
            }
            // A lanyard with a badge.
            let ribbon = [[28, 64, 130], [150, 30, 36], [34, 36, 40]][a.look.seed as usize % 3];
            t.patch(mesh, m.paper, ribbon, 0.004, |c| {
                let y = (c.base.z - 0.27) * 0.25;
                (0.0045 - (c.base.y.abs() - y).abs()).min(rect(c, true, [-0.2, 0.2], [0.27, 0.545]))
            });
            t.patch(mesh, m.paper, [240, 241, 242], 0.006, |c| {
                rect(c, true, [-0.028, 0.028], [0.185, 0.272])
            });
            t.patch(mesh, m.paper, ribbon, 0.0068, |c| {
                rect(c, true, [-0.028, 0.028], [0.252, 0.268])
            });
            t.patch(mesh, m.paper, [150, 128, 112], 0.0068, |c| {
                rect(c, true, [-0.015, 0.015], [0.208, 0.244])
            });
        }
        _ => {}
    }
}

fn shirt_trims(
    mesh: &mut Mesh,
    t: &Trim,
    m: &Materials,
    a: &Appearance,
    d: &Dress,
    slot: u8,
    (front, back, wide): (f32, f32, f32),
) {
    let mut r = Pcg32::seed_from_u64(u64::from(d.seed) ^ 0x7e15);
    let r = &mut r;
    let jersey = m.cloth(slot, Fabric::Jersey);
    let hem: f32 = if d.tucked { 0.12 } else { -0.03 };
    let bare = d.coat.is_none();
    let low = if bare { hem } else { hem.max(0.0) };
    let band = |c: &Coord| collar(c, front, back, wide);
    let pale = [236, 234, 228];
    let formal = a.look.outfit == Outfit::Suit && a.gender != Gender::Woman;
    match d.top {
        Top::Shirt => {
            let woman = a.gender == Gender::Woman;
            let gap = if formal { 0.05 } else { 0.20 };
            t.shirt_collar(mesh, jersey, [250; 3], (front, back), gap, 0.030);
            t.patch(mesh, jersey, [246; 3], 0.0016, |c| {
                rect(c, true, [-0.014, 0.014], [low, front - 0.004])
            });
            let mut z = front - 0.045;
            while z > low + 0.02 && !formal {
                t.stud(mesh, m.plastic, pale, Vec2::new(0.0, z), 0.0052, 0.0035);
                z -= 0.072;
            }
            if formal {
                let tie = m.cloth(slot::ACCENT, Fabric::Nylon);
                t.patch(mesh, tie, [235; 3], 0.0045, |c| {
                    let k = smoothstep(0.52, 0.16, c.base.z);
                    lerp(0.011, 0.034, k) - c.base.y.abs()
                        + rect(c, true, [-1.0, 1.0], [0.13, 0.53]).min(0.0)
                });
                t.patch(mesh, tie, [205; 3], 0.0085, |c| {
                    let half = 0.013 + (c.base.z - 0.505) * 0.20;
                    (half - c.base.y.abs()).min(rect(c, true, [-1.0, 1.0], [0.505, 0.545]))
                });
            }
            if bare && !woman && r.random_bool(0.6) || a.clothes == Clothes::Operator && bare {
                let sides: &[f32] = if a.clothes == Clothes::Operator {
                    &[1.0, -1.0]
                } else {
                    &[1.0]
                };
                for &s in sides {
                    let y = [0.047 * s, 0.112 * s];
                    let y = [y[0].min(y[1]), y[0].max(y[1])];
                    t.patch(mesh, jersey, [238; 3], 0.0018, |c| {
                        rect(c, true, y, [0.315, 0.395])
                    });
                }
            }
        }
        Top::Polo => {
            t.shirt_collar(mesh, jersey, [240; 3], (front, back), 0.24, 0.024);
            t.patch(mesh, jersey, [240; 3], 0.0016, |c| {
                rect(c, true, [-0.013, 0.013], [0.43, front - 0.004])
            });
            for z in [0.505, 0.455] {
                t.stud(mesh, m.plastic, pale, Vec2::new(0.0, z), 0.005, 0.0035);
            }
        }
        Top::Tee | Top::LongTee | Top::Scrubs | Top::Sweater => {
            let (fabric, width) = match d.top {
                Top::Sweater => (Fabric::Knit, 0.024),
                Top::Scrubs => (Fabric::Jersey, 0.020),
                _ => (Fabric::Jersey, 0.016),
            };
            t.patch(mesh, m.cloth(slot, fabric), [226; 3], 0.0014, |c| {
                band(c)
                    .min(width - band(c))
                    .min(if c.arm > 0.1 { -1.0 } else { 1.0 })
            });
            if d.top == Top::Scrubs && bare {
                t.patch(mesh, jersey, [240; 3], 0.0018, |c| {
                    rect(c, true, [0.045, 0.115], [0.31, 0.40])
                });
            }
        }
        Top::Hoodie => {
            let fleece = m.cloth(slot, Fabric::Fleece);
            // The hood shows over a coat's collar.
            t.hood(mesh, fleece, [250; 3], (front - 0.004, back - 0.006), 1.0);
            if bare {
                t.cords(mesh, pale, front - 0.025, 0.15);
                t.patch(mesh, fleece, [240; 3], 0.0055, |c| {
                    let y = c.base.y.abs();
                    (0.118 - y)
                        .min((0.125 - y) * 0.6 + 0.35 * (0.118 - c.base.z))
                        .min(rect(c, true, [-1.0, 1.0], [0.012, 0.150]))
                });
            }
        }
    }
    let accent = m.cloth(slot::ACCENT, Fabric::Jersey);
    match a.look.outfit {
        _ if a.clothes != Clothes::Everyday || !bare => {}
        Outfit::TeamJersey => {
            let n = r.random_range(1..99u32);
            for front in [true, false] {
                let size = if front { 0.105 } else { 0.17 };
                let at = |k: f32| {
                    let y = k * size * 0.34 * if front { 1.0 } else { -1.0 };
                    Vec2::new(y, if front { 0.34 } else { 0.30 })
                };
                t.patch(mesh, accent, [255; 3], 0.0018, |c| {
                    if n < 10 {
                        Trim::digit(c, n, front, at(0.0), size)
                    } else {
                        Trim::digit(c, n / 10, front, at(-1.0), size).max(Trim::digit(
                            c,
                            n % 10,
                            front,
                            at(1.0),
                            size,
                        ))
                    }
                });
            }
            t.patch(mesh, accent, [255; 3], 0.0016, |c| {
                badge(c, [0.44, 0.50], 9.0).max(badge(c, [0.53, 0.56], 9.0))
            });
        }
        Outfit::Kitchen => t.patch(
            mesh,
            m.cloth(slot::ACCENT, Fabric::Denim),
            [255; 3],
            0.005,
            |c| {
                let wide = lerp(0.135, 0.075, smoothstep(0.20, 0.40, c.base.z));
                (wide - c.base.y.abs()).min(rect(c, true, [-1.0, 1.0], [-0.04, 0.44]))
            },
        ),
        Outfit::Casual | Outfit::SchoolClothes | Outfit::Layered | Outfit::Outdoor
            if matches!(d.top, Top::Tee | Top::LongTee | Top::Hoodie | Top::Sweater) =>
        {
            let knit = d.top == Top::Sweater;
            let accent = if knit {
                m.cloth(slot::ACCENT, Fabric::Knit)
            } else {
                accent
            };
            match r.random_range(0..7) {
                // Stripes across the chest and the sleeves.
                0 => t.patch(mesh, accent, [255; 3], 0.0012, |c| {
                    let across = |x: f32| (0.017 - x.abs()).max(0.007 - (x.abs() - 0.030).abs());
                    if c.side != 0.0 {
                        across((c.arm - 0.42) * 0.26)
                    } else {
                        across(c.base.z - 0.375).min(if c.arm > 0.2 { -1.0 } else { 1.0 })
                    }
                }),
                1 if !knit => t.patch(mesh, accent, [255; 3], 0.0012, |c| {
                    let q = Vec2::new(c.base.y, c.base.z - 0.355);
                    let ring = 0.058 - q.length();
                    // A range of mountains in a circle.
                    let peaks = (0.018 - (q.x - 0.012).abs() * 0.9)
                        .max(0.004 - (q.x + 0.024).abs() * 0.8)
                        - q.y;
                    ring.min((peaks).max(0.005 - ring))
                        .min(rect(c, true, [-1.0, 1.0], [0.0, 0.6]))
                }),
                2 if !knit => t.patch(mesh, accent, [255; 3], 0.0012, |c| {
                    let line = |z: f32, half: f32, tall: f32| {
                        (half - c.base.y.abs()).min(tall - (c.base.z - z).abs())
                    };
                    line(0.392, 0.075, 0.011)
                        .max(line(0.360, 0.055, 0.007))
                        .min(rect(c, true, [-1.0, 1.0], [0.0, 0.6]))
                }),
                _ => {}
            }
        }
        _ => {}
    }
    if bare {
        name_tag(mesh, t, m, a);
    }
}

fn coat_trims(mesh: &mut Mesh, t: &Trim, m: &Materials, a: &Appearance, d: &Dress, coat: Coat) {
    let (fabric, line, stand) = match coat {
        Coat::Blazer | Coat::Overcoat => (Fabric::Wool, (0.545, 0.590), None),
        Coat::Vest => (Fabric::Jersey, (0.50, 0.585), None),
        Coat::Puffer => (Fabric::Nylon, (0.548, 0.594), Some((0.055, 0.016))),
        Coat::Parka => (Fabric::Nylon, (0.548, 0.594), Some((0.045, 0.012))),
        Coat::Windbreaker => (Fabric::Nylon, (0.548, 0.594), Some((0.038, 0.004))),
        Coat::Fleece => (Fabric::Fleece, (0.548, 0.594), Some((0.045, 0.008))),
        Coat::WorkJacket => (Fabric::Denim, (0.548, 0.594), None),
    };
    let cloth = m.cloth(slot::TOP, fabric);
    let gap = if d.open { 0.55 } else { 0.06 };
    if let Some(size) = stand {
        t.stand_collar(mesh, cloth, [244; 3], line, gap, size);
    }
    let hooded = matches!(coat, Coat::Parka | Coat::Windbreaker)
        || coat == Coat::Puffer && d.seed.is_multiple_of(2);
    if hooded && d.top != Top::Hoodie {
        let size = if coat == Coat::Windbreaker { 0.8 } else { 1.15 };
        t.hood(mesh, cloth, [240; 3], (0.556, 0.600), size);
    }
    let edge = |c: &Coord| c.base.y.abs() - 0.018 - 0.05 * smoothstep(0.35, 0.55, c.base.z);
    match coat {
        Coat::Blazer | Coat::Overcoat => {
            // Lapels, from the button to the notch, and the collar behind.
            t.patch(mesh, cloth, [236; 3], 0.004, |c| {
                let z = c.base.z;
                let wide = 0.058 * smoothstep(0.20, 0.44, z) * smoothstep(0.56, 0.47, z);
                let edge = if d.open {
                    edge(c)
                } else {
                    c.base.y.abs() - 0.004
                };
                edge.min(wide - edge)
                    .min(rect(c, true, [-1.0, 1.0], [0.19, 0.545]))
            });
            t.shirt_collar(mesh, cloth, [232; 3], (0.515, 0.592), 0.75, 0.016);
            for s in [1.0, -1.0f32] {
                let y = [0.055 * s, 0.125 * s];
                t.patch(mesh, cloth, [214; 3], 0.0025, |c| {
                    rect(c, true, [y[0].min(y[1]), y[0].max(y[1])], [0.070, 0.092])
                });
            }
            for z in [0.185, 0.115] {
                t.stud(
                    mesh,
                    m.plastic,
                    [34, 30, 28],
                    Vec2::new(0.030, z),
                    0.009,
                    0.004,
                );
            }
        }
        Coat::Vest => {
            let border = [255, 104, 22];
            if a.look.outfit == Outfit::HighVisibility {
                for (material, tint, lift, grow) in [
                    (m.paper, border, 0.0018, 0.008),
                    (m.band, [255; 3], 0.0026, 0.0),
                ] {
                    t.patch(mesh, material, tint, lift, |c| {
                        let y = c.base.y.abs();
                        let waist = (0.026 + grow - (c.base.z - 0.135).abs()).min(if c.arm > 0.0 {
                            -1.0
                        } else {
                            1.0
                        });
                        let brace = (0.024 + grow - (y - 0.086).abs())
                            .min(c.base.z - 0.14)
                            .min(if c.arm > 0.2 { -1.0 } else { 1.0 });
                        let free = if d.open && c.base.x > 0.0 {
                            edge(c)
                        } else {
                            1.0
                        };
                        waist.max(brace).min(free)
                    });
                }
            }
        }
        _ => {
            if coat == Coat::WorkJacket {
                let fold = m.cloth(slot::TOP, Fabric::Knit);
                t.shirt_collar(mesh, fold, [150; 3], line, gap.min(0.4), 0.020);
            }
            if !d.open {
                // The zipper, under a flap on heavy coats.
                let flap = matches!(coat, Coat::Parka | Coat::WorkJacket);
                let (material, tint, half) = if flap {
                    (cloth, [232; 3], 0.024)
                } else {
                    (m.plastic, [40, 40, 44], 0.0042)
                };
                t.patch(mesh, material, tint, 0.0022, |c| {
                    rect(c, true, [-half, half], [-0.01, 0.553])
                });
            } else {
                t.patch(mesh, m.plastic, [44, 44, 48], 0.0015, |c| {
                    let e = edge(c);
                    e.min(0.006 - e)
                        .min(rect(c, true, [-1.0, 1.0], [-0.01, 0.55]))
                });
            }
            for s in [1.0, -1.0f32] {
                // Slanted hand pockets.
                t.patch(mesh, cloth, [150; 3], 0.0018, |c| {
                    let y = c.base.y * s - 0.092 + (c.base.z - 0.09) * 0.35;
                    (0.0055 - y.abs()).min(rect(c, true, [-1.0, 1.0], [0.035, 0.150]))
                });
            }
            if matches!(coat, Coat::Parka) || a.look.outfit == Outfit::HighVisibility {
                if a.look.outfit == Outfit::HighVisibility {
                    t.patch(mesh, m.band, [255; 3], 0.0026, |c| {
                        let limb = badge(c, [0.55, 0.74], 9.0);
                        let trunk = (0.026 - (c.base.z - 0.135).abs())
                            .max((0.026 - (c.base.z - 0.300).abs()).min(0.2))
                            .min(if c.arm > 0.0 { -1.0 } else { 1.0 });
                        let free = if d.open && c.base.x > 0.0 {
                            edge(c)
                        } else {
                            1.0
                        };
                        limb.max(trunk).min(free)
                    });
                } else if a.clothes == Clothes::Ski {
                    // A yoke in a second color, and a lift ticket.
                    t.patch(
                        mesh,
                        m.cloth(slot::ACCENT, Fabric::Nylon),
                        [255; 3],
                        0.002,
                        |c| {
                            let free = if d.open && c.base.x > 0.0 {
                                edge(c)
                            } else {
                                1.0
                            };
                            let yoke = if c.leg > -1.0 {
                                -1.0
                            } else if c.side != 0.0 {
                                (0.36 - c.arm) * 0.26
                            } else {
                                c.base.z - 0.40 - 0.10 * c.base.y.abs()
                            };
                            yoke.min(collar(c, 0.550, 0.598, 0.15)).min(free)
                        },
                    );
                    t.patch(mesh, m.paper, [244, 240, 226], 0.012, |c| {
                        rect(c, true, [0.088, 0.128], [-0.005, 0.055])
                    });
                }
            }
        }
    }
    if a.clothes != Clothes::Ski {
        name_tag(mesh, t, m, a);
    }
}

/// A pack on the back, with straps over the shoulders of `t`'s garment.
fn backpack(t: &Trim, m: &Materials, sk: &Skeleton, seed: u32) -> Mesh {
    let mut mesh = Mesh::default();
    let nylon = m.cloth(slot::ACCENT, Fabric::Nylon);
    t.patch(&mut mesh, nylon, [200; 3], 0.007, |c| {
        let y = c.base.y.abs();
        let center = lerp(0.092, 0.080, smoothstep(0.25, 0.5, c.base.z));
        let low = if c.base.x > 0.0 { 0.17 } else { 0.42 };
        (0.017 - (y - center).abs())
            .min(c.base.z - low)
            .min(if c.arm > 0.45 { -1.0 } else { 1.0 })
    });
    let back: Vec<Vec3> = t
        .cage
        .coords
        .iter()
        .zip(&t.garment.pos)
        .filter(|(c, _)| {
            c.arm < 0.0
                && c.base.x < 0.0
                && c.base.y.abs() < 0.10
                && (0.18..0.50).contains(&c.base.z)
        })
        .map(|(_, p)| *p)
        .collect();
    let deep = back.iter().map(|p| p.x).fold(0.0, f32::min);
    let mid = back.iter().map(|p| p.z).sum::<f32>() / back.len().max(1) as f32;
    let scale = lerp(1.0, sk.height / 1.7, 0.6);
    let half = Vec3::new(0.070, 0.148, 0.225) * scale;
    let center = Vec3::new(deep - half.x * 0.78, 0.0, mid - 0.02);
    crate::props::pack(
        &mut mesh,
        nylon,
        m,
        center,
        half,
        seed,
        Some(crate::bones::Bone::Chest),
    );
    mesh
}
