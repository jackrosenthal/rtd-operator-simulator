//! Covered footbridge over US 36 at Table Mesa Station, between the parking
//! garage and the platform for buses toward Denver.
//!
//! Heights and plan come from the lidar survey of 2020, and the truss from the
//! engineers' cross-section.  On the bridge's frame, `u` runs toward the
//! garage from midspan, and `d` to the right of that.

use std::f32::consts::FRAC_PI_2;

use glam::{DVec2, Vec2, Vec3};
use rtd_core::geo;
use rtd_render::{Surface, kelvin};

use super::Stage;
use crate::kit::{Builder, Frame, Skin, skip};
use crate::palette::Lamp;

const POSITION: [f64; 2] = [39.986_118_09, -105.233_757_61];
const ALONG: Vec2 = Vec2::new(0.342_4, 0.939_6);
/// Ends of the truss, which rest on the piers.
const ENDS: [f32; 2] = [-30.4, 31.8];
const BAYS: usize = 16;
/// Height of the deck at midspan, and the rise per meter toward the garage.
const DECK: f32 = 7.77;
const GRADE: f32 = 0.020_5;
/// Middle of each truss, from the center line.
const TRUSS: f32 = 2.2;
const GLASS: f32 = 2.04;
const EDGE: f32 = 3.1;
const EAVE: f32 = 2.85;
/// Heights above the deck.
const TRUSS_TOP: f32 = 3.35;
const EAVE_TOP: f32 = 3.62;
const RIDGE: f32 = 4.27;
/// Ground at each tower.
const SOUTH: f32 = 1.35;
const NORTH: f32 = 1.2;

pub(super) struct Skins {
    pub rust: Skin,
    pub roof: Skin,
    pub soffit: Skin,
    pub precast: Skin,
    pub pier: Skin,
    pub stone: Skin,
    pub concrete: Skin,
    pub alloy: Skin,
    pub teal: Skin,
    pub dark: Skin,
    pub clear: Skin,
    pub core: Skin,
}

/// Whether a bridge deck of the map lies on this bridge, whose model has one.
pub(crate) fn covers(positions: &[Vec3], origin: DVec2) -> bool {
    let at = geo::project(POSITION[0], POSITION[1]);
    let inside = |p: &Vec3| {
        let q = (origin + p.truncate().as_dvec2() - at).as_vec2();
        q.dot(ALONG).abs() < 45.0 && q.perp_dot(ALONG).abs() < 7.0
    };
    at.distance_squared(origin) < 1e6 && positions.iter().all(inside)
}

pub(super) fn skins(s: &Stage) -> Skins {
    Skins {
        rust: s.tint(Surface::MetalPainted, 0x80523f),
        roof: s.tint(Surface::MetalPainted, 0x5c2e32),
        soffit: s.tint(Surface::MetalCorrugated, 0x9a8258),
        precast: s.tint(Surface::Plaster, 0x8a604e),
        pier: s.tint(Surface::ConcretePanel, 0xb1945f),
        stone: s.tint(Surface::Stone, 0x9c7763),
        concrete: s.tint(Surface::ConcretePanel, 0xa8a49b),
        alloy: s.paint(0x9a9e9c),
        teal: s.paint(0x6f958e),
        dark: s.matte(0x1b1a1b),
        clear: Skin::from(s.p.clear),
        core: s.matte(0x72858a),
    }
}

pub fn build(s: &mut Stage) {
    let k = skins(s);
    let f = Frame::wall(Vec3::ZERO, ALONG.extend(0.0));
    let mark = s.b.mark();
    span(s, &k, &f);
    s.b.raise(mark, |p| p.dot(ALONG) * GRADE);
    piers(s, &k, &f);
    south_tower(s, &k, &f);
    stairs(s, &k, &f);
    north_tower(s, &k, &f);
}

/// Square bar between two points in a plane which faces `n`.
pub(super) fn strut(b: &mut Builder, skin: Skin, [p, q]: [Vec3; 2], n: Vec3, half: f32) {
    let r = (q - p).normalize();
    let g = Frame {
        o: p,
        r,
        up: n.cross(r),
        n,
    };
    let w = p.distance(q);
    b.bar(skin, &g, 0.0, w, -half, half, -half, half, skip::ENDS);
}

/// A shape in a frame's plane, drawn out between two depths.  `at(0, 0)` must
/// see each corner, which run counterclockwise.
pub(super) fn prism(b: &mut Builder, skin: Skin, f: &Frame, shape: &[Vec2], [d0, d1]: [f32; 2]) {
    let at = |p: Vec2, d: f32| f.at(p.x, p.y, d);
    for i in 0..shape.len() {
        let (p, q) = (shape[i], shape[(i + 1) % shape.len()]);
        b.quad(skin, [at(p, d1), at(p, d0), at(q, d0), at(q, d1)]);
        if p.perp_dot(q).abs() < 1e-3 {
            continue;
        }
        b.tri(skin, [at(Vec2::ZERO, d1), at(p, d1), at(q, d1)]);
        b.tri(skin, [at(Vec2::ZERO, d0), at(q, d0), at(p, d0)]);
    }
}

