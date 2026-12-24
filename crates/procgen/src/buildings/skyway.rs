//! Covered footbridges and skyways, which surveys outline as buildings that
//! stand on the ground.

use glam::{DVec3, Vec2, Vec3};
use rtd_core::geo;
use rtd_core::world::{BuildingKind, RoadClass, RoadGraph, Roof};
use rtd_render::Surface;

use super::Ctx;
use super::lot::Lot;
use crate::facades::Detail;
use crate::kit::{Builder, Cut, Skin, area, bounding_box, contains, rgb, skip};

/// Widest outline, by twice the area over the perimeter.
const WIDEST: f32 = 9.0;
/// Least height of a deck above the ground which leaves the space below open.
const OPEN: f32 = 3.2;
/// Meters from the highest deck to the roof, at most.
const TALLEST: f32 = 5.0;
const DECK: f32 = 0.4;
/// Bridges which photos show with glass walls, at McCaslin, Arapahoe at
/// Village Center, Lincoln, and Pecos Junction Stations.  The others get open
/// sides.
const GLAZED: [[f64; 2]; 4] = [
    [39.959_0, -105.168_7],
    [39.613_7, -104.896_1],
    [39.546_5, -104.869_3],
    [39.805_2, -105.004_7],
];
/// Bridges which aerial images show without a roof, over I-70 and Santa Fe
/// Drive.
const ROOFLESS: [[f64; 2]; 2] = [[39.754_6, -105.145_3], [39.559_2, -105.030_7]];

fn among(places: &[[f64; 2]], p: Vec2) -> bool {
    places
        .iter()
        .any(|&[lat, lon]| geo::project(lat, lon).distance(p.as_dvec2()) < 80.0)
}

/// Decks of footbridges, in tile space, in pieces up to 2 m long.
pub(crate) fn decks(roads: &RoadGraph, origin: DVec3, reach: f32) -> Vec<[Vec3; 2]> {
    let on_foot = |c| matches!(c, RoadClass::Footway | RoadClass::Cycleway);
    let near =
        |p: Vec2| p.cmpgt(Vec2::splat(-100.0)).all() && p.cmplt(Vec2::splat(reach + 100.0)).all();
    roads
        .edges
        .iter()
        .filter(|e| e.bridge && on_foot(e.class))
        .flat_map(|e| {
            let at = |p: &[f32; 3]| (Vec3::from(*p).as_dvec3() - origin).as_vec3();
            let lines: Vec<[Vec3; 2]> = e
                .points
                .windows(2)
                .map(|w| [at(&w[0]), at(&w[1])])
                .collect();
            lines
        })
        .filter(|[a, _]| near(a.truncate()))
        .flat_map(|[a, b]| {
            let n = (a.distance(b) / 2.0).ceil().max(1.0);
            (0..n as u32).map(move |i| [i, i + 1].map(|i| a.lerp(b, i as f32 / n)))
        })
        .collect()
}

pub(super) struct Skyway {
    /// Space below the decks.
    open: Vec<Cut>,
    /// Meters from the building's base to the eaves, or 0 where another
    /// outline draws the same bridge, or the bridge has no roof.
    top: f32,
    glazed: bool,
}

impl Skyway {
    /// The bridges among a tile's buildings.
    pub fn all(c: &Ctx, lots: &[Lot], decks: &[[Vec3; 2]]) -> Vec<Option<Self>> {
        let mut out: Vec<_> = lots.iter().map(|l| Self::find(c, l, decks)).collect();
        // Surveys outline some bridges twice: the walls, and the roof.
        for i in 0..lots.len() {
            let twin = |j: usize| {
                let higher = (lots[j].height, j) > (lots[i].height, i);
                higher && lots[i].center.distance(lots[j].center) < 6.0
            };
            if out[i].is_some() && (0..lots.len()).any(|j| out[j].is_some() && twin(j)) {
                out[i] = Some(Self {
                    open: Vec::new(),
                    top: 0.0,
                    glazed: false,
                });
            }
        }
        out
    }

