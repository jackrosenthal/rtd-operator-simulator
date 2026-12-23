//! Crowns, signs, and lights on high-rises.

use std::f32::consts::FRAC_PI_2;

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::civic::{roof_letters, sign};
use super::massing::Part;
use super::neon;
use super::stage::Stage;
use super::style::{Finish, Glow, Pattern};
use crate::kit::{self, Frame, Skin, skip};
use crate::palette::{Font, Glass};

/// The volume with the highest roof among the large ones.
fn body<'a>(s: &Stage<'a>) -> Option<&'a Part> {
    let area = |p: &Part| kit::area(&p.outline()).abs();
    let parts = &s.massing.part;
    let most = parts.iter().map(area).fold(0.0, f32::max);
    parts
        .iter()
        .filter(|p| area(p) > most * 0.2)
        .max_by(|a, b| a.top().total_cmp(&b.top()))
}

/// Mechanical floor on a bare roof, and warning lamps on the tallest towers.
fn roofscape(s: &mut Stage) {
    let Some(p) = body(s) else { return };
    let (ring, top) = (p.outline(), p.top());
    let bare = s.massing.part.iter().all(|q| q.top() <= top + 0.5);
    let (c, axis, half) = kit::bounding_box(&ring);
    let f = Frame::facing(c.extend(0.0), axis.y.atan2(axis.x));
    let mut high = top;
    if bare && p.eave() >= top - 0.1 && top > 40.0 && kit::contains(&ring, c) {
        let gray = Finish {
            surface: "MetalPanel".into(),
            color: "8d8f8e".into(),
            ..Finish::default()
        };
        let (u, d) = (half.y * 0.5, half.x * 0.5);
        high = top + 4.6;
        s.block(&gray, &f, [-u, u], [top, high], [-d, d]);
        if s.near() {
            let steel = Skin::from(Surface::MetalGalvanized);
            for i in 0..3 {
                let x = -u * 0.6 + u * 0.6 * i as f32;
                let foot = f.at(x, high, 0.0);
                s.b.lathe(
                    steel,
                    foot,
                    &[(1.6, 0.0), (1.6, 1.5), (1.2, 1.7), (1.2, 1.4), (0.0, 1.4)],
                    12,
                );
            }
        }
    }
    if top > 100.0 {
        let beacon = s.m.glow(Glow::Beacon);
        for (u, d) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let q = f.at(u * half.y * 0.45, high + 1.0, d * half.x * 0.45);
            s.b.tube(s.p.steel, q - Vec3::Z * 1.0, q, 0.05, 0.05, 3, false);
            s.b.sphere(beacon, q, if s.near() { 0.25 } else { 0.5 }, 5);
        }
    }
}

/// Sign on the wall nearest a compass bearing, `drop` meters below the roof.
fn crown_sign(
    s: &mut Stage,
    bearings: &[f32],
    drop: f32,
    h: f32,
    color: u32,
    glow: Option<Glow>,
    text: &str,
) {
    let Some(p) = body(s) else { return };
    let ring = p.outline();
    let top = p.top();
    for b in bearings {
        let to = Vec2::from_angle((90.0 - b).to_radians());
        let n = ring.len();
        // Longest wall that faces the bearing.
        let best = (0..n).map(|i| (ring[i], ring[(i + 1) % n])).max_by(|x, y| {
            let k = |(a, z): &(Vec2, Vec2)| {
                let d = *z - *a;
                let out = Vec2::new(d.y, -d.x).normalize_or_zero();
                d.length() * (out.dot(to) - 0.6).max(0.0)
            };
            k(x).total_cmp(&k(y))
        });
        if let Some((a, z)) = best {
            let f = Frame::wall(a.extend(0.0), z.extend(0.0)).moved(
                a.distance(z) / 2.0,
                top - drop,
                0.25,
            );
            neon::letters(s, &f, [0.0, 0.0, 0.0], Font::Sans, h, glow, color, text);
        }
    }
}