/// One plane of a metal roof, from the eave up to the ridge, with `width`
/// meters along the eave.  Corners run counterclockwise from above, starting
/// at the eave.
pub(super) fn metal_roof(s: &mut Stage, k: &Skins, q: [Vec3; 4], width: f32) {
    s.b.quad(k.roof, q);
    let under = Vec3::Z * -0.17;
    s.b.quad(k.soffit, [q[3], q[2], q[1], q[0]].map(|p| p + under));
    for i in 0..4 {
        let (a, z) = (q[i], q[(i + 1) % 4]);
        s.b.quad(k.roof, [a + under, z + under, z, a]);
    }
    if !s.near() {
        return;
    }
    let n = (q[1] - q[0]).cross(q[3] - q[0]).normalize();
    let count = (width / 0.45) as u32;
    for i in 1..count {
        let t = i as f32 / count as f32;
        let ends = [q[0].lerp(q[1], t), q[3].lerp(q[2], t)];
        strut(&mut s.b, k.roof.shaded(0.9), ends, n, 0.022);
    }
}

/// Gable roof on a frame whose `u` runs along the ridge.
pub(super) fn gable(
    s: &mut Stage,
    k: &Skins,
    f: &Frame,
    u: [f32; 2],
    half: f32,
    [eave, ridge]: [f32; 2],
) {
    for (g, [a, z]) in [(*f, u), (f.flipped(), [-u[1], -u[0]])] {
        let q = [
            g.at(a, eave, half),
            g.at(z, eave, half),
            g.at(z, ridge, 0.0),
            g.at(a, ridge, 0.0),
        ];
        metal_roof(s, k, q, z - a);
    }
}

fn span(s: &mut Stage, k: &Skins, f: &Frame) {
    let [a, z] = ENDS;
    let floor = f.shelf(0.0, DECK, 0.0);
    s.b.rect(k.concrete, &floor, a, z + 6.8, -GLASS, GLASS, 0.0);
    let under = Frame {
        up: f.n,
        n: -f.up,
        ..f.moved(0.0, DECK - 0.2, 0.0)
    };
    let shade = k.concrete.shaded(0.7);
    s.b.rect(shade, &under, a, z + 6.8, -EDGE, EDGE, 0.0);
    let bay = (z - a) / BAYS as f32;
    if !s.far() {
        // Beams across, below the deck.
        for i in 0..=BAYS {
            let u = a + bay * i as f32;
            let [low, high] = [DECK - 0.62, DECK - 0.2];
            s.b.bar(
                k.rust,
                f,
                u - 0.1,
                u + 0.1,
                low,
                high,
                -EDGE,
                EDGE,
                skip::TOP,
            );
        }
    }
    gable(s, k, f, [a, z + 7.0], EAVE, [DECK + EAVE_TOP, DECK + RIDGE]);
    for g in [*f, f.flipped()] {
        side(s, k, &g, bay, g.r == f.r);
    }
    if s.far() {
        return;
    }
    for i in 0..BAYS / 2 {
        let u = a + bay * (2.0 * i as f32 + 1.0);
        let lamp = s.p.lamp(Lamp::Ceiling);
        let v = DECK + 3.5;
        s.b.bar(lamp, f, u - 0.6, u + 0.6, v, v + 0.08, -0.12, 0.12, 0);
        if s.near() && i % 2 == 0 {
            s.lamp(
                f.at(u + bay, v - 0.2 + u * GRADE, 0.0),
                kelvin(4000.0),
                420.0,
                14.0,
            );
        }
    }
}

