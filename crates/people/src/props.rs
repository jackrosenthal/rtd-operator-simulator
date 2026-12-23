//! Mobility aids, belongings, and what the hands hold.

use std::sync::{Arc, Mutex};

use glam::{Quat, Vec3};
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg32;
use rtd_passengers::{Bag, BagColor, BagKind, Guide, Item, Mobility, Rider, Vision};
use rtd_render::{Lod, MaterialId, MeshHandle, Uploader};

use crate::bones::Bone;
use crate::kit::{Kit, Y, bent, v};
use crate::materials::{Fabric, Materials};
use crate::mesh::Mesh;
use crate::noise::lerp;

/// Something carried, worn, pushed, or ridden, or the service animal beside a
/// person.  Colors are sRGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    Phone,
    Card,
    Cash,
    Book,
    Snack,
    Cup,
    /// Open in the rain, and furled otherwise.
    Umbrella {
        color: [u8; 3],
        open: bool,
    },
    Flowers,
    Flag {
        color: [u8; 3],
    },
    Cane,
    WhiteCane,
    Crutch,
    Walker,
    ManualWheelchair,
    PowerWheelchair,
    Scooter {
        color: [u8; 3],
    },
    Handbag {
        color: [u8; 3],
    },
    Tote {
        color: [u8; 3],
    },
    Groceries,
    ToolBag,
    /// A backpack on the lap or the floor.
    Backpack {
        color: [u8; 3],
    },
    Bedroll,
    Sack {
        color: [u8; 3],
    },
    FoldingCart,
    /// Luggage and ski gear, with length, width, and height in millimeters.
    Bag {
        kind: BagKind,
        color: [u8; 3],
        size: [u16; 3],
    },
    Skateboard,
    Bicycle {
        color: [u8; 3],
        electric: bool,
    },
    Stroller {
        color: [u8; 3],
        /// With a baby in the seat.  People take the baby out to fold the
        /// stroller, to soothe, and to sit.
        baby: bool,
    },
    PetCarrier {
        color: [u8; 3],
    },
    GuitarCase,
    ServiceDog,
    /// A baby in a blanket.
    Infant {
        color: [u8; 3],
    },
}

/// Where a prop's origin goes, and how the prop meets the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hold {
    /// Hangs upright from the fist, by a handle at the origin.
    Hang,
    /// Turns with the hand: fingers along -z, and the thumb along x.
    Hand,
    /// Reaches from the fist to the floor.
    Stick,
    /// Stands on the floor beside the person, with a hand at the top.
    Stand,
    /// Pushed or ridden, with the origin on the floor below the person.
    Roll,
    /// Walks along.
    Heel,
    /// Held against the chest by both arms.
    Arms,
}

impl Prop {
    pub(crate) fn hold(self) -> Hold {
        use Prop::*;
        match self {
            Phone | Card | Cash | Book => Hold::Hand,
            Snack
            | Cup
            | Umbrella { .. }
            | Flowers
            | Flag { .. }
            | Handbag { .. }
            | Tote { .. }
            | Groceries
            | ToolBag
            | Backpack { .. }
            | Bedroll
            | Sack { .. }
            | Skateboard
            | PetCarrier { .. }
            | GuitarCase => Hold::Hang,
            Cane | WhiteCane | Crutch => Hold::Stick,
            Bag { kind, .. } => match kind {
                BagKind::Duffel | BagKind::BootBag => Hold::Hang,
                _ => Hold::Stand,
            },
            Walker
            | ManualWheelchair
            | PowerWheelchair
            | Scooter { .. }
            | Bicycle { .. }
            | Stroller { .. }
            | FoldingCart => Hold::Roll,
            ServiceDog => Hold::Heel,
            Infant { .. } => Hold::Arms,
        }
    }

    /// Length, width, and height in meters.
    pub fn size(self) -> Vec3 {
        use Prop::*;
        match self {
            Phone => v(0.074, 0.009, 0.150),
            Card => v(0.054, 0.001, 0.086),
            Cash => v(0.066, 0.001, 0.156),
            Book => v(0.24, 0.03, 0.19),
            Snack => v(0.035, 0.022, 0.11),
            Cup => v(0.088, 0.088, 0.125),
            Umbrella { open: true, .. } => v(1.05, 1.05, 0.88),
            Umbrella { .. } => v(0.07, 0.07, 0.88),
            Flowers => v(0.2, 0.2, 0.42),
            Flag { .. } => v(0.42, 0.02, 0.75),
            Cane => v(0.13, 0.025, 0.92),
            WhiteCane => v(0.02, 0.02, 1.35),
            Crutch => v(0.05, 0.19, 1.28),
            Walker => v(0.62, 0.62, 0.92),
            ManualWheelchair => v(1.05, 0.65, 0.92),
            PowerWheelchair => v(1.08, 0.64, 1.18),
            Scooter { .. } => v(1.22, 0.60, 0.98),
            Handbag { .. } => v(0.30, 0.13, 0.22),
            Tote { .. } => v(0.38, 0.12, 0.38),
            Groceries => v(0.30, 0.19, 0.36),
            ToolBag => v(0.44, 0.24, 0.30),
            Backpack { .. } => v(0.30, 0.17, 0.46),
            Bedroll => v(0.52, 0.22, 0.22),
            Sack { .. } => v(0.44, 0.36, 0.62),
            FoldingCart => v(0.42, 0.46, 1.0),
            Bag { size, .. } => Vec3::from(size.map(|s| f32::from(s) / 1000.0)),
            Skateboard => v(0.80, 0.21, 0.11),
            Bicycle { .. } => v(1.74, 0.60, 1.04),
            Stroller { .. } => v(0.96, 0.58, 1.04),
            PetCarrier { .. } => v(0.45, 0.27, 0.28),
            GuitarCase => v(1.04, 0.13, 0.40),
            ServiceDog => v(1.0, 0.24, 0.80),
            Infant { .. } => v(0.22, 0.22, 0.52),
        }
    }

    pub(crate) fn of_bag(b: &Bag) -> Prop {
        Prop::Bag {
            kind: b.kind,
            color: match b.color {
                BagColor::Black => [38, 38, 42],
                BagColor::Gray => [118, 120, 124],
                BagColor::Blue => [38, 66, 118],
                BagColor::Red => [150, 34, 36],
                BagColor::Green => [48, 92, 66],
                BagColor::Purple => [92, 58, 112],
            },
            size: b.size.map(|s| (s * 1000.0).round() as u16),
        }
    }

    /// The mobility aid that a person rides or walks behind.
    pub(crate) fn aid(m: Mobility, seed: u64) -> Option<Prop> {
        Some(match m {
            Mobility::Unaided => return None,
            Mobility::ManualWheelchair => Prop::ManualWheelchair,
            Mobility::PowerWheelchair => Prop::PowerWheelchair,
            Mobility::Scooter => Prop::Scooter {
                color: [[158, 28, 32], [30, 62, 128], [70, 72, 78]][seed as usize % 3],
            },
            Mobility::Walker => Prop::Walker,
            Mobility::Cane => Prop::Cane,
            Mobility::Crutches => Prop::Crutch,
        })
    }

    /// Everything a rider has now, besides a worn backpack, the mobility
    /// aid, and what the activity puts into the hands.  Leaves out bags in a
    /// coach's bay.  A bike on the rack is the vehicle's to draw.
    pub fn of(rider: &Rider) -> Vec<Prop> {
        let p = &rider.person;
        let [_, _, accent] = p.look.colors;
        let mut out: Vec<Prop> = p
            .belongings
            .iter()
            .flat_map(|item| {
                let (prop, n) = match *item {
                    Item::Handbag => (Prop::Handbag { color: accent }, 1),
                    Item::ToteBag => (Prop::Tote { color: accent }, 1),
                    Item::GroceryBags { count } => (Prop::Groceries, count.min(3)),
                    Item::FoldingCart => (Prop::FoldingCart, 1),
                    Item::Bicycle { electric } => (
                        Prop::Bicycle {
                            color: accent,
                            electric,
                        },
                        1,
                    ),
                    Item::Stroller { .. } => (
                        Prop::Stroller {
                            color: accent,
                            baby: true,
                        },
                        1,
                    ),
                    Item::LargeBags { count } => (
                        Prop::Sack {
                            color: [52, 54, 58],
                        },
                        count.min(3),
                    ),
                    Item::Bedroll => (Prop::Bedroll, 1),
                    Item::ToolBag => (Prop::ToolBag, 1),
                    Item::Skateboard => (Prop::Skateboard, 1),
                    Item::Umbrella => (
                        Prop::Umbrella {
                            color: accent,
                            open: false,
                        },
                        1,
                    ),
                    Item::CoffeeCup => (Prop::Cup, 1),
                    Item::PetCarrier => (Prop::PetCarrier { color: accent }, 1),
                    Item::Flowers => (Prop::Flowers, 1),
                    Item::TeamFlag => (
                        Prop::Flag {
                            color: p.look.colors[0],
                        },
                        1,
                    ),
                    // Worn, in a pocket, or among `Rider::bags`.
                    Item::Backpack
                    | Item::Suitcase { .. }
                    | Item::Skis
                    | Item::Snowboard
                    | Item::Book
                    | Item::Phone
                    | Item::Laptop => return Vec::new(),
                };
                vec![prop; usize::from(n)]
            })
            .collect();
        out.extend(
            rider
                .bags
                .iter()
                .filter(|b| b.place == rtd_passengers::BagPlace::Hand)
                .map(Prop::of_bag),
        );
        match p.vision {
            Vision::Low { white_cane: true }
            | Vision::Blind {
                guide: Guide::WhiteCane,
            } => out.push(Prop::WhiteCane),
            Vision::Blind { guide: Guide::Dog } => out.push(Prop::ServiceDog),
            _ => {}
        }
        out
    }
}

/// How a piece of a prop moves against the rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Joint {
    Fixed,
    /// Rolls about y, with the radius in meters.
    Wheel(f32),
    /// Swings about y with the walk, at a phase from 0 to 1.
    Leg(f32),
    Head,
    Tail,
}

pub struct Piece {
    pub mesh: MeshHandle,
    pub pivot: Vec3,
    pub joint: Joint,
}

/// A prop's meshes, for drawing props which nobody holds, e.g., bikes on a
/// rack and bags in a bay.  Pieces are drawn at `pivot` in the prop's axes.
pub struct Model {
    pub pieces: Vec<Piece>,
    pub triangles: usize,
    uploader: Uploader,
}

