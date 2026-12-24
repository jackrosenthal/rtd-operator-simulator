//! Halls that buses drive through: walls with openings, a roof on columns,
//! and lamps.

use std::ops::Range;

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use crate::kit::{Builder, Frame, Skin, area, contains, edge_distance, polygon, skip};
use crate::palette::{Lamp, Palette};
use crate::props::Site;

pub(super) struct Shell<'a> {
    /// Counterclockwise footprint, relative to the mesh's origin.
    pub ring: &'a [Vec2],
    pub floor: f32,
    /// Underside and top of the roof.
    pub roof: [f32; 2],
    pub wall: Skin,
    /// Grid of columns: direction, spacing along that direction, and spacing
    /// across.
    pub axis: Vec2,
    pub bays: [f32; 2],
    pub round: bool,
    /// A point between lanes, on a line of columns.
    pub post: Vec2,
    /// Share of the sky indoors: at most 50 where walls keep daylight out, and
    /// about 120 where daylight fills the hall.
    pub sky: u8,
    /// Where buses drive, clear of columns.
    pub lane: &'a dyn Fn(Vec2) -> bool,
}

impl Shell<'_> {
    /// Half the width of a column.
    pub fn half(&self) -> f32 {
        if self.round { 0.38 } else { 0.22 }
    }

    /// Least and greatest extent of the footprint along `d`.
    fn reach(&self, d: Vec2) -> [f32; 2] {
        self.ring.iter().fold([f32::MAX, f32::MIN], |m, p| {
            [m[0].min(p.dot(d)), m[1].max(p.dot(d))]
        })
    }

    /// Rows of columns, each with its place across the hall.
    pub fn columns(&self) -> Vec<(f32, Vec<Vec2>)> {
        let across = self.axis.perp();
        let ([x0, x1], [y0, y1]) = (self.reach(self.axis), self.reach(across));
        let mut out = Vec::new();
        let mut y = y0 + (self.post.dot(across) - y0).rem_euclid(self.bays[1]);
        while y < y1 {
            let mut row = Vec::new();
            let mut x = x0 + self.bays[0] / 2.0;
            while x < x1 {
                let q = self.axis * x + across * y;
                x += self.bays[0];
                let free = contains(self.ring, q) && edge_distance(self.ring, q) >= 1.0;
                if free && !(self.lane)(q) {
                    row.push(q);
                }
            }
            out.push((y, row));
            y += self.bays[1];
        }
        out
    }
}

/// Counterclockwise copy of an outline, moved by `-shift`.
pub(super) fn outline(points: &[Vec2], shift: Vec2) -> Vec<Vec2> {
    let mut ring: Vec<Vec2> = points.iter().map(|p| *p - shift).collect();
    if area(&ring) < 0.0 {
        ring.reverse();
    }
    ring
}

/// Draws the hall.  `cuts` gives the openings of a wall that starts at `a`,
/// runs along `d`, and is `len` meters long; each reaches to `height`.
pub(super) fn shell(
    b: &mut Builder,
    p: &Palette,
    s: &Shell,
    height: f32,
    cuts: &dyn Fn(Vec2, Vec2, f32) -> Vec<Range<f32>>,
    fine: bool,
) {
    let n = s.ring.len();
    let top = s.roof[1] - s.floor;
    for i in 0..n {
        let (a, e) = (s.ring[i], s.ring[(i + 1) % n]);
        let len = a.distance(e);
        if len < 0.2 {
            continue;
        }
        let f = Frame::wall(a.extend(s.floor), e.extend(s.floor));
        let mut u = 0.0;
        let holes = cuts(a, (e - a) / len, len);
        for h in &holes {
            if h.start > u {
                pier(b, s, &f, u..h.start, -3.0..top);
            }
            pier(b, s, &f, h.clone(), height..top);
            u = h.end;
        }
        if u < len {
            pier(b, s, &f, u..len, -3.0..top);
        }
    }
    let sky = b.sky;
    let poly = polygon(s.ring);
    b.floor(Surface::RoofGravel, &poly, s.roof[1], true);
    b.sky = s.sky;
    b.floor(Surface::ConcreteWall, &poly, s.roof[0], false);
    let across = s.axis.perp();
    let concrete = Skin::from(Surface::ConcreteWall);
    for (y, row) in s.columns() {
        for q in row {
            let lo = q.extend(s.floor);
            let hi = q.extend(s.roof[0]);
            let foot = lo - Vec3::Z * 3.0;
            if s.round {
                b.tube(
                    concrete,
                    foot,
                    hi,
                    s.half(),
                    s.half(),
                    if fine { 16 } else { 5 },
                    false,
                );
            } else {
                let half = Vec3::new(s.half(), s.half(), 0.0);
                b.cuboid(p.painted(crate::kit::rgb(0xd9d6cc)), foot - half, hi + half);
                b.cuboid(
                    p.painted(crate::kit::rgb(0xe2b22c)),
                    lo - half * 1.1,
                    lo + half * 1.1 + Vec3::Z * 1.2,
                );
            }
            if fine {
                let lamp = q + (s.axis * s.bays[0] + across * s.bays[1]) / 2.0;
                if contains(s.ring, lamp) {
                    let g = Frame::ground(lamp.extend(s.roof[0] - 0.12), s.axis.y.atan2(s.axis.x));
                    let g = Frame {
                        up: -g.up,
                        n: -g.n,
                        ..g
                    };
                    b.rect(p.lamp(Lamp::Ceiling), &g, -1.2, 1.2, -0.08, 0.08, 0.0);
                }
            }
        }
        // Beam over the row.
        if fine {
            beam(b, s, across * y, s.reach(s.axis));
        }
    }
    b.sky = sky;
}

