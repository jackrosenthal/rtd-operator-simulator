//! Showrooms, libraries, and halls modeled from photos of each front.

use std::f32::consts::FRAC_PI_2;

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::civic::sign;
use super::forms::{archivolt, bulbs, column, stairs, us_flag};
use super::massing::RoofShape;
use super::neon;
use super::stage::Stage;
use super::style::{Finish, Glow, Pattern};
use crate::facades::{self, Fill, Opening, Window};
use crate::kit::{Frame, Rng, Skin, ring as points, skip};
use crate::palette::{Font, Glass};

pub fn solid(surface: &str, color: &str, roof: &str) -> Finish {
    Finish {
        pattern: Pattern::Solid,
        surface: surface.into(),
        color: color.into(),
        roof: Some(roof.into()),
        ..Finish::default()
    }
}

/// Every wall of a ring that is at least `min` long, with the length.
pub fn sides(ring: &[Vec2], min: f32) -> Vec<(Frame, f32)> {
    (0..ring.len())
        .filter_map(|i| {
            let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
            let w = a.distance(z);
            (w >= min).then(|| (Frame::wall(a.extend(0.0), z.extend(0.0)), w))
        })
        .collect()
}

/// Slender spire with a knob, on a parapet.
fn pinnacle(s: &mut Stage, skin: Skin, at: Vec3, h: f32) {
    let r = h * 0.13;
    if s.far() {
        return;
    }
    let sides = if s.near() { 8 } else { 4 };
    let shape = [
        (r, 0.0),
        (r, h * 0.35),
        (r * 1.5, h * 0.4),
        (r * 0.6, h * 0.5),
        (r * 0.35, h * 0.72),
        (r * 1.1, h * 0.8),
        (r * 0.5, h * 0.9),
        (0.0, h),
    ];
    s.b.lathe(skin, at, &shape, sides);
}

/// Gothic auto showroom in cream terra-cotta, 10th Avenue and Broadway.
pub fn sports_castle(s: &mut Stage) {
    let (cream, joint) = (0xdcd4bc, 0xb9b097);
    let (x0, x1, y0) = (-18.3, 17.6, -51.4);
    let split = -4.5;
    // The showroom, a plain rear wing on 10th, and a low annex to the north.
    let castle = points(&[[x0, y0], [5.5, y0], [5.5, split], [x0, split]]);
    let rear = points(&[[5.5, y0 + 0.6], [x1, y0 + 0.6], [x1, 26.0], [5.5, 26.0]]);
    let annex = points(&[
        [x0 + 0.8, split],
        [5.5, split],
        [5.5, 26.0],
        [18.3, 26.0],
        [18.3, 46.0],
        [9.0, 46.0],
        [9.0, 51.4],
        [x0 + 0.8, 51.4],
    ]);
    s.volume(
        &solid("ConcretePanel", "d8d0b8", "8a8780"),
        &castle,
        [0.0, 14.6],
        RoofShape::Flat,
        0.0,
    );
    let gray = Finish {
        pattern: Pattern::Grid,
        bay: 3.4,
        story: 3.9,
        window: [1.5, 1.3],
        ..solid("Stucco", "b9bbbc", "8a8780")
    };
    s.volume(&gray, &rear, [0.0, 12.2], RoofShape::Flat, 0.0);
    let glassy = Finish {
        pattern: Pattern::Grid,
        bay: 5.2,
        story: 4.3,
        window: [4.0, 2.7],
        glass: "Shop".into(),
        ..solid("Stucco", "dcdcd8", "8a8780")
    };
    s.volume(&glassy, &annex, [0.0, 8.6], RoofShape::Flat, 0.0);
    let west = Frame::wall(Vec3::new(x0, split, 0.0), Vec3::new(x0, y0, 0.0));
    let south = Frame::wall(Vec3::new(x0, y0, 0.0), Vec3::new(5.5, y0, 0.0));
    let (stone, dark) = (
        s.tint(Surface::ConcretePanel, cream),
        s.tint(Surface::ConcretePanel, joint),
    );
    // The tower bay stands on the corner.
    let long = split - y0;
    let tower = 8.6;
    let bay = (long - tower) / 5.0;
    let short = (5.5 - x0 - tower) / 2.0;
    s.block(
        &solid("ConcretePanel", "d8d0b8", "8a8780"),
        &west,
        [long - tower, long],
        [14.0, 17.6],
        [-tower, 0.0],
    );
    for i in 0..5 {
        let door = i == 3;
        showroom_bay(s, &west, [stone, dark], i as f32 * bay, bay, false, door);
    }
    showroom_bay(s, &west, [stone, dark], long - tower, tower, true, false);
    showroom_bay(s, &south, [stone, dark], 0.0, tower, true, false);
    for i in 0..2 {
        let u = tower + i as f32 * short;
        showroom_bay(s, &south, [stone, dark], u, short, false, false);
    }
    if s.near() {
        let at = west.at(3.5 * bay, 4.4, 1.0);
        s.lamp(at, [1.0, 0.86, 0.66], 260.0, 14.0);
        s.lamp(
            south.at(tower / 2.0, 4.4, 1.0),
            [1.0, 0.86, 0.66],
            260.0,
            14.0,
        );
    }
}

