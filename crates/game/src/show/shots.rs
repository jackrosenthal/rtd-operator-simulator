//! The pictures behind the menu, as `assets/menu/shots.toml` describes them.

use std::f64::consts::TAU;

use anyhow::{Context, Result, ensure};
use glam::{DQuat, DVec2, DVec3, Quat};
use jiff::civil::Date;
use rtd_core::geo::project;
use rtd_core::network::PatternIx;
use rtd_render::{Camera, Environment};
use rtd_schedule::{Day, LegKind, VehicleIx, along};
use rtd_traffic::Traffic;
use rtd_world::World;
use serde::Deserialize;

use crate::weather::{self, Choice};

/// Seconds after the nominal time in which a scheduled vehicle may come by.
const PATIENCE: f64 = 5400.0;
/// Meters between a cue's place and a vehicle which counts as there.
const THERE: f64 = 30.0;
/// Meters over which the camera irons out the bends of a route.
const SMOOTH: f64 = 24.0;
/// Seconds in which the camera comes to rest once a shot ran its length.
const REST: f64 = 6.0;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub id: String,
    /// `{route}` stands for the route of the cue's vehicle.
    pub caption: String,
    /// Keeps the shot out of the menu.
    #[serde(default)]
    pub rests: bool,
    /// `H:MM`, or minutes from the sun, e.g., `sunset-40`.
    pub time: String,
    /// The sun comes out by default, over snow when the season has some.
    pub weather: Option<Choice>,
    /// Months in which the shot makes sense; all of them by default.
    #[serde(default)]
    pub months: Vec<i8>,
    /// Month and day, for a scene which belongs to a season.  Today by default.
    pub date: Option<[i8; 2]>,
    #[serde(default = "seconds")]
    pub seconds: f64,
    /// Vertical, in degrees.
    #[serde(default = "field_of_view")]
    pub field_of_view: f64,
    /// Where the subject stands in the picture, from -1 to 1, right and up.
    #[serde(default = "frame")]
    pub frame: [f64; 2],
    /// Meters of streets to load in the direction of the camera.
    #[serde(default = "reach")]
    pub reach: f64,
    pub camera: Path,
    pub cue: Option<Cue>,
}

fn seconds() -> f64 {
    20.0
}

fn field_of_view() -> f64 {
    40.0
}

fn frame() -> [f64; 2] {
    [0.33, 0.0]
}

fn reach() -> f64 {
    2000.0
}

/// Latitude, longitude, and meters above the ground.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spot {
    at: [f64; 2],
    #[serde(default)]
    height: f64,
}

/// Where the camera goes.  Pairs hold the start and the end of the shot.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Path {
    Glide {
        from: Spot,
        to: Spot,
        look: [Spot; 2],
    },
    Orbit {
        center: Spot,
        radius: f64,
        height: f64,
        /// Compass bearings from the center to the camera, in degrees.
        bearings: [f64; 2],
    },
    /// Rides along with the cue's vehicle, over the route.
    Follow {
        /// Meters behind the front of the vehicle; negative ahead.
        behind: [f64; 2],
        /// Meters to the left of the route.
        aside: [f64; 2],
        height: [f64; 2],
    },
}

/// A scheduled vehicle which has to come by.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    pub route: String,
    /// Part of the sign.
    pub headsign: Option<String>,
    pub at: [f64; 2],
    /// Seconds into the shot when the vehicle passes `at`.
    pub seconds: f64,
}

#[derive(Deserialize)]
struct File {
    shot: Vec<Shot>,
}

impl Shot {
    /// The date to show on `today`.
    fn on(&self, today: Date) -> Result<Date> {
        Ok(match self.date {
            Some([month, d]) => Date::new(today.year(), month, d)?,
            None => today,
        })
    }

    /// How little the light has in common with that at `now`, in seconds of the
    /// day `today`.
    pub fn contrast(&self, today: Date, now: f64) -> u32 {
        // Below the horizon, one hour is as dark as another.
        let light = |date, t| sun(date, t).max(-0.2);
        let evening = |t: f64| t > 13.0 * 3600.0;
        let time = |date| Ok::<_, anyhow::Error>((date, moment(&self.time, date)?));
        self.on(today).and_then(time).map_or(u32::MAX, |(date, t)| {
            let away = (light(date, t) - light(today, now)).abs();
            let other = if evening(t) == evening(now) {
                0.0
            } else {
                0.05
            };
            ((away + other) * 1e4) as u32
        })
    }
}

/// Reads the built-in list, or the file at `path`.
pub fn load(path: Option<&std::path::Path>) -> Result<Vec<Shot>> {
    let file: File = match path {
        Some(path) => toml::from_str(&std::fs::read_to_string(path)?)?,
        None => rtd_core::assets::load("menu/shots.toml")?,
    };
    Ok(file.shot.into_iter().filter(|s| !s.rests).collect())
}

