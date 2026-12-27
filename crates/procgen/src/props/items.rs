//! Models of furniture that repeats.  Each stands on the origin and faces +x.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use glam::{DVec3, Vec2, Vec3};
use rtd_render::{MaterialId, Surface};

use super::plaza::{Animal, Kiosk};
use super::{Rest, RestKind, pearl, plaza, transit};
use crate::kit::{Builder, Color, Frame, Rng, Skin, WHITE, rgb, skip};
use crate::palette::{Align, Font, Ink, Lamp, Palette, Text};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Banner {
    Coral,
    Orange,
    Teal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Item {
    Cobra {
        tall: bool,
    },
    /// Black post which bends into the arm, on the large streets of Boulder;
    /// a pair stands in a median and lights both sides.
    Swept {
        pair: bool,
    },
    /// Near-black post with a straight arm, along East Colfax.
    Slim,
    /// The same with a very short arm: Broadway in downtown Boulder.
    Stub,
    /// Tall light beside a freeway, in black near Boulder.
    HighwayLight {
        black: bool,
    },
    /// Mast with two lamps in the median of a freeway.
    HighMast,
    /// Thin post with a reflector beside a freeway or a ramp.
    Delineator,
    Shoebox,
    /// Tall dark green post with a lamp hanging from a long arm, in LoDo.
    Pendant,
    Acorn,
    /// Small lamp by the curb of East Colfax, in bright blue near the Bluebird
    /// Theater and dark green elsewhere.  Banners hang over the walk.
    Lantern {
        blue: bool,
        banner: Option<Banner>,
    },
    /// 16th Street's lamp: a clear globe on three posts.
    Mall,
    /// Downtown Boulder's globes on stone piers.
    Globe,
    /// Pearl Street's post with five globes, or three and banners.
    Globes {
        banners: bool,
    },
    /// The courthouse lawn's post with one globe.
    SingleGlobe,
    /// Four pipes on a stone pier, with flowerpots or banners.
    Column {
        tall: bool,
        pots: bool,
    },
    /// Wood bench, with room for people on both sides without a back.
    Slats {
        back: bool,
    },
    SlatChair,
    /// Column of posters.
    Posters,
    /// Bars around the trunk of a young tree.
    Guard,
    Urn {
        dark: bool,
    },
    /// Trash and recycling in one case.
    Bins,
    StreetClock,
    BoxClock,
    Kiosk(Kiosk),
    Animal(Animal),
    Elk,
    Monolith,
    Soldier,
    /// Tapered memorial stone.
    Stele,
    Fountain,
    Bandshell,
    /// Seat before the bandshell.
    Plank,
    /// Black flagpole.
    Pole {
        nation: bool,
    },
    PostTop,
    /// The University of Colorado's: a wide cone on the arm of a black post.
    Cone,
    /// University Hill's: a glass cup on a black post.
    Tulip,
    /// Twenty Ninth Street's: a bell on the arm of a rust-brown post, with a
    /// banner on the other side.
    Bell {
        banner: bool,
    },
    StopSign {
        all_way: bool,
    },
    /// Boulder adds a plate where a path crosses a turn lane.
    YieldSign {
        path: bool,
    },
    SpeedLimit(u8),
    OneWay,
    BusShoulder,
    /// Arrow around a sharp curve.
    Chevron {
        left: bool,
    },
    /// Warning of a curve, or of several, with the advised speed.
    Bend {
        left: bool,
        winding: bool,
        mph: u8,
    },
    /// Green post with a reflector at the edge of a mountain road.
    EdgePost,
    Bench,
    /// Slotted steel for three with arms, in Union Station's bus concourse.
    Settee {
        back: bool,
    },
    /// Leaf of a door in that hall, from the hinge along the heading.
    HallDoor,
    /// Glass overhead with daylight behind, 1 m along the heading and to the left.
    Pane,
    TrashCan,
    /// Slatted drum by the curbs of Colfax and Broadway: bright blue and open, or
    /// dark green with a dome.
    Bin {
        blue: bool,
    },
    /// Drum of dark slats with a dome.
    SlatBin,
    Hydrant,
    Bollard,
    /// Fir around the post of a lamp, with a red bow.
    Garland,
    /// Tower of a bridge with a globe on top.
    Pylon,
    /// String of lights around a trunk; `pearl::TRUNK` is the radius.
    TreeLights,
    BikeRack,
    /// Black arch for two bikes.
    BikeHoop,
    /// Yellow post at the end of a median.
    MedianPost,
    /// Points along +x.  White; tint the instance.
    Bike,
    /// Thin post with rules for the curb.
    ParkingSign(u8),
    /// Low box of a utility, in brushed steel or green.
    Cabinet {
        green: bool,
    },
    Flagpole,
    /// Before Folsom Field.
    BannerPole,
    /// Bronze statue before Folsom Field.
    Bison,
    /// Over the stairs to the underpass at College Avenue.
    StairVault,
    ParkingMeter,
    NewsBox(u8),
    Planter,
    /// Ribbed tub of flowers.
    Tub,
    /// Dark tubs of shrubs in a row along y, beside 16th Street's busway.
    Tubs,
    BoxPlanter,
    /// Mulch in an opening of the walk, below a tree; longer along the curb in
    /// LoDo and downtown.
    TreeBed {
        long: bool,
    },
    /// Across the head of a parking stall.
    WheelStop,
    /// White; tint the instance.
    Dumpster,
    PowerPole {
        transformer: bool,
    },
    /// Three-lens head without the lamps.
    Head {
        left: bool,
        dark: bool,
    },
    /// Single lamp of a head.
    Lens(Lens),
    /// Two-lens head of a bus priority signal, without the bars.
    BusHead,
    BusBar {
        vertical: bool,
    },
    WalkHead,
    Hand,
    Person,
    Countdown(u8),
    /// Three lenses for bars, on a pole.
    TransitHead,
    /// 0 is the horizontal bar, 1 the triangle, and 2 the vertical bar.
    Bar(u8),
    CabinetTall,
    /// Speed limit for trains.
    RailLimit {
        mph: u8,
        /// Limit of the track which leaves the straight one at a switch, and
        /// whether to the left.
        branch: Option<(bool, u8)>,
        mount: Mount,
        commuter: bool,
    },
    GateMast,
    GateFlashers,
    /// One side's lamp of a flashing pair: 0 or 1.
    Flasher(u8),
    /// Arm along +x from the pivot, in half meters.
    GateArm(u8),
    /// Pole that holds up the electric lines' wires.
    Mast {
        commuter: bool,
        /// White above a rusted foot, as at Union Station.
        white: bool,
    },
    /// Reaches `REACH` meters along +x from the pole, from top of rail.
    CatenaryArm,
    TicketMachine,
    Validator,
    /// Bronze shelter; the number picks the poster, if there is one.
    ShelterVault(Option<u8>),
    /// Boulder's.
    ShelterBlue,
    /// The University of Colorado's.
    ShelterHip,
    /// Steep pyramid on four posts, turned so that a corner points along +x.
    Pyramid,
    /// Downtown's; the number picks the poster.
    ShelterGlass(u8),
    /// West Colfax's.
    ShelterOrange,
    /// Nine meters long, from the 15L: a blue pylon, a poster, and a glass roof.
    ShelterLong(u8),
    /// Of the US 36 stations, with a mast at both ends of each bay.
    ShelterMaroon {
        bays: u8,
    },
    /// Of the stations on McCaslin Boulevard.
    ShelterRed,
    /// Slim lamp on a rail platform, with the color of the post.
    Platform {
        color: u32,
        head: PlatformHead,
    },
}

/// What holds up a sign beside the tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mount {
    /// A pole of the overhead wires, on the origin.  The sign hangs toward
    /// the track, which may lie to the left of a viewer.
    Pole {
        left: bool,
    },
    Post,
    /// A post over a sidewalk, with room to walk below.
    Walk,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlatformHead {
    /// Two flat boxes.
    Boxes,
    /// Two bells on crooks: the W Line.
    Bells,
    /// An upturned cone: the lines to Mineral.
    Cone,
    /// Two flat discs: Union Station.
    Discs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lens {
    Red,
    Yellow,
    Green,
    RedLeft,
    YellowLeft,
    GreenLeft,
    RedUp,
    YellowUp,
    GreenUp,
}

pub const GALVANIZED: Color = rgb(0xffffff);
pub const BLACK: Color = rgb(0x1b1c1d);
/// Lamps and signal masts of East Colfax.
pub const COLFAX: Color = rgb(0x1d2322);
pub const BRONZE: Color = rgb(0x3f3129);
/// RTD's light rail poles.
pub const DARK_GREEN: Color = rgb(0x1e3a34);

pub fn galvanized() -> Skin {
    Skin::new(Surface::MetalGalvanized.into(), GALVANIZED)
}

/// Steel of Twenty Ninth Street.
const RUST: Color = rgb(0x5f3a30);

fn bell(b: &mut Builder, p: &Palette, banner: bool, fine: bool) {
    const TOP: f32 = 5.6;
    const ARM: f32 = 4.75;
    const REACH: f32 = 0.55;
    let rust = p.painted(RUST);
    let sides = if fine { 12 } else { 5 };
    let base = Skin::new(Surface::ConcreteWall.into(), rgb(0xe0a860));
    b.tube(
        base,
        -Vec3::Z * 0.2,
        Vec3::Z * 0.75,
        0.24,
        0.24,
        sides,
        true,
    );
    b.tube(
        rust,
        Vec3::Z * 0.75,
        Vec3::Z * 0.83,
        0.15,
        0.13,
        sides,
        true,
    );
    b.tube(rust, Vec3::Z * 0.8, Vec3::Z * TOP, 0.07, 0.07, sides, true);
    for up in [ARM, ARM + 0.3] {
        let from = Vec3::new(0.0, 0.0, up);
        b.tube(rust, from, from + Vec3::X * REACH, 0.025, 0.025, 6, true);
    }
    let end = Vec3::new(REACH, 0.0, ARM + 0.34);
    b.tube(rust, end, end - Vec3::Z * 0.62, 0.035, 0.035, 6, true);
    let lens = Vec3::new(REACH, 0.0, 4.2);
    b.lathe(
        rust,
        lens,
        &[
            (0.33, 0.0),
            (0.33, 0.03),
            (0.24, 0.12),
            (0.12, 0.24),
            (0.1, 0.36),
        ],
        if fine { 16 } else { 8 },
    );
    b.disc(
        p.lamp(Lamp::Street),
        lens + Vec3::Z * 0.01,
        -Vec3::Z,
        0.3,
        sides,
    );
    if banner {
        let cloth = p.flat(rgb(0x7f3b46));
        let f = Frame::wall(Vec3::ZERO, Vec3::X);
        b.rect(cloth, &f, -0.72, -0.1, 2.9, 4.4, 0.004);
        b.rect(cloth, &f.flipped(), 0.1, 0.72, 2.9, 4.4, 0.004);
        for up in [2.9, 4.4] {
            let from = Vec3::new(0.0, 0.0, up);
            b.tube(rust, from, from - Vec3::X * 0.75, 0.015, 0.015, 4, true);
        }
    }
}

fn slat_bin(b: &mut Builder, p: &Palette, fine: bool) {
    const R: f32 = 0.3;
    let black = p.painted(BLACK);
    let n = if fine { 24 } else { 8 };
    let dark = p.flat(rgb(0x121314));
    b.tube(
        dark,
        Vec3::Z * 0.06,
        Vec3::Z * 0.86,
        R - 0.03,
        R - 0.03,
        n,
        true,
    );
    if fine {
        for i in 0..n {
            let out = Vec2::from_angle(i as f32 * TAU / n as f32);
            let f = Frame::facing((out * R).extend(0.0), out.to_angle());
            b.rect(black, &f, -0.028, 0.028, 0.05, 0.88, 0.0);
        }
    }
    b.lathe(
        black,
        Vec3::Z * 0.86,
        &[
            (R + 0.02, 0.0),
            (R + 0.02, 0.05),
            (0.24, 0.16),
            (0.12, 0.22),
            (0.0, 0.23),
        ],
        n,
    );
}

/// Height of the bottom of a transit head.
const BARS: f32 = 2.6;

/// Lens spacing in a head.
pub const LENS: f32 = 0.355;

impl Item {
    /// Places to sit, to lean, and to avoid, in the item's axes.
    pub(super) fn rests(self) -> Vec<Rest> {
        /// Room for one person on a bench, in meters.
        const PLACE: f64 = 0.6;
        // Cushion's middle ahead of the origin, benches as middle and half
        // length to the left, and half length of a shelter with end walls.
        let (ahead, benches, walls): (f64, &[(f64, f64)], Option<f64>) = match self {
            Item::Bench => (0.07, &[(0.0, 0.9)], None),
            Item::Settee { .. } => (0.07, &[(0.0, SETTEE)], None),
            Item::Slats { .. } => (0.05, &[(0.0, 1.0)], None),
            Item::SlatChair => (0.05, &[(0.0, 0.35)], None),
            Item::ShelterVault(_) => (-0.43, &[(-0.35, 1.15)], Some(1.85)),
            Item::ShelterBlue => (-0.4, &[(-0.4, 1.0)], Some(2.0)),
            Item::Pyramid => (0.07, &[(0.0, 0.9)], None),
            Item::ShelterHip => (
                -0.58,
                &[(0.0, 1.2)],
                Some(f64::from(super::campus::SHELTER)),
            ),
            Item::ShelterGlass(_) => (-0.4, &[(-0.5, 1.0)], Some(2.1)),
            Item::ShelterRed => (-0.43, &[(0.0, 1.2)], Some(1.95)),
            Item::ShelterOrange => (-0.45, &[(0.0, 1.2)], Some(1.8)),
            Item::ShelterLong(_) => (-0.48, &[(-2.6, 0.85), (2.6, 0.85)], None),
            Item::ShelterMaroon { bays: 2 } => (-1.75, &[(-1.525, 0.95)], None),
            Item::ShelterMaroon { .. } => (-1.75, &[(-6.1, 0.95), (0.0, 0.95), (6.1, 0.95)], None),
            Item::TrashCan | Item::Bin { .. } | Item::SlatBin => {
                return vec![Rest {
                    kind: RestKind::Can,
                    pos: DVec3::ZERO,
                    heading: 0.0,
                }];
            }
            _ => return Vec::new(),
        };
        let seats = benches.iter().flat_map(|&(middle, half)| {
            let n = (2.0 * half / PLACE).floor();
            (0..n as u32).map(move |i| Rest {
                kind: RestKind::Seat,
                pos: DVec3::new(
                    ahead,
                    middle + PLACE * (f64::from(i) - (n - 1.0) / 2.0),
                    0.0,
                ),
                heading: 0.0,
            })
        });
        let ends = walls.into_iter().flat_map(|half| {
            [-1.0, 1.0].map(|side| Rest {
                kind: RestKind::Wall,
                pos: DVec3::new(-0.1, side * (half + 0.25), 0.0),
                heading: side * std::f64::consts::FRAC_PI_2,
            })
        });
        seats.chain(ends).collect()
    }

    /// Screen sizes for the levels of detail; the first is the fine model.
    pub(super) fn detail(self) -> &'static [f32] {
        match self {
            Item::Lens(_) | Item::Flasher(_) | Item::Bar(_) | Item::BusBar { .. } => &[0.0006],
            Item::Head { .. } | Item::BusHead => &[0.02, 0.0035],
            Item::Hand | Item::Person | Item::Countdown(_) => &[0.004],
            Item::Cobra { .. }
            | Item::Slim
            | Item::Stub
            | Item::Swept { .. }
            | Item::HighwayLight { .. }
            | Item::HighMast
            | Item::Shoebox
            | Item::Pendant => &[0.16, 0.012],
            Item::Bandshell | Item::Kiosk(_) | Item::Fountain | Item::Pole { .. } => &[0.12, 0.008],
            Item::Delineator | Item::EdgePost | Item::MedianPost => &[0.03, 0.01],
            Item::TreeLights => &[0.14, 0.006],
            Item::PowerPole { .. } | Item::Mast { .. } | Item::CatenaryArm => &[0.14, 0.012],
            Item::Acorn
            | Item::Bell { .. }
            | Item::Cone
            | Item::Tulip
            | Item::Mall
            | Item::Globe
            | Item::Globes { .. }
            | Item::Pylon
            | Item::SingleGlobe
            | Item::Column { .. }
            | Item::PostTop
            | Item::Platform { .. } => &[0.1, 0.01],
            Item::Lantern { .. } => &[0.14, 0.02],
            Item::Tubs => &[0.1, 0.015],
            Item::ShelterVault(_)
            | Item::ShelterBlue
            | Item::ShelterHip
            | Item::Pyramid
            | Item::ShelterGlass(_)
            | Item::ShelterLong(_)
            | Item::ShelterMaroon { .. }
            | Item::ShelterRed
            | Item::ShelterOrange => &[0.12, 0.012],
            Item::BannerPole | Item::Bison | Item::StairVault => &[0.08, 0.008],
            Item::StopSign { .. }
            | Item::YieldSign { .. }
            | Item::SpeedLimit(_)
            | Item::RailLimit { .. }
            | Item::OneWay
            | Item::ParkingSign(_)
            | Item::BusShoulder
            | Item::Bend { .. } => &[0.04, 0.008],
            Item::GateMast | Item::GateFlashers | Item::GateArm(_) => &[0.05, 0.006],
            Item::TreeBed { .. } | Item::WheelStop => &[0.03],
            Item::Settee { .. } => &[0.1, 0.012],
            _ => &[0.04, 0.012],
        }
    }

    pub(super) fn casts_shadow(self) -> bool {
        !matches!(
            self,
            Item::Lens(_)
                | Item::Flasher(_)
                | Item::Bar(_)
                | Item::BusBar { .. }
                | Item::Hand
                | Item::Person
                | Item::Countdown(_)
                | Item::TreeBed { .. }
                | Item::TreeLights
                | Item::WheelStop
        )
    }

    /// Half of the size of an opening in the walk; +x runs along the street.
    pub(super) fn opening(self) -> Option<Vec2> {
        match self {
            Item::TreeBed { long: true } => Some(Vec2::new(1.6, 0.75)),
            Item::TreeBed { long: false } => Some(Vec2::splat(0.7)),
            _ => None,
        }
    }

    /// Distance along +x and height of the lamp.
    pub(super) fn lamp(self) -> Option<[f32; 2]> {
        Some(match self {
            Item::Cobra { tall: true } => [2.6, 9.1],
            Item::Cobra { tall: false } => [1.9, 7.3],
            Item::Slim => [2.7, 9.4],
            Item::Stub => [0.5, 9.1],
            Item::Swept { .. } => [2.6, 9.1],
            Item::HighwayLight { .. } => [3.6, 12.2],
            Item::HighMast => [0.0, 18.3],
            Item::Shoebox => [0.7, 7.4],
            Item::Pendant => [2.1, 7.55],
            Item::Acorn => [0.0, 3.9],
            Item::Lantern { .. } => [0.0, 3.75],
            Item::Mall => [0.0, 3.8],
            Item::Globe => [0.0, 4.35],
            Item::Globes { .. } => [0.0, 5.0],
            Item::Pylon => [0.0, 3.68],
            Item::SingleGlobe => [0.0, 3.6],
            Item::Column { .. } => [0.0, 4.3],
            Item::PostTop => [0.0, 3.9],
            Item::Bell { .. } => [0.55, 4.2],
            Item::Cone => [0.8, 4.5],
            Item::Tulip => [0.0, 3.9],
            Item::Platform { .. } => [0.0, 4.6],
            _ => return None,
        })
    }
}

pub(super) fn model(b: &mut Builder, p: &Palette, item: Item, fine: bool) {
    let sides = if fine { 12 } else { 4 };
    match item {
        Item::Cobra { tall } => {
            let [out, up] = item.lamp().unwrap();
            let s = if tall {
                galvanized()
            } else {
                p.painted(BRONZE)
            };
            cobra(b, p, s, out, up, sides, fine);
        }
        Item::Slim | Item::Stub => {
            let [out, up] = item.lamp().unwrap();
            let s = p.painted(COLFAX);
            b.tube(s, Vec3::ZERO, Vec3::Z * 0.05, 0.2, 0.2, 4, true);
            b.tube(s, Vec3::Z * 0.04, Vec3::Z * 0.3, 0.14, 0.11, sides, false);
            b.tube(s, Vec3::Z * 0.3, Vec3::Z * up, 0.1, 0.07, sides, true);
            slim_arm(b, p, Vec3::Z * (up - 0.18), Vec3::X, out, fine);
        }
        Item::Swept { pair } => {
            let [out, up] = item.lamp().unwrap();
            swept(b, p, [out, up], pair, sides, fine);
        }
        Item::HighwayLight { black } => {
            let [out, up] = item.lamp().unwrap();
            let s = if black {
                p.painted(BLACK)
            } else {
                galvanized()
            };
            cobra(b, p, s, out, up, sides, fine);
            if black {
                b.tube(
                    Surface::ConcreteWall,
                    Vec3::Z * -0.2,
                    Vec3::Z * 0.3,
                    0.38,
                    0.38,
                    sides,
                    true,
                );
            }
        }
        Item::HighMast => {
            let [_, up] = item.lamp().unwrap();
            let s = galvanized();
            b.tube(s, Vec3::Z * -0.2, Vec3::Z * up, 0.21, 0.09, sides, false);
            b.cuboid(
                s,
                Vec3::new(-0.7, -0.04, up - 0.02),
                Vec3::new(0.7, 0.04, up + 0.06),
            );
            for side in [-1.0f32, 1.0] {
                let x = [side * 0.45, side * 1.15];
                let (lo, hi) = (x[0].min(x[1]), x[0].max(x[1]));
                b.cuboid(
                    p.painted(rgb(0x8d9193)),
                    Vec3::new(lo, -0.2, up),
                    Vec3::new(hi, 0.2, up + 0.1),
                );
                lamp_panel(
                    b,
                    p.lamp(Lamp::Street),
                    [lo + 0.06, hi - 0.06],
                    0.16,
                    up - 0.004,
                    fine,
                );
            }
        }
        Item::Delineator => {
            b.cuboid(
                p.painted(rgb(0x5b4636)),
                Vec3::new(-0.02, -0.03, -0.2),
                Vec3::new(0.02, 0.03, 1.25),
            );
            b.panel(
                p.sheeted(WHITE),
                &Frame::facing(Vec3::new(0.022, 0.0, 1.05), 0.0),
                [-0.045, 0.0, 0.045, 0.16],
                0.002,
            );
        }
        Item::Shoebox => {
            let s = p.painted(BRONZE);
            b.tube(
                Surface::ConcreteWall,
                Vec3::ZERO,
                Vec3::Z * 0.7,
                0.28,
                0.28,
                sides,
                true,
            );
            b.tube(s, Vec3::Z * 0.7, Vec3::Z * 7.5, 0.075, 0.06, sides, false);
            b.cuboid(s, Vec3::new(0.0, -0.03, 7.42), Vec3::new(0.45, 0.03, 7.48));
            b.cuboid(s, Vec3::new(0.42, -0.2, 7.41), Vec3::new(1.0, 0.2, 7.52));
            lamp_panel(b, p.lamp(Lamp::Street), [0.46, 0.96], 0.16, 7.405, fine);
        }
        Item::Pendant => {
            let s = p.painted(DARK_GREEN);
            let n = if fine { 14 } else { 5 };
            b.lathe(
                s,
                Vec3::ZERO,
                &[
                    (0.21, 0.0),
                    (0.21, 0.25),
                    (0.15, 0.4),
                    (0.14, 1.1),
                    (0.1, 1.2),
                    (0.065, 8.6),
                ],
                n,
            );
            b.pipe(
                s,
                &[
                    Vec3::Z * 8.45,
                    Vec3::new(0.9, 0.0, 8.62),
                    Vec3::new(2.1, 0.0, 8.6),
                    Vec3::new(2.1, 0.0, 8.25),
                ],
                0.035,
                if fine { 8 } else { 3 },
            );
            let at = Vec3::new(2.1, 0.0, 0.0);
            b.lathe(
                s,
                at + Vec3::Z * 7.95,
                &[
                    (0.24, 0.0),
                    (0.2, 0.1),
                    (0.1, 0.2),
                    (0.07, 0.32),
                    (0.03, 0.35),
                ],
                n,
            );
            b.lathe(
                p.lamp(Lamp::Street),
                at + Vec3::Z * 7.6,
                &[(0.0, 0.0), (0.13, 0.05), (0.18, 0.2), (0.19, 0.35)],
                n,
            );
        }
        Item::Acorn => {
            let s = p.painted(BLACK);
            let n = if fine { 16 } else { 6 };
            b.lathe(
                s,
                Vec3::ZERO,
                &[
                    (0.24, 0.0),
                    (0.24, 0.1),
                    (0.2, 0.16),
                    (0.2, 0.55),
                    (0.13, 0.68),
                    (0.09, 0.8),
                    (0.075, 0.95),
                    (0.055, 3.3),
                    (0.09, 3.38),
                    (0.09, 3.44),
                    (0.05, 3.52),
                    (0.15, 3.62),
                    (0.16, 3.68),
                ],
                n,
            );
            if fine {
                for i in 0..8 {
                    let a = i as f32 / 8.0 * TAU;
                    let d = Vec3::new(a.cos(), a.sin(), 0.0);
                    b.tube(
                        s,
                        d * 0.068 + Vec3::Z * 0.95,
                        d * 0.05 + Vec3::Z * 3.3,
                        0.014,
                        0.011,
                        3,
                        false,
                    );
                }
            }
            b.lathe(
                p.lamp(Lamp::Warm),
                Vec3::Z * 3.68,
                &[
                    (0.12, 0.0),
                    (0.19, 0.12),
                    (0.2, 0.26),
                    (0.15, 0.42),
                    (0.08, 0.5),
                ],
                n,
            );
            b.lathe(
                s,
                Vec3::Z * 4.17,
                &[
                    (0.1, 0.0),
                    (0.09, 0.05),
                    (0.03, 0.09),
                    (0.03, 0.16),
                    (0.0, 0.22),
                ],
                n,
            );
        }
        Item::Lantern { blue, banner } => {
            let s = p.painted(if blue { rgb(0x2458b8) } else { DARK_GREEN });
            // Radius and height, from the wide foot to the cup of the lamp.
            let post: &[(f32, f32)] = if fine {
                &[
                    (0.27, 0.0),
                    (0.27, 0.12),
                    (0.2, 0.2),
                    (0.19, 0.5),
                    (0.11, 0.72),
                    (0.12, 0.78),
                    (0.075, 0.86),
                    (0.055, 3.2),
                    (0.09, 3.26),
                    (0.06, 3.34),
                    (0.15, 3.46),
                    (0.16, 3.52),
                ]
            } else {
                &[(0.25, 0.0), (0.19, 0.5), (0.075, 0.8), (0.055, 3.4)]
            };
            let n = if fine { 12 } else { 4 };
            b.lathe(s, Vec3::ZERO, post, n);
            let glass: &[(f32, f32)] = if fine {
                &[(0.13, 0.0), (0.18, 0.1), (0.19, 0.24), (0.17, 0.4)]
            } else {
                &[(0.15, -0.1), (0.18, 0.4)]
            };
            b.lathe(p.lamp(Lamp::Warm), Vec3::Z * 3.52, glass, n);
            let crown: &[(f32, f32)] = if fine {
                &[
                    (0.21, 0.0),
                    (0.2, 0.06),
                    (0.13, 0.17),
                    (0.05, 0.23),
                    (0.03, 0.27),
                    (0.04, 0.31),
                    (0.0, 0.4),
                ]
            } else {
                &[(0.21, 0.0), (0.0, 0.35)]
            };
            b.lathe(s, Vec3::Z * 3.92, crown, n);
            let Some(banner) = banner else { return };
            let cloth = p.painted(rgb(match banner {
                Banner::Coral => 0xe0604e,
                Banner::Orange => 0xe88a34,
                Banner::Teal => 0x2f9a98,
            }));
            const OUT: [f32; 2] = [0.1, 0.62];
            const UP: [f32; 2] = [2.0, 3.05];
            for side in [-1.0f32, 1.0] {
                let f = Frame::facing(Vec3::ZERO, side * FRAC_PI_2);
                let [a, z] = OUT.map(|x| f.r.dot(Vec3::NEG_X * x));
                b.rect(cloth, &f, a.min(z), a.max(z), UP[0], UP[1], 0.004);
                if !fine {
                    continue;
                }
                for (k, word) in ["COL", "FAX", "AVE"].into_iter().enumerate() {
                    let style = Text::new(Font::Sans, 0.17, WHITE).align(Align::Center);
                    let at = [(a + z) / 2.0, 2.68 - 0.24 * k as f32, 0.006];
                    p.write_within(b, &f, style, at, 0.42, word);
                }
            }
            if fine {
                for v in UP {
                    b.tube(
                        s,
                        Vec3::Z * v,
                        Vec3::new(-0.66, 0.0, v),
                        0.012,
                        0.012,
                        4,
                        false,
                    );
                }
            }
        }
        Item::Globe => {
            // Octagonal pier of tan stone tile, and a black post.
            let stone = Skin::new(Surface::Stone.into(), rgb(0xf4e2c4));
            b.lathe(
                stone,
                Vec3::ZERO,
                &[
                    (0.42, 0.0),
                    (0.4, 1.05),
                    (0.44, 1.05),
                    (0.44, 1.14),
                    (0.0, 1.16),
                ],
                8,
            );
            let s = p.painted(BLACK);
            b.tube(s, Vec3::Z * 1.1, Vec3::Z * 4.0, 0.07, 0.055, sides, false);
            b.lathe(
                s,
                Vec3::Z * 3.95,
                &[(0.06, 0.0), (0.13, 0.08), (0.2, 0.2), (0.24, 0.31)],
                sides.max(8),
            );
            let globe: Vec<(f32, f32)> = (0..=8)
                .map(|i| {
                    let a = -0.5 + (FRAC_PI_2 + 0.5) * i as f32 / 8.0;
                    (0.27 * a.cos(), 0.13 + 0.27 * a.sin())
                })
                .collect();
            b.lathe(p.lamp(Lamp::Warm), Vec3::Z * 4.26, &globe, sides.max(8));
        }
        Item::Globes { banners } => pearl::globes(b, p, banners, fine),
        Item::SingleGlobe => pearl::single(b, p, fine),
        Item::Column { tall, pots } => pearl::column(b, p, tall, pots, fine),
        Item::Slats { back } => pearl::slats(b, p, 1.2, back, fine),
        Item::SlatChair => pearl::slats(b, p, 0.45, true, fine),
        Item::Posters => pearl::posters(b, p, fine),
        Item::Guard => pearl::guard(b, p),
        Item::Urn { dark } => pearl::urn(b, p, dark, fine),
        Item::Bins => pearl::bins(b, p, fine),
        Item::StreetClock => pearl::clock(b, p, fine),
        Item::BoxClock => pearl::box_clock(b, p, fine),
        Item::Kiosk(kind) => plaza::kiosk(b, p, kind, fine),
        Item::Animal(kind) => plaza::animal(b, p, kind, fine),
        Item::Elk => plaza::elk(b, p, fine),
        Item::Monolith => plaza::monolith(b, p, fine),
        Item::Pylon => plaza::pylon(b, p, fine),
        Item::Soldier => plaza::soldier(b, p, fine),
        Item::Stele => plaza::stele(b),
        Item::Fountain => plaza::fountain(b, p, fine),
        Item::Bandshell => plaza::bandshell(b, fine),
        Item::Plank => plaza::plank(b, p),
        Item::BikeHoop => pearl::hoop(b, p, fine),
        Item::MedianPost => pearl::median_post(b, p, fine),
        Item::Garland => pearl::garland(b, p, fine),
        Item::TreeLights => pearl::lights(b, p, fine),
        Item::Pole { nation } => plaza::pole(b, p, nation, fine),
        Item::PostTop => {
            let s = p.painted(BLACK);
            b.tube(s, Vec3::ZERO, Vec3::Z * 0.12, 0.15, 0.13, sides, true);
            b.tube(s, Vec3::Z * 0.1, Vec3::Z * 3.7, 0.055, 0.05, sides, false);
            b.lathe(
                p.lamp(Lamp::Warm),
                Vec3::Z * 3.7,
                &[(0.1, 0.0), (0.14, 0.02), (0.14, 0.28)],
                sides.max(8),
            );
            b.lathe(
                s,
                Vec3::Z * 3.97,
                &[(0.3, 0.0), (0.31, 0.03), (0.12, 0.12), (0.0, 0.14)],
                sides.max(8),
            );
        }
        Item::Bell { banner } => bell(b, p, banner, fine),
        Item::Cone => super::campus::cone(b, p, item.lamp().unwrap(), fine),
        Item::Tulip => super::campus::tulip(b, p, sides),
        Item::SlatBin => slat_bin(b, p, fine),
        Item::StopSign { all_way } => {
            post(b, 3.0, fine);
            let f = Frame::facing(Vec3::new(0.045, 0.0, 2.55), 0.0);
            plate(b, p, &f, &polygon(8, 0.38, PI / 8.0), WHITE);
            let front = f.moved(0.0, 0.0, 0.003);
            face(
                b,
                p.sheeted(rgb(0xb5121b)),
                &front,
                &polygon(8, 0.355, PI / 8.0),
            );
            let t = Text::new(Font::Highway, 0.25, WHITE)
                .align(Align::Center)
                .ink(Ink::Reflective);
            p.label_within(b, &front.moved(0.0, -0.125, 0.004), "STOP", &t, 0.6);
            if all_way {
                let f = f.moved(0.0, -0.52, 0.0);
                let shape = |e: f32| rounded([-0.229 + e, e, 0.229 - e, 0.152 - e], [0.02; 4]);
                plate(b, p, &f, &shape(0.0), WHITE);
                let front = f.moved(0.0, 0.0, 0.003);
                face(b, p.sheeted(rgb(0xb5121b)), &front, &shape(0.008));
                let t = Text { height: 0.1, ..t };
                p.label_within(b, &front.moved(0.0, 0.026, 0.0), "ALL WAY", &t, 0.38);
            }
        }
        Item::YieldSign { path } => {
            post(b, 3.0, fine);
            let f = Frame::facing(Vec3::new(0.045, 0.0, 2.6), 0.0);
            let tri = |r: f32| -> Vec<Vec2> { polygon(3, r, -FRAC_PI_2) };
            plate(b, p, &f, &tri(0.5), rgb(0xb5121b));
            let front = f.moved(0.0, 0.0, 0.003);
            face(b, p.sheeted(WHITE), &front, &tri(0.29));
            let t = Text::new(Font::Highway, 0.1, rgb(0xb5121b)).align(Align::Center);
            p.label(b, &front.moved(0.0, 0.03, 0.004), "YIELD", &t);
            if path {
                let f = f.moved(0.0, -0.72, 0.0);
                plate(
                    b,
                    p,
                    &f,
                    &rounded([-0.38, -0.23, 0.38, 0.23], [0.03; 4]),
                    rgb(0xc3dc1e),
                );
                let black = p.sheeted(BLACK);
                let front = f.moved(0.0, 0.0, 0.004);
                face(
                    b,
                    black,
                    &front,
                    &[
                        Vec2::new(-0.24, -0.015),
                        Vec2::new(0.24, -0.015),
                        Vec2::new(0.24, 0.015),
                        Vec2::new(-0.24, 0.015),
                    ],
                );
                for (x, a) in [(0.26, 0.0), (-0.26, PI)] {
                    face(b, black, &front.moved(x, 0.0, 0.0), &polygon(3, 0.06, a));
                }
                let t = Text::new(Font::Highway, 0.07, BLACK).align(Align::Center);
                p.label(b, &front.moved(0.0, 0.08, 0.001), "2-WAY", &t);
                p.label(b, &front.moved(0.0, -0.16, 0.001), "CROSSING", &t);
            }
        }
        Item::SpeedLimit(mph) => {
            post(b, 2.95, fine);
            let f = Frame::facing(Vec3::new(0.045, 0.0, 2.15), 0.0);
            regulatory(b, p, &f, 0.6, 0.76);
            let t = Text::new(Font::Highway, 0.1, BLACK).align(Align::Center);
            p.label(b, &f.moved(0.0, 0.6, 0.004), "SPEED", &t);
            p.label(b, &f.moved(0.0, 0.45, 0.004), "LIMIT", &t);
            let big = Text::new(Font::Highway, 0.27, BLACK).align(Align::Center);
            p.label(b, &f.moved(0.0, 0.08, 0.004), &mph.to_string(), &big);
        }
        Item::RailLimit {
            mph,
            branch,
            mount,
            commuter,
        } => rail_limit(b, p, mph, branch, mount, commuter, fine),
        Item::Chevron { left } => {
            post(b, 1.95, fine);
            let f = Frame::facing(Vec3::new(0.045, 0.0, 1.55), 0.0);
            plate(
                b,
                p,
                &f,
                &rounded([-0.23, -0.305, 0.23, 0.305], [0.03; 4]),
                CAUTION,
            );
            let k = if left { 1.0 } else { -1.0 };
            let arrow = [
                [-0.17, 0.0],
                [0.02, -0.25],
                [0.17, -0.25],
                [-0.02, 0.0],
                [0.17, 0.25],
                [0.02, 0.25],
            ];
            let arrow = arrow.map(|[u, v]| Vec2::new(u * k, v));
            face(b, p.sheeted(BLACK), &f.moved(0.0, 0.0, 0.003), &arrow);
        }
        Item::Bend { left, winding, mph } => bend(b, p, [left, winding], mph, fine),
        Item::EdgePost => {
            let green = p.painted(rgb(0x2f5a44));
            b.cuboid(
                green,
                Vec3::new(-0.02, -0.035, -0.2),
                Vec3::new(0.02, 0.035, 1.25),
            );
            let f = Frame::facing(Vec3::new(0.024, 0.0, 1.12), 0.0);
            plate(
                b,
                p,
                &f,
                &rounded([-0.04, -0.08, 0.04, 0.08], [0.0; 4]),
                WHITE,
            );
        }
        Item::BusShoulder => {
            post(b, 3.3, fine);
            let f = Frame::facing(Vec3::new(0.045, 0.0, 2.1), 0.0);
            let shape = |e: f32| rounded([-0.457 + e, e, 0.457 - e, 1.22 - e], [0.06 - e; 4]);
            let yellow = rgb(0xf9ac1c);
            plate(b, p, &f, &shape(0.0), yellow);
            face(
                b,
                p.sheeted(BLACK),
                &f.moved(0.0, 0.0, 0.002),
                &shape(0.014),
            );
            face(
                b,
                p.sheeted(yellow),
                &f.moved(0.0, 0.0, 0.004),
                &shape(0.032),
            );
            let t = Text::new(Font::Highway, 0.178, BLACK).align(Align::Center);
            let rows = [
                ("WATCH", 0.56),
                ("FOR", 0.34),
                ("BUSES ON", 0.77),
                ("SHOULDER", 0.74),
            ];
            for (i, (row, width)) in rows.into_iter().enumerate() {
                let v = 0.89 - 0.26 * i as f32;
                p.label_within(b, &f.moved(0.0, v, 0.001), row, &t, width);
            }
        }
        Item::OneWay => {
            post(b, 2.75, fine);
            // The arrow points along the heading, and reads from both sides.
            for side in [1.0f32, -1.0] {
                let f = Frame::facing(Vec3::new(0.0, -0.045 * side, 2.35), -FRAC_PI_2 * side);
                b.panel(p.sheeted(BLACK), &f, [-0.46, -0.15, 0.46, 0.15], 0.0);
                let u = side;
                let mut arrow = vec![
                    Vec2::new(-0.42 * u, -0.055),
                    Vec2::new(0.22 * u, -0.055),
                    Vec2::new(0.22 * u, -0.125),
                    Vec2::new(0.43 * u, 0.0),
                    Vec2::new(0.22 * u, 0.125),
                    Vec2::new(0.22 * u, 0.055),
                    Vec2::new(-0.42 * u, 0.055),
                ];
                if side < 0.0 {
                    arrow.reverse();
                }
                face(b, p.sheeted(WHITE), &f.moved(0.0, 0.0, 0.004), &arrow);
                let t = Text::new(Font::Highway, 0.085, BLACK).align(Align::Center);
                p.label(b, &f.moved(-0.08 * u, -0.042, 0.008), "ONE WAY", &t);
            }
        }
        Item::Bench => bench(b, p, fine),
        Item::Settee { back } => settee(b, p, back, fine),
        Item::HallDoor => {
            let f = Frame::wall(Vec3::ZERO, Vec3::X);
            crate::stations::door_leaf(b, p, &f, [0.0, 0.96], fine);
        }
        Item::Pane => {
            let corners = [Vec3::ZERO, Vec3::Y, Vec3::X + Vec3::Y, Vec3::X];
            b.quad(p.lamp(Lamp::PanelWhite), corners);
        }
        Item::TicketMachine => transit::ticket_machine(b, p, fine),
        Item::Validator => transit::validator(b, p, fine),
        Item::ShelterVault(ad) => transit::vault(b, p, ad, fine),
        Item::ShelterBlue => transit::blue(b, p, fine),
        Item::ShelterHip => super::campus::shelter(b, p, fine),
        Item::Pyramid => super::campus::pyramid(b, p, fine),
        Item::ShelterGlass(ad) => transit::glass(b, p, ad, fine),
        Item::ShelterOrange => transit::orange(b, p, fine),
        Item::ShelterLong(ad) => transit::long(b, p, ad, fine),
        Item::ShelterMaroon { bays } => transit::maroon(b, p, bays, fine),
        Item::ShelterRed => transit::red(b, p, fine),
        Item::Platform { color, head } => {
            let s = p.painted(rgb(color));
            let sides = if fine { 12 } else { 4 };
            b.tube(s, Vec3::ZERO, Vec3::Z * 0.4, 0.13, 0.11, sides, true);
            b.tube(s, Vec3::Z * 0.4, Vec3::Z * 4.72, 0.065, 0.055, sides, true);
            let light = p.lamp(Lamp::Street);
            if head == PlatformHead::Cone {
                let c = Vec3::Z * 4.5;
                b.lathe(s, c, &[(0.07, 0.0), (0.24, 0.42), (0.27, 0.46)], sides);
                b.lathe(light, c, &[(0.23, 0.46), (0.2, 0.53), (0.0, 0.55)], sides);
                return;
            }
            for d in [-1.0f32, 1.0] {
                if head == PlatformHead::Bells {
                    let at = |x: f32, z: f32| Vec3::new(x * d, 0.0, z);
                    let crook = [
                        at(0.0, 4.55),
                        at(0.06, 4.86),
                        at(0.24, 5.02),
                        at(0.44, 4.95),
                        at(0.52, 4.74),
                    ];
                    b.pipe(s, &crook, 0.028, sides.min(6));
                    let bell = [(0.25, -0.22), (0.2, -0.1), (0.08, 0.04), (0.05, 0.14)];
                    b.lathe(s, at(0.52, 4.72), &bell, sides);
                    b.disc(light, at(0.52, 4.52), -Vec3::Z, 0.22, sides);
                    continue;
                }
                if head == PlatformHead::Discs {
                    let q = Vec3::new(0.42 * d, 0.0, 4.72);
                    b.pipe(s, &[Vec3::new(0.0, 0.0, 4.7), q], 0.035, sides.min(6));
                    b.lathe(
                        s,
                        q,
                        &[(0.2, -0.05), (0.24, 0.0), (0.1, 0.09), (0.0, 0.1)],
                        sides,
                    );
                    b.disc(light, q - Vec3::Z * 0.05, -Vec3::Z, 0.2, sides);
                    continue;
                }
                let q = Vec3::new(0.62 * d, 0.0, 4.72);
                b.pipe(s, &[Vec3::new(0.0, 0.0, 4.7), q], 0.03, sides.min(6));
                b.cuboid(
                    s,
                    q - Vec3::new(0.24, 0.13, 0.05),
                    q + Vec3::new(0.24, 0.13, 0.06),
                );
                let x = [q.x - 0.19, q.x + 0.19];
                lamp_panel(b, light, x, 0.09, q.z - 0.052, fine);
            }
        }
        Item::TrashCan => {
            let s = p.painted(BLACK);
            if fine {
                for i in 0..24 {
                    let a = i as f32 / 24.0 * TAU;
                    let d = Vec3::new(a.cos(), a.sin(), 0.0);
                    let f = Frame::facing(d * 0.29, a);
                    b.bar(s, &f, -0.018, 0.018, 0.08, 0.86, 0.0, 0.008, skip::CAPS);
                }
                b.lathe(
                    p.painted(rgb(0x2b2b2a)),
                    Vec3::Z * 0.1,
                    &[(0.25, 0.0), (0.27, 0.72)],
                    16,
                );
            } else {
                b.lathe(s, Vec3::Z * 0.08, &[(0.29, 0.0), (0.29, 0.78)], 8);
            }
            let n = if fine { 24 } else { 8 };
            b.lathe(
                s,
                Vec3::Z * 0.04,
                &[(0.24, 0.0), (0.3, 0.04), (0.3, 0.09)],
                n,
            );
            b.lathe(
                s,
                Vec3::Z * 0.84,
                &[
                    (0.31, 0.0),
                    (0.32, 0.05),
                    (0.26, 0.13),
                    (0.13, 0.17),
                    (0.12, 0.1),
                ],
                n,
            );
        }
        Item::Bin { blue } => bin(b, p, blue, fine),
        Item::Bike => bike(b, p, fine),
        Item::ParkingSign(kind) => parking_sign(b, p, kind, fine),
        Item::Cabinet { green } => cabinet(b, p, green, fine),
        Item::Hydrant => {
            // Denver Water paints barrels yellow.
            let s = p.painted(rgb(0xd9a513));
            let n = if fine { 14 } else { 6 };
            b.lathe(
                s,
                Vec3::ZERO,
                &[
                    (0.17, 0.0),
                    (0.17, 0.05),
                    (0.105, 0.05),
                    (0.1, 0.5),
                    (0.14, 0.5),
                    (0.14, 0.55),
                    (0.115, 0.56),
                    (0.1, 0.65),
                    (0.05, 0.71),
                    (0.03, 0.72),
                    (0.03, 0.77),
                    (0.0, 0.77),
                ],
                n,
            );
            for (d, r, len) in [
                (Vec3::X, 0.07, 0.19),
                (Vec3::Y, 0.05, 0.17),
                (Vec3::NEG_Y, 0.05, 0.17),
            ] {
                let c = Vec3::Z * 0.4;
                b.tube(s, c, c + d * len, r, r, n.min(10), true);
                b.tube(
                    s,
                    c + d * len,
                    c + d * (len + 0.03),
                    r * 0.45,
                    r * 0.45,
                    5,
                    true,
                );
            }
        }
        Item::Bollard => {
            let s = p.painted(rgb(0x2b2d2e));
            b.lathe(
                s,
                Vec3::ZERO,
                &[(0.085, 0.0), (0.085, 0.84), (0.06, 0.9), (0.0, 0.92)],
                if fine { 14 } else { 6 },
            );
            b.lathe(
                p.sheeted(WHITE),
                Vec3::Z * 0.7,
                &[(0.087, 0.0), (0.087, 0.06)],
                10,
            );
        }
        Item::BikeRack => {
            let r = 0.27;
            let mut path = vec![Vec3::new(0.0, -r, 0.0)];
            let n = if fine { 8 } else { 3 };
            path.extend((0..=n).map(|i| {
                let a = PI - PI * i as f32 / n as f32;
                Vec3::new(0.0, a.cos() * r, 0.58 + a.sin() * r)
            }));
            path.push(Vec3::new(0.0, r, 0.0));
            b.pipe(galvanized(), &path, 0.025, if fine { 8 } else { 4 });
        }
        Item::Flagpole => {
            let s = p.steel;
            b.tube(s, Vec3::ZERO, Vec3::Z * 10.0, 0.08, 0.045, sides, false);
            b.sphere(p.gold, Vec3::Z * 10.08, 0.09, sides.max(6));
            flag(b, p, fine);
        }
        Item::BannerPole => super::campus::banner_pole(b, p, sides),
        Item::Bison => super::campus::bison(b, p, fine),
        Item::StairVault => super::campus::stair_vault(b, p, fine),
        Item::ParkingMeter => {
            let s = p.painted(rgb(0x55585a));
            b.tube(
                s,
                Vec3::ZERO,
                Vec3::Z * 1.05,
                0.03,
                0.03,
                sides.min(8),
                false,
            );
            b.cuboid(
                s,
                Vec3::new(-0.05, -0.075, 1.03),
                Vec3::new(0.05, 0.075, 1.3),
            );
            b.lathe(
                s,
                Vec3::Z * 1.3,
                &[(0.085, 0.0), (0.07, 0.07), (0.0, 0.1)],
                sides.max(6),
            );
            let f = Frame::facing(Vec3::new(0.052, 0.0, 1.2), 0.0);
            b.panel(p.void, &f, [-0.05, 0.0, 0.05, 0.07], 0.0);
            b.panel(
                p.sheeted(rgb(0x2a6db0)),
                &f,
                [-0.06, -0.12, 0.06, -0.03],
                0.0,
            );
        }
        Item::NewsBox(kind) => {
            let color = [rgb(0xb3231d), rgb(0x1f4a8c), rgb(0xe8e4da), rgb(0xd8b013)];
            let s = p.painted(color[kind as usize % 4]);
            for y in [-0.17, 0.17] {
                b.cuboid(
                    p.painted(BLACK),
                    Vec3::new(-0.15, y - 0.02, 0.0),
                    Vec3::new(0.15, y + 0.02, 0.2),
                );
            }
            b.cuboid(s, Vec3::new(-0.2, -0.24, 0.2), Vec3::new(0.2, 0.24, 1.12));
            let f = Frame::facing(Vec3::new(0.203, 0.0, 0.2), 0.0);
            b.panel(p.void, &f, [-0.18, 0.42, 0.18, 0.82], 0.0);
            b.bar(p.steel, &f, -0.14, 0.14, 0.86, 0.885, 0.0, 0.03, skip::BACK);
        }
        Item::Mall => {
            let s = p.painted(rgb(0x6d7072));
            for i in 0..3 {
                let a = i as f32 / 3.0 * TAU;
                let at = Vec3::new(a.cos(), a.sin(), 0.0) * 0.3;
                b.tube(
                    s,
                    at,
                    at + Vec3::Z * 3.47,
                    0.032,
                    0.032,
                    sides.min(8),
                    false,
                );
                if fine {
                    b.disc(s, at + Vec3::Z * 0.01, Vec3::Z, 0.07, 8);
                }
            }
            let half = Vec3::new(0.19, 0.19, 0.0);
            b.cuboid(s, -half + Vec3::Z * 2.5, half + Vec3::Z * 2.9);
            let n = if fine { 20 } else { 8 };
            let ring = [(0.29, 3.44), (0.37, 3.44), (0.37, 3.5), (0.29, 3.5)];
            b.lathe(s, Vec3::ZERO, &ring, n);
            // A lit dome below a pale saucer, which throws the light down.
            let dome = [(0.23, 3.5), (0.22, 3.62), (0.14, 3.76), (0.05, 3.82)];
            b.lathe(p.lamp(Lamp::Warm), Vec3::ZERO, &dome, n);
            let pale = p.painted(rgb(0xd4d6d4));
            let saucer = [(0.05, 3.8), (0.27, 3.87), (0.27, 3.89), (0.0, 3.93)];
            b.lathe(pale, Vec3::ZERO, &saucer, n);
            let globe = [
                (0.35, 3.5),
                (0.42, 3.58),
                (0.45, 3.71),
                (0.43, 3.86),
                (0.35, 4.0),
                (0.19, 4.09),
                (0.0, 4.12),
            ];
            b.lathe(p.globe, Vec3::ZERO, &globe, n);
        }
        Item::Tubs => {
            for (i, t) in TUBS.iter().enumerate() {
                tub(b, p, t, i as u64, fine);
            }
        }
        Item::Tub => {
            let s = p.painted(rgb(0x3a3b3d));
            let n = if fine { 24 } else { 8 };
            b.lathe(
                s,
                Vec3::ZERO,
                &[
                    (0.44, 0.0),
                    (0.56, 0.45),
                    (0.6, 0.8),
                    (0.55, 0.82),
                    (0.53, 0.72),
                ],
                n,
            );
            if fine {
                for i in 0..24 {
                    let a = i as f32 / 24.0 * TAU;
                    let d = Vec3::new(a.cos(), a.sin(), 0.0);
                    let path = [
                        d * 0.45,
                        d * 0.57 + Vec3::Z * 0.45,
                        d * 0.61 + Vec3::Z * 0.78,
                    ];
                    b.pipe(s, &path, 0.012, 3);
                }
            }
            b.disc(Surface::Mulch, Vec3::Z * 0.72, Vec3::Z, 0.54, 10);
            blossoms(b, p, 0.62, fine);
        }
        Item::BoxPlanter => {
            let s = p.painted(rgb(0x1f2224));
            let half = Vec3::new(0.36, 0.95, 0.0);
            b.cuboid(s, -half + Vec3::Z * 0.05, half + Vec3::Z * 0.78);
            let f = Frame::ground(Vec3::Z * 0.785, 0.0);
            b.rect(Surface::Mulch, &f, -0.3, 0.3, -0.88, 0.88, 0.0);
            let mut r = Rng::new(61);
            for _ in 0..if fine { 110 } else { 16 } {
                let at = Vec3::new(r.range(-0.26, 0.26), r.range(-0.84, 0.84), 0.79);
                let lean = Vec3::new(r.range(-0.12, 0.12), r.range(-0.12, 0.12), 0.0);
                let tip = at + lean + Vec3::Z * r.range(0.25, 0.6);
                let c = r.pick(&[rgb(0x7f8a4c), rgb(0x9aa05c), rgb(0x5f7340)]);
                b.tube(
                    p.painted(c),
                    at,
                    tip,
                    if fine { 0.012 } else { 0.04 },
                    0.002,
                    3,
                    false,
                );
            }
        }
        Item::TreeBed { .. } => {
            let corners = |inset: f32, z: f32| {
                let h = item.opening().unwrap() - inset;
                [(-h.x, -h.y), (h.x, -h.y), (h.x, h.y), (-h.x, h.y)]
                    .map(|(x, y)| Vec3::new(x, y, z))
            };
            // The foot reaches below a walk which is not quite flat.
            let (foot, rim) = (corners(0.0, -0.03), corners(0.08, 0.025));
            for i in 0..4 {
                let j = (i + 1) % 4;
                b.quad(Surface::ConcreteWall, [foot[i], foot[j], rim[j], rim[i]]);
            }
            b.quad(Surface::Mulch, rim);
        }
        Item::WheelStop => {
            let foot = [(0.09, 0.9), (-0.09, 0.9), (-0.09, -0.9), (0.09, -0.9)];
            let at = |i: usize, k: f32, z: f32| {
                let (x, y): (f32, f32) = foot[i % 4];
                Vec3::new(x * k, y * (0.96 + 0.04 * k), z)
            };
            for i in 0..4 {
                let q = [
                    at(i, 1.0, -0.02),
                    at(i + 1, 1.0, -0.02),
                    at(i + 1, 0.6, 0.13),
                    at(i, 0.6, 0.13),
                ];
                b.quad(Surface::ConcreteWall, q);
            }
            b.quad(
                Surface::ConcreteWall,
                [0, 1, 2, 3].map(|i| at(i, 0.6, 0.13)),
            );
        }
        Item::Dumpster => dumpster(b, p, fine),
        Item::Planter => {
            let s = Skin::new(Surface::ConcreteWall.into(), rgb(0xe7ddcc));
            b.lathe(
                s,
                Vec3::ZERO,
                &[
                    (0.42, 0.0),
                    (0.62, 0.62),
                    (0.68, 0.64),
                    (0.68, 0.74),
                    (0.6, 0.74),
                    (0.58, 0.66),
                ],
                if fine { 20 } else { 8 },
            );
            b.disc(Surface::Mulch, Vec3::Z * 0.67, Vec3::Z, 0.6, 12);
            blossoms(b, p, 0.6, fine);
        }
        Item::PowerPole { transformer } => power_pole(b, p, transformer, fine),
        Item::Head { left, dark } => {
            let glass = [rgb(0x3a0b0a), rgb(0x3a2a08), rgb(0x0a2e1c), rgb(0x3a2a08)];
            head(b, p, &glass[..if left { 4 } else { 3 }], dark, !dark, fine);
        }
        Item::BusHead => head(b, p, &[rgb(0x1b1c1e); 2], true, true, fine),
        Item::BusBar { vertical } => {
            let f = Frame::facing(Vec3::X * 0.008, 0.0);
            let (z, w, h) = match vertical {
                true => (0.5, 0.03, 0.11),
                false => (1.5, 0.11, 0.03),
            };
            let z = z * LENS;
            b.panel(p.lamp(Lamp::SignalWhite), &f, [-w, z - h, w, z + h], 0.0);
        }
        Item::Lens(l) => lens(b, p, l),
        Item::WalkHead => {
            let s = p.painted(BLACK);
            b.cuboid(s, Vec3::new(-0.2, -0.23, 0.0), Vec3::new(0.0, 0.23, 0.46));
            let f = Frame::facing(Vec3::new(0.002, 0.0, 0.0), 0.0);
            b.panel(p.void, &f, [-0.2, 0.03, 0.2, 0.43], 0.0);
            if fine {
                // Visor.
                b.bar(s, &f, -0.23, 0.23, 0.44, 0.46, 0.0, 0.16, skip::BACK);
                for u in [-0.23, 0.21] {
                    b.bar(s, &f, u, u + 0.02, 0.12, 0.46, 0.0, 0.14, skip::BACK);
                }
            }
        }
        Item::Hand => glyph(b, p.lamp(Lamp::SignalOrange), &HAND, 0.0),
        Item::Person => glyph(b, p.lamp(Lamp::SignalWhite), &PERSON, 0.0),
        Item::Countdown(n) => {
            let f = Frame::facing(Vec3::new(0.012, -0.0, 0.0), 0.0);
            digits(b, p.lamp(Lamp::SignalOrange), &f.moved(0.025, 0.12, 0.0), n);
        }
        Item::TransitHead => {
            let s = p.painted(BLACK);
            let pole = p.painted(DARK_GREEN);
            let foot = Vec3::X * -0.28;
            b.tube(pole, foot, foot + Vec3::Z * 0.3, 0.13, 0.13, sides, true);
            b.tube(pole, foot, foot + Vec3::Z * 3.6, 0.07, 0.07, sides, true);
            b.cuboid(
                s,
                Vec3::new(-0.18, -0.13, BARS),
                Vec3::new(0.0, 0.13, BARS + 0.75),
            );
            for i in 0..3 {
                let z = BARS + 0.125 + 0.25 * i as f32;
                b.disc(p.void, Vec3::new(0.003, 0.0, z), Vec3::X, 0.1, sides);
            }
        }
        Item::Bar(kind) => {
            let f = Frame::facing(Vec3::new(0.012, 0.0, BARS), 0.0);
            let m = p.lamp(Lamp::SignalWhite);
            match kind {
                0 => b.panel(
                    p.lamp(Lamp::SignalOrange),
                    &f,
                    [-0.08, 0.605, 0.08, 0.645],
                    0.0,
                ),
                1 => face(
                    b,
                    p.lamp(Lamp::SignalYellow).into(),
                    &f,
                    &[
                        Vec2::new(-0.07, 0.32),
                        Vec2::new(0.07, 0.32),
                        Vec2::new(0.0, 0.44),
                    ],
                ),
                _ => b.panel(m, &f, [-0.02, 0.045, 0.02, 0.205], 0.0),
            }
        }
        Item::CabinetTall => {
            let h = 1.6;
            let s = p.painted(rgb(0xb9bcb8));
            b.cuboid(
                Surface::ConcreteWall,
                Vec3::new(-0.35, -0.5, 0.0),
                Vec3::new(0.35, 0.5, 0.12),
            );
            b.cuboid(s, Vec3::new(-0.28, -0.42, 0.12), Vec3::new(0.28, 0.42, h));
            if fine {
                let f = Frame::facing(Vec3::new(0.28, 0.0, 0.12), 0.0);
                b.bar(s, &f, -0.38, 0.38, 0.06, h - 0.2, 0.0, 0.012, skip::BACK);
                b.bar(p.steel, &f, 0.28, 0.31, 0.6, 0.75, 0.0, 0.04, skip::BACK);
            }
        }
        Item::GateMast => {
            let s = galvanized();
            b.cuboid(
                Surface::ConcreteWall,
                Vec3::new(-0.45, -0.45, 0.0),
                Vec3::new(0.45, 0.45, 0.15),
            );
            b.tube(s, Vec3::Z * 0.15, Vec3::Z * 4.4, 0.065, 0.065, sides, true);
            // Mechanism.
            b.cuboid(s, Vec3::new(-0.3, -0.2, 0.75), Vec3::new(0.1, 0.2, 1.45));
            crossbuck(b, p, 3.75, 0.08);
            // Bell.
            b.lathe(
                p.painted(BLACK),
                Vec3::Z * 4.42,
                &[(0.0, 0.0), (0.13, 0.03), (0.15, 0.12), (0.0, 0.2)],
                sides,
            );
            let f = Frame::facing(Vec3::new(0.09, 0.0, 1.75), 0.0);
            regulatory(b, p, &f, 0.38, 0.3);
            let t = Text::new(Font::Highway, 0.07, BLACK).align(Align::Center);
            p.label(b, &f.moved(0.0, 0.17, 0.004), "2", &t);
            p.label(b, &f.moved(0.0, 0.06, 0.004), "TRACKS", &t);
        }
        Item::GateFlashers => {
            let s = p.painted(BLACK);
            for (z, x) in [(2.85, 0.12f32), (2.85, -0.12)] {
                b.cuboid(
                    s,
                    Vec3::new(x.min(0.0), -0.45, z - 0.03),
                    Vec3::new(x.max(0.0), 0.45, z + 0.03),
                );
                for y in [-0.38, 0.38] {
                    let c = Vec3::new(x, y, z);
                    let d = Vec3::X * x.signum();
                    b.disc(s, c + d * 0.06, d, 0.3, if fine { 20 } else { 8 });
                    b.disc(s, c + d * 0.05, -d, 0.3, if fine { 20 } else { 8 });
                    b.disc(p.painted(rgb(0x4a0d0c)), c + d * 0.065, d, 0.15, sides);
                    if fine {
                        visor(b, s, c + d * 0.06, d, 0.155, 0.24);
                    }
                }
            }
        }
        Item::Flasher(side) => {
            for x in [0.19f32, -0.19] {
                let y = if side == 0 { -0.38 } else { 0.38 } * x.signum();
                b.disc(
                    p.lamp(Lamp::SignalRed),
                    Vec3::new(x, y, 2.85),
                    Vec3::X * x.signum(),
                    0.145,
                    14,
                );
            }
        }
        Item::GateArm(halves) => {
            let len = halves as f32 * 0.5;
            let n = (len / 0.41) as usize;
            for i in 0..n {
                let color = if i % 2 == 0 { rgb(0xc3161c) } else { WHITE };
                let (x0, x1) = (0.3 + i as f32 * 0.41, 0.3 + (i + 1) as f32 * 0.41);
                b.cuboid(
                    p.sheeted(color),
                    Vec3::new(x0, -0.02, -0.06),
                    Vec3::new(x1, 0.02, 0.06),
                );
            }
            // Counterweights.
            for y in [-0.26, 0.22] {
                b.cuboid(
                    p.painted(BLACK),
                    Vec3::new(-0.9, y, -0.1),
                    Vec3::new(0.3, y + 0.04, 0.1),
                );
                b.cuboid(
                    p.painted(BLACK),
                    Vec3::new(-1.1, y - 0.05, -0.2),
                    Vec3::new(-0.75, y + 0.09, 0.2),
                );
            }
            for k in 0..3 {
                let x = 0.6 + (len - 0.8) * k as f32 / 2.0;
                b.tube(
                    p.painted(rgb(0x7a1410)),
                    Vec3::new(x, 0.0, 0.06),
                    Vec3::new(x, 0.0, 0.16),
                    0.045,
                    0.045,
                    8,
                    true,
                );
            }
        }
        Item::Mast { commuter, white } => {
            let (s, h) = match (commuter, white) {
                (true, _) => (galvanized(), 8.8),
                (_, true) => (p.painted(rgb(0xd9dad6)), 7.6),
                _ => (p.painted(DARK_GREEN), 7.6),
            };
            let sides = if fine { 14 } else { 4 };
            let footing = if white { (0.62, 0.07) } else { (0.38, 0.12) };
            if white && fine {
                let rust = Surface::MetalRusty;
                b.cuboid(
                    rust,
                    Vec3::new(-0.21, -0.21, 0.05),
                    Vec3::new(0.21, 0.21, 0.33),
                );
            }
            b.tube(
                Surface::ConcreteWall,
                Vec3::Z * -0.3,
                Vec3::Z * footing.1,
                footing.0,
                footing.0,
                sides,
                true,
            );
            b.tube(s, Vec3::Z * 0.1, Vec3::Z * h, 0.15, 0.13, sides, true);
        }
        Item::CatenaryArm => arm(b, p, fine),
    }
}

fn cobra(b: &mut Builder, p: &Palette, s: Skin, out: f32, up: f32, sides: u32, fine: bool) {
    let r = 0.06 + up * 0.006;
    b.tube(s, Vec3::ZERO, Vec3::Z * 0.05, r * 1.9, r * 1.9, 4, true);
    b.tube(
        s,
        Vec3::Z * 0.04,
        Vec3::Z * (up - 0.7),
        r,
        r * 0.62,
        sides,
        false,
    );
    let n = if fine { 6 } else { 2 };
    let path: Vec<Vec3> = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            Vec3::new(
                (out - 0.3) * t,
                0.0,
                up - 0.85 + 0.9 * (t * FRAC_PI_2).sin(),
            )
        })
        .collect();
    b.pipe(s, &path, r * 0.42, if fine { 8 } else { 3 });
    // Flat LED head.
    let head = p.painted(rgb(0x8d9193));
    b.cuboid(
        head,
        Vec3::new(out - 0.38, -0.13, up),
        Vec3::new(out + 0.3, 0.13, up + 0.09),
    );
    lamp_panel(
        b,
        p.lamp(Lamp::Street),
        [out - 0.2, out + 0.27],
        0.11,
        up - 0.004,
        fine,
    );
    if fine {
        b.cuboid(
            p.painted(BLACK),
            Vec3::new(out - 0.3, -0.03, up + 0.09),
            Vec3::new(out - 0.24, 0.03, up + 0.15),
        );
    }
}

