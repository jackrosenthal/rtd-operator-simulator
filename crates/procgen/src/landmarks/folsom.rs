//! Folsom Field: the bowl in the hill, the upper deck, and the suites, with
//! heights from the lidar survey of 2020 and the scoreboard of 2024.

use glam::{Vec2, Vec3};
use rtd_render::Surface;

use super::stage::Stage;
use crate::facades::{self, Detail, Fill, Opening, Window};
use crate::kit::{Frame, Skin, polygon, rgb, skip};
use crate::palette::{Align, Font, Glass, Ink, Text};
use crate::roofs::{self, Flat, Rect, Sides};

/// Middle of the south end's arc, from the landmark, and the radius of the
/// first row.
const CENTER: Vec2 = Vec2::new(-18.4, -36.5);
const RADIUS: f32 = 30.0;
/// North ends of the west and the east stands.
const ENDS: [f32; 2] = [93.5, 57.5];
/// Height of the walkway between the decks above the field.
const WALK: f32 = 12.6;

/// Cross section of the stands, in meters out of the first row and above the
/// field: the first row; the far edge of the lower deck; and the front and the
/// back of the upper deck, where there is one.
#[derive(Clone, Copy)]
struct Section {
    /// Degrees around the south end, from the east; the east side goes on
    /// north from 360, and the west side ends at 180.
    turn: f32,
    low: [Vec2; 2],
    high: Option<[Vec2; 2]>,
}

const fn pair([a, b, c, d]: [f32; 4]) -> [Vec2; 2] {
    [Vec2::new(a, b), Vec2::new(c, d)]
}

const fn section(turn: f32, low: [f32; 4], high: Option<[f32; 4]>) -> Section {
    Section {
        turn,
        low: pair(low),
        high: match high {
            Some(h) => Some(pair(h)),
            None => None,
        },
    }
}

const SOUTH: [Section; 14] = [
    section(180.0, [0.0, 2.6, 30.0, 12.9], None),
    section(
        187.0,
        [0.0, 2.8, 29.0, 12.6],
        Some([31.0, 14.6, 41.0, 20.4]),
    ),
    section(
        195.0,
        [0.0, 3.0, 27.0, 12.6],
        Some([31.0, 14.8, 44.0, 21.3]),
    ),
    section(
        210.0,
        [0.0, 3.1, 24.0, 12.6],
        Some([29.0, 14.9, 42.0, 21.0]),
    ),
    section(
        225.0,
        [0.0, 3.4, 22.0, 12.6],
        Some([27.0, 14.7, 41.0, 20.9]),
    ),
    section(
        240.0,
        [0.0, 3.8, 21.0, 12.6],
        Some([26.0, 14.8, 39.5, 20.8]),
    ),
    section(
        255.0,
        [0.0, 4.0, 20.5, 12.6],
        Some([25.5, 14.9, 38.5, 20.9]),
    ),
    section(
        270.0,
        [0.0, 4.0, 20.5, 12.6],
        Some([25.5, 15.0, 38.0, 20.8]),
    ),
    section(
        285.0,
        [0.0, 4.0, 20.5, 12.6],
        Some([25.5, 14.9, 38.5, 20.9]),
    ),
    section(
        300.0,
        [0.0, 3.8, 21.0, 12.6],
        Some([26.0, 14.8, 39.5, 20.9]),
    ),
    section(
        315.0,
        [0.0, 3.5, 22.0, 12.6],
        Some([27.0, 14.8, 40.5, 21.2]),
    ),
    section(
        327.0,
        [0.0, 3.3, 23.5, 12.6],
        Some([29.0, 15.0, 42.0, 21.0]),
    ),
    section(
        345.0,
        [0.0, 3.0, 25.5, 12.6],
        Some([29.5, 14.6, 54.0, 26.4]),
    ),
    section(
        360.0,
        [0.0, 2.7, 28.0, 12.6],
        Some([32.0, 14.4, 57.0, 26.2]),
    ),
];

/// Along the sides, by meters north of the landmark.
const EAST: [(f32, Section); 4] = [
    (
        -28.5,
        section(
            360.0,
            [0.0, 2.2, 30.5, 12.6],
            Some([34.0, 14.8, 58.0, 26.5]),
        ),
    ),
    (
        1.5,
        section(
            360.0,
            [0.0, 1.0, 33.0, 12.6],
            Some([37.0, 14.6, 61.5, 27.0]),
        ),
    ),
    (
        31.5,
        section(
            360.0,
            [0.0, 0.8, 35.0, 12.6],
            Some([38.0, 14.8, 62.0, 27.2]),
        ),
    ),
    (
        57.5,
        section(
            360.0,
            [0.0, 0.8, 34.5, 12.6],
            Some([38.5, 15.0, 62.0, 27.2]),
        ),
    ),
];
const WEST: [(f32, Section); 3] = [
    (93.5, section(180.0, [0.0, 1.0, 31.0, 13.2], None)),
    (30.0, section(180.0, [0.0, 0.5, 31.0, 11.0], None)),
    (-8.0, section(180.0, [0.0, 0.6, 31.0, 11.4], None)),
];