/// Height of the sun, as the sine, on a service day's clock.
fn sun(date: Date, time: f64) -> f64 {
    let sky = Environment {
        unix_time: weather::unix_time(date, time),
        ..Environment::default()
    };
    sky.celestial().sun.z.into()
}

/// Seconds of the service day for `H:MM`, `sunrise+10`, or `sunset-40`.
pub fn moment(text: &str, date: Date) -> Result<f64> {
    let bad = || format!("{text} is not a time");
    let from_sun = |rest: &str, rises: bool| -> Result<f64> {
        let minutes: f64 = if rest.is_empty() {
            0.0
        } else {
            rest.parse().with_context(bad)?
        };
        // The rim shows while the middle is 0.83 degrees down.
        let up = |t: f64| sun(date, t) > (-0.833f64).to_radians().sin();
        let hours = if rises { 3..12 } else { 14..22 };
        let from = f64::from(hours.start) * 60.0;
        let to = f64::from(hours.end) * 60.0;
        let edge = (from as i32..to as i32)
            .map(|m| f64::from(m) * 60.0)
            .find(|&t| up(t) == rises)
            .context("the sun stays")?;
        Ok(edge + minutes * 60.0)
    };
    if let Some(rest) = text.strip_prefix("sunrise") {
        from_sun(rest, true)
    } else if let Some(rest) = text.strip_prefix("sunset") {
        from_sun(rest, false)
    } else {
        let (h, m) = text.split_once(':').with_context(bad)?;
        let (h, m): (f64, f64) = (h.parse().with_context(bad)?, m.parse().with_context(bad)?);
        Ok(h * 3600.0 + m * 60.0)
    }
}

/// The trip of a followed vehicle, as a line for the camera.
#[derive(Clone, Debug)]
struct Ride {
    pattern: PatternIx,
    /// Where the vehicle should be at the start and at the end.
    dist: [f64; 2],
}

/// A shot on a date, with a vehicle from the schedule.
#[derive(Clone, Debug)]
pub struct Plan {
    pub shot: Shot,
    pub caption: String,
    pub date: Date,
    /// Seconds of the service day.
    pub start: f64,
    pub weather: weather::Day,
    pub star: Option<VehicleIx>,
    ride: Option<Ride>,
    /// Elevation of the ground below each spot of the path.
    ground: Vec<f64>,
}

impl Plan {
    pub fn new(
        shot: &Shot,
        day: &Day,
        world: &World,
        traffic: Option<&mut Traffic>,
        seed: u64,
    ) -> Result<Self> {
        let date = shot.on(day.date)?;
        let fair = match weather::Day::new(Choice::Climate, date, seed).choice {
            Choice::Snow | Choice::Blizzard | Choice::SnowOnGround => Choice::SnowOnGround,
            Choice::Clear => Choice::Clear,
            _ => Choice::Cloudy,
        };
        let mut start = moment(&shot.time, date)?;
        let mut caption = shot.caption.clone();
        let (mut star, mut ride) = (None, None);
        if let Some(cue) = &shot.cue {
            let traffic = traffic.context("no traffic")?;
            let (v, passes) = find(cue, day, traffic, start + cue.seconds)
                .with_context(|| format!("no {} comes by", cue.route))?;
            start = passes - cue.seconds;
            star = Some(v);
            caption = caption.replace("{route}", &cue.route);
            let at = |t: f64, traffic: &mut Traffic| match traffic.whereabouts(v, t) {
                Some(p) => match p.leg {
                    LegKind::Trip(k) | LegKind::Unload(k) | LegKind::Layover(k) => {
                        let trip = day.vehicle(v).trips[usize::from(k)];
                        Some((day.schedule.net.trips[trip.ix()].pattern, p.dist))
                    }
                    _ => None,
                },
                None => None,
            };
            if let Some((pattern, from)) = at(start, traffic) {
                let end = at(start + shot.seconds, traffic).filter(|e| e.0 == pattern);
                let to = end.map_or(from, |e| e.1);
                let dist = [from, to];
                ride = Some(Ride { pattern, dist });
            }
        }
        ensure!(
            ride.is_some() || !matches!(shot.camera, Path::Follow { .. }),
            "nothing to follow"
        );
        let spots = match &shot.camera {
            Path::Glide { from, to, look } => vec![*from, *to, look[0], look[1]],
            Path::Orbit { center, .. } => vec![*center],
            Path::Follow { .. } => Vec::new(),
        };
        let ground = spots
            .iter()
            .map(|s| world.horizon_height(project(s.at[0], s.at[1])))
            .collect::<Option<_>>()
            .context("outside of the map")?;
        Ok(Self {
            shot: shot.clone(),
            caption,
            date,
            start,
            weather: weather::Day::new(shot.weather.unwrap_or(fair), date, seed),
            star,
            ride,
            ground,
        })
    }

