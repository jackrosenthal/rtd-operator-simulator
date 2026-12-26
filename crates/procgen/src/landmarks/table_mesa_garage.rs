//! Parking garage at US 36 & Table Mesa Station, with the stair tower and the
//! round canopy at Gate C.
//!
//! Plan and heights come from the lidar survey of 2020 and the aerial photos
//! of 2022.  In the plan, x runs along US 36 toward Denver, and y toward Table
//! Mesa Drive.

use std::f32::consts::PI;

use glam::{Vec2, Vec3};
use rtd_render::{Surface, kelvin};

use super::Stage;
use super::table_mesa::{Skins, metal_roof, skins, strut};
use crate::kit::{Frame, Skin, WHITE, polygon, rgb, skip};
use crate::palette::{Font, Lamp, Text};

const X: Vec2 = Vec2::new(0.859_424, -0.511_264);
const Y: Vec2 = Vec2::new(0.511_264, 0.859_424);

/// Distance between columns.
const BAY: f32 = 7.38;
const STORY: f32 = 3.0;
/// Decks above the ground floor, where they are level.
const DECKS: [f32; 4] = [3.1, 6.1, 9.1, 12.1];
/// Parapet of the plain panels, and of those which stand out, above a deck.
const SILL: f32 = 0.78;
const BOX_SILL: f32 = 1.15;
/// Lower edges of a panel and of the lip below.
const PANEL: f32 = -0.5;
const LIP: f32 = -0.9;
/// The deck along US 36 is the ramp.  From here on, a further turn of the ramp
/// lies on top.
const TOP_TURN: f32 = 29.5;

fn plan(p: [f32; 2]) -> Vec2 {
    X * p[0] + Y * p[1]
}

/// Drop of the ramp along US 36.
fn ramp(x: f32) -> f32 {
    -0.037_8 * (x.clamp(3.0, 75.0) - 3.0)
}

/// Panel which stands out from the wall, on a deck, between two distances
/// along the wall.
struct Bay {
    deck: usize,
    from: f32,
    to: f32,
}

const fn bay(deck: usize, from: f32, to: f32) -> Bay {
    Bay { deck, from, to }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Open,
    /// Recessed lines instead of openings.
    Blank,
}

/// Stretch of the outer wall, seen with `a` at the left.
struct Wall {
    a: [f32; 2],
    b: [f32; 2],
    kind: Kind,
    /// Distances to the first column and between columns.
    grid: [f32; 2],
    boxes: &'static [Bay],
    /// Where antennas hang in front of the parapet.
    antennas: &'static [f32],
    /// Decks with louvers below, counted from the ground.
    louvers: usize,
}

const WALLS: [Wall; 10] = [
    Wall {
        a: [0.0, 0.0],
        b: [88.6, 0.0],
        kind: Kind::Open,
        grid: [0.0, BAY],
        boxes: &[
            bay(3, 3.0, 14.8),
            bay(4, 44.3, 51.7),
            bay(4, 66.5, 73.8),
            bay(3, 44.3, 51.7),
            bay(3, 73.8, 81.2),
            bay(2, 81.2, 88.6),
        ],
        antennas: &[5.5, 7.5, 46.0, 48.0, 68.0, 70.0],
        louvers: 2,
    },
    Wall {
        a: [88.6, 0.0],
        b: [88.6, 5.0],
        kind: Kind::Open,
        grid: [0.0, 5.0],
        boxes: &[],
        antennas: &[],
        louvers: 1,
    },
    Wall {
        a: [88.6, 5.0],
        b: [96.2, 4.9],
        kind: Kind::Open,
        grid: [0.0, 7.6],
        boxes: &[bay(1, 0.0, 7.6)],
        antennas: &[],
        louvers: 1,
    },
    Wall {
        a: [96.2, 4.9],
        b: [97.3, 10.0],
        kind: Kind::Blank,
        grid: [0.0, 5.2],
        boxes: &[],
        antennas: &[],
        louvers: 0,
    },
    Wall {
        a: [97.3, 10.0],
        b: [86.1, 41.7],
        kind: Kind::Open,
        grid: [7.0, 6.65],
        boxes: &[
            bay(3, 0.0, 7.0),
            bay(2, 0.0, 7.0),
            bay(1, 0.0, 7.0),
            bay(2, 26.9, 33.6),
        ],
        antennas: &[2.2, 4.4],
        louvers: 1,
    },
    Wall {
        a: [86.1, 41.7],
        b: [82.6, 50.5],
        kind: Kind::Open,
        grid: [0.0, 9.47],
        boxes: &[bay(3, 0.0, 9.47), bay(2, 0.0, 9.47), bay(1, 0.0, 9.47)],
        antennas: &[],
        louvers: 1,
    },
    // Faces Table Mesa Drive; x falls along the wall.
    Wall {
        a: [82.6, 50.5],
        b: [8.0, 50.6],
        kind: Kind::Open,
        grid: [1.4, BAY],
        boxes: &[
            bay(3, 0.0, 8.8),
            bay(2, 0.0, 23.5),
            bay(1, 0.0, 30.9),
            bay(3, 67.8, 74.6),
            bay(2, 60.5, 74.6),
            bay(1, 60.5, 74.6),
            bay(0, 67.8, 74.6),
        ],
        antennas: &[69.0, 70.6, 72.2, 73.8],
        louvers: 2,
    },
    Wall {
        a: [8.0, 50.6],
        b: [8.0, 45.1],
        kind: Kind::Blank,
        grid: [0.0, 5.5],
        boxes: &[],
        antennas: &[],
        louvers: 0,
    },
    Wall {
        a: [8.0, 45.1],
        b: [0.4, 45.2],
        kind: Kind::Open,
        grid: [0.0, 7.6],
        boxes: &[bay(1, 0.0, 7.6)],
        antennas: &[],
        louvers: 2,
    },
    Wall {
        a: [0.4, 45.2],
        b: [0.0, 0.0],
        kind: Kind::Open,
        grid: [0.0, 11.0],
        boxes: &[bay(3, 10.2, 18.2), bay(2, 4.2, 10.2), bay(1, 0.0, 12.0)],
        antennas: &[11.4, 12.9, 14.6, 16.4],
        louvers: 2,
    },
];