/// A cross section in place.
#[derive(Clone, Copy)]
struct Cut {
    at: Vec2,
    out: Vec2,
    of: Section,
}

impl Cut {
    fn point(&self, q: Vec2) -> Vec3 {
        (self.at + self.out * q.x).extend(q.y)
    }
}

fn mix(a: &Section, b: &Section, t: f32) -> Section {
    let pair = |a: [Vec2; 2], b: [Vec2; 2]| [a[0].lerp(b[0], t), a[1].lerp(b[1], t)];
    Section {
        turn: a.turn + (b.turn - a.turn) * t,
        low: pair(a.low, b.low),
        high: a.high.zip(b.high).map(|(a, b)| pair(a, b)),
    }
}

/// Cross sections around the bowl, counterclockwise from the northwest.
fn cuts(step: f32) -> Vec<Cut> {
    let mut all: Vec<Cut> = WEST
        .iter()
        .map(|&(y, of)| Cut {
            at: Vec2::new(CENTER.x - RADIUS, y),
            out: -Vec2::X,
            of,
        })
        .collect();
    for w in SOUTH.windows(2) {
        let n = ((w[1].turn - w[0].turn) / step).ceil() as u32;
        for i in 0..n {
            let of = mix(&w[0], &w[1], i as f32 / n as f32);
            let out = Vec2::from_angle(of.turn.to_radians());
            let of = if i > 0 && of.high.is_none() { w[1] } else { of };
            all.push(Cut {
                at: CENTER + out * RADIUS,
                out,
                of,
            });
        }
    }
    all.extend(EAST.iter().map(|&(y, of)| Cut {
        at: Vec2::new(CENTER.x + RADIUS, y),
        out: Vec2::X,
        of,
    }));
    all
}

struct Skins {
    stone: Skin,
    brick: Skin,
    cream: Skin,
    steel: Skin,
    bench: Skin,
    concrete: Skin,
    panel: Skin,
    tile: Skin,
}

pub fn draw(s: &mut Stage) {
    let k = Skins {
        stone: s.p.sandstone.into(),
        brick: s.tint(Surface::BrickRed, 0x74483e),
        cream: s.tint(Surface::ConcretePanel, 0xd6cab4),
        steel: s.paint(0x23252a),
        bench: s.tint(Surface::MetalPanel, 0xaca598),
        concrete: s.tint(Surface::ConcreteWall, 0xb0a698),
        panel: s.tint(Surface::Stone, 0xc79c8a),
        tile: s.p.tile.into(),
    };
    stands(s, &k);
    ring(s, &k);
    board(s, &k);
    suites(s, &k);
    press(s, &k);
    lights(s, &k);
}

