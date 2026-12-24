//! Parts of a landmark which follow opening hours: rides that move, and lights.

use std::f32::consts::{PI, TAU};

use glam::{DVec3, Mat3, Quat, Vec3};
use rtd_render::{Instance, InstanceId, Light, LightId, Lod, MeshHandle, Scene, Transform};
use serde::Deserialize;

const GRAVITY: f32 = 9.81;

/// What a venue offers at a moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Program {
    Summer,
    Holidays,
}

/// A moment, as far as landmarks care.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Now {
    pub program: Option<Program>,
    /// Drives the motion.
    pub seconds: f64,
    pub dark: bool,
}

/// Where one copy of a part stands, relative to the landmark's origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub position: Vec3,
    pub rotation: Quat,
    /// Scales the brightness of lamps.
    pub emissive: f32,
    pub visible: bool,
}

impl Pose {
    const REST: Pose = Pose {
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        emissive: 0.0,
        visible: true,
    };
}

#[derive(Clone, Debug)]
pub enum Motion {
    Still,
    /// Turns about `axis` through `center`, once in `period` seconds.
    Spin {
        center: Vec3,
        axis: Vec3,
        period: f32,
    },
    /// Hangs upright from a wheel that turns like `Spin`.
    Hang {
        center: Vec3,
        axis: Vec3,
        radius: f32,
        period: f32,
    },
    /// Follows a track.
    Ride(Timetable),
    /// Swings by up to `reach` radians about `axis` through `center`.
    Rock {
        center: Vec3,
        axis: Vec3,
        reach: f32,
        period: f32,
    },
    /// Climbs from `low` to `high`, waits, and drops.
    Drop {
        low: f32,
        high: f32,
    },
}

/// Mesh with one instance for each phase.
#[derive(Clone, Debug)]
pub struct Show {
    pub lods: Vec<Lod>,
    pub motion: Motion,
    /// Shares of a turn for wheels, and meters behind the first for cars.
    pub phases: Vec<f32>,
    /// When the part runs or shines; at other times, rides park.
    pub programs: &'static [Program],
    pub stays: Stays,
    /// In world coordinates, lit with the part's lamps.
    pub lights: Vec<Light>,
}

/// When a part is in sight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stays {
    Always,
    /// E.g., a crowd.
    Open,
    /// E.g., garlands, too thin to see when off.
    Lit,
}

impl Show {
    fn open(&self, now: &Now) -> bool {
        now.program.is_some_and(|p| self.programs.contains(&p))
    }

    pub fn pose(&self, phase: f32, now: &Now) -> Pose {
        let open = self.open(now);
        let seconds = if open { now.seconds } else { 0.0 };
        let turn = |period: f32| {
            let t = (seconds / f64::from(period)).fract() as f32 + phase;
            t * TAU
        };
        let lit = open && now.dark;
        let mut pose = Pose {
            emissive: f32::from(lit),
            visible: match self.stays {
                Stays::Always => true,
                Stays::Open => open,
                Stays::Lit => lit,
            },
            ..Pose::REST
        };
        match &self.motion {
            Motion::Still => {}
            Motion::Spin {
                center,
                axis,
                period,
            } => {
                pose.rotation = Quat::from_axis_angle(*axis, turn(*period));
                pose.position = *center;
            }
            Motion::Hang {
                center,
                axis,
                radius,
                period,
            } => {
                let up = Quat::from_axis_angle(*axis, turn(*period)) * Vec3::Z;
                pose.position = *center + up * *radius;
            }
            Motion::Rock {
                center,
                axis,
                reach,
                period,
            } => {
                let angle = turn(*period).sin() * reach;
                pose.rotation = Quat::from_axis_angle(*axis, angle);
                pose.position = *center;
            }
            Motion::Ride(t) => {
                let (p, r) = t.path.at(t.along(seconds) - phase);
                (pose.position, pose.rotation) = (p, r);
            }
            Motion::Drop { low, high } => {
                pose.position.z = drop(*low, *high, (seconds % 75.0) as f32);
            }
        }
        pose
    }
}

/// A show in a scene.
pub struct Stand {
    pub mesh: MeshHandle,
    show: Show,
    origin: DVec3,
    instances: Vec<InstanceId>,
    shining: Vec<LightId>,
}