    pub fn follows(&self) -> bool {
        matches!(self.shot.camera, Path::Follow { .. })
    }

    /// Meters along the route from which the camera starts to follow.
    pub fn begins(&self) -> f64 {
        self.ride.as_ref().map_or(0.0, |r| r.dist[0])
    }

    fn spot(&self, i: usize, s: Spot) -> DVec3 {
        project(s.at[0], s.at[1]).extend(self.ground[i] + s.height)
    }

    /// Eye and target after `t` seconds.  `chase` is where the followed vehicle
    /// is, along the route and in the world.
    fn aim(&self, day: &Day, t: f64, chase: Option<(f64, DVec3)>) -> (DVec3, DVec3) {
        let u = progress(t, self.shot.seconds);
        let mix = |p: [f64; 2]| p[0] + (p[1] - p[0]) * u;
        match &self.shot.camera {
            Path::Glide { from, to, look } => (
                self.spot(0, *from).lerp(self.spot(1, *to), u),
                self.spot(2, look[0]).lerp(self.spot(3, look[1]), u),
            ),
            Path::Orbit {
                center,
                radius,
                height,
                bearings,
            } => {
                let target = self.spot(0, *center);
                let b = mix(*bearings).to_radians();
                let out = DVec2::new(b.sin(), b.cos()) * *radius;
                (target + out.extend(height - center.height), target)
            }
            Path::Follow {
                behind,
                aside,
                height,
            } => {
                let Some(ride) = &self.ride else {
                    return (DVec3::ZERO, DVec3::X);
                };
                let net = &day.schedule.net;
                let shape = &net.shapes[net.patterns[ride.pattern.ix()].shape.ix()];
                let smooth = |d: f64| {
                    const N: i32 = 4;
                    let at = |i: i32| along(shape, d + SMOOTH * f64::from(i) / f64::from(N)).0;
                    (-N..=N).map(at).sum::<DVec3>() / f64::from(2 * N + 1)
                };
                let dist = chase.map_or_else(|| mix(ride.dist), |c| c.0);
                let subject = chase.map_or_else(|| along(shape, dist).0, |c| c.1);
                let d = dist - mix(*behind);
                let here = smooth(d);
                let way = (smooth(d + 8.0) - smooth(d - 8.0)).truncate();
                let left = way.normalize_or(DVec2::X).perp() * mix(*aside);
                (here + left.extend(mix(*height)), subject + DVec3::Z * 1.6)
            }
        }
    }

    pub fn camera(&self, day: &Day, t: f64, aspect: f64, chase: Option<(f64, DVec3)>) -> Camera {
        let (eye, target) = self.aim(day, t, chase);
        let to = target - eye;
        let half = (self.shot.field_of_view.to_radians() / 2.0).tan();
        // Narrow windows show as much to the sides as a 16:9 one.
        let half = half * (16.0 / 9.0 / aspect).max(1.0);
        let [x, y] = self.shot.frame;
        let yaw = to.y.atan2(to.x) + (x * half * aspect).atan();
        let pitch = to.z.atan2(to.truncate().length()) - (y * half).atan();
        Camera {
            position: eye,
            rotation: heading(yaw, pitch),
            fov_y: (2.0 * half.atan()) as f32,
            near: 0.3,
            ..Camera::default()
        }
    }

    /// Cameras along the whole path.
    pub fn preview(&self, day: &Day, aspect: f64) -> Vec<Camera> {
        let n = 8;
        (0..=n)
            .map(|i| self.shot.seconds * f64::from(i) / f64::from(n))
            .map(|t| self.camera(day, t, aspect, None))
            .collect()
    }

    /// Where the picture looks halfway.
    pub fn focus(&self, day: &Day) -> DVec3 {
        self.aim(day, self.shot.seconds / 2.0, None).1
    }

    /// Where traffic matters most at the start.
    pub fn opening(&self, day: &Day) -> DVec3 {
        /// Vehicles come in 230 m or more from here, so farther ahead, they
        /// would appear in front of the camera.
        const AHEAD: f64 = 120.0;
        /// Vehicles around a target this far away are too small to notice.
        const SKYLINE: f64 = 700.0;
        if self.follows() {
            return self.aim(day, 0.0, None).1;
        }
        let (eye, target) = self.aim(day, self.shot.seconds / 2.0, None);
        let way = (target - eye).truncate();
        if way.length() > SKYLINE {
            return target;
        }
        let way = way.clamp_length_max(AHEAD);
        (eye.truncate() + way).extend(target.z)
    }
}

