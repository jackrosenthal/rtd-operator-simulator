//! Trees in sheets of rusted steel on the platform at 18th & California, placed
//! by a photo of May 2025.  `u` runs along the train, and `d` from the yellow
//! strip toward the building.

use std::f32::consts::FRAC_1_SQRT_2;

use glam::{Vec2, Vec3};
use rtd_core::geo::TileId;
use rtd_render::Surface;
use rtd_world::Obstacle;
use rtd_world::surface::TileSurface;

use crate::kit::{Builder, Rng, Skin, edge_distance, rgb};
use crate::props::{Site, plant};
use crate::trees::Species;

const ORIGIN: Vec2 = Vec2::new(845.76, -667.31);
const U: Vec2 = Vec2::splat(FRAC_1_SQRT_2);
const D: Vec2 = Vec2::new(FRAC_1_SQRT_2, -FRAC_1_SQRT_2);

/// Sides of the sheets, the line of the trunks, and half of an opening.
const SIDES: [f32; 2] = [1.79, 3.33];
const TRUNKS: f32 = 2.56;
const OPEN: f32 = 0.35;

/// Ends of a sheet, and the place and height of each tree.
struct Sheet([f32; 2], [[f32; 2]; 3]);

const SHEETS: [Sheet; 2] = [
    Sheet([-27.9, -15.3], [[-27.3, 9.0], [-21.6, 5.4], [-15.9, 8.6]]),
    Sheet([-2.9, 9.7], [[-2.3, 4.6], [3.4, 5.2], [9.1, 4.8]]),
];

fn world(u: f32, d: f32) -> Vec2 {
    ORIGIN + U * u + D * d
}

/// Elevation of the platform.
fn level(surface: &TileSurface, p: Vec2) -> Option<f32> {
    let mut decks = surface.decks.iter();
    let deck = decks.find(|d| d.holds(p.as_dvec2()) || edge_distance(&d.outline, p) < 1.5)?;
    Some(deck.height(p.as_dvec2()) as f32)
}

/// Foot and height of each tree.
fn trees(tile: TileId, surface: &TileSurface) -> Vec<(Vec3, f32)> {
    if TileId::containing(ORIGIN.as_dvec2()) != tile {
        return Vec::new();
    }
    (SHEETS.iter().flat_map(|s| s.1))
        .filter_map(|[u, height]| {
            let p = world(u, TRUNKS);
            Some((p.extend(level(surface, p)?), height))
        })
        .collect()
}

pub(super) fn solids(tile: TileId, surface: &TileSurface) -> Vec<Obstacle> {
    let trunk = |(p, height): (Vec3, f32)| {
        let at = p.truncate();
        super::solid(at, at, height * 0.02, [p.z - 0.5, p.z + height])
    };
    trees(tile, surface).into_iter().map(trunk).collect()
}

/// Moves a lamp between a sheet and the trains.
pub(super) fn clear(p: Vec3) -> Vec3 {
    /// From the yellow strip to a lamp, and the room around the foot.
    const LAMP: f32 = 1.0;
    const ROOM: f32 = 0.3;
    let q = p.truncate() - ORIGIN;
    let (u, d) = (q.dot(U), q.dot(D));
    let within = |[a, z]: [f32; 2], x: f32| (a - ROOM..z + ROOM).contains(&x);
    if within(SIDES, d) && SHEETS.iter().any(|s| within(s.0, u)) {
        world(u, LAMP).extend(p.z)
    } else {
        p
    }
}

pub(super) fn build(s: &mut Site) {
    /// From the platform up to the top of a sheet, and down to the foot of the
    /// sides, which hide the step to the walk.
    const TOP: f32 = 0.018;
    const DEEP: f32 = 0.12;
    let trees = trees(s.input.tile.id, s.input.surface);
    let Some(&(first, _)) = trees.first() else {
        return;
    };
    let steel = Skin::new(Surface::MetalRusty.into(), rgb(0xeef8dd));
    let soil = Skin::new(Surface::Dirt.into(), rgb(0x8a8078));
    let mut b = Builder::new();
    let origin = s.origin.truncate().as_vec2();
    let at = |u: f32, d: f32, z: f32| (world(u, d) - origin).extend(z);
    let across = [SIDES[0], TRUNKS - OPEN, TRUNKS + OPEN, SIDES[1]];
    for Sheet([start, end], trees) in &SHEETS {
        let openings = trees.iter().flat_map(|t| [t[0] - OPEN, t[0] + OPEN]);
        let along: Vec<f32> = std::iter::once(*start)
            .chain(openings)
            .chain([*end])
            .collect();
        for (i, w) in along.windows(2).enumerate() {
            for (k, x) in across.windows(2).enumerate() {
                let open = i % 2 == 1 && k == 1;
                let (skin, z) = if open { (soil, 0.006) } else { (steel, TOP) };
                b.quad(
                    skin,
                    [
                        at(w[0], x[1], z),
                        at(w[1], x[1], z),
                        at(w[1], x[0], z),
                        at(w[0], x[0], z),
                    ],
                );
            }
        }
        let [near, far] = SIDES;
        let ring = [[*start, far], [*end, far], [*end, near], [*start, near]];
        for i in 0..4 {
            let ([u, d], [v, e]) = (ring[i], ring[(i + 1) % 4]);
            b.quad(
                steel,
                [
                    at(u, d, -DEEP),
                    at(v, e, -DEEP),
                    at(v, e, TOP),
                    at(u, d, TOP),
                ],
            );
        }
    }
    // The platform stands a little above the walk, and a sheet lies on both.
    b.drape(|p| {
        let q = p + origin;
        let walk = s.ground(q, first.z);
        level(s.input.surface, q).map_or(walk, |z| z.max(walk)) - s.origin.z as f32
    });
    for out in [&mut s.near, &mut s.far] {
        out.merge(&b, glam::Affine3A::IDENTITY);
    }
    for (p, height) in trees {
        plant(
            s,
            p,
            height,
            0.8,
            Species::Honeylocust,
            &mut Rng::at(p.x, p.y),
        );
    }
}
