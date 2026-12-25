//! Four floors of brick apartments around the parking garage.

use std::f32::consts::FRAC_PI_2;

use glam::Vec2;
use rtd_render::Surface;

use super::super::massing::parapet_roof;
use super::super::stage::Stage;
use super::{ring, wall};
use crate::facades::{Fill, Opening, Window, punched, window};
use crate::kit::{Frame, Skin, WHITE, rgb, skip};
use crate::palette::{Font, Glass, Lamp, Logo, Text};

const FOOT: f32 = -1.2;
const TOP: f32 = 13.4;
/// Floors above the ground floor.
const FIRST: f32 = 3.75;
const STORY: f32 = 3.05;
/// Course of pale stone at the first floor.
const COURSE: [f32; 2] = [3.2, 3.55];
const LINTEL: f32 = 2.95;

const RED: u32 = 0xb4232a;

/// Block over the station's entrance; the walls below the first floor stand
/// farther back.
const NORTH: [[f32; 2]; 9] = [
    [12.9, -21.4],
    [18.6, -21.4],
    [18.6, -23.9],
    [53.5, -23.8],
    [53.4, 0.0],
    [41.6, 0.0],
    [41.7, -10.6],
    [22.0, -10.65],
    [12.9, -10.7],
];
const WEST: [[f32; 2]; 4] = [[0.0, -88.8], [18.8, -88.8], [18.8, -27.6], [0.0, -27.6]];
const SOUTH: [[f32; 2]; 4] = [[18.8, -88.8], [58.5, -88.8], [58.3, -78.4], [18.8, -78.4]];
/// East side of the garage, from north to south.
const TRACKSIDE: [[f32; 2]; 2] = [[54.2, -30.0], [58.3, -78.4]];

/// Doors for cars, as `[u0, u1]` on the walls.
const NORTH_WAY: [f32; 2] = [1.6, 10.2];
const SOUTH_WAY: [f32; 2] = [41.0, 49.6];

struct Skins {
    brick: Skin,
    stone: Skin,
    white: Skin,
    tan: Skin,
}

pub fn draw(s: &mut Stage) {
    let k = Skins {
        brick: s.tint(Surface::BrickRed, 0xa86b50),
        stone: s.tint(Surface::Stone, 0xc4b096),
        white: s.paint(0xe8e8e4),
        tan: s.tint(Surface::ConcretePanel, 0xc9b28c),
    };
    for i in 0..NORTH.len() {
        let (a, z) = (NORTH[i], NORTH[(i + 1) % NORTH.len()]);
        // The entrance hall fills the ground floor at the west.
        let hall = matches!(i, 0 | 1 | 7 | 8);
        let foot = if hall { 5.7 } else { FOOT };
        let way = (i == 4).then_some(NORTH_WAY);
        if i == 2 {
            let end = [33.9, a[1]];
            side(s, &k, wall(a, end), 5.7, None);
            side(s, &k, wall(end, z), FOOT, None);
            continue;
        }
        side(s, &k, wall(a, z), foot, way);
    }
    let roof = s.tint(Surface::RoofMembrane, 0xd9d8d2);
    parapet_roof(&mut s.b, k.white, roof, &ring(&NORTH), TOP);

    for i in [2, 3] {
        side(s, &k, wall(WEST[i], WEST[(i + 1) % 4]), FOOT, None);
    }
    side(s, &k, wall(WEST[0], SOUTH[1]), FOOT, Some(SOUTH_WAY));
    side(s, &k, wall(SOUTH[1], SOUTH[2]), FOOT, None);
    for block in [&WEST, &SOUTH] {
        parapet_roof(&mut s.b, k.white, roof, &ring(block), TOP);
    }
    // Above the top deck of the garage.
    for (a, z) in [(WEST[1], WEST[2]), (SOUTH[2], SOUTH[3])] {
        let (f, len) = wall(a, z);
        s.b.rect(k.brick, &f, 0.0, len, 12.0, TOP, 0.0);
    }
    garage(s, &k);
    breezeway(s, &k);
    if !s.far() {
        ways(s);
    }
}

