//! The world as the physics feels it.

use glam::{DVec2, DVec3};
use rtd_core::world::Surface;
use rtd_physics::{
    Ground, GroundSample, Overhead, RoadCondition, Track, TrackSample, road_friction,
};
use rtd_world::surface::Hit;
use rtd_world::{RailPath, World};

use super::course::Course;

/// Half of the strip along the driving line which is always pavement, since
/// real buses drive there.  Mapped junctions sometimes leave holes or curbs.
pub const CLEAR: f64 = 1.75;
/// The same where the ground disagrees with the driving line's elevation.
const WIDE: f64 = 5.0;
const MISMATCH: f64 = 0.7;
/// How far pavement rises or falls beside the driving line.
const CROSSFALL: f64 = 0.05;

/// The streamed ground, or the driving line's elevation where no ground is
/// loaded.
pub struct Floor<'a> {
    pub world: Option<&'a World>,
    pub condition: RoadCondition,
    pub course: Option<&'a Course>,
    /// Position along the course.
    pub dist: f64,
    pub lift: &'a Lift,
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

    /// The driving line beside `p`, with the distance to the line.
    fn line(&self, p: DVec2) -> Option<(GroundSample, f64)> {
        let course = self.course?;
        let within = self.dist - 30.0..self.dist + 12.0;
        let (s, aside) = course.path.project(p, within);
        let (_, heading) = course.at(s);
        let height = |s: f64| course.ride(s) + self.lift.at(s);
        let grade = (height(s + 1.0) - height(s - 1.0)) / 2.0;
        let direction = DVec2::from_angle(heading);
        Some((
            GroundSample {
                height: height(s),
                normal: (-direction * grade).extend(1.0).normalize(),
                friction: road_friction(Surface::Asphalt, self.condition),
                surface: Surface::Asphalt,
            },
            aside.abs(),
        ))
    }
}

impl Ground for Floor<'_> {
    fn sample(&self, x: f64, y: f64, near_z: f64) -> GroundSample {
        let p = DVec2::new(x, y);
        let hit = self.world.and_then(|w| w.ground(p, near_z));
        if let Some((mut line, aside)) = self.line(p) {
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
                    line.friction = road_friction(s, self.condition);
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
                friction: road_friction(Surface::Asphalt, self.condition),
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
        GroundSample {
            height: hit.z,
            normal: self.normal(p, &hit),
            friction: road_friction(surface, self.condition),
            surface,
        }
    }
}

pub struct Rails<'a> {
    pub path: &'a RailPath,
    pub condition: RoadCondition,
}

impl Track for Rails<'_> {
    fn sample(&self, distance: f64) -> TrackSample {
        let t = self.path.at(distance);
        TrackSample {
            position: t.pos,
            tangent: t.tangent,
            curvature: t.curvature,
            cant: t.cant,
            adhesion: match self.condition {
                RoadCondition::Dry => 0.30,
                RoadCondition::Wet => 0.18,
                RoadCondition::Snow | RoadCondition::Ice => 0.12,
            },
            overhead: Overhead::Live,
        }
    }
}