fn stands(s: &mut Stage, k: &Skins) {
    let step = if s.far() { 16.0 } else { 5.0 };
    let all = cuts(step);
    let near = s.near();
    let rows = |a: [Vec2; 2]| {
        if near {
            ((a[1].x - a[0].x) / 0.8) as u32
        } else {
            1
        }
    };
    let mut bands = Vec::new();
    for (i, w) in all.windows(2).enumerate() {
        let tone = k.bench.shaded([1.0, 0.9, 0.96, 0.87][i / 3 % 4]);
        bands.push((w[0], w[1], w[0].of.low, w[1].of.low, tone));
        if let (Some(a), Some(b)) = (w[0].of.high, w[1].of.high) {
            bands.push((w[0], w[1], a, b, tone.shaded(1.08)));
            // The walkway, and the wall below the upper deck.
            let walk = |c: &Cut, x: f32| c.point(Vec2::new(x, WALK));
            let floor = [
                walk(&w[0], w[0].of.low[1].x),
                walk(&w[0], a[0].x),
                walk(&w[1], b[0].x),
                walk(&w[1], w[1].of.low[1].x),
            ];
            s.b.quad(k.concrete, floor);
            let (c, d) = (w[0].point(a[0]), w[1].point(b[0]));
            s.b.quad(k.concrete, [floor[2], floor[1], c, d]);
        }
    }
    for (a, b, low, high, tone) in bands {
        let n = rows(low);
        for i in 0..n {
            let at = |r: [Vec2; 2], i: u32| r[0].lerp(r[1], i as f32 / n as f32);
            let (p0, p1) = (at(low, i), at(low, i + 1));
            let (q0, q1) = (at(high, i), at(high, i + 1));
            if n == 1 {
                s.b.quad(tone, [b.point(q0), a.point(p0), a.point(p1), b.point(q1)]);
                continue;
            }
            // A riser, and the bench with the tread behind.
            let lift = |p: Vec2, z: f32| Vec2::new(p.x, z);
            let riser = [
                b.point(q0),
                a.point(p0),
                a.point(lift(p0, p1.y)),
                b.point(lift(q0, q1.y)),
            ];
            s.b.shaded(200, |m| m.quad(tone.shaded(0.55), riser));
            s.b.quad(tone, [riser[3], riser[2], a.point(p1), b.point(q1)]);
        }
        // The wall before the first row.
        let foot = |c: &Cut, q: Vec2| c.point(Vec2::new(q.x, q.y - 1.3));
        let (p, q) = (low[0], high[0]);
        let wall = [foot(&b, q), foot(&a, p), a.point(p), b.point(q)];
        s.b.quad(k.concrete.shaded(0.5), wall);
    }
    // Ends of the east side, which show from the north.
    let end = &all[all.len() - 1];
    if let Some(high) = end.of.high {
        for r in [end.of.low, high] {
            let foot = |x: f32| Vec2::new(x, 0.0);
            let side = [r[1].x, r[0].x].map(foot).map(|q| end.point(q));
            s.b.quad(
                k.concrete,
                [side[0], side[1], end.point(r[0]), end.point(r[1])],
            );
        }
    }
}

/// The classrooms under the south rim: sandstone below brick, between cream
/// pilasters, and the steel ring which stands before them.
fn ring(s: &mut Stage, k: &Skins) {
    let outer: Vec<(Vec2, f32)> = cuts(if s.far() { 12.0 } else { 3.6 })
        .iter()
        .filter(|c| (186.0..329.0).contains(&c.of.turn) && c.of.high.is_some())
        .map(|c| {
            let [_, back] = c.of.high.unwrap();
            (c.at + c.out * back.x, back.y)
        })
        .collect();
    let detail = s.detail;
    let mut window = Window::new(Glass::Office, rgb(0x2c3034), 1, 4);
    window.recess = 0.2;
    for (i, w) in outer.windows(2).enumerate() {
        let ((a, za), (b, zb)) = (w[0], w[1]);
        let ground = s.ground(a.midpoint(b) + (b - a).perp().normalize() * -0.5);
        let foot = s.ground(a).min(s.ground(b)).min(ground) - 0.6;
        let f = Frame::wall(a.extend(ground), b.extend(ground));
        let len = a.distance(b);
        let top = za.min(zb) + 1.1 - ground;
        let bay = i % 7 == 3;
        let (stone, brick) = (3.0, top - 1.2);
        let mid = len / 2.0;
        let small = Opening::new(mid, 1.1, 0.9, 1.5, Fill::Window(window));
        let tall = Opening::new(mid, 1.25, 4.0, 2.8, Fill::Window(window));
        let wall = if bay { k.stone } else { k.brick };
        let low = [0.0, len, foot - ground, stone];
        facades::punched(&mut s.b, s.p, &f, k.stone, low, &[small], detail);
        facades::punched(
            &mut s.b,
            s.p,
            &f,
            wall,
            [0.0, len, stone, brick],
            &[tall],
            detail,
        );
        s.b.bar(
            k.cream,
            &f,
            0.0,
            len,
            brick,
            top,
            0.0,
            0.12,
            skip::BACK | skip::ENDS,
        );
        s.b.quad(
            k.cream,
            [
                f.at(len, top, -0.4),
                f.at(0.0, top, -0.4),
                f.at(0.0, top, 0.12),
                f.at(len, top, 0.12),
            ],
        );
        // Inside of the rim.
        let back = Frame::wall(b.extend(ground), a.extend(ground)).moved(0.0, 0.0, 0.4);
        s.b.rect(k.cream, &back, 0.0, len, top - 1.2, top, 0.0);
        if detail != Detail::Far && !bay {
            s.b.bar(
                k.cream,
                &f,
                -0.24,
                0.24,
                stone,
                brick,
                0.0,
                0.16,
                skip::BACK | skip::CAPS,
            );
        }
    }
    // Black beam on posts, which carries the board.
    let deep = [1.6, 2.1];
    let out = |i: usize, d: f32| {
        let (p, _) = outer[i];
        p + (p - CENTER).normalize() * d
    };
    let z = [22.6, 24.0];
    for i in 0..outer.len() - 1 {
        let f = Frame::wall(out(i, deep[1]).extend(0.0), out(i + 1, deep[1]).extend(0.0));
        let len = out(i, deep[1]).distance(out(i + 1, deep[1]));
        let thick = deep[1] - deep[0];
        s.b.bar(k.steel, &f, 0.0, len, z[0], z[1], -thick, 0.0, skip::ENDS);
        if i % 2 == 0 && !s.far() {
            let p = out(i, 1.85);
            let foot = s.ground(p) - 0.2;
            s.b.tube(
                k.steel,
                p.extend(foot),
                p.extend(z[0]),
                0.24,
                0.24,
                8,
                false,
            );
            if i % 4 == 0 {
                let top = p.extend(z[1] + 6.0);
                s.b.tube(k.steel, p.extend(z[1]), top, 0.1, 0.05, 6, false);
            }
        }
    }
    // The door in the middle of the south side.
    let at = CENTER + Vec2::new(0.02, -1.0) * (RADIUS + 38.0);
    let ground = s.ground(at);
    let f = Frame::wall((at - Vec2::X).extend(ground), (at + Vec2::X).extend(ground));
    if detail != Detail::Far {
        let skin = k.stone;
        for side in [-1.0f32, 1.0] {
            let u = 1.0 + side * 1.9;
            s.b.bar(skin, &f, u - 0.6, u + 0.6, -0.3, 3.4, 0.0, 0.9, skip::BACK);
        }
        s.b.bar(skin, &f, -0.3, 2.3, 2.5, 3.4, 0.0, 0.9, skip::BACK);
        s.b.rect(s.p.void, &f, -0.3, 2.3, 0.0, 2.5, 0.05);
    }
}

