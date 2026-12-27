//! The yard of a garage, where the player picks a vehicle.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use anyhow::Result;
use glam::{DQuat, DVec2, DVec3};
use jiff::civil::Date;
use rtd_core::geo::{TILE_SIZE, TileId, project};
use rtd_core::network::Mode;
use rtd_core::vehicle::{VehicleClass, VehicleSpec};
use rtd_core::world::RailKind;
use rtd_render::{Camera, Environment, Target, Ui};
use rtd_schedule::{Day, VehicleIx};
use rtd_world::{Focus, TileEvent, World};
use rustc_hash::FxHashSet;
use serde::Deserialize;

use super::orbit::{Angle, Body, Frame, LENS, Orbit};
use super::{ORDERS, SCRAPS, Streets};
use crate::data::{Catalog, Pending};
use crate::sim::is_rail;
use crate::view::View;
use crate::view::camera::{hides, open};
use crate::view::exhibit::{Exhibit, Outfit, Place};
use crate::view::outdoors::Outdoors;
use crate::view::set::Set;
use crate::view::tiles::ZOOM;
use crate::weather::{self, Choice, unix_time};

/// Meters around the vehicle which load before the scene opens, and all.
const NEAR: f64 = 260.0;
const FAR: f64 = 1000.0;
/// Meters around the vehicle in which no car parks.
const CLEARED: f64 = 26.0;
/// Frames behind the cover in which light and exposure settle.
const HIDDEN: u32 = 10;
/// Seconds to show the scene, and to cover a change to or from the seat.
const FADE: f32 = 0.5;
const BLINK: f32 = 0.16;
/// Seconds after which the scene opens without whatever is still missing.
const LIMIT: f32 = 40.0;
/// Seconds without a change after which memory is worth a look.
const QUIET: f32 = 2.0;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stand {
    garage: String,
    /// Latitude and longitude.
    at: [f64; 2],
    /// Compass direction of the front, in degrees.
    bearing: f64,
}

#[derive(Deserialize)]
struct File {
    stand: Vec<Stand>,
}

/// Which yard the player sees, and on which date.
#[derive(Clone, Debug, PartialEq)]
pub struct Visit {
    date: Date,
    /// Id of the garage, when known.
    garage: Option<String>,
    mode: Mode,
}

impl Visit {
    pub fn new(day: &Day, vehicle: VehicleIx) -> Self {
        let v = day.vehicle(vehicle);
        let garages = &day.schedule.curated.garages;
        Self {
            date: day.date,
            garage: v.garage.map(|g| garages[g.0 as usize].id.clone()),
            mode: v.mode,
        }
    }
}

fn stands(list: Option<&Path>) -> Result<Vec<Stand>> {
    let file: File = match list {
        Some(path) => toml::from_str(&std::fs::read_to_string(path)?)?,
        None => rtd_core::assets::load("menu/stands.toml")?,
    };
    Ok(file.stand)
}

impl Stand {
    /// The garage's stand, or that of a large garage of the same mode.
    fn find(list: Option<&Path>, visit: &Visit) -> Self {
        let all = stands(list).unwrap_or_else(|e| {
            tracing::error!("the places for vehicles: {e:#}");
            stands(None).expect("the bundled file is valid")
        });
        let usual = match visit.mode {
            Mode::LightRail => "Elati",
            Mode::CommuterRail => "Commuter Rail Maintenance Facility",
            Mode::Bus => "platte",
        };
        let find = |id: &str| all.iter().find(|s| s.garage == id).cloned();
        let theirs = visit.garage.as_deref().and_then(find);
        theirs
            .or_else(|| find(usual))
            .unwrap_or_else(|| all[0].clone())
    }

    /// Radians counterclockwise from east.
    fn yaw(&self) -> f64 {
        (90.0 - self.bearing).to_radians()
    }
}

