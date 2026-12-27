//! Lamps in tunnels.  The structure's mesh draws the fixtures, and a tile's
//! furniture brings their light.

use glam::{DVec2, DVec3, Vec2, Vec3};
use rtd_core::world::{RailEdge, RoadClass, RoadEdge};
use rtd_render::{Light, kelvin};

use crate::kit::Builder;
use crate::paint::GroundMaterials;
use crate::props::{Item, Site, lamp_post};

/// Meters between lamps.
const SPACING: f64 = 11.0;
/// Shorter streets and tracks below a deck get by with daylight.
const DARK: f64 = 30.0;

struct Spot {
    /// On the floor, in the middle.
    at: DVec3,
    dir: DVec2,
}

fn spots(points: &[[f32; 3]]) -> Vec<Spot> {
    let p: Vec<DVec3> = points.iter().map(|p| p.map(f64::from).into()).collect();
    let len: f64 = p.windows(2).map(|w| w[0].distance(w[1])).sum();
    let count = (len / SPACING).round().max(1.0);
    let mut out = Vec::new();
    let (mut run, mut next) = (0.0, len / count / 2.0);
    for w in p.windows(2) {
        let step = w[0].distance(w[1]);
        while next <= run + step && step > 0.0 {
            out.push(Spot {
                at: w[0].lerp(w[1], (next - run) / step),
                dir: (w[1] - w[0]).truncate().normalize_or(DVec2::X),
            });
            next += len / count;
        }
        run += step;
    }
    out
}

fn length(points: &[[f32; 3]]) -> f64 {
    let step = |w: &[[f32; 3]]| Vec3::from(w[0]).distance(Vec3::from(w[1]));
    points.windows(2).map(step).sum::<f32>() as f64
}

/// OpenStreetMap marks few tunnels as lit, but no long street tunnel is dark.
fn road(e: &RoadEdge) -> bool {
    let busy = e.class <= RoadClass::Residential || e.class == RoadClass::Busway;
    e.tunnel && (e.lit || busy && length(&e.points) > DARK)
}

fn rail(e: &RailEdge) -> bool {
    e.tunnel && length(&e.points) > DARK
}

/// Rows of lamps, as meters from the middle.
fn rows(half: f32) -> &'static [f32] {
    if half < 2.5 { &[0.0] } else { &[-0.62, 0.62] }
}

/// Draws the fixtures along a road.  `ceiling` gives the lining's height over
/// the middle of the floor and an offset, and `keep` drops places outside.
pub(crate) fn road_fixtures(
    out: &mut Builder,
    e: &RoadEdge,
    origin: DVec2,
    m: &GroundMaterials,
    ceiling: impl Fn(Vec3, f32) -> f32,
    keep: impl Fn(Vec3) -> bool,
) {
    if !road(e) {
        return;
    }
    let half = e.width() / 2.0;
    for s in spots(&e.points) {
        let floor = (s.at - origin.extend(0.0)).as_vec3();
        if !keep(floor) {
            continue;
        }
        let dir = s.dir.as_vec2();
        for x in rows(half).iter().map(|k| k * half) {
            let at = floor + (dir.perp() * x).extend(ceiling(floor, x) - 0.12);
            fixture(out, at, dir, Vec2::new(0.62, 0.17), m);
        }
    }
}

/// Small lamps along both walls of a rail tunnel, over the walkway.
pub(crate) fn rail_fixtures(
    out: &mut Builder,
    e: &RailEdge,
    origin: DVec2,
    m: &GroundMaterials,
    wall: impl Fn(Vec2, Vec2) -> Option<f32>,
    keep: impl Fn(Vec3) -> bool,
) {
    if !rail(e) {
        return;
    }
    for s in spots(&e.points) {
        let floor = (s.at - origin.extend(0.0)).as_vec3();
        let dir = s.dir.as_vec2();
        if !keep(floor) {
            continue;
        }
        for side in [dir.perp(), -dir.perp()] {
            // Tracks side by side leave a wall on one side only.
            if let Some(x) = wall(floor.truncate(), side) {
                let at = floor + (side * (x - 0.09)).extend(2.9);
                fixture(out, at, dir, Vec2::new(0.6, 0.08), m);
            }
        }
    }
}