/// One bay of the showroom from `u0`: a wide arch below, two floors of three
/// windows, tracery, and pinnacles.
fn showroom_bay(
    s: &mut Stage,
    f: &Frame,
    [stone, dark]: [Skin; 2],
    u0: f32,
    w: f32,
    tall: bool,
    door: bool,
) {
    let mid = u0 + w / 2.0;
    let top = if tall { 17.6 } else { 14.6 };
    let (floors, frieze) = ([[6.9, 9.5], [10.4, 12.9]], 13.0);
    let half = w / 2.0 - 0.75;
    let glass = s.p.glass(Glass::Office);
    if s.far() {
        let shop = s.p.glass(Glass::Shop);
        s.b.rect(shop, f, mid - half, mid + half, 0.5, 4.6, 0.02);
        for [a, z] in floors {
            s.b.rect(glass, f, mid - half, mid + half, a, z, 0.02);
        }
        return;
    }
    let g = f.moved(mid, 0.0, 0.0);
    // The arch is flatter than a semicircle, so squeeze the frame.
    let steps = if s.near() { 14 } else { 8 };
    let spring = 3.2;
    let rise = 1.7;
    let arc: Vec<[f32; 2]> = (0..=steps)
        .map(|i| {
            let x = 1.0 - 2.0 * i as f32 / steps as f32;
            [
                half * x,
                spring + rise * (1.0 - x.abs().powf(2.4)).powf(0.6),
            ]
        })
        .collect();
    let shop = s.p.glass(Glass::Shop);
    s.b.rect(shop, &g, -half, half, 0.55, spring, 0.03);
    for a in arc.windows(2) {
        let at = |p: [f32; 2], v: f32, d: f32| g.at(p[0], v, d);
        let ([_, v0], [_, v1]) = (a[0], a[1]);
        s.b.quad(
            shop,
            [
                at(a[1], spring, 0.03),
                at(a[0], spring, 0.03),
                at(a[0], v0, 0.03),
                at(a[1], v1, 0.03),
            ],
        );
        // Molding, with the soffit below.
        s.b.quad(
            stone,
            [
                at(a[1], v1, 0.45),
                at(a[0], v0, 0.45),
                at(a[0], v0 + 0.42, 0.45),
                at(a[1], v1 + 0.42, 0.45),
            ],
        );
        s.b.quad(
            dark,
            [
                at(a[1], v1, 0.03),
                at(a[0], v0, 0.03),
                at(a[0], v0, 0.45),
                at(a[1], v1, 0.45),
            ],
        );
    }
    s.b.bar(dark, &g, -half, half, 0.0, 0.55, 0.0, 0.2, skip::BACK);
    let frame = s.paint(0x3c3a36);
    if s.near() {
        let n = 4;
        for i in 1..n {
            let u = -half + 2.0 * half * i as f32 / n as f32;
            s.b.bar(
                frame,
                &g,
                u - 0.04,
                u + 0.04,
                0.55,
                4.6,
                0.03,
                0.12,
                skip::BACK,
            );
        }
        s.b.bar(
            frame,
            &g,
            -half,
            half,
            3.1,
            3.2,
            0.03,
            0.12,
            skip::BACK | skip::ENDS,
        );
        if door {
            for u in [-1.0, 0.0] {
                s.b.bar(frame, &g, u, u + 0.06, 0.0, 2.5, 0.12, 0.2, skip::BACK);
            }
            s.b.bar(frame, &g, -1.0, 1.06, 2.45, 2.55, 0.12, 0.2, skip::BACK);
        }
        // Ogee over the arch, up to a finial on the band.
        for side in [-1.0, 1.0] {
            let path: Vec<Vec3> = (0..=6)
                .map(|i| {
                    let t = i as f32 / 6.0;
                    let u = side * half * 0.62 * (1.0 - t).powf(1.4);
                    g.at(u, 5.0 + 1.5 * t * t + 0.25 * t, 0.5)
                })
                .collect();
            s.b.pipe(stone, &path, 0.09, 5);
        }
        pinnacle(s, stone, g.at(0.0, 6.3, 0.42), 1.5);
    }
    // Bands of tracery: a dark ground behind raised loops.
    let mut bands = vec![[5.7, 6.7], [9.6, 10.3], [frieze + 0.1, top - 0.55]];
    if tall {
        bands[2][0] = 13.4;
    }
    for [a, z] in bands {
        s.b.rect(dark, &g, -half, half, a, z, 0.03);
        for v in [a, z] {
            s.b.bar(
                stone,
                &g,
                -half,
                half,
                v - 0.07,
                v + 0.07,
                0.0,
                0.24,
                skip::BACK | skip::ENDS,
            );
        }
        if !s.near() {
            continue;
        }
        let n = if z - a > 1.2 { 6 } else { 9 };
        let step = 2.0 * half / n as f32;
        for i in 0..n {
            let u = -half + (i as f32 + 0.5) * step;
            let loops = if tall && z - a > 2.0 { 2 } else { 1 };
            let h = (z - a) / loops as f32;
            for k in 0..loops {
                let v = a + k as f32 * h;
                let r = step * 0.42;
                archivolt(
                    &mut s.b,
                    stone,
                    &g,
                    [u, v + 0.05],
                    r * 1.5,
                    v + (h - r).max(h * 0.45),
                    r * 0.32,
                    [0.03, 0.17],
                    6,
                );
            }
        }
    }
    for [a, z] in floors {
        let each = 2.0 * half / 3.0;
        for i in 0..3 {
            let u = -half + (i as f32 + 0.5) * each;
            s.b.rect(glass, &g, u - each * 0.4, u + each * 0.4, a, z, 0.02);
            if s.near() {
                let o = [u - each * 0.4, u + each * 0.4];
                for x in [o[0], o[1] - 0.05, u - 0.025] {
                    s.b.bar(frame, &g, x, x + 0.05, a, z, 0.02, 0.08, skip::BACK);
                }
                s.b.bar(
                    frame,
                    &g,
                    o[0],
                    o[1],
                    z - 0.65,
                    z - 0.6,
                    0.02,
                    0.08,
                    skip::BACK | skip::ENDS,
                );
            }
        }
        for i in 0..=3 {
            let u = -half + i as f32 * each;
            let e = each * 0.1;
            s.b.bar(
                stone,
                &g,
                u - e,
                u + e,
                a - 0.2,
                z + 0.2,
                0.0,
                0.3,
                skip::BACK,
            );
        }
    }
    // Clustered piers rise past the parapet.
    for u in [-w / 2.0, w / 2.0] {
        s.b.bar(
            stone,
            &g,
            u - 0.42,
            u + 0.42,
            0.0,
            top + 0.5,
            0.0,
            0.5,
            skip::BACK,
        );
        if s.near() {
            for d in [-0.24, 0.24] {
                s.b.tube(
                    stone,
                    g.at(u + d, 1.0, 0.5),
                    g.at(u + d, top + 0.5, 0.5),
                    0.13,
                    0.13,
                    6,
                    false,
                );
            }
            s.b.bar(
                dark,
                &g,
                u - 0.55,
                u + 0.55,
                0.0,
                0.95,
                0.0,
                0.72,
                skip::BACK,
            );
        }
        pinnacle(s, stone, g.at(u, top + 0.4, 0.2), 2.5);
    }
    for i in 0..3 {
        let u = -half + 2.0 * half * (i as f32 + 0.5) / 3.0;
        pinnacle(s, stone, g.at(u, top, 0.1), 1.35);
    }
    s.b.bar(
        stone,
        &g,
        -w / 2.0,
        w / 2.0,
        top - 0.5,
        top + 0.05,
        -0.3,
        0.35,
        skip::ENDS,
    );
}