/// One truss, with the glass behind and the catwalk in front.
fn side(s: &mut Stage, k: &Skins, f: &Frame, bay: f32, forward: bool) {
    // Seen from the other side, the bridge runs the other way.
    let flip = |[a, z]: [f32; 2]| if forward { [a, z] } else { [-z, -a] };
    let [a, z] = flip(ENDS);
    let [e, w] = flip([ENDS[0], ENDS[1] + 6.8]);
    let v = |h: f32| DECK + h;
    let (near, far) = (s.near(), s.far());

    // Fascia, deck edge, and chords.
    s.b.bar(k.rust, f, a, z, v(-0.72), v(-0.26), EDGE - 0.1, EDGE, 0);
    let grating = f.shelf(0.0, v(-0.26), 0.0);
    let steel = s.tint(Surface::MetalTread, 0x8f9193);
    s.b.rect(steel, &grating, a, z, -EDGE, -GLASS, 0.0);
    s.b.rect(k.alloy, f, e, w, v(-0.26), v(0.05), GLASS + 0.02);
    let (d0, d1) = (TRUSS - 0.15, TRUSS + 0.15);
    s.b.bar(k.rust, f, e, w, v(3.05), v(TRUSS_TOP), d0, d1, 0);
    s.b.rect(k.rust, f, e, w, v(TRUSS_TOP), v(EAVE_TOP), GLASS);

    // Rust panels above and below the glass, seen from both sides.
    for (g, [e, w], d) in [(*f, [e, w], GLASS), (f.flipped(), [-w, -e], -GLASS)] {
        s.b.rect(k.rust, &g, e, w, v(0.05), v(0.5), d);
        s.b.rect(k.rust, &g, e, w, v(2.68), v(3.05), d);
    }
    s.b.rect(k.clear, f, e, w, v(0.5), v(2.68), GLASS);
    let half = 0.14;
    for i in 0..=BAYS {
        let u = a + bay * i as f32;
        let (lo, hi) = ((u - half).max(a), (u + half).min(z));
        s.b.bar(
            k.rust,
            f,
            lo,
            hi,
            v(-0.26),
            v(3.05),
            d0,
            d1,
            skip::TOP | skip::BOTTOM,
        );
        if i == BAYS {
            break;
        }
        // Diagonals lean toward the nearer end.
        let next = u + bay;
        let (top, foot) = if i < BAYS / 2 { (u, next) } else { (next, u) };
        let ends = [f.at(top, v(3.02), TRUSS), f.at(foot, v(-0.1), TRUSS)];
        strut(&mut s.b, k.rust, ends, f.n, 0.1);
        if far {
            continue;
        }
        let (d, e) = (GLASS - 0.03, GLASS + 0.04);
        for j in 1..3 {
            let u = u + bay * j as f32 / 3.0;
            let sides = skip::TOP | skip::BOTTOM;
            s.b.bar(k.alloy, f, u - 0.03, u + 0.03, v(0.5), v(2.68), d, e, sides);
        }
        if near {
            // Vents.
            for j in 0..3 {
                let u = u + bay * (j as f32 + 0.5) / 3.0;
                for h in [0.2, 0.3, 2.83, 2.93] {
                    let (low, high) = (v(h), v(h + 0.04));
                    s.b.rect(k.dark, f, u - 0.3, u + 0.3, low, high, GLASS + 0.006);
                }
            }
        }
    }
    for h in [0.5, 2.62] {
        s.b.bar(
            k.alloy,
            f,
            e,
            w,
            v(h),
            v(h + 0.06),
            GLASS - 0.03,
            GLASS + 0.05,
            0,
        );
    }
    s.b.bar(
        k.rust,
        f,
        a,
        z,
        v(1.1),
        v(1.24),
        TRUSS - 0.09,
        TRUSS + 0.05,
        0,
    );
    if far {
        return;
    }
    let rail = |h: f32| [f.at(a, v(h), EDGE - 0.04), f.at(z, v(h), EDGE - 0.04)];
    for h in [0.3, 0.82] {
        let [p, q] = rail(h);
        s.b.tube(k.rust, p, q, 0.028, 0.028, 6, false);
    }
    // A handrail for riders.
    let [p, q] = [e, w].map(|u| f.at(u, v(0.92), GLASS - 0.12));
    s.b.tube(k.teal, p, q, 0.025, 0.025, 6, false);
    let count = if near { BAYS * 3 } else { BAYS };
    for i in 0..=count {
        let u = a + (z - a) * i as f32 / count as f32;
        let (p, q) = (
            f.at(u, v(-0.26), EDGE - 0.04),
            f.at(u, v(0.82), EDGE - 0.04),
        );
        s.b.tube(k.rust, p, q, 0.025, 0.025, 5, false);
    }
}

/// Hammerhead piers, with fins beside the ends of the truss.
fn piers(s: &mut Stage, k: &Skins, f: &Frame) {
    let across = f.turned(FRAC_PI_2);
    for (u, end, ground) in [(ENDS[0], -1.0, 0.3), (ENDS[1], 1.0, NORTH - 0.1)] {
        let top = DECK + u * GRADE - 0.76;
        // `across` faces along the bridge.
        let g = across.moved(0.0, top, 0.0);
        let shape = [
            [-3.1, 0.0],
            [-3.1, -0.45],
            [-1.35, -1.35],
            [-1.15, ground - 0.8 - top],
            [1.15, ground - 0.8 - top],
            [1.35, -1.35],
            [3.1, -0.45],
            [3.1, 0.0],
        ]
        .map(Vec2::from);
        prism(&mut s.b, k.pier, &g, &shape, [u - 0.62, u + 0.62]);
        let fin = f.moved(u + end * 0.35, top, 0.0);
        let shape = if end > 0.0 {
            [[-0.35, -0.5], [0.55, -0.5], [0.45, 1.0], [0.0, 2.1]]
        } else {
            [[-0.55, -0.5], [0.35, -0.5], [0.0, 2.1], [-0.45, 1.0]]
        }
        .map(Vec2::from);
        for d in [-3.42, 3.12] {
            prism(&mut s.b, k.precast, &fin, &shape, [d, d + 0.3]);
        }
    }
}