/// Housing with a glowing lens below.
fn fixture(out: &mut Builder, at: Vec3, dir: Vec2, half: Vec2, m: &GroundMaterials) {
    let (u, v) = (dir.extend(0.0) * half.x, dir.perp().extend(0.0) * half.y);
    let corner = |a: f32, b: f32, z: f32| at + u * a + v * b + Vec3::Z * z;
    let lens = [
        corner(-1.0, 1.0, -0.06),
        corner(1.0, 1.0, -0.06),
        corner(1.0, -1.0, -0.06),
        corner(-1.0, -1.0, -0.06),
    ];
    out.quad(m.lamp, lens);
    for (a, b, c, d) in [
        (-1.0, -1.0, 1.0, -1.0),
        (1.0, -1.0, 1.0, 1.0),
        (1.0, 1.0, -1.0, 1.0),
        (-1.0, 1.0, -1.0, -1.0),
    ] {
        out.quad(
            m.girder,
            [
                corner(a, b, -0.06),
                corner(c, d, -0.06),
                corner(c, d, 0.12),
                corner(a, b, 0.12),
            ],
        );
    }
}

/// Lights the tunnels which start in a tile.
pub(crate) fn light(s: &mut Site) {
    let color = kelvin(4000.0);
    // A station lights the hall itself.
    let hall = |p: DVec3| crate::stations::lamps(p.truncate().as_vec2());
    let mut lights = Vec::new();
    for &e in &s.input.tile.roads {
        let e = &s.input.roads.edges[e.ix()];
        if road(e) {
            let power = 420.0 + 45.0 * e.width();
            lights.extend(
                spots(&e.points)
                    .into_iter()
                    .filter(|p| !hall(p.at))
                    .map(|p| Light::point(p.at + DVec3::Z * 4.4, color, power, 20.0).in_hall(4.4)),
            );
        }
    }
    for &e in &s.input.tile.rails {
        let e = &s.input.rails.edges[e.ix()];
        if rail(e) {
            // Every other lamp stands for a pair.
            lights.extend(
                spots(&e.points)
                    .into_iter()
                    .step_by(2)
                    .map(|p| Light::point(p.at + DVec3::Z * 3.0, color, 160.0, 16.0).in_hall(3.0)),
            );
        }
    }
    s.out.always.extend(lights);
    approaches(s);
}

/// Tall street lamps outside the mouths of lit tunnels through rock, which let
/// eyes adjust.
fn approaches(s: &mut Site) {
    let roads = s.input.roads;
    let mut found = Vec::new();
    for &ix in &s.input.tile.roads {
        let e = &roads.edges[ix.ix()];
        let rural = !e.sidewalk_left && !e.sidewalk_right && e.class <= RoadClass::Tertiary;
        if !road(e) || !e.lit || !rural || length(&e.points) < 60.0 {
            continue;
        }
        for node in [e.from, e.to] {
            for &o in &roads.nodes[node.ix()].edges {
                let o = &roads.edges[o.ix()];
                if o.tunnel || o.class > RoadClass::Tertiary {
                    continue;
                }
                let mut p: Vec<DVec3> = o.points.iter().map(|p| p.map(f64::from).into()).collect();
                if o.from != node {
                    p.reverse();
                }
                for far in [11.0, 52.0] {
                    let mut run = 0.0;
                    for w in p.windows(2) {
                        let step = w[0].distance(w[1]);
                        if (run..run + step).contains(&far) {
                            let d = (w[1] - w[0]).truncate().normalize_or(DVec2::X);
                            // On the right of drivers who enter.
                            let side = d.perp();
                            let at = w[0].lerp(w[1], (far - run) / step).truncate()
                                + side * (o.width() as f64 / 2.0 + 1.6);
                            let z = w[0].z as f32;
                            found.push((at.as_vec2().extend(z), (-side).to_angle() as f32));
                        }
                        run += step;
                    }
                }
            }
        }
    }
    for (at, heading) in found {
        let ground = s.stand(at.to_array());
        lamp_post(s, Item::Cobra { tall: true }, ground, heading);
    }
}