impl Drop for Model {
    fn drop(&mut self) {
        for p in &self.pieces {
            self.uploader.free_mesh(p.mesh);
        }
    }
}

impl Model {
    pub(crate) fn new(up: &Uploader, m: &Materials, prop: Prop) -> Arc<Self> {
        let mut triangles = 0;
        let pieces = pieces(m, prop)
            .into_iter()
            .map(|(joint, pivot, mesh)| {
                triangles += mesh.triangle_count();
                let n = mesh.triangle_count();
                let lods = [
                    (n, 0.06),
                    ((n / 4).max(320), 0.02),
                    ((n / 16).max(60), 0.0015),
                ];
                let lods = lods.map(|(t, screen_size)| {
                    let mut data = mesh.simplified(t).finish(false);
                    data.skin = None;
                    Lod {
                        mesh: data,
                        screen_size,
                    }
                });
                Piece {
                    mesh: up.upload_lods(&lods),
                    pivot,
                    joint,
                }
            })
            .collect();
        Arc::new(Self {
            pieces,
            triangles,
            uploader: up.clone(),
        })
    }
}

type Made = (Joint, Vec3, Mesh);

const BLACK: [u8; 3] = [32, 32, 35];
const BABY: [u8; 3] = [214, 168, 140];
const STEEL: [u8; 3] = [196, 198, 202];
const Q: Quat = Quat::IDENTITY;