/// What the player looks at.
pub struct Subject {
    pub outfit: Outfit,
    /// What the player may look at next.
    pub next: Vec<Outfit>,
    /// Route and headsign.
    pub sign: Option<(String, String)>,
}

/// Where a train or a bus stands.
struct Parked {
    /// Id of the vehicle type.
    kind: String,
    /// The leading end of each car.
    cars: Vec<(DVec3, DQuat)>,
}

pub struct Garage {
    catalog: Arc<Catalog>,
    pub visit: Visit,
    day: Arc<Day>,
    weather: weather::Day,
    /// Seconds of the service day.
    time: f64,
    stand: Stand,
    boot: Option<Pending<Option<World>>>,
    world: Option<World>,
    set: Option<Set>,
    /// By distance, and those already handed to the set.
    tiles: Vec<TileId>,
    given: FxHashSet<TileId>,
    /// Whether the streets close by are complete.
    paved: bool,
    cars: Option<Parked>,
    pub exhibit: Exhibit,
    pub orbit: Orbit,
    /// Whether the camera is in the operator's seat.
    seated: bool,
    camera: Option<Camera>,
    /// Drawn behind the cover.
    hidden: u32,
    /// 0 shows the scene, and 1 hides the scene.
    pub cover: f32,
    opened: bool,
    began: Instant,
    /// Seconds since anything changed.
    quiet: f32,
}

impl Garage {
    /// `list` replaces the built-in list of stands.
    pub fn new(
        catalog: Arc<Catalog>,
        streets: Streets,
        day: Arc<Day>,
        visit: Visit,
        list: Option<&Path>,
    ) -> Self {
        let stand = Stand::find(list, &visit);
        let date = day.date;
        Self {
            catalog,
            visit,
            weather: weather::Day::new(Choice::Clear, date, 0),
            time: best_light(date, stand.yaw()),
            day,
            stand,
            boot: Some(Pending::spawn(move || streets.take())),
            world: None,
            set: None,
            tiles: Vec::new(),
            given: FxHashSet::default(),
            paved: false,
            cars: None,
            exhibit: Exhibit::default(),
            orbit: Orbit::default(),
            seated: false,
            camera: None,
            hidden: 0,
            cover: 1.0,
            opened: false,
            began: Instant::now(),
            quiet: 0.0,
        }
    }

    /// Whether the picture has a vehicle to show.
    pub fn ready(&self) -> bool {
        self.opened
    }

    /// Whether the game has no streets, and hence no scene.
    pub fn bare(&self) -> bool {
        self.boot.is_none() && self.world.is_none()
    }

    /// Whether the scene, and the vehicle in the finest version, are complete.
    pub fn done(&self, view: &View) -> bool {
        self.bare()
            || self.opened
                && self.exhibit.done()
                && self.given.len() >= self.tiles.len()
                && self.set.as_ref().is_some_and(|s| s.tiles.settled())
                && view.renderer.uploader().pending() <= SCRAPS
                && view.renderer.ready()
    }

    /// Whether every frame differs from the last.
    pub fn moving(&self) -> bool {
        self.quiet < QUIET
    }

    /// Takes everything down.  Streets stay loaded.
    pub fn close(mut self, view: &mut View) -> Streets {
        if let Some(mut set) = self.set.take() {
            view.with_set(&mut set, |v| self.exhibit.strike(v));
            view.strike_set(set);
        }
        let (boot, world) = (self.boot.take(), self.world.take());
        Streets::new(move || match boot {
            Some(b) => b.wait()?,
            None => world,
        })
    }

    /// Loads the streets before the player sees the yard.
    pub fn wait(&mut self, view: &mut View) {
        if let Some(b) = &self.boot
            && let Some(world) = b.poll()
        {
            self.boot = None;
            self.world = world.flatten();
        }
        self.load(view);
        if !self.opened {
            view.feed();
        }
    }