impl Stand {
    pub fn new(scene: &mut Scene, show: Show, mesh: MeshHandle, origin: DVec3) -> Self {
        let add = |_: &f32| {
            scene.add(Instance {
                // Lamps are too thin to cast one.
                cast_shadows: show.stays == Stays::Always,
                visible: show.stays == Stays::Always,
                emissive: 0.0,
                ..Instance::new(mesh, Transform::at(origin))
            })
        };
        let instances = show.phases.iter().map(add).collect();
        Self {
            mesh,
            show,
            origin,
            instances,
            shining: Vec::new(),
        }
    }

    /// Moves the parts to where they are now.
    pub fn update(&mut self, scene: &mut Scene, now: &Now) {
        for (&id, &phase) in self.instances.iter().zip(&self.show.phases) {
            let pose = self.show.pose(phase, now);
            let at = self.origin + pose.position.as_dvec3();
            let i = scene.instance_mut(id);
            i.transform = Transform::new(at, pose.rotation);
            (i.emissive, i.visible) = (pose.emissive, pose.visible);
        }
        let lit = now.dark && self.show.open(now);
        if lit && self.shining.is_empty() {
            let lights = self.show.lights.iter();
            self.shining = lights.map(|l| scene.add_light(*l)).collect();
        } else if !lit {
            for id in self.shining.drain(..) {
                scene.remove_light(id);
            }
        }
    }

    pub fn remove(self, scene: &mut Scene) {
        for id in self.instances {
            scene.remove(id);
        }
        for id in self.shining {
            scene.remove_light(id);
        }
    }
}

/// Height of the gondola of a drop tower.
fn drop(low: f32, high: f32, t: f32) -> f32 {
    const LOAD: f32 = 35.0;
    const CLIMB: f32 = 25.0;
    const WAIT: f32 = 5.0;
    if t < LOAD {
        low
    } else if t < LOAD + CLIMB {
        low + (high - low) * (t - LOAD) / CLIMB
    } else if t < LOAD + CLIMB + WAIT {
        high
    } else {
        // Magnets brake the last part of the fall.
        let t = t - LOAD - CLIMB - WAIT;
        let brake = low + (high - low) * 0.22;
        let fall = high - GRAVITY / 2.0 * t * t;
        if fall > brake {
            return fall;
        }
        let hit = (2.0 * (high - brake) / GRAVITY).sqrt();
        low + (brake - low) * (-(t - hit) * GRAVITY * hit / (brake - low)).exp()
    }
}

/// Line in space with a direction that is up for riders.
#[derive(Clone, Debug, Default)]
pub struct Path {
    pub points: Vec<Vec3>,
    pub ups: Vec<Vec3>,
    /// Meters from the start to each point.
    pub along: Vec<f32>,
    pub closed: bool,
}

impl Path {
    pub fn new(points: Vec<Vec3>, ups: Vec<Vec3>, closed: bool) -> Self {
        let mut along = vec![0.0];
        for w in points.windows(2) {
            along.push(along[along.len() - 1] + w[0].distance(w[1]));
        }
        Self {
            points,
            ups,
            along,
            closed,
        }
    }

    pub fn length(&self) -> f32 {
        *self.along.last().unwrap_or(&0.0)
    }

    /// Position, travel direction, and up `s` meters from the start.
    pub fn frame(&self, s: f32) -> (Vec3, Vec3, Vec3) {
        let s = if self.closed {
            s.rem_euclid(self.length())
        } else {
            s.clamp(0.0, self.length())
        };
        let last = self.points.len() - 1;
        let i = self.along.partition_point(|&a| a <= s).clamp(1, last) - 1;
        let t = (s - self.along[i]) / (self.along[i + 1] - self.along[i]).max(1e-5);
        let d = |k: usize| {
            let (a, b) = if self.closed {
                // The first and last points coincide.
                ((k + last - 1) % last, (k + 1) % last)
            } else {
                (k.saturating_sub(1), (k + 1).min(last))
            };
            (self.points[b] - self.points[a]).normalize_or(Vec3::X)
        };
        let dir = d(i).lerp(d(i + 1), t).normalize_or(Vec3::X);
        let up = self.ups[i].lerp(self.ups[i + 1], t);
        let up = (up - dir * up.dot(dir)).normalize_or(Vec3::Z);
        (self.points[i].lerp(self.points[i + 1], t), dir, up)
    }