fn pieces(m: &Materials, prop: Prop) -> Vec<Made> {
    let mut mesh = Mesh::default();
    let mut extra: Vec<Made> = Vec::new();
    let mut k = Kit {
        mesh: &mut mesh,
        m,
        bone: Bone::Pelvis,
    };
    let size = prop.size();
    match prop {
        Prop::Phone => {
            let h = size / 2.0;
            // The palm is at y = 0, and the screen faces -y on the left.
            k.block(
                m.plastic,
                [30, 31, 34],
                v(0.0, -0.012, -0.012),
                v(h.x, h.y / 2.0 + 0.002, h.z),
                0.004,
                Q,
            );
            k.block(
                m.screen,
                [150, 176, 214],
                v(0.0, -0.0182, -0.012),
                v(h.x - 0.004, 0.0004, h.z - 0.006),
                0.0003,
                Q,
            );
        }
        Prop::Card => {
            // The reader's side shows; RTD's card is blue and green.
            k.block(
                m.plastic,
                [24, 92, 160],
                v(0.0, 0.0, -0.075),
                v(0.027, 0.0006, 0.043),
                0.0005,
                Q,
            );
            k.block(
                m.plastic,
                [110, 178, 74],
                v(-0.014, 0.0, -0.075),
                v(0.007, 0.0009, 0.043),
                0.0005,
                Q,
            );
        }
        Prop::Cash => {
            for i in 0..2 {
                let q = Quat::from_rotation_y(0.06 * i as f32);
                k.block(
                    m.paper,
                    [168, 180, 156],
                    v(0.0, 0.002 * i as f32, -0.08),
                    v(0.033, 0.0004, 0.078),
                    0.0003,
                    q,
                );
            }
        }
        Prop::Book => {
            // Open, between both hands: pages face -y.
            for s in [1.0, -1.0f32] {
                let q = Quat::from_rotation_z(-s * 0.22);
                k.block(
                    m.paper,
                    [94, 42, 40],
                    v(s * 0.064, 0.012, 0.0),
                    v(0.064, 0.0015, 0.095),
                    0.001,
                    q,
                );
                k.block(
                    m.paper,
                    [236, 230, 216],
                    v(s * 0.060, 0.003, 0.0),
                    v(0.058, 0.0075, 0.090),
                    0.003,
                    q,
                );
            }
        }
        Prop::Snack => {
            k.block(
                m.paper,
                [198, 60, 44],
                v(0.0, 0.0, 0.02),
                v(0.017, 0.011, 0.035),
                0.008,
                Q,
            );
            k.block(
                m.paper,
                [150, 104, 60],
                v(0.0, 0.0, 0.055),
                v(0.014, 0.009, 0.022),
                0.008,
                Q,
            );
        }
        Prop::Cup => {
            let body = [(0.0, -0.05), (0.028, -0.05), (0.038, 0.055), (0.0, 0.055)];
            k.turned(m.paper, [240, 238, 232], Vec3::ZERO, Vec3::Z, &body, 18);
            k.turned(
                m.paper,
                [148, 108, 72],
                Vec3::ZERO,
                Vec3::Z,
                &[(0.0318, -0.026), (0.0372, 0.026)],
                18,
            );
            let lid = [(0.041, 0.052), (0.041, 0.060), (0.036, 0.068), (0.0, 0.066)];
            k.turned(m.plastic, [34, 32, 32], Vec3::ZERO, Vec3::Z, &lid, 18);
        }
        Prop::Umbrella { color, open } => umbrella(&mut k, color, open),
        Prop::Flowers => {
            let mut r = Pcg32::seed_from_u64(5);
            let wrap = [(0.012, -0.12), (0.030, 0.02), (0.085, 0.16)];
            k.turned(m.paper, [214, 196, 160], Vec3::ZERO, Vec3::Z, &wrap, 14);
            for i in 0..14 {
                let a = i as f32 * 2.4;
                let d = 0.075 * (i as f32 / 14.0).sqrt();
                let p = v(
                    d * a.cos(),
                    d * a.sin(),
                    0.18 + r.random_range(-0.015..0.03) - d * 0.3,
                );
                let c = [
                    [214, 60, 84],
                    [240, 196, 70],
                    [236, 232, 236],
                    [160, 90, 178],
                ][i % 4];
                k.sweep(
                    m.paper,
                    c,
                    &[(p, [0.022, 0.022]), (p + Vec3::Z * 0.008, [0.018, 0.018])],
                    7,
                );
                k.tube(m.paper, [66, 108, 56], &[v(0.0, 0.0, -0.1), p], 0.0025);
            }
        }
        Prop::Flag { color } => {
            k.tube(
                m.plastic,
                [226, 222, 210],
                &[v(0.0, 0.0, -0.10), v(0.0, 0.0, 0.62)],
                0.005,
            );
            let n = 7;
            for i in 0..n {
                let x = |i: usize| i as f32 / n as f32 * 0.40;
                let y = |i: usize| 0.018 * (i as f32 * 1.2).sin() * i as f32 / 3.0;
                let (a, b) = (v(x(i), y(i), 0.0), v(x(i + 1), y(i + 1), 0.0));
                let mid = (a + b) / 2.0;
                let q = Quat::from_rotation_z((b - a).y.atan2((b - a).x));
                let half = v(a.distance(b) / 2.0 + 0.001, 0.0008, 0.13);
                k.block(
                    k.m.fabric(Fabric::Nylon),
                    color,
                    mid + v(0.0, 0.0, 0.48),
                    half,
                    0.0007,
                    q,
                );
            }
        }
        Prop::Cane => {
            // The origin is the grip; the tip lies along -z.
            let top = bent(
                &[
                    v(0.085, 0.0, -0.022),
                    v(0.055, 0.0, 0.0),
                    v(-0.045, 0.0, 0.002),
                ],
                0.03,
            );
            k.tube(m.plastic, [58, 40, 30], &top, 0.012);
            k.tube(
                m.metal,
                [92, 70, 56],
                &[v(0.03, 0.0, 0.0), v(0.03, 0.0, -0.87)],
                0.0095,
            );
            k.turned(
                m.rubber,
                BLACK,
                v(0.03, 0.0, -0.90),
                Vec3::Z,
                &[(0.0, 0.0), (0.019, 0.0), (0.014, 0.035), (0.0, 0.036)],
                10,
            );
        }
        Prop::WhiteCane => {
            k.tube(
                m.rubber,
                BLACK,
                &[v(0.0, 0.0, 0.12), v(0.0, 0.0, -0.12)],
                0.0115,
            );
            k.tube(
                m.plastic,
                [240, 240, 238],
                &[v(0.0, 0.0, -0.12), v(0.0, 0.0, -1.0)],
                0.0065,
            );
            k.tube(
                m.plastic,
                [206, 34, 34],
                &[v(0.0, 0.0, -1.0), v(0.0, 0.0, -1.20)],
                0.0066,
            );
            k.turned(
                m.plastic,
                [236, 236, 232],
                v(0.0, 0.0, -1.235),
                Vec3::Z,
                &[(0.0, 0.0), (0.013, 0.008), (0.015, 0.02), (0.006, 0.04)],
                10,
            );
        }
        Prop::Crutch => {
            // Two bows from the armrest to the handle, and one leg below.
            for s in [1.0, -1.0f32] {
                let bow = [
                    v(0.0, s * 0.092, 0.40),
                    v(0.0, s * 0.052, 0.02),
                    v(0.0, s * 0.042, -0.30),
                    v(0.0, s * 0.012, -0.52),
                ];
                k.tube(m.metal, STEEL, &bent(&bow, 0.12), 0.0105);
            }
            k.tube(
                m.metal,
                STEEL,
                &[v(0.0, 0.0, -0.45), v(0.0, 0.0, -0.86)],
                0.0115,
            );
            k.sweep(
                m.rubber,
                [70, 72, 78],
                &[
                    (v(0.0, -0.095, 0.40), [0.024, 0.017]),
                    (v(0.0, 0.0, 0.388), [0.024, 0.019]),
                    (v(0.0, 0.095, 0.40), [0.024, 0.017]),
                ],
                10,
            );
            k.tube(
                m.rubber,
                [84, 86, 92],
                &[v(0.0, -0.052, 0.0), v(0.0, 0.052, 0.0)],
                0.0165,
            );
            k.turned(
                m.rubber,
                BLACK,
                v(0.0, 0.0, -0.885),
                Vec3::Z,
                &[(0.0, 0.0), (0.024, 0.0), (0.016, 0.045), (0.0, 0.045)],
                10,
            );
        }
        Prop::Walker => rollator(&mut k, &mut extra),
        Prop::ManualWheelchair => wheelchair(&mut k, &mut extra),
        Prop::PowerWheelchair => power_chair(&mut k, &mut extra),
        Prop::Scooter { color } => scooter(&mut k, &mut extra, color),
        Prop::Handbag { color } => {
            let f = k.fabric(Fabric::Leather);
            k.block(f, color, v(0.0, 0.0, -0.26), v(0.15, 0.052, 0.10), 0.045, Q);
            k.block(
                f,
                color.map(|c| c / 2 + c / 4),
                v(0.0, 0.0, -0.205),
                v(0.152, 0.056, 0.05),
                0.04,
                Q,
            );
            k.block(
                m.metal,
                [212, 180, 110],
                v(0.0, 0.058, -0.235),
                v(0.014, 0.003, 0.010),
                0.002,
                Q,
            );
            for s in [1.0, -1.0f32] {
                k.strap(
                    color,
                    v(-0.09, s * 0.03, -0.17),
                    v(0.09, s * 0.03, -0.17),
                    0.17,
                    0.0055,
                );
            }
        }
        Prop::Tote { color } => {
            let f = k.fabric(Fabric::Denim);
            k.block(f, color, v(0.0, 0.0, -0.46), v(0.19, 0.055, 0.19), 0.05, Q);
            k.block(
                f,
                color.map(|c| c / 2),
                v(0.0, 0.0, -0.285),
                v(0.175, 0.044, 0.02),
                0.012,
                Q,
            );
            for s in [1.0, -1.0f32] {
                k.strap(
                    color,
                    v(-0.085, s * 0.052, -0.33),
                    v(0.085, s * 0.052, -0.33),
                    0.33,
                    0.007,
                );
            }
        }
        Prop::Groceries => {
            // A thin sack around round and square things.
            let f = k.fabric(Fabric::Nylon);
            k.sweep(
                f,
                [226, 226, 220],
                &[
                    (v(0.0, 0.0, -0.38), [0.10, 0.07]),
                    (v(0.0, 0.0, -0.33), [0.142, 0.094]),
                    (v(0.0, 0.0, -0.20), [0.132, 0.086]),
                    (v(0.0, 0.0, -0.13), [0.085, 0.05]),
                ],
                14,
            );
            k.block(
                f,
                [226, 226, 220],
                v(0.05, 0.03, -0.31),
                v(0.085, 0.065, 0.07),
                0.03,
                Quat::from_rotation_z(0.4),
            );
            k.block(
                m.paper,
                [70, 128, 62],
                v(-0.05, 0.0, -0.13),
                v(0.035, 0.03, 0.05),
                0.028,
                Q,
            );
            for s in [1.0, -1.0f32] {
                k.strap(
                    [226, 226, 220],
                    v(-0.075, s * 0.03, -0.13),
                    v(0.075, s * 0.03, -0.13),
                    0.13,
                    0.006,
                );
            }
        }
        Prop::ToolBag => {
            let f = k.fabric(Fabric::Denim);
            k.block(
                f,
                [70, 62, 50],
                v(0.0, 0.0, -0.22),
                v(0.22, 0.11, 0.115),
                0.035,
                Q,
            );
            k.block(
                f,
                [176, 124, 48],
                v(0.0, 0.0, -0.32),
                v(0.223, 0.113, 0.02),
                0.015,
                Q,
            );
            for i in 0..4 {
                k.block(
                    f,
                    [84, 74, 60],
                    v(-0.15 + 0.10 * i as f32, 0.115, -0.24),
                    v(0.042, 0.012, 0.065),
                    0.01,
                    Q,
                );
            }
            k.tube(
                m.metal,
                STEEL,
                &bent(
                    &[
                        v(-0.18, 0.0, -0.11),
                        v(-0.14, 0.0, 0.0),
                        v(0.14, 0.0, 0.0),
                        v(0.18, 0.0, -0.11),
                    ],
                    0.04,
                ),
                0.008,
            );
            k.tube(
                m.rubber,
                BLACK,
                &[v(-0.07, 0.0, 0.0), v(0.07, 0.0, 0.0)],
                0.014,
            );
        }
        Prop::Backpack { color } => {
            let f = k.fabric(Fabric::Nylon);
            pack(
                k.mesh,
                f,
                m,
                v(0.0, 0.0, -0.27),
                v(0.075, 0.15, 0.225),
                3,
                None,
            );
            for v in &mut k.mesh.vertices {
                let tint = v.color;
                for (c, by) in v.color.iter_mut().zip(color) {
                    *c = (u16::from(*c) * u16::from(by) / 255) as u8;
                }
                v.color[3] = tint[3];
            }
        }
        Prop::Bedroll => {
            let f = k.fabric(Fabric::Nylon);
            k.sweep(
                f,
                [66, 82, 70],
                &[
                    (v(-0.24, 0.0, -0.22), [0.10, 0.10]),
                    (v(0.24, 0.0, -0.22), [0.10, 0.10]),
                ],
                18,
            );
            for x in [-0.15, 0.15] {
                k.turned(
                    f,
                    BLACK,
                    v(x - 0.012, 0.0, -0.22),
                    Vec3::X,
                    &[(0.103, 0.0), (0.103, 0.024)],
                    18,
                );
            }
            k.strap(
                BLACK,
                v(-0.15, 0.0, -0.12),
                v(0.15, 0.0, -0.12),
                0.12,
                0.008,
            );
        }
        Prop::Sack { color } => {
            let f = k.fabric(Fabric::Nylon);
            k.sweep(
                f,
                color,
                &[
                    (v(0.0, 0.0, -0.56), [0.16, 0.13]),
                    (v(0.01, 0.0, -0.46), [0.21, 0.17]),
                    (v(0.0, 0.01, -0.28), [0.19, 0.155]),
                    (v(0.0, 0.0, -0.13), [0.09, 0.07]),
                    (v(0.0, 0.0, -0.05), [0.025, 0.022]),
                    (v(0.0, 0.0, 0.03), [0.05, 0.03]),
                ],
                16,
            );
            for vert in &mut k.mesh.vertices {
                let q = vert.pos;
                vert.pos += vert.normal * 0.014 * crate::noise::noise(q * 11.0, 3);
            }
            k.mesh.smooth(0);
        }
        Prop::FoldingCart => folding_cart(&mut k, &mut extra),
        Prop::Bag { kind, color, .. } => bag(&mut k, &mut extra, kind, color, size),
        Prop::Skateboard => {
            // Carried by a truck, with the deck against the leg.
            let grip = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
            let c = v(-0.24, 0.0, -0.09);
            k.block(
                m.rubber,
                [40, 40, 42],
                c,
                v(0.30, 0.100, 0.005),
                0.004,
                grip,
            );
            for s in [1.0, -1.0f32] {
                let q = grip * Quat::from_rotation_y(-s * 0.35);
                k.block(
                    m.rubber,
                    [40, 40, 42],
                    c + v(s * 0.345, 0.018, 0.0),
                    v(0.055, 0.092, 0.005),
                    0.004,
                    q,
                );
                k.tube(
                    m.metal,
                    STEEL,
                    &[
                        c + v(s * 0.20, 0.045, -0.075),
                        c + v(s * 0.20, 0.045, 0.075),
                    ],
                    0.008,
                );
                for z in [0.082, -0.082] {
                    k.turned(
                        m.plastic,
                        [226, 220, 196],
                        c + v(s * 0.20, 0.045, z - 0.014),
                        Vec3::Z,
                        &[(0.0, 0.0), (0.026, 0.0), (0.026, 0.028), (0.0, 0.028)],
                        12,
                    );
                }
            }
        }
        Prop::Bicycle { color, electric } => bicycle(&mut k, &mut extra, color, electric),
        Prop::Stroller { color, baby } => stroller(&mut k, &mut extra, color, baby),
        Prop::PetCarrier { color } => {
            let f = k.fabric(Fabric::Nylon);
            k.block(
                f,
                color,
                v(0.0, 0.0, -0.21),
                v(0.225, 0.135, 0.135),
                0.055,
                Q,
            );
            for (c, h) in [
                (v(0.226, 0.0, -0.20), v(0.003, 0.085, 0.08)),
                (v(0.0, 0.136, -0.20), v(0.14, 0.003, 0.07)),
                (v(0.0, -0.136, -0.20), v(0.14, 0.003, 0.07)),
            ] {
                k.block(m.rubber, [24, 24, 27], c, h, 0.002, Q);
            }
            for s in [1.0, -1.0f32] {
                k.strap(
                    BLACK,
                    v(-0.09, s * 0.10, -0.08),
                    v(0.09, s * 0.10, -0.08),
                    0.085,
                    0.008,
                );
            }
        }
        Prop::GuitarCase => {
            let f = k.fabric(Fabric::Leather);
            let c = v(-0.06, 0.0, -0.20);
            let shape = [
                (c + v(-0.40, 0.0, 0.0), [0.055, 0.14]),
                (c + v(-0.28, 0.0, 0.0), [0.062, 0.195]),
                (c + v(-0.14, 0.0, 0.0), [0.062, 0.145]),
                (c + v(-0.02, 0.0, 0.0), [0.060, 0.155]),
                (c + v(0.08, 0.0, 0.0), [0.055, 0.085]),
                (c + v(0.42, 0.0, 0.0), [0.050, 0.065]),
                (c + v(0.56, 0.0, 0.0), [0.050, 0.080]),
            ];
            k.sweep(f, [36, 32, 30], &shape, 16);
            k.strap(
                BLACK,
                v(-0.07, 0.0, -0.05),
                v(0.07, 0.0, -0.05),
                0.05,
                0.011,
            );
        }
        Prop::ServiceDog => dog(&mut k, &mut extra),
        Prop::Infant { color } => {
            let f = k.fabric(Fabric::Fleece);
            // Upright against a shoulder at -x, with the face turned in.
            k.sweep(
                f,
                color,
                &[
                    (v(0.0, 0.0, -0.15), [0.070, 0.062]),
                    (v(0.012, 0.0, -0.06), [0.082, 0.074]),
                    (v(0.008, 0.0, 0.05), [0.074, 0.066]),
                    (v(-0.004, 0.0, 0.115), [0.046, 0.044]),
                ],
                18,
            );
            for s in [1.0, -1.0f32] {
                // Knees drawn up, and arms around the shoulder.
                k.sweep(
                    f,
                    color,
                    &[
                        (v(-0.005, s * 0.045, -0.165), [0.044, 0.044]),
                        (v(0.018, s * 0.098, -0.150), [0.038, 0.038]),
                        (v(-0.030, s * 0.112, -0.200), [0.032, 0.032]),
                        (v(-0.052, s * 0.104, -0.262), [0.027, 0.027]),
                        (v(-0.026, s * 0.108, -0.284), [0.025, 0.021]),
                    ],
                    10,
                );
                k.sweep(
                    f,
                    color,
                    &[
                        (v(0.004, s * 0.062, 0.076), [0.033, 0.033]),
                        (v(-0.018, s * 0.106, 0.058), [0.028, 0.028]),
                        (v(-0.066, s * 0.112, 0.082), [0.023, 0.023]),
                    ],
                    10,
                );
            }
            let head = v(-0.022, 0.0, 0.180);
            k.sweep(
                m.skin,
                BABY,
                &[
                    (head + v(-0.008, 0.0, -0.030), [0.046, 0.050]),
                    (head + v(0.0, 0.0, 0.0), [0.059, 0.064]),
                    (head + v(0.0, 0.0, 0.025), [0.060, 0.066]),
                ],
                18,
            );
            let knit = k.fabric(Fabric::Knit);
            let hat = color.map(|c| 255 - (255 - c) / 3);
            k.sweep(
                knit,
                hat,
                &[
                    (head + v(0.006, 0.0, 0.004), [0.064, 0.066]),
                    (head + v(0.006, 0.0, 0.020), [0.066, 0.070]),
                    (head + v(0.006, 0.0, 0.040), [0.062, 0.066]),
                ],
                18,
            );
        }
    }
    let mut out = vec![(Joint::Fixed, Vec3::ZERO, mesh)];
    out.extend(extra);
    out
}