/// The curved scoreboard over the south rim, whose back faces Colorado Avenue.
fn board(s: &mut Stage, k: &Skins) {
    const TURN: [f32; 2] = [257.0, 294.0];
    const Z: [f32; 3] = [24.0, 35.6, 38.4];
    let n = if s.far() { 4 } else { 24 };
    let at = |i: u32, r: f32| {
        let t = TURN[0] + (TURN[1] - TURN[0]) * i as f32 / n as f32;
        CENTER + Vec2::from_angle(t.to_radians()) * r
    };
    let gray = s.tint(Surface::MetalPanel, 0x8f9296);
    let pale = s.tint(Surface::MetalPanel, 0xe6e8ea);
    let dark = s.paint(0x17181a);
    let (front, back) = (RADIUS + 37.6, RADIUS + 40.4);
    for i in 0..n {
        let share = (i as f32 + 0.5) / n as f32;
        let f = Frame::wall(at(i, back).extend(0.0), at(i + 1, back).extend(0.0));
        let len = at(i, back).distance(at(i + 1, back));
        let middle = (0.375..0.67).contains(&share);
        let skin = if middle { pale } else { gray };
        s.b.rect(skin, &f, 0.0, len, Z[0], Z[1], 0.0);
        s.b.rect(pale, &f, 0.0, len, Z[1], Z[2], 0.12);
        let screen = (0.045..0.29).contains(&share) || (0.75..0.955).contains(&share);
        if screen && !s.far() {
            s.b.rect(dark, &f, 0.0, len, 25.6, 32.9, 0.03);
        }
        // The side which the crowd sees.
        let g = Frame::wall(at(i + 1, front).extend(0.0), at(i, front).extend(0.0));
        let len = at(i, front).distance(at(i + 1, front));
        s.b.rect(dark, &g, 0.0, len, Z[0], Z[2], 0.0);
        let top = [at(i, back), at(i + 1, back), at(i + 1, front), at(i, front)];
        s.b.quad(gray, top.map(|p| p.extend(Z[2])));
        s.b.quad(
            k.steel,
            [top[3], top[2], top[1], top[0]].map(|p| p.extend(Z[0])),
        );
    }
    for (i, flip) in [(0, false), (n, true)] {
        let (a, b) = (at(i, front), at(i, back));
        let (a, b) = if flip { (b, a) } else { (a, b) };
        let f = Frame::wall(a.extend(0.0), b.extend(0.0));
        s.b.rect(gray, &f, 0.0, a.distance(b), Z[0], Z[2], 0.0);
    }
    if s.far() {
        return;
    }
    let write = |s: &mut Stage, text: &str, height: f32, v: f32, color: u32, radius: f32| {
        // Letters stand on the curve one by one.
        let style = Text {
            font: Font::Poster,
            height,
            color: rgb(color),
            align: Align::Left,
            ink: Ink::Paint,
            over: None,
            track: 0.0,
            stretch: 1.0,
            slant: 0.0,
        };
        let wide = s.p.text_width(style.font, height, text);
        let mid = (TURN[0] + TURN[1]) / 2.0;
        let mut u = -wide / 2.0;
        for c in text.chars() {
            let letter = c.to_string();
            let w = s.p.text_width(style.font, height, &letter);
            let turn = mid.to_radians() + (u + w / 2.0) / radius;
            let out = Vec2::from_angle(turn);
            let p = CENTER + out * radius;
            let along = out.perp();
            let f = Frame::wall(
                (p - along * w / 2.0).extend(0.0),
                (p + along * w / 2.0).extend(0.0),
            );
            s.p.write(&mut s.b, &f, style, [0.0, v, 0.0], &letter);
            u += w;
        }
    };
    write(s, "COLORADO BUFFALOES", 1.75, 36.1, 0x17181a, back + 0.16);
    write(s, "FOLSOM FIELD", 0.95, 22.85, 0xe0c878, back - 0.16);
}

