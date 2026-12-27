//! Buses which stand in the garages.

use std::time::{Duration, Instant};

use glam::{DQuat, DVec2, DVec3};
use jiff::civil::Date;
use rtd_core::garages::garages;
use rtd_physics::collision::Segment;
use rtd_render::{Scene, Transform, Uploader};
use rtd_vehicles::Placed;
use rustc_hash::FxHashMap;

use super::outdoors::Outdoors;
use super::shop::{self, Shop};
use crate::sim::yard::{self, Stand};

/// Meters from the walls beyond which the doors show no buses.
const REACH: f64 = 220.0;

#[derive(Default)]
pub struct Garaged {
    halls: FxHashMap<&'static str, Hall>,
    /// Whether buses wait for their models.
    pub absent: bool,
}

struct Hall {
    date: Date,
    /// The player's bus, for whom the others make room.
    own: Option<u32>,
    stands: Vec<Stand>,
    drawn: Vec<Option<Placed>>,
}

impl Hall {
    fn clear(&mut self, scene: &mut Scene, up: &Uploader) {
        for d in &mut self.drawn {
            if let Some(d) = d.take() {
                d.remove(scene, up);
            }
        }
    }
}

impl Garaged {
    /// Shows the buses which the schedule leaves in the garages around `eye`.
    /// Stops adding buses after `limit`.
    pub fn update(
        &mut self,
        scene: &mut Scene,
        shop: &mut Shop,
        up: &Uploader,
        out: &Outdoors<'_>,
        eye: DVec2,
        limit: Option<Duration>,
    ) {
        let began = Instant::now();
        self.absent = false;
        for g in garages() {
            let away = g.hall.iter().chain(&g.yard).map(|p| p.distance(eye));
            let near = g.indoors(eye) || away.fold(f64::MAX, f64::min) < REACH;
            if !near {
                if let Some(mut hall) = self.halls.remove(&*g.id) {
                    hall.clear(scene, up);
                }
                continue;
            }
            let own = out.home.and_then(|h| h.yard);
            let own = own.filter(|y| y.garage.id == g.id);
            let number = out.home.map(|h| h.number);
            let known = |h: &Hall| h.date == out.day.date && h.own == number;
            if !self.halls.get(&*g.id).is_some_and(known) {
                if let Some(mut hall) = self.halls.remove(&*g.id) {
                    hall.clear(scene, up);
                }
                let stands = yard::of_day(g, out.day, own, number);
                let hall = Hall {
                    date: out.day.date,
                    own: number,
                    drawn: stands.iter().map(|_| None).collect(),
                    stands,
                };
                self.halls.insert(&g.id, hall);
            }
            let hall = self.halls.get_mut(&*g.id).expect("just added");
            scene.label = "buses in garages";
            let leaving = out.home.is_some_and(|h| h.leaving);
            let snow = scene.environment.weather.snow_cover;
            for (stand, drawn) in hall.stands.iter().zip(&mut hall.drawn) {
                let kept = !leaving && own.is_some_and(|y| y.needs(&stand.spot));
                let here = stand.bus.home(out.time) && !kept;
                if !here && let Some(d) = drawn.take() {
                    d.remove(scene, up);
                }
                if !here || drawn.is_some() {
                    continue;
                }
                let spec = &out.schedule.curated.specs[stand.bus.spec.0 as usize];
                if !shop::modeled(spec) {
                    continue;
                }
                if limit.is_some_and(|l| began.elapsed() > l) {
                    self.absent = true;
                    break;
                }
                let who = super::numbered(spec, Some(stand.bus.number));
                let Some(product) = shop.get(spec, false, &who, None, snow) else {
                    self.absent = true;
                    continue;
                };
                let front = stand.spot.front;
                let roofed = g.indoors(front);
                let ground = || {
                    let middle = front - stand.spot.along * f64::from(spec.length) / 2.0;
                    out.world?.ground_within(middle, g.floor, 3.0).map(|h| h.z)
                };
                let floor = if roofed { None } else { ground() };
                *drawn = Some(Placed::still(
                    &product.model,
                    &product.uploaded,
                    up,
                    scene,
                    place(stand, floor.unwrap_or(g.floor)),
                    &who,
                    !roofed,
                ));
            }
        }
    }

    /// The buses within `radius` of `p`, as solids.
    pub fn solids(&self, p: DVec2, radius: f64) -> Vec<Segment> {
        /// Half of a bus's width.
        const HALF: f64 = 1.3;
        let halls = garages()
            .iter()
            .filter_map(|g| Some((g, self.halls.get(&*g.id)?)));
        halls
            .flat_map(|(g, h)| {
                let there = h.stands.iter().zip(&h.drawn).filter(|(_, d)| d.is_some());
                there.map(move |(s, _)| {
                    let length = g.row(s.spot.lane).map_or(12.0, |r| r.length);
                    let end = |back: f64| s.spot.front - s.spot.along * back;
                    Segment {
                        a: end(HALF),
                        b: end(length - HALF),
                        radius: HALF,
                        z: (g.floor, g.floor + 3.3),
                    }
                })
            })
            .filter(|s| s.a.midpoint(s.b).distance(p) < radius)
            .collect()
    }

    pub fn clear(&mut self, scene: &mut Scene, up: &Uploader) {
        for (_, mut hall) in self.halls.drain() {
            hall.clear(scene, up);
        }
    }
}

/// Buses never stop in quite the same place.
fn place(stand: &Stand, floor: f64) -> Transform {
    let chance = |k: f64| (f64::from(stand.bus.number) * k).fract() - 0.5;
    let along = stand.spot.along;
    let aside = along.perp() * 0.16 * chance(0.618) - along * 0.3 * (0.5 + chance(0.414));
    let heading = along.to_angle() + 0.008 * chance(0.732);
    let front: DVec3 = (stand.spot.front + aside).extend(floor);
    Transform::new(front, DQuat::from_rotation_z(heading).as_quat())
}