/// Builds a piece about a pivot of its own.
fn piece(k: &Kit, out: &mut Vec<Made>, joint: Joint, pivot: Vec3, f: impl FnOnce(&mut Kit)) {
    let mut mesh = Mesh::default();
    f(&mut Kit {
        mesh: &mut mesh,
        m: k.m,
        bone: k.bone,
    });
    out.push((joint, pivot, mesh));
}

/// A backpack against a back at +x.
pub(crate) fn pack(
    mesh: &mut Mesh,
    nylon: MaterialId,
    m: &Materials,
    center: Vec3,
    half: Vec3,
    seed: u32,
    bone: Option<Bone>,
) {
    let mut k = Kit {
        mesh,
        m,
        bone: bone.unwrap_or(Bone::Pelvis),
    };
    let all = [255; 3];
    let h = half;
    k.block(nylon, all, center, h, 0.062, Q);
    // Front pocket, side pockets, and the zippers between.
    let low = center + v(-h.x * 0.86, 0.0, -h.z * 0.30);
    k.block(
        nylon,
        [226; 3],
        low,
        v(h.x * 0.42, h.y * 0.80, h.z * 0.56),
        0.035,
        Q,
    );
    if seed.is_multiple_of(3) {
        let top = center + v(-h.x * 0.80, 0.0, h.z * 0.55);
        k.block(
            nylon,
            [236; 3],
            top,
            v(h.x * 0.34, h.y * 0.66, h.z * 0.20),
            0.024,
            Q,
        );
    }
    for s in [1.0, -1.0f32] {
        let side = center + v(-0.004, s * h.y * 0.96, -h.z * 0.55);
        k.block(
            nylon,
            [196; 3],
            side,
            v(h.x * 0.52, 0.018, h.z * 0.36),
            0.012,
            Q,
        );
    }
    let arc: Vec<Vec3> = (0..=16)
        .map(|i| {
            let a = i as f32 / 16.0 * std::f32::consts::PI;
            let (s, c) = a.sin_cos();
            center
                + v(
                    -h.x * 0.30,
                    c * (h.y + 0.001),
                    h.z * lerp(-0.05, 1.003, s.powf(0.45)),
                )
        })
        .collect();
    k.tube(m.rubber, [40, 40, 44], &arc, 0.0032);
    let top = center + v(h.x * 0.55, 0.0, h.z);
    k.strap([180; 3], top - Y * 0.035, top + Y * 0.035, 0.035, 0.006);
}

fn umbrella(k: &mut Kit, color: [u8; 3], open: bool) {
    let m = k.m;
    k.tube(
        m.metal,
        [150, 152, 156],
        &[v(0.0, 0.0, 0.0), v(0.0, 0.0, 0.74)],
        0.0055,
    );
    let hook = bent(
        &[
            v(0.0, 0.0, 0.06),
            v(0.0, 0.0, -0.10),
            v(0.055, 0.0, -0.10),
            v(0.055, 0.0, -0.05),
        ],
        0.028,
    );
    k.tube(m.plastic, [36, 28, 24], &hook, 0.011);
    let f = k.fabric(Fabric::Nylon);
    if !open {
        let furled = [
            (v(0.0, 0.0, 0.16), [0.030, 0.026]),
            (v(0.0, 0.0, 0.40), [0.026, 0.024]),
            (v(0.0, 0.0, 0.70), [0.010, 0.010]),
        ];
        k.sweep(f, color, &furled, 10);
        return;
    }
    const RIBS: u32 = 8;
    let point = |a: f32, t: f32, inner: f32| {
        // Cloth sags between the ribs, and dips toward the rim.
        let rib = (a * RIBS as f32 / 2.0).cos().abs();
        let r = 0.53 * t * lerp(0.955, 1.0, rib) - inner;
        v(
            r * a.cos(),
            r * a.sin(),
            0.74 - 0.19 * t.powf(1.9) - 0.012 * (1.0 - rib) * t - inner,
        )
    };
    for (inner, shade, flip) in [(0.0, 1.0, false), (0.002, 0.45, true)] {
        let tint = color.map(|c| (f32::from(c) * shade) as u8);
        let start = k.mesh.vertices.len();
        let (rows, cols) = (6u32, RIBS * 4);
        for i in 0..=rows {
            for j in 0..=cols {
                let a = j as f32 / cols as f32 * std::f32::consts::TAU;
                let p = point(a, i as f32 / rows as f32, inner);
                let n = if flip { Vec3::NEG_Z } else { Vec3::Z };
                let uv = glam::Vec2::new(p.x, p.y) * 2.0;
                k.mesh
                    .push(crate::mesh::Vertex::on(k.bone, p, n, uv).tint(tint));
            }
        }
        for i in 0..rows {
            for j in 0..cols {
                let q = start as u32 + i * (cols + 1) + j;
                let quad = [q, q + cols + 1, q + cols + 2, q + 1];
                let quad = if flip {
                    [quad[3], quad[2], quad[1], quad[0]]
                } else {
                    quad
                };
                k.mesh.quad(f, quad);
            }
        }
        k.mesh.smooth(start);
    }
    for i in 0..RIBS {
        let a = i as f32 / RIBS as f32 * std::f32::consts::TAU;
        let line: Vec<Vec3> = (0..=5).map(|t| point(a, t as f32 / 5.0, 0.005)).collect();
        k.tube(m.metal, STEEL, &line, 0.0016);
        k.tube(
            m.metal,
            STEEL,
            &[v(0.0, 0.0, 0.46), point(a, 0.5, 0.006)],
            0.0016,
        );
    }
}