/// Plan of the suites along the east side, as edges toward the field and
/// toward Folsom Street, by meters north of the landmark.
const SUITES: [[f32; 3]; 7] = [
    [59.5, 75.0, 96.3],
    [21.6, 75.0, 96.2],
    [-0.5, 74.3, 95.0],
    [-26.5, 71.6, 92.4],
    [-38.0, 70.6, 89.8],
    [-56.0, 66.4, 86.6],
    [-76.5, 58.3, 80.6],
];
/// Deck heights of the north, middle, and south thirds.
const DECKS: [(f32, f32, f32); 3] = [
    (21.6, 59.5, 41.0),
    (-36.5, 21.6, 46.0),
    (-76.5, -36.5, 41.0),
];

fn edge(y: f32, k: usize) -> f32 {
    let i = SUITES
        .windows(2)
        .position(|w| y >= w[1][0])
        .unwrap_or(SUITES.len() - 2);
    let (a, b) = (SUITES[i], SUITES[i + 1]);
    a[k] + (b[k] - a[k]) * ((a[0] - y) / (a[0] - b[0])).clamp(0.0, 1.0)
}

fn suites(s: &mut Stage, k: &Skins) {
    /// Lowest suites' floor, and height of a story.
    const FLOOR: f32 = 24.4;
    const STORY: f32 = 4.4;
    let detail = s.detail;
    for (y0, y1, deck) in DECKS {
        let steps = ((y1 - y0) / 8.0).ceil() as u32;
        let y = |i: u32| y0 + (y1 - y0) * i as f32 / steps as f32;
        for i in 0..steps {
            let (a, b) = (y(i), y(i + 1));
            let [east0, east1] = [a, b].map(|y| Vec2::new(edge(y, 2), y));
            let [west0, west1] = [a, b].map(|y| Vec2::new(edge(y, 1), y));
            let f = Frame::wall(east0.extend(0.0), east1.extend(0.0));
            let len = east0.distance(east1);
            outside(s, k, &f, len, [FLOOR, deck - 0.6], STORY);
            // Bands of windows toward the field.
            let g = Frame::wall(west1.extend(0.0), west0.extend(0.0));
            let len = west0.distance(west1);
            let pale = k.cream.shaded(0.8);
            s.b.rect(pale, &g, 0.0, len, 27.0, deck + 0.6, 0.0);
            for v in [29.3, 33.4, 38.2, 42.6]
                .into_iter()
                .filter(|v| v + 2.2 < deck)
            {
                let r = [0.0, len, v, v + 1.9];
                let cells = [Vec2::new(4.0, 3.2), Vec2::new(0.0, v - 0.6)];
                s.p.panes(&mut s.b, &g, Glass::Blue, r, 0.03, cells);
            }
            // Tiles slope up from the east eave to the deck.
            let inner = |p: Vec2| p - Vec2::X * 3.6;
            let (e0, e1) = (east0 + Vec2::X * 0.4, east1 + Vec2::X * 0.4);
            s.b.quad(
                k.tile,
                [
                    e0.extend(deck - 0.6),
                    e1.extend(deck - 0.6),
                    inner(east1).extend(deck + 1.4),
                    inner(east0).extend(deck + 1.4),
                ],
            );
            let ring = [west0, inner(east0), inner(east1), west1];
            s.b.quad(k.concrete.shaded(0.8), ring.map(|p| p.extend(deck)));
            let under = [west1, east1, east0, west0];
            s.b.quad(k.concrete.shaded(0.5), under.map(|p| p.extend(FLOOR)));
        }
        for (y, north) in [(y1, true), (y0, false)] {
            let ends = [Vec2::new(edge(y, 1), y), Vec2::new(edge(y, 2), y)];
            let [a, b] = if north { [ends[1], ends[0]] } else { ends };
            let f = Frame::wall(a.extend(0.0), b.extend(0.0));
            let len = a.distance(b);
            s.b.rect(k.stone, &f, 0.0, len, 26.0, deck, 0.0);
        }
    }
    // Towers of sandstone with gables, as east, north, half sizes, and ridge
    // height; the ridges run east.
    let towers: [[f32; 5]; 4] = [
        [88.8, 53.7, 8.0, 6.0, 49.8],
        [91.0, 2.4, 4.6, 6.2, 51.8],
        [88.6, -21.6, 5.0, 6.6, 52.0],
        [67.2, -79.0, 7.0, 5.6, 49.0],
    ];
    for (i, &[x, y, hx, hy, ridge]) in towers.iter().enumerate() {
        let turned = i == 3;
        let axis = if turned {
            Vec2::from_angle(-0.62)
        } else {
            Vec2::X
        };
        let r = Rect {
            center: Vec2::new(x, y),
            axis,
            half: Vec2::new(hx, hy),
        };
        tower(s, k, &r, ridge, turned);
    }
    entry(s, k);
    if detail == Detail::Near {
        steel(s, k);
    }
}