/// Four-story exchange of 1916 in red brick with buff piers, the older tan
/// wing behind, and the two-story saloon.
pub fn livestock_exchange(s: &mut Stage) {
    let main = points(&[[-12.4, -19.9], [2.6, -30.2], [29.4, 8.7], [14.7, 18.8]]);
    let tan = points(&[
        [-7.0, 0.3],
        [-4.6, -8.7],
        [5.9, 6.1],
        [-0.35, 10.4],
        [8.2, 22.8],
        [-2.5, 30.2],
        [-13.4, 14.3],
        [-16.7, 16.5],
        [-21.2, 10.0],
        [-18.3, 8.0],
    ]);
    let saloon = points(&[[-29.4, -8.1], [-18.1, -15.8], [-7.0, 0.3], [-18.3, 8.0]]);
    let roof = "7c7a75";
    let buff = s.tint(Surface::BrickTan, 0xd2c2a0);
    let lime = s.tint(Surface::ConcretePanel, 0xd8ccb2);
    let red = s.tint(Surface::BrickRed, 0x8c5140);
    let brown = s.tint(Surface::BrickRed, 0x6f5143);
    s.volume(
        &solid("BrickRed", "8c5140", roof),
        &main,
        [0.0, 17.0],
        RoofShape::Flat,
        0.0,
    );
    let wing = Finish {
        pattern: Pattern::Grid,
        bay: 3.1,
        story: 4.2,
        window: [1.3, 2.3],
        frame: "4a3c30".into(),
        glass: "Home".into(),
        ..solid("BrickTan", "b0936a", roof)
    };
    s.volume(&wing, &tan, [0.0, 14.4], RoofShape::Flat, 0.0);
    let bar = Finish {
        story: 4.1,
        window: [1.35, 2.2],
        frame: "2a4436".into(),
        ..wing.clone()
    };
    let bar = Finish {
        surface: "BrickRed".into(),
        color: "80503f".into(),
        ..bar
    };
    s.volume(&bar, &saloon, [0.0, 8.6], RoofShape::Flat, 0.0);
    let glass = s.p.glass(Glass::Home);
    let sash = |s: &Stage| {
        let w = Window::new(Glass::Home, crate::kit::rgb(0x26282a), 1, 2);
        w.trimmed(s.tint(Surface::ConcretePanel, 0xd8ccb2))
    };
    for (k, (f, w)) in sides(&main, 10.0).into_iter().enumerate() {
        let g = f.moved(0.0, 0.0, 0.16);
        let front = k == 1;
        // Ground floor in brown brick, below a buff belt.
        let bays = (w / 4.6).round();
        let bay = w / bays;
        let mut low = Vec::new();
        let mut high = Vec::new();
        for i in 0..bays as i32 {
            let u = bay * (i as f32 + 0.5);
            let middle = front && (u - w / 2.0).abs() < 5.6;
            if !middle {
                low.push(Opening::new(u, 1.5, 1.3, 2.5, Fill::Window(sash(s))));
            }
            for story in 0..3 {
                let v = 5.6 + 3.45 * story as f32;
                for d in [-0.95, 0.95] {
                    high.push(Opening::new(u + d, 1.15, v, 2.2, Fill::Window(sash(s))));
                }
            }
        }
        if s.far() {
            s.b.rect(brown, &g, 0.0, w, 0.0, 4.6, 0.0);
            for o in low.iter().chain(&high) {
                s.b.rect(glass, &g, o.u0, o.u1, o.v0, o.v1, 0.03);
            }
        } else {
            facades::punched(&mut s.b, s.p, &g, brown, [0.0, w, 0.0, 4.6], &low, s.detail);
            facades::punched(&mut s.b, s.p, &g, red, [0.0, w, 4.6, 15.0], &high, s.detail);
        }
        facades::cornice(
            &mut s.b,
            &g,
            lime,
            [0.0, w],
            4.5,
            &[(0.35, 0.18), (0.15, 0.3)],
        );
        facades::cornice(
            &mut s.b,
            &g,
            lime,
            [0.0, w],
            14.9,
            &[(0.5, 0.15), (0.25, 0.45), (0.3, 0.75)],
        );
        if s.near() {
            facades::dentils(&mut s.b, &g, lime, [0.0, w], 15.15, [0.22, 0.25, 0.42]);
            for i in 1..8 {
                let v = i as f32 * 0.6;
                s.b.rect(s.p.void, &g, 0.0, w, v, v + 0.035, 0.012);
            }
        }
        s.b.bar(red, &g, 0.0, w, 15.95, 16.9, -0.4, 0.05, skip::BOTTOM);
        s.b.bar(lime, &g, -0.1, w + 0.1, 16.9, 17.1, -0.5, 0.15, 0);
        // Banded buff piers at the corners and beside the end bays.
        let mut piers = vec![0.75, w - 0.75];
        if w > 30.0 {
            piers.extend([bay * 2.0, w - bay * 2.0]);
        } else {
            piers.push(w / 2.0);
        }
        for u in piers {
            s.b.bar(
                buff,
                &g,
                u - 0.72,
                u + 0.72,
                4.95,
                14.9,
                0.0,
                0.22,
                skip::BACK,
            );
            if s.near() {
                for i in 0..13 {
                    let v = 5.6 + i as f32 * 0.7;
                    s.b.rect(s.p.void, &g, u - 0.72, u + 0.72, v, v + 0.05, 0.225);
                }
            }
        }
        if front {
            let m = g.moved(w / 2.0, 0.0, 0.0);
            s.b.bar(lime, &m, -5.4, 5.4, 4.6, 5.3, 0.0, 1.5, skip::BACK);
            s.b.bar(lime, &m, -5.4, 5.4, 14.0, 15.6, 0.0, 1.6, skip::BACK);
            s.b.bar(lime, &m, -4.4, 4.4, 15.6, 16.9, 0.0, 1.2, skip::BACK);
            s.b.bar(lime, &m, -1.6, 1.6, 16.9, 18.4, 0.1, 0.9, 0);
            let round = s.sides(0.55);
            for u in [-4.5, -1.5, 1.5, 4.5] {
                column(&mut s.b, lime, m.at(u, 5.3, 0.85), 0.52, 8.7, round, false);
            }
            for u in [-3.2, 0.0, 3.2] {
                super::civic::arched_window(s, &m, brown, u, [0.2, 2.6], 2.0, 0.35, 3);
            }
            let at = [0.0, 14.5, 1.62];
            sign(s, &m, at, Font::Sans, 0.42, 0x5a5040, "LIVE STOCK EXCHANGE");
            us_flag(s, m.at(0.0, 18.4, 0.4), 9.0);
            if s.near() {
                for u in [-1.6, 1.6] {
                    s.b.tube(
                        s.p.steel,
                        m.at(u, 0.0, 1.4),
                        m.at(u, 2.7, 1.4),
                        0.05,
                        0.05,
                        6,
                        false,
                    );
                    let globe = m.at(u, 2.9, 1.4);
                    s.b.sphere(s.m.board, globe, 0.2, 8);
                    s.lamp(globe, [1.0, 0.85, 0.62], 90.0, 9.0);
                }
            }
        }
    }
    // Saloon signs, the copper downspouts, and the fire escape.
    let (f, w) = sides(&saloon, 5.0)[0];
    let white = s.paint(0xf0ece2);
    s.b.bar(white, &f, w * 0.3, w * 0.7, 7.0, 9.4, 0.0, 0.12, skip::BACK);
    let c = f.moved(w / 2.0, 0.0, 0.13);
    sign(
        s,
        &c,
        [0.0, 8.5, 0.0],
        Font::Poster,
        0.62,
        0xb02a26,
        "STOCKYARD SALOON",
    );
    let small = "GREAT FOOD   COLD BEER";
    sign(s, &c, [0.0, 7.6, 0.0], Font::Poster, 0.4, 0x2a3f80, small);
    if s.near() {
        let copper = s.paint(0x9a5a3a);
        for (g, w) in sides(&saloon, 10.0) {
            for u in [0.6, w - 0.6] {
                s.b.tube(
                    copper,
                    g.at(u, 0.2, 0.1),
                    g.at(u, 8.2, 0.1),
                    0.07,
                    0.07,
                    6,
                    false,
                );
            }
        }
        let steps = s.paint(0x24282a);
        let (g, _) = sides(&tan, 15.0)[1];
        for k in 0..3 {
            let v = 4.2 * k as f32 + 4.3;
            s.b.bar(steps, &g, 3.0, 8.0, v, v + 0.08, 0.0, 1.3, 0);
            for h in [0.5, 1.0] {
                s.b.bar(steps, &g, 3.0, 8.0, v + h, v + h + 0.04, 1.26, 1.3, 0);
            }
            if k < 2 {
                s.b.tube(
                    steps,
                    g.at(3.4, v, 1.0),
                    g.at(7.4, v + 4.2, 1.0),
                    0.07,
                    0.07,
                    4,
                    false,
                );
            }
        }
    }
}

