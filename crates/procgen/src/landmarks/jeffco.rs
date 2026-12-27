//! The end of the W Line in Golden: Jefferson County's courts and
//! administration building, which people call the Taj Mahal, and RTD's garage
//! with the clock.
//!
//! Heights count from each entry's `ground`.  Angles are in degrees
//! counterclockwise from east.

use std::f32::consts::TAU;

use glam::{Vec2, Vec3};
use rtd_core::world::Polygon;
use rtd_render::{Image, Material, Surface, srgb};

use super::forms::{COLORADO, US, flag_on};
use super::stage::Stage;
use crate::clocks::{Digits, Style};
use crate::facades::{Fill, Opening, Window, punched, shelf_down};
use crate::kit::{Builder, Frame, Rng, Skin, polygon, rgb, skip};
use crate::palette::{Align, Font, Glass, Lamp, Logo, Text};

const CREAM: u32 = 0xd9c6a4;
const BROWN: u32 = 0xb08c60;
const MULLION: u32 = 0xc9c2b2;
/// Walls reach below the ground, which slopes.
const FOOT: f32 = -6.0;

/// Point on a circle.
fn polar(c: Vec2, r: f32, degrees: f32) -> Vec2 {
    c + Vec2::from_angle(degrees.to_radians()) * r
}

fn upright(a: Vec2, z: Vec2) -> Frame {
    Frame::wall(a.extend(0.0), z.extend(0.0))
}

/// Windows of a curved wall, one per bay and story.
struct Front {
    wall: u32,
    floors: i32,
    story: f32,
    window: [f32; 2],
    /// Small windows in brown squares on the top floor.
    attic: bool,
}

/// Part of a ring between two radii and two angles.
struct Block {
    center: Vec2,
    r: [f32; 2],
    a: [f32; 2],
    top: f32,
}

impl Block {
    /// Angles of the bays' edges.
    fn bays(&self) -> Vec<f32> {
        let [a, z] = self.a;
        let n = ((z - a) / 4.36).round().max(1.0) as usize;
        (0..=n).map(|i| a + (z - a) * i as f32 / n as f32).collect()
    }

    fn draw(&self, s: &mut Stage, inner: Option<&Front>, outer: Option<&Front>) {
        let at = |r: f32, a: f32| polar(self.center, r, a);
        let [r0, r1] = self.r;
        let bays = self.bays();
        let roof = s.tint(Surface::RoofMembrane, 0x5a5650);
        for w in bays.windows(2) {
            let [a, z] = [w[0], w[1]];
            if let Some(o) = outer {
                front(s, at(r1, a), at(r1, z), self.top, o);
            }
            if let Some(i) = inner {
                front(s, at(r0, z), at(r0, a), self.top, i);
            }
            let q = [at(r0, a), at(r1, a), at(r1, z), at(r0, z)];
            s.b.quad(roof, q.map(|p| p.extend(self.top - 0.05)));
        }
        let brown = s.tint(Surface::ConcretePanel, BROWN);
        let [a, z] = self.a;
        for f in [upright(at(r1, z), at(r0, z)), upright(at(r0, a), at(r1, a))] {
            s.b.rect(brown, &f, 0.0, r1 - r0, FOOT, self.top, 0.0);
        }
    }
}

fn front(s: &mut Stage, a: Vec2, z: Vec2, top: f32, look: &Front) {
    let f = upright(a, z);
    let len = a.distance(z);
    let wall = s.tint(Surface::ConcretePanel, look.wall);
    let [w, h] = look.window;
    let sill = (look.story - h) * 0.45;
    if s.far() {
        let face = s.m.facade(
            Surface::ConcretePanel,
            rgb(look.wall),
            5.3,
            look.story,
            look.window,
        );
        let head = look.floors as f32 * look.story;
        let uv = [Vec2::ZERO, Vec2::new(5.3, head)];
        s.b.rect_uv(face, &f, [0.0, len, 0.0, head], 0.0, uv);
        s.b.rect(wall, &f, 0.0, len, head, top, 0.0);
        s.b.rect(wall, &f, 0.0, len, FOOT, 0.0, 0.0);
        return;
    }
    let mid = len / 2.0;
    // One more story shows where the ground falls away.
    let below = s.ground(f.at(mid, 0.0, 2.0).truncate()) < -3.0;
    let brown = s.tint(Surface::ConcretePanel, BROWN);
    let mut holes = Vec::new();
    for k in if below { -1 } else { 0 }..look.floors {
        let floor = k as f32 * look.story;
        if look.attic && k == look.floors - 1 {
            let c = floor + look.story / 2.0;
            let (big, small) = (1.65, 0.75);
            for r in [
                [mid - big, mid - small, c - big, c + big],
                [mid + small, mid + big, c - big, c + big],
                [mid - small, mid + small, c - big, c - small],
                [mid - small, mid + small, c + small, c + big],
            ] {
                s.b.rect(brown, &f, r[0], r[1], r[2], r[3], 0.012);
            }
            let w = Window::new(Glass::Blue, rgb(MULLION), 1, 1);
            let fill = Fill::Window(Window { recess: 0.3, ..w });
            holes.push(Opening::new(mid, small * 2.0, c - small, small * 2.0, fill));
            continue;
        }
        if k < 2 && look.wall == CREAM {
            s.b.rect(
                brown,
                &f,
                mid - w / 2.0,
                mid + w / 2.0,
                floor - 0.9,
                floor + sill,
                0.012,
            );
        }
        let glass = Window::new(Glass::Blue, rgb(MULLION), 3, 2);
        let fill = Fill::Window(Window {
            recess: 0.25,
            ..glass
        });
        holes.push(Opening::new(mid, w, floor + sill, h, fill));
    }
    punched(
        &mut s.b,
        s.p,
        &f,
        wall,
        [0.0, len, FOOT, top],
        &holes,
        s.detail,
    );
}

/// Screen wall above the roof with a row of square holes.
fn screen(s: &mut Stage, center: Vec2, a: [f32; 2], z: [f32; 2]) {
    let block = Block {
        center,
        r: [62.6, 64.0],
        a,
        top: z[1],
    };
    let brown = s.tint(Surface::ConcretePanel, BROWN);
    let dark = s.matte(0x3a3028);
    let at = |r: f32, a: f32| polar(center, r, a);
    for w in block.bays().windows(2) {
        let [a, e] = [w[0], w[1]];
        for f in [
            upright(at(64.0, a), at(64.0, e)),
            upright(at(62.6, e), at(62.6, a)),
        ] {
            let len = at(64.0, a).distance(at(64.0, e));
            s.b.rect(brown, &f, 0.0, len, z[0] - 1.0, z[1], 0.0);
            if s.far() {
                continue;
            }
            for u in [len * 0.25, len * 0.75] {
                let v = z[1] - 1.35;
                s.b.rect(dark, &f, u - 0.42, u + 0.42, v - 0.42, v + 0.42, 0.012);
            }
        }
        let q = [at(62.6, a), at(64.0, a), at(64.0, e), at(62.6, e)];
        s.b.quad(brown, q.map(|p| p.extend(z[1])));
    }
    let [a, e] = a;
    for f in [
        upright(at(64.0, e), at(62.6, e)),
        upright(at(62.6, a), at(64.0, a)),
    ] {
        s.b.rect(brown, &f, 0.0, 1.4, z[0] - 1.0, z[1], 0.0);
    }
}

