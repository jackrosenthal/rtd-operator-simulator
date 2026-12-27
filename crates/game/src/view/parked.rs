//! Cars that stand in parking lots and along curbs, more or fewer by the hour.

use std::sync::Arc;

use glam::{DVec2, DVec3, Quat, Vec3};
use jiff::ToSpan;
use rtd_core::geo::{TILE_SIZE, TileId};
use rtd_core::network::Network;
use rtd_physics::collision::Segment;
use rtd_procgen::TileInput;
use rtd_procgen::noise::unit;
use rtd_procgen::parking::{ASIDE, Stall, stalls};
use rtd_procgen::stations::Service;
use rtd_render::{InstanceId, Scene, Transform};
use rtd_traffic::{Curbs, Occupant, Space, Traffic, VehicleId};
use rtd_vehicles::road::{Fleet, VARIANTS, pick_parked};
use rtd_world::surface::SurfaceBuilder;
use rustc_hash::FxHashMap;

use super::bodies::on_road;
use super::outdoors::Outdoors;
use super::tiles::away;
use crate::training::lot;

/// Meters from the camera beyond which nobody notices a car come or go.
const UNSEEN: f64 = 600.0;
/// Meters within which traffic takes over the cars along curbs, and beyond
/// which cars come back which traffic has let go.
const SHARED: f64 = 260.0;
const RETURN: f64 = 170.0;
/// Share of the cars which back into the stall.
const BACKED: f32 = 0.12;

/// Where cars can park on a tile.
pub struct Room {
    stalls: Vec<Stall>,
    berths: Vec<Berth>,
}

/// A space along a curb, on the finished pavement.
struct Berth {
    space: Space,
    front: DVec3,
    up: Vec3,
}

impl Room {
    pub fn new(
        input: &TileInput<'_>,
        surfaces: &SurfaceBuilder,
        service: &Service,
        curbs: &Curbs,
        net: &Network,
    ) -> Self {
        let low = input.tile.id.origin();
        let high = low + TILE_SIZE;
        let edges = surfaces.edges_within(low - 20.0, high + 20.0);
        let spaces = curbs.spaces(net, &edges, low, high);
        let berth = |space: Space| {
            let p = space.front.truncate();
            let middle = p - space.facing * 2.3;
            let hit = |q| input.surface.at(q, space.front.z, 1.0);
            let hit = hit(middle).or_else(|| hit(p))?;
            let up = hit.normal;
            // The pavement's height at the front, along the slope.
            let rise = -(up.truncate().as_dvec2()).dot(space.facing * 2.3) / f64::from(up.z);
            Some(Berth {
                space,
                front: p.extend(hit.z + rise),
                up,
            })
        };
        Self {
            stalls: stalls(
                input,
                surfaces,
                service,
                curbs.off_routes(net, low, high, ASIDE),
            ),
            berths: spaces.into_iter().filter_map(berth).collect(),
        }
    }
}

#[derive(Default)]
pub struct Parked {
    tiles: FxHashMap<TileId, Tile>,
    /// Counts frames, to look at one tile after the other.
    turn: usize,
    /// Whether cars wait for their models.
    pub absent: bool,
    /// Centers and radii of circles in which no car parks.
    pub cleared: Vec<(DVec2, f64)>,
}

struct Tile {
    room: Arc<Room>,
    /// The car in each stall.
    lots: Vec<Option<Car>>,
    /// The car in each space along a curb.
    curbs: Vec<Option<Car>>,
    /// Spaces where a vehicle of the traffic stands or stood.
    lent: Vec<bool>,
    /// Whether there was traffic to ask who stands along the curbs.
    asked: bool,
}

struct Car {
    id: InstanceId,
    look: u32,
    solid: Segment,
}

/// What cars depend on.
struct Moment<'a> {
    fleet: &'a Fleet,
    traffic: Option<&'a Traffic>,
    weekday: bool,
    hour: f32,
    grime: f32,
    cleared: &'a [(DVec2, f64)],
}