/// Sandstone wings under red tile, with a limestone portico to the west.
pub fn norlin(s: &mut Stage) {
    let stone = Finish {
        pattern: Pattern::Grid,
        bay: 4.0,
        story: 4.6,
        window: [1.5, 2.7],
        frame: "e4dac6".into(),
        lights: 2,
        ..solid("Sandstone", "ffffff", "9c5a42")
    };
    let wing = |a: [f32; 2], z: [f32; 2]| points(&[a, [z[0], a[1]], z, [a[0], z[1]]]);
    // Klauder's library to the west, with a round reading room behind, and the
    // addition to the east.
    let north = wing([-46.4, 19.2], [-33.0, 45.0]);
    let south = wing([-46.5, -45.0], [-33.0, -19.1]);
    let middle = wing([-41.9, -21.0], [-14.0, 24.0]);
    s.volume(&stone, &north, [0.0, 18.0], RoofShape::Hipped, 4.0);
    s.volume(&stone, &south, [0.0, 18.0], RoofShape::Hipped, 4.0);
    s.volume(&stone, &middle, [0.0, 22.0], RoofShape::Gabled, 4.5);
    let sides_of_court = [
        wing([-33.5, 30.0], [6.0, 45.0]),
        wing([-33.5, -44.7], [10.0, -21.0]),
    ];
    for ring in &sides_of_court {
        s.volume(&stone, ring, [0.0, 17.6], RoofShape::Hipped, 4.0);
    }
    let round: Vec<Vec2> = (0..=12)
        .map(|i| {
            let a = (i as f32 / 12.0 - 0.5) * std::f32::consts::PI;
            Vec2::new(-14.5, 2.0) + Vec2::from_angle(a) * 20.0
        })
        .collect();
    s.volume(&stone, &round, [0.0, 20.5], RoofShape::Pyramidal, 3.5);
    let flat = Finish {
        roof: Some("9c9284".into()),
        ..stone.clone()
    };
    let core = wing([-24.0, -21.5], [28.0, 44.6]);
    s.volume(&flat, &core, [0.0, 13.0], RoofShape::Flat, 0.0);
    let modern = Finish {
        pattern: Pattern::Grid,
        bay: 5.0,
        story: 5.2,
        window: [1.3, 4.0],
        frame: "4a3f36".into(),
        glass: "Bronze".into(),
        ..stone.clone()
    };
    let end = wing([28.0, 3.5], [46.4, 43.0]);
    let porch = wing([12.0, -23.5], [27.7, 9.0]);
    s.volume(&modern, &end, [0.0, 14.5], RoofShape::Gabled, 4.0);
    s.volume(&modern, &porch, [0.0, 16.5], RoofShape::Gabled, 3.8);
    let lime = s.tint(Surface::ConcretePanel, 0xe2d8c2);
    // Portico: seven openings between square piers.
    let f = Frame::wall(Vec3::new(-41.9, 19.1, 0.0), Vec3::new(-41.9, -19.1, 0.0));
    let w = 38.2;
    let (n, foot, top) = (7, 1.6, 11.6);
    s.b.rect(lime, &f, 0.0, w, 0.0, 13.0, 0.05);
    let bay = (w - 6.0) / n as f32;
    for i in 0..n {
        let u = 3.0 + bay * (i as f32 + 0.5);
        let glass = s.p.glass(Glass::Office);
        s.b.rect(glass, &f, u - 1.35, u + 1.35, foot + 0.2, top - 0.6, 0.1);
        if s.near() {
            let bars = s.paint(0x3c4a44);
            for x in [-0.45, 0.45] {
                s.b.bar(
                    bars,
                    &f,
                    u + x - 0.05,
                    u + x + 0.05,
                    foot,
                    top - 0.6,
                    0.1,
                    0.2,
                    skip::BACK,
                );
            }
            for v in [4.4, 7.2, 9.4] {
                s.b.bar(
                    bars,
                    &f,
                    u - 1.35,
                    u + 1.35,
                    v,
                    v + 0.1,
                    0.1,
                    0.2,
                    skip::BACK,
                );
            }
        }
    }
    let round = s.sides(0.6);
    for i in 0..=n {
        let at = f.at(3.0 + bay * i as f32, foot, 3.4);
        column(&mut s.b, lime, at, 0.55, top - foot, round, false);
    }
    s.b.bar(lime, &f, 1.6, w - 1.6, top, 13.4, 0.0, 4.2, skip::BACK);
    s.b.bar(lime, &f, 1.2, w - 1.2, 13.4, 13.9, 0.0, 4.6, skip::BACK);
    if !s.far() {
        let n = if s.near() { 9 } else { 3 };
        stairs(&mut s.b, lime, &f, [1.0, w - 1.0], foot, 8.5, n);
        let text = "WHO KNOWS ONLY HIS OWN GENERATION REMAINS ALWAYS A CHILD";
        let at = [w / 2.0, 12.2, 4.22];
        sign(s, &f, at, Font::Sans, 0.55, 0x6a5f4e, text);
    }
    for ring in [&north, &south, &middle] {
        for (g, w) in sides(ring, 6.0) {
            let top = if ring[0].x > -42.0 { 17.5 } else { 14.0 };
            // Eaves, belt, and corner stones.
            s.b.bar(
                lime,
                &g,
                -0.3,
                w + 0.3,
                top - 0.55,
                top,
                0.0,
                0.6,
                skip::BACK,
            );
            if s.near() {
                s.b.bar(lime, &g, 0.0, w, 0.9, 1.15, 0.0, 0.12, skip::BACK);
                for k in 0..16 {
                    let (v, e) = (k as f32 * 0.85, if k % 2 == 0 { 0.95 } else { 0.6 });
                    s.b.bar(lime, &g, 0.0, e, v, v + 0.42, 0.0, 0.05, skip::BACK);
                    s.b.bar(lime, &g, w - e, w, v, v + 0.42, 0.0, 0.05, skip::BACK);
                }
            }
        }
    }
    if s.near() {
        for u in [8.0, w / 2.0, w - 8.0] {
            s.lamp(f.at(u, 9.5, 2.0), [1.0, 0.82, 0.58], 420.0, 16.0);
        }
    }
}

