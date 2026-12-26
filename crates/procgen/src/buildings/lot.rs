//! One building's footprint, walls, and surroundings, ready for a style to
//! draw.

use glam::{DVec3, Vec2, Vec3};
use rtd_core::world::{Building, BuildingKind, Polygon, RoadClass, Roof};
use rtd_render::Surface;

use super::Detail;
use super::district::{District, district};
use crate::kit::{Frame, Rng, Skin, area, centroid, contains, edge_distance, local, ring, tidy};
use crate::palette::PALE_ROOF;
use crate::roofs::{Sides, cover};
use crate::streets::{Hit, Streets};

/// Reach in meters, from a street or a track, of detail that only a close look
/// shows.
const SEEN: f32 = 60.0;

pub struct Wall {
    /// Origin at the left end of the wall, at the building's base.
    pub f: Frame,
    pub len: f32,
    /// Height covered by a neighbor that touches the wall.
    pub party: f32,
    /// Street in front of the wall, when nothing stands between.
    pub street: Option<Hit>,
    /// Highest ground along the wall, above the building's base.
    pub ground: f32,
    /// Lowest ground along the wall, where that is below the base; else 0.
    pub low: f32,
    /// Ground above the base at even steps from the left end to the right.
    pub rise: [f32; 5],
    /// Whether the wall turns toward a street or a track nearby.
    pub seen: bool,
}

impl Wall {
    /// Walls toward backyards and light wells make do with less detail.
    pub fn detail(&self, d: Detail) -> Detail {
        if d == Detail::Near && !self.seen {
            Detail::Middle
        } else {
            d
        }
    }

    /// Ground above the building's base, `u` along the wall.
    pub fn ground_at(&self, u: f32) -> f32 {
        let last = self.rise.len() - 1;
        let k = (u / self.len * last as f32).clamp(0.0, last as f32);
        let i = (k as usize).min(last - 1);
        self.rise[i] + (self.rise[i + 1] - self.rise[i]) * (k - i as f32)
    }

    pub fn faces_street(&self) -> bool {
        self.street.is_some() && self.party < 2.0
    }

    fn out(&self) -> Vec2 {
        self.f.n.truncate()
    }
}

pub struct Lot<'a> {
    pub src: &'a Building,
    pub poly: Polygon,
    pub outer: Vec<Vec2>,
    pub walls: Vec<Wall>,
    /// Index of the wall with the main entrance.
    pub front: usize,
    /// Base elevation in tile space.
    pub base: f32,
    /// Meters from the base to the top of the walls.
    pub height: f32,
    /// Height of a pitched roof above the walls of a building that would
    /// otherwise have a flat one, or 0.
    pub rise: f32,
    pub area: f32,
    pub center: Vec2,
    pub world: Vec2,
    pub district: District,
    /// Name of the street in front.
    pub on: Option<&'a str>,
}

impl<'a> Lot<'a> {
    pub fn kind(&self) -> BuildingKind {
        self.src.kind
    }

    pub fn roof(&self) -> Roof {
        self.src.roof
    }

