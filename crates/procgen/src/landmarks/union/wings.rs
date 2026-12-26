//! Wings of 1881: rough rhyolite with sandstone trim, under tile roofs.

use glam::{Vec2, Vec3};

use super::Work;
use super::masonry::{along, flat, flat_holed, reveal, segmental, solid, sweep, trace};
use super::relief::{carve, dome, volute};
use super::sides::{SIDE, sash, shopfront};
use crate::kit::{Frame, polygon, skip};

/// Half the depth of the wings.
const DEEP: f32 = 12.0;
const EAVE: f32 = 13.2;
const OVER: f32 = 1.15;
const SLOPE: f32 = 0.52;
const FOOT: f32 = -0.6;
const UPPER: [f32; 2] = [6.65, 10.8];
const LOWER: [f32; 2] = [0.75, 4.35];

struct Wing {
    side: f32,
    /// Where the hipped pavilion begins and ends, from the axis.
    pavilion: [f32; 2],
    /// Single windows of the low part, from the axis.
    singles: &'static [f32],
    dormers: &'static [f32],
    /// Toward the tracks: windows of each floor in the low part, dormers, and
    /// the shop's door.
    rear: usize,
    rear_dormers: &'static [f32],
    shop: Option<f32>,
}

const LEFT: Wing = Wing {
    side: -1.0,
    pavilion: [47.55, 80.55],
    singles: &[26.2, 29.05, 31.45, 38.35, 40.75, 43.75, 46.25],
    dormers: &[34.9, 43.4],
    rear: 10,
    rear_dormers: &[30.6, 35.0, 39.4, 43.8],
    shop: None,
};
const RIGHT: Wing = Wing {
    side: 1.0,
    pavilion: [42.25, 75.45],
    singles: &[26.2, 29.05, 31.45, 38.2, 40.6],
    dormers: &[34.9],
    rear: 8,
    rear_dormers: &[28.6, 33.0, 37.4, 41.8],
    shop: Some(29.6),
};
/// Middle and half width of the entrance beside the canopy.
const ENTRY: [f32; 2] = [34.65, 2.0];

pub fn left(w: &mut Work, f: &Frame) {
    build(w, f, &LEFT);
}

pub fn right(w: &mut Work, f: &Frame) {
    build(w, f, &RIGHT);
}

fn build(w: &mut Work, f: &Frame, wing: &Wing) {
    let s = wing.side;
    let [p0, p1] = wing.pavilion;
    let mid = (p0 + p1) / 2.0;
    let front = f.moved(0.0, 0.0, DEEP);
    // The low part.
    let holes: Vec<Hole> = wing
        .singles
        .iter()
        .map(|&u| Hole::single(s * u, 0.565))
        .collect();
    let (e0, e1) = (s * (ENTRY[0] - ENTRY[1]), s * (ENTRY[0] + ENTRY[1]));
    wall(w, &front, order(s * SIDE, e0), &holes, true);
    wall(w, &front, order(e1, s * p0), &holes, true);
    entrance(w, &front, s * ENTRY[0], ENTRY[1]);
    // The pavilion.
    let mut holes = Vec::new();
    let c = s * mid;
    for x in [-1.0f32, 1.0] {
        for k in [6.66, 12.2] {
            holes.push(Hole::pair(c + x * k, 1.55));
        }
        for k in [5.2, 7.96, 10.7, 13.45] {
            holes.push(Hole::low(c + x * k, 0.75));
        }
    }
    let bay = 3.25;
    let [l, r] = order(s * p0, s * p1);
    wall(w, &front, [l, c - bay], &holes, true);
    wall(w, &front, [c + bay, r], &holes, true);
    entrance(w, &front, c, bay);
    for u in [s * p0, s * p1] {
        pilaster(w, &front, u - 0.55 * (u - c).signum(), 0.6);
    }
    back(w, &f.flipped().moved(0.0, 0.0, DEEP), wing);
    // End of the pavilion.
    let end = Frame {
        o: f.at(s * p1, 0.0, 0.0),
        r: f.n * -s,
        up: f.up,
        n: f.r * s,
    };
    let mut holes = Vec::new();
    for k in [-7.4, 0.0, 7.4] {
        holes.push(Hole::pair(k, 1.55));
        holes.push(Hole::low(k - 1.5, 0.75));
        holes.push(Hole::low(k + 1.5, 0.75));
    }
    wall(w, &end, [-DEEP, DEEP], &holes, true);
    for u in [-DEEP + 0.55, DEEP - 0.55] {
        pilaster(w, &end, u, 0.6);
    }
    roof(w, f, wing);
}

