//! The Hyatt Place: white, brick, and gray panels between strips of glass, over
//! a ground floor of stone piers and shop windows.

use glam::Vec2;
use rtd_render::Surface;

use super::super::massing::parapet_roof;
use super::super::stage::Stage;
use super::{ring, wall};
use crate::facades::{Curtain, curtain};
use crate::kit::{Frame, Skin, polygon, rgb, skip};
use crate::palette::{Align, Font, Glass, Lamp, Text};

const FOOT: f32 = -1.2;
/// Underside and top of the white band over the ground floor.
const BAND: [f32; 2] = [3.7, 4.4];
/// Foot of the top floor, whose windows form a ribbon.
const TOP_FLOOR: f32 = 13.0;
const TOP: f32 = 16.0;
const STORY: f32 = 2.87;

const OUTLINE: [[f32; 2]; 18] = [
    [-7.1, -34.1],
    [-41.3, -34.2],
    [-41.3, -36.0],
    [-49.1, -36.0],
    [-49.1, -90.0],
    [-47.3, -90.0],
    [-47.3, -97.4],
    [-36.5, -95.1],
    [-36.5, -90.0],
    [-9.9, -90.0],
    [-9.9, -86.4],
    [-6.7, -86.4],
    [-6.8, -72.8],
    [-29.0, -72.9],
    [-29.0, -50.3],
    [-8.5, -50.3],
    [-8.5, -44.5],
    [-7.1, -44.5],
];

/// Upright strips of a wall.
#[derive(Clone, Copy)]
enum Strip {
    White,
    /// White, with a pair of windows on each floor.
    Rooms,
    Panes,
    /// Gray panels with small windows and grilles.
    Panel,
    Brick,
}
use Strip::*;

const NORTH: &[(Strip, f32)] = &[
    (Rooms, 19.2),
    (Panel, 2.2),
    (Panes, 1.5),
    (Panel, 1.6),
    (Panes, 1.4),
    (Brick, 5.6),
    (White, 2.7),
];
const TOWER: &[(Strip, f32)] = &[(White, 7.8)];
const WEST: &[(Strip, f32)] = &[
    (White, 1.0),
    (Panes, 1.4),
    (Panel, 1.4),
    (Panes, 1.4),
    (Brick, 3.8),
    (Panes, 1.4),
    (Panel, 3.2),
    (Panes, 1.4),
    (Brick, 3.8),
    (Rooms, 3.2),
    (Panes, 3.0),
    (Rooms, 3.2),
    (Panes, 1.4),
    (Brick, 3.8),
    (Panes, 1.4),
    (Panel, 3.2),
    (Panes, 1.4),
    (Brick, 3.8),
    (Panes, 1.4),
    (Panel, 3.2),
    (Panes, 1.4),
    (Brick, 3.8),
];
const CORNER_WEST: &[(Strip, f32)] = &[(Panes, 6.6), (White, 0.8)];
const CORNER_SOUTH: &[(Strip, f32)] = &[(Panes, 1.4), (Panel, 1.4), (Panes, 1.4), (White, 6.8)];
const SOUTH: &[(Strip, f32)] = &[
    (Panes, 1.4),
    (Brick, 3.8),
    (Panes, 1.4),
    (Panel, 3.2),
    (Panes, 1.4),
    (Brick, 3.8),
    (Panes, 1.4),
    (Panel, 3.2),
    (Panes, 1.4),
    (Brick, 3.8),
    (White, 1.8),
];
const COURT: &[(Strip, f32)] = &[(Rooms, 1.0)];

struct Skins {
    white: Skin,
    brick: Skin,
    panel: Skin,
    stone: Skin,
    trim: Skin,
}

pub fn draw(s: &mut Stage) {
    let k = Skins {
        white: s.tint(Surface::Stucco, 0xe9e8e3),
        brick: s.tint(Surface::BrickRed, 0xa56a4a),
        panel: s.tint(Surface::MetalPainted, 0x9aa0a6),
        stone: s.tint(Surface::Stone, 0xa89a86),
        trim: s.paint(0xc9ced1),
    };
    let n = OUTLINE.len();
    for i in 0..n {
        let (a, z) = (OUTLINE[i], OUTLINE[(i + 1) % n]);
        let (f, len) = wall(a, z);
        let strips = match i {
            0 => NORTH,
            2 => TOWER,
            3 => WEST,
            5 => CORNER_WEST,
            6 => CORNER_SOUTH,
            8 => SOUTH,
            _ => COURT,
        };
        upper(s, &k, &f, len, strips);
        ground(s, &k, &f, len, i);
    }
    let roof = s.tint(Surface::RoofMembrane, 0xe4e3dd);
    parapet_roof(&mut s.b, k.white, roof, &ring(&OUTLINE), TOP);
    let gray = s.tint(Surface::MetalPanel, 0xb9b6ae);
    for ([x0, x1], [y0, y1], top) in [
        ([-36.0, -26.0], [-46.5, -40.0], 17.6),
        ([-45.0, -37.0], [-70.0, -58.0], 17.6),
        ([-24.0, -18.0], [-84.0, -79.0], 17.2),
    ] {
        let (f, len) = wall([x0, y0], [x1, y0]);
        s.b.bar(gray, &f, 0.0, len, 15.0, top, y0 - y1, 0.0, skip::BOTTOM);
    }
    canopies(s, &k);
    if !s.far() {
        signs(s);
    }
}