/// Limestone and cream tile galleries over a park terrace, a glass atrium to
/// the west, and the exploration center's wood and glass entrance.
pub fn museum(s: &mut Stage) {
    let ring = s.footprint(0);
    let base = solid("Stone", "cfc6b4", "9a958c");
    s.volume(&base, &ring, [0.0, 11.5], RoofShape::Flat, 0.0);
    // The long axis runs a little south of east.
    let (f, half, depth) = s.side(&ring, 180.0);
    let cream = Finish {
        pattern: Pattern::Grid,
        bay: 7.0,
        story: 12.0,
        window: [0.35, 9.0],
        frame: "8f8a7e".into(),
        glass: "Green".into(),
        ..solid("ConcretePanel", "ddd2ba", "a39e94")
    };
    let brick = solid("BrickTan", "c3a987", "8f8a80");
    s.block(
        &brick,
        &f,
        [-half * 0.72, half * 0.78],
        [11.0, 17.0],
        [-depth * 0.86, -depth * 0.3],
    );
    s.block(
        &cream,
        &f,
        [-half * 0.1, half * 0.62],
        [12.6, 24.0],
        [-depth * 0.42, -6.0],
    );
    s.block(
        &brick,
        &f,
        [-half * 0.5, -half * 0.12],
        [16.0, 23.0],
        [-depth * 0.8, -depth * 0.45],
    );
    // Planetarium drum.
    let c = f.at(half * 0.45, 0.0, -depth * 0.66);
    let n = s.sides(9.0);
    let drum = [
        (10.5, 16.5),
        (10.5, 21.0),
        (9.2, 23.4),
        (5.5, 25.4),
        (0.0, 26.0),
    ];
    s.b.lathe(s.tint(Surface::MetalPanel, 0xb8b6ae), c, &drum, n);
    let teal = Finish {
        pattern: Pattern::Curtain,
        bay: 1.8,
        story: 1.5,
        window: [1.7, 1.38],
        frame: "9aa6a4".into(),
        glass: "Green".into(),
        fin: [0.14, 0.06],
        ..solid("MetalPanel", "a8b2b0", "8f8a80")
    };
    // The atrium faces downtown across the lake.
    let (w, wide, _) = s.side(&ring, 270.0);
    s.block(
        &teal,
        &w,
        [-wide * 0.32, wide * 0.3],
        [0.0, 19.5],
        [-16.0, -5.0],
    );
    let metal = s.paint(0xb9bfbe);
    if !s.far() {
        for i in 0..=8 {
            let u = -wide * 0.32 + wide * 0.62 * i as f32 / 8.0;
            s.b.bar(
                metal,
                &w,
                u - 0.12,
                u + 0.12,
                0.0,
                20.2,
                -5.0,
                -4.3,
                skip::BACK,
            );
        }
        s.b.bar(
            metal,
            &w,
            -wide * 0.34,
            wide * 0.32,
            19.5,
            20.2,
            -16.0,
            -3.2,
            0,
        );
    }
    let mut r = Rng::new(171);
    for (g, w) in sides(&ring, 9.0) {
        let glass = s.p.glass(Glass::Green);
        // Ribbon windows and scattered slots.
        s.b.rect(glass, &g, 0.4, w - 0.4, 5.3, 5.8, 0.03);
        s.b.rect(glass, &g, 0.0, w, 10.7, 11.4, 0.03);
        if s.far() {
            continue;
        }
        let joint = s.tint(Surface::ConcretePanel, 0xa59d8c);
        if s.near() {
            let n = (w / 2.6) as i32;
            for i in 1..n {
                let u = w * i as f32 / n as f32;
                s.b.rect(joint, &g, u - 0.02, u + 0.02, 0.0, 10.7, 0.012);
            }
            for v in [1.8, 3.5, 7.4, 9.1] {
                s.b.rect(joint, &g, 0.0, w, v, v + 0.04, 0.012);
            }
        }
        for _ in 0..(w / 3.4) as i32 {
            let u = r.range(1.0, w - 1.0);
            let upper = r.chance(0.5);
            let tall = r.chance(0.5);
            let (e, h) = if tall { (0.28, 1.9) } else { (0.36, 0.7) };
            let v = if upper { 6.5 } else { 1.4 } + r.range(0.0, 1.8);
            s.b.rect(glass, &g, u - e, u + e, v, v + h, 0.035);
        }
    }
    // Wood-paneled entrance under a thin canopy, and masts on the terrace.
    let wood = s.tint(Surface::WoodPlanks, 0xa8703f);
    let g = f.moved(-half * 0.12, 0.0, -8.0);
    s.block(
        &solid("Stone", "cfc6b4", "9a958c"),
        &g,
        [-15.0, 16.0],
        [0.0, 8.0],
        [-6.0, 6.0],
    );
    s.b.bar(wood, &g, 0.0, 15.6, 0.4, 4.4, 5.9, 6.2, skip::BACK);
    s.b.bar(wood, &g, -6.0, 16.6, 4.7, 5.0, 5.0, 9.6, 0);
    let shop = s.p.glass(Glass::Shop);
    s.b.rect(shop, &g, -14.5, -0.4, 0.2, 7.4, 6.05);
    if s.near() {
        for i in 0..9 {
            let u = -14.5 + i as f32 * 1.76;
            s.b.bar(
                metal,
                &g,
                u - 0.05,
                u + 0.05,
                0.0,
                7.6,
                6.05,
                6.3,
                skip::BACK,
            );
        }
        let text = "DENVER MUSEUM OF NATURE & SCIENCE";
        sign(s, &g, [7.8, 3.3, 6.22], Font::Sans, 0.42, 0xf0e8da, text);
        for u in [-4.0, 4.0, 10.0] {
            s.lamp(g.at(u, 4.5, 8.0), [1.0, 0.84, 0.62], 320.0, 15.0);
        }
        for (u, d) in [(-26.0, 22.0), (-16.0, 26.0), (-34.0, 30.0)] {
            let (a, z) = (g.at(u, 0.0, d), g.at(u - 1.4, 14.0, d));
            s.b.tube(metal, a, z, 0.34, 0.2, 10, true);
        }
    }
}

