//! Paving and trees around Union Station's headhouse, at surveyed places.
//! `u` runs northeast from the building's axis, and `d` toward Wynkoop Street.

use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{Building, Prop, PropKind};
use rtd_world::surface::{Level, Sheet};

use crate::kit::{Rng, bounding_box, ring};
use crate::landmarks::PAVING;
use crate::props::{Site, plant};
use crate::trees::Species;

/// Middle of the headhouse.
pub(crate) const AXIS: DVec2 = DVec2::new(-21.931, 60.755);
const NORTHEAST: DVec2 = DVec2::new(0.70911, 0.70509);
const STREET: DVec2 = DVec2::new(0.70509, -0.70911);

/// Trees in 2020: place, and height.
pub(crate) const GROVE: [[f32; 3]; 36] = [
    [-62.0, 19.2, 7.6],
    [-42.4, 17.2, 5.9],
    [-74.8, 20.4, 6.6],
    [-70.0, 21.2, 7.0],
    [-64.4, 21.2, 7.8],
    [-54.4, 20.8, 7.1],
    [-48.0, 20.4, 7.8],
    [-62.8, 25.2, 8.1],
    [-48.0, 24.8, 6.9],
    [-74.8, 27.0, 4.3],
    [-69.2, 27.0, 4.9],
    [-59.6, 26.4, 7.3],
    [-55.6, 27.0, 7.7],
    [-44.0, 27.0, 8.5],
    [69.2, 18.4, 6.5],
    [41.6, 19.6, 5.4],
    [50.0, 20.4, 6.8],
    [56.0, 20.0, 4.2],
    [62.8, 20.0, 5.4],
    [76.4, 20.0, 4.8],
    [41.2, 26.0, 5.9],
    [54.8, 26.8, 6.3],
    [58.4, 26.8, 6.1],
    [68.4, 26.0, 6.8],
    [76.4, 27.6, 5.0],
    [42.4, 34.4, 5.8],
    [48.8, 32.8, 5.5],
    [54.8, 32.0, 6.1],
    [63.2, 32.4, 6.0],
    [68.8, 32.0, 6.2],
    [75.6, 32.3, 6.3],
    [43.2, 40.0, 6.1],
    [49.2, 39.2, 6.8],
    [56.0, 39.2, 4.8],
    [62.4, 41.2, 5.0],
    [70.0, 40.0, 5.7],
];
/// Two rows along the curb.
pub(crate) const STREET_TREES: [[f32; 3]; 29] = [
    [-80.0, 50.8, 7.0],
    [-70.8, 50.8, 7.4],
    [-60.8, 50.8, 6.8],
    [-51.6, 50.8, 7.6],
    [-42.8, 50.8, 7.1],
    [-34.4, 50.8, 6.6],
    [34.4, 50.8, 6.9],
    [43.6, 50.8, 7.5],
    [52.0, 50.8, 7.0],
    [63.2, 50.8, 7.3],
    [71.6, 50.8, 6.7],
    [80.8, 50.8, 7.2],
    [88.8, 49.2, 6.8],
    [-94.8, 55.6, 7.0],
    [-84.0, 55.6, 7.7],
    [-75.6, 55.6, 7.2],
    [-66.0, 55.6, 6.9],
    [-55.6, 55.6, 7.5],
    [-47.2, 55.6, 7.0],
    [-38.8, 55.6, 6.4],
    [29.6, 55.6, 6.5],
    [39.2, 55.6, 7.2],
    [47.2, 55.6, 7.6],
    [57.6, 55.6, 7.0],
    [66.4, 55.6, 7.3],
    [76.4, 55.6, 6.8],
    [84.4, 55.6, 7.4],
    [93.2, 55.6, 7.1],
    [99.6, 50.8, 6.6],
];

