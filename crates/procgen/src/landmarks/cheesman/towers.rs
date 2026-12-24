//! Apartment towers around Cheesman Park.  The massing holds the walls, and
//! this code hangs the balconies, from photos taken across the park.

use glam::{DVec2, Vec2, Vec3};

use super::super::Stage;
use crate::kit::{self, Frame, Skin, skip};
use crate::palette::Glass;

/// Wall between two plan points in world coordinates, the left one first.
fn wall(s: &Stage, a: [f64; 2], z: [f64; 2]) -> (Frame, f32) {
    let [a, z] = [a, z].map(|p| (DVec2::from(p) - s.entry.plan()).as_vec2());
    let f = Frame::wall(a.extend(0.0), z.extend(0.0));
    (f, a.distance(z))
}

/// Stacked balconies across a wall, `depth` meters deep, in front of glass.
struct Stack {
    u: [f32; 2],
    z: [f32; 2],
    floors: u32,
    depth: f32,
    slab: Skin,
    /// Skin of the upright bars.
    rail: Skin,
    /// Meters between the walls that show beside the glass doors.
    bay: f32,
}

impl Stack {
    /// Far away, the finish `balcony` stands in.
    fn draw(&self, s: &mut Stage, f: &Frame) {
        let ([u0, u1], [z0, z1], depth) = (self.u, self.z, self.depth);
        if s.far() {
            let finish = s.finish("balcony");
            s.block(&finish, f, self.u, self.z, [0.0, depth]);
            return;
        }
        let near = s.near();
        let pier = s.finish("balcony").skin(s.m).shaded(0.85);
        let glass = Skin::from(s.p.glass(Glass::Home));
        let story = (z1 - z0) / self.floors as f32;
        let b = &mut s.b;
        b.shaded(150, |b| {
            b.rect(glass, f, u0, u1, z0, z1, 0.03);
            let n = ((u1 - u0) / self.bay).round().max(1.0);
            for i in 0..=n as u32 {
                let u = u0 + (u1 - u0) * i as f32 / n;
                let (a, z) = ((u - 0.6).max(u0), (u + 0.6).min(u1));
                b.rect(pier, f, a, z, z0, z1, 0.06);
            }
        });
        for i in 0..=self.floors {
            let v = z0 + i as f32 * story;
            b.bar(self.slab, f, u0, u1, v - 0.2, v, 0.0, depth, skip::BACK);
            if i == self.floors {
                continue;
            }
            let steel = self.rail;
            let (d0, d1) = (depth - 0.08, depth - 0.03);
            b.bar(steel, f, u0, u1, v + 1.0, v + 1.07, d0, d1, skip::ENDS);
            if near {
                let n = ((u1 - u0) / 0.3) as u32;
                for k in 0..n {
                    let u = u0 + (u1 - u0) * (k as f32 + 0.5) / n as f32;
                    b.rect(steel, f, u - 0.02, u + 0.02, v, v + 1.0, d1);
                }
            } else {
                // Bars merge into a gray veil.
                for k in 1..4 {
                    let h = v + k as f32 * 0.25;
                    b.rect(steel, f, u0, u1, h - 0.03, h + 0.03, d1);
                }
            }
        }
    }
}

/// Bar fence around a roof terrace.
fn fence(s: &mut Stage, ring: &[Vec2], z: f32, h: f32) {
    if s.far() {
        return;
    }
    let steel = s.matte(0x2a2826);
    for i in 0..ring.len() {
        let (a, q) = (ring[i], ring[(i + 1) % ring.len()]);
        let (f, w) = (Frame::wall(a.extend(z), q.extend(z)), a.distance(q));
        for v in [h * 0.1, h] {
            s.b.bar(steel, &f, 0.0, w, v - 0.05, v, -0.05, 0.0, skip::ENDS);
        }
        let n = (w / if s.near() { 0.35 } else { 1.0 }).ceil();
        for k in 0..=n as u32 {
            let at = f.at(w * k as f32 / n, 0.0, -0.03);
            s.b.tube(steel, at, at + Vec3::Z * h, 0.03, 0.03, 3, false);
        }
    }
}

