use std::f32::consts::PI;

use glam::{Quat, Vec3};
use rtd_core::vehicle::{MobilityAid, VehicleClass, VehicleSpec};
use serde::{Deserialize, Serialize};

/// Where riders can go inside one vehicle, or one car of a train.
///
/// Positions are body coordinates (x forward from the front bumper, y left, z
/// up from the ground) at floor level, with an articulated vehicle straight.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Interior {
    /// `VehicleSpec::articulation`.
    #[serde(default)]
    pub joint: Option<f32>,
    /// Aisle centerline, front to rear, with a point at each change of floor
    /// height.
    pub aisle: Vec<Vec3>,
    /// One per `VehicleSpec::doors`.
    pub doors: Vec<Doorway>,
    pub seats: Vec<Seat>,
    pub standing: Vec<StandingSpot>,
    pub securements: Vec<SecurementArea>,
    /// Floor space for luggage, folded strollers, and carts.
    pub stowage: Vec<Vec3>,
    /// Where a rider stands to pay, or to talk to the operator.
    pub farebox: Option<Vec3>,
    pub bikes: BikeStorage,
    /// Luggage bays that open on the curb side.
    pub bays: Vec<LuggageBay>,
    /// Ends of the bars, handles, and loops of straps which a hand closes
    /// around.
    #[serde(default)]
    pub rails: Vec<[Vec3; 2]>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct LuggageBay {
    /// Index into `VehicleSpec::luggage_doors`.
    pub door: usize,
    /// Middle of the opening's lower edge, in the plane of the vehicle's side,
    /// at the height of the bay's floor.
    pub sill: Vec3,
}

/// The front rack's trays, in meters ahead of the vehicle, for bikes which
/// stand across.  Riders fill the near one first.
pub const RACK_TRAYS: [f32; 2] = [0.42, 0.77];

impl LuggageBay {
    /// Meters that a door sweeps out from the side as it opens.
    pub const SWEEP: f32 = 0.56;
    /// Meters from the bay's floor to the lower edge of the raised door.
    pub const HEADROOM: f32 = 0.86;

