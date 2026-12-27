//! Where signs with speed limits stand beside the tracks.

use std::f32::consts::PI;

use glam::{Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_core::world::{RailKind, RailSpeedSign, Side};
use rtd_world::surface::Ground;

use super::Site;
use super::items::{Item, Mount, rail_plate};
use crate::kit::edge_distance;

/// Half the width of a train in meters, and how far the train reaches out of a
/// curve, as a share of the distance from the track to a tangent after 10 m.
const LIGHT: (f32, f32) = (1.33, 0.2);
const COMMUTER: (f32, f32) = (1.6, 0.8);
/// Meters for sway, and between train and sign.
const ROOM: f32 = 0.4;
/// Height of the rails above a bridge's deck.
const DECK: f32 = 0.24;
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

/// Poles of the wires, between the tracks, which hold signs.
pub(super) fn poles(s: &Site) -> Vec<Vec3> {
    let signs = s.service.limits.iter().filter(|l| l.pole);
    let signs = signs.map(|l| (Vec3::from(l.pos), Vec2::from_angle(l.heading).perp()));
    signs
        .filter(|(at, _)| TileId::containing(at.truncate().as_dvec2()) == s.input.tile.id)
        .map(|(at, left)| {
            let gap = |t: &crate::streets::Track| (t.point - at).truncate().dot(left);
            let tracks = s.streets.tracks(at.truncate() + left * 5.0, 4.0);
            let gaps = tracks.iter().map(gap).filter(|g| *g > 3.0);
            // Tracks far apart have a pole each.
            let side = gaps.min_by(f32::total_cmp).map_or(2.3, |g| g / 2.0 + 0.1);
            let p = at.truncate() + left * side;
            p.extend(s.ground(p, at.z))
        })
        .collect()
}

/// Light rail hangs signs on the poles of the wires, or else on posts, to the
/// right of the track where room allows.  Commuter rail stands posts outside
/// both tracks.
fn place(s: &Site, poles: &[Vec3], sign: &RailSpeedSign) -> Option<(Vec3, Mount)> {
    let at = Vec3::from(sign.pos);
    let along = Vec2::from_angle(sign.heading);
    let right = Vec2::new(along.y, -along.x);
    let half = rail_plate(sign.commuter).x * if sign.branch.is_some() { 1.0 } else { 0.5 };
    let bend = [10.0, -10.0].map(|d| {
        let tracks = s.streets.tracks(at.truncate() + along * d, 4.0);
        let level = tracks.iter().find(|t| (t.point.z - at.z).abs() < 4.0);
        level.map_or(0.0, |t| t.distance)
    });
    let bend = bend[0].max(bend[1]);
    let clear = |p: Vec2| {
        s.streets.tracks(p, 6.0).iter().all(|t| {
            let (train, reach) = match t.kind {
                RailKind::LightRail => LIGHT,
                _ => COMMUTER,
            };
            (t.point.z - at.z).abs() > 4.0 || t.distance > train + reach * bend + ROOM + half
        })
    };
    // The ground below a low platform may be closer to the height of the rails.
    let platform = |p: Vec2| {
        s.input.surface.decks.iter().any(|d| {
            (d.height(p.as_dvec2()) as f32 - at.z).abs() < 3.0
                && (d.holds(p.as_dvec2()) || edge_distance(&d.outline, p) < half + 0.1)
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
        let hung = p.truncate() - right * (0.1 * side.signum());
        (!sign.commuter && fits && !platform(p.truncate()) && clear(hung)).then_some((
            off.abs(),
            side < 0.0,
            *p,
        ))
    });
    let order = |a: &(f32, bool, Vec3)| (a.1 && !sign.pole, a.0);
    let pole = near.min_by(|a, b| order(a).partial_cmp(&order(b)).expect("finite"));
    if let Some((_, beyond, p)) = pole {
        // A pole on the right has the track on the left.
        let mount = Mount::Pole { left: !beyond };
        return Some((p.truncate().extend(at.z), mount));
    }

    // The sign is hard to see just past a pole.
    let hidden = |p: Vec2| {
        poles.iter().any(|q| {
            let d = p - q.truncate();
            (-0.5..6.0).contains(&d.dot(along)) && d.dot(right).abs() < 0.6
        })
    };
    let beside = |k: f32| {
        let tracks = s.streets.tracks(at.truncate() + right * (k * 5.0), 2.5);
        tracks.iter().any(|t| (t.point.z - at.z).abs() < 4.0)
    };
    let first = if sign.commuter && beside(1.0) && !beside(-1.0) {
        -1.0
    } else {
        1.0
    };
    let on = s.streets.tracks(at.truncate(), 1.0);
    let on = on.first().map(|t| &s.input.rails.edges[t.edge.ix()]);
    let (bridge, slab) = on.map_or((false, false), |e| (e.bridge, e.in_street));
    let shifts = [0.0, -2.0, 2.0, -4.0, 4.0, -SHIFT, SHIFT];
    let spots = |walk: bool, deck: bool| {
        let sides: &[f32] = if deck {
            &[2.28, 2.4, 2.6]
        } else if walk {
            &[2.4, 2.8, 3.2, 3.6, 4.0, 4.6, 5.2, 6.0, 7.0]
        } else if sign.commuter {
            &[3.0, 3.2, 2.8, 2.6, 3.6, 4.0, 4.4]
        } else {
            &[2.3, 2.1, 2.6, 2.9, 3.3, 3.8, 4.4]
        };
        [first, -first].into_iter().flat_map(move |k| {
            let shifts = shifts.into_iter();
            shifts.flat_map(move |off| sides.iter().map(move |side| (off, k * side)))
        })
    };
    let find = |walk: bool| {
        spots(walk, false).find_map(|(off, side)| {
            let p = at.truncate() + along * off + right * side;
            let (z, kind) = ground(p)?;
            let open = match kind {
                Ground::Ballast | Ground::Land(_) | Ground::Shoulder | Ground::Median { .. } => {
                    !walk
                }
                Ground::Sidewalk | Ground::Paving => walk,
                Ground::TrackSlab => slab && !walk,
                _ => false,
            };
            let street = s.streets.nearest(p, 30.0, |_| true);
            let street = street.is_some_and(|h| h.curb() < half + 0.2 && (h.z - z).abs() < 3.0);
            (open && !street && !platform(p) && clear(p) && !hidden(p)).then_some(p.extend(z))
        })
    };
    // Outside of the parapet, which holds the post.
    let deck = || {
        spots(false, true).find_map(|(off, side)| {
            let p = at.truncate() + along * off + right * side;
            (bridge && !platform(p) && clear(p) && !hidden(p)).then_some(p.extend(at.z - DECK))
        })
    };
    find(false)
        .or_else(deck)
        .map(|p| (p, Mount::Post))
        .or_else(|| find(true).map(|p| (p, Mount::Walk)))
}