pub fn taj_mahal(s: &mut Stage) {
    let look = |wall: u32, floors: i32, story: f32, window: [f32; 2], attic: bool| Front {
        wall,
        floors,
        story,
        window,
        attic,
    };
    // North wing.
    let c = Vec2::new(42.8, 73.2);
    let mut wing = |c: Vec2, r: [f32; 2], a: [f32; 2], top: f32, out: bool, f: Front| {
        let b = Block {
            center: c,
            r,
            a,
            top,
        };
        let (inner, outer) = if out {
            (None, Some(&f))
        } else {
            (Some(&f), None)
        };
        b.draw(s, inner, outer);
    };
    let (n, big) = (4.75, [3.2, 2.7]);
    wing(
        c,
        [63.5, 70.0],
        [162.0, 290.0],
        24.65,
        true,
        look(CREAM, 5, n, big, true),
    );
    wing(
        c,
        [63.5, 70.0],
        [290.0, 302.0],
        14.9,
        true,
        look(CREAM, 3, n, big, false),
    );
    wing(
        c,
        [63.5, 70.0],
        [302.0, 317.0],
        10.15,
        true,
        look(CREAM, 2, n, big, false),
    );
    wing(
        c,
        [43.0, 62.6],
        [160.0, 291.0],
        25.4,
        false,
        look(BROWN, 5, n, big, false),
    );
    wing(
        c,
        [43.0, 62.6],
        [291.0, 303.0],
        15.4,
        false,
        look(BROWN, 3, n, big, false),
    );
    wing(
        c,
        [43.0, 62.6],
        [303.0, 319.0],
        10.5,
        false,
        look(BROWN, 2, n, big, false),
    );
    // South wing.
    let d = Vec2::new(-43.2, -73.2);
    let (t, small) = (4.15, [3.0, 2.4]);
    wing(
        d,
        [63.5, 70.0],
        [80.0, 117.5],
        21.4,
        true,
        look(CREAM, 5, t, small, false),
    );
    wing(
        d,
        [63.5, 70.0],
        [38.0, 80.0],
        25.5,
        true,
        look(CREAM, 6, t, small, false),
    );
    wing(
        d,
        [63.5, 70.0],
        [11.5, 38.0],
        21.4,
        true,
        look(CREAM, 5, t, small, false),
    );
    wing(
        d,
        [63.5, 70.0],
        [1.5, 11.5],
        13.0,
        true,
        look(CREAM, 3, t, small, false),
    );
    wing(
        d,
        [63.5, 70.0],
        [-22.5, 1.5],
        8.95,
        true,
        look(CREAM, 2, t, small, false),
    );
    wing(
        d,
        [40.5, 62.6],
        [10.0, 119.0],
        21.25,
        false,
        look(BROWN, 5, t, small, false),
    );
    wing(
        d,
        [40.5, 62.6],
        [0.0, 10.0],
        13.4,
        false,
        look(BROWN, 3, t, small, false),
    );
    wing(
        d,
        [40.5, 62.6],
        [-24.0, 0.0],
        9.3,
        false,
        look(BROWN, 2, t, small, false),
    );
    for (c, a, z) in [
        (c, [160.0, 291.0], [24.65, 27.4]),
        (c, [291.0, 303.0], [14.9, 17.5]),
        (c, [303.0, 319.0], [10.15, 12.75]),
        (d, [82.0, 119.0], [21.4, 24.1]),
        (d, [37.0, 82.0], [25.4, 28.15]),
        (d, [10.0, 37.0], [21.4, 24.1]),
        (d, [0.0, 10.0], [13.0, 15.95]),
        (d, [-24.0, 0.0], [8.95, 11.9]),
    ] {
        screen(s, c, a, z);
    }
    for i in [3, 4] {
        let ring = s.footprint(i);
        parking(s, &ring);
    }
    // One and two stories fill the hollow behind each wing.
    podium(s, c, 43.0, [175.7, 305.0], 10.0);
    podium(s, d, 40.5, [15.0, 100.0], 9.3);
    let metal = s.paint(0x8d867a);
    for (c, a, r, z) in [
        (c, 179.0, 55.0, 28.4),
        (c, 210.0, 56.0, 28.4),
        (c, 240.0, 55.0, 28.4),
        (c, 270.0, 56.0, 28.4),
        (d, 60.0, 52.0, 24.9),
    ] {
        let f = Frame::facing(polar(c, r, a).extend(0.0), a.to_radians());
        s.b.bar(metal, &f, -5.0, 5.0, 20.0, z, -3.5, 3.5, skip::BOTTOM);
    }
    atrium(s);
    if s.far() {
        return;
    }
    let county = (0xeef0ec, [0xeef0ec, 0xe6ebe4]);
    for (x, h, (field, stripes)) in [(-1.8, 13.5, COLORADO), (0.0, 15.0, US), (1.8, 13.5, county)] {
        let foot = Vec3::new(43.6 + x, -25.9 + x * 5.0 / 3.0, 0.4);
        flag_on(s, 0x2c2622, foot, h, field, stripes);
    }
}

/// Upper parking deck behind a tan parapet, over cars in the dark.
fn parking(s: &mut Stage, ring: &[Vec2]) {
    let tan = s.tint(Surface::ConcretePanel, 0xc9a67c);
    let floor = Skin::from(Surface::Asphalt);
    s.b.floor(floor, &polygon(ring), 1.5, true);
    for (i, &a) in ring.iter().enumerate() {
        let f = upright(a, ring[(i + 1) % ring.len()]);
        let len = a.distance(ring[(i + 1) % ring.len()]);
        s.b.bar(tan, &f, 0.0, len, 0.55, 2.35, -0.3, 0.0, skip::CAPS);
        s.b.rect(s.p.void, &f, 0.0, len, FOOT, 0.55, -1.2);
        if s.far() {
            continue;
        }
        let n = (len / 9.0).ceil();
        for k in 0..n as usize {
            let u = len * (k as f32 + 0.5) / n;
            s.b.bar(
                tan,
                &f,
                u - 0.3,
                u + 0.3,
                FOOT,
                0.55,
                -0.7,
                -0.1,
                skip::CAPS,
            );
        }
    }
}

fn podium(s: &mut Stage, c: Vec2, r: f32, a: [f32; 2], top: f32) {
    let ends = [polar(c, r, a[1]), polar(c, r, a[0])];
    let mut ring: Vec<Vec2> = (0..=12)
        .map(|i| polar(c, r, a[0] + (a[1] - a[0]) * i as f32 / 12.0))
        .collect();
    ring.dedup();
    let gravel = Skin::new(Surface::RoofGravel.into(), rgb(0xd8c4a0));
    s.b.floor(gravel, &polygon(&ring), top, true);
    let n = (ends[0].distance(ends[1]) / 5.4).round() as usize;
    let look = Front {
        wall: BROWN,
        floors: 2,
        story: top / 2.1,
        window: [2.6, 2.2],
        attic: false,
    };
    for i in 0..n {
        let at = |i: usize| ends[0].lerp(ends[1], i as f32 / n as f32);
        front(s, at(i), at(i + 1), top, &look);
    }
}