/// Wall of a quarter vault: a fan of quads along `f.r`.
fn vault(s: &mut Stage, skin: Skin, f: &Frame, half: f32, path: &[[f32; 2]]) {
    for w in path.windows(2) {
        let p = |u: f32, q: [f32; 2]| f.at(u, q[1], q[0]);
        let l = (w[1][1] - w[0][1]).hypot(w[1][0] - w[0][0]);
        s.b.quad_uv(
            skin,
            [p(-half, w[0]), p(half, w[0]), p(half, w[1]), p(-half, w[1])],
            [
                Vec2::ZERO,
                Vec2::new(half, 0.0),
                Vec2::new(half, l / 4.0),
                Vec2::new(0.0, l / 4.0),
            ],
        );
    }
}

/// The "cash register": two quarter vaults of unequal height back to back.
pub fn wells_fargo(s: &mut Stage) {
    let fin = s.finish("body");
    let ring = s.massing.part[0].outline();
    // North side is the lower one.
    let (f, half, depth) = s.side(&ring, 0.0);
    let n = if s.far() { 4 } else { 12 };
    let step = depth * 0.37;
    let (low, high) = (198.0, 212.8);
    // Profiles from each long wall to the ridge, as (out, up).
    let arc = |from: f32, to: f32, z0: f32, z1: f32| -> Vec<[f32; 2]> {
        (0..=n)
            .map(|i| {
                let a = i as f32 / n as f32 * FRAC_PI_2;
                [
                    from + (to - from) * (1.0 - a.cos()),
                    z0 + (z1 - z0) * a.sin(),
                ]
            })
            .collect()
    };
    let north = arc(0.0, -step, 176.0, low);
    let south = arc(-depth, -depth + depth * 0.3, 194.0, high);
    let base = [f, f.flipped().moved(0.0, 0.0, depth)];
    // Long walls below the vaults.
    fin.wall(
        &mut s.b,
        s.p,
        s.m,
        &base[0],
        [-half, half],
        [0.0, 176.0],
        s.detail,
    );
    fin.wall(
        &mut s.b,
        s.p,
        s.m,
        &base[1],
        [-half, half],
        [0.0, 194.0],
        s.detail,
    );
    let glass = Skin::from(s.p.glass(Glass::Office));
    let metal = s.tint(Surface::MetalPanel, 0x9a9b98);
    vault(s, glass, &f, half, &north);
    let back: Vec<[f32; 2]> = south.iter().map(|p| [-p[0] - depth, p[1]]).collect();
    vault(s, glass, &base[1], half, &back);
    // Bronze riser between the vaults, and the flat ridge.
    let bronze = s.tint(Surface::MetalPanel, 0x4a4038);
    s.b.rect(bronze, &f, -half, half, low - 0.5, high, -step);
    let ridge = south[south.len() - 1][0];
    s.b.quad(
        Surface::RoofGravel,
        [
            f.at(-half, high, -step),
            f.at(half, high, -step),
            f.at(half, high, ridge),
            f.at(-half, high, ridge),
        ],
    );
    // Mullions on the vaults.
    if !s.far() {
        let bays = if s.near() { 26 } else { 13 };
        for (g, path) in [(f, &north), (base[1], &back)] {
            for i in 0..=bays {
                let u = -half + 2.0 * half * i as f32 / bays as f32;
                let line: Vec<Vec3> = path.iter().map(|p| g.at(u, p[1], p[0] + 0.05)).collect();
                s.b.pipe(metal, &line, 0.11, 4);
            }
            for p in path.iter().step_by(if s.near() { 1 } else { 3 }) {
                s.b.tube(
                    metal,
                    g.at(-half, p[1], p[0] + 0.05),
                    g.at(half, p[1], p[0] + 0.05),
                    0.1,
                    0.1,
                    4,
                    false,
                );
            }
        }
    }
    // Short walls: windows below, and stone cut to the profile above.
    for d in [-1.0f32, 1.0] {
        let g = f.moved(d * half, 0.0, 0.0).turned(-d * FRAC_PI_2);
        // `turned` swings the outward axis toward the wall's end.
        let g = if g.n.dot(f.r) * d > 0.0 {
            g
        } else {
            f.moved(d * half, 0.0, 0.0).turned(d * FRAC_PI_2)
        };
        let at = |out: f32| f.at(d * half, 0.0, out);
        let u = |out: f32| (at(out) - g.o).dot(g.r);
        let (a, z) = (u(0.0).min(u(-depth)), u(0.0).max(u(-depth)));
        fin.wall(&mut s.b, s.p, s.m, &g, [a, z], [0.0, 176.0], s.detail);
        // Strips one bay wide follow the curve.
        let strips = if s.far() { 8 } else { 12 };
        let roof = |out: f32| {
            let hit = |path: &[[f32; 2]]| {
                path.windows(2)
                    .find(|w| (w[0][0] - out) * (w[1][0] - out) <= 0.0)
                    .map(|w| {
                        let t = (out - w[0][0]) / (w[1][0] - w[0][0]).abs().max(1e-3)
                            * (w[1][0] - w[0][0]).signum();
                        w[0][1] + (w[1][1] - w[0][1]) * t
                    })
            };
            if out > -step {
                hit(&north).unwrap_or(low)
            } else {
                hit(&south).unwrap_or(high)
            }
        };
        for i in 0..strips {
            let (p, q) = (
                -depth * i as f32 / strips as f32,
                -depth * (i + 1) as f32 / strips as f32,
            );
            let eps = 0.02;
            let (hp, hq) = (roof(p - eps), roof(q + eps));
            let (up, uq) = (u(p), u(q));
            let (l, r, hl, hr) = if up < uq {
                (up, uq, hp, hq)
            } else {
                (uq, up, hq, hp)
            };
            let skin = fin.skin(s.m);
            s.b.quad(
                skin,
                [
                    g.at(l, 176.0, 0.0),
                    g.at(r, 176.0, 0.0),
                    g.at(r, hr, 0.0),
                    g.at(l, hl, 0.0),
                ],
            );
            if s.far() {
                continue;
            }
            let mut z = 177.2;
            while z + 2.4 < hl.min(hr) {
                s.b.rect(
                    s.p.glass(Glass::Office),
                    &g,
                    l + 0.75,
                    r - 0.75,
                    z,
                    z + 1.8,
                    0.03,
                );
                z += fin.story;
            }
        }
    }
    let beacon = s.m.glow(Glow::Beacon);
    for u in [-half * 0.9, half * 0.9] {
        s.b.sphere(
            beacon,
            f.at(u, high + 1.0, -depth * 0.55),
            if s.near() { 0.25 } else { 0.5 },
            5,
        );
    }
    // Glass atrium toward Broadway repeats the curve.
    let o = f.at(-half, 0.0, -depth / 2.0);
    let g = Frame {
        o,
        ..Frame::facing(o, (-f.r).y.atan2((-f.r).x))
    };
    let path: Vec<[f32; 2]> = arc(16.0, 0.0, 6.0, 24.0);
    let mut path = path;
    path.insert(0, [16.0, 0.0]);
    let w = depth * 0.75;
    vault(s, s.p.glass(Glass::Green).into(), &g, w, &path);
    if !s.far() {
        for i in 0..=10 {
            let u = -w + 2.0 * w * i as f32 / 10.0;
            let line: Vec<Vec3> = path.iter().map(|p| g.at(u, p[1], p[0] + 0.06)).collect();
            s.b.pipe(metal, &line, 0.12, 5);
        }
    }
    for d in [-1.0f32, 1.0] {
        let mut fan = vec![g.at(d * w, 0.0, 0.0)];
        fan.extend(path.iter().map(|p| g.at(d * w, p[1], p[0])));
        for q in fan[1..].windows(2) {
            let t = if d > 0.0 {
                [fan[0], q[1], q[0]]
            } else {
                [fan[0], q[0], q[1]]
            };
            let nrm = (t[1] - t[0]).cross(t[2] - t[0]);
            let t = if nrm.dot(g.r * d) < 0.0 {
                [t[0], t[2], t[1]]
            } else {
                t
            };
            s.b.tri(s.p.glass(Glass::Green), t);
        }
    }
    if s.near() {
        s.lamp(g.at(0.0, 9.0, 7.0), [1.0, 0.94, 0.82], 4000.0, 40.0);
    }
}