/// Glass in a rust frame, `[columns, rows]` of lights, with a pale shaft
/// behind.
pub(super) fn glazed(s: &mut Stage, k: &Skins, f: &Frame, r: [f32; 4], [columns, rows]: [u32; 2]) {
    let [u0, u1, v0, v1] = r;
    s.b.rect(k.core, f, u0, u1, v0, v1, -0.45);
    s.b.rect(k.clear, f, u0, u1, v0, v1, -0.06);
    if s.far() {
        return;
    }
    let width = if s.near() { 0.035 } else { 0.05 };
    for i in 0..=columns {
        let u = u0 + (u1 - u0) * i as f32 / columns as f32;
        s.b.bar(
            k.alloy,
            f,
            u - width,
            u + width,
            v0,
            v1,
            -0.08,
            0.03,
            skip::BACK,
        );
    }
    for i in 0..=rows {
        let v = v0 + (v1 - v0) * i as f32 / rows as f32;
        s.b.bar(
            k.alloy,
            f,
            u0,
            u1,
            v - width,
            v + width,
            -0.08,
            0.025,
            skip::BACK,
        );
    }
}

/// Black louvers between two heights.
fn louvers(s: &mut Stage, k: &Skins, f: &Frame, r: [f32; 4]) {
    let [u0, u1, v0, v1] = r;
    s.b.rect(k.dark, f, u0, u1, v0, v1, -0.05);
    if !s.near() {
        return;
    }
    let gray = s.matte(0x34302f);
    for i in 0..((v1 - v0) / 0.15) as u32 {
        let v = v0 + 0.15 * i as f32;
        s.b.bar(gray, f, u0, u1, v, v + 0.05, -0.05, 0.02, skip::BACK);
    }
}

/// The four sides of a box on the bridge's frame, each as a frame which starts
/// at the left corner, with the width.  They face right, left, back, and
/// ahead.
pub(super) fn sides(f: &Frame, [u0, u1]: [f32; 2], [d0, d1]: [f32; 2]) -> [(Frame, f32); 4] {
    let at = |u: f32, d: f32| f.at(u, 0.0, d);
    [
        (at(u0, d1), at(u1, d1)),
        (at(u1, d0), at(u0, d0)),
        (at(u0, d0), at(u0, d1)),
        (at(u1, d1), at(u1, d0)),
    ]
    .map(|(a, b)| (Frame::wall(a, b), a.distance(b)))
}