fn atrium(s: &mut Stage) {
    const R: f32 = 15.0;
    let cream = s.tint(Surface::ConcretePanel, CREAM);
    let smooth = s.tint(Surface::Stone, 0xdccbab);
    let brown = s.tint(Surface::ConcretePanel, BROWN);
    let mullion = s.paint(MULLION);
    let (near, far) = (s.near(), s.far());
    // Glass toward the plaza and toward the foothills.
    let glazed = 22.6;
    for heading in [330.0, 150.0f32] {
        for i in 0..5 {
            let a = heading + (i as f32 - 2.5) * 13.4;
            let f = upright(polar(Vec2::ZERO, R, a), polar(Vec2::ZERO, R, a + 13.4));
            let len = 2.0 * R * 6.7f32.to_radians().sin();
            let row = 3.17;
            let foot = glazed - 7.0 * row;
            let [u0, u1] = [0.42, len - 0.42];
            let cell = [Vec2::new(len, row), Vec2::new(0.0, foot)];
            s.p.panes(
                &mut s.b,
                &f,
                Glass::Blue,
                [u0, u1, foot, glazed],
                -0.3,
                cell,
            );
            s.b.rect(cream, &f, 0.0, len, FOOT, foot, 0.0);
            for u in [[0.0, u0], [u1, len]] {
                s.b.bar(
                    cream,
                    &f,
                    u[0],
                    u[1],
                    foot,
                    glazed,
                    -0.3,
                    0.12,
                    skip::BACK | skip::CAPS,
                );
            }
            if far {
                continue;
            }
            for k in 0..=7 {
                let v = foot + k as f32 * row;
                s.b.bar(
                    smooth,
                    &f,
                    u0,
                    u1,
                    v - 0.16,
                    v + 0.16,
                    -0.3,
                    -0.1,
                    skip::BACK,
                );
                if near && k < 7 {
                    let m = v + row / 2.0;
                    s.b.rect(mullion, &f, u0, u1, m - 0.03, m + 0.03, -0.27);
                }
            }
            for k in 1..3 {
                let u = u0 + (u1 - u0) * k as f32 / 3.0;
                s.b.rect(mullion, &f, u - 0.03, u + 0.03, foot, glazed, -0.26);
            }
        }
    }
    for from in [3.5, 183.5f32] {
        let n = if far { 4 } else { 12 };
        for i in 0..n {
            let step = 113.0 / n as f32;
            let [a, z] = [i, i + 1].map(|i| polar(Vec2::ZERO, R, from + i as f32 * step));
            let f = upright(a, z);
            s.b.rect(cream, &f, 0.0, a.distance(z), FOOT, glazed, 0.0);
        }
    }
    // Frieze, stepped shoulder, and drum.
    let k = s.sides(R).max(16);
    let up = |z: f32| Vec3::Z * z;
    for (r, z0, z1) in [(15.35, 22.5, 24.2), (15.1, 24.2, 27.4), (15.35, 27.4, 28.2)] {
        s.b.tube(cream, up(z0), up(z1), r, r, k, false);
    }
    s.b.lathe(smooth, Vec3::ZERO, &[(15.35, 28.2), (13.9, 28.3)], k);
    s.b.tube(cream, up(28.3), up(29.7), 13.9, 13.9, k, false);
    s.b.lathe(smooth, Vec3::ZERO, &[(13.9, 29.7), (13.3, 29.8)], k);
    s.b.tube(cream, up(29.8), up(31.2), 13.3, 13.3, k, false);
    let shoulder = [
        (13.3, 31.2),
        (12.6, 32.0),
        (11.6, 32.8),
        (10.6, 33.3),
        (9.3, 33.6),
    ];
    s.b.lathe(smooth, Vec3::ZERO, &shoulder, k);
    if !far {
        let dark = s.matte(0x2c3238);
        for i in 0..24 {
            let a = (i as f32 + 0.5) / 24.0 * TAU;
            let f = Frame::facing((Vec2::from_angle(a) * 13.3).extend(0.0), a);
            s.b.bar(dark, &f, -0.45, 0.45, 30.3, 30.95, -0.2, 0.05, skip::BACK);
        }
        let ink = s.matte(0xa08c6a);
        for heading in [330.0f32, 150.0] {
            curved(s, heading, 15.12, 25.3, 1.0, ink, "JEFFERSON COUNTY");
        }
    }
    dome(s);
    for a in [20.0, 100.0, 200.0, 280.0f32] {
        pylon(s, a, cream, brown);
    }
    // Dark glass joins the atrium to the wings.
    let wing = |a: f32| {
        if a < 150.0 {
            Vec2::new(42.8, 73.2)
        } else {
            Vec2::new(-43.2, -73.2)
        }
    };
    let glass = s.p.glass(Glass::Blue);
    for (a, first) in [
        (20.0f32, true),
        (100.0, false),
        (200.0, true),
        (280.0, false),
    ] {
        let p = polar(Vec2::ZERO, 16.0, a);
        let c = wing(a);
        let q = c + (p - c).normalize() * 69.6;
        let f = if first { upright(p, q) } else { upright(q, p) };
        s.b.rect(glass, &f, 0.0, p.distance(q), FOOT, 21.0, 0.0);
    }
    for (heading, floor) in [(330.0f32, 0.5), (150.0, -3.8)] {
        portal(s, heading, floor);
    }
}

/// Capitals `h` tall along a drum, read from outside.
fn curved(s: &mut Stage, heading: f32, r: f32, z: f32, h: f32, ink: Skin, text: &str) {
    let gap = h * 0.32;
    let width = |c: char| s.p.text_width(Font::Sans, h, &c.to_string()).max(h * 0.4);
    let total: f32 = text.chars().map(|c| width(c) + gap).sum();
    let mut u = -total / 2.0;
    for c in text.chars() {
        let w = width(c) + gap;
        let a = heading.to_radians() + (u + w / 2.0) / r;
        let f = Frame::facing((Vec2::from_angle(a) * r).extend(z), a);
        let t = Text::new(Font::Sans, h, ink.color).align(Align::Center);
        s.p.label(&mut s.b, &f, &c.to_string(), &t);
        u += w;
    }
}

fn dome(s: &mut Stage) {
    const R: f32 = 10.5;
    const Z: f32 = 29.0;
    let glass = s.m.custom("jeffco-dome", |_| Material {
        emissive: srgb(0xffb46a).map(|c| c * 9.0),
        weathered: false,
        ..Material::plain(srgb(0x5f86a0), 0.06)
    });
    let low = 26.0f32;
    let n = if s.far() { 4 } else { 9 };
    let ring = |i: usize| {
        let e = (low + (90.0 - low) * i as f32 / n as f32).to_radians();
        (R * e.cos(), Z + R * e.sin())
    };
    let profile: Vec<_> = (0..=n).map(ring).collect();
    let k = if s.far() { 12 } else { 24 };
    s.b.lathe(glass, Vec3::ZERO, &profile, k);
    if s.far() {
        return;
    }
    let white = s.paint(0xe8e6de);
    let (r, sides) = if s.near() { (0.09, 6) } else { (0.1, 3) };
    for i in 0..24 {
        let d = Vec2::from_angle(i as f32 / 24.0 * TAU);
        let path: Vec<Vec3> = profile
            .iter()
            .take(n - i % 2)
            .map(|&(q, z)| (d * (q + 0.05)).extend(z + 0.03))
            .collect();
        s.b.pipe(white, &path, r, sides);
    }
    for i in [2, 4, 6, 8] {
        let (q, z) = ring(i);
        let path: Vec<Vec3> = (0..=24)
            .map(|k| (Vec2::from_angle(k as f32 / 24.0 * TAU) * (q + 0.05)).extend(z + 0.03))
            .collect();
        s.b.pipe(white, &path, r * 0.8, sides);
    }
    s.b.tube(white, Vec3::Z * 39.4, Vec3::Z * 39.75, 1.0, 0.8, 12, true);
}

/// Copper which the weather has browned.
fn copper(s: &Stage, color: u32) -> Skin {
    let name = format!("jeffco-copper-{color:x}");
    s.m.custom(&name, |_| Material::metal(srgb(color), 0.42))
        .into()
}

/// Buttress that carries a copper globe.
fn pylon(s: &mut Stage, a: f32, cream: Skin, brown: Skin) {
    let f = Frame::facing(polar(Vec2::ZERO, 17.4, a).extend(0.0), a.to_radians());
    let solid = skip::BACK | skip::BOTTOM;
    s.b.bar(cream, &f, -1.75, 1.75, FOOT, 25.4, -3.4, 0.0, solid);
    s.b.bar(cream, &f, -1.3, 1.3, 25.4, 26.4, -3.2, -0.35, solid);
    s.b.bar(brown, &f, -0.72, 0.72, 26.4, 28.2, -1.9, -0.5, solid);
    let metal = copper(s, 0xb8763c);
    let c = f.at(0.0, 29.2, -1.2);
    let k = s.sides(4.0);
    s.b.sphere(metal, c, 1.32, k);
    if s.far() {
        return;
    }
    s.b.bar(brown, &f, -0.6, 0.6, 1.5, 23.6, 0.0, 0.07, solid);
    s.b.tube(
        metal,
        c - Vec3::Z * 0.12,
        c + Vec3::Z * 0.12,
        1.5,
        1.5,
        k,
        true,
    );
    let front = f.at(0.0, 27.9, 0.12);
    s.b.tube(metal, front, c, 0.3, 0.55, 8, false);
    s.b.tube(metal, front - Vec3::Z * 4.2, front, 0.03, 0.3, 8, false);
}