    /// Where the handle is while the door is partly open: meters out from the
    /// vehicle's side, and meters above the road.
    pub fn handle(open: f32) -> (f32, f32) {
        let turn = 2.62 * open;
        (0.03 + 0.5 * turn.sin(), 0.97 + 0.5 * (1.0 - turn.cos()))
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Doorway {
    /// Center of the sill.
    pub sill: Vec3,
    /// A ramp or a lift serves wheelchairs here.
    pub ramp: bool,
    /// The sill meets the platform, so wheels board without a ramp.
    pub level: bool,
    /// Height of the floor over the steps, where the operator folds out a plate
    /// to a high block.
    #[serde(default)]
    pub plate: Option<f32>,
    /// Riders board here.  On buses, only the front door.
    pub entrance: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Seat {
    /// Floor point below the center of the cushion.
    pub pos: Vec3,
    /// Radians from body x, counterclockwise: 0 faces forward.
    pub facing: f32,
    pub kind: SeatKind,
    pub window: bool,
    /// The seat which shares the bench, if any.
    pub beside: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeatKind {
    Regular,
    Priority,
    /// Folds up to clear `Interior::securements[n]`.
    Flip(u8),
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct StandingSpot {
    pub pos: Vec3,
    pub hold: Hold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hold {
    Pole,
    Strap,
    SeatBack,
    Nothing,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct SecurementArea {
    pub pos: Vec3,
    /// Barrier for riding without straps, facing the rear.
    pub rear_facing: bool,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub enum BikeStorage {
    #[default]
    None,
    /// Rack on the front bumper.
    FrontRack { slots: u8 },
    /// Floor space inside, at the given points.
    Inside { slots: u8, pos: Vec3 },
    /// Stands inside, which hold the raised front wheels of bikes pointed to the
    /// rear.  `first` is where the rear wheel of the bike farthest from the aisle
    /// touches the floor, and `step` leads from each bike to the next.
    Stands { slots: u8, first: Vec3, step: Vec3 },
}

impl BikeStorage {
    /// Between a bike's wheels, and from the middle back to the rear wheel.
    const WHEELBASE: f32 = 1.05;
    const REAR_WHEEL: f32 = 0.52;
    /// Meters by which a stand raises the front wheel.
    const RAISED: f32 = 0.22;
    /// From the bike to the person who pushes the bike, on its left.
    const PUSHING: f32 = 0.46;

    /// Share of the way to a stand, from `s` = 0 with the bike in hand to 1 with
    /// the bike in the stand.
    pub fn moved(s: f32) -> f32 {
        let t = ((s - 0.2) / 0.3).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    pub fn slots(&self) -> usize {
        match *self {
            Self::None => 0,
            Self::FrontRack { slots } | Self::Inside { slots, .. } | Self::Stands { slots, .. } => {
                slots.into()
            }
        }
    }

    /// Where a bike stands in `slot`: the point on the ground between the
    /// wheels, and the turn from a bike which points forward.
    pub fn stand(&self, slot: usize) -> Option<(Vec3, Quat)> {
        let Self::Stands { first, step, .. } = *self else {
            return None;
        };
        let pitch = (Self::RAISED / Self::WHEELBASE).asin();
        let turn = Quat::from_rotation_z(PI) * Quat::from_rotation_y(-pitch);
        let at = first + step * slot as f32 + turn * Vec3::X * Self::REAR_WHEEL;
        Some((at, turn))
    }

    /// Where a person who faces the rear loads or unloads the bike in `slot`.
    /// `s` is as for [`Self::moved`].  One who makes way for another bike takes
    /// this one back to the joint, where the aisle is wide.
    pub fn beside(&self, slot: usize, makes_way: bool, s: f32) -> Option<Vec3> {
        let Self::Stands { first, step, .. } = *self else {
            return None;
        };
        let wheel = first + step * slot as f32;
        let to = wheel - Vec3::new(Self::WHEELBASE * 0.5, Self::PUSHING, 0.0);
        let from = if makes_way {
            first + Vec3::new(1.63, -1.05, 0.0)
        } else {
            to + Vec3::X * 0.45
        };
        Some(from.lerp(to, Self::moved(s)))
    }
}

impl Interior {
    /// Plausible layout for a vehicle whose model does not supply one.
    pub fn generic(spec: &VehicleSpec) -> Self {
        let rail = matches!(
            spec.class,
            VehicleClass::LightRail | VehicleClass::CommuterRail
        );
        let floor = spec.floor_height;
        let half = spec.width / 2.0;
        let doors: Vec<Doorway> = spec
            .doors
            .iter()
            .enumerate()
            .map(|(i, d)| Doorway {
                sill: Vec3::new(-d.offset, if d.right_side { -half } else { half }, floor),
                ramp: d.mobility_aid.is_some_and(|a| a != MobilityAid::Plate),
                level: spec.class == VehicleClass::CommuterRail,
                plate: (i < 2 && d.mobility_aid == Some(MobilityAid::Plate)).then_some(floor),
                entrance: rail || i == 0,
            })
            .collect();

        let first = -2.6;
        let last = -(spec.length - 1.0);
        let areas = usize::from(spec.wheelchair_positions.min(2));
        let bench_y = half - 0.58;
        let mut seats: Vec<Seat> = Vec::new();
        let mut securements = Vec::new();
        for (n, side) in [1.0_f32, -1.0].into_iter().enumerate().take(areas) {
            securements.push(SecurementArea {
                pos: Vec3::new(first - 1.5, side * (half - 0.5), floor),
                rear_facing: false,
            });
            for k in 0..3 {
                seats.push(Seat {
                    pos: Vec3::new(first - 0.95 - 0.5 * k as f32, side * (half - 0.32), floor),
                    facing: -side * std::f32::consts::FRAC_PI_2,
                    kind: SeatKind::Flip(n as u8),
                    window: false,
                    beside: None,
                });
            }
        }

        let clear = |x: f32, side: f32| {
            doors.iter().zip(&spec.doors).all(|(d, s)| {
                d.sill.y.signum() != side || (d.sill.x - x).abs() > s.width / 2.0 + 0.35
            })
        };
        let mut x = first - if areas > 0 { 3.0 } else { 0.5 };
        let mut row = 0;
        while x > last && seats.len() < usize::from(spec.seats) {
            for side in [1.0_f32, -1.0] {
                if !clear(x, side) || seats.len() + 1 >= usize::from(spec.seats) {
                    continue;
                }
                let at = seats.len() as u16;
                for (k, dy) in [0.22, -0.22].into_iter().enumerate() {
                    seats.push(Seat {
                        pos: Vec3::new(x, side * (bench_y + dy), floor),
                        facing: 0.0,
                        kind: if row == 0 {
                            SeatKind::Priority
                        } else {
                            SeatKind::Regular
                        },
                        window: k == 0,
                        beside: Some(if k == 0 { at + 1 } else { at }),
                    });
                }
            }
            row += 1;
            x -= 0.76;
        }

        let count = usize::from(spec.standees).max(8);
        let span = first - last;
        let standing = (0..count)
            .map(|i| StandingSpot {
                pos: Vec3::new(
                    first - span * (i as f32 + 0.5) / count as f32,
                    if i % 2 == 0 { 0.18 } else { -0.18 },
                    floor,
                ),
                hold: match i % 3 {
                    0 => Hold::Pole,
                    1 => Hold::Strap,
                    _ => Hold::SeatBack,
                },
            })
            .collect();

        Self {
            joint: spec.articulation,
            aisle: vec![
                Vec3::new(doors.first().map_or(-1.0, |d| d.sill.x), 0.0, floor),
                Vec3::new(last, 0.0, floor),
            ],
            stowage: vec![
                Vec3::new(first - 0.3, half - 0.4, floor),
                Vec3::new(first - 0.3, -(half - 0.4), floor),
            ],
            farebox: (!rail).then(|| Vec3::new(-0.9, 0.15, floor)),
            bikes: if rail {
                BikeStorage::Inside {
                    slots: 2,
                    pos: Vec3::new(last + 0.6, 0.4, floor),
                }
            } else if spec.bikes_inside {
                let door = spec.doors.last().map_or(-last, |d| d.offset);
                BikeStorage::Stands {
                    slots: 2,
                    first: Vec3::new(0.7 - door, 0.9, floor),
                    step: Vec3::new(0.38, -0.42, 0.0),
                }
            } else {
                BikeStorage::FrontRack { slots: 2 }
            },
            bays: spec
                .luggage_doors
                .iter()
                .enumerate()
                .filter(|(_, d)| d.right_side)
                .map(|(door, d)| LuggageBay {
                    door,
                    sill: Vec3::new(-d.offset, -half, 0.37),
                })
                .collect(),
            doors,
            seats,
            standing,
            securements,
            rails: Vec::new(),
        }
    }
}