/// Brick wall with bays of a balcony, a narrow window, and a wide window.
fn side(s: &mut Stage, k: &Skins, (f, len): (Frame, f32), foot: f32, way: Option<[f32; 2]>) {
    const BAY: f32 = 6.6;
    let detail = s.detail;
    let dark = Fill::Door {
        color: rgb(0x2b2c2e),
        light: false,
    };
    let mut open = Vec::new();
    let mut balconies = Vec::new();
    let bays = ((len - 1.0) / BAY).floor();
    let start = (len - bays * BAY) / 2.0;
    let glass = |w: f32, across, down| {
        let window = Window::new(Glass::Green, rgb(0xeceae4), across, down);
        (w, Fill::Window(window))
    };
    for floor in 0..4 {
        let v = if floor == 0 {
            0.0
        } else {
            FIRST + STORY * (floor - 1) as f32
        };
        if v < foot {
            continue;
        }
        if bays < 1.0 {
            let (w, fill) = glass(1.7, 2, 2);
            if len > 3.0 && floor > 0 {
                open.push(Opening::new(len / 2.0, w, v + 0.55, 2.0, fill));
            }
            continue;
        }
        for i in 0..bays as u32 {
            let u = start + BAY * i as f32;
            let blocked = |c: f32| {
                floor == 0 && way.is_some_and(|w| c + 1.4 > w[0] - 0.4 && c - 1.4 < w[1] + 0.4)
            };
            if !blocked(u + 1.3) {
                open.push(Opening::new(u + 1.3, 2.1, v + 0.15, 2.45, Fill::Void));
                balconies.push((u + 1.3, v + 0.15));
            }
            if !blocked(u + 3.1) {
                let (w, fill) = glass(0.75, 1, 2);
                open.push(Opening::new(u + 3.1, w, v + 0.55, 2.0, fill));
            }
            if !blocked(u + 5.0) {
                if floor == 0 && i % 3 == 1 {
                    open.push(Opening::new(u + 5.0, 1.6, v, 2.2, dark));
                } else {
                    let (w, fill) = glass(1.75, 2, 2);
                    open.push(Opening::new(u + 5.0, w, v + 0.55, 2.0, fill));
                }
            }
        }
    }
    if let Some([u0, u1]) = way {
        // The garage behind the doorway is drawn apart.
        for (a, z, v0, v1) in [
            (0.0, u0, foot, FIRST),
            (u1, len, foot, FIRST),
            (u0, u1, LINTEL, FIRST),
        ] {
            s.b.rect(k.brick, &f, a, z, v0, v1, 0.0);
        }
        let upper: Vec<Opening> = open.iter().filter(|o| o.v0 > FIRST).copied().collect();
        punched(
            &mut s.b,
            s.p,
            &f,
            k.brick,
            [0.0, len, FIRST, TOP],
            &upper,
            detail,
        );
        cave(s, &f, [u0, u1]);
        balconies.retain(|b| b.1 > FIRST);
    } else {
        punched(
            &mut s.b,
            s.p,
            &f,
            k.brick,
            [0.0, len, foot, TOP],
            &open,
            detail,
        );
    }
    if s.far() {
        return;
    }
    for v in [COURSE, [TOP - 0.45, TOP]] {
        if v[0] > foot {
            let skin = if v[0] > 10.0 { k.white } else { k.stone };
            s.b.bar(
                skin,
                &f,
                -0.05,
                len + 0.05,
                v[0],
                v[1],
                0.0,
                0.09,
                skip::BACK,
            );
        }
    }
    for v in [FIRST + STORY - 0.42, FIRST + 2.0 * STORY - 0.42] {
        s.b.bar(
            k.stone,
            &f,
            0.0,
            len,
            v,
            v + 0.12,
            0.0,
            0.04,
            skip::BACK | skip::ENDS,
        );
    }
    if s.near() {
        for (u, v) in balconies {
            balcony(s, k, &f, u, v);
        }
    }
}

