//! The world as the physics feels it.

use glam::{DVec2, DVec3};
use jiff::civil::Date;
use rtd_core::geo::TileId;
use rtd_core::world::{PropKind, Surface};
use rtd_physics::{
    Footing, Ground, GroundSample, Overhead, RoadCondition, Track, TrackSample, road_friction,
};
use rtd_world::surface::Hit;
use rtd_world::{Conditions, RailPath, World};

use super::course::Course;

/// Half of the strip along the driving line which is always pavement, since
/// real buses drive there.  Mapped junctions sometimes leave holes or curbs.
pub const CLEAR: f64 = 1.75;
/// The same where the ground disagrees with the driving line's elevation.
const WIDE: f64 = 5.0;
const MISMATCH: f64 = 0.7;
/// How far pavement rises or falls beside the driving line.  Seams between
/// mapped surfaces make steps of up to twice as much, which have to stay lower
/// than what the tires take for a curb.
const CROSSFALL: f64 = 0.024;

/// The streamed ground, or the driving line's elevation where no ground is
/// loaded.
pub struct Floor<'a> {
    pub world: Option<&'a World>,
    pub grip: &'a Grip,
    pub course: Option<&'a Course>,
    /// Position along the course.
    pub dist: f64,
    pub lift: &'a Lift,
    pub pad: Option<&'a Pad>,
}

/// A raised rectangle of concrete on open ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pad {
    pub center: DVec2,
    pub heading: f64,
    pub half: DVec2,
    pub height: f64,
}

impl Pad {
    fn covers(&self, p: DVec2) -> bool {
        let at = DVec2::from_angle(-self.heading).rotate(p - self.center);
        at.abs().cmple(self.half).all()
    }
}

/// Pavement height above the driving line, near the vehicle.  Holes in the
/// mapped ground take the heights of the pavement around them.
#[derive(Clone, Debug, Default)]
pub struct Lift {
    /// Position of the first value.
    start: f64,
    values: Vec<f32>,
}

impl Lift {
    const STEP: f64 = 2.0;
    const BEHIND: usize = 14;
    const AHEAD: usize = 8;
    /// Steps to search past a hole.
    const FAR: usize = 45;

    /// `z` is the elevation of the vehicle at `dist`, which only selects
    /// among levels.
    pub fn new(world: &World, course: &Course, dist: f64, z: f64, before: &Self) -> Self {
        let sample = |s: f64, near: f64| {
            let hit = world.ground(course.at(s).0.truncate(), near)?;
            let lift = hit.z - course.ride(s);
            (paved(hit.ground) && lift.abs() < MISMATCH).then_some(lift)
        };
        let start = sample(dist, z).unwrap_or(if before.values.is_empty() {
            0.0
        } else {
            before.at(dist)
        });
        let walk = |count: usize, sign: f64| {
            let mut last = start;
            let mut out: Vec<f64> = vec![last];
            let mut hole = 0;
            for i in 1..=count + Self::FAR {
                let s = dist + sign * i as f64 * Self::STEP;
                match sample(s, course.ride(s) + last) {
                    Some(now) => {
                        for k in 1..=hole {
                            let f = k as f64 / (hole + 1) as f64;
                            out.push(last + (now - last) * f);
                        }
                        hole = 0;
                        last = now;
                        out.push(now);
                    }
                    None => hole += 1,
                }
                if out.len() > count {
                    break;
                }
            }
            out.resize(count + 1, last);
            out
        };
        let mut values: Vec<f32> = walk(Self::BEHIND, -1.0)
            .iter()
            .rev()
            .map(|&v| v as f32)
            .collect();
        values.extend(walk(Self::AHEAD, 1.0).iter().skip(1).map(|&v| v as f32));
        Self {
            start: dist - Self::BEHIND as f64 * Self::STEP,
            values,
        }
    }

    pub fn at(&self, s: f64) -> f64 {
        if self.values.len() < 2 {
            return 0.0;
        }
        let x = ((s - self.start) / Self::STEP).clamp(0.0, (self.values.len() - 1) as f64);
        let i = (x as usize).min(self.values.len() - 2);
        let (a, b) = (f64::from(self.values[i]), f64::from(self.values[i + 1]));
        a + (b - a) * (x - i as f64)
    }
}

/// What lies on the road under and just ahead of the vehicle.  Friction is a
/// share of the friction when dry.
#[derive(Clone, Debug, Default)]
pub struct Grip {
    start: f64,
    /// Left and right wheel path.
    values: Vec<[Footing; 2]>,
}