/// Plain wall toward the tracks: even windows under flat lintels.
fn back(w: &mut Work, f: &Frame, wing: &Wing) {
    let s = -wing.side;
    let [p0, p1] = wing.pavilion;
    let mut holes = Vec::new();
    for ([a, z], n) in [([SIDE, p0], wing.rear), ([p0, p1], 12)] {
        for i in 0..n {
            let u = a + (z - a) * (i as f32 + 0.5) / n as f32;
            let hole = Hole::low(s * u, 0.55);
            holes.push(Hole { v: UPPER, ..hole });
            if wing.shop.is_some_and(|c| (u - c).abs() < 2.9) {
                continue;
            }
            let door = i % 5 == 3;
            let foot = if door { 0.12 } else { LOWER[0] };
            holes.push(Hole {
                v: [foot, LOWER[1]],
                ..hole
            });
        }
    }
    wall(w, f, order(s * SIDE, s * p1), &holes, false);
    let pipe = w.iron(0x8f8578);
    if !w.far() {
        for u in [SIDE + 0.5, p0, (p0 + p1) / 2.0, p1 - 0.5] {
            let at = |z: f32, d: f32| f.at(s * u, z, d);
            let path = [at(0.0, 0.16), at(11.6, 0.16), at(12.3, OVER - 0.1)];
            w.b.pipe(pipe, &path, 0.08, 6);
        }
    }
    if let Some(c) = wing.shop {
        let (c, trim) = (s * c, w.k.trim);
        for (u0, u1, v0, v1) in [
            (-2.6, -1.9, FOOT, 4.6),
            (1.9, 2.6, FOOT, 4.6),
            (-2.75, 2.75, 4.6, 5.4),
        ] {
            w.b.bar(trim, f, c + u0, c + u1, v0, v1, 0.0, 0.28, skip::BACK);
        }
        w.b.rect(w.k.lit, f, c - 1.9, c + 1.9, 0.0, 4.6, 0.03);
        let iron = w.iron(0x25282a);
        if !w.far() {
            for i in 0..=6 {
                let u = c - 1.9 + 3.8 / 6.0 * i as f32;
                w.b.bar(iron, f, u - 0.04, u + 0.04, 0.0, 4.6, 0.03, 0.1, skip::BACK);
            }
            for v in [0.05, 2.6, 4.5] {
                w.b.bar(
                    iron,
                    f,
                    c - 1.9,
                    c + 1.9,
                    v,
                    v + 0.09,
                    0.03,
                    0.11,
                    skip::BACK,
                );
            }
        }
    }
}

fn order(a: f32, z: f32) -> [f32; 2] {
    [a.min(z), a.max(z)]
}

#[derive(Clone, Copy)]
struct Hole {
    u: f32,
    half: f32,
    v: [f32; 2],
    /// Two sashes with a stone post between, under an arch.
    pair: bool,
}

impl Hole {
    fn pair(u: f32, half: f32) -> Self {
        Self {
            u,
            half,
            v: UPPER,
            pair: true,
        }
    }

    fn low(u: f32, half: f32) -> Self {
        Self {
            u,
            half,
            v: LOWER,
            pair: false,
        }
    }

    /// One window on each floor.
    fn single(u: f32, half: f32) -> Self {
        Self {
            u,
            half,
            v: [f32::NAN; 2],
            pair: false,
        }
    }

    fn floors(self) -> Vec<Self> {
        if self.v[0].is_nan() {
            [LOWER, UPPER].map(|v| Self { v, ..self }).into()
        } else {
            vec![self]
        }
    }
}