/// Three doorways below slanted canopies.
fn portal(s: &mut Stage, heading: f32, floor: f32) {
    if s.far() {
        return;
    }
    let tan = s.paint(0xb98a4e);
    let brass = s.paint(0xa8823e);
    let glass: Skin = s.p.glass(Glass::Office).into();
    for (turn, half) in [(0.0f32, 4.4), (-20.5, 1.9), (20.5, 1.9)] {
        let a = heading + turn;
        let f = Frame::facing(polar(Vec2::ZERO, 15.1, a).extend(floor), a.to_radians());
        let quad = |v0: f32, d0: f32, v1: f32, d1: f32| {
            [
                f.at(-half, v0, d0),
                f.at(half, v0, d0),
                f.at(half, v1, d1),
                f.at(-half, v1, d1),
            ]
        };
        s.b.quad(tan, quad(2.9, 1.7, 4.6, 3.0));
        s.b.quad(tan, quad(4.6, 3.0, 4.8, 0.0));
        s.b.quad(tan, quad(2.9, 0.0, 2.9, 1.7));
        for (u, flip) in [(-half, true), (half, false)] {
            let side = [
                f.at(u, 2.9, 0.0),
                f.at(u, 2.9, 1.7),
                f.at(u, 4.6, 3.0),
                f.at(u, 4.8, 0.0),
            ];
            let [p, q, r, t] = side;
            s.b.quad(tan, if flip { [p, q, r, t] } else { [t, r, q, p] });
        }
        s.b.rect(glass, &f, -half, half, 0.0, 2.9, 0.1);
        let n = (half * 2.0 / 1.1).round() as u32;
        for i in 0..=n {
            let u = -half + 2.0 * half * i as f32 / n as f32;
            s.b.bar(
                brass,
                &f,
                u - 0.06,
                u + 0.06,
                0.0,
                2.9,
                0.1,
                0.2,
                skip::BACK,
            );
        }
        s.b.rect(brass, &f, -half, half, 2.2, 2.32, 0.18);
        if turn == 0.0 {
            // The county's seal, on the slope of the canopy.
            let n = (f.up * -1.3 + f.n * 1.7).normalize();
            s.b.disc(
                s.matte(0x2f2a24),
                f.at(0.0, 3.75, 2.36) + n * 0.03,
                n,
                0.72,
                28,
            );
        }
        s.lamp(f.at(0.0, 2.7, 2.6), [1.0, 0.8, 0.55], 160.0, 12.0);
    }
}

const TAN: u32 = 0xc8a47a;
const PALE: u32 = 0xd2b48c;
const BRONZE: u32 = 0x3a322b;

/// Corners of the garage from the entry's position: north, west, the bend of
/// the south side, south, and east.
const GARAGE: [[f32; 2]; 5] = [
    [-3.7, 66.0],
    [-62.2, -30.7],
    [-34.8, -44.2],
    [3.0, -66.3],
    [61.5, 27.5],
];
/// Underside of the garage above the tracks.
const TUNNEL: f32 = 6.2;
/// Where the garage begins to cover the tracks along the front, and along the
/// back from the south corner.
const TRACKS: [f32; 2] = [96.0, 15.5];
/// Side of the square panels on the walls.
const PANEL: f32 = 0.829;
/// Start of the clock's wall along the front, and the middles of the windows
/// from there.  The windows are three panels wide and two apart.
const CLOCK: f32 = 93.95;
const DIGITS: [f32; 4] = [4.5 * PANEL, 9.5 * PANEL, 14.5 * PANEL, 19.5 * PANEL];

struct Garage {
    corners: [Vec2; 5],
    /// Along the front, from the north corner.
    along: Vec2,
}

impl Garage {
    /// Height of the roof deck, which climbs toward the tracks.
    fn deck(&self, p: Vec2) -> f32 {
        8.2 + ((p - self.corners[0]).dot(self.along) - 10.0).clamp(-10.0, 104.0) * 0.0235
    }
}

pub fn garage(s: &mut Stage) {
    let corners = GARAGE.map(Vec2::from);
    let [n, w, bend, south, e] = corners;
    let g = Garage {
        corners,
        along: (w - n).normalize(),
    };
    let nw = upright(n, w);
    let se = upright(south, e);
    let ne = upright(e, n);
    let split = [
        nw.at(TRACKS[0], 0.0, 0.0).truncate(),
        se.at(TRACKS[1], 0.0, 0.0).truncate(),
    ];
    let concrete = Skin::new(Surface::ConcreteWall.into(), rgb(0xb9b2a6));
    // Decks.
    let all = polygon(&corners);
    s.b.sloped(concrete, &all, |p| g.deck(p), true);
    let parked = polygon(&[n, split[0], split[1], e]);
    if !s.far() {
        s.b.sloped(concrete, &parked, |p| g.deck(p) - 0.6, false);
        s.b.sloped(concrete, &parked, |p| g.deck(p) - 3.5, true);
        s.b.sloped(concrete, &parked, |p| g.deck(p) - 4.0, false);
        tunnel(s, &g, split, concrete);
    }
    let [length, back, side] = [n.distance(w), south.distance(e), e.distance(n)];
    decks(s, &g, &nw, [8.5, 40.0]);
    decks(s, &g, &nw, [71.0, CLOCK]);
    decks(s, &g, &se, [25.0, back - 8.5]);
    decks(s, &g, &ne, [8.5, side - 8.5]);
    // Toward the highway the garage stands on the wall of the tunnel.
    let tan = s.tint(Surface::ConcretePanel, TAN);
    for f in [upright(w, bend), upright(bend, south)] {
        let len = if (f.o.truncate() - w).length() < 1.0 {
            w.distance(bend)
        } else {
            bend.distance(south)
        };
        s.b.rect(concrete, &f, 0.0, len, FOOT, TUNNEL, 0.0);
        let top = |u: f32| g.deck(f.at(u, 0.0, 0.0).truncate());
        slanted(
            &mut s.b,
            tan,
            &f,
            [0.0, len],
            &|_| TUNNEL - 0.6,
            &|u| top(u) + 1.1,
            0.35,
        );
        if s.far() {
            continue;
        }
        let k = (len / 6.0).round() as usize;
        for i in 0..k {
            let u = len * (i as f32 + 0.5) / k as f32;
            let v = top(u) - 2.4;
            s.b.rect(s.p.void, &f, u - 1.1, u + 1.1, v, v + 1.5, 0.012);
        }
    }
    entrance(s, &nw);
    clock_wall(s, &nw, length);
    for (f, top) in [(&nw, 13.0), (&Frame { o: ne.o, ..ne }, 12.5)] {
        stair_tower(s, f, top);
    }
    // Tower beside the tracks' way out.
    let f = se.moved(TRACKS[1], 0.0, 0.0);
    paneled(s, PALE, [0.0, 9.0], 15.0, |b, wall| {
        b.bar(wall, &f, 0.0, 9.0, FOOT, 15.0, -9.0, 0.25, skip::BOTTOM);
    });
    if !s.far() {
        let glass = Window::new(Glass::Office, rgb(0x6a7074), 2, 2);
        for v in [5.0, 9.5] {
            crate::facades::window(
                &mut s.b,
                s.p,
                &f,
                [2.6, 6.4, v, v + 3.0],
                0.28,
                &glass,
                s.detail,
            );
        }
    }
    // Wall over the way out.
    slanted(
        &mut s.b,
        tan,
        &se,
        [0.0, TRACKS[1]],
        &|_| TUNNEL,
        &|u| g.deck(se.at(u, 0.0, 0.0).truncate()) + 1.1,
        0.35,
    );
    s.b.bar(tan, &se, 0.0, 3.2, FOOT, TUNNEL, -0.35, 0.0, skip::CAPS);
    lamps(s, &g, &nw, length);
    rock_wall(s);
    if !s.far() {
        shelter(s);
        cabinets(s);
        signal_house(s);
    }
}

/// Four by four panels with dark joints, some a shade darker than others.
fn joints() -> Image {
    const N: usize = 512;
    const SIDE: usize = N / 4;
    let mut rng = Rng::new(605);
    let shades: [f32; 16] = std::array::from_fn(|_| rng.range(0.9, 1.0));
    let mut rgba = Vec::with_capacity(N * N * 4);
    for y in 0..N {
        for x in 0..N {
            let edge = |v: usize| (v % SIDE).min(SIDE - 1 - v % SIDE);
            let joint = edge(x).min(edge(y)) < 3;
            let k = if joint {
                0.3
            } else {
                shades[y / SIDE * 4 + x / SIDE]
            };
            rgba.extend([[(k * 255.0) as u8; 3].as_slice(), &[255]].concat());
        }
    }
    Image {
        width: N as u32,
        height: N as u32,
        rgba,
    }
}