fn swept(b: &mut Builder, p: &Palette, [out, up]: [f32; 2], pair: bool, sides: u32, fine: bool) {
    const BEND: f32 = 1.1;
    let s = p.painted(BLACK);
    let low = up - 0.35 - BEND;
    b.tube(s, Vec3::ZERO, Vec3::Z * 0.05, 0.2, 0.2, 4, true);
    b.tube(s, Vec3::Z * 0.04, Vec3::Z * low, 0.11, 0.075, sides, false);
    let n = if fine { 6 } else { 2 };
    for side in if pair { &[1.0f32, -1.0][..] } else { &[1.0] } {
        let mut path: Vec<Vec3> = (0..=n)
            .map(|i| {
                let (sin, cos) = (i as f32 / n as f32 * FRAC_PI_2 * 0.92).sin_cos();
                Vec3::new(side * BEND * (1.0 - cos), 0.0, low + BEND * sin)
            })
            .collect();
        path.push(Vec3::new(side * (out - 0.3), 0.0, up + 0.03));
        b.pipe(s, &path, 0.05, if fine { 8 } else { 3 });
        let span = |a: f32, z: f32| [(side * a).min(side * z), (side * a).max(side * z)];
        let head = span(out - 0.38, out + 0.3);
        b.cuboid(
            s,
            Vec3::new(head[0], -0.13, up),
            Vec3::new(head[1], 0.13, up + 0.09),
        );
        lamp_panel(
            b,
            p.lamp(Lamp::Street),
            span(out - 0.2, out + 0.27),
            0.11,
            up - 0.004,
            fine,
        );
    }
}