fn wall(w: &mut Work, f: &Frame, [a, z]: [f32; 2], holes: &[Hole], street: bool) {
    let rock = w.k.rhyolite;
    let trim = w.k.trim;
    let holes: Vec<Hole> = holes
        .iter()
        .filter(|h| h.u > a && h.u < z)
        .flat_map(|h| h.floors())
        .collect();
    let rect = |u0: f32, u1: f32, v0: f32, v1: f32| {
        segmental((u0 + u1) / 2.0, (u1 - u0) / 2.0, v0, v1, 0.0, 1)
    };
    if w.far() {
        w.b.rect(rock, f, a, z, FOOT, EAVE, 0.0);
        for h in holes {
            w.b.rect(
                trim,
                f,
                h.u - h.half - 0.4,
                h.u + h.half + 0.4,
                h.v[0] - 0.3,
                h.v[1] + 0.8,
                0.02,
            );
            w.b.rect(
                w.k.blind,
                f,
                h.u - h.half,
                h.u + h.half,
                h.v[0],
                h.v[1],
                0.05,
            );
        }
        return;
    }
    let rings: Vec<Vec<Vec2>> = holes
        .iter()
        .map(|h| rect(h.u - h.half, h.u + h.half, h.v[0], h.v[1]))
        .collect();
    flat_holed(&mut w.b, rock, f, &rect(a, z, FOOT, EAVE), &rings, 0.0);
    // Foot of dressed stone.
    let foot = if street { 0.62 } else { 0.9 };
    w.b.bar(w.k.base, f, a, z, FOOT, foot, 0.0, 0.12, skip::BACK);
    for (h, ring) in holes.iter().zip(&rings) {
        let (l, r) = (h.u - h.half, h.u + h.half);
        let [v0, v1] = h.v;
        reveal(&mut w.b, trim, f, ring, [-0.42, 0.0]);
        w.b.bar(
            trim,
            f,
            l - 0.16,
            r + 0.16,
            v0 - 0.26,
            v0,
            -0.3,
            0.13,
            skip::BACK,
        );
        if h.pair {
            w.b.bar(
                trim,
                f,
                h.u - 0.14,
                h.u + 0.14,
                v0,
                v1,
                -0.4,
                0.0,
                skip::BACK | skip::CAPS,
            );
            sash(w, f, [l, h.u - 0.14, v0, v1], -0.3, h.u);
            sash(w, f, [h.u + 0.14, r, v0, v1], -0.3, h.u);
        } else if v0 < UPPER[0] {
            shopfront(w, f, [l, r, v0, v1], -0.3);
        } else {
            sash(w, f, [l, r, v0, v1], -0.3, h.u);
        }
        if h.pair && street {
            arch(w, f, h.u, h.half + 0.1, v1);
            if w.near() {
                downlight(w, f, h.u, 0.06, 900.0);
            }
        } else if !street {
            let (l, r) = (l - 0.2, r + 0.2);
            w.b.bar(trim, f, l, r, v1, v1 + 0.5, 0.0, 0.05, skip::BACK);
            continue;
        } else {
            // Lintel on stepped shoulders.
            w.b.bar(
                trim,
                f,
                l - 0.62,
                r + 0.62,
                v1,
                v1 + 0.72,
                0.0,
                0.05,
                skip::BACK,
            );
        }
        let deep = if h.pair { 0.95 } else { 0.62 };
        for (p, q) in [(l - deep, l), (r, r + deep)] {
            w.b.bar(
                trim,
                f,
                p.max(a),
                q.min(z),
                v1 - 0.62,
                v1 + 0.01,
                0.0,
                0.05,
                skip::BACK,
            );
        }
    }
}

