//! Halls with level floors: walls with doors, roofs at several heights,
//! columns, and lamps.  Plans are in world meters, and heights count from the
//! floor.

use std::borrow::Cow;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::garages::Garage;
use rtd_core::geo::TileId;
use rtd_render::{Light, Surface, kelvin};
use rtd_world::Obstacle;

use crate::facades::Detail;
use crate::kit::{
    Builder, Color, Frame, Skin, area, contains, polygon, rgb, ring as points, segment, skip,
};
use crate::palette::{Font, Glass, Lamp, Palette, Text};
use crate::props::Site;
use crate::roofs::{self, Flat};
use crate::stations::{dim, solid};

/// Part of a hall below one level of the roof.
#[derive(Clone)]
pub(super) struct Block {
    /// Counterclockwise.  Neighbors share whole edges.
    pub ring: Cow<'static, [[f32; 2]]>,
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
    /// Whether a hood of sloped glass juts out above.
    pub hood: bool,
    pub arched: bool,
}

pub(super) struct Hall {
    /// Elevation.
    pub floor: f32,
    pub blocks: Vec<Block>,
    pub wall: Skin,
    pub inner: Skin,
    pub ceiling: Color,
    pub trim: Color,
    /// Meters between the ribs of the outer walls.
    pub ribs: f32,
    pub doors: Vec<Door>,
    pub columns: Vec<Vec2>,
    /// Painted around the columns above the buses' windows.
    pub stripe: Option<Color>,
    /// Whether yellow cones guard the columns.
    pub cones: bool,
    /// Counterclockwise corners.
    pub skylights: Vec<[Vec2; 4]>,
}

/// Thickness of the outer walls.
const WALL: f32 = 0.3;
/// Half the width of a column.
pub(super) const POST: f32 = 0.22;
/// Height of the parapets.
const RISE: f32 = 0.45;
/// Share of the sky which walls and ceilings see.
pub(super) const SKY: u8 = 48;

/// The tile which draws a garage.
pub(super) fn home(g: &Garage) -> TileId {
    TileId::containing(g.hall.iter().sum::<DVec2>() / g.hall.len() as f64)
}

/// Share of the sky which a garage's floor at `p` sees.
pub(super) fn sky(g: &Garage, p: Vec3) -> Option<u8> {
    /// Longer than any hall.
    const FAR: f32 = 330.0;
    let q = p.truncate();
    let near = q.distance(g.hall.first()?.as_vec2()) < FAR;
    let inside = near && p.z < g.floor as f32 + 6.0 && g.indoors(q.as_dvec2());
    inside.then(|| {
        let door = |[a, e]: &[DVec2; 2]| segment(q, a.as_vec2(), e.as_vec2()).0;
        let deep = g.doors.iter().map(door).fold(f32::MAX, f32::min);
        dim(deep, SKY.into())
    })
}

/// A floor plan at any angle: meters along two walls from a corner.
pub(super) struct Place {
    pub frame: Frame,
}

impl Place {
    /// `corner` relative to the origin of the tile.
    pub fn new(corner: Vec3, heading: f32) -> Self {
        Self {
            frame: Frame::ground(corner, heading),
        }
    }

    pub fn at(&self, [x, y]: [f32; 2], v: f32) -> Vec3 {
        self.frame.at(x, y, v)
    }

    /// Box over west, south, east, and north edges.
    pub fn cuboid(&self, b: &mut Builder, s: impl Into<Skin>, r: [f32; 4], v: [f32; 2]) {
        // Courses of blocks run level only along a wall's frame.
        let [from, to] = [r[0], r[2]].map(|x| self.at([x, r[1]], 0.0));
        let f = Frame::wall(from, to);
        b.bar(s, &f, 0.0, r[2] - r[0], v[0], v[1], r[1] - r[3], 0.0, 0);
    }

    /// Paint or steel on the floor.
    pub fn sheet(&self, b: &mut Builder, s: impl Into<Skin>, r: [f32; 4], v: f32) {
        b.rect(s, &self.frame, r[0], r[2], r[1], r[3], v);
    }

    /// The same floor from `a`, with the first axis toward `e`, and the distance.
    pub fn along(&self, [a, e]: [[f32; 2]; 2]) -> (Self, f32) {
        let (a, e) = (self.at(a, 0.0), self.at(e, 0.0));
        let d = (e - a).truncate();
        (Self::new(a, d.to_angle()), d.length())
    }

    pub fn line(&self, b: &mut Builder, s: Skin, line: [[f32; 2]; 2], wide: f32, v: f32) {
        let (place, long) = self.along(line);
        place.sheet(b, s, [0.0, -wide / 2.0, long, wide / 2.0], v);
    }