/// Straight arm of East Colfax's lamps from `at` on a post toward the unit
/// vector `to`, with a flat LED head whose middle is `out` meters away.
pub(super) fn slim_arm(b: &mut Builder, p: &Palette, at: Vec3, to: Vec3, out: f32, fine: bool) {
    const RISE: f32 = 0.07;
    let s = p.painted(COLFAX);
    let end = at + to * (out - 0.3) + Vec3::Z * (out * RISE);
    b.tube(s, at, end, 0.045, 0.032, if fine { 8 } else { 3 }, false);
    let head = Frame::ground(end - Vec3::Z * 0.02, to.y.atan2(to.x));
    b.bar(s, &head, -0.05, 0.62, -0.15, 0.15, 0.0, 0.075, 0);
    // Deeper from afar, or the lamp would fall between pixels.
    let drop = if fine { 0.03 } else { 0.12 };
    let lens = p.lamp(Lamp::Street);
    b.bar(lens, &head, 0.1, 0.55, -0.12, 0.12, -drop, 0.0, 0);
}

/// Lens which faces down, and stands proud of the lamp's head so that drivers
/// see the glare from far along the road.
fn lamp_panel(b: &mut Builder, m: MaterialId, x: [f32; 2], half: f32, z: f32, fine: bool) {
    // Deeper from afar, or the lamp would fall between pixels.
    let drop = if fine { 0.05 } else { 0.15 };
    b.cuboid(
        m,
        Vec3::new(x[0], -half, z - drop),
        Vec3::new(x[1], half, z),
    );
}