const CLEAN: Footing = Footing {
    friction: 1.0,
    wet: 0.0,
    loose: 0.0,
};
/// Depth of slush in meters where slush covers the road.
const SLUSH: f32 = 0.015;

impl Grip {
    const STEP: f64 = 1.0;
    const BEHIND: usize = 20;
    const AHEAD: usize = 6;
    const DRY: f32 = 0.8;

    pub fn new(world: &World, course: &Course, dist: f64, z: f64, c: &Conditions) -> Self {
        if c.snow <= 0.0 && c.wet <= 0.0 {
            return Self::default();
        }
        let start = dist - Self::BEHIND as f64 * Self::STEP;
        let mut near = z;
        let values = (0..=Self::BEHIND + Self::AHEAD)
            .rev()
            .map(|i| {
                let (p, heading) = course.at(start + i as f64 * Self::STEP);
                let left = DVec2::from_angle(heading).perp();
                [1.0, -1.0].map(|side| {
                    let p = p.truncate() + left * side;
                    let Some(hit) = world.ground(p, near) else {
                        return CLEAN;
                    };
                    near = hit.z;
                    let cover = world.cover(p, &hit, c);
                    Footing {
                        friction: cover.friction(Self::DRY) / Self::DRY,
                        wet: cover.wet,
                        loose: cover.snow + SLUSH * cover.slush,
                    }
                })
            })
            .collect::<Vec<_>>();
        Self {
            start,
            values: values.into_iter().rev().collect(),
        }
    }

    /// State `left` meters left of the course.
    pub fn at(&self, s: f64, left: f64) -> Footing {
        if self.values.is_empty() {
            return CLEAN;
        }
        let i = ((s - self.start) / Self::STEP).round().max(0.0) as usize;
        self.values[i.min(self.values.len() - 1)][usize::from(left < 0.0)]
    }

    /// What the road under the vehicle resembles most.
    pub fn condition(&self) -> RoadCondition {
        if self.values.is_empty() {
            return RoadCondition::Dry;
        }
        let sum: f32 = self.values.iter().flatten().map(|f| f.friction).sum();
        match sum / (2 * self.values.len()) as f32 {
            m if m < 0.22 => RoadCondition::Ice,
            m if m < 0.55 => RoadCondition::Snow,
            m if m < 0.88 => RoadCondition::Wet,
            _ => RoadCondition::Dry,
        }
    }
}

fn dry(surface: Surface) -> f32 {
    road_friction(surface, RoadCondition::Dry)
}

fn paved(ground: rtd_world::surface::Ground) -> bool {
    use rtd_world::surface::Ground as G;
    matches!(ground, G::Road(_) | G::Gutter | G::TrackSlab)
}

impl Floor<'_> {
    /// Sliver triangles have wild normals, so steep ones are measured again
    /// over a hand's width.
    fn normal(&self, p: DVec2, hit: &Hit) -> DVec3 {
        const REACH: f64 = 0.3;
        let normal = hit.normal.as_dvec3();
        let Some(world) = self.world.filter(|_| normal.z < 0.9985) else {
            return normal;
        };
        let slope = |axis: DVec2| {
            let rise = |sign: f64| {
                world
                    .ground(p + axis * REACH * sign, hit.z)
                    .map_or(0.0, |h| (h.z - hit.z) * sign / REACH)
            };
            // A curb at one side does not tilt the pavement.
            let (a, b) = (rise(1.0), rise(-1.0));
            if a.abs() < b.abs() { a } else { b }
        };
        DVec3::new(-slope(DVec2::X), -slope(DVec2::Y), 1.0).normalize()
    }

    /// The driving line beside `p`, with the distance to the line and the grip.
    fn line(&self, p: DVec2) -> Option<(GroundSample, f64, f32)> {
        let course = self.course?;
        let within = self.dist - 30.0..self.dist + 12.0;
        let (s, aside) = course.path.project(p, within);
        let (_, heading) = course.at(s);
        let height = |s: f64| course.ride(s) + self.lift.at(s);
        let grade = (height(s + 1.0) - height(s - 1.0)) / 2.0;
        let direction = DVec2::from_angle(heading);
        let grip = self.grip.at(s, aside).friction;
        Some((
            GroundSample {
                height: height(s),
                normal: (-direction * grade).extend(1.0).normalize(),
                friction: grip * dry(Surface::Asphalt),
                surface: Surface::Asphalt,
            },
            aside.abs(),
            grip,
        ))
    }
}