    /// Position and rotation of a car with x forward and z up.
    fn at(&self, s: f32) -> (Vec3, Quat) {
        let (p, x, z) = self.frame(s);
        (p, Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z)))
    }
}

/// How far a train is along a track at each moment.
#[derive(Clone, Debug)]
pub struct Timetable {
    pub path: Path,
    /// Seconds and meters.
    stops: Vec<[f32; 2]>,
}

impl Timetable {
    /// A train which waits `dwell` seconds at `station`, and then follows the
    /// `legs`, each a run between two places on the track.  Gravity moves the
    /// train below `top`, and the lift does up to `crest` meters.
    pub fn new(path: Path, station: f32, dwell: f32, legs: &[Leg]) -> Self {
        let mut stops = vec![[0.0, station], [dwell, station]];
        let mut now = dwell;
        for leg in legs {
            const STEP: f32 = 2.0;
            let n = ((leg.to - leg.from).abs() / STEP).ceil().max(1.0) as usize;
            for i in 0..n {
                let s = leg.from + (leg.to - leg.from) * (i as f32 + 0.5) / n as f32;
                let v = match leg.pull {
                    Some(v) => v,
                    None => {
                        let h = leg.top - path.frame(s).0.z;
                        (2.0 * GRAVITY * h.max(0.0)).sqrt().max(2.0)
                    }
                };
                now += (leg.to - leg.from).abs() / n as f32 / v;
                let end = leg.from + (leg.to - leg.from) * (i + 1) as f32 / n as f32;
                stops.push([now, end]);
            }
        }
        Self { path, stops }
    }

    /// Swings between two ends of a track, higher each time, as on a half
    /// pipe.
    pub fn swing(path: Path, station: f32, reach: f32, period: f32, swings: u32) -> Self {
        let mut stops = vec![[0.0, station], [40.0, station]];
        let n = swings * 24;
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let grown = (t * 2.5).min((1.0 - t) * 5.0).min(1.0);
            let s = station + (t * swings as f32 * TAU).sin() * reach * grown;
            stops.push([40.0 + t * swings as f32 * period, s]);
        }
        Self { path, stops }
    }

    fn along(&self, seconds: f64) -> f32 {
        let cycle = self.stops[self.stops.len() - 1][0];
        let t = (seconds % f64::from(cycle)) as f32;
        let i = self.stops.partition_point(|s| s[0] <= t);
        let i = i.clamp(1, self.stops.len() - 1);
        let ([t0, s0], [t1, s1]) = (self.stops[i - 1], self.stops[i]);
        s0 + (s1 - s0) * ((t - t0) / (t1 - t0).max(1e-5)).clamp(0.0, 1.0)
    }
}

/// Part of a train's round.
#[derive(Clone, Copy, Debug)]
pub struct Leg {
    pub from: f32,
    pub to: f32,
    /// Speed of a lift or a brake run; otherwise, gravity moves the train.
    pub pull: Option<f32>,
    /// Height that the train's energy would reach.
    pub top: f32,
}

/// A full circle in a vertical plane along `dir`, from the bottom.
pub fn circle(bottom: Vec3, dir: Vec3, r: f32, n: u32) -> Path {
    let at = |i: u32| {
        let (s, c) = (i as f32 / n as f32 * TAU).sin_cos();
        let up = Vec3::Z * c - dir * s;
        (bottom + Vec3::Z * r - up * r, up)
    };
    let (points, ups) = (0..=n).map(at).unzip();
    Path::new(points, ups, true)
}

/// Half circle with straight ends, as a half pipe, from one tip to the other.
pub fn half_pipe(bottom: Vec3, dir: Vec3, r: f32, tip: f32) -> Path {
    let mut points = vec![bottom - dir * r + Vec3::Z * tip];
    let mut ups = vec![dir];
    for i in 0..=16 {
        let (s, c) = (i as f32 / 16.0 * PI - PI / 2.0).sin_cos();
        let up = Vec3::Z * c - dir * s;
        points.push(bottom + Vec3::Z * r - up * r);
        ups.push(up);
    }
    points.push(bottom + dir * r + Vec3::Z * tip);
    ups.push(-dir);
    Path::new(points, ups, false)
}
