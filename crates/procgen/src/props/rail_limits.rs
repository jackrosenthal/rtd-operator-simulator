//! Where signs with speed limits stand beside the tracks.

use std::f32::consts::PI;

use glam::{Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{RailKind, RailSpeedSign, Side};
use rtd_world::surface::Ground;

use super::Site;
use super::items::{Item, Mount, rail_plate};

/// Half the width of a train, and the space which its sway, its overhang in
/// curves, and the sign need, in meters.
const LIGHT: f32 = 1.33;
const COMMUTER: f32 = 1.6;
const ROOM: f32 = 0.55;
/// Meters along the track by which a sign may miss the place where the limit
/// changes.
const SHIFT: f32 = 6.0;

pub(super) fn build(s: &mut Site, poles: &[Vec3]) {
    let (tile, service) = (s.input.tile.id, s.service);
    for sign in &service.limits {
        let at = Vec3::from(sign.pos);
        if TileId::containing(at.truncate().as_dvec2()) != tile {
            continue;
        }
        let Some((p, mount)) = place(s, poles, sign) else {
            continue;
        };
        let branch = sign.branch.map(|(side, mph)| (side == Side::Left, mph));
        let item = Item::RailLimit {
            mph: sign.mph,
            branch,
            mount,
            commuter: sign.commuter,
        };
        s.add(item, p, sign.heading + PI);
    }
}

/// On a pole of the wires, or else on a post, to the right of the track where
/// room allows.
fn place(s: &Site, poles: &[Vec3], sign: &RailSpeedSign) -> Option<(Vec3, Mount)> {
    let at = Vec3::from(sign.pos);
    let along = Vec2::from_angle(sign.heading);
    let right = Vec2::new(along.y, -along.x);
    let half = rail_plate(sign.commuter).x * if sign.branch.is_some() { 1.0 } else { 0.5 };
    let clear = |p: Vec2| {
        s.streets.tracks(p, 6.0).iter().all(|t| {
            let train = match t.kind {
                RailKind::LightRail => LIGHT,
                _ => COMMUTER,
            };
            (t.point.z - at.z).abs() > 4.0 || t.distance > train + ROOM + half
        })
    };
    let ground = |p: Vec2| {
        let hit = s.input.surface.at(p.as_dvec2(), at.z.into(), 1.5)?;
        ((hit.z as f32 - at.z).abs() < 1.2).then_some((hit.z as f32, hit.ground))
    };

    let near = poles.iter().filter_map(|p| {
        let d = p.truncate() - at.truncate();
        let (off, side) = (d.dot(along), d.dot(right));
        let fits = off.abs() < SHIFT && side.abs() < 5.0 && (p.z - at.z).abs() < 3.0;
        let platform = ground(p.truncate()).is_some_and(|g| g.1 == Ground::Platform);
        (fits && !platform && clear(p.truncate())).then_some((off.abs(), side < 0.0, *p))
    });
    let pole = near.min_by(|a, b| (a.1, a.0).partial_cmp(&(b.1, b.0)).expect("finite"));
    if let Some((.., p)) = pole {
        return Some((p.truncate().extend(at.z), Mount::Pole));
    }

    let shifts = [0.0, -2.0, 2.0, -4.0, 4.0, -SHIFT, SHIFT];
    let spots = |walk: bool| {
        let sides: &[f32] = if walk {
            &[2.4, 2.8, 3.2, 3.6, 4.0, 4.6, 5.2, 6.0, 7.0]
        } else {
            &[2.3, 2.6, 2.9, 3.3, 3.8, 4.4]
        };
        [1.0, -1.0].into_iter().flat_map(move |k| {
            let shifts = shifts.into_iter();
            shifts.flat_map(move |off| sides.iter().map(move |side| (off, k * side)))
        })
    };
    let find = |walk: bool| {
        spots(walk).find_map(|(off, side)| {
            let p = at.truncate() + along * off + right * side;
            let (z, kind) = ground(p)?;
            let open = match kind {
                Ground::Ballast | Ground::Land(_) | Ground::Shoulder | Ground::Median { .. } => {
                    !walk
                }
                Ground::Sidewalk | Ground::Paving => walk,
                _ => false,
            };
            let street = s.streets.nearest(p, 30.0, |_| true);
            let street = street.is_some_and(|h| h.curb() < half + 0.2 && (h.z - z).abs() < 3.0);
            (open && !street && clear(p)).then_some(p.extend(z))
        })
    };
    find(false)
        .map(|p| (p, Mount::Post))
        .or_else(|| find(true).map(|p| (p, Mount::Walk)))
}