struct Garage {
    k: Skins,
    wall: Skin,
    deck: Skin,
}

pub fn build(s: &mut Stage) {
    let g = Garage {
        k: skins(s),
        wall: s.tint(Surface::Plaster, 0x9d7466),
        deck: s.tint(Surface::ConcreteWall, 0x9c978d),
    };
    for (i, w) in WALLS.iter().enumerate() {
        let mark = s.b.mark();
        wall(s, &g, w, i == 0);
        if i == 0 {
            s.b.raise(mark, |p| ramp(p.dot(X)));
        } else if i < 6 {
            s.b.raise(mark, |_| 0.25);
        }
    }
    inside(s, &g);
    entrances(s, &g);
    roof(s, &g);
    tower(s, &g);
    canopy(s, &g);
}

fn wall(s: &mut Stage, g: &Garage, w: &Wall, highway: bool) {
    let [a, b] = [w.a, w.b].map(|p| plan(p).extend(0.0));
    let f = Frame::wall(a, b);
    let len = a.distance(b);
    let foot = (0..=4)
        .map(|i| s.ground(a.lerp(b, i as f32 / 4.0).truncate()))
        .fold(f32::MAX, f32::min)
        - 0.4;
    let dark = g.wall.shaded(0.72);
    // Undo the slope of the ramp for what stands on the ground.
    let slope = |u: f32| if highway { ramp(u) } else { 0.0 };

    if w.kind == Kind::Blank {
        let top = DECKS[3] + BOX_SILL;
        s.b.bar(g.wall, &f, 0.0, len, foot, top, -0.5, 0.0, skip::BOTTOM);
        if s.far() {
            return;
        }
        for z in DECKS {
            let r = [z - 0.35, z + 0.1];
            s.b.rect(dark.shaded(0.8), &f, 0.7, len - 0.7, r[0], r[1], 0.004);
            s.b.rect(dark, &f, 0.0, len, z + 0.86, z + 0.9, 0.004);
            s.b.rect(dark, &f, 0.0, len, z - 0.92, z - 0.88, 0.004);
        }
        return;
    }

    let turns: &[(usize, f32, f32)] = if highway {
        &[
            (4, TOP_TURN, 88.6),
            (3, 0.0, 88.6),
            (2, 0.0, 88.6),
            (1, 0.0, 88.6),
            (0, 0.0, 88.6),
        ]
    } else {
        &[(3, 0.0, 0.0), (2, 0.0, 0.0), (1, 0.0, 0.0), (0, 0.0, 0.0)]
    };
    for &(deck, from, to) in turns {
        let to = if highway { to } else { len };
        let z = STORY * deck as f32 + DECKS[0];
        let mut boxes: Vec<&Bay> = w.boxes.iter().filter(|b| b.deck == deck).collect();
        boxes.sort_by(|a, b| a.from.total_cmp(&b.from));
        let mut u = from;
        for b in boxes {
            plain(s, g, &f, [u, b.from], z, slope);
            jut(s, g, &f, [b.from, b.to], z);
            u = b.to;
        }
        plain(s, g, &f, [u, to], z, slope);
    }

    let top = |u: f32| {
        let turn = highway && u >= TOP_TURN - 0.1;
        DECKS[3] + if turn { STORY } else { 0.0 } + LIP + 0.2
    };
    let mut u = w.grid[0];
    while u < len + 0.1 {
        let [l, r] = [(u - 0.32).max(0.0), (u + 0.32).min(len)];
        let low = foot - slope(u);
        s.b.bar(
            g.wall.shaded(0.94),
            &f,
            l,
            r,
            low,
            top(u),
            -0.75,
            -0.14,
            skip::CAPS,
        );
        u += w.grid[1];
    }

    for (i, u) in w.antennas.iter().enumerate() {
        let turn = highway && *u > TOP_TURN;
        let z = DECKS[3] + if turn { STORY } else { 0.0 };
        antenna(s, g, &f.moved(*u, z, 1.05), i);
    }
    louvers(s, g, w, &f, len, highway);
}