/// Perforated square sign post.
pub(super) fn post(b: &mut Builder, h: f32, fine: bool) {
    let r = 0.025;
    let s = galvanized();
    if fine {
        b.cuboid(
            s,
            Vec3::new(-r - 0.006, -r - 0.006, 0.0),
            Vec3::new(r + 0.006, r + 0.006, 0.25),
        );
    }
    b.cuboid(s, Vec3::new(-r, -r, 0.0), Vec3::new(r, r, h));
}

/// Yellow of warning signs.
pub(super) const CAUTION: Color = rgb(0xf5b51e);

/// Diamond with an arrow that turns once, or winds, over a plate with a speed.
fn bend(b: &mut Builder, p: &Palette, [left, winding]: [bool; 2], mph: u8, fine: bool) {
    post(b, 3.35, fine);
    let f = Frame::facing(Vec3::new(0.045, 0.0, 2.75), 0.0);
    let diamond = |r: f32| [[0.0, -r], [r, 0.0], [0.0, r], [-r, 0.0]].map(Vec2::from);
    plate(b, p, &f, &diamond(0.54), CAUTION);
    let k = if left { 1.0 } else { -1.0 };
    let path: &[[f32; 2]] = if winding {
        &[
            [0.03, -0.32],
            [0.03, -0.19],
            [-0.07, -0.08],
            [-0.07, 0.0],
            [0.05, 0.1],
            [0.05, 0.2],
        ]
    } else {
        &[[0.09, -0.3], [0.09, -0.05], [0.04, 0.07], [-0.07, 0.17]]
    };
    let path: Vec<Vec2> = path.iter().map(|q| Vec2::new(q[0] * k, q[1])).collect();
    arrow(b, p, &f.moved(0.0, 0.0, 0.003), &path, 1.0);
    let f = f.moved(0.0, -0.95, 0.0);
    plate(
        b,
        p,
        &f,
        &rounded([-0.23, 0.0, 0.23, 0.46], [0.03; 4]),
        CAUTION,
    );
    let t = Text::new(Font::Highway, 0.2, BLACK).align(Align::Center);
    p.label(b, &f.moved(0.0, 0.2, 0.004), &mph.to_string(), &t);
    let t = Text::new(Font::Highway, 0.075, BLACK).align(Align::Center);
    p.label(b, &f.moved(0.0, 0.07, 0.004), "M.P.H.", &t);
}