/// Glass crown that slopes up toward one corner.
pub fn fifteenth(s: &mut Stage) {
    s.massing();
    let Some(p) = body(s) else { return };
    let ring = p.outline();
    let top = p.top();
    let glass = Finish {
        pattern: Pattern::Curtain,
        ..s.finish("body")
    };
    let (c, axis, half) = kit::bounding_box(&ring);
    let f = Frame::facing(c.extend(0.0), axis.y.atan2(axis.x));
    s.block(
        &glass,
        &f,
        [-half.y * 0.35, half.y * 0.72],
        [top, top + 7.0],
        [-half.x * 0.6, half.x * 0.6],
    );
    crown_sign(
        s,
        &[225.0, 45.0],
        10.0,
        4.2,
        0xf4f6f8,
        Some(Glow::White),
        "OPTIV",
    );
    let beacon = s.m.glow(Glow::Beacon);
    s.b.sphere(beacon, f.at(0.0, top + 8.0, 0.0), 0.4, 5);
}

/// White piers and a white band around a dark glass shaft.
fn piers(s: &mut Stage, color: u32, spacing: f32, band: f32) {
    s.massing();
    let Some(p) = body(s) else { return };
    let (ring, top) = (p.outline(), p.top());
    let skin = s.tint(Surface::ConcretePanel, color);
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let l = a.distance(z);
        let f = Frame::wall(a.extend(0.0), z.extend(0.0));
        s.b.bar(
            skin,
            &f,
            -0.3,
            l + 0.3,
            top - band,
            top + 1.4,
            -0.4,
            0.35,
            skip::BACK,
        );
        if l < 6.0 {
            continue;
        }
        let n = (l / spacing).round().max(1.0) as u32;
        for k in 0..=n {
            let u = l * k as f32 / n as f32;
            s.b.bar(
                skin,
                &f,
                u - 0.6,
                u + 0.6,
                0.0,
                top - band,
                -0.1,
                0.7,
                skip::BACK | skip::CAPS,
            );
        }
    }
}