    /// The bridge that a building's outline maps, if footbridges run through
    /// most of the outline's length, high above the ground.
    pub fn find(c: &Ctx, l: &Lot, decks: &[[Vec3; 2]]) -> Option<Self> {
        let around: f32 = l.walls.iter().map(|w| w.len).sum();
        let size = area(&l.outer).abs();
        if size < 40.0 || 2.0 * size > WIDEST * around {
            return None;
        }
        let inside: Vec<_> = decks
            .iter()
            .filter(|[a, b]| contains(&l.outer, a.midpoint(*b).truncate()))
            .collect();
        let length: f32 = inside.iter().map(|[a, b]| a.distance(*b)).sum();
        let (_, _, half) = bounding_box(&l.outer);
        let high = inside.iter().map(|p| p[0].z).fold(f32::MIN, f32::max) - l.base;
        // A house beside a tall bridge is far lower than the deck.  Mapped
        // roofs often lack a height.
        let beside = l.height < 0.5 * high && l.kind() != BuildingKind::Shelter;
        if length < 0.7 * half.x || high < OPEN + 0.5 || beside {
            return None;
        }
        let open = inside
            .into_iter()
            .filter(|[a, b]| {
                let p = a.midpoint(*b);
                let world = p.truncate() + c.origin.truncate().as_vec2();
                p.z - (super::terrain(c.tile, world) - c.origin.z as f32) > OPEN
            })
            .map(|&[a, b]| Cut {
                a,
                b,
                half: 2.0 * half.y + 1.0,
                low: -40.0,
                high: -DECK,
            })
            .collect();
        if among(&ROOFLESS, l.world) {
            return Some(Self {
                open: Vec::new(),
                top: 0.0,
                glazed: false,
            });
        }
        Some(Self {
            open,
            top: l.height.min(high + TALLEST).max(high + 2.7),
            glazed: among(&GLAZED, l.world),
        })
    }

    pub fn draw(&self, c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) {
        if self.top == 0.0 {
            return;
        }
        let steel = Skin::new(c.palette.paint, rgb(0x4d5a57));
        let clear = Skin::from(c.palette.clear);
        let roof = Skin::from(Surface::RoofMembrane);
        let from = b.vertex_count();
        let eave = self.top - 0.45;
        for w in &l.walls {
            if self.glazed {
                b.rect(clear, &w.f, 0.0, w.len, 0.0, eave, -0.12);
            }
            b.rect(steel, &w.f, 0.0, w.len, eave, self.top, 0.0);
            let n = (w.len / 3.0).ceil().max(1.0);
            for i in 0..=n as u32 {
                let u = w.len * i as f32 / n;
                let (u0, u1) = ((u - 0.09).max(0.0), (u + 0.09).min(w.len));
                b.bar(steel, &w.f, u0, u1, 0.0, eave, -0.22, -0.04, skip::CAPS);
            }
            if d != Detail::Far {
                let v = self.top - 2.4;
                b.bar(
                    steel,
                    &w.f,
                    0.0,
                    w.len,
                    v,
                    v + 0.1,
                    -0.18,
                    -0.06,
                    skip::ENDS,
                );
            }
        }
        b.floor(roof, &l.poly, l.base + self.top, true);
        b.floor(steel.shaded(1.1), &l.poly, l.base + eave, false);
        b.carve(from, &self.open);
    }
}

/// Arch above a bridge, which surveys outline as a narrow part with a round
/// roof.
pub(super) fn arch(c: &Ctx, b: &mut Builder, l: &Lot, d: Detail) -> bool {
    let (center, axis, half) = bounding_box(&l.outer);
    if l.src.roof != Roof::Dome || area(&l.outer).abs() > 2.4 * half.x {
        return false;
    }
    // The part's middle, where the arch leans.
    let lateral = |t: f32| {
        let n = l.outer.len();
        let side = |i: usize| {
            let [p, q] = [i, i + 1].map(|i| l.outer[i % n] - center);
            let (a, z) = (p.dot(axis), q.dot(axis));
            let s = (t - a) / (z - a);
            (0.0..=1.0)
                .contains(&s)
                .then(|| p.lerp(q, s).dot(axis.perp()))
        };
        let hits: Vec<f32> = (0..n).filter_map(side).collect();
        hits.iter().sum::<f32>() / hits.len().max(1) as f32
    };
    let n = if d == Detail::Far { 10 } else { 28 };
    let path: Vec<Vec3> = (0..=n)
        .map(|i| {
            let s = 2.0 * i as f32 / n as f32 - 1.0;
            let t = s * (half.x - 0.8);
            let rise = (l.height - 0.5 - l.src.min_height) * (1.0 - s * s);
            let p = center + axis * t + axis.perp() * lateral(t);
            p.extend(l.base + l.src.min_height + rise)
        })
        .collect();
    let [r, g, blue] = l.src.color.unwrap_or([150, 80, 70]);
    // Mappers' colors are lighter than the paint in photos.
    let paint = Skin::new(c.palette.paint, [r, g, blue, 255]).shaded(0.6);
    b.pipe(paint, &path, 0.45, if d == Detail::Near { 10 } else { 5 });
    true
}