/// Black arrow along a path, with a line 72 mm wide at a `scale` of 1.
fn arrow(b: &mut Builder, p: &Palette, f: &Frame, path: &[Vec2], scale: f32) {
    let side = |i: usize| {
        let a = path[i.saturating_sub(1)];
        let z = path[(i + 1).min(path.len() - 1)];
        (z - a).normalize_or(Vec2::Y).perp() * 0.036 * scale
    };
    for i in 1..path.len() {
        let (a, z) = (path[i - 1], path[i]);
        let quad = [a - side(i - 1), z - side(i), z + side(i), a + side(i - 1)];
        face(b, p.sheeted(BLACK), f, &quad);
    }
    let tip = path[path.len() - 1];
    let on = (tip - path[path.len() - 2]).normalize_or(Vec2::Y) * scale;
    let head = [
        tip - on.perp() * 0.1,
        tip + on * 0.16,
        tip + on.perp() * 0.1,
    ];
    face(b, p.sheeted(BLACK), f, &head);
}

/// Size of a plate with a limit for trains.
pub(super) fn rail_plate(commuter: bool) -> Vec2 {
    // Judged from photos: 18 by 24 inches at County Line, Garrison, Knox, and
    // Perry stations, and 18 inches square on the N Line at East 124th Avenue.
    Vec2::new(0.457, if commuter { 0.457 } else { 0.61 })
}