fn upper(s: &mut Stage, k: &Skins, f: &Frame, len: f32, strips: &[(Strip, f32)]) {
    let total: f32 = strips.iter().map(|t| t.1).sum();
    let mut u = 0.0;
    let detail = s.detail;
    let glass = Curtain {
        glass: Glass::Blue,
        spandrel: Skin::new(s.p.glass(Glass::Green), rgb(0xffffff)),
        metal: rgb(0xc9ced1),
        bay: 1.45,
        story: STORY,
        band: 0.5,
        fin: 0.05,
        fin_width: 0.07,
    };
    for &(strip, width) in strips {
        let u1 = u + width * len / total;
        let ribbon = matches!(strip, Panes | Panel | Brick) && len > 20.0;
        let head = if ribbon { TOP_FLOOR } else { TOP - 0.7 };
        match strip {
            Panes => {
                curtain(&mut s.b, s.p, f, [u, u1], [BAND[1], head], &glass, detail);
            }
            White => s.b.rect(k.white, f, u, u1, BAND[1], TOP, 0.0),
            Rooms => rooms(s, k, f, [u, u1]),
            Brick => {
                s.b.bar(k.brick, f, u, u1, BAND[1], head, 0.0, 0.18, skip::BACK);
            }
            Panel => {
                s.b.rect(k.panel, f, u, u1, BAND[1], head, 0.0);
                if s.near() {
                    grilles(s, k, f, [u, u1]);
                }
            }
        }
        if ribbon {
            // Windows of the top floor, below a white cap.
            let v = [TOP_FLOOR + 0.35, TOP - 0.95];
            s.b.rect(k.white, f, u, u1, TOP_FLOOR, v[0], 0.12);
            curtain(
                &mut s.b,
                s.p,
                f,
                [u, u1],
                v,
                &Curtain { band: 0.0, ..glass },
                detail,
            );
            s.b.bar(
                k.white,
                f,
                u,
                u1,
                v[1],
                TOP,
                0.0,
                0.3,
                skip::BACK | skip::ENDS,
            );
        } else if !matches!(strip, White | Rooms) {
            s.b.rect(k.white, f, u, u1, head, TOP, 0.0);
        }
        u = u1;
    }
}

/// Two small windows on each floor.
fn grilles(s: &mut Stage, k: &Skins, f: &Frame, [u0, u1]: [f32; 2]) {
    let dark = s.p.glass(Glass::Home);
    for floor in 0..3 {
        let v = BAND[1] + 0.75 + floor as f32 * STORY;
        for t in [0.32, 0.7] {
            let u = u0 + (u1 - u0) * t;
            s.b.rect(k.trim, f, u - 0.3, u + 0.3, v, v + 0.85, 0.012);
            s.b.rect(dark, f, u - 0.22, u + 0.22, v + 0.4, v + 0.78, 0.02);
        }
    }
}

fn rooms(s: &mut Stage, k: &Skins, f: &Frame, [u0, u1]: [f32; 2]) {
    let len = u1 - u0;
    let bays = (len / 3.2).round().max(1.0);
    let bay = len / bays;
    s.b.rect(k.white, f, u0, u1, BAND[1], TOP, 0.0);
    let glass = s.p.glass(Glass::Green);
    let near = s.near();
    if s.far() && len < 6.0 {
        return;
    }
    for i in 0..bays as u32 {
        let c = u0 + bay * (i as f32 + 0.5);
        for floor in 0..4 {
            let v = BAND[1] + 0.7 + floor as f32 * STORY;
            let half = (bay * 0.36).min(0.85);
            if near {
                s.b.rect(
                    k.trim,
                    f,
                    c - half - 0.06,
                    c + half + 0.06,
                    v - 0.06,
                    v + 1.66,
                    0.01,
                );
            }
            s.b.rect(glass, f, c - half, c + half, v, v + 1.6, 0.02);
            if near {
                s.b.rect(k.trim, f, c - 0.03, c + 0.03, v, v + 1.6, 0.03);
            }
        }
    }
}