/// Pointed fan of stones over a pair of windows.
fn arch(w: &mut Work, f: &Frame, u: f32, half: f32, z: f32) {
    let n = if w.near() { 9 } else { 5 };
    let trim = w.k.trim;
    let rise = 0.72;
    let point = |t: f32, out: f32| {
        let x = -1.0 + 2.0 * t;
        let y = (1.0 - x * x).max(0.0).sqrt() * rise;
        let d = Vec2::new(x * rise, y.max(0.12)).normalize_or(Vec2::Y);
        Vec2::new(u + x * half, z + y) + d * out
    };
    // Carved face under the arch.
    let mut face = vec![Vec2::new(u - half, z)];
    face.push(Vec2::new(u + half, z));
    face.extend((1..12).map(|i| point(1.0 - i as f32 / 12.0, 0.0)));
    flat(&mut w.b, trim.shaded(0.93), f, &face, 0.01);
    for i in 0..n {
        let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        let e = 0.0022;
        let ring = [
            point(t1 - e, 0.0),
            point(t1 - e, 0.62),
            point(t0 + e, 0.62),
            point(t0 + e, 0.0),
        ];
        let tone = 0.95 + 0.04 * ((i * 5) % 3) as f32;
        solid(&mut w.b, trim.shaded(tone), f, &ring, [0.0, 0.06]);
    }
    if w.near() {
        let c = Vec2::new(u, z + 0.33);
        let cell = w.cell(0.035);
        carve(
            &mut w.b,
            trim,
            f,
            [u - 0.4, u + 0.4, z + 0.05, z + 0.62],
            cell,
            0.01,
            |p| {
                let q = p - c;
                let x = Vec2::new(q.x.abs(), q.y);
                dome(q, Vec2::ZERO, Vec2::splat(0.13), 0.06).max(volute(
                    x,
                    Vec2::new(0.24, -0.06),
                    0.13,
                    0.05,
                    1.0,
                    0.0,
                ))
            },
        );
    }
}

/// Lamp under the eave which grazes the stone below.  `d` is the stone's face.
fn downlight(w: &mut Work, f: &Frame, u: f32, d: f32, candela: f32) {
    let from = f.at(u, 12.1, d + 0.4);
    w.b.disc(w.k.globe, from + f.up * 0.06, -f.up, 0.06, 8);
    let color = rtd_render::kelvin(2900.0);
    w.spot(from, f.at(u, 7.4, d), color, candela, 0.35);
}

fn pilaster(w: &mut Work, f: &Frame, u: f32, half: f32) {
    if w.far() {
        w.b.rect(w.k.trim, f, u - half, u + half, FOOT, EAVE, 0.12);
        return;
    }
    let trim = w.k.trim;
    w.b.bar(
        trim,
        f,
        u - half,
        u + half,
        FOOT,
        EAVE,
        0.0,
        0.2,
        skip::BACK | skip::CAPS,
    );
    w.b.bar(
        trim,
        f,
        u - half - 0.05,
        u + half + 0.05,
        FOOT,
        1.2,
        0.0,
        0.27,
        skip::BACK,
    );
    w.b.bar(
        trim,
        f,
        u - half - 0.05,
        u + half + 0.05,
        12.3,
        12.6,
        0.0,
        0.26,
        skip::BACK,
    );
    if w.near() {
        downlight(w, f, u, 0.2, 3500.0);
        w.b.disc(trim.shaded(0.8), f.at(u, 5.6, 0.215), f.n, 0.24, 16);
        w.b.disc(trim, f.at(u, 5.6, 0.225), f.n, 0.17, 16);
        // Downspout.
        let pipe = w.iron(0xb8ad96);
        w.b.tube(
            pipe,
            f.at(u + half - 0.12, 0.2, 0.3),
            f.at(u + half - 0.12, 12.4, 0.3),
            0.06,
            0.06,
            8,
            false,
        );
    }
}