fn rail_limit(
    b: &mut Builder,
    p: &Palette,
    mph: u8,
    branch: Option<(bool, u8)>,
    mount: Mount,
    commuter: bool,
    fine: bool,
) {
    let size = rail_plate(commuter);
    let foot = if commuter || mount == Mount::Walk {
        2.15
    } else {
        1.9
    };
    let (ahead, aside) = match mount {
        Mount::Pole { left } => (0.18, if left { -0.1 } else { 0.1 }),
        _ => {
            post(b, foot + size.y, fine);
            (0.045, 0.0)
        }
    };
    let mut plate_at = |u: f32, mph: u8, way: Option<(f32, bool)>| {
        let f = Frame::facing(Vec3::new(ahead, 0.0, foot), 0.0).moved(u + aside, 0.0, 0.0);
        let w = size.x / 2.0;
        // Only the light rail sign has a border.
        let e = if commuter { 0.0 } else { 0.009 };
        let edge = if commuter { WHITE } else { BLACK };
        plate(b, p, &f, &rounded([-w, 0.0, w, size.y], [0.045; 4]), edge);
        let white = rounded([-w + e, e, w - e, size.y - e], [0.045 - e; 4]);
        face(b, p.sheeted(WHITE), &f.moved(0.0, 0.0, 0.002), &white);
        let mut line = |u: f32, v: f32, height: f32, text: &str| {
            let t = Text::new(Font::Highway, height, BLACK).align(Align::Center);
            p.label(b, &f.moved(u, v, 0.004), text, &t);
        };
        if !commuter {
            line(0.0, 0.505, 0.066, "SPEED");
            line(0.0, 0.415, 0.066, "LIMIT");
            line(0.0, 0.055, 0.055, "MPH");
        }
        let Some((side, turns)) = way else {
            let (v, height) = if commuter {
                (0.107, 0.243)
            } else {
                (0.155, 0.215)
            };
            line(0.0, v, height, &mph.to_string());
            return;
        };
        let low = if commuter { 0.021 } else { 0.0 };
        line(-0.055 * side, 0.165 - low, 0.17, &mph.to_string());
        let path: &[[f32; 2]] = if turns {
            &[[-0.02, 0.15], [-0.02, 0.22], [0.0, 0.265], [0.03, 0.285]]
        } else {
            &[[0.0, 0.15], [0.0, 0.3]]
        };
        let path: Vec<Vec2> = path
            .iter()
            .map(|q| Vec2::new(side * (0.16 + q[0]), q[1] - low))
            .collect();
        arrow(b, p, &f.moved(0.0, 0.0, 0.004), &path, 0.3);
    };
    match branch {
        None => plate_at(0.0, mph, None),
        Some((left, slow)) => {
            let side = if left { -1.0 } else { 1.0 };
            let u = size.x / 2.0 + 0.005;
            plate_at(-side * u, mph, Some((-side, false)));
            plate_at(side * u, slow, Some((side, true)));
        }
    }
}

/// Regular polygon, counterclockwise.
fn polygon(n: usize, r: f32, start: f32) -> Vec<Vec2> {
    (0..n)
        .map(|i| {
            let a = start + i as f32 / n as f32 * TAU;
            Vec2::new(a.cos(), a.sin()) * r
        })
        .collect()
}

/// Rectangle from `[r[0], r[1]]` to `[r[2], r[3]]`, counterclockwise from the
/// lower left, with the radius of each corner.
pub(crate) fn rounded(r: [f32; 4], corners: [f32; 4]) -> Vec<Vec2> {
    let [u0, v0, u1, v1] = r;
    let square = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)];
    let mut out = Vec::new();
    for (i, ((u, v), c)) in square.into_iter().zip(corners).enumerate() {
        if c <= 0.0 {
            out.push(Vec2::new(u, v));
            continue;
        }
        let toward = Vec2::from_angle(FRAC_PI_2 * i as f32 + PI / 4.0).signum();
        let center = Vec2::new(u, v) + toward * c;
        out.extend((0..=4).map(|k| {
            let a = PI + FRAC_PI_2 * (i as f32 + k as f32 / 4.0);
            center + Vec2::from_angle(a) * c
        }));
    }
    out
}

/// Flat shape on a frame, as a fan about the average point.
pub(crate) fn face(b: &mut Builder, s: Skin, f: &Frame, shape: &[Vec2]) {
    let poly = crate::kit::polygon(shape);
    let (points, idx) = crate::kit::triangulate(&poly);
    for t in idx.as_chunks::<3>().0 {
        let v = t.map(|i| points[i as usize]);
        let turn = (v[1] - v[0]).perp_dot(v[2] - v[0]);
        let v = if turn < 0.0 { [v[0], v[2], v[1]] } else { v };
        b.tri(s, v.map(|q| f.at(q.x, q.y, 0.0)));
    }
}

/// Sign blank with an aluminum back.
pub(super) fn plate(b: &mut Builder, p: &Palette, f: &Frame, shape: &[Vec2], color: Color) {
    face(b, p.sheeted(color), f, shape);
    let back = f.moved(0.0, 0.0, -0.004).flipped();
    let mirrored: Vec<Vec2> = shape.iter().rev().map(|q| Vec2::new(-q.x, q.y)).collect();
    face(b, p.steel.into(), &back, &mirrored);
}

/// White rectangle with a black border, standing on the frame's origin.
pub(super) fn regulatory(b: &mut Builder, p: &Palette, f: &Frame, w: f32, h: f32) {
    let u = w / 2.0;
    b.panel(p.sheeted(BLACK), f, [-u, 0.0, u, h], 0.0);
    b.panel(
        p.sheeted(WHITE),
        f,
        [-u + 0.012, 0.012, u - 0.012, h - 0.012],
        0.002,
    );
    b.panel(p.steel, &f.flipped(), [-u, 0.0, u, h], 0.003);
}

fn crossbuck(b: &mut Builder, p: &Palette, z: f32, x: f32) {
    for side in [1.0f32, -1.0] {
        let heading = if side > 0.0 { 0.0 } else { PI };
        let f = Frame::facing(Vec3::new(x * side, 0.0, z), heading);
        for (i, turn) in [0.785f32, -0.785].into_iter().enumerate() {
            let r = Frame {
                r: f.r * turn.cos() + f.up * turn.sin(),
                up: f.up * turn.cos() - f.r * turn.sin(),
                ..f
            }
            .moved(0.0, 0.0, 0.006 * i as f32);
            b.panel(p.sheeted(WHITE), &r, [-0.6, -0.115, 0.6, 0.115], 0.0);
            let t = Text::new(Font::Highway, 0.12, BLACK).align(Align::Center);
            if i == 1 {
                p.label(b, &r.moved(0.0, -0.06, 0.004), "RAILROAD", &t);
            } else {
                for (u, w) in [(-0.35, "CROSS"), (0.35, "ING")] {
                    p.label(b, &r.moved(u, -0.06, 0.004), w, &t);
                }
            }
        }
    }
}

fn bench(b: &mut Builder, p: &Palette, fine: bool) {
    // Steel straps, as at Downtown Boulder Station and on Denver's malls.
    let s = p.painted(BLACK);
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let half = 0.9;
    if fine {
        for i in 0..22 {
            let u = -half + 0.04 + i as f32 * (2.0 * half - 0.08) / 21.0;
            let path = [
                f.at(u, 0.42, 0.26),
                f.at(u, 0.44, 0.2),
                f.at(u, 0.42, -0.12),
                f.at(u, 0.5, -0.19),
                f.at(u, 0.84, -0.28),
            ];
            for w in path.windows(2) {
                let side = f.r * 0.022;
                b.quad(s, [w[0] - side, w[0] + side, w[1] + side, w[1] - side]);
                b.quad(s, [w[0] + side, w[0] - side, w[1] - side, w[1] + side]);
            }
        }
    } else {
        for (lo, hi) in [
            ((0.43, 0.25), (0.43, -0.15)),
            ((0.45, -0.17), (0.84, -0.28)),
        ] {
            let q = [
                f.at(-half, lo.0, lo.1),
                f.at(half, lo.0, lo.1),
                f.at(half, hi.0, hi.1),
                f.at(-half, hi.0, hi.1),
            ];
            b.quad(s, q);
            b.quad(s, [q[1], q[0], q[3], q[2]]);
        }
    }
    for u in [-half, half] {
        let path = [
            f.at(u, 0.0, 0.24),
            f.at(u, 0.64, 0.22),
            f.at(u, 0.66, -0.2),
            f.at(u, 0.0, -0.2),
        ];
        b.pipe(s, &path, 0.022, if fine { 6 } else { 3 });
        b.pipe(s, &[f.at(u, 0.42, 0.24), f.at(u, 0.42, -0.2)], 0.02, 4);
    }
    b.pipe(
        s,
        &[f.at(-half, 0.85, -0.285), f.at(half, 0.85, -0.285)],
        0.02,
        4,
    );
    b.pipe(
        s,
        &[f.at(-half, 0.42, 0.265), f.at(half, 0.42, 0.265)],
        0.02,
        4,
    );
}

/// Half of the length, for three people.
const SETTEE: f64 = 1.0;

fn settee(b: &mut Builder, p: &Palette, back: bool, fine: bool) {
    let s = p.painted(rgb(0x5b5e63));
    let f = Frame::facing(Vec3::ZERO, 0.0);
    let half = SETTEE as f32;
    let both = |b: &mut Builder, q: [Vec3; 4]| {
        b.quad(s, q);
        b.quad(s, [q[1], q[0], q[3], q[2]]);
    };
    // Depth and height of the bent sheet, from the front edge.
    let sheet: &[[f32; 2]] = if back {
        &[
            [0.32, 0.38],
            [0.28, 0.43],
            [0.06, 0.43],
            [-0.14, 0.42],
            [-0.2, 0.46],
            [-0.25, 0.64],
            [-0.3, 0.84],
            [-0.33, 0.84],
        ]
    } else {
        &[
            [0.32, 0.37],
            [0.28, 0.43],
            [0.0, 0.43],
            [-0.28, 0.43],
            [-0.32, 0.37],
        ]
    };
    let last = sheet.len() - 2;
    for (k, w) in sheet.windows(2).enumerate() {
        let (a, z) = (Vec2::from(w[0]), Vec2::from(w[1]));
        let piece = |b: &mut Builder, u: [f32; 2], t: [f32; 2]| {
            let [a, z] = t.map(|t| a.lerp(z, t));
            let q = [(u[0], a), (u[1], a), (u[1], z), (u[0], z)];
            both(b, q.map(|(u, d)| f.at(u, d.y, d.x)));
        };
        if !fine || k == 0 || k == last {
            piece(b, [-half, half], [0.0, 1.0]);
            continue;
        }
        // Two columns of slots in each seat.
        const COLUMNS: usize = 6;
        const BRIDGE: f32 = 0.035;
        let wide = 2.0 * half / COLUMNS as f32;
        for i in 0..=COLUMNS {
            let u = -half + wide * i as f32;
            let u = [(u - BRIDGE).max(-half), (u + BRIDGE).min(half)];
            piece(b, u, [0.0, 1.0]);
        }
        let slots = (a.distance(z) / 0.05).round().max(1.0);
        for i in 0..slots as usize {
            let t = [(i as f32 + 0.35) / slots, (i as f32 + 1.0) / slots];
            for c in 0..COLUMNS {
                let u = -half + wide * c as f32;
                piece(b, [u + BRIDGE, u + wide - BRIDGE], t);
            }
        }
    }
    let arm: &[[f32; 2]] = if back {
        &[[0.25, 0.43], [0.2, 0.61], [-0.12, 0.65], [-0.22, 0.56]]
    } else {
        &[[0.17, 0.43], [0.14, 0.6], [-0.14, 0.62], [-0.19, 0.43]]
    };
    for i in 0..4 {
        let u = -half + 0.03 + (2.0 * half - 0.06) * i as f32 / 3.0;
        for w in arm.windows(2) {
            let [a, z] = [w[0], w[1]];
            let q = [(-0.03, a), (0.03, a), (0.03, z), (-0.03, z)];
            both(b, q.map(|(x, d)| f.at(u + x, d[1], d[0])));
        }
    }
    for u in [0.3 - half, half - 0.3] {
        for (top, foot) in [(0.2, 0.3), (-0.17, -0.27)] {
            let (top, foot) = (f.at(u, 0.42, top), f.at(u, 0.0, foot));
            b.tube(s, foot, top, 0.015, 0.035, 4, false);
        }
    }
}