fn south_tower(s: &mut Stage, k: &Skins, f: &Frame) {
    let (us, ds) = ([-37.9, -31.6], [-4.8, -0.6]);
    let deck = DECK - 34.5 * GRADE;
    let all = sides(f, us, ds);
    let slab = |s: &mut Stage, skin, u: [f32; 2], z: [f32; 2], d: [f32; 2]| {
        s.b.bar(skin, f, u[0], u[1], z[0], z[1], d[0], d[1], 0);
    };
    slab(
        s,
        k.concrete,
        [us[0] - 0.08, us[1] + 0.08],
        [-0.8, 1.6],
        [ds[0] - 0.08, ds[1] + 0.08],
    );
    for (i, (g, w)) in all.iter().enumerate() {
        let w = *w;
        if i == 2 {
            // A strip of glass climbs between piers of stone.
            for [a, z] in [[0.0, 0.75], [2.0, w]] {
                s.b.rect(k.stone, g, a, z, 1.6, deck, 0.0);
                s.b.rect(k.rust, g, a, z, deck, 11.4, 0.0);
            }
            glazed(s, k, g, [0.75, 2.0, 1.6, 11.4], [2, 9]);
        } else {
            s.b.rect(k.stone, g, 0.0, w, 1.6, deck, 0.0);
            if i == 0 {
                s.b.rect(k.rust, g, 0.0, w, deck, 11.4, 0.0);
            } else {
                // Two windows with a transom over each.
                let c = w / 2.0;
                let windows = [[0.35, c - 0.35], [c + 0.35, w - 0.35]];
                for [a, z] in [[0.0, 0.35], [c - 0.35, c + 0.35], [w - 0.35, w]] {
                    s.b.rect(k.rust, g, a, z, deck, 11.4, 0.0);
                }
                for [a, z] in windows {
                    for [low, high] in [[deck, deck + 0.3], [10.15, 10.4], [11.25, 11.4]] {
                        s.b.rect(k.rust, g, a, z, low, high, 0.0);
                    }
                    glazed(s, k, g, [a, z, deck + 0.3, 10.15], [3, 5]);
                    glazed(s, k, g, [a, z, 10.4, 11.25], [3, 2]);
                }
            }
        }
        if s.near() && i != 0 {
            // Stone at the corners stands out.
            for u in [[-0.1, 0.5], [w - 0.5, w + 0.1]] {
                s.b.bar(k.stone, g, u[0], u[1], 1.6, deck, 0.0, 0.1, skip::BACK);
            }
        }
        s.b.rect(k.rust, g, 0.0, w, 11.4, 13.4, 0.0);
        louvers(s, k, g, [0.0, w, 13.4, 14.35]);
        if s.near() {
            let line = k.rust.shaded(0.55);
            for v in [11.4, 12.4, 13.38] {
                s.b.rect(line, g, 0.0, w, v, v + 0.03, 0.004);
            }
            for i in 1..4 {
                let u = w * i as f32 / 4.0;
                s.b.rect(line, g, u - 0.012, u + 0.012, 11.4, 13.4, 0.004);
            }
        }
        if i < 2 {
            let (a, b) = (g.at(0.0, 14.35, 0.0), g.at(w, 14.35, 0.0));
            s.b.tri(k.dark, [a, b, g.at(w / 2.0, 15.0, 0.0)]);
        }
    }
    // The ridge runs across the bridge, and this frame's `u` to the left.
    let c = Frame {
        o: f.at(-34.75, 0.0, 0.0),
        ..f.turned(FRAC_PI_2)
    };
    gable(s, k, &c, [0.05, 5.35], 3.75, [14.35, 15.15]);

    // Hall at the head of the stairs.
    let hall = [-38.1, -30.6];
    slab(s, k.precast, hall, [deck - 0.9, deck], [-0.6, 2.9]);
    slab(
        s,
        k.precast,
        [-38.25, -38.1],
        [deck - 0.95, deck + 0.95],
        [-2.3, 3.05],
    );
    let (g, w) = (
        Frame::wall(f.at(-38.12, 0.0, -0.6), f.at(-38.12, 0.0, 2.9)),
        3.5,
    );
    s.b.rect(k.clear, &g, 0.0, w, deck + 0.95, 10.75, 0.0);
    if !s.far() {
        for i in 0..=3 {
            let u = w * i as f32 / 3.0;
            s.b.bar(
                k.rust,
                &g,
                u - 0.06,
                u + 0.06,
                deck + 0.9,
                11.0,
                -0.06,
                0.06,
                0,
            );
        }
        s.b.bar(k.rust, &g, 0.0, w, 10.0, 10.1, -0.05, 0.05, 0);
    }
    slab(s, k.rust, [-38.2, -31.0], [10.75, 11.0], [2.75, 2.95]);
    gable(s, k, f, [-39.4, ENDS[0]], EAVE, [10.95, 11.62]);
    gable(s, k, &c, [-3.5, 0.0], 3.6, [11.1, 11.95]);
    for (u, d) in [(-37.7, 2.45), (-31.9, 2.45)] {
        slab(
            s,
            k.concrete,
            [u - 0.6, u + 0.6],
            [-0.4, SOUTH + 0.5],
            [d - 0.6, d + 0.6],
        );
        slab(
            s,
            k.stone,
            [u - 0.42, u + 0.42],
            [SOUTH + 0.5, deck - 0.9],
            [d - 0.42, d + 0.42],
        );
        slab(
            s,
            k.rust,
            [u - 0.1, u + 0.1],
            [deck, 11.0],
            [d + 0.2, d + 0.4],
        );
    }

    equipment(s, k, f);
    if s.near() {
        s.lamp(f.at(-34.5, deck - 1.2, 1.2), kelvin(4000.0), 260.0, 10.0);
        s.lamp(f.at(-34.5, 10.4, 1.4), kelvin(4000.0), 260.0, 10.0);
    }
    if !s.far() {
        let lamp = s.p.lamp(Lamp::Ceiling);
        s.b.bar(lamp, f, -35.2, -34.0, 10.6, 10.68, 1.2, 1.44, 0);
        s.b.bar(lamp, f, -35.2, -34.0, deck - 0.98, deck - 0.9, 1.2, 1.44, 0);
    }
}