/// Dark ribbed hall, with a glass lobby under a bulb-lit marquee on the
/// corner that faces the A Line.
pub fn mission_ballroom(s: &mut Stage) {
    let ring = s.footprint(0);
    let roof = "5e5d5a";
    s.volume(
        &solid("MetalCorrugated", "4c4946", roof),
        &ring,
        [0.0, 14.5],
        RoofShape::Flat,
        0.0,
    );
    let (f, half, depth) = s.side(&ring, 225.0);
    s.block(
        &solid("MetalCorrugated", "3c3a38", roof),
        &f,
        [-half * 0.72, half * 0.78],
        [14.0, 22.0],
        [-depth * 0.82, -depth * 0.2],
    );
    let (black, bronze) = (s.paint(0x1c1c1e), s.paint(0x6d5a40));
    for (g, w) in sides(&ring, 9.0) {
        s.b.bar(black, &g, 0.0, w, 14.1, 14.8, -0.3, 0.12, skip::BOTTOM);
        s.b.bar(
            s.tint(Surface::ConcreteWall, 0x8a8780),
            &g,
            0.0,
            w,
            0.0,
            1.1,
            0.0,
            0.1,
            skip::BACK,
        );
        if s.far() {
            continue;
        }
        let n = (w / 6.0).round().max(1.0) as i32;
        for i in 0..=n {
            let u = (w * i as f32 / n as f32).clamp(0.2, w - 0.2);
            s.b.bar(
                black,
                &g,
                u - 0.15,
                u + 0.15,
                1.1,
                14.1,
                0.0,
                0.22,
                skip::BACK,
            );
        }
        // Posters of coming shows beside the doors.
        let facing = g.n.dot(f.n) > 0.9;
        if s.near() && facing {
            for i in 0..n {
                let u = w * (i as f32 + 0.5) / n as f32;
                if (g.at(u, 0.0, 0.0) - f.o).dot(f.r).abs() < 14.5 {
                    continue;
                }
                let paints = [0xb23a2e, 0x2f6f8f, 0xd49a2a, 0x5a3a78, 0x2f7f5a];
                let c = s.paint(paints[i as usize % 5]);
                s.b.bar(black, &g, u - 1.0, u + 1.0, 1.5, 4.4, 0.0, 0.14, skip::BACK);
                s.b.rect(c, &g, u - 0.85, u + 0.85, 1.65, 4.25, 0.15);
                let at = [u, 3.4, 0.16];
                sign(s, &g, at, Font::Poster, 0.5, 0xf0ead8, "LIVE");
                sign(s, &g, [u, 2.4, 0.16], Font::Sans, 0.2, 0xf0ead8, "TONIGHT");
            }
        }
    }
    let w = 13.0f32.min(half);
    let shop = s.p.glass(Glass::Shop);
    s.b.rect(shop, &f, -w, w, 0.1, 5.0, 0.08);
    if s.near() {
        for i in 0..=16 {
            let u = -w + 2.0 * w * i as f32 / 16.0;
            s.b.bar(
                black,
                &f,
                u - 0.05,
                u + 0.05,
                0.0,
                5.0,
                0.08,
                0.2,
                skip::BACK,
            );
        }
        s.b.bar(black, &f, -w, w, 2.5, 2.62, 0.08, 0.2, skip::BACK);
    }
    // Marquee with rounded ends, and letters that stand on the canopy.
    s.b.bar(black, &f, -w, w, 5.0, 6.7, 0.0, 4.2, 0);
    for v in [5.05, 6.55] {
        s.b.bar(bronze, &f, -w - 0.05, w + 0.05, v, v + 0.12, -0.05, 4.28, 0);
    }
    let board = Skin::from(s.m.board);
    s.b.rect(board, &f, -w + 0.5, w - 0.5, 5.3, 6.4, 4.21);
    let front = f.moved(0.0, 0.0, 4.2);
    let lines = "TONIGHT   DOORS AT 7   SHOW AT 8";
    let at = [0.0, 5.6, 0.03];
    sign(s, &front, at, Font::Poster, 0.62, 0x1a1a1c, lines);
    let g = f.moved(0.0, 0.0, 3.4);
    let text = "MISSION BALLROOM";
    neon::letters(
        s,
        &g,
        [0.0, 7.1, 0.0],
        Font::Poster,
        2.5,
        Some(Glow::White),
        0xffffff,
        text,
    );
    if s.far() {
        return;
    }
    for k in 0..5 {
        let d = 0.5 + k as f32 * 0.8;
        bulbs(
            s,
            f.at(-w + 0.4, 4.95, d),
            f.at(w - 0.4, 4.95, d),
            0.9,
            0.06,
            Glow::Bulb,
        );
    }
    for v in [5.2, 6.52] {
        bulbs(
            s,
            f.at(-w + 0.2, v, 4.3),
            f.at(w - 0.2, v, 4.3),
            0.5,
            0.05,
            Glow::Bulb,
        );
    }
    if s.near() {
        for u in [-w * 0.6, 0.0, w * 0.6] {
            s.lamp(f.at(u, 4.5, 2.4), Glow::Bulb.color(), 500.0, 18.0);
        }
        // Rooftop units.
        let steel = s.tint(Surface::MetalPanel, 0xa8aaa8);
        for i in 0..5 {
            let q = f
                .moved(-half * 0.5 + i as f32 * half * 0.25, 22.0, -depth * 0.5)
                .turned(FRAC_PI_2);
            s.b.bar(steel, &q, -1.6, 1.6, 0.0, 1.9, -1.1, 1.1, skip::BOTTOM);
        }
    }
}