/// Draws walls with a skin of square panels, which fit between `[u0, u1]` and
/// count down from `top`.
fn paneled(
    s: &mut Stage,
    color: u32,
    [u0, u1]: [f32; 2],
    top: f32,
    draw: impl FnOnce(&mut Builder, Skin),
) {
    let mat = s.m.custom("jeffco-panels", |up| Material {
        color_map: Some(up.create_compressed_image(joints(), false)),
        tile: 3.0 / (4.0 * PANEL),
        ..Material::tinted(Surface::ConcreteWall, [1.0; 3])
    });
    let mark = s.b.mark();
    draw(&mut s.b, Skin::new(mat, rgb(color)));
    let wide = (u1 - u0) / ((u1 - u0) / PANEL).round();
    let origin = Vec2::new(u0, top);
    let side = Vec2::new(wide, PANEL) * 4.0;
    s.b.map_uvs(mark, |uv| (uv - origin) / side);
}

/// Band whose edges follow two heights along a frame, `t` thick.
fn slanted(
    b: &mut Builder,
    s: Skin,
    f: &Frame,
    [u0, u1]: [f32; 2],
    low: &dyn Fn(f32) -> f32,
    high: &dyn Fn(f32) -> f32,
    t: f32,
) {
    let n = ((u1 - u0) / 14.0).ceil().max(1.0) as usize;
    for i in 0..n {
        let [a, z] = [i, i + 1].map(|i| u0 + (u1 - u0) * i as f32 / n as f32);
        let at = |u: f32, v: f32, d: f32| f.at(u, v, d);
        let quad = [
            at(a, low(a), 0.0),
            at(z, low(z), 0.0),
            at(z, high(z), 0.0),
            at(a, high(a), 0.0),
        ];
        let uv = [(a, low(a)), (z, low(z)), (z, high(z)), (a, high(a))].map(Vec2::from);
        b.quad_uv(s, quad, uv);
        b.quad(
            s,
            [
                at(a, high(a), 0.0),
                at(z, high(z), 0.0),
                at(z, high(z), -t),
                at(a, high(a), -t),
            ],
        );
        b.quad(
            s,
            [
                at(a, low(a), -t),
                at(z, low(z), -t),
                at(z, low(z), 0.0),
                at(a, low(a), 0.0),
            ],
        );
        b.quad(
            s,
            [
                at(z, low(z), -t),
                at(a, low(a), -t),
                at(a, high(a), -t),
                at(z, high(z), -t),
            ],
        );
    }
}

/// Open parking decks behind bands of precast concrete.
fn decks(s: &mut Stage, g: &Garage, f: &Frame, [u0, u1]: [f32; 2]) {
    let tan = s.tint(Surface::ConcretePanel, TAN);
    let deck = |u: f32| g.deck(f.at(u, 0.0, 0.0).truncate());
    // Darkness past the first rows of cars.
    let void = |b: &mut Builder, d: f32| {
        let v = s.p.void;
        b.rect(v, f, u0, u1, FOOT, 7.6, d);
    };
    let depth = if s.near() { -11.0 } else { -1.5 };
    let mut b = std::mem::take(&mut s.b);
    void(&mut b, depth);
    slanted(
        &mut b,
        tan,
        f,
        [u0, u1],
        &|u| deck(u) - 0.95,
        &|u| deck(u) + 1.05,
        0.3,
    );
    slanted(
        &mut b,
        tan,
        f,
        [u0, u1],
        &|u| deck(u) - 4.3,
        &|u| deck(u) - 2.5,
        0.3,
    );
    slanted(&mut b, tan, f, [u0, u1], &|_| FOOT, &|_| 0.8, 0.3);
    s.b = b;
    if s.far() {
        return;
    }
    let n = ((u1 - u0) / 9.0).round().max(1.0) as usize;
    let bronze = s.paint(BRONZE);
    let bay = (u1 - u0) / n as f32;
    for i in 0..=n {
        let u = (u0 + i as f32 * bay).clamp(u0 + 0.35, u1 - 0.35);
        s.b.bar(
            tan,
            f,
            u - 0.35,
            u + 0.35,
            0.0,
            deck(u),
            -1.0,
            -0.31,
            skip::CAPS,
        );
    }
    for i in 0..n {
        let c = u0 + (i as f32 + 0.5) * bay;
        if s.near() {
            for (v, d) in [(deck(c) - 0.62, -5.0), (deck(c) - 4.02, -5.0)] {
                let q = shelf_down(f, d, v);
                s.b.rect(
                    s.p.lamp(Lamp::Warm),
                    &q,
                    c - 0.25,
                    c + 0.25,
                    -0.25,
                    0.25,
                    0.0,
                );
            }
        }
        // Bronze trellises for vines cover every other bay, and rise over the
        // parapet as a fence.
        if i % 2 == 1 {
            continue;
        }
        let half = bay * 0.46;
        let top = deck(c) + 2.3;
        for k in 0..=2 {
            let u = c + half * (k as f32 - 1.0);
            s.b.bar(bronze, f, u - 0.07, u + 0.07, 2.2, top, 0.2, 0.34, 0);
        }
        for v in [2.6, 3.2, 3.8, 6.3, 6.9, top - 1.1, top - 0.5, top - 0.06] {
            s.b.bar(bronze, f, c - half, c + half, v, v + 0.06, 0.24, 0.3, 0);
        }
    }
}

