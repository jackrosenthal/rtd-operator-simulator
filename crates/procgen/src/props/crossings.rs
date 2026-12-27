//! Grade crossing gates, and the overhead wires of the electric lines.

use glam::{Quat, Vec2, Vec3};
use rtd_core::world::{PropKind, RailKind};
use rtd_render::Transform;
use rtd_world::Overhead;

use super::items::{CONTACT, Item, REACH, galvanized};
use super::{CrossingGate, Site, rail_limits};
use crate::buildings::skyway::decks;
use crate::kit::{Builder, Color, Skin, rgb};
use crate::stations::{self, freeride};
use crate::structures::BEAM;

const COPPER: Color = rgb(0x3b3531);

pub(super) fn gate(s: &mut Site, at: Vec3, heading: f32) {
    let q = at.truncate();
    // The gate stands to the right of the traffic that it faces.
    let facing = Vec2::from_angle(heading);
    let toward = -facing.perp();
    let road = s.streets.across(q, toward, 25.0);
    let reach = road.map_or(5.0, |r| {
        let oneway = {
            let lanes = &s.input.roads.edges[r.edge.ix()].lanes;
            lanes.iter().all(|l| l.forward) || lanes.iter().all(|l| !l.forward)
        };
        r.distance + if oneway { r.half - 0.6 } else { -0.4 }
    });
    s.add(Item::GateMast, at, heading);
    s.add(Item::GateFlashers, at, heading);
    let flashers = [0, 1].map(|side| {
        let i = s.add(Item::Flasher(side), at, heading);
        s.out.instances[i].visible = false;
        vec![i]
    });
    let down = Quat::from_rotation_z(toward.y.atan2(toward.x));
    let up = down * Quat::from_rotation_y(-1.48);
    let halves = (reach.clamp(3.0, 11.0) * 2.0) as u8;
    let pivot = at + facing.extend(0.0) * 0.28 + Vec3::Z * 1.15;
    let arm = s.add_turned(Item::GateArm(halves), pivot, up);
    s.out.gates.push(CrossingGate {
        edge: road.map(|r| r.edge),
        arm,
        down,
        up,
        flashers,
    });
}