/// Glass door at the back of a recess, and a mesh rail in front.
fn balcony(s: &mut Stage, k: &Skins, f: &Frame, u: f32, v: f32) {
    let wall = s.paint(0xc9c5ba);
    s.b.shaded(120, |b| {
        b.rect(wall, f, u - 1.05, u + 1.05, v, v + 2.45, -1.45);
    });
    let door = Window::new(Glass::Home, rgb(0xeceae4), 2, 1);
    let r = [u - 0.3, u + 0.95, v + 0.05, v + 2.15];
    window(&mut s.b, s.p, f, r, -1.42, &door, s.detail);
    let gray = s.paint(0x8d9294);
    for (v0, v1) in [(v + 0.08, v + 0.12), (v + 1.02, v + 1.07)] {
        s.b.bar(
            gray,
            f,
            u - 1.05,
            u + 1.05,
            v0,
            v1,
            -0.09,
            -0.05,
            skip::ENDS,
        );
    }
    let mesh = Skin::new(s.p.chain_link, rgb(0x9a9fa1));
    s.b.rect(mesh, f, u - 1.05, u + 1.05, v + 0.12, v + 1.02, -0.07);
    s.b.bar(
        k.white,
        f,
        u - 1.12,
        u + 1.12,
        v - 0.1,
        v,
        -0.1,
        0.05,
        skip::BACK,
    );
    s.b.rect(k.white, f, u - 1.12, u - 1.05, v, v + 2.45, 0.006);
    s.b.rect(k.white, f, u + 1.05, u + 1.12, v, v + 2.45, 0.006);
}

/// Way into the garage behind a doorway.
fn cave(s: &mut Stage, f: &Frame, [u0, u1]: [f32; 2]) {
    const DEEP: f32 = 14.0;
    let block = s.tint(Surface::ConcreteBlock, 0xa9a69e);
    let slab = s.tint(Surface::ConcreteWall, 0x9d9990);
    let lamp = s.p.lamp(Lamp::Ceiling);
    let void = s.p.void;
    let near = !s.far();
    s.b.shaded(70, |b| {
        let back = f.moved(0.0, 0.0, -DEEP);
        b.rect(void, &back, u0, u1, FOOT, LINTEL + 0.2, 0.0);
        if !near {
            return;
        }
        for (u, turn) in [(u0, FRAC_PI_2), (u1, -FRAC_PI_2)] {
            let g = f.moved(u, 0.0, 0.0).turned(turn);
            let (a, z) = if turn > 0.0 {
                (0.0, DEEP)
            } else {
                (-DEEP, 0.0)
            };
            b.rect(block, &g, a, z, FOOT, LINTEL + 0.2, 0.0);
        }
        let q = |u: f32, d: f32, v: f32| f.at(u, v, d);
        let v = LINTEL + 0.15;
        b.quad(
            slab,
            [
                q(u0, -DEEP, v),
                q(u1, -DEEP, v),
                q(u1, 0.0, v),
                q(u0, 0.0, v),
            ],
        );
        for d in [-3.0, -8.0] {
            for t in [0.28, 0.75] {
                let u = u0 + (u1 - u0) * t;
                let c = f.moved(u, LINTEL + 0.05, d);
                b.bar(lamp, &c, -0.6, 0.6, -0.04, 0.0, -0.08, 0.08, skip::TOP);
            }
        }
    });
}

