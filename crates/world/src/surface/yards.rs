//! Floors of RTD's garages, where the survey shows hills instead of the floor.

use glam::{DVec2, Vec2};
use rtd_core::garages::{Garage, garages};
use rtd_core::geo::TILE_SIZE;
use rtd_core::world::Surface;

use super::lay::{Strip, lay, level};
use super::{Ground, Level, TileSurface};

/// Meters before a door in which the ground meets the floor.
const APRON: f64 = 6.0;

/// Lays level floors in the garages of the tile.
pub(super) fn level_halls(mut s: TileSurface) -> TileSurface {
    let origin = s.id.origin();
    let here: Vec<(&Garage, Vec<Vec2>)> = garages()
        .iter()
        .map(|g| (g, clip(&g.hall, origin)))
        .filter(|(_, ring)| ring.len() > 2)
        .collect();
    if here.is_empty() {
        return s;
    }
    let concrete = Ground::Road(Surface::Concrete);
    for sheets in [&mut s.sheets, &mut s.coarse] {
        let Some(sheet) = sheets.iter_mut().find(|s| s.level == Level::Base) else {
            continue;
        };
        for (g, ring) in &here {
            for &[a, b] in &g.doors {
                let middle = a.midpoint(b) - origin;
                if middle.cmplt(DVec2::ZERO).any() || middle.cmpge(DVec2::splat(TILE_SIZE)).any() {
                    continue;
                }
                let along = (b - a).normalize();
                let wide = a.distance(b);
                let n = wide.ceil() as usize;
                let strip = Strip {
                    cuts: (0..=n)
                        .map(|i| [wide * i as f64 / n as f64, -APRON, 0.0])
                        .collect(),
                    rows: 6,
                    ground: concrete,
                    faces: [false; 2],
                    ends: true,
                };
                let place = |q: DVec2| a - origin + along * q.x + along.perp() * q.y;
                lay(sheet, &place, &strip, &|q, old| {
                    let t = (-q.y / APRON).clamp(0.0, 1.0);
                    g.floor + (old - g.floor) * t * t * (3.0 - 2.0 * t)
                });
            }
            level(sheet, ring, g.floor as f32, concrete);
        }
    }
    let (decks, raised, surveyed) = (s.decks, s.raised, s.surveyed);
    TileSurface {
        decks,
        raised,
        surveyed,
        ..TileSurface::new(s.id, s.sheets, s.coarse)
    }
}

/// The part of a ring on the tile at `origin`, from the tile's corner.
fn clip(ring: &[DVec2], origin: DVec2) -> Vec<Vec2> {
    let mut out: Vec<DVec2> = ring.iter().map(|p| *p - origin).collect();
    for (axis, low) in [
        (DVec2::X, 0.0),
        (DVec2::Y, 0.0),
        (-DVec2::X, -TILE_SIZE),
        (-DVec2::Y, -TILE_SIZE),
    ] {
        let mut kept = Vec::new();
        for (i, &a) in out.iter().enumerate() {
            let b = out[(i + 1) % out.len()];
            let (s, t) = (a.dot(axis) - low, b.dot(axis) - low);
            if s >= 0.0 {
                kept.push(a);
            }
            if s * t < 0.0 {
                let mut p = a.lerp(b, s / (s - t));
                // Exactly on the border.
                p += axis * (low - p.dot(axis));
                kept.push(p);
            }
        }
        out = kept;
    }
    out.into_iter().map(DVec2::as_vec2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ring_across_a_border_splits_between_the_tiles() {
        let area = |r: Vec<Vec2>| -> f32 {
            let next = r.iter().cycle().skip(1);
            r.iter().zip(next).map(|(a, b)| a.perp_dot(*b) / 2.0).sum()
        };
        let ring = [[500.0, 10.0], [530.0, 10.0], [530.0, 30.0], [500.0, 30.0]].map(DVec2::from);
        assert_eq!(area(clip(&ring, DVec2::ZERO)), 240.0);
        assert_eq!(area(clip(&ring, DVec2::new(TILE_SIZE, 0.0))), 360.0);
        assert!(clip(&ring, DVec2::new(0.0, TILE_SIZE)).is_empty());
    }
}