/// Pale bay with an arched door under paired windows.
fn entrance(w: &mut Work, f: &Frame, u: f32, half: f32) {
    let trim = w.k.trim;
    let out = 0.35;
    let g = &f.moved(0.0, 0.0, out);
    if w.far() {
        w.b.bar(
            trim,
            f,
            u - half,
            u + half,
            FOOT,
            EAVE,
            0.0,
            out,
            skip::BACK,
        );
        w.b.rect(w.k.blind, g, u - 1.4, u + 1.4, UPPER[0], UPPER[1], 0.02);
        w.b.rect(w.k.blind, g, u - 1.0, u + 1.0, 0.0, 4.4, 0.02);
        return;
    }
    let grand = half > 2.5;
    // Upper windows.
    let (wide, post) = if grand { (1.62, 0.16) } else { (1.15, 0.12) };
    let [v0, v1] = UPPER;
    let window = segmental(u, wide, v0, v1, 0.0, 1);
    // Door.
    let (dw, spring, rise) = if grand {
        (1.25, 3.3, 1.2)
    } else {
        (1.1, 3.2, 1.05)
    };
    let n = if w.near() { 16 } else { 8 };
    let door = segmental(u, dw, 0.0, spring, rise, n);
    let outline = segmental(u, half, FOOT, EAVE, 0.0, 1);
    flat_holed(
        &mut w.b,
        trim,
        g,
        &outline,
        &[window.clone(), door.clone()],
        0.0,
    );
    for s in [-1.0f32, 1.0] {
        let e = Frame {
            o: g.at(u + s * half, 0.0, 0.0),
            r: g.n * -s,
            up: g.up,
            n: g.r * s,
        };
        w.b.rect(
            trim,
            &e,
            (s * 0.0).min(s * out),
            (s * out).max(0.0),
            FOOT,
            EAVE,
            0.0,
        );
        // Stiles at the edges.
        let c = u + s * (half - 0.28);
        w.b.bar(
            trim,
            g,
            c - 0.28,
            c + 0.28,
            FOOT,
            EAVE,
            0.0,
            0.09,
            skip::BACK | skip::CAPS,
        );
    }
    reveal(&mut w.b, trim, g, &window, [-0.6, 0.0]);
    w.b.bar(
        trim,
        g,
        u - post,
        u + post,
        v0,
        v1,
        -0.55,
        0.0,
        skip::BACK | skip::CAPS,
    );
    sash(w, g, [u - wide, u - post, v0, v1], -0.45, u);
    sash(w, g, [u + post, u + wide, v0, v1], -0.45, u);
    w.b.bar(
        trim,
        g,
        u - half,
        u + half,
        v0 - 0.75,
        v0 - 0.42,
        0.0,
        0.14,
        skip::BACK,
    );
    w.b.bar(
        trim,
        g,
        u - wide - 0.3,
        u + wide + 0.3,
        v0 - 0.2,
        v0,
        -0.3,
        0.12,
        skip::BACK,
    );
    w.b.bar(
        trim,
        g,
        u - half + 0.5,
        u + half - 0.5,
        v1 + 0.45,
        v1 + 0.6,
        0.0,
        0.06,
        skip::BACK,
    );
    // Hood over the door.
    reveal(&mut w.b, trim, g, &door, [-0.75, 0.0]);
    let rib = |grow: f32| segmental(u, dw + grow, 0.0, spring, rise + grow, n);
    for (g0, g1, d) in [(0.05, 0.34, 0.05), (0.42, 0.6, 0.16)] {
        let (inner, outer) = (rib(g0), rib(g1));
        for i in 2..inner.len() - 1 {
            let ring = [inner[i], outer[i], outer[i + 1], inner[i + 1]];
            solid(&mut w.b, trim, g, &ring, [0.0, d]);
        }
    }
    for s in [-1.0f32, 1.0] {
        let (a, z) = (u + s * (dw + 0.02), u + s * (half - 0.05));
        let [a, z] = order(a, z);
        // Impost carved with rosettes.
        w.b.bar(
            trim,
            g,
            a,
            z,
            spring - 0.62,
            spring - 0.5,
            0.0,
            0.14,
            skip::BACK,
        );
        w.b.bar(
            trim,
            g,
            a,
            z,
            spring - 0.02,
            spring + 0.1,
            0.0,
            0.14,
            skip::BACK,
        );
        if w.near() {
            let cell = w.cell(0.035);
            carve(
                &mut w.b,
                trim,
                g,
                [a, z, spring - 0.5, spring - 0.02],
                cell,
                0.02,
                |p| {
                    let x = ((p.x - a) / 0.42).fract() * 0.42 - 0.21;
                    let q = Vec2::new(x, p.y - spring + 0.26);
                    let petals = 0.8 + 0.2 * (q.to_angle() * 6.0).cos();
                    dome(q, Vec2::ZERO, Vec2::splat(0.19 * petals), 0.07)
                },
            );
        }
    }
    // Glazed door in a dark frame.
    let d = -0.6;
    flat(&mut w.b, w.k.lit, g, &door, d);
    let dark = w.iron(0x23282a);
    for x in [-dw, -0.04, dw - 0.08] {
        w.b.bar(
            dark,
            g,
            u + x,
            u + x + 0.08,
            0.0,
            spring,
            d,
            d + 0.08,
            skip::BACK,
        );
    }
    w.b.bar(
        dark,
        g,
        u - dw,
        u + dw,
        2.45,
        2.62,
        d,
        d + 0.09,
        skip::BACK | skip::ENDS,
    );
    w.b.bar(
        dark,
        g,
        u - dw,
        u + dw,
        0.0,
        0.3,
        d,
        d + 0.07,
        skip::BACK | skip::ENDS,
    );
    w.b.bar(
        w.k.base,
        g,
        u - dw - 0.3,
        u + dw + 0.3,
        FOOT,
        0.03,
        -0.7,
        0.1,
        skip::BACK,
    );
    if w.near() {
        for s in [-1.0f32, 1.0] {
            downlight(w, g, u + s * (half - 0.28), 0.09, 3500.0);
        }
    }
}