/// Room of stone toward the platform, with cooling units above, behind a screen
/// of pipes.
fn equipment(s: &mut Stage, k: &Skins, f: &Frame) {
    let (us, ds) = ([-36.7, -31.7], [-7.1, -4.8]);
    let bar = |s: &mut Stage, skin, u: [f32; 2], z: [f32; 2], d: [f32; 2]| {
        s.b.bar(skin, f, u[0], u[1], z[0], z[1], d[0], d[1], 0);
    };
    bar(
        s,
        k.concrete,
        [us[0] - 0.06, us[1] + 0.06],
        [-0.8, 1.5],
        [ds[0] - 0.06, ds[1]],
    );
    bar(s, k.stone, us, [1.5, 4.85], ds);
    bar(
        s,
        k.concrete,
        [us[0] - 0.1, us[1] + 0.1],
        [4.85, 5.0],
        [ds[0] - 0.1, ds[1]],
    );
    let q = [(-37.2, -7.5), (-37.2, -4.8), (-31.8, -4.8), (-31.8, -7.5)]
        .map(|(u, d)| f.at(u, 6.35 + (d + 7.5) * 0.1, d));
    let up = (q[1] - q[0]).cross(q[3] - q[0]).z > 0.0;
    let q = if up { q } else { [q[3], q[2], q[1], q[0]] };
    metal_roof(s, k, q, 2.7);
    if s.far() {
        return;
    }
    let front = sides(f, us, ds);
    for (g, w) in [front[1], front[2], front[3]] {
        for i in 0..7 {
            let v = 5.15 + 0.17 * i as f32;
            s.b.bar(k.rust, &g, 0.0, w, v, v + 0.06, -0.08, -0.02, 0);
        }
        for u in [0.05, w / 2.0, w - 0.05] {
            s.b.bar(k.rust, &g, u - 0.05, u + 0.05, 5.0, 6.45, -0.12, -0.02, 0);
        }
    }
    for u in [-35.6, -33.6] {
        bar(s, k.alloy, [u - 0.55, u + 0.55], [5.0, 6.0], [-6.4, -5.4]);
    }
    let (g, w) = front[1];
    for u in [w - 1.15, 1.6] {
        s.b.rect(k.dark, &g, u - 0.5, u + 0.5, SOUTH + 0.05, 3.5, 0.02);
    }
    let green = s.paint(0x27372f);
    bar(
        s,
        green,
        [-35.6, -33.3],
        [SOUTH - 0.2, SOUTH + 1.55],
        [-9.0, -7.7],
    );
    // Emergency telephone.
    let yellow = s.paint(0xd9a514);
    bar(
        s,
        yellow,
        [-38.35, -38.05],
        [SOUTH + 0.9, SOUTH + 1.9],
        [-2.3, -1.9],
    );
}

/// Two flights under metal roofs, with a landing between them.
fn stairs(s: &mut Stage, k: &Skins, f: &Frame) {
    let deck = DECK - 34.5 * GRADE;
    let landing = 4.75;
    let (inner, outer) = (7.0, 9.4);
    flight(s, k, f, [-35.2, -32.1], [(3.0, deck), (inner, landing)]);
    flight(
        s,
        k,
        f,
        [-38.1, -35.4],
        [(1.4, SOUTH + 0.05), (inner, landing)],
    );
    s.b.bar(
        k.precast,
        f,
        -38.1,
        -32.1,
        landing - 0.75,
        landing,
        inner,
        outer,
        0,
    );
    let corners = [
        (-38.1, inner),
        (-38.1, outer),
        (-32.1, outer),
        (-32.1, inner),
    ];
    for w in corners.windows(2) {
        let [a, z] = [w[0], w[1]].map(|(u, d)| f.at(u, landing, d));
        let g = Frame::wall(a, z);
        s.b.bar(k.precast, &g, 0.0, a.distance(z), 0.0, 0.3, -0.08, 0.08, 0);
        railing(s, k, [a, z]);
    }
    for u in [-36.8, -33.4] {
        let at = |v: f32| f.at(u, v, 8.5);
        s.b.tube(k.pier, at(-0.8), at(landing - 0.75), 0.3, 0.3, 12, false);
        s.b.tube(k.rust, at(landing), at(7.5), 0.09, 0.09, 8, false);
    }
    // The upper flight's roof slopes with the stairs, and lies flat over the
    // landing.
    let high = |d: f32| 10.05 - (d.min(inner + 0.3) - 3.4) * 0.56;
    let plane = |s: &mut Stage, u: [f32; 2], d: [f32; 2], z: &dyn Fn(f32, f32) -> f32| {
        let at = |u: f32, d: f32| f.at(u, z(u, d), d);
        let q = [
            at(u[0], d[0]),
            at(u[0], d[1]),
            at(u[1], d[1]),
            at(u[1], d[0]),
        ];
        let up = (q[1] - q[0]).cross(q[3] - q[0]).z > 0.0;
        let q = if up { q } else { [q[0], q[3], q[2], q[1]] };
        metal_roof(s, k, q, q[0].distance(q[1]));
    };
    let north = |u: f32, d: f32| high(d) - (u + 35.4) * 0.15;
    plane(s, [-35.4, -31.5], [3.3, inner + 0.3], &north);
    plane(s, [-35.4, -31.5], [inner + 0.3, 9.8], &north);
    let south = |u: f32, _: f32| 7.65 + (u + 35.6) * 0.15;
    plane(s, [-38.5, -35.6], [3.4, 9.8], &south);
    if !s.far() {
        // Steel between the two roofs.
        for d in [3.5, 5.2, 6.9] {
            let (a, z) = (f.at(-35.5, 7.4, d), f.at(-35.5, high(d) - 0.2, d));
            strut(&mut s.b, k.rust, [a, z], f.r, 0.06);
        }
    }
}