fn bag(k: &mut Kit, out: &mut Vec<Made>, kind: BagKind, color: [u8; 3], size: Vec3) {
    let m = k.m;
    let (l, w, h) = (size.x, size.y, size.z);
    match kind {
        BagKind::CarryOn | BagKind::Checked => {
            // Stands on wheels, with the wide side toward y.  The pull-up
            // handle is outside the size.
            let hard = color[0] > 60;
            let body = if hard {
                m.plastic
            } else {
                k.fabric(Fabric::Nylon)
            };
            let r = 0.032;
            let box_h = (h - 2.0 * r + 0.012) / 2.0;
            let c = v(0.0, 0.0, h - box_h);
            k.block(body, color, c, v(w / 2.0, l / 2.0, box_h), 0.045, Q);
            let dark = color.map(|c| (f32::from(c) * 0.72) as u8);
            if hard {
                for i in 0..5 {
                    let y = (i as f32 - 2.0) * l * 0.155;
                    k.block(
                        body,
                        dark,
                        c + v(0.0, y, 0.0),
                        v(w / 2.0 + 0.0025, 0.008, box_h * 0.86),
                        0.002,
                        Q,
                    );
                }
            } else {
                k.block(
                    body,
                    dark,
                    c + v(w / 2.0, 0.0, -box_h * 0.25),
                    v(0.016, l * 0.40, box_h * 0.58),
                    0.015,
                    Q,
                );
                k.block(
                    body,
                    dark,
                    c + v(w / 2.0, 0.0, box_h * 0.62),
                    v(0.014, l * 0.38, box_h * 0.20),
                    0.013,
                    Q,
                );
            }
            k.strap(
                BLACK,
                c + v(0.0, -0.06, box_h),
                c + v(0.0, 0.06, box_h),
                0.022,
                0.008,
            );
            let pull = 0.98f32.max(h + 0.28);
            let x = -w * 0.30;
            for s in [1.0, -1.0f32] {
                k.tube(
                    m.metal,
                    STEEL,
                    &[v(x, s * l * 0.22, h - 0.05), v(x, s * l * 0.22, pull)],
                    0.0065,
                );
            }
            k.tube(
                m.plastic,
                BLACK,
                &[v(x, -l * 0.25, pull), v(x, l * 0.25, pull)],
                0.0125,
            );
            for sx in [1.0, -1.0f32] {
                for sy in [1.0, -1.0f32] {
                    let at = v(sx * (w / 2.0 - 0.038), sy * (l / 2.0 - 0.045), r);
                    piece(k, out, Joint::Wheel(r), at, |k| {
                        k.wheel(Vec3::ZERO, r, 0.012, 0, [70, 70, 74])
                    });
                }
            }
        }
        BagKind::Duffel => {
            let f = k.fabric(Fabric::Nylon);
            let c = v(0.0, 0.0, -0.10 - h / 2.0);
            let r = [w / 2.0, h / 2.0];
            // Rounded ends reach past the path by the smaller radius.
            let end = Vec3::X * (l / 2.0 - r[0].min(r[1]));
            k.sweep(
                f,
                color,
                &[
                    (c - end, r),
                    (c + v(0.0, 0.0, -0.01), [r[0] * 1.02, r[1] * 0.97]),
                    (c + end, r),
                ],
                20,
            );
            k.tube(
                m.rubber,
                BLACK,
                &[
                    c + v(-l * 0.36, 0.0, h / 2.0),
                    c + v(l * 0.36, 0.0, h / 2.0),
                ],
                0.005,
            );
            for s in [1.0, -1.0f32] {
                k.strap(
                    BLACK,
                    c + v(-l * 0.18, s * w * 0.40, h * 0.30),
                    c + v(l * 0.18, s * w * 0.40, h * 0.30),
                    0.10 + h * 0.20,
                    0.010,
                );
            }
        }
        BagKind::BootBag => {
            let f = k.fabric(Fabric::Nylon);
            let c = v(0.0, 0.0, -0.08 - h / 2.0);
            k.block(f, color, c, v(l / 2.0, w / 2.0, h / 2.0), 0.09, Q);
            k.block(
                f,
                BLACK,
                c - Vec3::Z * h * 0.40,
                v(l / 2.0 + 0.003, w / 2.0 + 0.003, h * 0.10),
                0.05,
                Q,
            );
            k.block(
                f,
                color.map(|c| c / 2 + 20),
                c + v(0.0, w / 2.0, 0.02),
                v(l * 0.34, 0.02, h * 0.28),
                0.018,
                Q,
            );
            k.strap(
                BLACK,
                v(-0.07, 0.0, -0.09),
                v(0.07, 0.0, -0.09),
                0.09,
                0.011,
            );
        }
        BagKind::Skis => {
            // Upright on the tails, bases together.
            for s in [1.0, -1.0f32] {
                let half = l / 2.0;
                for i in 0..12 {
                    let z = |i: usize| i as f32 / 12.0 * (l - 0.03);
                    let curve = |z: f32| {
                        let tip = ((z - (l - 0.20)) / 0.20).max(0.0);
                        s * (0.006
                            + 0.055 * tip * tip
                            + 0.010 * (1.0 - ((z - half) / half).powi(2)))
                    };
                    let (a, b) = (v(0.0, curve(z(i)), z(i)), v(0.0, curve(z(i + 1)), z(i + 1)));
                    let t = (i as f32 + 0.5) / 12.0;
                    let wide =
                        0.036 + 0.014 * (2.0 * t - 1.0).powi(2) - if i == 11 { 0.012 } else { 0.0 };
                    let q = Quat::from_rotation_arc(Vec3::Z, (b - a).normalize());
                    let tint = if i == 5 { [226, 226, 224] } else { color };
                    k.block(
                        m.plastic,
                        tint,
                        (a + b) / 2.0,
                        v(wide, 0.0055, a.distance(b) / 2.0 + 0.004),
                        0.003,
                        q,
                    );
                }
                // Toe and heel pieces of the binding.
                for (z, d) in [(l * 0.36, 0.030), (l * 0.52, 0.034)] {
                    k.block(
                        m.plastic,
                        [44, 44, 48],
                        v(0.0, s * (0.020 + d), z),
                        v(0.030, d, 0.045),
                        0.012,
                        Q,
                    );
                    k.block(
                        m.metal,
                        STEEL,
                        v(0.0, s * (0.022 + 2.0 * d), z),
                        v(0.020, 0.008, 0.030),
                        0.006,
                        Q,
                    );
                }
            }
            for z in [l * 0.20, l * 0.72] {
                k.block(
                    k.m.fabric(Fabric::Nylon),
                    BLACK,
                    v(0.0, 0.0, z),
                    v(0.044, 0.026, 0.016),
                    0.010,
                    Q,
                );
            }
        }
        BagKind::SkiPoles => {
            for s in [1.0, -1.0f32] {
                let y = s * 0.022;
                k.tube(
                    m.metal,
                    color,
                    &[v(0.0, y, 0.0), v(0.0, y * 0.8, l - 0.12)],
                    0.0075,
                );
                k.tube(
                    m.rubber,
                    BLACK,
                    &[v(0.0, y * 0.8, l - 0.13), v(0.0, y * 0.8, l)],
                    0.0155,
                );
                k.turned(
                    m.plastic,
                    BLACK,
                    v(0.0, y, 0.055),
                    Vec3::Z,
                    &[(0.0, 0.0), (0.032, 0.004), (0.032, 0.010), (0.0, 0.014)],
                    12,
                );
                k.strap(
                    BLACK,
                    v(-0.012, y, l - 0.01),
                    v(0.012, y, l - 0.01),
                    -0.14,
                    0.004,
                );
            }
        }
        BagKind::Snowboard => {
            for i in 0..14 {
                let z = |i: usize| i as f32 / 14.0 * l;
                let y = |z: f32| {
                    let e = ((z - l / 2.0).abs() - (l / 2.0 - 0.17)).max(0.0) / 0.17;
                    0.045 * e * e
                };
                let (a, b) = (v(0.0, y(z(i)), z(i)), v(0.0, y(z(i + 1)), z(i + 1)));
                let t = ((i as f32 + 0.5) / 14.0 * 2.0 - 1.0).abs();
                let wide = w / 2.0
                    * (0.86 + 0.14 * (t * 1.25).min(1.0))
                    * (1.0 - ((t - 0.80).max(0.0) / 0.24).powi(2))
                        .max(0.25)
                        .sqrt();
                let q = Quat::from_rotation_arc(Vec3::Z, (b - a).normalize());
                let tint = if (6..8).contains(&i) {
                    [214, 212, 204]
                } else {
                    color
                };
                k.block(
                    m.plastic,
                    tint,
                    (a + b) / 2.0,
                    v(wide, 0.0055, a.distance(b) / 2.0 + 0.004),
                    0.004,
                    q,
                );
            }
            for z in [l * 0.36, l * 0.64] {
                let q = Quat::from_rotation_y(0.2 * (z - l / 2.0).signum());
                k.block(
                    m.plastic,
                    [40, 40, 44],
                    v(0.0, 0.018, z),
                    v(0.115, 0.010, 0.05),
                    0.008,
                    q,
                );
                k.block(
                    m.plastic,
                    [40, 40, 44],
                    v(-0.085, 0.065, z),
                    v(0.014, 0.055, 0.060),
                    0.010,
                    q,
                );
                k.tube(
                    k.m.fabric(Fabric::Leather),
                    [60, 60, 66],
                    &bent(
                        &[
                            v(-0.02, 0.02, z - 0.055),
                            v(-0.01, 0.10, z - 0.04),
                            v(-0.01, 0.10, z + 0.04),
                            v(-0.02, 0.02, z + 0.055),
                        ],
                        0.05,
                    ),
                    0.012,
                );
            }
        }
    }
}

fn wheelchair(k: &mut Kit, out: &mut Vec<Made>) {
    let m = k.m;
    let frame = [44, 46, 52];
    let axle = v(-0.02, 0.0, 0.305);
    for s in [1.0, -1.0f32] {
        let y = s * 0.225;
        let wheel = axle + Y * s * 0.29;
        piece(k, out, Joint::Wheel(0.305), wheel, |k| {
            k.wheel(Vec3::ZERO, 0.305, 0.013, 24, STEEL);
            let hoop: Vec<Vec3> = (0..28)
                .map(|i| {
                    let (sn, c) = (i as f32 / 28.0 * std::f32::consts::TAU).sin_cos();
                    v(0.262 * c, s * 0.026, 0.262 * sn)
                })
                .collect();
            k.ring(m.metal, STEEL, &hoop, 0.0085);
        });
        let caster = v(0.33, s * 0.215, 0.065);
        piece(k, out, Joint::Wheel(0.065), caster, |k| {
            k.wheel(Vec3::ZERO, 0.065, 0.013, 0, [90, 92, 96])
        });
        k.tube(
            m.metal,
            frame,
            &[
                v(0.33, s * 0.24, 0.065),
                v(0.345, s * 0.24, 0.17),
                v(0.345, s * 0.215, 0.19),
            ],
            0.008,
        );
        // Back post, seat rail, and the bend down to the footplate.
        let side = [
            v(-0.28, y, 0.93),
            v(-0.24, y, 0.86),
            v(-0.20, y, 0.45),
            v(0.30, y, 0.47),
            v(0.40, y * 0.92, 0.42),
            v(0.47, y * 0.72, 0.14),
        ];
        k.tube(m.metal, frame, &bent(&side, 0.06), 0.0125);
        k.tube(
            m.metal,
            frame,
            &bent(
                &[
                    v(-0.20, y, 0.46),
                    v(-0.19, y, 0.20),
                    v(0.345, y, 0.20),
                    v(0.33, y, 0.46),
                ],
                0.04,
            ),
            0.011,
        );
        k.tube(
            m.rubber,
            BLACK,
            &[v(-0.36, y, 0.935), v(-0.27, y, 0.925)],
            0.0165,
        );
        k.tube(
            m.metal,
            frame,
            &bent(
                &[
                    v(-0.16, s * 0.245, 0.46),
                    v(-0.16, s * 0.245, 0.68),
                    v(0.20, s * 0.245, 0.68),
                    v(0.20, s * 0.245, 0.46),
                ],
                0.05,
            ),
            0.0095,
        );
        k.block(
            k.m.fabric(Fabric::Leather),
            BLACK,
            v(0.01, s * 0.245, 0.70),
            v(0.13, 0.024, 0.015),
            0.013,
            Q,
        );
        // Side guard.
        k.block(
            m.plastic,
            [40, 42, 46],
            v(0.0, s * 0.243, 0.57),
            v(0.15, 0.003, 0.09),
            0.002,
            Q,
        );
        k.block(
            m.plastic,
            BLACK,
            v(0.50, s * 0.085, 0.115),
            v(0.075, 0.075, 0.008),
            0.006,
            Quat::from_rotation_y(-0.12),
        );
    }
    k.tube(m.metal, frame, &[axle - Y * 0.27, axle + Y * 0.27], 0.012);
    for s in [1.0, -1.0f32] {
        k.tube(
            m.metal,
            frame,
            &[v(0.05, -s * 0.21, 0.21), v(0.05, s * 0.21, 0.45)],
            0.0095,
        );
    }
    let f = k.fabric(Fabric::Nylon);
    k.block(
        f,
        [38, 40, 46],
        v(0.06, 0.0, 0.455),
        v(0.24, 0.215, 0.028),
        0.022,
        Q,
    );
    k.block(
        f,
        [34, 36, 42],
        v(-0.225, 0.0, 0.66),
        v(0.014, 0.215, 0.20),
        0.010,
        Quat::from_rotation_y(-0.09),
    );
    // A pouch behind the back.
    k.block(
        f,
        [48, 50, 56],
        v(-0.265, 0.0, 0.60),
        v(0.022, 0.15, 0.11),
        0.018,
        Q,
    );
}