/// Looks along a direction, given in radians left of east and above the horizon.
pub fn heading(yaw: f64, pitch: f64) -> Quat {
    (DQuat::from_rotation_z(yaw) * DQuat::from_rotation_y(-pitch)).as_quat()
}

/// Share of the path covered after `t` seconds.  The camera starts at full
/// speed, and slows to a halt once the shot ran its length.
fn progress(t: f64, seconds: f64) -> f64 {
    let over = (t - seconds).max(0.0);
    (t.min(seconds) + REST * (1.0 - (-over / REST).exp())) / seconds
}

/// The first vehicle which comes by the cue's place after `from`, and when.
fn find(cue: &Cue, day: &Day, traffic: &mut Traffic, from: f64) -> Option<(VehicleIx, f64)> {
    const STEP: f64 = 4.0;
    let net = &day.schedule.net;
    let at = project(cue.at[0], cue.at[1]);
    let sign = cue.headsign.as_ref().map(|h| h.to_lowercase());
    let fits = |v: VehicleIx, k: usize| {
        let trip = &net.trips[day.vehicle(v).trips[k].ix()];
        let pattern = &net.patterns[trip.pattern.ix()];
        net.routes[pattern.route.ix()].short_name == cue.route
            && sign
                .as_ref()
                .is_none_or(|s| pattern.headsign.to_lowercase().contains(s))
    };
    let vehicles: Vec<VehicleIx> = day
        .ids()
        .filter(|&v| {
            let vehicle = day.vehicle(v);
            f64::from(vehicle.pull_out().0) < from + PATIENCE
                && f64::from(vehicle.pull_in().0) > from
                && vehicle.equipment.spec.is_some()
                && (0..vehicle.trips.len()).any(|k| fits(v, k))
        })
        .collect();
    let mut gap = |v: VehicleIx, t: f64| {
        let p = traffic.whereabouts(v, t)?;
        let LegKind::Trip(k) = p.leg else { return None };
        fits(v, k.into()).then(|| p.pos.truncate().distance(at))
    };
    for i in 0..(PATIENCE / STEP) as i32 {
        let t = from + STEP * f64::from(i);
        for &v in &vehicles {
            // A fast train covers more than the reach of a step.
            let mut best = (THERE, t);
            let Some(d) = gap(v, t).filter(|d| *d < 40.0 * STEP) else {
                continue;
            };
            let mut last = d;
            for j in 0..60 {
                let t = t + f64::from(j) * 0.5;
                let Some(d) = gap(v, t) else { break };
                if d < best.0 {
                    best = (d, t);
                }
                if d > last + 0.01 && best.0 < THERE {
                    return Some((v, best.1));
                }
                last = d;
            }
            if best.0 < THERE {
                return Some((v, best.1));
            }
        }
    }
    None
}

/// Whether a camera of `cameras` sees a circle on the ground.
pub fn sees(cameras: &[Camera], aspect: f64, center: DVec2, radius: f64) -> bool {
    cameras.iter().any(|c| {
        let to = center - c.position.truncate();
        let far = to.length();
        if far < radius {
            return true;
        }
        let f = c.forward().as_dvec3();
        // Looking down widens what the picture covers.
        let steep = f.truncate().length().max(0.2);
        let half = (f64::from(c.fov_y) / 2.0).tan() * aspect / steep;
        let off = (to.to_angle() - f.y.atan2(f.x) + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
        off.abs() < half.atan() + (radius / far).asin()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_follow_the_sun() {
        let june = Date::constant(2026, 6, 21);
        let december = Date::constant(2026, 12, 21);
        let hour = |text, date| moment(text, date).unwrap() / 3600.0;
        // 5:32 to 20:31, and 7:17 to 16:39.
        assert!((hour("sunrise", june) - 5.53).abs() < 0.05);
        assert!((hour("sunset", december) - 16.65).abs() < 0.05);
        assert!((hour("sunset-30", june) - 20.02).abs() < 0.05);
        assert_eq!(hour("22:30", june), 22.5);
        assert!(moment("noon", june).is_err());
    }

    #[test]
    fn the_subject_stands_where_the_frame_says() {
        let c = Camera {
            rotation: heading(0.7, -0.2),
            ..Camera::default()
        };
        let f = c.forward();
        assert!((f.y.atan2(f.x) - 0.7).abs() < 1e-5 && (f.z.asin() + 0.2).abs() < 1e-5);
    }

    #[test]
    fn a_camera_does_not_see_what_lies_behind() {
        let c = [Camera::default()];
        assert!(sees(&c, 1.78, DVec2::new(500.0, 100.0), 50.0));
        assert!(!sees(&c, 1.78, DVec2::new(-500.0, 0.0), 50.0));
        assert!(!sees(&c, 1.78, DVec2::new(100.0, 500.0), 50.0));
    }
}