/// Between the headhouse and the trains.
pub(crate) const TRACK_TREES: [[f32; 3]; 14] = [
    [-76.5, -24.8, 5.5],
    [-67.6, -24.8, 5.3],
    [-59.4, -24.5, 5.5],
    [-51.6, -24.2, 5.4],
    [-43.6, -24.2, 5.6],
    [-36.4, -24.5, 5.3],
    [-28.0, -24.5, 5.1],
    [-20.9, -25.4, 5.5],
    [-13.4, -25.0, 5.4],
    [12.6, -24.6, 5.7],
    [20.3, -24.8, 4.1],
    [28.4, -24.6, 4.6],
    [35.5, -25.2, 6.0],
    [43.2, -25.0, 5.3],
];

fn along(p: DVec2) -> Vec2 {
    let q = p - AXIS;
    Vec2::new(q.dot(NORTHEAST) as f32, q.dot(STREET) as f32)
}

/// In the blocks between the plaza and Wazee Street.
pub(crate) fn faces(p: Vec2) -> bool {
    let q = along(p.as_dvec2());
    q.x.abs() < 150.0 && (70.0..170.0).contains(&q.y)
}

/// Whether granite covers the ground there.
pub(crate) fn paved(p: DVec2) -> bool {
    let q = along(p);
    q.x.abs() < 88.0 && (10.0..59.5).contains(&q.y)
}

/// Texture coordinates of the granite, whose courses run along the building.
pub(crate) fn uv(p: DVec2) -> Vec2 {
    along(p) / PAVING
}

/// In front of the wings, where surveys took seats and patios for walls.
pub(crate) fn inside(p: Vec3) -> bool {
    let q = along(p.truncate().as_dvec2());
    q.x.abs() < 95.0 && (12.5..57.5).contains(&q.y)
}

/// Over the mouth of the ramp to the bus concourse, where the station's model
/// has the parapet.
pub(crate) fn mouth(p: Vec3) -> bool {
    let q = along(p.truncate().as_dvec2());
    (50.0..101.0).contains(&q.x) && (-31.0..-17.5).contains(&q.y)
}

/// Whether the plaza's model already has what a survey put there.
pub(crate) fn replaces(p: &Prop) -> bool {
    let q = along(DVec2::new(p.pos[0].into(), p.pos[1].into()));
    let known = matches!(
        p.kind,
        PropKind::Tree { .. }
            | PropKind::Flagpole
            | PropKind::Bench
            | PropKind::Bollard
            | PropKind::StreetLight
    );
    let at = Vec2::new(p.pos[0], p.pos[1]);
    if p.kind == PropKind::TrashCan && super::union::doorway(at) {
        return true;
    }
    let roofed = super::union::roofed(at);
    known && (roofed || q.x.abs() < 98.0 && (-27.0..59.5).contains(&q.y))
}

/// Whether the plaza's model draws a building: the offices at each end, and
/// patios' roofs, which scans took for buildings.
pub(super) fn covers(b: &Building) -> bool {
    if let Some("IMA Financial Plaza" | "One Union Station") = b.name.as_deref() {
        return true;
    }
    let (c, _, _) = bounding_box(&ring(&b.footprint.outer));
    let q = along(c.as_dvec2());
    b.name.is_none() && b.height < 9.0 && q.x.abs() < 82.0 && (11.0..52.0).contains(&q.y)
}

/// Whether a bridge deck is a footbridge which has a model: over the tracks at
/// Union Station, or over US 36 at Table Mesa Station.
pub(crate) fn footbridge(s: &Sheet, origin: DVec2) -> bool {
    let inside = |p: &Vec3| {
        let q = along(origin + p.truncate().as_dvec2());
        (60.0..125.0).contains(&q.x) && (-100.0..20.0).contains(&q.y)
    };
    s.level == Level::Bridge
        && (s.positions.iter().all(inside) || crate::landmarks::covers(&s.positions, origin))
}

pub(super) fn build(s: &mut Site) {
    for [u, d, height] in GROVE.into_iter().chain(STREET_TREES).chain(TRACK_TREES) {
        let p = AXIS + NORTHEAST * f64::from(u) + STREET * f64::from(d);
        if TileId::containing(p) != s.input.tile.id {
            continue;
        }
        let q = p.as_vec2();
        let at = q.extend(s.ground(q, 1580.9));
        plant(s, at, height, 1.0, Species::Honeylocust, &mut Rng::at(u, d));
    }
}