/// Parapet with a rail, over a recessed lip.
fn plain(
    s: &mut Stage,
    g: &Garage,
    f: &Frame,
    [u0, u1]: [f32; 2],
    z: f32,
    slope: impl Fn(f32) -> f32,
) {
    if u1 - u0 < 0.05 {
        return;
    }
    // The ramp bends where it meets the level ends, so split long runs.
    let n = ((u1 - u0) / 15.0).ceil().max(1.0) as usize;
    let ground = |u: f32| s.ground(f.at(u, 0.0, 0.0).truncate()) - slope(u);
    let buried = (0..=n).all(|i| {
        let u = u0 + (u1 - u0) * i as f32 / n as f32;
        ground(u) > z + SILL
    });
    if buried {
        return;
    }
    let dark = g.wall.shaded(0.78);
    for i in 0..n {
        let [a, b] = [i, i + 1].map(|i| u0 + (u1 - u0) * i as f32 / n as f32);
        s.b.bar(g.wall, f, a, b, z + PANEL, z + SILL, -0.3, 0.0, skip::ENDS);
        if !s.far() {
            let omit = skip::ENDS | skip::TOP;
            s.b.bar(dark, f, a, b, z + LIP, z + PANEL, -0.3, -0.1, omit);
        }
    }
    if s.far() {
        return;
    }
    let sides = if s.near() { 5 } else { 3 };
    for h in [0.2, 0.42] {
        let [p, q] = [u0, u1].map(|u| f.at(u, z + SILL + h, -0.15));
        s.b.tube(g.k.teal, p, q, 0.028, 0.028, sides, false);
    }
    if s.near() {
        let line = g.wall.shaded(0.6);
        s.b.rect(line, f, u0, u1, z + 0.02, z + 0.05, 0.004);
        let n = ((u1 - u0) / 1.85).ceil() as usize;
        for i in 0..=n {
            let u = u0 + (u1 - u0) * i as f32 / n as f32;
            let r = [z + SILL, z + SILL + 0.42];
            s.b.bar(
                g.k.teal,
                f,
                u - 0.02,
                u + 0.02,
                r[0],
                r[1],
                -0.17,
                -0.13,
                skip::CAPS,
            );
        }
    }
}

/// Panel which stands out from the wall.
fn jut(s: &mut Stage, g: &Garage, f: &Frame, [u0, u1]: [f32; 2], z: f32) {
    const OUT: f32 = 0.95;
    s.b.bar(g.wall, f, u0, u1, z + PANEL, z + BOX_SILL, -0.3, OUT, 0);
    if s.far() {
        return;
    }
    let dark = g.wall.shaded(0.78);
    let (a, b) = (u0 + 0.12, u1 - 0.12);
    s.b.bar(
        dark,
        f,
        a,
        b,
        z + LIP,
        z + PANEL,
        -0.3,
        OUT - 0.14,
        skip::TOP,
    );
    if s.near() {
        let line = g.wall.shaded(0.6);
        for v in [z + 0.02, z + 0.82] {
            s.b.rect(line, f, u0, u1, v, v + 0.03, OUT + 0.004);
        }
    }
}

/// Panel antenna on a pipe, painted like the wall.
fn antenna(s: &mut Stage, g: &Garage, f: &Frame, i: usize) {
    if s.far() {
        return;
    }
    let skin = g.wall.shaded(0.9);
    let v = if i.is_multiple_of(2) { -0.75 } else { -0.45 };
    s.b.bar(skin, f, -0.16, 0.16, v, v + 2.1, 0.12, 0.3, 0);
    s.b.bar(skin, f, -0.04, 0.04, v - 0.2, v + 2.2, 0.0, 0.08, 0);
    if s.near() {
        for v in [v + 0.3, v + 1.7] {
            s.b.bar(skin, f, -0.1, 0.1, v, v + 0.12, -0.1, 0.14, 0);
        }
        let cable = [[-0.05, v], [-0.02, v - 0.35], [0.1, v - 0.5], [0.12, -1.3]];
        let path = cable.map(|[u, v]| f.at(u, v, 0.05));
        s.b.pipe(s.p.painted(rgb(0x4a3a35)), &path, 0.018, 4);
    }
}

/// Teal bars across the openings close to the ground.
fn louvers(s: &mut Stage, g: &Garage, w: &Wall, f: &Frame, len: f32, highway: bool) {
    if s.far() {
        return;
    }
    let step = if s.near() { 0.16 } else { 0.32 };
    let mut u = w.grid[0];
    while u < len - 0.5 {
        let (a, b) = (u + 0.32, (u + w.grid[1]).min(len) - 0.32);
        u += w.grid[1];
        let (p, q) = (f.at(a, 0.0, 0.0), f.at(b, 0.0, 0.0));
        let x = p.lerp(q, 0.5).truncate().dot(X);
        let gate = f.n.truncate().dot(Y) > 0.9;
        // Cars and customers pass here.
        if gate && (33.0..74.0).contains(&x) {
            continue;
        }
        let fall = |u: f32| if highway { ramp(u) } else { 0.0 };
        let ground = s.ground(p.truncate()).max(s.ground(q.truncate()));
        let mut rows = 0;
        for (deck, z) in DECKS.iter().enumerate() {
            let floor = if deck == 0 {
                ground + 0.3 - fall(a).min(fall(b))
            } else {
                z - STORY + SILL + 0.1
            };
            let top = z + LIP;
            if top - floor < 0.25 || rows == w.louvers {
                continue;
            }
            // Farther along, only the ground floor has louvers.
            if rows == 1 && x > TOP_TURN {
                break;
            }
            rows += 1;
            let mut v = floor;
            while v < top {
                s.b.bar(
                    g.k.teal,
                    f,
                    a,
                    b,
                    v,
                    v + 0.045,
                    -0.24,
                    -0.18,
                    skip::ENDS | skip::BACK,
                );
                v += step;
            }
            if s.near() {
                for t in [a + 0.03, (a + b) / 2.0, b - 0.03] {
                    s.b.bar(
                        g.k.teal,
                        f,
                        t - 0.03,
                        t + 0.03,
                        floor,
                        top,
                        -0.27,
                        -0.2,
                        skip::CAPS,
                    );
                }
            }
        }
        if ground > 0.0 {
            let pale = s.tint(Surface::ConcretePanel, 0xaaa195);
            let low = -fall(a).min(fall(b));
            s.b.bar(
                pale,
                f,
                a,
                b,
                ground - 1.0 + low,
                ground + 0.25 + low,
                -0.35,
                -0.08,
                skip::ENDS,
            );
        }
    }
}