/// Bands of color that wrap the top floors after dark.
fn light_bands(s: &mut Stage, glow: Glow, count: u32, gap: f32) {
    let Some(p) = body(s) else { return };
    let (ring, top) = (p.outline(), p.top());
    let mat = s.m.glow(glow);
    for i in 0..ring.len() {
        let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
        let l = a.distance(z);
        if s.far() && l < 3.0 {
            continue;
        }
        let f = Frame::wall(a.extend(0.0), z.extend(0.0));
        for k in 0..count {
            let v = top - 0.8 - k as f32 * gap;
            s.b.rect(mat, &f, 0.0, l, v, v + 0.3, 0.16);
        }
    }
}

/// Spire that rises from the roof, lit from below.
fn four_seasons(s: &mut Stage) {
    s.massing();
    let Some(p) = s.part("spire") else { return };
    let c = kit::centroid(&p.outline());
    let glow = s.m.glow(Glow::White);
    s.b.tube(
        glow,
        c.extend(p.bottom() + 1.0),
        c.extend(p.top()),
        0.25,
        0.1,
        5,
        false,
    );
}

/// Gold letters and a flag over the Renaissance sandstone.
fn brown_palace(s: &mut Stage) {
    s.massing();
    let Some(p) = body(s) else { return };
    let ring = p.outline();
    let stone = s.tint(Surface::Stone, 0xb06a4e);
    // Belt courses, a cornice, and arches at the seventh floor.
    for (z, d) in [
        (8.2, 0.35),
        (12.4, 0.25),
        (34.0, 0.3),
        (38.5, 0.4),
        (42.6, 1.1),
    ] {
        for i in 0..ring.len() {
            let (a, z1) = (ring[i], ring[(i + 1) % ring.len()]);
            let f = Frame::wall(a.extend(0.0), z1.extend(0.0));
            let l = a.distance(z1);
            s.b.bar(
                stone,
                &f,
                -d,
                l + d,
                z,
                z + 0.6 + d * 0.4,
                0.0,
                d,
                skip::BACK,
            );
        }
    }
    let (c, _, _) = kit::bounding_box(&ring);
    super::forms::us_flag(s, c.extend(p.top()), 11.0);
    for b in [225.0, 0.0] {
        let (f, _, _) = s.side(&ring, b);
        sign(
            s,
            &f,
            [0.0, 9.6, 0.5],
            Font::Poster,
            1.0,
            0xd8b45a,
            "THE BROWN PALACE",
        );
    }
}

