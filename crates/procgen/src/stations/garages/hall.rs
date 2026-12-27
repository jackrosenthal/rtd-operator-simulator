//! Halls with level floors: walls with doors, roofs at several heights,
//! columns, and lamps.  Plans are in world meters, and heights count from the
//! floor.

use glam::{Vec2, Vec3};
use rtd_render::{Light, Surface, kelvin};

use crate::facades::Detail;
use crate::kit::{
    Builder, Color, Frame, Skin, area, contains, polygon, rgb, ring as points, segment, skip,
};
use crate::palette::{Lamp, Palette};
use crate::props::Site;
use crate::roofs::{self, Flat};

/// Part of a hall below one level of the roof.
pub(super) struct Block {
    /// Counterclockwise.  Neighbors share whole edges.
    pub ring: &'static [[f32; 2]],
    pub top: f32,
    pub ceiling: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Leaf {
    /// Rolled up below the lintel.
    Up,
    Shut,
}

/// Door for buses, in any wall.
#[derive(Clone, Copy)]
pub(super) struct Door {
    pub jambs: [Vec2; 2],
    pub height: f32,
    pub leaf: Leaf,
}

pub(super) struct Hall {
    /// Elevation.
    pub floor: f32,
    pub blocks: &'static [Block],
    pub wall: Skin,
    pub trim: Color,
    /// Meters between the ribs of the outer walls.
    pub ribs: f32,
    pub doors: Vec<Door>,
    pub columns: Vec<Vec2>,
    /// West, south, east, and north edges.
    pub skylights: &'static [[f32; 4]],
}

/// Thickness of the outer walls.
const WALL: f32 = 0.3;
/// Half the width of a column.
pub(super) const POST: f32 = 0.22;
/// Height of the parapets.
const RISE: f32 = 0.45;
/// Share of the sky which walls and ceilings see.
pub(super) const SKY: u8 = 48;

impl Hall {
    pub fn block(&self, p: Vec2) -> Option<&Block> {
        self.blocks.iter().find(|b| contains(&points(b.ring), p))
    }

    pub fn ceiling(&self, p: Vec2) -> f32 {
        self.block(p).map_or(0.0, |b| b.ceiling)
    }

    /// Doors in the wall from `a` to `e`, as places along the wall.
    fn openings(&self, a: Vec2, e: Vec2) -> Vec<([f32; 2], Door)> {
        let d = (e - a).normalize_or(Vec2::X);
        let len = a.distance(e);
        let mut out: Vec<_> = self
            .doors
            .iter()
            .filter(|o| o.jambs.iter().all(|q| segment(*q, a, e).0 < 0.2))
            .map(|o| {
                let [s, t] = o.jambs.map(|q| (q - a).dot(d).clamp(0.0, len));
                ([s.min(t), s.max(t)], *o)
            })
            .collect();
        out.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
        out
    }

    /// Outer walls beside the doors, as lines.
    pub fn walls(&self) -> Vec<[Vec2; 2]> {
        let mut out = Vec::new();
        for (a, e, _) in self.edges().into_iter().filter(|e| e.2.is_none()) {
            let d = (e - a).normalize_or(Vec2::X);
            let mut u = 0.0;
            for ([from, to], _) in self.openings(a, e) {
                out.push([a + d * u, a + d * from]);
                u = to;
            }
            out.push([a + d * u, e]);
        }
        out.retain(|[a, e]| a.distance(*e) > 0.1);
        out
    }

    /// Edges of the blocks, each with the block behind.
    fn edges(&self) -> Vec<(Vec2, Vec2, Option<&Block>)> {
        let all = self.blocks.iter().flat_map(|b| {
            let r = points(b.ring);
            (0..r.len())
                .map(|i| (r[i], r[(i + 1) % r.len()]))
                .collect::<Vec<_>>()
        });
        all.map(|(a, e)| {
            let out = -(e - a).normalize_or(Vec2::X).perp();
            (a, e, self.block(a.midpoint(e) + out * 0.3))
        })
        .collect()
    }