fn pier(b: &mut Builder, s: &Shell, f: &Frame, u: Range<f32>, v: Range<f32>) {
    let omit = skip::TOP | skip::BACK;
    b.bar(s.wall, f, u.start, u.end, v.start, v.end, -0.3, 0.0, omit);
    b.shaded(s.sky, |b| {
        b.rect(s.wall, &f.flipped(), -u.end, -u.start, v.start, v.end, 0.3);
    });
}

/// Ribs under the roof, cut where the footprint ends.
fn beam(b: &mut Builder, s: &Shell, base: Vec2, [x0, x1]: [f32; 2]) {
    let step = 4.0;
    let dir = s.axis.extend(0.0);
    let side = s.axis.perp().extend(0.0) * 0.2;
    let k = Skin::from(Surface::ConcreteWall);
    let mut x = x0;
    while x + step < x1 {
        let (a, e) = (base + s.axis * x, base + s.axis * (x + step));
        if contains(s.ring, a) && contains(s.ring, e) {
            let lo = a.extend(s.roof[0] - 0.55);
            let hi = Vec3::Z * 0.55;
            let d = dir * step;
            b.quad(k, [lo + side, lo - side, lo - side + d, lo + side + d]);
            b.quad(
                k,
                [lo - side, lo - side + hi, lo - side + hi + d, lo - side + d],
            );
            b.quad(
                k,
                [lo + side + d, lo + side + hi + d, lo + side + hi, lo + side],
            );
        }
        x += step;
    }
}

/// Highest ground under a hall, in world elevation.
pub(super) fn high(site: &Site, ring: &[Vec2], near: f32) -> f32 {
    let points = ring.iter().chain(std::iter::once(&ring[0]));
    points
        .map(|q| site.ground(*q, near))
        .fold(f32::MIN, f32::max)
}

/// Concrete that follows the ground under a hall, and a little beyond.
/// `ring` is in world coordinates.
pub(super) fn pave(site: &mut Site, ring: &[Vec2], near: f32) {
    let origin = site.origin.as_vec3();
    let lo = ring.iter().copied().fold(Vec2::INFINITY, Vec2::min);
    let hi = ring.iter().copied().fold(Vec2::NEG_INFINITY, Vec2::max);
    let step = 4.0;
    let size = ((hi - lo) / step).ceil();
    let at = |i: u32, j: u32| lo + Vec2::new(i as f32, j as f32) * step;
    let (w, h) = (size.x as u32, size.y as u32);
    let mut z = Vec::new();
    for j in 0..=h {
        for i in 0..=w {
            z.push(site.ground(at(i, j), near) + 0.08);
        }
    }
    for j in 0..h {
        for i in 0..w {
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            if !corners.iter().any(|&(i, j)| contains(ring, at(i, j))) {
                continue;
            }
            let q = corners.map(|(i, j)| at(i, j).extend(z[(j * (w + 1) + i) as usize]) - origin);
            // Daylight reaches the floor beside the walls and in the doors only.
            let inside = corners.iter().all(|&(i, j)| contains(ring, at(i, j)));
            for b in [&mut site.near, &mut site.far] {
                b.shaded(if inside { 40 } else { b.sky }, |b| {
                    b.quad(Surface::Sidewalk, q);
                });
            }
        }
    }
}