/// Upper floors of the suites on the side of Folsom Street: panels of pink
/// stone in a grid of limestone.
fn outside(s: &mut Stage, k: &Skins, f: &Frame, len: f32, [low, top]: [f32; 2], story: f32) {
    let floors = ((top - low) / story).round().max(1.0) as u32;
    let story = (top - low) / floors as f32;
    let mut window = Window::new(Glass::Office, rgb(0x2e3c44), 2, 3);
    window.recess = 0.2;
    let mut openings = Vec::new();
    for j in 0..floors {
        let v = low + story * j as f32 + 1.0;
        for u in [len * 0.27, len * 0.73] {
            openings.push(Opening::new(u, 1.7, v, 2.3, Fill::Window(window)));
        }
    }
    let r = [0.0, len, low, top];
    facades::punched(&mut s.b, s.p, f, k.panel, r, &openings, s.detail);
    if s.far() {
        return;
    }
    let hidden = skip::BACK | skip::ENDS;
    for j in 0..=floors {
        let v = low + story * j as f32;
        s.b.bar(k.cream, f, 0.0, len, v - 0.25, v + 0.25, 0.0, 0.1, hidden);
    }
    for u in [0.0, len / 2.0] {
        s.b.bar(
            k.cream,
            f,
            u,
            u + 0.4,
            low,
            top,
            0.0,
            0.08,
            skip::BACK | skip::CAPS,
        );
    }
}

fn tower(s: &mut Stage, k: &Skins, r: &Rect, ridge: f32, turned: bool) {
    let c = r.corners();
    let foot = c.iter().map(|p| s.ground(*p)).fold(f32::MAX, f32::min) - 0.5;
    let pitch = 0.75;
    let eave = ridge - r.half.y * pitch;
    s.b.band(k.stone, &c, foot, eave);
    let roof = roofs::Pitched {
        roof: k.tile,
        gable: k.stone,
        trim: k.cream,
        pitch,
        overhang: 0.35,
        hip: false,
        gutter: None,
        braces: false,
        street: Sides::default(),
        seen: Sides::default(),
    };
    // The ridge runs along the axis even where the tower is wider.
    roofs::pitched(&mut s.b, r, eave, &roof, s.detail);
    if s.far() {
        return;
    }
    // Slots and a pair of windows in the gable.
    let mut window = Window::new(Glass::Office, rgb(0x2e3c44), 1, 2);
    window.recess = 0.0;
    let f = Frame::wall(c[1].extend(0.0), c[2].extend(0.0));
    let mid = r.half.y;
    for u in [mid - 0.75, mid + 0.75] {
        let pane = [u - 0.35, u + 0.35, eave - 2.6, eave - 0.9];
        facades::window(&mut s.b, s.p, &f, pane, 0.03, &window, Detail::Middle);
    }
    if turned {
        let g = Frame::wall(c[0].extend(0.0), c[1].extend(0.0));
        for v in [33.0, 38.0] {
            let pane = [r.half.x - 0.9, r.half.x + 0.9, v, v + 2.2];
            facades::window(&mut s.b, s.p, &g, pane, 0.03, &window, Detail::Middle);
        }
    }
}