/// Stairs along the frame's depth, between precast stringers.
pub(super) fn flight(
    s: &mut Stage,
    k: &Skins,
    f: &Frame,
    [u0, u1]: [f32; 2],
    ends: [(f32, f32); 2],
) {
    let [(d0, z0), (d1, z1)] = ends;
    for u in [u0, u1 - 0.2] {
        let at = |u: f32, (d, z): (f32, f32), up: f32| f.at(u, z + up, d);
        let [a, b] = ends;
        let q = |u: f32| {
            [
                at(u, a, -0.6),
                at(u, b, -0.6),
                at(u, b, 0.35),
                at(u, a, 0.35),
            ]
        };
        let (p, r) = (q(u), q(u + 0.2));
        let outward = (p[1] - p[0]).cross(p[3] - p[0]).dot(f.r) > 0.0;
        let turn = |q: [Vec3; 4]| [q[3], q[2], q[1], q[0]];
        s.b.quad(k.precast, if outward { turn(p) } else { p });
        s.b.quad(k.precast, if outward { r } else { turn(r) });
        s.b.quad(k.precast, [p[3], r[3], r[2], p[2]]);
        s.b.quad(k.precast, [p[2], r[2], r[3], p[3]]);
        railing(s, k, [at(u + 0.1, a, 0.0), at(u + 0.1, b, 0.0)]);
    }
    let soffit = [(u0, d0, z0), (u1, d0, z0), (u1, d1, z1), (u0, d1, z1)]
        .map(|(u, d, z)| f.at(u, z - 0.45, d));
    s.b.quad(k.precast, soffit);
    s.b.quad(k.precast, [soffit[3], soffit[2], soffit[1], soffit[0]]);
    if s.near() {
        let n = ((z1 - z0).abs() / 0.17).round() as u32;
        let run = (d1 - d0) / n as f32;
        for i in 0..n {
            let t = (i as f32 + 0.5) / n as f32;
            let (d, z) = (d0 + (d1 - d0) * t, z0 + (z1 - z0) * t + 0.085);
            s.b.bar(
                k.concrete,
                f,
                u0 + 0.2,
                u1 - 0.2,
                z - 0.17,
                z,
                d - run / 2.0,
                d + run / 2.0,
                skip::ENDS,
            );
        }
    }
}

pub(super) fn railing(s: &mut Stage, k: &Skins, [a, z]: [Vec3; 2]) {
    if s.far() {
        return;
    }
    for h in [0.55, 0.8, 1.05] {
        let up = Vec3::Z * h;
        s.b.tube(k.teal, a + up, z + up, 0.025, 0.025, 5, false);
    }
    if s.near() {
        let n = (a.distance(z) / 1.3).ceil() as u32;
        for i in 0..=n {
            let p = a.lerp(z, i as f32 / n as f32);
            s.b.tube(
                k.teal,
                p + Vec3::Z * 0.3,
                p + Vec3::Z * 1.05,
                0.02,
                0.02,
                5,
                false,
            );
        }
    }
}