/// Poles every span along the tile's electrified track, and the wires.
/// Returns the feet of the poles.
pub(super) fn catenary(s: &mut Site) -> Vec<Vec3> {
    const SPAN: f32 = 42.0;
    let mapped: Vec<Vec2> = s
        .input
        .tile
        .props
        .iter()
        .filter(|p| matches!(p.kind, PropKind::CatenaryPole))
        .map(|p| Vec2::new(p.pos[0], p.pos[1]))
        .filter(|&p| !freeride::replaces_mast(p))
        .chain(freeride::masts(s))
        .collect();
    let mut poles: Vec<(Vec3, bool)> = Vec::new();
    for &p in &mapped {
        let track = s.streets.tracks(p, 7.0);
        let z = track
            .first()
            .map_or_else(|| s.input.tile.terrain[0], |t| t.point.z);
        poles.push((
            p.extend(s.ground(p, z)),
            track
                .first()
                .is_some_and(|t| t.kind == RailKind::CommuterRail),
        ));
    }
    for p in rail_limits::poles(s) {
        poles.retain(|q| q.0.distance(p) > 6.0);
        poles.push((p, false));
    }
    let decks = decks(s.input.roads, s.origin, 512.0);
    let rails = s.input.rails;
    let overhead = Overhead::new(rails);
    for &r in &s.input.tile.rails {
        let e = &rails.edges[r.ix()];
        if !e.electrified || e.tunnel && !overhead.through(r) || e.points.len() < 2 {
            continue;
        }
        let points: Vec<Vec3> = e.points.iter().map(|&p| Vec3::from(p)).collect();
        let mut lengths = vec![0.0];
        for w in points.windows(2) {
            lengths.push(lengths[lengths.len() - 1] + w[0].distance(w[1]));
        }
        let total = lengths[lengths.len() - 1];
        let at = |d: f32| {
            let i = lengths
                .partition_point(|&l| l <= d)
                .clamp(1, points.len() - 1);
            let t = (d - lengths[i - 1]) / (lengths[i] - lengths[i - 1]).max(1e-3);
            let dir = (points[i] - points[i - 1]).normalize_or(Vec3::X);
            (points[i - 1].lerp(points[i], t.clamp(0.0, 1.0)), dir)
        };
        if e.tunnel {
            hung(s, &overhead, e.kind, total, at);
            continue;
        }
        // Add poles where none are mapped.
        let n = (total / SPAN).round() as usize;
        for k in 0..n {
            let (p, dir) = at((k as f32 + 0.5) * total / n as f32);
            if poles.iter().any(|q| q.0.distance(p) < SPAN * 0.75) {
                continue;
            }
            let side = dir.truncate().perp().normalize_or(Vec2::Y);
            let beside = |d: f32| {
                s.streets
                    .tracks(p.truncate() + side * d, 1.4)
                    .iter()
                    .any(|t| t.edge != r)
            };
            // Between the tracks when there are two, or else outside.
            let shift = if beside(4.5) {
                2.25
            } else if beside(-4.5) {
                -2.25
            } else {
                2.9
            };
            // Tracks which run together leave less room between them.
            let room = match e.kind {
                RailKind::CommuterRail => 1.8,
                _ => 1.5,
            };
            let spots = [shift, 2.9, -2.9].map(|d| p.truncate() + side * d);
            let free = |q: &Vec2| {
                let near = s.streets.tracks(*q, room);
                !near.iter().any(|t| (t.point.z - p.z).abs() < 4.0)
            };
            let Some(q) = spots.into_iter().find(free) else {
                continue;
            };
            let street = s.streets.nearest(q, 4.0, |_| true);
            if street.is_some_and(|h| h.curb() < 0.3) {
                continue;
            }
            let z = s.ground(q, p.z);
            poles.push((q.extend(z), e.kind == RailKind::CommuterRail));
        }
        wires(s, &decks, &overhead, e.kind, total, at, &poles);
    }
    let mut stood = Vec::new();
    for (p, commuter) in poles {
        let p = stations::street(p);
        let foot = p.truncate();
        let foot = s.ramps.iter().fold(foot, |q, r| r.clear(q));
        let foot = s.roofs.iter().fold(foot, |q, r| r.clear(q));
        let p = foot.extend(p.z);
        let tracks = s.streets.tracks(p.truncate(), 6.5);
        let heading = tracks.first().map_or(0.0, |t| {
            let d = t.point.truncate() - p.truncate();
            d.y.atan2(d.x)
        });
        stood.push(p);
        let white = freeride::platforms(p.truncate());
        s.add(Item::Mast { commuter, white }, p, heading);
        let mut arms: Vec<Vec2> = Vec::new();
        for t in &tracks {
            let d = t.point.truncate() - p.truncate();
            let len = d.length();
            if !(1.2..5.2).contains(&len) || arms.iter().any(|a| a.dot(d.normalize()) > 0.5) {
                continue;
            }
            arms.push(d.normalize());
            let z = t.point.z + overhead.height(t.point, t.kind) - CONTACT;
            let mut turn = Transform::heading(p.with_z(z).as_dvec3(), d.y.atan2(d.x));
            turn.scale.x = len / REACH;
            let i = s.add(Item::CatenaryArm, p, 0.0);
            s.out.instances[i].transform = turn;
        }
    }
    stood
}