impl Parked {
    /// Fills new tiles with cars, removes those of tiles which left, and lets
    /// cars far away come and go.  `drawn` tells whether the scene shows a
    /// vehicle of the traffic.
    pub fn update<'a>(
        &mut self,
        scene: &mut Scene,
        fleet: &Fleet,
        rooms: impl Iterator<Item = (TileId, &'a Arc<Room>)>,
        out: &Outdoors<'_>,
        eye: DVec2,
        drawn: impl Fn(VehicleId) -> bool,
    ) {
        const DAY: f64 = 86400.0;
        self.absent = !fleet.ready_to_park();
        if self.absent {
            return;
        }
        let days = (out.time / DAY).floor() as i64;
        let date = out.date.saturating_add(days.days());
        let now = Moment {
            fleet,
            traffic: out.traffic,
            weekday: date.weekday().to_monday_one_offset() < 6,
            hour: (out.time.rem_euclid(DAY) / 3600.0) as f32,
            grime: super::road_film(out.weather, out.time),
            cleared: &self.cleared,
        };
        let mut left = std::mem::take(&mut self.tiles);
        let count = left.len().max(1);
        self.turn = (self.turn + 1) % count;
        scene.label = "parked cars";
        for (i, (id, room)) in rooms.enumerate() {
            let (mut tile, new) = match left.remove(&id) {
                Some(t) if Arc::ptr_eq(&t.room, room) => (t, false),
                old => {
                    old.into_iter().for_each(|t| t.remove(scene));
                    (Tile::new(room.clone()), true)
                }
            };
            let off = away(id, eye);
            let late = !tile.asked && out.traffic.is_some();
            if new || late || i % count == self.turn && off > UNSEEN {
                tile.fill(scene, &now);
            }
            if let Some(traffic) = out.traffic
                && off < SHARED
            {
                tile.share(scene, &now, traffic, eye, &drawn);
            }
            self.tiles.insert(id, tile);
        }
        left.into_values().for_each(|t| t.remove(scene));
    }

    /// The cars within `radius` of `p`, as solids.
    pub fn solids(&self, p: DVec2, radius: f64) -> Vec<Segment> {
        let near = self.tiles.iter().filter(|(id, _)| away(**id, p) < radius);
        near.flat_map(|(_, t)| t.lots.iter().chain(&t.curbs).flatten())
            .map(|c| c.solid)
            .filter(|s| s.a.midpoint(s.b).distance(p) < radius)
            .collect()
    }

    pub fn clear(&mut self, scene: &mut Scene) {
        self.tiles.drain().for_each(|(_, t)| t.remove(scene));
    }
}

impl Tile {
    fn new(room: Arc<Room>) -> Self {
        Self {
            lots: room.stalls.iter().map(|_| None).collect(),
            curbs: room.berths.iter().map(|_| None).collect(),
            lent: vec![false; room.berths.len()],
            asked: false,
            room,
        }
    }

    /// Brings every car up to the hour.
    fn fill(&mut self, scene: &mut Scene, now: &Moment<'_>) {
        for (stall, car) in self.room.stalls.iter().zip(&mut self.lots) {
            let taken = stall.place.share(now.weekday, now.hour) > stall.rank;
            if taken && car.is_none() {
                *car = in_lot(scene, now, stall);
            } else if !taken && let Some(c) = car.take() {
                scene.remove(c.id);
            }
        }
        let Some(traffic) = now.traffic else { return };
        self.asked = true;
        for ((berth, car), lent) in self
            .room
            .berths
            .iter()
            .zip(&mut self.curbs)
            .zip(&mut self.lent)
        {
            *lent = false;
            let who = traffic.occupant(&berth.space);
            if car.as_ref().map(|c| c.look) == who.map(|w| w.look) {
                continue;
            }
            if let Some(c) = car.take() {
                scene.remove(c.id);
            }
            *car = who.and_then(|w| at_curb(scene, now, berth, &w));
        }
    }