/// The entrance between the two middle towers: a tall limestone front with a
/// narrow arched window, and balconies above.
fn entry(s: &mut Stage, k: &Skins) {
    let (a, b) = (Vec2::new(94.2, -15.6), Vec2::new(95.4, -3.4));
    let ground = s.ground(a.midpoint(b) + Vec2::X * 2.0);
    let f = Frame::wall(a.extend(ground), b.extend(ground));
    let len = a.distance(b);
    let top = 48.0 - ground;
    s.b.rect(k.panel, &f, 0.0, len, 15.0, top, 0.0);
    s.b.bar(k.cream, &f, 0.0, len, -0.6, 15.0, 0.0, 0.5, skip::BACK);
    s.b.bar(
        k.cream,
        &f,
        -0.2,
        len + 0.2,
        14.4,
        15.2,
        0.5,
        0.9,
        skip::BACK,
    );
    if s.far() {
        return;
    }
    let mid = len / 2.0;
    let front = f.moved(0.0, 0.0, 0.52);
    let glass = s.p.glass(Glass::Dark);
    s.b.rect(glass, &front, mid - 0.9, mid + 0.9, 3.8, 10.6, 0.0);
    let arc: Vec<Vec3> = (0..=10)
        .map(|i| {
            let t = Vec2::from_angle(i as f32 / 10.0 * std::f32::consts::PI);
            front.at(mid + t.x * 0.9, 10.6 + t.y * 0.9, 0.0)
        })
        .collect();
    for w in arc.windows(2) {
        s.b.tri(glass, [front.at(mid, 10.6, 0.0), w[0], w[1]]);
    }
    for u in [mid - 3.4, mid, mid + 3.4] {
        s.b.rect(s.p.void, &front, u - 0.9, u + 0.9, 0.0, 2.5, 0.0);
    }
    let window = Window::new(Glass::Office, rgb(0x2e3c44), 2, 3);
    for v in [17.0, 21.6, 26.2, 30.6]
        .into_iter()
        .filter(|v| v + 2.6 < top)
    {
        let r = [mid - 1.1, mid + 1.1, v, v + 2.3];
        facades::window(&mut s.b, s.p, &f, r, 0.03, &window, Detail::Middle);
    }
    for v in [16.4, 25.6] {
        s.b.bar(
            k.cream,
            &f,
            mid - 2.4,
            mid + 2.4,
            v - 0.35,
            v,
            0.0,
            1.3,
            skip::BACK,
        );
        s.b.bar(
            k.steel,
            &f,
            mid - 2.4,
            mid + 2.4,
            v + 0.95,
            v + 1.0,
            1.24,
            1.3,
            0,
        );
        for i in 0..=16 {
            let u = mid - 2.38 + 4.76 * i as f32 / 16.0;
            s.b.bar(
                k.steel,
                &f,
                u - 0.012,
                u + 0.012,
                v,
                v + 0.95,
                1.26,
                1.28,
                skip::CAPS,
            );
        }
    }
}