/// Stone piers and shop windows below the white band.
fn ground(s: &mut Stage, k: &Skins, f: &Frame, len: f32, side: usize) {
    let detail = s.detail;
    s.b.bar(
        k.white,
        f,
        0.0,
        len,
        BAND[0],
        BAND[1],
        0.0,
        0.25,
        skip::BACK,
    );
    let shops = matches!(side, 2 | 3 | 5 | 6 | 8);
    let arcade = side == 0;
    if !shops && !arcade {
        s.b.rect(k.white, f, 0.0, len, FOOT, BAND[0], 0.0);
        return;
    }
    let bays = (len / 6.4).round().max(1.0);
    let bay = len / bays;
    let pier = if arcade { k.white } else { k.stone };
    let glass = Curtain {
        glass: Glass::Shop,
        spandrel: k.trim,
        metal: rgb(0xc9ced1),
        bay: 1.5,
        story: 1.25,
        band: 0.0,
        fin: 0.05,
        fin_width: 0.06,
    };
    s.b.rect(k.stone, f, 0.0, len, FOOT, 0.35, 0.0);
    for i in 0..bays as u32 {
        let u = bay * i as f32;
        let half = 0.75;
        curtain(
            &mut s.b,
            s.p,
            &f.moved(0.0, 0.0, -0.25),
            [u + half, u + bay - half],
            [0.35, BAND[0]],
            &glass,
            detail,
        );
        for (a, z) in [(u, u + half), (u + bay - half, u + bay)] {
            s.b.bar(
                pier,
                f,
                a,
                z,
                FOOT,
                BAND[0],
                -0.25,
                0.05,
                skip::CAPS | skip::BACK,
            );
        }
    }
}

/// White roofs over the walks at the west and the south.
fn canopies(s: &mut Stage, k: &Skins) {
    let warm = s.p.lamp(Lamp::Warm);
    for (corners, posts) in [
        (
            [
                [-49.1, -76.0],
                [-49.1, -56.0],
                [-52.6, -56.0],
                [-52.6, -76.0],
            ],
            [[-52.0, -57.0], [-52.0, -75.0]],
        ),
        (
            [
                [-10.5, -93.8],
                [-10.5, -90.0],
                [-36.5, -90.0],
                [-36.5, -93.8],
            ],
            [[-11.5, -93.2], [-24.0, -93.2]],
        ),
    ] {
        let slab = polygon(&ring(&corners));
        s.b.slab(k.white, &slab, BAND[0] - 0.1, BAND[1]);
        if s.far() {
            continue;
        }
        let brown = s.tint(Surface::ConcreteWall, 0xa58f78);
        for [x, y] in posts {
            let foot = Vec2::new(x, y);
            let z = s.ground(foot) - 0.2;
            s.b.tube(
                brown,
                foot.extend(z),
                foot.extend(BAND[0]),
                0.42,
                0.42,
                14,
                false,
            );
        }
        let [a, b] = [Vec2::from(corners[0]), Vec2::from(corners[2])];
        for t in [0.2, 0.4, 0.6, 0.8] {
            let long = (b - a).abs();
            let c = if long.x > long.y {
                Vec2::new(a.x + (b.x - a.x) * t, (a.y + b.y) / 2.0)
            } else {
                Vec2::new((a.x + b.x) / 2.0, a.y + (b.y - a.y) * t)
            };
            s.b.disc(warm, c.extend(BAND[0] - 0.105), -glam::Vec3::Z, 0.1, 10);
        }
    }
}

/// The name in dark letters, with the chain's colored dots.
fn signs(s: &mut Stage) {
    let text = |h: f32| Text::new(Font::Sans, h, rgb(0x3a3633)).align(Align::Center);
    let dots = |s: &mut Stage, f: &Frame, size: f32| {
        let colors = [
            0xd9a72e, 0x7fa23b, 0xd9a72e, 0x2f6fb0, 0x3d3a38, 0x54a5c8, 0x7fa23b, 0xc9772b,
            0x8a4f9e,
        ];
        for (i, color) in colors.into_iter().enumerate() {
            let skin = s.paint(color);
            let (u, v) = ((i % 3) as f32 - 1.0, (i / 3) as f32 - 1.0);
            let c = f.at(u * size * 0.34, v * size * 0.34, 0.04);
            s.b.disc(skin, c, f.n, size * 0.19, 10);
        }
    };
    // Along the canopy at the west.
    let (f, _) = wall([-52.6, -56.0], [-52.6, -76.0]);
    let sign = f.moved(5.4, BAND[1] + 0.12, 0.0);
    s.p.label(&mut s.b, &sign, "HYATT PLACE", &text(0.62));
    dots(s, &sign.moved(-3.6, 0.34, 0.0), 0.95);
    // On brick at the west, and on white at the south.
    let (west, _) = wall([-49.1, -36.0], [-49.1, -90.0]);
    let (south, _) = wall([-47.3, -97.4], [-36.5, -95.1]);
    for f in [west.moved(52.2, 7.4, 0.2), south.moved(7.6, 7.4, 0.02)] {
        s.p.label(&mut s.b, &f, "HYATT", &text(0.55));
        s.p.label(&mut s.b, &f.moved(0.0, -0.75, 0.0), "PLACE", &text(0.4));
        dots(s, &f.moved(0.0, 1.3, 0.0), 1.1);
    }
}