    /// Makes way for vehicles which traffic puts into spaces near the player,
    /// and fills the spaces again once the player has gone.
    fn share(
        &mut self,
        scene: &mut Scene,
        now: &Moment<'_>,
        traffic: &Traffic,
        eye: DVec2,
        drawn: impl Fn(VehicleId) -> bool,
    ) {
        for (i, berth) in self.room.berths.iter().enumerate() {
            match traffic.holder(&berth.space) {
                Some(v) if drawn(v) => {
                    self.lent[i] = true;
                    if let Some(c) = self.curbs[i].take() {
                        scene.remove(c.id);
                    }
                }
                None if self.lent[i] && berth.front.truncate().distance(eye) > RETURN => {
                    self.lent[i] = false;
                    let who = traffic.occupant(&berth.space);
                    self.curbs[i] = who.and_then(|w| at_curb(scene, now, berth, &w));
                }
                _ => {}
            }
        }
    }

    fn remove(self, scene: &mut Scene) {
        for c in self.lots.into_iter().chain(self.curbs).flatten() {
            scene.remove(c.id);
        }
    }
}

fn in_lot(scene: &mut Scene, now: &Moment<'_>, stall: &Stall) -> Option<Car> {
    let middle = stall.at.as_dvec3();
    let q = lot::local(middle.truncate());
    if (-5.0..lot::LENGTH + 5.0).contains(&q.x) && q.y.abs() < lot::WIDTH / 2.0 + 5.0 {
        return None;
    }
    let inside = |&(center, radius): &(DVec2, f64)| center.distance(middle.truncate()) < radius;
    if now.cleared.iter().any(inside) {
        return None;
    }
    let model = |name: &str| VARIANTS.iter().position(|v| v.name == name);
    let variant = match stall.van {
        Some(name) => model(name)?,
        None => pick_parked(None, stall.seed),
    };
    // Nobody parks quite straight.
    let chance = |salt| unit(i64::from(stall.seed), 0, salt);
    let backed = if !stall.forward && chance(1) < BACKED {
        std::f32::consts::PI
    } else {
        0.0
    };
    let turn = tilted(stall.up, stall.heading + backed + (chance(2) - 0.5) * 0.06);
    let front = Vec3::new(
        VARIANTS[variant].length / 2.0 + (chance(3) - 0.5) * 0.4,
        (chance(4) - 0.5) * 0.24,
        0.0,
    );
    let front = middle + (turn * front).as_dvec3();
    let at = Transform::new(front, turn);
    let paint = stall.van.map(|_| 0xe9e9e6);
    add(scene, now, variant, stall.seed, paint, at)
}

fn at_curb(scene: &mut Scene, now: &Moment<'_>, berth: &Berth, who: &Occupant) -> Option<Car> {
    let variant = pick_parked(on_road(who.kind), who.look);
    let aside = berth.space.facing.perp() * who.aside;
    let heading = berth.space.facing.to_angle() + who.turn;
    let turn = tilted(berth.up, heading as f32);
    let front = berth.front + aside.extend(0.0);
    let at = Transform::new(front, turn);
    add(scene, now, variant, who.look, None, at)
}

fn add(
    scene: &mut Scene,
    now: &Moment<'_>,
    variant: usize,
    look: u32,
    paint: Option<u32>,
    at: Transform,
) -> Option<Car> {
    let v = &VARIANTS[variant];
    // Half of the width.
    let half = if v.length > 6.5 { 1.2 } else { 0.92 };
    let mut car = now.fleet.parked(variant, look, paint, now.grime)?;
    let end = |back: f64| {
        let along = (at.rotation * Vec3::X).as_dvec3();
        (at.position - along * back).truncate()
    };
    let z = at.position.z;
    car.transform = at;
    Some(Car {
        id: scene.add(car),
        look,
        solid: Segment {
            a: end(half),
            b: end(f64::from(v.length) - half),
            radius: half,
            z: (z, z + f64::from(v.height)),
        },
    })
}

fn tilted(up: Vec3, heading: f32) -> Quat {
    Quat::from_rotation_arc(Vec3::Z, up) * Quat::from_rotation_z(heading)
}