/// Letters, clearance bars, and signs at both ways into the garage.
fn ways(s: &mut Stage) {
    let red = s.tint(Surface::MetalPanel, RED);
    let bar = s.paint(0xe6e7e6);
    let yellow = s.paint(0xf0bf20);
    let dark = s.paint(0x33393b);
    let (north, _) = wall([53.4, 0.0], [41.6, 0.0]);
    let (south, _) = wall([0.0, -88.8], [58.5, -88.8]);
    // Red frame around the way in from the south.
    let [u0, u1] = SOUTH_WAY;
    s.b.bar(
        red,
        &south,
        u0 - 0.5,
        u1 + 0.1,
        LINTEL,
        LINTEL + 0.75,
        0.0,
        0.35,
        skip::BACK,
    );
    s.b.bar(
        red,
        &south,
        u0 - 0.5,
        u0,
        -0.5,
        LINTEL,
        0.0,
        0.35,
        skip::BACK,
    );
    if !s.near() {
        return;
    }
    for (f, [u0, u1], letters, clear, height) in [
        (north, NORTH_WAY, 3.35, "8'-2\"  CLEARANCE  8'-2\"", 0.42),
        (south, SOUTH_WAY, 3.95, "7'-0\"  CLEARANCE  7'-0\"", 0.36),
    ] {
        let w = u1 - u0;
        let (left, right) = (u0 + w * 0.25, u0 + w * 0.76);
        let white = |h: f32| Text::new(Font::Sans, h, WHITE);
        s.p.label(
            &mut s.b,
            &f.moved(left, letters, 0.05),
            "EXIT",
            &white(height),
        );
        s.p.label(
            &mut s.b,
            &f.moved(right, letters, 0.05),
            "ENTRANCE",
            &white(height),
        );
        let out = f.moved(0.0, 0.0, 0.1);
        let ink = |color| Text::new(Font::Sans, 0.12, rgb(color));
        for (c, line, color) in [(left, "DO NOT ENTER", 0xb3262b), (right, clear, 0x2b2b2b)] {
            let g = out.moved(c, LINTEL - 0.18, 0.0);
            s.b.bar(bar, &g, -1.6, 1.6, -0.12, 0.12, -0.12, 0.0, 0);
            s.p.label_within(
                &mut s.b,
                &g.moved(0.0, -0.06, 0.004),
                line,
                &ink(color),
                2.8,
            );
        }
        // Board between the ways, which shows open spaces.
        let mid = f.moved(u0 + w * 0.5, 0.0, 0.7);
        let curb = s.tint(Surface::Sidewalk, 0xb8b2a6);
        s.b.bar(curb, &mid, -0.7, 0.7, -0.3, 0.16, -0.5, 0.5, 0);
        s.b.bar(curb, &mid, -0.25, 0.25, 0.16, 1.75, -0.2, 0.2, 0);
        s.b.bar(dark, &mid, -0.78, 0.78, 1.75, 2.75, -0.1, 0.12, 0);
        let face = mid.moved(0.0, 0.0, 0.126);
        s.p.label(
            &mut s.b,
            &face.moved(0.0, 2.52, 0.0),
            "Available Parking",
            &white(0.11),
        );
        let lit = Text::new(Font::Sans, 0.17, rgb(0x39d877));
        for (v, who) in [(2.2, "RTD"), (1.86, "Public")] {
            s.p.label_within(&mut s.b, &face.moved(-0.42, v, 0.0), who, &white(0.12), 0.5);
            s.p.label(&mut s.b, &face.moved(0.28, v, 0.0), "OPEN", &lit);
        }
        for u in [-0.55, 0.55] {
            let post = [mid.at(u, -0.2, 0.3), mid.at(u, 1.15, 0.3)];
            s.b.tube(yellow, post[0], post[1], 0.07, 0.07, 10, true);
        }
        let sign = f.moved(u1 + 0.95, 2.0, 0.03);
        s.b.bar(dark, &sign, -0.45, 0.45, -0.32, 0.32, -0.03, 0.0, 0);
        s.p.logo(
            &mut s.b,
            &sign.moved(0.0, 0.09, 0.004),
            Logo::OlderWhite,
            0.26,
        );
        s.p.label(
            &mut s.b,
            &sign.moved(0.0, -0.25, 0.004),
            "PARKING",
            &white(0.11),
        );
    }
}