impl Ground for Floor<'_> {
    fn footing(&self, x: f64, y: f64, sample: &GroundSample) -> Footing {
        let spot = self.course.map_or(CLEAN, |course| {
            let near = self.dist - 30.0..self.dist + 12.0;
            let (s, aside) = course.path.project(DVec2::new(x, y), near);
            self.grip.at(s, aside)
        });
        Footing {
            friction: sample.friction,
            ..spot
        }
    }

    fn sample(&self, x: f64, y: f64, near_z: f64) -> GroundSample {
        let p = DVec2::new(x, y);
        let hit = self.world.and_then(|w| w.ground(p, near_z));
        let mut grip = 1.0;
        if let Some((mut line, aside, g)) = self.line(p) {
            grip = g;
            let off = hit.as_ref().map(|h| h.z - line.height);
            if aside < CLEAR {
                let hit = hit.filter(|h| paved(h.ground));
                let Some((hit, off)) = hit.zip(off.filter(|o| o.abs() < MISMATCH)) else {
                    return line;
                };
                // Only the crown and the crossfall remain.
                line.height += off.clamp(-CROSSFALL, CROSSFALL);
                if let rtd_world::surface::Ground::Road(s) = hit.ground {
                    line.surface = s;
                    line.friction = grip * dry(s);
                }
                return line;
            }
            if aside < WIDE && off.is_none_or(|o| o.abs() > MISMATCH) {
                return line;
            }
        }
        let Some(hit) = hit else {
            return GroundSample {
                height: near_z,
                normal: DVec3::Z,
                friction: dry(Surface::Asphalt),
                surface: Surface::Asphalt,
            };
        };
        let surface = match hit.ground {
            rtd_world::surface::Ground::Road(s) => s,
            rtd_world::surface::Ground::Land(_) => Surface::Dirt,
            rtd_world::surface::Ground::Shoulder | rtd_world::surface::Ground::Ballast => {
                Surface::Gravel
            }
            _ => Surface::Concrete,
        };
        if let Some(pad) = self.pad.filter(|pad| pad.covers(p)) {
            return GroundSample {
                height: hit.z + pad.height,
                normal: self.normal(p, &hit),
                friction: grip * dry(Surface::Concrete),
                surface: Surface::Concrete,
            };
        }
        GroundSample {
            height: hit.z,
            normal: self.normal(p, &hit),
            friction: grip * dry(surface),
            surface,
        }
    }
}

pub struct Rails<'a> {
    pub path: &'a RailPath,
    pub condition: RoadCondition,
    /// Share of the rail under fallen leaves, from 0 to 1.
    pub leaves: f32,
}

/// Rail grip under crushed leaves.
const LEAVES: f64 = 0.07;

/// Share of the rail at `p` under fallen leaves.
pub fn leaves(world: &World, p: DVec2, date: Date) -> f32 {
    // Cottonwoods and elms drop leaves from mid-October to late November.
    let day = f32::from(date.day_of_year());
    let season = (1.0 - (day - 305.0).abs() / 26.0).max(0.0).sqrt();
    if season == 0.0 {
        return 0.0;
    }
    let id = TileId::containing(p);
    let Some(tile) = world.tile(id) else {
        return 0.0;
    };
    let near = tile.tile.props.iter().filter(|q| {
        let at = id.origin() + DVec2::new(q.pos[0].into(), q.pos[1].into());
        let leafy = matches!(q.kind, PropKind::Tree { conifer: false, .. });
        leafy && at.distance(p) < 11.0
    });
    season * (near.count() as f32 / 3.0).min(1.0)
}

impl Track for Rails<'_> {
    fn sample(&self, distance: f64) -> TrackSample {
        let t = self.path.at(distance);
        let bare = match self.condition {
            RoadCondition::Dry => 0.30,
            RoadCondition::Wet => 0.18,
            RoadCondition::Snow | RoadCondition::Ice => 0.12,
        };
        TrackSample {
            position: t.pos,
            tangent: t.tangent,
            curvature: t.curvature,
            cant: t.cant,
            adhesion: bare + (LEAVES.min(bare) - bare) * f64::from(self.leaves),
            overhead: Overhead::Live,
        }
    }
}