fn north_tower(s: &mut Stage, k: &Skins, f: &Frame) {
    let plinth = |s: &mut Stage, skin: Skin, u: [f32; 2], d: [f32; 2]| {
        s.b.bar(
            skin,
            f,
            u[0] - 0.06,
            u[1] + 0.06,
            -0.6,
            NORTH + 0.9,
            d[0] - 0.06,
            d[1] + 0.06,
            0,
        );
    };
    let low = NORTH + 0.9;
    // Elevators.
    let (us, ds) = ([38.4, 42.5], [-5.0, -0.2]);
    plinth(s, k.stone, us, ds);
    for (i, (g, w)) in sides(f, us, ds).iter().enumerate() {
        let w = *w;
        let lit = i != 0;
        let top = if lit { 14.6 } else { low };
        if lit {
            for u in [[0.0, 0.25], [w / 2.0 - 0.12, w / 2.0 + 0.12], [w - 0.25, w]] {
                s.b.rect(k.rust, g, u[0], u[1], low, top, 0.0);
            }
            for a in [0.25, w / 2.0 + 0.12] {
                let z = a + w / 2.0 - 0.37;
                s.b.rect(k.rust, g, a, z, low, 3.4, 0.0);
                glazed(s, k, g, [a, z, 3.4, top], [2, 10]);
            }
        }
        s.b.rect(k.rust, g, 0.0, w, top, 16.2, 0.0);
        if i == 1 {
            louvers(s, k, g, [0.3, w - 0.3, 15.6, 16.7]);
        }
    }
    shed(s, k, f, [37.85, 42.95], [-5.75, 0.1], [17.0, 18.25], 16.2);

    // Stairs and the way into the garage.
    let (us, ds) = ([42.5, 50.0], [-3.8, 3.6]);
    plinth(s, k.concrete, us, ds);
    for (i, (g, w)) in sides(f, us, ds).iter().enumerate() {
        let w = *w;
        if i == 0 || i == 2 {
            s.b.rect(k.precast, g, 0.0, w, low, 13.2, 0.0);
            continue;
        }
        let n = (w / 2.4).round();
        let step = w / n;
        for j in 0..n as u32 {
            let a = step * j as f32;
            s.b.rect(k.rust, g, a, a + 0.2, low, 13.2, 0.0);
            s.b.rect(k.rust, g, a + step - 0.2, a + step, low, 13.2, 0.0);
            let mut v = low;
            for floor in [4.9, 8.6, 12.6] {
                s.b.rect(k.rust, g, a + 0.2, a + step - 0.2, v, v + 0.5, 0.0);
                glazed(s, k, g, [a + 0.2, a + step - 0.2, v + 0.5, floor], [2, 3]);
                v = floor;
            }
            s.b.rect(k.rust, g, a + 0.2, a + step - 0.2, v, 13.2, 0.0);
        }
    }
    let at = |u: f32, z: f32, d: f32| f.at(u, z, d);
    let q = [
        at(50.5, 13.35, 4.1),
        at(50.5, 13.35, -4.1),
        at(46.3, 14.45, -4.1),
        at(46.3, 14.45, 4.1),
    ];
    metal_roof(s, k, q, 8.2);
    for (g, w) in [sides(f, us, ds)[0], sides(f, us, ds)[1]] {
        s.b.rect(k.rust, &g, 0.0, w, 13.2, 13.4, 0.0);
    }
    // Rust boxes above the hall.
    for (us, ds, z) in [
        ([38.4, 46.2], [-0.2, 3.6], [15.45, 16.2]),
        ([42.5, 46.2], [-3.8, -0.2], [14.6, 15.3]),
    ] {
        for (g, w) in sides(f, us, ds) {
            s.b.rect(k.rust, &g, 0.0, w, 12.0, z[0] - 0.1, 0.0);
        }
        shed(
            s,
            k,
            f,
            [us[0] - 0.1, us[1] + 0.5],
            [ds[0] - 0.3, ds[1] + 0.5],
            z,
            z[0] - 0.1,
        );
    }
    // Hall between the truss and the tower.
    let deck = DECK + 35.0 * GRADE;
    let posts = [33.6, 35.9, 38.3];
    for d in [-TRUSS, TRUSS] {
        for u in posts {
            let r = [u - 0.12, u + 0.12];
            s.b.bar(
                k.rust,
                f,
                r[0],
                r[1],
                deck - 0.2,
                deck + 3.1,
                d - 0.12,
                d + 0.12,
                0,
            );
        }
    }
    s.b.bar(
        k.rust,
        f,
        ENDS[1],
        38.4,
        deck - 0.95,
        deck - 0.25,
        -2.4,
        2.4,
        0,
    );
    if s.near() {
        s.lamp(at(46.0, 7.0, 0.0), kelvin(4000.0), 300.0, 12.0);
    }
}

/// Roof which climbs to the right across the bridge, with the triangles of
/// wall below.
fn shed(
    s: &mut Stage,
    k: &Skins,
    f: &Frame,
    [u0, u1]: [f32; 2],
    [d0, d1]: [f32; 2],
    [low, high]: [f32; 2],
    wall: f32,
) {
    let at = |u: f32, z: f32, d: f32| f.at(u, z, d);
    let q = [
        at(u1, low, d0),
        at(u0, low, d0),
        at(u0, high, d1),
        at(u1, high, d1),
    ];
    let up = (q[1] - q[0]).cross(q[3] - q[0]).z > 0.0;
    let q = if up { q } else { [q[1], q[0], q[3], q[2]] };
    metal_roof(s, k, q, u1 - u0);
    let (a, z) = (d0 + 0.5, d1 - 0.4);
    let top = |d: f32| low + (high - low) * (d - d0) / (d1 - d0) - 0.17;
    for (g, u) in [(f.r, u1 - 0.45), (-f.r, u0 + 0.45)] {
        let q = [
            at(u, wall, a),
            at(u, wall, z),
            at(u, top(z), z),
            at(u, top(a), a),
        ];
        let out = (q[1] - q[0]).cross(q[3] - q[0]).dot(g) > 0.0;
        s.b.quad(k.rust, if out { q } else { [q[3], q[2], q[1], q[0]] });
    }
    let g = Frame::wall(at(u0 + 0.45, 0.0, z), at(u1 - 0.45, 0.0, z));
    s.b.rect(k.rust, &g, 0.0, u1 - u0 - 0.9, wall, top(z), 0.0);
}