/// Glass wall with a sharp roof blade over Speer and 14th Street.
fn convention_center(s: &mut Stage) {
    s.massing();
    let ring = s.footprint(0);
    let (f, half, _) = s.side(&ring, 135.0);
    let white = s.tint(Surface::MetalPanel, 0xd9dcdc);
    let at = |u: f32, v: f32, d: f32| f.at(u, v, d);
    let (a, b) = (-half * 0.75, half * 0.75);
    let tip = [
        at(a, 27.0, -34.0),
        at(b, 27.0, -34.0),
        at(b, 25.0, 9.0),
        at(a, 30.0, 16.0),
    ];
    s.b.quad(white, tip);
    let low = tip.map(|p| p - Vec3::Z * 0.9);
    s.b.quad(white, [low[1], low[0], low[3], low[2]]);
    s.b.quad(white, [low[3], low[2], tip[2], tip[3]]);
    if s.near() {
        for i in 0..6 {
            let u = a + (b - a) * (i as f32 + 0.5) / 6.0;
            s.lamp(at(u, 14.0, -6.0), [1.0, 0.9, 0.74], 2500.0, 34.0);
        }
    }
}

pub fn draw(s: &mut Stage) {
    match s.entry.id.as_str() {
        "wells-fargo-center" => wells_fargo(s),
        "fifteenth-1144" => fifteenth(s),
        "four-seasons" => four_seasons(s),
        "brown-palace" => brown_palace(s),
        "convention-center" => convention_center(s),
        "us-bank-tower" => {
            piers(s, 0xe4e3dd, 11.0, 7.5);
            crown_sign(
                s,
                &[45.0, 225.0],
                5.6,
                3.6,
                0x21409a,
                Some(Glow::White),
                "us bank",
            );
            roofscape(s);
        }
        "spire" => {
            s.massing();
            light_bands(s, Glow::Blue, 6, 3.3);
        }
        "limelight" | "coloradan" | "populus" => s.massing(),
        "hyatt-regency" => {
            s.massing();
            light_bands(s, Glow::White, 1, 1.0);
            crown_sign(
                s,
                &[45.0, 270.0],
                6.0,
                2.8,
                0xf2f2f0,
                Some(Glow::White),
                "HYATT",
            );
            roofscape(s);
        }
        "curtis-hotel" => {
            s.massing();
            crown_sign(
                s,
                &[45.0, 225.0],
                5.0,
                3.0,
                0xf2f2f0,
                Some(Glow::White),
                "the Curtis",
            );
            roofscape(s);
        }
        "ritz-carlton" => {
            s.massing();
            crown_sign(
                s,
                &[135.0, 315.0],
                5.0,
                1.9,
                0xf0e8d0,
                Some(Glow::White),
                "THE RITZ-CARLTON",
            );
            roofscape(s);
        }
        "oxford-hotel" => {
            s.massing();
            let (f, half, _) = s.side(&s.footprint(0), 135.0);
            let g = f.moved(half * 0.6, 0.0, 0.0).turned(FRAC_PI_2);
            for (k, c) in "OXFORD".chars().enumerate() {
                let v = 15.0 - k as f32 * 1.7;
                neon::letters(
                    s,
                    &g,
                    [1.2, v, 0.12],
                    Font::Sans,
                    1.4,
                    Some(Glow::Red),
                    0xf4f0e6,
                    &c.to_string(),
                );
                neon::letters(
                    s,
                    &g.flipped(),
                    [-1.2, v, 0.12],
                    Font::Sans,
                    1.4,
                    Some(Glow::Red),
                    0xf4f0e6,
                    &c.to_string(),
                );
            }
            let black = s.paint(0x1c1d20);
            s.b.bar(black, &g, 0.3, 2.1, 5.8, 17.0, -0.1, 0.1, 0);
        }
        "boulderado" => {
            s.massing();
            roof_letters(s, 180.0, 2.0, Glow::Red, "HOTEL BOULDERADO");
        }
        "telephone-building" | "denver-dry" | "granite-tower" | "equitable-building"
        | "kittredge-building" | "masonic-building" => s.massing(),
        "colorado-center" => {
            s.massing();
            crown_sign(
                s,
                &[45.0],
                4.0,
                2.4,
                0xf2f2f0,
                Some(Glow::White),
                "COLORADO CENTER",
            );
        }
        _ => {
            s.massing();
            roofscape(s);
        }
    }
}