fn power_chair(k: &mut Kit, out: &mut Vec<Made>) {
    let m = k.m;
    let shroud = [150, 30, 34];
    for s in [1.0, -1.0f32] {
        for (x, r, tire) in [
            (0.02, 0.175, 0.042),
            (0.36, 0.075, 0.022),
            (-0.36, 0.075, 0.022),
        ] {
            let y = if r > 0.1 { 0.265 } else { 0.20 };
            piece(k, out, Joint::Wheel(r), v(x, s * y, r), |k| {
                k.wheel(Vec3::ZERO, r, tire, 0, [120, 122, 126])
            });
        }
        k.block(
            m.plastic,
            shroud,
            v(0.02, s * 0.165, 0.27),
            v(0.20, 0.045, 0.085),
            0.04,
            Q,
        );
        k.tube(
            m.metal,
            BLACK,
            &[v(0.0, s * 0.18, 0.20), v(0.36, s * 0.18, 0.16)],
            0.018,
        );
        k.tube(
            m.metal,
            BLACK,
            &[v(0.0, s * 0.18, 0.20), v(-0.36, s * 0.18, 0.16)],
            0.018,
        );
        k.tube(
            m.metal,
            BLACK,
            &bent(
                &[
                    v(-0.20, s * 0.24, 0.52),
                    v(-0.20, s * 0.275, 0.68),
                    v(0.10, s * 0.275, 0.69),
                ],
                0.05,
            ),
            0.012,
        );
        k.block(
            k.m.fabric(Fabric::Leather),
            BLACK,
            v(0.05, s * 0.275, 0.705),
            v(0.17, 0.034, 0.018),
            0.016,
            Q,
        );
    }
    k.block(
        m.plastic,
        BLACK,
        v(-0.02, 0.0, 0.24),
        v(0.26, 0.16, 0.10),
        0.03,
        Q,
    );
    k.block(
        m.metal,
        [60, 62, 66],
        v(0.0, 0.0, 0.38),
        v(0.10, 0.10, 0.06),
        0.02,
        Q,
    );
    let f = k.fabric(Fabric::Leather);
    k.block(
        f,
        [40, 40, 44],
        v(0.05, 0.0, 0.445),
        v(0.25, 0.23, 0.045),
        0.04,
        Q,
    );
    let lean = Quat::from_rotation_y(-0.12);
    k.block(
        f,
        [40, 40, 44],
        v(-0.245, 0.0, 0.76),
        v(0.040, 0.215, 0.27),
        0.038,
        lean,
    );
    k.block(
        f,
        [40, 40, 44],
        v(-0.30, 0.0, 1.11),
        v(0.036, 0.13, 0.065),
        0.034,
        lean,
    );
    k.tube(
        m.metal,
        STEEL,
        &[v(-0.29, 0.0, 0.98), v(-0.31, 0.0, 1.12)],
        0.009,
    );
    k.block(
        m.plastic,
        BLACK,
        v(0.50, 0.0, 0.105),
        v(0.115, 0.17, 0.011),
        0.009,
        Quat::from_rotation_y(-0.10),
    );
    k.tube(
        m.metal,
        BLACK,
        &[v(0.28, 0.0, 0.33), v(0.42, 0.0, 0.12)],
        0.02,
    );
    // The joystick box, on the right arm.
    k.block(
        m.plastic,
        [36, 38, 42],
        v(0.27, -0.275, 0.725),
        v(0.060, 0.034, 0.020),
        0.012,
        Q,
    );
    k.tube(
        m.rubber,
        BLACK,
        &[v(0.30, -0.275, 0.735), v(0.30, -0.275, 0.785)],
        0.006,
    );
    k.sweep(
        m.rubber,
        BLACK,
        &[
            (v(0.30, -0.275, 0.788), [0.012, 0.012]),
            (v(0.30, -0.275, 0.798), [0.012, 0.012]),
        ],
        8,
    );
}

fn scooter(k: &mut Kit, out: &mut Vec<Made>, color: [u8; 3]) {
    let m = k.m;
    for s in [1.0, -1.0f32] {
        piece(k, out, Joint::Wheel(0.13), v(-0.36, s * 0.235, 0.13), |k| {
            k.wheel(Vec3::ZERO, 0.13, 0.036, 0, [168, 170, 174])
        });
        piece(k, out, Joint::Wheel(0.12), v(0.60, s * 0.20, 0.12), |k| {
            k.wheel(Vec3::ZERO, 0.12, 0.034, 0, [168, 170, 174])
        });
        k.tube(
            m.metal,
            BLACK,
            &bent(
                &[
                    v(-0.10, s * 0.20, 0.50),
                    v(-0.10, s * 0.27, 0.52),
                    v(-0.10, s * 0.27, 0.68),
                    v(0.10, s * 0.27, 0.70),
                ],
                0.04,
            ),
            0.012,
        );
        k.block(
            k.m.fabric(Fabric::Leather),
            BLACK,
            v(0.02, s * 0.27, 0.715),
            v(0.13, 0.030, 0.017),
            0.015,
            Q,
        );
        // Hand grips.
        k.tube(
            m.rubber,
            BLACK,
            &[v(0.42, s * 0.14, 0.87), v(0.41, s * 0.29, 0.85)],
            0.016,
        );
    }
    // Deck, rear body, and front shroud.
    k.block(
        m.plastic,
        BLACK,
        v(0.16, 0.0, 0.105),
        v(0.38, 0.20, 0.022),
        0.016,
        Q,
    );
    k.block(
        m.plastic,
        color,
        v(-0.30, 0.0, 0.26),
        v(0.22, 0.185, 0.11),
        0.07,
        Q,
    );
    k.block(
        m.plastic,
        color,
        v(0.60, 0.0, 0.24),
        v(0.11, 0.235, 0.055),
        0.045,
        Quat::from_rotation_y(0.10),
    );
    k.sweep(
        m.plastic,
        color,
        &[
            (v(0.56, 0.0, 0.26), [0.10, 0.055]),
            (v(0.50, 0.0, 0.55), [0.065, 0.038]),
            (v(0.45, 0.0, 0.80), [0.075, 0.045]),
        ],
        14,
    );
    k.block(
        m.plastic,
        BLACK,
        v(0.435, 0.0, 0.875),
        v(0.055, 0.115, 0.032),
        0.02,
        Quat::from_rotation_y(0.5),
    );
    k.disc(m.glass, [255; 3], v(0.505, 0.0, 0.80), Vec3::X, 0.032, 14);
    k.tube(
        m.metal,
        [70, 72, 76],
        &[v(-0.12, 0.0, 0.34), v(-0.10, 0.0, 0.46)],
        0.03,
    );
    let f = k.fabric(Fabric::Leather);
    k.block(
        f,
        [44, 44, 48],
        v(0.0, 0.0, 0.455),
        v(0.215, 0.225, 0.040),
        0.036,
        Q,
    );
    k.block(
        f,
        [44, 44, 48],
        v(-0.235, 0.0, 0.68),
        v(0.036, 0.205, 0.185),
        0.034,
        Quat::from_rotation_y(-0.10),
    );
    // Wire basket.
    let (x0, x1, y, z0, z1) = (0.53, 0.73, 0.165, 0.58, 0.80);
    for z in [z0, (z0 + z1) / 2.0, z1] {
        let g = (z - z0) * 0.12;
        k.ring(
            m.metal,
            BLACK,
            &bent(
                &[
                    v(x0, 0.0, z),
                    v(x0, y + g, z),
                    v(x1 + g, y + g, z),
                    v(x1 + g, -y - g, z),
                    v(x0, -y - g, z),
                    v(x0, -0.001, z),
                ],
                0.03,
            ),
            0.003,
        );
    }
    for i in 0..7 {
        let t = i as f32 / 6.0 * 2.0 - 1.0;
        k.tube(
            m.metal,
            BLACK,
            &[
                v(x0, y * t, z1),
                v(x0, y * t, z0),
                v(x1, y * t, z0),
                v(x1 + 0.026, y * t * 1.16, z1),
            ],
            0.0022,
        );
    }
}

/// Four wheels, a seat, and handles with brakes.
fn rollator(k: &mut Kit, out: &mut Vec<Made>) {
    let m = k.m;
    let frame = [34, 62, 122];
    for s in [1.0, -1.0f32] {
        for x in [0.02, 0.56] {
            piece(k, out, Joint::Wheel(0.10), v(x, s * 0.285, 0.10), |k| {
                k.wheel(Vec3::ZERO, 0.10, 0.017, 0, [140, 142, 146])
            });
        }
        let y = s * 0.255;
        k.tube(
            m.metal,
            frame,
            &bent(
                &[v(0.02, y, 0.11), v(0.10, y, 0.50), v(0.34, y, 0.62)],
                0.05,
            ),
            0.0125,
        );
        k.tube(
            m.metal,
            frame,
            &bent(
                &[
                    v(0.56, y, 0.11),
                    v(0.36, y, 0.62),
                    v(0.31, y, 0.86),
                    v(0.20, y, 0.885),
                ],
                0.05,
            ),
            0.0125,
        );
        k.tube(
            m.rubber,
            BLACK,
            &[v(0.33, y, 0.873), v(0.19, y, 0.888)],
            0.0175,
        );
        // Brake lever and cable.
        k.tube(
            m.plastic,
            BLACK,
            &bent(
                &[v(0.34, y, 0.85), v(0.28, y, 0.828), v(0.20, y, 0.845)],
                0.02,
            ),
            0.0055,
        );
        k.tube(
            m.rubber,
            BLACK,
            &bent(
                &[
                    v(0.34, y + s * 0.01, 0.85),
                    v(0.38, y + s * 0.02, 0.60),
                    v(0.06, y + s * 0.02, 0.20),
                ],
                0.12,
            ),
            0.003,
        );
    }
    k.tube(
        m.metal,
        frame,
        &[v(0.24, -0.255, 0.50), v(0.24, 0.255, 0.50)],
        0.010,
    );
    let f = k.fabric(Fabric::Leather);
    k.block(
        f,
        BLACK,
        v(0.25, 0.0, 0.54),
        v(0.14, 0.215, 0.018),
        0.016,
        Q,
    );
    k.tube(
        f,
        BLACK,
        &bent(
            &[
                v(0.31, -0.255, 0.82),
                v(0.44, -0.20, 0.80),
                v(0.44, 0.20, 0.80),
                v(0.31, 0.255, 0.82),
            ],
            0.10,
        ),
        0.018,
    );
    k.block(
        k.m.fabric(Fabric::Nylon),
        [44, 46, 52],
        v(0.30, 0.0, 0.41),
        v(0.11, 0.19, 0.095),
        0.03,
        Q,
    );
}

