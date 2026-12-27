//! Worn concrete and lane lines in the garages.

use glam::{DVec2, Vec2};
use rtd_core::garages::{Garage, Row, garages};
use rtd_core::geo::TILE_SIZE;
use rtd_render::MeshData;

use crate::drape::Drape;
use crate::kit::{polygon, triangulate};
use crate::noise::{Dice, hash};
use crate::paint::GroundMaterials;
use crate::yards::Brush;

/// Years of dirt over the whole floor.
const DIRT: [f32; 4] = [0.25, 0.19, 0.09, 0.5];
/// Share of the paint which buses left on the lines.
const PAINT: f32 = 0.75;
/// From the front of a bus to the middle of the engine, as a share of the length.
const ENGINE: f64 = 0.87;

/// Lays wear and lines over the base sheet of the tile at `origin`.
pub(crate) fn lay(
    drape: &Drape,
    out: &mut MeshData,
    origin: DVec2,
    full: bool,
    m: &GroundMaterials,
) {
    let mut brush = Brush { out, drape };
    for g in garages() {
        let lo = g.hall.iter().fold(DVec2::MAX, |a, p| a.min(*p));
        let hi = g.hall.iter().fold(DVec2::MIN, |a, p| a.max(*p));
        if hi.cmplt(origin).any() || lo.cmpgt(origin + TILE_SIZE).any() {
            continue;
        }
        let ring: Vec<Vec2> = g.hall.iter().map(|p| (p - origin).as_vec2()).collect();
        let (points, corners) = triangulate(&polygon(&ring));
        for t in corners.as_chunks::<3>().0 {
            brush.polygon(m.stain, &t.map(|i| points[i as usize].as_dvec2()), DIRT);
        }
        let rows: Vec<&Row> = g.rows.iter().filter(|r| indoor(g, r)).collect();
        if full {
            for way in &g.ways {
                let way: Vec<DVec2> = way.iter().map(|p| p - origin).collect();
                brush.tires(&way, origin, m, |p| g.indoors(p + origin));
            }
            for r in &rows {
                wear(&mut brush, r, origin, m);
            }
        }
        for r in &rows {
            lines(&mut brush, r, origin, m);
        }
    }
}

fn indoor(g: &Garage, r: &Row) -> bool {
    r.spot(r.lanes[0], 0).is_some_and(|s| g.indoors(s.front))
}

/// Front and rear end of each lane, in tile coordinates.
fn lanes(r: &Row, origin: DVec2) -> impl Iterator<Item = [DVec2; 2]> {
    (r.lanes[0]..=r.lanes[1]).filter_map(move |lane| {
        let [first, last] = [0, r.spots - 1].map(|place| r.spot(lane, place));
        let rear = last?.front - r.along * r.length;
        Some([first?.front - origin, rear - origin])
    })
}

fn wear(brush: &mut Brush, r: &Row, origin: DVec2, m: &GroundMaterials) {
    for [front, rear] in lanes(r, origin) {
        brush.tires(&[rear, front], origin, m, |_| true);
    }
    for s in r.spots() {
        let engine = s.front - s.along * r.length * ENGINE;
        let at = engine.round().as_i64vec2();
        let mut dice = Dice::new(hash(at.x, at.y, 64));
        brush.oil(engine - origin, s.along, &mut dice, m);
    }
}

fn lines(brush: &mut Brush, r: &Row, origin: DVec2, m: &GroundMaterials) {
    let side = r.along.perp();
    // Neighbors share a line, except beside columns.
    let mut drawn: Vec<f64> = Vec::new();
    for [front, rear] in lanes(r, origin) {
        let (a, z) = (rear - r.along * 0.4, front + r.along * 0.4);
        for o in [-0.5, 0.5].map(|k| side * r.width() * k) {
            let across = (front + o).dot(side);
            if drawn.iter().any(|d| (d - across).abs() < 0.05) {
                continue;
            }
            drawn.push(across);
            let h = side * 0.05;
            let line = [a + o - h, z + o - h, z + o + h, a + o + h];
            brush.polygon(m.yellow, &line, [1.0, 1.0, 1.0, PAINT]);
        }
    }
}