/// Wall `[u0, u1, v0, v1]`, `t` thick, with holes to see through.
fn pierced(b: &mut Builder, s: Skin, f: &Frame, r: [f32; 4], holes: &[[f32; 4]], t: f32) {
    let [u0, u1, v0, v1] = r;
    let mut cuts = vec![u0, u1];
    cuts.extend(holes.iter().flat_map(|h| [h[0], h[1]]));
    cuts.sort_by(f32::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    let ends = |i: usize| {
        let last = if i + 2 == cuts.len() { 0 } else { skip::RIGHT };
        last | if i == 0 { 0 } else { skip::LEFT }
    };
    for (i, w) in cuts.windows(2).enumerate() {
        let mid = (w[0] + w[1]) / 2.0;
        let over = holes.iter().filter(|h| h[0] < mid && mid < h[1]);
        let mut spans: Vec<[f32; 2]> = over.map(|h| [h[2], h[3]]).collect();
        spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut from = v0;
        for [a, z] in spans.into_iter().chain([[v1, v1]]) {
            b.bar(s, f, w[0], w[1], from, a, -t, 0.0, ends(i));
            from = z;
        }
    }
    for h in holes {
        for (u, n) in [(h[0], 1.0), (h[1], -1.0f32)] {
            let q = [
                f.at(u, h[2], 0.0),
                f.at(u, h[2], -t),
                f.at(u, h[3], -t),
                f.at(u, h[3], 0.0),
            ];
            let [p, x, y, z] = q;
            b.quad(s, if n < 0.0 { [p, z, y, x] } else { [p, x, y, z] });
        }
    }
}

/// Way in under the vault, between two walls with windows to the sky.
fn entrance(s: &mut Stage, f: &Frame) {
    let bronze = s.paint(BRONZE);
    for [u0, u1] in [[40.0, 49.4], [60.0, 71.0]] {
        let mid = (u0 + u1) / 2.0;
        let open = |c: f32, half: f32, v0: f32, v1: f32| [c - half, c + half, v0, v1];
        let holes = [
            open(mid - 2.4, 1.05, 10.3, 12.7),
            open(mid + 2.4, 1.05, 10.3, 12.7),
            open(mid - 2.4, 1.05, 5.5, 8.0),
            open(mid + 2.4, 1.05, 5.5, 8.0),
            open(mid, 3.6, 0.0, 3.4),
        ];
        paneled(s, TAN, [u0, u1], 14.25, |b, wall| {
            pierced(b, wall, f, [u0, u1, FOOT, 14.25], &holes, 0.5);
        });
        s.b.rect(s.p.void, f, u0, u1, FOOT, 8.3, -9.0);
        if s.far() {
            continue;
        }
        for h in &holes[..2] {
            for k in 0..6 {
                let u = h[0] + (h[1] - h[0]) * k as f32 / 5.0;
                s.b.rect(bronze, f, u - 0.02, u + 0.02, h[2], h[2] + 0.75, -0.1);
            }
            s.b.rect(bronze, f, h[0], h[1], h[2] + 0.72, h[2] + 0.78, -0.09);
        }
        let metal = copper(s, 0xb8763c);
        s.b.bar(metal, f, mid - 4.2, mid + 4.2, 3.9, 4.02, 0.0, 1.5, 0);
    }
    // Tower.
    let (a, z, out) = (49.4, 60.0, 4.7);
    let holes = [[a + 2.2, z - 2.2, 4.8, 11.6], [a + 2.2, z - 2.2, 0.0, 3.5]];
    let front = f.moved(0.0, 0.0, out);
    let sides = skip::FRONT | skip::BOTTOM | skip::BACK;
    paneled(s, PALE, [a, z], 14.2, |b, wall| {
        pierced(b, wall, &front, [a, z, FOOT, 14.2], &holes, 0.4);
        b.bar(wall, f, a, z, FOOT, 14.2, -5.0, out - 0.01, sides);
    });
    let glass = Glass::Office;
    for h in holes {
        s.p.panes(
            &mut s.b,
            &front,
            glass,
            h,
            -0.3,
            [Vec2::new(3.1, 3.5), Vec2::new(h[0], h[2])],
        );
        if s.far() {
            continue;
        }
        let frame = s.paint(0xc4c8c8);
        for k in 0..=6 {
            let u = h[0] + (h[1] - h[0]) * k as f32 / 6.0;
            s.b.rect(frame, &front, u - 0.03, u + 0.03, h[2], h[3], -0.26);
        }
        let rows = ((h[3] - h[2]) / 1.15).round() as u32;
        for k in 0..=rows {
            let v = h[2] + (h[3] - h[2]) * k as f32 / rows as f32;
            s.b.rect(frame, &front, h[0], h[1], v - 0.03, v + 0.03, -0.25);
        }
    }
    // Windows wrap around the corners.
    let ends = [
        Frame {
            o: f.at(z, 0.0, out),
            r: -f.n,
            up: Vec3::Z,
            n: f.r,
        },
        Frame {
            o: f.at(a, 0.0, 0.0),
            r: f.n,
            up: Vec3::Z,
            n: -f.r,
        },
    ];
    if !s.far() {
        for q in &ends {
            let w = Window::new(glass, rgb(0xc4c8c8), 2, 6);
            crate::facades::window(&mut s.b, s.p, q, [1.2, 3.6, 4.8, 11.6], 0.03, &w, s.detail);
        }
        s.p.logo(
            &mut s.b,
            &front.moved((a + z) / 2.0, 13.2, 0.06),
            Logo::OlderRed,
            0.95,
        );
        let plate = front.moved((a + z) / 2.0, 4.0, 0.03);
        s.b.bar(s.p.steel, &plate, -1.6, 1.6, 0.0, 0.42, -0.03, 0.0, 0);
        let t = Text::new(Font::Sans, 0.2, rgb(0x2a2a2a)).align(Align::Center);
        s.p.label(
            &mut s.b,
            &plate.moved(0.0, 0.11, 0.004),
            "605 Johnson Road",
            &t,
        );
    }
    vault(
        s,
        &f.moved((a + z) / 2.0, 14.2, 0.0),
        5.9,
        4.0,
        [-5.4, out + 0.7],
    );
}

/// Copper barrel roof with a glazed end.
fn vault(s: &mut Stage, f: &Frame, half: f32, rise: f32, [d0, d1]: [f32; 2]) {
    let metal = copper(s, 0xc07a44);
    let n = if s.far() { 6 } else { 16 };
    // Part of a circle through the eaves and the crown.
    let r = (half * half + rise * rise) / (2.0 * rise);
    let span = (half / r).asin();
    let at = |i: usize, grow: f32| {
        let a = -span + 2.0 * span * i as f32 / n as f32;
        Vec2::new(a.sin(), a.cos()) * (r + grow) - Vec2::Y * (r - rise)
    };
    let mut end = vec![];
    for i in 0..n {
        let [p, q] = [at(i, 0.0), at(i + 1, 0.0)];
        s.b.quad(
            metal,
            [
                f.at(p.x, p.y, d1),
                f.at(q.x, q.y, d1),
                f.at(q.x, q.y, d0),
                f.at(p.x, p.y, d0),
            ],
        );
        end.push([p, q]);
    }
    let blue = s.p.glass(Glass::Blue);
    let glass = f.moved(0.0, 0.0, d1 - 0.6);
    for [p, q] in &end {
        s.b.quad(
            blue,
            [
                glass.at(p.x, 0.0, 0.0),
                glass.at(q.x, 0.0, 0.0),
                glass.at(q.x, q.y, 0.0),
                glass.at(p.x, p.y, 0.0),
            ],
        );
    }
    if s.far() {
        return;
    }
    let dark = s.paint(0x2c2b2b);
    for [p, q] in &end {
        let low = 0.86;
        let edge = [
            f.at(p.x * low, p.y * low - 0.1, d1),
            f.at(q.x * low, q.y * low - 0.1, d1),
            f.at(q.x, q.y, d1),
            f.at(p.x, p.y, d1),
        ];
        s.b.quad(dark, edge);
    }
    s.b.bar(dark, f, -half, half, -0.15, 0.12, d0, d1, 0);
    s.b.rect(
        s.matte(0xa5a7a6),
        &glass,
        -1.0,
        1.0,
        0.12,
        rise - 0.75,
        0.05,
    );
    for u in [-4.0, -2.6, 2.6, 4.0] {
        let top = (r * r - u * u).sqrt() - (r - rise);
        s.b.rect(
            s.paint(0xc4c8c8),
            &glass,
            u - 0.04,
            u + 0.04,
            0.0,
            top,
            0.04,
        );
    }
    if s.near() {
        // Standing seams.
        let m = ((d1 - d0) / 0.6) as usize;
        for k in 0..=m {
            let d = d0 + (d1 - d0) * k as f32 / m as f32;
            let path: Vec<Vec3> = (0..=n)
                .map(|i| at(i, 0.02))
                .map(|p| f.at(p.x, p.y, d))
                .collect();
            s.b.pipe(metal.shaded(0.8), &path, 0.03, 3);
        }
    }
}

/// Corner tower with glass on both sides of the corner at `f`'s left end.
fn stair_tower(s: &mut Stage, f: &Frame, top: f32) {
    const W: f32 = 8.5;
    paneled(s, PALE, [0.0, W], top, |b, wall| {
        b.bar(wall, f, 0.0, W, FOOT, top, -W, 0.0, skip::BOTTOM);
    });
    let left = Frame {
        o: f.at(0.0, 0.0, -W),
        r: f.n,
        up: Vec3::Z,
        n: -f.r,
    };
    let w = Window::new(Glass::Office, rgb(0xc4c8c8), 4, 9);
    for (q, u) in [(f, [0.6, 6.4]), (&left, [2.1, 7.9])] {
        crate::facades::window(
            &mut s.b,
            s.p,
            q,
            [u[0], u[1], 0.4, top - 1.6],
            0.03,
            &w,
            s.detail,
        );
    }
    s.lamp(f.at(3.0, 6.0, 1.5), [1.0, 0.8, 0.55], 260.0, 18.0);
}

/// Wall over the tracks, which holds the clock.
fn clock_wall(s: &mut Stage, f: &Frame, length: f32) {
    let half = 1.5 * PANEL;
    let top = 15.3;
    let rows = [2.0, 5.0, 7.0, 10.0].map(|k| top - k * PANEL);
    let [pane, sill, head, low] = rows;
    let q = f.moved(CLOCK, 0.0, 0.0);
    let len = length - CLOCK;
    let mut holes = Vec::new();
    for c in DIGITS {
        holes.push([c - half, c + half, sill, pane]);
        holes.push([c - half, c + half, low, head]);
    }
    let side = Frame {
        o: q.at(len, 0.0, 0.0),
        r: -f.n,
        up: Vec3::Z,
        n: f.r,
    };
    paneled(s, PALE, [0.0, len], top, |b, wall| {
        pierced(b, wall, &q, [0.0, len, TUNNEL, top], &holes, 0.6);
        // Two panels wide in reality, but the map's outer track runs about
        // 2 m too close to the corner.
        for u in [[0.0, 3.0 * PANEL], [len - 0.3, len]] {
            b.bar(wall, &q, u[0], u[1], FOOT, TUNNEL, -0.6, 0.0, skip::CAPS);
        }
        // The wall turns the corner, and steps down.
        for (a, z, h) in [(0.0, 5.0, top), (5.0, 15.0, top - 3.0 * PANEL)] {
            let (a, z) = (a * PANEL, z * PANEL);
            b.bar(wall, &side, a, z, TUNNEL, h, -0.6, 0.02, skip::BOTTOM);
        }
    });
    // Brown panels between the windows.
    paneled(s, 0xa67c58, [0.0, len], top, |b, brown| {
        for w in DIGITS.windows(2) {
            b.rect(brown, &q, w[0] + half, w[1] - half, TUNNEL, pane, 0.012);
        }
        for c in DIGITS {
            b.rect(brown, &q, c - half, c + half, head, sill, 0.012);
            b.rect(brown, &q, c - half, c + half, TUNNEL, low, 0.012);
        }
    });
    for h in holes.iter().skip(1).step_by(2) {
        let w = Window::new(Glass::Dark, rgb(0x2c2e30), 2, 2);
        crate::facades::window(&mut s.b, s.p, &q, *h, -0.35, &w, s.detail);
    }
    clock(s, &q);
}

/// Stained glass clock by Ball-Nogues Studio: aqua panes with segments that
/// turn milky white.
fn clock(s: &mut Stage, f: &Frame) {
    let half = 1.5 * PANEL;
    let v = 15.3 - 3.5 * PANEL;
    let aqua = srgb(0x98d4d5);
    let pane = s.m.custom("jeffco-clock-pane", |_| Material {
        double_sided: true,
        emissive: aqua.map(|c| c * 3.0),
        weathered: false,
        ..Material::plain(aqua, 0.5)
    });
    let lit = s.m.custom("jeffco-clock-lit", |_| Material {
        double_sided: true,
        emissive: srgb(0xfff3dc).map(|c| c * 1500.0),
        weathered: false,
        ..Material::plain(srgb(0xfffaf0), 0.6)
    });
    let digits = Digits {
        places: DIGITS,
        size: [1.0, 1.85],
        slant: -0.35,
        stroke: 0.2,
        colon: false,
        on: lit.into(),
    };
    let at = f.moved(0.0, v, -0.16);
    for u in DIGITS {
        s.b.rect(pane, &at, u - half, u + half, -half, half, -0.03);
    }
    s.clocks
        .push((at.moved(0.0, 0.0, 0.03), Style::Digits(digits.clone())));
    if s.far() {
        return;
    }
    let white = s.paint(0xd4dcdc);
    let sheet = Skin::new(s.m.sheet, rgb(0xb9ad8c));
    digits.outline(&mut s.b, sheet, &at, 0.022);
    let bars = Skin::new(s.m.sheet, rgb(0x9fb4b4));
    for u in DIGITS {
        let c = at.moved(u, 0.0, 0.0);
        for [a, z, low, top] in [
            [-half, half, -half, 0.08 - half],
            [-half, half, half - 0.08, half],
            [-half, 0.08 - half, -half, half],
            [half - 0.08, half, -half, half],
        ] {
            s.b.bar(white, &c, a, z, low, top, -0.06, 0.08, 0);
        }
        // Glazing bars climb to the right, 0.72 m apart.
        for k in -2..=2 {
            let y = k as f32 * 0.98;
            let slope = 1.25;
            let back = |v: f32| (v - y) / slope;
            let x0 = back(-half).max(-half);
            let x1 = back(half).min(half);
            if x1 <= x0 {
                continue;
            }
            let (p, q) = (Vec2::new(x0, y + x0 * slope), Vec2::new(x1, y + x1 * slope));
            let t = (q - p).normalize().perp() * 0.022;
            s.b.quad(
                bars,
                [p - t, q - t, q + t, p + t].map(|w| c.at(w.x, w.y, 0.012)),
            );
        }
    }
}

/// Concrete walls, ceiling, and lamps around the tracks.
fn tunnel(s: &mut Stage, g: &Garage, [front, back]: [Vec2; 2], concrete: Skin) {
    let [_, w, bend, south, _] = g.corners;
    let ring: Polygon = polygon(&[front, w, bend, south, back]);
    s.b.floor(concrete, &ring, TUNNEL, false);
    let f = upright(back, front);
    // Seen from the tracks, to the southwest.
    let f = f.flipped().moved(-back.distance(front), 0.0, 0.0);
    let len = back.distance(front);
    // The wall follows the bend of the inner track.
    let line = [front, Vec2::new(-33.5, -29.5), Vec2::new(5.5, -54.5), back];
    for w in line.windows(2) {
        let q = upright(w[0], w[1]);
        s.b.rect(concrete, &q, 0.0, w[0].distance(w[1]), FOOT, TUNNEL, 0.0);
    }
    for (a, z) in [(bend, w), (south, bend)] {
        let q = upright(a, z).moved(0.0, 0.0, 0.05);
        s.b.rect(concrete, &q, 0.0, a.distance(z), FOOT, TUNNEL, 0.0);
    }
    let n = (len / 9.0) as usize;
    for i in 0..n {
        let u = len * (i as f32 + 0.5) / n as f32;
        let q = shelf_down(&f, 5.0, TUNNEL - 0.05);
        s.b.rect(
            s.p.lamp(Lamp::Ceiling),
            &q,
            u - 0.6,
            u + 0.6,
            -0.12,
            0.12,
            0.0,
        );
        if i % 2 == 0 {
            s.lamp(f.at(u, TUNNEL - 0.4, 5.0), [1.0, 0.95, 0.86], 220.0, 16.0);
        }
    }
}

/// Small roof on four posts beside the platforms, with glass behind.
fn shelter(s: &mut Stage) {
    let iron = s.paint(0x17181a);
    let o = Vec2::new(-81.1, 4.65);
    let z = s.ground(o);
    let f = upright(o, o + Vec2::new(-4.3, 2.6)).moved(0.0, z, 0.0);
    s.b.bar(iron, &f, -2.8, 2.8, 2.55, 2.7, -1.2, 1.2, 0);
    for (u, d) in [(-2.4, -0.8), (2.4, -0.8), (-2.4, 0.8), (2.4, 0.8)] {
        s.b.bar(
            iron,
            &f,
            u - 0.05,
            u + 0.05,
            -0.2,
            2.55,
            d - 0.05,
            d + 0.05,
            skip::CAPS,
        );
    }
    s.b.rect(s.p.clear, &f, -2.35, 2.35, 0.2, 2.3, -0.8);
}

/// Steel cabinets for signals, painted with hills in purple and green.
fn cabinets(s: &mut Stage) {
    let along = Vec2::new(0.84, -0.54);
    for (at, size) in [
        ([-65.9, -7.1], [5.6, 2.9, 3.0]),
        ([-71.1, -4.8], [1.9, 2.0, 2.1]),
        ([-74.0, -2.2], [3.2, 2.4, 2.5]),
    ] {
        let o = Vec2::from(at);
        let z = s.ground(o);
        let [w, d, h] = size;
        let (x, y) = (along * w / 2.0, along.perp() * d / 2.0);
        let ring = [o - x - y, o + x - y, o + x + y, o - x + y];
        let gray = s.paint(0xa9adb0);
        let sky = s.paint(0xb4c8ea);
        s.b.floor(gray, &polygon(&ring), z + h, true);
        for i in 0..4 {
            let (a, e) = (ring[i], ring[(i + 1) % 4]);
            let f = upright(a, e).moved(0.0, z, 0.0);
            let len = a.distance(e);
            s.b.rect(sky, &f, 0.0, len, -0.3, h, 0.0);
            if !s.near() {
                continue;
            }
            for (color, base, swing, out) in
                [(0x6d3f9c, 0.5, 0.1, 0.006), (0x8fc22e, 0.3, 0.13, 0.012)]
            {
                let skin = s.paint(color);
                let hill = |u: f32| {
                    let v = base + swing * (u * 1.7 + base * 9.0 + i as f32).sin();
                    f.at(u, h * v, out)
                };
                let n = 8;
                for k in 0..n {
                    let [u, v] = [k, k + 1].map(|k| len * k as f32 / n as f32);
                    let low = |u: f32| f.at(u, 0.0, out);
                    s.b.quad(skin, [low(u), low(v), hill(v), hill(u)]);
                }
            }
        }
    }
}

/// Aluminum house for signal equipment between the tracks, its long side
/// across them.
fn signal_house(s: &mut Stage) {
    let o = Vec2::new(-75.0, -17.0);
    let along = Vec2::new(0.504, 0.864);
    let [w, d, eave, rise]: [f32; 4] = [3.06, 2.46, 2.05, 0.35];
    let z = s.ground(o) + 0.25;
    let metal = s.tint(Surface::MetalPainted, 0xa9aaa7);
    let seam = s.tint(Surface::MetalPainted, 0x858785);
    let dark = s.paint(0x2b2d2f);
    let (x, y) = (along * w / 2.0, along.perp() * d / 2.0);
    let ring = [o - x - y, o + x - y, o + x + y, o - x + y];
    let [east, north, west, south] = std::array::from_fn(|i| {
        let f = upright(ring[i], ring[(i + 1) % 4]);
        f.moved(0.0, z, 0.0)
    });
    s.b.floor(dark, &polygon(&ring), z, false);
    for (f, len) in [(&east, w), (&north, d), (&west, w), (&south, d)] {
        // Skids
        s.b.bar(dark, f, 0.1, len - 0.1, -0.5, 0.0, -0.2, -0.1, 0);
        s.b.rect(metal, f, 0.0, len, 0.0, eave, 0.0);
        if s.near() {
            let n = (len / 0.44).round() as usize;
            for i in 1..n {
                let u = len * i as f32 / n as f32;
                s.b.bar(seam, f, u - 0.012, u + 0.012, 0.0, eave, 0.0, 0.012, 0);
            }
        }
    }
    for f in [&north, &south] {
        let gable = [
            f.at(0.0, eave, 0.0),
            f.at(d, eave, 0.0),
            f.at(d / 2.0, eave + rise, 0.0),
        ];
        s.b.tri(metal, gable);
    }
    let drop = 0.06 * rise / (d / 2.0);
    for f in [&east, &west] {
        let roof = [
            f.at(-0.05, eave - drop, 0.06),
            f.at(w + 0.05, eave - drop, 0.06),
            f.at(w + 0.05, eave + rise, -d / 2.0),
            f.at(-0.05, eave + rise, -d / 2.0),
        ];
        s.b.quad(metal, roof);
    }
    if s.near() {
        for u in [d / 2.0 - 0.2, d / 2.0 + 0.2] {
            let v = eave + 0.03;
            s.b.bar(metal, &north, u - 0.12, u + 0.12, v, v + 0.16, 0.0, 0.1, 0);
        }
        let [l, r] = [d / 2.0 - 0.45, d / 2.0 + 0.45];
        s.b.bar(seam, &south, l - 0.04, r + 0.04, 0.02, 1.96, 0.0, 0.02, 0);
        s.b.bar(metal, &south, l, r, 0.06, 1.92, 0.0, 0.035, 0);
        s.b.bar(dark, &south, r - 0.12, r - 0.08, 0.9, 1.1, 0.03, 0.08, 0);
    }
}

/// Foot and height of the wall of carved rock across from the platforms.
const ROCK: [[f32; 3]; 11] = [
    [-65.0, -32.6, 8.1],
    [-68.0, -30.0, 8.0],
    [-86.0, -22.1, 7.1],
    [-96.4, -12.4, 5.6],
    [-106.6, -5.9, 4.2],
    [-121.5, 3.5, 2.6],
    [-137.3, 13.5, 1.9],
    [-150.4, 21.8, 2.0],
    [-167.3, 32.4, 2.8],
    [-184.9, 43.3, 6.0],
    [-194.0, 48.8, 7.3],
];

/// Carved rock beside the outer track, and the black fence on top.
fn rock_wall(s: &mut Stage) {
    let rock = s.tint(Surface::Rock, 0xb09a80);
    let earth = Skin::from(Surface::Grass);
    let iron = s.paint(0x17181a);
    let mesh = Skin::new(s.p.chain_link, rgb(0x303236));
    let step = if s.near() { 2.6 } else { 9.0 };
    let mut tops = Vec::new();
    for w in ROCK.windows(2) {
        let [a, z] = [w[0], w[1]].map(Vec3::from);
        let n = (a.truncate().distance(z.truncate()) / step).ceil() as usize;
        tops.extend((0..n).map(|i| a.lerp(z, i as f32 / n as f32)));
    }
    tops.push(ROCK[ROCK.len() - 1].into());
    let mut rng = Rng::at(ROCK[0][0], ROCK[0][1]);
    // Each column bulges by a different amount at each of its four heights.
    let columns: Vec<[Vec3; 4]> = tops
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let (a, z) = (tops[i.saturating_sub(1)], tops[(i + 1).min(tops.len() - 1)]);
            let out = upright(a.truncate(), z.truncate()).n;
            std::array::from_fn(|k| {
                let t = k as f32 / 3.0;
                let v = -1.5 + (p.z + 1.5) * t;
                p.truncate().extend(v) + out * (0.85 - 0.6 * t + rng.range(-0.28, 0.28))
            })
        })
        .collect();
    for (i, w) in columns.windows(2).enumerate() {
        let [a, z] = [&w[0], &w[1]];
        for k in 0..3 {
            let tone = rock.shaded(rng.range(0.9, 1.03));
            s.b.quad(tone, [a[k], z[k], z[k + 1], a[k + 1]]);
        }
        let f = upright(tops[i].truncate(), tops[i + 1].truncate());
        let [p, q] = [a[3], z[3]];
        let behind = |p: Vec3, d: f32| {
            let r = p - f.n * d;
            r.with_z(p.z.min(s.ground(r.truncate()) + 0.1))
        };
        let (l, r) = (behind(p, 5.0), behind(q, 5.0));
        let ledge = [p - f.n * 1.2, q - f.n * 1.2];
        s.b.quad(rock, [p, q, ledge[1], ledge[0]]);
        s.b.quad(earth, [ledge[0], ledge[1], r, l]);
        if s.far() {
            continue;
        }
        let up = |p: Vec3, v: f32| p - f.n * 0.6 + Vec3::Z * v;
        let quad = [up(p, 0.1), up(q, 0.1), up(q, 1.8), up(p, 1.8)];
        s.b.quad(mesh, quad);
        s.b.quad(mesh, [quad[1], quad[0], quad[3], quad[2]]);
        s.b.tube(iron, up(p, -0.2), up(p, 2.0), 0.06, 0.06, 4, false);
        for v in [0.15, 1.85] {
            s.b.tube(iron, up(p, v), up(q, v), 0.035, 0.035, 4, false);
        }
    }
}