    /// Loads, and moves the vehicle and the camera.
    pub fn update(&mut self, view: &mut View, subject: &Subject, dt: f32, frame: &Frame) {
        self.wait(view);
        self.show(view, subject, dt, frame);
    }

    fn place(&self) -> DVec2 {
        project(self.stand.at[0], self.stand.at[1])
    }

    /// Streams the streets.
    fn load(&mut self, view: &mut View) {
        let middle = self.place();
        let Some(world) = &mut self.world else { return };
        let set = self.set.get_or_insert_with(|| {
            let mut set = view.new_set();
            // The camera stays close enough to keep the detail of the streets.
            set.tiles.path = vec![middle];
            set.tiles.lens = LENS * ZOOM;
            set.tiles.hurry();
            set.clear_lot(middle, CLEARED);
            self.tiles = around(middle);
            set
        });
        self.tiles.retain(|&t| world.covers(t));
        let near = self
            .tiles
            .partition_point(|&t| away(t, middle) < NEAR)
            .max(1);
        let wanted = if self.paved { self.tiles.len() } else { near };
        let wanted = &self.tiles[..wanted.min(self.tiles.len())];
        if self.given.len() < wanted.len() {
            let mut orders = 0;
            let focuses: Vec<Focus> = wanted
                .iter()
                .filter(|&&t| {
                    let new = world.tile(t).is_none();
                    orders += usize::from(new);
                    !new || orders <= ORDERS
                })
                .map(|t| Focus {
                    pos: t.origin() + TILE_SIZE / 2.0,
                    radius: 1.0,
                })
                .collect();
            world.update(&focuses);
        }
        let out = Outdoors {
            schedule: &self.catalog.schedule,
            day: &self.day,
            date: self.day.date,
            weather: &self.weather,
            time: self.time,
            pace: 1.0,
            pulse: self.time,
            world: Some(world),
            traffic: None,
            patrons: &[],
            tick: 0.0,
            own: None,
            home: None,
        };
        if !set.tiles.suits(&out) {
            if !view.stocked(&out) {
                return;
            }
            set.tiles.borrow(&view.tiles);
        }
        let fresh: Vec<TileEvent> = wanted
            .iter()
            .filter(|t| !self.given.contains(t))
            .filter_map(|&t| world.tile(t))
            .map(|t| TileEvent::Loaded(t.clone()))
            .collect();
        for e in &fresh {
            if let TileEvent::Loaded(t) = e {
                self.given.insert(t.id());
            }
        }
        view.build_set(set, &out, middle, 0.0, fresh);
        if !self.paved && self.given.len() >= wanted.len() && set.tiles.settled() {
            self.paved = true;
            set.tiles.helpers = None;
        }
    }