    pub fn rng(&self, salt: u64) -> Rng {
        let mut r = Rng::at(self.world.x, self.world.y);
        Rng::new(r.bits() ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    /// The surveyed wall color on a surface that suits the color; `s` where
    /// nobody recorded a color.
    pub fn walled(&self, s: Skin) -> Skin {
        let Some(c) = self.src.color else {
            return s;
        };
        let [r, g, b] = c.map(f32::from);
        let warmth = (r - b) / r.max(1.0);
        let masonry = [Surface::BrickRed, Surface::BrickTan, Surface::BrickBrown];
        let was_brick = masonry.iter().any(|m| s.mat == (*m).into());
        let (surface, base) = if warmth > 0.45 && r < 190.0 {
            (Surface::BrickRed, 0x8e5c49)
        } else if warmth > 0.22 && (90.0..170.0).contains(&r) && was_brick {
            (Surface::BrickBrown, 0x75594a)
        } else if warmth > 0.22 && (90.0..215.0).contains(&r) && was_brick {
            (Surface::BrickTan, 0xa88c6d)
        } else if was_brick {
            (Surface::BrickPainted, 0xc9c4ba)
        } else {
            (Surface::Stucco, 0xc0b299)
        };
        let [_, x, y, z] = u32::to_be_bytes(base);
        let tint = |c: f32, base: u8| (c / f32::from(base) * 255.0).clamp(24.0, 255.0) as u8;
        // Mappers often write the pure color name.
        let gray = (r + g + b) / 3.0;
        // Brown brick is never as strong a color as paint.
        let toned = matches!(surface, Surface::BrickBrown | Surface::BrickTan) && warmth > 0.4;
        let calm = |v: f32| v + (gray - v) * if toned { 0.4 } else { 0.2 };
        let tints = [tint(calm(r), x), tint(calm(g), y), tint(calm(b), z), 255];
        Skin::new(surface.into(), tints)
    }

    /// The roof color that photos show, or `s` where nobody measured one.
    /// `pale` is a palette material for roofs.
    pub fn roofed(&self, pale: rtd_render::MaterialId, s: Skin) -> Skin {
        let Some(c) = self.src.roof_color else {
            return s;
        };
        let k = 255.0 / f32::from((PALE_ROOF & 0xff) as u8);
        let [r, g, b] = c.map(|v| (f32::from(v) * k).clamp(24.0, 255.0) as u8);
        Skin::new(pale, [r, g, b, 255])
    }

    pub fn front(&self) -> &Wall {
        &self.walls[self.front]
    }

    pub fn street_sides(&self) -> Sides {
        let walls = self.walls.iter().filter(|w| w.street.is_some());
        walls.map(Wall::out).collect()
    }

    pub fn seen_sides(&self) -> Sides {
        self.walls
            .iter()
            .filter(|w| w.seen)
            .map(Wall::out)
            .collect()
    }

    /// Whether a wall stands by the sidewalk of an arterial.
    pub fn on_main_street(&self) -> bool {
        use RoadClass::{Primary, Secondary, Trunk};
        self.walls.iter().any(|w| {
            w.len > 5.0
                && w.party < 2.0
                && w.street.as_ref().is_some_and(|h| {
                    matches!(h.class, Primary | Secondary | Trunk) && h.curb() < 9.0
                })
        })
    }

    pub fn on_street(&self, name: &str) -> bool {
        self.on.is_some_and(|s| s.contains(name))
    }
}

/// Prepares every building of a tile.  `ground` gives the elevation at a world
/// position.
pub fn lots<'a>(
    buildings: impl Iterator<Item = &'a Building>,
    origin: DVec3,
    streets: &Streets,
    names: &dyn Fn(&Hit) -> Option<&'a str>,
    ground: &dyn Fn(Vec2) -> f32,
) -> Vec<Lot<'a>> {
    let o = origin.truncate().as_vec2();
    let mut out: Vec<Lot> = buildings
        .filter_map(|src| {
            let mut poly = local(&src.footprint, origin);
            let outer = tidy(&ring(&poly.outer), 0.12);
            let size = area(&outer);
            if outer.len() < 3 || size < 3.0 {
                return None;
            }
            poly.outer = outer.iter().map(|p| p.to_array()).collect();
            for h in &mut poly.holes {
                *h = tidy(&ring(h), 0.12).iter().map(|p| p.to_array()).collect();
            }
            poly.holes.retain(|h| h.len() >= 3);
            let center = centroid(&outer);
            let height = src.height.max(2.4);
            let rise = rise(src, &outer, height);
            Some(Lot {
                src,
                poly,
                walls: Vec::new(),
                front: 0,
                base: src.base - origin.z as f32,
                height: height - rise,
                rise,
                area: size,
                center,
                world: center + o,
                district: district(center + o),
                on: None,
                outer,
            })
        })
        .collect();