/// Open decks behind white fins, and the stair towers.
fn garage(s: &mut Stage, k: &Skins) {
    let (f, len) = wall(TRACKSIDE[1], TRACKSIDE[0]);
    let void = s.p.void;
    let lamp = s.p.lamp(Lamp::Ceiling);
    s.b.shaded(90, |b| b.rect(void, &f, 0.0, len, FOOT, 12.4, -2.4));
    for deck in 0..5 {
        let z = deck as f32 * STORY;
        let (v0, v1) = if deck == 0 {
            (FOOT, 0.7)
        } else {
            (z - 0.55, z + 0.95)
        };
        s.b.bar(
            k.tan,
            &f,
            0.0,
            len,
            v0,
            v1,
            -2.4,
            0.0,
            skip::BACK | skip::ENDS,
        );
        if s.near() && deck > 0 {
            for i in 0..6 {
                let c = f.moved(len * (i as f32 + 0.5) / 6.0, z - 0.6, -1.5);
                s.b.bar(lamp, &c, -0.6, 0.6, -0.05, 0.0, -0.08, 0.08, skip::TOP);
            }
        }
    }
    for i in 0..=5 {
        let u = len * i as f32 / 5.0;
        s.b.bar(
            k.tan,
            &f,
            u - 0.3,
            u + 0.3,
            FOOT,
            12.4,
            -0.9,
            -0.05,
            skip::BACK | skip::CAPS,
        );
    }
    let deck = ring(&[
        [18.8, -78.4],
        [58.3, -78.4],
        [54.2, -30.0],
        [53.5, -23.8],
        [18.8, -23.9],
    ]);
    let floor = s.tint(Surface::ConcreteRoad, 0xb9b5ab);
    s.b.floor(floor, &crate::kit::polygon(&deck), 12.25, true);

    if !s.far() {
        // Fins hang in front of the decks from the first floor up.
        let fin = s.paint(0xf1f1ee);
        let (from, to) = (13.6, 41.5);
        let step = if s.near() { 0.55 } else { 1.65 };
        let n = ((to - from) / step) as u32;
        for i in 0..=n {
            let u = from + step * i as f32;
            let half = if s.near() { 0.07 } else { 0.2 };
            s.b.bar(
                fin,
                &f,
                u - half,
                u + half,
                1.35,
                13.9,
                0.5,
                0.75,
                skip::BOTTOM,
            );
        }
        for v in [3.4, 6.5, 9.5, 12.6] {
            s.b.bar(fin, &f, from, to, v, v + 0.08, 0.4, 0.5, 0);
        }
    }
    for (a, z, back, top) in [
        ([54.2, -30.0], [53.55, -23.8], -5.5, 15.6),
        ([12.5, -40.5], [12.5, -36.0], -4.5, 15.4),
        ([31.0, -80.5], [37.0, -80.5], -4.0, 15.4),
    ] {
        let (f, len) = wall(a, z);
        let foot = if a[0] > 50.0 { FOOT } else { 12.0 };
        s.b.bar(k.tan, &f, 0.0, len, foot, top, back, 0.02, skip::BOTTOM);
    }
}

/// Open stairs between the two wings, over the way to the alley.
fn breezeway(s: &mut Stage, k: &Skins) {
    let steel = s.paint(0x2e3032);
    let slab = s.tint(Surface::ConcreteWall, 0x8f8b83);
    let (f, len) = wall([13.4, -21.4], [13.4, -27.6]);
    s.b.shaded(110, |b| {
        b.rect(k.brick, &f, 0.0, len, 5.7, TOP - 0.6, -5.4);
    });
    s.b.bar(k.white, &f, 0.0, len, TOP - 0.6, TOP, -5.4, 0.0, skip::ENDS);
    for floor in 1..4 {
        let v = FIRST + STORY * (floor - 1) as f32;
        if v < 5.0 {
            continue;
        }
        s.b.bar(
            slab,
            &f,
            0.0,
            len,
            v - 0.25,
            v,
            -5.4,
            0.0,
            skip::ENDS | skip::BACK,
        );
        if s.far() {
            continue;
        }
        s.b.bar(
            steel,
            &f,
            0.0,
            len,
            v + 1.02,
            v + 1.08,
            -0.08,
            -0.02,
            skip::ENDS,
        );
        let n = if s.near() { 40 } else { 10 };
        for i in 0..n {
            let u = len * (i as f32 + 0.5) / n as f32;
            s.b.rect(steel, &f, u - 0.012, u + 0.012, v, v + 1.02, -0.05);
        }
        let lamp = s.p.lamp(Lamp::Ceiling);
        s.b.bar(
            lamp,
            &f,
            2.6,
            3.8,
            v + 2.6,
            v + 2.66,
            -3.0,
            -2.85,
            skip::TOP,
        );
        // Flight behind the rail.
        let up = [
            f.at(0.8, v, -2.6),
            f.at(5.0, v + STORY, -2.6),
            f.at(5.0, v + STORY, -4.0),
            f.at(0.8, v, -4.0),
        ];
        if floor < 3 {
            s.b.quad(slab, up);
            s.b.quad(slab, [up[1], up[0], up[3], up[2]]);
        }
    }
    let lamp = Vec2::new(12.6, -24.6);
    s.lamp(lamp.extend(8.6), rtd_render::kelvin(3500.0), 120.0, 9.0);
}