/// Bell lamps on hooks along the edge of the roof.
fn lamps(s: &mut Stage, g: &Garage, f: &Frame, length: f32) {
    if s.far() {
        return;
    }
    let iron = s.paint(0x1e1f20);
    let n = 7;
    for i in 0..n {
        let u = 14.0 + (length - 36.0) * i as f32 / (n - 1) as f32;
        if (38.0..73.0).contains(&u) {
            continue;
        }
        let deck = g.deck(f.at(u, 0.0, 0.0).truncate());
        let foot = f.at(u, deck, -1.0);
        s.b.tube(iron, foot, foot + Vec3::Z * 5.2, 0.09, 0.06, 6, false);
        for side in [-1.0f32, 1.0] {
            let path: Vec<Vec3> = (0..=6)
                .map(|k| {
                    let a = k as f32 / 6.0 * std::f32::consts::PI;
                    let r = 0.45;
                    f.at(
                        u + side * r * (1.0 - a.cos()),
                        deck + 5.2 + r * a.sin(),
                        -1.0,
                    )
                })
                .collect();
            s.b.pipe(iron, &path, 0.035, 4);
            let head = f.at(u + side * 0.9, deck + 4.72, -1.0);
            s.b.lathe(
                iron,
                head,
                &[(0.32, 0.0), (0.26, 0.12), (0.1, 0.32), (0.05, 0.5)],
                10,
            );
            s.b.lathe(s.p.lamp(Lamp::Warm), head, &[(0.0, 0.0), (0.24, 0.03)], 10);
        }
        s.lamp(foot + Vec3::Z * 4.5, [1.0, 0.84, 0.62], 700.0, 26.0);
    }
}