fn roof(w: &mut Work, f: &Frame, wing: &Wing) {
    let s = wing.side;
    let [p0, p1] = wing.pavilion;
    let dark = w.iron(0x3a3c3d);
    let z0 = f.o.z;
    let drop = EAVE - OVER * SLOPE;
    // Pavilion: hipped on every side.
    let out = DEEP + OVER;
    let (u0, u1) = (p0 - OVER, p1 + OVER);
    let ridge = EAVE + DEEP * SLOPE;
    let at = |u: f32, d: f32, z: f32| f.at(s * u, z, d);
    let (r0, r1) = (u0 + out, u1 - out);
    let mut plane = |q: [Vec3; 4]| {
        let q = if (q[1] - q[0]).cross(q[3] - q[0]).z < 0.0 {
            [q[1], q[0], q[3], q[2]]
        } else {
            q
        };
        let r = (q[1] - q[0]).normalize_or(Vec3::X);
        let uv = q.map(|p| {
            let d = p - q[0];
            let x = d.dot(r);
            Vec2::new(x, (d - r * x).length())
        });
        w.b.quad_uv(w.k.tile, q, uv);
    };
    for d in [out, -out] {
        plane([
            at(u0, d, drop),
            at(u1, d, drop),
            at(r1, 0.0, ridge),
            at(r0, 0.0, ridge),
        ]);
    }
    for (u, r) in [(u1, r1), (u0, r0)] {
        plane([
            at(u, out, drop),
            at(u, -out, drop),
            at(r, 0.0, ridge),
            at(r, 0.0, ridge),
        ]);
    }
    // Low part: slopes on both sides of a flat deck.
    let flat = 16.9;
    let top = DEEP - (flat - EAVE) / SLOPE;
    for d in [1.0, -1.0] {
        plane([
            at(SIDE, d * out, drop),
            at(p0 + 3.0, d * out, drop),
            at(p0 + 12.0, d * top, flat),
            at(SIDE, d * top, flat),
        ]);
    }
    let deck = polygon(&trace(
        f,
        &[
            (s * SIDE, top),
            (s * (p0 + 12.0), top),
            (s * (p0 + 12.0), -top),
            (s * SIDE, -top),
        ],
    ));
    let deck = if s < 0.0 {
        let mut d = deck;
        d.outer.reverse();
        d
    } else {
        deck
    };
    w.b.floor(w.iron(0xb9b8b2), &deck, z0 + flat, true);
    // Eaves: gutter, soffit, and brackets.
    let lines = [vec![
        (SIDE, DEEP),
        (p0, DEEP),
        (p1, DEEP),
        (p1, -DEEP),
        (p0, -DEEP),
        (SIDE, -DEEP),
    ]];
    for line in lines {
        let path = super::center::sided(f, s, &line);
        let profile = [
            (0.0, EAVE - 1.25),
            (0.1, EAVE - 1.2),
            (0.1, EAVE - 0.95),
            (0.03, EAVE - 0.93),
            (0.03, EAVE - 0.72),
            (OVER - 0.1, EAVE - 0.72),
            (OVER - 0.02, EAVE - 0.7),
            (OVER + 0.04, EAVE - 0.5),
            (OVER, EAVE - 0.5),
        ];
        let profile = if w.far() {
            vec![profile[0], profile[5], profile[7]]
        } else {
            profile.to_vec()
        };
        sweep(&mut w.b, dark, &path, &profile);
        if w.near() {
            let b = &mut w.b;
            along(&path, 0.0, 1.35, |g, _| {
                b.bar(
                    dark,
                    g,
                    -0.07,
                    0.07,
                    EAVE - 0.94,
                    EAVE - 0.73,
                    0.02,
                    0.85,
                    skip::BACK | skip::TOP,
                );
            });
        }
    }
    if w.far() {
        return;
    }
    for d in [1.0f32, -1.0] {
        let (g, list) = if d > 0.0 {
            (*f, wing.dormers)
        } else {
            (f.flipped(), wing.rear_dormers)
        };
        for &u in list {
            dormer(w, &g, d * s * u, 8.6, 1.35);
        }
        dormer(w, &g, d * s * (p0 + p1) / 2.0, 8.2, 2.35);
    }
    let end = Frame {
        r: f.n * -s,
        n: f.r * s,
        ..*f
    };
    dormer(w, &end.moved(0.0, 0.0, p1 - DEEP), 0.0, 8.2, 2.35);
}