/// Two wheels, wire sides, and a handle to pull by, tipped back at rest.
fn folding_cart(k: &mut Kit, out: &mut Vec<Made>) {
    let m = k.m;
    // Origin on the floor below the person; the cart trails behind.
    let c = v(-0.42, 0.0, 0.0);
    for s in [1.0, -1.0f32] {
        piece(
            k,
            out,
            Joint::Wheel(0.12),
            c + v(-0.16, s * 0.225, 0.12),
            |k| k.wheel(Vec3::ZERO, 0.12, 0.012, 10, STEEL),
        );
        k.tube(
            m.metal,
            STEEL,
            &bent(
                &[
                    c + v(-0.15, s * 0.19, 0.14),
                    c + v(-0.12, s * 0.19, 0.72),
                    c + v(0.04, s * 0.19, 0.98),
                    c + v(0.05, 0.0, 0.985),
                ],
                0.05,
            ),
            0.008,
        );
        k.tube(
            m.metal,
            STEEL,
            &[c + v(0.18, s * 0.17, 0.0), c + v(0.18, s * 0.17, 0.15)],
            0.007,
        );
    }
    k.tube(
        m.rubber,
        BLACK,
        &[c + v(0.05, -0.08, 0.985), c + v(0.05, 0.08, 0.985)],
        0.013,
    );
    let (x, y) = (0.17, 0.19);
    for i in 0..5 {
        let z = 0.15 + 0.13 * i as f32;
        k.ring(
            m.metal,
            STEEL,
            &[
                c + v(-x, -y, z),
                c + v(x, -y, z),
                c + v(x, y, z),
                c + v(-x, y, z),
            ],
            0.0032,
        );
    }
    for i in 0..8 {
        let t = i as f32 / 7.0 * 2.0 - 1.0;
        for s in [1.0, -1.0f32] {
            k.tube(
                m.metal,
                STEEL,
                &[c + v(s * x, y * t, 0.15), c + v(s * x, y * t, 0.67)],
                0.0024,
            );
            k.tube(
                m.metal,
                STEEL,
                &[c + v(x * t, s * y, 0.15), c + v(x * t, s * y, 0.67)],
                0.0024,
            );
        }
    }
    let f = k.fabric(Fabric::Denim);
    k.block(
        f,
        [120, 44, 48],
        c + v(0.0, 0.0, 0.40),
        v(0.155, 0.175, 0.24),
        0.04,
        Q,
    );
    k.block(
        m.paper,
        [186, 150, 104],
        c + v(0.03, 0.05, 0.66),
        v(0.09, 0.09, 0.07),
        0.01,
        Quat::from_rotation_z(0.3),
    );
}

fn bicycle(k: &mut Kit, out: &mut Vec<Made>, color: [u8; 3], electric: bool) {
    let m = k.m;
    let (rear, front) = (v(-0.52, 0.0, 0.34), v(0.53, 0.0, 0.34));
    for c in [rear, front] {
        piece(k, out, Joint::Wheel(0.34), c, |k| {
            k.wheel(
                Vec3::ZERO,
                0.34,
                if electric { 0.026 } else { 0.018 },
                28,
                STEEL,
            )
        });
    }
    let (crank, seat, head) = (v(-0.09, 0.0, 0.28), v(-0.24, 0.0, 0.76), v(0.34, 0.0, 0.80));
    let neck = v(0.38, 0.0, 0.68);
    let tube = if electric { 0.024 } else { 0.016 };
    k.tube(m.plastic, color, &[crank, v(-0.265, 0.0, 0.84)], 0.0155);
    k.tube(m.plastic, color, &[seat, head], 0.015);
    k.tube(m.plastic, color, &[crank, neck], tube);
    k.tube(
        m.plastic,
        color,
        &[head + v(-0.012, 0.0, 0.035), neck + v(0.01, 0.0, -0.03)],
        0.021,
    );
    if electric {
        let mid = crank.lerp(neck, 0.5);
        let q = Quat::from_rotation_arc(Vec3::X, (neck - crank).normalize());
        k.block(
            m.plastic,
            BLACK,
            mid + q * v(0.0, 0.0, 0.045),
            v(0.18, 0.038, 0.034),
            0.02,
            q,
        );
        k.turned(
            m.plastic,
            BLACK,
            rear - Y * 0.05,
            Y,
            &[(0.0, 0.0), (0.08, 0.01), (0.08, 0.09), (0.0, 0.10)],
            18,
        );
    }
    for s in [1.0, -1.0f32] {
        k.tube(
            m.plastic,
            color,
            &[crank + Y * s * 0.03, rear + Y * s * 0.055],
            0.009,
        );
        k.tube(
            m.plastic,
            color,
            &[seat + Y * s * 0.012, rear + Y * s * 0.055],
            0.0075,
        );
        k.tube(
            m.plastic,
            color,
            &bent(
                &[
                    neck + v(0.012, s * 0.035, -0.04),
                    v(0.47, s * 0.05, 0.42),
                    front + Y * s * 0.05,
                ],
                0.06,
            ),
            0.0105,
        );
        // Crank arm and pedal.
        let a = 0.5f32;
        let pedal = crank + v(s * 0.17 * a.cos(), s * 0.075, s * 0.17 * a.sin());
        k.tube(m.metal, STEEL, &[crank + Y * s * 0.07, pedal], 0.009);
        k.block(
            m.plastic,
            BLACK,
            pedal + Y * s * 0.05,
            v(0.045, 0.045, 0.010),
            0.006,
            Q,
        );
        // Bars, grips, and levers.
        let bar = [
            v(0.36, 0.0, 0.985),
            v(0.36, s * 0.08, 0.985),
            v(0.33, s * 0.20, 1.01),
            v(0.28, s * 0.30, 1.01),
        ];
        k.tube(m.metal, BLACK, &bent(&bar, 0.05), 0.0125);
        k.tube(
            m.rubber,
            BLACK,
            &[v(0.322, s * 0.215, 1.01), v(0.28, s * 0.302, 1.01)],
            0.0165,
        );
        k.tube(
            m.metal,
            STEEL,
            &[v(0.35, s * 0.16, 0.995), v(0.36, s * 0.25, 0.975)],
            0.005,
        );
    }
    k.tube(
        m.metal,
        BLACK,
        &[
            head + v(-0.012, 0.0, 0.03),
            v(0.325, 0.0, 0.94),
            v(0.36, 0.0, 0.985),
        ],
        0.014,
    );
    k.tube(
        m.metal,
        STEEL,
        &[v(-0.265, 0.0, 0.83), v(-0.295, 0.0, 0.93)],
        0.0125,
    );
    let f = k.fabric(Fabric::Leather);
    k.sweep(
        f,
        BLACK,
        &[
            (v(-0.40, 0.0, 0.955), [0.070, 0.022]),
            (v(-0.32, 0.0, 0.955), [0.062, 0.022]),
            (v(-0.22, 0.0, 0.952), [0.022, 0.018]),
            (v(-0.15, 0.0, 0.945), [0.015, 0.014]),
        ],
        12,
    );
    k.turned(
        m.metal,
        [120, 122, 126],
        crank - Y * 0.052,
        Y,
        &[(0.0, 0.0), (0.088, 0.0), (0.088, 0.004), (0.0, 0.004)],
        24,
    );
    k.turned(
        m.metal,
        [120, 122, 126],
        rear - Y * 0.054,
        Y,
        &[(0.0, 0.0), (0.048, 0.002), (0.030, 0.026), (0.0, 0.026)],
        18,
    );
    for s in [1.0, -1.0f32] {
        k.tube(
            m.metal,
            [70, 70, 74],
            &[
                crank + v(0.0, -0.05, s * 0.088),
                rear + v(0.0, -0.05, s * 0.042),
            ],
            0.004,
        );
    }
}

fn stroller(k: &mut Kit, out: &mut Vec<Made>, color: [u8; 3], baby: bool) {
    let m = k.m;
    for s in [1.0, -1.0f32] {
        piece(k, out, Joint::Wheel(0.13), v(0.50, s * 0.265, 0.13), |k| {
            k.wheel(Vec3::ZERO, 0.13, 0.020, 0, [120, 122, 126])
        });
        piece(k, out, Joint::Wheel(0.09), v(1.12, s * 0.20, 0.09), |k| {
            k.wheel(Vec3::ZERO, 0.09, 0.018, 0, [120, 122, 126])
        });
        k.tube(
            m.metal,
            [70, 72, 78],
            &bent(
                &[
                    v(0.40, s * 0.18, 1.03),
                    v(0.46, s * 0.24, 0.98),
                    v(0.84, s * 0.24, 0.52),
                    v(1.12, s * 0.20, 0.12),
                ],
                0.06,
            ),
            0.0125,
        );
        k.tube(
            m.metal,
            [70, 72, 78],
            &[v(0.50, s * 0.25, 0.14), v(0.80, s * 0.24, 0.56)],
            0.011,
        );
    }
    k.tube(
        m.rubber,
        BLACK,
        &[v(0.40, -0.18, 1.03), v(0.40, 0.18, 1.03)],
        0.017,
    );
    k.tube(
        m.metal,
        [70, 72, 78],
        &[v(0.50, -0.25, 0.15), v(0.50, 0.25, 0.15)],
        0.009,
    );
    let f = k.fabric(Fabric::Nylon);
    let dark = color.map(|c| c / 2 + 10);
    k.block(
        f,
        dark,
        v(0.66, 0.0, 0.62),
        v(0.035, 0.19, 0.22),
        0.03,
        Quat::from_rotation_y(-0.42),
    );
    k.block(
        f,
        dark,
        v(0.83, 0.0, 0.46),
        v(0.17, 0.19, 0.035),
        0.03,
        Quat::from_rotation_y(-0.14),
    );
    k.block(f, dark, v(0.72, 0.0, 0.21), v(0.19, 0.18, 0.055), 0.04, Q);
    // The canopy, in bows.
    let hinge = v(0.68, 0.0, 0.72);
    for i in 0..6 {
        let (a, b) = (0.10 + 0.36 * i as f32, 0.10 + 0.36 * (i + 1) as f32);
        let arc = |a: f32, w: f32| hinge + v(-a.cos() * 0.30 * w, 0.0, a.sin() * 0.33 * w);
        let n = 8;
        let start = k.mesh.vertices.len() as u32;
        for a in [a, b] {
            for j in 0..=n {
                let t = j as f32 / n as f32 * 2.0 - 1.0;
                let w = (1.0 - t.abs().powf(3.4)).max(0.0).powf(0.5);
                let p = arc(a, 0.12 + 0.88 * w) + Y * t * 0.225;
                k.mesh.push(
                    crate::mesh::Vertex::on(k.bone, p, Vec3::Z, glam::Vec2::new(t, a) * 0.5)
                        .tint(color),
                );
            }
        }
        for j in 0..n {
            let (a, b) = (start + j, start + n + 1 + j);
            k.mesh.quad(f, [a, a + 1, b + 1, b]);
            // The lining.
            let q = [b, b + 1, a + 1, a].map(|i| {
                let q = k.mesh.vertices[i as usize];
                k.mesh.push(
                    crate::mesh::Vertex {
                        pos: q.pos * 0.994 + hinge * 0.006,
                        sky: 120,
                        ..q
                    }
                    .tint(dark),
                )
            });
            k.mesh.quad(f, q);
        }
    }
    k.mesh.smooth(0);
    if !baby {
        return;
    }
    // Under a blanket, asleep in the shade of the canopy.
    let fleece = k.fabric(Fabric::Fleece);
    k.sweep(
        fleece,
        [226, 214, 190],
        &[
            (v(0.98, 0.0, 0.50), [0.11, 0.05]),
            (v(0.86, 0.0, 0.545), [0.13, 0.07]),
            (v(0.75, 0.0, 0.63), [0.11, 0.075]),
        ],
        14,
    );
    k.sweep(
        k.m.fabric(Fabric::Knit),
        [120, 150, 176],
        &[
            (v(0.715, 0.0, 0.755), [0.066, 0.062]),
            (v(0.70, 0.0, 0.785), [0.062, 0.058]),
        ],
        14,
    );
}