pub fn draw(s: &mut Stage) {
    s.massing();
    match s.entry.id.as_str() {
        "cheesman-huntington" => huntington(s),
        "cheesman-east" => east(s),
        "cheesman-1100" => eleven_hundred(s),
        "cheesman-club" => club(s),
        "cheesman-park-apartments" => park_apartments(s),
        "cheesman-one-place" => one_place(s),
        _ => {}
    }
}

fn huntington(s: &mut Stage) {
    let slab = s.matte(0xc9c0b2);
    let rail = s.matte(0x2c2725);
    for (y0, y1, top, floors) in [(-2051.0, -2062.3, 53.5, 16), (-2066.8, -2082.0, 51.5, 15)] {
        let (f, w) = wall(s, [3089.8, y0], [3089.8, y1]);
        let stack = Stack {
            u: [0.0, w],
            z: [5.5, top],
            floors,
            depth: 1.8,
            slab,
            rail,
            bay: 5.0,
        };
        stack.draw(s, &f);
    }
    for (y0, y1, z) in [(-2062.3, -2049.0, 53.5), (-2082.0, -2066.8, 51.5)] {
        let o = s.entry.plan();
        let ring = [(3088.0, y0), (3105.5, y0), (3105.5, y1), (3088.0, y1)]
            .map(|p| (DVec2::from(p) - o).as_vec2());
        fence(s, &ring, z, 1.5);
    }
}

/// Three columns of balconies between thin fins, which thicken into shafts
/// on the lower floors.
fn east(s: &mut Stage) {
    let (f, w) = wall(s, [3154.5, -1975.5], [3154.5, -2001.0]);
    let brown = s.finish("body").skin(s.m);
    let stack = Stack {
        u: [0.0, w],
        z: [6.0, 70.0],
        floors: 22,
        depth: 1.6,
        slab: brown.shaded(0.9),
        rail: s.matte(0x34302e),
        bay: 4.2,
    };
    stack.draw(s, &f);
    if s.far() {
        return;
    }
    for k in [1.0, 2.0] {
        let u = w * k / 3.0;
        for (half, z) in [(1.8, [0.0, 33.0]), (0.3, [33.0, 72.0])] {
            s.b.bar(
                brown,
                &f,
                u - half,
                u + half,
                z[0],
                z[1],
                0.0,
                2.0,
                skip::BACK,
            );
        }
        for side in [-1.5f32, 1.5] {
            let u = u + side;
            s.b.bar(
                brown,
                &f,
                u - 0.12,
                u + 0.12,
                33.0,
                71.0,
                0.0,
                1.9,
                skip::BACK,
            );
        }
    }
}

/// A sculpted front of fins and balconies under a floor of square windows.
fn eleven_hundred(s: &mut Stage) {
    let tan = s.finish("body").skin(s.m);
    let pale = s.matte(0xb9ad98);
    let glass = Skin::from(s.p.glass(Glass::Home));
    let (f, w) = wall(s, [3095.5, -2099.0], [3095.5, -2117.5]);
    if s.far() {
        return;
    }
    let b = &mut s.b;
    b.rect(glass, &f, 1.2, w - 1.2, 35.8, 38.9, 0.03);
    b.bar(pale, &f, 0.0, w, 38.9, 39.4, 0.0, 0.35, skip::BACK);
    for u in [1.0, w - 1.6] {
        b.bar(tan, &f, u, u + 0.6, 0.0, 38.9, 0.0, 0.5, skip::BACK);
    }
    b.rect(glass, &f, 4.0, 14.0, 8.0, 35.0, 0.04);
    for (i, u) in [4.0f32, 5.6, 8.6, 9.6, 10.6, 13.4].into_iter().enumerate() {
        let top = if i % 2 == 0 { 37.0 } else { 34.0 };
        b.bar(tan, &f, u, u + 0.6, 6.0, top, 0.0, 2.0, skip::BACK);
    }
    for k in 0..9 {
        let v = 8.0 + k as f32 * 3.0;
        b.bar(tan, &f, 6.2, 8.6, v, v + 1.1, 0.0, 1.9, skip::BACK);
        b.bar(tan, &f, 11.2, 13.4, v + 1.5, v + 2.6, 0.0, 1.7, skip::BACK);
        b.bar(tan, &f, 1.6, 4.0, v, v + 1.0, 0.0, 1.3, skip::BACK);
    }
}