    // Neighbors on a coarse grid.
    const CELL: f32 = 32.0;
    let key = |p: Vec2| ((p.x / CELL).floor() as i32, (p.y / CELL).floor() as i32);
    let mut near: rustc_hash::FxHashMap<(i32, i32), Vec<usize>> = Default::default();
    for (i, l) in out.iter().enumerate() {
        let lo = key(l.outer.iter().copied().reduce(Vec2::min).unwrap() - 1.0);
        let hi = key(l.outer.iter().copied().reduce(Vec2::max).unwrap() + 1.0);
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                near.entry((x, y)).or_default().push(i);
            }
        }
    }
    let covered = |me: usize, p: Vec2, slack: f32| -> f32 {
        near.get(&key(p))
            .into_iter()
            .flatten()
            .filter(|&&i| i != me && out[i].src.min_height < 1.0)
            .map(|&i| &out[i])
            .filter(|l| contains(&l.outer, p) || edge_distance(&l.outer, p) < slack)
            .map(|l| l.base + l.height)
            .fold(f32::MIN, f32::max)
    };

    let mut walls: Vec<(Vec<Wall>, usize, Option<&str>)> = Vec::with_capacity(out.len());
    for (i, l) in out.iter().enumerate() {
        let mut list = Vec::new();
        let mut best = (f32::MIN, 0, None);
        let rings = std::iter::once(&l.poly.outer).chain(&l.poly.holes);
        for (nth, r) in rings.enumerate() {
            let r = ring(r);
            let outside = nth == 0;
            for k in 0..r.len() {
                let (a, b) = (r[k], r[(k + 1) % r.len()]);
                let len = a.distance(b);
                if len < 0.05 {
                    continue;
                }
                let f = Frame::wall(a.extend(l.base), b.extend(l.base));
                let n = f.n.truncate();
                let party = [0.25, 0.5, 0.75]
                    .map(|t| {
                        // Where maps draw a building twice, the outlines stand
                        // a few centimeters apart.
                        let q = a.lerp(b, t);
                        let close = covered(i, q + n * 0.1, 0.0);
                        close.max(covered(i, q + n * 0.6, 0.4)) - l.base
                    })
                    .into_iter()
                    .fold(f32::MAX, f32::min)
                    .max(0.0);
                let mid = a.lerp(b, 0.5) + o;
                let near = outside.then(|| streets.front(mid, SEEN)).flatten();
                let toward = |to: Vec2| to.dot(n) > -0.2 * to.length();
                let seen = near.is_some_and(|h| toward(h.point - mid))
                    || outside
                        && streets
                            .tracks(mid, SEEN)
                            .iter()
                            .any(|t| toward(t.point.truncate() - mid));
                let street = near
                    .filter(|h| party < 2.0 && h.distance < 45.0)
                    .filter(|h| (h.point - mid).normalize_or_zero().dot(n) > 0.6)
                    .filter(|h| {
                        // Something stands between the wall and the street.
                        let to = h.point - mid;
                        let steps = (h.curb() / 3.0) as i32;
                        !(1..steps).any(|s| {
                            covered(i, mid - o + to * (s as f32 * 3.0 / h.distance), 0.0) > l.base
                        })
                    });
                let rise = [0.0, 0.25, 0.5, 0.75, 1.0]
                    .map(|t| ground(a.lerp(b, t) + o + n * 0.5) - l.src.base);
                // Ramps of bus tunnels dive under the walls of stations.
                let ends = rise[0].min(rise[4]);
                let rise = rise.map(|r| if r < ends - 3.0 { ends } else { r });
                let high = rise.into_iter().fold(0.0, f32::max).min(3.0);
                let low = rise.into_iter().fold(0.0, f32::min).max(-6.0);
                if outside {
                    let score = match &street {
                        Some(h) => {
                            len.min(25.0) * 2.0 - h.curb() - 6.0 * h.class as u8 as f32 + 60.0
                        }
                        None => len.min(20.0) - party * 4.0,
                    };
                    if score > best.0 {
                        best = (score, list.len(), street.as_ref().and_then(names));
                    }
                }
                list.push(Wall {
                    f,
                    len,
                    party,
                    street,
                    ground: high,
                    low,
                    rise,
                    seen,
                });
            }
        }
        walls.push((list, best.1, best.2));
    }
    for (l, (w, front, on)) in out.iter_mut().zip(walls) {
        l.walls = w;
        l.front = front;
        l.on = on;
    }
    out
}

/// Rise of the roof over garden apartments, motels, and small offices.
fn rise(b: &Building, outer: &[Vec2], height: f32) -> f32 {
    use BuildingKind::{Apartments, Civic, Hospital, Hotel, Office, Other, Retail};
    let pitched = matches!(b.roof, Roof::Gabled | Roof::Hipped)
        && matches!(
            b.kind,
            Apartments | Civic | Hospital | Hotel | Office | Other | Retail
        )
        && height < 16.0;
    if !pitched {
        return 0.0;
    }
    let half = cover(outer).map_or(0.0, |r| {
        r.iter().map(|r| r.half.min_element()).fold(0.0, f32::max)
    });
    (half * 0.4).min(height * 0.35)
}

/// Point on the ground plane of a frame, `u` along and `d` out.
pub fn plan(f: &Frame, u: f32, d: f32) -> Vec2 {
    let p: Vec3 = f.at(u, 0.0, d);
    p.truncate()
}
