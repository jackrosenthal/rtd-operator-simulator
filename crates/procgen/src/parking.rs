//! Stall lines in parking lots, beside the aisles, or along the edges of lots
//! too small for an aisle.

use glam::{DVec2, Vec2};
use rtd_core::world::{AreaKind, RoadClass};
use rtd_world::surface::ribbon::xy;
use rtd_world::surface::{Ground, SurfaceBuilder};

use crate::chunks::Chunks;
use crate::drape::{Corner, Drape};
use crate::kit::{contains, edge_distance, ring};
use crate::paint::GroundMaterials;
use crate::{TileInput, glyphs};

const PITCH: f64 = 2.7;
const DEPTH: f64 = 5.2;
const LINE: f64 = 0.1;
const LIFT: f32 = 0.006;

struct Lot {
    outer: Vec<Vec2>,
    lo: Vec2,
    hi: Vec2,
    aisles: bool,
}

pub fn build(
    chunks: &mut Chunks,
    input: &TileInput,
    b: &SurfaceBuilder,
    drape: &Drape,
    m: &GroundMaterials,
) {
    let origin = input.tile.id.origin();
    let o = origin.as_vec2();
    let mut lots: Vec<Lot> = input
        .tile
        .areas
        .iter()
        .filter(|a| a.kind == AreaKind::Parking)
        .map(|a| {
            let outer: Vec<Vec2> = ring(&a.shape.outer).iter().map(|p| *p - o).collect();
            Lot {
                lo: outer.iter().copied().fold(Vec2::MAX, Vec2::min),
                hi: outer.iter().copied().fold(Vec2::MIN, Vec2::max),
                outer,
                aisles: false,
            }
        })
        .collect();
    if lots.is_empty() {
        return;
    }
    let lot_at = |lots: &[Lot], p: Vec2| {
        lots.iter()
            .position(|l| p.cmpge(l.lo).all() && p.cmple(l.hi).all() && contains(&l.outer, p))
    };
    // A line runs from `p` along `d`, where all of the line lies in the lot.
    let mut stripe = |lot: &Lot, p: DVec2, d: DVec2| {
        let q = p + d * DEPTH;
        let own = |p: DVec2| contains(&lot.outer, p.as_vec2());
        if !own(p + d * 0.3) || !own(q) || !own(p.lerp(q, 0.5)) {
            return;
        }
        let n = d.perp() * (LINE / 2.0);
        let mut line = [p - n, q - n, q + n, p + n].map(|p| p.as_vec2());
        glyphs::orient(&mut line);
        let line = line.map(|p| Corner::new(p, p, [1.0, 1.0, 1.0, 0.85]));
        chunks.near(p.as_vec2(), |mesh, _| {
            drape.polygon(mesh, m.white, &line, LIFT, |t| {
                t.ground == Ground::Land(Some(AreaKind::Parking))
            });
        });
    };
    for e in b.edges_within(origin, origin + rtd_core::geo::TILE_SIZE) {
        let e = &b.roads.edges[e.ix()];
        if e.class != RoadClass::ParkingAisle || e.bridge || e.tunnel {
            continue;
        }
        let half = f64::from(e.width()) / 2.0;
        // Turns at the ends stay clear.
        let mut next = 6.0;
        let total: f64 = e
            .points
            .windows(2)
            .map(|w| xy(w[0]).distance(xy(w[1])))
            .sum();
        let mut walked = 0.0;
        for w in e.points.windows(2) {
            let (a, z) = (xy(w[0]) - origin, xy(w[1]) - origin);
            let (len, d) = (a.distance(z), (z - a).normalize_or(DVec2::X));
            while next < (walked + len).min(total - 6.0) {
                let p = a + d * (next - walked);
                if let Some(i) = lot_at(&lots, p.as_vec2()) {
                    lots[i].aisles = true;
                    for side in [d.perp(), -d.perp()] {
                        stripe(&lots[i], p + side * half, side);
                    }
                }
                next += PITCH;
            }
            walked += len;
        }
    }
    for l in lots.iter().filter(|l| !l.aisles) {
        let n = l.outer.len();
        // Room for the stalls and the cars that back out.
        if (l.hi - l.lo).min_element() < 11.0 {
            continue;
        }
        for i in 0..n {
            let (a, z) = (l.outer[i].as_dvec2(), l.outer[(i + 1) % n].as_dvec2());
            let (len, d) = (a.distance(z), (z - a).normalize_or(DVec2::X));
            let count = ((len - 2.0) / PITCH).floor();
            // The lot lies to the left of its counterclockwise outline.
            let inward = d.perp();
            let across = (a.lerp(z, 0.5) + inward * (DEPTH + 5.0)).as_vec2();
            if count < 3.0 || !contains(&l.outer, across) || edge_distance(&l.outer, across) < 3.0 {
                continue;
            }
            let from = (len - count * PITCH) / 2.0;
            for k in 0..=count as usize {
                stripe(l, a + d * (from + k as f64 * PITCH), inward);
            }
        }
    }
}