/// Plan of a strip of deck, with the heights at the west and east ends of the
/// top level.
type Strip = (&'static [[f32; 2]], [f32; 2], [f32; 2], usize);

const STRIPS: [Strip; 9] = [
    // Along US 36.
    (
        &[[0.2, 0.2], [3.0, 0.2], [3.0, 17.0], [0.2, 17.0]],
        [0.2, 3.0],
        [12.1, 12.1],
        4,
    ),
    (
        &[[3.0, 0.2], [29.5, 0.2], [29.5, 17.0], [3.0, 17.0]],
        [3.0, 29.5],
        [12.1, 11.1],
        4,
    ),
    (
        &[[29.5, 0.2], [75.0, 0.2], [75.0, 17.0], [29.5, 17.0]],
        [29.5, 75.0],
        [14.1, 12.38],
        5,
    ),
    (
        &[
            [75.0, 0.2],
            [88.4, 0.2],
            [88.4, 5.2],
            [96.0, 5.1],
            [97.0, 10.0],
            [94.6, 17.0],
            [75.0, 17.0],
        ],
        [75.0, 97.0],
        [12.38, 12.38],
        4,
    ),
    // In the middle.
    (
        &[[0.3, 17.0], [12.0, 17.0], [12.0, 33.5], [0.3, 33.5]],
        [0.3, 12.0],
        [12.0, 12.0],
        4,
    ),
    (
        &[[12.0, 17.0], [52.0, 17.0], [52.0, 33.5], [12.0, 33.5]],
        [12.0, 52.0],
        [12.0, 13.95],
        4,
    ),
    (
        &[[52.0, 17.0], [76.0, 17.0], [76.0, 33.5], [52.0, 33.5]],
        [52.0, 76.0],
        [11.3, 12.2],
        4,
    ),
    (
        &[[76.0, 17.0], [94.6, 17.0], [88.8, 33.5], [76.0, 33.5]],
        [76.0, 94.0],
        [12.3, 12.3],
        4,
    ),
    // Along Table Mesa Drive.
    (
        &[
            [0.4, 33.5],
            [88.8, 33.5],
            [85.8, 41.7],
            [82.4, 50.3],
            [8.2, 50.4],
            [8.2, 44.9],
            [0.6, 45.0],
        ],
        [0.4, 88.0],
        [12.1, 12.1],
        4,
    ),
];

fn inside(s: &mut Stage, g: &Garage) {
    if s.far() {
        // Darkness behind the openings.
        for w in WALLS.iter().filter(|w| w.kind == Kind::Open) {
            let [a, b] = [w.a, w.b].map(|p| plan(p).extend(0.0));
            let f = Frame::wall(a, b);
            let mark = s.b.mark();
            s.b.rect(s.p.void, &f, 0.0, a.distance(b), -0.5, 11.6, -0.8);
            if w.a == [0.0, 0.0] {
                s.b.raise(mark, |p| ramp(p.dot(X)) * 0.5);
            }
        }
    }
    let near = s.near();
    for (outline, [x0, x1], [z0, z1], levels) in &STRIPS {
        let ring: Vec<Vec2> = outline.iter().map(|p| plan(*p)).collect();
        let shape = polygon(&ring);
        let top = |p: Vec2| {
            let t = (p.dot(X) - x0) / (x1 - x0);
            z0 + (z1 - z0) * t
        };
        for level in 0..*levels {
            let drop = STORY * level as f32;
            let open = level == 0;
            if s.far() && !open {
                break;
            }
            let sky = if open { 255 } else { 90 };
            s.b.shaded(sky, |b| {
                b.sloped(g.deck, &shape, |p| top(p) - drop, true);
            });
            if s.far() {
                break;
            }
            s.b.shaded(90, |b| {
                b.sloped(g.deck.shaded(0.8), &shape, |p| top(p) - drop - 0.3, false);
            });
            if near && z1 - drop > 2.0 {
                ceiling(s, g, outline, [*x0, *x1], |x| {
                    z0 + (z1 - z0) * (x - x0) / (x1 - x0) - drop - 0.3
                });
            }
        }
    }
    if s.far() {
        return;
    }

    // The ground floor follows the street, which falls toward Denver.
    let n = 12;
    for (i, j) in (0..n).flat_map(|i| (0..3).map(move |j| (i, j))) {
        let at = |i: i32, j: i32| {
            let p = plan([0.6 + 7.3 * i as f32, 0.6 + 16.5 * j as f32]);
            p.extend(s.ground(p) + 0.06)
        };
        let q = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
        s.b.shaded(70, |b| b.quad(g.deck.shaded(0.8), q));
    }

    // Columns, and the low walls between the strips.
    for y in [17.0, 33.5] {
        for i in 1..12 {
            let p = plan([BAY * i as f32, y]);
            let f = Frame::wall(p.extend(0.0), (p + X).extend(0.0));
            s.b.shaded(90, |b| {
                b.bar(g.deck, &f, -0.3, 0.3, 0.0, 11.2, -0.3, 0.3, skip::CAPS);
            });
        }
        for z in DECKS {
            let [a, b] = [[7.4, y], [81.2, y]].map(|p| plan(p).extend(0.0));
            let f = Frame::wall(a, b);
            let sky = if z > 12.0 { 255 } else { 90 };
            s.b.shaded(sky, |b| {
                b.bar(g.wall, &f, 0.0, 73.8, z - 0.6, z + 1.3, -0.1, 0.1, 0);
            });
        }
    }
    if !near {
        return;
    }
    // Headlight level lamps stay dim, so a few lights do for each deck.
    for z in DECKS {
        for x in [11.0, 26.0, 48.0, 70.0] {
            for y in [5.0, 46.0] {
                let drop = if y < 17.0 { ramp(x) } else { 0.0 };
                if (x, y) == (26.0, 46.0) {
                    continue;
                }
                let at = plan([x, y]).extend(z + drop - 0.6);
                s.lamp(at, kelvin(3600.0), 170.0, 12.0);
            }
        }
    }
}

/// Ribs of the precast deck above, with lamps between.
fn ceiling(
    s: &mut Stage,
    g: &Garage,
    outline: &[[f32; 2]],
    [x0, x1]: [f32; 2],
    z: impl Fn(f32) -> f32,
) {
    let y = |f: fn(f32, f32) -> f32, from: f32| outline.iter().map(|p| p[1]).fold(from, f);
    let (y0, y1) = (y(f32::min, 99.0), y(f32::max, 0.0));
    // The outer strips are what people see from the street.
    let rib = if y0 > 16.0 && y0 < 18.0 { 7.38 } else { 2.46 };
    let x1 = x1.min(82.0);
    let mut x = x0 + 1.2;
    while x < x1 - 0.2 {
        let y1 = if x < 8.4 { y1.min(44.8) } else { y1 };
        let [a, b] = [[x, y0 + 0.3], [x, y1 - 0.3]].map(|p| plan(p).extend(z(x)));
        let f = Frame::wall(a, b);
        let w = a.distance(b);
        s.b.shaded(80, |b| {
            let omit = skip::ENDS | skip::TOP;
            b.bar(
                g.deck.shaded(0.72),
                &f,
                0.0,
                w,
                -0.55,
                0.0,
                -0.09,
                0.09,
                omit,
            );
        });
        x += rib;
    }
    let lamp = s.p.lamp(Lamp::Ceiling);
    let mut x = x0 + 2.4;
    while x < x1 - 0.5 {
        for y in [y0 + 4.6, y1 - 4.6] {
            let o = plan([x, y]).extend(z(x) - 0.42);
            let f = Frame {
                o,
                r: X.extend(0.0),
                up: -Y.extend(0.0),
                n: -Vec3::Z,
            };
            s.b.rect(lamp, &f, -0.16, 0.16, -0.16, 0.16, 0.0);
        }
        x += BAY;
    }
}

/// Lettering over the ways in and out for cars, and the office beside them.
fn entrances(s: &mut Stage, g: &Garage) {
    if s.far() {
        return;
    }
    let f = Frame::wall(
        plan([82.6, 50.5]).extend(0.0),
        plan([8.0, 50.6]).extend(0.0),
    );
    let at = |x: f32| 82.6 - x;
    if s.near() {
        let t = Text::new(Font::Sans, 0.36, WHITE);
        let z = DECKS[0] - 0.42;
        s.p.label(&mut s.b, &f.moved(at(69.3), z, 0.01), "Do Not Enter", &t);
        s.p.label(&mut s.b, &f.moved(at(48.6), z, 0.01), "Entrance", &t);
    }
    // Glazed office above the way in.
    let (a, b) = (at(51.4), at(44.6));
    let r = [DECKS[0] + SILL, DECKS[1] + LIP];
    s.b.rect(
        s.p.glass(crate::palette::Glass::Dark),
        &f,
        a,
        b,
        r[0],
        r[1],
        -0.12,
    );
    for i in 0..=4 {
        let u = a + (b - a) * i as f32 / 4.0;
        s.b.bar(
            g.k.alloy,
            &f,
            u - 0.03,
            u + 0.03,
            r[0],
            r[1],
            -0.12,
            -0.06,
            0,
        );
    }
    // Wall along the ramp at the end toward Denver.
    let low = s.ground(plan([78.0, 53.0]));
    let pale = s.tint(Surface::ConcretePanel, 0xaaa195);
    for (skin, r, d) in [(g.wall, [0.9, 1.05], 2.0), (pale, [-0.5, 0.9], 1.96)] {
        s.b.bar(skin, &f, 0.4, 8.4, low + r[0], low + r[1], d - 0.3, d, 0);
    }
}

/// Heads of the lamps on the roof.
#[derive(Clone, Copy)]
enum Head {
    One,
    Two,
}

fn roof(s: &mut Stage, g: &Garage) {
    if s.far() {
        return;
    }
    let pole = s.paint(0x8d9391);
    let globe = s.p.lamp(Lamp::Street);
    let sides = if s.near() { 8 } else { 4 };
    for ([x, y], z, head) in [
        ([4.5, 34.3], 13.4, Head::Two),
        ([26.5, 34.4], 13.4, Head::Two),
        ([46.6, 34.5], 13.4, Head::Two),
        ([72.0, 34.0], 13.4, Head::Two),
        ([4.5, 17.3], 13.4, Head::Two),
        ([26.0, 17.3], 13.4, Head::Two),
        ([47.8, 17.0], 13.4, Head::Two),
        ([72.3, 17.0], 13.4, Head::Two),
        ([11.7, 0.8], 12.6, Head::One),
        ([34.0, 0.2], 14.6, Head::One),
        ([63.3, 0.2], 13.5, Head::One),
        ([85.6, 4.8], 13.0, Head::One),
        ([11.5, 50.0], 13.0, Head::One),
        ([44.0, 50.0], 12.8, Head::One),
        ([66.0, 50.0], 12.8, Head::One),
    ] {
        let foot = plan([x, y]).extend(z - 0.6);
        let top = foot + Vec3::Z * 4.6;
        s.b.tube(pole, foot, top, 0.07, 0.05, sides, false);
        let arms: &[f32] = match head {
            Head::One => &[0.0],
            Head::Two => &[-0.62, 0.62],
        };
        for d in arms {
            let c = top + (X * *d).extend(0.32);
            if d.abs() > 0.0 {
                let path = [top - Vec3::Z * 0.1, c - Vec3::Z * 0.42, c - Vec3::Z * 0.2];
                s.b.pipe(pole, &path, 0.03, sides / 2);
            }
            s.b.sphere(globe, c, 0.22, sides);
        }
        if s.near() {
            s.lamp(top + Vec3::Z * 0.5, kelvin(4000.0), 420.0, 24.0);
        }
    }
    // Head of the stairs in the middle.
    let f = Frame::wall(
        plan([39.5, 30.0]).extend(0.0),
        plan([44.0, 30.0]).extend(0.0),
    );
    s.b.bar(g.wall, &f, 0.0, 4.5, 12.0, 14.7, -6.0, 0.0, 0);
    s.b.bar(g.k.roof, &f, -0.3, 4.8, 14.7, 14.9, -6.3, 0.3, 0);
}

/// Center and radius of the glass stairs at Gate C.
const DRUM: ([f32; 2], f32) = ([40.0, 54.2], 2.45);

fn tower(s: &mut Stage, g: &Garage) {
    let k = &g.k;
    let f = Frame::wall(
        plan([38.6, 53.0]).extend(0.0),
        plan([33.4, 53.0]).extend(0.0),
    );
    // The pier, whose face toward the street is glass between the stories.
    let foot = s.ground(plan([36.0, 53.0])) - 0.4;
    let (glass, top) = (4.6, 16.7);
    s.b.bar(g.wall, &f, 0.0, 5.2, foot, top, -4.9, -0.5, skip::BOTTOM);
    s.b.bar(g.wall, &f, glass, 5.2, foot, top, -0.5, 0.0, skip::BOTTOM);
    s.b.bar(g.wall, &f, 0.0, glass, 14.5, top, -0.5, 0.0, 0);
    s.b.rect(k.dark, &f, 0.0, glass, foot, 14.5, -0.45);
    s.b.rect(k.clear, &f, 0.0, glass, foot, 14.5, -0.12);
    for u in [0.0, 1.5, 3.0, glass - 0.1] {
        s.b.bar(k.rust, &f, u, u + 0.1, foot, 14.5, -0.2, 0.02, skip::BOTTOM);
    }
    for z in [3.4, 6.4, 9.4, 12.4] {
        s.b.bar(g.wall, &f, 0.0, glass, z - 0.2, z + 0.2, -0.45, 0.04, 0);
    }
    // Windows near the top look out over the stairs' roof.
    for g in [f, f.flipped().moved(-5.2, 0.0, 4.9)] {
        s.b.rect(k.dark, &g, 2.1, 4.4, 15.0, 16.2, 0.006);
    }

    let world = |[x, y]: [f32; 2], z: f32| plan([x, y]).extend(z);
    // Upper roof, which climbs toward the street.
    let (low, high) = (17.0, 19.35);
    let q = [
        world([39.1, 48.4], low),
        world([39.1, 54.1], high),
        world([32.9, 54.1], high),
        world([32.9, 48.4], low),
    ];
    metal_roof(s, k, q, 5.7);
    let top = |y: f32| low + (high - low) * (y - 48.4) / 5.7 - 0.2;
    for (x, side) in [(38.4, 1.0), (33.6, -1.0)] {
        for y in [48.8, 52.8] {
            let n = X.extend(0.0) * side;
            strut(
                &mut s.b,
                k.rust,
                [world([x, y], 16.6), world([x, y], top(y))],
                n,
                0.07,
            );
        }
        let out = [world([x, 52.9], 16.2), world([x, 53.9], top(53.9))];
        strut(&mut s.b, k.rust, out, X.extend(0.0), 0.06);
        let brace = [world([x, 52.8], 16.4), world([x, 49.4], top(49.4))];
        strut(&mut s.b, k.rust, brace, X.extend(0.0), 0.05);
        let rafter = [48.45, 54.05].map(|y| world([x, y], top(y) - 0.05));
        strut(&mut s.b, k.rust, rafter, X.extend(0.0), 0.08);
    }
    for y in [48.5, 49.9, 51.3, 52.7, 54.0] {
        let purlin = [39.05, 32.95].map(|x| world([x, y], top(y) - 0.03));
        strut(&mut s.b, k.rust, purlin, Vec3::Z, 0.06);
    }

    // Lower roof over the stairs, which falls toward the street: metal, and
    // glass on rafters beyond.
    let height = |y: f32| 16.8 - (y - 48.6) * 0.485;
    let q = [
        world([42.1, 57.4], height(57.4)),
        world([38.0, 57.4], height(57.4)),
        world([38.0, 48.6], height(48.6)),
        world([42.1, 48.6], height(48.6)),
    ];
    metal_roof(s, k, q, 4.1);
    for i in 0..=6 {
        let y = 48.7 + 1.43 * i as f32;
        let purlin = [42.05, 38.05].map(|x| world([x, y], height(y) - 0.23));
        strut(&mut s.b, k.rust, purlin, Vec3::Z, 0.06);
    }
    let glass = [
        world([38.0, 57.0], height(57.0)),
        world([34.4, 57.0], height(57.0)),
        world([34.4, 53.1], height(53.1)),
        world([38.0, 53.1], height(53.1)),
    ];
    s.b.quad(k.clear, glass);
    let n = (X.extend(0.0)).cross(glass[1] - glass[2]).normalize();
    for i in 0..=5 {
        let y = 53.2 + 0.75 * i as f32;
        let ends = [[34.2, y], [38.0, y]].map(|p| world(p, height(y) - 0.1));
        strut(&mut s.b, k.rust, ends, n, 0.06);
    }
    // Struts from the pier.
    for ([x0, z], x1) in [([35.7, 10.6], 34.6), ([36.0, 12.4], 37.9)] {
        let ends = [world([x0, 53.0], z), world([x1, 56.8], height(56.8) - 0.2)];
        strut(&mut s.b, k.rust, ends, X.extend(0.0), 0.07);
    }

    drum(s, g);
    if s.near() {
        for z in [6.0, 9.0, 12.0] {
            s.lamp(world(DRUM.0, z), kelvin(3800.0), 260.0, 11.0);
        }
    }
}

/// The curved glass around the stairs, with a balcony at the foot.
fn drum(s: &mut Stage, g: &Garage) {
    let k = &g.k;
    let ([x, y], r) = DRUM;
    let c = plan([x, y]).extend(0.0);
    let sides = if s.near() { 24 } else { 12 };
    let height = |p: Vec3| 16.6 - (p.truncate().dot(Y) - 48.6) * 0.485;
    let start = X.to_angle() - 0.35;
    let sweep = PI + 0.7;
    let at = |i: u32, r: f32, z: f32| {
        let a = start + sweep * i as f32 / sides as f32;
        c + (Vec2::from_angle(a) * r).extend(z)
    };
    let (low, teal) = (4.4, s.paint(0x5b7f76));
    for i in 0..sides {
        let (p, q) = (at(i, r, low), at(i + 1, r, low));
        let (zp, zq) = (height(p), height(q));
        s.b.quad(k.clear, [p, q, q.with_z(zq), p.with_z(zp)]);
        if s.far() {
            continue;
        }
        if i.is_multiple_of(if s.near() { 2 } else { 3 }) {
            let p = at(i, r, low);
            s.b.tube(teal, p, p.with_z(zp), 0.035, 0.035, 4, false);
        }
        for [lo, hi] in [[6.0, 6.5], [9.1, 9.5], [7.75, 7.81], [10.7, 10.76]] {
            let quad = |r: f32| {
                [
                    at(i, r, lo),
                    at(i + 1, r, lo),
                    at(i + 1, r, hi),
                    at(i, r, hi),
                ]
            };
            s.b.quad(teal, quad(r + 0.05));
            let [a, b, c, d] = quad(r - 0.05);
            s.b.quad(teal, [b, a, d, c]);
        }
        balcony(s, teal, [at(i, r + 0.05, 9.5), at(i + 1, r + 0.05, 9.5)]);
        let p = [i, i + 1].map(|i| {
            let a = start + sweep * i as f32 / sides as f32;
            (plan(CANOPY) + Vec2::from_angle(a) * 2.3).extend(4.47)
        });
        balcony(s, teal, p);
    }
    let ring: Vec<Vec2> = (0..=sides)
        .map(|i| at(i, r - 0.05, 0.0).truncate())
        .collect();
    let floor = polygon(&ring);
    for z in [4.45, 6.45, 9.45] {
        s.b.floor(g.deck, &floor, z, true);
        s.b.floor(g.deck.shaded(0.8), &floor, z - 0.35, false);
    }
    // The balcony between the canopy and the pier.
    let floor = [[36.9, 53.0], [41.8, 53.0], [41.8, 56.2], [37.1, 56.2]].map(plan);
    s.b.floor(g.deck, &polygon(&floor), 4.46, true);
    s.b.floor(g.deck.shaded(0.8), &polygon(&floor), 4.28, false);
    if s.far() {
        return;
    }
    // Two flights climb each story, with a landing at the far end.
    let foot = s.ground(plan([42.0, 53.0]));
    flight(s, g, [[44.6, foot], [38.8, 4.4]], 52.2);
    for [z0, z1] in [[4.45, 6.45], [6.45, 9.45], [9.45, 12.45]] {
        let half = (z0 + z1) / 2.0;
        flight(s, g, [[38.4, z0], [41.6, half]], 54.25);
        flight(s, g, [[41.6, half], [38.4, z1]], 53.1);
    }
}

fn balcony(s: &mut Stage, teal: Skin, [p, q]: [Vec3; 2]) {
    for h in [0.25, 0.5, 0.75, 1.05] {
        let up = Vec3::Z * h;
        s.b.tube(teal, p + up, q + up, 0.02, 0.02, 4, false);
    }
    if s.near() {
        s.b.tube(teal, p, p + Vec3::Z * 1.05, 0.02, 0.02, 4, false);
    }
}

/// Stairs between two points along the garage, 1.1 m wide.
fn flight(s: &mut Stage, g: &Garage, [[x0, z0], [x1, z1]]: [[f32; 2]; 2], y: f32) {
    let k = &g.k;
    let at = |t: f32, y: f32| plan([x0 + (x1 - x0) * t, y]).extend(z0 + (z1 - z0) * t);
    let mut slab = [at(0.0, y), at(1.0, y), at(1.0, y + 1.1), at(0.0, y + 1.1)];
    if x1 < x0 {
        slab.reverse();
    }
    s.b.quad(g.deck, slab);
    let [a, b, c, d] = slab.map(|p| p - Vec3::Z * 0.2);
    s.b.quad(g.deck.shaded(0.7), [d, c, b, a]);
    for y in [y, y + 1.1] {
        let n = Y.extend(0.0);
        strut(&mut s.b, k.rust, [at(0.0, y), at(1.0, y)], n, 0.12);
        for h in [0.5, 0.95] {
            let [p, q] = [0.0, 1.0].map(|t| at(t, y) + Vec3::Z * h);
            s.b.tube(k.teal, p, q, 0.02, 0.02, 4, false);
        }
    }
    if !s.near() {
        return;
    }
    let steps = ((z1 - z0) / 0.17) as u32;
    for i in 0..steps {
        let t = (i as f32 + 0.5) / steps as f32;
        let edge = [at(t, y), at(t, y + 1.1)].map(|p| p + Vec3::Z * 0.04);
        strut(&mut s.b, g.deck.shaded(1.15), edge, X.extend(0.0), 0.05);
    }
}

/// Center of the round canopy.
const CANOPY: [f32; 2] = [39.4, 56.0];

/// White panels between maroon ribs, in two tiers around the drum.
fn canopy(s: &mut Stage, g: &Garage) {
    let k = &g.k;
    let c = plan(CANOPY).extend(0.0);
    let white = Skin::new(s.p.fabric, rgb(0xf1f2ee));
    let n = if s.far() { 10 } else { 20 };
    let start = X.to_angle() - 0.12;
    let sweep = PI + 0.3;
    let at = |i: u32, r: f32, z: f32| {
        let a = start + sweep * i as f32 / n as f32;
        c + (Vec2::from_angle(a) * r).extend(z)
    };
    let tiers = [([6.45, 2.95], [4.1, 3.55]), ([4.4, 3.7], [1.9, 4.4])];
    for ([r0, z0], [r1, z1]) in tiers {
        for i in 0..n {
            let q = [
                at(i, r0, z0),
                at(i + 1, r0, z0),
                at(i + 1, r1, z1),
                at(i, r1, z1),
            ];
            s.b.quad(white, q);
            s.b.quad(
                white.shaded(0.85),
                [q[1], q[0], q[3], q[2]].map(|p| p - Vec3::Z * 0.02),
            );
            let edge = [q[0], q[1]].map(|p| p + Vec3::Z * 0.02);
            strut(&mut s.b, k.roof, edge, Vec3::Z, 0.07);
            if !s.far() {
                let edge = [q[3], q[2]].map(|p| p + Vec3::Z * 0.02);
                strut(&mut s.b, k.roof, edge, Vec3::Z, 0.05);
            }
        }
        if !s.far() {
            for i in 0..=n {
                let ends = [at(i, r0, z0 + 0.03), at(i, r1, z1 + 0.03)];
                strut(&mut s.b, k.roof, ends, Vec3::Z, 0.045);
            }
        }
    }
    let lid: Vec<Vec2> = (0..=n).map(|i| at(i, 2.3, 0.0).truncate()).collect();
    let lid = polygon(&lid);
    s.b.floor(k.concrete, &lid, 4.47, true);
    s.b.floor(k.concrete.shaded(0.8), &lid, 4.3, false);

    // The straight part, back to the garage.
    let world = |[x, y]: [f32; 2], z: f32| plan([x, y]).extend(z);
    let q = [
        world([45.0, 56.0], 3.3),
        world([42.0, 56.0], 4.1),
        world([42.0, 50.7], 4.1),
        world([43.5, 50.7], 3.7),
    ];
    s.b.quad(white, q);
    s.b.quad(
        white.shaded(0.85),
        [q[3], q[2], q[1], q[0]].map(|p| p - Vec3::Z * 0.02),
    );
    for i in 0..=5 {
        let t = i as f32 / 5.0;
        let ends = [q[0].lerp(q[3], t), q[1].lerp(q[2], t)];
        strut(&mut s.b, k.roof, ends, Vec3::Z, 0.05);
    }

    // Posts and the beam around.
    let sides = if s.near() { 8 } else { 4 };
    for i in (0..=n).step_by(if s.far() { 3 } else { 4 }) {
        let p = at(i, 5.9, 0.0);
        let foot = p.with_z(s.ground(p.truncate()) - 0.1);
        s.b.tube(k.rust, foot, p.with_z(3.05), 0.075, 0.075, sides, false);
        if s.near() {
            let inner = at(i, 2.6, 4.1);
            strut(&mut s.b, k.rust, [p.with_z(2.95), inner], Vec3::Z, 0.06);
        }
    }
    if !s.near() {
        return;
    }
    // The station's name, toward the way in.
    let a = start + 0.95;
    let out = Vec2::from_angle(a);
    let f = Frame::facing(c + (out * 6.5).extend(2.45), a);
    s.b.bar(k.dark, &f, -1.75, 1.75, 0.0, 0.4, -0.05, 0.05, 0);
    let t = Text::new(Font::Sans, 0.17, WHITE);
    s.p.label_within(
        &mut s.b,
        &f.moved(0.0, 0.12, 0.055),
        "US 36 & TABLE MESA STATION",
        &t,
        3.3,
    );
    for i in [2, 7, 12, 17] {
        let p = at(i, 4.6, 2.9);
        let lamp = s.p.lamp(Lamp::Ceiling);
        s.b.tube(k.rust, p, p + Vec3::Z * 0.2, 0.12, 0.12, 8, false);
        s.b.disc(lamp, p, -Vec3::Z, 0.1, 8);
        s.lamp(p - Vec3::Z * 0.1, kelvin(3600.0), 220.0, 10.0);
    }
}