    /// Draws the hall relative to `origin`.
    pub fn draw(&self, b: &mut Builder, p: &Palette, origin: Vec3, fine: bool) {
        let shift = origin.truncate();
        let base = self.floor - origin.z;
        let mut edges = self.edges().into_iter();
        for block in self.blocks {
            for (a, e, behind) in edges.by_ref().take(block.ring.len()) {
                let f = Frame::wall((a - shift).extend(base), (e - shift).extend(base));
                let len = a.distance(e);
                match behind {
                    None => self.outer(b, p, &f, block, self.openings(a, e), len, fine),
                    Some(o) => {
                        if block.top > o.top {
                            b.rect(self.wall, &f, 0.0, len, o.top - RISE, block.top, 0.0);
                        }
                        if block.ceiling > o.ceiling {
                            let v = [o.ceiling, block.ceiling];
                            b.shaded(SKY, |b| {
                                b.rect(self.wall, &f.flipped(), -len, 0.0, v[0], v[1], 0.0);
                            });
                        }
                    }
                }
            }
            self.roof(b, p, block, shift, base, fine);
        }
        let paint = p.painted(rgb(0xd9d6cc));
        let bumper = p.painted(rgb(0xe2b22c));
        for q in &self.columns {
            let top = self.ceiling(*q);
            let c = (*q - shift).extend(base);
            let half = Vec3::new(POST, POST, 0.0);
            b.shaded(SKY, |b| {
                b.cuboid(paint, c - half, c + half + Vec3::Z * top);
                b.cuboid(bumper, c - half * 1.12, c + half * 1.12 + Vec3::Z * 1.2);
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn outer(
        &self,
        b: &mut Builder,
        p: &Palette,
        f: &Frame,
        block: &Block,
        doors: Vec<([f32; 2], Door)>,
        len: f32,
        fine: bool,
    ) {
        /// Deep enough for the lowest ground outside.
        const FOOT: f32 = -2.5;
        let mut piers = Vec::new();
        let mut u = 0.0;
        for ([from, to], door) in &doors {
            piers.push([u, *from, FOOT, block.top]);
            piers.push([*from, *to, door.height, block.top]);
            u = *to;
        }
        piers.push([u, len, FOOT, block.top]);
        for [u0, u1, v0, v1] in piers {
            if u1 - u0 < 0.02 {
                continue;
            }
            let omit = skip::TOP | skip::BACK;
            b.bar(self.wall, f, u0, u1, v0, v1, -WALL, 0.0, omit);
            b.shaded(SKY, |b| {
                let v = [v0.max(0.0), v1.min(block.ceiling)];
                b.rect(self.wall, &f.flipped(), -u1, -u0, v[0], v[1], WALL);
            });
            if !fine {
                continue;
            }
            let n = ((u1 - u0) / self.ribs) as i32;
            let first = (u0 + u1 - self.ribs * (n - 1) as f32) / 2.0;
            for i in 0..n {
                let u = first + self.ribs * i as f32;
                let omit = skip::BACK | skip::CAPS;
                let w = self.ribs * 0.22;
                b.bar(self.wall, f, u - w, u + w, v0, v1 - 0.6, 0.0, 0.05, omit);
            }
        }
        let trim = p.painted(self.trim);
        b.bar(
            trim,
            f,
            0.0,
            len,
            block.top - 0.5,
            block.top + 0.04,
            -WALL - 0.02,
            0.07,
            0,
        );
        for ([from, to], door) in doors {
            door.draw(b, p, f, [from, to], trim, fine);
        }
    }

    fn roof(&self, b: &mut Builder, p: &Palette, block: &Block, s: Vec2, base: f32, fine: bool) {
        let ring: Vec<Vec2> = block.ring.iter().map(|q| Vec2::from(*q) - s).collect();
        debug_assert!(area(&ring) > 0.0);
        let mut poly = polygon(&ring);
        for r in self.skylights {
            let middle = Vec2::new(r[0] + r[2], r[1] + r[3]) / 2.0;
            if !contains(&points(block.ring), middle) {
                continue;
            }
            let [x0, y0, x1, y1] = [r[0] - s.x, r[1] - s.y, r[2] - s.x, r[3] - s.y];
            // Clockwise, so that the edges face into the opening.
            let hole = [[x0, y0], [x0, y1], [x1, y1], [x1, y0]];
            let (low, high) = (base + block.ceiling, base + block.top - RISE);
            b.shaded(110, |b| {
                b.band(p.painted(rgb(0xeceae2)), &hole.map(Vec2::from), low, high);
            });
            let mut pane = hole.map(|q| Vec2::from(q).extend(base + block.top));
            pane.reverse();
            b.quad(p.fabric, pane);
            poly.holes.push(hole.to_vec());
        }
        let deck = Skin::new(Surface::RoofMembrane.into(), rgb(0xe8e0d2));
        let cap = p.painted(self.trim);
        let style = Flat {
            deck,
            parapet: deck,
            cap,
            rise: RISE,
            width: 0.3,
            lip: 0.0,
        };
        let detail = if fine { Detail::Near } else { Detail::Middle };
        roofs::flat(b, &poly, base + block.top, &style, detail);
        b.shaded(SKY, |b| {
            let white = p.painted(rgb(0xdcdad2));
            b.floor(white, &poly, base + block.ceiling, false);
        });
    }

    /// A row of lamps from `a` to `e`, `pitch` meters apart.  Every `share`th
    /// fixture lights the hall.
    pub fn lamps(&self, site: &mut Site, a: Vec2, e: Vec2, pitch: f32, share: usize) {
        let origin = site.origin.as_vec3();
        let p = &site.lib.palette;
        let n = (a.distance(e) / pitch).round().max(1.0) as usize;
        let along = (e - a).normalize_or(Vec2::X);
        for i in 0..=n {
            let q = a.lerp(e, i as f32 / n as f32);
            let ceiling = self.ceiling(q);
            if ceiling == 0.0 {
                continue;
            }
            let z = self.floor + ceiling - 0.6;
            let up = Frame::ground(q.extend(z) - origin, along.to_angle());
            let down = Frame {
                up: -up.up,
                n: -up.n,
                ..up
            };
            for b in [&mut site.near, &mut site.far] {
                b.bar(
                    p.painted(rgb(0xe4e4e0)),
                    &up,
                    -0.7,
                    0.7,
                    -0.16,
                    0.16,
                    0.01,
                    0.08,
                    skip::BACK,
                );
                b.rect(p.lamp(Lamp::Ceiling), &down, -0.66, 0.66, -0.13, 0.13, 0.0);
            }
            if i % share == 0 {
                let height = ceiling - 0.7;
                let at = q.extend(self.floor + height).as_dvec3();
                let light = Light::point(at, kelvin(4000.0), 5200.0, 28.0);
                site.out.always.push(light.in_hall(height));
            }
        }
    }
}

impl Door {
    fn draw(
        &self,
        b: &mut Builder,
        p: &Palette,
        f: &Frame,
        [u0, u1]: [f32; 2],
        trim: Skin,
        fine: bool,
    ) {
        let h = self.height;
        for [a, e] in [[u0 - 0.16, u0], [u1, u1 + 0.16]] {
            b.bar(trim, f, a, e, 0.0, h + 0.16, -0.05, 0.06, skip::BACK);
        }
        b.bar(trim, f, u0, u1, h, h + 0.16, -0.05, 0.06, skip::BACK);
        let leaf = p.painted(rgb(0xcfccc2));
        match self.leaf {
            // The coil hangs behind the lintel.
            Leaf::Up => {
                b.bar(leaf, f, u0, u1, h - 0.35, h, -0.24, -0.2, 0);
                b.shaded(SKY, |b| {
                    b.bar(p.steel, f, u0, u1, h - 0.1, h + 0.75, -1.05, -WALL, 0);
                });
            }
            Leaf::Shut => {
                b.bar(leaf, f, u0, u1, 0.0, h, -0.2, -0.14, 0);
                let glass = p.glass(crate::palette::Glass::Dark);
                b.rect(glass, f, u0 + 0.25, u1 - 0.25, 1.35, 1.95, -0.13);
                b.rect(glass, &f.flipped(), 0.25 - u1, -u0 - 0.25, 1.35, 1.95, 0.21);
                if fine {
                    for v in 1..(h / 0.65) as i32 {
                        let v = v as f32 * 0.65;
                        let gap = p.painted(rgb(0x77756e));
                        b.rect(gap, f, u0, u1, v - 0.01, v + 0.01, -0.12);
                    }
                }
            }
        }
        if fine {
            for u in [u0 - 0.45, u1 + 0.45] {
                b.tube(
                    p.painted(rgb(0xe2b22c)),
                    f.at(u, -0.6, 0.6),
                    f.at(u, 1.1, 0.6),
                    0.09,
                    0.09,
                    10,
                    true,
                );
            }
        }
    }
}