/// Three stacks of white balconies with rounded corners.
fn club(s: &mut Stage) {
    let white = s.finish("body").skin(s.m);
    let glass = Skin::from(s.p.glass(Glass::Home));
    let far = s.far();
    for (y0, y1) in [(-2153.5, -2158.7), (-2170.5, -2178.0), (-2189.3, -2195.0)] {
        let (f, w) = wall(s, [3098.0, y0], [3098.0, y1]);
        if far {
            let finish = s.finish("balcony");
            s.block(&finish, &f, [0.0, w], [0.0, 44.8], [0.0, 4.0]);
            continue;
        }
        let b = &mut s.b;
        b.shaded(140, |b| {
            b.bar(glass, &f, 0.4, w - 0.4, 0.0, 44.6, 0.0, 2.2, skip::CAPS)
        });
        let c = 1.1;
        let plan = [
            (0.0, 0.0),
            (0.0, 4.0 - c),
            (c * 0.3, 4.0 - c * 0.3),
            (c, 4.0),
            (w - c, 4.0),
            (w - c * 0.3, 4.0 - c * 0.3),
            (w, 4.0 - c),
            (w, 0.0),
        ]
        .map(|(u, d)| f.at(u, 0.0, d).truncate());
        let mut ring = plan.to_vec();
        if kit::area(&ring) < 0.0 {
            ring.reverse();
        }
        let poly = kit::polygon(&ring);
        for k in 0..=15 {
            let v = k as f32 * 2.97;
            let up = if k == 15 { 0.3 } else { 1.0 };
            b.slab(white, &poly, v - 0.2, v + up);
        }
    }
}

fn park_apartments(s: &mut Stage) {
    let (f, w) = wall(s, [3084.0, -1986.0], [3084.0, -2020.5]);
    let tan = s.finish("body").skin(s.m);
    let stack = Stack {
        u: [0.3, w],
        z: [4.5, 34.2],
        floors: 10,
        depth: 1.9,
        slab: tan,
        rail: s.matte(0x4a443e),
        bay: 5.7,
    };
    stack.draw(s, &f);
    if s.far() {
        return;
    }
    for i in 0..=6 {
        let u = (w - 0.35) * i as f32 / 6.0;
        s.b.bar(tan, &f, u, u + 0.35, 0.0, 34.4, 0.0, 2.0, skip::BACK);
    }
}

/// The whole south side is balconies behind a screen of thin mullions, in a
/// frame of plain concrete.
fn one_place(s: &mut Stage) {
    let cream = s.finish("body").skin(s.m);
    let dark = s.matte(0x2b2b2a);
    let (f, w) = wall(s, [2842.1, -1787.5], [2878.9, -1787.5]);
    let stack = Stack {
        u: [0.0, w],
        z: [4.0, 56.2],
        floors: 17,
        depth: 1.95,
        slab: cream,
        rail: s.matte(0x6a6c6a),
        bay: 6.2,
    };
    stack.draw(s, &f);
    if s.far() {
        return;
    }
    let glass = Skin::from(s.p.glass(Glass::Dark));
    s.b.rect(glass, &f, 0.0, w, 56.2, 62.4, 1.7);
    for i in 0..=30 {
        let u = w * i as f32 / 30.0;
        s.b.bar(
            dark,
            &f,
            u - 0.035,
            u + 0.035,
            4.0,
            62.4,
            1.86,
            1.94,
            skip::CAPS | skip::BACK,
        );
    }
    let (f, _) = wall(s, [2841.5, -1777.5], [2841.5, -1789.5]);
    s.b.rect(cream.shaded(0.4), &f, 9.8, 10.05, 0.0, 64.0, 0.02);
}