    fn show(&mut self, view: &mut View, subject: &Subject, dt: f32, frame: &Frame) {
        let outfit = &subject.outfit;
        let (id, count) = (&outfit.spec.id, outfit.numbers.len());
        let fits = |c: &Parked| c.kind == *id && c.cars.len() == count;
        let (at, yaw) = (self.place(), self.stand.yaw());
        let (Some(world), Some(set)) = (&self.world, &mut self.set) else {
            return;
        };
        if !self.cars.as_ref().is_some_and(fits) {
            let cars = if is_rail(outfit.spec.class) {
                on_track(world, &outfit.spec, at, yaw, count)
            } else {
                on_ground(world, &outfit.spec, at, yaw).map(|c| vec![c])
            };
            let Some(cars) = cars else { return };
            let kind = id.clone();
            self.cars = Some(Parked { kind, cars });
        }
        let cars = &self.cars.as_ref().expect("set above").cars;
        let ambient = crate::devices::ambient(self.day.date, self.time, &self.weather);
        let sign = subject.sign.as_ref();
        let place = Place {
            cars,
            sign: sign.map(|(r, h)| (r.as_str(), h.as_str())),
            ambient,
        };
        let exhibit = &mut self.exhibit;
        exhibit.patient = self.orbit.angle == Angle::Seat;
        view.with_set(set, |v| {
            exhibit.update(v, outfit, &subject.next, &place, dt.max(1e-4));
        });
        let Some(spec) = exhibit.spec() else { return };
        // The place of the next type counts once that type stands there.
        if spec.id != *id {
            return;
        }
        let (p, q) = cars[0];
        let body = Body {
            length: f64::from(spec.length),
            cars: count,
            width: f64::from(spec.width),
            height: f64::from(spec.height),
            door: f64::from(spec.doors.first().map_or(1.0, |d| d.offset)),
        };
        let clear = |from: DVec3, to: DVec3| {
            let (from, to) = (p + q * from, p + q * to);
            let mut share = 1.0f64;
            world.obstacles_near(
                from.midpoint(to).truncate(),
                from.distance(to) / 2.0 + 1.0,
                |o| {
                    if hides(o) {
                        share = share.min(open(o, from, to));
                    }
                },
            );
            share
        };
        self.orbit.step(&body, frame, clear, f64::from(dt));
        let eye = exhibit.eye();
        let sits = self.orbit.angle == Angle::Seat && eye.is_some();
        if sits != self.seated {
            self.cover = (self.cover + dt / BLINK).min(1.0);
            if self.cover == 1.0 {
                self.seated = sits;
                set.cut();
            }
        }
        let eye = eye.filter(|_| self.seated).map(|e| {
            let (b, r) = exhibit.body((p, q));
            (b + r * e.as_dvec3(), r)
        });
        let seat = eye.map(|(e, _)| q.inverse() * (e - p));
        if let Some((at, turn, lens)) = self.orbit.camera(frame, seat) {
            let mut position = p + q * at;
            let ground = world.ground_within(position.truncate(), position.z, 1.0);
            if let Some(g) = ground.filter(|_| seat.is_none()) {
                position.z = position.z.max(g.z + 0.35);
            }
            self.camera = Some(Camera {
                position,
                rotation: (eye.map_or(q, |e| e.1) * turn).as_quat(),
                fov_y: (2.0 * lens.atan()) as f32,
                near: if seat.is_some() { 0.05 } else { 0.2 },
                ..Camera::default()
            });
        }
        let mirrors = eye.map(|e| e.0).filter(|_| view.mirrors);
        view.with_set(set, |v| exhibit.mirrors(&mut v.scene, mirrors));
        self.progress(view, sits, dt);
    }

    /// Opens the scene, and keeps memory in order.
    fn progress(&mut self, view: &mut View, sits: bool, dt: f32) {
        let late = self.began.elapsed().as_secs_f32() > LIMIT;
        if !self.opened {
            let parked = self.set.as_ref().is_some_and(Set::parked);
            let whole = self.paved
                && parked
                && view.renderer.uploader().pending() <= SCRAPS
                && view.renderer.ready();
            if self.exhibit.ready() && self.camera.is_some() && (whole || late) {
                tracing::debug!(seconds = self.began.elapsed().as_secs_f32(), "garage open");
                self.opened = true;
            }
            return;
        }
        if self.hidden >= HIDDEN && sits == self.seated {
            self.cover = (self.cover - dt.min(0.1) / FADE).max(0.0);
        }
        let busy = self.cover > 0.0 || self.orbit.moving() || !self.exhibit.settled();
        let before = self.quiet;
        self.quiet = if busy { 0.0 } else { self.quiet + dt };
        if before < QUIET && self.quiet >= QUIET {
            view.renderer.tidy();
        }
    }