    pub fn wall(&self, b: &mut Builder, s: Skin, line: [[f32; 2]; 2], wide: f32, top: f32) {
        let (place, long) = self.along(line);
        place.cuboid(b, s, [0.0, -wide / 2.0, long, wide / 2.0], [0.0, top]);
    }

    pub fn outline(&self, b: &mut Builder, s: Skin, [x0, y0, x1, y1]: [f32; 4], wide: f32) {
        let r = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
        for i in 0..4 {
            self.line(b, s, [r[i], r[(i + 1) % 4]], wide, 0.012);
        }
    }
}

impl Hall {
    pub fn block(&self, p: Vec2) -> Option<&Block> {
        self.blocks.iter().find(|b| contains(&points(&b.ring), p))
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

    /// The walls, the columns, the closed doors, and lines `inside`.
    pub fn solids(&self, inside: &[[Vec2; 2]]) -> Vec<Obstacle> {
        let z = [self.floor - 1.0, self.floor + 6.0];
        let shut = self.doors.iter().filter(|d| d.leaf == Leaf::Shut);
        let lines = self.walls().into_iter().chain(shut.map(|d| d.jambs));
        let lines = lines.chain(inside.iter().copied());
        let columns = self.columns.iter().map(|q| solid(*q, *q, POST, z));
        lines
            .map(|[a, e]| solid(a, e, 0.1, z))
            .chain(columns)
            .collect()
    }

    /// Edges of the blocks, each with the block behind.
    fn edges(&self) -> Vec<(Vec2, Vec2, Option<&Block>)> {
        let all = self.blocks.iter().flat_map(|b| {
            let r = points(&b.ring);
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
        for block in &self.blocks {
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
                                b.rect(self.inner, &f.flipped(), -len, 0.0, v[0], v[1], 0.0);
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
                if self.cones {
                    b.tube(bumper, c, c + Vec3::Z * 1.0, 0.46, 0.32, 8, false);
                }
                if let Some(color) = self.stripe {
                    let [low, high] = [4.0, 4.6].map(|v| Vec3::Z * v);
                    let wide = half * 1.03;
                    b.cuboid(p.painted(color), c - wide + low, c + wide + high);
                }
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
                b.rect(self.inner, &f.flipped(), -u1, -u0, v[0], v[1], WALL);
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
            if door.arched {
                arch(b, f, [from, to], door.height, [self.wall, self.inner]);
            }
            door.draw(b, p, f, [from, to], trim, fine);
        }
    }

    fn roof(&self, b: &mut Builder, p: &Palette, block: &Block, s: Vec2, base: f32, fine: bool) {
        let ring: Vec<Vec2> = block.ring.iter().map(|q| Vec2::from(*q) - s).collect();
        debug_assert!(area(&ring) > 0.0);
        let mut poly = polygon(&ring);
        for r in &self.skylights {
            if !contains(&points(&block.ring), r[0].midpoint(r[2])) {
                continue;
            }
            // Clockwise, so that the edges face into the opening.
            let hole = [r[3], r[2], r[1], r[0]].map(|q| q - s);
            let (low, high) = (base + block.ceiling, base + block.top - RISE);
            b.shaded(110, |b| {
                b.band(p.painted(rgb(0xeceae2)), &hole, low, high);
            });
            let mut pane = hole.map(|q| q.extend(base + block.top));
            pane.reverse();
            b.quad(p.fabric, pane);
            poly.holes.push(hole.map(|q| q.to_array()).to_vec());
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
            let dark = Skin::new(Surface::ConcreteWall.into(), self.ceiling);
            b.floor(dark, &poly, base + block.ceiling, false);
        });
    }

    /// Stems of the concrete tees which carry the roof, from the line `a` to `e`,
    /// `long` meters to the left.
    pub fn tees(&self, b: &mut Builder, origin: Vec3, [a, e]: [Vec2; 2], long: f32) {
        const PITCH: f32 = 1.5;
        let stem = Skin::new(Surface::ConcreteWall.into(), self.ceiling);
        let d = (e - a).normalize_or(Vec2::X);
        let angle = d.perp().to_angle();
        let n = (a.distance(e) / PITCH) as i32;
        for i in 0..n {
            let q = a + d * (PITCH * (i as f32 + 0.5));
            let top = self.ceiling(q + d.perp() * long / 2.0);
            let f = Frame::ground(q.extend(self.floor + top) - origin, angle);
            b.bar(stem, &f, 0.0, long, -0.09, 0.09, -0.5, 0.0, skip::FRONT);
        }
    }

    /// Pipe or round duct along a line, the middle `drop` meters below the
    /// ceiling.
    pub fn pipe(&self, b: &mut Builder, s: Skin, origin: Vec3, line: [Vec2; 2], drop: f32, r: f32) {
        let z = self.floor + self.ceiling(line[0].midpoint(line[1])) - drop;
        let [a, e] = line.map(|q| q.extend(z) - origin);
        b.tube(s, a, e, r, r, if r > 0.09 { 10 } else { 5 }, false);
    }

    /// Signs with the number at both ends of each lane in the hall.
    pub fn lanes(
        &self,
        b: &mut Builder,
        p: &Palette,
        origin: Vec3,
        plan: &Garage,
        sign: [Color; 2],
    ) {
        let plate = p.painted(sign[0]);
        let text = Text::new(Font::Sans, 0.3, sign[1]);
        let base = self.floor - origin.z;
        for row in &plan.rows {
            let along = row.along.as_vec2();
            for lane in row.lanes[0]..=row.lanes[1] {
                let ends = [row.spot(lane, 0), row.spot(lane, row.spots - 1)];
                let [Some(first), Some(last)] = ends else {
                    continue;
                };
                if !plan.indoors(first.front) {
                    continue;
                }
                let front = first.front.as_vec2() - origin.truncate();
                let rear = last.front.as_vec2() - along * row.length as f32 - origin.truncate();
                for (q, way) in [(front, along), (rear, -along)] {
                    let q = (q + way * 0.4).extend(base + 4.3);
                    let f = Frame::facing(q, way.to_angle());
                    b.bar(plate, &f, -0.3, 0.3, -0.12, 0.42, -0.02, 0.02, 0);
                    p.label(b, &f.moved(0.0, 0.0, 0.025), &lane.to_string(), &text);
                }
            }
        }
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
        if self.hood {
            hood(b, p, f, [u0, u1], h, trim);
        }
        if fine {
            for u in [u0 - 0.5, u1 + 0.5] {
                let yellow = p.painted(rgb(0xd8b638));
                let depth = if self.hood { 0.9 } else { 0.6 };
                b.tube(
                    yellow,
                    f.at(u, -0.6, depth),
                    f.at(u, 1.15, depth),
                    0.42,
                    0.13,
                    4,
                    true,
                );
            }
        }
    }
}

/// Fills the corners of a door below the lintel down to an arch, with the skins
/// outside and inside.
fn arch(b: &mut Builder, f: &Frame, [u0, u1]: [f32; 2], h: f32, [wall, inner]: [Skin; 2]) {
    const RISE: f32 = 0.9;
    const PARTS: i32 = 10;
    let half = (u1 - u0) / 2.0;
    let edge = |i: i32| {
        let t = i as f32 / PARTS as f32 * 2.0 - 1.0;
        (u0 + half * (1.0 + t), h - RISE * t * t)
    };
    for i in 0..PARTS {
        let [(a, v), (e, w)] = [edge(i), edge(i + 1)];
        let face = |d: f32| [f.at(a, v, d), f.at(e, w, d), f.at(e, h, d), f.at(a, h, d)];
        b.quad(wall, face(0.0));
        let [p, q, r, s] = face(-WALL);
        b.shaded(SKY, |b| b.quad(inner, [q, p, s, r]));
        b.quad(wall, [p, q, f.at(e, w, 0.0), f.at(a, v, 0.0)]);
    }
}

/// Sloped glass over a concrete soffit.
fn hood(b: &mut Builder, p: &Palette, f: &Frame, [u0, u1]: [f32; 2], h: f32, trim: Skin) {
    const DEPTH: f32 = 1.05;
    let [u0, u1] = [u0 - 0.85, u1 + 0.85];
    let [low, foot, top] = [h + 0.2, h + 0.6, h + 1.7];
    b.bar(trim, f, u0, u1, low, foot, 0.0, DEPTH, skip::BACK);
    let glass = p.glass(Glass::Office);
    let [a, e] = [u0 + 0.5, u1 - 0.5];
    b.quad(
        glass,
        [
            f.at(u0, foot, DEPTH),
            f.at(u1, foot, DEPTH),
            f.at(e, top, 0.25),
            f.at(a, top, 0.25),
        ],
    );
    b.quad(
        glass,
        [
            f.at(u0, foot, 0.0),
            f.at(u0, foot, DEPTH),
            f.at(a, top, 0.25),
            f.at(a, top, 0.0),
        ],
    );
    b.quad(
        glass,
        [
            f.at(u1, foot, DEPTH),
            f.at(u1, foot, 0.0),
            f.at(e, top, 0.0),
            f.at(e, top, 0.25),
        ],
    );
    b.bar(
        trim,
        f,
        a - 0.08,
        e + 0.08,
        top,
        top + 0.1,
        0.0,
        0.3,
        skip::BACK,
    );
    let steel = p.painted(rgb(0x5b5750));
    for i in 0..=3 {
        let t = i as f32 / 3.0;
        let (from, to) = (u0 + (u1 - u0) * t, a + (e - a) * t);
        let (from, to) = (f.at(from, foot, DEPTH), f.at(to, top, 0.25));
        b.tube(steel, from, to, 0.04, 0.04, 6, false);
    }
}