/// A Labrador in a harness, sized to stand 0.57 m at the withers, with the
/// origin on the floor below the chest.
fn dog(k: &mut Kit, out: &mut Vec<Made>) {
    let m = k.m;
    let coat = k.fabric(Fabric::Fleece);
    let gold = [206, 170, 118];
    let pale = [224, 196, 150];
    k.sweep(
        coat,
        gold,
        &[
            (v(-0.44, 0.0, 0.485), [0.070, 0.080]),
            (v(-0.34, 0.0, 0.480), [0.092, 0.098]),
            (v(-0.18, 0.0, 0.470), [0.086, 0.092]),
            (v(-0.02, 0.0, 0.440), [0.098, 0.125]),
            (v(0.09, 0.0, 0.450), [0.094, 0.125]),
            (v(0.16, 0.0, 0.500), [0.075, 0.095]),
        ],
        20,
    );
    // Fixed parts of the legs: thighs and shoulders.
    for s in [1.0, -1.0f32] {
        k.sweep(
            coat,
            gold,
            &[
                (v(-0.37, s * 0.062, 0.50), [0.040, 0.085]),
                (v(-0.36, s * 0.072, 0.36), [0.034, 0.060]),
            ],
            12,
        );
        k.sweep(
            coat,
            gold,
            &[
                (v(0.08, s * 0.062, 0.48), [0.034, 0.065]),
                (v(0.06, s * 0.068, 0.34), [0.032, 0.045]),
            ],
            12,
        );
    }
    // Harness, with the handle that the person holds.
    let f = k.fabric(Fabric::Leather);
    let red = [178, 34, 30];
    k.sweep(
        k.m.fabric(Fabric::Nylon),
        red,
        &[
            (v(-0.14, 0.0, 0.485), [0.094, 0.108]),
            (v(0.0, 0.0, 0.462), [0.104, 0.122]),
        ],
        18,
    );
    k.turned(
        f,
        [54, 38, 28],
        v(0.055, 0.0, 0.447),
        Vec3::X,
        &[(0.133, 0.0), (0.134, 0.028)],
        20,
    );
    for s in [1.0, -1.0f32] {
        k.tube(
            f,
            [54, 38, 28],
            &bent(
                &[
                    v(0.06, s * 0.105, 0.50),
                    v(-0.16, s * 0.085, 0.70),
                    v(-0.30, s * 0.055, 0.815),
                    v(-0.30, 0.0, 0.82),
                ],
                0.05,
            ),
            0.008,
        );
    }
    k.turned(
        f,
        [120, 30, 30],
        v(0.19, 0.0, 0.565),
        v(0.70, 0.0, 0.71),
        &[(0.078, 0.0), (0.076, 0.022)],
        18,
    );
    // Neck, skull, muzzle, ears, eyes, and nose.
    piece(k, out, Joint::Head, v(0.13, 0.0, 0.53), |k| {
        k.sweep(
            coat,
            gold,
            &[
                (v(-0.02, 0.0, -0.03), [0.072, 0.085]),
                (v(0.06, 0.0, 0.07), [0.058, 0.068]),
                (v(0.11, 0.0, 0.14), [0.052, 0.060]),
            ],
            16,
        );
        k.sweep(
            coat,
            gold,
            &[
                (v(0.10, 0.0, 0.165), [0.056, 0.056]),
                (v(0.155, 0.0, 0.180), [0.060, 0.056]),
                (v(0.205, 0.0, 0.165), [0.042, 0.040]),
                (v(0.285, 0.0, 0.150), [0.029, 0.028]),
            ],
            16,
        );
        k.sweep(
            coat,
            pale,
            &[
                (v(0.20, 0.0, 0.142), [0.030, 0.018]),
                (v(0.275, 0.0, 0.134), [0.024, 0.015]),
            ],
            12,
        );
        k.sweep(
            m.plastic,
            [30, 24, 24],
            &[
                (v(0.308, 0.0, 0.162), [0.013, 0.010]),
                (v(0.313, 0.0, 0.161), [0.010, 0.008]),
            ],
            10,
        );
        for s in [1.0, -1.0f32] {
            k.sweep(
                coat,
                [186, 146, 96],
                &[
                    (v(0.125, s * 0.056, 0.215), [0.010, 0.026]),
                    (v(0.135, s * 0.070, 0.175), [0.010, 0.032]),
                    (v(0.145, s * 0.070, 0.130), [0.008, 0.018]),
                ],
                10,
            );
            k.sweep(
                m.plastic,
                [34, 22, 16],
                &[
                    (v(0.199, s * 0.031, 0.190), [0.0085, 0.0085]),
                    (v(0.202, s * 0.032, 0.190), [0.0080, 0.0080]),
                ],
                8,
            );
        }
    });
    piece(k, out, Joint::Tail, v(-0.49, 0.0, 0.51), |k| {
        k.sweep(
            coat,
            gold,
            &[
                (v(0.02, 0.0, 0.0), [0.026, 0.026]),
                (v(-0.10, 0.0, -0.05), [0.024, 0.026]),
                (v(-0.24, 0.0, -0.10), [0.012, 0.013]),
            ],
            10,
        );
    });
    for (x, z, phase, hind) in [(0.06, 0.36, 0.0, false), (-0.36, 0.38, 0.75, true)] {
        for s in [1.0, -1.0f32] {
            let phase = phase + if s > 0.0 { 0.0 } else { 0.5 };
            piece(k, out, Joint::Leg(phase), v(x, s * 0.072, z), |k| {
                let line = if hind {
                    [
                        (v(0.0, 0.0, 0.02), [0.034, 0.058]),
                        (v(0.02, 0.0, -0.10), [0.024, 0.034]),
                        (v(-0.055, 0.0, -0.20), [0.017, 0.021]),
                        (v(-0.035, 0.0, -0.335), [0.016, 0.017]),
                    ]
                } else {
                    [
                        (v(0.0, 0.0, 0.02), [0.032, 0.044]),
                        (v(-0.012, 0.0, -0.10), [0.024, 0.028]),
                        (v(0.0, 0.0, -0.22), [0.018, 0.020]),
                        (v(0.004, 0.0, -0.32), [0.017, 0.018]),
                    ]
                };
                k.sweep(coat, gold, &line, 12);
                let foot = v(line[3].0.x + 0.018, 0.0, -z + 0.022);
                k.sweep(
                    coat,
                    pale,
                    &[
                        (foot - v(0.022, 0.0, 0.0), [0.024, 0.021]),
                        (foot + v(0.020, 0.0, -0.003), [0.025, 0.018]),
                    ],
                    10,
                );
            });
        }
    }
}

/// Models already made, shared by everybody.
pub(crate) struct Shop {
    materials: Materials,
    uploader: Uploader,
    made: Mutex<Vec<(Prop, Arc<Model>)>>,
}

impl Shop {
    pub fn new(uploader: &Uploader, materials: Materials) -> Self {
        Self {
            materials,
            uploader: uploader.clone(),
            made: Mutex::default(),
        }
    }

    pub fn materials(&self) -> &Materials {
        &self.materials
    }

    pub fn model(&self, prop: Prop) -> Arc<Model> {
        let find = || {
            let made = self.made.lock().unwrap();
            made.iter().find(|m| m.0 == prop).map(|m| m.1.clone())
        };
        find().unwrap_or_else(|| {
            let model = Model::new(&self.uploader, &self.materials, prop);
            self.made.lock().unwrap().push((prop, model.clone()));
            model
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bags are as large as the passenger simulation packs them.
    #[test]
    fn bags_fill_their_sizes() {
        let m = Materials::blank();
        for (kind, size) in [
            (BagKind::CarryOn, [360, 230, 550]),
            (BagKind::Checked, [500, 300, 740]),
            (BagKind::Duffel, [750, 350, 350]),
            (BagKind::Skis, [1720, 140, 120]),
            (BagKind::SkiPoles, [1200, 100, 60]),
            (BagKind::Snowboard, [1550, 300, 120]),
            (BagKind::BootBag, [450, 350, 400]),
        ] {
            let color = [40; 3];
            let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
            for (_, pivot, mesh) in pieces(&m, Prop::Bag { kind, color, size }) {
                for x in &mesh.vertices {
                    low = low.min(x.pos + pivot);
                    high = high.max(x.pos + pivot);
                }
            }
            let (got, [a, b, c]) = (high - low, size.map(|s| f32::from(s) / 1e3));
            // In whichever way the bag stands or hangs.  Handles and bindings
            // may stick out along one axis.
            let ways = [
                v(a, b, c),
                v(a, c, b),
                v(b, a, c),
                v(b, c, a),
                v(c, a, b),
                v(c, b, a),
            ];
            let fits = |want: Vec3| {
                let over = (got - want).to_array();
                over.iter().all(|o| *o > -0.03) && over.iter().filter(|o| **o > 0.03).count() < 2
            };
            assert!(ways.into_iter().any(fits), "{kind:?}: {got} for {size:?}");
        }
    }
}