/// Contact wire, and the messenger that sags between supports.  Both stay
/// below footbridges.
fn wires(
    s: &mut Site,
    decks: &[[Vec3; 2]],
    overhead: &Overhead,
    kind: RailKind,
    total: f32,
    at: impl Fn(f32) -> (Vec3, Vec3),
    poles: &[(Vec3, bool)],
) {
    let steps = (total / 6.0).ceil().max(1.0) as usize;
    let copper = |r: f32| s.lib.palette.wire(COPPER, r);
    let (cable, dropper) = (copper(0.011), copper(0.005));
    let mut path = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let d = total * i as f32 / steps as f32;
        let (p, _) = at(d);
        let near = poles
            .iter()
            .map(|q| q.0.truncate().distance(p.truncate()))
            .fold(28.0, f32::min);
        // A parabola between supports, about 21 m from each at the middle.
        let x = (near / 21.0).min(1.0);
        let sag = 0.75 * (1.0 - (1.0 - x) * (1.0 - x));
        // The messenger ends at the head wall of a tunnel.
        let high = (1.42 - sag) * (1.0 - 0.6 * overhead.lowered(p));
        path.push((s.local(p), overhead.height(p, kind), high));
    }
    // Room above the rail, near enough that a span between two points clears
    // the whole deck.
    let room = |p: Vec3| {
        decks
            .iter()
            .filter(|[a, _]| a.truncate().distance(p.truncate()) < 9.0)
            .map(|[a, b]| a.z.min(b.z) - p.z - BEAM - 0.05)
            .filter(|&h| h > 4.0)
            .fold(f32::MAX, f32::min)
    };
    let (contact, messenger): (Vec<Vec3>, Vec<Vec3>) = path
        .iter()
        .map(|&(p, low, high)| {
            let room = room(p);
            let up = |z: f32| p + Vec3::Z * z;
            (up(low.min(room - 0.05)), up((low + high).min(room)))
        })
        .unzip();
    for (b, sides) in [(&mut s.near, 4), (&mut s.far, 3)] {
        b.pipe(cable, &contact, 0.011, sides);
        b.pipe(cable, &messenger, 0.011, sides);
    }
    for i in (1..steps).step_by(2) {
        s.near
            .tube(dropper, contact[i], messenger[i], 0.005, 0.005, 3, false);
    }
}

/// Contact wire on short supports below the ceiling of a tunnel.
fn hung(
    s: &mut Site,
    overhead: &Overhead,
    kind: RailKind,
    total: f32,
    at: impl Fn(f32) -> (Vec3, Vec3),
) {
    /// Meters above the rail, inside the ceiling of most tunnels.
    const TOP: f32 = 5.7;
    /// The same below ground which lies close above.
    const LOW: f32 = 4.7;
    let steps = (total / 6.0).ceil().max(1.0) as usize;
    let mut wire = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let (p, _) = at(total * i as f32 / steps as f32);
        let low = overhead.height(p, kind);
        let foot = s.local(p);
        wire.push(foot + Vec3::Z * low);
        if i % 2 == 0 {
            continue;
        }
        let above = s
            .input
            .surface
            .at(p.truncate().as_dvec2(), f64::from(p.z) + 20.0, 0.0)
            .map(|h| h.z as f32 - p.z)
            .filter(|h| *h > 3.0);
        let top = above.map_or(LOW, |h| (h - 0.3).min(TOP)).max(low + 0.2);
        let up = |z: f32| foot + Vec3::Z * z;
        let brown = s.lib.palette.painted(rgb(0x7a4a3a));
        for (b, sides) in [(&mut s.near, 8), (&mut s.far, 3)] {
            b.tube(galvanized(), up(low), up(top), 0.02, 0.02, sides, false);
            b.tube(
                brown,
                up(low + 0.12),
                up(low + 0.3),
                0.05,
                0.05,
                sides,
                true,
            );
        }
    }
    // Skins from `wire` take no shadow and no lamps.
    let copper = s.lib.palette.painted(COPPER);
    for (b, sides) in [(&mut s.near, 4), (&mut s.far, 3)] {
        b.pipe(copper, &wire, 0.011, sides);
    }
}

/// Wire hanging between two supports.
pub(super) fn hang(b: &mut Builder, s: Skin, a: Vec3, z: Vec3, sag: f32, r: f32, n: usize) {
    let path: Vec<Vec3> = (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            a.lerp(z, t) - Vec3::Z * sag * 4.0 * t * (1.0 - t)
        })
        .collect();
    b.pipe(s, &path, r, 3);
}