/// Frame under the suites, open to the street.
fn steel(s: &mut Stage, k: &Skins) {
    let tan = s.paint(0x8a7f72);
    let mut y = -70.0;
    while y < 47.0 {
        let hidden = (-29.0..9.5).contains(&y);
        let rows = [edge(y, 2) - 0.8, edge(y, 2) - 9.0, edge(y, 2) - 17.0];
        if !hidden {
            for x in rows {
                let p = Vec2::new(x, y);
                let foot = s.ground(p);
                s.b.tube(
                    k.cream,
                    p.extend(foot - 0.3),
                    p.extend(foot + 1.6),
                    0.55,
                    0.55,
                    8,
                    true,
                );
                s.b.tube(
                    tan,
                    p.extend(foot + 1.6),
                    p.extend(24.4),
                    0.24,
                    0.24,
                    8,
                    false,
                );
            }
            // Trusses below the floor.
            let next = y + 6.5;
            let z = [20.6, 24.0];
            let at = |y: f32, z: f32| Vec3::new(edge(y, 2) - 0.8, y, z);
            for z in z {
                s.b.tube(tan, at(y, z), at(next, z), 0.16, 0.16, 6, false);
            }
            let mid = (y + next) / 2.0;
            s.b.tube(tan, at(y, z[1]), at(mid, z[0]), 0.12, 0.12, 6, false);
            s.b.tube(tan, at(mid, z[0]), at(next, z[1]), 0.12, 0.12, 6, false);
            s.b.tube(tan, at(y, 15.6), at(next, 15.6), 0.14, 0.14, 6, false);
        }
        y += 6.5;
    }
    // The low wall along the walk.
    let mut y = -74.0f32;
    while y < 52.0 {
        let (a, b) = (y, y + 6.0);
        if !(-31.0..9.0).contains(&(a + 3.0)) {
            let [p, q] = [a, b].map(|y| Vec2::new(edge(y, 2) + 0.4, y));
            let ground = s.ground(p.midpoint(q));
            let f = Frame::wall(p.extend(ground), q.extend(ground));
            let len = p.distance(q);
            s.b.bar(k.cream, &f, 0.0, len, -0.5, 1.5, -0.3, 0.0, skip::ENDS);
        }
        y += 6.0;
    }
    // The back of the upper deck closes the view.
    for w in cuts(9.0).windows(2) {
        let (Some(a), Some(b)) = (w[0].of.high, w[1].of.high) else {
            continue;
        };
        if w[0].of.turn < 328.0 {
            continue;
        }
        let low =
            |c: &Cut, q: [Vec2; 2]| [c.point(q[0] - Vec2::Y * 0.5), c.point(q[1] - Vec2::Y * 0.5)];
        let ([a0, a1], [b0, b1]) = (low(&w[0], a), low(&w[1], b));
        s.b.shaded(90, |m| m.quad(k.concrete.shaded(0.7), [a0, b0, b1, a1]));
    }
}

/// The press box over the west stand.
fn press(s: &mut Stage, k: &Skins) {
    let ring = [
        Vec2::new(-85.5, -20.0),
        Vec2::new(-79.0, -20.0),
        Vec2::new(-79.0, 40.6),
        Vec2::new(-85.5, 40.6),
    ];
    let z = [21.0, 31.8];
    s.b.band(k.cream, &ring, z[0], z[1]);
    let f = Flat {
        deck: k.concrete,
        parapet: k.cream,
        cap: k.cream,
        rise: 0.4,
        width: 0.3,
        lip: 0.1,
    };
    roofs::flat(&mut s.b, &polygon(&ring), z[1], &f, s.detail);
    s.b.floor(k.concrete.shaded(0.5), &polygon(&ring), z[0], false);
    let g = Frame::wall(ring[1].extend(0.0), ring[2].extend(0.0));
    for v in [23.0, 27.4] {
        let cells = [Vec2::new(4.0, 3.2), Vec2::new(0.0, v - 0.6)];
        s.p.panes(
            &mut s.b,
            &g,
            Glass::Blue,
            [0.6, 60.0, v, v + 2.2],
            0.03,
            cells,
        );
    }
}

/// Racks of floodlights, dark except on game nights.
fn lights(s: &mut Stage, k: &Skins) {
    let racks = [
        (Vec2::new(76.5, 38.0), 41.0, -1.0f32),
        (Vec2::new(72.5, -30.0), 46.0, -1.0),
        (Vec2::new(66.0, -60.0), 41.0, -1.0),
        (Vec2::new(-82.0, 34.0), 31.8, 1.0),
        (Vec2::new(-82.0, -14.0), 31.8, 1.0),
    ];
    if s.far() {
        return;
    }
    let lamp = s.matte(0xb8bcc0);
    for (at, z, toward) in racks {
        for side in [-4.5f32, 0.0, 4.5] {
            let p = at + Vec2::Y * side;
            s.b.tube(
                k.steel,
                p.extend(z),
                p.extend(z + 5.4),
                0.14,
                0.14,
                6,
                false,
            );
        }
        let (a, b) = (at - Vec2::Y * 6.4, at + Vec2::Y * 6.4);
        let (a, b) = if toward > 0.0 { (a, b) } else { (b, a) };
        let f = Frame::wall(a.extend(z + 4.0), b.extend(z + 4.0));
        for row in 0..3 {
            let v = row as f32 * 0.85;
            s.b.bar(k.steel, &f, 0.0, 12.8, v, v + 0.08, -0.1, 0.0, 0);
            for i in 0..14 {
                let u = 0.45 + i as f32 * 0.915;
                s.b.bar(lamp, &f, u - 0.3, u + 0.3, v + 0.1, v + 0.72, 0.0, 0.3, 0);
            }
        }
    }
}