/// Colorado's flag.
fn flag(b: &mut Builder, p: &Palette, fine: bool) {
    let n = if fine { 10 } else { 3 };
    let (w, h) = (1.8, 1.2);
    let at = |t: f32, v: f32| {
        let wave = (t * 7.0).sin() * 0.12 * t;
        Vec3::new(
            0.05 + w * t * 0.96,
            wave,
            9.85 - h * (1.0 - v) - 0.12 * t * t,
        )
    };
    let blue = rgb(0x1f3f7f);
    let bands = [
        (0.0, 1.0 / 3.0, blue),
        (1.0 / 3.0, 2.0 / 3.0, WHITE),
        (2.0 / 3.0, 1.0, blue),
    ];
    for (v0, v1, color) in bands {
        for i in 0..n {
            let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            let q = [at(t0, v0), at(t1, v0), at(t1, v1), at(t0, v1)];
            let s = p.flat(color);
            b.quad(s, q);
            b.quad(s, [q[1], q[0], q[3], q[2]]);
        }
    }
    // The C, around a gold disc.
    for side in [1.0f32, -1.0] {
        let c = at(0.38, 0.5);
        let n = Vec3::Y * side;
        b.disc(p.flat(rgb(0xbf1e2d)), c + n * 0.05, n, 0.36, 18);
        b.disc(p.flat(rgb(0xf2c230)), c + n * 0.055, n, 0.18, 14);
        let q = [
            c + Vec3::new(0.1, 0.0, -0.09),
            c + Vec3::new(0.38, 0.0, -0.09),
            c + Vec3::new(0.38, 0.0, 0.09),
            c + Vec3::new(0.1, 0.0, 0.09),
        ]
        .map(|q| q + n * 0.053);
        b.quad(
            p.flat(WHITE),
            if side < 0.0 {
                q
            } else {
                [q[1], q[0], q[3], q[2]]
            },
        );
    }
}

/// Crossarm heights and insulator offsets, for the wires.
pub const POLE_HEIGHT: f32 = 11.0;
pub const WIRES: [(f32, f32); 5] = [
    (-1.05, 10.55),
    (0.45, 10.55),
    (1.05, 10.55),
    (0.12, 8.6),
    (0.14, 7.2),
];

fn power_pole(b: &mut Builder, p: &Palette, transformer: bool, fine: bool) {
    let wood = Skin::new(Surface::SidingWood.into(), rgb(0xb8a895));
    let sides = if fine { 10 } else { 4 };
    b.tube(
        wood,
        Vec3::ZERO,
        Vec3::Z * POLE_HEIGHT,
        0.16,
        0.11,
        sides,
        true,
    );
    // The arm spans the wires, which run along the heading.
    b.cuboid(wood, Vec3::new(0.1, -1.2, 10.3), Vec3::new(0.2, 1.2, 10.42));
    if fine {
        for side in [-1.0f32, 1.0] {
            b.pipe(
                galvanized(),
                &[
                    Vec3::new(0.12, 0.0, 9.7),
                    Vec3::new(0.15, side * 0.7, 10.32),
                ],
                0.012,
                4,
            );
        }
        for (y, z) in &WIRES[..3] {
            b.lathe(
                p.painted(rgb(0x6f5a4e)),
                Vec3::new(0.15, *y, 10.42),
                &[
                    (0.03, 0.0),
                    (0.06, 0.03),
                    (0.035, 0.05),
                    (0.06, 0.08),
                    (0.025, z - 10.42),
                ],
                8,
            );
        }
    }
    if transformer {
        b.lathe(
            p.painted(rgb(0x9da3a1)),
            Vec3::new(-0.42, 0.0, 8.7),
            &[
                (0.0, 0.0),
                (0.24, 0.0),
                (0.25, 0.05),
                (0.25, 0.85),
                (0.2, 0.92),
                (0.0, 0.94),
            ],
            if fine { 14 } else { 6 },
        );
        b.cuboid(
            galvanized(),
            Vec3::new(-0.2, -0.1, 9.1),
            Vec3::new(-0.08, 0.1, 9.3),
        );
    }
}

fn visor(b: &mut Builder, s: Skin, c: Vec3, d: Vec3, r: f32, len: f32) {
    // Open tunnel, cut away below.
    let up = Vec3::Z;
    let side = up.cross(d);
    let n = 9;
    let at = |i: usize| {
        let a = -0.9 + (PI + 1.8) * i as f32 / n as f32;
        side * a.cos() * r + up * a.sin() * r
    };
    for i in 0..n {
        let (p, q) = (at(i), at(i + 1));
        let depth = |v: Vec3| d * len * (0.7 + 0.3 * (v.z / r));
        let outer = [c + q, c + p, c + p + depth(p), c + q + depth(q)];
        let flat = (outer[1] - outer[0]).cross(outer[3] - outer[0]).dot(p) > 0.0;
        let (o, i) = if flat {
            (outer, [outer[1], outer[0], outer[3], outer[2]])
        } else {
            ([outer[1], outer[0], outer[3], outer[2]], outer)
        };
        b.quad(s, o);
        b.quad(s, i);
    }
}

/// Shell with unlit `glass` from the top down.
fn head(b: &mut Builder, p: &Palette, glass: &[Color], dark: bool, border: bool, fine: bool) {
    let h = glass.len() as f32 * LENS;
    let shell = p.painted(if dark { BLACK } else { rgb(0xd9a11a) });
    let black = p.painted(rgb(0x141414));
    b.cuboid(
        shell,
        Vec3::new(-0.2, -0.17, 0.0),
        Vec3::new(-0.01, 0.17, h),
    );
    let f = Frame::facing(Vec3::new(-0.01, 0.0, 0.0), 0.0);
    b.panel(black, &f, [-0.168, 0.0, 0.168, h], 0.001);
    if border {
        // Backplate with a reflective border.
        b.panel(
            p.sheeted(rgb(0xe3c51f)),
            &f,
            [-0.31, -0.13, 0.31, h + 0.13],
            0.001,
        );
        b.panel(black, &f, [-0.265, -0.085, 0.265, h + 0.085], 0.004);
        b.panel(black, &f.flipped(), [-0.31, -0.13, 0.31, h + 0.13], 0.0);
    }
    for (i, glass) in glass.iter().enumerate() {
        let z = h - (i as f32 + 0.5) * LENS;
        let c = Vec3::new(0.0, 0.0, z);
        b.disc(
            p.painted(*glass),
            c,
            Vec3::X,
            0.15,
            if fine { 16 } else { 6 },
        );
        if fine {
            visor(b, black, Vec3::new(-0.006, 0.0, z), Vec3::X, 0.16, 0.24);
        }
    }
}

fn lens(b: &mut Builder, p: &Palette, l: Lens) {
    let lamp = match l {
        Lens::Red | Lens::RedLeft | Lens::RedUp => Lamp::SignalRed,
        Lens::Yellow | Lens::YellowLeft | Lens::YellowUp => Lamp::SignalYellow,
        Lens::Green | Lens::GreenLeft | Lens::GreenUp => Lamp::SignalGreen,
    };
    let m = p.lamp(lamp);
    let c = Vec3::X * 0.008;
    let f = Frame::facing(c, 0.0);
    if matches!(l, Lens::RedUp | Lens::YellowUp | Lens::GreenUp) {
        const WINGS: [[f32; 2]; 6] = [
            [0.0, 0.125],
            [-0.125, 0.02],
            [-0.09, -0.025],
            [0.0, 0.05],
            [0.09, -0.025],
            [0.125, 0.02],
        ];
        face(b, m.into(), &f, &WINGS.map(Vec2::from));
        b.panel(m, &f, [-0.026, -0.125, 0.026, 0.035], 0.0);
    } else if matches!(l, Lens::RedLeft | Lens::YellowLeft | Lens::GreenLeft) {
        let v = |x: f32, y: f32| Vec2::new(x, y);
        face(
            b,
            m.into(),
            &f,
            &[v(-0.125, 0.0), v(-0.03, -0.085), v(-0.03, 0.085)],
        );
        b.panel(m, &f, [-0.04, -0.028, 0.115, 0.028], 0.0);
    } else {
        b.disc(m, c, Vec3::X, 0.142, 16);
    }
}

const HAND: [[f32; 4]; 7] = [
    [-0.165, 0.1, -0.075, 0.22],
    [-0.165, 0.22, -0.145, 0.34],
    [-0.14, 0.22, -0.12, 0.38],
    [-0.115, 0.22, -0.095, 0.37],
    [-0.09, 0.22, -0.073, 0.33],
    [-0.075, 0.15, -0.05, 0.19],
    [-0.055, 0.17, -0.035, 0.25],
];

const PERSON: [[f32; 4]; 8] = [
    [-0.13, 0.34, -0.095, 0.38],
    [-0.135, 0.21, -0.09, 0.33],
    [-0.16, 0.24, -0.135, 0.31],
    [-0.09, 0.26, -0.055, 0.285],
    [-0.145, 0.13, -0.12, 0.21],
    [-0.165, 0.09, -0.13, 0.13],
    [-0.105, 0.14, -0.08, 0.21],
    [-0.085, 0.09, -0.055, 0.14],
];

fn glyph(b: &mut Builder, m: MaterialId, bars: &[[f32; 4]], u: f32) {
    let f = Frame::facing(Vec3::new(0.012, 0.0, 0.0), 0.0);
    for r in bars {
        b.panel(m, &f, [r[0] + u, r[1], r[2] + u, r[3]], 0.0);
    }
}

/// Seven-segment digits, 23 cm tall.
fn digits(b: &mut Builder, m: MaterialId, f: &Frame, n: u8) {
    const SEGMENTS: [u8; 10] = [
        0b1110111, 0b0100100, 0b1011101, 0b1101101, 0b0101110, 0b1101011, 0b1111011, 0b0100101,
        0b1111111, 0b1101111,
    ];
    let (w, h, t) = (0.075, 0.115, 0.018);
    for (k, d) in [n / 10, n % 10].into_iter().enumerate() {
        if k == 0 && d == 0 {
            continue;
        }
        let u = k as f32 * 0.095 - 0.01;
        // Top, upper left, upper right, middle, lower left, lower right, and
        // bottom.
        let bars = [
            [0.0, 2.0 * h - t, w, 2.0 * h],
            [0.0, h, t, 2.0 * h],
            [w - t, h, w, 2.0 * h],
            [0.0, h - t / 2.0, w, h + t / 2.0],
            [0.0, 0.0, t, h],
            [w - t, 0.0, w, h],
            [0.0, 0.0, w, t],
        ];
        for (i, r) in bars.iter().enumerate() {
            if SEGMENTS[d as usize] >> i & 1 == 1 {
                b.panel(m, f, [u + r[0], r[1], u + r[2], r[3]], 0.0);
            }
        }
    }
}

/// Contact wire's height, and how far the arms reach.
pub const CONTACT: f32 = 5.6;
pub const REACH: f32 = 2.6;

fn arm(b: &mut Builder, p: &Palette, fine: bool) {
    let steel = galvanized();
    let thin = if fine { 6 } else { 3 };
    let at = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    let (low, high) = (5.75, CONTACT + 1.45);
    // One tube rises outward, one runs level, and a steady arm holds the
    // contact wire.
    b.pipe(
        steel,
        &[at(0.12, low), at(REACH + 0.1, high + 0.05)],
        0.028,
        thin,
    );
    b.pipe(steel, &[at(0.12, high), at(REACH + 0.2, high)], 0.022, thin);
    let knee = at(REACH + 0.45, CONTACT + 0.32);
    b.pipe(steel, &[at(1.0, 6.2), knee], 0.018, thin);
    b.pipe(steel, &[knee, at(REACH, CONTACT + 0.02)], 0.012, thin);
    if fine {
        let brown = p.painted(rgb(0x7a4a3a));
        b.tube(
            brown,
            at(0.4, low + 0.15),
            at(0.66, low + 0.29),
            0.05,
            0.05,
            8,
            true,
        );
        b.tube(brown, at(0.4, high), at(0.68, high), 0.05, 0.05, 8, true);
    }
}

/// One of the tubs of [`Item::Tubs`], in meters.
pub(super) struct Tub {
    across: f32,
    pub along: f32,
    radius: f32,
    height: f32,
    /// Height of the shrub.
    shrub: f32,
}

pub(super) const TUBS: [Tub; 3] = [
    Tub {
        across: 0.05,
        along: -1.3,
        radius: 0.42,
        height: 0.84,
        shrub: 0.62,
    },
    Tub {
        across: -0.1,
        along: -0.35,
        radius: 0.28,
        height: 0.98,
        shrub: 0.4,
    },
    Tub {
        across: 0.08,
        along: 1.1,
        radius: 0.36,
        height: 0.9,
        shrub: 0.5,
    },
];

fn tub(b: &mut Builder, p: &Palette, t: &Tub, seed: u64, fine: bool) {
    let foot = Vec3::new(t.across, t.along, 0.0);
    let (r, h) = (t.radius, t.height);
    let sides = if fine { 12 } else { 6 };
    let shell = [
        (0.74 * r, 0.0),
        (r, 0.6 * h),
        (0.9 * r, h),
        (0.8 * r, h),
        (0.8 * r, h - 0.08),
    ];
    let shell = if fine { &shell[..] } else { &shell[..3] };
    b.lathe(p.painted(rgb(0x3b3d41)), foot, shell, sides);
    let core = [
        (0.8 * r, h - 0.05),
        (r, h + 0.35 * t.shrub),
        (0.6 * r, h + 0.75 * t.shrub),
        (0.0, h + 0.85 * t.shrub),
    ];
    b.lathe(p.painted(rgb(0x3c5426)), foot, &core, sides);
    let mut rng = Rng::new(31 + seed);
    for _ in 0..if fine { 70 } else { 12 } {
        let up = rng.range(-0.1, 1.0);
        let wide = r * rng.range(0.9, 1.35) * (1.0 - 0.75 * up.max(0.0).powi(2));
        let out = Vec2::from_angle(rng.range(0.0, TAU)).extend(0.0);
        let at = foot + out * wide + Vec3::Z * (h + up * t.shrub);
        let normal = (out + Vec3::Z * rng.range(0.2, 1.4)).normalize();
        let color = rng.pick(&[rgb(0x55732f), rgb(0x6d8a3a), rgb(0x8fa04a), rgb(0x4a6630)]);
        let size = if fine { 0.085 } else { 0.19 };
        b.disc(p.painted(color), at, normal, size, 4);
    }
}