/// Hipped dormer with two windows, its face `d` from the middle.
fn dormer(w: &mut Work, f: &Frame, u: f32, d: f32, half: f32) {
    let low = EAVE + (DEEP - d) * SLOPE;
    let high = low + 1.12;
    let lap = w.iron(0x5c5a57);
    w.b.bar(
        lap,
        f,
        u - half,
        u + half,
        low - 0.1,
        high,
        d - 4.0,
        d,
        skip::BACK | skip::CAPS,
    );
    let g = f.moved(0.0, 0.0, d);
    for s in [-1.0f32, 1.0] {
        let c = u + s * half * 0.44;
        let wide = half * 0.36;
        w.b.bar(
            w.iron(0x2c2f30),
            &g,
            c - wide - 0.07,
            c + wide + 0.07,
            low + 0.12,
            high - 0.1,
            0.0,
            0.05,
            skip::BACK,
        );
        w.b.rect(
            w.k.lit,
            &g,
            c - wide,
            c + wide,
            low + 0.2,
            high - 0.17,
            0.06,
        );
    }
    // Hip roof that dies into the slope.
    let (o, r) = (0.42, high + (half + 0.42) * SLOPE);
    let e = |x: f32, z: f32, y: f32| g.at(u + x, z, y);
    let wide = half + o;
    let back = -((r - low) / SLOPE) - 0.6;
    let tile = w.k.tile;
    w.b.quad(
        tile,
        [
            e(-wide, high, o),
            e(wide, high, o),
            e(0.0, r, o - wide),
            e(0.0, r, o - wide),
        ],
    );
    w.b.quad(
        tile,
        [
            e(wide, high, o),
            e(wide, high, back),
            e(0.0, r, back),
            e(0.0, r, o - wide),
        ],
    );
    w.b.quad(
        tile,
        [
            e(-wide, high, back),
            e(-wide, high, o),
            e(0.0, r, o - wide),
            e(0.0, r, back),
        ],
    );
    w.b.bar(
        w.iron(0x3a3c3d),
        &g,
        u - wide,
        u + wide,
        high - 0.1,
        high + 0.01,
        back,
        o,
        skip::BACK,
    );
}