    pub fn render(
        &mut self,
        view: &mut View,
        dt: f32,
        target: Target<'_>,
        ui: impl FnOnce(&mut Ui<'_>),
    ) {
        let (Some(set), Some(camera)) = (&mut self.set, &self.camera) else {
            return;
        };
        view.render_set(set, camera, dt, target, ui);
        self.hidden += 1;
    }
}

fn away(tile: TileId, p: DVec2) -> f64 {
    let lo = tile.origin();
    p.distance(p.clamp(lo, lo + TILE_SIZE))
}

/// The tiles within [`FAR`], the nearest first.
fn around(middle: DVec2) -> Vec<TileId> {
    let (lo, hi) = (
        TileId::containing(middle - FAR),
        TileId::containing(middle + FAR),
    );
    let mut all: Vec<TileId> = (lo.y..=hi.y)
        .flat_map(|y| (lo.x..=hi.x).map(move |x| TileId { x, y }))
        .filter(|&t| away(t, middle) < FAR)
        .collect();
    all.sort_by(|&a, &b| away(a, middle).total_cmp(&away(b, middle)));
    all
}

/// Seconds of the day when the sun lights the front and the right side of a
/// vehicle best.
fn best_light(date: Date, yaw: f64) -> f64 {
    // 50 degrees to the right of the front, and 30 up.
    let wanted = DQuat::from_rotation_z(yaw - 50f64.to_radians())
        * DVec3::new(30f64.to_radians().cos(), 0.0, 0.5);
    let light = |time: f64| {
        let sky = Environment {
            unix_time: unix_time(date, time),
            ..Environment::default()
        };
        let sun = sky.celestial().sun.as_dvec3();
        // A low sun leaves the yard in the shadows of the buildings.
        sun.dot(wanted) - 4.0 * (0.33 - sun.z).max(0.0)
    };
    (28..72)
        .map(|quarter| f64::from(quarter) * 900.0)
        .max_by(|&a, &b| light(a).total_cmp(&light(b)))
        .unwrap_or(43_200.0)
}

/// The front of a bus whose middle stands at `at`, once the ground is there.
fn on_ground(world: &World, spec: &VehicleSpec, at: DVec2, yaw: f64) -> Option<(DVec3, DQuat)> {
    let along = DVec2::from_angle(yaw);
    let front = at + along * f64::from(spec.length) / 2.0;
    let near = world.horizon_height(at)?;
    let (first, last) = (spec.axles.first()?, spec.axles.last()?);
    let side = f64::from(first.track) / 2.0;
    let height = |back: f64, left: f64| {
        let p = front - along * back + along.perp() * left;
        Some(world.ground_within(p, near, 4.0)?.z)
    };
    let (a, b) = (f64::from(first.offset), f64::from(last.offset));
    let [fl, fr, rl, rr] = [
        height(a, side)?,
        height(a, -side)?,
        height(b, side)?,
        height(b, -side)?,
    ];
    let slope = ((fl + fr) - (rl + rr)) / 2.0 / (b - a);
    let lean = ((fl + rl) - (fr + rr)) / 2.0 / (2.0 * side);
    let turn = DQuat::from_rotation_z(yaw)
        * DQuat::from_rotation_y(-slope.atan())
        * DQuat::from_rotation_x(lean.atan());
    Some((front.extend((fl + fr) / 2.0 + slope * a), turn))
}

/// The leading end of each car of a train on the yard's track next to `at`.
fn on_track(
    world: &World,
    spec: &VehicleSpec,
    at: DVec2,
    yaw: f64,
    count: usize,
) -> Option<Vec<(DVec3, DQuat)>> {
    let kind = match spec.class {
        VehicleClass::CommuterRail => RailKind::CommuterRail,
        _ => RailKind::LightRail,
    };
    let rails = &world.rails;
    let point = |p: [f32; 3]| DVec3::from(p.map(f64::from));
    let foot = |a: DVec3, b: DVec3| {
        let way = (b - a).truncate();
        let t = (at - a.truncate()).dot(way) / way.length_squared().max(1e-9);
        a.lerp(b, t.clamp(0.0, 1.0))
    };
    // The edge, the end of the piece behind the front, and the front.
    let mut best: Option<(f64, usize, usize, DVec3)> = None;
    for (e, edge) in rails.edges.iter().enumerate() {
        let Some(&first) = edge.points.first() else {
            continue;
        };
        let first = point(first);
        if edge.kind != kind || !edge.yard || first.truncate().distance(at) > 3000.0 {
            continue;
        }
        for (i, w) in edge.points.windows(2).enumerate() {
            let p = foot(point(w[0]), point(w[1]));
            let d = p.truncate().distance(at);
            if best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((d, e, i, p));
            }
        }
    }
    let (_, mut e, i, front) = best?;
    let back = -DVec2::from_angle(yaw);
    let points = &rails.edges[e].points;
    let mut forward = (point(points[i + 1]) - point(points[i]))
        .truncate()
        .dot(back)
        > 0.0;
    let mut line = vec![front];
    if forward {
        line.extend(points[i + 1..].iter().map(|&p| point(p)));
    } else {
        line.extend(points[..=i].iter().rev().map(|&p| point(p)));
    }
    let length = f64::from(spec.length);
    let goal = length * count as f64;
    let size = |line: &[DVec3]| -> f64 { line.windows(2).map(|w| w[0].distance(w[1])).sum() };
    while size(&line) < goal {
        let edge = &rails.edges[e];
        let node = if forward { edge.to } else { edge.from };
        let [.., a, b] = line[..] else { break };
        let way = (b - a).truncate().normalize_or_zero();
        let straightest = rails.nodes[node.ix()]
            .edges
            .iter()
            .filter(|n| n.ix() != e)
            .filter_map(|n| {
                let next = &rails.edges[n.ix()];
                let leaves = next.from == node;
                let k = next.points.len();
                let (p, q) = if leaves {
                    (next.points.first()?, next.points.get(1)?)
                } else {
                    (next.points.last()?, next.points.get(k.checked_sub(2)?)?)
                };
                let to = (point(*q) - point(*p)).truncate().normalize_or_zero();
                Some((to.dot(way), n.ix(), leaves))
            })
            .filter(|n| n.0 > 0.8)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, next, leaves)) = straightest else {
            break;
        };
        (e, forward) = (next, leaves);
        let points = rails.edges[e].points.iter().map(|&p| point(p));
        if forward {
            line.extend(points.skip(1));
        } else {
            line.extend(points.rev().skip(1));
        }
    }
    let along = |dist: f64| {
        let mut left = dist;
        for w in line.windows(2) {
            let d = w[0].distance(w[1]);
            if left <= d {
                return w[0].lerp(w[1], left / d.max(1e-9));
            }
            left -= d;
        }
        // The track ends, but the train goes on in the same direction.
        let [.., a, b] = line[..] else { return front };
        b + (b - a).normalize_or_zero() * left
    };
    let car = |i: usize| {
        let (a, b) = (along(length * i as f64), along(length * (i + 1) as f64));
        let way = a - b;
        let turn = DQuat::from_rotation_z(way.y.atan2(way.x))
            * DQuat::from_rotation_y(-way.z.atan2(way.truncate().length()));
        (a, turn)
    };
    Some((0..count).map(car).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_garage_has_a_stand() {
        let curated = rtd_schedule::Curated::load().unwrap();
        for s in &stands(None).unwrap() {
            assert!(curated.garage(&s.garage).is_some(), "{}", s.garage);
        }
    }

    #[test]
    fn the_sun_lights_the_front() {
        for bearing in [90.0f64, 135.0, 180.0] {
            let yaw = (90.0 - bearing).to_radians();
            for date in [Date::constant(2026, 6, 21), Date::constant(2026, 12, 21)] {
                let sky = Environment {
                    unix_time: unix_time(date, best_light(date, yaw)),
                    ..Environment::default()
                };
                let sun = sky.celestial().sun.as_dvec3();
                assert!(sun.z > 0.25 && sun.dot(DVec2::from_angle(yaw).extend(0.0)) > 0.0);
            }
        }
    }
}