/// Mound of leaves and flowers in a pot.
fn blossoms(b: &mut Builder, p: &Palette, radius: f32, fine: bool) {
    let mut r = Rng::new(16);
    for i in 0..if fine { 130 } else { 24 } {
        let a = r.range(0.0, TAU);
        let q = r.unit().sqrt();
        let up = 0.74 + 0.34 * (1.0 - q * q) + r.range(-0.04, 0.05);
        let at = Vec3::new(a.cos() * q * radius, a.sin() * q * radius, up);
        let n = Vec3::new(at.x, at.y, 0.35).normalize();
        let bloom = i % 5 > 1;
        let size = if bloom { 0.045 } else { 0.08 } * if fine { 1.0 } else { 2.2 };
        let c = if bloom {
            r.pick(&[rgb(0xd0429a), rgb(0xe070b4), rgb(0xf4e6ee)])
        } else {
            rgb(0x4c6a30)
        };
        b.disc(p.painted(c), at, n, size, 5);
    }
}

/// Steel box which a truck lifts from the front, with two plastic lids.
fn dumpster(b: &mut Builder, p: &Palette, fine: bool) {
    const HALF: f32 = 0.92;
    let steel = p.painted(WHITE);
    let dark = p.painted(rgb(0x3a3b3c));
    // Depth and height, from the foot of the back around to the top.
    let side = [(-0.62, 0.14), (0.46, 0.14), (0.66, 1.08), (-0.62, 1.4)];
    let at = |i: usize, y: f32| Vec3::new(side[i].0, y, side[i].1);
    b.quad(steel, [0, 1, 2, 3].map(|i| at(i, -HALF)));
    b.quad(steel, [1, 0, 3, 2].map(|i| at(i, HALF)));
    b.quad(
        steel,
        [at(1, -HALF), at(1, HALF), at(2, HALF), at(2, -HALF)],
    );
    b.quad(
        steel,
        [at(0, HALF), at(0, -HALF), at(3, -HALF), at(3, HALF)],
    );
    for y in [[-HALF - 0.02, -0.01], [0.01, HALF + 0.02]] {
        let (back, front) = (at(3, 0.0), at(2, 0.0) + Vec3::new(0.06, 0.0, 0.0));
        let lid = |z: f32| {
            let up = Vec3::Z * z;
            [
                back.with_y(y[0]) + up,
                front.with_y(y[0]) + up,
                front.with_y(y[1]) + up,
                back.with_y(y[1]) + up,
            ]
        };
        let (low, high) = (lid(-0.02), lid(0.035));
        b.quad(dark, high);
        b.quad(dark, [low[1], low[2], high[2], high[1]]);
        b.quad(dark, [low[0], low[1], high[1], high[0]]);
        b.quad(dark, [low[2], low[3], high[3], high[2]]);
    }
    if !fine {
        return;
    }
    for y in [-0.7, 0.7] {
        b.cuboid(
            dark,
            Vec3::new(-0.5, y - 0.06, 0.0),
            Vec3::new(0.4, y + 0.06, 0.15),
        );
        // The forks of the truck go in here.
        let f = Frame::facing(Vec3::Y * y.signum() * HALF, y.signum() * FRAC_PI_2);
        b.bar(steel, &f, -0.55, 0.5, 0.62, 0.82, 0.0, 0.13, skip::BACK);
        let ends = [f.at(-0.551, 0.72, 0.065), f.at(0.501, 0.72, 0.065)];
        for (end, turn) in ends.into_iter().zip([-f.r, f.r]) {
            let hole = Frame::facing(end, turn.y.atan2(turn.x));
            b.panel(p.void, &hole, [-0.045, -0.075, 0.045, 0.075], 0.0);
        }
    }
    // Ribs across the front.
    let up = (at(2, 0.0) - at(1, 0.0)).normalize();
    let f = Frame {
        o: at(1, 0.0),
        r: Vec3::Y,
        up,
        n: Vec3::Y.cross(up),
    };
    for v in [0.05, 0.86] {
        b.bar(steel, &f, -HALF, HALF, v, v + 0.07, 0.0, 0.05, skip::BACK);
    }
}

fn bin(b: &mut Builder, p: &Palette, blue: bool, fine: bool) {
    let s = p.painted(if blue { rgb(0x1f56b5) } else { rgb(0x17402f) });
    let n = if fine { 20 } else { 8 };
    if fine {
        for i in 0..26 {
            let a = i as f32 / 26.0 * TAU;
            let f = Frame::facing(Vec3::new(a.cos(), a.sin(), 0.0) * 0.285, a);
            b.bar(s, &f, -0.021, 0.021, 0.07, 0.84, 0.0, 0.008, skip::CAPS);
        }
    }
    let liner = if fine { p.painted(rgb(0x191a1a)) } else { s };
    b.lathe(liner, Vec3::Z * 0.06, &[(0.27, 0.0), (0.275, 0.78)], n);
    b.lathe(
        s,
        Vec3::Z * 0.03,
        &[(0.25, 0.0), (0.3, 0.03), (0.3, 0.08)],
        n,
    );
    let rim = Vec3::Z * 0.83;
    if blue {
        // The rim flares, and the mouth is open.
        let flare = [
            (0.29, 0.0),
            (0.33, 0.08),
            (0.33, 0.1),
            (0.2, 0.1),
            (0.17, 0.02),
        ];
        b.lathe(s, rim, &flare, n);
        b.disc(p.void, rim + Vec3::Z * 0.02, Vec3::Z, 0.17, n);
        return;
    }
    let dome = [
        (0.3, 0.0),
        (0.31, 0.04),
        (0.29, 0.16),
        (0.2, 0.27),
        (0.0, 0.31),
    ];
    b.lathe(s, rim, &dome, n);
    for heading in [0.0, PI] {
        let f = Frame::facing(rim + Vec3::Z * 0.05, heading);
        b.panel(p.void, &f, [-0.13, 0.0, 0.13, 0.13], 0.305);
    }
}

fn bike(b: &mut Builder, p: &Palette, fine: bool) {
    const R: f32 = 0.34;
    let frame = p.painted(WHITE);
    let black = p.painted(rgb(0x161616));
    let sides = if fine { 5 } else { 3 };
    let [rear, front] = [-0.52, 0.52].map(|x| Vec3::new(x, 0.0, R));
    let around = if fine { 20 } else { 8 };
    for hub in [rear, front] {
        let tire: Vec<Vec3> = (0..=around)
            .map(|i| {
                let (sin, cos) = (i as f32 / around as f32 * TAU).sin_cos();
                hub + Vec3::new(cos, 0.0, sin) * (R - 0.02)
            })
            .collect();
        b.pipe(black, &tire, 0.02, sides);
        if fine {
            for i in 0..8 {
                let (sin, cos) = (i as f32 / 8.0 * PI).sin_cos();
                let out = Vec3::new(cos, 0.0, sin) * (R - 0.03);
                b.tube(galvanized(), hub - out, hub + out, 0.003, 0.003, 3, false);
            }
        }
    }
    let at = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    let (crank, seat) = (at(-0.09, 0.29), at(-0.24, 0.8));
    let (head, fork) = (at(0.34, 0.82), at(0.38, 0.66));
    for (a, z) in [
        (crank, seat),
        (crank, fork),
        (at(-0.22, 0.74), head),
        (rear, crank),
        (rear, at(-0.22, 0.72)),
        (head, fork),
        (fork, front),
    ] {
        b.tube(frame, a, z, 0.017, 0.017, sides, false);
    }
    let bar = at(0.36, 0.97);
    b.tube(black, head, bar, 0.013, 0.013, sides, false);
    let grips = Vec3::new(-0.04, 0.29, 0.0);
    b.pipe(
        black,
        &[bar + grips, bar, bar + grips * Vec3::new(1.0, -1.0, 1.0)],
        0.013,
        sides,
    );
    b.tube(black, seat, at(-0.26, 0.9), 0.013, 0.013, sides, false);
    b.cuboid(
        black,
        Vec3::new(-0.38, -0.07, 0.9),
        Vec3::new(-0.13, 0.07, 0.94),
    );
    b.cuboid(
        black,
        Vec3::new(-0.14, -0.13, 0.28),
        Vec3::new(-0.04, 0.13, 0.3),
    );
}

fn parking_sign(b: &mut Builder, p: &Palette, kind: u8, fine: bool) {
    const RED: Color = rgb(0xb3202c);
    const GREEN: Color = rgb(0x17613a);
    const HALF: Vec2 = Vec2::new(0.152, 0.229);
    let steel = if kind.is_multiple_of(2) {
        galvanized()
    } else {
        p.painted(rgb(0x2c4a38))
    };
    b.cuboid(
        steel,
        Vec3::new(-0.018, -0.025, 0.0),
        Vec3::new(0.018, 0.025, 2.62),
    );
    let never: &[&str] = &["NO", "PARKING", "ANY", "TIME"];
    let hours: &[&str] = &["2 HOUR", "PARKING", "8 AM", "TO 6 PM"];
    let sweep: &[&str] = &["NO", "PARKING", "2 AM", "TO 6 AM"];
    let load: &[&str] = &["LOADING", "ZONE", "30 MIN", "LIMIT"];
    let plates: &[(&[&str], Color)] = match kind % 4 {
        0 => &[(never, RED)],
        1 => &[(hours, GREEN), (sweep, RED)],
        2 => &[(hours, GREEN)],
        _ => &[(load, RED)],
    };
    for (i, (rows, ink)) in plates.iter().enumerate() {
        let f = Frame::facing(Vec3::new(0.022, 0.0, 2.36 - i as f32 * 0.48), 0.0);
        let shape = rounded([-HALF.x, -HALF.y, HALF.x, HALF.y], [0.025; 4]);
        plate(b, p, &f, &shape, WHITE);
        if !fine {
            continue;
        }
        let text = Text::new(Font::Highway, 0.07, *ink).align(Align::Center);
        for (k, row) in rows.iter().enumerate() {
            let line = f.moved(0.0, 0.115 - 0.098 * k as f32, 0.004);
            p.label_within(b, &line, row, &text, 0.26);
        }
    }
}

fn cabinet(b: &mut Builder, p: &Palette, green: bool, fine: bool) {
    let (half, high) = if green {
        (Vec2::new(0.28, 0.42), 0.95)
    } else {
        (Vec2::new(0.22, 0.32), 1.35)
    };
    let s = if green {
        p.painted(rgb(0x2f4d3c))
    } else {
        p.steel.into()
    };
    let (x, y) = (half.x, half.y);
    b.cuboid(
        Surface::ConcreteWall,
        Vec3::new(-x - 0.06, -y - 0.06, -0.05),
        Vec3::new(x + 0.06, y + 0.06, 0.06),
    );
    b.cuboid(s, Vec3::new(-x, -y, 0.06), Vec3::new(x, y, high));
    b.cuboid(
        s,
        Vec3::new(-x - 0.02, -y - 0.02, high),
        Vec3::new(x + 0.03, y + 0.02, high + 0.03),
    );
    if !fine {
        return;
    }
    let f = Frame::facing(Vec3::new(x, 0.0, 0.06), 0.0);
    b.bar(
        s,
        &f,
        -y + 0.03,
        y - 0.03,
        0.05,
        high - 0.12,
        0.0,
        0.01,
        skip::BACK,
    );
    b.bar(
        p.painted(BLACK),
        &f,
        y - 0.1,
        y - 0.07,
        0.45,
        0.58,
        0.01,
        0.035,
        skip::BACK,
    );
    for k in 0..6 {
        let v = 0.12 + 0.035 * k as f32;
        b.panel(p.void, &f, [-y + 0.1, v, y - 0.16, v + 0.012], 0.011);
    }
    // Somebody's tag, in one stroke.
    let back = Frame::facing(Vec3::new(-x, 0.0, high * 0.62), PI);
    let stroke = [
        [-0.2, 0.02],
        [-0.15, 0.15],
        [-0.1, -0.03],
        [-0.04, 0.12],
        [0.0, -0.02],
        [0.07, 0.13],
        [0.1, -0.05],
        [0.21, 0.06],
    ]
    .map(Vec2::from);
    for w in stroke.windows(2) {
        let n = (w[1] - w[0]).normalize().perp() * 0.008;
        let shape = [w[0] - n, w[1] - n, w[1] + n, w[0] + n];
        face(
            b,
            p.painted(rgb(0x202226)),
            &back.moved(0.0, 0.0, 0.003),
            &shape,
        );
    }
}

#[cfg(test)]
mod tests {
    use rtd_render::Uploader;

    use super::*;

    /// Height of the highest surface at a place, and no higher than `below`.
    fn surface(m: &rtd_render::MeshData, at: Vec2, below: f32) -> Option<f32> {
        let hit = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|i| m.positions[i as usize]);
            let area = (b - a).truncate().perp_dot((c - a).truncate());
            let u = (at - a.truncate()).perp_dot((c - a).truncate()) / area;
            let v = (b - a).truncate().perp_dot(at - a.truncate()) / area;
            let inside = area.abs() > 1e-6 && u >= 0.0 && v >= 0.0 && u + v <= 1.0;
            inside.then_some(a.z + u * (b.z - a.z) + v * (c.z - a.z))
        };
        let all = m.indices.as_chunks::<3>().0.iter().filter_map(hit);
        all.filter(|z| *z < below).reduce(f32::max)
    }

    #[test]
    fn every_seat_has_a_cushion() {
        let palette = Palette::new(&Uploader::default());
        for item in [
            Item::Bench,
            Item::Settee { back: true },
            Item::Settee { back: false },
            Item::Slats { back: true },
            Item::Slats { back: false },
            Item::SlatChair,
            Item::ShelterVault(None),
            Item::ShelterBlue,
            Item::ShelterHip,
            Item::Pyramid,
            Item::ShelterGlass(0),
            Item::ShelterOrange,
            Item::ShelterLong(0),
            Item::ShelterMaroon { bays: 2 },
            Item::ShelterMaroon { bays: 5 },
            Item::ShelterRed,
        ] {
            let mut b = Builder::new();
            model(&mut b, &palette, item, false);
            let mesh = b.finish();
            let seats = item
                .rests()
                .into_iter()
                .filter(|r| r.kind == RestKind::Seat);
            for (k, r) in seats.enumerate() {
                // Across the hips, too.
                for side in [-0.2, 0.0, 0.2] {
                    let at = r.pos.truncate().as_vec2() + Vec2::Y * side;
                    // Slats lie a few centimeters apart.
                    let slats = [-0.04, 0.0, 0.04]
                        .iter()
                        .filter_map(|&x| surface(&mesh, at + Vec2::X * x, 0.7));
                    let top = slats.reduce(f32::max).unwrap_or(0.0);
                    assert!(
                        (0.38..0.52).contains(&top),
                        "{item:?} seat {k} at {at}: {top}"
                    );
                }
            }
        }
    }
}
